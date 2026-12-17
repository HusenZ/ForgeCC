//! Golden ("UI") tests, run through the `forgecc` driver.
//!
//! Every `tests/ui/**/*.forge` file is loaded and lexed. For each one the
//! harness checks:
//!
//! - the token dump against `<name>.tokens` (no such file when the source is
//!   not valid UTF-8, because it is then not lexed);
//! - the rendered diagnostics against `<name>.stderr` (no such file when
//!   there are no diagnostics);
//! - the code and line of every diagnostic against the file's annotations.
//!   `//~ ERROR E0101` expects an error on its own line and `//~^ ERROR E0101`
//!   on the line above (one `^` per line). Every diagnostic must be expected
//!   and every expectation must be met.
//!
//! To accept new output after an intended change, run
//! `FORGE_BLESS=1 cargo test -p forgecc --test ui` and review the diff.

use std::fs;
use std::path::{Path, PathBuf};

use forge_base::SourceMap;
use forge_diag::{DiagnosticCode, RenderOptions, render_all};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root exists")
}

fn collect(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("readable directory entry").path();
        if path.is_dir() {
            collect(&path, extension, out);
        } else if path.extension().is_some_and(|ext| ext == extension) {
            out.push(path);
        }
    }
    out.sort();
}

fn ui_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect(&workspace_root().join("tests/ui"), "forge", &mut files);
    files
}

/// The path relative to the workspace root, with `/` separators. Used as the
/// file's display name so expected output never contains local paths.
fn display_name(path: &Path) -> String {
    let relative = path
        .strip_prefix(workspace_root())
        .expect("file is inside the workspace");
    relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

struct Outcome {
    tokens: Option<String>,
    stderr: String,
    /// `(line, code)` of every diagnostic.
    found: Vec<(u32, String)>,
}

fn run(path: &Path) -> Outcome {
    let bytes = fs::read(path).expect("readable test file");
    let mut sources = SourceMap::new();
    let loaded = forgecc::add_source(&mut sources, &display_name(path), bytes).expect("small file");

    let mut tokens = None;
    let mut diagnostics = loaded.diagnostics;
    if diagnostics.is_empty() {
        let (dump, lex_diagnostics) = forgecc::dump_tokens(sources.file(loaded.file));
        tokens = Some(dump);
        diagnostics = lex_diagnostics;
    }

    let found = diagnostics
        .iter()
        .map(|d| {
            let line = sources
                .file(d.primary.span.file())
                .line_col(d.primary.span.lo())
                .line;
            (line, d.code.as_str().to_owned())
        })
        .collect();
    let stderr = render_all(&diagnostics, &sources, &RenderOptions::default());
    Outcome {
        tokens,
        stderr,
        found,
    }
}

/// Parses `//~ ERROR <code>` and `//~^ ERROR <code>` annotations.
fn expected_annotations(text: &str) -> Result<Vec<(u32, String)>, String> {
    let mut expected = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line_number = u32::try_from(index + 1).expect("small file");
        let mut rest = line;
        while let Some(at) = rest.find("//~") {
            rest = &rest[at + 3..];
            let carets = rest.chars().take_while(|&c| c == '^').count();
            rest = rest[carets..].trim_start();
            let Some(after) = rest.strip_prefix("ERROR") else {
                return Err(format!("line {line_number}: expected `ERROR` after `//~`"));
            };
            let code = after.split_whitespace().next().unwrap_or("");
            if DiagnosticCode::parse(code).is_none() {
                return Err(format!(
                    "line {line_number}: unknown diagnostic code `{code}`"
                ));
            }
            let target = line_number
                .checked_sub(u32::try_from(carets).expect("few carets"))
                .filter(|&line| line > 0)
                .ok_or_else(|| format!("line {line_number}: `^` points above the file"))?;
            expected.push((target, code.to_owned()));
            rest = after;
        }
    }
    Ok(expected)
}

/// The file's text, with invalid UTF-8 replaced, for reading annotations.
fn source_text(path: &Path) -> String {
    String::from_utf8_lossy(&fs::read(path).expect("readable test file")).into_owned()
}

fn bless() -> bool {
    std::env::var_os("FORGE_BLESS").is_some_and(|value| value == "1")
}

/// Compares `actual` with the golden file at `path`, where `None` means the
/// file must not exist. Returns a description of any mismatch.
fn compare_golden(path: &Path, actual: Option<&str>) -> Option<String> {
    let expected = fs::read_to_string(path)
        .ok()
        .map(|text| text.replace("\r\n", "\n"));
    if expected.as_deref() == actual {
        return None;
    }
    if bless() {
        match actual {
            Some(text) => fs::write(path, text).expect("writable golden file"),
            None => fs::remove_file(path).expect("removable golden file"),
        }
        return None;
    }
    let name = display_name(path);
    Some(match (expected, actual) {
        (None, Some(_)) => format!("{name} is missing"),
        (Some(_), None) => format!("{name} should not exist"),
        (Some(expected), Some(actual)) => {
            let line = expected
                .lines()
                .zip(actual.lines())
                .position(|(e, a)| e != a)
                .unwrap_or_else(|| expected.lines().count().min(actual.lines().count()));
            format!(
                "{name} differs at line {}:\n  expected: {:?}\n  actual:   {:?}",
                line + 1,
                expected.lines().nth(line).unwrap_or("<end of file>"),
                actual.lines().nth(line).unwrap_or("<end of file>"),
            )
        }
        (None, None) => unreachable!("equal values returned early"),
    })
}

#[test]
fn ui_tests() {
    let files = ui_files();
    assert!(
        files.len() >= 15,
        "found only {} UI test files",
        files.len()
    );

    let mut failures = Vec::new();
    for path in &files {
        let name = display_name(path);
        let outcome = run(path);

        match expected_annotations(&source_text(path)) {
            Err(error) => failures.push(format!("{name}: {error}")),
            Ok(mut expected) => {
                let mut found = outcome.found.clone();
                expected.sort();
                found.sort();
                if expected != found {
                    failures.push(format!(
                        "{name}: diagnostics do not match annotations\n  expected (line, code): {expected:?}\n  found    (line, code): {found:?}"
                    ));
                }
            }
        }

        let stderr = (!outcome.stderr.is_empty()).then_some(outcome.stderr.as_str());
        failures.extend(compare_golden(
            &path.with_extension("tokens"),
            outcome.tokens.as_deref(),
        ));
        failures.extend(compare_golden(&path.with_extension("stderr"), stderr));
    }

    assert!(
        failures.is_empty(),
        "{} UI failure(s):\n\n{}\n\nIf the new output is intended, run `FORGE_BLESS=1 cargo test -p forgecc --test ui` and review the diff.",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn every_diagnostic_code_has_a_ui_test() {
    let mut annotated = std::collections::BTreeSet::new();
    for path in ui_files() {
        for (_, code) in expected_annotations(&source_text(&path)).unwrap_or_default() {
            annotated.insert(code);
        }
    }
    let missing: Vec<&str> = DiagnosticCode::ALL
        .iter()
        .map(|code| code.as_str())
        .filter(|code| !annotated.contains(*code))
        .collect();
    assert!(missing.is_empty(), "codes without a UI test: {missing:?}");
}

#[test]
fn no_stray_golden_files() {
    let mut goldens = Vec::new();
    let root = workspace_root().join("tests/ui");
    collect(&root, "tokens", &mut goldens);
    collect(&root, "stderr", &mut goldens);
    for golden in goldens {
        assert!(
            golden.with_extension("forge").exists(),
            "{} has no matching .forge file",
            display_name(&golden)
        );
    }
}

#[test]
fn examples_lex_without_diagnostics() {
    let mut examples = Vec::new();
    collect(&workspace_root().join("examples"), "forge", &mut examples);
    assert!(
        examples.len() >= 3,
        "found only {} examples",
        examples.len()
    );
    for path in examples {
        let outcome = run(&path);
        assert!(
            outcome.found.is_empty(),
            "{}:\n{}",
            display_name(&path),
            outcome.stderr
        );
        assert!(outcome.tokens.is_some_and(|dump| dump.lines().count() > 10));
    }
}

#[test]
fn annotation_parser() {
    let text = "a //~ ERROR E0101\nb\nc //~^ ERROR E0103 //~^^ ERROR E0100\n";
    assert_eq!(
        expected_annotations(text),
        Ok(vec![
            (1, "E0101".to_owned()),
            (2, "E0103".to_owned()),
            (1, "E0100".to_owned())
        ])
    );
    assert!(expected_annotations("x //~ WARN E0101").is_err());
    assert!(expected_annotations("x //~ ERROR E9999").is_err());
    assert!(expected_annotations("x //~^ ERROR E0101").is_err());
}

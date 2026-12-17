//! End-to-end tests of the `forgecc` binary: arguments, exit codes and
//! which stream each kind of output goes to.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs `forgecc` from the workspace root, so relative paths in arguments
/// and in the output match the golden files.
fn forgecc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_forgecc"))
        .args(args)
        .current_dir(workspace_root())
        .env_remove("NO_COLOR")
        .output()
        .expect("forgecc runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn read(relative: &str) -> String {
    std::fs::read_to_string(workspace_root().join(relative))
        .expect("golden file exists")
        .replace("\r\n", "\n")
}

#[test]
fn help() {
    let output = forgecc(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("Usage: forgecc [OPTIONS] <FILE>"));
    assert!(stdout(&output).contains("--dump=tokens"));
    assert!(output.stderr.is_empty());
}

#[test]
fn version() {
    let output = forgecc(&["--version"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        format!("forgecc {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn dump_tokens_of_a_valid_file_matches_the_golden_dump() {
    let output = forgecc(&["--dump=tokens", "tests/ui/lex/program.forge"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), read("tests/ui/lex/program.tokens"));
    assert!(output.stderr.is_empty());
}

#[test]
fn dump_tokens_of_every_example() {
    for example in ["factorial", "primes", "scopes"] {
        let path = format!("examples/{example}.forge");
        let output = forgecc(&["--dump=tokens", &path]);
        assert_eq!(output.status.code(), Some(0), "{path}: {}", stderr(&output));
        let dump = stdout(&output);
        // Every example opens with comments, then its first function.
        let first = dump.lines().next().unwrap_or_default();
        assert!(
            first.contains("KwFn") && first.ends_with("\"fn\""),
            "{path}: {first}"
        );
        assert!(dump.trim_end().ends_with("Eof          \"\""), "{path}");
        assert!(output.stderr.is_empty(), "{path}");
    }
}

#[test]
fn lexical_errors_go_to_stderr_and_exit_with_1() {
    let output = forgecc(&["--dump=tokens", "tests/ui/lex/multiple_errors.forge"]);
    assert_eq!(output.status.code(), Some(1));
    // The token dump is still printed, with error tokens in it.
    assert_eq!(stdout(&output), read("tests/ui/lex/multiple_errors.tokens"));
    let expected = read("tests/ui/lex/multiple_errors.stderr")
        + "\nerror: aborting due to 5 previous errors\n";
    assert_eq!(stderr(&output), expected);
}

#[test]
fn no_colour_when_stderr_is_not_a_terminal() {
    let output = forgecc(&["--dump=tokens", "tests/ui/lex/invalid_chars.forge"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!stderr(&output).contains('\u{1b}'));
}

#[test]
fn control_characters_in_the_source_never_reach_the_terminal() {
    let output = forgecc(&["--dump=tokens", "tests/ui/lex/control_and_invisible.forge"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output) + &stderr(&output);
    assert!(
        !text.chars().any(|c| c.is_control() && c != '\n'),
        "{text:?}"
    );
}

#[test]
fn invalid_utf8_is_reported_without_a_token_dump() {
    let output = forgecc(&["--dump=tokens", "tests/ui/lex/invalid_utf8.forge"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let text = stderr(&output);
    assert!(
        text.starts_with("error[E0100]: source file is not valid UTF-8"),
        "{text}"
    );
    assert!(
        text.contains("tests/ui/lex/invalid_utf8.forge:2:9"),
        "{text}"
    );
}

#[test]
fn empty_file_dumps_only_end_of_file() {
    let output = forgecc(&["--dump=tokens", "tests/ui/lex/empty.forge"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "1:1       0..0          Eof          \"\"\n"
    );
}

#[test]
fn double_dash_ends_options() {
    let output = forgecc(&["--dump=tokens", "--", "tests/ui/lex/empty.forge"]);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn missing_file_is_an_io_error_with_exit_code_2() {
    let output = forgecc(&["--dump=tokens", "tests/ui/lex/no_such_file.forge"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        stderr(&output).starts_with("error: cannot read `tests/ui/lex/no_such_file.forge`"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn usage_errors_exit_with_2_and_print_usage() {
    let cases: [(&[&str], &str); 5] = [
        (&[], "error: missing input file"),
        (&["examples/primes.forge"], "error: nothing to do"),
        (
            &["--dump=ast", "examples/primes.forge"],
            "error: unknown dump kind `ast`",
        ),
        (&["--frobnicate"], "error: unknown option `--frobnicate`"),
        (
            &["--dump=tokens", "a.forge", "b.forge"],
            "error: expected exactly one input file",
        ),
    ];
    for (args, message) in cases {
        let output = forgecc(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let text = stderr(&output);
        assert!(text.starts_with(message), "{args:?}: {text}");
        assert!(text.contains("Usage: forgecc"), "{args:?}");
    }
}

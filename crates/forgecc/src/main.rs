//! The `forgecc` command-line interface.
//!
//! Exit codes: `0` success, `1` the input has errors, `2` usage or I/O error.

use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use forge_base::SourceMap;
use forge_diag::{Diagnostic, RenderOptions, error_count, render_all, render_summary};

const USAGE: &str = "\
Usage: forgecc [OPTIONS] <FILE>

Options:
  --dump=tokens   Print the tokens of FILE, one per line
  -h, --help      Print this help
  -V, --version   Print the version

ForgeCC is under construction: only the lexer exists so far. The parser
arrives in milestone M2.

Diagnostics go to stderr, in colour when stderr is a terminal and NO_COLOR
is not set.
";

/// Exit status for usage and I/O errors.
const EXIT_USAGE: u8 = 2;

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    DumpTokens(PathBuf),
}

fn main() -> ExitCode {
    match parse_args(std::env::args_os().skip(1)) {
        Ok(Command::Help) => {
            write_stdout(USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            write_stdout(&format!("forgecc {}\n", forgecc::VERSION));
            ExitCode::SUCCESS
        }
        Ok(Command::DumpTokens(path)) => dump_tokens(&path),
        Err(message) => {
            write_stderr(&format!("error: {message}\n\n{USAGE}"));
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut dump: Option<String> = None;
    let mut file: Option<PathBuf> = None;
    let mut options_ended = false;

    for arg in args {
        if !options_ended {
            if let Some(text) = arg.to_str() {
                match text {
                    "-h" | "--help" => return Ok(Command::Help),
                    "-V" | "--version" => return Ok(Command::Version),
                    "--" => {
                        options_ended = true;
                        continue;
                    }
                    "--dump" => return Err("`--dump` needs a value, as in `--dump=tokens`".into()),
                    _ => {}
                }
                if let Some(kind) = text.strip_prefix("--dump=") {
                    if dump.is_some() {
                        return Err("`--dump` was given more than once".into());
                    }
                    dump = Some(kind.to_owned());
                    continue;
                }
                if text.starts_with('-') && text != "-" {
                    return Err(format!("unknown option `{text}`"));
                }
            }
        }
        if file.is_some() {
            return Err("expected exactly one input file".into());
        }
        file = Some(PathBuf::from(arg));
    }

    let file = file.ok_or("missing input file")?;
    match dump.as_deref() {
        Some("tokens") => Ok(Command::DumpTokens(file)),
        Some(other) => Err(format!(
            "unknown dump kind `{other}`; only `tokens` exists so far (`ast` arrives with the parser in M2)"
        )),
        None => Err("nothing to do: this version only supports `--dump=tokens`".into()),
    }
}

fn dump_tokens(path: &Path) -> ExitCode {
    let mut sources = SourceMap::new();
    let loaded = match forgecc::load_file(&mut sources, path) {
        Ok(loaded) => loaded,
        Err(error) => {
            write_stderr(&format!("error: {error}\n"));
            return ExitCode::from(EXIT_USAGE);
        }
    };

    // A file that is not valid UTF-8 is not lexed: its text was repaired
    // only so the error can be displayed.
    let mut diagnostics = loaded.diagnostics;
    if diagnostics.is_empty() {
        let (dump, lex_diagnostics) = forgecc::dump_tokens(sources.file(loaded.file));
        write_stdout(&dump);
        diagnostics = lex_diagnostics;
    }
    report(&sources, &diagnostics)
}

/// Prints diagnostics and a summary to stderr and picks the exit code.
fn report(sources: &SourceMap, diagnostics: &[Diagnostic]) -> ExitCode {
    if diagnostics.is_empty() {
        return ExitCode::SUCCESS;
    }
    let options = RenderOptions {
        color: use_color(),
        ..RenderOptions::default()
    };
    let errors = error_count(diagnostics);
    let mut text = render_all(diagnostics, sources, &options);
    if let Some(summary) = render_summary(errors, &options) {
        text.push('\n');
        text.push_str(&summary);
    }
    write_stderr(&text);
    if errors > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn use_color() -> bool {
    io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
}

/// Writes to stdout, ignoring errors such as a closed pipe
/// (`forgecc --dump=tokens big.forge | head`).
fn write_stdout(text: &str) {
    let mut stdout = io::stdout().lock();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}

fn write_stderr(text: &str) {
    let _ = io::stderr().lock().write_all(text.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().map(OsString::from))
    }

    #[test]
    fn dump_tokens_command() {
        assert_eq!(
            parse(&["--dump=tokens", "a.forge"]),
            Ok(Command::DumpTokens("a.forge".into()))
        );
        assert_eq!(
            parse(&["a.forge", "--dump=tokens"]),
            Ok(Command::DumpTokens("a.forge".into()))
        );
    }

    #[test]
    fn help_and_version_win_over_everything_else() {
        assert_eq!(parse(&["--dump=tokens", "-h"]), Ok(Command::Help));
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["-V"]), Ok(Command::Version));
        assert_eq!(parse(&["--version", "x"]), Ok(Command::Version));
    }

    #[test]
    fn double_dash_allows_file_names_starting_with_a_dash() {
        assert_eq!(
            parse(&["--dump=tokens", "--", "-odd.forge"]),
            Ok(Command::DumpTokens("-odd.forge".into()))
        );
    }

    #[test]
    fn usage_errors() {
        let cases: [(&[&str], &str); 7] = [
            (&[], "missing input file"),
            (&["--dump=tokens"], "missing input file"),
            (&["a.forge"], "nothing to do"),
            (&["--dump=ast", "a.forge"], "unknown dump kind `ast`"),
            (&["--dump", "tokens", "a.forge"], "needs a value"),
            (
                &["--frobnicate", "a.forge"],
                "unknown option `--frobnicate`",
            ),
            (
                &["--dump=tokens", "a.forge", "b.forge"],
                "exactly one input file",
            ),
        ];
        for (args, expected) in cases {
            let error = parse(args).unwrap_err();
            assert!(error.contains(expected), "{args:?}: {error}");
        }
        assert!(
            parse(&["--dump=tokens", "--dump=tokens", "a"])
                .unwrap_err()
                .contains("more than once")
        );
    }
}

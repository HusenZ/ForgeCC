//! The ForgeCC compiler driver.
//!
//! The driver connects the compiler stages and is the only place that knows
//! their order. In M1 it loads a source file and produces a token dump; later
//! milestones add parsing (M2), name resolution (M3), type checking (M4) and
//! running (M5).
//!
//! The driver never prints. It returns text and diagnostics, and the
//! `forgecc` binary decides what goes to stdout and stderr.

use std::fmt::{self, Write as _};
use std::path::Path;

use forge_base::{FileId, SourceError, SourceFile, SourceMap};
use forge_diag::{Diagnostic, DiagnosticCode};
use forge_syntax::{Token, lex};

/// The version of ForgeCC.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A file added to a [`SourceMap`], with any problem found while reading it.
#[derive(Debug)]
pub struct Loaded {
    /// The file's ID in the source map.
    pub file: FileId,
    /// `E0100` if the file was not valid UTF-8, otherwise empty. A file with
    /// diagnostics here must not be lexed: its text has been repaired only so
    /// that the error can be shown.
    pub diagnostics: Vec<Diagnostic>,
}

/// Why a file could not be loaded at all.
#[derive(Debug)]
pub enum LoadError {
    /// The file could not be read.
    Io {
        /// The path as given.
        path: String,
        /// The underlying error.
        error: std::io::Error,
    },
    /// The file could not be added to the source map.
    Source(SourceError),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io { path, error } => write!(f, "cannot read `{path}`: {error}"),
            LoadError::Source(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for LoadError {}

impl From<SourceError> for LoadError {
    fn from(error: SourceError) -> LoadError {
        LoadError::Source(error)
    }
}

/// Adds raw file contents to `sources` under the display name `name`.
///
/// Valid UTF-8 is added as is. Invalid UTF-8 is added with each bad sequence
/// replaced by U+FFFD so that it can be displayed, and the first bad sequence
/// is reported as `E0100`.
pub fn add_source(
    sources: &mut SourceMap,
    name: &str,
    bytes: Vec<u8>,
) -> Result<Loaded, SourceError> {
    let error = match String::from_utf8(bytes) {
        Ok(text) => {
            let file = sources.add(name, text)?;
            return Ok(Loaded {
                file,
                diagnostics: Vec::new(),
            });
        }
        Err(error) => error,
    };

    let bytes = error.as_bytes();
    let valid = error.utf8_error().valid_up_to();
    let bad_len = error
        .utf8_error()
        .error_len()
        .unwrap_or(bytes.len() - valid);
    let bad_bytes: Vec<String> = bytes[valid..valid + bad_len]
        .iter()
        .map(|byte| format!("0x{byte:02X}"))
        .collect();

    // Everything before `valid` is unchanged by the lossy conversion, so the
    // first replacement character starts exactly at `valid`.
    let text = String::from_utf8_lossy(bytes).into_owned();
    let file = sources.add(name, text)?;
    let span = sources
        .file(file)
        .span(valid..valid + char::REPLACEMENT_CHARACTER.len_utf8());
    let diagnostic = Diagnostic::error(
        DiagnosticCode::InvalidUtf8,
        "source file is not valid UTF-8",
        span,
    )
    .with_primary_label(format!("invalid byte sequence {}", bad_bytes.join(" ")))
    .with_note("ForgeCC source files must be encoded as UTF-8");
    Ok(Loaded {
        file,
        diagnostics: vec![diagnostic],
    })
}

/// Reads a file from disk and adds it to `sources`. The path, as given, is
/// used as the display name.
pub fn load_file(sources: &mut SourceMap, path: &Path) -> Result<Loaded, LoadError> {
    let name = path.display().to_string();
    let bytes = std::fs::read(path).map_err(|error| LoadError::Io {
        path: name.clone(),
        error,
    })?;
    Ok(add_source(sources, &name, bytes)?)
}

/// Lexes `file` and formats its tokens with [`format_tokens`]. Returns the
/// dump and the lexer's diagnostics.
pub fn dump_tokens(file: &SourceFile) -> (String, Vec<Diagnostic>) {
    let output = lex(file);
    (format_tokens(file, &output.tokens), output.diagnostics)
}

/// Formats tokens one per line: `line:column`, byte range, kind and text.
///
/// ```text
/// 1:1       0..2          KwFn         "fn"
/// 1:4       3..7          Ident        "main"
/// ```
///
/// Columns count characters. The text is printed with Rust string escapes,
/// so control characters and quotes are unambiguous.
pub fn format_tokens(file: &SourceFile, tokens: &[Token]) -> String {
    let mut out = String::new();
    for token in tokens {
        let at = file.line_col(token.span.lo());
        let position = format!("{}:{}", at.line, at.col);
        let range = format!("{}..{}", token.span.lo(), token.span.hi());
        let kind = format!("{:?}", token.kind);
        let text = token.text(file);
        // Writing to a String cannot fail.
        let _ = writeln!(out, "{position:<9} {range:<13} {kind:<12} {text:?}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_utf8_is_added_unchanged() {
        let mut sources = SourceMap::new();
        let loaded = add_source(&mut sources, "ok.forge", b"fn main() {}".to_vec()).unwrap();
        assert!(loaded.diagnostics.is_empty());
        assert_eq!(sources.file(loaded.file).text(), "fn main() {}");
    }

    #[test]
    fn invalid_utf8_is_reported_at_the_first_bad_byte() {
        let mut sources = SourceMap::new();
        let bytes = b"let x = 1;\nlet y = \xFF\xFE;\n".to_vec();
        let loaded = add_source(&mut sources, "bad.forge", bytes).unwrap();
        assert_eq!(loaded.diagnostics.len(), 1);
        let diagnostic = &loaded.diagnostics[0];
        assert_eq!(diagnostic.code, DiagnosticCode::InvalidUtf8);
        assert_eq!(diagnostic.primary.message, "invalid byte sequence 0xFF");
        let file = sources.file(loaded.file);
        let at = file.line_col(diagnostic.primary.span.lo());
        assert_eq!((at.line, at.col), (2, 9));
        assert_eq!(file.slice(diagnostic.primary.span), Some("\u{FFFD}"));
    }

    #[test]
    fn truncated_multibyte_sequence_at_end_of_file() {
        let mut sources = SourceMap::new();
        // The first two bytes of a three-byte sequence.
        let loaded = add_source(&mut sources, "cut.forge", b"x \xE5\x90".to_vec()).unwrap();
        let diagnostic = &loaded.diagnostics[0];
        assert_eq!(
            diagnostic.primary.message,
            "invalid byte sequence 0xE5 0x90"
        );
        assert_eq!(sources.file(loaded.file).text(), "x \u{FFFD}");
    }

    #[test]
    fn missing_file_is_an_io_error() {
        let mut sources = SourceMap::new();
        let error = load_file(&mut sources, Path::new("does/not/exist.forge")).unwrap_err();
        assert!(matches!(error, LoadError::Io { .. }));
        assert!(
            error
                .to_string()
                .starts_with("cannot read `does/not/exist.forge`")
        );
        assert!(sources.is_empty());
    }

    #[test]
    fn token_dump_format() {
        let mut sources = SourceMap::new();
        let id = sources.add("t.forge", "fn main\n@").unwrap();
        let (dump, diagnostics) = dump_tokens(sources.file(id));
        assert_eq!(
            dump,
            "\
1:1       0..2          KwFn         \"fn\"
1:4       3..7          Ident        \"main\"
2:1       8..9          Error        \"@\"
2:2       9..9          Eof          \"\"
"
        );
        assert_eq!(diagnostics.len(), 1);
    }
}

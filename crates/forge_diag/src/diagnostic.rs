//! The structured diagnostic type.

use forge_base::Span;

use crate::code::DiagnosticCode;

/// How serious a diagnostic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// The program is invalid; compilation cannot succeed.
    Error,
    /// Suspicious but valid code. ForgeCC reports no warnings yet.
    Warning,
    /// Information that is not a problem in itself.
    Note,
}

impl Severity {
    /// The lowercase name used in rendered output, such as `"error"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }
}

/// A marked source range with an optional message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// The marked source range.
    pub span: Span,
    /// Text printed next to the markers. May be empty.
    pub message: String,
}

impl Label {
    /// Creates a label.
    pub fn new(span: Span, message: impl Into<String>) -> Label {
        Label {
            span,
            message: message.into(),
        }
    }
}

/// One problem found in a program.
///
/// Every diagnostic has a code, a one-line message and a primary label that
/// says where the problem is. Secondary labels point at related places (for
/// example a declaration), notes explain, and help lines suggest a fix.
///
/// Build one with [`Diagnostic::error`] and the `with_*` methods:
///
/// ```
/// use forge_base::SourceMap;
/// use forge_diag::{Diagnostic, DiagnosticCode};
///
/// let mut sources = SourceMap::new();
/// let file = sources.add("demo.forge", "a & b").unwrap();
/// let amp = sources.file(file).span(2..3);
/// let diagnostic = Diagnostic::error(
///     DiagnosticCode::UnexpectedCharacter,
///     "unexpected character `&`",
///     amp,
/// )
/// .with_help("use `&&` for logical and");
/// assert!(diagnostic.is_error());
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// How serious the problem is.
    pub severity: Severity,
    /// The stable code identifying the kind of problem.
    pub code: DiagnosticCode,
    /// A one-line summary, such as "unexpected character `@`".
    pub message: String,
    /// Where the problem is.
    pub primary: Label,
    /// Related locations.
    pub secondary: Vec<Label>,
    /// Explanations, printed as `= note: ...`.
    pub notes: Vec<String>,
    /// Suggested fixes, printed as `= help: ...`.
    pub help: Vec<String>,
}

impl Diagnostic {
    /// Creates a diagnostic with an unlabelled primary span.
    pub fn new(
        severity: Severity,
        code: DiagnosticCode,
        message: impl Into<String>,
        span: Span,
    ) -> Diagnostic {
        Diagnostic {
            severity,
            code,
            message: message.into(),
            primary: Label::new(span, ""),
            secondary: Vec::new(),
            notes: Vec::new(),
            help: Vec::new(),
        }
    }

    /// Creates an error.
    pub fn error(code: DiagnosticCode, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::new(Severity::Error, code, message, span)
    }

    /// Creates a warning.
    pub fn warning(code: DiagnosticCode, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::new(Severity::Warning, code, message, span)
    }

    /// Sets the message printed next to the primary span.
    #[must_use]
    pub fn with_primary_label(mut self, message: impl Into<String>) -> Diagnostic {
        self.primary.message = message.into();
        self
    }

    /// Adds a secondary label.
    #[must_use]
    pub fn with_secondary(mut self, span: Span, message: impl Into<String>) -> Diagnostic {
        self.secondary.push(Label::new(span, message));
        self
    }

    /// Adds a note.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Diagnostic {
        self.notes.push(note.into());
        self
    }

    /// Adds a help line.
    #[must_use]
    pub fn with_help(mut self, help: impl Into<String>) -> Diagnostic {
        self.help.push(help.into());
        self
    }

    /// Whether this diagnostic is an error.
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

/// Counts the errors among `diagnostics`, ignoring warnings and notes.
pub fn error_count(diagnostics: &[Diagnostic]) -> usize {
    diagnostics.iter().filter(|d| d.is_error()).count()
}

#[cfg(test)]
mod tests {
    use forge_base::FileId;

    use super::*;

    fn span(lo: u32, hi: u32) -> Span {
        Span::new(FileId::from_raw(0), lo, hi)
    }

    #[test]
    fn builder_fills_every_field() {
        let d = Diagnostic::error(DiagnosticCode::UnexpectedCharacter, "bad", span(1, 2))
            .with_primary_label("here")
            .with_secondary(span(5, 6), "related")
            .with_note("a note")
            .with_help("a fix");
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.code, DiagnosticCode::UnexpectedCharacter);
        assert_eq!(d.message, "bad");
        assert_eq!(d.primary, Label::new(span(1, 2), "here"));
        assert_eq!(d.secondary, [Label::new(span(5, 6), "related")]);
        assert_eq!(d.notes, ["a note"]);
        assert_eq!(d.help, ["a fix"]);
    }

    #[test]
    fn primary_label_starts_empty() {
        let d = Diagnostic::error(DiagnosticCode::LeadingZeros, "m", span(0, 1));
        assert!(d.primary.message.is_empty());
        assert!(d.secondary.is_empty() && d.notes.is_empty() && d.help.is_empty());
    }

    #[test]
    fn error_count_ignores_warnings() {
        let diagnostics = [
            Diagnostic::error(DiagnosticCode::UnexpectedCharacter, "a", span(0, 1)),
            Diagnostic::warning(DiagnosticCode::UnexpectedCharacter, "b", span(0, 1)),
            Diagnostic::error(DiagnosticCode::LeadingZeros, "c", span(0, 1)),
        ];
        assert_eq!(error_count(&diagnostics), 2);
        assert!(!diagnostics[1].is_error());
        assert_eq!(error_count(&[]), 0);
    }

    #[test]
    fn severity_names() {
        assert_eq!(Severity::Error.as_str(), "error");
        assert_eq!(Severity::Warning.as_str(), "warning");
        assert_eq!(Severity::Note.as_str(), "note");
    }
}

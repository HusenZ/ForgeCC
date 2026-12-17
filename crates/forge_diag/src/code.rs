//! Stable diagnostic codes.

use std::fmt;

/// The compiler stage a diagnostic code belongs to.
///
/// Each stage owns a range of codes: `E01xx` lexical, `E02xx` syntax,
/// `E03xx` name resolution, `E04xx` types and `R0xxx` runtime errors. Only
/// the lexical range is populated so far; the others are reserved for the
/// milestones that implement those stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    /// Reading source text and splitting it into tokens (`E01xx`, M1).
    Lexical,
    /// Parsing tokens into a syntax tree (`E02xx`, M2).
    Syntax,
    /// Name and scope resolution (`E03xx`, M3).
    Resolution,
    /// Type checking (`E04xx`, M4).
    Type,
    /// Errors raised while running a program (`R0xxx`, M5).
    Runtime,
}

/// A stable identifier for one kind of diagnostic, such as `E0101`.
///
/// Tests match on codes and lines rather than message wording, so messages
/// can be improved without breaking tests. A published code is never reused
/// or renumbered; new codes go at the end of their stage's range, and every
/// code must be listed in [`DiagnosticCode::ALL`] and covered by a UI test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagnosticCode {
    /// `E0100`: the source file is not valid UTF-8.
    InvalidUtf8,
    /// `E0101`: a character that cannot start any token, such as `@`.
    UnexpectedCharacter,
    /// `E0102`: an identifier containing non-ASCII characters, such as `café`.
    NonAsciiIdentifier,
    /// `E0103`: a malformed integer literal, such as `123abc` or `0x1F`.
    InvalidIntegerLiteral,
    /// `E0104`: an integer literal greater than 9223372036854775808.
    IntegerLiteralTooLarge,
    /// `E0105`: an integer literal with leading zeros, such as `007`.
    LeadingZeros,
}

impl DiagnosticCode {
    /// Every code, in ascending order.
    pub const ALL: &'static [DiagnosticCode] = &[
        DiagnosticCode::InvalidUtf8,
        DiagnosticCode::UnexpectedCharacter,
        DiagnosticCode::NonAsciiIdentifier,
        DiagnosticCode::InvalidIntegerLiteral,
        DiagnosticCode::IntegerLiteralTooLarge,
        DiagnosticCode::LeadingZeros,
    ];

    /// The code as printed, such as `"E0101"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            DiagnosticCode::InvalidUtf8 => "E0100",
            DiagnosticCode::UnexpectedCharacter => "E0101",
            DiagnosticCode::NonAsciiIdentifier => "E0102",
            DiagnosticCode::InvalidIntegerLiteral => "E0103",
            DiagnosticCode::IntegerLiteralTooLarge => "E0104",
            DiagnosticCode::LeadingZeros => "E0105",
        }
    }

    /// The stage that reports this code.
    pub const fn stage(self) -> Stage {
        match self {
            DiagnosticCode::InvalidUtf8
            | DiagnosticCode::UnexpectedCharacter
            | DiagnosticCode::NonAsciiIdentifier
            | DiagnosticCode::InvalidIntegerLiteral
            | DiagnosticCode::IntegerLiteralTooLarge
            | DiagnosticCode::LeadingZeros => Stage::Lexical,
        }
    }

    /// A short, stable description of what the code means, for documentation.
    pub const fn title(self) -> &'static str {
        match self {
            DiagnosticCode::InvalidUtf8 => "source file is not valid UTF-8",
            DiagnosticCode::UnexpectedCharacter => "unexpected character",
            DiagnosticCode::NonAsciiIdentifier => "identifier contains non-ASCII characters",
            DiagnosticCode::InvalidIntegerLiteral => "malformed integer literal",
            DiagnosticCode::IntegerLiteralTooLarge => "integer literal is too large",
            DiagnosticCode::LeadingZeros => "integer literal has leading zeros",
        }
    }

    /// Parses a printed code such as `"E0101"`.
    pub fn parse(text: &str) -> Option<DiagnosticCode> {
        DiagnosticCode::ALL
            .iter()
            .copied()
            .find(|code| code.as_str() == text)
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fails to compile when a variant is added without updating this match,
    /// and fails at run time if the variant is missing from `ALL`.
    #[test]
    fn all_lists_every_variant() {
        for code in DiagnosticCode::ALL {
            match code {
                DiagnosticCode::InvalidUtf8
                | DiagnosticCode::UnexpectedCharacter
                | DiagnosticCode::NonAsciiIdentifier
                | DiagnosticCode::InvalidIntegerLiteral
                | DiagnosticCode::IntegerLiteralTooLarge
                | DiagnosticCode::LeadingZeros => {}
            }
        }
        let variants = [
            DiagnosticCode::InvalidUtf8,
            DiagnosticCode::UnexpectedCharacter,
            DiagnosticCode::NonAsciiIdentifier,
            DiagnosticCode::InvalidIntegerLiteral,
            DiagnosticCode::IntegerLiteralTooLarge,
            DiagnosticCode::LeadingZeros,
        ];
        for variant in variants {
            assert!(
                DiagnosticCode::ALL.contains(&variant),
                "{variant:?} missing from ALL"
            );
        }
        assert_eq!(DiagnosticCode::ALL.len(), variants.len());
    }

    #[test]
    fn codes_are_unique_sorted_and_well_formed() {
        let strings: Vec<&str> = DiagnosticCode::ALL.iter().map(|c| c.as_str()).collect();
        let mut sorted = strings.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            strings, sorted,
            "codes must be unique and listed in ascending order"
        );
        for code in DiagnosticCode::ALL {
            let text = code.as_str();
            assert_eq!(text.len(), 5, "{text}");
            assert!(text.starts_with('E') || text.starts_with('R'), "{text}");
            assert!(text[1..].bytes().all(|b| b.is_ascii_digit()), "{text}");
            assert!(!code.title().is_empty());
        }
    }

    #[test]
    fn codes_sit_in_their_stage_range() {
        for code in DiagnosticCode::ALL {
            let prefix = match code.stage() {
                Stage::Lexical => "E01",
                Stage::Syntax => "E02",
                Stage::Resolution => "E03",
                Stage::Type => "E04",
                Stage::Runtime => "R0",
            };
            assert!(
                code.as_str().starts_with(prefix),
                "{code} is outside {prefix}xx"
            );
        }
    }

    #[test]
    fn parse_round_trips() {
        for &code in DiagnosticCode::ALL {
            assert_eq!(DiagnosticCode::parse(code.as_str()), Some(code));
            assert_eq!(code.to_string(), code.as_str());
        }
        assert_eq!(DiagnosticCode::parse("E9999"), None);
        assert_eq!(DiagnosticCode::parse("e0101"), None);
        assert_eq!(DiagnosticCode::parse(""), None);
    }
}

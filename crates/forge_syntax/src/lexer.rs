//! The hand-written ForgeCC lexer.
//!
//! It implements the lexical grammar in `docs/spec.md` §4. It scans one
//! character at a time with maximal munch (the longest token wins, so `==` is
//! one token and `===` is `==` then `=`), and never stops on bad input:
//!
//! - every byte of the source belongs to exactly one token, trivia included;
//! - malformed input becomes a [`TokenKind::Error`] token whose span equals
//!   the primary span of exactly one `E01xx` diagnostic;
//! - the token list always ends with exactly one [`TokenKind::Eof`].

use forge_base::{SourceFile, Span};
use forge_diag::{Diagnostic, DiagnosticCode, escape_for_display, is_invisible};

use crate::token::{Token, TokenKind};

/// The largest magnitude an integer literal may have: 2^63.
///
/// `int` ranges from -2^63 to 2^63 - 1. The lexer accepts the literal
/// `9223372036854775808` so that the minimum value can be written as
/// `-9223372036854775808`; the type checker (M4) rejects it anywhere other
/// than directly after a unary minus.
pub const MAX_INT_LITERAL: u64 = 1 << 63;

/// Source text longer than this many characters is shortened when quoted in
/// a diagnostic message.
const MAX_QUOTED_CHARS: usize = 32;

/// The byte order mark, accepted (as whitespace) only at the start of a file.
const BYTE_ORDER_MARK: char = '\u{FEFF}';

/// The result of lexing one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LexOutput {
    /// The tokens in source order, ending with exactly one
    /// [`TokenKind::Eof`].
    pub tokens: Vec<Token>,
    /// Lexical diagnostics (`E01xx`) in source order, one per
    /// [`TokenKind::Error`] token.
    pub diagnostics: Vec<Diagnostic>,
}

/// Lexes a file into the tokens the parser needs: trivia (whitespace and
/// comments) is dropped.
pub fn lex(file: &SourceFile) -> LexOutput {
    let mut output = lex_with_trivia(file);
    output.tokens.retain(|token| !token.kind.is_trivia());
    output
}

/// Lexes a file, keeping whitespace and comment tokens.
///
/// The spans of the returned tokens are contiguous and cover the whole file,
/// so concatenating their text reproduces the source exactly.
pub fn lex_with_trivia(file: &SourceFile) -> LexOutput {
    let mut lexer = Lexer::new(file);
    let mut tokens = Vec::new();
    loop {
        let token = lexer.next_token();
        tokens.push(token);
        if token.kind == TokenKind::Eof {
            break;
        }
    }
    LexOutput {
        tokens,
        diagnostics: lexer.into_diagnostics(),
    }
}

/// Decodes the text of an integer literal.
///
/// Returns `Some(value)` exactly when the lexer would produce a
/// [`TokenKind::IntLit`] token for `text`: one or more ASCII digits, no
/// leading zeros, and a value of at most [`MAX_INT_LITERAL`].
pub fn parse_int_literal(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if text.len() > 1 && text.starts_with('0') {
        return None;
    }
    decimal_value(text).filter(|&value| value <= MAX_INT_LITERAL)
}

/// The value of a string of ASCII digits, or `None` if it overflows `u64`.
fn decimal_value(digits: &str) -> Option<u64> {
    digits.bytes().try_fold(0u64, |value, digit| {
        value.checked_mul(10)?.checked_add(u64::from(digit - b'0'))
    })
}

/// A lexer over one source file.
///
/// Most callers want [`lex`]. Use a `Lexer` directly to pull tokens one at a
/// time; it yields trivia tokens too.
#[derive(Debug)]
pub struct Lexer<'src> {
    file: &'src SourceFile,
    src: &'src str,
    pos: usize,
    diagnostics: Vec<Diagnostic>,
}

impl<'src> Lexer<'src> {
    /// Creates a lexer positioned at the start of `file`.
    pub fn new(file: &'src SourceFile) -> Lexer<'src> {
        Lexer {
            file,
            src: file.text(),
            pos: 0,
            diagnostics: Vec::new(),
        }
    }

    /// Scans and returns the next token, including trivia.
    ///
    /// At the end of the file this returns a [`TokenKind::Eof`] token, and
    /// keeps returning it if called again.
    pub fn next_token(&mut self) -> Token {
        let start = self.pos;
        let kind = match self.peek() {
            None => TokenKind::Eof,
            Some(first) => {
                self.bump(first);
                self.scan(first, start)
            }
        };
        Token::new(kind, self.span_from(start))
    }

    /// The diagnostics reported so far.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Consumes the lexer and returns its diagnostics.
    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }

    /// Scans the rest of a token whose first character, `first`, has already
    /// been consumed.
    fn scan(&mut self, first: char, start: usize) -> TokenKind {
        match first {
            ' ' | '\t' | '\n' | '\r' => {
                self.eat_while(is_forge_whitespace);
                TokenKind::Whitespace
            }
            BYTE_ORDER_MARK if start == 0 => TokenKind::Whitespace,
            '/' => {
                if self.eat('/') {
                    self.eat_comment_body();
                    TokenKind::LineComment
                } else {
                    TokenKind::Slash
                }
            }
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '{' => TokenKind::LBrace,
            '}' => TokenKind::RBrace,
            ',' => TokenKind::Comma,
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semi,
            '+' => TokenKind::Plus,
            '*' => TokenKind::Star,
            '%' => TokenKind::Percent,
            '-' => self.either('>', TokenKind::Arrow, TokenKind::Minus),
            '=' => self.either('=', TokenKind::EqEq, TokenKind::Eq),
            '!' => self.either('=', TokenKind::BangEq, TokenKind::Bang),
            '<' => self.either('=', TokenKind::Le, TokenKind::Lt),
            '>' => self.either('=', TokenKind::Ge, TokenKind::Gt),
            '&' => {
                if self.eat('&') {
                    TokenKind::AndAnd
                } else {
                    self.lone_operator(start, '&')
                }
            }
            '|' => {
                if self.eat('|') {
                    TokenKind::OrOr
                } else {
                    self.lone_operator(start, '|')
                }
            }
            '0'..='9' => self.number(start),
            c if is_ident_start(c) => self.ident_or_keyword(start),
            _ => self.unexpected(start),
        }
    }

    /// Consumes the rest of a `//` comment. The comment stops before `\n` or
    /// before the `\r` of `\r\n`; a lone `\r` is part of the comment.
    fn eat_comment_body(&mut self) {
        while let Some(c) = self.peek() {
            if c == '\n' || (c == '\r' && self.peek_second() == Some('\n')) {
                break;
            }
            self.bump(c);
        }
    }

    fn number(&mut self, start: usize) -> TokenKind {
        self.eat_while(|c| c.is_ascii_digit());
        let digits_end = self.pos;

        // Letters, `_` or other word characters glued to the digits make the
        // whole run one malformed literal, so `123abc` is a single error
        // rather than `123` followed by the identifier `abc`.
        if self.peek().is_some_and(is_ident_continue) {
            self.eat_while(is_ident_continue);
            let text = &self.src[start..self.pos];
            let suffix = &self.src[digits_end..self.pos];
            let diagnostic = Diagnostic::error(
                DiagnosticCode::InvalidIntegerLiteral,
                format!("invalid integer literal `{}`", quote(text)),
                self.span_from(start),
            )
            .with_help(invalid_literal_help(text, suffix));
            return self.report(diagnostic);
        }

        let text = &self.src[start..digits_end];
        if text.len() > 1 && text.starts_with('0') {
            let trimmed = text.trim_start_matches('0');
            let suggestion = if trimmed.is_empty() { "0" } else { trimmed };
            let diagnostic = Diagnostic::error(
                DiagnosticCode::LeadingZeros,
                format!("integer literal `{}` has leading zeros", quote(text)),
                self.span_from(start),
            )
            .with_note("leading zeros are not allowed, because other languages read them as octal")
            .with_help(format!("write `{}`", quote(suggestion)));
            return self.report(diagnostic);
        }

        if parse_int_literal(text).is_none() {
            let diagnostic = Diagnostic::error(
                DiagnosticCode::IntegerLiteralTooLarge,
                format!("integer literal `{}` is too large", quote(text)),
                self.span_from(start),
            )
            .with_note("`int` values range from -9223372036854775808 to 9223372036854775807");
            return self.report(diagnostic);
        }

        TokenKind::IntLit
    }

    fn ident_or_keyword(&mut self, start: usize) -> TokenKind {
        self.eat_while(is_ident_continue);
        let text = &self.src[start..self.pos];
        if let Some(bad) = text.chars().find(|c| !c.is_ascii()) {
            let diagnostic = Diagnostic::error(
                DiagnosticCode::NonAsciiIdentifier,
                format!(
                    "identifier `{}` contains the non-ASCII character `{}`",
                    quote(text),
                    escape_for_display(bad.encode_utf8(&mut [0; 4]))
                ),
                self.span_from(start),
            )
            .with_help("identifiers may contain only ASCII letters, digits and `_`");
            return self.report(diagnostic);
        }
        TokenKind::keyword(text).unwrap_or(TokenKind::Ident)
    }

    /// Reports a single `&` or `|`, which are not operators in ForgeCC.
    fn lone_operator(&mut self, start: usize, c: char) -> TokenKind {
        let (doubled, meaning) = if c == '&' {
            ("&&", "logical and")
        } else {
            ("||", "logical or")
        };
        let diagnostic = Diagnostic::error(
            DiagnosticCode::UnexpectedCharacter,
            format!("unexpected character `{c}`"),
            self.span_from(start),
        )
        .with_help(format!(
            "use `{doubled}` for {meaning}; ForgeCC has no bitwise operators"
        ));
        self.report(diagnostic)
    }

    /// Reports a run of characters that cannot start any token. Adjacent
    /// unexpected characters are grouped into one token and one diagnostic.
    fn unexpected(&mut self, start: usize) -> TokenKind {
        self.eat_while(|c| !can_start_token(c));
        let text = &self.src[start..self.pos];
        let noun = if text.chars().nth(1).is_some() {
            "characters"
        } else {
            "character"
        };
        let mut diagnostic = Diagnostic::error(
            DiagnosticCode::UnexpectedCharacter,
            format!("unexpected {noun} `{}`", quote(text)),
            self.span_from(start),
        );
        if let Some(help) = unexpected_help(text) {
            diagnostic = diagnostic.with_help(help);
        }
        self.report(diagnostic)
    }

    fn report(&mut self, diagnostic: Diagnostic) -> TokenKind {
        self.diagnostics.push(diagnostic);
        TokenKind::Error
    }

    fn span_from(&self, start: usize) -> Span {
        self.file.span(start..self.pos)
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_second(&self) -> Option<char> {
        let mut chars = self.src[self.pos..].chars();
        chars.next();
        chars.next()
    }

    fn bump(&mut self, c: char) {
        self.pos += c.len_utf8();
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.bump(expected);
            true
        } else {
            false
        }
    }

    /// Consumes `next` if it follows, returning `long`; otherwise `short`.
    fn either(&mut self, next: char, long: TokenKind, short: TokenKind) -> TokenKind {
        if self.eat(next) { long } else { short }
    }

    fn eat_while(&mut self, predicate: impl Fn(char) -> bool) {
        while let Some(c) = self.peek() {
            if !predicate(c) {
                break;
            }
            self.bump(c);
        }
    }
}

/// ForgeCC whitespace: space, tab, line feed and carriage return.
fn is_forge_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// Whether `c` starts a word. Non-ASCII letters start a word too, so that
/// `café` is reported as one bad identifier instead of `caf` plus an
/// unexpected `é`.
fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || (!c.is_ascii() && c.is_alphabetic())
}

/// Whether `c` continues a word (see [`is_ident_start`]).
fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || (!c.is_ascii() && c.is_alphanumeric())
}

/// Whether `c` can begin some token. Everything else is unexpected.
fn can_start_token(c: char) -> bool {
    is_forge_whitespace(c)
        || is_ident_start(c)
        || c.is_ascii_digit()
        || matches!(
            c,
            '(' | ')'
                | '{'
                | '}'
                | ','
                | ':'
                | ';'
                | '+'
                | '-'
                | '*'
                | '/'
                | '%'
                | '='
                | '!'
                | '<'
                | '>'
                | '&'
                | '|'
        )
}

fn invalid_literal_help(text: &str, suffix: &str) -> &'static str {
    let prefix = text.get(..2).map(str::to_ascii_lowercase);
    if matches!(prefix.as_deref(), Some("0x" | "0b" | "0o")) {
        "only decimal integer literals are supported"
    } else if suffix.contains('_') {
        "digit separators (`_`) are not supported in integer literals"
    } else {
        "integer literals may contain only the digits `0`-`9`; separate a number from a name with a space or an operator"
    }
}

fn unexpected_help(text: &str) -> Option<String> {
    for c in text.chars() {
        if c == '"' || c == '\'' {
            return Some("ForgeCC has no string or character literals".to_owned());
        }
        if c == '.' {
            return Some("ForgeCC has no floating-point numbers and no `.` operator".to_owned());
        }
        if c.is_whitespace() {
            return Some(format!(
                "U+{:04X} is a whitespace character ForgeCC does not accept; use a space, tab or newline",
                u32::from(c)
            ));
        }
        if is_invisible(c) {
            return Some(format!(
                "U+{:04X} is an invisible formatting character; delete it",
                u32::from(c)
            ));
        }
    }
    None
}

/// Prepares source text for quoting in a message: shortened if long, and
/// with control and invisible characters escaped.
fn quote(text: &str) -> String {
    match text.char_indices().nth(MAX_QUOTED_CHARS) {
        None => escape_for_display(text),
        Some((cut, _)) => format!("{}...", escape_for_display(&text[..cut])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_value_detects_overflow() {
        assert_eq!(decimal_value("0"), Some(0));
        assert_eq!(decimal_value("18446744073709551615"), Some(u64::MAX));
        assert_eq!(decimal_value("18446744073709551616"), None);
        assert_eq!(decimal_value(&"9".repeat(500)), None);
    }

    #[test]
    fn quote_shortens_and_escapes() {
        assert_eq!(quote("abc"), "abc");
        assert_eq!(quote("a\u{0}"), "a\\u{0}");
        let long = "x".repeat(100);
        assert_eq!(quote(&long), format!("{}...", "x".repeat(MAX_QUOTED_CHARS)));
        let wide = "é".repeat(40);
        assert_eq!(quote(&wide), format!("{}...", "é".repeat(MAX_QUOTED_CHARS)));
    }

    #[test]
    fn token_start_classification() {
        for c in ['a', 'Z', '_', '0', '(', '&', '|', ' ', '\n', 'é', '名'] {
            assert!(can_start_token(c), "{c:?}");
        }
        for c in ['@', '#', '.', '"', '\u{0}', '\u{FEFF}', '\u{A0}', '🦀', '١'] {
            assert!(!can_start_token(c), "{c:?}");
        }
    }
}

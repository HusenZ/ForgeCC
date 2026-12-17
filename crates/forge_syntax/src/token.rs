//! Token types.

use std::fmt;

use forge_base::{SourceFile, Span};

/// The kind of a token.
///
/// Tokens carry no value of their own: the text of an identifier or literal
/// is read from the source through the token's span (see [`Token::text`]),
/// and integer values are decoded with
/// [`parse_int_literal`](crate::parse_int_literal).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TokenKind {
    /// A name such as `main` or `_count`: ASCII letters, digits and `_`,
    /// not starting with a digit and not a keyword.
    Ident,
    /// A decimal integer literal such as `42`. Always well formed and at most
    /// [`MAX_INT_LITERAL`](crate::MAX_INT_LITERAL).
    IntLit,

    /// `fn`
    KwFn,
    /// `let`
    KwLet,
    /// `mut`
    KwMut,
    /// `if`
    KwIf,
    /// `else`
    KwElse,
    /// `while`
    KwWhile,
    /// `return`
    KwReturn,
    /// `true`
    KwTrue,
    /// `false`
    KwFalse,
    /// `int`, the 64-bit signed integer type
    KwInt,
    /// `bool`, the boolean type
    KwBool,

    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `,`
    Comma,
    /// `:`
    Colon,
    /// `;`
    Semi,
    /// `->`
    Arrow,

    /// `=`
    Eq,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// `==`
    EqEq,
    /// `!=`
    BangEq,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `&&`
    AndAnd,
    /// `||`
    OrOr,
    /// `!`
    Bang,

    /// Spaces, tabs, `\n` and `\r`, and a byte order mark at the very start
    /// of the file. Trivia: dropped by [`lex`](crate::lex).
    Whitespace,
    /// A `//` comment, up to but not including the line terminator.
    /// Trivia: dropped by [`lex`](crate::lex).
    LineComment,

    /// Malformed input. The lexer has already reported exactly one diagnostic
    /// whose primary span equals this token's span, so later stages must not
    /// report it again.
    Error,
    /// End of input: an empty span at the end of the file. Always the last
    /// token, and always present exactly once.
    Eof,
}

impl TokenKind {
    /// Every token kind, in declaration order.
    pub const ALL: &'static [TokenKind] = &[
        TokenKind::Ident,
        TokenKind::IntLit,
        TokenKind::KwFn,
        TokenKind::KwLet,
        TokenKind::KwMut,
        TokenKind::KwIf,
        TokenKind::KwElse,
        TokenKind::KwWhile,
        TokenKind::KwReturn,
        TokenKind::KwTrue,
        TokenKind::KwFalse,
        TokenKind::KwInt,
        TokenKind::KwBool,
        TokenKind::LParen,
        TokenKind::RParen,
        TokenKind::LBrace,
        TokenKind::RBrace,
        TokenKind::Comma,
        TokenKind::Colon,
        TokenKind::Semi,
        TokenKind::Arrow,
        TokenKind::Eq,
        TokenKind::Plus,
        TokenKind::Minus,
        TokenKind::Star,
        TokenKind::Slash,
        TokenKind::Percent,
        TokenKind::EqEq,
        TokenKind::BangEq,
        TokenKind::Lt,
        TokenKind::Le,
        TokenKind::Gt,
        TokenKind::Ge,
        TokenKind::AndAnd,
        TokenKind::OrOr,
        TokenKind::Bang,
        TokenKind::Whitespace,
        TokenKind::LineComment,
        TokenKind::Error,
        TokenKind::Eof,
    ];

    /// Maps a word to its keyword kind, or `None` if it is not a keyword.
    ///
    /// Keywords are case-sensitive: `Fn` and `IF` are identifiers.
    pub fn keyword(word: &str) -> Option<TokenKind> {
        let kind = match word {
            "fn" => TokenKind::KwFn,
            "let" => TokenKind::KwLet,
            "mut" => TokenKind::KwMut,
            "if" => TokenKind::KwIf,
            "else" => TokenKind::KwElse,
            "while" => TokenKind::KwWhile,
            "return" => TokenKind::KwReturn,
            "true" => TokenKind::KwTrue,
            "false" => TokenKind::KwFalse,
            "int" => TokenKind::KwInt,
            "bool" => TokenKind::KwBool,
            _ => return None,
        };
        Some(kind)
    }

    /// The exact source text of kinds that always look the same, such as
    /// `"fn"` or `"->"`. `None` for identifiers, literals, trivia, errors and
    /// end of file.
    pub const fn fixed_text(self) -> Option<&'static str> {
        let text = match self {
            TokenKind::KwFn => "fn",
            TokenKind::KwLet => "let",
            TokenKind::KwMut => "mut",
            TokenKind::KwIf => "if",
            TokenKind::KwElse => "else",
            TokenKind::KwWhile => "while",
            TokenKind::KwReturn => "return",
            TokenKind::KwTrue => "true",
            TokenKind::KwFalse => "false",
            TokenKind::KwInt => "int",
            TokenKind::KwBool => "bool",
            TokenKind::LParen => "(",
            TokenKind::RParen => ")",
            TokenKind::LBrace => "{",
            TokenKind::RBrace => "}",
            TokenKind::Comma => ",",
            TokenKind::Colon => ":",
            TokenKind::Semi => ";",
            TokenKind::Arrow => "->",
            TokenKind::Eq => "=",
            TokenKind::Plus => "+",
            TokenKind::Minus => "-",
            TokenKind::Star => "*",
            TokenKind::Slash => "/",
            TokenKind::Percent => "%",
            TokenKind::EqEq => "==",
            TokenKind::BangEq => "!=",
            TokenKind::Lt => "<",
            TokenKind::Le => "<=",
            TokenKind::Gt => ">",
            TokenKind::Ge => ">=",
            TokenKind::AndAnd => "&&",
            TokenKind::OrOr => "||",
            TokenKind::Bang => "!",
            TokenKind::Ident
            | TokenKind::IntLit
            | TokenKind::Whitespace
            | TokenKind::LineComment
            | TokenKind::Error
            | TokenKind::Eof => return None,
        };
        Some(text)
    }

    /// Whether this kind is trivia (whitespace or a comment) that carries no
    /// meaning for the parser.
    pub const fn is_trivia(self) -> bool {
        matches!(self, TokenKind::Whitespace | TokenKind::LineComment)
    }

    /// Whether this kind is a keyword, including the type names `int` and
    /// `bool`.
    pub const fn is_keyword(self) -> bool {
        matches!(
            self,
            TokenKind::KwFn
                | TokenKind::KwLet
                | TokenKind::KwMut
                | TokenKind::KwIf
                | TokenKind::KwElse
                | TokenKind::KwWhile
                | TokenKind::KwReturn
                | TokenKind::KwTrue
                | TokenKind::KwFalse
                | TokenKind::KwInt
                | TokenKind::KwBool
        )
    }

    /// A short description for messages such as "expected `;`, found
    /// identifier".
    pub const fn description(self) -> &'static str {
        match self {
            TokenKind::Ident => "identifier",
            TokenKind::IntLit => "integer literal",
            TokenKind::KwFn => "`fn`",
            TokenKind::KwLet => "`let`",
            TokenKind::KwMut => "`mut`",
            TokenKind::KwIf => "`if`",
            TokenKind::KwElse => "`else`",
            TokenKind::KwWhile => "`while`",
            TokenKind::KwReturn => "`return`",
            TokenKind::KwTrue => "`true`",
            TokenKind::KwFalse => "`false`",
            TokenKind::KwInt => "`int`",
            TokenKind::KwBool => "`bool`",
            TokenKind::LParen => "`(`",
            TokenKind::RParen => "`)`",
            TokenKind::LBrace => "`{`",
            TokenKind::RBrace => "`}`",
            TokenKind::Comma => "`,`",
            TokenKind::Colon => "`:`",
            TokenKind::Semi => "`;`",
            TokenKind::Arrow => "`->`",
            TokenKind::Eq => "`=`",
            TokenKind::Plus => "`+`",
            TokenKind::Minus => "`-`",
            TokenKind::Star => "`*`",
            TokenKind::Slash => "`/`",
            TokenKind::Percent => "`%`",
            TokenKind::EqEq => "`==`",
            TokenKind::BangEq => "`!=`",
            TokenKind::Lt => "`<`",
            TokenKind::Le => "`<=`",
            TokenKind::Gt => "`>`",
            TokenKind::Ge => "`>=`",
            TokenKind::AndAnd => "`&&`",
            TokenKind::OrOr => "`||`",
            TokenKind::Bang => "`!`",
            TokenKind::Whitespace => "whitespace",
            TokenKind::LineComment => "comment",
            TokenKind::Error => "invalid token",
            TokenKind::Eof => "end of file",
        }
    }
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// A token: a kind and the span of source text it covers.
///
/// Tokens are 16 bytes and `Copy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Token {
    /// What kind of token this is.
    pub kind: TokenKind,
    /// The bytes of source text it covers. Empty only for [`TokenKind::Eof`].
    pub span: Span,
}

impl Token {
    /// Creates a token.
    pub const fn new(kind: TokenKind, span: Span) -> Token {
        Token { kind, span }
    }

    /// The source text of this token, or `""` if the span does not belong to
    /// `file`.
    pub fn text<'src>(&self, file: &'src SourceFile) -> &'src str {
        file.slice(self.span).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fails to compile when a kind is added without updating this match, and
    /// fails at run time if that kind is missing from `ALL`.
    #[test]
    fn all_lists_every_kind_once() {
        let mut seen = std::collections::BTreeSet::new();
        for &kind in TokenKind::ALL {
            assert!(seen.insert(kind), "{kind:?} listed twice");
            match kind {
                TokenKind::Ident
                | TokenKind::IntLit
                | TokenKind::KwFn
                | TokenKind::KwLet
                | TokenKind::KwMut
                | TokenKind::KwIf
                | TokenKind::KwElse
                | TokenKind::KwWhile
                | TokenKind::KwReturn
                | TokenKind::KwTrue
                | TokenKind::KwFalse
                | TokenKind::KwInt
                | TokenKind::KwBool
                | TokenKind::LParen
                | TokenKind::RParen
                | TokenKind::LBrace
                | TokenKind::RBrace
                | TokenKind::Comma
                | TokenKind::Colon
                | TokenKind::Semi
                | TokenKind::Arrow
                | TokenKind::Eq
                | TokenKind::Plus
                | TokenKind::Minus
                | TokenKind::Star
                | TokenKind::Slash
                | TokenKind::Percent
                | TokenKind::EqEq
                | TokenKind::BangEq
                | TokenKind::Lt
                | TokenKind::Le
                | TokenKind::Gt
                | TokenKind::Ge
                | TokenKind::AndAnd
                | TokenKind::OrOr
                | TokenKind::Bang
                | TokenKind::Whitespace
                | TokenKind::LineComment
                | TokenKind::Error
                | TokenKind::Eof => {}
            }
        }
        // 2 names/literals + 11 keywords + 8 punctuation + 15 operators
        // + 2 trivia + error + end of file.
        assert_eq!(TokenKind::ALL.len(), 40);
    }

    #[test]
    fn keywords_round_trip_through_fixed_text() {
        let keywords: Vec<TokenKind> = TokenKind::ALL
            .iter()
            .copied()
            .filter(|k| k.is_keyword())
            .collect();
        assert_eq!(keywords.len(), 11);
        for kind in keywords {
            let text = kind.fixed_text().unwrap();
            assert_eq!(TokenKind::keyword(text), Some(kind));
        }
    }

    #[test]
    fn keyword_lookup_is_exact_and_case_sensitive() {
        for word in [
            "Fn", "IF", "True", "INT", "Bool", "fnx", "lets", "", "print", "main",
        ] {
            assert_eq!(TokenKind::keyword(word), None, "{word}");
        }
    }

    #[test]
    fn only_variable_kinds_lack_fixed_text() {
        for &kind in TokenKind::ALL {
            let variable = matches!(
                kind,
                TokenKind::Ident
                    | TokenKind::IntLit
                    | TokenKind::Whitespace
                    | TokenKind::LineComment
                    | TokenKind::Error
                    | TokenKind::Eof
            );
            assert_eq!(kind.fixed_text().is_none(), variable, "{kind:?}");
        }
    }

    #[test]
    fn descriptions_for_messages() {
        assert_eq!(TokenKind::KwFn.to_string(), "`fn`");
        assert_eq!(TokenKind::Arrow.to_string(), "`->`");
        assert_eq!(TokenKind::Ident.to_string(), "identifier");
        assert_eq!(TokenKind::IntLit.to_string(), "integer literal");
        assert_eq!(TokenKind::Eof.to_string(), "end of file");
        for &kind in TokenKind::ALL {
            if let Some(text) = kind.fixed_text() {
                assert_eq!(kind.description(), format!("`{text}`"));
            }
        }
    }

    #[test]
    fn trivia_kinds() {
        let trivia: Vec<TokenKind> = TokenKind::ALL
            .iter()
            .copied()
            .filter(|k| k.is_trivia())
            .collect();
        assert_eq!(trivia, [TokenKind::Whitespace, TokenKind::LineComment]);
    }
}

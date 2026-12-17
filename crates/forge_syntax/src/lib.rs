//! Syntax for ForgeCC: currently the lexer (milestone M1).
//!
//! [`lex`] turns a [`SourceFile`](forge_base::SourceFile) into [`Token`]s and
//! lexical diagnostics (`E01xx`). It never fails and never panics: malformed
//! input becomes a [`TokenKind::Error`] token with exactly one diagnostic, and
//! lexing carries on after it.
//!
//! ```
//! use forge_base::SourceMap;
//! use forge_syntax::{TokenKind, lex};
//!
//! let mut sources = SourceMap::new();
//! let file = sources.add("demo.forge", "let x = 42;").unwrap();
//! let output = lex(sources.file(file));
//! let kinds: Vec<TokenKind> = output.tokens.iter().map(|t| t.kind).collect();
//! assert_eq!(
//!     kinds,
//!     [
//!         TokenKind::KwLet,
//!         TokenKind::Ident,
//!         TokenKind::Eq,
//!         TokenKind::IntLit,
//!         TokenKind::Semi,
//!         TokenKind::Eof,
//!     ]
//! );
//! assert!(output.diagnostics.is_empty());
//! ```
//!
//! The lexer is independent of parsing: it knows nothing about grammar, and
//! the parser (M2) consumes only its output.

mod lexer;
mod token;

pub use lexer::{LexOutput, Lexer, MAX_INT_LITERAL, lex, lex_with_trivia, parse_int_literal};
pub use token::{Token, TokenKind};

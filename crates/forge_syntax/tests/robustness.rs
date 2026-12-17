//! No-panic and invariant tests for the lexer.
//!
//! Every input here, valid or not, must lex without panicking and must
//! satisfy the invariants in [`check_invariants`]. Inputs come from three
//! places: every prefix of every `.forge` file in the repository (truncated
//! programs), seeded pseudo-random strings, and hand-picked pathological
//! cases.

use std::fs;
use std::path::{Path, PathBuf};

use forge_base::SourceMap;
use forge_diag::{RenderOptions, Stage, render};
use forge_syntax::{LexOutput, TokenKind, lex, lex_with_trivia, parse_int_literal};

/// Lexes `src` and checks every invariant the lexer promises.
fn check_invariants(src: &str) -> LexOutput {
    let mut sources = SourceMap::new();
    let id = sources.add("fuzz.forge", src).unwrap();
    let file = sources.file(id);
    let full = lex_with_trivia(file);

    // Lexing is deterministic.
    assert_eq!(full, lex_with_trivia(file), "{src:?}");

    // Tokens are contiguous, cover the whole source and end with one Eof.
    let mut next = 0;
    for (index, token) in full.tokens.iter().enumerate() {
        let range = token.span.range();
        assert_eq!(
            range.start, next,
            "gap or overlap before {token:?} in {src:?}"
        );
        assert!(src.is_char_boundary(range.start) && src.is_char_boundary(range.end));
        let is_last = index + 1 == full.tokens.len();
        assert_eq!(
            token.kind == TokenKind::Eof,
            is_last,
            "Eof must be last and unique: {src:?}"
        );
        assert_eq!(range.is_empty(), is_last, "only Eof may be empty: {src:?}");
        next = range.end;
    }
    assert_eq!(next, src.len());

    // Each kind of token has the text it claims to have.
    for token in &full.tokens {
        let text = &src[token.span.range()];
        match token.kind {
            TokenKind::Ident => {
                assert!(
                    text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                    "{text:?}"
                );
                assert!(!text.as_bytes()[0].is_ascii_digit(), "{text:?}");
                assert_eq!(TokenKind::keyword(text), None, "{text:?}");
            }
            TokenKind::IntLit => assert!(parse_int_literal(text).is_some(), "{text:?}"),
            TokenKind::LineComment => assert!(text.starts_with("//") && !text.contains('\n')),
            TokenKind::Whitespace => assert!(
                text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
                    || (token.span.lo() == 0 && text == "\u{FEFF}"),
                "{text:?}"
            ),
            kind => {
                if let Some(fixed) = kind.fixed_text() {
                    assert_eq!(text, fixed);
                }
            }
        }
    }

    // Every error token has exactly one lexical diagnostic with the same
    // span, in order, and there are no other diagnostics.
    let error_spans: Vec<_> = full
        .tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Error)
        .map(|t| t.span)
        .collect();
    let diagnostic_spans: Vec<_> = full.diagnostics.iter().map(|d| d.primary.span).collect();
    assert_eq!(error_spans, diagnostic_spans, "{src:?}");
    for diagnostic in &full.diagnostics {
        assert_eq!(diagnostic.code.stage(), Stage::Lexical);
        assert_ne!(
            diagnostic.code.as_str(),
            "E0100",
            "the lexer never reports invalid UTF-8"
        );
        assert!(diagnostic.is_error());
        assert!(
            !diagnostic.message.chars().any(char::is_control),
            "{:?}",
            diagnostic.message
        );

        // Rendering never panics and never emits control characters other
        // than newlines.
        let rendered = render(diagnostic, &sources, &RenderOptions::default());
        assert!(rendered.starts_with("error[E01"), "{rendered}");
        assert!(
            !rendered.chars().any(|c| c.is_control() && c != '\n'),
            "{rendered:?}"
        );
    }

    // `lex` is `lex_with_trivia` without trivia.
    let parser_view = lex(file);
    let expected: Vec<_> = full
        .tokens
        .iter()
        .copied()
        .filter(|t| !t.kind.is_trivia())
        .collect();
    assert_eq!(parser_view.tokens, expected);
    assert_eq!(parser_view.diagnostics, full.diagnostics);
    full
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn forge_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            forge_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "forge") {
            out.push(path);
        }
    }
}

#[test]
fn every_prefix_of_every_repository_program() {
    let root = workspace_root();
    let mut files = Vec::new();
    forge_files(&root.join("examples"), &mut files);
    forge_files(&root.join("tests"), &mut files);
    assert!(
        files.len() >= 15,
        "expected the example and test programs, found {}",
        files.len()
    );

    for path in files {
        let bytes = fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for (end, _) in text
            .char_indices()
            .chain(std::iter::once((text.len(), ' ')))
        {
            check_invariants(&text[..end]);
        }
    }
}

/// A small deterministic xorshift generator, so failures are reproducible
/// without a random-number crate.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Fragments that exercise every lexer path: tokens, near-tokens, bad
/// characters, multi-byte characters and literal edge cases.
const FRAGMENTS: &[&str] = &[
    "fn",
    "let",
    "mut",
    "if",
    "else",
    "while",
    "return",
    "true",
    "false",
    "int",
    "bool",
    "x",
    "_a1",
    "main",
    "0",
    "7",
    "007",
    "42",
    "9223372036854775807",
    "9223372036854775808",
    "9223372036854775809",
    "123abc",
    "1_0",
    "0x1F",
    "(",
    ")",
    "{",
    "}",
    ",",
    ":",
    ";",
    "->",
    "-",
    ">",
    "=",
    "==",
    "!",
    "!=",
    "<",
    "<=",
    ">=",
    "&",
    "&&",
    "|",
    "||",
    "+",
    "*",
    "/",
    "//",
    "%",
    " ",
    "\t",
    "\n",
    "\r",
    "\r\n",
    "@",
    "#",
    ".",
    "\"",
    "\\",
    "\u{0}",
    "\u{1b}",
    "\u{b}",
    "é",
    "名",
    "🦀",
    "\u{200B}",
    "\u{202E}",
    "\u{A0}",
    "\u{FEFF}",
    "\u{FFFD}",
    "١",
    "Ⅷ",
];

#[test]
fn random_fragment_soup() {
    let mut rng = Rng(0x5EED_F0E6_EC0C_0001);
    for _ in 0..4000 {
        let mut src = String::new();
        for _ in 0..rng.below(40) {
            src.push_str(FRAGMENTS[rng.below(FRAGMENTS.len())]);
        }
        check_invariants(&src);
    }
}

#[test]
fn random_bytes_after_lossy_decoding() {
    let mut rng = Rng(0xB17E_5B17_E5B1_7E5B);
    for _ in 0..2000 {
        let bytes: Vec<u8> = (0..rng.below(64)).map(|_| rng.next() as u8).collect();
        check_invariants(&String::from_utf8_lossy(&bytes));
    }
}

#[test]
fn random_ascii() {
    let mut rng = Rng(0xA5C1_1A5C_11A5_C11A);
    for _ in 0..2000 {
        let src: String = (0..rng.below(64))
            .map(|_| char::from(rng.below(128) as u8))
            .collect();
        check_invariants(&src);
    }
}

#[test]
fn pathological_inputs() {
    let deep_parens = "(".repeat(200_000);
    let output = check_invariants(&deep_parens);
    assert_eq!(output.tokens.len(), 200_001);

    let huge_literal = "9".repeat(200_000);
    assert_eq!(check_invariants(&huge_literal).diagnostics.len(), 1);

    let garbage = "@".repeat(200_000);
    assert_eq!(check_invariants(&garbage).diagnostics.len(), 1);

    let long_bad_identifier = "é".repeat(100_000);
    assert_eq!(check_invariants(&long_bad_identifier).diagnostics.len(), 1);

    let long_identifier = "a".repeat(200_000);
    assert_eq!(check_invariants(&long_identifier).diagnostics.len(), 0);

    let many_comments = "// comment\n".repeat(50_000);
    assert_eq!(check_invariants(&many_comments).diagnostics.len(), 0);

    let nul_bytes = "\u{0}".repeat(10_000);
    assert_eq!(check_invariants(&nul_bytes).diagnostics.len(), 1);

    let errors_on_one_line = "@ ".repeat(1_000);
    assert_eq!(
        check_invariants(&errors_on_one_line).diagnostics.len(),
        1_000
    );

    let errors_on_many_lines = "@\n".repeat(10_000);
    assert_eq!(
        check_invariants(&errors_on_many_lines).diagnostics.len(),
        10_000
    );

    let carriage_returns = "\r".repeat(10_000) + "x";
    assert_eq!(check_invariants(&carriage_returns).diagnostics.len(), 0);
}

//! Behavioural tests for the lexer's public API.
//!
//! Each test states exactly which tokens, spans and diagnostic codes a piece
//! of source must produce.

use forge_base::SourceMap;
use forge_diag::{Diagnostic, DiagnosticCode};
use forge_syntax::{
    LexOutput, Lexer, MAX_INT_LITERAL, Token, TokenKind, lex, lex_with_trivia, parse_int_literal,
};

use DiagnosticCode::{
    IntegerLiteralTooLarge, InvalidIntegerLiteral, LeadingZeros, NonAsciiIdentifier,
    UnexpectedCharacter,
};
use TokenKind::*;

fn with_file<T>(src: &str, f: impl FnOnce(&forge_base::SourceFile) -> T) -> T {
    let mut sources = SourceMap::new();
    let id = sources
        .add("test.forge", src)
        .expect("test sources are small");
    f(sources.file(id))
}

fn lex_str(src: &str) -> LexOutput {
    with_file(src, lex)
}

fn lex_trivia_str(src: &str) -> LexOutput {
    with_file(src, lex_with_trivia)
}

/// Token kinds without the final `Eof`, which is checked to be present.
fn kinds(src: &str) -> Vec<TokenKind> {
    let output = lex_str(src);
    let (last, rest) = output.tokens.split_last().expect("at least Eof");
    assert_eq!(last.kind, Eof, "{src:?} must end with Eof");
    rest.iter().map(|t| t.kind).collect()
}

/// `(kind, text)` pairs without the final `Eof`.
fn tokens(src: &str) -> Vec<(TokenKind, String)> {
    let output = lex_str(src);
    output.tokens[..output.tokens.len() - 1]
        .iter()
        .map(|t| (t.kind, src[t.span.range()].to_owned()))
        .collect()
}

fn codes(src: &str) -> Vec<DiagnosticCode> {
    lex_str(src).diagnostics.iter().map(|d| d.code).collect()
}

/// Lexes `src`, asserts that it has no diagnostics and returns its kinds.
fn clean(src: &str) -> Vec<TokenKind> {
    let output = lex_str(src);
    assert!(
        output.diagnostics.is_empty(),
        "{src:?}: {:#?}",
        output.diagnostics
    );
    kinds(src)
}

/// Asserts that `src` is exactly one error token covering all of it, with one
/// diagnostic of `code`, and returns that diagnostic.
fn single_error(src: &str, code: DiagnosticCode) -> Diagnostic {
    let output = lex_str(src);
    assert_eq!(
        output.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        [Error, Eof],
        "{src:?}"
    );
    assert_eq!(output.tokens[0].span.range(), 0..src.len(), "{src:?}");
    assert_eq!(
        output.diagnostics.len(),
        1,
        "{src:?}: {:#?}",
        output.diagnostics
    );
    let diagnostic = output.diagnostics.into_iter().next().unwrap();
    assert_eq!(diagnostic.code, code, "{src:?}");
    assert_eq!(diagnostic.primary.span, output.tokens[0].span, "{src:?}");
    diagnostic
}

// ---------------------------------------------------------------------------
// Every token category

fn sample(kind: TokenKind) -> &'static str {
    match kind {
        Ident => "name",
        IntLit => "42",
        Whitespace => " \t\r\n",
        LineComment => "// note",
        Error => "@",
        Eof => "",
        other => other.fixed_text().expect("all other kinds have fixed text"),
    }
}

#[test]
fn every_token_kind_is_produced_from_its_sample() {
    for &kind in TokenKind::ALL {
        let src = sample(kind);
        let output = lex_trivia_str(src);
        let first = output.tokens[0];
        assert_eq!(first.kind, kind, "sample {src:?}");
        assert_eq!(first.span.range(), 0..src.len(), "sample {src:?}");
        let expected_diagnostics = usize::from(kind == Error);
        assert_eq!(
            output.diagnostics.len(),
            expected_diagnostics,
            "sample {src:?}"
        );
    }
}

#[test]
fn every_fixed_text_lexes_to_its_own_kind() {
    for &kind in TokenKind::ALL {
        if let Some(text) = kind.fixed_text() {
            assert_eq!(clean(text), [kind], "{text:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// Keywords and identifiers

#[test]
fn keywords() {
    assert_eq!(
        clean("fn let mut if else while return true false int bool"),
        [
            KwFn, KwLet, KwMut, KwIf, KwElse, KwWhile, KwReturn, KwTrue, KwFalse, KwInt, KwBool
        ]
    );
}

#[test]
fn words_that_only_resemble_keywords_are_identifiers() {
    for word in [
        "fnx",
        "_fn",
        "fn_",
        "fn1",
        "iff",
        "if1",
        "elsewhere",
        "lets",
        "mutable",
        "returns",
        "whiles",
        "truex",
        "false_",
        "integer",
        "int_",
        "int64",
        "boolean",
        "bool2",
    ] {
        assert_eq!(tokens(word), [(Ident, word.to_owned())], "{word}");
    }
}

#[test]
fn keywords_are_case_sensitive() {
    for word in [
        "Fn", "FN", "Let", "IF", "Else", "WHILE", "Return", "True", "FALSE", "Int", "BOOL",
    ] {
        assert_eq!(clean(word), [Ident], "{word}");
    }
}

#[test]
fn built_in_function_names_are_identifiers() {
    assert_eq!(clean("print assert main"), [Ident, Ident, Ident]);
}

#[test]
fn identifier_shapes() {
    let long = "a".repeat(10_000);
    for word in [
        "_",
        "__",
        "_x1",
        "a",
        "Z9_z",
        "camelCase",
        "snake_case_2",
        long.as_str(),
    ] {
        assert_eq!(tokens(word), [(Ident, word.to_owned())]);
    }
}

#[test]
fn identifiers_cannot_start_with_a_digit() {
    // `9lives` is a malformed integer literal, not an identifier.
    single_error("9lives", InvalidIntegerLiteral);
}

#[test]
fn keywords_next_to_punctuation() {
    assert_eq!(clean("fn("), [KwFn, LParen]);
    assert_eq!(clean("if(x)"), [KwIf, LParen, Ident, RParen]);
    assert_eq!(clean("return;"), [KwReturn, Semi]);
    assert_eq!(
        clean("x:int,y:bool"),
        [Ident, Colon, KwInt, Comma, Ident, Colon, KwBool]
    );
    assert_eq!(clean("}else{"), [RBrace, KwElse, LBrace]);
}

// ---------------------------------------------------------------------------
// Integer literals

#[test]
fn integer_literals_in_range() {
    let cases = [
        ("0", 0),
        ("7", 7),
        ("10", 10),
        ("42", 42),
        ("100", 100),
        ("9223372036854775807", i64::MAX.unsigned_abs()),
        ("9223372036854775808", MAX_INT_LITERAL),
    ];
    for (text, value) in cases {
        assert_eq!(tokens(text), [(IntLit, text.to_owned())]);
        assert!(lex_str(text).diagnostics.is_empty(), "{text}");
        assert_eq!(parse_int_literal(text), Some(value), "{text}");
    }
    assert_eq!(MAX_INT_LITERAL, i64::MIN.unsigned_abs());
}

#[test]
fn negative_numbers_are_a_minus_then_a_literal() {
    assert_eq!(clean("-1"), [Minus, IntLit]);
    assert_eq!(clean("-9223372036854775808"), [Minus, IntLit]);
    assert_eq!(clean("- 1"), [Minus, IntLit]);
    assert_eq!(clean("1-1"), [IntLit, Minus, IntLit]);
}

#[test]
fn integer_literals_above_the_limit() {
    let huge = "9".repeat(1000);
    for text in [
        "9223372036854775809",
        "18446744073709551615",
        "18446744073709551616",
        "99999999999999999999999999999",
        huge.as_str(),
    ] {
        let diagnostic = single_error(text, IntegerLiteralTooLarge);
        assert!(diagnostic.notes[0].contains("9223372036854775807"));
        assert_eq!(parse_int_literal(text), None);
    }
}

#[test]
fn long_literals_are_shortened_in_messages() {
    let diagnostic = single_error(&"9".repeat(100_000), IntegerLiteralTooLarge);
    assert!(diagnostic.message.len() < 100, "{}", diagnostic.message);
    assert!(diagnostic.message.contains("..."));
}

#[test]
fn leading_zeros_are_rejected() {
    for (text, suggestion) in [("00", "0"), ("007", "7"), ("0000", "0"), ("0100", "100")] {
        let diagnostic = single_error(text, LeadingZeros);
        assert_eq!(diagnostic.help, [format!("write `{suggestion}`")], "{text}");
        assert_eq!(parse_int_literal(text), None);
    }
    assert_eq!(clean("0 10 100"), [IntLit, IntLit, IntLit]);
}

#[test]
fn leading_zeros_win_over_too_large() {
    single_error("0099999999999999999999", LeadingZeros);
}

#[test]
fn malformed_integer_literals_are_one_error_each() {
    let cases = [
        ("123abc", "digits"),
        ("9lives", "digits"),
        ("1e5", "digits"),
        ("1a2b", "digits"),
        ("12é", "digits"),
        ("1_000", "separators"),
        ("9_", "separators"),
        ("0x1F", "decimal"),
        ("0X1f", "decimal"),
        ("0b101", "decimal"),
        ("0o17", "decimal"),
    ];
    for (text, help) in cases {
        let diagnostic = single_error(text, InvalidIntegerLiteral);
        assert!(
            diagnostic.help[0].contains(help),
            "{text}: {:?}",
            diagnostic.help
        );
        assert!(diagnostic.message.contains(text), "{text}");
    }
}

#[test]
fn a_decimal_point_is_not_part_of_a_literal() {
    assert_eq!(kinds("1.5"), [IntLit, Error, IntLit]);
    assert_eq!(codes("1.5"), [UnexpectedCharacter]);
    assert!(lex_str("1.5").diagnostics[0].help[0].contains("floating-point"));
}

#[test]
fn parse_int_literal_rejects_anything_the_lexer_rejects() {
    for text in [
        "",
        "-1",
        "+1",
        " 1",
        "1 ",
        "1a",
        "007",
        "9223372036854775809",
        "١",
        "１",
    ] {
        assert_eq!(parse_int_literal(text), None, "{text:?}");
    }
}

// ---------------------------------------------------------------------------
// Operators and punctuation

#[test]
fn single_character_operators_and_punctuation() {
    assert_eq!(
        clean("+ - * / % = < > ! ( ) { } , : ;"),
        [
            Plus, Minus, Star, Slash, Percent, Eq, Lt, Gt, Bang, LParen, RParen, LBrace, RBrace,
            Comma, Colon, Semi
        ]
    );
}

#[test]
fn two_character_operators() {
    assert_eq!(
        clean("== != <= >= && || ->"),
        [EqEq, BangEq, Le, Ge, AndAnd, OrOr, Arrow]
    );
}

#[test]
fn the_longest_operator_wins() {
    let cases: [(&str, &[TokenKind]); 16] = [
        ("===", &[EqEq, Eq]),
        ("!==", &[BangEq, Eq]),
        ("<==", &[Le, Eq]),
        (">==", &[Ge, Eq]),
        ("->>", &[Arrow, Gt]),
        ("-->", &[Minus, Arrow]),
        ("=>", &[Eq, Gt]),
        ("<-", &[Lt, Minus]),
        ("<=>", &[Le, Gt]),
        ("!!", &[Bang, Bang]),
        ("&&&&", &[AndAnd, AndAnd]),
        ("||||", &[OrOr, OrOr]),
        ("1--1", &[IntLit, Minus, Minus, IntLit]),
        ("x->y", &[Ident, Arrow, Ident]),
        ("a/b", &[Ident, Slash, Ident]),
        ("a!=!b", &[Ident, BangEq, Bang, Ident]),
    ];
    for (src, expected) in cases {
        assert_eq!(clean(src), expected, "{src:?}");
    }
}

#[test]
fn operators_need_no_spaces() {
    assert_eq!(
        clean("if(a<=b&&!c){x=y-1;}"),
        [
            KwIf, LParen, Ident, Le, Ident, AndAnd, Bang, Ident, RParen, LBrace, Ident, Eq, Ident,
            Minus, IntLit, Semi, RBrace
        ]
    );
}

#[test]
fn single_ampersand_and_pipe_are_errors_with_a_hint() {
    let and = single_error("&", UnexpectedCharacter);
    assert!(and.help[0].contains("`&&`"), "{:?}", and.help);
    let or = single_error("|", UnexpectedCharacter);
    assert!(or.help[0].contains("`||`"), "{:?}", or.help);
}

#[test]
fn odd_runs_of_ampersands_and_pipes() {
    assert_eq!(kinds("&&&"), [AndAnd, Error]);
    assert_eq!(kinds("|||"), [OrOr, Error]);
    assert_eq!(codes("& &"), [UnexpectedCharacter, UnexpectedCharacter]);
    assert_eq!(kinds("a & b"), [Ident, Error, Ident]);
}

// ---------------------------------------------------------------------------
// Comments and whitespace

#[test]
fn comments_are_dropped_by_lex() {
    assert_eq!(clean("fn // let mut\nwhile"), [KwFn, KwWhile]);
    assert_eq!(clean("/// doc-style\n//// more\nx"), [Ident]);
}

#[test]
fn comment_tokens_with_trivia() {
    let output = lex_trivia_str("x // end");
    let summary: Vec<(TokenKind, std::ops::Range<usize>)> = output
        .tokens
        .iter()
        .map(|t| (t.kind, t.span.range()))
        .collect();
    assert_eq!(
        summary,
        [
            (Ident, 0..1),
            (Whitespace, 1..2),
            (LineComment, 2..8),
            (Eof, 8..8)
        ]
    );
}

#[test]
fn comments_stop_before_the_line_terminator() {
    let crlf = lex_trivia_str("// a\r\nb");
    assert_eq!(crlf.tokens[0].kind, LineComment);
    assert_eq!(crlf.tokens[0].span.range(), 0..4); // excludes "\r\n"
    assert_eq!(crlf.tokens[1].kind, Whitespace);
    assert_eq!(crlf.tokens[1].span.range(), 4..6);

    // A lone '\r' does not end a line, so it stays inside the comment.
    let lone_cr = lex_trivia_str("// a\rb");
    assert_eq!(lone_cr.tokens[0].span.range(), 0..6);
    assert_eq!(lone_cr.tokens[1].kind, Eof);
}

#[test]
fn single_slashes_are_division() {
    assert_eq!(clean("a / / b"), [Ident, Slash, Slash, Ident]);
    assert_eq!(clean("a//b"), [Ident]);
}

#[test]
fn comments_may_contain_anything_but_a_newline() {
    let src = "// café 名前 🦀 @#$ \"quotes\" 'x' \u{200B} \u{0} \u{1b}[31m 0x1F 007 &|\nx";
    assert_eq!(clean(src), [Ident]);
}

#[test]
fn whitespace_is_a_single_trivia_token() {
    assert_eq!(clean(" \t\r\n \t"), []);
    let output = lex_trivia_str(" \t\r\n \t");
    assert_eq!(output.tokens[0].kind, Whitespace);
    assert_eq!(output.tokens[0].span.range(), 0..6);
}

#[test]
fn other_ascii_whitespace_is_rejected() {
    for (src, escaped) in [("\u{b}", "\\u{b}"), ("\u{c}", "\\u{c}")] {
        let diagnostic = single_error(src, UnexpectedCharacter);
        assert!(
            diagnostic.message.contains(escaped),
            "{}",
            diagnostic.message
        );
        assert!(
            diagnostic.help[0].contains("whitespace"),
            "{:?}",
            diagnostic.help
        );
    }
}

#[test]
fn empty_whitespace_only_and_comment_only_files() {
    for src in ["", "   \n\t\r\n", "// just a comment", "// one\n// two\n"] {
        let output = lex_str(src);
        assert_eq!(output.tokens.len(), 1, "{src:?}");
        assert_eq!(output.tokens[0].kind, Eof);
        assert_eq!(output.tokens[0].span.range(), src.len()..src.len());
        assert!(output.diagnostics.is_empty());
    }
}

// ---------------------------------------------------------------------------
// UTF-8 handling

#[test]
fn non_ascii_identifiers_are_one_error_each() {
    for word in ["é", "café", "naïve_count", "名前", "x名", "Ünïcödé", "ⅷ"] {
        single_error(word, NonAsciiIdentifier);
    }
}

#[test]
fn non_ascii_identifier_message_names_the_character() {
    let diagnostic = single_error("café", NonAsciiIdentifier);
    assert_eq!(
        diagnostic.message,
        "identifier `café` contains the non-ASCII character `é`"
    );
    assert!(diagnostic.help[0].contains("ASCII"));
}

#[test]
fn symbols_and_emoji_are_unexpected_characters() {
    single_error("🦀", UnexpectedCharacter);
    assert_eq!(kinds("x🦀y"), [Ident, Error, Ident]);
    assert_eq!(kinds("a→b"), [Ident, Error, Ident]);
    // Non-ASCII digits are neither identifiers nor literals.
    single_error("١٢", UnexpectedCharacter);
    single_error("１２", UnexpectedCharacter);
}

#[test]
fn spans_of_non_ascii_tokens_are_byte_ranges_on_char_boundaries() {
    let output = lex_str("é + 🦀");
    let spans: Vec<std::ops::Range<usize>> = output.tokens.iter().map(|t| t.span.range()).collect();
    assert_eq!(spans, [0..2, 3..4, 5..9, 9..9]);
}

#[test]
fn invisible_characters_are_reported_and_escaped() {
    assert_eq!(kinds("a\u{200B}b"), [Ident, Error, Ident]);
    let diagnostic = &lex_str("a\u{200B}b").diagnostics[0];
    assert_eq!(diagnostic.message, "unexpected character `\\u{200b}`");
    assert!(
        diagnostic.help[0].contains("U+200B"),
        "{:?}",
        diagnostic.help
    );

    // A bidirectional override outside a comment.
    assert_eq!(codes("x\u{202E}y"), [UnexpectedCharacter]);
}

#[test]
fn unicode_whitespace_is_rejected() {
    assert_eq!(kinds("let\u{A0}x"), [KwLet, Error, Ident]);
    let diagnostic = &lex_str("let\u{A0}x").diagnostics[0];
    assert!(
        diagnostic.message.contains("\\u{a0}"),
        "{}",
        diagnostic.message
    );
    assert!(
        diagnostic.help[0].contains("U+00A0"),
        "{:?}",
        diagnostic.help
    );
}

#[test]
fn byte_order_mark_is_ignored_only_at_the_start() {
    let output = lex_str("\u{FEFF}fn");
    assert!(output.diagnostics.is_empty());
    assert_eq!(output.tokens[0].kind, KwFn);
    assert_eq!(output.tokens[0].span.range(), 3..5);
    assert_eq!(lex_trivia_str("\u{FEFF}fn").tokens[0].kind, Whitespace);

    assert_eq!(kinds("fn\u{FEFF}"), [KwFn, Error]);
    assert_eq!(codes("\u{FEFF}\u{FEFF}"), [UnexpectedCharacter]);
}

// ---------------------------------------------------------------------------
// Invalid characters

#[test]
fn each_unexpected_ascii_character() {
    for c in [
        '@', '#', '$', '~', '^', '?', '.', '[', ']', '"', '\'', '\\', '`',
    ] {
        let src = c.to_string();
        let diagnostic = single_error(&src, UnexpectedCharacter);
        assert_eq!(diagnostic.message, format!("unexpected character `{c}`"));
    }
}

#[test]
fn adjacent_unexpected_characters_are_grouped() {
    let diagnostic = single_error("@#$", UnexpectedCharacter);
    assert_eq!(diagnostic.message, "unexpected characters `@#$`");
    assert_eq!(codes("@ # $").len(), 3);
}

#[test]
fn control_characters_are_escaped_in_messages() {
    let diagnostic = single_error("\u{0}", UnexpectedCharacter);
    assert_eq!(diagnostic.message, "unexpected character `\\u{0}`");

    // A terminal escape sequence: ESC and '[' are unexpected, then `31m` is a
    // malformed literal. No raw ESC may reach a message.
    let output = lex_str("\u{1b}[31m");
    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        [UnexpectedCharacter, InvalidIntegerLiteral]
    );
    assert!(
        output
            .diagnostics
            .iter()
            .all(|d| !d.message.contains('\u{1b}'))
    );
}

#[test]
fn quotes_get_a_hint_about_strings() {
    assert_eq!(kinds("\"hi\""), [Error, Ident, Error]);
    let diagnostic = &lex_str("\"hi\"").diagnostics[0];
    assert!(
        diagnostic.help[0].contains("string"),
        "{:?}",
        diagnostic.help
    );
}

#[test]
fn lexing_continues_after_errors() {
    assert_eq!(kinds("@ fn # let"), [Error, KwFn, Error, KwLet]);
}

#[test]
fn several_diagnostics_in_source_order() {
    let src = "let @ = 0x1 + 007 & é;";
    let output = lex_str(src);
    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        [
            UnexpectedCharacter,
            InvalidIntegerLiteral,
            LeadingZeros,
            UnexpectedCharacter,
            NonAsciiIdentifier
        ]
    );
    let error_spans: Vec<_> = output
        .tokens
        .iter()
        .filter(|t| t.kind == Error)
        .map(|t| t.span)
        .collect();
    let diagnostic_spans: Vec<_> = output.diagnostics.iter().map(|d| d.primary.span).collect();
    assert_eq!(error_spans, diagnostic_spans);
    let texts: Vec<&str> = error_spans.iter().map(|s| &src[s.range()]).collect();
    assert_eq!(texts, ["@", "0x1", "007", "&", "é"]);
}

// ---------------------------------------------------------------------------
// Spans

#[test]
fn spans_and_positions_of_a_small_program() {
    let src = "fn main() {\n    let x = 42;\n}\n";
    let expected = [
        (KwFn, 0..2, (1, 1)),
        (Ident, 3..7, (1, 4)),
        (LParen, 7..8, (1, 8)),
        (RParen, 8..9, (1, 9)),
        (LBrace, 10..11, (1, 11)),
        (KwLet, 16..19, (2, 5)),
        (Ident, 20..21, (2, 9)),
        (Eq, 22..23, (2, 11)),
        (IntLit, 24..26, (2, 13)),
        (Semi, 26..27, (2, 15)),
        (RBrace, 28..29, (3, 1)),
        (Eof, 30..30, (4, 1)),
    ];
    with_file(src, |file| {
        let output = lex(file);
        assert_eq!(output.tokens.len(), expected.len());
        for (token, (kind, range, (line, col))) in output.tokens.iter().zip(expected) {
            assert_eq!(token.kind, kind);
            assert_eq!(token.span.range(), range, "{kind:?}");
            assert_eq!(token.span.file(), file.id());
            let at = file.line_col(token.span.lo());
            assert_eq!((at.line, at.col), (line, col), "{kind:?}");
        }
    });
}

#[test]
fn token_text_comes_from_the_source() {
    with_file("let answer = 42;", |file| {
        let texts: Vec<&str> = lex(file).tokens.iter().map(|t| t.text(file)).collect();
        assert_eq!(texts, ["let", "answer", "=", "42", ";", ""]);
    });
}

#[test]
fn trivia_tokens_cover_the_source_exactly() {
    let src = "fn f(a: int) -> int {\r\n\t// c\n  a @ 1 // done";
    let output = lex_trivia_str(src);
    let mut expected_start = 0;
    let mut rebuilt = String::new();
    for token in &output.tokens {
        assert_eq!(token.span.range().start, expected_start, "{token:?}");
        expected_start = token.span.range().end;
        rebuilt.push_str(&src[token.span.range()]);
    }
    assert_eq!(rebuilt, src);
    assert_eq!(expected_start, src.len());
}

#[test]
fn end_of_file_is_an_empty_span_at_the_end() {
    for src in ["", "x", "x\n", "é"] {
        let last: Token = *lex_str(src).tokens.last().unwrap();
        assert_eq!(last.kind, Eof);
        assert_eq!(last.span.range(), src.len()..src.len(), "{src:?}");
    }
}

#[test]
fn lexer_keeps_returning_eof() {
    with_file("x", |file| {
        let mut lexer = Lexer::new(file);
        assert_eq!(lexer.next_token().kind, Ident);
        let eof = lexer.next_token();
        assert_eq!(eof.kind, Eof);
        for _ in 0..3 {
            assert_eq!(lexer.next_token(), eof);
        }
        assert!(lexer.diagnostics().is_empty());
    });
}

#[test]
fn lexer_exposes_diagnostics_as_it_goes() {
    with_file("@ x", |file| {
        let mut lexer = Lexer::new(file);
        assert_eq!(lexer.next_token().kind, Error);
        assert_eq!(lexer.diagnostics().len(), 1);
        assert_eq!(lexer.into_diagnostics()[0].code, UnexpectedCharacter);
    });
}

// ---------------------------------------------------------------------------
// Truncated and malformed input

#[test]
fn truncated_input_lexes_whatever_is_there() {
    let cases: [(&str, &[TokenKind], &[DiagnosticCode]); 13] = [
        ("fn main(", &[KwFn, Ident, LParen], &[]),
        ("fn main() {", &[KwFn, Ident, LParen, RParen, LBrace], &[]),
        (
            "let x = 92233720368547758",
            &[KwLet, Ident, Eq, IntLit],
            &[],
        ),
        ("a -", &[Ident, Minus], &[]),
        ("a =", &[Ident, Eq], &[]),
        ("a !", &[Ident, Bang], &[]),
        ("a <", &[Ident, Lt], &[]),
        ("a /", &[Ident, Slash], &[]),
        ("a &", &[Ident, Error], &[UnexpectedCharacter]),
        ("// no newline", &[], &[]),
        ("caf\u{e9}", &[Error], &[NonAsciiIdentifier]),
        ("x = 007", &[Ident, Eq, Error], &[LeadingZeros]),
        ("x = 0x", &[Ident, Eq, Error], &[InvalidIntegerLiteral]),
    ];
    for (src, expected_kinds, expected_codes) in cases {
        assert_eq!(kinds(src), expected_kinds, "{src:?}");
        assert_eq!(codes(src), expected_codes, "{src:?}");
    }
}

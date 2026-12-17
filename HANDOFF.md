# ForgeCC Handoff: after M0 and M1

This document records the state of ForgeCC after M0 and M1 and the plan for
the next milestone (M2, the parser): what exists, how it fits together, the
rules the code follows, and the concrete next steps.

Related documents:

- [docs/spec.md](docs/spec.md): the language. §3–§4 are implemented; §5
  (syntax) is what M2 implements.
- [PLAN.md](PLAN.md): milestones and the checks every milestone must pass.

---

## 1. What M0 and M1 implement

**M0: foundations.**

- A Cargo workspace (edition 2024, resolver 3) with shared lint settings and
  no third-party dependencies.
- `forge_base`: source files, byte spans, line and column lookup, symbol
  interning.
- `forge_diag`: structured diagnostics with stable codes, severities and
  labels; a rustc-style terminal renderer with optional colour; helpers that
  make quoted source text safe to print.
- `docs/spec.md` (the whole Phase 1 language), `README.md`, `PLAN.md`, this
  file, `LICENSE` (MIT), `.gitignore`, `.gitattributes`.

**M1: lexer.**

- `forge_syntax`: a hand-written lexer producing tokens with spans, plus
  lexical diagnostics `E0100`–`E0105`. It handles UTF-8, never panics, and
  reports every lexical error in a file in one run.
- `forgecc`: a driver library (load a file, check UTF-8, lex, format a
  token dump) and the `forgecc` binary with `--dump=tokens`.
- Tests: unit tests in every crate, lexer behaviour tests, robustness tests
  (every prefix of every repository program, pseudo-random inputs,
  pathological sizes), golden UI tests and end-to-end CLI tests.

Nothing parses or runs programs yet.

## 2. Crate architecture

```
forge_base  ←  forge_diag  ←  forge_syntax  ←  forgecc (driver library + binary)
```

An arrow points at the crate that depends on the crate to its left.
Dependencies only point one way, so cycles are impossible.

| Crate | Responsibility | Depends on |
|---|---|---|
| `forge_base` | `SourceMap`, `SourceFile`, `FileId`, `Span`, `LineCol`, `Interner`, `Symbol` | nothing |
| `forge_diag` | `Diagnostic`, `Label`, `Severity`, `DiagnosticCode`, `Stage`, rendering, safe-display helpers | `forge_base` |
| `forge_syntax` | `Token`, `TokenKind`, `Lexer`, `lex`, `lex_with_trivia`, `parse_int_literal` (M2 adds the AST and parser here) | `forge_base`, `forge_diag` |
| `forgecc` | driver functions; the `forgecc` command-line interface | all of the above |

Planned crates: `forge_sema` (M3–M4, depends on `forge_syntax`) and
`forge_interp` (M5, depends on `forge_sema`). A future native backend is a new
crate that depends on the frontend; no frontend crate may ever depend on it.

Files worth knowing:

```
Cargo.toml                         workspace, shared lints
crates/forge_base/src/source.rs    SourceMap, SourceFile, line/column lookup
crates/forge_base/src/span.rs      FileId, Span
crates/forge_base/src/symbol.rs    Interner, Symbol
crates/forge_diag/src/code.rs      DiagnosticCode registry (add new codes here)
crates/forge_diag/src/diagnostic.rs Diagnostic, Label, Severity
crates/forge_diag/src/render.rs    terminal renderer
crates/forge_diag/src/text.rs      escaping of control and invisible characters
crates/forge_syntax/src/token.rs   Token, TokenKind
crates/forge_syntax/src/lexer.rs   the lexer
crates/forgecc/src/lib.rs          driver: add_source, load_file, dump_tokens
crates/forgecc/src/main.rs         CLI argument parsing, exit codes, output
crates/forgecc/tests/ui.rs         golden test harness
crates/forgecc/tests/cli.rs        end-to-end tests of the binary
crates/forge_syntax/tests/         lexer behaviour and robustness tests
tests/ui/lex/                      golden test programs (.forge, .tokens, .stderr)
examples/                          example programs
```

## 3. Building and testing

Requirements: Rust with edition 2024 (1.85 or newer). The project was
developed and tested only on **Rust 1.100.1** (stable, aarch64 macOS); the
1.85 minimum in `Cargo.toml` is the edition's floor and has not been tested.
No network is needed: there are no third-party crates.

> **Homebrew `rustup`:** if `cargo` is "not found" but `rustup` works, the
> toolchain proxies are not on `PATH`. Add them with
> `export PATH="/opt/homebrew/opt/rustup/bin:$PATH"`.

```sh
cargo build --workspace --offline
cargo test --workspace --offline            # all tests
cargo test -p forge_syntax --offline        # one crate
cargo test -p forgecc --test ui --offline   # golden tests only
```

**Golden (UI) tests.** Each `tests/ui/**/*.forge` file is lexed through the
driver. The harness compares the token dump with `<name>.tokens` and the
rendered diagnostics with `<name>.stderr` (absent when there are none), and
checks every diagnostic's code and line against annotations in the source:

```forge
let a = 5 @ 3; //~ ERROR E0101
```

`//~^ ERROR E0101` points at the line above (one `^` per line). Diagnostics
without an annotation fail the test, and so do annotations without a
diagnostic. A meta-test fails if any code in `DiagnosticCode::ALL` has no
annotated test.

To add a UI test, write the `.forge` file with its annotations, then:

```sh
FORGE_BLESS=1 cargo test -p forgecc --test ui --offline
git diff tests/ui        # read every generated line before committing
```

Fixtures that need exact bytes (CRLF, tabs, a byte order mark, invalid UTF-8,
control characters) are byte-for-byte; `.gitattributes` marks `*.forge` as
`-text` so git never converts them. Edit them with a hex-aware tool or
`printf`, not an editor that might normalise them.

## 4. Lexer API and token representation

```rust
use forge_base::SourceMap;
use forge_syntax::{lex, TokenKind};

let mut sources = SourceMap::new();
let file_id = sources.add("demo.forge", "let x = 42;")?;
let file = sources.file(file_id);

let output = lex(file);          // LexOutput { tokens, diagnostics }
for token in &output.tokens {
    println!("{:?} {:?} {:?}", token.kind, token.span, token.text(file));
}
```

| Item | Meaning |
|---|---|
| `lex(&SourceFile) -> LexOutput` | Tokens for the parser: trivia removed, ends with `Eof`. |
| `lex_with_trivia(&SourceFile) -> LexOutput` | Every token including `Whitespace` and `LineComment`. The spans are contiguous and cover the file exactly. |
| `Lexer::new(&SourceFile)`, `next_token()` | Pull tokens one at a time (trivia included). Returns `Eof` repeatedly at the end. |
| `LexOutput { tokens: Vec<Token>, diagnostics: Vec<Diagnostic> }` | Diagnostics are in source order. |
| `parse_int_literal(&str) -> Option<u64>` | Value of an `IntLit` token's text. `Some` exactly for texts the lexer accepts as `IntLit`. |
| `MAX_INT_LITERAL: u64` | 2^63, the largest literal the lexer accepts. |

**Tokens.** `Token { kind: TokenKind, span: Span }`, 16 bytes, `Copy`.
Tokens carry no value: the text comes from the source through the span
(`token.text(file)`), and integer values from `parse_int_literal`.

**`TokenKind`** (40 kinds, listed in `TokenKind::ALL`):

- names and literals: `Ident`, `IntLit`;
- keywords: `KwFn`, `KwLet`, `KwMut`, `KwIf`, `KwElse`, `KwWhile`,
  `KwReturn`, `KwTrue`, `KwFalse`, and the type names `KwInt`, `KwBool`;
- punctuation: `LParen`, `RParen`, `LBrace`, `RBrace`, `Comma`, `Colon`,
  `Semi`, `Arrow`;
- operators: `Eq`, `Plus`, `Minus`, `Star`, `Slash`, `Percent`, `EqEq`,
  `BangEq`, `Lt`, `Le`, `Gt`, `Ge`, `AndAnd`, `OrOr`, `Bang`;
- trivia: `Whitespace`, `LineComment`;
- special: `Error`, `Eof`.

Useful methods: `TokenKind::keyword(&str)`, `fixed_text()` (for example
`Some("->")`), `is_trivia()`, `is_keyword()`, and `description()` /
`Display` (for example "`;`", "identifier", "end of file") for parser
messages such as "expected `;`, found identifier".

**Guarantees the parser can rely on** (all enforced by
`crates/forge_syntax/tests/robustness.rs`):

1. The token list ends with exactly one `Eof`, an empty span at the end of the
   file. No other token is empty.
2. Every `Error` token has exactly one diagnostic whose primary span equals
   the token's span, and there are no other lexical diagnostics. The lexer
   has already explained an `Error` token, so the parser adds no second
   diagnostic for it: it parses the token as an error expression and
   continues, and each mistake produces exactly one message.
3. Every `IntLit` satisfies `parse_int_literal(text).is_some()`.
4. Every `Ident` is ASCII, starts with a letter or `_`, and is not a keyword.
5. Every span starts and ends on a character boundary.
6. Lexing is deterministic and never panics, whatever the input.

## 5. Diagnostic API

```rust
use forge_diag::{Diagnostic, DiagnosticCode, RenderOptions, render};

let diagnostic = Diagnostic::error(DiagnosticCode::UnexpectedCharacter, "unexpected character `&`", span)
    .with_primary_label("not an operator")       // optional
    .with_secondary(other_span, "related place")  // optional, any number
    .with_note("explanation")                    // `= note: ...`
    .with_help("use `&&` for logical and");      // `= help: ...`

let text = render(&diagnostic, &sources, &RenderOptions::default());
```

| Item | Meaning |
|---|---|
| `Diagnostic` | Public fields: `severity`, `code`, `message`, `primary: Label`, `secondary: Vec<Label>`, `notes`, `help`. |
| `Label { span, message }` | A marked span; the message may be empty. |
| `Severity` | `Error`, `Warning`, `Note`. Only errors exist so far. |
| `DiagnosticCode` | Stable codes. `ALL`, `as_str()` ("E0101"), `stage()`, `title()`, `parse("E0101")`. |
| `Stage` | `Lexical` (E01xx), `Syntax` (E02xx), `Resolution` (E03xx), `Type` (E04xx), `Runtime` (R0xxx). |
| `render`, `render_all` | Diagnostics to text; `render_all` separates them with blank lines. |
| `render_summary(errors, options)` | "error: aborting due to N previous errors", or `None` for zero errors. |
| `RenderOptions { color, tab_width }` | Default: no colour, tabs as 4 spaces. |
| `error_count(&[Diagnostic])` | Counts errors only. |
| `escape_for_display(&str)`, `is_invisible(char)` | Use when quoting source text in a message. |

**Adding a diagnostic code:** add a variant to `DiagnosticCode` in
`crates/forge_diag/src/code.rs`, then update `ALL` (in ascending order),
`as_str`, `stage`, `title` and the exhaustive match in the
`all_lists_every_variant` test. Then add a UI test with a `//~ ERROR` annotation
and a row in `docs/spec.md`. The tests fail until all of these are done.

The renderer never panics: a span in an unknown file is shown without a
snippet, and spans past the end of their line are clamped.

## 6. Language syntax the lexer supports

Full detail in [spec §4](docs/spec.md#4-lexical-structure-implemented-m1).
In short:

- whitespace: space, tab, `\n`, `\r`; a byte order mark only at the start;
- comments: `//` to the end of the line;
- identifiers: ASCII `[A-Za-z_][A-Za-z0-9_]*`, case-sensitive;
- keywords: `fn let mut if else while return true false int bool`;
- integers: decimal, no leading zeros, at most 9223372036854775808; a minus
  sign is a separate token;
- punctuation and operators: `( ) { } , : ; -> = + - * / % == != < <= > >= && || !`.

Lexical errors: `E0100` invalid UTF-8, `E0101` unexpected character,
`E0102` non-ASCII identifier, `E0103` malformed integer literal, `E0104`
literal too large, `E0105` leading zeros.

## 7. Known limitations

- **Terminal width is approximate.** Columns in `line:col` count characters.
  For `^` markers, CJK and emoji count as two cells and everything else as
  one; combining marks are not treated as zero-width, so markers can be
  slightly off on such lines.
- **Multi-line spans** are marked only on their first line.
- **A lone `\r`** is whitespace and does not start a new line (by design; see
  spec §3).
- **Bidirectional control characters inside comments** are accepted; there is
  no "Trojan Source" warning yet. Outside comments they are `E0101`, and
  diagnostics never print them raw.
- **Invalid UTF-8:** only the first bad byte sequence is reported, and the file
  is not lexed.
- **No limit on the number of diagnostics.** A huge file of garbage produces
  one error per bad token (adjacent bad characters are grouped).
- **Spans are absolute byte offsets**, not relative to their function. That is
  fine now; incremental compilation in a later phase may want item-relative
  positions.
- **The token dump format** is for debugging and golden tests, not a stable
  interface.
- **CLI:** only `--dump=tokens`; no standard input, no `--color` flag (set
  `NO_COLOR` to disable colour).
- **MSRV** 1.85 is declared but only 1.100.1 has been tested.

## 8. Next: M2, parser and AST

Follow these steps in order. Each ends with the full check from §10.

**Step 1. Typed indices in `forge_base`.** Add `index_vec.rs`: a trait
`Idx` (`from_usize`, `index`), a generic `IndexVec<I: Idx, T>` (push returns
the new `I`; `Index<I>`; `iter_enumerated`) and a small macro to declare index
newtypes over `u32`. Unit-test it. No dependencies.

**Step 2. AST types** in `crates/forge_syntax/src/ast.rs`, matching spec §5:

```rust
pub struct Ident { pub symbol: Symbol, pub span: Span }
pub struct Module { pub functions: Vec<FnDecl> }
pub struct FnDecl { pub name: Ident, pub params: Vec<Param>, pub ret: Option<TypeExpr>, pub body: Body, pub span: Span }
pub struct Param { pub name: Ident, pub ty: TypeExpr, pub span: Span }
pub struct TypeExpr { pub kind: TypeKind, pub span: Span }      // Int | Bool | Unit | Named(Ident)
pub struct Body { pub exprs: IndexVec<ExprId, Expr>, pub stmts: IndexVec<StmtId, Stmt>, pub root: ExprId }
pub struct Expr { pub kind: ExprKind, pub span: Span }
pub enum ExprKind {
    Int(u64), Bool(bool), Name(Ident),
    Unary { op: UnOp, operand: ExprId },
    Binary { op: BinOp, lhs: ExprId, rhs: ExprId },
    Call { callee: ExprId, args: Vec<ExprId> },
    If { cond: ExprId, then_branch: ExprId, else_branch: Option<ExprId> },
    Block { stmts: Vec<StmtId>, tail: Option<ExprId> },
    Return(Option<ExprId>),
    Error,                       // placeholder after a syntax error
}
pub struct Stmt { pub kind: StmtKind, pub span: Span }
pub enum StmtKind {
    Let { name: Ident, mutable: bool, ty: Option<TypeExpr>, init: ExprId },
    Assign { target: ExprId, value: ExprId },
    While { cond: ExprId, body: ExprId },
    Expr { expr: ExprId, has_semicolon: bool },
}
```

`ExprId` and `StmtId` are numbered **within one function body**, so editing
one function never renumbers another's nodes. The AST is never modified
after parsing; later stages store their results in side tables indexed by
these IDs.

**Step 3. Syntax diagnostic codes.** Add `E02xx` codes as described in §5.
A suggested starting set (adjust while implementing, but never renumber once
committed): `E0201` expected a specific token ("expected `;`, found `}`"),
`E0202` expected an expression, `E0203` expected `fn` at the top level,
`E0204` expected a type, `E0205` comparison operators cannot be chained,
`E0206` invalid assignment target, `E0207` unclosed delimiter (pointing at
the opening one), `E0208` nesting too deep.

**Step 4. The parser** in `crates/forge_syntax/src/parser.rs`:

```rust
pub fn parse(file: &SourceFile, tokens: &[Token], interner: &mut Interner) -> ParseOutput
pub struct ParseOutput { pub module: Module, pub diagnostics: Vec<Diagnostic> }
```

- Input is the output of `lex` (no trivia). Do not look at source text except
  through token spans (`Token::text`, `parse_int_literal`).
- Recursive descent for items and statements; a Pratt (binding-power) loop
  for expressions, using the precedence table in spec §5.2. Comparisons are
  non-associative: report `E0205` for `a < b < c`.
- Statements follow spec §5.3: a block or `if` at the start of a statement
  ends at its `}`; assignment is `expression "=" expression ";"` and the left
  side must be a name (`E0206`).
- Error recovery: on an unexpected token, emit one diagnostic, insert
  `ExprKind::Error`, and skip to a synchronisation point (`;`, `}` or `fn`).
  An `Error` token from the lexer already has its diagnostic, so the parser
  treats it as an error expression without adding another one.
- Count nesting depth; past 256 report `E0208` and stop descending. This is
  what keeps `((((...))))` from overflowing the stack.

**Step 5. An AST printer** (S-expressions, one node per line, with spans) for
golden tests and `forgecc --dump=ast`.

**Step 6. Driver and CLI.** Add `forgecc::dump_ast` and accept
`--dump=ast` in `crates/forgecc/src/main.rs` (update the `unknown dump kind`
message and the CLI tests). Lexing errors do not stop parsing: parse the
token stream anyway so that syntax errors are reported in the same run.

**Step 7. Tests.**

- `tests/ui/parse/*.forge` with `.ast` and `.stderr` goldens. Extend
  `crates/forgecc/tests/ui.rs` so files under `tests/ui/parse/` produce an
  AST dump instead of a token dump.
- Parser unit tests: every pair of precedence levels, associativity, chained
  comparisons, the block-like statement rule, `else if` chains, trailing
  commas, `return` with and without a value, assignment targets.
- Recovery: files with several syntax errors report each once, with no
  follow-on errors.
- Robustness: reuse the approach in `crates/forge_syntax/tests/robustness.rs`
  (every prefix of every program, pseudo-random token soups, 100 000 nested
  parentheses) and assert the parser never panics.

**Step 8. Documents.** Mark spec §5 as Implemented (M2) and record any
decisions in Appendix A; update `PLAN.md` and this file.

M2 is done when all the checks in §10 pass, every `E02xx` code has an
annotated UI test, and every example program parses without diagnostics.

## 9. Architectural constraints to preserve

1. **One-way dependencies:** `forge_base ← forge_diag ← forge_syntax ←
   (forge_sema) ← (forge_interp) ← forgecc`. No crate depends on `forgecc`,
   and the frontend never depends on a backend.
2. **No third-party dependencies.** The project builds offline. If one ever
   becomes necessary, justify it in `PLAN.md` first.
3. **No panics on user input.** Panics are only for broken internal
   invariants (`debug_assert!`, or a documented `# Panics` section).
   Recursion over user input must have a depth limit.
4. **Every diagnostic has a stable code** in `DiagnosticCode::ALL`, inside its
   stage's range, with a UI test. Codes are never reused or renumbered.
5. **Spans are half-open byte ranges** carried by every token and AST node.
   Build them with `SourceFile::span`, which clamps to the file.
6. **The lexer stays independent:** the parser consumes only `lex` output,
   and each `Error` token keeps the single diagnostic the lexer gave it.
7. **The AST is immutable after parsing**, stored in per-function arenas with
   function-local IDs. Later stages write side tables keyed by those IDs.
8. **Lexical and syntax errors stop the pipeline** before name resolution.
9. **Stages are functions of their inputs.** No global or thread-local state;
   pass the `Interner` explicitly.
10. **Libraries never print.** Only `crates/forgecc/src/main.rs` writes to
    stdout or stderr.
11. **Quote source text safely:** pass it through `escape_for_display` (and
    shorten long text) before putting it in a message.
12. **The spec is the source of truth.** A change in behaviour updates
    `docs/spec.md` in the same commit.
13. **Tests keep their strength:** a failing test is fixed by fixing the
    code (or a genuinely wrong test), not by loosening or deleting it, and
    regenerated golden files are reviewed line by line before they are
    committed.
14. **Lints stay on:** no `unsafe`, public items documented, clippy clean with
    `-D warnings`, rustfmt formatted.

## 10. Verifying the repository independently

```sh
git clone https://github.com/HusenZ/ForgeCC.git
cd ForgeCC

cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --offline
cargo build --workspace --release --offline

# The CLI on a valid program: tokens on stdout, exit code 0
./target/release/forgecc --dump=tokens examples/factorial.forge; echo "exit $?"

# A file with lexical errors: diagnostics on stderr, exit code 1
./target/release/forgecc --dump=tokens tests/ui/lex/multiple_errors.forge > /dev/null; echo "exit $?"

# A usage error: exit code 2
./target/release/forgecc; echo "exit $?"
```

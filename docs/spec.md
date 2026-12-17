# ForgeCC Language Specification

**Version 0.1 (draft), Phase 1.**

This document defines the ForgeCC language as agreed for Phase 1. Each
section is marked with its status:

- **Implemented (M1)**: enforced by the current compiler and covered by tests.
- **Specified (Mn)**: agreed design that milestone *n* implements. Code must
  follow this text; if implementation shows the text is wrong, change the text
  first, in the same commit, and say why.

Appendix A lists the decisions taken while implementing M0 and M1.

---

## 1. Overview

ForgeCC is a small, statically typed language with C-like syntax in which
`if` and blocks produce values. Phase 1 covers:

- the types `int` (64-bit signed integer) and `bool`;
- immutable bindings (`let`) and mutable ones (`let mut`);
- arithmetic, comparison and boolean expressions;
- functions with typed parameters and return types, and calls between them;
- lexical scopes and shadowing;
- `if`/`else` (as an expression), `while` loops and `return`;
- diagnostics with stable codes and source locations.

```forge
fn fact(n: int) -> int {
    if n <= 1 { 1 } else { n * fact(n - 1) }
}

fn main() {
    let mut i = 0;
    while i < 5 {
        print(fact(i));
        i = i + 1;
    }
}
```

## 2. Notation

Grammars use EBNF: `=` defines a rule, `|` separates alternatives,
`[ x ]` is optional, `{ x }` repeats zero or more times, `"x"` is literal
text, and `(* ... *)` is a comment.

---

## 3. Source text (Implemented, M1)

- **Encoding.** A source file is UTF-8. A file that is not valid UTF-8 is
  rejected with `E0100`, reported at its first invalid byte sequence, and is
  not lexed.
- **Byte order mark.** A UTF-8 byte order mark (U+FEFF) as the very first
  character is ignored. Anywhere else it is an unexpected character (`E0101`).
- **Size.** A file may be at most 4 294 967 295 bytes, because positions are
  stored as 32-bit byte offsets.
- **Lines.** Only `\n` ends a line, so `\r\n` endings work as expected. A lone
  `\r` is whitespace and does not start a new line.
- **Positions.** Internally a position is a byte offset. Diagnostics show a
  1-based line and a 1-based column, where the column counts Unicode scalar
  values (characters), not bytes.

## 4. Lexical structure (Implemented, M1)

### 4.1 Tokens

Source text is split into tokens from left to right. At each position the
longest possible token is taken (maximal munch): `==` is one token, and `===`
is `==` followed by `=`.

Whitespace and comments are *trivia*: they separate tokens but are not passed
to the parser. Every byte of a file belongs to exactly one token (trivia
included), and the token stream always ends with a single end-of-file token.

Lexing never stops at an error. Malformed input becomes an error token with
one diagnostic, and lexing continues after it, so one run reports every
lexical error in the file.

### 4.2 Whitespace

```
whitespace = { " " | "\t" | "\n" | "\r" }
```

No other character counts as whitespace. Vertical tab, form feed, the
no-break space (U+00A0) and other Unicode spaces are unexpected characters
(`E0101`), reported with a hint.

### 4.3 Comments

```
line_comment = "//" { any character except "\n" }
```

A comment runs to the end of the line. It does not include the line
terminator: for `\r\n` it stops before the `\r`; a lone `\r` is part of the
comment. Comments may contain any character, including non-ASCII text.
`///` and `////` are ordinary comments. There are no block comments.

### 4.4 Identifiers

```
identifier     = ident_start { ident_continue }   (* that is not a keyword *)
ident_start    = "A" ... "Z" | "a" ... "z" | "_"
ident_continue = ident_start | "0" ... "9"
```

Identifiers are ASCII only and case-sensitive. `_` on its own is an
identifier with no special meaning in Phase 1.

A word that contains non-ASCII letters or digits (such as `café` or `名前`) is
read as a single token and rejected with `E0102`, so the error covers the
whole word.

### 4.5 Keywords

These words are reserved and cannot be used as identifiers:

| Keyword | Use |
|---|---|
| `fn` | function declaration |
| `let` | binding declaration |
| `mut` | marks a binding as mutable |
| `if`, `else` | conditional expression |
| `while` | loop |
| `return` | return from a function |
| `true`, `false` | boolean literals |
| `int`, `bool` | built-in type names |

Keywords are case-sensitive: `Fn` and `INT` are identifiers. The built-in
function names `print` and `assert`, and `main`, are identifiers, not
keywords.

### 4.6 Integer literals

```
int_literal   = "0" | nonzero_digit { digit }
nonzero_digit = "1" ... "9"
digit         = "0" ... "9"
```

- Literals are decimal. There are no hexadecimal, octal or binary forms, no
  digit separators and no suffixes.
- **No leading zeros.** `0` is fine; `00` and `007` are rejected (`E0105`),
  because other languages read a leading zero as octal.
- **No sign.** `-5` is the unary minus operator applied to `5`.
- **Glued characters.** Digits followed directly by letters, digits or `_`
  form one malformed literal (`E0103`): `123abc`, `1_000`, `0x1F` and `1e5`
  are each a single error, not a number followed by a name.
- **Magnitude.** `int` ranges from -9223372036854775808 to
  9223372036854775807. A literal may be at most 9223372036854775808 (2^63);
  anything larger is rejected (`E0104`). The value 2^63 is accepted by the
  lexer only so that the minimum can be written as `-9223372036854775808`;
  using it anywhere other than directly after unary minus is a type error
  (M4).

### 4.7 Operators and punctuation

| Token | Text | | Token | Text |
|---|---|---|---|---|
| `LParen` | `(` | | `Plus` | `+` |
| `RParen` | `)` | | `Minus` | `-` |
| `LBrace` | `{` | | `Star` | `*` |
| `RBrace` | `}` | | `Slash` | `/` |
| `Comma` | `,` | | `Percent` | `%` |
| `Colon` | `:` | | `Eq` | `=` |
| `Semi` | `;` | | `EqEq` | `==` |
| `Arrow` | `->` | | `BangEq` | `!=` |
| | | | `Lt` | `<` |
| | | | `Le` | `<=` |
| | | | `Gt` | `>` |
| | | | `Ge` | `>=` |
| | | | `AndAnd` | `&&` |
| | | | `OrOr` | `\|\|` |
| | | | `Bang` | `!` |

Examples of maximal munch: `===` is `==` `=`; `-->` is `-` `->`; `=>` is
`=` `>`; `&&&` is `&&` followed by an error.

A single `&` or `|` is an unexpected character (`E0101`), with a hint to use
`&&` or `||`: ForgeCC has no bitwise operators. `.`, `[`, `]`, `"`, `'`, `@`,
`#`, `$`, `~`, `^`, `?`, `\` and backtick are not used by the language.

### 4.8 Lexical errors

| Code | Meaning | Example |
|---|---|---|
| `E0100` | source file is not valid UTF-8 | byte `0xFF` |
| `E0101` | unexpected character | `@`, `&`, `🦀`, U+00A0, U+200B |
| `E0102` | identifier contains non-ASCII characters | `café` |
| `E0103` | malformed integer literal | `123abc`, `0x1F`, `1_000` |
| `E0104` | integer literal is too large | `9223372036854775809` |
| `E0105` | integer literal has leading zeros | `007` |

Adjacent unexpected characters are reported together: `@#$` is one error,
while `@ # $` is three. When a diagnostic quotes source text, control
characters, invisible characters (such as zero-width spaces and bidirectional
overrides) and unusual whitespace are shown as `\u{...}` escapes, and long
text is shortened.

---

## 5. Syntax (Specified, M2)

### 5.1 Grammar

```
program    = { function } EOF
function   = "fn" identifier "(" [ params ] ")" [ "->" type ] block
params     = param { "," param } [ "," ]
param      = identifier ":" type
type       = "int" | "bool" | "(" ")" | identifier   (* identifier: unknown type, reported in M3 *)

block      = "{" { statement } [ expression ] "}"
statement  = "let" [ "mut" ] identifier [ ":" type ] "=" expression ";"
           | expression "=" expression ";"          (* assignment; see 5.4 *)
           | "while" expression block
           | block_like [ ";" ]
           | expression ";"
block_like = block | if_expr

expression = (* operators by precedence, see 5.2 *)
primary    = int_literal | "true" | "false" | identifier
           | "(" expression ")" | block_like | "return" [ expression ]
postfix    = primary { "(" [ args ] ")" }
args       = expression { "," expression } [ "," ]
if_expr    = "if" expression block [ "else" ( block | if_expr ) ]
```

A block's final expression without a `;` (the *tail*) is the block's value.

### 5.2 Operator precedence

From lowest to highest:

| Level | Operators | Associativity |
|---|---|---|
| 1 | `\|\|` | left |
| 2 | `&&` | left |
| 3 | `==` `!=` `<` `<=` `>` `>=` | none: `a < b < c` is a syntax error |
| 4 | `+` `-` | left |
| 5 | `*` `/` `%` | left |
| 6 | prefix `-` `!` | right (prefix) |
| 7 | call `f(...)` | left (postfix) |

### 5.3 Statements and expressions

- A *block-like* expression (a block or an `if`) at the start of a statement
  ends the statement at its closing `}` without needing `;`. So
  `if c { a } else { b } - 1` is two statements: the `if`, then `-1`.
- `while` is a statement, not an expression.
- Assignment is a statement: there is no `a = b = c`, and `if x = 1` is a
  syntax error.
- Every `let` has an initializer.

### 5.4 Assignment targets

The left side of `=` is parsed as an expression and must be a *place*. In
Phase 1 the only place is a plain identifier. Anything else (`1 = x`,
`f() = 2`) is a syntax error.

### 5.5 Limits

Nesting of expressions and blocks is limited (at least 256 levels). Deeper
input is a syntax error, never a crash.

---

## 6. Static semantics (Specified, M3 and M4)

### 6.1 Programs

A program is a set of functions at the top level, declared in any order, so
functions may call each other freely, including recursively and mutually
recursively. There are no global variables. A program must define
`fn main()` with no parameters returning `()`. Function names must be unique,
and a function may not be named `print` or `assert`.

### 6.2 Scopes and name resolution (M3)

- Every block, `if` branch and `while` body opens a scope. A function's
  parameters belong to the function body's outermost scope. Parameter names
  must be distinct.
- A name refers to the nearest enclosing declaration. Lookup goes from the
  innermost scope outwards, then to top-level functions, then to the
  built-in functions.
- **Shadowing** is allowed, in nested scopes and in the same scope:
  `let x = 1; let x = x + 1;` declares a second `x`.
- In `let x = e;` the initializer `e` is resolved *before* the new `x`
  exists, so `x` inside `e` refers to an outer `x` (or is an error if there
  is none).
- A local is visible from the end of its `let` statement to the end of its
  enclosing block.

### 6.3 Mutability (M3)

Bindings are immutable unless declared with `let mut`. Parameters are
immutable. Assigning to an immutable binding, or to a function, is an error.

### 6.4 Types (M4)

| Type | Values | Written as |
|---|---|---|
| `int` | 64-bit two's-complement signed integers | `int` |
| `bool` | `true`, `false` | `bool` |
| `()` | the single "unit" value, produced by statements | `()`, or omitted as a return type |

Two further types exist only inside the compiler and cannot be written:

- **Never** is the type of an expression that never produces a value:
  `return ...`, and a block or `if` whose every path returns. It is compatible
  with every type.
- **Error** is the type given to an expression that already has a reported
  error. It is compatible with every type and produces no further
  diagnostics, so one mistake causes one error message.

Type checking is local: every function signature is fully annotated, and the
type of `let x = e` is the type of `e` unless annotated. There is no
inference across statements and no implicit conversion between `int` and
`bool`.

### 6.5 Typing rules (M4)

| Expression | Requirement | Type |
|---|---|---|
| integer literal | magnitude ≤ 9223372036854775807, or 9223372036854775808 directly after unary `-` | `int` |
| `true`, `false` | | `bool` |
| `-e` | `e: int` | `int` |
| `!e` | `e: bool` | `bool` |
| `a + b`, `-`, `*`, `/`, `%` | both `int` | `int` |
| `a < b`, `<=`, `>`, `>=` | both `int` | `bool` |
| `a == b`, `!=` | both `int` or both `bool` | `bool` |
| `a && b`, `\|\|` | both `bool` | `bool` |
| `f(a1, ..., an)` | `f` is a function with *n* parameters; each `ai` matches its parameter type | `f`'s return type |
| `if c { A } else { B }` | `c: bool`; `A` and `B` have the same type (Never matches anything) | that type |
| `if c { A }` | `c: bool`; `A: ()` | `()` |
| `{ s1 ... sn e }` | | type of `e` |
| `{ s1 ... sn }` | | Never if some statement's expression has type Never; otherwise `()` |
| `return e` | `e` matches the function's return type | Never |
| `return` | the function returns `()` | Never |

| Statement | Requirement |
|---|---|
| `let x: T = e;` | `e` matches `T` |
| `let x = e;` | `x` gets the type of `e` |
| `x = e;` | `x` is a mutable local and `e` matches its type |
| `while c { B }` | `c: bool`; `B: ()` |
| `e;` | any type |

### 6.6 Function bodies and returns (M4)

A function body is a block. Its type must match the declared return type
(`()` if none is declared). Because `return` has type Never, a body whose
every path returns is accepted. A body that can reach its end without a
value, such as one ending in a `while` loop, has type `()` and is rejected
for a non-`()` return type ("function may end without returning a value").
`while true { return 1; }` as the last statement is rejected for the same
reason; write a value after the loop.

### 6.7 Built-in functions (M4, M5)

| Function | Parameter | Returns | Effect |
|---|---|---|---|
| `print(x)` | `int` or `bool` | `()` | writes `x` and a newline |
| `assert(c)` | `bool` | `()` | runtime error `R0003` if `c` is `false` |

`print` accepting two types is a fixed rule for this one built-in, not
general overloading.

---

## 7. Dynamic semantics (Specified, M5)

### 7.1 Evaluation order

Evaluation is strictly left to right: the left operand before the right, and
arguments from first to last, before the call. In `x = e;` and
`let x = e;`, `e` is evaluated first.

### 7.2 Integer arithmetic

`int` arithmetic is checked. These are runtime errors, never silent
wrap-around:

| Operation | Error |
|---|---|
| `+`, `-`, `*` overflowing the `int` range | `R0001` integer overflow |
| unary `-` of -9223372036854775808 | `R0001` integer overflow |
| `a / 0`, `a % 0` | `R0002` division by zero |
| -9223372036854775808 `/ -1` and `% -1` | `R0001` integer overflow |

Division truncates toward zero. The remainder has the sign of the left
operand, so `a == (a / b) * b + a % b` always holds; for example `-7 / 2` is
`-3` and `-7 % 2` is `-1`.

### 7.3 Boolean operators

`a && b` evaluates `b` only if `a` is `true`; `a || b` evaluates `b` only if
`a` is `false`.

### 7.4 Control flow

`if` evaluates its condition, then exactly one branch. `while` evaluates its
condition before each iteration and stops when it is `false`. `return` ends
the current function immediately.

### 7.5 Calls

Arguments are passed by value. Call depth is limited; exceeding the limit is
runtime error `R0004`, never a crash of the compiler. The reference
interpreter's limit is 10 000 nested calls.

### 7.6 Output

`print` writes an `int` in decimal, with a leading `-` when negative, and a
`bool` as `true` or `false`, followed by `\n`, to standard output.

### 7.7 Runtime errors

A runtime error stops the program and is reported with its source location
and the chain of calls that led to it. Proposed codes, to be confirmed in M5:

| Code | Meaning |
|---|---|
| `R0001` | integer overflow |
| `R0002` | division by zero |
| `R0003` | assertion failed |
| `R0004` | call depth exceeded |
| `R0005` | step limit exceeded (development and tests only) |

---

## 8. Diagnostics

Every diagnostic has a severity, a stable code, a one-line message and a
primary source location, and may have further labelled locations, notes and
help lines:

```
error[E0105]: integer literal `007` has leading zeros
 --> demo.forge:2:13
  |
2 |     let x = 007;
  |             ^^^
  |
  = note: leading zeros are not allowed, because other languages read them as octal
  = help: write `7`
```

**Code ranges.** Each compiler stage owns a range:

| Range | Stage | Milestone |
|---|---|---|
| `E01xx` | lexical | M1 (implemented) |
| `E02xx` | syntax | M2 |
| `E03xx` | name resolution | M3 |
| `E04xx` | types | M4 |
| `R0xxx` | runtime | M5 |

A published code is never reused or renumbered.

**Stages.** Lexical and syntax errors stop compilation before name
resolution: semantic analysis never runs on a broken tree. Name-resolution
and type errors are reported together in one run.

**Rendering.** Diagnostics go to standard error, in colour when standard
error is a terminal and the `NO_COLOR` environment variable is unset or
empty. Text quoted from the source is escaped as described in §4.8, so
diagnostics never write raw control characters to the terminal.

---

## 9. Not in Phase 1

Strings, characters, floating-point numbers, arrays, structs, other integer
widths, global variables, closures and function values, `break` and
`continue`, block comments, modules, generics and traits. Native code
generation, optimisation and incremental compilation belong to later phases.

---

## Appendix A. Decisions taken during M0 and M1

These refine the reviewed design. Each is reflected in the sections above.

1. **`int` and `bool` are reserved keywords.** The design review proposed
   resolving type names as ordinary identifiers. M1 reserves them instead, as
   the M1 task listed them as tokens. This also prevents confusing code such
   as `let int = 5;`. The grammar (§5.1) still accepts an identifier in type
   position, so a misspelt type gets an "unknown type" error from name
   resolution rather than a syntax error.
2. **Leading zeros are rejected** (`E0105`), to avoid the octal confusion
   inherited from C.
3. **Integer magnitude is checked in two places.** The lexer rejects
   literals above 2^63 (`E0104`); the type checker (M4) rejects exactly 2^63
   unless it follows unary minus.
4. **A byte order mark at the start of a file is ignored**, so files saved by
   editors that add one still compile.
5. **Words with non-ASCII letters become one error token**, and **adjacent
   unexpected characters are grouped** into one diagnostic. Both keep the
   number of errors proportional to the number of mistakes.
6. **Glued literals** (`123abc`) are one malformed literal rather than a
   literal followed by an identifier.

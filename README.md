# ForgeCC

ForgeCC is a statically typed programming language and its compiler, written
from scratch in Rust with no third-party dependencies.

```forge
fn fact(n: int) -> int {
    if n <= 1 { 1 } else { n * fact(n - 1) }
}

fn main() {
    print(fact(20)); // 2432902008176640000
}
```

## Status

ForgeCC is built in small, independently tested milestones. **Phase 1**
builds the compiler frontend: lexer, parser, name resolution, type checker and
a tree-walking interpreter used to validate the language's semantics.

| Milestone | Scope | Status |
|---|---|---|
| M0 | Foundations: source files, spans, diagnostics, language spec | ✅ done |
| M1 | Lexer and `--dump=tokens` | ✅ done |
| M2 | Parser and AST | next |
| M3–M6 | Name resolution, type checker, interpreter, CLI | planned |

The lexer is complete; nothing can be run yet. See [PLAN.md](PLAN.md) for the
roadmap and [HANDOFF.md](HANDOFF.md) for the state of the code and the next
steps.

## Building and testing

Requirements: Rust with edition 2024 support (1.85 or newer; developed on
1.100.1). No network access is needed.

```sh
cargo build --workspace --offline
cargo test --workspace --offline
```

The same checks the project uses before every commit:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --offline
cargo build --workspace --release --offline
```

## Usage

```sh
cargo run --offline -p forgecc -- --dump=tokens examples/factorial.forge
```

prints one token per line: line and column, byte range, kind and text.

```
6:1       184..186      KwFn         "fn"
6:4       187..195      Ident        "fact_rec"
6:12      195..196      LParen       "("
...
```

Errors are reported with their source location:

```
error[E0103]: invalid integer literal `0x1F`
 --> demo.forge:1:9
  |
1 | let x = 0x1F;
  |         ^^^^
  |
  = help: only decimal integer literals are supported

error: aborting due to 1 previous error
```

Exit codes: `0` success, `1` the input has errors, `2` usage or I/O error.

## Repository layout

```
crates/
  forge_base/     source files, byte spans, line/column lookup, symbol interning
  forge_diag/     diagnostics, stable error codes, terminal renderer
  forge_syntax/   tokens and the lexer (the parser comes in M2)
  forgecc/        compiler driver and the `forgecc` command
docs/spec.md      the language specification
examples/         example ForgeCC programs
tests/ui/         golden tests: source files with expected tokens and diagnostics
```

## Documentation

- [docs/spec.md](docs/spec.md): the language, from source text to runtime
  semantics, with every diagnostic code.
- [PLAN.md](PLAN.md): milestones, done and remaining.
- [HANDOFF.md](HANDOFF.md): architecture, APIs, constraints and exact next
  steps for contributors.

## License

[MIT](LICENSE)

# ForgeCC Plan

ForgeCC is built in phases, and each phase in milestones that can be verified
on their own. This file tracks what is done and what remains. The language
itself is defined in [docs/spec.md](docs/spec.md); the state of the code and
the next concrete steps are in [HANDOFF.md](HANDOFF.md).

## Phase 1: language frontend

**Goal:** a written language specification and a reliable compiler frontend
(lexer, parser, name resolution, type checker) with precise diagnostics,
plus a small tree-walking interpreter that serves as the reference for what
programs mean.

| # | Milestone | Status | Delivers |
|---|---|---|---|
| M0 | Foundations and specification | ✅ Done | Cargo workspace, shared lints, `forge_base` (source files, spans, line/column lookup, interning), `forge_diag` (diagnostics, codes, renderer), golden-test harness, `docs/spec.md`, README, licence |
| M1 | Lexer | ✅ Done | Hand-written lexer, tokens with spans, `E0100`–`E0105`, `forgecc --dump=tokens`, unit, golden, CLI and robustness tests |
| M2 | Parser and AST | ⏭ Next | Per-function AST arenas, Pratt expression parser, statements, error recovery, nesting limit, `E02xx`, AST printer, `--dump=ast` |
| M3 | Name resolution | Planned | Function collection, scopes, `LocalId`s, shadowing, mutability checks, `main` check, `E03xx` |
| M4 | Type checker | Planned | Types including internal Never and Error, expected-type checking, return checks, literal range, `E04xx` |
| M5 | Interpreter | Planned | Values and frames, checked arithmetic, `print` and `assert`, call-depth and step limits, `R0xxx` |
| M6 | CLI and Phase 1 close | Planned | `forgecc check` and `forgecc run`, exit codes, README, spec reconciled with the implementation |

### Every milestone ends with

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` and `cargo build --workspace --release` all passing,
  run offline;
- every new diagnostic code listed in `DiagnosticCode::ALL` and covered by a
  UI test;
- `docs/spec.md` updated (status markers and any refinements), plus this file
  and `HANDOFF.md`;
- a stop for review before the next milestone starts.

### Phase 1 is complete when

- every example and UI test program behaves as the spec says;
- every diagnostic code has a test, and every runtime error code a failing
  program;
- no input, however malformed, makes any stage panic;
- the spec and the implementation agree.

## Phase 2: native code generation (decided, not scheduled)

Phase 1 runs programs only through the M5 interpreter. Phase 2 compiles them
to native executables with a **hand-written AArch64 backend**, written in
Rust like the rest of the compiler and, like it, with no third-party crates.

- **Target CPU:** AArch64 (64-bit Arm, also called arm64), producing
  Mach-O executables for macOS. This is the only planned target.
- **Pipeline:** type-checked AST → a small intermediate representation
  (functions made of basic blocks) → AArch64 assembly text → assembled and
  linked by the system's own `as` and `cc`.
- **The development machine can assemble and run it.** It is an Apple M4
  Mac (arm64), so AArch64 executables run natively, without emulation. Its
  system `as` and `cc` are Apple clang 21. On 2026-12-17 a
  hand-written AArch64 test program was assembled, linked and run there:
  it printed its message and exited with the expected code. To repeat the
  check, assemble any AArch64 file `hello.s` that defines `_main`:

  ```sh
  as -arch arm64 hello.s -o hello.o
  cc -arch arm64 hello.o -o hello
  ./hello
  ```
- **Runtime checks:** integer overflow, division by zero and failed
  `assert` are checked in the generated code and reported with the same
  `R0xxx` codes as the interpreter.
- **Testing:** the interpreter is the reference. Every test program must
  print the same output, and fail with the same runtime error, when compiled
  natively as when interpreted.
- **Crate:** a new `forge_codegen` crate that depends on the frontend; no
  frontend crate depends on it.

## Later phases (not scheduled)

Kept out of Phases 1 and 2 on purpose: optimisation, incremental compilation
and caching, modules, and a richer type system.

## Decision log

Language decisions taken while implementing are recorded in
[docs/spec.md, Appendix A](docs/spec.md#appendix-a-decisions-taken-during-m0-and-m1).

| Date | Decision |
|---|---|
| 2026-12-17 | Native code generation uses a hand-written backend for AArch64 (arm64, macOS) that emits assembly for the system `as` and `cc` (see Phase 2). |

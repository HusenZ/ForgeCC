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

## Later phases (not scheduled)

Kept out of Phase 1 on purpose: native code generation (the local machine has
the system assembler and linker; LLVM is not installed and Cranelift is not
in the offline crate cache, so that phase needs a decision first), an
intermediate representation, optimisation, incremental compilation and
caching, modules, and a richer type system. The interpreter from M5 becomes
the reference that a native backend is tested against.

## Decision log

Decisions taken while implementing are recorded in
[docs/spec.md, Appendix A](docs/spec.md#appendix-a-decisions-taken-during-m0-and-m1).

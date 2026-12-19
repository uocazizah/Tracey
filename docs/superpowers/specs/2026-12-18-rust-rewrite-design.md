# Tracey compiler: C17 to Rust 2024 rewrite (design)

Date: 2026-12-18
Status: proposed (awaiting approval)

## Intent and why

Rewrite the entire Tracey compiler — currently ~21,800 lines of C17 across
72 source files — into Rust, edition 2024, as a new Cargo workspace living
in this repository. The goal is memory safety by construction: `unsafe` is
not merely "contained", it is **forbidden** at the language level.

Execution strategy chosen by the user: **big-bang parallel rewrite**. The
Rust workspace is built next to the C tree; the C tree stays untouched and
fully working until the Rust compiler passes the complete test suite, after
which the C tree is removed.

## Current state (facts established during design)

- Pipeline: `source -> preprocessor -> lexer -> parser -> semantic ->
  codegen -> assembler -> linker`. Three binaries: `traceyc` (driver),
  `traceyas` (assembler), `traceyld` (linker).
- Module sizes (lines of C): parser 3231, codegen 3211, assembler 2724,
  preprocessor 2349, linker 1810, semantic 1669, lexer 972, diagnostics
  629, argument 492, ast 373, runtime 380, pipeline 349, source 310,
  common 222, elf 112, plus tool drivers and C unit tests.
- `general/runtime/` emits AArch64 runtime helper **assembly text** (pure
  string emission; no syscalls in the compiler itself).
- Behavioral contract:
  - 89 end-to-end cases in `tests/case_*.trc`, run by `tests/run.sh`, which
    **accepts a custom traceyc path** — the Rust binary can be validated
    against the frozen suite without touching C.
  - C unit tests in `test/test_*.c`: lexer, source, argument, preprocessor,
    parser, semantic, diagnostics.
  - Diagnostic output is part of the contract: e2e cases assert stderr
    substrings, and some assert `<empty>` (no diagnostics at all).
- CLI surface: `-O0..-O3`, `-S`, `-I`, `-D`, `-W*`, `-o`.
- Host: aarch64 Linux, so e2e execution actually runs here. Toolchain:
  rustup nightly 1.102 installed; edition 2024 is stable since Rust 1.85.

## Goals

1. Behavioral equivalence with the C compiler: same CLI, same diagnostic
   text, same emitted assembly/ELF **semantics** — the final ELF need not
   be byte-identical to the C compiler's output (decided: semantic
   equivalence only; the e2e suite runs binaries, and the golden-diff
   harness covers `-S` assembly text, not linked-binary bytes). All 89
   e2e cases pass via `tests/run.sh` against the Rust `traceyc`; ported
   unit tests pass.
2. Rust edition 2024, single Cargo workspace in this repo.
3. Zero `unsafe`: `#![forbid(unsafe_code)]` on the lib and every binary.
4. Zero external dependencies (std only) — matches the repo's bootstrap
   spirit; no clap, no thiserror, no proc macros.
5. Commit discipline from AGENTS.md holds throughout: Conventional Commits,
   one logical change per commit, English messages, workspace builds and
   tests green at every commit.
6. Final state: C tree, `mk/`, Kconfig machinery, and `scripts/` removed;
   `AGENTS.md`, `README`, and `docs/` updated; build and test via cargo.

## Non-goals

- No changes to the Tracey language itself: no new features, no behavior
  changes, no diagnostic wording changes.
- No new targets (AArch64 Linux only).
- No FFI bridging or incremental C/Rust migration.
- No performance goals; equivalence first.

## Anti-goals

- A rewrite that panics on untrusted input. The parser and lexer parse
  untrusted files; they must return errors, never `unwrap`/`expect`/index
  panics on input-derived data.
- Introducing `unsafe` "for convenience" (raw pointer tricks, etc.).
- Translating C structure verbatim (global mutable state, manual alloc)
  when Rust ownership expresses it better — while keeping module boundaries
  and names recognizable so the C source stays the reviewable spec.
- One giant commit. The workspace grows incrementally, module by module.

## Constraints

- AGENTS.md rules remain in force until the final removal commit rewrites
  them (commit style, no edits to generated files, tests required per
  behavioral change).
- `tests/run.sh` and `tests/case_*.trc` are the frozen contract; they are
  not modified during the migration.
- Diagnostic formatting must be byte-compatible where e2e asserts on
  stderr (substring matching; `<empty>` cases require silence).
- During migration the C build stays exactly as-is (`make`, `make test`
  still pass). After C removal, `make` no longer exists and cargo replaces
  it; `AGENTS.md` is updated in that same commit.
- Kconfig/`.config`/`config.h` have no Rust counterpart; the version string
  comes from `Cargo.toml` (`env!("CARGO_PKG_VERSION")`) kept in sync with
  `etc/version` until that file is removed.

## Approaches

Considered and rejected:

- **Pilot vertical slice first** (one end-to-end path, then continue):
  safer pacing, but the user explicitly chose the full rewrite in one go.
- **Incremental migration with C/Rust FFI**: bridging 15 tightly coupled
  modules costs more than the rewrite itself.

Chosen by the user: **big-bang parallel rewrite** in a new workspace, C
removed only when the suite is fully green.

## Design

### Workspace layout

Single package `tracey` (one lib + three bins) under `rust/`, rather than a
15-crate workspace: stages share AST and diagnostic types heavily, and
crate-splitting would force public APIs everywhere for little benefit at
this size.

```
rust/
  Cargo.toml            # edition 2024; single package
  src/
    lib.rs              # #![forbid(unsafe_code)] + module tree
    common/ source/ diagnostics/ preprocessor/ lexer/ ast/ parser/
    semantic/ codegen/ assembler/ elf/ linker/ runtime/ pipeline/ argument/
    bin/
      traceyc.rs traceyas.rs traceyld.rs
  tests/                # integration tests (ported unit tests, golden diffs)
```

Developing under `rust/` keeps `make` untouched during migration. Whether
to promote it to the top level in the final phase is the builder's call
(a trivial move commit either way).

### Unsafe policy

- `#![forbid(unsafe_code)]` on lib and all bins; the compiler is pure
  computation (text in, text/bytes out) and std covers everything needed.
- Lint policy in `src/`: `clippy::unwrap_used`, `clippy::expect_used`, and
  `clippy::indexing_slicing` denied (test code may `allow` them locally).
  Input-derived paths return `Result`; integer conversions use checked or
  explicit `to_le_bytes` where C had defined truncation semantics.
- If a future change ever genuinely needs `unsafe`, it revisits this design
  explicitly with a `// SAFETY:` justification. Default: forbidden.

### Error handling and diagnostics

- All fallible operations return `Result<_, TraceyError>`.
- A `Diagnostics` collector mirrors the C engine: severity, message, span
  with 1-based line/column **and end position**, notes/tips, controlling
  `-W` flag; rendering matches the C output byte-for-byte (e2e depends on
  it).

### C to Rust mapping (key decisions)

- Manual arenas/buffers (`common_alloc`, `common_buf`) become ownership:
  `Vec`, `Box`, `String`. AST nodes are enums with `Box` children; no
  explicit destroy pass.
- Lexer stays byte-oriented: source as `Vec<u8>` + index scanning, bounds
  checked by Rust.
- Codegen/assembler/linker build `String`/`Vec<u8>`; ELF writing uses
  `uN::to_le_bytes` (well-defined, no endian UB concerns).
- Argument parsing hand-written (no clap) to keep messages and behavior
  identical.

### Testing strategy

1. Port each C unit test file to Rust tests with the same assertions
   (lexer, source, argument, preprocessor, parser, semantic, diagnostics).
2. E2E at every milestone: `bash tests/run.sh rust/target/debug/traceyc`;
   full 89/89 green is the gate for C removal.
3. Golden-diff harness (migration aid): compile every `tests/case_*.trc`
   with both C and Rust `traceyc`, diff `-S` assembly output and stderr;
   any difference is investigated, expected differences: zero. Linked
   binaries are not diffed byte-wise (semantic equivalence is the bar).
4. Characterization tests for what the frozen suite does not cover
   (decided: new tests are allowed alongside the frozen suite, which
   stays unmodified):
   - round-trip: `traceyc -S` → `traceyas` → `traceyld` produces a binary
     that behaves like the full `traceyc` pipeline on representative cases;
   - snapshot tests for `--help`/`--version` output and exit codes of all
     three binaries, captured from the C drivers;
   - these define the "green" state for phase 12 (`traceyas`/`traceyld`).
5. `cargo test` runs unit + integration tests; the e2e runner stays the
   existing bash script.

### Phases

Each phase is a series of commits; the workspace builds and tests green at
every commit; C stays untouched until phase 13.

1. Scaffold: Cargo workspace, forbid lints, module stubs, empty test
   harness.
2. `common`, `source`, `diagnostics`, `argument` (+ ported unit tests).
3. Preprocessor (+ tests).
4. Lexer (+ tests).
5. AST + parser (+ tests).
6. Semantic (+ tests).
7. Codegen (+ golden asm diffs).
8. Assembler + ELF (semantic equivalence; no byte-identity requirement).
9. Linker (same bar as phase 8).
10. Runtime helper emission.
11. Pipeline + `traceyc` binary wired → e2e suite green.
12. `traceyas` + `traceyld` binaries and drivers.
13. C removal + docs + CI (decided: CI stays green through this phase):
    delete `general/`, `tools/`, `test/`, `mk/`, `Kconfig`, `scripts/`,
    build configs; rewrite the GitHub workflows — the gcc/clang build
    workflows become `cargo build`/`cargo test`/`cargo clippy`, and the
    C-focused CodeQL/flawfinder C scanning is removed or repurposed for
    Rust; update `AGENTS.md`, `README`, `docs/`, `ChangeLog`; keep `lib/`,
    `tests/`, `index.trc`, docs content.

### Risks and mitigations

- **Diagnostic text drift** (byte-exact formatting): golden-diff harness +
  e2e stderr assertions catch it per case.
- **Semantic quirks** (switch fall-through, struct return via hidden `x8`
  result pointer, `sizeof` rules for arrays/structs): the C source and
  `docs/` are the spec; port carefully. If a gap is found, add a
  regression test — do not change behavior.
- **Toolchain**: edition 2024 needs only ≥1.85; do not rely on nightly
  features. A `rust-toolchain.toml` pin is optional (builder's call).

## Left to the builder

- Exact module APIs and internal type design (C source is the spec).
- Whether to keep the `rust/` prefix or promote to top level at the end.
- Exact clippy lint set and `rust-toolchain.toml` pin.
- Golden-diff harness shape (script vs. integration test).

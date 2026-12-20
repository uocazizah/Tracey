# CLAUDE.md

Claude Code entry point for this repository.

**`AGENTS.md` is the authoritative guide. Read it in full before any change.**
This file only adds Claude Code specifics; where they conflict, `AGENTS.md`
wins. `AI.md` covers AI-assisted contribution policy and the review checklist.

## Quick facts

- Tracey compiles `.trc` source to AArch64 Linux ELF64 executables.
- Rust edition 2024, `std` only, no crates, no build script.
- `#![forbid(unsafe_code)]` on `src/lib.rs` and every `src/bin/*.rs`.
- Drivers: `traceyc` (compiler), `traceyas` (assembler), `traceyld` (linker).
- Target: AArch64 Linux only. Never add other architectures.

## Required checks before reporting completion

```bash
cargo fmt --check
cargo build --all-targets
cargo clippy --all-targets -- -D warnings
cargo test
bash tests/run.sh target/debug/traceyc
```

CI runs all of the above plus a smoke test that compiles and runs
`index.trc` under two host toolchains:
`.github/workflows/aarch64-unknown-linux-gnu-gcc.yml` (GNU gcc/ld) and
`.github/workflows/aarch64-unknown-linux-gnu-clang.yml` (LLVM clang/lld);
`.github/workflows/codeql.yml` runs
CodeQL for Rust. Do not claim success without pasting or summarizing real
command output. If a check cannot run (for example, no AArch64 host to
execute binaries), say so explicitly.

## Working notes

- `target/` is generated. Never edit it.
- Do not use `unwrap()`, `expect()`, or indexing in library code; those
  Clippy lints are denied. Tests may locally allow them for ported
  assertions on fixed arrays.
- Compiler diagnostics go through `src/diagnostics/`; never raw
  `println!`/`eprintln!` for diagnostics.
- A documented rule change needs a matching `docs/` update and a test in
  the same commit.
- One logical change per commit, Conventional Commits, English messages.
- `AGENTS.md` is intentionally force-tracked despite generic ignore rules;
  `.gitignore` re-includes `AGENTS.md`, `CLAUDE.md`, and `src/bin/*.rs`.
- `scripts/golden_diff.sh` compares against a legacy C binary. If that
  binary is absent it skips, which is not evidence the Rust output is
  correct.

## Common mistakes

- Editing or "fixing" `target/`.
- Adding a dependency or a `build.rs` to solve a `std` problem.
- Rewriting `AGENTS.md`/`CLAUDE.md` rules instead of following them.
- Weakening or editing tests so a patch passes.
- Describing features the compiler does not implement.

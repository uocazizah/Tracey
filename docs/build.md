# Build instructions

## Requirements

- Rust 1.85 or later (edition 2024)
- Python 3 for the end-to-end test runner

The crate uses the Rust standard library only. There are no external crates and no build script.

## Building

Run Cargo from the repository root:

```bash
cargo build                 # debug binaries in target/debug/
cargo build --release       # optimized binaries in target/release/
cargo test                  # integration tests
cargo clippy --all-targets  # lint check
cargo fmt --check           # formatting check
```

The package version is defined in `Cargo.toml`. Repository-local Cargo configuration limits parallel compilation to four jobs (`.cargo/config.toml`). The `dev` and `test` profiles disable debug info for faster rebuilds; the `release` profile uses `opt-level = 3`, 16 codegen units without LTO for faster parallel builds, `panic = "abort"`, and strips debug info.

## Host and target

Cargo builds the compiler for the host platform. Generated programs always target AArch64 Linux. The end-to-end runner executes compiled binaries only on AArch64 hosts; on other hosts it still checks compilation and diagnostics, then skips execution.

## Build outputs

| Path | Binary |
|------|--------|
| `target/debug/traceyc` | Debug compiler |
| `target/debug/traceyas` | Debug assembler |
| `target/debug/traceyld` | Debug linker |
| `target/release/traceyc` | Release compiler |
| `target/release/traceyas` | Release assembler |
| `target/release/traceyld` | Release linker |

The output table comes from Cargo's default target directory. `cargo test` builds integration-test binaries under `target/debug/`.

## End-to-end tests

The runner defaults to `target/release/traceyc`:

```bash
cargo build --release
bash tests/run.sh
```

Pass a compiler path to test another build:

```bash
bash tests/run.sh target/debug/traceyc
```

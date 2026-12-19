# Build instructions

## Requirements

- A Rust toolchain supporting edition 2024 (Rust 1.85 or later)
- Python 3 (for the end-to-end test runner)

The crate uses only the Rust standard library; there are no external crate
dependencies and no build script.

## Building

Run Cargo from the `rust/` directory:

```bash
cd rust
cargo build                 # build traceyc, traceyas, traceyld (debug)
cargo build --release       # build optimized binaries
cargo test                  # run the integration tests
cargo clippy --all-targets  # lint check
```

The compiler version is defined in `rust/Cargo.toml`.

### Host architecture

The compiler itself builds on any POSIX host with a Rust toolchain. The code
it generates is AArch64 Linux. The end-to-end language tests compile and run
the generated binaries, so they only execute binaries on AArch64 hosts; on
other hosts `tests/run.sh` skips execution instead of failing.

## Build outputs

| File | What it is |
|------|------------|
| `rust/target/debug/traceyc` | Debug compiler |
| `rust/target/debug/traceyas` | Debug assembler |
| `rust/target/debug/traceyld` | Debug linker |
| `rust/target/release/traceyc` | Release compiler |
| `rust/target/release/traceyas` | Release assembler |
| `rust/target/release/traceyld` | Release linker |

The integration test binaries live under `rust/target/debug/build/` and run
via `cargo test`.

## End-to-end tests

Build the release binaries, then run the language suite from the repository
root:

```bash
cd rust && cargo build --release && cd ..
bash tests/run.sh
```

You can also pass a specific compiler path, for example
`bash tests/run.sh rust/target/debug/traceyc`.

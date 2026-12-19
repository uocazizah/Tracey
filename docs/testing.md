# Testing

## Running tests

Run the Rust integration test suite from the `rust/` directory:

```bash
cd rust
cargo test
```

The tests live in `rust/tests/` and cover the compiler stages and drivers:

- `lexer.rs` — lexer.
- `source.rs` — source loading.
- `argument.rs` — command-line parsing.
- `preprocessor.rs` — preprocessor.
- `ast.rs` — AST helpers.
- `parser.rs` — parser.
- `semantic.rs` — semantic analysis.
- `diagnostics.rs` — diagnostic rendering.
- `codegen.rs` — AArch64 code generation.
- `assembler.rs` — AArch64 assembler and ELF object output.
- `linker.rs` — ELF64 linker.
- `runtime.rs` — runtime helper emission.
- `cli.rs` — `traceyc` command-line behavior.
- `tools_cli.rs` — `traceyas`/`traceyld` behavior, snapshots, and a
  round-trip `traceyc -S` -> `traceyas` -> `traceyld` test.

The end-to-end language suite compiles every `tests/case_*.trc`, runs the
resulting AArch64 binary, and checks its exit code, stdout, stdin, and the
compiler's stderr against expectations in the case header. The suite
currently has 89 cases. Build the release compiler and run it from the
repository root:

```bash
cd rust && cargo build --release && cd ..
bash tests/run.sh
```

To test a debug build instead:

```bash
bash tests/run.sh rust/target/debug/traceyc
```

On hosts that cannot execute AArch64 binaries, the runner skips execution
instead of failing.

## Adding tests

- Internal/module tests: add a test to the matching `rust/tests/*.rs` file.
- End-to-end language tests: add a `tests/case_XX.trc` file. Header
  comments declare the expectations:
  - `// expect_exit: N` — expected process exit code (default 0).
  - `// expect_stdout: S` — expected stdout (optional).
  - `// expect_stdin: S` — input fed to the program on stdin (optional).
  - `// expect_stderr: S` — expected compiler stderr (optional). Matched as
    a substring after stripping the test-directory prefix, so diagnostic
    cases stay portable. The special value `<empty>` asserts that the
    compiler produced no diagnostics. When this is set and compilation
    fails, the case is treated as an expected diagnostic failure.
  - `// compile_flags: F` — extra flags passed to `traceyc` before the
    source file (optional), for example `-Werror` or `-Wtips`.

Keep tests deterministic. When changing a documented rule (for example the
lexer), update the corresponding tests in the same change.

## Fuzz-lite

The lexer tests include a deterministic fuzz-lite case driven by a fixed
seed. Do not change the seed without a reason.

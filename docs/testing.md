# Testing

## Integration tests

Run the Rust test suite from the repository root:

```bash
cargo test
```

Integration tests live in `tests/*.rs`:

| File | Coverage |
|------|----------|
| `source.rs` | Source loading and error cases |
| `argument.rs` | Command-line parsing and help/version text |
| `diagnostics.rs` | Diagnostic rendering, flags, notes, tips, and color |
| `preprocessor.rs` | Directives, macros, includes, and conditionals |
| `lexer.rs` | Tokens, positions, errors, and deterministic fuzz-lite input |
| `ast.rs` | AST layout helpers and struct member construction |
| `parser.rs` | Grammar, recovery, limits, and struct layout |
| `semantic.rs` | Type checking, scopes, lvalues, and warnings |
| `codegen.rs` | AArch64 output, optimizations, runtime append |
| `assembler.rs` | Instruction encoding, `.asciz`, symbols, relocations, ELF object |
| `linker.rs` | Object parsing, concatenation, relocations, startup stub, errors |
| `runtime.rs` | Runtime helper emission and architecture handling |
| `cli.rs` | `traceyc` output, errors, unsafe paths, and executable builds |
| `tools_cli.rs` | `traceyas`/`traceyld` CLI, snapshots, and toolchain round trip |
| `smoke.rs` | Cargo manifest version check |

## End-to-end suite

`tests/run.sh` compiles every `tests/case_*.trc` with `traceyc`, runs the generated AArch64 binary, and compares its exit code, stdout, and stdin behavior with the case header. It also checks compiler stderr and accepts expected compilation failures for diagnostic tests.

```bash
cargo build --release
bash tests/run.sh
bash tests/run.sh target/debug/traceyc
```

The suite has 89 cases. On non-AArch64 hosts the runner performs compile and stderr checks but skips binary execution.

## Case headers

Each `tests/case_XX.trc` records its expectations in comments:

- `// expect_exit: N`: expected process exit code, default `0`.
- `// expect_stdout: S`: expected stdout.
- `// expect_stdin: S`: input sent to the program on stdin.
- `// expect_stderr: S`: expected compiler stderr substring. The runner strips the test directory prefix. The value `<empty>` requires no diagnostics. When present, a nonzero compile exit is accepted if the diagnostic matches.
- `// compile_flags: F`: extra flags passed to `traceyc` before the source path, such as `-Werror` or `-Wtips`.

## Adding tests

Add module or driver tests to the matching `tests/*.rs` file. Add language behavior tests as `tests/case_XX.trc` so the runner exercises compilation and execution. When a documented rule changes, update its test in the same commit.

The lexer fuzz-lite test uses a fixed seed. Do not change the seed without a documented reason.

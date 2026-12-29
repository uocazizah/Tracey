# Tracey

Tracey is a compiler for the Tracey programming language (`.trc` files). It targets AArch64 Linux and is written in Rust (edition 2024). The crate uses only the standard library and sets `#![forbid(unsafe_code)]`. The compiler can emit AArch64 assembly or assemble and link it into a static ELF64 executable.

Tracey is in the bootstrap stage. Syntax, internals, and layout may change without notice. The latest stable release is documented in [CHANGELOG.md](CHANGELOG.md); release channels and the tagging process are in [RELEASE.md](RELEASE.md).

## Quick start

Build the compiler, compile a small program, and run it:

```bash
cargo build --release
printf 'int main() { return 42; }\n' > hello.trc
./target/release/traceyc hello.trc -o hello
./hello
echo "exit=$?"   # 42
```

The full walkthrough is in [docs/usage.md](docs/usage.md).

## Language support

- Built-in types: `int`, `bool`, `char`, `short`, `long`, `float`, `double`, signed and unsigned variants, `size_t`, and pointers.
- Functions with parameters, `void`, forward references, and function pointers.
- Local variables, fixed-size arrays, and file-scope `struct` definitions with member access and positional brace initializers.
- File-scope (global) variables of scalar and pointer types with optional constant initializers and zero initialization.
- Statements: `if`/`else`, `while`, `do`/`while`, `for`, `switch`/`case`/`default`, `break`, `continue`, `goto`, labels, `return`, blocks, and expression statements.
- Expressions: arithmetic, comparisons, logical and bitwise operators, shifts, ternary `?:`, `++`/`--`, assignment and compound assignment, casts such as `(int)value`, indexing, address-of, dereference, and `sizeof` for scalars, pointers, arrays, and structs. Integer literals accept decimal, hexadecimal (`0x`), and binary (`0b`) forms.
- Standard library declarations in `lib/stdio.htrc`: `print`, `printf`, `puts`, `putchar`, `getchar`, `fget`, `fgets`, `scanf`, `scanfs`, `input_int`, and `input_str`.
- Preprocessor directives: `#include`, `#define`, `#undef`, `#ifdef`, `#ifndef`, `#if`, `#elif`, `#else`, `#endif`, `#defined`, `#error`, and `#warning`.
- Internal AArch64 assembler and linker that emit ELF64 objects and executables.

Known limits:

- The target is AArch64 Linux only.
- `switch` falls through and compiles to a comparison chain; there is no jump table.
- Struct parameters are passed by value. Struct returns use the hidden `x8` result pointer.
- Global variables must be scalars or pointers with constant initializers; global arrays, struct values, and function pointers are not supported yet.

## Repository layout

| Path | Contents |
|------|----------|
| `src/` | Compiler library and modules |
| `src/bin/` | `traceyc`, `traceyas`, and `traceyld` drivers |
| `tests/` | Rust integration tests, CLI snapshots, `run.sh`, and `case_*.trc` end-to-end cases |
| `scripts/` | Optional migration helpers |
| `docs/` | Documentation; start at [docs/README.md](docs/README.md) |
| `lib/` | Standard library declarations and notes |
| `runtime/` | Runtime helper notes |

## Building and testing

Requirements: a Rust toolchain with edition 2024 support (Rust 1.85 or later). The end-to-end runner also needs Python 3.

```bash
cargo build                 # debug binaries in target/debug/
cargo build --release       # release binaries in target/release/
cargo test                  # Rust integration tests
cargo clippy --all-targets  # lint check
bash tests/run.sh           # end-to-end suite using target/release/traceyc
bash tests/run.sh target/debug/traceyc
```

See [docs/build.md](docs/build.md) and [docs/testing.md](docs/testing.md) for details.

## Contributing

Read [CONTRIBUTOR.md](CONTRIBUTOR.md) for the workflow and required checks, and follow [AGENTS.md](AGENTS.md) and [docs/maintenance.md](docs/maintenance.md). Keep `docs/` in sync when changing a public rule or diagnostic. Report bugs and propose changes through the GitHub issue forms or a pull request. Security problems go through [SECURITY.md](SECURITY.md), and everyone is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Accessibility

Tracey aims to be usable with screen readers, magnifiers, voice input, and other assistive technology. Documentation uses descriptive headings and link text, and diagnostics avoid color-only signals. If something is a barrier, open an issue or tell the maintainers — see the accessibility section of the [Code of Conduct](CODE_OF_CONDUCT.md#accessibility) and [CONTRIBUTOR.md](CONTRIBUTOR.md#accessibility).

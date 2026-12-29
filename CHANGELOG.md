# Changelog

All notable changes to Tracey are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) from
0.1.0 onward.

Release channels and the release process are described in
[RELEASE.md](RELEASE.md).

## [Unreleased]

Nothing yet.

## [0.2.0] - 2026-12-29

### Added

- File-scope (global) variables of scalar and pointer types with optional
  constant initializers. Globals are visible to every function, can be read
  and written (including compound assignment and `++`/`--`), and are stored
  in eight-byte data slots. Local declarations shadow globals. Global
  arrays, struct values, and function pointers are rejected for now.
- The internal assembler accepts a `.quad` data directive and the linker
  maps the single load segment as writable so global slots can be modified.

## [0.1.2] - 2026-12-28

Patch release for the stable channel.

### Fixed

- Local variable shadowing now resolves by active lexical scope; later sibling scopes no longer shadow earlier ones, and `for`-init declarations stay scoped to their loop.
- Increment and decrement through pointers, array elements, and struct members use the declared width and normalize their expression result.
- Floating-point `<` and `<=` use IEEE-correct condition codes so NaN comparisons are false.
- Local `bool` arrays and `bool *` pointers are supported across parsing, semantic checks, and code generation.
- Struct initializers are analyzed once, avoiding duplicate diagnostics.

### Changed

- Repository Cargo configuration limits compilation to four parallel jobs, and `dev`/`test` profiles omit debug info for faster rebuilds.
- The `release` profile uses `panic = "abort"` and strips debug info for smaller binaries while keeping parallel codegen units.

## [0.1.1] - 2026-12-21

Patch release for the stable channel.

### Added

- Cast expressions, `(type)value`, parsed with lexer rewind so `(x)` stays a
  grouped expression. The internal assembler gained `scvtf`, `fcvt`,
  `fcvtzs`, and `fcvtzu`.
- Implicit widening conversions (integer to integer, integer to `float`/
  `double`, `float` to `double`) in assignment, initialization, struct
  initializers, call arguments, and `return` values.
- `typedef` of inline struct definitions, named or anonymous:
  `typedef struct Point { int x; int y; } Point;`.
- Sign-extending loads `ldrsb`, `ldrsh`, and `ldrsw` (with unscaled negative
  offsets) in the internal assembler.

### Changed

- **Breaking:** narrowing conversions are now errors that require an explicit
  cast such as `(int)value`, instead of `-Wnarrowing` warnings.
- `==` and `!=` accept any two numeric types, not only identical types.
- Unsigned operands use `udiv` for division and modulo and the unsigned
  condition codes for relational comparisons; signed right shifts lower to
  `asr`.
- Scalar locals, array elements, and pointer dereferences load and store using
  the declared width and signedness.

### Fixed

- Whole-struct assignment copies the source storage instead of dereferencing
  the first member (which segfaulted at runtime).
- `&&` and `||` short-circuit instead of evaluating both operands.
- Postfix `++`/`--` no longer clobbers a local in the frame.
- Function-pointer typedef parameters such as `BinOp f` parse correctly.
- Compound assignment to array elements and dereferences updates the target
  instead of emitting nothing.
- Negative `int`, `short`, and `char` struct members, locals, and elements read
  back negative.
- Floating-point and mixed-type operands in binary expressions are promoted
  correctly, and expression types are inferred for calls and compound
  arithmetic.

## [0.1.0] - 2026-12-20

The first tagged release. Tracey is a compilable bootstrap compiler: it
preprocesses, lexes, parses, type-checks, generates AArch64 Linux assembly, and
can assemble and link a static ELF64 executable with its own toolchain.

### Added

- Complete compiler pipeline in Rust (edition 2024): source loading,
  preprocessor, lexer, parser, semantic analysis, AArch64 code generation,
  assembler, linker, and runtime emission.
- Drivers `traceyc` (compiler), `traceyas` (assembler), and `traceyld`
  (linker), with `-O0` to `-O3`, `-S`, `-I`, `-D`, `-W*`, and `-o` options.
- Language support: `int`, `bool`, `char`, `short`, `long`, `float`,
  `double`, signed and unsigned variants, `size_t`, and pointers; functions
  with `void` returns, forward references, and function pointers; local
  variables; fixed-size arrays; file-scope structs with member access, `->`,
  positional brace initializers, and fixed-size array members; `sizeof` for
  scalars, pointers, arrays, and structs; typedefs for arrays, structs, and
  nested pointers.
- Control flow: `if`/`else`, `while`, `do`/`while`, `for`, fall-through
  `switch`, `break`, `continue`, `goto`, labels, blocks, and `return`.
- Expressions: arithmetic, comparison, logical and bitwise operators, shifts,
  ternary `?:`, increment and decrement, assignment and compound assignment,
  indexing, address-of, dereference, and decimal, hexadecimal, and binary
  integer literals.
- Preprocessor: `#include`, `#define`, `#undef`, `#ifdef`, `#ifndef`, `#if`,
  `#elif`, `#else`, `#endif`, `#defined`, `#error`, and `#warning`, including
  definitions supplied with `-D` from the command line.
- Standard library declarations in `lib/stdio.htrc`: `print`, `printf`,
  `puts`, `putchar`, `getchar`, `fget`, `fgets`, `scanf`, `scanfs`, and the
  aliases `input_int` and `input_str`.
- Diagnostics engine with severities, `-W` flags, 1-based source ranges with
  end positions, notes, tips, and fix-it replacements.
- Constant folding at `-O1` and dead branch elimination at `-O2`.
- Internal ELF64 assembler and linker that produce relocatable objects and
  static executables without external tools.
- Integration tests for every module, CLI snapshot tests, and 89 end-to-end
  `tests/case_*.trc` cases executed by `tests/run.sh`.
- Community files: contributor guide, pull request template, interactive issue
  forms, code of conduct, security policy, and accessibility commitments.
- Documentation under `docs/` covering architecture, build, usage, each
  pipeline stage, diagnostics, testing, and maintenance.

### Changed

- The compiler, assembler, linker, runtime emission, and drivers were ported
  from C17 to Rust with `#![forbid(unsafe_code)]`, `std` only, and no build
  script.
- The Rust crate lives at the repository root; `cargo build`, `cargo test`,
  and `cargo clippy --all-targets` replace Kconfig and Make.

### Removed

- The C17 implementation tree, Kconfig build system, Makefiles, CMake modules,
  and C-only CI workflows.
- Legacy C/C++ development history is preserved in Git; see
  [Earlier history](#earlier-history).

### Security

- Bounded local and typedef array sizes.
- Checked arithmetic in codegen frame layout and linker address and
  relocation math.
- Atomic `O_NOFOLLOW` source opens and output-path checks.
- Denied Clippy lints: `unwrap_used`, `expect_used`, and `indexing_slicing`.
- CodeQL analysis for Rust on every push and pull request.

## Earlier history

Tracey was built in public before the first tagged release. The exact sequence
is available with `git log`; notable milestones:

- 2026-06-08: Initial commit.
- 2026-06-09: C bootstrap compiler begins (see #2).
- 2026-07-04: C++ rewrite begins.
- 2026-10-30: Return to C17 with Kconfig and Make.
- 2026-11-02: Modular pipeline and driver extraction.
- 2026-11-14: End-to-end `tests/case_*.trc` suite introduced.
- 2026-12-02: `-O1` constant folding, `-O2` dead branch elimination, and
  diagnostic fix-its.
- 2026-12-03: Struct pointers, `->`, and typedefs for arrays, structs, and
  nested pointers.
- 2026-12-12: `-D` definitions through the pipeline.
- 2026-12-13: `sizeof` and fixed-size array struct members.
- 2026-12-18: Rust rewrite scaffolding and port of every pipeline module.
- 2026-12-19: C17 tree removed; Rust crate moved to the repository root.
- 2026-12-20: Rust rewrite merged (#39); community files, daily Dependabot,
  and `actions/cache` v6.

[Unreleased]: https://github.com/uocazizah/Tracey/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/uocazizah/Tracey/releases/tag/v0.2.0
[0.1.2]: https://github.com/uocazizah/Tracey/releases/tag/v0.1.2
[0.1.1]: https://github.com/uocazizah/Tracey/releases/tag/v0.1.1
[0.1.0]: https://github.com/uocazizah/Tracey/releases/tag/v0.1.0

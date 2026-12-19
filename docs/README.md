# Tracey documentation

This directory documents the Tracey compiler (`traceyc`) and its internal toolchain (`traceyas` and `traceyld`).

## Start here

- Read [usage.md](usage.md) for a walkthrough of the compiler and standard I/O.
- Read [build.md](build.md) to build and test the project.
- Read [architecture.md](architecture.md) for the pipeline and module map.
- Read [testing.md](testing.md) and [maintenance.md](maintenance.md) before changing code.

## Contents

- [architecture.md](architecture.md): pipeline, modules, and data flow.
- [build.md](build.md): requirements, Cargo commands, and binary locations.
- [usage.md](usage.md): CLI examples, language features, and standard I/O.
- [lexer.md](lexer.md): token rules and lexical errors.
- [parser.md](parser.md): grammar, AST rules, and parser limits.
- [semantic.md](semantic.md): type checking and diagnostics.
- [codegen.md](codegen.md): AArch64 code generation and optimizations.
- [assembler.md](assembler.md): accepted assembly syntax and ELF output.
- [linker.md](linker.md): object linking, relocations, and startup stub.
- [diagnostics.md](diagnostics.md): severity levels, warning flags, and rendering.
- [testing.md](testing.md): test suites and how to add cases.
- [maintenance.md](maintenance.md): coding style, formatting, and doc rules.

## Status

Tracey is in the bootstrap stage. It compiles a C-like subset of Tracey to AArch64 Linux assembly and can assemble and link the result without external tools. The compiler runs preprocessing, lexing, parsing, type checking, code generation, assembly, and linking in one pipeline. By default the output executable is named `a.out`.

Planning records for the Rust rewrite are kept under `docs/superpowers/`.

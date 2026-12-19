# Architecture

## Overview

Tracey is a multi-stage compiler written in Rust (edition 2024) with no
`unsafe` code. It compiles `.trc` source files into assembly, and (with the
internal toolchain) into native AArch64 Linux executables.

## Pipeline

```
source file
   |
   v
source::read_source() -- hardened file loading
   |
   v
preprocessor          -- #include, #define, conditionals
   |
   v
lexer                 -- tokens
   |
   v
parser                -- AST (program)
   |
   v
semantic analyzer     -- typed, validated AST
   |
   v
code generator        -- AArch64 assembly text
   |
   v
assembler (optional)  -- ELF64 relocatable object
   |
   v
linker (optional)     -- ELF64 executable
```

## Modules

All modules live under `rust/src/`.

| Module | Location | Responsibility |
|--------|----------|----------------|
| source | `rust/src/source/` | Loads a source file with security checks (symlink rejection, regular-file check, size limits). |
| argument | `rust/src/argument/` | Command-line parser (`--help`, `--version`, `-W*`, `--color`, `-O0..-O3`, `-o`, `-I`, `-D`, `-S`). |
| diagnostics | `rust/src/diagnostics/` | Unified diagnostic engine used by lexer, parser, and semantic stages. |
| preprocessor | `rust/src/preprocessor/` | Textual preprocessor (`#include`, `#define`, `#undef`, `#error`, `#warning`, conditionals, `#defined`). |
| lexer | `rust/src/lexer/` | Byte-oriented lexer producing tokens with line/column info. |
| ast | `rust/src/ast/` | Owned AST types and construction helpers. |
| parser | `rust/src/parser/` | Recursive-descent parser producing an AST. |
| semantic | `rust/src/semantic/` | Scope-aware symbol table and type checker. |
| codegen | `rust/src/codegen/` | Emits AArch64 assembly text. |
| elf | `rust/src/elf/` | ELF64 constants, structures, and little-endian writers. |
| assembler | `rust/src/assembler/` | Minimal AArch64 assembler producing ELF64 relocatable objects. |
| linker | `rust/src/linker/` | Minimal ELF64 AArch64 linker producing executables. |
| runtime | `rust/src/runtime/` | Emits syscall-based runtime helpers (print, input, etc.). |
| pipeline | `rust/src/pipeline/` | Orchestrates the stages for one translation unit. |
| drivers | `rust/src/bin/` | `traceyc`, `traceyas`, and `traceyld` binaries. |

## Data flow

1. `rust/src/bin/traceyc.rs` reads all input files.
2. Each file is preprocessed; preprocessor errors stop that file.
3. Each file is lexed; lexer errors are reported and stop that file.
4. Each file is parsed into a program AST.
5. Semantic analysis validates the AST.
6. Code generation emits assembly text.
7. Assembly from all inputs is concatenated.
8. With `-S`, the text is written to the output file (or stdout). Otherwise
   the internal assembler and linker turn it into an executable named
   `a.out` by default.

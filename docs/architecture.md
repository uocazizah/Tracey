# Architecture

## Overview

Tracey is a multi-stage compiler written in ISO C17. It compiles `.trc`
source files into assembly, and (with the internal toolchain) into native
AArch64 Linux executables.

## Pipeline

```
source file
   |
   v
source::read()        -- hardened file loading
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

| Module | Location | Responsibility |
|--------|----------|----------------|
| source | `general/source/`, `include/tracey/source.h` | Loads a source file with security checks (O_NOFOLLOW, regular-file check, size limits). |
| argument | `general/argument/`, `include/tracey/argument.h` | Command-line parser (`--help`, `--version`, `-W*`, `--color`, `-O0..-O3`, `-o`, `-I`, `-D`, `-S`). |
| diagnostics | `general/diagnostics/`, `include/tracey/diagnostics.h` | Unified diagnostic engine used by lexer, parser, and semantic stages. |
| preprocessor | `general/preprocessor/`, `include/tracey/preprocessor.h` | Textual preprocessor (`#include`, `#define`, `#undef`, `#error`, `#warning`, conditionals, `#defined`). |
| lexer | `general/lexer/`, `include/tracey/lexer.h` | Byte-oriented lexer producing tokens with line/column info. |
| parser | `general/parser/`, `include/tracey/parser.h`, `ast.h` | Recursive-descent parser producing an AST. |
| semantic | `general/semantic/`, `include/tracey/semantic.h` | Scope-aware symbol table and type checker. |
| codegen | `general/codegen/`, `include/tracey/codegen.h` | Emits AArch64 assembly text. |
| assembler | `general/assembler/`, `include/tracey/assembler.h` | Minimal AArch64 assembler producing ELF64 relocatable objects. |
| linker | `general/linker/`, `include/tracey/linker.h` | Minimal ELF64 AArch64 linker producing executables. |
| runtime | `general/runtime/`, `include/tracey/runtime.h` | Emits syscall-based runtime helpers (print, input, etc.). |
| config | `include/tracey/config.h` | Wraps Kconfig-generated macros into typed accessors. |

## Data flow

1. `tools/traceyc/main.c` reads all input files.
2. Each file is preprocessed; preprocessor errors stop that file.
3. Each file is lexed; lexer errors are reported and stop that file.
4. Each file is parsed into a `program` AST.
5. Semantic analysis validates the AST.
6. Code generation emits assembly text.
7. Assembly from all inputs is concatenated.
8. With `-S`, the text is written to the output file (or stdout). Otherwise
   the internal assembler and linker turn it into an executable named
   `a.out` by default.
# Architecture

## Overview

Tracey compiles `.trc` source files to AArch64 Linux assembly, then optionally assembles and links them into a static ELF64 executable. The implementation is Rust (edition 2024) under `src/`, with `#![forbid(unsafe_code)]` on the library and all three binaries.

## Pipeline

```text
source file
  |
  v
source::read_source()   load with path, type, symlink, and size checks
  |
  v
preprocessor            #include, #define, conditionals
  |
  v
lexer                   tokens with line and column positions
  |
  v
parser                  owned Program AST
  |
  v
semantic analyzer       type checks and symbol resolution
  |
  v
code generator          AArch64 assembly text
  |
  v
assembler (optional)    ELF64 relocatable object
  |
  v
linker (optional)       ELF64 executable
```

## Modules

| Module | Location | Responsibility |
|--------|----------|----------------|
| `source` | `src/source/` | Rejects empty paths, symlinks, non-regular files, and files over 65536 bytes. |
| `argument` | `src/argument/` | Parses CLI flags, `--help`, and `--version`; renders help, version, and debug output. |
| `diagnostics` | `src/diagnostics/` | Collects and renders diagnostics with spans, notes, tips, flags, and color. |
| `preprocessor` | `src/preprocessor/` | Expands includes, macros, conditionals, and command-line defines. |
| `lexer` | `src/lexer/` | Produces byte-oriented tokens and reports lexical errors. |
| `ast` | `src/ast/` | Defines owned expression, statement, type, and struct nodes. |
| `parser` | `src/parser/` | Builds a `Program` and enforces parse error, nesting, and size limits. |
| `semantic` | `src/semantic/` | Checks scopes, types, calls, lvalues, labels, and warnings. |
| `codegen` | `src/codegen/` | Emits AArch64 assembly, string literals, and runtime helpers. |
| `elf` | `src/elf/` | Defines ELF64 constants and structures and writes little-endian fields. |
| `assembler` | `src/assembler/` | Encodes the supported AArch64 dialect and writes ELF64 relocatable objects. |
| `linker` | `src/linker/` | Reads relocatable objects, applies relocations, adds a startup stub, and writes executables. |
| `runtime` | `src/runtime/` | Emits the syscall-based print, input, and string helper functions. |
| `pipeline` | `src/pipeline/` | Runs each stage for one source file and collects diagnostics and assembly. |
| drivers | `src/bin/` | `traceyc`, `traceyas`, and `traceyld` executables. |

## Data flow

1. `src/bin/traceyc.rs` loads every input file with `read_source`.
2. `pipeline::process_file` preprocesses one file. Preprocessor errors stop that file.
3. The pipeline lexes the preprocessed text. Lexer errors are printed and stop the file.
4. The parser builds the AST. Parse errors stop the file after diagnostics are rendered.
5. Semantic analysis checks the AST. Errors and warnings reuse the original source text for snippets.
6. Code generation emits one assembly text block per file.
7. `traceyc` concatenates the assembly blocks.
8. With `-S`, the result goes to `-o` or stdout. Otherwise `traceyc` assembles it into an object and links an executable named by `-o` or `a.out`.

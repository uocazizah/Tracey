# Internal Linker

## Overview

`traceyld` is a minimal ELF64 AArch64 linker (`rust/src/linker/`). It combines relocatable objects produced by `traceyas` into a statically linked executable.

## Usage

```bash
traceyld output.elf input1.o [input2.o ...]
traceyld input1.o -o output.elf
traceyld --help
traceyld --version
```

The positional form matches the original tool. Output paths are rejected if
they are empty or contain a `..` component.

## Process

1. Parse each input object.
2. Combine `.text` sections.
3. Collect defined symbols (including local labels).
4. Apply relocations.
5. If no `_start` symbol exists, prepend a runtime startup stub that calls `main` and invokes the `exit` syscall.
6. Write an ELF64 executable with one `PT_LOAD` segment.

## Entry Point

- If `_start` is defined, use it.
- Otherwise use the startup stub (which calls `main`).

## Limitations

- Static linking only.
- No libc or dynamic linking.
- Single text segment (`PT_LOAD`); section headers and a symbol table are
  appended after the loaded image for inspection.

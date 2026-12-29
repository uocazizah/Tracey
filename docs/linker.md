# Internal linker

`traceyld` is a static ELF64 AArch64 linker in `src/linker/`. It combines relocatable objects produced by `traceyas` into an ELF64 executable.

## Usage

```bash
traceyld output.elf input1.o [input2.o ...]
traceyld input1.o -o output.elf
traceyld --help
traceyld --version
```

Both positional and `-o` forms are accepted. Output paths that are empty or contain a `..` component are rejected. Linker diagnostics use the prefix `tracey: linker: `. On failure, `traceyld` prints `Error: linking failed` with a `note:` line and exits with status 1.

## Process

1. Parse each input object and validate section, symbol, and relocation bounds.
2. Align each `.text` section to four bytes and concatenate them.
3. Collect defined symbols. Global definitions are registered first; the first definition of a name wins.
4. Apply relocations. Supported types are `R_AARCH64_JUMP26`, `R_AARCH64_CALL26`, and `R_AARCH64_CONDBR19`. Unknown relocation types are left unchanged.
5. If `_start` is not defined, prepend a 12-byte startup stub that calls `main` and invokes the `exit` system call.
6. Write an ELF64 executable with one `PT_LOAD` segment at `0x400000`; code starts at `0x401000`.

## Entry point

- If `_start` is defined, it is the entry point.
- Otherwise the entry point is the startup stub, which branches to `main` and performs the Linux `exit` syscall.

Symbol values and relocation offsets are checked for overflow before use. Out-of-range symbol values, relocation offsets, or branch displacements produce an error instead of a panic or wrapped instruction.

## Output layout

The executable contains the ELF header, one program header, the loaded image, and appended `.symtab`, `.strtab`, `.shstrtab`, and optional DWARF sections for inspection. Symbol names starting with `.L` and local symbols are omitted from the output symbol table.

## Limitations

- Static linking only; no libc or dynamic loader.
- Single load segment (`PT_LOAD`) holding code, string literals, and global variable slots. The segment is writable (`PF_R | PF_X | PF_W`) because the assembler shares one flat output blob for `.text` and `.data`; separating read-only and writable segments is future work.
- No common-symbol merging, GOT, PLT, or section garbage collection.
- Only the three relocation types emitted by `traceyas` are rewritten.

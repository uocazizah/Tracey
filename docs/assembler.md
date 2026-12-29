# Internal assembler

`traceyas` is a small AArch64 assembler in `src/assembler/`. It translates the assembly dialect emitted by the code generator into ELF64 relocatable objects with DWARF4 line and debug sections.

## Usage

```bash
traceyas <input.s> <output.o>
traceyas <input.s> -o <output.o>
traceyas --help
traceyas --version
```

Both positional and `-o` forms are accepted. Output paths that are empty or contain a `..` component are rejected. On error, `traceyas` prints `Error: ...` and a `note:` line and exits with status 1.

## Supported instructions

- Arithmetic and logical: `mov`, `movk`, `mvn`, `add`, `sub`, `mul`, `msub`, `udiv`, `sdiv`, `neg`, `cmp`, `cset`, `and`, `orr`, `eor`, `lsl`, `lsr`, `asr`.
- Floating point: `fmov`, `fneg`, `fcmp`, `fadd`, `fsub`, `fmul`, `fdiv`, `scvtf`/`ucvtf` (`s`/`d` from `w`/`x`), `fcvt` (`s`/`d` width conversions), `fcvtzs`/`fcvtzu` (`w`/`x` from `s`/`d`).
- Control flow: `ret`, `b`, `bl`, `beq`, `b.<cond>`, `cbz`, `cbnz`, `br`, `blr`.
- Memory: `stp`, `ldp`, `ldr`, `str`, `ldrb`, `strb`, `ldrh`, `strh`, `ldrsb`, `ldrsh`, `ldrsw`, `adr`.
- System: `svc`.

## Directives and labels

- `.text`, `.data`, `.globl name`, `.file`, `.loc`, `.asciz`, `.quad value`.
- `.quad` writes one little-endian 64-bit value (decimal, optional leading `+`/`-`). Invalid values are assembler errors. It is used for global variable slots.
- A line whose last non-blank character is `:` defines a label.
- Other directives are ignored.

The assembler accepts the restricted dialect used by the code generator. It is not a general GNU assembler.

## Output format

Sections share one flat byte blob. Labels, symbols, and relocations use offsets into that blob.

ELF64 relocatable object (`ET_REL`) sections:

- `.text`
- `.symtab`
- `.strtab`
- `.rela.text`
- `.shstrtab`
- `.debug_line`, `.debug_info`, and `.debug_abbrev` when non-empty

## Relocations

- `R_AARCH64_CALL26` (283) for `bl`.
- `R_AARCH64_JUMP26` (282) for `b`.
- `R_AARCH64_CONDBR19` (280) for `beq` and conditional branches.

## Limitations

- Only instruction forms used by the code generator are supported.
- There is no macro support or advanced directive handling.
- The assembler does not interpret struct member layout. The code generator selects width-specific memory instructions for member access. `bool` array members are rejected by the parser and have no code generation form.
- `.asciz` supports `\n`, `\t`, `\r`, `\0`, `\\`, and `\"`. Unknown escapes emit the backslash and process the next byte normally.

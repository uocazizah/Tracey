# Internal Assembler

## Overview

`traceyas` is a minimal AArch64 assembler (`rust/src/assembler/`). It parses
the assembly text produced by the code generator and emits ELF64 relocatable
objects.

## Usage

```bash
traceyas <input.s> <output.o>
traceyas <input.s> -o <output.o>
traceyas --help
traceyas --version
```

The positional form matches the original tool. Input assembly is read as
text; output paths are rejected if they are empty or contain a `..`
component.

## Supported instructions

Arithmetic and logical: `mov`, `movk`, `add`, `sub`, `mul`, `msub`,
`udiv`, `sdiv`, `neg`, `cmp`, `cset`, `and`, `orr`, `eor`.

Floating point: `fmov`, `fneg`, `fcmp`, `fadd`, `fsub`, `fmul`, `fdiv`.

Control flow: `ret`, `b`, `beq`, `bl`, `b.<cond>`, `cbz`, `cbnz`.

Memory: `stp`, `ldp`, `ldr`, `str`, `ldrb`, `strb`, `ldrh`, `strh`, `adr`.

System: `svc`.

## Directives

- `.text`, `.data`
- `.globl name`
- `.file`, `.loc`
- `.asciz`
- `label:`

Other directives are ignored.

## Output format

ELF64 relocatable object (`ET_REL`) with sections:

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

- Only the instruction forms used by the code generator are guaranteed.
- No macro or advanced directive support.
- `lsl`, `lsr`, and `asr` support both register and immediate shift forms;
  `mvn` takes a destination and a source register.
- The assembler does not interpret member layout. The code generator selects
  the width-specific memory forms for member access (`ldrb`/`strb` for
  `char` and scalar `bool`, `ldrh`/`strh` for `short`, and `ldr`/`str`
  otherwise). `bool` array members are rejected by the parser and therefore
  have no code generation form.

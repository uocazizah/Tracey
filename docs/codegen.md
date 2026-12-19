# Code Generation

The code generator lives in `rust/src/codegen/`. Its AArch64 output is
assembled and linked by `rust/src/assembler/` and `rust/src/linker/`.

## Target

AArch64 Linux (System V-like AAPCS64). The generated code is AArch64
regardless of the host the compiler runs on; unsupported architectures are
rejected with an error.

## Conventions

- Return value: `x0`.
- Arguments: `x0`..`x7`.
- Frame pointer: `x29`.
- Link register: `x30`.
- Stack pointer is 16-byte aligned.

## Strategy

- Each function gets a stack frame holding local variables (8 bytes each,
  or the full storage for arrays and structs).
- Expressions are evaluated with a stack-based temporary scheme; results are
  left in `x0`.
- `if`/`while`/`do`/`for` are lowered with labels and conditional branches.
- `switch` is lowered to a chain of comparisons against each case value.
  Case bodies fall through into the following case unless a `break` exits
  the switch.
- Prefix and postfix `++`/`--` load the operand, adjust it, store it back,
  and leave the new value (prefix) or the old value (postfix) in `x0`.
- Shifts are lowered to `lsl` (left) and `lsr` (right) with the amount in a
  register. Bitwise NOT is lowered to `mvn`.
- `return` branches to a function epilogue label.
- Floating-point values use the `s`/`d` registers and `fadd`, `fsub`,
  `fmul`, `fdiv`.
- Pointers and arrays use `ldr`/`str` with byte or word strides.
- Struct locals reserve `struct_def.size` bytes (or `N * size` for an array).
  Member access computes the member address through `cg_gen_addr`, honouring
  the struct size as the array stride, and then loads or stores at the
  declared member width (`ldrb`/`strb` for `char` and scalar `bool`,
  `ldrh`/`strh` for `short`, and `ldr`/`str` with a `w` or `x` register
  otherwise). An array member address uses the same eight-byte
  scalar-element or nested-struct-size stride as a local array. `bool`
  array members are rejected by the parser.
- Frame displacements and member offsets are encoded exactly: offsets that
  do not fit the signed 9-bit load/store field are reached through a scratch
  address, and offsets above the 12-bit add/sub immediate are materialized
  with `movz`/`movk` and applied with the register form. Frames larger than
  4095 bytes are allocated with several immediate subtractions because the
  register form of add/sub cannot name the stack pointer.
- Positional brace initializers evaluate each item and store it at the
  corresponding member offset.
- Function-pointer variables occupy eight bytes. A bare function name lowers
  to its address (`adr`), and a call through a pointer uses `blr`.

## Output

Assembly text using GNU assembler syntax (`.text`, `.globl`, labels). The
compiler emits `.loc` line directives for basic debug information.

## Optimization

The code generator accepts `-O0` through `-O3`. The optimization level is
plumbed from the command line through the pipeline into the codegen context.

- `-O0`: no optimization.
- `-O1` and above: constant folding of integer-only expressions
  (arithmetic, comparisons, logical/bitwise operators, shifts, unary
  operators, and `sizeof`). Non-constant or side-effecting expressions are
  emitted normally.
- `-O2` and above: dead-branch elimination for `if` statements whose
  condition folds to a constant. The untaken branch is not emitted.

`-O3` is accepted but currently behaves like `-O2`.

## Limitations

- Only AArch64 is implemented.
- Calls with more than 8 arguments are supported via the AArch64
  stack-argument ABI (arguments beyond x7 are passed on the stack).
- `sizeof` reports the real size of scalars, pointers, arrays, and structs.
  A local or member array reports its full storage, and a struct reports the
  size recorded in its definition.
- Struct member loads and stores are width-aware by declared type; they are
  not fixed at eight bytes. Array members are addressed with the element
  stride of the array base.
- `switch` bodies compile to sequential code with natural fall-through;
  there is no jump table.
- `scanf`/`scanfs` honour only the first `%d` or `%s` conversion.
- `-Werror` promotes warnings to errors. `-g` is accepted but adds no
  debug information beyond the `.loc` line directives that are always
  emitted.

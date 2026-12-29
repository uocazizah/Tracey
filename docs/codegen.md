# Code generation

The code generator lives in `src/codegen/`. It emits AArch64 assembly text, which `src/assembler/` and `src/linker/` consume when producing an executable.

## Target and conventions

- Target: AArch64 Linux, using System V-like AAPCS64 conventions.
- Return value: `x0`.
- Integer arguments: `x0` through `x7`; further arguments use the stack.
- Frame pointer: `x29`.
- Link register: `x30`.
- Stack pointer: 16-byte aligned.
- Unsupported architectures return `CodegenError::UnsupportedArch`.

Generated code is AArch64 regardless of the host that runs `traceyc`.

## Strategy

- Each function gets a stack frame. Locals use eight-byte slots for scalars and full storage for arrays and structs. Locals are resolved by active lexical scope, so shadowed declarations get distinct stack slots and later sibling scopes do not shadow earlier ones, and `for`-init declarations are scoped to the loop. Scalar local loads and stores use the declared width: `char` uses `ldrsb`/`strb`, `short` uses `ldrsh`/`strh`, `unsigned short` uses `ldrh`/`strh`, `int` uses `ldrsw`/`str w`, `unsigned int` and `float` use `ldr w`/`str w`, and wider types and pointers use `ldr x`/`str x`.
- Expressions leave results in `x0`; temporaries use scratch registers and stack slots where needed.
- `if`, `while`, `do`/`while`, and `for` use labels and conditional branches.
- `switch` lowers to a comparison chain. Case bodies fall through into the next case unless `break` exits the switch.
- Prefix and postfix `++`/`--` load the operand, adjust it, store it back, and leave the new value for prefix or the old value for postfix in `x0`.
- Shifts lower to `lsl`, `asr` for signed right shifts, and `lsr` for unsigned right shifts, with a register or immediate shift amount. Bitwise NOT lowers to `mvn`.
- Integer binary operations convert both operands to their common integer type before the operation and normalize the result back to it; unsigned operands use `udiv` for division and modulo and the unsigned condition codes (`lo`, `hi`, `ls`, `hs`) for relational comparisons, while signed operands use `sdiv` and `lt`, `gt`, `le`, `ge`. Unsigned 32-bit arithmetic wraps by zero-extending the low 32 bits, and signed 32-bit results remain sign-extended. Shifts promote the left operand, normalize it before shifting, and normalize the result afterward.
- `return` branches to the function epilogue label.
- Conversions: integer casts truncate or sign-extend to the target width (`lsl`/`lsr`/`asr`, or `cmp`/`cset` for `bool`); float-to-integer casts use `fcvtzs` for signed and `fcvtzu` for unsigned destinations; integer-to-float casts use `scvtf` for signed and `ucvtf` for unsigned sources. Both choose the 32-bit or 64-bit form from the integer type, and float-to-float uses `fcvt`.
- Floating-point values use `s` and `d` registers with `fadd`, `fsub`, `fmul`, and `fdiv`. Single-precision operations use `s0`/`s1` and double-precision operations use `d0`/`d1`; mixed `float`/`double` operands promote to double before the operation, and mixed integer/floating operands convert to the operation precision.
- Pointers and arrays use `ldr`/`str` with byte or element strides; `bool` arrays and `bool *` pointers load and store bytes (`ldrb`/`strb`); indexing and dereference load and store using the pointee width (`ldrsb`/`strb` for `char`, `ldrsh`/`strh` for `short`, `ldrh`/`strh` for `unsigned short`, `ldrsw`/`str w` for `int`, `ldr w`/`str w` for `unsigned int` and `float`, and `ldr x`/`str x` for 64-bit types including `unsigned long` and `unsigned long long`). Compound assignment on an array element or dereference computes the address once, loads the old value, applies the operation, and stores the result. Floating-point `+=`, `-=`, `*=`, and `/=` use FP registers (`fadd`/`fsub`/`fmul`/`fdiv`) and widen an integer right-hand side to the left-hand precision. Ordered floating comparisons use `mi`/`ls`, so comparisons with a NaN operand are false. Negative frame offsets use the unscaled `ldursb`/`ldursh`/`ldursw` encodings. Increment and decrement through pointers, array elements, and members load and store using the pointee width. `++`/`--` normalize the result to the operand width before storage and as the expression value; postfix returns the original typed value.
- Struct locals reserve `StructDef::size` bytes, or `N * size` for an array. Member access computes the member address through the `gen_addr` helper and uses the declared width: signed members are sign-extended on load (`ldrsb x0` for `char`, `ldrsh x0` for `short`, `ldrsw x0` for `int`), `char` indexing and dereference also load with `ldrsb x0`, unsigned members and scalar `bool` load with `ldrb w0`/`ldrh w0`/`ldr w0`, and stores use `strb`/`strh` or `str` with `w`/`x` registers. Array member addresses use the eight-byte scalar stride or nested struct size. `bool` array members are rejected by the parser.
- Frame displacements and member offsets are encoded without silent truncation. Offsets outside the signed 9-bit load/store field go through a scratch address. Offsets above the 12-bit add/sub immediate use `movz`/`movk` and a register add. Frames larger than 4095 bytes use several immediate stack adjustments.
- Positional brace initializers evaluate each item and store it at the matching member offset.
- Assigning one struct value to another copies `StructDef::size` bytes from the source address to the destination address; the source is lowered with `gen_addr` so it is never confused with a pointer value.
- Function pointer variables occupy eight bytes. A bare function name lowers to its address with `adr`; an indirect call uses `blr`.
- Every local allocation is checked. Overflowing array sizes or frame totals return `CodegenError::FrameTooLarge`.

## Output

Assembly text uses GNU assembler syntax (`.text`, `.file`, `.globl`, labels, `.loc`). String data is emitted in `.data` with `.asciz`. The compiler appends the runtime helper routines from `src/runtime/` when requested.

## Optimization

The code generator accepts `-O0` through `-O3`.

- `-O0`: no optimization.
- `-O1` and above: constant folding for integer-only expressions, including arithmetic, comparisons, logical and bitwise operators, shifts, unary operators, and `sizeof`. Side-effecting or non-constant expressions are emitted normally.
- `-O2` and above: dead-branch elimination for `if` statements whose condition folds to a constant. The untaken branch is not emitted.
- `-O3` currently behaves like `-O2`.

## Global variables

Each file-scope variable gets one eight-byte `.quad` slot in the `.data` area of the flat output blob, labeled `L<module_id>glob_<name>`. The slot starts with the folded constant initializer (zero when none is given) sign- or zero-extended for the declared width. Reads and writes compute the address with `adr` into `x16` and then use the same width- and signedness-specific load and store instructions as locals. Global function pointers and global arrays are rejected during semantic analysis, so code generation only sees scalar, pointer, float, double, and boolean globals.

## Limitations

- AArch64 is the only implemented target.
- `sizeof` reports real scalar, pointer, array, and struct sizes. A local or member array reports full storage; a struct reports the recorded definition size.
- Struct member loads and stores are width-aware by declared type.
- `switch` bodies compile to sequential code with fall-through; there is no jump table.
- `scanf` and `scanfs` process only the first `%d` or `%s` conversion.
- `-Werror` promotes warnings at the diagnostic layer. `-g` is accepted but adds no debug information beyond the `.loc` directives that are always emitted.

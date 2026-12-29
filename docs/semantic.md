# Semantic analysis

`src/semantic/mod.rs` checks the AST before code generation. `analyze(&mut Program, &mut DiagnosticEngine)` returns `true` when no error was recorded.

## Symbol table and types

Scopes form a stack. Each scope maps names to symbols that record type, function or variable kind, arity for functions, and struct identity where applicable. `for`-init declarations are scoped to the loop.

Value types include:

- Integers: `int`, `unsigned int`, `short`, `unsigned short`, `long`, `unsigned long`, `long long`, `unsigned long long`, `char`, and `size_t`.
- Floating point: `float` and `double`.
- Other: `bool`, `void`, struct values, and pointers to scalar (including `bool *`), struct, pointer, or function types.
- Arrays are represented as pointers to their element type, and unsigned arrays and pointers preserve their element signedness (`unsigned int`, `unsigned short`, `unsigned long`, and `unsigned long long` have distinct pointer types). A fixed-size array struct member decays to a pointer to its element type when read as a value; assigning to the whole member is rejected.

The parser resolves `typedef` aliases before analysis. Array aliases keep their element count, struct aliases keep the struct index, and nested pointer aliases use `TypeKind::PtrPtr`. A file-scope struct definition introduces a struct value type with an index that member access uses to find member types. Function pointer types store a `FuncSig` with return and parameter types.

## Checks

- Redeclaration in the same scope and use of undefined identifiers.
- Function calls: existence and arity. Calls through function pointers check arity and parameter types against the recorded signature.
- Arithmetic and bitwise operators: numeric operands; floating results follow the wider type (`double > float`), while integer results use usual arithmetic conversions: `char`, `short`, `unsigned short`, and `bool` promote to `int`, then the higher-rank type wins (`long long`/`unsigned long long`/`size_t` over `long`/`unsigned long` over `int`/`unsigned int`), with mixed signedness following rank and width (for example, `long` and `unsigned int` yield `long`, while `int` and `unsigned int` yield `unsigned int`). Shifts promote the left operand.
- Comparisons: numeric operands producing `bool`.
- Logical operators: `bool` operands producing `bool`.
- Bitwise operators and shifts require integer operands; shift results use the promoted left operand type.
- Equality: matching operand types, or any two numeric types (integer or floating point).
- Assignment, initialization, struct initializer items, call arguments, and `return` values accept the widening conversions: integer to integer, integer to `float`/`double`, and `float` to `double`. Narrowing conversions (`double` to `float`, any float to an integer type, and `long`/`long long` to `int`) are errors in all four contexts (assignment, initialization, call arguments, and `return`) and require an explicit cast such as `(int)value`. `-Wtips` adds a fix-it tip to the error; `-Wno=narrowing` cannot silence it because it is an error, not a warning.
- Casts: `(type)expression` converts numeric operands. The parser accepts scalar and pointer type names, including typedefs and struct tags. Casting between non-numeric types is an error.
- Unary operators: `-` requires numeric input, `!` requires `bool`, and `~` requires an integer.
- `if`, `while`, `do`/`while`, and `for` conditions must be `bool`.
- `switch` conditions must be integer types and case values must be unique.
- `return` values must match the function return type. `void` functions must not return a value.
- `break` must be inside a loop or `switch`; `continue` must be inside a loop.
- `goto` labels must be declared and used inside the function.
- Array indices must be `int`.
- Struct member access requires a struct value and a valid member name. Fixed-size struct arrays, positional brace initializers, and compound assignment to members are supported. Assigning to a whole array member is an error.
- A bare function name decays to a function pointer.

## Global scope and built-ins

Global variables declared at file scope are visible to every function and may appear before or after the functions that use them. A local declaration in an inner scope shadows a global with the same name. Global variables must have a scalar or pointer type; global arrays, struct values, and function pointers are rejected with diagnostics in this bootstrap stage. An optional global initializer must pass the same assignment and narrowing rules as a local initializer and must be a constant expression (integer, boolean, character, or floating-point literal with constant unary/binary operators; identifiers and calls are rejected with `Global initializer must be a constant expression`).

All top-level functions are declared before function bodies are checked, so forward references work.

Built-in functions:

- `print(...)` accepts any argument and prints it. Integer and `char` values print as numbers; strings and `char*` values print as text. Only the first argument is lowered in this bootstrap stage.
- `printf(fmt, ...)` formats a literal format string with `%d` and `%s`.
- `puts(s)` writes a `char*` followed by a newline.
- `putchar(c)` writes one byte.
- `getchar()` returns the next input byte, or `-1` at end of input.
- `fget(buf)` reads a line with no size limit. `fgets(buf, size)` reads a bounded line.
- `scanf(fmt, ...)` reads one value: a leading `%d` reads an integer, and any other conversion reads a string.
- `scanfs(fmt, ...)` is the bounded `scanf` variant and takes the destination size after the pointer.
- `input_int()` returns an `int` and returns `0` on EOF or parse failure.
- `input_str(buf, size)` reads a line into a bounded `char*` buffer and returns the byte count.

## Diagnostics

Diagnostics render through the shared engine in GCC style with source snippets and ranges. The source snippet uses the original file text, not preprocessed output.

```bash
cargo test --test semantic
```

# Parser

Specification and implementation notes for the bootstrap compiler's parser
(`rust/src/parser/`, `rust/src/ast/`).

This document is the reference for what the parser currently accepts. The
lexer and later stages must agree with it; when a rule here changes, update
the tests in `rust/tests/parser.rs` in the same change.

## Model

- Recursive-descent parser producing an owned `Program` AST.
- Operates on the token stream produced by the lexer.
- Errors are reported with source locations; parsing continues where
  possible so multiple errors surface in one pass.

## Grammar (summary)

- Translation unit: a sequence of top-level declarations (functions,
  global variables, structs, typedefs) and preprocessor output.
- Functions: return type, name, parameter list, body block. `void`
  parameters and forward declarations are supported.
- Declarations: type specifiers, declarators, optional initializers.
- Statements: `if`/`else`, `while`, `do`/`while`, `for`,
  `switch`/`case`/`default`, `break`, `continue`, `goto`, labels,
  `return`, blocks, expression statements.
- Expressions: full precedence ladder from assignment up to primary,
  including ternary `?:`, logical, bitwise, shifts, arithmetic,
  comparisons, unary, postfix, and primary (literals, identifiers,
  calls, indexing, member access, parenthesized).

## Notable rules

- `switch` cases fall through unless terminated by `break`.
- Arrays decay to pointers in most contexts.
- Function names decay to function pointers.
- Struct parameters, return values, and pointers are supported; `->` is
  parsed as `(*base).field`.
- A struct member may declare a fixed-size array (`int vals[3];`,
  `char name[8];`, `struct Pair pairs[2];`). Scalar array members use the
  same eight-byte element-slot model as local arrays; struct array members
  use the nested struct's size and alignment. Array members are indexed
  with `[]`.
- `bool` array members are rejected with "bool array members are not
  supported". Scalar `bool` members remain supported. Local `bool` arrays
  are outside this restriction.
- A single member may not exceed `TRACEY_MAX_MEMBER_BYTES` (1 MiB) of
  storage, and a struct may not exceed `TRACEY_MAX_STRUCT_BYTES` (1 MiB)
  after alignment padding. A member that is too large is rejected with
  "Struct member is too large"; a cumulative overflow is rejected with
  "Struct is too large". These limits keep member offsets and frame
  displacements within the ranges the AArch64 backend encodes.
- `typedef` supports arrays (`typedef int A[4];`), struct aliases, function
  pointers, and nested pointer aliases.
- `sizeof` is resolved during code generation and reports the real size of
  scalars, pointers, arrays, and structs.

## Errors and recovery

Errors are reported in GCC style with file:line:col. The parser skips to
a synchronization point (semicolon or closing brace) after an error so
subsequent declarations can still be checked.

Parsing never loops forever. Error recovery guarantees that each recovery
step consumes at least one token, and recovery resumes at the start of the
next statement. After 100 parse errors, the parser emits one final "too many
parse errors" diagnostic and drains the remaining input without reporting
more. Expression and statement nesting is capped at 128 levels with a
diagnostic so deeply nested hostile input cannot overflow the stack.

## Testing

Tests live in `rust/tests/parser.rs`. Run:

```bash
cd rust
cargo test --test parser
```
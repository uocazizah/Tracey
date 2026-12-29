# Parser

The parser and AST live in `src/parser/` and `src/ast/`. This document defines the accepted grammar and parser limits. When a rule changes, update `tests/parser.rs` in the same commit.

## Model

- Recursive-descent parser that produces an owned `Program` AST.
- Consumes the token stream from `Lexer`.
- Reports errors with source spans and continues where possible.

## Grammar summary

- Translation unit: top-level functions, global variables, struct definitions, and typedefs.
- Functions: return type, name, parameter list, and body block. `void` parameters and forward declarations are supported.
- Declarations: type specifiers, declarators, and optional initializers.
- Global variables: a top-level declaration terminated by `;`, such as `int counter = 10;`. A top-level item is parsed as a function when a name is followed by `(`; a `( *name )` declarator followed by `)` and `(` remains a global function-pointer variable.
- Statements: `if`/`else`, `while`, `do`/`while`, `for`, `switch`/`case`/`default`, `break`, `continue`, `goto`, labels, `return`, blocks, and expression statements.
- Expressions: assignment through primary precedence, including ternary `?:`, logical and bitwise operators, shifts, arithmetic, comparisons, unary and postfix forms, casts, calls, indexing, member access, `sizeof`, and parenthesized expressions.

## Notable rules

- `switch` cases fall through unless terminated by `break`.
- Arrays decay to pointers in value contexts.
- Function names decay to function pointers.
- Struct parameters, return values, and pointers are supported. `->` parses as `(*base).field`.
- A struct member may declare a fixed-size array such as `int vals[3];`, `char name[8];`, or `struct Pair pairs[2];`. Scalar array members use eight-byte element slots; struct array members use the nested struct size and alignment. Array members use `[]`.
- `bool` array members are rejected with `bool array members are not supported`. Scalar `bool` members and local `bool` arrays and `bool *` pointers remain allowed.
- A single member may not exceed `MAX_MEMBER_BYTES` (1 MiB). A struct may not exceed `MAX_STRUCT_BYTES` (1 MiB) after alignment padding. Failures report `Struct member is too large` or `Struct is too large`.
- Local and typedef array counts are bounded by `MAX_LOCAL_ARRAY_BYTES` (1 MiB) of storage. Larger arrays report `Array size is too large`. The code generator also checks frame size and returns `CodegenError::FrameTooLarge` instead of overflowing.
- `typedef` supports arrays (`typedef int A[4];`), struct aliases, inline struct definitions (`typedef struct Point { int x; } Point;` and anonymous `typedef struct { int x; } Point;`), function pointers, and nested pointer aliases.
- `sizeof` is resolved during code generation and reports the actual size of scalars, pointers, arrays, and structs.
- A cast is `(type)unary-expression`. The parser tries a cast whenever a parenthesized expression starts with a type keyword, typedef alias, or struct tag; if no `)` follows the type, it rewinds the lexer and reparses the parenthesis as a grouped expression. The lexer exposes `state()`/`rewind()` for that speculation.

## Errors and recovery

Errors render in GCC style with `path:line:col: error message`. After an error, the parser skips to a semicolon or closing brace so later declarations can still be checked.

Parsing always makes progress. Each recovery step consumes at least one token and resumes at the next statement. After `MAX_PARSE_ERRORS` (100) errors, the parser emits a final `too many parse errors` diagnostic and drains the remaining input without reporting more. Expression and statement nesting is capped at 128 levels with a diagnostic, which prevents stack overflow on hostile input.

## Testing

```bash
cargo test --test parser
```

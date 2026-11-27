# Parser

Specification and implementation notes for the bootstrap compiler's parser
(`include/tracey/parser.h`, `include/tracey/ast.h`, `general/parser/`).

This document is the reference for what the parser currently accepts. The
lexer and later stages must agree with it; when a rule here changes, update
the unit tests in `test/test_parser.c` in the same change.

## Model

- Recursive-descent parser producing an AST (`struct program`).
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

- `switch` cases do not fall through.
- Arrays decay to pointers in most contexts.
- Function names decay to function pointers.
- Struct parameters, return values, and pointers are not supported yet.
- `sizeof` is handled in the parser/semantic stage and yields 8 for
  every scalar type.

## Errors and recovery

Errors are reported in GCC style with file:line:col. The parser skips to
a synchronization point (semicolon or closing brace) after an error so
subsequent declarations can still be checked.

## Testing

Unit tests live in `test/test_parser.c`. Run:

```
make test
```
# Struct Member Arrays and Pointers Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let a struct member be a fixed-size array (`int vals[3]`, `char name[8]`, `struct Pair pairs[2]`) that can be written, read, indexed, and used with `sizeof`, while pointer members (`int *p`) are covered by regression tests.

**Architecture:** Member metadata gains an `element_count` (1 for scalar/pointer members, N for arrays). The parser parses an optional `[N]` after the member name and passes the total byte size and element alignment to the existing alignment-aware `tracey_struct_add_member()`. Scalar arrays follow the compiler's existing eight-byte element-slot model (`size = 8*N`, alignment 8), matching local arrays; struct arrays use `N * nested_struct_size` with the nested alignment. The semantic layer decays a member array to a pointer to its element type, and codegen reuses the existing local-array decay/index paths.

**Tech Stack:** ISO C17, GNU Make, `test/test_harness.h` unit suite, `tests/run.sh` end-to-end runner (AArch64 host).

**Spec:** `docs/superpowers/specs/2026-12-12-compiler-hardening-and-data-features-design.md` (Phase 2)

## Global Constraints

- ISO C17, AArch64 Linux only, strict existing warning set (`mk/toolchain.mk`).
- Follow `AGENTS.md`: Allman braces, 4 spaces, no tabs, 100 columns, `p_` pointer prefix.
- One logical change per commit; Conventional Commits in English.
- `make` and `make test` must pass before each commit.
- Never edit `build/`, `compile_commands.json`, `config.h`, or generated Kconfig headers.
- A change to a documented rule updates the matching `docs/` file in the same commit.
- Keep the 8-byte element-slot model for scalar arrays; natural-width storage is a non-goal.
- Struct layout stays natural-aligned; do not add packing.
- Untrusted-input parsing must stay bounded: reject zero/oversized element counts before layout arithmetic.

## Review Focus

- `struct S { int a[0]; };` → a parser diagnostic, never a zero-size member or layout crash.
- `struct S { int a[]; };` → a parser diagnostic, never `element_count == 0` silently reaching layout.
- `struct S { int *p[3]; };` → a clear "array of pointers is not supported" diagnostic, never a miscompiled member.
- An element count that would overflow the size arithmetic (`int a[18446744073709551615];`) → a parser diagnostic, no wrap-around.
- Assigning to a whole array member (`s.vals = 0;`) → a semantic error, never a silent 8-byte overwrite.
- Indexing a `char` member array stores and loads one byte per element (`name[0] = 'h'` then `print(name)` yields `hello`).
- Existing struct behavior and diagnostics are unchanged, including `case_76`'s "Expected struct member name" and all struct e2e cases.

---

### Task 1: AST metadata, parser declarator, and layout

**Files:**
- Modify: `include/tracey/ast.h`
- Modify: `general/ast/ast_program.c`
- Modify: `general/parser/parser_types.c`
- Modify: `test/test_parser.c`
- Modify: `docs/parser.md`

**Interfaces:**
- Consumes: `tracey_parse_type_ex()`, `tracey_parse_int_literal()`, `tracey_parser_expect()`, `tracey_parser_recover()` (all already declared in `general/parser/parser_internal.h`).
- Produces:
  - `struct tracey_struct_member` gains `bool is_array;` and `size_t element_count;`
    (`is_array` distinguishes `int a` from `int a[1]`)
  - new signature:
    ```c
    bool tracey_struct_add_member(struct tracey_struct_def *def, const char *name,
                                  enum tracey_type_kind type, int struct_id,
                                  bool is_array, size_t element_count,
                                  size_t size, size_t alignment);
    ```
  - member arrays are laid out as `8*N`/align 8 for scalars and `N*struct_def.size`/nested alignment for structs; `element_count` is 1 for non-arrays.

- [ ] **Step 1: Write the failing parser tests**

Append to `test/test_parser.c`, above the existing `TEST_MAIN_BEGIN` block:

```c
TEST_CASE(parser_struct_scalar_array_member)
{
    CHECK(parse_source("struct S { int vals[3]; };"));
    CHECK(parse_source("struct S { char name[8]; };"));
}

TEST_CASE(parser_struct_struct_array_member)
{
    CHECK(parse_source("struct I { int a; }; struct S { struct I in[2]; };"));
}

TEST_CASE(parser_struct_array_member_requires_size)
{
    CHECK_FALSE(parse_source("struct S { int vals[]; };"));
}

TEST_CASE(parser_struct_array_member_rejects_zero)
{
    CHECK_FALSE(parse_source("struct S { int vals[0]; };"));
}

TEST_CASE(parser_struct_array_member_rejects_pointer_elements)
{
    CHECK_FALSE(parse_source("struct S { int *vals[3]; };"));
}

TEST_CASE(parser_struct_array_member_rejects_oversized_count)
{
    CHECK_FALSE(parse_source("struct S { int vals[18446744073709551615]; };"));
}
```

Register each new case in the existing `TEST_MAIN_BEGIN("parser")` block with one `TEST_RUN(...)` line.

- [ ] **Step 2: Run the parser test to verify it fails**

Run: `make build/tracey_parser_test && ./build/tracey_parser_test`
Expected: the two positive cases fail (`parser_struct_scalar_array_member` and `parser_struct_struct_array_member`); the negative cases already pass because the parser currently rejects every array member, and they become meaningful regression pins once the suffix is accepted.

- [ ] **Step 3: Add `element_count` to the member record**

In `include/tracey/ast.h`, replace the stale layout comment and extend the struct:

```c
/*
 * Struct member layout.
 *
 * type is the member's element type and struct_id is the nested struct
 * definition when type is TRACEY_TYPE_STRUCT or TRACEY_TYPE_STRUCT_PTR;
 * it is -1 otherwise. is_array is true only for a member declared with an
 * [N] suffix; element_count is 1 for scalar and pointer members and N for
 * a fixed-size array member (so int a and int a[1] stay distinguishable).
 * offset is the byte offset from the start of the struct. Scalar array members use the compiler's eight-byte
 * element-slot model (size 8*N, alignment 8); struct array members use N
 * times the nested definition's size and alignment.
 */
struct tracey_struct_member
{
    enum tracey_type_kind type;
    int struct_id;
    bool is_array;
    size_t element_count;
    char *name;
    size_t offset;
};
```

Update the `tracey_struct_add_member` doc comment (around line 538) to describe `element_count` and the new parameter order.

- [ ] **Step 4: Thread `element_count` through `tracey_struct_add_member`**

In `include/tracey/ast.h` and `general/ast/ast_program.c`, change the signature to the one in Interfaces and set the field explicitly on every inserted member (the members array is grown with `realloc()` and is not zeroed):

```c
    def->members[def->member_count].type = type;
    def->members[def->member_count].struct_id = struct_id;
    def->members[def->member_count].is_array = is_array;
    def->members[def->member_count].element_count = element_count;
```

Reject `element_count == 0` alongside the existing `size == 0 || alignment == 0` guard.

- [ ] **Step 5: Parse the optional `[N]` suffix**

In `general/parser/parser_types.c`, add a file-static helper above `tracey_parse_struct_definition`:

```c
static bool member_type_is_pointer(enum tracey_type_kind type)
{
    switch (type)
    {
        case TRACEY_TYPE_CHAR_PTR:
        case TRACEY_TYPE_INT_PTR:
        case TRACEY_TYPE_SHORT_PTR:
        case TRACEY_TYPE_UNSIGNED_SHORT_PTR:
        case TRACEY_TYPE_LONG_PTR:
        case TRACEY_TYPE_UNSIGNED_LONG_PTR:
        case TRACEY_TYPE_LONG_LONG_PTR:
        case TRACEY_TYPE_UNSIGNED_LONG_LONG_PTR:
        case TRACEY_TYPE_SIZE_T_PTR:
        case TRACEY_TYPE_FLOAT_PTR:
        case TRACEY_TYPE_DOUBLE_PTR:
        case TRACEY_TYPE_STRUCT_PTR:
        case TRACEY_TYPE_FUNC_PTR:
        case TRACEY_TYPE_PTR_PTR:
            return true;
        default:
            return false;
    }
}
```

Inside the member loop, after the name token is captured and `msize`/`malign` are computed, advance past the name and parse the suffix before calling `tracey_struct_add_member()`:

```c
            size_t mcount = 1;
            bool marray = false;

            tracey_parser_advance(parser); /* member name */
            if (tracey_parser_check(parser, TRACEY_TOKEN_LBRACKET))
            {
                unsigned long long count = 0;
                unsigned long long limit;

                tracey_parser_advance(parser);
                if (!tracey_parser_check(parser, TRACEY_TOKEN_INTEGER) ||
                    !tracey_parse_int_literal(&parser->current, &count) || count == 0)
                {
                    tracey_parser_error(parser, "Expected array size", &parser->current);
                    free(mname);
                    tracey_parser_recover(parser);
                    continue;
                }
                tracey_parser_advance(parser);
                if (!tracey_parser_expect(parser, TRACEY_TOKEN_RBRACKET,
                                          "expected ']' after array size"))
                {
                    free(mname);
                    tracey_parser_recover(parser);
                    continue;
                }
                if (member_type_is_pointer(mt))
                {
                    tracey_parser_error(parser, "Array members cannot have pointer elements",
                                        &name_tok);
                    free(mname);
                    tracey_parser_recover(parser);
                    continue;
                }
                limit = (unsigned long long)(SIZE_MAX / 8);
                if (count > limit)
                {
                    tracey_parser_error(parser, "Array size is too large", &name_tok);
                    free(mname);
                    tracey_parser_recover(parser);
                    continue;
                }
                marray = true;
                mcount = (size_t)count;
                if (mt == TRACEY_TYPE_STRUCT)
                {
                    if (msize == 0 || count > (unsigned long long)(SIZE_MAX / msize))
                    {
                        tracey_parser_error(parser, "Array size is too large", &name_tok);
                        free(mname);
                        tracey_parser_recover(parser);
                        continue;
                    }
                    msize *= mcount;
                }
                else
                {
                    msize = 8 * mcount;
                    malign = 8;
                }
            }
```

Remove the existing unconditional `tracey_parser_advance(parser);` at the old line 410 (the advance now happens before the suffix). `SIZE_MAX` requires `<stdint.h>`; add the include at the top of `parser_types.c` if it is not already present. Pass `marray` and `mcount` as the new `is_array` and `element_count` arguments to `tracey_struct_add_member()`.

- [ ] **Step 6: Run the parser test to verify it passes**

Run: `make build/tracey_parser_test && ./build/tracey_parser_test`
Expected: all parser cases pass (including the pre-existing `case`-style tests); no stray diagnostics.

- [ ] **Step 7: Update the parser documentation**

In `docs/parser.md`, after the struct-member rule, add:

```
- A struct member may declare a fixed-size array (`int vals[3];`,
  `char name[8];`, `struct Pair pairs[2];`). Array members use the same
  eight-byte element-slot model as local arrays and are indexed with `[]`.
```

Also remove or correct the stale comment above `tracey_parse_var_decl_as_stmt` in `general/parser/parser_stmt.c` that claims members may not be arrays or pointers.

- [ ] **Step 8: Run the full suite**

Run: `make && make test`
Expected: all unit suites pass; end-to-end reports 80 passed, 0 failed. `case_76` still matches "Expected struct member name".

- [ ] **Step 9: Format and commit**

```bash
clang-format -i include/tracey/ast.h general/ast/ast_program.c general/parser/parser_types.c \
    general/parser/parser_stmt.c test/test_parser.c
git add include/tracey/ast.h general/ast/ast_program.c general/parser/parser_types.c \
    general/parser/parser_stmt.c test/test_parser.c docs/parser.md
git commit -m "feat: parse fixed-size array members in structs"
```

---

### Task 2: Semantic decay, indexing, and assignment rules

**Files:**
- Modify: `general/semantic/semantic_internal.h`
- Modify: `general/semantic/semantic_helpers.c`
- Modify: `general/semantic/semantic_expr.c`
- Modify: `test/test_semantic.c`
- Modify: `docs/semantic.md`

**Interfaces:**
- Consumes: `struct tracey_struct_member.element_count` from Task 1.
- Produces:
  ```c
  enum tracey_type_kind tracey_semantic_decay_array_type(enum tracey_type_kind type);
  ```
  in `semantic_helpers.c`/`semantic_internal.h`. It maps a scalar element type to its `_PTR` kind and returns `TRACEY_TYPE_STRUCT` and pointer types unchanged.

- [ ] **Step 1: Write the failing semantic tests**

Append to `test/test_semantic.c` above `TEST_MAIN_BEGIN`:

```c
TEST_CASE(semantic_struct_array_member_indexing)
{
    CHECK(semantic_ok("struct S { int vals[3]; };"
                      "int main() { struct S s; s.vals[0] = 1; s.vals[1] = 2;"
                      " return s.vals[1]; }"));
}

TEST_CASE(semantic_struct_char_array_member_indexing)
{
    CHECK(semantic_ok("struct S { char buf[4]; };"
                      "int main() { struct S s; s.buf[0] = 'h';"
                      " return s.buf[0]; }"));
}

TEST_CASE(semantic_struct_struct_array_member_field_access)
{
    CHECK(semantic_ok("struct I { int a; }; struct S { struct I in[2]; };"
                      "int main() { struct S s; s.in[1].a = 5;"
                      " return s.in[1].a; }"));
}

TEST_CASE(semantic_struct_array_member_assignment_rejected)
{
    CHECK_FALSE(semantic_ok("struct S { int vals[3]; };"
                            "int main() { struct S s; s.vals = 0; return 0; }"));
}

TEST_CASE(semantic_struct_pointer_member)
{
    CHECK(semantic_ok("struct S { int *p; };"
                      "int main() { struct S s; int x; x = 42; s.p = &x;"
                      " return *s.p; }"));
}
```

Register each in `TEST_MAIN_BEGIN("semantic")`.

- [ ] **Step 2: Run the semantic test to verify it fails**

Run: `make build/tracey_semantic_test && ./build/tracey_semantic_test`
Expected: `semantic_struct_array_member_indexing`, `..._char...`, and `..._struct_array...` fail with "Subscript requires array or pointer"; the assignment-rejection case fails because the assignment is accepted.

- [ ] **Step 3: Add the decay helper**

In `general/semantic/semantic_helpers.c`, implement the same mapping already inlined in `semantic_stmt.c`:

```c
enum tracey_type_kind tracey_semantic_decay_array_type(enum tracey_type_kind type)
{
    switch (type)
    {
        case TRACEY_TYPE_INT:
        case TRACEY_TYPE_UNSIGNED_INT:
            return TRACEY_TYPE_INT_PTR;
        case TRACEY_TYPE_CHAR:
            return TRACEY_TYPE_CHAR_PTR;
        case TRACEY_TYPE_SHORT:
        case TRACEY_TYPE_UNSIGNED_SHORT:
            return TRACEY_TYPE_SHORT_PTR;
        case TRACEY_TYPE_LONG:
        case TRACEY_TYPE_UNSIGNED_LONG:
            return TRACEY_TYPE_LONG_PTR;
        case TRACEY_TYPE_LONG_LONG:
        case TRACEY_TYPE_UNSIGNED_LONG_LONG:
            return TRACEY_TYPE_LONG_LONG_PTR;
        case TRACEY_TYPE_SIZE_T:
            return TRACEY_TYPE_SIZE_T_PTR;
        case TRACEY_TYPE_FLOAT:
            return TRACEY_TYPE_FLOAT_PTR;
        case TRACEY_TYPE_DOUBLE:
            return TRACEY_TYPE_DOUBLE_PTR;
        default:
            return type;
    }
}
```

Declare it in `general/semantic/semantic_internal.h` next to `tracey_is_pointer`.

- [ ] **Step 4: Decay array members in member typing**

In `general/semantic/semantic_expr.c`, `TRACEY_EXPR_MEMBER` currently ends with `return m->type;`. Change it to:

```c
            if (m->is_array)
                return tracey_semantic_decay_array_type(m->type);
            return m->type;
```

- [ ] **Step 5: Reject assignment to a whole array member**

In both assignment paths of `TRACEY_EXPR_BINARY` (plain `TRACEY_BINARY_ASSIGN` around line 277 and the compound-assignment branch around line 388), before the existing member assignability check, insert:

```c
                if (lhs && lhs->kind == TRACEY_EXPR_MEMBER)
                {
                    int msid = tracey_semantic_expr_struct_id(sa, lhs->as.member_expr.base);
                    const struct tracey_struct_member *am =
                        tracey_semantic_member(sa, msid, lhs->as.member_expr.field);

                    if (am != NULL && am->is_array)
                    {
                        tracey_semantic_error(sa, "Cannot assign to an array member", lhs->loc);
                        (void)tracey_semantic_check_expr(sa, e->as.binary_expr.right, fn);
                        return TRACEY_TYPE_INT;
                    }
                }
```

- [ ] **Step 6: Extend the rvalue index mapping**

The rvalue `TRACEY_EXPR_INDEX` case recognizes only `INT_PTR`, `CHAR_PTR`, `FLOAT_PTR`, `STRUCT`, and `DOUBLE_PTR`. Add the same element mappings the assignment-index path already accepts: `SHORT_PTR`/`UNSIGNED_SHORT_PTR` → `SHORT`, `LONG_PTR`/`UNSIGNED_LONG_PTR` → `LONG`, `LONG_LONG_PTR`/`UNSIGNED_LONG_LONG_PTR` → `LONG_LONG`, `SIZE_T_PTR` → `SIZE_T`, `UNSIGNED_INT_PTR` if present → `UNSIGNED_INT`.

- [ ] **Step 7: Run the semantic test to verify it passes**

Run: `make build/tracey_semantic_test && ./build/tracey_semantic_test`
Expected: all semantic cases pass, including the existing struct cases.

- [ ] **Step 8: Update the semantic documentation**

In `docs/semantic.md`:
- In the types section, after "Arrays are represented as pointers to their element type.", add: "A struct member declared as a fixed-size array decays to a pointer to its element type when used as a value; assigning to the whole member is rejected."
- In "Checks performed", replace the false claim "compound assignment to a struct member is rejected" with text stating that compound assignment to a struct member is supported, that fixed-size array members are indexed like local arrays, and that assigning to a whole array member is an error.

- [ ] **Step 9: Run the full suite and commit**

Run: `make && make test`
Expected: 80 passed, 0 failed end-to-end.

```bash
clang-format -i general/semantic/semantic_internal.h general/semantic/semantic_helpers.c \
    general/semantic/semantic_expr.c test/test_semantic.c
git add general/semantic/semantic_internal.h general/semantic/semantic_helpers.c \
    general/semantic/semantic_expr.c test/test_semantic.c docs/semantic.md
git commit -m "feat: analyze fixed-size array struct members"
```

---

### Task 3: Code generation for member-array reads and writes

**Files:**
- Modify: `general/codegen/codegen_internal.h`
- Modify: `general/codegen/codegen_helpers.c`
- Modify: `general/codegen/codegen_expr.c`
- Create: `tests/case_81.trc`, `tests/case_82.trc`

**Interfaces:**
- Consumes: `element_count` from Task 1; the semantic decay decision from Task 2.
- Produces: address decay for member arrays in `cg_gen_expr(TRACEY_EXPR_MEMBER)`, and a corrected `cg_infer_type(TRACEY_EXPR_MEMBER)` that resolves the field through the base struct.

- [ ] **Step 1: Write the failing end-to-end cases**

Create `tests/case_81.trc`:

```
// case_81.trc: struct member int array
// expect_exit: 0
// expect_stdout: 60

struct S
{
    int vals[3];
};

int main()
{
    struct S s;

    s.vals[0] = 10;
    s.vals[1] = 20;
    s.vals[2] = 30;
    print(s.vals[0] + s.vals[1] + s.vals[2]);
    return 0;
}
```

Create `tests/case_82.trc`:

```
// case_82.trc: struct member char array
// expect_exit: 0
// expect_stdout: hello

struct Name
{
    char buf[8];
};

int main()
{
    struct Name n;

    n.buf[0] = 'h';
    n.buf[1] = 'e';
    n.buf[2] = 'l';
    n.buf[3] = 'l';
    n.buf[4] = 'o';
    n.buf[5] = 0;
    print(n.buf);
    return 0;
}
```

- [ ] **Step 2: Run the end-to-end suite to verify it fails**

Run: `make && bash tests/run.sh`
Expected: `case_81` prints the wrong value (member array is loaded as one scalar) and `case_82` fails (the char array is addressed with an eight-byte stride / eight-byte store). Both must be red before implementing.

- [ ] **Step 3: Add the codegen decay helper**

In `general/codegen/codegen_internal.h`, declare:

```c
enum tracey_type_kind cg_decay_array_type(enum tracey_type_kind type);
```

In `general/codegen/codegen_helpers.c`, define it with the same scalar-to-pointer mapping used by `cg_collect_vars_stmt()` (INT/UNSIGNED_INT → INT_PTR, CHAR → CHAR_PTR, SHORT/UNSIGNED_SHORT → SHORT_PTR, LONG/UNSIGNED_LONG → LONG_PTR, LONG_LONG/UNSIGNED_LONG_LONG → LONG_LONG_PTR, SIZE_T → SIZE_T_PTR, FLOAT → FLOAT_PTR, DOUBLE → DOUBLE_PTR, everything else unchanged).

- [ ] **Step 4: Fix member type inference and decay the read**

In `general/codegen/codegen_helpers.c`, replace the `TRACEY_EXPR_MEMBER` case of `cg_infer_type()` with a lookup through the base struct:

```c
        case TRACEY_EXPR_MEMBER:
        {
            int base_sid = cg_infer_struct_id(ctx, e->as.member_expr.base);
            const struct tracey_struct_member *m =
                cg_member(ctx, base_sid, e->as.member_expr.field);

            if (m == NULL)
                return TRACEY_TYPE_INT;
            if (m->is_array)
                return cg_decay_array_type(m->type);
            return m->type;
        }
```

In `general/codegen/codegen_expr.c`, `cg_gen_expr()` `TRACEY_EXPR_MEMBER` (around line 846), return the address instead of a load when the member is an array:

```c
            if (m != NULL && m->is_array)
            {
                cg_gen_addr(ctx, e);
                return;
            }
```

- [ ] **Step 5: Make index stores use the element stride and width**

In `general/codegen/codegen_expr.c`, the assignment-to-`TRACEY_EXPR_INDEX` branch (around line 921) hardcodes stride 8 and always stores eight bytes. Replace the stride and store with:

```c
                    enum tracey_type_kind bt =
                        cg_infer_type(ctx, ix->as.index_expr.base);
                    int stride = 8;

                    if (bt == TRACEY_TYPE_CHAR_PTR)
                        stride = 1;
                    else if (bt == TRACEY_TYPE_STRUCT)
                    {
                        int sid = cg_infer_struct_id(ctx, ix->as.index_expr.base);

                        if (sid >= 0 && ctx->program != NULL &&
                            (size_t)sid < ctx->program->struct_count)
                            stride = (int)ctx->program->structs[sid].size;
                        if (stride <= 0)
                            stride = 8;
                    }
```

and at the final store:

```c
                    if (bt == TRACEY_TYPE_CHAR_PTR)
                        cg_emit(ctx, "strb w0, [x1]");
                    else
                        cg_emit(ctx, "str x0, [x1]");
```

Everything between the base evaluation and the store keeps its current instruction sequence; only the `mov x2, #8` becomes `cg_emitf(ctx, "mov x2, #%d", stride)`.

- [ ] **Step 6: Run the end-to-end suite to verify it passes**

Run: `make && bash tests/run.sh`
Expected: `case_81` prints `60`, `case_82` prints `hello`, and the suite reports 0 failures.

- [ ] **Step 7: Run the full suite and commit**

Run: `make && make test`
Expected: all unit suites and all 82 end-to-end cases pass.

```bash
clang-format -i general/codegen/codegen_internal.h general/codegen/codegen_helpers.c \
    general/codegen/codegen_expr.c
git add general/codegen/codegen_internal.h general/codegen/codegen_helpers.c \
    general/codegen/codegen_expr.c tests/case_81.trc tests/case_82.trc
git commit -m "feat: generate code for struct member arrays"
```

---

### Task 4: `sizeof`, remaining member shapes, and layout docs

**Files:**
- Modify: `general/codegen/codegen_expr.c`
- Create: `tests/case_83.trc`, `tests/case_84.trc`, `tests/case_85.trc`, `tests/case_86.trc`
- Modify: `docs/usage.md`, `docs/codegen.md`, `docs/assembler.md`

**Interfaces:**
- Consumes: `cg_member()`, `cg_infer_struct_id()`, `cg_type_size()` from earlier tasks.
- Produces: `sizeof` of an array member returns its full storage (8*N for scalar arrays, N*nested size for struct arrays).

- [ ] **Step 1: Write the failing end-to-end cases**

Create `tests/case_83.trc`:

```
// case_83.trc: sizeof a struct member array
// expect_exit: 24

struct S
{
    int vals[3];
};

int main()
{
    struct S s;

    return sizeof(s.vals);
}
```

Create `tests/case_84.trc`:

```
// case_84.trc: struct member struct array
// expect_exit: 0
// expect_stdout: 33

struct Pair
{
    int x;
    int y;
};

struct Row
{
    struct Pair pairs[2];
};

int main()
{
    struct Row r;

    r.pairs[0].x = 10;
    r.pairs[0].y = 20;
    r.pairs[1].x = 1;
    r.pairs[1].y = 2;
    print(r.pairs[0].x + r.pairs[0].y + r.pairs[1].x + r.pairs[1].y);
    return 0;
}
```

Create `tests/case_85.trc`:

```
// case_85.trc: struct pointer member
// expect_exit: 0
// expect_stdout: 42

struct Holder
{
    int *p;
};

int main()
{
    struct Holder h;
    int x;

    x = 42;
    h.p = &x;
    print(*h.p);
    return 0;
}
```

Create `tests/case_86.trc`:

```
// case_86.trc: nested struct containing an array member
// expect_exit: 0
// expect_stdout: 9

struct Inner
{
    int vals[2];
};

struct Outer
{
    int tag;
    struct Inner in;
};

int main()
{
    struct Outer o;

    o.tag = 4;
    o.in.vals[0] = 2;
    o.in.vals[1] = 3;
    print(o.tag + o.in.vals[0] + o.in.vals[1]);
    return 0;
}
```

- [ ] **Step 2: Run the end-to-end suite to verify the failures**

Run: `make && bash tests/run.sh`
Expected: `case_83` exits 8 instead of 24 (one element), and at least one of `case_84`/`case_86` fails if the struct stride path is incomplete. `case_85` is expected to pass already (pointer members are supported); leave it as a regression pin.

- [ ] **Step 3: Implement `sizeof` of an array member**

In `general/codegen/codegen_expr.c`, add a file-static helper near the top:

```c
static bool cg_member_array_size(struct tracey_codegen_ctx *ctx,
                                 const struct tracey_expr *e, size_t *p_size)
{
    int base_sid;
    const struct tracey_struct_member *m;
    size_t size;

    if (ctx == NULL || e == NULL || p_size == NULL || e->kind != TRACEY_EXPR_MEMBER)
        return false;
    base_sid = cg_infer_struct_id(ctx, e->as.member_expr.base);
    m = cg_member(ctx, base_sid, e->as.member_expr.field);
    if (m == NULL || !m->is_array)
        return false;
    if (m->type == TRACEY_TYPE_STRUCT)
    {
        if (m->struct_id < 0 || ctx->program == NULL ||
            (size_t)m->struct_id >= ctx->program->struct_count)
            return false;
        size = m->element_count * ctx->program->structs[m->struct_id].size;
    }
    else
        size = 8 * m->element_count;
    *p_size = size;
    return true;
}
```

Use it in both `sizeof` paths: `cg_eval_const()` (`TRACEY_EXPR_SIZEOF`, around line 202) and `cg_gen_expr()` (`TRACEY_EXPR_SIZEOF`, around line 1338). In each, before the generic inference:

```c
            else if (e->as.sizeof_expr.operand != NULL &&
                     cg_member_array_size(ctx, e->as.sizeof_expr.operand, &sz))
            {
                /* array member size already computed */
            }
```

Adjust the surrounding if/else structure so `sz` keeps the helper's value instead of being overwritten.

- [ ] **Step 4: Run the end-to-end suite to verify it passes**

Run: `make && bash tests/run.sh`
Expected: `case_83` exits 24; `case_84`, `case_85`, and `case_86` all pass. If `case_84` or `case_86` fails on a struct-array stride, fix the stride selection (the `TRACEY_TYPE_STRUCT` branch in `cg_gen_addr()`'s index case already resolves the element struct id through `cg_infer_struct_id()`).

- [ ] **Step 5: Update user and layout documentation**

In `docs/usage.md`, extend the struct paragraph:

```
A struct member may be a fixed-size array (`int vals[3];`) or a pointer
(`int *p;`). Array members are indexed with `[]` and use the same eight-byte
element-slot model as local arrays in this bootstrap stage.
```

In `docs/codegen.md`, correct the stale claims that member access always loads/stores eight bytes and that `sizeof` is always 8: state that member loads/stores are width-aware by declared type, and that `sizeof` reports the real size of scalars, pointers, arrays, and structs.

In `docs/assembler.md`, correct the corresponding stale lines about member access and array/member width in its limitations section.

- [ ] **Step 6: Run the full suite and commit**

Run: `make && make test`
Expected: all unit suites pass; end-to-end reports 86 passed, 0 failed.

```bash
clang-format -i general/codegen/codegen_expr.c
git add general/codegen/codegen_expr.c tests/case_83.trc tests/case_84.trc \
    tests/case_85.trc tests/case_86.trc docs/usage.md docs/codegen.md docs/assembler.md
git commit -m "feat: support sizeof and struct-array members"
```

---

## Self-Review

- **Spec coverage:** `element_count` (Task 1 Step 3), parser `[N]` (Task 1 Step 5), 8-byte scalar array layout (Task 1 Step 5), semantic decay/index (Task 2), codegen offset/index stride (Task 3), comments and docs (Tasks 1, 2, 4). Spec tests map to: `int vals[3]` → case_81; `char name[8]` → case_82; pointer member → case_85; nested struct with array → case_86; struct array member → case_84.
- **Review Focus coverage:** zero count (Task 1 test), missing size (Task 1 test), pointer elements (Task 1 test), overflow (Task 1 test), whole-array assignment (Task 2 test), char byte semantics (Task 3 case_82), existing diagnostics (Task 1 Step 8).
- **Type consistency:** `element_count` is `size_t` in the AST and passed as `size_t` to `add_member`; `cg_decay_array_type` and `tracey_semantic_decay_array_type` share the same mapping names; `cg_member_array_size` uses the AST field added in Task 1.
- **Rulings recorded:** array-of-pointer members are rejected (out of scope: the spec allows "an array or a pointer", not both); `is_array` is stored explicitly so `int a` and `int a[1]` stay distinguishable; struct array members use `N * nested size` mirroring local struct arrays; whole-array-element struct assignment is not extended (pre-existing limitation, not tested).
- **Proportion:** four tasks; code blocks are limited to the parser control flow and the two non-obvious codegen fixes.

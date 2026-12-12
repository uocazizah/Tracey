# Parser Robustness Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make every malformed input terminate with bounded diagnostics instead of hanging the parser.

**Architecture:** Give the parser a monotonic token counter, add a recovery helper that guarantees forward progress, wire it into every loop that can spin, and cap parse diagnostics. Then add unit and end-to-end regressions plus a timeout in the test runner.

**Tech Stack:** ISO C17, GNU Make, AArch64 Linux target.

**Spec:** `docs/superpowers/specs/2026-12-12-compiler-hardening-and-data-features-design.md`

## Global Constraints

- ISO C17 only; no tabs, no C++ constructs.
- AArch64 Linux only; do not add other targets.
- Allman braces, 4-space indentation, `p_` prefix for pointer parameters.
- Every change must pass `make` and `make test`.
- Diagnostics go through `tracey_diag_emit`; never raw `printf` for compiler errors.
- One logical change per commit; update `docs/` in the same change as behavior.

## Review Focus

- A statement keyword at file scope (`return`, `if`, `while`) must terminate with a diagnostic, never spin.
- A statement keyword inside a struct member list must terminate with a diagnostic.
- A long run of invalid tokens must stop after a bounded number of diagnostics.
- Recovery after a bad statement must resume at the next statement keyword, not swallow the rest of the function.
- An error immediately before EOF or before `}` must terminate without reading past the end.

---

### Task 1: Progress counter and top-level recovery

**Files:**
- Modify: `include/tracey/parser.h`
- Modify: `general/parser/parser_internal.h`
- Modify: `general/parser/parser.c`
- Modify: `general/parser/parser_decl.c`
- Test: `test/test_parser.c`

**Interfaces:**
- Consumes: existing `tracey_parser_advance`, `tracey_parser_synchronize`.
- Produces:
  - `struct tracey_parser` field `size_t token_index;`
  - `void tracey_parser_recover(struct tracey_parser *p_parser);`

- [ ] **Step 1: Write the failing tests**

Add to `test/test_parser.c` after `parser_syntax_error_reported`:

```c
TEST_CASE(parser_file_scope_return_terminates)
{
    CHECK_FALSE(parse_source("return 0;"));
}

TEST_CASE(parser_file_scope_if_terminates)
{
    CHECK_FALSE(parse_source("if (x) { }"));
}

TEST_CASE(parser_file_scope_while_terminates)
{
    CHECK_FALSE(parse_source("while (1) { }"));
}
```

- [ ] **Step 2: Run the tests to verify they hang before the fix**

Run: `timeout 10 ./build/tracey_parser_test`
Expected before the fix: exit code 124 (timeout), proving the non-progress bug.
If the binary is stale, run `make build/tracey_parser_test` first.

- [ ] **Step 3: Add the token counter**

In `include/tracey/parser.h`, add to `struct tracey_parser`:

```c
    size_t token_index;
```

In `tracey_parser_advance()` in `general/parser/parser.c`, increment it on every call:

```c
    parser->token_index++;
```

- [ ] **Step 4: Add the recovery helper**

In `general/parser/parser_internal.h`:

```c
void tracey_parser_recover(struct tracey_parser *p_parser);
```

In `general/parser/parser.c`, after `tracey_parser_synchronize`:

```c
/*
 * Recovery for loops whose next action may consume nothing: file scope and
 * struct member lists. Block and switch loops use synchronize() directly,
 * because the following tracey_parse_statement consumes its first token.
 * RBRACE and EOF are left for the caller's loop condition.
 */
void tracey_parser_recover(struct tracey_parser *p_parser)
{
    size_t before;

    if (p_parser == NULL)
        return;
    before = p_parser->token_index;
    tracey_parser_synchronize(p_parser);
    if (p_parser->token_index == before && p_parser->has_current &&
        p_parser->current.type != TRACEY_TOKEN_EOF &&
        p_parser->current.type != TRACEY_TOKEN_RBRACE)
        tracey_parser_advance(p_parser);
}
```

- [ ] **Step 5: Use recovery at the top level**

In `general/parser/parser_decl.c`, replace the three
`tracey_parser_synchronize(parser);` calls in `tracey_parser_parse` with
`tracey_parser_recover(parser);`. Keep the existing semicolon and `}`
consumption after them.

- [ ] **Step 6: Run the tests**

Run: `timeout 10 ./build/tracey_parser_test`
Expected: PASS, no timeout.

- [ ] **Step 7: Commit**

```bash
git add include/tracey/parser.h general/parser/parser_internal.h \
        general/parser/parser.c general/parser/parser_decl.c test/test_parser.c
git commit -m "fix: guarantee parser progress at file scope"
```

---

### Task 2: Recovery in struct members, blocks, and switch bodies

**Files:**
- Modify: `general/parser/parser_types.c`
- Modify: `general/parser/parser_stmt.c`
- Modify: `general/parser/parser.c`
- Test: `test/test_parser.c`

**Interfaces:**
- Consumes: `tracey_parser_recover` from Task 1.
- Produces: no new symbols; behavior only.

- [ ] **Step 1: Write the failing tests**

Add to `test/test_parser.c`:

```c
TEST_CASE(parser_struct_member_statement_terminates)
{
    CHECK_FALSE(parse_source("struct S { return; }; int main() { return 0; }"));
}

TEST_CASE(parser_unterminated_block_terminates)
{
    CHECK_FALSE(parse_source("int main() {"));
}

TEST_CASE(parser_unterminated_struct_terminates)
{
    CHECK_FALSE(parse_source("struct S {"));
}
```

- [ ] **Step 2: Run the tests to verify the struct case hangs**

Run: `timeout 10 ./build/tracey_parser_test`
Expected before the fix: exit code 124 on the struct-member case.

- [ ] **Step 3: Replace raw synchronization with recovery**

In `general/parser/parser_types.c`, replace the two
`tracey_parser_synchronize(parser);` calls with
`tracey_parser_recover(parser);`, because the member loop retries
`tracey_parse_type_ex`, which consumes nothing when the current token is a
statement keyword.

Keep the three calls in `general/parser/parser_stmt.c` on
`tracey_parser_synchronize`. Those loops parse another statement next, and
`tracey_parse_statement` consumes its first token; forcing an advance
there would skip a valid statement.

- [ ] **Step 4: Align the synchronization resume set**

In `tracey_parser_synchronize()` in `general/parser/parser.c`, extend the
early-return condition so it stops at every statement start handled by
`tracey_parse_statement()`:

```c
        if (parser->current.type == TRACEY_TOKEN_LBRACE ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_IF ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_WHILE ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_DO ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_FOR ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_SWITCH ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_BREAK ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_CONTINUE ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_GOTO ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_RETURN ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_INT ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_BOOL ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_VOID ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_CHAR ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_FLOAT ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_DOUBLE ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_LONG ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_SHORT ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_SIGNED ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_UNSIGNED ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_SIZE_T ||
            parser->current.type == TRACEY_TOKEN_KEYWORD_STRUCT)
            return;
```

Do not add `TYPEDEF`, `ELSE`, `CASE`, or `DEFAULT`: `tracey_parse_statement`
does not consume them as statement starts, so returning there would make a
block loop spin.

- [ ] **Step 5: Add the resume-set test**

Add a helper to `test/test_parser.c`:

```c
static size_t parse_source_function_count(const char *src)
{
    struct tracey_lexer lexer;
    struct tracey_parser parser;
    struct tracey_program program;
    size_t count;

    tracey_lexer_init(&lexer, src, strlen(src));
    tracey_parser_init(&parser, &lexer);
    (void)tracey_parser_parse(&parser, &program);
    count = program.function_count;
    tracey_program_free(&program);
    tracey_parser_free(&parser);
    return count;
}

TEST_CASE(parser_recovers_at_statement_start)
{
    const char *src = "int main() { int x = ; for (int i = 0; i < 1; i = i + 1) { } }";
    CHECK(parse_source_function_count(src) == 1);
}
```

- [ ] **Step 6: Run the tests**

Run: `timeout 10 ./build/tracey_parser_test`
Expected: PASS, no timeout.

- [ ] **Step 7: Commit**

```bash
git add general/parser/parser_types.c general/parser/parser_stmt.c \
        general/parser/parser.c test/test_parser.c
git commit -m "fix: guarantee parser progress in nested recovery"
```

---

### Task 3: Bound parse diagnostics

**Files:**
- Modify: `include/tracey/parser.h`
- Modify: `general/parser/parser.c`
- Modify: `general/parser/parser_decl.c`
- Modify: `docs/parser.md`
- Test: `test/test_parser.c`

**Interfaces:**
- Consumes: `struct tracey_parser.token_index` from Task 1.
- Produces: `#define TRACEY_MAX_PARSE_ERRORS 100`, field
  `bool too_many_errors;`, and a drain in `tracey_parser_parse`.

- [ ] **Step 1: Write the failing test**

Add to `test/test_parser.c`:

```c
static size_t parse_error_count(const char *src)
{
    struct tracey_lexer lexer;
    struct tracey_parser parser;
    struct tracey_program program;
    size_t count;

    tracey_lexer_init(&lexer, src, strlen(src));
    tracey_parser_init(&parser, &lexer);
    (void)tracey_parser_parse(&parser, &program);
    count = parser.error_count;
    tracey_program_free(&program);
    tracey_parser_free(&parser);
    return count;
}

TEST_CASE(parser_error_count_bounded)
{
    char src[4096];
    size_t i;

    src[0] = '\0';
    strcat(src, "int main() { ");
    for (i = 0; i < 200; i++)
        strcat(src, "int x = ; ");
    strcat(src, "}");

    CHECK_FALSE(parse_source(src));
    CHECK(parse_error_count(src) <= TRACEY_MAX_PARSE_ERRORS + 1);
}
```

Each `int x = ;` produces exactly one parse error and its own recovery
point, so the input really crosses the cap.

- [ ] **Step 2: Run the test to verify it fails**

Run: `timeout 10 ./build/tracey_parser_test`
Expected: the build fails because `TRACEY_MAX_PARSE_ERRORS` is not defined
yet.

- [ ] **Step 3: Add the limit and the flag**

In `include/tracey/parser.h`, above `struct tracey_parser`:

```c
#define TRACEY_MAX_PARSE_ERRORS 100
```

Add to `struct tracey_parser`:

```c
    bool too_many_errors;
```

- [ ] **Step 4: Stop recording after the limit**

At the start of `tracey_parser_error_loc()` in `general/parser/parser.c`,
before emitting anything:

```c
    if (parser->error_count >= TRACEY_MAX_PARSE_ERRORS)
    {
        if (!parser->too_many_errors)
        {
            parser->too_many_errors = true;
            tracey_diag_emit(&parser->diag, TRACEY_DIAG_ERROR, NULL,
                             line, column, end_line, end_column,
                             "too many parse errors; stopping");
        }
        return;
    }
```

- [ ] **Step 5: Drain at EOF once the limit is hit**

At the top of the `while` loop in `tracey_parser_parse()`
(`general/parser/parser_decl.c`):

```c
        if (parser->too_many_errors)
        {
            while (parser->has_current &&
                   parser->current.type != TRACEY_TOKEN_EOF)
                tracey_parser_advance(parser);
            break;
        }
```

- [ ] **Step 6: Document the limit**

Add to `docs/parser.md`:

```markdown
## Error recovery

Parsing never loops forever. `tracey_parser_recover` guarantees that each
recovery step consumes at least one token, and recovery resumes at the
start of the next statement. After 100 parse errors
(`TRACEY_MAX_PARSE_ERRORS`), the parser emits one final "too many parse
errors" diagnostic and drains the remaining input without reporting more.
```

- [ ] **Step 7: Run the tests**

Run: `timeout 10 ./build/tracey_parser_test`
Expected: PASS.

- [ ] **Step 8: Commit**

```bash
git add include/tracey/parser.h general/parser/parser.c \
        general/parser/parser_decl.c docs/parser.md test/test_parser.c
git commit -m "fix: bound parser diagnostics per file"
```

---

### Task 4: End-to-end regressions and test timeout

**Files:**
- Create: `tests/case_73.trc`
- Create: `tests/case_74.trc`
- Create: `tests/case_75.trc`
- Create: `tests/case_76.trc`
- Modify: `tests/run.sh`

**Interfaces:**
- Consumes: parser behavior from Tasks 1-3.
- Produces: no symbols; regression coverage only.

- [ ] **Step 1: Add the regression cases**

`tests/case_73.trc`:

```c
// case_73.trc: file-scope return must not hang
// expect_stderr: Expected function name
return 0;
```

`tests/case_74.trc`:

```c
// case_74.trc: file-scope if must not hang
// expect_stderr: Expected function name
if (1) { }
```

`tests/case_75.trc`:

```c
// case_75.trc: file-scope while must not hang
// expect_stderr: Expected function name
while (1) { }
```

`tests/case_76.trc`:

```c
// case_76.trc: statement keyword in struct member must not hang
// expect_stderr: Expected struct member name
struct S { return; };
```

- [ ] **Step 2: Add a timeout to the compile step**

In `tests/run.sh`, change the compile invocation to:

```bash
    timeout 15 "$TRACYC" $compile_flags "$trc" -o "$bin" 2>"$errfile"
```

- [ ] **Step 3: Run the end-to-end suite**

Run: `make test-e2e`
Expected: `case_73` through `case_76` PASS, and the summary reports
`0 failed`.

- [ ] **Step 4: Commit**

```bash
git add tests/case_73.trc tests/case_74.trc tests/case_75.trc \
        tests/case_76.trc tests/run.sh
git commit -m "test: add parser hang regression cases"
```

---

### Task 5: Full verification

**Files:** none.

**Interfaces:** none.

- [ ] **Step 1: Build**

Run: `make`
Expected: exit code 0.

- [ ] **Step 2: Run the full suite**

Run: `make test`
Expected: all unit tests and end-to-end cases pass; no timeout.

- [ ] **Step 3: Re-run the original hang inputs manually**

```bash
d=$(mktemp -d)
printf 'return 0;\n' > "$d/a.trc"
printf 'if (x) {}\n' > "$d/b.trc"
printf 'while (1) {}\n' > "$d/c.trc"
printf 'struct S { return; };\n' > "$d/d.trc"
for f in a b c d; do
    timeout 5 ./build/traceyc "$d/$f.trc" -S -o /dev/null >/dev/null 2>&1
    echo "$f exit=$?"
done
```

Expected: every exit code is non-zero and none is 124.

- [ ] **Step 4: Confirm a clean tree except the plan and spec**

Run: `git status --short`
Expected: only the plan and spec are untracked if they were not committed;
no build output is staged.

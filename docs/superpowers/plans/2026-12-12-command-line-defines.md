# Command-Line Defines (`-D`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `-D NAME` and `-D NAME=value` seed the preprocessor macro table from the command line without shifting diagnostic line numbers.

**Architecture:** The driver already parses `-D` into `struct tracey_args.defines` but never forwards it. Add `defines`/`define_count` to `struct tracey_compile_options` and `struct tracey_preprocessor_config`, then have `tracey_preprocess()` apply them to the macro table immediately after `tracey_macro_table_init()` and before recursive preprocessing. No synthetic source text is injected, so line numbers stay exact.

**Tech Stack:** ISO C17, GNU Make, the existing `test_harness.h` unit-test harness and `tests/run.sh` end-to-end runner.

**Spec:** `docs/superpowers/specs/2026-12-12-compiler-hardening-and-data-features-design.md` (Phase 1)

## Global Constraints

- ISO C17, AArch64 Linux only, strict existing warning set (`mk/toolchain.mk`).
- Follow `AGENTS.md`: Allman braces, 4 spaces, no tabs, 100 columns, `p_` pointer prefix.
- One logical change per commit; Conventional Commits in English.
- `make` and `make test` must pass before each commit.
- Never edit `build/`, `compile_commands.json`, `config.h`, or generated Kconfig headers.
- Command-line defines must be applied by seeding the macro table, never by prepending `#define` text to the source (that would shift diagnostics).
- A malformed `-D` argument emits a warning and is skipped; it never aborts the compile.
- The defines array is borrowed; it must remain valid for the duration of `tracey_preprocess()`.

## Review Focus

- `-D NAME=` with an empty value: `NAME` must be defined with an empty replacement, not rejected as malformed.
- `-D EXPR=a=b`: the value is everything after the **first** `=` (`a=b`), not just `a`.
- Malformed definitions (`-D 1BAD=2`, `-D =x`, `-D ""`): warn, skip, continue compiling; no crash and no false diagnostic.
- Duplicate names (`-D VALUE=1 -D VALUE=2`): the last definition wins.
- A source `#define VALUE 9` after a `-D VALUE=1` seed: the source definition wins silently.
- Diagnostic line numbers: a `-D` argument must not add source lines, so an error on line 9 stays reported at line 9.

---

### Task 1: Apply defines inside the preprocessor

**Files:**
- Modify: `include/tracey/preprocessor.h`
- Modify: `general/preprocessor/preprocessor_internal.h`
- Modify: `general/preprocessor/preprocessor_util.c`
- Modify: `general/preprocessor/preprocessor.c`
- Create: `test/test_preprocessor.c`
- Modify: `mk/sources.mk`, `mk/toolchain.mk`, `mk/rules.mk`

**Interfaces:**
- Consumes: `tracey_macro_table_init()`, `tracey_macro_define()`, `tracey_strdup_range()`, `tracey_is_id_start()`, `tracey_is_id_cont()` (all in `general/preprocessor/preprocessor_internal.h`).
- Produces:
  - `struct tracey_preprocessor_config` gains two fields:
    ```c
    const char *const *defines;
    size_t define_count;
    ```
  - internal helper:
    ```c
    void tracey_apply_command_line_defines(struct tracey_macro_table *table,
                                           const char *const *defines,
                                           size_t define_count);
    ```

- [ ] **Step 1: Write the failing unit test**

Create `test/test_preprocessor.c` with exactly:

```c
/*
 * Preprocessor unit tests.
 *
 * Each case runs tracey_preprocess on a small source string with a
 * borrowed config and inspects the expanded text. Command-line defines
 * are passed through config.defines, exactly as the compiler driver
 * passes them.
 */

#include "test_harness.h"

#include <tracey/preprocessor.h>

#include <string.h>

static struct tracey_preprocess_result preprocess_with_defines(const char *src,
                                                               const char *const *defines,
                                                               size_t define_count)
{
    struct tracey_preprocessor_config config;

    memset(&config, 0, sizeof(config));
    config.defines = defines;
    config.define_count = define_count;
    return tracey_preprocess(src, strlen(src), &config);
}

TEST_CASE(preprocessor_define_without_value_defaults_to_one)
{
    const char *defines[] = {"VALUE"};
    struct tracey_preprocess_result result =
        preprocess_with_defines("int x = VALUE;\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strstr(result.content, "int x = 1;") != NULL);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_define_with_value_is_substituted)
{
    const char *defines[] = {"VALUE=42"};
    struct tracey_preprocess_result result =
        preprocess_with_defines("int x = VALUE;\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strstr(result.content, "int x = 42;") != NULL);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_define_value_keeps_extra_equals)
{
    const char *defines[] = {"EXPR=a=b"};
    struct tracey_preprocess_result result =
        preprocess_with_defines("int x = EXPR;\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strstr(result.content, "int x = a=b;") != NULL);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_define_with_empty_value_is_still_defined)
{
    const char *defines[] = {"VALUE="};
    struct tracey_preprocess_result result = preprocess_with_defines(
        "#ifdef VALUE\nint y = 7;\n#endif\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strstr(result.content, "int y = 7;") != NULL);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_define_is_visible_to_ifdef)
{
    const char *defines[] = {"FEATURE"};
    struct tracey_preprocess_result result = preprocess_with_defines(
        "#ifdef FEATURE\nint y = 7;\n#endif\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strstr(result.content, "int y = 7;") != NULL);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_malformed_define_is_skipped)
{
    const char *defines[] = {"1BAD=2"};
    struct tracey_preprocess_result result =
        preprocess_with_defines("int a = 1;\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strcmp(result.content, "int a = 1;\n") == 0);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_duplicate_define_last_wins)
{
    const char *defines[] = {"VALUE=1", "VALUE=2"};
    struct tracey_preprocess_result result =
        preprocess_with_defines("int x = VALUE;\n", defines, 2);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strstr(result.content, "int x = 2;") != NULL);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_source_define_overrides_command_line)
{
    const char *defines[] = {"VALUE=1"};
    struct tracey_preprocess_result result =
        preprocess_with_defines("#define VALUE 9\nint x = VALUE;\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strstr(result.content, "int x = 9;") != NULL);
    tracey_preprocess_result_free(&result);
}

TEST_MAIN_BEGIN("preprocessor")
    TEST_RUN(preprocessor_define_without_value_defaults_to_one);
    TEST_RUN(preprocessor_define_with_value_is_substituted);
    TEST_RUN(preprocessor_define_value_keeps_extra_equals);
    TEST_RUN(preprocessor_define_with_empty_value_is_still_defined);
    TEST_RUN(preprocessor_define_is_visible_to_ifdef);
    TEST_RUN(preprocessor_malformed_define_is_skipped);
    TEST_RUN(preprocessor_duplicate_define_last_wins);
    TEST_RUN(preprocessor_source_define_overrides_command_line);
TEST_MAIN_END
```

- [ ] **Step 2: Wire the new test binary into the build**

In `mk/sources.mk`, extend `TEST_SRCS`:

```make
TEST_SRCS := test/test_lexer.c test/test_source.c test/test_argument.c \
             test/test_preprocessor.c test/test_parser.c test/test_semantic.c
```

In `mk/toolchain.mk`, add beside the other test binaries and extend `TEST_BINS`:

```make
TEST_PREPROCESSOR := $(BUILD_DIR)/tracey_preprocessor_test
TEST_BINS := $(TEST_LEXER) $(TEST_SOURCE) $(TEST_ARGUMENT) $(TEST_PREPROCESSOR) \
             $(TEST_PARSER) $(TEST_SEMANTIC) $(TEST_DIAGNOSTICS)
```

In `mk/rules.mk`, add the link rule next to the other `TEST_*` rules and run it from `test:`:

```make
$(TEST_PREPROCESSOR): $(OBJ_DIR)/test/test_preprocessor.o $(BUILD_DIR)/libtracey_preprocessor.a $(BUILD_DIR)/libtracey_common.a
	$(Q)$(CC) $(LDFLAGS) $^ $(LDLIBS) -o $@
```

```make
test: $(TEST_BINS) $(TRACEYC)
	$(Q)$(TEST_LEXER)
	$(Q)$(TEST_SOURCE)
	$(Q)$(TEST_ARGUMENT)
	$(Q)$(TEST_PREPROCESSOR)
	$(Q)$(TEST_PARSER)
	$(Q)$(TEST_SEMANTIC)
	$(Q)$(TEST_DIAGNOSTICS)
	$(Q)$(E2E_CMD)
```

- [ ] **Step 3: Run the test to verify it fails**

Run: `make build/tracey_preprocessor_test`
Expected: compile error, because `struct tracey_preprocessor_config` has no member named `defines`.

- [ ] **Step 4: Add the config fields**

In `include/tracey/preprocessor.h`, extend `struct tracey_preprocessor_config`:

```c
struct tracey_preprocessor_config
{
    const char *const *include_paths;
    size_t include_path_count;
    const char *base_dir;
    const char *const *defines;
    size_t define_count;
};
```

- [ ] **Step 5: Declare and implement the helper**

In `general/preprocessor/preprocessor_internal.h`, beside the macro-table declarations, add:

```c
void tracey_apply_command_line_defines(struct tracey_macro_table *table,
                                       const char *const *defines,
                                       size_t define_count);
```

In `general/preprocessor/preprocessor_util.c`, append after `tracey_macro_define()`:

```c
/* ------------------------------------------------------------------ */
/* Command-line defines                                               */
/* ------------------------------------------------------------------ */

/*
 * tracey_apply_command_line_defines - seed the macro table from -D.
 *
 * Each entry is NAME or NAME=value. NAME alone is defined as 1, matching
 * GCC. The value is the text after the first '=', verbatim, and may be
 * empty. Malformed names are reported as warnings and skipped.
 */
void tracey_apply_command_line_defines(struct tracey_macro_table *table,
                                       const char *const *defines,
                                       size_t define_count)
{
    size_t i;

    if (table == NULL || defines == NULL)
        return;

    for (i = 0; i < define_count; i++)
    {
        const char *def = defines[i];
        const char *eq;
        size_t name_len;
        size_t j;
        char *name;
        char *value;

        if (def == NULL)
            continue;

        eq = strchr(def, '=');
        name_len = eq != NULL ? (size_t)(eq - def) : strlen(def);

        if (name_len == 0 || !tracey_is_id_start(def[0]))
        {
            fprintf(stderr, "warning: ignoring malformed macro definition '%s'\n", def);
            continue;
        }
        for (j = 1; j < name_len; j++)
        {
            if (!tracey_is_id_cont(def[j]))
                break;
        }
        if (j != name_len)
        {
            fprintf(stderr, "warning: ignoring malformed macro definition '%s'\n", def);
            continue;
        }

        name = tracey_strdup_range(def, name_len);
        value = strdup(eq != NULL ? eq + 1 : "1");
        if (name == NULL || value == NULL)
        {
            free(name);
            free(value);
            fprintf(stderr, "Error: out of memory while applying -D%s\n", def);
            return;
        }

        if (!tracey_macro_define(table, name, value, NULL, 0, false, false))
        {
            free(name);
            free(value);
            fprintf(stderr, "Error: out of memory while applying -D%s\n", def);
            return;
        }
        free(name);
    }
}
```

`tracey_macro_define()` stores a `strdup()` of the name and takes ownership of
`value`, so the helper frees only `name`.

- [ ] **Step 6: Apply the defines in `tracey_preprocess()`**

In `general/preprocessor/preprocessor.c`, after the block that copies
`config->base_dir` and include paths (ends at the closing brace of
`if (config != NULL)`), add:

```c
    if (config != NULL)
        tracey_apply_command_line_defines(&table, config->defines, config->define_count);
```

This runs after `tracey_macro_table_init(&table)` and before
`tracey_preprocess_recursive()`, so source `#define` directives still win.

- [ ] **Step 7: Run the unit test to verify it passes**

Run: `make build/tracey_preprocessor_test && ./build/tracey_preprocessor_test`
Expected: all 8 cases pass, summary line reports no failures.

- [ ] **Step 8: Run the full suite**

Run: `make && make test`
Expected: every unit test binary passes; end-to-end results show 0 failures (or the documented AArch64 skip).

- [ ] **Step 9: Format and commit**

```bash
clang-format -i include/tracey/preprocessor.h general/preprocessor/preprocessor_internal.h \
    general/preprocessor/preprocessor_util.c general/preprocessor/preprocessor.c test/test_preprocessor.c
git add include/tracey/preprocessor.h general/preprocessor/preprocessor_internal.h \
    general/preprocessor/preprocessor_util.c general/preprocessor/preprocessor.c \
    test/test_preprocessor.c mk/sources.mk mk/toolchain.mk mk/rules.mk
git commit -m "feat: apply -D definitions in the preprocessor"
```

---

### Task 2: Forward `-D` from the driver and cover it end to end

**Files:**
- Modify: `include/tracey/pipeline.h`
- Modify: `general/pipeline/pipeline_preprocess.c`
- Modify: `tools/traceyc/compile.c`
- Create: `tests/case_77.trc`, `tests/case_78.trc`, `tests/case_79.trc`
- Modify: `docs/usage.md`

**Interfaces:**
- Consumes: `struct tracey_preprocessor_config.defines` / `.define_count` from Task 1.
- Produces: `struct tracey_compile_options` gains the same two fields, populated from `struct tracey_args.defines` / `.define_count`.

- [ ] **Step 1: Write the failing end-to-end cases**

Create `tests/case_77.trc`:

```
// case_77.trc: -D NAME=value reaches the preprocessor
// expect_exit: 0
// expect_stdout: 42
// compile_flags: -D VALUE=42

int main()
{
    print(VALUE);
    return 0;
}
```

Create `tests/case_78.trc`:

```
// case_78.trc: -D NAME defines NAME for #ifdef
// expect_exit: 0
// expect_stdout: enabled
// compile_flags: -D FEATURE

int main()
{
#ifdef FEATURE
    print("enabled");
#else
    print("disabled");
#endif
    return 0;
}
```

Create `tests/case_79.trc`:

```
// case_79.trc: -D does not shift diagnostic line numbers
// expect_stderr: case_79.trc:9:1
// compile_flags: -D VALUE=42

int main()
{
    return 0;
}
return 0;
```

The stray `return 0;` is on line 9 of the file, including the three header
comment lines.

- [ ] **Step 2: Run the end-to-end suite to verify it fails**

Run: `make && bash tests/run.sh`
Expected: `case_77` fails to compile (unknown identifier `VALUE`) and
`case_78` prints `disabled`; `case_79` already passes because it only pins
line stability.

- [ ] **Step 3: Add the options fields**

In `include/tracey/pipeline.h`, extend `struct tracey_compile_options`:

```c
    const char *const *include_paths;
    size_t include_path_count;
    const char *const *defines;
    size_t define_count;
```

- [ ] **Step 4: Copy the options into the preprocessor config**

In `general/pipeline/pipeline_preprocess.c`, after the include-path assignments:

```c
    ctx->pre_config.defines = ctx->pipeline->opts.defines;
    ctx->pre_config.define_count = ctx->pipeline->opts.define_count;
```

- [ ] **Step 5: Populate the options from the parsed arguments**

In `tools/traceyc/compile.c`, after `opts.include_path_count = include_count;`:

```c
    opts.defines = (const char *const *)args->defines;
    opts.define_count = args->define_count;
```

- [ ] **Step 6: Update the usage documentation**

In `docs/usage.md`, replace:

```
`-I` adds a search directory for `#include`. `-D` is accepted on the command line but is not yet applied to the preprocessor; define macros in source with `#define` instead.
```

with:

```
`-I` adds a search directory for `#include`. `-D NAME` defines `NAME` as `1`
and `-D NAME=value` defines it as `value`, both before the source is read.
Command-line definitions seed the macro table directly, so they do not shift
diagnostic line numbers. A source `#define` for the same name overrides the
command-line value.
```

- [ ] **Step 7: Run the end-to-end suite to verify it passes**

Run: `make && bash tests/run.sh`
Expected: `case_77` prints `42`, `case_78` prints `enabled`, `case_79` reports
the error at `case_79.trc:9:1`, and the summary reports 0 failures.

- [ ] **Step 8: Run the full suite**

Run: `make && make test`
Expected: all unit tests and end-to-end cases pass.

- [ ] **Step 9: Format and commit**

```bash
clang-format -i include/tracey/pipeline.h general/pipeline/pipeline_preprocess.c tools/traceyc/compile.c
git add include/tracey/pipeline.h general/pipeline/pipeline_preprocess.c tools/traceyc/compile.c \
    tests/case_77.trc tests/case_78.trc tests/case_79.trc docs/usage.md
git commit -m "feat: forward -D definitions through the compiler pipeline"
```

---

## Self-Review

- **Spec coverage:** Phase 1 design items 1-4 are Task 1 Steps 4-6 and
  Task 2 Steps 3-6. Spec tests map to Task 1 (NAME→1, unit) and Task 2
  (behavior under `-DNAME=value`, `#ifdef` active only with `-D NAME`).
  Docs update is Task 2 Step 6.
- **Review Focus coverage:** empty value, extra `=`, malformed input,
  duplicate names, and source override are each a `TEST_CASE` in Task 1;
  line-number stability is `tests/case_79.trc` in Task 2.
- **Type consistency:** `defines` is `const char *const *` and
  `define_count` is `size_t` in both public structs; the driver casts
  `args->defines` exactly as it already casts `disabled_flags`.
- **Proportion:** two tasks, one commit each; no bodies beyond the helper whose
  parsing rules the tests do not fully determine.

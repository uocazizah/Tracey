/*
 * Diagnostic engine unit tests.
 *
 * Each case emits diagnostics into a tracey_diag_ctx, optionally configures
 * flag filtering, and renders the result with tracey_diag_print_all into an
 * in-memory stream (open_memstream) so the exact text can be inspected.
 * Contexts always own their memory and are released with tracey_diag_free.
 */

#include "test_harness.h"

#include <tracey/diagnostics.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/*
 * render_ctx - print a context into a heap string via open_memstream.
 *
 * Returns a malloc'd NUL-terminated buffer owned by the caller, or NULL when
 * the stream cannot be created. The context is not modified.
 */
static char *render_ctx(struct tracey_diag_ctx *ctx, const char *path,
                        const char *source, size_t source_len)
{
    char *buf = NULL;
    size_t buf_size = 0;
    FILE *stream = open_memstream(&buf, &buf_size);

    if (stream == NULL)
        return NULL;
    (void)buf_size;
    tracey_diag_print_all(ctx, path, source, source_len, stream);
    fclose(stream);
    return buf;
}

static const char *test_source =
    "int main()\n"
    "{\n"
    "    int i = 0;\n"
    "    double d = 3.5;\n"
    "    i = d;\n"
    "    return 0;\n"
    "}\n";

TEST_CASE(diag_emits_error_header_and_caret)
{
    struct tracey_diag_ctx ctx;
    char *out;

    tracey_diag_init(&ctx);
    ctx.color = false;
    tracey_diag_emit(&ctx, TRACEY_DIAG_ERROR, NULL, 5, 5, 5, 5,
                     "unexpected token");
    CHECK(tracey_diag_had_error(&ctx));
    CHECK_FALSE(tracey_diag_had_warning(&ctx));

    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK(strstr(out, "src.trc:5:5: error unexpected token") != NULL);
    /* Source line is shown indented; the caret is under column 5. */
    CHECK(strstr(out, "    i = d;") != NULL);
    CHECK(strstr(out, "        ^") != NULL);

    free(out);
    tracey_diag_free(&ctx);
}

TEST_CASE(diag_warning_carries_flag)
{
    struct tracey_diag_ctx ctx;
    char *out;

    tracey_diag_init(&ctx);
    ctx.color = false;
    tracey_diag_emit(&ctx, TRACEY_DIAG_WARNING, "narrowing", 5, 5, 5, 5,
                     "Narrowing conversion in assignment");
    CHECK(tracey_diag_had_warning(&ctx));
    CHECK_FALSE(tracey_diag_had_error(&ctx));

    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK(strstr(out, "warning Narrowing conversion in assignment "
                      "[-Wnarrowing]") != NULL);

    free(out);
    tracey_diag_free(&ctx);
}

TEST_CASE(diag_werror_promotes_warning)
{
    struct tracey_diag_ctx ctx;
    char *out;

    tracey_diag_init(&ctx);
    ctx.color = false;
    ctx.werror = true;
    tracey_diag_emit(&ctx, TRACEY_DIAG_WARNING, "narrowing", 5, 5, 5, 5,
                     "Narrowing conversion in assignment");
    CHECK(tracey_diag_had_error(&ctx));

    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK(strstr(out, "error Narrowing conversion in assignment") != NULL);

    free(out);
    tracey_diag_free(&ctx);
}

TEST_CASE(diag_flag_error_only_affects_matching_flag)
{
    struct tracey_diag_ctx ctx;
    char *out;

    tracey_diag_init(&ctx);
    ctx.color = false;
    tracey_diag_flag_error(&ctx, "narrowing");
    tracey_diag_emit(&ctx, TRACEY_DIAG_WARNING, "narrowing", 5, 5, 5, 5,
                     "Narrowing conversion in assignment");
    tracey_diag_emit(&ctx, TRACEY_DIAG_WARNING, "shadow", 4, 5, 4, 5,
                     "Declaration shadows outer scope");
    CHECK(tracey_diag_had_error(&ctx));

    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK(strstr(out, "error Narrowing conversion") != NULL);
    CHECK(strstr(out, "warning Declaration shadows") != NULL);

    free(out);
    tracey_diag_free(&ctx);
}

TEST_CASE(diag_disabled_flag_is_suppressed)
{
    struct tracey_diag_ctx ctx;
    char *out;

    tracey_diag_init(&ctx);
    ctx.color = false;
    tracey_diag_flag_disable(&ctx, "narrowing");
    tracey_diag_emit(&ctx, TRACEY_DIAG_WARNING, "narrowing", 5, 5, 5, 5,
                     "Narrowing conversion in assignment");
    CHECK_FALSE(tracey_diag_had_warning(&ctx));
    CHECK_EQ(ctx.diagnostic_count, 0U);

    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK_EQ(out[0], '\0');

    free(out);
    tracey_diag_free(&ctx);
}

TEST_CASE(diag_tip_requires_tips_enabled)
{
    struct tracey_diag_ctx ctx;
    char *out;

    /* Tips are dropped at emit time when tips_enabled is false. */
    tracey_diag_init(&ctx);
    ctx.color = false;
    tracey_diag_emit(&ctx, TRACEY_DIAG_WARNING, "narrowing", 5, 5, 5, 5,
                     "Narrowing conversion in assignment");
    tracey_diag_tip(&ctx, "use an explicit cast");
    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK(strstr(out, "tip:") == NULL);
    free(out);
    tracey_diag_free(&ctx);

    tracey_diag_init(&ctx);
    ctx.color = false;
    ctx.tips_enabled = true;
    tracey_diag_emit(&ctx, TRACEY_DIAG_WARNING, "narrowing", 5, 5, 5, 5,
                     "Narrowing conversion in assignment");
    tracey_diag_tip(&ctx, "use an explicit cast");
    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK(strstr(out, "tip: use an explicit cast") != NULL);
    free(out);
    tracey_diag_free(&ctx);
}

TEST_CASE(diag_note_renders_context)
{
    struct tracey_diag_ctx ctx;
    char *out;

    tracey_diag_init(&ctx);
    ctx.color = false;
    tracey_diag_emit(&ctx, TRACEY_DIAG_ERROR, NULL, 5, 5, 5, 5,
                     "incompatible assignment");
    tracey_diag_note(&ctx, 4, 5, "declared here");

    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK(strstr(out, "note: declared here") != NULL);

    free(out);
    tracey_diag_free(&ctx);
}

TEST_CASE(diag_color_disabled_has_no_escapes)
{
    struct tracey_diag_ctx ctx;
    char *out;

    tracey_diag_init(&ctx);
    ctx.color = false;
    tracey_diag_emit(&ctx, TRACEY_DIAG_WARNING, "narrowing", 5, 5, 5, 5,
                     "Narrowing conversion in assignment");
    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK(strstr(out, "\033[") == NULL);
    free(out);
    tracey_diag_free(&ctx);
}

TEST_CASE(diag_color_enabled_has_escapes)
{
    struct tracey_diag_ctx ctx;
    char *out;

    tracey_diag_init(&ctx);
    ctx.color = true;
    tracey_diag_emit(&ctx, TRACEY_DIAG_WARNING, "narrowing", 5, 5, 5, 5,
                     "Narrowing conversion in assignment");
    out = render_ctx(&ctx, "src.trc", test_source, strlen(test_source));
    REQUIRE(out != NULL);
    CHECK(strstr(out, "\033[") != NULL);
    free(out);
    tracey_diag_free(&ctx);
}

TEST_CASE(diag_flag_queries)
{
    struct tracey_diag_ctx ctx;

    tracey_diag_init(&ctx);
    CHECK_FALSE(tracey_diag_flag_is_enabled(&ctx, "narrowing"));
    CHECK_FALSE(tracey_diag_flag_is_error(&ctx, "narrowing"));

    tracey_diag_flag_enable(&ctx, "narrowing");
    CHECK(tracey_diag_flag_is_enabled(&ctx, "narrowing"));

    tracey_diag_flag_error(&ctx, "narrowing");
    CHECK(tracey_diag_flag_is_error(&ctx, "narrowing"));

    tracey_diag_flag_disable(&ctx, "narrowing");
    CHECK_FALSE(tracey_diag_flag_is_enabled(&ctx, "narrowing"));

    tracey_diag_free(&ctx);
}

TEST_CASE(diag_without_source_omits_snippet)
{
    struct tracey_diag_ctx ctx;
    char *out;

    tracey_diag_init(&ctx);
    ctx.color = false;
    tracey_diag_emit(&ctx, TRACEY_DIAG_ERROR, NULL, 1, 1, 1, 1, "boom");
    out = render_ctx(&ctx, "src.trc", NULL, 0);
    REQUIRE(out != NULL);
    CHECK(strstr(out, "src.trc:1:1: error boom") != NULL);
    CHECK(strstr(out, "^") == NULL);
    free(out);
    tracey_diag_free(&ctx);
}

TEST_MAIN_BEGIN("diagnostics")
    TEST_RUN(diag_emits_error_header_and_caret);
    TEST_RUN(diag_warning_carries_flag);
    TEST_RUN(diag_werror_promotes_warning);
    TEST_RUN(diag_flag_error_only_affects_matching_flag);
    TEST_RUN(diag_disabled_flag_is_suppressed);
    TEST_RUN(diag_tip_requires_tips_enabled);
    TEST_RUN(diag_note_renders_context);
    TEST_RUN(diag_color_disabled_has_no_escapes);
    TEST_RUN(diag_color_enabled_has_escapes);
    TEST_RUN(diag_flag_queries);
    TEST_RUN(diag_without_source_omits_snippet);
TEST_MAIN_END

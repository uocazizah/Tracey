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
    return tracey_preprocess(src, strlen(src), &config); /* flawfinder: ignore */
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

TEST_CASE(preprocessor_empty_define_argument_is_skipped)
{
    const char *defines[] = {""};
    struct tracey_preprocess_result result =
        preprocess_with_defines("int a = 1;\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strcmp(result.content, "int a = 1;\n") == 0);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_equals_only_define_is_skipped)
{
    const char *defines[] = {"=x"};
    struct tracey_preprocess_result result =
        preprocess_with_defines("int a = 1;\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strcmp(result.content, "int a = 1;\n") == 0);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_malformed_define_does_not_stop_later_defines)
{
    const char *defines[] = {"1BAD=2", "VALUE=7"};
    struct tracey_preprocess_result result =
        preprocess_with_defines("int x = VALUE;\n", defines, 2);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strstr(result.content, "int x = 7;") != NULL);
    tracey_preprocess_result_free(&result);
}

TEST_CASE(preprocessor_empty_value_expands_to_nothing)
{
    const char *defines[] = {"VALUE="};
    struct tracey_preprocess_result result =
        preprocess_with_defines("int x = 1;\nVALUE\n", defines, 1);

    CHECK(result.had_error == false);
    CHECK(result.content != NULL && strcmp(result.content, "int x = 1;\n\n") == 0);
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
    TEST_RUN(preprocessor_empty_define_argument_is_skipped);
    TEST_RUN(preprocessor_equals_only_define_is_skipped);
    TEST_RUN(preprocessor_malformed_define_does_not_stop_later_defines);
    TEST_RUN(preprocessor_empty_value_expands_to_nothing);
TEST_MAIN_END

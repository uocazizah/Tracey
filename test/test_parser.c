/*
 * Parser unit tests.
 *
 * Each case parses a small source program through the public lexer and
 * parser interfaces and asserts only whether parsing succeeded. The
 * parser builds a heap-allocated program representation, which is always
 * released with tracey_program_free even when parsing fails, because
 * tracey_parser_parse may leave a partial program in the output.
 *
 * Parser diagnostics are owned by the parser and released with
 * tracey_parser_free. The source text is a string literal that outlives
 * the lexer and all tokens produced from it.
 */

#include "test_harness.h"

#include <tracey/lexer.h>
#include <tracey/parser.h>

#include <string.h>

/*
 * parse_source - lex and parse a NUL-terminated source string.
 *
 * Returns true only when the parser reports no diagnostics. All memory
 * created during the attempt is released before returning; diagnostics
 * are intentionally discarded because these cases assert success or
 * failure rather than specific error messages.
 */
static bool parse_source(const char *src)
{
    struct tracey_lexer lexer;
    struct tracey_parser parser;
    struct tracey_program program;
    bool ok;

    tracey_lexer_init(&lexer, src, strlen(src)); /* flawfinder: ignore */
    tracey_parser_init(&parser, &lexer);
    ok = tracey_parser_parse(&parser, &program);

    tracey_program_free(&program);
    tracey_parser_free(&parser);
    return ok;
}

/*
 * parse_into_program - parse a source string into a caller-owned program.
 *
 * Unlike parse_source, the caller receives the program so it can inspect
 * the AST and must release it with tracey_program_free afterwards. Parser
 * diagnostics are released here. Returns true when parsing reported no
 * errors.
 */
static bool parse_into_program(const char *src, struct tracey_program *program)
{
    struct tracey_lexer lexer;
    struct tracey_parser parser;
    bool ok;

    tracey_lexer_init(&lexer, src, strlen(src)); /* flawfinder: ignore */
    tracey_parser_init(&parser, &lexer);
    ok = tracey_parser_parse(&parser, program);
    tracey_parser_free(&parser);
    return ok;
}

/*
 * parse_error_count - number of diagnostics recorded by a parse attempt.
 */
static size_t parse_error_count(const char *src)
{
    struct tracey_lexer lexer;
    struct tracey_parser parser;
    struct tracey_program program;
    size_t count;

    tracey_lexer_init(&lexer, src, strlen(src)); /* flawfinder: ignore */
    tracey_parser_init(&parser, &lexer);
    (void)tracey_parser_parse(&parser, &program);
    count = parser.error_count;
    tracey_program_free(&program);
    tracey_parser_free(&parser);
    return count;
}

/*
 * parse_reports_message - true when any diagnostic contains needle.
 */
static bool parse_reports_message(const char *src, const char *needle)
{
    struct tracey_lexer lexer;
    struct tracey_parser parser;
    struct tracey_program program;
    bool found = false;
    size_t i;

    tracey_lexer_init(&lexer, src, strlen(src)); /* flawfinder: ignore */
    tracey_parser_init(&parser, &lexer);
    (void)tracey_parser_parse(&parser, &program);
    for (i = 0; i < parser.error_count; i++)
    {
        if (parser.errors[i].message != NULL &&
            strstr(parser.errors[i].message, needle) != NULL)
        {
            found = true;
            break;
        }
    }
    tracey_program_free(&program);
    tracey_parser_free(&parser);
    return found;
}

TEST_CASE(parser_empty_program)
{
    CHECK(parse_source(""));
}

TEST_CASE(parser_simple_function)
{
    CHECK(parse_source("int main() { return 0; }"));
}

TEST_CASE(parser_var_decl_and_if)
{
    CHECK(parse_source("int main() { int x = 1; if (x > 0) { return x; } else { return 0; } }"));
}

TEST_CASE(parser_while_and_call)
{
    CHECK(parse_source("void f() { int i = 0; while (i < 3) { i = i + 1; } print(\"done\"); }"));
}

TEST_CASE(parser_syntax_error_reported)
{
    CHECK_FALSE(parse_source("int main() { int x = ; }"));
}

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

TEST_CASE(parser_recovers_at_statement_start)
{
    const char *src = "int main() { 1 for (int i = 0; i < 1; i = i + 1) { } }";

    CHECK(parse_error_count(src) == 1);
}

TEST_CASE(parser_struct_definition_and_member_access)
{
    CHECK(parse_source("struct Point { int x; int y; }; "
                       "int main() { struct Point p; p.x = 1; p.y = 2; return p.x + p.y; }"));
}

TEST_CASE(parser_struct_nested_member_access)
{
    CHECK(parse_source("struct Inner { int a; }; struct Outer { struct Inner in; }; "
                       "int main() { struct Outer o; o.in.a = 5; return o.in.a; }"));
}

TEST_CASE(parser_unknown_struct_tag_reported)
{
    CHECK_FALSE(parse_source("int main() { struct Nope p; return 0; }"));
}

TEST_CASE(parser_shift_expressions)
{
    CHECK(parse_source("int main() { int x = 1 << 4; int y = 256 >> 3; return x + y; }"));
}

TEST_CASE(parser_hex_and_binary_literals)
{
    CHECK(parse_source("int main() { int x = 0xFF; int y = 0b1011; int a[0x4]; return x + y; }"));
}

TEST_CASE(parser_bitwise_not)
{
    CHECK(parse_source("int main() { return ~0 & 255; }"));
}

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

TEST_CASE(parser_struct_array_member_requires_bracket_close)
{
    CHECK_FALSE(parse_source("struct S { int vals[3; };"));
}

TEST_CASE(parser_struct_array_member_rejects_oversized_struct_count)
{
    CHECK_FALSE(parse_source("struct I { long a; long b; }; "
                             "struct S { struct I in[2305843009213693951]; };"));
}

TEST_CASE(parser_struct_array_member_rejects_cumulative_overflow)
{
    CHECK_FALSE(parse_source("struct S { int a[2305843009213693951]; int b[2]; };"));
    CHECK_FALSE(parse_source("struct S { int a[2305843009213693951]; int b; };"));
    CHECK(parse_error_count("struct S { int a[2305843009213693951]; int b[2]; };") == 1);
}

TEST_CASE(parser_struct_array_member_rejects_oversized_member)
{
    CHECK_FALSE(parse_source("struct S { int a[131073]; };"));
    CHECK(parse_reports_message("struct S { int a[131073]; };",
                                "Struct member is too large"));
}

TEST_CASE(parser_struct_array_member_rejects_oversized_struct)
{
    CHECK_FALSE(parse_source("struct S { int a[131072]; int b[131072]; };"));
    CHECK(parse_reports_message("struct S { int a[131072]; int b[131072]; };",
                                "Struct is too large"));
}

TEST_CASE(parser_struct_bool_array_member_rejected)
{
    CHECK_FALSE(parse_source("struct S { bool flags[4]; };"));
    CHECK(parse_source("struct S { bool flag; };"));
    CHECK(parse_reports_message("struct S { bool flags[4]; };",
                                "bool array members are not supported"));
}

TEST_CASE(parser_struct_array_member_layout)
{
    struct tracey_program program;
    const struct tracey_struct_def *p_def = NULL;
    size_t i;
    bool ok = parse_into_program("struct S { char c; int vals[3]; };", &program);

    CHECK(ok);
    for (i = 0; i < program.struct_count; i++)
    {
        if (program.structs[i].name != NULL && strcmp(program.structs[i].name, "S") == 0)
            p_def = &program.structs[i];
    }
    CHECK(p_def != NULL);
    if (p_def != NULL)
    {
        CHECK(p_def->size == 32);
        CHECK(p_def->member_count == 2);
        if (p_def->member_count == 2)
        {
            CHECK(strcmp(p_def->members[0].name, "c") == 0);
            CHECK(p_def->members[0].is_array == false);
            CHECK(p_def->members[0].element_count == 1);
            CHECK(strcmp(p_def->members[1].name, "vals") == 0);
            CHECK(p_def->members[1].offset == 8);
            CHECK(p_def->members[1].is_array == true);
            CHECK(p_def->members[1].element_count == 3);
        }
    }
    tracey_program_free(&program);
}

TEST_CASE(parser_struct_single_element_array_member)
{
    struct tracey_program program;
    const struct tracey_struct_def *p_def = NULL;
    size_t i;
    bool ok = parse_into_program("struct S { int a[1]; };", &program);

    CHECK(ok);
    for (i = 0; i < program.struct_count; i++)
    {
        if (program.structs[i].name != NULL && strcmp(program.structs[i].name, "S") == 0)
            p_def = &program.structs[i];
    }
    CHECK(p_def != NULL);
    if (p_def != NULL && p_def->member_count == 1)
    {
        CHECK(strcmp(p_def->members[0].name, "a") == 0);
        CHECK(p_def->members[0].is_array == true);
        CHECK(p_def->members[0].element_count == 1);
    }
    tracey_program_free(&program);
}

TEST_MAIN_BEGIN("parser")
    TEST_RUN(parser_empty_program);
    TEST_RUN(parser_simple_function);
    TEST_RUN(parser_var_decl_and_if);
    TEST_RUN(parser_while_and_call);
    TEST_RUN(parser_syntax_error_reported);
    TEST_RUN(parser_file_scope_return_terminates);
    TEST_RUN(parser_file_scope_if_terminates);
    TEST_RUN(parser_file_scope_while_terminates);
    TEST_RUN(parser_struct_member_statement_terminates);
    TEST_RUN(parser_unterminated_block_terminates);
    TEST_RUN(parser_unterminated_struct_terminates);
    TEST_RUN(parser_error_count_bounded);
    TEST_RUN(parser_recovers_at_statement_start);
    TEST_RUN(parser_struct_definition_and_member_access);
    TEST_RUN(parser_struct_nested_member_access);
    TEST_RUN(parser_unknown_struct_tag_reported);
    TEST_RUN(parser_shift_expressions);
    TEST_RUN(parser_hex_and_binary_literals);
    TEST_RUN(parser_bitwise_not);
    TEST_RUN(parser_struct_scalar_array_member);
    TEST_RUN(parser_struct_struct_array_member);
    TEST_RUN(parser_struct_array_member_requires_size);
    TEST_RUN(parser_struct_array_member_rejects_zero);
    TEST_RUN(parser_struct_array_member_rejects_pointer_elements);
    TEST_RUN(parser_struct_array_member_rejects_oversized_count);
    TEST_RUN(parser_struct_array_member_requires_bracket_close);
    TEST_RUN(parser_struct_array_member_rejects_oversized_struct_count);
    TEST_RUN(parser_struct_array_member_rejects_cumulative_overflow);
    TEST_RUN(parser_struct_array_member_rejects_oversized_member);
    TEST_RUN(parser_struct_array_member_rejects_oversized_struct);
    TEST_RUN(parser_struct_bool_array_member_rejected);
    TEST_RUN(parser_struct_array_member_layout);
    TEST_RUN(parser_struct_single_element_array_member);
TEST_MAIN_END

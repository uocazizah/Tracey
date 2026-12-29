#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use tracey::ast::Program;
use tracey::diagnostics::DiagnosticEngine;
use tracey::lexer::Lexer;
use tracey::parser::parse_program;

fn parse_into_program(src: &str) -> (Program, DiagnosticEngine) {
    let mut lexer = Lexer::new(src.as_bytes());
    let mut diag = DiagnosticEngine::new();
    let program = parse_program(&mut lexer, &mut diag);
    (program, diag)
}

fn parse_source(src: &str) -> bool {
    let (_, diag) = parse_into_program(src);
    !diag.had_error()
}

fn parse_error_count(src: &str) -> usize {
    let (_, diag) = parse_into_program(src);
    diag.diagnostic_count()
}

fn parse_reports_message(src: &str, needle: &str) -> bool {
    let (_, diag) = parse_into_program(src);
    diag.diagnostics()
        .iter()
        .any(|d| d.message.contains(needle))
}

#[test]
fn parser_empty_program() {
    assert!(parse_source(""));
}

#[test]
fn parser_simple_function() {
    assert!(parse_source("int main() { return 0; }"));
}

#[test]
fn parser_var_decl_and_if() {
    assert!(parse_source(
        "int main() { int x = 1; if (x > 0) { return x; } else { return 0; } }"
    ));
}

#[test]
fn parser_while_and_call() {
    assert!(parse_source(
        "void f() { int i = 0; while (i < 3) { i = i + 1; } print(\"done\"); }"
    ));
}

#[test]
fn parser_syntax_error_reported() {
    assert!(!parse_source("int main() { int x = ; }"));
}

#[test]
fn parser_file_scope_return_terminates() {
    assert!(!parse_source("return 0;"));
}

#[test]
fn parser_file_scope_if_terminates() {
    assert!(!parse_source("if (x) { }"));
}

#[test]
fn parser_file_scope_while_terminates() {
    assert!(!parse_source("while (1) { }"));
}

#[test]
fn parser_struct_member_statement_terminates() {
    assert!(!parse_source(
        "struct S { return; }; int main() { return 0; }"
    ));
}

#[test]
fn parser_unterminated_block_terminates() {
    assert!(!parse_source("int main() {"));
}

#[test]
fn parser_unterminated_struct_terminates() {
    assert!(!parse_source("struct S {"));
}

#[test]
fn parser_error_count_bounded() {
    let mut src = String::from("int main() { ");
    for _ in 0..200 {
        src.push_str("int x = ; ");
    }
    src.push('}');
    assert!(!parse_source(&src));
    assert!(parse_error_count(&src) <= 101);
}

#[test]
fn parser_recovers_at_statement_start() {
    let src = "int main() { 1 for (int i = 0; i < 1; i = i + 1) { } }";
    assert_eq!(parse_error_count(src), 1);
}

#[test]
fn parser_struct_definition_and_member_access() {
    assert!(parse_source(
        "struct Point { int x; int y; }; int main() { struct Point p; p.x = 1; p.y = 2; return p.x + p.y; }"
    ));
}

#[test]
fn parser_struct_nested_member_access() {
    assert!(parse_source(
        "struct Inner { int a; }; struct Outer { struct Inner in; }; int main() { struct Outer o; o.in.a = 5; return o.in.a; }"
    ));
}

#[test]
fn parser_unknown_struct_tag_reported() {
    assert!(!parse_source("int main() { struct Nope p; return 0; }"));
}

#[test]
fn parser_shift_expressions() {
    assert!(parse_source(
        "int main() { int x = 1 << 4; int y = 256 >> 3; return x + y; }"
    ));
}

#[test]
fn parser_hex_and_binary_literals() {
    assert!(parse_source(
        "int main() { int x = 0xFF; int y = 0b1011; int a[0x4]; return x + y; }"
    ));
}

#[test]
fn parser_bitwise_not() {
    assert!(parse_source("int main() { return ~0 & 255; }"));
}

#[test]
fn parser_struct_scalar_array_member() {
    assert!(parse_source("struct S { int vals[3]; };"));
    assert!(parse_source("struct S { char name[8]; };"));
}

#[test]
fn parser_struct_struct_array_member() {
    assert!(parse_source(
        "struct I { int a; }; struct S { struct I in[2]; };"
    ));
}

#[test]
fn parser_struct_array_member_requires_size() {
    assert!(!parse_source("struct S { int vals[]; };"));
}

#[test]
fn parser_struct_array_member_rejects_zero() {
    assert!(!parse_source("struct S { int vals[0]; };"));
}

#[test]
fn parser_struct_array_member_rejects_pointer_elements() {
    assert!(!parse_source("struct S { int *vals[3]; };"));
}

#[test]
fn parser_struct_array_member_rejects_oversized_count() {
    assert!(!parse_source(
        "struct S { int vals[18446744073709551615]; };"
    ));
}

#[test]
fn parser_struct_array_member_requires_bracket_close() {
    assert!(!parse_source("struct S { int vals[3; };"));
}

#[test]
fn parser_struct_array_member_rejects_oversized_struct_count() {
    assert!(!parse_source(
        "struct I { long a; long b; }; struct S { struct I in[2305843009213693951]; };"
    ));
}

#[test]
fn parser_struct_array_member_rejects_cumulative_overflow() {
    assert!(!parse_source(
        "struct S { int a[2305843009213693951]; int b[2]; };"
    ));
    assert!(!parse_source(
        "struct S { int a[2305843009213693951]; int b; };"
    ));
    assert_eq!(
        parse_error_count("struct S { int a[2305843009213693951]; int b[2]; };"),
        1
    );
}

#[test]
fn parser_struct_array_member_rejects_oversized_member() {
    assert!(!parse_source("struct S { int a[131073]; };"));
    assert!(parse_reports_message(
        "struct S { int a[131073]; };",
        "Struct member is too large"
    ));
}

#[test]
fn parser_struct_array_member_rejects_oversized_struct() {
    assert!(!parse_source("struct S { int a[131072]; int b[131072]; };"));
    assert!(parse_reports_message(
        "struct S { int a[131072]; int b[131072]; };",
        "Struct is too large"
    ));
}

#[test]
fn parser_struct_bool_array_member_rejected() {
    assert!(!parse_source("struct S { bool flags[4]; };"));
    assert!(parse_source("struct S { bool flag; };"));
    assert!(parse_reports_message(
        "struct S { bool flags[4]; };",
        "bool array members are not supported"
    ));
}

#[test]
fn parser_struct_array_member_layout() {
    let (program, diag) = parse_into_program("struct S { char c; int vals[3]; };");
    assert!(!diag.had_error());
    let def = program.find_struct("S").expect("S must exist");
    assert_eq!(def.size, 32);
    assert_eq!(def.members.len(), 2);
    assert_eq!(def.members[0].name, "c");
    assert!(!def.members[0].is_array);
    assert_eq!(def.members[0].element_count, 1);
    assert_eq!(def.members[1].name, "vals");
    assert_eq!(def.members[1].offset, 8);
    assert!(def.members[1].is_array);
    assert_eq!(def.members[1].element_count, 3);
}

#[test]
fn parser_struct_single_element_array_member() {
    let (program, diag) = parse_into_program("struct S { int a[1]; };");
    assert!(!diag.had_error());
    let def = program.find_struct("S").expect("S must exist");
    assert_eq!(def.members.len(), 1);
    assert_eq!(def.members[0].name, "a");
    assert!(def.members[0].is_array);
    assert_eq!(def.members[0].element_count, 1);
}

#[test]
fn parser_handles_functions_control_flow_and_typedefs() {
    let src = concat!(
        "typedef int myint;\n",
        "typedef int (*binop)(int, int);\n",
        "struct P { int x; int y; };\n",
        "int add(int a, int b) { return a + b; }\n",
        "int main(void) {\n",
        "  myint v = 1;\n",
        "  int a[3] = {1, 2, 3};\n",
        "  struct P p;\n",
        "  struct P *pp = &p;\n",
        "  pp->x = 2;\n",
        "  switch (v) { case 1: v = 2; break; default: v = 3; }\n",
        "  do { v = v - 1; } while (v > 0);\n",
        "  for (int i = 0; i < 2; i = i + 1) { v += i; }\n",
        "  goto done;\n",
        "done:\n",
        "  return (v > 0 ? v : 0) + sizeof(a) + a[0];\n",
        "}\n",
    );
    let (program, diag) = parse_into_program(src);
    assert!(!diag.had_error(), "diags: {:?}", diag.diagnostics());
    assert_eq!(program.functions.len(), 2);
}

#[test]
fn parser_deeply_nested_expressions_terminate() {
    let src = format!(
        "int main() {{ {}1{}; }}",
        "(".repeat(10000),
        ")".repeat(10000)
    );
    let (_, diag) = parse_into_program(&src);
    assert!(diag.had_error());
}

#[test]
fn parser_deeply_nested_blocks_terminate() {
    let src = format!("int main() {{ {} {} }}", "{".repeat(5000), "}".repeat(5000));
    let (_, diag) = parse_into_program(&src);
    assert!(diag.had_error());
}

#[test]
fn parser_rejects_oversized_local_array_counts() {
    let huge = "int main() { int a[18446744073709551615]; return 0; }";
    assert!(!parse_source(huge));
    assert!(parse_reports_message(huge, "Array size is too large"));
    assert!(!parse_source(
        "int main() { int a[999999999999999999]; return 0; }"
    ));
    assert!(!parse_source("int main() { int a[131073]; return 0; }"));
    assert!(parse_reports_message(
        "int main() { int a[131073]; return 0; }",
        "Array size is too large"
    ));
    assert!(parse_source("int main() { int a[131072]; return 0; }"));
    assert!(!parse_source(
        "struct S { long a; long b; }; int main() { struct S a[65537]; return 0; }"
    ));
    assert!(parse_reports_message(
        "struct S { long a; long b; }; int main() { struct S a[65537]; return 0; }",
        "Array size is too large"
    ));
    assert!(parse_source(
        "struct S { long a; long b; }; int main() { struct S a[65536]; return 0; }"
    ));
}

#[test]
fn parser_rejects_oversized_typedef_array_counts() {
    assert!(!parse_source("typedef int Big[999999999999999999];"));
    assert!(parse_reports_message(
        "typedef int Big[999999999999999999];",
        "Array size is too large"
    ));
    assert!(!parse_source("typedef int Big[131073];"));
    assert!(parse_source(
        "typedef int Big[131072]; int main() { return 0; }"
    ));
}

#[test]
fn parser_global_variables() {
    let (program, diag) = parse_into_program(
        "int counter = 10;\nchar mark = 'A';\ndouble ratio = 1.5;\nint main() { return counter; }\n",
    );
    assert!(!diag.had_error(), "diags: {:?}", diag.diagnostics());
    assert_eq!(program.globals.len(), 3);
    assert_eq!(program.globals[0].name, "counter");
    assert_eq!(program.globals[0].ty, tracey::ast::TypeKind::Int);
    assert!(program.globals[0].init.is_some());
    assert_eq!(program.globals[1].name, "mark");
    assert_eq!(program.globals[1].ty, tracey::ast::TypeKind::Char);
    assert_eq!(program.globals[2].name, "ratio");
    assert_eq!(program.globals[2].ty, tracey::ast::TypeKind::Double);
    assert_eq!(program.functions.len(), 1);
}

#[test]
fn parser_global_without_initializer() {
    let (program, diag) = parse_into_program("int g; int main() { g = 1; return g; }");
    assert!(!diag.had_error(), "diags: {:?}", diag.diagnostics());
    assert_eq!(program.globals.len(), 1);
    assert!(program.globals[0].init.is_none());
}

#[test]
fn parser_global_and_function_pointer_variable() {
    assert!(parse_source("int (*fp)(int); int main() { return 0; }"));
}

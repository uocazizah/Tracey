#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use tracey::ast::Program;
use tracey::diagnostics::DiagnosticEngine;
use tracey::lexer::Lexer;
use tracey::parser::parse_program;
use tracey::semantic::analyze;

fn parse_only(src: &str) -> Option<Program> {
    let mut lexer = Lexer::new(src.as_bytes());
    let mut diag = DiagnosticEngine::new();
    let program = parse_program(&mut lexer, &mut diag);
    if diag.had_error() {
        None
    } else {
        Some(program)
    }
}

fn semantic_ok(src: &str) -> bool {
    let Some(mut program) = parse_only(src) else {
        return false;
    };
    let mut diag = DiagnosticEngine::new();
    let ok = analyze(&mut program, &mut diag);
    ok && !diag.had_error()
}

fn analyze_with(
    src: &str,
    configure: impl FnOnce(&mut DiagnosticEngine),
) -> (bool, DiagnosticEngine) {
    let mut program = parse_only(src).expect("source must parse");
    let mut diag = DiagnosticEngine::new();
    diag.color = false;
    configure(&mut diag);
    let ok = analyze(&mut program, &mut diag);
    (ok && !diag.had_error(), diag)
}

#[test]
fn semantic_valid_program() {
    assert!(semantic_ok("int main() { int x = 1; return x; }"));
}

#[test]
fn semantic_undefined_variable() {
    assert!(!semantic_ok("int main() { return x; }"));
}

#[test]
fn semantic_type_mismatch() {
    assert!(!semantic_ok("int main() { bool b = 1; return 0; }"));
}

#[test]
fn semantic_wrong_arity() {
    assert!(!semantic_ok(
        "int f(int a) { return a; } int main() { return f(1,2); }"
    ));
}

#[test]
fn semantic_void_returns_value() {
    assert!(!semantic_ok(
        "void f() { return 1; } int main() { return 0; }"
    ));
}

#[test]
fn semantic_char_pointer_dereference() {
    assert!(semantic_ok(
        "int main() { char *p_name = \"Uoc Azizah\"; char c = *p_name; return 0; }"
    ));
}

#[test]
fn semantic_string_pointer_distinct_from_char() {
    assert!(semantic_ok(
        "int main() { char *p_name = \"Uoc Azizah\"; print(p_name); print(*p_name); return 0; }"
    ));
}

#[test]
fn semantic_input_int_valid() {
    assert!(semantic_ok("int main() { int x = input_int(); return x; }"));
}

#[test]
fn semantic_input_str_valid() {
    assert!(semantic_ok(
        "int main() { char buf[16]; input_str(buf, 16); return 0; }"
    ));
}

#[test]
fn semantic_input_str_wrong_arity() {
    assert!(!semantic_ok(
        "int main() { char buf[16]; input_str(buf); return 0; }"
    ));
}

#[test]
fn semantic_input_str_type_mismatch() {
    assert!(!semantic_ok(
        "int main() { int x; input_str(x, 16); return 0; }"
    ));
}

#[test]
fn semantic_struct_member_read_write() {
    assert!(semantic_ok(
        "struct P { int x; int y; }; int main() { struct P p; p.x = 1; p.y = 2; return p.x + p.y; }"
    ));
}

#[test]
fn semantic_struct_nested_member() {
    assert!(semantic_ok(
        "struct Inner { int a; }; struct Outer { struct Inner in; }; int main() { struct Outer o; o.in.a = 5; return o.in.a; }"
    ));
}

#[test]
fn semantic_struct_unknown_member_reported() {
    assert!(!semantic_ok(
        "struct P { int x; }; int main() { struct P p; return p.z; }"
    ));
}

#[test]
fn semantic_struct_array_valid() {
    assert!(semantic_ok(
        "struct P { int x; }; int main() { struct P a[3]; a[0].x = 1; return a[0].x; }"
    ));
}

#[test]
fn semantic_struct_compound_assign_to_member_supported() {
    assert!(semantic_ok(
        "struct P { int x; }; int main() { struct P p; p.x += 1; return p.x; }"
    ));
}

#[test]
fn semantic_member_access_on_non_struct_rejected() {
    assert!(!semantic_ok("int main() { int x = 1; return x.field; }"));
}

#[test]
fn semantic_error_inside_while_loop_body() {
    assert!(!semantic_ok(
        "int main() { while (true) { bool b = 1; } return 0; }"
    ));
}

#[test]
fn semantic_error_inside_for_loop_body() {
    assert!(!semantic_ok(
        "int main() { for (int i = 0; i < 1; i = i + 1) { bool b = 1; } return 0; }"
    ));
}

#[test]
fn semantic_error_inside_do_while_loop_body() {
    assert!(!semantic_ok(
        "int main() { do { bool b = 1; } while (false); return 0; }"
    ));
}

#[test]
fn semantic_error_inside_switch_case_body() {
    assert!(!semantic_ok(
        "int main() { switch (1) { case 1: { bool b = 1; } } return 0; }"
    ));
}

#[test]
fn semantic_struct_array_member_indexing() {
    assert!(semantic_ok(
        "struct S { int vals[3]; };int main() { struct S s; s.vals[0] = 1; s.vals[1] = 2; return s.vals[1]; }"
    ));
}

#[test]
fn semantic_struct_char_array_member_indexing() {
    assert!(semantic_ok(
        "struct S { char buf[4]; };int main() { struct S s; s.buf[0] = 'h'; char c = s.buf[0]; return 0; }"
    ));
}

#[test]
fn semantic_struct_short_long_size_t_array_member_assignment() {
    assert!(semantic_ok(
        "struct S { short vals[3]; long nums[2]; long long wide[2]; size_t sizes[2]; unsigned short uv[2]; unsigned long ul[2]; };int main() { struct S s; s.vals[0] = 1; s.nums[0] = 2; s.wide[0] = 3; s.sizes[0] = 4; s.uv[0] = 5; s.ul[0] = 6; return 0; }"
    ));
}

#[test]
fn semantic_struct_struct_array_member_field_access() {
    assert!(semantic_ok(
        "struct I { int a; }; struct S { struct I in[2]; };int main() { struct S s; s.in[1].a = 5; return s.in[1].a; }"
    ));
}

#[test]
fn semantic_struct_array_member_assignment_rejected() {
    assert!(!semantic_ok(
        "struct S { int vals[3]; };int main() { struct S s; s.vals = 0; return 0; }"
    ));
}

#[test]
fn semantic_struct_single_element_array_member() {
    assert!(semantic_ok(
        "struct S { int a[1]; };int main() { struct S s; s.a[0] = 7; return s.a[0]; }"
    ));
}

#[test]
fn semantic_struct_single_element_array_assignment_rejected() {
    assert!(!semantic_ok(
        "struct S { int a[1]; };int main() { struct S s; s.a = 0; return 0; }"
    ));
}

#[test]
fn semantic_struct_compound_array_member_assignment_rejected() {
    assert!(!semantic_ok(
        "struct S { int vals[2]; };int main() { struct S s; s.vals += 1; return 0; }"
    ));
}

#[test]
fn semantic_struct_pointer_member() {
    assert!(semantic_ok(
        "struct S { int *p; };int main() { struct S s; int x; x = 42; s.p = &x; return *s.p; }"
    ));
}

#[test]
fn semantic_narrowing_conversion_requires_cast() {
    let src = "int main() { double d = 3.5; int i = d; return i; }";
    let (ok, diag) = analyze_with(src, |_| {});
    assert!(!ok);
    assert!(diag.had_error());
    assert!(
        diag.diagnostics()
            .iter()
            .any(|d| d.message.contains("explicit cast"))
    );

    let (ok, diag) = analyze_with(src, |d| d.flag_disable("narrowing"));
    assert!(!ok, "narrowing errors cannot be disabled");
    assert_eq!(diag.diagnostic_count(), 1);
}

#[test]
fn semantic_narrowing_integer_assignment_rejected() {
    let src = "int main() { long l = 1; int i = l; i = l; return 0; }";
    let (ok, diag) = analyze_with(src, |_| {});
    assert!(!ok);
    assert!(diag.diagnostics().iter().any(|d| {
        d.message
            .contains("Narrowing conversion requires an explicit cast")
    }),);
}

#[test]
fn semantic_narrowing_call_argument_rejected() {
    let src = "void take(int x) {} int main() { long l = 1; take(l); take(3.5); return 0; }";
    let (ok, diag) = analyze_with(src, |_| {});
    assert!(!ok);
    let count = diag
        .diagnostics()
        .iter()
        .filter(|d| d.message.contains("explicit cast"))
        .count();
    assert!(
        count >= 2,
        "expected at least two narrowing diagnostics, got {count}"
    );
}

#[test]
fn semantic_widening_call_argument_accepted() {
    assert!(semantic_ok(
        "int take(double d) { return 0; } int main() { return take(3); }"
    ));
}

#[test]
fn semantic_narrowing_return_rejected() {
    for src in [
        "int f(long l) { return l; } int main() { return 0; }",
        "int g() { double d = 3.5; return d; } int main() { return 0; }",
    ] {
        let (ok, diag) = analyze_with(src, |_| {});
        assert!(!ok);
        assert!(
            diag.diagnostics()
                .iter()
                .any(|d| d.message.contains("explicit cast")),
        );
    }
}

#[test]
fn semantic_fnptr_narrowing_call_rejected() {
    let src = "typedef int (*Fn)(int); int id(int x) { return x; } int call(Fn f) { return f(1.5); } int main() { return 0; }";
    let (ok, diag) = analyze_with(src, |_| {});
    assert!(!ok);
    assert!(
        diag.diagnostics()
            .iter()
            .any(|d| d.message.contains("explicit cast")),
    );
}

#[test]
fn semantic_explicit_cast_allows_narrowing() {
    assert!(semantic_ok(
        "int main() { double d = 3.5; int i = (int)d; return i; }"
    ));
    assert!(semantic_ok(
        "int main() { int i = 3; double d = (double)i; return i; }"
    ));
}

#[test]
fn semantic_widening_conversions_accepted() {
    assert!(semantic_ok(
        "double f(int x) { return x; } int main() { int i = 3; double d = i; return 0; }"
    ));
    assert!(semantic_ok(
        "int main() { int i = 3; double d = i; if (d == 3.0) { return 1; } return 0; }"
    ));
}

#[test]
fn semantic_duplicate_declaration_rejected() {
    assert!(!semantic_ok(
        "int main() { int x = 1; int x = 2; return x; }"
    ));
}

#[test]
fn semantic_break_and_continue_outside_loop_rejected() {
    assert!(!semantic_ok("int main() { break; return 0; }"));
    assert!(!semantic_ok("int main() { continue; return 0; }"));
    assert!(semantic_ok(
        "int main() { int i = 0; while (i < 1) { break; } return 0; }"
    ));
}

#[test]
fn semantic_goto_forward_only_and_labels_used() {
    assert!(semantic_ok("int main() { goto done; done: return 0; }"));
    assert!(!semantic_ok("int main() { goto missing; return 0; }"));
    assert!(!semantic_ok("int main() { done: return 0; }"));
    assert!(!semantic_ok(
        "int main() {\n int i = 0;\nloop:\n i = i + 1;\n if (i < 1) {\n goto loop;\n }\n return i;\n}"
    ));
}

#[test]
fn semantic_duplicate_case_value_rejected() {
    assert!(!semantic_ok(
        "int main() { switch (1) { case 1: break; case 1: break; } return 0; }"
    ));
}

#[test]
fn semantic_long_pointer_deref_assignment_ok() {
    assert!(semantic_ok(
        "int main() { long lv = 1; long *lp = &lv; *lp = 2; return 0; }"
    ));
}

#[test]
fn semantic_unsigned_pointer_arithmetic() {
    assert!(semantic_ok(
        "int main() { unsigned int a[1]; unsigned int *p = &a[0]; *p = *p / 2; return 0; }"
    ));
}

#[test]
fn semantic_for_loop_variable_scope() {
    assert!(semantic_ok(
        "int main() { for (int i = 0; i < 1; i++) {} for (int i = 0; i < 1; i++) {} return 0; }"
    ));
}

#[test]
fn semantic_for_loop_variable_not_visible_after() {
    assert!(!semantic_ok(
        "int main() { for (int i = 0; i < 1; i++) {} return i; }"
    ));
}

#[test]
fn semantic_bool_array_index_assignment() {
    assert!(semantic_ok(
        "int main() { bool a[2]; a[0] = true; return 0; }"
    ));
}

#[test]
fn semantic_bool_pointer_deref() {
    assert!(semantic_ok(
        "int main() { bool v = true; bool *p = &v; *p = false; return 0; }"
    ));
}

#[test]
fn semantic_struct_init_error_reported_once() {
    let src = "struct S { int a; }; int main() { struct S s; struct S t = s; return 0; }";
    let (ok, _diag) = analyze_with(src, |_| {});
    assert!(ok, "struct-to-struct initialization should be accepted");
    let bad = "struct S { int a; }; int main() { struct S t = missing; return 0; }";
    let (ok, diag) = analyze_with(bad, |_| {});
    assert!(!ok);
    assert_eq!(
        diag.error_count(),
        2,
        "expected undefined identifier and struct init error once each"
    );
}

#[test]
fn semantic_struct_init_accepted_expression_analyzed_once() {
    let src = "struct S { int a; }; struct S f(int x) { struct S s; return s; } int main() { struct S t = f(1, 2); return 0; }";
    let (ok, diag) = analyze_with(src, |_| {});
    assert!(!ok);
    assert_eq!(diag.error_count(), 1, "expected one wrong-arity diagnostic");
}

#[test]
fn semantic_global_variables() {
    assert!(semantic_ok(
        "int counter = 10; int read() { return counter; } int main() { counter = counter + 1; counter += 2; counter++; return read(); }"
    ));
    assert!(semantic_ok(
        "char c = 'A'; bool b = true; double d = 1.5; int main() { c = (char)(c + 1); b = false; return 0; }"
    ));
    // A local shadows a global of the same name.
    assert!(semantic_ok(
        "int value = 1; int main() { int value = 2; return value; }"
    ));
}

#[test]
fn semantic_global_errors() {
    let (ok, diag) = analyze_with("int x = 1; int x = 2; int main() { return 0; }", |_| {});
    assert!(!ok);
    assert!(
        diag.diagnostics()
            .iter()
            .any(|d| d.message.contains("Redeclaration"))
    );

    let (ok, diag) = analyze_with(
        "int x = 1; int main() { int x = 2; return 0; } int g = x;",
        |_| {},
    );
    assert!(!ok);
    assert!(
        diag.diagnostics()
            .iter()
            .any(|d| d.message.contains("constant expression"))
    );

    let (ok, diag) = analyze_with("int arr[4]; int main() { return 0; }", |_| {});
    assert!(!ok);
    assert!(
        diag.diagnostics()
            .iter()
            .any(|d| d.message.contains("Global arrays are not supported yet"))
    );

    let (ok, diag) = analyze_with("void nothing; int main() { return 0; }", |_| {});
    assert!(!ok);
    assert!(
        diag.diagnostics()
            .iter()
            .any(|d| d.message.contains("Variable cannot have type void"))
    );
}

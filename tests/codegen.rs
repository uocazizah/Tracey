#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use tracey::ast::Program;
use tracey::codegen::{CodegenError, CodegenOptions, TargetArch, generate};
use tracey::diagnostics::DiagnosticEngine;
use tracey::lexer::Lexer;
use tracey::parser::parse_program;

fn parse(src: &str) -> Program {
    let mut lexer = Lexer::new(src.as_bytes());
    let mut diag = DiagnosticEngine::new();
    let program = parse_program(&mut lexer, &mut diag);
    assert!(!diag.had_error(), "diags: {:?}", diag.diagnostics());
    program
}

fn generate_asm(src: &str, opt: i32) -> String {
    let program = parse(src);
    let options = CodegenOptions {
        source_name: "tiny.trc",
        module_id: 0,
        emit_runtime_helpers: false,
        optimization_level: opt,
    };
    generate(&program, TargetArch::AArch64, &options).expect("codegen")
}

#[test]
fn generator_produces_tiny_program_exact() {
    let out = generate_asm("int main() { return 42; }\n", 0);
    let expected = concat!(
        "    .text\n",
        "    .file \"tiny.trc\"\n",
        "    .globl main\n",
        "main:\n",
        "    stp x29, x30, [sp, #-16]!\n",
        "    mov x29, sp\n",
        "    .loc 1\n",
        "    .loc 1\n",
        "    .loc 1\n",
        "    mov x0, #42\n",
        "    movk x0, #0, lsl #16\n",
        "    movk x0, #0, lsl #32\n",
        "    movk x0, #0, lsl #48\n",
        "    b main_ret\n",
        "main_ret:\n",
        "    mov sp, x29\n",
        "    ldp x29, x30, [sp], #16\n",
        "    ret\n",
    );
    assert_eq!(out, expected);
}

#[test]
fn generate_rejects_unsupported_arch() {
    let program = parse("int main() { return 0; }");
    let options = CodegenOptions {
        source_name: "tiny.trc",
        module_id: 0,
        emit_runtime_helpers: false,
        optimization_level: 0,
    };
    let err = generate(&program, TargetArch::X86_64, &options).expect_err("unsupported");
    assert_eq!(err, CodegenError::UnsupportedArch);
}

#[test]
fn generate_skips_declarations_without_body() {
    let out = generate_asm("int f(int a); int main() { return 0; }\n", 0);
    assert!(!out.contains(".globl f"));
    assert!(out.contains(".globl main"));
}

#[test]
fn generate_emits_string_table_and_print() {
    let program = parse("int main() { print(\"hi\\n\"); return 0; }\n");
    let options = CodegenOptions {
        source_name: "str.trc",
        module_id: 3,
        emit_runtime_helpers: false,
        optimization_level: 0,
    };
    let out = generate(&program, TargetArch::AArch64, &options).expect("codegen");
    assert!(out.contains("adr x0, L3str0"));
    assert!(out.contains("bl __tracey_print_str"));
    assert!(out.contains("    .data\n"));
    assert!(out.contains("L3str0:\n    .asciz \"hi\\n\"\n"));
}

#[test]
fn optimization_folds_constant_expressions_at_level_one() {
    let unopt = generate_asm("int main() { return 1 + 2; }\n", 0);
    let opt = generate_asm("int main() { return 1 + 2; }\n", 1);
    assert!(unopt.contains("    add x0, x0, x1\n"));
    assert!(!opt.contains("    add x0, x0, x1\n"));
    assert!(opt.contains("    mov x0, #3\n"));
}

#[test]
fn optimization_eliminates_dead_if_at_level_two() {
    let src = "int main() { if (1) { return 7; } else { return 8; } }\n";
    let opt = generate_asm(src, 2);
    assert!(opt.contains("    mov x0, #7\n"));
    assert!(!opt.contains("    mov x0, #8\n"));
    assert!(!opt.contains("beq .Lelse"));
}

#[test]
fn generate_emits_switch_and_loops() {
    let src = concat!(
        "int main() {\n",
        "  int v = 0;\n",
        "  while (v < 2) { v = v + 1; }\n",
        "  switch (v) {\n",
        "    case 1: v = 3; break;\n",
        "    default: v = 4;\n",
        "  }\n",
        "  return v;\n",
        "}\n",
    );
    let out = generate_asm(src, 0);
    assert!(out.contains(".Lwhile0:"));
    assert!(out.contains(".Lendwhile1:"));
    assert!(out.contains(".Lendswitch2:"));
    assert!(out.contains(".Lcasebody4:"));
}

#[test]
fn generate_rejects_oversized_local_arrays_without_panicking() {
    use tracey::ast::{FunctionDecl, Program, Stmt, StmtKind, StructDef, TypeKind};
    use tracey::diagnostics::Span;

    let loc = Span::point(1, 1);
    let make_program =
        |ty: TypeKind, struct_id: i32, array_size: usize, structs: Vec<StructDef>| {
            let body = Stmt::new(
                StmtKind::Block {
                    statements: vec![Stmt::new(
                        StmtKind::VarDecl {
                            ty,
                            struct_id,
                            fn_sig: None,
                            name: "a".to_string(),
                            array_size,
                            init: None,
                        },
                        loc,
                    )],
                },
                loc,
            );
            Program {
                functions: vec![FunctionDecl {
                    return_type: TypeKind::Int,
                    return_struct_id: -1,
                    return_fn_sig: None,
                    name: "main".to_string(),
                    params: Vec::new(),
                    variadic: false,
                    body: Some(Box::new(body)),
                    loc,
                }],
                structs,
                globals: Vec::new(),
            }
        };
    let options = CodegenOptions {
        source_name: "bad.trc",
        module_id: 0,
        emit_runtime_helpers: false,
        optimization_level: 0,
    };

    let scalar = make_program(TypeKind::Int, -1, usize::MAX, Vec::new());
    let err = generate(&scalar, TargetArch::AArch64, &options).expect_err("overflow");
    assert_eq!(err, CodegenError::FrameTooLarge);

    let big_struct = StructDef {
        name: "S".to_string(),
        members: Vec::new(),
        size: 16,
        alignment: 8,
    };
    let struct_arr = make_program(TypeKind::Struct, 0, usize::MAX / 16 + 1, vec![big_struct]);
    let err = generate(&struct_arr, TargetArch::AArch64, &options).expect_err("struct overflow");
    assert_eq!(err, CodegenError::FrameTooLarge);
}

#[test]
fn generate_global_variables() {
    let out = generate_asm(
        "int counter = 10; int main() { counter = counter + 1; counter++; counter += 2; return counter; }\n",
        0,
    );
    assert!(out.contains("adr x16, L0glob_counter"));
    assert!(out.contains("L0glob_counter:"));
    assert!(out.contains(".quad 10"));
    assert!(out.contains("ldrsw x0, [x16]"));
    assert!(out.contains("str w0, [x16]"));
}

#[test]
fn generate_global_uses_module_label_prefix() {
    let program = parse("int value; int main() { return value; }\n");
    let options = CodegenOptions {
        source_name: "g.trc",
        module_id: 3,
        emit_runtime_helpers: false,
        optimization_level: 0,
    };
    let out = generate(&program, TargetArch::AArch64, &options).expect("codegen");
    assert!(out.contains("adr x16, L3glob_value"));
    assert!(out.contains("L3glob_value:"));
    assert!(out.contains(".quad 0"));
}

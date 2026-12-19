#![allow(clippy::expect_used, clippy::unwrap_used)]
use tracey::codegen::{CodegenOptions, TargetArch, generate};
use tracey::diagnostics::DiagnosticEngine;
use tracey::lexer::Lexer;
use tracey::parser::parse_program;
use tracey::runtime::emit_runtime_helpers;

#[test]
fn emits_aarch64_helpers_in_expected_order() {
    let mut out = String::new();
    emit_runtime_helpers(&mut out, TargetArch::AArch64);
    assert!(!out.is_empty());
    assert!(out.starts_with("    .globl __tracey_print_int\n__tracey_print_int:\n"));
    assert!(out.ends_with("    ret\n"));
    let labels = [
        "__tracey_print_int:",
        "__tracey_print_str:",
        "__tracey_input_int:",
        "__tracey_input_str:",
        "__tracey_putchar:",
        "__tracey_getchar:",
        "__tracey_puts:",
        "__tracey_fget:",
        "__tracey_scanf:",
        "__tracey_scanfs:",
        "__tracey_read_byte:",
    ];
    let mut previous = 0usize;
    for label in labels {
        let position = out.find(label).unwrap_or_else(|| panic!("missing {label}"));
        assert!(
            position >= previous,
            "{label} out of order (position {position} < {previous})"
        );
        previous = position;
    }
    assert!(out.contains("Lpi_pos:"));
    assert!(out.contains("Li_str_invalid:"));
    assert!(out.contains("Lgc_eof:"));
    assert!(out.contains("Lfget_invalid:"));
    assert!(out.contains("Lscanfs_d:"));
    assert!(out.contains("Li_rb_ok:"));
}

#[test]
fn non_aarch64_emits_nothing() {
    let mut out = String::from("prefix");
    emit_runtime_helpers(&mut out, TargetArch::X86_64);
    assert_eq!(out, "prefix");
}

#[test]
fn codegen_appends_runtime_helpers_when_enabled() {
    let mut lexer = Lexer::new(b"int main() { return 0; }\n");
    let mut diag = DiagnosticEngine::new();
    let program = parse_program(&mut lexer, &mut diag);
    assert!(!diag.had_error());
    let options = CodegenOptions {
        source_name: "tiny.trc",
        module_id: 0,
        emit_runtime_helpers: true,
        optimization_level: 0,
    };
    let asm = generate(&program, TargetArch::AArch64, &options).expect("codegen");
    let mut runtime = String::new();
    emit_runtime_helpers(&mut runtime, TargetArch::AArch64);
    assert!(asm.ends_with(&runtime));
    assert!(asm.contains("__tracey_print_int:"));
}

#![allow(clippy::expect_used, clippy::unwrap_used)]

use tracey::diagnostics::{DiagnosticEngine, Severity, Span};

const TEST_SOURCE: &str = concat!(
    "int main()\n",
    "{\n",
    "    int i = 0;\n",
    "    double d = 3.5;\n",
    "    i = d;\n",
    "    return 0;\n",
    "}\n",
);

fn render(ctx: &DiagnosticEngine, path: &str, source: Option<&str>) -> String {
    ctx.render_all(path, source.map(str::as_bytes))
        .into_iter()
        .map(|b| b as char)
        .collect()
}

#[test]
fn diag_emits_error_header_and_caret() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.emit(
        Severity::Error,
        None,
        Span::point(5, 5),
        "unexpected token",
    );
    assert!(ctx.had_error());
    assert!(!ctx.had_warning());

    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert_eq!(
        out,
        "src.trc:5:5: error unexpected token\n        i = d;\n        ^\n"
    );
}

#[test]
fn diag_warning_carries_flag() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.emit(
        Severity::Warning,
        Some("narrowing"),
        Span::point(5, 5),
        "Narrowing conversion in assignment",
    );
    assert!(ctx.had_warning());
    assert!(!ctx.had_error());

    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert!(out.contains(
        "warning Narrowing conversion in assignment [-Wnarrowing]"
    ));
}

#[test]
fn diag_werror_promotes_warning() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.werror = true;
    ctx.emit(
        Severity::Warning,
        Some("narrowing"),
        Span::point(5, 5),
        "Narrowing conversion in assignment",
    );
    assert!(ctx.had_error());

    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert!(out.contains("error Narrowing conversion in assignment"));
}

#[test]
fn diag_flag_error_only_affects_matching_flag() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.flag_error("narrowing");
    ctx.emit(
        Severity::Warning,
        Some("narrowing"),
        Span::point(5, 5),
        "Narrowing conversion in assignment",
    );
    ctx.emit(
        Severity::Warning,
        Some("shadow"),
        Span::point(4, 5),
        "Declaration shadows outer scope",
    );
    assert!(ctx.had_error());

    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert!(out.contains("error Narrowing conversion"));
    assert!(out.contains("warning Declaration shadows"));
}

#[test]
fn diag_disabled_flag_is_suppressed() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.flag_disable("narrowing");
    ctx.emit(
        Severity::Warning,
        Some("narrowing"),
        Span::point(5, 5),
        "Narrowing conversion in assignment",
    );
    assert!(!ctx.had_warning());
    assert_eq!(ctx.diagnostic_count(), 0);

    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert_eq!(out, "");
}

#[test]
fn diag_tip_requires_tips_enabled() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.emit(
        Severity::Warning,
        Some("narrowing"),
        Span::point(5, 5),
        "Narrowing conversion in assignment",
    );
    ctx.tip("use an explicit cast");
    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert!(!out.contains("tip:"));

    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.tips_enabled = true;
    ctx.emit(
        Severity::Warning,
        Some("narrowing"),
        Span::point(5, 5),
        "Narrowing conversion in assignment",
    );
    ctx.tip("use an explicit cast");
    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert!(out.contains("tip: use an explicit cast"));
}

#[test]
fn diag_note_renders_context() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.emit(
        Severity::Error,
        None,
        Span::point(5, 5),
        "incompatible assignment",
    );
    ctx.note(4, 5, "declared here");

    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert!(out.contains("note: declared here"));
    assert!(out.contains("    double d = 3.5;\n        ^\n"));
}

#[test]
fn diag_color_disabled_has_no_escapes() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.emit(
        Severity::Warning,
        Some("narrowing"),
        Span::point(5, 5),
        "Narrowing conversion in assignment",
    );
    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert!(!out.contains('\u{1b}'));
}

#[test]
fn diag_color_enabled_has_escapes() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = true;
    ctx.emit(
        Severity::Warning,
        Some("narrowing"),
        Span::point(5, 5),
        "Narrowing conversion in assignment",
    );
    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert!(out.contains("\u{1b}["));
}

#[test]
fn diag_flag_queries() {
    let mut ctx = DiagnosticEngine::new();
    assert!(!ctx.flag_is_enabled("narrowing"));
    assert!(!ctx.flag_is_error("narrowing"));

    ctx.flag_enable("narrowing");
    assert!(ctx.flag_is_enabled("narrowing"));

    ctx.flag_error("narrowing");
    assert!(ctx.flag_is_error("narrowing"));

    ctx.flag_disable("narrowing");
    assert!(!ctx.flag_is_enabled("narrowing"));
}

#[test]
fn diag_without_source_omits_snippet() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.emit(Severity::Error, None, Span::point(1, 1), "boom");
    let out = render(&ctx, "src.trc", None);
    assert!(out.contains("src.trc:1:1: error boom"));
    assert!(!out.contains('^'));
}

#[test]
fn diag_range_renders_multiple_carets() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.emit(
        Severity::Error,
        None,
        Span {
            line: 5,
            column: 5,
            end_line: 5,
            end_column: 7,
        },
        "two chars",
    );
    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert_eq!(
        out,
        "src.trc:5:5: error two chars\n        i = d;\n        ^^\n"
    );
}

#[test]
fn diag_tab_columns_expand_to_next_tab_stop() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.emit(Severity::Error, None, Span::point(1, 3), "after tab");
    let out = render(&ctx, "t.trc", Some("a\tb\n"));
    assert_eq!(out, "t.trc:1:3: error after tab\n    a\tb\n            ^\n");
}

#[test]
fn diag_fix_renders_replacement() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.tips_enabled = true;
    ctx.emit(
        Severity::Warning,
        None,
        Span {
            line: 5,
            column: 5,
            end_line: 5,
            end_column: 6,
        },
        "missing type",
    );
    ctx.fix("int %s");
    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert!(out.contains("help: replace `i` with `int i`"), "out={out:?}");
}

#[test]
fn diag_line_beyond_source_omits_snippet() {
    let mut ctx = DiagnosticEngine::new();
    ctx.color = false;
    ctx.emit(Severity::Error, None, Span::point(99, 1), "past eof");
    let out = render(&ctx, "src.trc", Some(TEST_SOURCE));
    assert_eq!(out, "src.trc:99:1: error past eof\n");
}

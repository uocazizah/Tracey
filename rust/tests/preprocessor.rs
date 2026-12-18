#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::atomic::{AtomicUsize, Ordering};
use tracey::preprocessor::{PreprocessConfig, PreprocessResult, preprocess};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

fn run_pp(
    src: &str,
    include_paths: &[String],
    base_dir: Option<&str>,
    defines: &[String],
) -> (PreprocessResult, String) {
    let mut err = Vec::new();
    let result = preprocess(
        src.as_bytes(),
        &PreprocessConfig {
            include_paths,
            base_dir,
            defines,
        },
        &mut err,
    );
    (result, String::from_utf8_lossy(&err).into_owned())
}

fn preprocess_with_defines(src: &str, defines: &[&str]) -> (String, bool, String) {
    let defs: Vec<String> = defines.iter().map(|s| s.to_string()).collect();
    let (result, err) = run_pp(src, &[], None, &defs);
    (
        String::from_utf8_lossy(&result.content).into_owned(),
        result.had_error,
        err,
    )
}

fn pp(src: &str) -> (String, bool, String) {
    preprocess_with_defines(src, &[])
}

fn temp_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tracey_pp_test_{}_{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn preprocessor_define_without_value_defaults_to_one() {
    let (content, had_error, _) =
        preprocess_with_defines("int x = VALUE;\n", &["VALUE"]);
    assert!(!had_error);
    assert!(content.contains("int x = 1;"));
}

#[test]
fn preprocessor_define_with_value_is_substituted() {
    let (content, had_error, _) =
        preprocess_with_defines("int x = VALUE;\n", &["VALUE=42"]);
    assert!(!had_error);
    assert!(content.contains("int x = 42;"));
}

#[test]
fn preprocessor_define_value_keeps_extra_equals() {
    let (content, had_error, _) =
        preprocess_with_defines("int x = EXPR;\n", &["EXPR=a=b"]);
    assert!(!had_error);
    assert!(content.contains("int x = a=b;"));
}

#[test]
fn preprocessor_define_with_empty_value_is_still_defined() {
    let (content, had_error, _) = preprocess_with_defines(
        "#ifdef VALUE\nint y = 7;\n#endif\n",
        &["VALUE="],
    );
    assert!(!had_error);
    assert!(content.contains("int y = 7;"));
}

#[test]
fn preprocessor_define_is_visible_to_ifdef() {
    let (content, had_error, _) =
        preprocess_with_defines("#ifdef FEATURE\nint y = 7;\n#endif\n", &["FEATURE"]);
    assert!(!had_error);
    assert!(content.contains("int y = 7;"));
}

#[test]
fn preprocessor_malformed_define_is_skipped() {
    let (content, had_error, err) = preprocess_with_defines("int a = 1;\n", &["1BAD=2"]);
    assert!(!had_error);
    assert_eq!(content, "int a = 1;\n");
    assert!(err.contains("warning: ignoring malformed macro definition '1BAD=2'"));
}

#[test]
fn preprocessor_duplicate_define_last_wins() {
    let (content, had_error, _) =
        preprocess_with_defines("int x = VALUE;\n", &["VALUE=1", "VALUE=2"]);
    assert!(!had_error);
    assert!(content.contains("int x = 2;"));
}

#[test]
fn preprocessor_source_define_overrides_command_line() {
    let (content, had_error, _) = preprocess_with_defines(
        "#define VALUE 9\nint x = VALUE;\n",
        &["VALUE=1"],
    );
    assert!(!had_error);
    assert!(content.contains("int x = 9;"));
}

#[test]
fn preprocessor_empty_define_argument_is_skipped() {
    let (content, had_error, _) = preprocess_with_defines("int a = 1;\n", &[""]);
    assert!(!had_error);
    assert_eq!(content, "int a = 1;\n");
}

#[test]
fn preprocessor_equals_only_define_is_skipped() {
    let (content, had_error, _) = preprocess_with_defines("int a = 1;\n", &["=x"]);
    assert!(!had_error);
    assert_eq!(content, "int a = 1;\n");
}

#[test]
fn preprocessor_malformed_define_does_not_stop_later_defines() {
    let (content, had_error, _) =
        preprocess_with_defines("int x = VALUE;\n", &["1BAD=2", "VALUE=7"]);
    assert!(!had_error);
    assert!(content.contains("int x = 7;"));
}

#[test]
fn preprocessor_empty_value_expands_to_nothing() {
    let (content, had_error, _) =
        preprocess_with_defines("int x = 1;\nVALUE\n", &["VALUE="]);
    assert!(!had_error);
    assert_eq!(content, "int x = 1;\n\n");
}

#[test]
fn preprocessor_function_macro_expands_arguments() {
    let (content, had_error, _) = pp(
        "#define ADD(a, b) ((a)+(b))\nint x = ADD(1, 2);\n",
    );
    assert!(!had_error);
    assert!(content.contains("int x = ((1)+(2));"));
}

#[test]
fn preprocessor_stringify_macro() {
    let (content, had_error, _) = pp("#define STR(x) #x\nchar *s = STR(hello);\n");
    assert!(!had_error);
    assert!(content.contains("char *s = \"hello\";"));
}

#[test]
fn preprocessor_paste_macro() {
    let (content, had_error, _) = pp("#define CAT(a,b) a##b\nint CAT(foo, bar);\n");
    assert!(!had_error);
    assert!(content.contains("int foobar;"));
}

#[test]
fn preprocessor_variadic_macro() {
    let (content, had_error, _) =
        pp("#define LOG(fmt, ...) printf(fmt, __VA_ARGS__)\nLOG(\"x\", 1);\n");
    assert!(!had_error);
    assert!(content.contains("printf(\"x\", 1);"));
}

#[test]
fn preprocessor_if_elif_else_chain() {
    let (content, had_error, _) = pp(
        "#if 0\nint a;\n#elif 1\nint b;\n#else\nint c;\n#endif\n",
    );
    assert!(!had_error);
    assert!(!content.contains("int a;"));
    assert!(content.contains("int b;"));
    assert!(!content.contains("int c;"));
}

#[test]
fn preprocessor_ifndef_and_undef() {
    let (content, had_error, _) = pp(
        "#define X 1\n#ifndef Y\nint y;\n#endif\n#undef X\n#ifdef X\nint x;\n#endif\n",
    );
    assert!(!had_error);
    assert!(content.contains("int y;"));
    assert!(!content.contains("int x;"));
}

#[test]
fn preprocessor_defined_builtin_and_defined_operator() {
    let (content, had_error, _) = pp(
        "#if defined(__GNUC__) && !defined(NOPE)\nint ok;\n#endif\n",
    );
    assert!(!had_error);
    assert!(content.contains("int ok;"));
}

#[test]
fn preprocessor_comments_in_condition() {
    let (content, had_error, _) = pp("#if 1 /* comment */\nint a;\n#endif\n");
    assert!(!had_error);
    assert!(content.contains("int a;"));
}

#[test]
fn preprocessor_string_literals_are_not_expanded() {
    let (content, had_error, _) = pp("#define X 1\nchar *s = \"X\";\n");
    assert!(!had_error);
    assert!(content.contains("char *s = \"X\";"));
}

#[test]
fn preprocessor_error_and_warning_directives() {
    let (content, had_error, err) = pp("#warning careful\n#error boom\nint x;\n");
    assert!(had_error);
    assert_eq!(err, "warning: careful\nerror: boom\n");
    assert!(content.contains("int x;"));
}

#[test]
fn preprocessor_include_local_and_guard() {
    let dir = temp_dir();
    let header = dir.join("header.h");
    std::fs::write(
        &header,
        "#ifndef H\n#define H\nint h;\n#endif\n",
    )
    .expect("write header");
    let dir_str = dir.to_str().expect("utf8").to_string();
    let (result, err) = run_pp(
        "#include \"header.h\"\n#include \"header.h\"\n",
        &[],
        Some(&dir_str),
        &[],
    );
    let content = String::from_utf8_lossy(&result.content);
    assert!(!result.had_error, "err={err}");
    assert_eq!(content.matches("int h;").count(), 1);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn preprocessor_include_search_path_and_system_angle() {
    let dir = temp_dir();
    std::fs::write(dir.join("inc.h"), "int i;\n").expect("write");
    let paths = vec![dir.to_str().expect("utf8").to_string()];
    let (result, err) = run_pp(
        "#include <inc.h>\nfloat f;\n",
        &paths,
        None,
        &[],
    );
    let content = String::from_utf8_lossy(&result.content);
    assert!(!result.had_error, "err={err}");
    assert!(content.contains("int i;"));
    assert!(content.contains("float f;"));
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn preprocessor_missing_include_reports_error() {
    let (_, err) = run_pp("#include \"nope.h\"\n", &[], None, &[]);
    let (result, stderr) = {
        let mut e = Vec::new();
        let r = preprocess(
            b"#include \"nope.h\"\n",
            &PreprocessConfig {
                include_paths: &[],
                base_dir: None,
                defines: &[],
            },
            &mut e,
        );
        (r, String::from_utf8_lossy(&e).into_owned())
    };
    let _ = err;
    assert!(result.had_error);
    assert!(stderr.contains("Error: cannot find included file 'nope.h'"));
}

#[test]
fn preprocessor_deeply_nested_condition_terminates() {
    let src = format!(
        "#if {}1{}\nint ok;\n#endif\n",
        "(".repeat(10000),
        ")".repeat(10000)
    );
    let (content, had_error, _) = pp(&src);
    let _ = (content, had_error);
}

#[test]
fn preprocessor_self_referential_macro_terminates() {
    let (content, had_error, _) = pp("#define A A\nA\n");
    assert!(!had_error);
    assert!(!content.is_empty());
}

#[test]
fn preprocessor_source_without_trailing_newline_gets_newline() {
    let (content, had_error, _) = pp("int x;");
    assert!(!had_error);
    assert_eq!(content, "int x;\n");
}

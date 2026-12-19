#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::PathBuf;
use std::process::{Command, Output};

fn traceyc() -> &'static str {
    env!("CARGO_BIN_EXE_traceyc")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("rust/ has a parent")
        .to_path_buf()
}

fn case_01() -> PathBuf {
    repo_root().join("tests").join("case_01.trc")
}

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("tracey_cli_test_{}_{}", std::process::id(), name))
}

fn run(args: &[&str]) -> Output {
    Command::new(traceyc())
        .args(args)
        .output()
        .expect("run traceyc")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn assembly_to_stdout_and_file() {
    let case = case_01();
    let case_str = case.to_str().expect("utf-8 path");
    let output = run(&["-S", case_str]);
    assert!(
        output.status.success(),
        "traceyc -S failed: {}",
        stderr(&output)
    );
    let asm = stdout(&output);
    assert!(asm.starts_with("    .text\n"), "unexpected assembly: {asm}");
    assert!(asm.contains("    .globl main\n"));
    assert!(asm.contains("main:\n"));
    assert!(asm.contains("__tracey_print_int:"));
    assert!(stderr(&output).is_empty());

    let out_path = temp_path("case01.s");
    let _ = std::fs::remove_file(&out_path);
    let output = run(&["-S", case_str, "-o", out_path.to_str().expect("utf-8 path")]);
    assert!(
        output.status.success(),
        "traceyc -S -o failed: {}",
        stderr(&output)
    );
    assert!(stdout(&output).is_empty());
    let file_asm = std::fs::read_to_string(&out_path).expect("read assembly output");
    let _ = std::fs::remove_file(&out_path);
    assert_eq!(file_asm, asm);
}

#[test]
fn help_and_version_exit_zero() {
    let output = run(&["--help"]);
    assert!(output.status.success());
    let out = stdout(&output);
    assert!(out.starts_with("Usage: traceyc [options] [input_files...]\n"));
    assert!(out.contains("Tracey compiler - compile .trc files"));
    assert!(out.contains("-O<level>"));
    assert!(stderr(&output).is_empty());

    let output = run(&["--version"]);
    assert!(output.status.success());
    let out = stdout(&output);
    assert!(out.starts_with("traceyc version "));
    assert!(out.contains("Target: native\n"));
    assert!(out.contains("ABI: 64-bit\n"));
    assert!(stderr(&output).is_empty());
}

#[test]
fn missing_input_and_no_inputs_report_errors() {
    let missing = temp_path("does_not_exist.trc");
    let _ = std::fs::remove_file(&missing);
    let output = run(&[missing.to_str().expect("utf-8 path")]);
    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(err.contains("Error: failed to read input file"));
    assert!(err.contains("Failed to open source file"));

    let output = run(&[]);
    assert_eq!(output.status.code(), Some(2));
    let err = stderr(&output);
    assert!(err.contains("no input files provided"));
    assert!(err.contains("pass at least one .trc source file"));
}

#[test]
fn unknown_option_and_unsafe_output_path_are_rejected() {
    let output = run(&["--definitely-not-an-option"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("Invalid command-line argument"));
    assert!(stderr(&output).contains("Review the command-line syntax")
        || stderr(&output).contains("review the command-line syntax"));

    let src = temp_path("unsafe.trc");
    std::fs::write(&src, "int main() { return 0; }\n").expect("write source");
    let out_path = "/tmp/opencode/../opencode/tracey_unsafe_output.s";
    let _ = std::fs::remove_file(out_path);
    let output = Command::new(traceyc())
        .args([
            "-S",
            src.to_str().expect("utf-8 path"),
            "-o",
            out_path,
        ])
        .output()
        .expect("run traceyc");
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(out_path);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("unsafe output path"));
    assert!(!std::path::Path::new(out_path).exists());
}

#[test]
fn compiles_and_links_a_runnable_executable() {
    let src = temp_path("build.trc");
    let exe = temp_path("build.elf");
    let _ = std::fs::remove_file(&exe);
    std::fs::write(&src, "int main() { return 7; }\n").expect("write source");
    let output = run(&[src.to_str().expect("utf-8 path"), "-o", exe.to_str().expect("utf-8 path")]);
    let _ = std::fs::remove_file(&src);
    assert!(
        output.status.success(),
        "traceyc build failed: {}",
        stderr(&output)
    );
    assert_eq!(
        stdout(&output),
        format!("Output: {}\n", exe.to_str().expect("utf-8 path"))
    );
    let bytes = std::fs::read(&exe).expect("read executable");
    assert!(bytes.len() >= 64);
    assert_eq!(&bytes[0..4], b"\x7fELF");
    let mut perms = std::fs::metadata(&exe).expect("metadata").permissions();
    use std::os::unix::fs::PermissionsExt;
    assert_ne!(perms.mode() & 0o111, 0);
    if cfg!(target_arch = "aarch64") {
        let status = Command::new(&exe).status().expect("run built executable");
        assert_eq!(status.code(), Some(7));
    }
    perms.set_mode(0o600);
    let _ = std::fs::set_permissions(&exe, perms);
    let _ = std::fs::remove_file(&exe);
}

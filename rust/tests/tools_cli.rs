#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("rust/ has a parent")
        .to_path_buf()
}

fn snapshot(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("snapshots")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing snapshot {name}"))
}

fn case_path(name: &str) -> PathBuf {
    repo_root().join("tests").join(name)
}

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("tracey_tools_test_{}_{}", std::process::id(), name))
}

fn run(bin: &str, args: &[&str]) -> Output {
    Command::new(bin).args(args).output().expect("run tool")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn traceyc() -> &'static str {
    env!("CARGO_BIN_EXE_traceyc")
}

fn traceyas() -> &'static str {
    env!("CARGO_BIN_EXE_traceyas")
}

fn traceyld() -> &'static str {
    env!("CARGO_BIN_EXE_traceyld")
}

#[test]
fn help_and_version_snapshots() {
    let out = run(traceyc(), &["--help"]);
    assert!(out.status.success());
    assert_eq!(stdout(&out), snapshot("traceyc_help.txt"));
    assert!(stderr(&out).is_empty());

    let out = run(traceyc(), &["--version"]);
    assert!(out.status.success());
    let version = stdout(&out);
    assert!(version.starts_with("traceyc version "));
    assert!(version.contains("Target: native\nABI: 64-bit\n"));
    assert!(version.contains("Toolchain: rustc (edition 2024)\n"));
    assert!(version.contains("Built: unknown\n"));
    let captured = snapshot("traceyc_version.txt");
    assert!(captured.starts_with("traceyc version "));
    assert!(stderr(&out).is_empty());

    let out = run(traceyas(), &["--help"]);
    assert!(out.status.success());
    assert_eq!(stdout(&out), snapshot("traceyas_help.txt"));
    assert!(stderr(&out).is_empty());

    let out = run(traceyas(), &["--version"]);
    assert!(out.status.success());
    assert_eq!(stdout(&out), snapshot("traceyas_version.txt"));
    assert!(stderr(&out).is_empty());

    let out = run(traceyld(), &["--help"]);
    assert!(out.status.success());
    assert_eq!(stdout(&out), snapshot("traceyld_help.txt"));
    assert!(stderr(&out).is_empty());

    let out = run(traceyld(), &["--version"]);
    assert!(out.status.success());
    assert_eq!(stdout(&out), snapshot("traceyld_version.txt"));
    assert!(stderr(&out).is_empty());
}

#[test]
fn round_trip_assembly_and_link_matches_full_compile() {
    let case = case_path("case_82.trc");
    let case_str = case.to_str().expect("utf-8 path");
    let asm = temp_path("roundtrip.s");
    let obj_flag = temp_path("roundtrip_flag.o");
    let obj_pos = temp_path("roundtrip_pos.o");
    let rt_flag = temp_path("roundtrip_flag.elf");
    let rt_pos = temp_path("roundtrip_pos.elf");
    let full = temp_path("roundtrip_full.elf");
    for path in [&asm, &obj_flag, &obj_pos, &rt_flag, &rt_pos, &full] {
        let _ = std::fs::remove_file(path);
    }

    let out = run(
        traceyc(),
        &["-S", case_str, "-o", asm.to_str().expect("utf-8 path")],
    );
    assert!(out.status.success(), "traceyc -S failed: {}", stderr(&out));

    let out = run(
        traceyas(),
        &[
            asm.to_str().expect("utf-8 path"),
            "-o",
            obj_flag.to_str().expect("utf-8 path"),
        ],
    );
    assert!(out.status.success(), "traceyas -o failed: {}", stderr(&out));
    let out = run(
        traceyas(),
        &[
            asm.to_str().expect("utf-8 path"),
            obj_pos.to_str().expect("utf-8 path"),
        ],
    );
    assert!(
        out.status.success(),
        "traceyas positional failed: {}",
        stderr(&out)
    );
    let obj_flag_bytes = std::fs::read(&obj_flag).expect("read object");
    let obj_pos_bytes = std::fs::read(&obj_pos).expect("read positional object");
    assert_eq!(obj_flag_bytes, obj_pos_bytes);

    let out = run(
        traceyc(),
        &[case_str, "-o", full.to_str().expect("utf-8 path")],
    );
    assert!(out.status.success(), "traceyc build failed: {}", stderr(&out));

    let out = run(
        traceyld(),
        &[
            obj_flag.to_str().expect("utf-8 path"),
            "-o",
            rt_flag.to_str().expect("utf-8 path"),
        ],
    );
    assert!(out.status.success(), "traceyld -o failed: {}", stderr(&out));
    let out = run(
        traceyld(),
        &[
            rt_pos.to_str().expect("utf-8 path"),
            obj_pos.to_str().expect("utf-8 path"),
        ],
    );
    assert!(
        out.status.success(),
        "traceyld positional failed: {}",
        stderr(&out)
    );

    let full_bytes = std::fs::read(&full).expect("read full executable");
    let rt_flag_bytes = std::fs::read(&rt_flag).expect("read roundtrip executable");
    let rt_pos_bytes = std::fs::read(&rt_pos).expect("read positional executable");
    assert_eq!(rt_flag_bytes, rt_pos_bytes);
    assert_eq!(full_bytes, rt_flag_bytes);

    if cfg!(target_arch = "aarch64") {
        for (exe, needs_chmod) in [(&full, false), (&rt_flag, true)] {
            if needs_chmod {
                let mut perms = std::fs::metadata(exe).expect("metadata").permissions();
                perms.set_mode(perms.mode() | 0o111);
                std::fs::set_permissions(exe, perms).expect("chmod executable");
            }
            let out = Command::new(exe).output().expect("run executable");
            assert!(out.status.success(), "executable failed: {out:?}");
            assert_eq!(stdout(&out), "hello");
        }
    }

    for path in [&asm, &obj_flag, &obj_pos, &rt_flag, &rt_pos, &full] {
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn traceyld_rejects_unsafe_output_and_missing_objects() {
    let out = run(traceyld(), &[]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stderr(&out),
        "Error: usage: tracey-ld <out.elf> <obj1.o> [obj2.o...]\n\
         \x1b[1;34mnote:\x1b[0m provide an output executable and at least one object file\n"
    );

    let out = run(traceyld(), &["-o"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("usage: tracey-ld"));

    let out = run(traceyld(), &["-o", "out.elf"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("usage: tracey-ld"));

    let unsafe_out = "/tmp/opencode/../opencode/tracey_unsafe.elf";
    let _ = std::fs::remove_file(unsafe_out);
    let missing = temp_path("missing.o");
    let _ = std::fs::remove_file(&missing);
    let out = run(
        traceyld(),
        &[
            missing.to_str().expect("utf-8 path"),
            "-o",
            unsafe_out,
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("unsafe output path"));
    assert!(!std::path::Path::new(unsafe_out).exists());

    let out_path = temp_path("missing_input.elf");
    let _ = std::fs::remove_file(&out_path);
    let out = run(
        traceyld(),
        &[
            out_path.to_str().expect("utf-8 path"),
            missing.to_str().expect("utf-8 path"),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("cannot read"));
    assert!(err.contains("linking failed"));
    assert!(!out_path.exists());
}

#[test]
fn traceyas_error_paths_and_missing_arguments() {
    let out = run(traceyas(), &[]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stderr(&out),
        "Error: usage: tracey-as <input.s> <output.o>\n\
         \x1b[1;34mnote:\x1b[0m provide an assembly input and output object path\n"
    );

    let out = run(traceyas(), &["-o"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("usage: tracey-as"));

    let missing = temp_path("missing.s");
    let obj = temp_path("unused.o");
    let _ = std::fs::remove_file(&missing);
    let _ = std::fs::remove_file(&obj);
    let out = run(
        traceyas(),
        &[
            missing.to_str().expect("utf-8 path"),
            obj.to_str().expect("utf-8 path"),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("cannot read assembly input"));

    let invalid_src = temp_path("invalid.s");
    let invalid_obj = temp_path("invalid.o");
    let _ = std::fs::remove_file(&invalid_obj);
    std::fs::write(&invalid_src, "bogus x0\n").expect("write invalid asm");
    let out = run(
        traceyas(),
        &[
            invalid_src.to_str().expect("utf-8 path"),
            invalid_obj.to_str().expect("utf-8 path"),
        ],
    );
    let _ = std::fs::remove_file(&invalid_src);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("assembly failed: Unknown assembler instruction: bogus"));
    assert!(!invalid_obj.exists());

    let valid_src = temp_path("valid.s");
    let unsafe_obj = "/tmp/opencode/../opencode/tracey_unsafe.o";
    let _ = std::fs::remove_file(unsafe_obj);
    std::fs::write(&valid_src, "    .text\n    ret\n").expect("write valid asm");
    let out = run(
        traceyas(),
        &[
            valid_src.to_str().expect("utf-8 path"),
            "-o",
            unsafe_obj,
        ],
    );
    let _ = std::fs::remove_file(&valid_src);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("unsafe output path"));
    assert!(!std::path::Path::new(unsafe_obj).exists());
}

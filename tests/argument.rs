#![allow(clippy::expect_used, clippy::unwrap_used)]

use tracey::argument::{
    Args, ArgsConfig, ArgsError, OptLevel, find_define, has_include_path, parse_args, print_debug,
    print_help, print_version,
};

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn argument_stub() {
    let args = Args::default();
    assert!(args.inputs.is_empty());
}

#[test]
fn argument_parses_input_file() {
    let args = parse_args(&argv(&["tracey", "input.trc"]), None).expect("parse");
    assert_eq!(args.inputs.len(), 1);
    assert_eq!(args.inputs.first().map(String::as_str), Some("input.trc"));
    assert_eq!(args.optimization, OptLevel::None);
    assert_eq!(args.program_name, "tracey");
}

#[test]
fn argument_parses_flags_and_values() {
    let args = parse_args(
        &argv(&[
            "tracey", "-O2", "-I", "inc", "-D", "FOO=1", "-D", "BAR", "-o", "out.o", "-g",
            "-Werror", "-V", "-S", "src.trc",
        ]),
        None,
    )
    .expect("parse");
    assert_eq!(args.optimization, OptLevel::Level2);
    assert!(has_include_path(&args, "inc"));
    assert!(!has_include_path(&args, "missing"));
    assert_eq!(find_define(&args, "FOO"), Some("FOO=1"));
    assert_eq!(find_define(&args, "BAR"), Some("BAR"));
    assert_eq!(find_define(&args, "MISSING"), None);
    assert_eq!(args.output.as_deref(), Some("out.o"));
    assert!(args.debug_info);
    assert!(args.werror);
    assert!(args.verbose);
    assert!(args.assembly);
    assert_eq!(args.inputs.len(), 1);
    assert_eq!(args.inputs.first().map(String::as_str), Some("src.trc"));
}

#[test]
fn argument_parses_help() {
    let args = parse_args(&argv(&["tracey", "--help"]), None).expect("parse");
    assert!(args.help);
    assert!(!args.version);
}

#[test]
fn argument_parses_version() {
    let args = parse_args(&argv(&["tracey", "-v"]), None).expect("parse");
    assert!(args.version);
    assert!(!args.help);
}

#[test]
fn argument_reports_missing_value() {
    let err = parse_args(&argv(&["tracey", "-o"]), None).expect_err("missing");
    assert_eq!(err, ArgsError::MissingArg);
}

#[test]
fn argument_reports_empty_value() {
    let err = parse_args(&argv(&["tracey", ""]), None).expect_err("empty");
    assert_eq!(err, ArgsError::EmptyArg);
}

#[test]
fn argument_rejects_unknown_option() {
    let err = parse_args(&argv(&["tracey", "--bogus"]), None).expect_err("unknown");
    assert_eq!(err, ArgsError::Invalid);
}

#[test]
fn argument_accepts_unknown_option_when_configured() {
    let config = ArgsConfig {
        allow_unknown_options: true,
        version_string: "1.0-test",
        ..ArgsConfig::default()
    };
    let args = parse_args(&argv(&["tracey", "--bogus"]), Some(&config)).expect("parse");
    assert_eq!(args.inputs.len(), 0);
    assert_eq!(args.version_string, "1.0-test");
}

#[test]
fn argument_enforces_max_args() {
    let config = ArgsConfig {
        max_args: 1,
        version_string: "1.0-test",
        ..ArgsConfig::default()
    };
    let err = parse_args(&argv(&["tracey", "input.trc"]), Some(&config)).expect_err("too many");
    assert_eq!(err, ArgsError::TooMany);
}

#[test]
fn argument_initialized_state_is_empty() {
    let args = Args::default();
    assert_eq!(args.inputs.len(), 0);
    assert_eq!(args.include_paths.len(), 0);
    assert_eq!(args.defines.len(), 0);
    assert_eq!(args.output, None);
    assert_eq!(args.disabled_flags.len(), 0);
    assert_eq!(args.error_flags.len(), 0);
    assert_eq!(args.optimization, OptLevel::None);
    assert!(!args.help);
    assert!(!args.version);
    assert!(!args.verbose);
    assert!(!args.werror);
    assert!(!args.debug_info);
    assert!(!args.assembly);
    assert!(args.color_auto);
}

#[test]
fn argument_parses_warning_control_flags() {
    let args = parse_args(
        &argv(&[
            "tracey",
            "-Wno=narrowing",
            "-Werror=sign-compare",
            "-Wall",
            "-Wextra",
            "-Wpedantic",
            "-Wtips",
            "src.trc",
        ]),
        None,
    )
    .expect("parse");
    assert_eq!(args.disabled_flags, vec!["narrowing".to_string()]);
    assert_eq!(args.error_flags, vec!["sign-compare".to_string()]);
    assert!(args.tips);
    assert_eq!(args.inputs, vec!["src.trc".to_string()]);
}

#[test]
fn argument_parses_color_modes() {
    let args = parse_args(&argv(&["tracey", "--color=always"]), None).expect("parse");
    assert!(args.color);
    assert!(!args.color_auto);

    let args = parse_args(&argv(&["tracey", "--color=never"]), None).expect("parse");
    assert!(!args.color);
    assert!(!args.color_auto);

    let args = parse_args(&argv(&["tracey", "--color"]), None).expect("parse");
    assert!(args.color);
    assert!(!args.color_auto);

    let args = parse_args(&argv(&["tracey", "--no-color"]), None).expect("parse");
    assert!(!args.color);
    assert!(!args.color_auto);

    let err = parse_args(&argv(&["tracey", "--color=sometimes"]), None).expect_err("invalid");
    assert_eq!(err, ArgsError::Invalid);
}

#[test]
fn argument_error_strings_are_stable() {
    assert_eq!(ArgsError::Ok.message(), "No error");
    assert_eq!(
        ArgsError::NoMem.message(),
        "Out of memory while parsing command-line arguments"
    );
    assert_eq!(
        ArgsError::Invalid.message(),
        "Invalid command-line argument"
    );
    assert_eq!(
        ArgsError::TooMany.message(),
        "Too many command-line arguments"
    );
    assert_eq!(
        ArgsError::MissingArg.message(),
        "Missing required command-line argument"
    );
    assert_eq!(
        ArgsError::EmptyArg.message(),
        "Empty command-line argument is not allowed"
    );
}

#[test]
fn argument_rejects_empty_option_value() {
    let err = parse_args(&argv(&["tracey", "-o", ""]), None).expect_err("empty value");
    assert_eq!(err, ArgsError::EmptyArg);
    let err = parse_args(&argv(&["tracey", "-I"]), None).expect_err("missing value");
    assert_eq!(err, ArgsError::MissingArg);
}

#[test]
fn argument_parses_separate_opt_levels() {
    let args = parse_args(&argv(&["tracey", "-O", "3"]), None).expect("parse");
    assert_eq!(args.optimization, OptLevel::Level3);
    let args = parse_args(&argv(&["tracey", "--optimize", "1"]), None).expect("parse");
    assert_eq!(args.optimization, OptLevel::Level1);
    let args = parse_args(&argv(&["tracey", "--optimize=2"]), None).expect("parse");
    assert_eq!(args.optimization, OptLevel::Level2);
    let args = parse_args(&argv(&["tracey", "-O0"]), None).expect("parse");
    assert_eq!(args.optimization, OptLevel::None);
    let err = parse_args(&argv(&["tracey", "-O4"]), None).expect_err("bad level");
    assert_eq!(err, ArgsError::Invalid);
    let err = parse_args(&argv(&["tracey", "-O"]), None).expect_err("missing level");
    assert_eq!(err, ArgsError::MissingArg);
}

#[test]
fn argument_find_define_requires_name_boundary() {
    let args = parse_args(&argv(&["tracey", "-D", "FOO2=x", "-D", "FOO=1"]), None).expect("parse");
    assert_eq!(find_define(&args, "FOO"), Some("FOO=1"));
    assert_eq!(find_define(&args, ""), None);
}

#[test]
fn argument_help_text_is_stable() {
    let config = ArgsConfig {
        program_name: "tracey",
        description: None,
        ..ArgsConfig::default()
    };
    let help = print_help(Some(&config));
    assert!(help.starts_with("Usage: tracey [options] [input_files...]\nOptions:\n"));
    assert!(help.contains("  -h, --help                 Show this help message\n"));
    assert!(help.contains("  -Werror=<flag>             Treat a specific warning as an error\n"));
    assert!(help.contains("  -g                         Generate debug information\n"));
}

#[test]
fn argument_version_text_starts_with_program_and_version() {
    let config = ArgsConfig {
        program_name: "tracey",
        version_string: "1.0.0",
        ..ArgsConfig::default()
    };
    let version = print_version(Some(&config));
    assert!(version.starts_with("tracey version 1.0.0\nTarget: "));
    assert!(version.contains("ABI: 64-bit\n"));
    assert!(version.contains("Modules:\n"));
}

#[test]
fn argument_debug_print_shape() {
    let args = parse_args(&argv(&["tracey", "-O2", "a.trc"]), None).expect("parse");
    let out = print_debug(&args);
    assert!(out.contains("Arguments:\n"));
    assert!(out.contains("  Input files: [a.trc] (count=1)\n"));
    assert!(out.contains("  Optimization level: 2\n"));
}

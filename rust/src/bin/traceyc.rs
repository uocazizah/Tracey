#![forbid(unsafe_code)]

use std::io::{self, IsTerminal, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tracey::argument::{
    Args, ArgsConfig, ArgsError, OptLevel, parse_args, print_debug, print_help, print_version,
};
use tracey::assembler::{assemble_aarch64, write_elf_object};
use tracey::codegen::TargetArch;
use tracey::linker::{is_safe_output_path, link_elf_aarch64};
use tracey::pipeline::{CompileOptions, process_file};
use tracey::source::{Source, read_source};

const DEFAULT_LIBDIR: &str = "/usr/local/lib/tracey";

fn args_config() -> ArgsConfig<'static> {
    ArgsConfig {
        program_name: "traceyc",
        version_string: tracey::VERSION,
        description: Some("Tracey compiler - compile .trc files"),
        max_args: 10000,
        allow_unknown_options: false,
    }
}

fn print_args_error(config: &ArgsConfig<'_>, error: ArgsError) {
    match error {
        ArgsError::NoMem => {
            let _ = writeln!(
                io::stderr(),
                "Error: out of memory while parsing command-line arguments"
            );
            let _ = writeln!(
                io::stderr(),
                "\x1b[1;34mnote:\x1b[0m reduce the number of arguments or free memory"
            );
        }
        ArgsError::TooMany => {
            let _ = writeln!(
                io::stderr(),
                "Error: too many command-line arguments (max {})",
                config.max_args
            );
            let _ = writeln!(
                io::stderr(),
                "\x1b[1;34mnote:\x1b[0m split the invocation or reduce input files"
            );
        }
        ArgsError::MissingArg => {
            let _ = writeln!(
                io::stderr(),
                "Error: missing required command-line argument"
            );
            let _ = writeln!(
                io::stderr(),
                "\x1b[1;34mnote:\x1b[0m provide the missing option value"
            );
        }
        ArgsError::EmptyArg => {
            let _ = writeln!(
                io::stderr(),
                "Error: empty command-line argument is not allowed"
            );
            let _ = writeln!(
                io::stderr(),
                "\x1b[1;34mnote:\x1b[0m provide a non-empty value"
            );
        }
        ArgsError::Ok | ArgsError::Invalid => {
            let _ = writeln!(io::stderr(), "Error: {}", error.message());
            let _ = writeln!(
                io::stderr(),
                "\x1b[1;34mnote:\x1b[0m review the command-line syntax"
            );
            let _ = io::stderr().write_all(print_help(Some(config)).as_bytes());
        }
    }
}

fn load_sources(inputs: &[String]) -> Option<Vec<Source>> {
    let mut sources = Vec::with_capacity(inputs.len());
    for path in inputs {
        match read_source(path) {
            Ok(source) => sources.push(source),
            Err(error) => {
                let _ = writeln!(
                    io::stderr(),
                    "Error: failed to read input file '{}': {}",
                    path,
                    error.message()
                );
                let _ = writeln!(
                    io::stderr(),
                    "\x1b[1;34mnote:\x1b[0m check file existence, permissions, and that it is a regular file"
                );
                return None;
            }
        }
    }
    Some(sources)
}

fn is_directory(path: &str) -> bool {
    std::fs::metadata(path)
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
}

fn collect_include_paths(args: &Args) -> Vec<String> {
    let mut paths = args.include_paths.clone();
    paths.push("lib".to_string());
    paths.push("include".to_string());
    paths.push(DEFAULT_LIBDIR.to_string());

    for var in ["TRACEY_LIB_PATH", "TRACEY_INCLUDE_PATH"] {
        let Some(raw) = std::env::var_os(var) else {
            continue;
        };
        let value = raw.to_string_lossy().into_owned();
        if value.is_empty() {
            continue;
        }
        if !is_directory(&value) {
            let _ = writeln!(
                io::stderr(),
                "Warning: ignoring environment variable {}='{}' because it is not a directory",
                var,
                value
            );
            let _ = writeln!(
                io::stderr(),
                "\x1b[1;34mnote:\x1b[0m set it to an existing directory or unset it"
            );
            continue;
        }
        match std::fs::canonicalize(&value) {
            Ok(canonical) => paths.push(canonical.to_string_lossy().into_owned()),
            Err(error) => {
                let _ = writeln!(
                    io::stderr(),
                    "Warning: ignoring environment variable {}='{}': {}",
                    var,
                    value,
                    error
                );
                let _ = writeln!(
                    io::stderr(),
                    "\x1b[1;34mnote:\x1b[0m check directory permissions and canonical path"
                );
            }
        }
    }
    paths
}

fn compile_inputs(args: &Args, sources: &[Source]) -> (bool, String) {
    let include_paths = collect_include_paths(args);
    let color = if args.color_auto {
        io::stderr().is_terminal()
    } else {
        args.color
    };
    let optimization_level = match args.optimization {
        OptLevel::None => 0,
        OptLevel::Level1 => 1,
        OptLevel::Level2 => 2,
        OptLevel::Level3 => 3,
    };
    let options = CompileOptions {
        arch: TargetArch::AArch64,
        verbose: args.verbose,
        werror: args.werror,
        tips: args.tips,
        color,
        include_paths,
        defines: args.defines.clone(),
        disabled_flags: args.disabled_flags.clone(),
        error_flags: args.error_flags.clone(),
        optimization_level,
    };

    let mut generated = String::new();
    let mut had_error = false;
    let total = sources.len();
    for (index, source) in sources.iter().enumerate() {
        let path = args.inputs.get(index).map(String::as_str).unwrap_or("");
        let emit_runtime = index + 1 == total;
        let result = process_file(&options, source, path, index, emit_runtime);
        if result.had_error {
            had_error = true;
            continue;
        }
        if let Some(assembly) = result.assembly {
            generated.push_str(&assembly);
        }
    }
    (had_error, generated)
}

fn emit_assembly_output(args: &Args, generated: &str) -> i32 {
    if let Some(path) = &args.output {
        let mut file = match std::fs::File::create(path) {
            Ok(file) => file,
            Err(_) => {
                let _ = writeln!(io::stderr(), "Error: cannot write output file");
                let _ = writeln!(
                    io::stderr(),
                    "\x1b[1;34mnote:\x1b[0m check output path and permissions"
                );
                return 1;
            }
        };
        if file
            .write_all(generated.as_bytes())
            .and_then(|()| file.flush())
            .is_err()
        {
            let _ = writeln!(io::stderr(), "Error: cannot finalize output file");
            return 1;
        }
    } else {
        let _ = io::stdout().write_all(generated.as_bytes());
    }
    0
}

fn make_temp_dir() -> Option<String> {
    let base = std::env::var_os("TMPDIR")
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/tmp".to_string());
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    for attempt in 0..100u32 {
        let path = format!("{}/traceyc.{}.{}.{}", base, pid, nanos, attempt);
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        match builder.create(&path) {
            Ok(()) => return Some(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

fn join_path(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        return name.to_string();
    }
    if dir.ends_with('/') {
        format!("{}{}", dir, name)
    } else {
        format!("{}/{}", dir, name)
    }
}

fn build_executable(args: &Args, generated: &str) -> i32 {
    let exe_path = args.output.as_deref().unwrap_or("a.out");
    let tmp_dir = match make_temp_dir() {
        Some(dir) => dir,
        None => {
            let _ = writeln!(io::stderr(), "Error: cannot create temporary directory");
            let _ = writeln!(
                io::stderr(),
                "\x1b[1;34mnote:\x1b[0m set TMPDIR to a writable directory"
            );
            return 1;
        }
    };
    let obj_path = join_path(&tmp_dir, "traceyc.o");
    let mut ok = true;

    if args.verbose {
        let _ = writeln!(io::stderr(), "[assemble] start");
    }
    let start = Instant::now();
    let asm_result = assemble_aarch64(generated);
    if args.verbose {
        let _ = writeln!(
            io::stderr(),
            "[assemble] done ({:.3} ms)",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
    if !asm_result.ok {
        let _ = writeln!(
            io::stderr(),
            "Error: assembler failed: {}",
            asm_result.error
        );
        let _ = writeln!(
            io::stderr(),
            "\x1b[1;34mnote:\x1b[0m inspect generated assembly around the reported instruction"
        );
        ok = false;
    } else if let Err(error) = write_elf_object(&obj_path, &asm_result) {
        let _ = writeln!(io::stderr(), "{}", error);
        let _ = writeln!(io::stderr(), "Error: cannot write object file");
        let _ = writeln!(
            io::stderr(),
            "\x1b[1;34mnote:\x1b[0m check temporary directory permissions"
        );
        ok = false;
    }

    if ok {
        if args.verbose {
            let _ = writeln!(io::stderr(), "[link] start");
        }
        let start = Instant::now();
        let objects = vec![obj_path.clone()];
        if link_elf_aarch64(&objects, exe_path).is_err() {
            let _ = writeln!(io::stderr(), "Error: linking failed");
            let _ = writeln!(
                io::stderr(),
                "\x1b[1;34mnote:\x1b[0m verify object files, entry point, and unresolved symbols"
            );
            ok = false;
        }
        if args.verbose {
            let _ = writeln!(
                io::stderr(),
                "[link] done ({:.3} ms)",
                start.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    if ok {
        if let Ok(metadata) = std::fs::metadata(exe_path) {
            let mode = metadata.permissions().mode() | 0o111;
            let permissions = std::fs::Permissions::from_mode(mode);
            let _ = std::fs::set_permissions(exe_path, permissions);
        }
        let _ = writeln!(io::stdout(), "Output: {}", exe_path);
    }

    let _ = std::fs::remove_file(&obj_path);
    let _ = std::fs::remove_dir(&tmp_dir);
    if ok { 0 } else { 1 }
}

fn run() -> i32 {
    let config = args_config();
    let argv: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let args = match parse_args(&argv, Some(&config)) {
        Ok(args) => args,
        Err(error) => {
            print_args_error(&config, error);
            return 1;
        }
    };

    if args.help {
        let _ = io::stdout().write_all(print_help(Some(&config)).as_bytes());
        return 0;
    }
    if args.version {
        let _ = io::stdout().write_all(print_version(Some(&config)).as_bytes());
        return 0;
    }
    if args.inputs.is_empty() {
        let _ = writeln!(
            io::stderr(),
            "traceyc: \x1b[1;31mfatal error:\x1b[0m no input files provided"
        );
        let _ = writeln!(
            io::stderr(),
            "traceyc: \x1b[1;34mnote:\x1b[0m pass at least one .trc source file"
        );
        return 2;
    }
    if let Some(output) = &args.output
        && !is_safe_output_path(output)
    {
        let _ = writeln!(io::stderr(), "Error: unsafe output path");
        let _ = writeln!(
            io::stderr(),
            "\x1b[1;34mnote:\x1b[0m output path must not be empty or contain '..' components"
        );
        return 1;
    }

    let sources = match load_sources(&args.inputs) {
        Some(sources) => sources,
        None => return 1,
    };

    if args.verbose {
        let _ = io::stderr().write_all(print_debug(&args).as_bytes());
        for (index, source) in sources.iter().enumerate() {
            if index > 0 {
                let _ = writeln!(io::stderr());
            }
            let _ = writeln!(io::stderr(), "Source path: {}", source.path);
            let _ = writeln!(
                io::stderr(),
                "Source size: {} bytes",
                source.content.len()
            );
        }
    }

    let (had_error, generated) = compile_inputs(&args, &sources);
    if had_error {
        return 1;
    }

    if args.assembly {
        emit_assembly_output(&args, &generated)
    } else {
        build_executable(&args, &generated)
    }
}

fn main() {
    std::process::exit(run());
}

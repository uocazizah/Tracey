#![forbid(unsafe_code)]

use std::io::{self, Write};

use tracey::linker::{is_safe_output_path, link_elf_aarch64};

const HELP: &str = "\
Usage: traceyld <out.elf> <obj1.o> [obj2.o...]

Link ELF64 AArch64 relocatable objects into a static executable.

Options:
  -o, --output <file>  Write the executable to <file>
  -h, --help           Show this help message
  -v, --version        Show version information
";

fn usage_error() -> i32 {
    let _ = writeln!(
        io::stderr(),
        "Error: usage: tracey-ld <out.elf> <obj1.o> [obj2.o...]"
    );
    let _ = writeln!(
        io::stderr(),
        "\x1b[1;34mnote:\x1b[0m provide an output executable and at least one object file"
    );
    1
}

fn run() -> i32 {
    let argv: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let mut positionals: Vec<String> = Vec::new();
    let mut output: Option<String> = None;
    let mut index = 0usize;
    while let Some(arg) = argv.get(index) {
        match arg.as_str() {
            "-h" | "--help" => {
                let _ = io::stdout().write_all(HELP.as_bytes());
                return 0;
            }
            "-v" | "--version" => {
                let _ = writeln!(io::stdout(), "traceyld version {}", tracey::VERSION);
                return 0;
            }
            "-o" | "--output" => {
                let Some(value) = argv.get(index + 1) else {
                    return usage_error();
                };
                output = Some(value.clone());
                index += 2;
            }
            _ => {
                positionals.push(arg.clone());
                index += 1;
            }
        }
    }

    let (output_path, objects) = if let Some(out) = output {
        if positionals.is_empty() {
            return usage_error();
        }
        (out, positionals)
    } else {
        let Some((out, rest)) = positionals.split_first() else {
            return usage_error();
        };
        if rest.is_empty() {
            return usage_error();
        }
        (out.clone(), rest.to_vec())
    };

    if !is_safe_output_path(&output_path) {
        let _ = writeln!(io::stderr(), "Error: unsafe output path");
        let _ = writeln!(
            io::stderr(),
            "\x1b[1;34mnote:\x1b[0m output path must not be empty or contain '..' components"
        );
        return 1;
    }

    if link_elf_aarch64(&objects, &output_path).is_err() {
        let _ = writeln!(io::stderr(), "Error: linking failed");
        let _ = writeln!(
            io::stderr(),
            "\x1b[1;34mnote:\x1b[0m verify object files, entry point, and unresolved symbols"
        );
        return 1;
    }
    0
}

fn main() {
    std::process::exit(run());
}

#![forbid(unsafe_code)]

use std::io::{self, Write};

use tracey::assembler::{assemble_aarch64, write_elf_object};
use tracey::linker::is_safe_output_path;

const HELP: &str = "\
Usage: traceyas <input.s> <output.o>

Assemble AArch64 assembly text into an ELF64 object file.

Options:
  -o, --output <file>  Write the object file to <file>
  -h, --help           Show this help message
  -v, --version        Show version information
";

fn usage_error() -> i32 {
    let _ = writeln!(io::stderr(), "Error: usage: tracey-as <input.s> <output.o>");
    let _ = writeln!(
        io::stderr(),
        "\x1b[1;34mnote:\x1b[0m provide an assembly input and output object path"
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
                let _ = writeln!(io::stdout(), "traceyas version {}", tracey::VERSION);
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

    let (input_path, output_path) = if let Some(out) = output {
        let Some(input) = positionals.first() else {
            return usage_error();
        };
        (input.clone(), out)
    } else {
        let (Some(input), Some(out)) = (positionals.first(), positionals.get(1)) else {
            return usage_error();
        };
        (input.clone(), out.clone())
    };

    let source = match std::fs::read(&input_path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let _ = writeln!(
                io::stderr(),
                "Error: cannot read assembly input '{}'",
                input_path
            );
            let _ = writeln!(
                io::stderr(),
                "\x1b[1;34mnote:\x1b[0m check the path and permissions"
            );
            return 1;
        }
    };
    let source_text = String::from_utf8_lossy(&source);
    let result = assemble_aarch64(&source_text);
    if !result.ok {
        let _ = writeln!(
            io::stderr(),
            "Error: assembly failed: {}",
            result.error
        );
        let _ = writeln!(
            io::stderr(),
            "\x1b[1;34mnote:\x1b[0m inspect the reported instruction and operands"
        );
        return 1;
    }

    if !is_safe_output_path(&output_path) {
        let _ = writeln!(io::stderr(), "Error: unsafe output path");
        let _ = writeln!(
            io::stderr(),
            "\x1b[1;34mnote:\x1b[0m output path must not be empty or contain '..' components"
        );
        return 1;
    }

    if let Err(error) = write_elf_object(&output_path, &result) {
        let _ = writeln!(io::stderr(), "{}", error);
        let _ = writeln!(io::stderr(), "Error: failed to write ELF object file");
        let _ = writeln!(
            io::stderr(),
            "\x1b[1;34mnote:\x1b[0m check the output path and permissions"
        );
        return 1;
    }
    0
}

fn main() {
    std::process::exit(run());
}

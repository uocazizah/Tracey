//! Command-line argument parser mirroring `general/argument/`.

/// Optimization levels mirroring `enum tracey_opt_level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptLevel {
    #[default]
    None,
    Level1,
    Level2,
    Level3,
}

/// Parse error codes mirroring `enum tracey_args_error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgsError {
    Ok,
    NoMem,
    Invalid,
    TooMany,
    MissingArg,
    EmptyArg,
}

impl ArgsError {
    /// Human-readable message matching `tracey_args_error_string`.
    pub fn message(self) -> &'static str {
        match self {
            ArgsError::Ok => "No error",
            ArgsError::NoMem => "Out of memory while parsing command-line arguments",
            ArgsError::Invalid => "Invalid command-line argument",
            ArgsError::TooMany => "Too many command-line arguments",
            ArgsError::MissingArg => "Missing required command-line argument",
            ArgsError::EmptyArg => "Empty command-line argument is not allowed",
        }
    }
}

impl std::fmt::Display for ArgsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for ArgsError {}

/// Configuration controlling parsing and help/version output.
#[derive(Debug, Clone)]
pub struct ArgsConfig<'a> {
    pub program_name: &'a str,
    pub version_string: &'a str,
    pub description: Option<&'a str>,
    pub max_args: usize,
    pub allow_unknown_options: bool,
}

impl Default for ArgsConfig<'_> {
    fn default() -> Self {
        ArgsConfig {
            program_name: "tracey",
            version_string: crate::VERSION,
            description: None,
            max_args: 10000,
            allow_unknown_options: false,
        }
    }
}

/// Parsed command-line arguments.
#[derive(Debug, Clone)]
pub struct Args {
    pub inputs: Vec<String>,
    pub include_paths: Vec<String>,
    pub defines: Vec<String>,
    pub output: Option<String>,

    pub program_name: String,
    pub version_string: String,
    pub description: String,

    pub optimization: OptLevel,
    pub help: bool,
    pub version: bool,
    pub verbose: bool,
    pub werror: bool,
    pub tips: bool,
    pub color: bool,
    pub color_auto: bool,
    pub debug_info: bool,
    pub assembly: bool,

    pub disabled_flags: Vec<String>,
    pub error_flags: Vec<String>,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            inputs: Vec::new(),
            include_paths: Vec::new(),
            defines: Vec::new(),
            output: None,
            program_name: String::new(),
            version_string: String::new(),
            description: String::new(),
            optimization: OptLevel::None,
            help: false,
            version: false,
            verbose: false,
            werror: false,
            tips: false,
            color: false,
            color_auto: true,
            debug_info: false,
            assembly: false,
            disabled_flags: Vec::new(),
            error_flags: Vec::new(),
        }
    }
}

fn parse_option_with_arg(argv: &[String], index: &mut usize) -> Result<String, ArgsError> {
    if *index + 1 >= argv.len() {
        return Err(ArgsError::MissingArg);
    }
    *index += 1;
    match argv.get(*index) {
        Some(value) if !value.is_empty() => Ok(value.clone()),
        Some(_) => Err(ArgsError::EmptyArg),
        None => Err(ArgsError::MissingArg),
    }
}

fn parse_opt_level_str(level: &str) -> Result<OptLevel, ArgsError> {
    let bytes = level.as_bytes();
    if bytes.len() != 1 {
        return Err(ArgsError::Invalid);
    }
    match bytes.first() {
        Some(b'0') => Ok(OptLevel::None),
        Some(b'1') => Ok(OptLevel::Level1),
        Some(b'2') => Ok(OptLevel::Level2),
        Some(b'3') => Ok(OptLevel::Level3),
        _ => Err(ArgsError::Invalid),
    }
}

/// Parse command-line arguments (`argv[0]` is the program name).
pub fn parse_args(
    argv: &[String],
    config: Option<&ArgsConfig<'_>>,
) -> Result<Args, ArgsError> {
    let default_config = ArgsConfig::default();
    let cfg = config.unwrap_or(&default_config);

    if argv.len() > cfg.max_args {
        return Err(ArgsError::TooMany);
    }

    let mut out = Args {
        program_name: cfg.program_name.to_string(),
        version_string: cfg.version_string.to_string(),
        description: cfg.description.unwrap_or("").to_string(),
        ..Args::default()
    };

    let mut index = 1usize;
    while index < argv.len() {
        let Some(arg) = argv.get(index) else {
            index += 1;
            continue;
        };
        let arg = arg.as_str();

        if arg == "-h" || arg == "--help" {
            out.help = true;
            return Ok(out);
        }
        if arg == "-v" || arg == "--version" {
            out.version = true;
            return Ok(out);
        }
        if arg == "-V" || arg == "--verbose" {
            out.verbose = true;
        } else if arg == "-Werror" {
            out.werror = true;
        } else if let Some(flag) = arg.strip_prefix("-Werror=") {
            out.error_flags.push(flag.to_string());
        } else if let Some(flag) = arg.strip_prefix("-Wno=") {
            out.disabled_flags.push(flag.to_string());
        } else if arg == "-Wtips" {
            out.tips = true;
        } else if arg == "-Wall" || arg == "-Wextra" || arg == "-Wpedantic" {
            // All current warnings are enabled by default.
        } else if arg == "--color" {
            out.color = true;
            out.color_auto = false;
        } else if let Some(value) = arg.strip_prefix("--color=") {
            match value {
                "always" => out.color = true,
                "never" => out.color = false,
                _ => return Err(ArgsError::Invalid),
            }
            out.color_auto = false;
        } else if arg == "--no-color" {
            out.color = false;
            out.color_auto = false;
        } else if arg == "-g" {
            out.debug_info = true;
        } else if arg == "-S" || arg == "--assembly" {
            out.assembly = true;
        } else if arg == "-o" || arg == "--output" {
            let value = parse_option_with_arg(argv, &mut index)?;
            out.output = Some(value);
        } else if arg == "-I" || arg == "--include" {
            let value = parse_option_with_arg(argv, &mut index)?;
            out.include_paths.push(value);
        } else if arg == "-D" || arg == "--define" {
            let value = parse_option_with_arg(argv, &mut index)?;
            out.defines.push(value);
        } else if let Some(rest) = arg.strip_prefix("-O") {
            if !rest.is_empty() {
                out.optimization = parse_opt_level_str(rest)?;
            } else {
                let value = parse_option_with_arg(argv, &mut index)?;
                out.optimization = parse_opt_level_str(&value)?;
            }
        } else if arg == "--optimize" {
            let value = parse_option_with_arg(argv, &mut index)?;
            out.optimization = parse_opt_level_str(&value)?;
        } else if let Some(rest) = arg.strip_prefix("--optimize=") {
            out.optimization = parse_opt_level_str(rest)?;
        } else if arg.starts_with('-') {
            if !cfg.allow_unknown_options {
                return Err(ArgsError::Invalid);
            }
        } else {
            if arg.is_empty() {
                return Err(ArgsError::EmptyArg);
            }
            out.inputs.push(arg.to_string());
        }

        index += 1;
    }

    Ok(out)
}

/// Find a macro definition by name (`NAME` or `NAME=value`).
pub fn find_define<'a>(args: &'a Args, name: &str) -> Option<&'a str> {
    if name.is_empty() {
        return None;
    }
    for def in &args.defines {
        if def == name || def.strip_prefix(name).is_some_and(|r| r.starts_with('=')) {
            return Some(def.as_str());
        }
    }
    None
}

/// Check whether an include path is present.
pub fn has_include_path(args: &Args, path: &str) -> bool {
    args.include_paths.iter().any(|p| p == path)
}

/// Render the usage text, matching `tracey_args_print_help`.
pub fn print_help(config: Option<&ArgsConfig<'_>>) -> String {
    let prog = config.map_or("tracey", |c| c.program_name);
    let mut out = String::new();
    out.push_str(&format!("Usage: {prog} [options] [input_files...]\n"));
    if let Some(desc) = config.and_then(|c| c.description)
        && !desc.is_empty()
    {
        out.push_str(desc);
        out.push_str("\n\n");
    }
    out.push_str("Options:\n");
    out.push_str("  -h, --help                 Show this help message\n");
    out.push_str("  -V, --verbose              Enable verbose stage logging\n");
    out.push_str("  -v, --version              Show detailed version information\n");
    out.push_str("  -o, --output <file>        Specify output file\n");
    out.push_str("  -I, --include <path>       Add include path (can be repeated)\n");
    out.push_str("  -D, --define <macro>       Define a macro (can be repeated)\n");
    out.push_str("  -O<level>                  Set optimization level (0-3)\n");
    out.push_str("  --optimize <level>         Set optimization level (0-3)\n");
    out.push_str("  -Werror                    Treat warnings as errors\n");
    out.push_str("  -Werror=<flag>             Treat a specific warning as an error\n");
    out.push_str("  -Wno=<flag>                Disable a specific warning\n");
    out.push_str("  -Wall,-Wextra,-Wpedantic   Enable warning groups (default)\n");
    out.push_str("  -Wtips                     Show fix-it tips for diagnostics\n");
    out.push_str("  --color[=always|never]     Control diagnostic color output\n");
    out.push_str("  --no-color                 Disable diagnostic color output\n");
    out.push_str("  -g                         Generate debug information\n");
    out
}

/// Render version information, mirroring `tracey_args_print_version`.
pub fn print_version(config: Option<&ArgsConfig<'_>>) -> String {
    let prog = config.map_or("tracey", |c| c.program_name);
    let ver = config.map_or(crate::VERSION, |c| c.version_string);
    let mut out = String::new();
    out.push_str(&format!("{prog} version {ver}\n"));
    out.push_str("Target: native\n");
    out.push_str("ABI: 64-bit\n");
    out.push_str("Toolchain: rustc (edition 2024)\n");
    out.push_str("Built: unknown\n");
    out.push_str("Build configuration:\n");
    out.push_str("  Debug trace: disabled\n");
    out.push_str("  zlib: disabled\n");
    out.push_str("  threads: enabled\n");
    out.push_str(&format!(
        "  max source size: {}\n",
        crate::source::MAX_SOURCE_SIZE
    ));
    out.push_str("  stack size: 4096\n");
    out.push_str("Modules:\n");
    out.push_str("  parser: enabled\n");
    out.push_str("  semantic: enabled\n");
    out.push_str("  codegen: enabled\n");
    out.push_str("  assembler: enabled\n");
    out.push_str("  linker: enabled\n");
    out
}

/// Render parsed arguments for debugging, matching `tracey_args_print_debug`.
pub fn print_debug(args: &Args) -> String {
    fn list(items: &[String]) -> String {
        let mut s = String::from("[");
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            s.push_str(item);
        }
        s.push(']');
        s
    }

    let mut out = String::new();
    out.push_str("Arguments:\n");
    out.push_str(&format!("  Program: {}\n", args.program_name));
    out.push_str(&format!("  Version: {}\n", args.version_string));
    out.push_str(&format!(
        "  Input files: {} (count={})\n",
        list(&args.inputs),
        args.inputs.len()
    ));
    out.push_str(&format!(
        "  Output file: {}\n",
        args.output.as_deref().unwrap_or("(none)")
    ));
    out.push_str(&format!(
        "  Include paths: {} (count={})\n",
        list(&args.include_paths),
        args.include_paths.len()
    ));
    out.push_str(&format!(
        "  Defines: {} (count={})\n",
        list(&args.defines),
        args.defines.len()
    ));
    let opt = match args.optimization {
        OptLevel::None => 0,
        OptLevel::Level1 => 1,
        OptLevel::Level2 => 2,
        OptLevel::Level3 => 3,
    };
    out.push_str(&format!("  Optimization level: {opt}\n"));
    out.push_str(&format!(
        "  Warnings as errors: {}\n",
        if args.werror { "true" } else { "false" }
    ));
    out.push_str(&format!(
        "  Debug info: {}\n",
        if args.debug_info { "true" } else { "false" }
    ));
    out.push_str(&format!(
        "  Verbose: {}\n",
        if args.verbose { "true" } else { "false" }
    ));
    out.push_str(&format!(
        "  Help: {}\n",
        if args.help { "true" } else { "false" }
    ));
    out.push_str(&format!(
        "  Version: {}\n",
        if args.version { "true" } else { "false" }
    ));
    out
}

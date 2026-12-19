//! Compilation pipeline mirroring `general/pipeline/*`.

use std::io::{self, Write};
use std::time::Instant;

use crate::codegen::{CodegenOptions, TargetArch, generate};
use crate::diagnostics::{DiagnosticEngine, Severity, Span};
use crate::lexer::{Lexer, TokenType, token_error_string, token_is_error};
use crate::parser::parse_program;
use crate::preprocessor::{PreprocessConfig, preprocess};
use crate::semantic::analyze;
use crate::source::Source;

/// Maximum number of lexer errors reported before scanning stops.
pub const MAX_LEXER_ERRORS: usize = 10;

/// Options controlling one compilation pipeline run.
#[derive(Debug, Clone)]
pub struct CompileOptions {
    pub arch: TargetArch,
    pub verbose: bool,
    pub werror: bool,
    pub tips: bool,
    pub color: bool,
    pub include_paths: Vec<String>,
    pub defines: Vec<String>,
    pub disabled_flags: Vec<String>,
    pub error_flags: Vec<String>,
    pub optimization_level: i32,
}

impl Default for CompileOptions {
    fn default() -> Self {
        CompileOptions {
            arch: TargetArch::AArch64,
            verbose: false,
            werror: false,
            tips: false,
            color: false,
            include_paths: Vec::new(),
            defines: Vec::new(),
            disabled_flags: Vec::new(),
            error_flags: Vec::new(),
            optimization_level: 0,
        }
    }
}

/// Result of compiling a single translation unit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileResult {
    pub assembly: Option<String>,
    pub had_error: bool,
}

fn elapsed_ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn dirname_dup(path: &str) -> String {
    match path.rfind('/') {
        None => ".".to_string(),
        Some(0) => "/".to_string(),
        Some(index) => path.get(..index).unwrap_or("/").to_string(),
    }
}

fn verbose_line(message: &str) {
    let _ = writeln!(io::stderr(), "{}", message);
}

fn verbose_done(stage: &str, start: Instant) {
    let _ = writeln!(io::stderr(), "[{}] done ({:.3} ms)", stage, elapsed_ms(start));
}

fn mirrored_diag(options: &CompileOptions) -> DiagnosticEngine {
    let mut diag = DiagnosticEngine::new();
    diag.werror = options.werror;
    diag.tips_enabled = options.tips;
    diag.color = options.color;
    diag
}

/// Run preprocess, lex, parse, semantic analysis and code generation for one
/// already-loaded source file.
pub fn process_file(
    options: &CompileOptions,
    source: &Source,
    path: &str,
    module_id: usize,
    emit_runtime_helpers: bool,
) -> FileResult {
    let display_path = if path.is_empty() { "<input>" } else { path };
    let base_dir = dirname_dup(path);

    /* Preprocess */
    if options.verbose {
        verbose_line(&format!("[preprocess] {}", display_path));
    }
    let start = Instant::now();
    let mut err_writer = io::stderr();
    let pre = preprocess(
        &source.content,
        &PreprocessConfig {
            include_paths: &options.include_paths,
            base_dir: Some(&base_dir),
            defines: &options.defines,
        },
        &mut err_writer,
    );
    if pre.had_error {
        return FileResult {
            assembly: None,
            had_error: true,
        };
    }
    if options.verbose {
        verbose_done("preprocess", start);
    }

    /* Lex: collect lexical errors using a dedicated diagnostic engine. */
    if options.verbose {
        verbose_line(&format!("[lex] {}", display_path));
    }
    let start = Instant::now();
    let mut lexer = Lexer::new(&pre.content);
    let mut lex_diag = mirrored_diag(options);
    let mut lex_errors = 0usize;
    loop {
        let tok = lexer.next_token();
        if token_is_error(&tok) {
            lex_diag.emit(
                Severity::Error,
                None,
                Span::point(tok.line, tok.column),
                token_error_string(tok.error),
            );
            lex_errors += 1;
            if lex_errors >= MAX_LEXER_ERRORS {
                lex_diag.emit(
                    Severity::Error,
                    None,
                    Span::point(1, 1),
                    "too many lexer errors, stopping",
                );
                break;
            }
            continue;
        }
        if tok.kind == TokenType::Eof {
            break;
        }
    }
    {
        let mut err_writer = io::stderr();
        let _ = lex_diag.print_all(display_path, Some(&pre.content), &mut err_writer);
    }
    if lex_errors > 0 {
        if options.verbose {
            verbose_done("lex", start);
        }
        return FileResult {
            assembly: None,
            had_error: true,
        };
    }
    if options.verbose {
        verbose_done("lex", start);
    }

    /* Parse */
    if options.verbose {
        verbose_line(&format!("[parse] {}", display_path));
    }
    let start = Instant::now();
    let mut parse_lexer = Lexer::new(&pre.content);
    let mut parse_diag = mirrored_diag(options);
    let mut program = parse_program(&mut parse_lexer, &mut parse_diag);
    if parse_diag.had_error() {
        let mut err_writer = io::stderr();
        let _ = parse_diag.print_all(display_path, Some(&pre.content), &mut err_writer);
        if options.verbose {
            let _ = writeln!(
                io::stderr(),
                "[parse] failed ({:.3} ms)",
                elapsed_ms(start)
            );
        }
        return FileResult {
            assembly: None,
            had_error: true,
        };
    }
    if options.verbose {
        verbose_done("parse", start);
    }

    /* Semantic analysis */
    if options.verbose {
        verbose_line(&format!("[semantic] {}", display_path));
    }
    let start = Instant::now();
    let mut sem_diag = mirrored_diag(options);
    for flag in &options.disabled_flags {
        sem_diag.flag_disable(flag);
    }
    for flag in &options.error_flags {
        sem_diag.flag_error(flag);
    }
    let ok = analyze(&mut program, &mut sem_diag);
    if !ok {
        let mut err_writer = io::stderr();
        let _ = sem_diag.print_all(display_path, Some(&source.content), &mut err_writer);
        if options.verbose {
            let _ = writeln!(
                io::stderr(),
                "[semantic] failed ({:.3} ms)",
                elapsed_ms(start)
            );
        }
        return FileResult {
            assembly: None,
            had_error: true,
        };
    }
    if sem_diag.had_warning() && options.werror {
        let mut err_writer = io::stderr();
        let _ = sem_diag.print_all(display_path, Some(&source.content), &mut err_writer);
        return FileResult {
            assembly: None,
            had_error: true,
        };
    }
    if sem_diag.had_warning() {
        let mut err_writer = io::stderr();
        let _ = sem_diag.print_all(display_path, Some(&source.content), &mut err_writer);
    }
    if options.verbose {
        verbose_done("semantic", start);
    }

    /* Code generation */
    if options.verbose {
        verbose_line(&format!("[codegen] {}", display_path));
    }
    let start = Instant::now();
    let codegen_options = CodegenOptions {
        source_name: display_path,
        module_id: module_id as i32,
        emit_runtime_helpers,
        optimization_level: options.optimization_level,
    };
    match generate(&program, options.arch, &codegen_options) {
        Ok(asm) => {
            if options.verbose {
                verbose_done("codegen", start);
            }
            FileResult {
                assembly: Some(asm),
                had_error: false,
            }
        }
        Err(error) => {
            let _ = writeln!(io::stderr(), "Error: {}", error);
            FileResult {
                assembly: None,
                had_error: true,
            }
        }
    }
}

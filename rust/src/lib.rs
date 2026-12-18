#![forbid(unsafe_code)]

//! Tracey compiler library.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod source;
pub mod diagnostics;
pub mod argument;
pub mod preprocessor;
pub mod lexer;
pub mod ast;
pub mod parser;
pub mod semantic;
pub mod codegen;
pub mod elf;
pub mod assembler;
pub mod linker;
pub mod runtime;
pub mod pipeline;

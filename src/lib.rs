#![forbid(unsafe_code)]

//! Tracey compiler library.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod argument;
pub mod assembler;
pub mod ast;
pub mod codegen;
pub mod diagnostics;
pub mod elf;
pub mod lexer;
pub mod linker;
pub mod parser;
pub mod pipeline;
pub mod preprocessor;
pub mod runtime;
pub mod semantic;
pub mod source;

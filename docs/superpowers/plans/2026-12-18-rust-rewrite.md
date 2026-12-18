# Tracey Compiler: C17 → Rust 2024 Rewrite — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rewrite the complete Tracey compiler (preprocessor, lexer, parser, semantic, codegen, assembler, linker, drivers) from C17 to Rust edition 2024 with zero `unsafe`, in a new Cargo package under `rust/`, and remove the C tree once the Rust binaries pass the frozen end-to-end suite.

**Architecture:** Single cargo package `tracey` (one library + three binaries `traceyc`, `traceyas`, `traceyld`) under `rust/`. Modules mirror the C stages (`source`, `diagnostics`, `argument`, `preprocessor`, `lexer`, `ast`, `parser`, `semantic`, `codegen`, `elf`, `assembler`, `linker`, `runtime`, `pipeline`). The C sources in `general/` and `tools/` remain the behavioral specification until the final cleanup task; `tests/run.sh` + `tests/case_*.trc` are the frozen acceptance contract.

**Tech Stack:** Rust edition 2024 (works on installed rustc 1.102; requires ≥ 1.85), std only, no third-party crates. Cargo for build/test.

**Spec:** `docs/superpowers/specs/2026-12-18-rust-rewrite-design.md`

## Global Constraints

- Rust edition 2024; `#![forbid(unsafe_code)]` at the top of `rust/src/lib.rs` and each `rust/src/bin/*.rs`.
- Zero external dependencies (no crates beyond std; no build scripts).
- Cargo manifest: `[lints.clippy] unwrap_used = "deny"`, `expect_used = "deny"`, `indexing_slicing = "deny"`; tests may locally `#![allow(...)]` the indexing lint where ported assertions index fixed arrays.
- Package name `tracey`, version synced with `etc/version` (read the value before writing `Cargo.toml`).
- No `rust-toolchain.toml` (host has only nightly 1.102 installed; edition 2024 needs no nightly features, so do not pin a channel that would trigger a download).
- The C tree (`general/`, `tools/`, `test/`, `mk/`, `Kconfig`, `scripts/`, `Makefile`, `include/`, `config.h.in`) is NOT modified until Task 16; `make` and `make test` keep passing.
- `tests/run.sh` and `tests/case_*.trc` are not modified until Task 16 (cleanup); during migration run `bash tests/run.sh rust/target/debug/traceyc`.
- Behavior parity with C: same CLI flags/exit codes, same diagnostic text (byte-identical rendering), same emitted assembly text (golden diff `-S`), semantic equivalence of ELF binaries (byte-identity NOT required).
- Input is untrusted: parser/lexer/preprocessor/source paths must return errors, never panic (no `unwrap`/`expect`/out-of-bounds on input-derived data).
- Commit style: Conventional Commits, English, one logical change per commit. Run `cargo test` (and `make && make test` while the C tree exists) before each commit.
- Every task leaves `cargo build` and `cargo test` green.

## Review Focus

- **Malformed or hostile source input** (unterminated strings/comments, invalid bytes/NULs, deeply nested expressions/statements, gigantic integer literals): the lexer/parser/preprocessor must record diagnostics and terminate, never panic or hang. Pinned in Tasks 5, 6, 8 tests.
- **Unsafe path/output handling** (`-o` empty or containing `..`, reading a directory, missing file, unwritable output): must yield a clean error and never write outside the intended location. Pinned in Tasks 2, 12, 14 tests.
- **Numeric and size limits** (struct array member counts, cumulative struct layout overflow, oversized literal suffixes, file size bounds): must reject exactly as the C code does. Pinned in Tasks 6, 8 tests.
- **Diagnostic rendering edge cases** (EOF spans, notes/tips, `-Werror`, disabled flags, color on/off, missing source): rendering must match C byte-for-byte. Pinned in Task 3 tests and Task 14 golden diff.
- **CLI edge cases** (`--help`/`--version` text, missing/empty option value, unknown option, `max_args` limit, color flags): output and exit codes must match C. Pinned in Tasks 4, 14, 15 tests.

---

## Phase 1: Scaffold

### Task 1: Cargo package scaffold

**Files:**
- Create: `rust/Cargo.toml`, `rust/src/lib.rs`, `rust/tests/smoke.rs`
- Create stubs: `rust/src/{source,diagnostics,argument,preprocessor,lexer,ast,parser,semantic,codegen,elf,assembler,linker,runtime,pipeline}/mod.rs`, `rust/src/bin/{traceyc,traceyas,traceyld}.rs`

**Interfaces:**
- Produces: package `tracey`; `src/lib.rs` declares `pub mod source; ... pub mod pipeline;` in dependency order; three bin targets that compile as empty `main`.

- [ ] **Step 1: Write failing smoke test** `rust/tests/smoke.rs`: assert `tracey::VERSION` is non-empty and equals the value in `etc/version`.
- [ ] **Step 2: Run `cargo test --test smoke` in `rust/`** — expected FAIL (package does not exist).
- [ ] **Step 3: Create manifest and stubs** — `Cargo.toml` with edition 2024, no dependencies, clippy lints above; `lib.rs` with `#![forbid(unsafe_code)]`, `pub const VERSION: &str = env!("CARGO_PKG_VERSION");` and module declarations; each module stub is empty/doc-comment only; each bin has `#![forbid(unsafe_code)] fn main() {}`.
- [ ] **Step 4: Run `cargo build && cargo test`** in `rust/` — expected PASS; also `cargo clippy --all-targets` reports no errors.
- [ ] **Step 5: Commit** — `feat: scaffold Rust workspace for compiler rewrite` (add `rust/` only).

---

## Phase 2: Foundations

### Task 2: `source` module

**Files:**
- Create: `rust/src/source/mod.rs`
- Test: `rust/tests/source.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `pub struct Source { pub path: String, pub content: Vec<u8> }`
  - `pub enum SourceError { ... }` mirroring `enum tracey_source_error` in `include/tracey/source.h` (all variants, same order)
  - `pub fn read_source(path: &str) -> Result<Source, SourceError>`
  - `impl SourceError { pub fn message(self) -> &'static str }` matching `tracey_source_error_string` byte-for-byte.

- [ ] **Step 1: Port `test/test_source.c`** to `rust/tests/source.rs` with the same case names and assertions: `source_stub`, `source_reads_regular_file`, `source_reads_empty_file`, `source_free_resets_snapshot`, `source_missing_file_reports_open_failure`, `source_rejects_invalid_paths`, `source_rejects_directory`, `source_error_strings_are_stable`. Use `tempfile`-free std (`std::env::temp_dir()` + unique name, remove after test); include a NUL-free path safety case and a path containing `..` if the C code rejects it (read `general/source/source_read.c` for the exact rules).
- [ ] **Step 2: Run `cargo test --test source`** — expected FAIL (module missing).
- [ ] **Step 3: Implement `source`** from `general/source/source.c` and `source_read.c`: open/fstat/read regular files, reject directories/invalid paths exactly like C (including any size cap); content is raw bytes (no UTF-8 conversion).
- [ ] **Step 4: Run `cargo test --test source`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port source module to Rust`.

### Task 3: `diagnostics` module

**Files:**
- Create: `rust/src/diagnostics/mod.rs`
- Test: `rust/tests/diagnostics.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `pub enum Severity { Error, Warning, Note, Tip }`
  - `pub struct Span { pub line: usize, pub column: usize, pub end_line: usize, pub end_column: usize }` (1-based)
  - `pub struct Note { pub message: String, pub line: usize, pub column: usize }`
  - `pub struct Diagnostic { pub severity: Severity, pub message: String, pub file: String, pub span: Span, pub flag: Option<String>, pub notes: Vec<Note>, pub tip: Option<String> }`
  - `pub struct DiagConfig { pub color: bool, pub tips: bool, pub werror: bool, pub enabled_flags: Vec<String>, pub disabled_flags: Vec<String>, pub error_flags: Vec<String> }`
  - `pub struct DiagnosticEngine { ... }` with `new(config) -> Self`, `emit(&mut self, diag: Diagnostic)`, `error_count(&self) -> usize`, `warning_count(&self) -> usize`, `has_errors(&self) -> bool`, `render(&self, diag: &Diagnostic) -> String` (or writes to a `impl std::io::Write` — pick one and document it).
- [ ] **Step 1: Port `test/test_diagnostics.c`** to `rust/tests/diagnostics.rs`, keeping all case names (`diag_emits_error_header_and_caret`, `diag_warning_carries_flag`, `diag_werror_promotes_warning`, `diag_flag_error_only_affects_matching_flag`, `diag_disabled_flag_is_suppressed`, `diag_tip_requires_tips_enabled`, `diag_note_renders_context`, `diag_color_disabled_has_no_escapes`, `diag_color_enabled_has_escapes`, `diag_flag_queries`, `diag_without_source_omits_snippet`). Assert exact rendered strings copied from the C output.
- [ ] **Step 2: Run `cargo test --test diagnostics`** — expected FAIL.
- [ ] **Step 3: Implement from `general/diagnostics/diagnostics.c`**: exact header/caret/`^^^^` range format, ANSI colors (`\x1b[1;31m` etc.), flag matching, `-Werror` promotion, tips gating, note lines, source snippet lookup (source text supplied per emit or via engine).
- [ ] **Step 4: Run `cargo test --test diagnostics`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port diagnostics engine to Rust`.

### Task 4: `argument` module

**Files:**
- Create: `rust/src/argument/mod.rs`
- Test: `rust/tests/argument.rs`

**Interfaces:**
- Consumes: nothing.
- Produces: `ArgsConfig` (program_name, version_string, description, allow_unknown_options, max_args), `Args` (input_files, output path, include paths, defines, warning/color/verbose/assembly/optimization flags), `ArgsError` (same variants as `enum tracey_args_error`), `parse_args(args: &[String], config: &ArgsConfig) -> Result<Args, ArgsError>`, `ArgsError::message(&self) -> &'static str`, `print_help(&ArgsConfig) -> String`, `print_version(&ArgsConfig) -> String`.

- [ ] **Step 1: Port `test/test_argument.c`** to `rust/tests/argument.rs` (same 14 case names), including help/version output checks, `-D` value parsing, warning-control flags, color modes, max-args enforcement.
- [ ] **Step 2: Run `cargo test --test argument`** — expected FAIL.
- [ ] **Step 3: Implement from `general/argument/{argument,argument_parse,argument_help,argument_debug}.c`.** Hand-written parser; help/version text byte-identical to C.
- [ ] **Step 4: Run `cargo test --test argument`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port argument parser to Rust`.

---

## Phase 3: Front end

### Task 5: `preprocessor` module

**Files:**
- Create: `rust/src/preprocessor/mod.rs`
- Test: `rust/tests/preprocessor.rs`

**Interfaces:**
- Consumes: `DiagnosticEngine` (Task 3), `Source`/path (Task 2) for `#include` resolution.
- Produces: `pub struct PreprocessResult { pub source: String, pub had_error: bool }`; `pub fn preprocess(source: &str, path: &str, include_paths: &[String], defines: &[String], diag: &mut DiagnosticEngine) -> PreprocessResult` (mirror `tracey_preprocess`, check the exact C signature in `include/tracey/preprocessor.h` and match its semantics).

- [ ] **Step 1: Port `test/test_preprocessor.c`** (12 case names, all `preprocessor_*`) to `rust/tests/preprocessor.rs`.
- [ ] **Step 2: Run `cargo test --test preprocessor`** — expected FAIL.
- [ ] **Step 3: Implement from `general/preprocessor/*`**: `#include`, `#define` (object-like/function-like, `last wins`, source overrides CLI), `#undef`, conditionals (`#ifdef/#ifndef/#if/#elif/#else/#endif`), `#error`, `#warning`, `#defined`, include search order, line bookkeeping for diagnostics. Malformed directives are skipped with diagnostics, not panics.
- [ ] **Step 4: Run `cargo test --test preprocessor`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port preprocessor to Rust`.

### Task 6: `lexer` module

**Files:**
- Create: `rust/src/lexer/mod.rs`
- Test: `rust/tests/lexer.rs`

**Interfaces:**
- Consumes: `DiagnosticEngine` (Task 3).
- Produces: `pub enum TokenType { ... }` (all variants from `include/tracey/lexer.h`, same names/semantics), `pub struct Token { pub kind: TokenType, pub lexeme: String, pub line: usize, pub column: usize }`, `pub struct Lexer<'a>` with `new(source: &'a [u8])`, `next_token(&mut self) -> Token`, `peek_token(&mut self) -> &Token`, `had_error(&self) -> bool`, and validity helpers (`is_keyword`, `is_type_start` etc. as used by parser/lexer tests).

- [ ] **Step 1: Port `test/test_lexer.c`** (all 27 case names) to `rust/tests/lexer.rs`: token shapes, line/column/tab tracking, keywords, integers + suffixes + hex, delimiters/operators (including lone `|`, `&`), comments (line/block/unterminated), strings/escapes (invalid escape, unterminated), recovery after errors, `peek_does_not_consume`, and `fuzz_lite_arbitrary_bytes_never_crash_or_escape_source` (fixed seed; must keep the same seed). Add a case for an oversized integer literal and NUL bytes in source: no panic, error diagnostic.
- [ ] **Step 2: Run `cargo test --test lexer`** — expected FAIL.
- [ ] **Step 3: Implement from `general/lexer/{lexer,lexer_scan,lexer_token}.c`**: byte-oriented scanning with bounds checks, exact token positions (1-based, tabs = 1 column), same error messages/spans.
- [ ] **Step 4: Run `cargo test --test lexer`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port lexer to Rust`.

### Task 7: `ast` module

**Files:**
- Create: `rust/src/ast/mod.rs`
- Test: `rust/tests/ast.rs`

**Interfaces:**
- Consumes: `Span` (Task 3).
- Produces: `Program`, `FunctionDecl`, `FuncSig`, `StructDef`, `StructMember`, `Stmt` (enum), `Expr` (enum), `TypeSpec`, declarations for globals/typedefs; struct helpers (`Program::find_struct`, `Program::find_struct_id`, `StructDef::add_member`, layout/size helpers matching C `ast` API).

- [ ] **Step 1: Write tests**: construct/query a program (add struct, add members, find by name/id, function decl creation), plus a test that a struct layout matches the C unit-test expectations from `test/test_parser.c` (`parser_struct_array_member_layout`: read the expected offsets/sizes there).
- [ ] **Step 2: Run `cargo test --test ast`** — expected FAIL.
- [ ] **Step 3: Implement from `include/tracey/ast.h` and `general/ast/ast.c`** using ownership (`Box` children, `Vec` lists) — no destroy pass needed.
- [ ] **Step 4: Run `cargo test --test ast`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port AST types to Rust`.

### Task 8: `parser` module

**Files:**
- Create: `rust/src/parser/mod.rs`, optionally split `types.rs`/`expr.rs`/`stmt.rs`/`decl.rs` like C
- Test: `rust/tests/parser.rs`

**Interfaces:**
- Consumes: `Lexer` (Task 6), `ast` (Task 7), `DiagnosticEngine` (Task 3).
- Produces: `pub fn parse_program(lexer: &mut Lexer, diag: &mut DiagnosticEngine) -> Program` (mirror `tracey_parser_parse` return/error semantics).

- [ ] **Step 1: Port `test/test_parser.c`** (all 33 case names, `parser_*`) to `rust/tests/parser.rs`, including all struct array member rejection cases and error-bounded/termination cases. Add a nesting-depth test (e.g. thousands of nested `(` or `{` must produce an error and return without stack overflow or panic; check `general/parser` for any C depth limit and replicate).
- [ ] **Step 2: Run `cargo test --test parser`** — expected FAIL.
- [ ] **Step 3: Implement from `general/parser/*`**: recursive descent, exact error messages/spans/recovery (`parser_recovers_at_statement_start`), struct member layout validation limits (oversized counts, cumulative overflow, rejected element kinds).
- [ ] **Step 4: Run `cargo test --test parser`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port parser to Rust`.

---

## Phase 4: Analysis and code generation

### Task 9: `semantic` module

**Files:**
- Create: `rust/src/semantic/mod.rs`
- Test: `rust/tests/semantic.rs`

**Interfaces:**
- Consumes: `ast` (Task 7), `DiagnosticEngine` (Task 3).
- Produces: `pub fn analyze(program: &mut Program, diag: &mut DiagnosticEngine) -> bool` (mirror `tracey_semantic_analyze`; symbol table/type annotations written back into AST as the C code does — check `include/tracey/semantic.h` and how codegen consumes annotations).

- [ ] **Step 1: Port `test/test_semantic.c`** (all 30 case names) to `rust/tests/semantic.rs`.
- [ ] **Step 2: Run `cargo test --test semantic`** — expected FAIL.
- [ ] **Step 3: Implement from `general/semantic/*`**: scopes, type checking, arity checks, struct member resolution/compound assign, `input_int`/`input_str` handling, loop/switch body analysis.
- [ ] **Step 4: Run `cargo test --test semantic`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port semantic analyzer to Rust`.

### Task 10: `codegen` module + golden-diff harness

**Files:**
- Create: `rust/src/codegen/mod.rs` (optionally split like C), `rust/scripts/golden_diff.sh`
- Test: `rust/tests/codegen.rs`

**Interfaces:**
- Consumes: `Program` (Task 7/9), `runtime::emit_runtime_helpers` (Task 13 — call site signature: `emit_runtime_helpers(out: &mut String, arch: TargetArch)`), `Source`/path for `#line`/file names.
- Produces: `pub enum TargetArch { AArch64 }` (unsupported architectures rejected before codegen, matching `tracey_codegen_generate`), `pub struct CodegenOptions` (optimization_level, module_id, emit_runtime_helpers, ...), `pub fn generate(program: &Program, arch: TargetArch, opts: &CodegenOptions) -> Result<String, CodegenError>` — reject any non-AArch64 arch with an error.

- [ ] **Step 1: Write failing tests** in `rust/tests/codegen.rs`: generate for a minimal program and assert it contains the expected prologue/labels (take expectations from C `-S` output); assert non-AArch64 arch returns an error. Add `rust/scripts/golden_diff.sh`: for each `tests/case_*.trc`, run `build/traceyc <flags> -S <case>` and `rust/target/debug/traceyc <flags> -S <case>` into temp files and `diff -u`, also diff stderr; exits nonzero on any difference. The script must be able to run with C compiler missing (skips with message).
- [ ] **Step 2: Run `cargo test --test codegen` and `bash rust/scripts/golden_diff.sh`** (after pipeline exists the script is meaningful; at this task run it only once Task 14 is done — keep the script committed now) — expected FAIL for the unit tests.
- [ ] **Step 3: Implement from `general/codegen/*`**: identical assembly text for every construct, including `-O0..-O3` constant folding/dead-if elimination differences, struct-return hidden `x8`, switch fall-through, function pointers, AArch64 ABI.
- [ ] **Step 4: Run `cargo test --test codegen`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port AArch64 code generator to Rust`.

---

## Phase 5: Back end

### Task 11: `elf` + `assembler` modules

**Files:**
- Create: `rust/src/elf/mod.rs`, `rust/src/assembler/mod.rs`
- Test: `rust/tests/assembler.rs`

**Interfaces:**
- Consumes: `Source`/path helpers.
- Produces: `elf` byte writers (`write_u16/u32/u64/i64` into `Vec<u8>`, structs `Ehdr/Shdr/Phdr/Sym/Rela`) mirroring `include/tracey/elf.h`; `assembler`: `pub struct AsmResult { ... }` (text, relocations, symbols as in `include/tracey/assembler.h`), `pub fn assemble_aarch64(source: &str) -> AsmResult`, `pub fn write_elf_object(path: &str, result: &AsmResult) -> Result<(), AssemblerError>`.

- [ ] **Step 1: Write failing tests** in `rust/tests/assembler.rs`: assemble a small knapsack of instructions/directives (taken from C `-S` output of a test case), assert emitted section bytes/lengths and relocation entries; verify ELF object header fields (`e_machine == 183` AARCH64, magic, class/data) by parsing the written temp file; assert empty/invalid instructions produce an error rather than a panic.
- [ ] **Step 2: Run `cargo test --test assembler`** — expected FAIL.
- [ ] **Step 3: Implement from `general/elf/elf.c` and `general/assembler/*`**: parse the emitted assembly text (labels, directives `.text/.data/.globl/.quad/...`, instruction encodings), produce relocatable ELF64 little-endian object; use `to_le_bytes` and checked arithmetic.
- [ ] **Step 4: Run `cargo test --test assembler`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port ELF helpers and AArch64 assembler to Rust`.

### Task 12: `linker` module

**Files:**
- Create: `rust/src/linker/mod.rs`
- Test: `rust/tests/linker.rs`

**Interfaces:**
- Consumes: `elf` (Task 11).
- Produces: `pub fn link_elf_aarch64(objects: &[String], output: &str) -> Result<(), LinkerError>` mirroring `tracey_link_elf_aarch64`; `pub fn is_safe_output_path(path: &str) -> bool` matching `tools/tracey-ld.c` (reject empty, reject `..` components).

- [ ] **Step 1: Write failing tests** in `rust/tests/linker.rs`: `is_safe_output_path` rejects `""`, `"a/../b"`, `".."`; accepts `"out"`, `"dir/out"`. Link two tiny hand-built objects (or objects written with Task 11 helpers) and assert the output ELF header (ET_EXEC, AARCH64) and symbol resolution; missing input file produces error, not panic.
- [ ] **Step 2: Run `cargo test --test linker`** — expected FAIL.
- [ ] **Step 3: Implement from `general/linker/*`**: ELF64 relocatable object reading, symbol/section merging, relocation application, program headers and segment layout, executable file writing; preserve C's relocation error reporting.
- [ ] **Step 4: Run `cargo test --test linker`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port ELF linker to Rust`.

---

## Phase 6: Driver

### Task 13: `runtime` module

**Files:**
- Create: `rust/src/runtime/mod.rs`
- Test: `rust/tests/runtime.rs`

**Interfaces:**
- Produces: `pub fn emit_runtime_helpers(out: &mut String, arch: TargetArch)` — emits the same AArch64 helper routines as `general/runtime/*` (print, input, char, line, scanf, read) in the same order; non-AArch64 emits nothing.

- [ ] **Step 1: Write failing test**: `emit_runtime_helpers` appended to an empty string produces non-empty text containing the expected helper labels from the C output (e.g. labels found in `general/runtime/runtime_print.c`); non-AArch64 arch yields empty output.
- [ ] **Step 2: Run `cargo test --test runtime`** — expected FAIL.
- [ ] **Step 3: Implement from `general/runtime/*`** by emitting the exact helper assembly strings.
- [ ] **Step 4: Run `cargo test --test runtime`** — expected PASS.
- [ ] **Step 5: Commit** — `feat: port runtime helper emission to Rust`.

### Task 14: `pipeline` + `traceyc` binary → e2e green

**Files:**
- Create: `rust/src/pipeline/mod.rs`, `rust/src/bin/traceyc.rs`, `rust/src/util.rs` (or `rust/src/bin/util/*` if shared with other bins — match `tools/traceyc/*.c` responsibilities: compile, output, sources, build, include)
- Test: `rust/tests/cli.rs`

**Interfaces:**
- Consumes: all prior modules.
- Produces: `CompileOptions`, `FileResult { assembly: Option<String>, had_error: bool }`, `process_file(...)`, and the `traceyc` binary: same option handling, file extension/model, `-o` output, `-S` assembly output, link via internal assembler/linker, verbose messages, exit codes as `tools/traceyc/*.c`.

- [ ] **Step 1: Add failing CLI tests** in `rust/tests/cli.rs`: run the built `traceyc` binary (`env!("CARGO_BIN_EXE_traceyc")`) on `tests/case_01.trc`-style temp source with `-S` and assert exit code 0 + assembly on stdout/file; assert `--help`/`--version` exit 0; assert missing input returns nonzero with error text; assert `-o` to a path with `..` is rejected.
- [ ] **Step 2: Run `cargo test --test cli`** — expected FAIL.
- [ ] **Step 3: Implement pipeline and `traceyc`** mirroring `general/pipeline/*` and `tools/traceyc/*` (argument parsing, include scanning, output/link steps, verbose/debug output).
- [ ] **Step 4: Verify e2e green:** build release or debug binary then run `bash tests/run.sh rust/target/debug/traceyc` from repo root — expected `89/89` pass (no FAIL lines); run `bash rust/scripts/golden_diff.sh` — expected zero diffs against `build/traceyc` on all cases; run `cargo test` — PASS.
- [ ] **Step 5: Commit** — `feat: port compile pipeline and traceyc driver to Rust`.

### Task 15: `traceyas` + `traceyld` binaries + characterization tests

**Files:**
- Create: `rust/src/bin/traceyas.rs`, `rust/src/bin/traceyld.rs`
- Test: `rust/tests/tools_cli.rs`, snapshots in `rust/tests/snapshots/{traceyc,traceyas,traceyld}_{help,version}.txt`

**Interfaces:**
- Consumes: `assembler`, `linker`, `argument` modules.
- Produces: binaries with the CLI surface of `tools/tracey-as.c` and `tools/tracey-ld.c` (usage text, `--help`, `--version`, flags, error messages, exit codes).

- [ ] **Step 1: Capture C snapshots before any deletion:** run `./build/traceyc --help`, `--version`, and same for `build/traceyas`/`build/traceyld`, saving verbatim to `rust/tests/snapshots/` (create the C binaries with `make` first if absent).
- [ ] **Step 2: Write failing tests** in `rust/tests/tools_cli.rs`: for each binary assert `--help`/`--version` stdout equals its snapshot and exit 0. Add a round-trip test: compile a representative `.trc` case with `traceyc -S -o tmp.s` and via full `traceyc -o full.bin`; then run `traceyas tmp.s -o tmp.o` and `traceyld tmp.o -o rt.bin`; assert both binaries exist and have identical behavior (run them if host is aarch64, else assert exit/bytes presence); assert `traceyld` rejects an output path containing `..` and missing objects with nonzero exit.
- [ ] **Step 3: Run `cargo test --test tools_cli`** — expected FAIL.
- [ ] **Step 4: Implement both binaries** from `tools/tracey-as.c` (read file, assemble, write object, error messages) and `tools/tracey-ld.c` (safe output path check, link objects).
- [ ] **Step 5: Run `cargo test` and `bash tests/run.sh rust/target/debug/traceyc`** — expected all PASS/89 of 89.
- [ ] **Step 6: Commit** — `feat: port traceyas and traceyld drivers to Rust`.

---

## Phase 7: Cleanup

### Task 16: Remove the C tree and update docs

**Files:**
- Delete: `general/`, `include/`, `tools/`, `test/`, `mk/`, `Kconfig`, `scripts/`, `config.h.in`, `Makefile`, `etc/*.config`, `etc/version`, `dependencies/` config remnants (keep READMEs if still meaningful), `.clang-format`, `.clang-tidy`, `compile_commands.json` if present
- Modify: `AGENTS.md`, `README`, `docs/*` (build/test instructions and layout claims), `ChangeLog`, `rust/Cargo.toml` (version now authoritative), `tests/run.sh` (update default `TRACYC` path to `./rust/target/release/traceyc`; the optional argument contract stays)
- Keep: `lib/`, `tests/`, `index.trc`, `docs/` content (fix stale references to C modules)

- [ ] **Step 1: Update docs** — rewrite AGENTS.md sections (build is `cargo build`/`cargo test` in `rust/`; module map = `rust/src/*`; style/lint rules = clippy lints + forbid unsafe; keep language/known-limits sections, only replace C-specific paths), README build section, docs references to C files, ChangeLog entry describing the Rust rewrite; update `tests/run.sh` default traceyc path.
- [ ] **Step 2: Delete the C tree** as listed above; ensure no build files/generated artifacts remain (`build/`, `.config`).
- [ ] **Step 3: Verify** — `cargo test` in `rust/` PASS; `bash tests/run.sh` (no arg) runs 89/89 PASS using release binary built with `cargo build --release` in `rust/`; `rg` for `general/|\.c\b|make` in AGENTS.md/README/docs only finds intentional mentions (e.g. history).
- [ ] **Step 4: Commit** — `chore: remove C17 tree after Rust rewrite` (single cleanup commit, message may note doc updates).

### Task 17: Rewrite CI workflows for Rust

**Files:**
- Modify/Delete: `.github/workflows/aarch64-linux-gnu-gcc.yml`, `aarch64-linux-gnu-clang.yml`, `codeql.yml`, `flawfinder.yml` (and any other workflow referencing `make`/C)
- Create: `.github/workflows/rust.yml` (or repurpose the existing names)

- [ ] **Step 1: Inspect** existing workflows and their triggers/permissions; note which checks are required (build gcc/clang → in Rust one job with `cargo build --all-targets`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; cache cargo; install stable toolchain ≥1.85).
- [ ] **Step 2: Rewrite** the build workflows to use the Rust toolchain/commands above; remove C-only security scanners (flawfinder; CodeQL's C/C++ setup replaced by nothing or CodeQL if a maintained Rust analyzer is available — if not, delete the C-specific workflow) — ensure no workflow calls `make`, `python scripts/kconfig_tool.py`, or scans deleted C paths.
- [ ] **Step 3: Verify** YAML syntax (e.g. `python3 -c "import yaml"` if available or `ruby -ryaml` / careful review), and simulate the job locally: `cargo fmt --check`, `cargo clippy --all-targets`, `cargo build --all-targets`, `cargo test` in `rust/` all pass. `rg "make|kconfig|\.c\b" .github/` finds no stale references except comments.
- [ ] **Step 4: Commit** — `chore: update CI workflows for Rust build and tests`.

---

## Self-review notes

- Spec coverage: every phase of the spec maps to tasks (scaffold→1; common/source/diag/argument→2–4; preprocessor→5; lexer→6; ast+parser→7–8; semantic→9; codegen+golden→10; elf+assembler→11; linker→12; runtime→13; pipeline+traceyc+e2e→14; traceyas/traceyld→15; removal/docs→16; CI→17). The `common` module's C helpers (`common_string`/`common_buf`/`common_alloc`) are replaced by std types (`String`/`Vec`), no separate task.
- Type consistency: cross-task interfaces named once above (`Span`, `Diagnostic`, `DiagnosticEngine`, `Args`, `PreprocessResult`, `Token`/`Lexer`, `Program`, `parse_program`, `analyze`, `TargetArch`, `generate`, `emit_runtime_helpers`, `assemble_aarch64`, `link_elf_aarch64`, `process_file`).
- Review Focus lines each have a pinning test in their owning task's steps.

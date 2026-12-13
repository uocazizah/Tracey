# Design: Parser Robustness and Data-Feature Roadmap

Date: 2026-12-12
Status: approved 2026-12-12
Implementation plan (Phase 0):
`docs/superpowers/plans/2026-12-12-parser-robustness.md`
Implementation plan (Phase 1):
`docs/superpowers/plans/2026-12-12-command-line-defines.md`

## Intent and why

Tracey currently hangs forever on some malformed programs. The immediate
goal is to make the parser fail safely: every parse loop must make progress,
report a bounded number of diagnostics, and exit. On top of that foundation,
the compiler should grow the data features real programs need:

1. `-D` macro definitions from the command line.
2. Struct members that are arrays or pointers.
3. File-scope global variables with zero and constant initializers.

The order is deliberate: robustness first, then the cheapest missing
feature, then the self-contained one, and the linker-heavy work last.

## Goals

- No parser input can cause an infinite loop. A malformed file always
  terminates with diagnostics.
- The number of parse errors per file is bounded.
- `-D NAME` and `-D NAME=value` seed the preprocessor without shifting
  diagnostic line numbers.
- A struct member may be a fixed-size array or a pointer, and may be read,
  written, and indexed.
- File-scope globals may be scalar, pointer, or fixed-size array; they may
  be zero-initialized or initialized with a constant expression.
- Every phase keeps `make` and `make test` green and adds regression tests.

## Non-goals

- `enum`, `union`, `const`, `static`, `extern`, function-local `static`.
- Multiple globals per declarator (`int a, b;`) in the first iteration.
- Global struct-typed variables or global function-pointer tables.
- Natural-width storage for scalar arrays and globals; the bootstrap
  keeps 8-byte slots. Migrating to typed loads/stores is a separate
  project.
- Initializers with arbitrary runtime expressions, function calls, or
  address arithmetic beyond a symbol address plus a constant offset.
- A jump table for `switch`.
- Position-independent executables.
- Changing the target away from AArch64 Linux.

## Anti-goals

- A fix that suppresses the hang by silently skipping to EOF and dropping
  the remaining program without diagnostics.
- Marking the whole executable `W+X` as a shortcut for writable data.
- Prepending synthetic `#define` lines to user source, which would move
  every diagnostic by one or more lines.
- Weakening or deleting an existing test to make a phase pass.

## Constraints

- ISO C17, AArch64 Linux only, strict existing warning set.
- Follow `AGENTS.md`: Allman braces, 4 spaces, `p_` pointer prefix,
  one logical change per commit, run `make` and `make test`.
- Public behavior changes require the matching `docs/` update in the same
  change.
- The internal assembler and linker are the only toolchain. No shelling
  out to GNU `as` or `ld`.

## Approaches considered

### Parser robustness

- **Targeted guards per loop.** Patch the four known loops. Smallest
  change, but the same class of bug returns with the next loop.
- **Central progress invariant (chosen).** Give the parser a monotonic
  token counter and a recovery helper that guarantees consumption. Align
  the synchronization set with statement starts. Add an error cap.
- **Full panic-mode parser refactor.** Per-context synchronization sets
  and rollback. Correct but far larger than the current bootstrap needs.

### Writable global data

- **A. Real sections (chosen).** Assembler tracks `.text`, `.data`, and
  `.bss`; linker emits an RX and an RW `PT_LOAD`; data relocations are
  added for pointer initializers.
- **B. Single RWX segment.** Cheap, but every string literal becomes
  writable. Rejected as a foundation.
- **C. `.bss` plus a runtime initializer.** Avoids data relocations, but
  still needs a writable segment and changes initialization semantics.

Option A is staged so that each commit is reviewable:

- A1: zero-initialized scalar/array globals in `.bss`, RW segment.
- A2: constant scalar initializers in `.data`.
- A3: pointer/string initializers with data relocations.

### `-D` plumbing

- Prepending `#define` text shifts diagnostics. Rejected.
- **Seeding the macro table through the preprocessor config (chosen).**
  Diagnostics keep their original lines.

### Struct member arrays and pointers

- **Extending member metadata (chosen).** Add an element count to
  `tracey_struct_member`, parse the `[N]` suffix, and compute layout.
- Lowering array members to separate pointer fields. Rejected: it would
  change the struct layout and does not match the local-array model.

## Phase 0: parser robustness

### Problem

`tracey_parse_type_full()` consumes nothing when the current token is not a
type. `tracey_parse_function()` then reports "Expected function name" and
returns without consuming. `tracey_parser_synchronize()` returns without
consuming for `return`, `if`, `while`, and several type keywords. The
top-level loop in `parser_decl.c` and the struct-member loop in
`parser_types.c` therefore repeat with the same token forever.

Reproduced inputs: file-scope `return 0;`, `if (x) {}`, `while (1) {}`,
and `struct S { return; };`.

### Design

1. Add a monotonic `size_t token_index` to `struct tracey_parser`,
   incremented by `tracey_parser_advance()`.
2. Add `tracey_parser_recover(struct tracey_parser *p_parser)` which:
   - calls `tracey_parser_synchronize()`;
   - if `token_index` did not change and the current token is not EOF,
     advances once.
3. Use `recover()` only where the next iteration may consume nothing:
   - top level: `parser_decl.c` (`tracey_parser_parse`);
   - struct members: `parser_types.c` (`tracey_parse_struct_definition`).
   Block and switch loops keep `synchronize()` because the following
   `tracey_parse_statement()` consumes its first token; forcing an advance
   there would skip a valid statement. Initializer loops return NULL and
   let their caller recover.
4. Align `tracey_parser_synchronize()`'s resume set with the statement
   starts that `tracey_parse_statement()` actually consumes: add `{`,
   `do`, `switch`, `for`, `break`, `continue`, `goto`, `struct`, `size_t`,
   `signed`, `unsigned`, `short`, and `long`. Do not add `typedef`,
   `else`, `case`, or `default`: `tracey_parse_statement()` does not
   consume them as statement starts, so stopping there would let a block
   loop spin.
5. Bound diagnostics: add `TRACEY_MAX_PARSE_ERRORS` (default 100) to the
   parser. Once reached, report a final "too many errors" diagnostic and
   drain to EOF without further reports.

### Tests

- Unit tests in `test/test_parser.c` for each reproduced input: the parse
  must return false and report a diagnostic.
- End-to-end regression cases that compile invalid input and expect a
  diagnostic (for example "Expected function name").
- Add a `timeout` guard around each `tracey` invocation in `tests/run.sh`
  so a future hang fails instead of blocking CI.

## Phase 1: `-D` from the command line

### Design

1. Extend `struct tracey_preprocessor_config` with
   `const char *const *defines; size_t define_count;`.
2. Add `tracey_apply_command_line_defines(table, defines, count)`:
   - `NAME` defines `NAME` as `1`, matching GCC;
   - `NAME=value` defines `NAME` as `value` verbatim;
   - a malformed definition emits a warning and is skipped.
   Call it after `tracey_macro_table_init()` and before processing source.
3. Add `defines` and `define_count` to `struct tracey_compile_options`,
   populate them from `args->defines` in `tools/traceyc/compile.c`, and
   copy them into `ctx->pre_config` in `pipeline_preprocess.c`.
4. Update `docs/usage.md`: `-D` is now applied.

### Tests

- An end-to-end case whose behavior changes under `-DNAME=value`.
- An `#ifdef NAME` case that is active only with `-D NAME`.
- A unit test for `NAME` with no value defaulting to `1`.

## Phase 2: struct member arrays and pointers

### Design

1. Extend `struct tracey_struct_member` with
   `size_t element_count;` (1 for a scalar, N for an array).
2. Parser (`tracey_parse_struct_definition`):
   - accept a leading `*`, already handled by `tracey_parse_type_full`;
   - after the member name, accept `[N]` using the same integer-literal
     parser as local arrays;
   - pass the computed total size and element alignment to
     `tracey_struct_add_member`, then record `element_count`.
3. Layout: scalar and pointer members keep their current sizes. A scalar
   array member uses the compiler's existing **8-byte element-slot
   model**: size = 8 times count, alignment 8. This matches local arrays
   (`cg_collect_vars_stmt` reserves `array_size * 8`, `sizeof(int[3])` is
   24, and `TRACEY_EXPR_INDEX` uses stride 8 for non-char, non-struct
   bases). It also keeps `s.arr[i]` on the existing index path without a
   new typed-index rule. Natural-width array storage is explicitly
   deferred; see non-goals.
4. Semantic: a member lookup returns the element type plus count. An array
   member used as a value decays to its address, matching local arrays.
   Indexing `s.arr[i]` resolves through the existing array/pointer rules.
5. Codegen: `cg_member()` already returns offset; member address generation
   uses `offset`; indexing uses the element size from the member metadata.
6. Update comments in `include/tracey/ast.h` and `parser_types.c`, plus
   `docs/usage.md` and `docs/semantic.md`.

Deferred: brace initialization of array members inside struct literals.
The first iteration supports assignment and indexing only.

### Tests

- Struct with `int vals[3]`, write and read each element.
- Struct with `char name[8]`, copy a literal byte by byte.
- Struct with a pointer member assigned from a local address.
- Nested struct containing an array member.

## Phase 3: global variables

### Phase 3a/A1: zero-initialized globals

1. AST: add `struct tracey_global_decl` (name, type, struct id, function
   signature, array size, initializer) and a growable list on
   `struct tracey_program`.
2. Parser: at file scope, after parsing a type and a name, inspect the next
   token. `(` means a function; `=`, `[`, or `;` means a global. Store the
   declaration in the program.
3. Semantic: declare each global in the global scope before checking
   functions. Reject duplicate names and non-constant initializers.
4. Codegen: emit an empty `.bss` section with labels and `.zero` sizes.
   Scalar globals also use the existing 8-byte slot model, so the generic
   `ldr x0` / `str x0` access path stays valid; typed natural-width
   loads/stores are deferred. An `int counter;` therefore reserves eight
   bytes even though `sizeof(int)` is four, exactly as a local does today.
5. Assembler: track a current section; emit `.bss` as `SHT_NOBITS`; record
   each symbol's section. Add `.zero` and `.space`.
6. Linker: parse object `.bss`, allocate it in the RW segment, and resolve
   symbols using the section base.

### Phase 3b/A2: constant scalar initializers

- Extract the constant evaluator from codegen into a shared helper used
  by both semantic analysis and codegen. It must run at `-O0`; global
  initializers are language semantics, not an optimization.
- A2 covers integer and char constant expressions only. Floating-point
  global initializers are deferred to a later extension.
- Emit `.quad` for 8-byte-slot scalars and `.zero` for zero-initialized
  slots; use `.asciz` only for strings in `.rodata`.
- Linker places `.data` independently, page-aligned, in the RW segment.

### String literals: read-only data

`cg_emit_string_table()` currently emits literals under `.data`. Once
`.data` becomes writable, that would silently make string literals
writable, which is the behavior the RWX option was rejected for. Add a
`.rodata` section: assembler records it as `SHT_PROGBITS` with alloc-only
flags, and the linker maps it read-only inside the RX segment (or a
dedicated R segment). String labels and `R_AARCH64_ABS64` initializers
reference the `.rodata` address.

### Phase 3c/A3: pointer and string initializers

- Codegen emits labels for string literals and `.quad label` for pointer
  globals.
- Assembler emits `.rela.data` entries with `R_AARCH64_ABS64`.
- Linker applies `R_AARCH64_ABS64` against symbol values.
- Codegen loads a global address using `adrp`/`add` with
  `R_AARCH64_ADR_PREL_PG_HI21` and `R_AARCH64_ADD_ABS_LO12_NC`. The
  assembler encodes both and the linker applies them. The current linker
  supports only branch relocations, so these three relocation types are new
  work in both tools.

### Execution model

- `.data` initializers live in the file image; the kernel maps them.
- `.bss` is zero-filled by the kernel.
- No constructor runs before `main`.
- Executable remains non-PIE at the fixed link base.

### Cross-file linkage

Globals are **module-private** (decided 2026-12-12). Each input file is a
separate module with its own global namespace:

- the same name in two different files denotes two distinct objects and is
  not a collision;
- a duplicate name within one file is a semantic error;
- functions cannot reference a global defined in another input file;
- emitted labels are module-prefixed so concatenated assembly does not
  collide.

Cross-file access would require an `extern` declaration and is a non-goal
for this roadmap.

### Tests

- `int counter;` at file scope, incremented inside a function.
- `int limit = 42;`, read and written.
- `char greeting[] = "hi";` or `char *p = "hi";` (A3).
- `int table[4] = {1, 2, 3, 4};` (A2).
- A global shared by two functions in one file.
- Multiple input files: each contributes its own module-private globals;
  the same name in two files is allowed and does not collide.

## Testing and verification

Each phase must run:

```bash
make
make test
```

Phase 0 additionally runs the four hang inputs under `timeout`. Phase 3
uses the internal toolchain (`traceyc` with no `-S`) so assembler and
linker changes are exercised, not bypassed. If the host cannot execute
AArch64, the runner skip is documented; it is not treated as a pass.

## Risks and mitigations

- **Assembler/linker growth (Phase 3).** The highest-risk area. Mitigate by
  keeping A1/A2/A3 as separate commits and by adding object-level checks
  before linker changes.
- **Section bookkeeping regressions.** Add tests that inspect the produced
  ELF (section headers and segment permissions) rather than only exit
  codes.
- **Recovery loops that hide errors.** The error cap and the progress
  counter must both stay; one without the other can spin or go silent.
- **Diagnostic line shifts.** Never inject source text for `-D`; seed the
  macro table directly.
- **Array member representation.** Follow the existing local-array decay
  rules so semantic and codegen agree; do not invent a second array model.

## File touch map

- Phase 0: `include/tracey/parser.h`, `general/parser/parser.c`,
  `parser_decl.c`, `parser_stmt.c`, `parser_types.c`,
  `test/test_parser.c`, `tests/run.sh`, `tests/case_*.trc`,
  `docs/parser.md`.
- Phase 1: `include/tracey/preprocessor.h`, `include/tracey/pipeline.h`,
  `general/preprocessor/preprocessor.c`, `general/preprocessor/preprocessor_util.c`,
  `general/pipeline/pipeline_preprocess.c`, `tools/traceyc/compile.c`,
  `docs/usage.md`, tests.
- Phase 2: `include/tracey/ast.h`, `general/ast/ast_program.c`,
  `general/parser/parser_types.c`, `general/semantic/semantic_expr.c`,
  `general/codegen/codegen_expr.c`, docs, tests.
- Phase 3: `include/tracey/ast.h`, `general/ast/*`, `general/parser/parser_decl.c`,
  `general/semantic/*`, `general/codegen/*`, `general/assembler/*`,
  `general/linker/*`, `include/tracey/elf.h`, docs, tests.

## Left to the builder

- Exact internal struct names and allocation helpers for globals.
- Whether global symbol naming uses the source name directly or a
  module-prefixed internal label.
- Exact order of fields in the new object sections and the precise
  alignment constants; follow existing ELF helpers.
- How to represent an array member's element type in the semantic symbol
  table, provided it matches the local-array decay rule.
- Error message wording, as long as it goes through the diagnostic engine.

## Decisions already made

- Approach A (real sections) for writable data, staged A1/A2/A3.
- Phase order: robustness, `-D`, member arrays/pointers, globals.
- Phase 0 (parser robustness) is delivered first; Phases 1-3 follow after
  Phase 0 is merged and verified. This was confirmed on 2026-12-12.
- Central progress invariant plus error cap for parser recovery.
- Scalar arrays and scalar globals use the existing 8-byte element/slot
  model; natural-width typed storage is deferred.
- String literals move to read-only `.rodata`, not writable `.data`.
- Constant initializers are evaluated by a shared helper at every
  optimization level; float global initializers are deferred.
- Globals are module-private per input file; cross-file access is a
  non-goal. This was confirmed on 2026-12-12.
- No RWX shortcut.

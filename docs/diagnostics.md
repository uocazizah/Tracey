# Diagnostics

Lexer, parser, and semantic stages share one diagnostic engine in `src/diagnostics/mod.rs`.

## Severities

| Severity | Meaning | Changes exit status |
|----------|---------|---------------------|
| `error` | Compilation failed; no output is written | Yes |
| `warning` | Problem that may still compile | No, unless promoted |
| `note` | Extra context attached to a diagnostic | No |
| `tip` | Fix-it suggestion shown with `-Wtips` | No |

## Output format

A diagnostic prints a header, a source line with a caret range, any notes, an optional tip, and an optional fix line:

```text
input.trc:5:5: error Narrowing conversion requires an explicit cast
        int x = 1.5;
                ^^^
    tip: insert an explicit cast such as (int)value
    help: replace `1.5` with `(int)1.5`
```

The header is `path:line:col: severity message [-Wflag]`. The `[-Wflag]` suffix appears only for warnings controlled by a named flag. Spans are 1-based and include end positions so multi-column ranges render with `^^^`. If source text is unavailable, the snippet and caret are omitted. The `help:` line appears only when a fix template is attached and source text is available.

## Warning flags

| Flag | Effect |
|------|--------|
| `-Wno=<flag>` | Suppress diagnostics with that flag |
| `-Werror` | Promote every warning to an error |
| `-Werror=<flag>` | Promote warnings with that flag |
| `-Wtips` | Emit `tip` diagnostics |
| `-Wall`, `-Wextra`, `-Wpedantic` | Accepted; current warnings are on by default |

A disable overrides an enable. Tips are dropped at emit time unless `tips_enabled` is true, so they never appear without `-Wtips`.

## Color

ANSI color applies to severity labels and carets. Color is enabled automatically when stderr is a terminal. Use `--color=always` or `--color=never` (`--no-color`) to override it. `--color=always|never` sets an explicit mode; `--color` enables color without auto-detection.

## API overview

- `DiagnosticEngine::new()` creates an empty engine. Color is enabled by default; drivers set it from CLI options and terminal detection.
- `emit(severity, flag, span, message)` records a diagnostic at a 1-based `Span`.
- `note`, `tip`, and `fix` attach context to the most recent diagnostic.
- `flag_enable`, `flag_disable`, and `flag_error` configure warning flags.
- `render_all` and `print_all` render collected diagnostics to a buffer or writer.
- `had_error`, `had_warning`, `had_tip`, `error_count`, `warning_count`, and `diagnostics()` expose collected state.
- `flag_is_enabled` and `flag_is_error` report flag configuration.

## Tests

`tests/diagnostics.rs` covers rendering, severity promotion, flag filtering, notes, tips, and color. End-to-end cases `tests/case_62.trc` through `tests/case_66.trc` exercise `-Wno=`, `-Werror`, `-Werror=<flag>`, `-Wtips`, and `--color` through `traceyc` and the `// compile_flags:` headers in `tests/run.sh`. Those cases use narrowing conversions, which are errors rather than flag-controlled warnings, so they check that the error stays visible and that `-Wtips` attaches the fix-it tip.

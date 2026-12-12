# Diagnostics

The compiler uses one diagnostic engine shared by the lexer (tokenizer), parser, and semantic stages. It is declared in `include/tracey/diagnostics.h` and implemented in `general/diagnostics/diagnostics.c`.

## Severities

| Severity | Meaning | Affects exit status |
|----------|---------|---------------------|
| `error` | compilation failed; no output produced | yes |
| `warning` | possible problem; controllable with `-W` flags | no (unless promoted) |
| `note` | extra context attached to an error or warning | no |
| `tip` | fix-it suggestion; only shown with `-Wtips` | no |

## Output format

Each diagnostic prints a header, then a source snippet, a caret (`^`) under the offending columns, any attached notes, an optional tip, and an optional fix-it replacement:

```
input.trc:5:5: warning Narrowing conversion in initializer [-Wnarrowing]
        int x = 1.5;
                ^^^
    tip: use an explicit cast to silence this warning
    help: replace `1.5` with `(int)1.5`
```

The header is `path:line:col: severity message [-Wflag]`. The `-Wflag` suffix appears only when the diagnostic is controlled by a warning flag. When source text is unavailable (for example, diagnostics emitted before the source is loaded), the snippet and caret are omitted. The `help:` line is printed only when a fix template was attached and source text is available.

## Flag-based control

Warnings may carry a controlling flag name such as `narrowing`. The command line maps to the context as follows:

| Flag | Effect |
|------|--------|
| `-Wno=<flag>` | suppress diagnostics with that flag |
| `-Werror` | promote every warning to an error |
| `-Werror=<flag>` | promote only diagnostics with that flag |
| `-Wtips` | emit `tip` diagnostics |
| `-Wall`, `-Wextra`, `-Wpedantic` | accepted; current warnings are on by default |

An explicit disable wins over an enable. Tips are dropped at emit time when `tips_enabled` is false, so they never appear without `-Wtips`.

## Color

ANSI color is applied to the severity label and the carets. Color is enabled automatically when stderr is a TTY (a terminal) and can be forced with `--color=always` or disabled with `--color=never` (`--no-color` is a synonym).

## API overview

- `tracey_diag_init` / `tracey_diag_free` manage the context lifetime.
- `tracey_diag_emit` records a diagnostic at a source location.
- `tracey_diag_note` and `tracey_diag_tip` attach context to the most recent diagnostic.
- `tracey_diag_fix` attaches a replacement template (one `%s` for the original text) to the most recent diagnostic.
- `tracey_diag_flag_enable` / `_disable` / `_error` configure warning flags.
- `tracey_diag_print_all` renders every diagnostic to a stream.
- `tracey_diag_had_error` / `tracey_diag_had_warning` report whether any diagnostic of that severity was recorded.

## Tests

`test/test_diagnostics.c` covers the formatter, severity promotion, flag filtering, note/tip rendering, and color behavior. End-to-end cases `tests/case_62.trc` through `case_66.trc` exercise `-Wno=`, `-Werror`, `-Werror=<flag>`, `-Wtips`, and `--color` through the real driver using the `// compile_flags:` and `// expect_stderr:` directives in `tests/run.sh`.
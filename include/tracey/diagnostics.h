#ifndef TRACEY_DIAGNOSTICS_H
#define TRACEY_DIAGNOSTICS_H

#include <stdbool.h>
#include <stddef.h>
#include <stdio.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /*
     * Diagnostic severity levels, modeled after GCC/Clang.
     *
     *   TRACEY_DIAG_ERROR   - compilation failure; program will not produce output
     *   TRACEY_DIAG_WARNING - potential problem; controllable via -W flags
     *   TRACEY_DIAG_NOTE    - supplementary context attached to an error/warning
     *   TRACEY_DIAG_TIP     - suggestion/hint; off by default, enabled with -Wtips
     */
    enum tracey_diag_severity
    {
        TRACEY_DIAG_ERROR = 0,
        TRACEY_DIAG_WARNING,
        TRACEY_DIAG_NOTE,
        TRACEY_DIAG_TIP,
    };

    /*
     * A single note attached to a diagnostic. Notes carry their own source
     * location so they can render a caret at a different spot than the parent.
     */
    struct tracey_diag_note
    {
        char *message;
        size_t line;
        size_t column;
    };

    /*
     * A single diagnostic entry.
     *
     * start location (line/column) points at the primary offending token.
     * end location (end_line/end_column) optionally spans a multi-character
     * construct; when equal to start the caret is a single '^'.
     * flag is the controlling -W flag name (e.g. "narrowing") or NULL.
     * notes are additional context lines. tip is an optional fix-it suggestion.
     */
    struct tracey_diagnostic
    {
        enum tracey_diag_severity severity;
        char *message;
        const char *flag;
        size_t line;
        size_t column;
        size_t end_line;
        size_t end_column;
        struct tracey_diag_note *notes;
        size_t note_count;
        size_t note_cap;
        char *tip;
        char *fix;
    };

    /*
     * Diagnostic context: holds all emitted diagnostics plus configuration
     * that controls how they are filtered and displayed.
     */
    struct tracey_diag_ctx
    {
        bool had_error;
        bool had_warning;
        bool had_tip;

        bool werror;       /* treat all warnings as errors */
        bool tips_enabled; /* emit TRACEY_DIAG_TIP diagnostics */
        bool color;        /* emit ANSI color escapes */

        /* Flag-based warning control. */
        char **enabled_flags; /* explicitly enabled -W flags */
        size_t enabled_flag_count;
        size_t enabled_flag_cap;
        char **disabled_flags; /* explicitly disabled -Wno flags */
        size_t disabled_flag_count;
        size_t disabled_flag_cap;
        char **error_flags; /* warnings promoted to errors via -Werror= */
        size_t error_flag_count;
        size_t error_flag_cap;

        struct tracey_diagnostic *diagnostics;
        size_t diagnostic_count;
        size_t diagnostic_cap;
    };

    /*
     * tracey_diag_init - initialize a diagnostic context to empty defaults.
     */
    void tracey_diag_init(struct tracey_diag_ctx *ctx);

    /*
     * tracey_diag_free - release all memory owned by a diagnostic context.
     */
    void tracey_diag_free(struct tracey_diag_ctx *ctx);

    /*
     * tracey_diag_emit - emit a diagnostic at a source location.
     *
     * line/column is the start position. end_line/end_column may equal the
     * start position for a single-point diagnostic. message is copied.
     * flag is the controlling -W flag name (e.g. "narrowing") or NULL.
     */
    void tracey_diag_emit(struct tracey_diag_ctx *ctx, enum tracey_diag_severity severity,
                          const char *flag, size_t line, size_t column, size_t end_line,
                          size_t end_column, const char *message);

    /*
     * tracey_diag_flag_enable - explicitly enable a warning flag.
     */
    void tracey_diag_flag_enable(struct tracey_diag_ctx *ctx, const char *flag);

    /*
     * tracey_diag_flag_disable - explicitly disable a warning flag.
     */
    void tracey_diag_flag_disable(struct tracey_diag_ctx *ctx, const char *flag);

    /*
     * tracey_diag_flag_error - promote a warning flag to error.
     */
    void tracey_diag_flag_error(struct tracey_diag_ctx *ctx, const char *flag);

    /*
     * tracey_diag_flag_is_enabled - true when a warning flag is active.
     *
     * A flag is active when it has been explicitly enabled and is not also
     * explicitly disabled; an explicit disable wins over an enable.
     */
    bool tracey_diag_flag_is_enabled(struct tracey_diag_ctx *ctx, const char *flag);

    /*
     * tracey_diag_flag_is_error - true when a warning flag is promoted to error.
     */
    bool tracey_diag_flag_is_error(struct tracey_diag_ctx *ctx, const char *flag);

    /*
     * tracey_diag_note - attach a note to the most recently emitted diagnostic.
     *
     * The note's source location may differ from the parent diagnostic.
     */
    void tracey_diag_note(struct tracey_diag_ctx *ctx, size_t line, size_t column,
                          const char *message);

    /*
     * tracey_diag_tip - attach a fix-it hint to the most recently emitted
     * diagnostic. Only recorded when tips_enabled is true.
     */
    void tracey_diag_tip(struct tracey_diag_ctx *ctx, const char *message);

    /*
     * tracey_diag_fix - attach a replacement template to the most recently
     * emitted diagnostic. The template may contain one %s, which is replaced
     * with the original source text covered by the diagnostic range. Only
     * recorded when tips_enabled is true.
     */
    void tracey_diag_fix(struct tracey_diag_ctx *ctx, const char *template);

    /*
     * tracey_diag_print_all - print every diagnostic to out in GCC-style format.
     *
     * path is the source file name shown in the header. source_content points
     * to the full source text (may be NULL, in which case source snippets are
     * omitted). The output includes the source line, a caret under the offending
     * columns, and any notes/tips attached to each diagnostic.
     */
    void tracey_diag_print_all(struct tracey_diag_ctx *ctx, const char *path,
                               const char *source_content, size_t source_content_len, FILE *out);

    /*
     * tracey_diag_had_error - true if any error-level diagnostic was emitted.
     */
    bool tracey_diag_had_error(const struct tracey_diag_ctx *ctx);

    /*
     * tracey_diag_had_warning - true if any warning-level diagnostic was emitted.
     */
    bool tracey_diag_had_warning(const struct tracey_diag_ctx *ctx);

#ifdef __cplusplus
}
#endif

#endif /* TRACEY_DIAGNOSTICS_H */

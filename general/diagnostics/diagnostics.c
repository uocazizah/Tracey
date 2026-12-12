#include "tracey/diagnostics.h"

#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/*
 * Helper: append a formatted string to a growable buffer.
 */
static void diag_buf_append(char **buf, size_t *len, size_t *cap, const char *s)
{
    size_t slen = strlen(s);
    if (*len + slen + 1 > *cap)
    {
        size_t new_cap = *cap ? *cap * 2 : 256;
        char *tmp;
        while (*len + slen + 1 > new_cap)
            new_cap *= 2;
        tmp = (char *)realloc(*buf, new_cap);
        if (tmp == NULL)
            return;
        *buf = tmp;
        *cap = new_cap;
    }
    memcpy(*buf + *len, s, slen);
    *len += slen;
    (*buf)[*len] = '\0';
}

/*
 * Return true if the string array contains the given string.
 */
static bool diag_str_array_contains(char **items, size_t count, const char *s)
{
    size_t i;
    for (i = 0; i < count; i++)
    {
        if (strcmp(items[i], s) == 0)
            return true;
    }
    return false;
}

/*
 * Push a string onto a growable string array. Returns false on allocation
 * failure. The string is duplicated.
 */
static bool diag_str_array_push(char ***items, size_t *count, size_t *cap, const char *s)
{
    char **new_items;
    char *copy;

    copy = strdup(s);
    if (copy == NULL)
        return false;

    if (*count == *cap)
    {
        size_t new_cap = *cap ? *cap * 2 : 8;
        new_items = (char **)realloc(*items, new_cap * sizeof(char *));
        if (new_items == NULL)
        {
            free(copy);
            return false;
        }
        *items = new_items;
        *cap = new_cap;
    }

    (*items)[*count] = copy;
    (*count)++;
    return true;
}
static void diag_buf_putc(char **buf, size_t *len, size_t *cap, char c)
{
    char s[2] = {c, '\0'};
    diag_buf_append(buf, len, cap, s);
}

/*
 * Return the number of display columns a byte occupies when printed.
 * Non-printable bytes render as a single escape placeholder.
 */
static size_t diag_display_width(const char *s, size_t len)
{
    (void)s;
    /* Every byte occupies at least one display column. */
    return len;
}

/*
 * Copy a source line (up to but not including the newline) into a
 * NUL-terminated buffer. Returns the length of the line excluding the
 * newline.
 */
static size_t diag_extract_line(const char *content, size_t content_len, size_t line_no, char *out,
                                size_t out_cap)
{
    size_t pos = 0;
    size_t cur_line = 1;
    size_t line_start = 0;
    size_t i;

    if (content_len == 0 || out_cap == 0)
        return 0;

    /* Walk to the start of the requested line. */
    i = 0;
    while (i < content_len && cur_line < line_no)
    {
        if (content[i] == '\n')
        {
            cur_line++;
            line_start = i + 1;
        }
        i++;
    }
    pos = line_start;

    /* Copy characters up to newline or end of content. */
    i = 0;
    while (pos < content_len && content[pos] != '\n' && i + 1 < out_cap)
    {
        out[i++] = content[pos++];
    }
    out[i] = '\0';
    return i;
}

/*
 * Count display columns from the start of a line up to a given 1-based
 * column position. Tabs advance to the next multiple of 8.
 */
static size_t diag_column_width(const char *line, size_t target_col)
{
    size_t col = 1;
    size_t i = 0;
    while (line[i] != '\0' && col < target_col)
    {
        if (line[i] == '\t')
            col = ((col + 7) / 8) * 8 + 1;
        else
            col++;
        i++;
    }
    return col;
}

/*
 * ANSI color codes.
 */
#define DIAG_COLOR_RESET "\033[0m"
#define DIAG_COLOR_ERROR "\033[1;31m"   /* bold red */
#define DIAG_COLOR_WARNING "\033[1;33m" /* bold yellow */
#define DIAG_COLOR_NOTE "\033[1;34m"    /* bold blue */
#define DIAG_COLOR_TIP "\033[1;36m"     /* bold cyan */
#define DIAG_COLOR_CARET "\033[1;32m"   /* bold green */

static const char *diag_severity_color(struct tracey_diag_ctx *ctx, enum tracey_diag_severity sev)
{
    if (!ctx->color)
        return "";
    switch (sev)
    {
        case TRACEY_DIAG_ERROR:
            return DIAG_COLOR_ERROR;
        case TRACEY_DIAG_WARNING:
            return DIAG_COLOR_WARNING;
        case TRACEY_DIAG_NOTE:
            return DIAG_COLOR_NOTE;
        case TRACEY_DIAG_TIP:
            return DIAG_COLOR_TIP;
        default:
            return "";
    }
}

static const char *diag_severity_label(enum tracey_diag_severity sev)
{
    switch (sev)
    {
        case TRACEY_DIAG_ERROR:
            return "error";
        case TRACEY_DIAG_WARNING:
            return "warning";
        case TRACEY_DIAG_NOTE:
            return "note";
        case TRACEY_DIAG_TIP:
            return "tip";
        default:
            return "diagnostic";
    }
}

/*
 * Render the body of a single diagnostic (source snippet, notes, tip) into
 * a freshly allocated NUL-terminated string. The caller must free the
 * result. The path:line:col: severity: message header is printed separately
 * by tracey_diag_print_all. Returns NULL on allocation failure.
 */
static char *diag_format_body(struct tracey_diag_ctx *ctx, const struct tracey_diagnostic *d,
                              const char *source_content, size_t source_content_len)
{
    char *out = NULL;
    size_t out_len = 0;
    size_t out_cap = 0;
    const char *color = diag_severity_color(ctx, d->severity);
    const char *reset = ctx->color ? DIAG_COLOR_RESET : "";
    char line_buf[1024];
    size_t line_len;
    size_t start_col, end_col;
    size_t i;
    size_t n;

    /* Source snippet, if we have content. */
    if (source_content != NULL && source_content_len > 0)
    {
        line_len = diag_extract_line(source_content, source_content_len, d->line, line_buf,
                                     sizeof(line_buf));
        if (line_len > 0)
        {
            /* Print the source line indented. */
            diag_buf_append(&out, &out_len, &out_cap, "    ");
            for (i = 0; i < line_len; i++)
                diag_buf_putc(&out, &out_len, &out_cap, line_buf[i]);
            diag_buf_append(&out, &out_len, &out_cap, "\n");

            /* Build the caret line: spaces then '^' characters spanning
             * the diagnostic's columns. */
            start_col = d->column;
            end_col = d->end_column > d->column ? d->end_column : d->column + 1;

            /* Find where column start_col lands in display width. */
            {
                size_t display_col = diag_column_width(line_buf, start_col);
                size_t caret_width = diag_display_width(
                    line_buf + (display_col > 0 ? display_col - 1 : 0), end_col - start_col);
                if (caret_width == 0)
                    caret_width = 1;

                /* Emit the 4-space gutter plus spaces up to the caret start,
                 * matching the indent used for the source line above. */
                diag_buf_append(&out, &out_len, &out_cap, "    ");
                for (n = 0; n < display_col - 1 && n < 1024; n++)
                    diag_buf_putc(&out, &out_len, &out_cap, ' ');

                /* Emit the caret(s). */
                diag_buf_append(&out, &out_len, &out_cap, color);
                for (n = 0; n < caret_width; n++)
                    diag_buf_putc(&out, &out_len, &out_cap, '^');
                diag_buf_append(&out, &out_len, &out_cap, reset);
                diag_buf_append(&out, &out_len, &out_cap, "\n");
            }
        }
    }

    /* Notes. */
    for (i = 0; i < d->note_count; i++)
    {
        int r = snprintf(line_buf, sizeof(line_buf), "    %snote:%s %s",
                         diag_severity_color(ctx, TRACEY_DIAG_NOTE), reset, d->notes[i].message);
        if (r < 0 || (size_t)r >= sizeof(line_buf))
            continue;
        diag_buf_append(&out, &out_len, &out_cap, line_buf);
        diag_buf_append(&out, &out_len, &out_cap, "\n");

        if (source_content != NULL && source_content_len > 0)
        {
            line_len = diag_extract_line(source_content, source_content_len, d->notes[i].line,
                                         line_buf, sizeof(line_buf));
            if (line_len > 0)
            {
                size_t note_col = d->notes[i].column;
                size_t display_col = diag_column_width(line_buf, note_col);
                size_t nn;
                diag_buf_append(&out, &out_len, &out_cap, "    ");
                for (nn = 0; nn < line_len; nn++)
                    diag_buf_putc(&out, &out_len, &out_cap, line_buf[nn]);
                diag_buf_append(&out, &out_len, &out_cap, "\n");
                for (nn = 0; nn < 4 + (display_col > 1 ? display_col - 1 : 0); nn++)
                    diag_buf_putc(&out, &out_len, &out_cap, ' ');
                diag_buf_append(&out, &out_len, &out_cap,
                                diag_severity_color(ctx, TRACEY_DIAG_NOTE));
                diag_buf_putc(&out, &out_len, &out_cap, '^');
                diag_buf_append(&out, &out_len, &out_cap, reset);
                diag_buf_append(&out, &out_len, &out_cap, "\n");
            }
        }
    }

    /* Tip. */
    if (d->tip != NULL)
    {
        int r = snprintf(line_buf, sizeof(line_buf), "    %stip:%s %s",
                         diag_severity_color(ctx, TRACEY_DIAG_TIP), reset, d->tip);
        if (r < 0 || (size_t)r >= sizeof(line_buf))
        {
            free(out);
            return NULL;
        }
        diag_buf_append(&out, &out_len, &out_cap, line_buf);
        diag_buf_append(&out, &out_len, &out_cap, "\n");
    }

    /* Fix-it replacement. */
    if (d->fix != NULL && source_content != NULL && source_content_len > 0)
    {
        size_t _start = d->column > 0 ? d->column - 1 : 0;
        size_t _end = d->end_column > d->column ? d->end_column - 1 : _start + 1;
        char _orig[256];
        size_t _n = 0;

        line_len = diag_extract_line(source_content, source_content_len, d->line, line_buf,
                                     sizeof(line_buf));
        while (_start + _n < _end && _start + _n < line_len && _n + 1 < sizeof(_orig))
        {
            _orig[_n] = line_buf[_start + _n];
            _n++;
        }
        _orig[_n] = '\0';

        {
            char _repl[512];
            int _r = snprintf(_repl, sizeof(_repl), d->fix, _orig);
            if (_r > 0 && (size_t)_r < sizeof(_repl))
            {
                _r = snprintf(line_buf, sizeof(line_buf), "    %shelp:%s replace `%s` with `%s`",
                              diag_severity_color(ctx, TRACEY_DIAG_TIP), reset, _orig, _repl);
                if (_r > 0 && (size_t)_r < sizeof(line_buf))
                {
                    diag_buf_append(&out, &out_len, &out_cap, line_buf);
                    diag_buf_append(&out, &out_len, &out_cap, "\n");
                }
            }
        }
    }

    return out;
}

void tracey_diag_init(struct tracey_diag_ctx *ctx)
{
    if (ctx == NULL)
        return;
    memset(ctx, 0, sizeof(*ctx));
    ctx->color = true; /* default: color when attached to a TTY */
}

void tracey_diag_free(struct tracey_diag_ctx *ctx)
{
    size_t i;
    size_t n;
    if (ctx == NULL)
        return;
    for (i = 0; i < ctx->diagnostic_count; i++)
    {
        struct tracey_diagnostic *d = &ctx->diagnostics[i];
        free(d->message);
        free(d->tip);
        free(d->fix);
        for (n = 0; n < d->note_count; n++)
            free(d->notes[n].message);
        free(d->notes);
    }
    free(ctx->diagnostics);
    ctx->diagnostics = NULL;
    ctx->diagnostic_count = 0;
    ctx->diagnostic_cap = 0;
    for (i = 0; i < ctx->enabled_flag_count; i++)
        free(ctx->enabled_flags[i]);
    free(ctx->enabled_flags);
    ctx->enabled_flags = NULL;
    ctx->enabled_flag_count = 0;
    ctx->enabled_flag_cap = 0;
    for (i = 0; i < ctx->disabled_flag_count; i++)
        free(ctx->disabled_flags[i]);
    free(ctx->disabled_flags);
    ctx->disabled_flags = NULL;
    ctx->disabled_flag_count = 0;
    ctx->disabled_flag_cap = 0;
    for (i = 0; i < ctx->error_flag_count; i++)
        free(ctx->error_flags[i]);
    free(ctx->error_flags);
    ctx->error_flags = NULL;
    ctx->error_flag_count = 0;
    ctx->error_flag_cap = 0;
    ctx->had_error = false;
    ctx->had_warning = false;
    ctx->had_tip = false;
    ctx->werror = false;
    ctx->tips_enabled = false;
    ctx->color = true;
}

void tracey_diag_emit(struct tracey_diag_ctx *ctx, enum tracey_diag_severity severity,
                      const char *flag, size_t line, size_t column, size_t end_line,
                      size_t end_column, const char *message)
{
    struct tracey_diagnostic *d;
    char *copy;
    bool is_error;

    if (ctx == NULL || message == NULL)
        return;

    /* Suppress tips when not enabled. */
    if (severity == TRACEY_DIAG_TIP && !ctx->tips_enabled)
        return;

    /* Flag-based suppression for warnings. */
    if (severity == TRACEY_DIAG_WARNING && flag != NULL)
    {
        if (diag_str_array_contains(ctx->disabled_flags, ctx->disabled_flag_count, flag))
            return;
        if (!diag_str_array_contains(ctx->enabled_flags, ctx->enabled_flag_count, flag) &&
            ctx->enabled_flag_count > 0)
        {
            /* When explicit enable flags are set, only those are active. */
            return;
        }
    }

    /* Determine effective severity: warnings may be promoted to errors. */
    is_error = (severity == TRACEY_DIAG_ERROR);
    if (severity == TRACEY_DIAG_WARNING)
    {
        if (ctx->werror)
            is_error = true;
        else if (flag != NULL &&
                 diag_str_array_contains(ctx->error_flags, ctx->error_flag_count, flag))
            is_error = true;
    }

    if (ctx->diagnostic_count == ctx->diagnostic_cap)
    {
        size_t new_cap = ctx->diagnostic_cap ? ctx->diagnostic_cap * 2 : 16;
        struct tracey_diagnostic *new_items;
        new_items =
            (struct tracey_diagnostic *)realloc(ctx->diagnostics, new_cap * sizeof(*new_items));
        if (new_items == NULL)
            return;
        ctx->diagnostics = new_items;
        ctx->diagnostic_cap = new_cap;
    }

    d = &ctx->diagnostics[ctx->diagnostic_count];
    memset(d, 0, sizeof(*d));
    d->severity = is_error ? TRACEY_DIAG_ERROR : severity;
    d->flag = flag;
    d->line = line;
    d->column = column;
    d->end_line = end_line;
    d->end_column = end_column;

    copy = strdup(message);
    if (copy == NULL)
        return;
    d->message = copy;
    ctx->diagnostic_count++;

    switch (d->severity)
    {
        case TRACEY_DIAG_ERROR:
            ctx->had_error = true;
            break;
        case TRACEY_DIAG_WARNING:
            ctx->had_warning = true;
            break;
        case TRACEY_DIAG_TIP:
            ctx->had_tip = true;
            break;
        default:
            break;
    }
}

void tracey_diag_flag_enable(struct tracey_diag_ctx *ctx, const char *flag)
{
    if (ctx == NULL || flag == NULL)
        return;
    (void)diag_str_array_push(&ctx->enabled_flags, &ctx->enabled_flag_count, &ctx->enabled_flag_cap,
                              flag);
}

void tracey_diag_flag_disable(struct tracey_diag_ctx *ctx, const char *flag)
{
    if (ctx == NULL || flag == NULL)
        return;
    (void)diag_str_array_push(&ctx->disabled_flags, &ctx->disabled_flag_count,
                              &ctx->disabled_flag_cap, flag);
}

void tracey_diag_flag_error(struct tracey_diag_ctx *ctx, const char *flag)
{
    if (ctx == NULL || flag == NULL)
        return;
    (void)diag_str_array_push(&ctx->error_flags, &ctx->error_flag_count, &ctx->error_flag_cap,
                              flag);
}

bool tracey_diag_flag_is_enabled(struct tracey_diag_ctx *ctx, const char *flag)
{
    if (ctx == NULL || flag == NULL)
        return false;
    if (diag_str_array_contains(ctx->disabled_flags, ctx->disabled_flag_count, flag))
        return false;
    return diag_str_array_contains(ctx->enabled_flags, ctx->enabled_flag_count, flag);
}

bool tracey_diag_flag_is_error(struct tracey_diag_ctx *ctx, const char *flag)
{
    if (ctx == NULL || flag == NULL)
        return false;
    return diag_str_array_contains(ctx->error_flags, ctx->error_flag_count, flag);
}

void tracey_diag_note(struct tracey_diag_ctx *ctx, size_t line, size_t column, const char *message)
{
    struct tracey_diagnostic *last;
    struct tracey_diag_note *note;
    char *copy;

    if (ctx == NULL || message == NULL || ctx->diagnostic_count == 0)
        return;

    last = &ctx->diagnostics[ctx->diagnostic_count - 1];

    if (last->note_count == last->note_cap)
    {
        size_t new_cap = last->note_cap ? last->note_cap * 2 : 4;
        struct tracey_diag_note *new_items;
        new_items = (struct tracey_diag_note *)realloc(last->notes, new_cap * sizeof(*new_items));
        if (new_items == NULL)
            return;
        last->notes = new_items;
        last->note_cap = new_cap;
    }

    note = &last->notes[last->note_count];
    memset(note, 0, sizeof(*note));
    note->line = line;
    note->column = column;

    copy = strdup(message);
    if (copy == NULL)
        return;
    note->message = copy;
    last->note_count++;
}

void tracey_diag_tip(struct tracey_diag_ctx *ctx, const char *message)
{
    struct tracey_diagnostic *last;
    char *copy;

    if (ctx == NULL || message == NULL || ctx->diagnostic_count == 0)
        return;
    if (!ctx->tips_enabled)
        return;

    last = &ctx->diagnostics[ctx->diagnostic_count - 1];

    copy = strdup(message);
    if (copy == NULL)
        return;
    free(last->tip);
    last->tip = copy;
}

void tracey_diag_fix(struct tracey_diag_ctx *ctx, const char *template)
{
    struct tracey_diagnostic *last;
    char *copy;

    if (ctx == NULL || template == NULL || ctx->diagnostic_count == 0)
        return;
    if (!ctx->tips_enabled)
        return;

    last = &ctx->diagnostics[ctx->diagnostic_count - 1];

    copy = strdup(template);
    if (copy == NULL)
        return;
    free(last->fix);
    last->fix = copy;
}

void tracey_diag_print_all(struct tracey_diag_ctx *ctx, const char *path,
                           const char *source_content, size_t source_content_len, FILE *out)
{
    size_t i;

    if (ctx == NULL || out == NULL)
        return;

    for (i = 0; i < ctx->diagnostic_count; i++)
    {
        struct tracey_diagnostic *d = &ctx->diagnostics[i];
        const char *color = diag_severity_color(ctx, d->severity);
        const char *reset = ctx->color ? DIAG_COLOR_RESET : "";
        char *formatted;

        /* Print path:line:col: severity: message [-Wflag] header. */
        fprintf(out, "%s:%zu:%zu: %s%s%s %s", path ? path : "<input>", d->line, d->column, color,
                diag_severity_label(d->severity), reset, d->message ? d->message : "");
        if (d->flag != NULL)
            fprintf(out, " [-W%s]", d->flag);
        fprintf(out, "\n");

        formatted = diag_format_body(ctx, d, source_content, source_content_len);
        if (formatted != NULL)
        {
            fputs(formatted, out);
            free(formatted);
        }
    }
}

bool tracey_diag_had_error(const struct tracey_diag_ctx *ctx)
{
    return ctx != NULL && ctx->had_error;
}

bool tracey_diag_had_warning(const struct tracey_diag_ctx *ctx)
{
    return ctx != NULL && ctx->had_warning;
}

#include "tracey/pipeline.h"

#include "pipeline_internal.h"

#include "tracey/diagnostics.h"

bool tracey_pipeline_lex(struct tracey_pipeline_file_ctx *ctx)
{
    size_t lex_errors;
    size_t max_lexer_errors;

    if (ctx == NULL)
        return false;

    if (ctx->verbose)
        fprintf(stderr, "[lex] %s\n", ctx->display_path);
    ctx->stage_start = tracey_pipeline_now_ms();

    lex_errors = 0;
    max_lexer_errors = TRACEY_MAX_LEXER_ERRORS;

    tracey_lexer_init(&ctx->lexer, ctx->pre.content, strlen(ctx->pre.content));

    tracey_diag_init(&ctx->lexer_diag);
    ctx->lexer_diag.werror = ctx->pipeline->opts.werror;
    ctx->lexer_diag.tips_enabled = ctx->pipeline->opts.tips;
    ctx->lexer_diag.color = ctx->pipeline->opts.color;

    for (;;)
    {
        struct tracey_token tok = tracey_lexer_next(&ctx->lexer);
        if (tracey_token_is_error(&tok))
        {
            tracey_diag_emit(&ctx->lexer_diag, TRACEY_DIAG_ERROR, NULL,
                             tok.line, tok.column, tok.line, tok.column,
                             tracey_token_error_string(tok.error));
            ctx->result->had_error = true;
            lex_errors++;
            if (lex_errors >= max_lexer_errors)
            {
                tracey_diag_emit(&ctx->lexer_diag, TRACEY_DIAG_ERROR, NULL,
                                 1, 1, 1, 1,
                                 "too many lexer errors, stopping");
                break;
            }
            continue;
        }
        if (tok.type == TRACEY_TOKEN_EOF)
            break;
    }

    tracey_diag_print_all(&ctx->lexer_diag, ctx->display_path,
                          ctx->pre.content, strlen(ctx->pre.content),
                          stderr);
    tracey_diag_free(&ctx->lexer_diag);

    if (lex_errors > 0)
    {
        if (ctx->verbose)
            fprintf(stderr, "[lex] done (%.3f ms)\n", tracey_pipeline_now_ms() - ctx->stage_start);
        return false;
    }
    if (ctx->verbose)
        fprintf(stderr, "[lex] done (%.3f ms)\n", tracey_pipeline_now_ms() - ctx->stage_start);

    return true;
}

#include "tracey/pipeline.h"

#include "pipeline_internal.h"

#include "tracey/diagnostics.h"

bool tracey_pipeline_parse(struct tracey_pipeline_file_ctx *ctx)
{
    if (ctx == NULL)
        return false;

    if (ctx->verbose)
        fprintf(stderr, "[parse] %s\n", ctx->display_path);
    ctx->stage_start = tracey_pipeline_now_ms();

    tracey_lexer_init(&ctx->lexer, ctx->pre.content, strlen(ctx->pre.content));
    tracey_parser_init(&ctx->parser, &ctx->lexer);
    tracey_program_init(&ctx->program);

    ctx->parser.diag.werror = ctx->pipeline->opts.werror;
    ctx->parser.diag.tips_enabled = ctx->pipeline->opts.tips;
    ctx->parser.diag.color = ctx->pipeline->opts.color;

    if (!tracey_parser_parse(&ctx->parser, &ctx->program))
    {
        tracey_diag_print_all(&ctx->parser.diag, ctx->display_path,
                              ctx->pre.content, strlen(ctx->pre.content),
                              stderr);
        ctx->result->had_error = true;
        if (ctx->verbose)
            fprintf(stderr, "[parse] failed (%.3f ms)\n", tracey_pipeline_now_ms() - ctx->stage_start);
        return false;
    }
    if (ctx->verbose)
        fprintf(stderr, "[parse] done (%.3f ms)\n", tracey_pipeline_now_ms() - ctx->stage_start);

    return true;
}

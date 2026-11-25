#include "tracey/pipeline.h"

#include "pipeline_internal.h"

#include "tracey/diagnostics.h"

bool tracey_pipeline_semantic(struct tracey_pipeline_file_ctx *ctx)
{
    size_t i;
    if (ctx == NULL)
        return false;

    if (ctx->verbose)
        fprintf(stderr, "[semantic] %s\n", ctx->display_path);
    ctx->stage_start = tracey_pipeline_now_ms();

    tracey_semantic_init(&ctx->semantic);
    ctx->semantic.diag.werror = ctx->pipeline->opts.werror;
    ctx->semantic.diag.tips_enabled = ctx->pipeline->opts.tips;
    ctx->semantic.diag.color = ctx->pipeline->opts.color;
    for (i = 0; i < ctx->pipeline->opts.disabled_flag_count; i++)
        tracey_diag_flag_disable(&ctx->semantic.diag,
                                 ctx->pipeline->opts.disabled_flags[i]);
    for (i = 0; i < ctx->pipeline->opts.error_flag_count; i++)
        tracey_diag_flag_error(&ctx->semantic.diag,
                               ctx->pipeline->opts.error_flags[i]);

    if (!tracey_semantic_analyze(&ctx->semantic, &ctx->program))
    {
        tracey_diag_print_all(&ctx->semantic.diag, ctx->display_path,
                              ctx->src ? ctx->src->content : NULL,
                              ctx->src ? ctx->src->size : 0,
                              stderr);
        ctx->result->had_error = true;
        if (ctx->verbose)
            fprintf(stderr, "[semantic] failed (%.3f ms)\n",
                    tracey_pipeline_now_ms() - ctx->stage_start);
        return false;
    }
    if (ctx->semantic.diag.had_warning && ctx->pipeline->opts.werror)
    {
        tracey_diag_print_all(&ctx->semantic.diag, ctx->display_path,
                              ctx->src ? ctx->src->content : NULL,
                              ctx->src ? ctx->src->size : 0,
                              stderr);
        ctx->result->had_error = true;
        return false;
    }
    if (ctx->semantic.diag.had_warning)
    {
        tracey_diag_print_all(&ctx->semantic.diag, ctx->display_path,
                              ctx->src ? ctx->src->content : NULL,
                              ctx->src ? ctx->src->size : 0,
                              stderr);
    }
    if (ctx->verbose)
        fprintf(stderr, "[semantic] done (%.3f ms)\n",
                tracey_pipeline_now_ms() - ctx->stage_start);

    return true;
}

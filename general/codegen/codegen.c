#include "tracey/codegen.h"
#include "codegen_internal.h"

void tracey_codegen_init(struct tracey_code_generator *cg, enum tracey_target_arch arch)
{
    if (cg == NULL)
        return;
    cg->arch = arch;
}

/*
 * emit_load_imm_reg - materialize a 64-bit constant into a register.
 *
 * The prologue is written directly to the output file rather than through
 * the expression emitter, so it needs its own movz/movk sequence.
 */
static void emit_load_imm_reg(FILE *out, const char *reg, uint64_t bits)
{
    fprintf(out, "    mov %s, #%llu\n", reg, (unsigned long long)(bits & 0xFFFFULL));
    fprintf(out, "    movk %s, #%llu, lsl #16\n", reg,
            (unsigned long long)((bits >> 16) & 0xFFFFULL));
    fprintf(out, "    movk %s, #%llu, lsl #32\n", reg,
            (unsigned long long)((bits >> 32) & 0xFFFFULL));
    fprintf(out, "    movk %s, #%llu, lsl #48\n", reg,
            (unsigned long long)((bits >> 48) & 0xFFFFULL));
}

/*
 * emit_local_addr - compute x29 + off into a register.
 */
static void emit_local_addr(FILE *out, const char *reg, int off)
{
    if (off < 0)
    {
        uint64_t magnitude = (uint64_t)(-(int64_t)off);

        if (magnitude <= 4095)
        {
            fprintf(out, "    sub %s, x29, #%llu\n", reg, (unsigned long long)magnitude);
            return;
        }
        emit_load_imm_reg(out, "x16", magnitude);
        fprintf(out, "    sub %s, x29, x16\n", reg);
        return;
    }
    if ((uint64_t)off <= 4095)
    {
        fprintf(out, "    add %s, x29, #%d\n", reg, off);
        return;
    }
    emit_load_imm_reg(out, "x16", (uint64_t)off);
    fprintf(out, "    add %s, x29, x16\n", reg);
}

/*
 * emit_local_load_x - load an eight-byte value with an arbitrary offset.
 */
static void emit_local_load_x(FILE *out, const char *reg, int off)
{
    if (off >= -256 && off <= 255)
    {
        fprintf(out, "    ldr %s, [x29, #%d]\n", reg, off);
        return;
    }
    emit_local_addr(out, "x16", off);
    fprintf(out, "    ldr %s, [x16]\n", reg);
}

/*
 * emit_local_store_x - store an eight-byte value with an arbitrary offset.
 */
static void emit_local_store_x(FILE *out, const char *reg, int off)
{
    if (off >= -256 && off <= 255)
    {
        fprintf(out, "    str %s, [x29, #%d]\n", reg, off);
        return;
    }
    emit_local_addr(out, "x16", off);
    fprintf(out, "    str %s, [x16]\n", reg);
}

/*
 * emit_struct_param_copy - copy a by-value struct argument into a local.
 *
 * The caller passes struct arguments by address. The callee must copy the
 * pointed-to bytes so that modifications to the parameter do not leak back
 * to the caller. dst_off is the negative x29-relative local offset and src
 * names the incoming address register.
 */
static void emit_struct_param_copy(FILE *out, const char *fn_name, size_t index, int dst_off,
                                   int size, const char *src)
{
    if (size <= 0)
        return;
    emit_local_addr(out, "x10", dst_off);
    fprintf(out, "    mov x11, %s\n", src);
    emit_load_imm_reg(out, "x12", (uint64_t)size);
    fprintf(out, ".Lpcopy_%s_%zu:\n", fn_name, index);
    fprintf(out, "    cbz x12, .Lpcopy_done_%s_%zu\n", fn_name, index);
    fprintf(out, "    ldrb w13, [x11]\n");
    fprintf(out, "    strb w13, [x10]\n");
    fprintf(out, "    add x11, x11, #1\n");
    fprintf(out, "    add x10, x10, #1\n");
    fprintf(out, "    sub x12, x12, #1\n");
    fprintf(out, "    b .Lpcopy_%s_%zu\n", fn_name, index);
    fprintf(out, ".Lpcopy_done_%s_%zu:\n", fn_name, index);
}

void tracey_codegen_generate(struct tracey_code_generator *cg, const struct tracey_program *program,
                             const char *source_name, FILE *out, int module_id,
                             bool emit_runtime_helpers)
{
    struct tracey_codegen_ctx ctx;
    size_t fi;

    if (cg == NULL || program == NULL || out == NULL)
        return;
    if (cg->arch != TRACEY_TARGET_AARCH64)
    {
        fprintf(out, "// codegen for this arch not implemented yet\n");
        return;
    }

    memset(&ctx, 0, sizeof(ctx));
    ctx.out = out;
    ctx.module_id = module_id;
    ctx.program = program;
    ctx.optimization_level = (cg != NULL) ? cg->optimization_level : 0;
    sb_init(&ctx.body);

    fprintf(out, "    .text\n");
    fprintf(out, "    .file \"%s\"\n", source_name ? source_name : "<input>");

    for (fi = 0; fi < program->function_count; fi++)
    {
        const struct tracey_function_decl *fn = program->functions[fi];
        int frame_size = 0;
        int cursor = 0;
        size_t i;

        if (fn == NULL || fn->body == NULL)
            continue;

        /* Locals are per function; the string table stays module-wide. */
        for (i = 0; i < ctx.local_count; i++)
            free(ctx.locals[i].name);
        free(ctx.locals);
        ctx.locals = NULL;
        ctx.local_count = 0;
        ctx.local_cap = 0;
        ctx.label_counter = 0;
        ctx.body.len = 0;
        if (ctx.body.data != NULL)
            ctx.body.data[0] = '\0';

        /*
         * Each function starts with an empty break/continue target stack.
         * Resetting here prevents targets pushed while lowering a previous
         * function (including any left behind on an error path) from
         * corrupting label resolution in later functions.
         */
        free(ctx.break_stack);
        ctx.break_stack = NULL;
        ctx.break_count = 0;
        ctx.break_cap = 0;
        free(ctx.continue_stack);
        ctx.continue_stack = NULL;
        ctx.continue_count = 0;
        ctx.continue_cap = 0;

        for (i = 0; i < fn->param_count; i++)
        {
            enum tracey_type_kind ptype = fn->params[i].type;
            int psz = 8;

            if (ptype == TRACEY_TYPE_STRUCT)
            {
                int _sid = fn->params[i].struct_id;
                size_t _ssz = 8;
                if (ctx.program != NULL && _sid >= 0 && (size_t)_sid < ctx.program->struct_count)
                    _ssz = ctx.program->structs[_sid].size;
                if (_ssz == 0)
                    _ssz = 8;
                psz = (int)_ssz;
            }
            cg_add_local(&ctx, fn->params[i].name, psz, false, ptype, fn->params[i].struct_id,
                         fn->params[i].fn_sig);
        }
        {
            bool _rs = false;
            size_t _fi;
            if (ctx.program != NULL)
                for (_fi = 0; _fi < ctx.program->function_count; _fi++)
                    if (ctx.program->functions[_fi] != NULL &&
                        ctx.program->functions[_fi]->name != NULL &&
                        strcmp(ctx.program->functions[_fi]->name, fn->name) == 0 &&
                        ctx.program->functions[_fi]->return_type == TRACEY_TYPE_STRUCT)
                        _rs = true;
            if (_rs)
                cg_add_local(&ctx, "__ret", 8, false, TRACEY_TYPE_STRUCT_PTR, fn->return_struct_id,
                             NULL);
        }
        cg_collect_vars_stmt(fn->body, &ctx);

        for (i = 0; i < ctx.local_count; i++)
        {
            cursor += ctx.locals[i].size;
            if (cursor % 8 != 0)
                cursor += 8 - (cursor % 8);
        }
        frame_size = cursor;
        if (frame_size % 16 != 0)
            frame_size += 16 - (frame_size % 16);

        ctx.frame_size = frame_size;
        cg_gen_stmt(&ctx, fn->body, fn->name);

        fprintf(out, "    .globl %s\n", fn->name);
        fprintf(out, "%s:\n", fn->name);
        fprintf(out, "    stp x29, x30, [sp, #-16]!\n");
        fprintf(out, "    mov x29, sp\n");
        /*
         * The register form of ADD/SUB cannot name the stack pointer: its
         * register number 31 denotes XZR there. Allocate a frame larger than
         * the 12-bit immediate range in several immediate subtractions.
         */
        for (int _remaining = frame_size; _remaining > 0;)
        {
            int _chunk = _remaining > 4095 ? 4095 : _remaining;

            fprintf(out, "    sub sp, sp, #%d\n", _chunk);
            _remaining -= _chunk;
        }
        for (i = 0; i < fn->param_count && i < 8; i++)
        {
            int _off = cg_local_offset(&ctx, fn->params[i].name);
            if (fn->params[i].type == TRACEY_TYPE_STRUCT)
            {
                int _li = cg_find_local(&ctx, fn->params[i].name);
                int _sz = (_li >= 0) ? ctx.locals[_li].size : 8;
                char _reg[8];
                snprintf(_reg, sizeof(_reg), "x%zu", i);
                emit_struct_param_copy(out, fn->name, i, _off, _sz, _reg);
            }
            else
            {
                char _reg[8];

                snprintf(_reg, sizeof(_reg), "x%zu", i);
                emit_local_store_x(out, _reg, _off);
            }
        }
        /*
         * Parameters beyond the first eight are passed on the stack by the
         * caller, in ascending order, starting at [x29, #16] (just above
         * the saved frame pointer/link register). Load each of them into
         * its local slot so the rest of codegen can treat them uniformly.
         */
        for (i = 8; i < fn->param_count; i++)
        {
            int _off = cg_local_offset(&ctx, fn->params[i].name);
            emit_local_load_x(out, "x9", 16 + (int)((i - 8) * 8));
            if (fn->params[i].type == TRACEY_TYPE_STRUCT)
            {
                int _li = cg_find_local(&ctx, fn->params[i].name);
                int _sz = (_li >= 0) ? ctx.locals[_li].size : 8;
                emit_struct_param_copy(out, fn->name, i, _off, _sz, "x9");
            }
            else
            {
                emit_local_store_x(out, "x9", _off);
            }
        }
        {
            bool _rs = false;
            size_t _fi;
            if (ctx.program != NULL)
                for (_fi = 0; _fi < ctx.program->function_count; _fi++)
                    if (ctx.program->functions[_fi] != NULL &&
                        ctx.program->functions[_fi]->name != NULL &&
                        strcmp(ctx.program->functions[_fi]->name, fn->name) == 0 &&
                        ctx.program->functions[_fi]->return_type == TRACEY_TYPE_STRUCT)
                        _rs = true;
            if (_rs)
                emit_local_store_x(out, "x8", cg_local_offset(&ctx, "__ret"));
        }
        if (fn->loc.line > 0)
            fprintf(out, "    .loc %zu\n", fn->loc.line);
        if (ctx.body.data != NULL)
            fputs(ctx.body.data, out);
        fprintf(out, "%s_ret:\n", fn->name);
        fprintf(out, "    mov sp, x29\n");
        fprintf(out, "    ldp x29, x30, [sp], #16\n");
        fprintf(out, "    ret\n");
    }

    if (emit_runtime_helpers)
        tracey_emit_runtime_helpers(out, cg->arch);

    cg_emit_string_table(&ctx);

    for (fi = 0; fi < ctx.local_count; fi++)
        free(ctx.locals[fi].name);
    free(ctx.locals);
    for (fi = 0; fi < ctx.strtab_count; fi++)
        free(ctx.strtab[fi].value);
    free(ctx.strtab);
    free(ctx.break_stack);
    free(ctx.continue_stack);
    sb_free(&ctx.body);
}

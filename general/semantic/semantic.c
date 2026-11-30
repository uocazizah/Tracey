#include "semantic_internal.h"

#include "tracey/diagnostics.h"


void tracey_semantic_init(struct tracey_semantic_analyzer *sa)
{
    if (sa == NULL)
        return;
    memset(sa, 0, sizeof(*sa));
    tracey_diag_init(&sa->diag);
}


void tracey_semantic_free(struct tracey_semantic_analyzer *sa)
{
    size_t i;
    if (sa == NULL)
        return;
    tracey_diag_free(&sa->diag);
    for (i = 0; i < sa->scope_count; i++)
        tracey_semantic_scope_free(&sa->scopes[i]);
    free(sa->scopes);
    tracey_semantic_string_array_free(sa->goto_labels, sa->goto_label_count);
    free(sa->goto_label_lines);
    sa->goto_label_lines = NULL;
    tracey_semantic_string_array_free(sa->declared_labels, sa->declared_label_count);
    free(sa->declared_label_lines);
    sa->declared_label_lines = NULL;
    tracey_semantic_init(sa);
}


bool tracey_semantic_analyze(struct tracey_semantic_analyzer *sa, struct tracey_program *program)
{
    size_t i;
    bool werror;
    bool tips_enabled;
    bool color;
    char **saved_disabled = NULL;
    size_t saved_disabled_count = 0;
    char **saved_errors = NULL;
    size_t saved_error_count = 0;
    if (sa == NULL || program == NULL)
        return false;
    /* Preserve diag context settings across re-init. */
    werror = sa->diag.werror;
    tips_enabled = sa->diag.tips_enabled;
    color = sa->diag.color;
    for (i = 0; i < sa->diag.disabled_flag_count; i++)
    {
        char *copy = strdup(sa->diag.disabled_flags[i]);
        if (copy != NULL)
        {
            char **tmp = (char **)realloc(saved_disabled,
                                          (saved_disabled_count + 1) * sizeof(*tmp));
            if (tmp != NULL)
            {
                saved_disabled = tmp;
                saved_disabled[saved_disabled_count++] = copy;
            }
            else
            {
                free(copy);
            }
        }
    }
    for (i = 0; i < sa->diag.error_flag_count; i++)
    {
        char *copy = strdup(sa->diag.error_flags[i]);
        if (copy != NULL)
        {
            char **tmp = (char **)realloc(saved_errors,
                                          (saved_error_count + 1) * sizeof(*tmp));
            if (tmp != NULL)
            {
                saved_errors = tmp;
                saved_errors[saved_error_count++] = copy;
            }
            else
            {
                free(copy);
            }
        }
    }
    tracey_semantic_free(sa);
    tracey_semantic_init(sa);
    sa->diag.werror = werror;
    sa->diag.tips_enabled = tips_enabled;
    sa->diag.color = color;
    for (i = 0; i < saved_disabled_count; i++)
        tracey_diag_flag_disable(&sa->diag, saved_disabled[i]);
    for (i = 0; i < saved_error_count; i++)
        tracey_diag_flag_error(&sa->diag, saved_errors[i]);
    for (i = 0; i < saved_disabled_count; i++)
        free(saved_disabled[i]);
    free(saved_disabled);
    for (i = 0; i < saved_error_count; i++)
        free(saved_errors[i]);
    free(saved_errors);
    sa->program = program;
    tracey_semantic_push_scope(sa);

    for (i = 0; i < program->function_count; i++)
    {
        struct tracey_function_decl *fn = program->functions[i];
        struct tracey_semantic_symbol sym;
        sym.type = fn->return_type;
        sym.is_function = true;
        sym.arity = (int)fn->param_count;
        sym.struct_id = fn->return_struct_id;
        sym.fn_sig = fn->return_fn_sig;
        tracey_semantic_declare(sa, fn->name, sym, fn->loc);
    }
    for (i = 0; i < program->function_count; i++)
        tracey_semantic_check_function(sa, program->functions[i]);

    tracey_semantic_pop_scope(sa);
    return !sa->had_error;
}


void tracey_semantic_error(struct tracey_semantic_analyzer *sa, const char *msg,
                           struct tracey_source_loc loc)
{
    if (sa == NULL)
        return;
    tracey_diag_emit(&sa->diag, TRACEY_DIAG_ERROR, NULL,
                     loc.line, loc.column, loc.end_line, loc.end_column, msg);
    sa->had_error = true;
}

void tracey_semantic_warning(struct tracey_semantic_analyzer *sa, const char *msg,
                             struct tracey_source_loc loc, const char *flag)
{
    if (sa == NULL)
        return;
    tracey_diag_emit(&sa->diag, TRACEY_DIAG_WARNING, flag,
                     loc.line, loc.column, loc.end_line, loc.end_column, msg);
    sa->had_warning = true;
    /* When werror promotes the warning to an error, sync the analyzer flag. */
    if (sa->diag.had_error)
        sa->had_error = true;
}

void tracey_semantic_note(struct tracey_semantic_analyzer *sa,
                          struct tracey_source_loc loc, const char *msg)
{
    if (sa == NULL)
        return;
    tracey_diag_note(&sa->diag, loc.line, loc.column, msg);
}

void tracey_semantic_tip(struct tracey_semantic_analyzer *sa, const char *msg)
{
    if (sa == NULL)
        return;
    tracey_diag_tip(&sa->diag, msg);
    sa->had_tip = true;
}


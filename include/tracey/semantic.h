#ifndef TRACEY_SEMANTIC_H
#define TRACEY_SEMANTIC_H

#include <stdbool.h>
#include <stddef.h>

#include "tracey/ast.h"
#include "tracey/diagnostics.h"

#ifdef __cplusplus
extern "C" {
#endif

struct tracey_semantic_error
{
    char *message;
    size_t line;
    size_t column;
    size_t end_line;
    size_t end_column;
};

struct tracey_semantic_warning
{
    char *message;
    size_t line;
    size_t column;
    size_t end_line;
    size_t end_column;
    const char *flag;
};

struct tracey_semantic_symbol
{
    enum tracey_type_kind type;
    bool is_function;
    int arity;
    /*
     * Index of the struct definition when type is TRACEY_TYPE_STRUCT;
     * -1 for every other type. The id refers to the program passed to
     * tracey_semantic_analyze.
     */
    int struct_id;
    /* Function pointer signature when type is TRACEY_TYPE_FUNC_PTR;
     * otherwise NULL. Owned by this symbol. */
    struct tracey_func_sig *fn_sig;
};

struct tracey_semantic_binding
{
    char *name;
    struct tracey_semantic_symbol symbol;
};

struct tracey_semantic_scope
{
    struct tracey_semantic_binding *bindings;
    size_t count;
    size_t cap;
};

struct tracey_semantic_analyzer
{
    bool had_error;
    bool had_warning;
    bool had_tip;

    struct tracey_diag_ctx diag;

    struct tracey_semantic_scope *scopes;
    size_t scope_count;
    size_t scope_cap;
    int loop_depth;
    int switch_depth;
    /*
     * Borrowed pointer to the program being analyzed. It is valid only for
     * the duration of tracey_semantic_analyze and is used to resolve struct
     * tags and member names. Set by tracey_semantic_analyze.
     */
    struct tracey_program *program;
    char **goto_labels;
    size_t *goto_label_lines;
    size_t goto_label_count;
    size_t goto_label_cap;
    char **declared_labels;
    size_t *declared_label_lines;
    size_t declared_label_count;
    size_t declared_label_cap;
};

void tracey_semantic_init(struct tracey_semantic_analyzer *sa);
void tracey_semantic_free(struct tracey_semantic_analyzer *sa);
bool tracey_semantic_analyze(struct tracey_semantic_analyzer *sa, struct tracey_program *program);

/* Diagnostic helpers (internal, declared in semantic_internal.h as well). */
void tracey_semantic_error(struct tracey_semantic_analyzer *sa, const char *msg,
                           struct tracey_source_loc loc);
void tracey_semantic_warning(struct tracey_semantic_analyzer *sa, const char *msg,
                             struct tracey_source_loc loc, const char *flag);
void tracey_semantic_note(struct tracey_semantic_analyzer *sa,
                          struct tracey_source_loc loc, const char *msg);
void tracey_semantic_tip(struct tracey_semantic_analyzer *sa, const char *msg);

#ifdef __cplusplus
}
#endif

#endif /* TRACEY_SEMANTIC_H */

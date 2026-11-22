#include "tracey/common.h"

#include <stdio.h>
#include <stdlib.h>
#include <limits.h>

void *tracey_xmalloc(size_t size)
{
    if (size != 0 && size > SIZE_MAX)
    {
        fprintf(stderr, "tracey: allocation size overflow\n");
        abort();
    }
    void *p = malloc(size);
    if (!p && size != 0)
    {
        fprintf(stderr, "tracey: out of memory\n");
        abort();
    }
    return p;
}

void *tracey_xrealloc(void *ptr, size_t size)
{
    if (size != 0 && size > SIZE_MAX)
    {
        fprintf(stderr, "tracey: allocation size overflow\n");
        abort();
    }
    void *p = realloc(ptr, size);
    if (!p && size != 0)
    {
        fprintf(stderr, "tracey: out of memory\n");
        abort();
    }
    return p;
}

void *tracey_xcalloc(size_t nmemb, size_t size)
{
    if (nmemb != 0 && size != 0 && nmemb > SIZE_MAX / size)
    {
        fprintf(stderr, "tracey: allocation size overflow\n");
        abort();
    }
    void *p = calloc(nmemb, size);
    if (!p && nmemb != 0 && size != 0)
    {
        fprintf(stderr, "tracey: out of memory\n");
        abort();
    }
    return p;
}
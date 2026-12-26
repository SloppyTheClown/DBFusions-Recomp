/* The mods write to stderr only for their logs, which nobody can read on a 3DS: nothing is written. */
#pragma once
typedef void FILE;     /* lauxlib.h names it */
#define stderr ((void *)0)
static inline int fprintf(void *file, const char *format, ...) { (void)file; (void)format; return 0; }
static inline int fflush(void *file) { (void)file; return 0; }
int snprintf(char *to, unsigned size, const char *format, ...);     /* %s %d %X %% only (runtime.c) */
int sscanf(const char *text, const char *format, ...);              /* %d %u %x %<n>[^,] %n only (runtime.c) */

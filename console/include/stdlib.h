#pragma once
#include <stddef.h>
/* The mods ask the environment for what the port passes on. Here everything is as in a normal start of the port,
 * and what depends on the installed mods was put in when this was built (build_code.py --forms). */
extern const char console_forms[], console_moves[];
static inline __attribute__((always_inline)) const char *getenv(const char *name) {
    return !__builtin_strcmp(name, "FUSIONS_FORMS") ? console_forms : !__builtin_strcmp(name, "FUSIONS_MOVES") ? console_moves : 0;
}
unsigned long strtoul(const char *text, char **end, int base);      /* no spaces, signs or 0x (runtime.c) */
int atoi(const char *text);

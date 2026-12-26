/* Put in front of each of Lua's own files by build_code.py: what they get in the place of the C library (lua_system.c). There are no files
 * and nothing to print to. */
#pragma once
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <locale.h>

double console_strtod(const char *text, char **end);
int console_snprintf(char *to, unsigned size, const char *format, ...);
void *console_no_file(void);
long console_time(void *);

#define strtod console_strtod
#define snprintf console_snprintf
#define strcoll strcmp
#define time console_time
#define clock() 0
#define fopen(name, how) ((FILE *)console_no_file())
#define freopen(name, how, file) ((FILE *)console_no_file())
#define fclose(file) 0
#define fread(to, size, count, file) 0
#define strerror(number) "no files here"
#undef getc
#undef feof
#undef ferror
#define getc(file) EOF
#define feof(file) 1
#define ferror(file) 0
#define realloc(data, size) ((void *)0)     /* lua_memory.c is used */
#define free(data) ((void)0)
#define lua_writestring(text, length) ((void)0)
#define lua_writeline() ((void)0)
#define lua_writestringerror(text, value) ((void)0)
#define lua_getlocaledecpoint() '.'
#define luai_makeseed(L) 0x5EED
#undef stdin
#define stdin ((FILE *)0)

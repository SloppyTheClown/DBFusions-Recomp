#pragma once
#include <stddef.h>
void *memcpy(void *restrict to, const void *restrict from, size_t size);
void *memset(void *to, int value, size_t size);
int memcmp(const void *a, const void *b, size_t size);
size_t strlen(const char *text);
size_t strcspn(const char *text, const char *ends);
int strcmp(const char *a, const char *b);
int strncmp(const char *a, const char *b, size_t most);
char *strncpy(char *restrict to, const char *restrict from, size_t size);
char *strchr(const char *text, int letter);
char *strstr(const char *text, const char *part);

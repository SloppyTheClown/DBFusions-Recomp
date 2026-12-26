/* What the mods need besides overrides.h on the 3DS: the few C library functions they use, as small as they can be. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

typedef uint32_t Override(Context *ctx);
__attribute__((used)) uint32_t console_run(Context *ctx, Override *override) { return override(ctx); }

/* volatile: or gcc makes a call of the function itself out of its loop */
void *memcpy(void *restrict to, const void *restrict from, size_t size) {
    uint8_t *out = to;
    const uint8_t *in = from;
    if (!(((uintptr_t)out | (uintptr_t)in) & 3))
        for (; size >= 4; size -= 4, out += 4, in += 4) *(volatile uint32_t *)out = *(const uint32_t *)in;
    while (size--) *(volatile uint8_t *)out++ = *in++;
    return to;
}
void *memset(void *to, int value, size_t size) {
    uint8_t *out = to;
    uint32_t word = (uint8_t)value * 0x01010101u;
    for (; size && ((uintptr_t)out & 3); size--) *(volatile uint8_t *)out++ = (uint8_t)value;
    for (; size >= 4; size -= 4, out += 4) *(volatile uint32_t *)out = word;
    while (size--) *(volatile uint8_t *)out++ = (uint8_t)value;
    return to;
}
int memcmp(const void *a, const void *b, size_t size) {
    const uint8_t *one = a, *other = b;
    for (; size; size--, one++, other++) if (*one != *other) return *one - *other;
    return 0;
}
size_t strlen(const char *text) {
    size_t length = 0;
    while (((const volatile char *)text)[length]) length++;
    return length;
}
int strncmp(const char *a, const char *b, size_t most) {
    for (; most; most--, a++, b++) if (*a != *b || !*a) return (uint8_t)*a - (uint8_t)*b;
    return 0;
}
int strcmp(const char *a, const char *b) { return strncmp(a, b, ~(size_t)0); }
char *strncpy(char *restrict to, const char *restrict from, size_t size) {
    size_t i = 0;
    for (; i < size && from[i]; i++) to[i] = from[i];
    for (; i < size; i++) ((volatile char *)to)[i] = 0;
    return to;
}
char *strchr(const char *text, int letter) {
    for (;; text++) {
        if (*text == (char)letter) return (char *)text;
        if (!*text) return 0;
    }
}
size_t strcspn(const char *text, const char *ends) {
    size_t i = 0;
    while (text[i] && !strchr(ends, text[i])) i++;
    return i;
}
char *strstr(const char *text, const char *part) {
    size_t length = strlen(part);
    for (; *text; text++) if (!strncmp(text, part, length)) return (char *)text;
    return length ? 0 : (char *)text;
}

static int digit_of(char letter, int base) {
    int value = letter >= '0' && letter <= '9' ? letter - '0' : letter >= 'a' && letter <= 'f' ? letter - 'a' + 10
        : letter >= 'A' && letter <= 'F' ? letter - 'A' + 10 : 99;
    return value < base ? value : -1;
}
/* gives where the number ends, 0 when there is none */
static const char *read_number(const char *text, int base, unsigned long *value) {
    const char *at = text;
    for (*value = 0; digit_of(*at, base) >= 0; at++) *value = *value * base + digit_of(*at, base);
    return at == text ? 0 : at;
}
unsigned long strtoul(const char *text, char **end, int base) {
    unsigned long value;
    const char *after = read_number(text, base, &value);
    if (end) *end = (char *)(after ? after : text);
    return value;
}
int atoi(const char *text) { return (int)strtoul(text, 0, 10); }

int sscanf(const char *text, const char *format, ...) {
    va_list to;
    const char *start = text;
    int done = 0;
    va_start(to, format);
    while (*format) {
        if (*format != '%') {
            if (*text != *format++) break;
            text++;
            continue;
        }
        unsigned long width, value;
        const char *after = read_number(++format, 10, &width);
        if (after) format = after;
        if (*format == 'n') *va_arg(to, int *) = (int)(text - start);
        else if (*format == '[') {      /* [^,] */
            char *out = va_arg(to, char *), end = format[2];
            unsigned long length = 0;
            for (; text[length] && text[length] != end && length < width; length++) out[length] = text[length];
            if (!length) break;
            out[length] = 0;
            text += length;
            format += 3;
            done++;
        } else {
            if (!(after = read_number(text, *format == 'x' ? 16 : 10, &value))) break;
            *va_arg(to, unsigned *) = (unsigned)value;
            text = after;
            done++;
        }
        format++;
    }
    va_end(to);
    return done;
}

int snprintf(char *to, unsigned size, const char *format, ...) {
    va_list from;
    unsigned length = 0;
    va_start(from, format);
#define PUT(letter) do { if (length + 1 < size) to[length] = (letter); length++; } while (0)
    for (; *format; format++) {
        if (*format != '%') { PUT(*format); continue; }
        format++;
        if (*format == 's') {
            for (const char *text = va_arg(from, const char *); *text; text++) PUT(*text);
        } else if (*format == 'd' || *format == 'X') {
            unsigned base = *format == 'd' ? 10 : 16, value = va_arg(from, unsigned);
            char digits[12];
            int count = 0;
            if (base == 10 && (int)value < 0) { PUT('-'); value = -value; }
            do digits[count++] = "0123456789ABCDEF"[value % base]; while (value /= base);
            while (count) PUT(digits[--count]);
        } else PUT(*format);
    }
#undef PUT
    va_end(from);
    if (size) to[length < size ? length : size - 1] = 0;
    return (int)length;
}

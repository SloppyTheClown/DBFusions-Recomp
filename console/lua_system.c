/* The C library functions Lua needs besides those of runtime.c. The compiler's own library has them too, but they bring its memory and
 * files with them; from there come only the mathematics, setjmp and the plain text functions (build_code.py). lua_system.h gives Lua the
 * names used here. */
#include <stdarg.h>
#include <stdint.h>
#include <string.h>

int console_error_number;
int *__errno(void) { return &console_error_number; }
void abort(void) { for (;;) __asm__ volatile("svc 0x3C" : : : "r0", "r1", "r2", "r3", "r12"); }  /* Break: Luma3DS shows its error screen */
void *console_no_file(void) { return 0; }
long console_time(void *unused) { (void)unused; return 1; }

static double power_of_ten(int exponent) {
    double value = 1.0, step = 10.0;
    for (unsigned left = exponent < 0 ? -exponent : exponent; left; left >>= 1, step *= step) if (left & 1) value *= step;
    return exponent < 0 ? 1.0 / value : value;
}

/* decimal numbers only, as they are in the scripts */
double console_strtod(const char *text, char **end) {
    const char *at = text;
    while (*at == ' ' || (*at >= '\t' && *at <= '\r')) at++;
    int minus = *at == '-', digits = 0, exponent = 0;
    if (*at == '-' || *at == '+') at++;
    uint64_t value = 0;
    for (int point = 0;; at++) {
        if (*at == '.' && !point) { point = 1; continue; }
        if (*at < '0' || *at > '9') break;
        digits++;
        if (value < 100000000000000000ull) {        /* more digits than a double holds */
            value = value * 10 + (uint64_t)(*at - '0');
            exponent -= point;
        } else exponent += !point;
    }
    if (!digits) {
        *end = (char *)text;
        return 0.0;
    }
    if (*at == 'e' || *at == 'E') {
        const char *from = at + 1;
        int down = *from == '-', number = 0;
        if (*from == '-' || *from == '+') from++;
        if (*from >= '0' && *from <= '9') {
            for (; *from >= '0' && *from <= '9'; from++) if (number < 1000) number = number * 10 + *from - '0';
            exponent += down ? -number : number;
            at = from;
        }
    }
    *end = (char *)at;
    double result = exponent < 0 ? (double)value / power_of_ten(-exponent) : (double)value * power_of_ten(exponent);
    if (!value) result = 0.0;
    return minus ? -result : result;
}

typedef struct { char *to; unsigned size, length; } Out;
static void put(Out *out, char letter) {
    if (out->length + 1 < out->size) out->to[out->length] = letter;
    out->length++;
}

/* `text` of `length` letters with a sign or 0x in front, in a field */
static void field(Out *out, const char *front, const char *text, int length, int width, int left, int zeros) {
    int room = width - length - (int)strlen(front);
    if (!left && !zeros) for (; room > 0; room--) put(out, ' ');
    while (*front) put(out, *front++);
    if (!left) for (; room > 0; room--) put(out, '0');
    for (int i = 0; i < length; i++) put(out, text[i]);
    for (; room > 0; room--) put(out, ' ');
}

/* the digits of a number above 0, rounded to `count` of them (17 at most); returns the exponent of the first */
static int digits_of(double value, int count, char *digits) {
    int exponent = 0;
    double least = power_of_ten(count - 1);
    while (value >= power_of_ten(exponent + 1)) exponent++;
    while (value < power_of_ten(exponent)) exponent--;
    int shift = count - 1 - exponent;
    double scaled = shift >= 0 ? value * power_of_ten(shift) : value / power_of_ten(-shift);
    uint64_t whole = (uint64_t)scaled;
    double rest = scaled - (double)whole;
    if (rest > 0.5 || (rest == 0.5 && whole & 1)) whole++;     /* a half goes to the even digit, as in C */
    if ((double)whole >= least * 10.0) {
        whole /= 10;
        exponent++;
    }
    for (int i = count - 1; i >= 0; i--, whole /= 10) digits[i] = (char)('0' + whole % 10);
    return exponent;
}

static int number_text(double value, char kind, int precision, int keep_zeros, char *text) {
    enum { MOST_DIGITS = 17 };
    char digits[MOST_DIGITS + 1];
    int length = 0, exponent = 0;
    if (precision < 0) precision = 6;
    if (precision > 40) precision = 40;
    if (value != value) { memcpy(text, "nan", 3); return 3; }
    if (value > 1.7976931348623157e308) { memcpy(text, "inf", 3); return 3; }
    int count;
    if (kind == 'g') count = precision ? precision : 1;
    else count = precision + 1;
    if (kind == 'f' && value >= 1.0) {
        double step = 10.0;
        while (value >= step && count < 60) step *= 10.0, count++;
    }
    if (kind == 'f' && value > 0.0 && value < 1.0) {    /* how many digits are left behind the zeros */
        double step = 0.1;
        count = precision;
        while (value < step && count >= 0) step /= 10.0, count--;
        if (count <= 0) {       /* rounds to 0 or to one in the last place */
            count = 1;
            value = value * power_of_ten(precision) <= 0.5 ? 0.0 : power_of_ten(-precision);
        }
    }
    if (count > MOST_DIGITS) count = MOST_DIGITS;
    if (value > 0.0) exponent = digits_of(value, count, digits);
    else memset(digits, '0', sizeof digits);
    int scientific = kind == 'e' || (kind == 'g' && (exponent < -4 || exponent >= (precision ? precision : 1)));
    int behind = kind == 'g' ? (precision ? precision : 1) - 1 - (scientific ? 0 : exponent) : precision;
#define DIGIT(i) ((i) >= 0 && (i) < count ? digits[i] : '0')
    int first = scientific ? 0 : exponent;      /* place of the digit before the point */
    if (first < 0) text[length++] = '0';
    else for (int i = 0; i <= first; i++) text[length++] = DIGIT(i);
    if (behind > 0) {
        text[length++] = '.';
        for (int i = 1; i <= behind; i++) text[length++] = DIGIT(first + i);
        if (kind == 'g' && !keep_zeros) {
            while (text[length - 1] == '0') length--;
            if (text[length - 1] == '.') length--;
        }
    }
#undef DIGIT
    if (scientific) {
        text[length++] = 'e';
        text[length++] = exponent < 0 ? '-' : '+';
        int size = exponent < 0 ? -exponent : exponent;
        if (size >= 100) text[length++] = (char)('0' + size / 100);
        text[length++] = (char)('0' + size / 10 % 10);
        text[length++] = (char)('0' + size % 10);
    }
    return length;
}

int console_vsnprintf(char *to, unsigned size, const char *format, va_list from) {
    Out out = {to, size, 0};
    for (; *format; format++) {
        if (*format != '%') {
            put(&out, *format);
            continue;
        }
        int left = 0, zeros = 0, plus = 0, space = 0, other = 0, width = 0, precision = -1, longs = 0;
        for (format++;; format++) {
            if (*format == '-') left = 1;
            else if (*format == '0') zeros = 1;
            else if (*format == '+') plus = 1;
            else if (*format == ' ') space = 1;
            else if (*format == '#') other = 1;
            else break;
        }
        for (; *format >= '0' && *format <= '9'; format++) width = width * 10 + *format - '0';
        if (*format == '.') for (precision = 0, format++; *format >= '0' && *format <= '9'; format++) precision = precision * 10 + *format - '0';
        for (; *format == 'l'; format++) longs++;
        char text[400], front[3] = "";
        int length = 0;
        switch (*format) {
        case 'c':
            text[0] = (char)va_arg(from, int);
            field(&out, "", text, 1, width, left, 0);
            break;
        case 's': {
            const char *word = va_arg(from, const char *);
            if (!word) word = "(null)";
            while ((precision < 0 || length < precision) && word[length]) length++;
            field(&out, "", word, length, width, left, 0);
            break;
        }
        case 'd': case 'i': case 'u': case 'x': case 'X': case 'o': case 'p': {
            uint64_t value;
            int has_sign = *format == 'd' || *format == 'i';
            unsigned base = has_sign || *format == 'u' ? 10 : *format == 'o' ? 8 : 16;
            if (*format == 'p') value = (uintptr_t)va_arg(from, void *);
            else if (longs == 2) value = va_arg(from, uint64_t);
            else if (has_sign) value = (uint64_t)(int64_t)va_arg(from, int);
            else value = va_arg(from, unsigned);
            if (has_sign) {
                if ((int64_t)value < 0) front[0] = '-', value = -value;
                else if (plus) front[0] = '+';
                else if (space) front[0] = ' ';
            } else if (base == 16 && (*format == 'p' || (other && value))) front[0] = '0', front[1] = *format == 'X' ? 'X' : 'x';
            int at = sizeof text;
            for (; value; value /= base) text[--at] = (*format == 'X' ? "0123456789ABCDEF" : "0123456789abcdef")[value % base];
            while ((int)sizeof text - at < (precision < 0 ? 1 : precision) && at) text[--at] = '0';
            field(&out, front, text + at, (int)sizeof text - at, width, left, zeros && precision < 0);
            break;
        }
        case 'f': case 'F': case 'e': case 'E': case 'g': case 'G': {
            double value = va_arg(from, double);
            if (value < 0.0 || (value == 0.0 && 1.0 / value < 0.0)) front[0] = '-', value = -value;
            else if (plus) front[0] = '+';
            else if (space) front[0] = ' ';
            length = number_text(value, (char)(*format | 32), precision, other, text);
            field(&out, front, text, length, width, left, zeros);
            break;
        }
        case 0: format--; break;
        default: put(&out, *format);
        }
    }
    if (size) to[out.length < size ? out.length : size - 1] = 0;
    return (int)out.length;
}
int console_snprintf(char *to, unsigned size, const char *format, ...) {
    va_list from;
    va_start(from, format);
    int length = console_vsnprintf(to, size, format, from);
    va_end(from);
    return length;
}

/* named by the compiler's library: C++ errors, which there are none of, and a division by 0, which Lua looks for itself */
void __aeabi_unwind_cpp_pr0(void) {}
void __aeabi_unwind_cpp_pr1(void) {}
void __aeabi_unwind_cpp_pr2(void) {}
int raise(int number) { (void)number; return 0; }

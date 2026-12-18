// armcc keywords and intrinsics used by the coverage sources (Analysis/coverage), for Clang.
#pragma once
#define __align(n) __attribute__((aligned(n)))
#define __fabsf __builtin_fabsf
#define __fabs __builtin_fabs
#define __sqrtf __builtin_sqrtf
#define __sqrt __builtin_sqrt
inline unsigned __ror(unsigned v, unsigned by) { by &= 31; return by ? v >> by | v << (32 - by) : v; }

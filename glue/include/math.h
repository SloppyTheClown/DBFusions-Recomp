/* what our sources use of armcc's math.h, for make_glue.py's Clang; the builtins become IR the translator knows */
#pragma once
#define sqrtf __builtin_sqrtf
#define sqrt __builtin_sqrt
#define fabsf __builtin_fabsf
#define fabs __builtin_fabs
extern "C" { float sinf(float); float cosf(float); float tanf(float); float atan2f(float, float); float fmodf(float, float);
float floorf(float); float ceilf(float); float powf(float, float); float acosf(float); float asinf(float); float atanf(float);
float expf(float); float logf(float); double floor(double); double ceil(double); double pow(double, double); }
namespace std { using ::sinf; using ::cosf; }

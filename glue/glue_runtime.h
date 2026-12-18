/* Shared by every generated override (make_glue.py pastes this into its output).
 * FUSIONS_OVERRIDE picks what runs, read once:
 *   ours      our code only (default)
 *   original  the generated code only
 *   check     both on every call. Ours runs first with its writes held back in a log, then the generated code runs
 *             for real; result, every byte ours wrote, and every other changed byte on the pages ours touched are
 *             compared. The game continues with the generated code's state.
 *   sabotage  check with one bit of our answer flipped: every compared call that returns or writes something must
 *             then be reported as different
 * Functions that call others are compared piece by piece, see glue_calls.h; there sabotage first compares the clean answer
 * (wrong_* must stay 0), then once more with a bit flipped, counted in sabotaged and caught.
 * FUSIONS_OVERRIDE_LOG=<file>: summary at exit, one line per function. no_effect counts compared calls where ours
 * returned and wrote nothing: there a write by the original to a page ours never touched would go unseen. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include "overrides.h"

typedef struct {
    const char *name;
    unsigned long long calls, ours, compared, wrong_result, wrong_write, missed_write, left_midway, skipped, short_budget, no_effect;
    unsigned long long our_cost, real_cost;
    /* only functions that call others: pieces compared, stops inside a callee, goings-on after one, calls that never returned */
    unsigned long long segments, wrong_call, stopped, resumed, sabotaged, caught, abandoned;
    uint32_t first_bad; /* address of the first wrong byte seen, for debugging */
} GlueStats;
enum { GLUE_OURS, GLUE_ORIGINAL, GLUE_CHECK, GLUE_SABOTAGE };
static int glue_mode = -1;
extern GlueStats glue_stats[];
extern const unsigned glue_count;

static void glue_summary(void) {
    const char *path = getenv("FUSIONS_OVERRIDE_LOG");
    FILE *f = path ? fopen(path, "w") : 0;
    if (!f) return;
    fprintf(f, "name calls ours compared wrong_result wrong_write missed_write left_midway skipped short_budget our_cost real_cost no_effect segments wrong_call stopped resumed sabotaged caught abandoned first_bad\n");
    for (unsigned i = 0; i < glue_count; i++) {
        GlueStats *s = &glue_stats[i];
        fprintf(f, "%s %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %llu %08X\n", s->name, s->calls, s->ours, s->compared,
                s->wrong_result, s->wrong_write, s->missed_write, s->left_midway, s->skipped, s->short_budget, s->our_cost,
                s->real_cost, s->no_effect, s->segments, s->wrong_call, s->stopped, s->resumed, s->sabotaged, s->caught,
                s->abandoned, s->first_bad);
    }
    fclose(f);
}
static void glue_start(void) {
    const char *m = getenv("FUSIONS_OVERRIDE");
    glue_mode = !m ? GLUE_OURS : !strcmp(m, "original") ? GLUE_ORIGINAL : !strcmp(m, "check") ? GLUE_CHECK
              : !strcmp(m, "sabotage") ? GLUE_SABOTAGE : GLUE_OURS;
    atexit(glue_summary);
}

/* ---- held-back writes, one entry per byte, and the pages touched ---- */
#define LEAF_SLOTS 262144u /* power of two */
#define LEAF_LIMIT 131072u
#define PAGE_LIMIT 64
/* bytes below sp that count as scratch: our locals, the original's saved registers */
#define SCRATCH 4096u
/* where the locals of a function that calls others seem to be while its writes are held back: no guest memory is mapped there */
#define SHADOW 0xF1370000u
#define GLUE_LOCALS 2048 /* LOCALS_LIMIT in calls_to_c.py */
typedef struct { uint32_t address, stamp; uint8_t value; } GlueLogSlot;
typedef struct {
    GlueLogSlot *slot;
    uint32_t *list, mask, limit, count, stamp, page_list[PAGE_LIMIT], page_count;
    int failed; /* too many writes/pages, or a page only the host can reach: don't compare this call */
    struct GlueRecord *record; /* of a function that calls others */
    uint8_t page_before[PAGE_LIMIT][4096];
} GlueLog;
static GlueLog *log_now;

static void log_begin(void) { log_now->count = log_now->page_count = 0; log_now->failed = 0; log_now->stamp++; }
static uint32_t log_find(const GlueLog *log, uint32_t a) {
    uint32_t i = (a * 2654435761u) >> 14 & log->mask;
    while (log->slot[i].stamp == log->stamp && log->slot[i].address != a) i = (i + 1) & log->mask;
    return i;
}
static void log_page(Context *ctx, GlueLog *log, uint32_t a) {
    uint32_t p = a >> 12;
    for (uint32_t i = 0; i < log->page_count; i++) if (log->page_list[i] == p) return;
    if (log->page_count == PAGE_LIMIT || !ctx->read_pages[p]) { log->failed = 1; return; }
    log->page_list[log->page_count++] = p;
}
/* the byte to use for a local, or null after changing the address to the real one (or after giving up) */
static uint8_t *shadow_byte(GlueLog *log, uint32_t *a, int write);
static uint8_t log_read(Context *ctx, uint32_t a) {
    GlueLog *log = log_now;
    if (UNLIKELY(a - SHADOW < GLUE_LOCALS)) { uint8_t *b = shadow_byte(log, &a, 0); if (b) return *b; }
    log_page(ctx, log, a);
    if (log->failed) return 0;
    uint32_t i = log_find(log, a);
    return log->slot[i].stamp == log->stamp ? log->slot[i].value : ctx->read_pages[a >> 12][a & 4095];
}
static void log_write(Context *ctx, uint32_t a, uint8_t v) {
    GlueLog *log = log_now;
    if (UNLIKELY(a - SHADOW < GLUE_LOCALS)) { uint8_t *b = shadow_byte(log, &a, 1); if (b) { *b = v; return; } }
    log_page(ctx, log, a);
    if (log->failed) return;
    uint32_t i = log_find(log, a);
    if (log->slot[i].stamp != log->stamp) {
        if (log->count == log->limit) { log->failed = 1; return; }
        log->slot[i].stamp = log->stamp;
        log->slot[i].address = a;
        log->list[log->count++] = a;
    }
    log->slot[i].value = v;
}
static void log_snapshot(Context *ctx) {
    for (uint32_t i = 0; i < log_now->page_count; i++) memcpy(log_now->page_before[i], ctx->read_pages[log_now->page_list[i]], 4096);
}
/* At the start of each block: leaves held-back code that can't be compared any more. Reads then give 0, with which a walk
   around a ring of objects never ends; and a loop waiting for another thread never ends while we hold that one up */
#define HELD_COST_LIMIT 4000000
#define GIVE_UP(value) \
    if (held && UNLIKELY(log_now->failed || *cost > HELD_COST_LIMIT)) { log_now->failed = 1; return value; } else (void)0
/* a function without calls of ours may stand in for one whose original does call: one log per nested comparison */
#define LEAF_DEPTH 4
static int leaf_depth;
static void leaf_begin(void) {
    static GlueLog logs[LEAF_DEPTH + 1]; /* the last: too deep, not compared */
    static GlueLogSlot slots[LEAF_DEPTH + 1][LEAF_SLOTS];
    static uint32_t lists[LEAF_DEPTH + 1][LEAF_LIMIT];
    int d = leaf_depth < LEAF_DEPTH ? leaf_depth : LEAF_DEPTH;
    log_now = &logs[d];
    log_now->slot = slots[d];
    log_now->list = lists[d];
    log_now->mask = LEAF_SLOTS - 1;
    log_now->limit = LEAF_LIMIT;
    log_begin();
}

/* ---- guest memory as the translated code sees it; `held` is a constant, so ours-only code has no checking in it ---- */
static ALWAYS_INLINE uint32_t ld8(Context *ctx, int held, uint32_t a) { return held ? log_read(ctx, a) : mem_read8(ctx, a); }
static ALWAYS_INLINE uint32_t ld16(Context *ctx, int held, uint32_t a) {
    return held ? log_read(ctx, a) | (uint32_t)log_read(ctx, a + 1) << 8 : mem_read16(ctx, a);
}
static ALWAYS_INLINE uint32_t ld32(Context *ctx, int held, uint32_t a) {
    return held ? ld16(ctx, 1, a) | ld16(ctx, 1, a + 2) << 16 : mem_read32(ctx, a);
}
static ALWAYS_INLINE uint64_t ld64(Context *ctx, int held, uint32_t a) {
    return ld32(ctx, held, a) | (uint64_t)ld32(ctx, held, a + 4) << 32;
}
static ALWAYS_INLINE void st8(Context *ctx, int held, uint32_t a, uint32_t v) {
    if (held) log_write(ctx, a, (uint8_t)v); else mem_write8(ctx, a, (uint8_t)v);
}
static ALWAYS_INLINE void st16(Context *ctx, int held, uint32_t a, uint32_t v) {
    if (held) { log_write(ctx, a, (uint8_t)v); log_write(ctx, a + 1, (uint8_t)(v >> 8)); } else mem_write16(ctx, a, (uint16_t)v);
}
static ALWAYS_INLINE void st32(Context *ctx, int held, uint32_t a, uint32_t v) {
    if (held) { st16(ctx, 1, a, v); st16(ctx, 1, a + 2, v >> 16); } else mem_write32(ctx, a, v);
}
static ALWAYS_INLINE void st64(Context *ctx, int held, uint32_t a, uint64_t v) {
    st32(ctx, held, a, (uint32_t)v);
    st32(ctx, held, a + 4, (uint32_t)(v >> 32));
}
static inline void guest_copy(Context *ctx, int held, uint32_t d, uint32_t s, uint32_t n) {
    if (d <= s) for (uint32_t i = 0; i < n; i++) st8(ctx, held, d + i, ld8(ctx, held, s + i));
    else while (n--) st8(ctx, held, d + n, ld8(ctx, held, s + n));
}
static inline void guest_fill(Context *ctx, int held, uint32_t d, uint32_t v, uint32_t n) { while (n--) st8(ctx, held, d++, v); }

/* ---- numbers ---- */
static ALWAYS_INLINE uint32_t f_bits(float v) { uint32_t b; memcpy(&b, &v, 4); return b; }
static ALWAYS_INLINE uint64_t d_bits(double v) { uint64_t b; memcpy(&b, &v, 8); return b; }
static ALWAYS_INLINE float bits_f(uint32_t b) { float v; memcpy(&v, &b, 4); return v; }
static ALWAYS_INLINE double bits_d(uint64_t b) { double v; memcpy(&v, &b, 8); return v; }
/* arithmetic results follow the guest's flush-to-zero setting */
#define FS(v) bits_f(vfp_to_s(ctx, (v)))
#define FD(v) bits_d(vfp_to_d(ctx, (v)))
/* sign-extends the low n bits */
static ALWAYS_INLINE int64_t sx(uint64_t v, int n) { return (int64_t)(v << (64 - n)) >> (64 - n); }
/* the host traps on a zero divisor, the guest doesn't */
static ALWAYS_INLINE uint64_t udiv_(uint64_t a, uint64_t b) { return b ? a / b : 0; }
static ALWAYS_INLINE uint64_t urem_(uint64_t a, uint64_t b) { return b ? a % b : 0; }
static ALWAYS_INLINE int64_t sdiv_(int64_t a, int64_t b) { return !b ? 0 : b == -1 ? (int64_t)(0 - (uint64_t)a) : a / b; }
static ALWAYS_INLINE int64_t srem_(int64_t a, int64_t b) { return !b || b == -1 ? 0 : a % b; }

/* ---- the comparison: after ours ran held back, runs the generated code and returns what it returned ---- */
static uint32_t glue_check(Context *ctx, GlueStats *s, Code original, char kind, uint64_t result, int32_t our_cost) {
    uint32_t sp = ctx->r[13], back = ctx->r[14];
    int32_t budget = ctx->budget;
    GlueLog *log = log_now;
    int failed = log->failed || leaf_depth >= LEAF_DEPTH;
    if (glue_mode == GLUE_SABOTAGE) {
        if (kind != 'v') result ^= 1;
        else for (uint32_t i = 0; i < log->count; i++)
            if (log->list[i] >= sp || log->list[i] < sp - SCRATCH) { log->slot[log_find(log, log->list[i])].value ^= 1; break; }
    }
    if (!failed) log_snapshot(ctx);
    leaf_depth++;
    uint32_t went = original(ctx);
    leaf_depth--;
    if (went != back) { s->left_midway++; return went; } /* out of budget, the host resumes it later */
    if (failed) { s->skipped++; return went; }
    s->compared++;
    s->our_cost += our_cost;
    s->real_cost += budget - ctx->budget;
    uint64_t real = kind == 'i' ? ctx->r[0] : kind == 'l' ? ctx->r[0] | (uint64_t)ctx->r[1] << 32
                  : kind == 'f' ? ctx->vfp[0] : kind == 'd' ? ctx->vfp[0] | (uint64_t)ctx->vfp[1] << 32 : result;
    if (real != result) s->wrong_result++;
    int wrong = 0, missed = 0, effect = kind != 'v';
    for (uint32_t i = 0; i < log->count; i++) {
        uint32_t a = log->list[i];
        if (a < sp && a >= sp - SCRATCH) continue;
        effect = 1;
        if (ctx->read_pages[a >> 12][a & 4095] != log->slot[log_find(log, a)].value) { wrong = 1; if (!s->first_bad) s->first_bad = a; }
    }
    for (uint32_t i = 0; i < log->page_count; i++) {
        const uint8_t *now = ctx->read_pages[log->page_list[i]];
        if (!memcmp(now, log->page_before[i], 4096)) continue;
        for (uint32_t o = 0; o < 4096; o++) {
            uint32_t a = log->page_list[i] << 12 | o;
            if (now[o] == log->page_before[i][o] || (a < sp && a >= sp - SCRATCH)) continue;
            if (log->slot[log_find(log, a)].stamp != log->stamp) { missed = 1; if (!s->first_bad) s->first_bad = a; }
        }
    }
    s->no_effect += !effect;
    s->wrong_write += wrong;
    s->missed_write += missed;
    return went;
}

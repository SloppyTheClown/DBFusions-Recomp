/* Functions that call other guest functions: how ours runs them and goes on after the host stopped the guest inside a
 * callee, and how check mode keeps ours and the original in step while callees run only once. See CALLS_PLAN.md.
 * make_glue.py pastes this in after glue_runtime.h when such functions are in the set. */

/* Where callees return to: a lone `bx lr` (FUN_00302664) nothing in code.bin refers to, armlink inlined it everywhere.
   Its override at the end of this file takes over there. */
#define GLUE_BACK 0x00302664u
#define GLUE_MAGIC 0x676C7565u /* "glue" */
#define GLUE_OUTGOING 16 /* words for stack arguments at the bottom of our frame; OUTGOING_WORDS in calls_to_c.py */
#define GLUE_SLOTS 96    /* SLOT_LIMIT in calls_to_c.py */
#define GLUE_LOCALS_MAX 64

/* the call ours wants made, the values it needs after it, or its result. A mask has the bits that mean something */
typedef struct {
    uint32_t target, core[4], core_mask[4], vfp[16], vfp_mask[16], stack[GLUE_OUTGOING], stack_mask[GLUE_OUTGOING], stack_words;
    uint32_t slot[GLUE_SLOTS];
    uint64_t result;
} GlueCall;
/* runs from after call number `at` (0: the start) to the next call and returns its number, 0 at the end. sp: the locals */
typedef int (*GlueBody)(Context *, uint32_t sp, int32_t *cost, int at, GlueCall *);
typedef struct {
    GlueBody body, held;         /* held: with writes held back */
    const uint32_t (*locals)[2]; /* offset and size */
    const uint32_t *calls;       /* what ours calls directly, Thumb in bit 0, 0 ends it */
    char kind;
    uint32_t result_bits, indirect, locals_count, locals_size, locals_at, frame, slots, stack_bytes;
    uint32_t check_only;         /* the source relies on leftover registers: never run ours for real */
    GlueStats *stats;
    uint32_t start, end;         /* the original's code */
    Code original;
} GlueFunction;
extern const GlueFunction glue_functions[];

static ALWAYS_INLINE void call_begin(GlueCall *g, uint32_t target, uint32_t stack_words) {
    g->target = target;
    g->stack_words = stack_words;
    memset(g->core_mask, 0, sizeof g->core_mask);
    memset(g->vfp_mask, 0, sizeof g->vfp_mask);
    memset(g->stack_mask, 0, sizeof g->stack_mask);
}

/* ---- ours ---- */
/* FUSIONS_OVERRIDE_STOP=<n>: ends the time slice at every n-th call ours makes, so that the host stops in that callee */
/* FUSIONS_OVERRIDE_STOP=n: stop at every nth call. FUSIONS_OVERRIDE_STOP_ONLY=first-last: of those stops only these,
 * to find by halving the one that breaks something; the last 40 of a range are printed */
static int should_stop(Context *ctx, const char *from, uint32_t target) {
    static int every = -1, countdown;
    static unsigned stops, first = 0, last = ~0u;
    if (every < 0) {
        const char *n = getenv("FUSIONS_OVERRIDE_STOP"), *only = getenv("FUSIONS_OVERRIDE_STOP_ONLY");
        every = n ? atoi(n) : 0;
        if (only) sscanf(only, "%u-%u", &first, &last);
    }
    if (!every || ++countdown < every) return 0;
    countdown = 0;
    stops++;
    if (stops < first || stops > last) return 0;
    if (last != ~0u && last - stops < 40)
        fprintf(stderr, "glue: forced stop %u in %s calling %08X, r0 %08X sp %08X lr %08X thread %08X\n", stops, from, target,
                ctx->r[0], ctx->r[13], ctx->r[14], ctx->tls);
    return 1;
}

static void watch(Context *ctx, const char *where, const char *name, int at);
static uint32_t ours_go(Context *ctx, const GlueFunction *f, GlueCall *g, int at, uint32_t sp, uint32_t entry, uint32_t lr) {
    for (;;) {
        int32_t cost = 0;
        if (at) watch(ctx, "call back", f->stats->name, at);
        int from = at;
        at = f->body(ctx, sp + f->locals_at, &cost, at, g);
        watch(ctx, "piece", f->stats->name, from);
        f->stats->our_cost += cost;
        if (cost < 1) cost = 1; /* the host gives up on code that uses no time */
        if (ctx->budget > 0) ctx->budget -= cost < ctx->budget ? cost : ctx->budget;
        if (!at) {
            if (f->kind == 'f') ctx->vfp[0] = (uint32_t)g->result;
            else if (f->kind == 'd') { ctx->vfp[0] = (uint32_t)g->result; ctx->vfp[1] = (uint32_t)(g->result >> 32); }
            else if (f->kind != 'v') { ctx->r[0] = (uint32_t)g->result; if (f->kind == 'l') ctx->r[1] = (uint32_t)(g->result >> 32); }
            ctx->r[13] = entry;
            RETURN_TO(lr);
        }
        if (should_stop(ctx, f->stats->name, g->target)) ctx->budget = 0;
        for (int i = 0; i < 4; i++) if (g->core_mask[i]) ctx->r[i] = g->core[i];
        for (int i = 0; i < 16; i++) if (g->vfp_mask[i]) ctx->vfp[i] = g->vfp[i];
        for (uint32_t i = 0; i < g->stack_words; i++) if (g->stack_mask[i]) mem_write32(ctx, sp + 4 * i, g->stack[i]);
        ctx->r[13] = sp;
        ctx->r[14] = GLUE_BACK;
        ctx->thumb = g->target & 1;
        ctx->r[15] = g->target & ~1u;
        /* What we need to go on goes into our guest frame before the call, not only once the callee was stopped: a callee can
           get to GLUE_BACK while we still wait for it here. A return by `ldr pc, [sp], #n` (variadic functions, 00372F08 in
           00403568) is a jump to 3dsrecomp, which runs the rest of the caller inside it; that rest then returns to GLUE_BACK
           somewhere below us, and the frame must be there already. */
        uint32_t head = sp + 4 * GLUE_OUTGOING;
        mem_write32(ctx, head, GLUE_MAGIC ^ sp);
        mem_write32(ctx, head + 4, (uint32_t)(f - glue_functions) << 12 | (uint32_t)at);
        mem_write32(ctx, head + 8, lr);
        mem_write32(ctx, head + 12, entry);
        for (uint32_t i = 0; i < f->slots; i++) mem_write32(ctx, head + 16 + 4 * i, g->slot[i]);
        uint32_t went = recomp_call(ctx);
        if (went != GLUE_BACK) { /* stopped in there, or ours_back took over from us: either way we are done here */
            f->stats->stopped++;
            return went;
        }
        mem_write32(ctx, head, 0); /* used up, or a later plain return to GLUE_BACK could take it for real */
    }
}

/* FUSIONS_OVERRIDE_RANGE=first-last: only these entries of glue_functions run as ours, to find a culprit by halving */
static unsigned ours_first = 0, ours_last = ~0u;
static void ours_range(void) {
    const char *range = getenv("FUSIONS_OVERRIDE_RANGE");
    if (range) sscanf(range, "%u-%u", &ours_first, &ours_last);
}

static uint32_t ours_enter(Context *ctx, const GlueFunction *f) {
    GlueCall g;
    unsigned place = (unsigned)(f - glue_functions);
    if (f->check_only || place < ours_first || place > ours_last) return f->original(ctx);
    f->stats->ours++;
    return ours_go(ctx, f, &g, 0, (ctx->r[13] & ~7u) - f->frame, ctx->r[13], ctx->r[14]);
}

/* a callee came back after a stop. 0 if it isn't one of ours */
static int ours_back(Context *ctx, uint32_t *went) {
    GlueCall g;
    uint32_t sp = ctx->r[13], head = sp + 4 * GLUE_OUTGOING;
    if (mem_read32(ctx, head) != (GLUE_MAGIC ^ sp)) return 0;
    uint32_t id = mem_read32(ctx, head + 4);
    const GlueFunction *f = &glue_functions[id >> 12];
    for (uint32_t i = 0; i < f->slots; i++) g.slot[i] = mem_read32(ctx, head + 16 + 4 * i);
    mem_write32(ctx, head, 0);
    f->stats->resumed++;
    *went = ours_go(ctx, f, &g, (int)(id & 4095), sp, mem_read32(ctx, head + 12), mem_read32(ctx, head + 8));
    return 1;
}

/* ---- check ---- */
#define CHECK_SLOTS 16384u
#define CHECK_LIMIT 8192u
#define CHECK_RECORDS 64
/* one call being checked */
typedef struct GlueRecord {
    const GlueFunction *f;   /* null: free */
    uint32_t tls, entry, lr; /* guest thread, sp and lr at the start */
    int in_callee;           /* the original is in a callee it called with sp `call_sp`, which then goes to `link` */
    int tail;                /* ... by a jump: after it the original is done */
    uint32_t call_sp, link;
    int at;                  /* the call ours wants next, 0 when it is done */
    int lost;                /* ours and the original went different ways, or ours can't be followed: no more comparing */
    int begun;               /* the original made a call already */
    int clean;               /* nothing so far was different or unsure */
    int watched;             /* a C function below is waiting for the original, so nothing else ran since the last piece */
    uint32_t segment, serial;
    GlueCall g;
    uint8_t shadow[GLUE_LOCALS], written[GLUE_LOCALS];
    uint32_t place[GLUE_LOCALS_MAX]; /* where the original has each local, 0: not known yet */
    GlueLog log;
    GlueLogSlot slots[CHECK_SLOTS];
    uint32_t list[CHECK_LIMIT];
} GlueRecord;
static GlueRecord *records[CHECK_RECORDS];
static uint32_t record_serial;
static const Host *main_host;
static Host spy_host;
static int nobody_waits;

/* the host tries out spin loops on the side and undoes their writes; what we keep here can't be undone */
static int on_the_side(Context *ctx) {
    if (!main_host) main_host = ctx->host;
    return ctx->host != main_host && ctx->host != &spy_host;
}
static GlueRecord *newest(uint32_t tls) {
    GlueRecord *best = 0;
    for (int i = 0; i < CHECK_RECORDS; i++)
        if (records[i] && records[i]->f && records[i]->tls == tls && (!best || (int32_t)(records[i]->serial - best->serial) > 0)) best = records[i];
    return best;
}

/* which of our locals v points into */
static int find_local(const GlueRecord *r, uint32_t v, uint32_t *local) {
    v -= SHADOW;
    if (v > r->f->locals_size) return 0;
    for (uint32_t i = 0; i < r->f->locals_count; i++)
        if (v - r->f->locals[i][0] < r->f->locals[i][1]) { *local = i; return 1; }
    for (uint32_t i = 0; i < r->f->locals_count; i++) /* one past the end */
        if (v == r->f->locals[i][0] + r->f->locals[i][1]) { *local = i; return 1; }
    return 0;
}
static uint8_t *shadow_byte(GlueLog *log, uint32_t *a, int write) {
    GlueRecord *r = log->record;
    uint32_t local, offset = *a - SHADOW;
    if (!r || !find_local(r, *a, &local)) { log->failed = 1; return 0; }
    if (r->place[local]) { *a = r->place[local] + offset - r->f->locals[local][0]; return 0; }
    if (write) r->written[offset] = 1;
    return &r->shadow[offset];
}

static int same_local(Context *ctx, GlueRecord *r, uint32_t local);
/* is the original's value the same as ours; a pointer to a local of ours is the same as one to the original's */
static int same_value(Context *ctx, GlueRecord *r, uint32_t ours, uint32_t real, uint32_t mask) {
    uint32_t local;
    if (mask == 0xFFFFFFFFu && find_local(r, ours, &local)) {
        uint32_t place = real - (ours - SHADOW - r->f->locals[local][0]);
        if (r->place[local]) return r->place[local] == place;
        if (place >= r->entry || place < r->entry - SCRATCH) return 0; /* not in the original's frame */
        r->place[local] = place;
        return same_local(ctx, r, local);
    }
    return !((ours ^ real) & mask);
}
static int same_local(Context *ctx, GlueRecord *r, uint32_t local) {
    uint32_t from = r->f->locals[local][0], size = r->f->locals[local][1];
    for (uint32_t i = 0; i < size; i++) {
        if (!r->written[from + i]) continue;
        uint32_t whole = 0, inner;
        if (!(i & 3) && i + 4 <= size) memcpy(&whole, &r->shadow[from + i], 4);
        if (whole && find_local(r, whole, &inner)) {
            if (!same_value(ctx, r, whole, mem_read32(ctx, r->place[local] + i), 0xFFFFFFFFu)) return 0;
            i += 3;
        } else if (mem_read8(ctx, r->place[local] + i) != r->shadow[from + i]) return 0;
    }
    return 1;
}
static int in_placed_local(const GlueRecord *r, uint32_t a) {
    for (uint32_t i = 0; i < r->f->locals_count; i++)
        if (r->place[i] && a - r->place[i] < r->f->locals[i][1]) return 1;
    return 0;
}
/* the original's frame, and its stack arguments, whose space it may reuse */
static int is_scratch(const GlueRecord *r, uint32_t a) {
    return a < r->entry + r->f->stack_bytes && a >= r->entry - SCRATCH;
}

enum { BAD_TARGET = 1, BAD_ARGUMENT = 2, BAD_RESULT = 4, BAD_WRITE = 8, MISSED_WRITE = 16 };
/* everything ours wrote since the last call, and everything else that changed on the pages it touched */
static int compare_writes(Context *ctx, GlueRecord *r, int at_end) {
    GlueLog *log = &r->log;
    GlueStats *s = r->f->stats;
    int bad = 0;
    for (uint32_t i = 0; i < log->count; i++) {
        uint32_t a = log->list[i], word = a & ~3u, value = 0, local;
        if (is_scratch(r, a) && (at_end || !in_placed_local(r, a))) continue;
        int whole = 1, same;
        for (uint32_t b = 0; b < 4; b++) {
            GlueLogSlot *slot = &log->slot[log_find(log, word + b)];
            if (slot->stamp != log->stamp) whole = 0; else value |= (uint32_t)slot->value << 8 * b;
        }
        if (whole && find_local(r, value, &local)) same = a != word || same_value(ctx, r, value, mem_read32(ctx, word), 0xFFFFFFFFu);
        else same = mem_read8(ctx, a) == log->slot[log_find(log, a)].value;
        if (!same) { bad |= BAD_WRITE; if (!s->first_bad) s->first_bad = a; }
    }
    for (uint32_t i = 0; i < log->page_count; i++) {
        const uint8_t *now = ctx->read_pages[log->page_list[i]];
        if (!now || !memcmp(now, log->page_before[i], 4096)) continue;
        for (uint32_t o = 0; o < 4096; o++) {
            uint32_t a = log->page_list[i] << 12 | o;
            if (now[o] == log->page_before[i][o] || is_scratch(r, a) || log->slot[log_find(log, a)].stamp == log->stamp) continue;
            bad |= MISSED_WRITE;
            if (!s->first_bad) s->first_bad = a;
        }
    }
    return bad;
}
static int compare_call(Context *ctx, GlueRecord *r, uint32_t target) {
    const GlueCall *g = &r->g;
    if (!r->at || g->target != target) return BAD_TARGET;
    int bad = 0;
    for (int i = 0; i < 4; i++) if (g->core_mask[i] && !same_value(ctx, r, g->core[i], ctx->r[i], g->core_mask[i])) bad = BAD_ARGUMENT;
    for (int i = 0; i < 16; i++) if ((g->vfp[i] ^ ctx->vfp[i]) & g->vfp_mask[i]) bad = BAD_ARGUMENT;
    for (uint32_t i = 0; i < g->stack_words; i++)
        if (g->stack_mask[i] && !same_value(ctx, r, g->stack[i], mem_read32(ctx, ctx->r[13] + 4 * i), g->stack_mask[i])) bad = BAD_ARGUMENT;
    return bad | compare_writes(ctx, r, 0);
}
static int compare_end(Context *ctx, GlueRecord *r) {
    if (r->at) return BAD_TARGET; /* ours still wants to call something */
    char kind = r->f->kind;
    uint64_t real = kind == 'i' ? ctx->r[0] : kind == 'l' ? ctx->r[0] | (uint64_t)ctx->r[1] << 32
                  : kind == 'f' ? ctx->vfp[0] : kind == 'd' ? ctx->vfp[0] | (uint64_t)ctx->vfp[1] << 32 : 0;
    uint64_t mask = kind == 'v' ? 0 : kind == 'i' ? (1ull << r->f->result_bits) - 1 : kind == 'f' ? 0xFFFFFFFFu : ~0ull;
    return ((real ^ r->g.result) & mask ? BAD_RESULT : 0) | compare_writes(ctx, r, 1);
}

/* the first difference of each function, to stderr */
static void explain(Context *ctx, GlueRecord *r, int at_end, uint32_t target, int bad) {
    GlueStats *s = r->f->stats;
    if (s->wrong_call + s->wrong_result + s->wrong_write + s->missed_write != 0) return;
    fprintf(stderr, "glue: %s piece %u call %d, bad %d: ours wants %08X, original %08X, lr %08X;", s->name, r->segment, r->at, bad,
            r->at ? r->g.target : 0, at_end ? 0 : target, ctx->r[14]);
    for (int i = 0; i < 4; i++) fprintf(stderr, " %08X/%08X&%08X", r->g.core[i], ctx->r[i], r->at ? r->g.core_mask[i] : 0);
    if (r->at) {
        for (uint32_t i = 0; i < r->g.stack_words; i++)
            fprintf(stderr, " stack%u %08X/%08X&%08X", i, r->g.stack[i], mem_read32(ctx, ctx->r[13] + 4 * i), r->g.stack_mask[i]);
        for (int i = 0; i < 16; i++)
            if (r->g.vfp_mask[i]) fprintf(stderr, " s%d %08X/%08X", i, r->g.vfp[i], ctx->vfp[i]);
    }
    if (at_end) fprintf(stderr, " result %08X%08X", (uint32_t)(r->g.result >> 32), (uint32_t)r->g.result);
    fprintf(stderr, " first_bad %08X sp %08X\n", s->first_bad, r->entry);
}

/* compares what the original did since the last call with what ours did; to sabotage, then once more with a bit flipped */
static void compare(Context *ctx, GlueRecord *r, int at_end, uint32_t target) {
    GlueStats *s = r->f->stats;
    if (r->lost) return;
    int bad = at_end ? compare_end(ctx, r) : compare_call(ctx, r, target);
    /* or: ours calls its own function through a pointer, which the recompiled original does as a loop nobody sees */
    int to_itself = bad & BAD_TARGET && r->at && r->f->indirect && (r->g.target & ~1u) == r->f->start;
    if (bad && (!r->watched || to_itself)) { /* other threads may have run since ours did this piece: can't tell */
        s->left_midway++;
        r->clean = 0;
        r->lost = 1;
        return;
    }
    if (bad) explain(ctx, r, at_end, target, bad);
    s->segments++;
    s->wrong_call += !!(bad & (BAD_TARGET | BAD_ARGUMENT));
    s->wrong_result += !!(bad & BAD_RESULT);
    s->wrong_write += !!(bad & BAD_WRITE);
    s->missed_write += !!(bad & MISSED_WRITE);
    if (bad) r->clean = 0;
    if (bad & BAD_TARGET) r->lost = 1;
    if (glue_mode != GLUE_SABOTAGE || bad) return;

    uint32_t *flip = 0, bit = 1, local;
    uint8_t *flip_byte = 0;
    uint64_t *flip_result = 0;
    for (uint32_t way = 0; way < 3 && !flip && !flip_byte && !flip_result; way++)
        switch ((s->sabotaged + way) % 3) {
        case 0: /* what is called, or the result */
            if (!at_end) { flip = &r->g.target; bit = 4; }
            else if (r->f->kind != 'v') flip_result = &r->g.result;
            break;
        case 1: /* an argument */
            for (int i = 0; i < 4 && !at_end && !flip; i++)
                if (r->g.core_mask[i] && !find_local(r, r->g.core[i], &local)) flip = &r->g.core[i];
            break;
        case 2: /* a write */
            for (uint32_t i = 0; i < r->log.count && !flip_byte; i++)
                if (!is_scratch(r, r->log.list[i])) flip_byte = &r->log.slot[log_find(&r->log, r->log.list[i])].value;
        }
    if (!flip && !flip_byte && !flip_result) return; /* nothing to get wrong here */
    if (flip) *flip ^= bit;
    if (flip_byte) *flip_byte ^= 1;
    if (flip_result) *flip_result ^= 1;
    uint32_t first_bad = s->first_bad;
    s->sabotaged++;
    s->caught += !!(at_end ? compare_end(ctx, r) : compare_call(ctx, r, target));
    s->first_bad = first_bad;
}

/* ours, with its writes held back, from after call `at` to its next call */
static void run_ahead(Context *ctx, GlueRecord *r, int at) {
    int32_t cost = 0;
    if (r->lost) return;
    log_now = &r->log;
    log_begin();
    r->segment++;
    r->at = r->f->held(ctx, SHADOW, &cost, at, &r->g);
    r->f->stats->our_cost += cost;
    if (r->log.failed) { r->lost = 1; r->clean = 0; r->f->stats->skipped++; return; }
    log_snapshot(ctx);
}

/* calls through a pointer go through the host's lookup: a copy of the host with our own sees them */
static Code spy_lookup(Context *ctx, uint32_t address);
static void watch_pointer_calls(Context *ctx) {
    if (ctx->host == &spy_host) return;
    spy_host = *ctx->host;
    spy_host.lookup = spy_lookup;
    ctx->host = &spy_host;
}

static uint32_t check_back(Context *ctx);
/* runs the original from code on */
static uint32_t check_run(Context *ctx, GlueRecord *r, Code code) {
    uint32_t serial = r->serial;
    r->watched = 1;
    uint32_t went = code(ctx);
    if (went == GLUE_BACK) return check_back(ctx);
    if (r->f && r->serial == serial) r->watched = 0; /* stopped; from here on the host runs it */
    return went;
}

/* something returned to GLUE_BACK: a callee the host had stopped, or the original of a checked function */
static uint32_t check_back(Context *ctx) {
    GlueRecord *r;
    while ((r = newest(ctx->tls)) && (r->in_callee ? r->call_sp : r->entry) < ctx->r[13]) { /* left without returning */
        r->f->stats->abandoned++;
        r->f = 0;
    }
    if (!r || (r->in_callee ? r->call_sp : r->entry) != ctx->r[13]) {
        if (!nobody_waits++) fprintf(stderr, "glue: a return to GLUE_BACK nobody waits for, sp %08X\n", ctx->r[13]);
        return RECOMP_ORIGINAL(0x00302664)(ctx);
    }
    watch_pointer_calls(ctx);
    if (r->in_callee) {
        r->f->stats->resumed++;
        r->in_callee = 0;
        run_ahead(ctx, r, r->at);
        r->watched = 1;
        if (!r->tail) {
            ctx->thumb = r->link & 1;
            ctx->r[15] = r->link & ~1u;
            return check_run(ctx, r, recomp_call);
        }
    }
    compare(ctx, r, 1, 0);
    r->f->stats->compared += r->clean;
    uint32_t lr = r->lr;
    r->f = 0;
    RETURN_TO(lr);
}

static GlueRecord *calling(Context *ctx);
static uint32_t spy(Context *ctx, GlueRecord *r, uint32_t target, Code code);
static uint32_t check_enter(Context *ctx, const GlueFunction *f) {
    GlueRecord *r;
    uint32_t lr = ctx->r[14];
    int slot = -1;
    if (on_the_side(ctx)) return f->original(ctx);
    /* a pointer call spy_lookup missed: after a stop in the original itself the host goes on with its own lookup */
    uint32_t target = f->start | ctx->thumb;
    if ((r = calling(ctx)) && r->f->indirect && r->at && r->g.target == target && (r->begun || r->f != f))
        return spy(ctx, r, target, main_host->lookup(ctx, target));
    for (int i = 0; i < CHECK_RECORDS; i++) {
        GlueRecord *old = records[i];
        /* a record whose stack is gone: its thread ended, or it was left without returning */
        if (old && old->f && old->tls == ctx->tls && (old->entry < ctx->r[13] || (old->entry == ctx->r[13] && !old->in_callee))) {
            /* or the host stopped the original before its first instruction, and starts it once more */
            if (old->f == f && old->entry == ctx->r[13] && lr == GLUE_BACK) { lr = old->lr; f->stats->calls--; }
            else old->f->stats->abandoned++;
            old->f = 0;
        }
        if (slot < 0 && (!old || !old->f)) slot = i;
    }
    if (slot >= 0 && !records[slot]) records[slot] = calloc(1, sizeof *records[slot]);
    if (slot < 0 || !records[slot]) { f->stats->skipped++; return f->original(ctx); }
    r = records[slot];
    r->f = f;
    r->tls = ctx->tls;
    r->entry = ctx->r[13];
    r->lr = lr;
    r->in_callee = r->tail = r->lost = r->begun = 0;
    r->clean = 1;
    r->serial = ++record_serial;
    memset(r->shadow, 0, sizeof r->shadow);
    memset(r->written, 0, sizeof r->written);
    memset(r->place, 0, sizeof r->place);
    r->log.slot = r->slots;
    r->log.mask = CHECK_SLOTS - 1;
    r->log.list = r->list;
    r->log.limit = CHECK_LIMIT;
    r->log.record = r;
    watch_pointer_calls(ctx);
    run_ahead(ctx, r, 0);
    ctx->r[14] = GLUE_BACK;
    return check_run(ctx, r, f->original);
}

/* the record whose original is making the call that is about to start, if any */
static GlueRecord *calling(Context *ctx) {
    if (on_the_side(ctx)) return 0;
    GlueRecord *r = newest(ctx->tls);
    if (!r || r->in_callee) return 0;
    uint32_t lr = ctx->r[14] & ~1u;
    return (lr > r->f->start && lr <= r->f->end && ctx->r[13] <= r->entry) || (lr == GLUE_BACK && ctx->r[13] == r->entry) ? r : 0;
}
static GlueRecord *calling_directly(Context *ctx, uint32_t target) {
    GlueRecord *r = calling(ctx);
    if (r) for (const uint32_t *c = r->f->calls; *c; c++) if (*c == target) return r;
    return 0;
}
/* the original calls target: compare, run it once, and run ours on to its next call */
static uint32_t spy(Context *ctx, GlueRecord *r, uint32_t target, Code code) {
    watch_pointer_calls(ctx);
    compare(ctx, r, 0, target);
    r->in_callee = r->begun = 1;
    r->link = ctx->r[14];
    r->call_sp = ctx->r[13];
    r->tail = r->link == GLUE_BACK;
    ctx->r[14] = GLUE_BACK;
    if (should_stop(ctx, r->f->stats->name, ctx->r[15])) ctx->budget = 0;
    uint32_t serial = r->serial, went = code(ctx);
    if (went != GLUE_BACK || !r->f || r->serial != serial || ctx->r[13] != r->call_sp) return went;
    r->in_callee = 0;
    run_ahead(ctx, r, r->at);
    if (r->tail) return went;
    RETURN_TO(r->link);
}
static uint32_t spy_pointer_call(Context *ctx) {
    uint32_t target = ctx->r[15] | ctx->thumb;
    return spy(ctx, newest(ctx->tls), target, main_host->lookup(ctx, target));
}
static Code spy_lookup(Context *ctx, uint32_t address) {
    Code code = main_host->lookup(ctx, address);
    GlueRecord *r = code ? calling(ctx) : 0;
    /* a return, or going on after a stop, inside the function: no call, though lr may still look like one */
    if (r && (address & ~1u) > r->f->start && (address & ~1u) < r->f->end) return code;
    return r && r->f->indirect ? spy_pointer_call : code;
}

/* FUSIONS_OVERRIDE_WATCH=address,address,... (hex, up to 8): print when one of these guest words is seen to have changed,
 * looked at whenever one of our functions starts or goes on after a call */
static void watch(Context *ctx, const char *where, const char *name, int at) {
    static int count = -1, lines;
    static uint32_t address[8], old[8];
    if (count < 0) {
        const char *list = getenv("FUSIONS_OVERRIDE_WATCH");
        for (count = 0; list && *list && count < 8; count++) {
            address[count] = (uint32_t)strtoul(list, (char **)&list, 16);
            if (*list == ',') list++;
        }
    }
    for (int i = 0; i < count; i++) {
        uint32_t now = mem_read32(ctx, address[i]);
        if (now == old[i] || lines >= 400) continue;
        lines++;
        fprintf(stderr, "glue: watch %08X: %08X -> %08X, seen at %s of %s (%d), thread %08X sp %08X lr %08X\n", address[i], old[i], now,
                where, name, at, ctx->tls, ctx->r[13], ctx->r[14]);
        old[i] = now;
    }
}

static uint32_t calls_enter(Context *ctx, const GlueFunction *f) {
    if (glue_mode < 0) { glue_start(); ours_range(); }
    watch(ctx, "start", f->stats->name, 0);
    f->stats->calls++;
    if (glue_mode == GLUE_ORIGINAL) {
        if (should_stop(ctx, f->stats->name, 0)) ctx->budget = 0; /* control: does the game itself survive stops at odd moments? */
        return f->original(ctx);
    }
    return glue_mode == GLUE_OURS ? ours_enter(ctx, f) : check_enter(ctx, f);
}

RECOMP_OVERRIDE(0x00302664) {
    uint32_t went;
    STACK_CHECK();
    if (glue_mode == GLUE_OURS && ours_back(ctx, &went)) return went;
    if (glue_mode >= GLUE_CHECK) {
        if (on_the_side(ctx)) { /* make the host give up trying this loop on the side */
            ctx->exit = EXIT_BUDGET;
            return RECOMP_STOPPED;
        }
        if (ctx->budget > 0) ctx->budget--; /* the host gives up on code that uses no time */
        return check_back(ctx);
    }
    return RECOMP_ORIGINAL(0x00302664)(ctx);
}

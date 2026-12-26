/* Mod: holding START in a battle makes everything in it run faster (user, 2026-12-25: "holding start speeds all the animations").
 * The game's main loop (0x103FB4) calls two functions in turn: 0x104774 updates everything once, 0x1044F0 draws it. While START is held
 * the update runs a few times before each picture. Nothing is left out, so whatever waits for an animation to end just waits less.
 *
 * It isn't called from here: this sends the game to 0x104774 with 0x1044F0 as the place to come back to, which leads here again, until
 * there were enough updates. So the port can stop in the middle of an update as it always can.
 *
 * FUSIONS_OVERRIDE=original keeps the mod out. All addresses are v2.2.0's. README.md says how they were found. */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum {
    UPDATE = 0x104774,              /* always gives 1, so its answer needs no keeping */
    DRAW = 0x1044F0,
    FIGHTERS = 0x6FBD28,            /* the fighters of a battle, 0 outside one */
    PAD_OBJECT = 0x6FEC3C,          /* 0x10A2E0 */
    PAD_STATUS = 0x54,              /* nn::hid::CTR::PadStatus or 0, the first word is what is held */
    START = 1 << 3,
    NETWORK = 0x6FE838,             /* 0x108404: a multiplayer game is on when the bytes +0 and +3 are both set */
};
enum {
    HELD_FIRST = 8,                 /* updates START has to be held for: a short press is the game's own skip of an attack */
    SPEED = 4,                      /* updates a picture */
};

int fusions_feature_off(const char *name); /* mods/features */
static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known && !fusions_feature_off("battle_speed");
}

/* for skip_cutscene.c too: it asks nothing during a battle */
int fusions_battle_on(Context *ctx) { return mem_read32(ctx, FIGHTERS) != 0; }

#ifdef FUSIONS_CONSOLE
/* A real 3DS may not manage that many updates in the time of a picture. Then it does fewer, but always one more than usual. */
enum { TICKS_A_PICTURE = 268111856 / 30, TICKS_FOR_UPDATES = TICKS_A_PICTURE * 3 / 4 };
static uint32_t ticks(void) {
    register uint32_t low __asm__("r0");
    __asm__ volatile("svc 0x28" : "=r"(low) : : "r1", "r2", "r3", "r12", "cc", "memory"); /* GetSystemTick */
    return low;
}
#endif

RECOMP_OVERRIDE(0x001044F0) {
    static int held, updates;       /* updates START was held for; updates done since the last picture */
    static uint32_t back;           /* where the main loop wants the drawing to come back to */
    if (!updates) back = ctx->r[14];
#ifdef FUSIONS_CONSOLE
    static uint32_t begin;
    if (!updates) begin = ticks();
#endif
    uint32_t object = mem_read32(ctx, PAD_OBJECT), pad = object ? mem_read32(ctx, object + PAD_STATUS) : 0;
    int fast = enabled() && fusions_battle_on(ctx) && pad && mem_read32(ctx, pad) & START
        && !(mem_read8(ctx, NETWORK) && mem_read8(ctx, NETWORK + 3));
    held = fast ? held + 1 : 0;
    updates++;
    if (held > HELD_FIRST && updates < SPEED
#ifdef FUSIONS_CONSOLE
        && (updates < 2 || ticks() - begin < TICKS_FOR_UPDATES)
#endif
    ) {
        ctx->r[14] = DRAW;
        RETURN_TO(UPDATE);
    }
    updates = 0;
    ctx->r[14] = back;
    TAIL_CALL(RECOMP_ORIGINAL(0x001044F0));
}

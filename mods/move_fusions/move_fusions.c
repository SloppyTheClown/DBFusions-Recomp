/* Mod: more pairs of special moves that make a third one in an EX fusion (mod.json item "move_fusion", loader/move_fusions.rs).
 * The pairs themselves are rows of the game's table. Two things need code, both where the game puts together what somebody can learn
 * (0x410DB4, which asks 0x58AFEC for every two moves that a fused character's parents can learn):
 *   - its list has room for 36 moves and no check. The game's own tables fill up to 32, so with more pairs it would write behind the object
 *   - in a battle with others "Mimicry" picks a move by that list, and each game has to pick the same one. There the game's own pairs count,
 *     whatever mods the players have. The game keeps the last list as long as the same character is asked for (0x411220), so one from before
 *     the battle is thrown away
 * What didn't fit into the list can still be taught: mods/learned_moves looks at the pairs itself.
 *
 * The loader says in FUSIONS_MIXED what the game itself makes of the pairs that mods changed: "one,other,result;..." in hex, 0 for nothing.
 * FUSIONS_OVERRIDE=original keeps the mod out. All addresses are v2.2.0's. Notes: README.md. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

#define ASKED_FOR_LIST 0x004110DCu  /* where 0x410DB4 goes on after it asked; it has the learn object in r6 */
#define NOBODY 0xFFFFFFFFu
#define NETWORK 0x006FE838u         /* 0x108404: a multiplayer game is on when the bytes +0 and +3 are both set */
enum {
    LIST_OF = 0x30, LIST_COUNT = 0x40, LIST_ROOM = 36, /* the object is 0x164 bytes (0x429598), its list is at +0x44, 8 bytes for each move */
    MOST_CHANGED = 512,             /* as in loader/move_fusions.rs */
};

static struct { uint32_t one, other, result; } changed[MOST_CHANGED];
static int changed_count;

static int enabled(void) {
    static int on = -1;
    if (on < 0) {
        const char *which = getenv("FUSIONS_OVERRIDE");
        on = !(which && !strcmp(which, "original"));
    }
    return on;
}

static void read_changed(void) {
    static int read;
    if (read) return;
    read = 1;
    const char *at = getenv("FUSIONS_MIXED");
    while (at && *at && changed_count < MOST_CHANGED) {
        unsigned one, other, result;
        if (sscanf(at, "%x,%x,%x", &one, &other, &result) != 3) break;
        changed[changed_count].one = one;
        changed[changed_count].other = other;
        changed[changed_count++].result = result;
        at = strchr(at, ';');
        if (at) at++;
    }
}

static int with_others(Context *ctx) { return mem_read8(ctx, NETWORK) && mem_read8(ctx, NETWORK + 3); }

/* r0 the learn object, r1 a character: makes the list, unless it is the one of this character already */
RECOMP_OVERRIDE(0x00411220) {
    static int was_with_others;
    int now = with_others(ctx);
    if (enabled() && now != was_with_others) {
        was_with_others = now;
        mem_write32(ctx, ctx->r[0] + LIST_OF, NOBODY);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00411220));
}

/* r0 the pairs, r1 and r2 two moves; returns what they make, or 0 */
RECOMP_OVERRIDE(0x0058AFEC) {
    if (enabled() && ctx->r[14] == ASKED_FOR_LIST) {
        if (mem_read32(ctx, ctx->r[6] + LIST_COUNT) >= LIST_ROOM) {
            ctx->r[0] = 0;
            RETURN_TO(ctx->r[14]);
        }
        if (with_others(ctx)) {
            read_changed();
            uint32_t one = ctx->r[1], other = ctx->r[2];
            for (int i = 0; i < changed_count; i++)
                if ((changed[i].one == one && changed[i].other == other) || (changed[i].one == other && changed[i].other == one)) {
                    ctx->r[0] = changed[i].result;
                    RETURN_TO(ctx->r[14]);
                }
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0058AFEC));
}

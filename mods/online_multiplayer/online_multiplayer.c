/* "Online Multiplayer" in the Multiplayer room goes to other players over our own connection.
 *
 * The game knows two ways to other players: the console's wireless ("Local Multiplayer") and Nintendo's servers, which closed in 2024. Only
 * the wireless works in this port, over rooms and the relay (runtime/online.rs, console/online.c), so the other choice was "Unable to establish a
 * connection." (user, 2026-12-30). It takes the local one's way now: the same pages, and the search for a player begins by itself.
 * Rankings and Ziku-kan Quests, the choice 0 in the ship's room, stay as they are: nothing answers them.
 *
 * FUSIONS_OVERRIDE=original keeps the mod out. All addresses are v2.2.0's, README.md has more. */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { BY_WIRELESS = 1, BY_SERVER = 2 };    /* 0x5047D0's r1, from the table 0x5E39DA by the choice: 2, 1, 2. For 2 it asks for the internet first */
enum { LOCAL = 1, ONLINE = 2 };             /* the choices, as in the table of their help texts 0x5E3A38 */
enum { ROOM_CHOICE = 0x4860 };              /* the room's page keeps it (0x392830) and opens the choice's page with it (0x392A48) */

#ifdef FUSIONS_CONSOLE
/* On the 3DS "Local Multiplayer" is the console's own wireless when "Play online" is off; this choice is the internet in any case. */
extern int online_chosen;                   /* console/wireless.c */
#endif

static uint32_t room;                       /* the page whose button is pressed right now */

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known;
}

/* what the buttons of the Multiplayer room do */
RECOMP_OVERRIDE(0x0039261C) {
    room = ctx->r[0];
    TAIL_CALL(RECOMP_ORIGINAL(0x0039261C));
}

/* begins to connect: r0 the game's session, r1 which way */
RECOMP_OVERRIDE(0x005047D0) {
#ifdef FUSIONS_CONSOLE
    if (room) online_chosen = mem_read32(ctx, room + ROOM_CHOICE) == ONLINE;
#endif
    if (enabled() && room && ctx->r[1] == BY_SERVER && mem_read32(ctx, room + ROOM_CHOICE) == ONLINE) {
        mem_write32(ctx, room + ROOM_CHOICE, LOCAL);
        ctx->r[1] = BY_WIRELESS;
    }
    room = 0;
    TAIL_CALL(RECOMP_ORIGINAL(0x005047D0));
}

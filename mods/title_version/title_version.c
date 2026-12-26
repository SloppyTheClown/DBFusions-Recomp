/* Mod: the title screen's version says that this is the port and which one: "Ver.2.2.0-Recompiled-v0.1.0-alpha".
 *
 * The game writes "Ver.2.2.0" into the pane "Text_version" with the function that writes every text. This gives that function a longer
 * text for that pane, and makes the pane wide enough for it. Addresses and offsets are v2.2.0's, README.md says more.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum {
    PANE_NAME = 0x18,
    PANE_X = 0x68, PANE_WIDTH = 0x70, PANE_SCALE_X = 0x78, PANE_SCALE_Y = 0x7C, /* floats */
    TEXT_LETTERS = 0x33C,       /* 0x200 wide letters; a text that is already there isn't copied (0x156434) */
    TEXT_ALIGNMENT = 0x740, TO_THE_RIGHT = 0x102, /* and in the middle up and down (mods/character_numbers) */
    MOST_LETTERS = 64,
};
#ifdef FUSIONS_CONSOLE /* built for a real 3DS (console/README.md), where nothing is recompiled */
#define PORT_NAME "-Modded"
#else
#define PORT_NAME "-Recompiled"
#endif
#define SMALLER 0.62f
#define FIRST_WIDTH 100.0f
#define LETTER_WIDTH 8.24f          /* 272 for the 33 letters of "Ver.2.2.0-Recompiled-v0.1.0-alpha" */

static char port_version[40]; /* "0.1.0-alpha", empty in tests without the port's window */

/* for the port, before the game runs */
void fusions_version_set(const char *text) {
    size_t length = strcspn(text, "\r\n");
    if (length >= sizeof port_version) length = sizeof port_version - 1;
    memcpy(port_version, text, length);
    port_version[length] = 0;
}

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known;
}

static void write_float(Context *ctx, uint32_t at, float value) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof bits);
    mem_write32(ctx, at, bits);
}

static int starts_with(Context *ctx, uint32_t at, unsigned size, const char *text, unsigned length) {
    for (unsigned i = 0; i < length; i++)
        if ((size == 1 ? mem_read8(ctx, at + i) : mem_read16(ctx, at + 2 * i)) != (uint8_t)text[i]) return 0;
    return 1;
}

/* writes a text: r0 the pane, r1 the letters */
RECOMP_OVERRIDE(0x00156410) {
    static const char NAME[] = "Text_version", BEGINNING[] = "Ver.", OURS[] = PORT_NAME;
    uint32_t pane = ctx->r[0], text = ctx->r[1], letters = pane + TEXT_LETTERS;
    if (enabled() && pane && text && text != letters && starts_with(ctx, pane + PANE_NAME, 1, NAME, sizeof NAME)
        && starts_with(ctx, text, 2, BEGINNING, sizeof BEGINNING - 1)) {
        unsigned count = 0;
        for (uint32_t letter; count < MOST_LETTERS && (letter = mem_read16(ctx, text + 2 * count)); count++) mem_write16(ctx, letters + 2 * count, letter);
        for (const char *c = OURS; *c; c++) mem_write16(ctx, letters + 2 * count++, (uint8_t)*c);
        if (port_version[0]) {
            mem_write16(ctx, letters + 2 * count++, '-');
            mem_write16(ctx, letters + 2 * count++, 'v');
            for (const char *c = port_version; *c; c++) mem_write16(ctx, letters + 2 * count++, (uint8_t)*c);
        }
        mem_write16(ctx, letters + 2 * count, 0);
        ctx->r[1] = letters;
        /* The game's text ends 5 before the screen's edge, 195 from the middle. Writing a text gives the pane the text's width and, with this
         * alignment, moves it so that its right end stays, without looking at the scale: the last part makes up for that. */
        write_float(ctx, pane + PANE_WIDTH, FIRST_WIDTH);
        write_float(ctx, pane + PANE_X, 195 - FIRST_WIDTH / 2 + count * LETTER_WIDTH / 2 * (1 - SMALLER));
        write_float(ctx, pane + PANE_SCALE_X, SMALLER);
        write_float(ctx, pane + PANE_SCALE_Y, SMALLER);
        mem_write32(ctx, pane + TEXT_ALIGNMENT, TO_THE_RIGHT);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00156410));
}

/* The game starts at its title screen. The makers' logos and the opening movie play when the title is left alone for a while, then the
 * title comes back; the game itself plays both at the start and only the movie later.
 *
 * FUSIONS_OVERRIDE=original or FUSIONS_TITLE_FIRST=0 keeps the mod out. All addresses are v2.2.0's, README.md has more. */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

/* the game's scene numbers, from the table of 0x4F7090 which makes them. The logos of the start are a page of the boot scene; the scene
 * LOGOS shows another page and then the same logos, and stays there. The game was never seen opening it. The versions without the update have
 * other numbers, two of them no scene LOGOS (0 there, only the movie plays then): versions/offsets.tsv */
enum { SCENE_BOOT = 0x19, SCENE_LOGOS = 0x1F, SCENE_BLACK = 0x21, SCENE_MOVIE = 0x22, SCENE_TITLE = 0x23 };
#define LOGOS_PAGE 0x7AE797C4u
#define BEFORE_LOGOS_PAGE 0xC4A9548Du
enum {
    SCENE_MANAGER = 0x6FD868,           /* pointer to it. Menus are of the same class, their pages come through 0x13C800 too */
    /* what comes after the boot scene: a black picture, the movie. 0x4F69A0 asks for this list again and again until its first scene is on
     * top, so the first one has to be exchanged in here; another scene made in its place got the next one on top of itself */
    FIRST_SCENES = 0x6FD880,
    GO_TO_SCENE = 0x502130,             /* r0 this scene, r1 number, r2 0, r3 1 */
    BUTTONS = 0x6FEC3C,                 /* pointer; the movie's step (0x4F9DA8) looks at bit 0 of +0x10 to end early */
    BUTTONS_PRESSED = 0x10,
    BUTTON_A = 1, BUTTON_START = 0x40,  /* the game's own numbers, not the console's (START is 8 there); seen in the running game 2026-12-26 */

    MENU_FIRST_PAGE = 0x44C,            /* hash */
    MENU_DONE = 0x1000,                 /* whoever opened the menu closes it then */
    LOGOS_STEP = 0xF4,                  /* 1 waits for the light, 2 the page before, 3 and 4 the logos, 5, 6 and 0 nothing more */
    STEP_LOGOS_SEEN = 5, STEP_NONE = 7, /* from 7 on the scene does nothing */

    /* the page with the logos, in its own step 0x3F19A0. 1 begins a logo, 2 and 3 it comes, 4 and 5 it is there, 6 and 7 it goes, 8 the next
     * one or the end. A press only ends the coming or the staying; from 7 on with a press it goes to 8 at once */
    LOGO_STEP = 0x13A, LOGO_PRESSED = 0x140,
    LOGO_COMES = 2, LOGO_GOES = 7,
};

static int last_scene;                  /* made before this one */

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE"), *mine = getenv("FUSIONS_TITLE_FIRST");
        known = !(code && !strcmp(code, "original")) && !(mine && !strcmp(mine, "0"));
    }
    return known;
}

/* a stack makes its entry r1 and notes the number */
RECOMP_OVERRIDE(0x0013C800) {
    if (enabled() && ctx->r[0] == mem_read32(ctx, SCENE_MANAGER)) {
        if (ctx->r[1] == SCENE_BOOT && mem_read32(ctx, FIRST_SCENES) == SCENE_BLACK) mem_write32(ctx, FIRST_SCENES, SCENE_TITLE);
        if (SCENE_LOGOS && last_scene == SCENE_TITLE && ctx->r[1] == SCENE_MOVIE) ctx->r[1] = SCENE_LOGOS;
        last_scene = ctx->r[1];
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0013C800));
}

/* skip_notifications.c calls this before each update of a menu (0x370E50 can only be replaced once): the logos of the start are over at
 * once, and so is the page in front of the others. Loading or making the save data is before that */
void fusions_title_first_menu(Context *ctx, uint32_t menu) {
    if (!enabled()) return;
    uint32_t page = mem_read32(ctx, menu + MENU_FIRST_PAGE);
    if ((last_scene == SCENE_BOOT && page == LOGOS_PAGE) || (last_scene == SCENE_LOGOS && page == BEFORE_LOGOS_PAGE)) mem_write8(ctx, menu + MENU_DONE, 1);
}

/* the step of the logos' page: A goes to the next one, after the last one the page ends and the movie comes (user, 2026-12-26) */
RECOMP_OVERRIDE(0x003F19A0) {
    uint32_t page = ctx->r[0], buttons = mem_read32(ctx, BUTTONS), step = mem_read8(ctx, page + LOGO_STEP);
    if (enabled() && buttons) {
        int pressed = mem_read32(ctx, buttons + BUTTONS_PRESSED) & BUTTON_A && step >= LOGO_COMES && step <= LOGO_GOES;
        if (pressed) mem_write8(ctx, page + LOGO_STEP, LOGO_GOES);
        mem_write8(ctx, page + LOGO_PRESSED, (uint8_t)(pressed != 0));
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003F19A0));
}

/* the step of the scene LOGOS: after them the movie, which goes back to the title by itself. START: the title at once */
RECOMP_OVERRIDE(0x004FE63C) {
    uint32_t scene = ctx->r[0], step = mem_read8(ctx, scene + LOGOS_STEP), buttons = mem_read32(ctx, BUTTONS);
    if (SCENE_LOGOS && enabled() && step != STEP_NONE) {
        int pressed = buttons && (mem_read32(ctx, buttons + BUTTONS_PRESSED) & BUTTON_START), seen = !step || step >= STEP_LOGOS_SEEN;
        if (seen || pressed) {
            mem_write8(ctx, scene + LOGOS_STEP, STEP_NONE);
            ctx->r[1] = pressed ? SCENE_TITLE : SCENE_MOVIE;
            ctx->r[2] = 0;
            ctx->r[3] = 1;
            RETURN_TO(GO_TO_SCENE);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x004FE63C));
}

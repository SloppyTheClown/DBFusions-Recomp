/* Mod: no frames from a wrong place when the battle's camera changes. The game has these two on the console too (seen 2026-12-24
 * with its own code alone; user: "the screen flickers with some other render"):
 *   - Back from the choice of a target to a fighter's commands the camera glides from above the field to in front of the fighter, through
 *     the fighter and around its own axis. The last picture of the glide is a crooked close-up. Glides that turn around are cut now.
 *   - After the animation of a transformation or a finisher its things are away one frame before the battle's camera is back, so the
 *     field was seen from where the animation's camera had been.
 *   - After the animation of a transformation the fighter is gone for half a second, until its new look is loaded, and pops into the empty
 *     field. The animation ends in a flash; that stays until the fighter is back, and fades then (user, 2026-12-25).
 *
 * FUSIONS_OVERRIDE=original keeps the mod out, FUSIONS_CAMERA_LOG=1 writes up to LOG_LIMIT lines of what it does to stderr.
 * All addresses are v2.2.0's. README.md says how they were found. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 100 };

/* the battle's camera, r0 of 0x4F08D0 */
enum {
    BATTLE_CAMERA = 0x164,          /* a camera as below */
    BATTLE_CAMERA_MODE = 0xA99,     /* u8, */
    MODE_VIEW = 3,                  /* one of the views in a table (0x4ED9BC): commands, targets, the order of turns */
    VIEW = 0xE24, VIEW_BEFORE = 0xE25, /* u8, different when a new one was just asked for */
    GLIDE_LOOK = 0xB50, GLIDE_EYE = 0xB80, /* places on their way: now, from, to (3 floats each), frames gone, frames in all */
    GLIDE_ANGLE = 0xB08,            /* the same with one float each; two more of these are */
    GLIDE_REST = 0xEF4, GLIDE_REST_SIZE = 0x18, GLIDE_REST_COUNT = 2,
};
enum { PLACE_FROM = 0x0C, PLACE_TO = 0x18, PLACE_GONE = 0x24, PLACE_FRAMES = 0x28 };
enum { NUMBER_GONE = 0x0C, NUMBER_FRAMES = 0x10 };
/* any camera; the one the top screen is drawn with is a copy, at *(0x7737C0 + 0x14) */
enum { CAMERA_EYE = 0x204, CAMERA_LOOK = 0x210, CAMERA_SIZE = 0x2B4 };
#define SHOWN_CAMERA 0x007737D4u
/* an animation (a scene with its own cameras) that goes away, r0 of 0x51EA5C: it does something only with this bit */
enum {
    SCENE_STATE = 0x1F0, SCENE_LOADED = 0x10,
    SCENE_CAMERAS = 0x10C, SCENE_CAMERA_COUNT = 0x1E0, SCENE_CAMERA_SIZE = 0x16C, /* an array and its u8 of a length, */
    SCENE_CAMERA = 0x14C,           /* and where in each the camera is (0x55D190) */
    SCENE_MOST_CAMERAS = 32,
};
/* The step of a battle that gives a fighter its new look, `StExSkillStepModelChange`: started by 0x4DEA2C, updated by 0x4DEBA4 until the look is
 * there (found with the transformations, 2026-12-20). For how many pictures it counts as running after its last update, for how many the flash
 * lasts at most (it waits for a file), and for how many it fades. 30 pictures are a second. */
enum { CHANGE_PICTURES = 2, FLASH_MOST = 90, FLASH_FADES = 9 };
/* pictures after which the battle's camera counts as gone */
enum { BATTLE_PICTURES = 3 };

static struct {
    uint32_t battle;                /* the battle's camera, */
    int pictures;                   /* and for how many more pictures it counts as there */
    int without_fighters;           /* the next picture is the first one after an animation, or after a cut */
    int changes;                    /* pictures left in which a fighter counts as getting its new look */
    int flash;                      /* pictures left of the flash, it fades in the last FLASH_FADES */
    unsigned lines;
} camera;

static int enabled(void) {
    static int on = -1;
    if (on < 0) {
        const char *which = getenv("FUSIONS_OVERRIDE");
        on = !(which && !strcmp(which, "original"));
    }
    return on;
}

#define LOG(...) do { \
    static int logged = -1; \
    if (logged < 0) logged = getenv("FUSIONS_CAMERA_LOG") != NULL; \
    if (logged && camera.lines < LOG_LIMIT) { camera.lines++; fprintf(stderr, "battle camera: " __VA_ARGS__); fflush(stderr); } \
} while (0)

static float read_float(Context *ctx, uint32_t at) {
    uint32_t bits = mem_read32(ctx, at);
    float value;
    memcpy(&value, &bits, sizeof value);
    return value;
}

/* does the camera look the other way at the end of its glide than at its start */
static int turns_around(Context *ctx, uint32_t battle) {
    float same = 0;
    for (int i = 0; i < 12; i += 4) {
        float from = read_float(ctx, battle + GLIDE_LOOK + PLACE_FROM + i) - read_float(ctx, battle + GLIDE_EYE + PLACE_FROM + i);
        float to = read_float(ctx, battle + GLIDE_LOOK + PLACE_TO + i) - read_float(ctx, battle + GLIDE_EYE + PLACE_TO + i);
        same += from * to;
    }
    return same < 0;
}

static int glides(Context *ctx, uint32_t glide, uint32_t gone, uint32_t frames) {
    return read_float(ctx, glide + gone) < read_float(ctx, glide + frames);
}

/* the glide's next step is its last one */
static void end_glide(Context *ctx, uint32_t glide, uint32_t gone, uint32_t frames) {
    if (glides(ctx, glide, gone, frames)) mem_write32(ctx, glide + gone, mem_read32(ctx, glide + frames));
}

static int turning_glide(Context *ctx, uint32_t battle) {
    return mem_read8(ctx, battle + BATTLE_CAMERA_MODE) == MODE_VIEW && mem_read8(ctx, battle + VIEW) == mem_read8(ctx, battle + VIEW_BEFORE)
        && glides(ctx, battle + GLIDE_EYE, PLACE_GONE, PLACE_FRAMES) && glides(ctx, battle + GLIDE_LOOK, PLACE_GONE, PLACE_FRAMES)
        && turns_around(ctx, battle);
}

static void show_battle_camera(Context *ctx, uint32_t shown, uint32_t battle) {
    for (uint32_t i = 0; i < CAMERA_SIZE; i += 4) mem_write32(ctx, shown + i, mem_read32(ctx, battle + BATTLE_CAMERA + i));
}

static int same_eye(Context *ctx, uint32_t one, uint32_t other) {
    int same = 1;
    for (int k = 0; same && k < 12; k += 4) same = mem_read32(ctx, one + CAMERA_EYE + k) == mem_read32(ctx, other + CAMERA_EYE + k);
    return same;
}

/* ---- the battle camera's step, once a game update ----
 *
 * The step in which another view is asked for only sets the glide up, the next one moves the camera, and the top screen gets its copy one step
 * later again. With the cut in the second step two pictures still had the old place, with nobody there: the fighters are away at once (user,
 * 2026-12-24, "after a transformation the camera transfer still isn't instant"). So when a glide that turns around was just set up, the
 * step is done a second time, to the glide's end, and the top screen gets the camera right away.
 *
 * What we need between the calls is in a frame on the game's stack, because the host can stop the game anywhere in them and go on without us.
 * The calls return to this function's own address, so a stop at its first instruction looks like the return; r12 has a mark until then
 * (one_screen.c has more about both). */
#define STEP 0x004F08D0u
#define STEP_MAGIC 0x62636D73u
#define NOT_BEGUN 0x6E6F7422u
enum { FRAME_MAGIC = 0x00, FRAME_ENTRY = 0x04, FRAME_RETURN = 0x08, FRAME_BATTLE = 0x0C, FRAME_AGAIN = 0x10, FRAME_SIZE = 0x18 };

static int has_frame(Context *ctx) {
    uint32_t sp = ctx->r[13];
    return mem_read32(ctx, sp + FRAME_MAGIC) == STEP_MAGIC && mem_read32(ctx, sp + FRAME_ENTRY) == sp + FRAME_SIZE;
}

static uint32_t leave_step(Context *ctx) {
    uint32_t sp = ctx->r[13];
    mem_write32(ctx, sp + FRAME_MAGIC, 0);
    ctx->r[14] = mem_read32(ctx, sp + FRAME_RETURN);
    ctx->r[13] = sp + FRAME_SIZE;
    RETURN_TO(ctx->r[14]);
}

RECOMP_OVERRIDE(0x004F08D0) {
    int stopped_at_start = 0;
    if (has_frame(ctx)) stopped_at_start = ctx->r[12] == NOT_BEGUN && ctx->r[14] == STEP;
    else {
        uint32_t battle = ctx->r[0], entry = ctx->r[13], sp = entry - FRAME_SIZE;
        camera.battle = battle;
        camera.pictures = BATTLE_PICTURES;
        if (!enabled() || mem_read8(ctx, battle + BATTLE_CAMERA_MODE) != MODE_VIEW || mem_read8(ctx, battle + VIEW) == mem_read8(ctx, battle + VIEW_BEFORE))
            TAIL_CALL(RECOMP_ORIGINAL(0x004F08D0));
        mem_write32(ctx, sp + FRAME_MAGIC, STEP_MAGIC);
        mem_write32(ctx, sp + FRAME_ENTRY, entry);
        mem_write32(ctx, sp + FRAME_RETURN, ctx->r[14]);
        mem_write32(ctx, sp + FRAME_BATTLE, battle);
        mem_write32(ctx, sp + FRAME_AGAIN, 0);
        ctx->r[13] = sp;
        stopped_at_start = 1;
    }
    for (;;) {
        uint32_t sp = ctx->r[13], battle = mem_read32(ctx, sp + FRAME_BATTLE), shown = mem_read32(ctx, SHOWN_CAMERA);
        if (!stopped_at_start) {
            if (mem_read32(ctx, sp + FRAME_AGAIN)) {
                if (mem_read32(ctx, sp + FRAME_AGAIN) == shown) {
                    show_battle_camera(ctx, shown, battle);
                    camera.without_fighters = 1; /* the one it goes to is put in front of the camera a picture later, now it stands in it */
                }
                return leave_step(ctx);
            }
            if (!turning_glide(ctx, battle)) return leave_step(ctx);
            LOG("cut to view %d\n", mem_read8(ctx, battle + VIEW));
            /* an animation may have the top screen for itself */
            mem_write32(ctx, sp + FRAME_AGAIN, shown && same_eye(ctx, shown, battle + BATTLE_CAMERA) ? shown : 1);
            end_glide(ctx, battle + GLIDE_EYE, PLACE_GONE, PLACE_FRAMES);
            end_glide(ctx, battle + GLIDE_LOOK, PLACE_GONE, PLACE_FRAMES);
            end_glide(ctx, battle + GLIDE_ANGLE, NUMBER_GONE, NUMBER_FRAMES);
            for (int i = 0; i < GLIDE_REST_COUNT; i++) end_glide(ctx, battle + GLIDE_REST + GLIDE_REST_SIZE * i, NUMBER_GONE, NUMBER_FRAMES);
        }
        stopped_at_start = 0;
        ctx->r[0] = battle;
        ctx->r[12] = NOT_BEGUN;
        ctx->r[14] = STEP;
        ctx->r[15] = STEP;
        ctx->thumb = 0;
        uint32_t went_to = RECOMP_ORIGINAL(0x004F08D0)(ctx);
        if (went_to != STEP) return went_to; /* stopped, or the rest ran already */
    }
}

static int is_shown(Context *ctx, uint32_t shown, uint32_t scene) {
    uint32_t cameras = mem_read32(ctx, scene + SCENE_CAMERAS), count = mem_read8(ctx, scene + SCENE_CAMERA_COUNT);
    for (uint32_t i = 0; cameras && i < count && i < SCENE_MOST_CAMERAS; i++) {
        uint32_t own = mem_read32(ctx, cameras + SCENE_CAMERA_SIZE * i + SCENE_CAMERA);
        if (own && same_eye(ctx, own, shown)) return 1;
    }
    return 0;
}

/* Takes an animation away. The step after this one gives the top screen the battle's camera, this one's picture would still have the
 * animation's. Not at the drawing: the field works out where it is seen from before that (tried, only the fighters were in place). */
RECOMP_OVERRIDE(0x0051EA5C) {
    uint32_t scene = ctx->r[0], shown = mem_read32(ctx, SHOWN_CAMERA);
    if (enabled() && shown && camera.pictures > 0 && (mem_read16(ctx, scene + SCENE_STATE) & SCENE_LOADED) && is_shown(ctx, shown, scene)) {
        LOG("back from an animation\n");
        show_battle_camera(ctx, shown, camera.battle);
        camera.without_fighters = 1;
        if (camera.changes > 0) {
            LOG("the new look isn't there yet, flash\n");
            camera.flash = FLASH_MOST;
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0051EA5C));
}

/* The step of the new look begins, the animation runs in it */
RECOMP_OVERRIDE(0x004DEA2C) {
    if (enabled()) {
        LOG("a new look\n");
        camera.changes = CHANGE_PICTURES;
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x004DEA2C));
}

RECOMP_OVERRIDE(0x004DEBA4) {
    if (enabled()) camera.changes = CHANGE_PICTURES;
    TAIL_CALL(RECOMP_ORIGINAL(0x004DEBA4));
}

/* for one_screen.c, which draws it over everything on the top screen: how much of the picture the flash covers, 0 to 1 */
float fusions_battle_flash(void) { return camera.flash >= FLASH_FADES ? 1 : camera.flash / (float)FLASH_FADES; }

/* what the top screen draws, a list (one_screen.c has more about it) */
enum {
    DRAWER_LIST = 0x50C, LIST_FIRST = 0x04, LIST_SHOWN = 0x14, LIST_MOST_ITEMS = 20000,
    ITEM_NODE = 0x04, ITEM_NEXT = 0x08, ITEM_ORDER = 0x0C, ITEM_NEEDS = 0x14,
};
#define FIGHTER_CLASS 0x005E4ABCu
#define FIGHTER_ORDER (0x30u << 16)  /* written apart: versions/retarget.py would take it for an address */
/* needed by the fighters and missing in the list, for one picture. All lists have all 32 bits, so an item that keeps it is drawn later */
#define NOT_NOW 0x40000000u

/* Draws the top screen's scene. In the picture after an animation the one it was about stands there already, is gone in the next one and
 * comes back with an effect of its own half a second later (seen after Potential Unleashed). The others are missing during the animation
 * anyway, so in this one picture, which is dark, nobody is there. */
RECOMP_OVERRIDE(0x004F6A6C) {
    uint32_t list = mem_read32(ctx, ctx->r[0] + DRAWER_LIST), shown = list ? mem_read32(ctx, list + LIST_SHOWN) : 0;
    if (camera.pictures > 0) camera.pictures--;
    if (camera.changes > 0) camera.changes--;
    else if (camera.flash > FLASH_FADES) {
        LOG("the new look is there\n");
        camera.flash = FLASH_FADES;
    }
    if (camera.flash > 0) camera.flash--;
    if (list && camera.without_fighters) {
        uint32_t node = mem_read32(ctx, list + LIST_FIRST);
        for (int i = 0; node && i < LIST_MOST_ITEMS; i++) {
            uint32_t item = node - ITEM_NODE, order = mem_read32(ctx, item + ITEM_ORDER);
            if (order > FIGHTER_ORDER) break;
            if (order == FIGHTER_ORDER && mem_read32(ctx, item) == FIGHTER_CLASS) mem_write32(ctx, item + ITEM_NEEDS, mem_read32(ctx, item + ITEM_NEEDS) | NOT_NOW);
            node = mem_read32(ctx, item + ITEM_NEXT);
        }
        mem_write32(ctx, list + LIST_SHOWN, shown & ~NOT_NOW);
    } else if (list && shown && !(shown & NOT_NOW)) {
        mem_write32(ctx, list + LIST_SHOWN, shown | NOT_NOW);
    }
    camera.without_fighters = 0;
    TAIL_CALL(RECOMP_ORIGINAL(0x004F6A6C));
}

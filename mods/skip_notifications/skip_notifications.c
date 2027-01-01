/* Mod: skip the notifications a new save starts with (what the updates brought: feature pages, "You got a reward!", "... has
 * become your ally!"). Start during them makes the port ask, the same way as for cutscenes: skip_cutscene.c passes on what
 * the port asks and the answer. Addresses and field offsets are v2.2.0's: README.md says where
 * each was found.
 *
 * The notifications are pages of the title scene's menu, opened on top of its start page. The game hands out the rewards
 * itself, in the steps between the pages or while it opens one, so this closes whatever page is on top the way the page does
 * it, and the game's code goes through all its steps to the title screen. Nothing it gives or marks as seen gets lost.
 *
 *   FUSIONS_OVERRIDE=original         the mod stays out of the way
 *   FUSIONS_SKIP_NOTIFICATIONS=auto   skips them without asking, for tests without a window
 *   FUSIONS_SKIP_NOTIFICATIONS=<n>    the same from the n-th update of the menu on, to test a skip in the middle
 *   FUSIONS_SKIP_LOG=1                what it did, on stderr, LOG_LIMIT lines at most */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 200 };
/* shown frames the notifications count as on after the menu's last update; the game updates at 30 a second and drops some */
enum { ON_FRAMES = 8 };

/* ---- the menu, updated by 0x370E50: a stack of pages ---- */
enum {
    MENU_DEPTH = 0x508,
    MENU_PAGES = 0x448,             /* page pointer of the lowest entry */
    MENU_ENTRY_SIZE = 0x18,
    MENU_MOST_PAGES = 8,            /* the entries end where the depth is */
};

/* ---- what all pages have ---- */
enum {
    PAGE_ARGUMENT = 0x24,           /* the block whoever opened it passed */
    PAGE_STATE = 0x2C,
    PAGE_STATE_SHOWN = 2,           /* 0x3F2FC4 and the like do nothing in any other */
    PAGE_STATE_LEAVING = 3,
    PAGE_EXIT_KIND = 0x38,
    EXIT_CLOSE = 3,
    PAGE_EXIT_ANIMATION = 0x39,
    EXIT_ANIMATION_BACK = 2,        /* the one 0x3F2FC4 sets */
    PAGE_LAYOUTS = 0x3C,
    LAYOUT_COUNT = 12,
    LAYOUT_FLAGS = 0x118,
    LAYOUT_FLAGS_LEAVING = 0xD7,    /* what 0x3F2FC4 leaves of them */
};

/* the kinds of page that come up, by vtable */
enum {
    START_PAGE = 0x6DC6A8,          /* page 0xCCA336D1, the lowest one */
    START_PAGE_STEP = 0x8C,         /* 0x403568: 0 on to the title, 2 and 3 the two blocks of notifications */
    STEP_FIRST_BLOCK = 2,
    STEP_SECOND_BLOCK = 3,

    MESSAGE_PAGE = 0x6D8850,        /* page 0x3FF5896C, update 0x372C84 */
    MESSAGE_ENDING = 0x379,         /* 1: it's over, go where the argument says; 2 after that */

    ALLY_PAGE = 0x6D9A10,           /* page 0x837920D1, update 0x3A1BC8 */
    ALLY_STATE = 0x4DB8,
    ALLY_STATE_SHOW = 1,
    ALLY_STATE_NEXT = 4,
    ALLY_STATE_CHANGING = 5,        /* to the ally the index already names */
    ALLY_INDEX = 0x4DBC,
    ALLY_ARGUMENT_COUNT = 0x18,

    BANNER_PAGE = 0x6DA7A0,         /* page 0x112E6FCF, "You got a reward!", update 0x3C2B7C */
    MAXIMUM_PAGE = 0x6DAA58,        /* page 0xA0DD03DA, maximums raised; its setup 0x3C7CD4 raises them */
    REWARD_ARGUMENT_EXIT = 0x08,    /* what these two do at the end */
    REWARD_EXIT_CLOSE = 0,
};

/* ---- the counters in the save, 0x4F33FC adds to them ---- */
enum {
    GAME_POINTER = 0x6FCDF4,
    GAME_SAVE = 0x4988,
    SAVE_COUNTERS = 0x327C,
    COUNTER_ALLIES = 17,            /* the ally page adds 1 for each it shows */
    COUNTER_MOST = 999999999,
    COUNTER_WATCHER_POINTER = 0x6FD80C,
    WATCHER_CHANGED = 0x325,
};

static struct {
    int on;             /* frames left in which the notifications count as on */
    int skipping;
    int until_auto;     /* tests only: updates left before they get skipped, -1 for never */
    unsigned lines;
} notes = { 0, 0, -1, 0 };

int fusions_feature_off(const char *name); /* mods/features */
static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE"), *wanted = getenv("FUSIONS_SKIP_NOTIFICATIONS");
        known = !(code && !strcmp(code, "original"));
        if (wanted) notes.until_auto = atoi(wanted); /* 0 for "auto" */
    }
    return known && !fusions_feature_off("skip_notifications");
}

#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_SKIP_LOG") != 0; \
    if (wanted && notes.lines < LOG_LIMIT) { notes.lines++; fprintf(stderr, "skip: " __VA_ARGS__); fflush(stderr); } \
} while (0)

/* for skip_cutscene.c, once a shown frame: are notifications on that nobody asked to skip yet */
int fusions_notifications_frame(void) {
    int on = notes.on > 0;
    if (on) notes.on--;
    else notes.skipping = 0;
    return on && !notes.skipping;
}

/* for skip_cutscene.c, when the player said yes */
void fusions_notifications_skip(void) {
    LOG("notifications, asked to\n");
    notes.skipping = 1;
}

/* for src/main.rs, once a shown frame: the port runs as fast as it can while pages close, each one's way in and out takes the
 * game 2/3 of a second */
int fusions_notifications_hurry(void) {
    return notes.skipping;
}

/* what 0x3F2FC4 does, the page's way to close itself */
static void close_page(Context *ctx, uint32_t page) {
    mem_write8(ctx, page + PAGE_STATE, PAGE_STATE_LEAVING);
    mem_write8(ctx, page + PAGE_EXIT_ANIMATION, EXIT_ANIMATION_BACK);
    mem_write8(ctx, page + PAGE_EXIT_KIND, EXIT_CLOSE);
    for (uint32_t i = 0; i < LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, page + PAGE_LAYOUTS + i * 4);
        if (layout) mem_write8(ctx, layout + LAYOUT_FLAGS, mem_read8(ctx, layout + LAYOUT_FLAGS) & LAYOUT_FLAGS_LEAVING);
    }
}

/* what 0x4F33FC(COUNTER_ALLIES, more) does */
static void count_allies(Context *ctx, uint32_t more) {
    uint32_t counter = mem_read32(ctx, mem_read32(ctx, GAME_POINTER) + GAME_SAVE) + SAVE_COUNTERS + COUNTER_ALLIES * 4;
    uint32_t watcher = mem_read32(ctx, COUNTER_WATCHER_POINTER), count = mem_read32(ctx, counter) + more;
    if (more && watcher) mem_write8(ctx, watcher + WATCHER_CHANGED, 1);
    mem_write32(ctx, counter, count < COUNTER_MOST ? count : COUNTER_MOST);
}

static void skip_page(Context *ctx, uint32_t page) {
    uint32_t kind = mem_read32(ctx, page), argument = mem_read32(ctx, page + PAGE_ARGUMENT);
    if (mem_read8(ctx, page + PAGE_STATE) != PAGE_STATE_SHOWN) return; /* on its way in or out */
    if (kind == MESSAGE_PAGE) {
        if (mem_read8(ctx, page + MESSAGE_ENDING)) return;
        mem_write8(ctx, page + MESSAGE_ENDING, 1);
        LOG("message closed\n");
    } else if (kind == ALLY_PAGE) {
        uint32_t state = mem_read8(ctx, page + ALLY_STATE), index = mem_read32(ctx, page + ALLY_INDEX);
        uint32_t count = mem_read32(ctx, argument + ALLY_ARGUMENT_COUNT);
        if (!state || index >= count) return; /* it closed itself */
        uint32_t counted = index + (state != ALLY_STATE_SHOW && state != ALLY_STATE_CHANGING);
        count_allies(ctx, count - counted);
        mem_write32(ctx, page + ALLY_INDEX, count - 1);
        mem_write8(ctx, page + ALLY_STATE, ALLY_STATE_NEXT);
        LOG("allies closed in state %u, %u of %u counted before\n", state, counted, count);
    } else if (kind == BANNER_PAGE || kind == MAXIMUM_PAGE) {
        uint32_t exit = mem_read8(ctx, argument + REWARD_ARGUMENT_EXIT);
        if (exit != REWARD_EXIT_CLOSE) return; /* not seen; then it's left to the player */
        close_page(ctx, page);
        LOG("%s closed\n", kind == BANNER_PAGE ? "banner" : "maximums");
    }
}

void fusions_one_screen_menu(Context *ctx, uint32_t menu); /* mods/one_screen, */
int fusions_one_screen_text(Context *ctx, uint32_t *went_to); /* which has the game set a text first, that comes back to the beginning here */
int fusions_one_screen_text_is_set(Context *ctx);
void fusions_title_first_menu(Context *ctx, uint32_t menu); /* mods/title_first */

RECOMP_OVERRIDE(0x00370E50) {
    uint32_t went_to;
    if (!fusions_one_screen_text_is_set(ctx) && fusions_one_screen_text(ctx, &went_to)) {
        if (!fusions_one_screen_text_is_set(ctx)) return went_to;
    }
    fusions_title_first_menu(ctx, ctx->r[0]);
    fusions_one_screen_menu(ctx, ctx->r[0]);
    uint32_t menu = ctx->r[0], depth = enabled() ? mem_read32(ctx, menu + MENU_DEPTH) : 0;
    uint32_t lowest = depth && depth <= MENU_MOST_PAGES ? mem_read32(ctx, menu + MENU_PAGES) : 0;
    if (lowest && mem_read32(ctx, lowest) == START_PAGE) {
        uint32_t step = mem_read8(ctx, lowest + START_PAGE_STEP);
        if (step == STEP_FIRST_BLOCK || step == STEP_SECOND_BLOCK) {
            notes.on = ON_FRAMES;
            if (notes.until_auto > 0) notes.until_auto--;
            else if (!notes.until_auto) {
                notes.until_auto = -1;
                notes.skipping = 1;
            }
            uint32_t top = mem_read32(ctx, menu + MENU_PAGES + (depth - 1) * MENU_ENTRY_SIZE);
            if (notes.skipping && top && depth > 1) skip_page(ctx, top);
        } else if (notes.skipping) {
            LOG("notifications done\n");
            notes.skipping = 0;
            notes.on = 0;
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00370E50));
}

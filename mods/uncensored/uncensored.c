/* Mod: the content the American version censored, with a sixth row in the game's own settings screen to choose: "Content:
 * Uncensored / Censored". Uncensored is the default. README.md has what was censored and how the settings screen works.
 * Addresses and field offsets are v2.2.0's.
 *
 *   0x18FC40  CRI's search for a file in the CPKs; everything that opens or measures one by name ends here. A censored file's
 *             name is exchanged for the original one's. Which exist: the American game still has the original sword scenes, the
 *             rest comes from a package made of a Japanese dump (package.py); without it the game's own file is used.
 *   0x3600B8  fills the settings screen's rows: gets a row more
 *   0x35FCB8  the settings screen's events: OK keeps the choice
 *   0x177E04  nothing of the game's uses it, see BACK
 *
 *   FUSIONS_OVERRIDE=original  the mod stays out of the way
 *   FUSIONS_CENSORED=0 or 1    the choice for this run, whatever was kept, for tests
 *   FUSIONS_CENSORED_LOG=1     what it exchanged and did, on stderr, LOG_LIMIT lines at most; 2 also every file looked for */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 400, LOG_LIMIT_ALL_FILES = 8000 /* with FUSIONS_CENSORED_LOG=2; a warp looks for some thousand */ };

/* ---- the files ---- */
#define PACKAGE_FOLDER "original/" /* where package.py puts the files of the Japanese version */
#define CENSORED_ENDING "_en_us"
/* the four scenes with a wooden sword, special/<name>_en_us.jarc; the originals have no ending. Other scenes have an _en_us
 * file too, for the language only (README.md), so this is a list and not a rule */
static const char *const sword_scenes[] = {"spc_at_0020", "spc_at_0250", "spc_at_0270", "spc_at_0640"};
/* files that differ from the Japanese version's by what was censored only; package.py reads this list */
static const char *const packaged_files[] = {
    /* the sounds of the sword scenes */
    "sound/spc/spc_at_0020.acb",
    "sound/spc/spc_at_0250.acb",
    "sound/spc/spc_at_0270.acb",
    /* signs that say SATAN CITY or SATANPARK, and a poster of Mr. Satan */
    "battle/field/batb1/dis_battle.jmdl",
    "pac/batb1.jarc",
    "adventure/field/stgb/dis_stgb_a_d_e.jmdl",
    "pac/adv_stgbt.jarc",
    "adventure/field/stgh/dis_stgh_a.jmdl",
    "pac/adv_stght.jarc",
    "adventure/field/stgi/dis_stgi_a.jmdl",
    "pac/adv_stgit.jarc",
    "pac/cap_wkb0p.jarc",
    "ui/picture/stage_back_stgbb.jtex",
};

/* ---- the settings screen (constructor 0x3602D4) ---- */
enum {
    PAGE_LAYOUTS = 0x3C, /* pointers, from 0x3F2F10 */
    PAGE_LAYOUT_COUNT = 12,
    LAYOUT_ROOT = 8,
    LAYOUT_NAME = 0x10C,
    /* UI nodes, from 0x54CD88 */
    NODE_CHILD = 8, /* both links point 4 into the node */
    NODE_NEXT = 0xC,
    NODE_LINK = 4,
    NODE_TYPE = 0x10, /* u8 */
    NODE_ID = 0x64,
    TYPE_LIST = 0xA,
    TYPE_TEXT = 0xC,
    TYPE_SELECTOR = 0x12,
    /* the thing with the two arrows, from 0x54F3E4, 0x54F5A0 and 0x54F9E0 */
    SELECTOR_SELECTED = 0x234,
    SELECTOR_TEXTS = 0x238,
    SELECTOR_TEXT_SIZE = 0x400, /* 0x200 UTF-16 units a choice */
    TEXT_FLAGS = 0x7B4,         /* u8; bits 1 and 2 are passed on by the game's code that sets a text */
    /* events, from 0x35FCB8 */
    EVENT_NAME = 0x1B0,
    EVENT_BUTTON = 1, /* r2; 0 for the selectors */

    SET_ROW_COUNT = 0x3EA0E0,    /* (layout, list, columns, rows) */
    SET_CHOICE_COUNT = 0x54F3E4, /* (selector, count) */
    SELECT_CHOICE = 0x54F9E0,    /* (selector, index), also shows its text and the arrows */
    SET_TEXT = 0x156410,         /* (text node, UTF-16, flag, flag, 1, 0), copies it */
    OUR_ROW = 5,                 /* the game's are 0 to 4 */
};
#define SETTINGS_LAYOUT 0x895F72A4u /* literal of 0x3600B8 and 0x35FCB8 */
#define ANY_ID 0xFFFFFFFFu
#define COUNT(array) (sizeof(array) / sizeof *(array))
static const char row_label[] = "Content";
static const char *const choices[] = {"Uncensored", "Censored"}; /* the index is the value of censored */

/* ---- what the player chose ---- */
static int censored;     /* kept by the port in its data folder, the game's save stays as it is */
static int wants_saving; /* until the port asked for it */

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE"), *choice = getenv("FUSIONS_CENSORED");
        known = !(code && !strcmp(code, "original"));
        if (choice) censored = atoi(choice) != 0;
    }
    return known;
}

static int log_level(void) {
    static int level = -1;
    if (level < 0) {
        const char *wanted = getenv("FUSIONS_CENSORED_LOG");
        level = wanted ? atoi(wanted) : 0;
    }
    return level;
}
static unsigned log_lines;
#define LOG(level, ...) do { \
    if (log_level() >= (level) && log_lines < (log_level() >= 2 ? LOG_LIMIT_ALL_FILES : LOG_LIMIT)) { \
        log_lines++; \
        fprintf(stderr, "content: " __VA_ARGS__); \
        fflush(stderr); \
    } \
} while (0)

/* called by the port at the start with what it kept */
void fusions_censored_set(int value) {
    if (!getenv("FUSIONS_CENSORED")) censored = value != 0;
}

/* called by the port after each frame: the value to keep when it changed, else -1 */
int fusions_censored_changed(void) {
    if (!wants_saving) return -1;
    wants_saving = 0;
    return censored;
}

/* ---- calling the game's functions ----
 * The host can stop the game inside a function we call and go on later without us. So what we need afterwards is in a frame on
 * the game's stack, and the functions return to an address where an override of ours takes over again. Like glue/glue_calls.h,
 * which has 0x302664 for it; this is another function in code.bin that nothing refers to, a lone `bx lr`. */
#define BACK 0x00177E04u
#define MAGIC 0x636E6573u /* "senc" */
enum {
    FRAME_OUTGOING = 0x00, /* 4 words of stack arguments */
    FRAME_MAGIC = 0x10,
    FRAME_ENTRY = 0x14,  /* sp when our override was called */
    FRAME_RETURN = 0x18, /* its lr */
    FRAME_JOB = 0x1C,
    FRAME_STEP = 0x20,
    FRAME_SLOTS = 0x24, /* 5 words */
    FRAME_TEXT = 0x38,
    TEXT_SIZE = 0x60,
    FRAME_SIZE = FRAME_TEXT + TEXT_SIZE, /* a multiple of 8, the stack's alignment */
};
enum job { JOB_FIND_FILE, JOB_FILL_PAGE };
/* what a step of a job wants next */
enum next { CALL_R15, CALL_FIND_FILE, CALL_FILL_PAGE, DONE, FIND_FILE_UNCHANGED };

static uint32_t slot(Context *ctx, int index) { return mem_read32(ctx, ctx->r[13] + FRAME_SLOTS + 4 * index); }
static void set_slot(Context *ctx, int index, uint32_t value) { mem_write32(ctx, ctx->r[13] + FRAME_SLOTS + 4 * index, value); }

static int has_frame(Context *ctx) {
    uint32_t sp = ctx->r[13];
    return mem_read32(ctx, sp + FRAME_MAGIC) == MAGIC && mem_read32(ctx, sp + FRAME_ENTRY) == sp + FRAME_SIZE;
}
/* an original that we called stopped right at its start, and the host looks its address up again */
static int called_by_us(Context *ctx) { return ctx->r[14] == BACK && has_frame(ctx); }

static void open_frame(Context *ctx, enum job job) {
    uint32_t entry = ctx->r[13], sp = entry - FRAME_SIZE;
    mem_write32(ctx, sp + FRAME_MAGIC, MAGIC);
    mem_write32(ctx, sp + FRAME_ENTRY, entry);
    mem_write32(ctx, sp + FRAME_RETURN, ctx->r[14]);
    mem_write32(ctx, sp + FRAME_JOB, job);
    mem_write32(ctx, sp + FRAME_STEP, 0);
    ctx->r[13] = sp;
}
static void close_frame(Context *ctx) {
    uint32_t sp = ctx->r[13];
    ctx->r[14] = mem_read32(ctx, sp + FRAME_RETURN);
    ctx->r[13] = mem_read32(ctx, sp + FRAME_ENTRY);
    mem_write32(ctx, sp + FRAME_MAGIC, 0);
}

static enum next find_file_step(Context *ctx, uint32_t step);
static enum next fill_page_step(Context *ctx, uint32_t step);

static uint32_t go_on(Context *ctx) {
    for (;;) {
        uint32_t sp = ctx->r[13], step = mem_read32(ctx, sp + FRAME_STEP), went_to;
        mem_write32(ctx, sp + FRAME_STEP, step + 1);
        enum next next = mem_read32(ctx, sp + FRAME_JOB) == JOB_FIND_FILE ? find_file_step(ctx, step) : fill_page_step(ctx, step);
        if (next == DONE || next == FIND_FILE_UNCHANGED) {
            close_frame(ctx);
            if (next == FIND_FILE_UNCHANGED) TAIL_CALL(RECOMP_ORIGINAL(0x0018FC40));
            RETURN_TO(ctx->r[14]);
        }
        ctx->r[14] = BACK;
        ctx->thumb = 0;
        if (next == CALL_FIND_FILE) {
            ctx->r[15] = 0x0018FC40;
            went_to = RECOMP_ORIGINAL(0x0018FC40)(ctx);
        } else if (next == CALL_FILL_PAGE) {
            ctx->r[15] = 0x003600B8;
            went_to = RECOMP_ORIGINAL(0x003600B8)(ctx);
        } else {
            went_to = recomp_call(ctx);
        }
        if (went_to != BACK) return went_to; /* stopped, or the rest of the job ran already (glue/CALLS_PLAN.md) */
    }
}

RECOMP_OVERRIDE(0x00177E04) {
    if (has_frame(ctx)) return go_on(ctx);
    RETURN_TO(ctx->r[14]);
}

/* ---- files ---- */
static int same_path(const char *path, const char *ours) {
    for (; *ours; path++, ours++) {
        char letter = *path >= 'A' && *path <= 'Z' ? *path + ('a' - 'A') : *path; /* CRI ignores the case */
        if (letter == '\\') letter = '/'; /* CRI takes both, and the game asks for pac\adv_stgbt.jarc */
        if (letter != *ours) return 0;
    }
    return !*path;
}

/* the original of a censored file, 0 when path isn't one */
static int original_of(const char *path, char original[TEXT_SIZE]) {
    char censored_path[TEXT_SIZE];
    for (size_t i = 0; i < COUNT(sword_scenes); i++) {
        snprintf(censored_path, TEXT_SIZE, "special/%s" CENSORED_ENDING ".jarc", sword_scenes[i]);
        if (!same_path(path, censored_path)) continue;
        snprintf(original, TEXT_SIZE, "special/%s.jarc", sword_scenes[i]);
        return 1;
    }
    for (size_t i = 0; i < COUNT(packaged_files); i++) {
        if (!same_path(path, packaged_files[i])) continue;
        snprintf(original, TEXT_SIZE, PACKAGE_FOLDER "%s", packaged_files[i]);
        return 1;
    }
    return 0;
}

/* cut at TEXT_SIZE, which is longer than any path in the two lists */
static void read_path(Context *ctx, uint32_t address, char path[TEXT_SIZE]) {
    int length = 0;
    while (length < TEXT_SIZE - 1 && (path[length] = (char)mem_read8(ctx, address + length))) length++;
    path[length] = 0;
}

/* (binder, path, ?, file info, [sp] ?, [sp+4] ?, [sp+8] u32 *found), returns a CRI error. File info: handle, path, ... */
enum { FIND_STACK_ARGUMENTS = 3, FIND_FOUND = 8, INFO_PATH = 4 };
enum { SLOT_PATH = 1, SLOT_INFO = 3 }; /* r0 to r3 are kept in slots 0 to 3 */
RECOMP_OVERRIDE(0x0018FC40) {
    char path[TEXT_SIZE], original[TEXT_SIZE];
    if (called_by_us(ctx) || !enabled() || !ctx->r[1] || (censored && log_level() < 2)) TAIL_CALL(RECOMP_ORIGINAL(0x0018FC40));
    read_path(ctx, ctx->r[1], path);
    LOG(2, "looked for %s\n", path);
    /* without "found" or file info there is no telling whether the original exists */
    if (censored || !original_of(path, original) || !(ctx->r[3] || mem_read32(ctx, ctx->r[13] + FIND_FOUND)))
        TAIL_CALL(RECOMP_ORIGINAL(0x0018FC40));
    open_frame(ctx, JOB_FIND_FILE);
    for (int i = 0; i < 4; i++) set_slot(ctx, i, ctx->r[i]);
    for (size_t i = 0; i <= strlen(original); i++) mem_write8(ctx, ctx->r[13] + FRAME_TEXT + i, original[i]);
    return go_on(ctx);
}

static enum next find_file_step(Context *ctx, uint32_t step) {
    uint32_t sp = ctx->r[13], arguments = mem_read32(ctx, sp + FRAME_ENTRY), info = slot(ctx, SLOT_INFO), text = sp + FRAME_TEXT;
    uint32_t found_at = mem_read32(ctx, arguments + FIND_FOUND);
    char original[TEXT_SIZE];
    read_path(ctx, text, original);
    if (step == 0) {
        for (int i = 0; i < FIND_STACK_ARGUMENTS; i++)
            mem_write32(ctx, sp + FRAME_OUTGOING + 4 * i, mem_read32(ctx, arguments + 4 * i));
        ctx->r[1] = text;
        return CALL_FIND_FILE;
    }
    if (!ctx->r[0] && mem_read32(ctx, found_at ? found_at : info)) {
        /* our text is gone soon */
        if (info && mem_read32(ctx, info + INFO_PATH) == text) mem_write32(ctx, info + INFO_PATH, slot(ctx, SLOT_PATH));
        LOG(1, "file %s\n", original);
        return DONE;
    }
    LOG(1, "no file %s\n", original);
    for (int i = 0; i < 4; i++) ctx->r[i] = slot(ctx, i);
    return FIND_FILE_UNCHANGED;
}

/* ---- the settings screen ---- */
/* what 0x3F2F10 does */
static uint32_t settings_layout(Context *ctx, uint32_t page) {
    for (int i = 0; i < PAGE_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, page + PAGE_LAYOUTS + 4 * i);
        if (layout && mem_read32(ctx, layout + LAYOUT_NAME) == SETTINGS_LAYOUT) return layout;
    }
    return 0;
}

/* what 0x54CD88 does: the node itself or the first one below it with the type and id */
static uint32_t find_node(Context *ctx, uint32_t node, uint32_t type, uint32_t id) {
    uint32_t own_id = mem_read32(ctx, node + NODE_ID);
    if (own_id == id && mem_read8(ctx, node + NODE_TYPE) == type) return node;
    if (own_id != id && own_id != ANY_ID) return 0;
    uint32_t link = mem_read32(ctx, node + NODE_CHILD);
    while (link && link != NODE_LINK) {
        uint32_t found = find_node(ctx, link - NODE_LINK, type, id);
        if (found) return found;
        link = mem_read32(ctx, link - NODE_LINK + NODE_NEXT);
    }
    return 0;
}

static uint32_t settings_list(Context *ctx, uint32_t layout) {
    uint32_t root = layout ? mem_read32(ctx, layout + LAYOUT_ROOT) : 0;
    return root ? find_node(ctx, root, TYPE_LIST, mem_read32(ctx, root + NODE_ID)) : 0;
}

static void write_text(Context *ctx, uint32_t address, const char *text) {
    for (size_t i = 0; i <= strlen(text); i++) mem_write16(ctx, address + 2 * i, (uint8_t)text[i]);
}

enum { SLOT_PAGE = 0, SLOT_RESULT = 1 };
RECOMP_OVERRIDE(0x003600B8) {
    uint32_t page = ctx->r[0];
    if (called_by_us(ctx) || !enabled() || !settings_list(ctx, settings_layout(ctx, page))) TAIL_CALL(RECOMP_ORIGINAL(0x003600B8));
    open_frame(ctx, JOB_FILL_PAGE);
    set_slot(ctx, SLOT_PAGE, page);
    return go_on(ctx);
}

static enum next fill_page_step(Context *ctx, uint32_t step) {
    uint32_t sp = ctx->r[13], page = slot(ctx, SLOT_PAGE), layout = settings_layout(ctx, page), list = settings_list(ctx, layout);
    if (step == 0) {
        ctx->r[0] = layout;
        ctx->r[1] = list;
        ctx->r[2] = 1;
        ctx->r[3] = OUR_ROW + 1;
        ctx->r[15] = SET_ROW_COUNT;
        return CALL_R15;
    }
    if (step == 1) {
        ctx->r[0] = page;
        return CALL_FILL_PAGE;
    }
    uint32_t label = find_node(ctx, list, TYPE_TEXT, OUR_ROW), selector = find_node(ctx, list, TYPE_SELECTOR, OUR_ROW);
    if (step == 2) {
        set_slot(ctx, SLOT_RESULT, ctx->r[0]);
        LOG(1, "settings page %08X, list %08X, label %08X, selector %08X\n", page, list, label, selector);
    }
    if (label && selector && step == 2) {
        ctx->r[0] = selector;
        ctx->r[1] = COUNT(choices);
        ctx->r[15] = SET_CHOICE_COUNT;
        return CALL_R15;
    }
    if (label && selector && step == 3) {
        uint32_t flags = mem_read8(ctx, label + TEXT_FLAGS);
        write_text(ctx, sp + FRAME_TEXT, row_label);
        ctx->r[0] = label;
        ctx->r[1] = sp + FRAME_TEXT;
        ctx->r[2] = flags >> 1 & 1;
        ctx->r[3] = flags >> 2 & 1;
        mem_write32(ctx, sp + FRAME_OUTGOING, 1);
        mem_write32(ctx, sp + FRAME_OUTGOING + 4, 0);
        ctx->r[15] = SET_TEXT;
        return CALL_R15;
    }
    if (label && selector && step == 4) {
        uint32_t texts = mem_read32(ctx, selector + SELECTOR_TEXTS);
        for (uint32_t i = 0; i < COUNT(choices); i++) write_text(ctx, texts + i * SELECTOR_TEXT_SIZE, choices[i]);
        mem_write32(ctx, selector + SELECTOR_SELECTED, !censored); /* SELECT_CHOICE does nothing when the choice is the same */
        ctx->r[0] = selector;
        ctx->r[1] = censored;
        ctx->r[15] = SELECT_CHOICE;
        return CALL_R15;
    }
    ctx->r[0] = slot(ctx, SLOT_RESULT);
    return DONE;
}

/* (page, event, kind). OK keeps our choice, B doesn't send "decide" and so leaves it as it was */
RECOMP_OVERRIDE(0x0035FCB8) {
    if (enabled() && ctx->r[2] == EVENT_BUTTON) {
        static const char decide[] = "decide";
        uint32_t list = settings_list(ctx, settings_layout(ctx, ctx->r[0]));
        uint32_t selector = list ? find_node(ctx, list, TYPE_SELECTOR, OUR_ROW) : 0;
        size_t same = 0;
        while (same < sizeof decide && mem_read8(ctx, ctx->r[1] + EVENT_NAME + same) == (uint8_t)decide[same]) same++;
        int chosen = selector ? mem_read32(ctx, selector + SELECTOR_SELECTED) == 1 : censored;
        if (same == sizeof decide && chosen != censored) {
            censored = chosen;
            wants_saving = 1;
            LOG(1, "now %s\n", choices[censored]);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0035FCB8));
}

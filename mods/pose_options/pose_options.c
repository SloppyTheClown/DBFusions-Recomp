/* Mod: the standing pose and the second pose can be changed in the Changing Room, from two buttons of the game's own step menu
 * ("Select part to change!"), each opening a list page like the clothes lists. Addresses are v2.2.0's.
 *
 * How, in the game's own pieces:
 *   - The Changing Room's step list (kinds of buttons, 0xFF ends it) gets two kind-0 buttons. Kind 0 is Character Creation's
 *     Height page; the room never shows it, and its list page labels each row by the message at entry+4 (0x36A1EC), so fake
 *     entries are safe there (the clothes kinds 6/8/10 look up a shop item through the entry: not safe).
 *   - Their labels and the page's prompt are our own texts: the message setter 0x13CC0C is sent to its raw-text twin 0x13CBE0.
 *   - Pressing one (button handler 0x368FDC) puts 49 pose rows in the height list (group 0 of the maker) with the hero's pose
 *     picked; the rows' labels go from the message setter 0x3EAC74 to its raw-text twin 0x3EABA4.
 *   - The cursor moving changes the maker's pick (+0x44C); each frame (0x400FAC) a new pick goes into the live row and the model
 *     loads again, so the preview stands in it. On the second-pose page the stance motion (0x42EA28, motion 0) of the
 *     preview becomes motion 0x27, the second pose (called from mods/character_pictures, which owns that hook).
 *   - Coming back to the step menu (its setup 0x3697C0) the choice (A) or the old pose (B, 0x3FDA60 puts the saved pick back)
 *     is written into the hero's save rows and live row, and the maker's height picks get their old values, before the
 *     game fills the lists again.
 *   - 0x400B68 (picks into a look) takes the size from the picked height row. In the room no row is the hero's size when a body
 *     type made it more than 3, and our rows' entries are fake: so in the room the look keeps the size it has.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way
 *   FUSIONS_POSE_LOG=1          what it did, on stderr, LOG_LIMIT lines at most */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

int fusions_feature_off(const char *name);

enum { LOG_LIMIT = 120 };

/* byte: 2 in the Changing Room (0x368C10 and 0x3FF2C4 take the room's step list and the hero's CRC when it is 2) */
#define MAKER_MODE 0x006FDD25u
enum { MODE_CHANGING_ROOM = 2 };

/* the step lists: 0x6FDD24 + 8 is Character Creation's, + 0xD after it the room's (literal DAT_003695a0 of 0x368FDC = 0x6FDD2C,
 * read as list[button + 0xD] in the room); 13 bytes each at most, 0xFF ends one. The room's is 08 09 0a 0b ff: top, top colour,
 * bottom, bottom colour. Ours adds a third line of two kind-0 buttons */
#define ROOM_STEPS 0x006FDD39u
static const uint8_t GAME_STEPS[] = {0x08, 0x09, 0x0A, 0x0B, 0xFF};
static const uint8_t OUR_STEPS[] = {0x08, 0x09, 0x0A, 0x0B, 0x00, 0x00, 0xFF};
enum { KIND_HEIGHT = 0, STEP_SLOTS = 13 };

/* a button of the step menu (r1 of 0x368FDC): its name at +0x1B0 ("part_vari" for the part buttons), its place in the list at
 * +0x64 (0x368FDC reads list[*(button + 100) + 0xD]) */
enum { BUTTON_NAME = 0x1B0, BUTTON_INDEX = 0x64, EVENT_PRESS = 1 };

/* the hero: the live row (*0x6FC1D0 + 0x350) and the two rows of the save's hero record (field 0x04B8EA06 of the "character"
 * save table, +0x50 and +0xB0), as in cheats/lua/save_editor.lua; +0xA standing pose, +0xB second pose */
#define CHARACTERS_GLOBAL 0x006FC1D0u
#define SAVE_MANAGER 0x006FD854u
enum { LIVE_ROW = 0x350, ROW_POSE = 0xA, ROW_SECOND_POSE = 0xB };
enum { CHARACTER_TABLE = 0x594, TABLE_COUNT = 0x0, TABLE_ENTRIES = 0x8, FIELD_SIZE = 0x10, FIELD_TYPE = 0x4, FIELD_DATA = 0x8 };
#define HEROES_FIELD 0x04B8EA06u
static const uint32_t HERO_ROWS[] = {0x50, 0xB0};

/* the maker (r0 of 0x400FAC each frame; 0x3FDD18 / 0x3FDA60 / 0x400B68 take the same one) */
enum {
    PICKED_INDEX = 0x410,           /* 0x3FDD18 case 2 copies the picked row's +4 here */
    HEIGHT_PICKED = 0x44C,          /* row of the height list the cursor is on; 0x400B68 reads the size through it */
    HEIGHT_SAVED = 0x488,           /* the confirmed row: B puts it back (0x3FDA60 case 2), the page opens on it (0x3FEA9C) */
    KIND = 0x4BC,
    HEIGHT_COUNT = 0x4C0,           /* rows in the height list */
    HEIGHT_ROWS = 0x4F4,            /* rows of ROW_SIZE: entry pointer, index, on byte; 0x960 bytes to the next list */
    ROW_SIZE = 0xC, ROW_ENTRY = 0x0, ROW_INDEX = 0x4, ROW_ON = 0x8,
    MAKER_MODEL = 0x88,             /* the preview's model; its character object at +0x14 */
    MODEL_CHARACTER = 0x14,
    RELOAD_WANTED = 0x3801B,        /* byte, read by 0x400FAC only while ACTIVE */
    ACTIVE = 0x3801D,
    LOADED_PICK = 0x37F98,          /* int: the pick the model was loaded for; -1 never matches, so it loads again */
};

/* ours, in the height list's 0x960 bytes (0x3FE378 clears all of it when the step menu is set up again) */
enum {
    POSES = 49,                                     /* loader/character_editor.rs POSE_NAMES */
    OUR_ENTRIES = HEIGHT_ROWS + POSES * ROW_SIZE,   /* {u32 size, u32 message} each */
    SIZE_ENTRY = OUR_ENTRIES + POSES * 8 + 8,       /* stands in for a height entry whose size is not the hero's */
    OUR_MAGIC = SIZE_ENTRY + 0x10,
    TEXT_SLOTS = OUR_MAGIC + 0x10,                  /* UTF-16 texts handed to the raw-text setters */
    TEXT_SLOT = 0x40,
    TEXTS = 4,
    LIST_END = 0xE54,
};
_Static_assert(SIZE_ENTRY >= OUR_ENTRIES + POSES * 8, "entries overlap");
_Static_assert(TEXT_SLOTS + TEXTS * TEXT_SLOT <= LIST_END, "texts run into the next list");
enum { SLOT_ROW, SLOT_STANDING_BUTTON, SLOT_SECOND_BUTTON, SLOT_PROMPT };
#define MAGIC 0x45534F50u           /* "POSE" */

/* messages: the Height title (the button's label) and prompt (the page's header) of the table at 0x5E3400; our row messages are
 * not in the game's message file, they only stand for a row between 0x36A1EC and 0x3EAC74 */
#define HEIGHT_TITLE 0xA98B157Bu
#define HEIGHT_PROMPT 0xC2D0FF9Eu
#define OUR_MESSAGES 0xB0D1E600u

/* the raw-text twins: same arguments, r1 a UTF-16 text instead of a message */
#define SET_TEXT_BUTTON 0x0013CBE0u
#define SET_TEXT_ROW 0x003EABA4u

/* 0x42EA28's motion numbers: 0 the stance, 0x27 the second pose */
enum { MOTION_STANCE = 0, MOTION_SECOND_POSE = 0x27 };

/* the game's poses by value (loader/character_editor.rs POSE_NAMES, the same list) */
static const char *const POSE_NAMES[POSES] = {
    "Default", "Chiaotzu", "Goku SSB", "Goku SS4", "Future Trunks", "Android 17", "Jagamo", "Goten SS", "Vegeta SS4",
    "Demon King Piccolo", "Kaioshin", "Dabura", "Gogeta SS4", "Vegeta SSB", "Kutz", "Bulla", "Marmad", "Hoycoli", "Garatz",
    "Leganon", "Goten", "Goku", "Goku SS", "Teen Gohan", "Kid Gohan", "Mibatz", "Goku (GT)", "Pan", "Vegito", "Gotenks", "Yamcha",
    "Tien", "Great Saiyaman 1", "Great Saiyaman 2", "Hercule", "Vegeta", "Nappa", "Ginyu", "Guldo", "Jeice", "Burter", "Recoome",
    "Frieza", "Majin Buu: Good", "Majin Buu: Pure", "Arale", "Jaco", "Whis", "Towa",
};
enum { PAGE_NONE, PAGE_STANDING, PAGE_SECOND };
static const char *const BUTTON_TEXT[] = {"", "Standing Pose", "Second Pose"};
static const char *const PROMPT_TEXT[] = {"", "Choose a standing pose!", "Choose a second pose!"};
static const uint32_t PAGE_FIELD[] = {0, ROW_POSE, ROW_SECOND_POSE};

static struct {
    uint32_t maker;
    int page;                       /* PAGE_*: which pose list is open */
    int labels;                     /* our step buttons labelled since the menu's setup */
    int original, previewed;        /* the pose when the page opened, the one the preview shows */
    uint32_t saved_picked, saved_saved, saved_index;   /* the maker's height picks before the page */
    int reload;
    int lines;
} state;

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known && !fusions_feature_off("pose_options");
}

/* the size guard is not part of the pose feature: it keeps the Changing Room from shrinking a body-type hero */
static int game_code_only(void) {
    const char *code = getenv("FUSIONS_OVERRIDE");
    return code && !strcmp(code, "original");
}

#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_POSE_LOG") != 0; \
    if (wanted && state.lines < LOG_LIMIT) { state.lines++; fprintf(stderr, "pose options: " __VA_ARGS__); fflush(stderr); } \
} while (0)

static int in_changing_room(Context *ctx) {
    return mem_read8(ctx, MAKER_MODE) == MODE_CHANGING_ROOM;
}

static int has_our_rows(Context *ctx, uint32_t maker) {
    return maker && state.page != PAGE_NONE && mem_read32(ctx, maker + OUR_MAGIC) == MAGIC;
}

static uint32_t write_text(Context *ctx, uint32_t maker, int slot, const char *text) {
    uint32_t at = maker + TEXT_SLOTS + slot * TEXT_SLOT, i = 0;
    for (; text[i] && i < TEXT_SLOT / 2 - 1; i++) mem_write16(ctx, at + i * 2, (uint8_t)text[i]);
    mem_write16(ctx, at + i * 2, 0);
    return at;
}

/* r1 becomes a text and the call goes on in the raw-text twin, which returns to the caller */
static uint32_t set_text_instead(Context *ctx, uint32_t text, uint32_t twin) {
    ctx->r[1] = text;
    ctx->r[15] = twin;
    ctx->thumb = 0;
    return recomp_call(ctx);
}

static int same_bytes(Context *ctx, uint32_t at, const uint8_t *bytes, unsigned count) {
    for (unsigned i = 0; i < count; i++)
        if (mem_read8(ctx, at + i) != bytes[i]) return 0;
    return 1;
}

static void write_bytes(Context *ctx, uint32_t at, const uint8_t *bytes, unsigned count) {
    for (unsigned i = 0; i < count; i++) mem_write8(ctx, at + i, bytes[i]);
}

static uint32_t live_row(Context *ctx) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_GLOBAL);
    return characters ? characters + LIVE_ROW : 0;
}

/* the save's hero record: 0x12ABF0's search of the character table, top level only (the Lua side passes 0 for nested too) */
static uint32_t hero_record(Context *ctx) {
    uint32_t manager = mem_read32(ctx, SAVE_MANAGER);
    if (!manager) return 0;
    uint32_t table = manager + CHARACTER_TABLE;
    int count = (int)mem_read32(ctx, table + TABLE_COUNT);
    uint32_t entries = mem_read32(ctx, table + TABLE_ENTRIES);
    for (int i = 0; i < count && i < 0x400; i++) {
        uint32_t field = entries + i * FIELD_SIZE;
        if (mem_read8(ctx, field + FIELD_TYPE) && mem_read32(ctx, field) == HEROES_FIELD) return mem_read32(ctx, field + FIELD_DATA);
    }
    return 0;
}

static void ask_reload(void) {
    state.reload = 1;
}

/* the pose page opens: 49 rows in the height list, the hero's pose picked */
static void open_page(Context *ctx, int page) {
    uint32_t maker = state.maker, row = live_row(ctx);
    if (!maker || !row) {
        LOG("no maker (%08X) or live row (%08X): the page shows the height rows\n", maker, row);
        return;
    }
    int current = mem_read8(ctx, row + PAGE_FIELD[page]);
    if (current >= POSES) current = 0;
    state.saved_picked = mem_read32(ctx, maker + HEIGHT_PICKED);
    state.saved_saved = mem_read32(ctx, maker + HEIGHT_SAVED);
    state.saved_index = mem_read32(ctx, maker + PICKED_INDEX);
    for (uint32_t i = 0; i < POSES; i++) {
        uint32_t entry = maker + OUR_ENTRIES + i * 8, list_row = maker + HEIGHT_ROWS + i * ROW_SIZE;
        mem_write32(ctx, entry, 0);                    /* the size: the guard at 0x400B68 puts the hero's in before it is read */
        mem_write32(ctx, entry + 4, OUR_MESSAGES + i);
        mem_write32(ctx, list_row + ROW_ENTRY, entry);
        mem_write32(ctx, list_row + ROW_INDEX, i);
        mem_write8(ctx, list_row + ROW_ON, 1);
    }
    mem_write32(ctx, maker + HEIGHT_COUNT, POSES);
    mem_write32(ctx, maker + HEIGHT_PICKED, (uint32_t)current);
    mem_write32(ctx, maker + HEIGHT_SAVED, (uint32_t)current);
    mem_write32(ctx, maker + OUR_MAGIC, MAGIC);
    state.page = page;
    state.original = state.previewed = current;
    ask_reload();
    LOG("%s page opens on maker %08X: pose %d (height picks were %d/%d)\n", page == PAGE_SECOND ? "second pose" : "standing pose",
        maker, current, (int)state.saved_picked, (int)state.saved_saved);
}

static void write_pose(Context *ctx, uint32_t row, int page, int pose) {
    if (row) mem_write8(ctx, row + PAGE_FIELD[page], (uint8_t)pose);
}

/* back on the step menu: keep the choice (or the old pose after B), give the maker its height picks back */
static void close_page(Context *ctx) {
    uint32_t maker = state.maker;
    int page = state.page;
    if (has_our_rows(ctx, maker)) {
        int chosen = (int)mem_read32(ctx, maker + HEIGHT_PICKED);
        if (chosen < 0 || chosen >= POSES) chosen = state.original;
        write_pose(ctx, live_row(ctx), page, chosen);
        if (chosen != state.original) {
            uint32_t record = hero_record(ctx);
            for (unsigned i = 0; record && i < sizeof HERO_ROWS / sizeof *HERO_ROWS; i++) write_pose(ctx, record + HERO_ROWS[i], page, chosen);
            LOG("%s pose %d -> %d (save record %08X)\n", page == PAGE_SECOND ? "second" : "standing", state.original, chosen, record);
        } else {
            LOG("%s pose stays %d\n", page == PAGE_SECOND ? "second" : "standing", chosen);
        }
        mem_write32(ctx, maker + HEIGHT_PICKED, state.saved_picked);
        mem_write32(ctx, maker + HEIGHT_SAVED, state.saved_saved);
        mem_write32(ctx, maker + PICKED_INDEX, state.saved_index);
        mem_write32(ctx, maker + OUR_MAGIC, 0);
    }
    state.page = PAGE_NONE;
    ask_reload();
}

/* ---- for mods/character_pictures (it owns 0x42EA28): the preview plays the second pose on that page ---- */
void fusions_pose_motion(Context *ctx) {
    if (!enabled() || state.page != PAGE_SECOND || ctx->r[1] != 0 || ctx->r[2] != MOTION_STANCE) return;
    if (!in_changing_room(ctx) || !has_our_rows(ctx, state.maker)) return;
    uint32_t preview = mem_read32(ctx, state.maker + MAKER_MODEL + MODEL_CHARACTER);
    if (ctx->r[0] != preview) {
        LOG("stance for %08X, not the preview %08X: left alone\n", ctx->r[0], preview);
        return;
    }
    ctx->r[2] = MOTION_SECOND_POSE;
    LOG("preview %08X plays the second pose\n", preview);
}

/* ---- the game ---- */

/* the step menu's setup (vtable 0x6D8548 slot 9): on opening it and again on coming back from a part page */
RECOMP_OVERRIDE(0x003697C0) {
    if (in_changing_room(ctx)) {
        if (state.page != PAGE_NONE) close_page(ctx);
        state.labels = 0;
        if (enabled() && same_bytes(ctx, ROOM_STEPS, GAME_STEPS, sizeof GAME_STEPS)) {
            write_bytes(ctx, ROOM_STEPS, OUR_STEPS, sizeof OUR_STEPS);
            LOG("room step list gets the two pose buttons\n");
        } else if (!enabled() && same_bytes(ctx, ROOM_STEPS, OUR_STEPS, sizeof OUR_STEPS)) {
            write_bytes(ctx, ROOM_STEPS, GAME_STEPS, sizeof GAME_STEPS);
            mem_write8(ctx, ROOM_STEPS + sizeof GAME_STEPS, 0);
            LOG("room step list back to the game's\n");
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003697C0));
}

static int is_part_button(Context *ctx, uint32_t button) {
    static const char name[] = "part_vari";
    for (unsigned i = 0; i < sizeof name; i++)
        if (mem_read8(ctx, button + BUTTON_NAME + i) != (uint8_t)name[i]) return 0;
    return 1;
}

/* the step menu's button handler (slot 13): r1 the button, r2 the event */
RECOMP_OVERRIDE(0x00368FDC) {
    uint32_t button = ctx->r[1];
    if (ctx->r[2] == EVENT_PRESS && enabled() && in_changing_room(ctx) && button && is_part_button(ctx, button)) {
        uint32_t index = mem_read32(ctx, button + BUTTON_INDEX);
        if (index < STEP_SLOTS && mem_read8(ctx, ROOM_STEPS + index) == KIND_HEIGHT) {
            int page = PAGE_STANDING;
            for (uint32_t before = 0; before < index; before++)
                if (mem_read8(ctx, ROOM_STEPS + before) == KIND_HEIGHT) page = PAGE_SECOND;
            open_page(ctx, page);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00368FDC));
}

/* the message setter of panes (pane, message, ?, ?, message file on the stack): our buttons' labels and the page's prompt */
RECOMP_OVERRIDE(0x0013CC0C) {
    uint32_t message = ctx->r[1];
    if ((message == HEIGHT_TITLE || message == HEIGHT_PROMPT) && enabled() && in_changing_room(ctx) && state.maker) {
        if (message == HEIGHT_TITLE && state.labels < 2) {
            int page = ++state.labels;
            return set_text_instead(ctx, write_text(ctx, state.maker, page == PAGE_STANDING ? SLOT_STANDING_BUTTON : SLOT_SECOND_BUTTON,
                                                    BUTTON_TEXT[page]), SET_TEXT_BUTTON);
        }
        if (message == HEIGHT_PROMPT && state.page != PAGE_NONE)
            return set_text_instead(ctx, write_text(ctx, state.maker, SLOT_PROMPT, PROMPT_TEXT[state.page]), SET_TEXT_BUTTON);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0013CC0C));
}

/* a list row's label by message (row, message, selected, 0, 0 on the stack): our rows get the pose's name */
RECOMP_OVERRIDE(0x003EAC74) {
    uint32_t pose = ctx->r[1] - OUR_MESSAGES;
    if (pose < POSES && enabled() && has_our_rows(ctx, state.maker))
        return set_text_instead(ctx, write_text(ctx, state.maker, SLOT_ROW, POSE_NAMES[pose]), SET_TEXT_ROW);
    TAIL_CALL(RECOMP_ORIGINAL(0x003EAC74));
}

/* (maker, look): the picks into the look. In the room the look keeps its size */
RECOMP_OVERRIDE(0x00400B68) {
    uint32_t maker = ctx->r[0], look = ctx->r[1];
    if (!game_code_only() && in_changing_room(ctx) && maker && look) {
        uint32_t picked = mem_read32(ctx, maker + HEIGHT_PICKED);
        if (picked < (LIST_END - HEIGHT_ROWS) / ROW_SIZE) {
            uint32_t row = maker + HEIGHT_ROWS + picked * ROW_SIZE, entry = mem_read32(ctx, row + ROW_ENTRY);
            uint32_t size = mem_read32(ctx, look);
            if (entry && mem_read32(ctx, entry) != size) {
                if (entry >= maker + OUR_ENTRIES && entry < maker + OUR_ENTRIES + POSES * 8) {
                    mem_write32(ctx, entry, size);
                } else {
                    mem_write32(ctx, maker + SIZE_ENTRY, size);
                    mem_write32(ctx, maker + SIZE_ENTRY + 4, mem_read32(ctx, entry + 4));
                    mem_write32(ctx, row + ROW_ENTRY, maker + SIZE_ENTRY);
                    LOG("room look keeps size %u (height row %u has %u), lr %08X\n", size, picked, mem_read32(ctx, entry), ctx->r[14]);
                }
            }
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00400B68));
}

/* the maker, each frame: a new row under the cursor goes into the live row, and the model loads again */
RECOMP_OVERRIDE(0x00400FAC) {
    uint32_t maker = ctx->r[0];
    state.maker = maker;
    if (enabled() && has_our_rows(ctx, maker)) {
        int picked = (int)mem_read32(ctx, maker + HEIGHT_PICKED);
        if (picked >= 0 && picked < POSES && picked != state.previewed) {
            write_pose(ctx, live_row(ctx), state.page, picked);
            state.previewed = picked;
            ask_reload();
        }
    }
    if (state.reload > 0 && --state.reload == 0) {
        if (mem_read8(ctx, maker + ACTIVE)) {
            mem_write8(ctx, maker + RELOAD_WANTED, 1);
            mem_write32(ctx, maker + LOADED_PICK, 0xFFFFFFFFu);
        } else {
            LOG("maker %08X not active (+0x3801D == 0): no reload\n", maker);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00400FAC));
}

/* Mod: the standing pose, the second pose and the victory pose can be chosen in the Changing Room and in Character Creation, from three
 * buttons of the game's own step menu ("Select part to change!"), each opening a list page like the clothes lists. The Changing Room gets
 * Character Creation's pages for the hairstyle and the hair colour as well. Addresses are v2.2.0's.
 *
 * How, in the game's own pieces:
 *   - The step lists (kinds of buttons, 0xFF ends one) get three kind-0 buttons. Kind 0 is Character Creation's Height page, the first
 *     of its list there; the room never shows it, and its list page labels each row by the message at entry+4 (0x36A1EC), so fake
 *     entries are safe there (the clothes kinds 6/8/10 look up a shop item through the entry: not safe).
 *   - Their labels and the page's prompt are our own texts: the message setter 0x13CC0C is sent to its raw-text twin 0x13CBE0.
 *   - Pressing one (button handler 0x368FDC) puts the pose rows in the height list (group 0 of the maker) with the hero's pose
 *     picked; the rows' labels go from the message setter 0x3EAC74 to its raw-text twin 0x3EABA4.
 *   - The cursor moving changes the maker's pick (+0x44C); each frame (0x400FAC) a new pick goes into the live row and the model
 *     loads again, so the preview stands in it. On the second-pose page the stance motion (0x42EA28, motion 0) of the
 *     preview becomes motion 0x27, the second pose (called from mods/character_pictures, which owns that hook). On the victory-pose
 *     page it becomes motion 0x15, whose clip is the one under the cursor.
 *   - Coming back to the step menu (its setup 0x3697C0) the choice (A) or the old pose (B, 0x3FDA60 puts the saved pick back)
 *     is written into the hero's save rows and live row, and the maker's height picks get their old values, before the
 *     game fills the lists again.
 *   - In creation there is no hero yet: the choices wait here, go into the preview when its motion player is made (0x537D8C, called from
 *     mods/character_pictures) and into the new hero's row when creation ends (0x42C4D4, called from mods/body_types).
 *   - Hair: kinds 2 and 3 in the room's step list. The game finds the hero's own in the lists by itself and saves the whole look.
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
/* mods/game_texts */
int fusions_language(Context *ctx);
const char *fusions_own_text(Context *ctx, const char *const *lines);
int fusions_write_own(Context *ctx, uint32_t at, int room, const char *text);
int fusions_write_message(Context *ctx, uint32_t at, int room, uint32_t id);
/* mods/body_types */
void fusions_body_rows(Context *ctx, uint32_t maker);
int fusions_body_class(uint32_t row);

enum { LOG_LIMIT = 120 };

/* byte: 2 in the Changing Room (0x368C10 and 0x3FF2C4 take the room's step list and the hero's CRC when it is 2) */
#define MAKER_MODE 0x006FDD25u
enum { MODE_CHANGING_ROOM = 2 };

/* the step lists: 0x6FDD24 + 8 is Character Creation's, + 0xD after it the room's (literal DAT_003695a0 of 0x368FDC = 0x6FDD2C,
 * read as list[button + 0xD] in the room); 13 bytes each at most, 0xFF ends one. Creation's: height, voice, hairstyle, hair colour, face,
 * eyes, skin, top colour, bottom colour. The room's: top, top colour, bottom, bottom colour. Two buttons on a line */
#define CREATION_STEPS 0x006FDD2Cu
#define ROOM_STEPS 0x006FDD39u
enum { KIND_HEIGHT = 0, KIND_HAIRSTYLE = 2, KIND_HAIR_COLOUR = 3, STEP_SLOTS = 13 };
static const struct { uint32_t at; uint8_t game[STEP_SLOTS], ours[STEP_SLOTS]; } STEP_LISTS[] = {
    {CREATION_STEPS, {0, 1, 2, 3, 4, 5, 0xC, 9, 0xB, 0xFF}, {0, 1, 2, 3, 4, 5, 0xC, 9, 0xB, KIND_HEIGHT, KIND_HEIGHT, KIND_HEIGHT, 0xFF}},
    {ROOM_STEPS, {8, 9, 0xA, 0xB, 0xFF}, {8, 9, 0xA, 0xB, KIND_HAIRSTYLE, KIND_HAIR_COLOUR, KIND_HEIGHT, KIND_HEIGHT, KIND_HEIGHT, 0xFF}},
};

/* a button of the step menu (r1 of 0x368FDC): its name at +0x1B0 ("part_vari" for the part buttons), its place in the list at
 * +0x64 (0x368FDC reads list[*(button + 100) + 0xD]) */
enum { BUTTON_NAME = 0x1B0, BUTTON_INDEX = 0x64, EVENT_PRESS = 1 };

/* the hero: the live row (*0x6FC1D0 + 0x350) and the two rows of the save's hero record (field 0x04B8EA06 of the "character"
 * save table, +0x50 and +0xB0), as in cheats/lua/save_editor.lua; +0xA standing pose, +0xB second pose */
#define CHARACTERS_GLOBAL 0x006FC1D0u
#define SAVE_MANAGER 0x006FD854u
enum { LIVE_ROW = 0x350, ROW_POSE = 0xA, ROW_SECOND_POSE = 0xB };
/* ours: which victory pose the hero does, VICTORY_*. The two bytes after the u16 at +4C only fill the row up to the u32 at +50:
 * 0 in all 1088 rows of base_param.bin and in the save. The game copies whole rows (0x42C7E8), so the choice goes with the
 * hero's row into the save and into a battle, and a save without it, or this game without the mod, has the usual pose */
enum { ROW_VICTORY = 0x4E };
enum { VICTORY_DEFAULT, VICTORY_MEN, VICTORY_WOMEN, VICTORY_POSES, VICTORIES = VICTORY_POSES + 48 };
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
    BUILD_WANTED = 0x3801A,         /* byte: 0x3FF2C4 builds the model from the picks, creation's way */
    BUILD_CLEARS = 0x3801C,         /* byte: 0 with it, as every pick in 0x3FDD18 does */
    RACE = 0x404,                   /* int: race and gender, 0 to 8 */
    RELOAD_WANTED = 0x3801B,        /* byte, read by 0x400FAC only while ACTIVE */
    ACTIVE = 0x3801D,
    LOADED_PICK = 0x37F98,          /* int: the pick the model was loaded for; -1 never matches, so it loads again */
};

/* ours, in the height list's 0x960 bytes (0x3FE378 clears all of it when the step menu is set up again) */
enum {
    POSES = 49,                                     /* loader/character_editor.rs POSE_NAMES */
    MOST_ROWS = VICTORIES,                          /* the longest of the lists */
    OUR_ENTRIES = HEIGHT_ROWS + MOST_ROWS * ROW_SIZE,   /* {u32 size, u32 message} each */
    SIZE_ENTRY = OUR_ENTRIES + MOST_ROWS * 8 + 8,       /* stands in for a height entry whose size is not the hero's */
    OUR_MAGIC = SIZE_ENTRY + 0x10,
    TEXT_SLOTS = OUR_MAGIC + 0x10,                  /* UTF-16 texts handed to the raw-text setters */
    TEXT_SLOT = 0x40,
    TEXTS = 5,
    LIST_END = 0xE54,
    /* in creation the names of the buttons go where mods/body_types leaves room (its POSE_LABELS) */
    CREATION_LABELS = 0x680, CREATION_LABEL = 0x2A,
};
/* the game's heights, the first rows of the list: 0x3FE378 points them at its table of {u32 size, u32 message} */
#define GAME_HEIGHT_TABLE 0x005E3490u
enum { GAME_HEIGHTS = 4 };
_Static_assert(SIZE_ENTRY >= OUR_ENTRIES + MOST_ROWS * 8, "entries overlap");
_Static_assert(MOST_ROWS >= POSES, "the pose lists are longer");
_Static_assert(TEXT_SLOTS + TEXTS * TEXT_SLOT <= LIST_END, "texts run into the next list");
enum { SLOT_ROW, SLOT_STANDING_BUTTON, SLOT_SECOND_BUTTON, SLOT_VICTORY_BUTTON, SLOT_PROMPT };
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
enum { ANIMATION_CHARACTER = 0x20 }; /* in an animation object: the character it moves */
enum { MOTION_STANCE = 0, MOTION_VICTORY = 0x15, MOTION_SECOND_POSE = 0x27 };

/* the game's poses by value (loader/character_editor.rs POSE_NAMES, the same list) */
static const char *const POSE_NAMES[POSES] = {
    "Default", "Chiaotzu", "Goku SSB", "Goku SS4", "Future Trunks", "Android 17", "Jagamo", "Goten SS", "Vegeta SS4",
    "Demon King Piccolo", "Supreme Kai", "Dabura", "Gogeta SS4", "Vegeta SSB", "Kutz", "Bulla", "Marmad", "Hoycoli", "Garatz",
    "Leganon", "Goten", "Goku", "Goku SS", "Teen Gohan", "Kid Gohan", "Mibatz", "Goku (GT)", "Pan", "Vegito", "Gotenks", "Yamcha",
    "Tien", "Great Saiyaman 1", "Great Saiyaman 2", "Hercule", "Vegeta", "Nappa", "Captain Ginyu", "Guldo", "Jeice", "Burter", "Recoome",
    "Frieza", "Majin Buu: Good", "Majin Buu: Pure", "Arale", "Jaco", "Whis", "Towa",
};
/* and in the other languages: the name in the game's message file, with what we put behind it. English counts where a file has none */
static const struct { uint32_t message; const char *form; } POSE_MESSAGES[POSES] = {
    {0}, {0xCE936925}, {0x63C490AC, " SSB"}, {0x63C490AC, " SS4"}, {0x96FA43B0}, {0x92B248FB}, {0xFAC4039E}, {0x4B8FABC2, " SS"}, {0x8AEE9154, " SS4"},
    {0x0FB1799C}, {0xAF6985F6}, {0x817F21E8}, {0x449E3405, " SS4"}, {0x8AEE9154, " SSB"}, {0x4164DDBB}, {0xC8F2FC7B}, {0x241AE704}, {0xD6B60433}, {0xFDA9C787},
    {0xA835E8F9}, {0x4B8FABC2}, {0x63C490AC}, {0x63C490AC, " SS"}, {0x5EBE3BB9}, {0x397F51AB}, {0x388AF568}, {0x835A2710}, {0x2600D766}, {0x8432C87C}, {0x8EB8262F}, {0x4A3E006F},
    {0x72FE2B14}, {0x599DCED8}, {0x23DF0142}, {0x44DEF10C}, {0x8AEE9154}, {0x18C13462}, {0x0DC59FB2}, {0xF41FEC63}, {0xA32F0413}, {0x3D133FFE}, {0x03A55FEE},
    {0x6F723D58}, {0xB4A31EF6}, {0x7F05CBE3}, {0x24C30BC1}, {0x1A9CBE80}, {0x88902732}, {0x69D24974},
};
/* the victory poses before the 48, as in the save editor (VICTORY_NAMES of runtime/save_editor_window.rs) */
enum { LANGUAGES = 6 };     /* mods/game_texts: English, German, Spanish, French, Italian, Japanese. The translations are ours */
static const char *const VICTORY_NAMES[VICTORY_POSES][LANGUAGES] = {
    {"Default", "Standard", "Predeterminada", "Par défaut", "Predefinita", "ふつう"},
    {"Victory (male)", "Sieg (männlich)", "Victoria (hombre)", "Victoire (homme)", "Vittoria (uomo)", "勝利（男）"},
    {"Victory (female)", "Sieg (weiblich)", "Victoria (mujer)", "Victoire (femme)", "Vittoria (donna)", "勝利（女）"},
};
enum { PAGE_NONE, PAGE_STANDING, PAGE_SECOND, PAGE_VICTORY, PAGES };
static const char *const BUTTON_TEXT[PAGES][LANGUAGES] = {
    {""},
    {"Standing Pose", "Grundpose", "Pose de pie", "Pose debout", "Posa in piedi", "立ちポーズ"},
    {"Second Pose", "Zweite Pose", "Segunda pose", "Seconde pose", "Seconda posa", "第２ポーズ"},
    {"Victory Pose", "Siegespose", "Pose de victoria", "Pose de victoire", "Posa di vittoria", "勝利ポーズ"},
};
static const char *const PROMPT_TEXT[PAGES][LANGUAGES] = {
    {""},
    {"Choose a standing pose!", "Wähle eine Grundpose!", "¡Elige una pose de pie!", "Choisis une pose debout !", "Scegli una posa in piedi!",
     "立ちポーズを選ぼう！"},
    {"Choose a second pose!", "Wähle eine zweite Pose!", "¡Elige una segunda pose!", "Choisis une seconde pose !", "Scegli una seconda posa!",
     "第２ポーズを選ぼう！"},
    {"Choose a victory pose!", "Wähle eine Siegespose!", "¡Elige una pose de victoria!", "Choisis une pose de victoire !", "Scegli una posa di vittoria!",
     "勝利ポーズを選ぼう！"},
};
static const char *const PAGE_NAME[] = {"no", "standing pose", "second pose", "victory pose"};
static const uint32_t PAGE_FIELD[] = {0, ROW_POSE, ROW_SECOND_POSE, ROW_VICTORY};
static const int PAGE_ROWS[] = {0, POSES, POSES, VICTORIES};

static struct {
    uint32_t maker;
    int page;                       /* PAGE_*: which pose list is open */
    int labels;                     /* our step buttons labelled since the menu's setup */
    int original, previewed;        /* the pose when the page opened, the one the preview shows */
    int chosen[PAGES];              /* creation: what was chosen for the new hero, one more than the pose; 0: the race's own */
    uint32_t chosen_maker, chosen_race; /* for this maker and this race and gender */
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

static const char *row_name(int page, uint32_t row) {
    if (page != PAGE_VICTORY) return POSE_NAMES[row];
    return row < VICTORY_POSES ? VICTORY_NAMES[row][0] : POSE_NAMES[row - VICTORY_POSES + 1];
}

/* for the console's Save Editor: what a value of a pose, or of the victory pose, is called; 0 behind the last */
const char *fusions_pose_name(int victory, int row) {
    return row < 0 || row >= (victory ? VICTORIES : POSES) ? 0 : row_name(victory ? PAGE_VICTORY : PAGE_STANDING, (uint32_t)row);
}

static int has_our_rows(Context *ctx, uint32_t maker) {
    return maker && state.page != PAGE_NONE && mem_read32(ctx, maker + OUR_MAGIC) == MAGIC;
}

/* our texts, all in the maker; 0x13CBE0 and 0x3EABA4 copy what they are given */
static uint32_t write_text(Context *ctx, uint32_t maker, int slot, const char *text) {
    uint32_t at = maker + TEXT_SLOTS + slot * TEXT_SLOT;
    mem_write16(ctx, at + 2 * fusions_write_own(ctx, at, TEXT_SLOT / 2 - 1, text), 0);
    return at;
}

static uint32_t write_label(Context *ctx, uint32_t maker, int page) {
    const char *text = fusions_own_text(ctx, BUTTON_TEXT[page]);
    if (mem_read8(ctx, MAKER_MODE) == MODE_CHANGING_ROOM) return write_text(ctx, maker, SLOT_STANDING_BUTTON + page - PAGE_STANDING, text);
    uint32_t at = maker + CREATION_LABELS + (page - PAGE_STANDING) * CREATION_LABEL;
    mem_write16(ctx, at + 2 * fusions_write_own(ctx, at, CREATION_LABEL / 2 - 1, text), 0);
    return at;
}

/* a row's name in the game's language */
static uint32_t write_row(Context *ctx, uint32_t maker, int page, uint32_t row) {
    if (row < VICTORY_POSES && (page == PAGE_VICTORY || !row)) return write_text(ctx, maker, SLOT_ROW, fusions_own_text(ctx, VICTORY_NAMES[row]));
    uint32_t pose = page == PAGE_VICTORY ? row - VICTORY_POSES + 1 : row, at = maker + TEXT_SLOTS + SLOT_ROW * TEXT_SLOT;
    int most = TEXT_SLOT / 2 - 1, count = fusions_language(ctx) ? fusions_write_message(ctx, at, most, POSE_MESSAGES[pose].message) : 0;
    if (!count) return write_text(ctx, maker, SLOT_ROW, POSE_NAMES[pose]);
    if (POSE_MESSAGES[pose].form) count += fusions_write_own(ctx, at + 2 * count, most - count, POSE_MESSAGES[pose].form);
    mem_write16(ctx, at + 2 * count, 0);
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

/* the maker of this frame is still one: its height list is the game's or ours */
static int maker_lives(Context *ctx) {
    return state.maker && (mem_read32(ctx, state.maker + HEIGHT_ROWS + ROW_ENTRY) == GAME_HEIGHT_TABLE || mem_read32(ctx, state.maker + OUR_MAGIC) == MAGIC);
}

/* creation: another maker, race or gender starts with its own poses again, as the game does with everything else */
static void check_chosen(Context *ctx) {
    uint32_t race = mem_read32(ctx, state.maker + RACE);
    if (state.chosen_maker == state.maker && state.chosen_race == race) return;
    memset(state.chosen, 0, sizeof state.chosen);
    state.chosen_maker = state.maker;
    state.chosen_race = race;
}

/* the character object's fields, 0x386710 copies them from the row */
enum { CHARACTER_POSE = 0x170, CHARACTER_SECOND_POSE = 0x174, CHARACTER_BODY_CLASS = 0x184 };

/* creation: the pose of the page now, the race's own from the preview when none was chosen */
static int current_choice(Context *ctx, int page) {
    check_chosen(ctx);
    if (state.chosen[page]) return state.chosen[page] - 1;
    uint32_t character = mem_read32(ctx, state.maker + MAKER_MODEL + MODEL_CHARACTER);
    if (page == PAGE_VICTORY || !character) return 0;
    return (int)mem_read32(ctx, character + (page == PAGE_SECOND ? CHARACTER_SECOND_POSE : CHARACTER_POSE));
}

/* the pose page opens: its rows in the height list, the hero's pose picked */
static void open_page(Context *ctx, int page) {
    uint32_t maker = state.maker, row = live_row(ctx);
    int room = in_changing_room(ctx);
    if (!maker || (room && !row)) {
        LOG("no maker (%08X) or live row (%08X): the page shows the height rows\n", maker, row);
        return;
    }
    int current = room ? mem_read8(ctx, row + PAGE_FIELD[page]) : current_choice(ctx, page);
    if (current < 0 || current >= PAGE_ROWS[page]) current = 0;
    /* in creation every row stands for the height that is picked; in the room the guard at 0x400B68 puts the hero's size in */
    uint32_t picked = mem_read32(ctx, maker + HEIGHT_PICKED), size = 0;
    uint32_t height = picked < (LIST_END - HEIGHT_ROWS) / ROW_SIZE ? mem_read32(ctx, maker + HEIGHT_ROWS + picked * ROW_SIZE + ROW_ENTRY) : 0;
    if (!room && height) size = mem_read32(ctx, height);
    state.saved_picked = mem_read32(ctx, maker + HEIGHT_PICKED);
    state.saved_saved = mem_read32(ctx, maker + HEIGHT_SAVED);
    state.saved_index = mem_read32(ctx, maker + PICKED_INDEX);
    for (uint32_t i = 0; i < (uint32_t)PAGE_ROWS[page]; i++) {
        uint32_t entry = maker + OUR_ENTRIES + i * 8, list_row = maker + HEIGHT_ROWS + i * ROW_SIZE;
        mem_write32(ctx, entry, size);
        mem_write32(ctx, entry + 4, OUR_MESSAGES + i);
        mem_write32(ctx, list_row + ROW_ENTRY, entry);
        mem_write32(ctx, list_row + ROW_INDEX, i);
        mem_write8(ctx, list_row + ROW_ON, 1);
    }
    mem_write32(ctx, maker + HEIGHT_COUNT, (uint32_t)PAGE_ROWS[page]);
    mem_write32(ctx, maker + HEIGHT_PICKED, (uint32_t)current);
    mem_write32(ctx, maker + HEIGHT_SAVED, (uint32_t)current);
    mem_write32(ctx, maker + OUR_MAGIC, MAGIC);
    state.page = page;
    state.original = state.previewed = current;
    ask_reload();
    LOG("%s page opens on maker %08X: pose %d (height picks were %d/%d)\n", PAGE_NAME[page],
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
        if (chosen < 0 || chosen >= PAGE_ROWS[page]) chosen = state.original;
        int room = in_changing_room(ctx);
        if (room) write_pose(ctx, live_row(ctx), page, chosen);
        if (chosen != state.original) {
            uint32_t record = room ? hero_record(ctx) : 0;
            for (unsigned i = 0; record && i < sizeof HERO_ROWS / sizeof *HERO_ROWS; i++) write_pose(ctx, record + HERO_ROWS[i], page, chosen);
            if (!room) state.chosen[page] = chosen + 1;
            LOG("%s %d -> %d (save record %08X)\n", PAGE_NAME[page], state.original, chosen, record);
        } else {
            LOG("%s stays %d\n", PAGE_NAME[page], chosen);
        }
        for (uint32_t i = 0; i < GAME_HEIGHTS; i++) {   /* as 0x3FE378 writes them; it runs again for another race only */
            mem_write32(ctx, maker + HEIGHT_ROWS + i * ROW_SIZE + ROW_ENTRY, GAME_HEIGHT_TABLE + i * 8);
            mem_write32(ctx, maker + HEIGHT_ROWS + i * ROW_SIZE + ROW_INDEX, i);
        }
        mem_write32(ctx, maker + HEIGHT_COUNT, GAME_HEIGHTS);
        mem_write32(ctx, maker + HEIGHT_PICKED, state.saved_picked);
        mem_write32(ctx, maker + HEIGHT_SAVED, state.saved_saved);
        mem_write32(ctx, maker + PICKED_INDEX, state.saved_index);
        mem_write32(ctx, maker + OUR_MAGIC, 0);
        fusions_body_rows(ctx, maker);
    }
    state.page = PAGE_NONE;
    ask_reload();
}

/* ---- for mods/character_pictures (it owns 0x42EA28): the preview plays the pose of its page ---- */
static int is_preview(Context *ctx, uint32_t character) {
    return character && maker_lives(ctx) &&
           character == mem_read32(ctx, state.maker + MAKER_MODEL + MODEL_CHARACTER);
}

void fusions_pose_motion(Context *ctx) {
    if (!enabled() || (state.page != PAGE_SECOND && state.page != PAGE_VICTORY) || ctx->r[1] != 0 || ctx->r[2] != MOTION_STANCE) return;
    if (!has_our_rows(ctx, state.maker) || !is_preview(ctx, ctx->r[0])) return;
    ctx->r[2] = state.page == PAGE_VICTORY ? MOTION_VICTORY : MOTION_SECOND_POSE;
    LOG("preview %08X plays the %s\n", ctx->r[0], PAGE_NAME[state.page]);
}

/* and at 0x537D8C, which it owns too: creation's preview gets its poses and body class before its motions are looked up. The room's has
 * them from the hero's row */
void fusions_creation_character(Context *ctx, uint32_t character) {
    if (game_code_only() || in_changing_room(ctx) || !is_preview(ctx, character)) return;
    int open = has_our_rows(ctx, state.maker);
    int class_ = fusions_body_class(open ? state.saved_picked : mem_read32(ctx, state.maker + HEIGHT_PICKED));
    if (class_ >= 0) mem_write32(ctx, character + CHARACTER_BODY_CLASS, (uint32_t)class_);
    if (!enabled()) return;
    check_chosen(ctx);
    for (int page = PAGE_STANDING; page <= PAGE_SECOND; page++) {
        int pose = open && state.page == page ? state.previewed : state.chosen[page] - 1;
        if (pose >= 0) mem_write32(ctx, character + (page == PAGE_SECOND ? CHARACTER_SECOND_POSE : CHARACTER_POSE), (uint32_t)pose);
    }
    LOG("creation's preview %08X: poses %d and %d, body class %d\n", character, mem_read32(ctx, character + CHARACTER_POSE),
        mem_read32(ctx, character + CHARACTER_SECOND_POSE), mem_read32(ctx, character + CHARACTER_BODY_CLASS));
}

/* creation ends (0x42C4D4, mods/body_types owns it): the new hero's row, copied into the save after this */
void fusions_pose_finish(Context *ctx, uint32_t row) {
    if (enabled() && state.maker && state.chosen_maker == state.maker)
        for (int page = PAGE_STANDING; page < PAGES; page++)
            if (state.chosen[page]) write_pose(ctx, row, page, state.chosen[page] - 1);
    LOG("new hero's row %08X: poses %d, %d, %d\n", row, mem_read8(ctx, row + ROW_POSE), mem_read8(ctx, row + ROW_SECOND_POSE), mem_read8(ctx, row + ROW_VICTORY));
    state.chosen_maker = 0;     /* the next one starts anew */
}

/* the game forgets every pick, on the way back from the step menu to the choice of the race */
RECOMP_OVERRIDE(0x003FE2C8) {
    state.chosen_maker = 0;
    TAIL_CALL(RECOMP_ORIGINAL(0x003FE2C8));
}

/* ---- the victory pose ----
 * After a won battle (scene btl_wn_0000) the hero plays motion 0x15, the four others 0x27. 0x409FBC makes a clip of a motion with
 * motion_change_param.bin: 0x15 is clip 0x15 for men and 0x17 for women. For the hero it answers with the chosen clip here. */
enum { CLIP_VICTORY_MEN = 0x15, CLIP_VICTORY_WOMEN = 0x17 };

/* the clip of a pose value 1-48, the rows of motion 0x27 in motion_change_param.bin */
static uint32_t pose_clip(int pose) {
    static const uint8_t last[] = {0xFB, 0x05, 0x0B};
    if (pose <= 16) return 0xAC + pose - 1;
    if (pose <= 45) return 0xDB + pose - 17;
    return pose == 46 ? last[0] : 0x100u + last[pose - 46];
}

static uint32_t victory_clip(int victory) {
    if (victory == VICTORY_MEN) return CLIP_VICTORY_MEN;
    if (victory == VICTORY_WOMEN) return CLIP_VICTORY_WOMEN;
    return pose_clip(victory - VICTORY_POSES + 1);
}

/* the battle characters made from a row with a choice, the newest last over the oldest */
static struct { uint32_t character; int victory; } winners[8];
static unsigned next_winner;

static void remember_winner(uint32_t character, int victory) {
    enum { MOST = sizeof winners / sizeof *winners };
    unsigned at = 0;
    while (at < MOST && winners[at].character != character) at++;
    if (at == MOST) {
        if (!victory) return;
        at = next_winner++ % MOST;
    }
    winners[at].character = victory ? character : 0;
    winners[at].victory = victory;
}

static int victory_of(uint32_t character) {
    for (unsigned i = 0; i < sizeof winners / sizeof *winners; i++)
        if (winners[i].character == character) return winners[i].victory;
    return VICTORY_DEFAULT;
}

/* (character, base_param row): gender, poses, race and body class of a battle's character, from its row */
RECOMP_OVERRIDE(0x00409EF8) {
    uint32_t row = ctx->r[1], record = row == live_row(ctx) ? hero_record(ctx) : 0;
    /* the live row can be an EX fusion's, which the game makes without a choice: the hero's own row has it */
    if (record) row = record + HERO_ROWS[0];
    int victory = enabled() ? mem_read8(ctx, row + ROW_VICTORY) : 0;
    remember_winner(ctx->r[0], victory < VICTORIES ? victory : VICTORY_DEFAULT);
    LOG("battle character %08X from row %08X (the hero's is %08X), victory pose %d\n", ctx->r[0], ctx->r[1], live_row(ctx), victory);
    TAIL_CALL(RECOMP_ORIGINAL(0x00409EF8));
}

/* (animation, -, value, back): the callback at animation +0x5C, called by 0x517158 for every motion a character starts. back 0: the clip
 * for a motion number, else the motion number of a clip. The character is at animation +0x20 */
RECOMP_OVERRIDE(0x00409FBC) {
    if (ctx->r[2] == MOTION_SECOND_POSE && !ctx->r[3]) {
        uint32_t character = mem_read32(ctx, ctx->r[0] + ANIMATION_CHARACTER);
        LOG("second pose of %08X, value %d, from %08X\n", character, mem_read32(ctx, character + CHARACTER_SECOND_POSE), ctx->r[14]);
    }
    if (ctx->r[2] == MOTION_VICTORY && !ctx->r[3] && enabled()) {
        uint32_t character = mem_read32(ctx, ctx->r[0] + ANIMATION_CHARACTER);
        int victory = state.page == PAGE_VICTORY && has_our_rows(ctx, state.maker) && is_preview(ctx, character) ? state.previewed : victory_of(character);
        LOG("victory motion of %08X, choice %d, from %08X\n", character, victory, ctx->r[14]);
        if (victory != VICTORY_DEFAULT) {
            ctx->r[0] = victory_clip(victory);
            RETURN_TO(ctx->r[14]);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00409FBC));
}

/* ---- the game ---- */

/* the step menu's setup (vtable 0x6D8548 slot 9): on opening it and again on coming back from a part page */
RECOMP_OVERRIDE(0x003697C0) {
    if (state.page != PAGE_NONE) close_page(ctx);
    state.labels = 0;
    for (unsigned i = 0; i < sizeof STEP_LISTS / sizeof *STEP_LISTS; i++) {
        const uint8_t *becomes = enabled() ? STEP_LISTS[i].ours : STEP_LISTS[i].game;
        if (same_bytes(ctx, STEP_LISTS[i].at, becomes, STEP_SLOTS)) continue;
        write_bytes(ctx, STEP_LISTS[i].at, becomes, STEP_SLOTS);
        LOG("step list %08X %s\n", STEP_LISTS[i].at, enabled() ? "gets our buttons" : "is the game's again");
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
    if (ctx->r[2] == EVENT_PRESS && enabled() && button && is_part_button(ctx, button)) {
        uint32_t index = mem_read32(ctx, button + BUTTON_INDEX), steps = in_changing_room(ctx) ? ROOM_STEPS : CREATION_STEPS;
        if (index < STEP_SLOTS && mem_read8(ctx, steps + index) == KIND_HEIGHT) {
            /* the pages in the order of their buttons; creation's first one is the height page itself */
            int page = in_changing_room(ctx) ? PAGE_STANDING : PAGE_NONE;
            for (uint32_t before = 0; before < index; before++)
                if (mem_read8(ctx, steps + before) == KIND_HEIGHT) page++;
            if (page > PAGE_NONE && page < PAGES) open_page(ctx, page);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00368FDC));
}

/* the message setter of panes (pane, message, ?, ?, message file on the stack): our buttons' labels and the page's prompt */
RECOMP_OVERRIDE(0x0013CC0C) {
    uint32_t message = ctx->r[1];
    if ((message == HEIGHT_TITLE || message == HEIGHT_PROMPT) && enabled() && state.maker) {
        if (message == HEIGHT_TITLE) {
            int page = state.labels + (in_changing_room(ctx) ? PAGE_STANDING : PAGE_NONE);    /* creation's first one is its own */
            if (page < PAGES) state.labels++;
            if (page > PAGE_NONE && page < PAGES) return set_text_instead(ctx, write_label(ctx, state.maker, page), SET_TEXT_BUTTON);
        } else if (state.page != PAGE_NONE)
            return set_text_instead(ctx, write_text(ctx, state.maker, SLOT_PROMPT, fusions_own_text(ctx, PROMPT_TEXT[state.page])), SET_TEXT_BUTTON);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0013CC0C));
}

/* a list row's label by message (row, message, selected, 0, 0 on the stack): our rows get the pose's name */
RECOMP_OVERRIDE(0x003EAC74) {
    uint32_t pose = ctx->r[1] - OUR_MESSAGES;
    if (pose < MOST_ROWS && enabled() && has_our_rows(ctx, state.maker) && pose < (uint32_t)PAGE_ROWS[state.page])
        return set_text_instead(ctx, write_row(ctx, state.maker, state.page, pose), SET_TEXT_ROW);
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
                if (entry >= maker + OUR_ENTRIES && entry < maker + OUR_ENTRIES + MOST_ROWS * 8) {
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
        if (picked >= 0 && picked < PAGE_ROWS[state.page] && picked != state.previewed) {
            if (in_changing_room(ctx)) write_pose(ctx, live_row(ctx), state.page, picked);
            state.previewed = picked;
            ask_reload();
        }
    }
    if (state.reload > 0 && --state.reload == 0) {
        if (mem_read8(ctx, maker + ACTIVE)) {
            mem_write8(ctx, maker + (in_changing_room(ctx) ? RELOAD_WANTED : BUILD_WANTED), 1);
            if (!in_changing_room(ctx)) mem_write8(ctx, maker + BUILD_CLEARS, 0);
            mem_write32(ctx, maker + LOADED_PICK, 0xFFFFFFFFu);
        } else {
            LOG("maker %08X not active (+0x3801D == 0): no reload\n", maker);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00400FAC));
}

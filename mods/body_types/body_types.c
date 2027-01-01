/* Mod: Character Creation's "Height" page becomes "Body Type" and offers every body the game's characters have, not only
 * its four heights. Addresses and offsets are v2.2.0's.
 *
 * How the game does heights: the maker object (r0 of 0x3FE378 and 0x3FF6C0) keeps a list of 200 rows for each
 * page. 0x3FE378 fills the height list with 4 rows, each a pointer to an entry of the table at 0x5E3490 ({u32 size, u32 message
 * of its name}), the row's index and a byte 1; the list's row count is at +0x4C0. The generic part page (vtable 0x6D858C,
 * 0x36A05C builds its list) shows them; a pick stores the row index at +0x44C (0x3FDD18 case 2). 0x400B68 puts the picked
 * entry's size into the look the preview (0x3FF2C4) and the finished character (0x3FF6C0) are built from. A body is that size
 * plus the body class of the character's row (+9 of base_param), which creation copies from the race's template row.
 *
 * This keeps the game's 4 rows and adds 15 more bodies after them, all with characters who have that body behind the name. Their entries and names live in rows of the height
 * list that are never used (21 to 199), so they go when the maker goes, and nothing refers to them after that. The names are
 * served through the game's text lookup (0x170598) under ids of our own; the page's title and prompt get new texts the same
 * way while a maker with our rows is alive. A body of another class is written into the character's row when creation ends
 * (0x3FF6C0 hands the row to 0x42C4D4 before copying it into the save), and into the preview when its motion player is made
 * (mods/pose_options, which does the same with the poses).
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way
 *   FUSIONS_BODY_LOG=1          what it did, on stderr, LOG_LIMIT lines at most */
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
/* mods/pose_options: the poses chosen in creation go into the same row */
void fusions_pose_finish(Context *ctx, uint32_t row);

enum { LOG_LIMIT = 100 };

/* ---- the maker object ---- */
enum {
    KIND = 0x4BC,                   /* byte: which page is open; 0 = the height page (0x4011B0 maps it to category 2) */
    KIND_HEIGHT = 0,
    HEIGHT_COUNT = 0x4C0,           /* int: rows in the height list, 0x3FE378 sets 4 */
    HEIGHT_ROWS = 0x4F4,            /* 200 rows of ROW_SIZE; the next list starts at 0xE54 */
    ROW_SIZE = 0xC,
    ROW_ENTRY = 0x0,                /* pointer to {u32 size, u32 message} */
    ROW_INDEX = 0x4,
    ROW_ON = 0x8,                   /* byte, 0x3FE378 writes 1 */
    HEIGHT_PICKED = 0x44C,          /* int: row index of the pick, 0x400B68 reads the entry through it */
    GAME_HEIGHTS = 4,
    GAME_HEIGHT_TABLE = 0x5E3490,   /* the game's 4 entries (literal at 0x3FEA94); row 0 points at it */

    /* ours, in rows 21..199 of the height list (0x5F0..0xE54), which the game never fills */
    OUR_MAGIC = 0x600,              /* u32 MAGIC: this maker has our rows */
    OUR_ENTRIES = 0x608,            /* BODIES entries of 8 bytes, like the game's table */
    POSE_LABELS = 0x680,            /* mods/pose_options puts the names of its three buttons between the two */
    OUR_TEXTS = 0x700,              /* TEXT_SLOT bytes each: the names, the game's own four, then the title and the prompt */
    TEXT_SLOT = 0x58,               /* 43 UTF-16 letters and the ending */
    OUR_END = 0xE54,
};
#define MAGIC 0xB0D1E5u

/* the text lookup: f(messages, id) -> address of the UTF-16 text, 0 for none */
#define FIND_TEXT 0x00170598u
/* the step table 0x5E3400 gives the height page these: "Height", "Choose your height!" */
#define TITLE_MESSAGE 0xA98B157Bu
#define PROMPT_MESSAGE 0xC2D0FF9Eu
/* ids of our own names: not in the game's message file (its ids are CRC-32s, these are only looked for while we serve them) */
#define OUR_MESSAGES 0xB0D1E500u

/* 0x3FF6C0's call of 0x42C4D4 with the new character's row (sp + 0x2E8): where it returns to */
#define FINISH_ROW_CALL_RETURN 0x003FFC7Cu
enum { ROW_BODY_CLASS = 0x9 };

/* the 15 bodies after the game's 4 heights (class 0, sizes 0..3): body class (+9 of the row) and look size (+0x114 of a look).
 * The pairs are every one the game's characters have (loader/character_editor.rs BODY_NAMES) except (0,5) and (2,3): their
 * names were "Small" and "Huge", the same as two of the game's heights, and in the picker they looked the same (user test
 * 2026-12-21), so they are left out. Names: Title Case; five renamed by the user on 2026-12-21, same in the loader.
 * The names in the other languages are ours. The characters are the first ones of base_param.bin with that body, by the message of
 * their name; Character List No. behind each */
enum { NOBODY = 0, LANGUAGES = 6, EXAMPLES = 2 };
typedef struct { uint8_t class_, size; const char *name[LANGUAGES]; uint32_t examples[EXAMPLES]; } Body;
static const Body bodies[] = {
    {0, 4, {"Fat Bottom", "Breite Hüften", "Caderas anchas", "Hanches larges", "Fianchi larghi", "おしりが大きい"},
     {0xFAF693E9, 0xF5CC82E3}},     /* 230 Macaroo, 288 Parl */
    {0, 6, {"Small Girl", "Kleines Mädchen", "Niña pequeña", "Petite fille", "Bambina", "小さな女の子"},
     {0x2600D766, NOBODY}},         /* 52 Pan */
    {0, 7, {"Chumbawumba", 0, 0, 0, 0, "チャンバワンバ"}, {0x04D19D24, NOBODY}},     /* 313 Lugo */
    {0, 8, {"Stocky", "Stämmig", "Robusto", "Trapu", "Tozzo", "ずんぐり"}, {0x33F31A48, NOBODY}}, /* 133 Reguldo */
    {0, 9, {"Big And Muscular", "Groß und muskulös", "Grande y musculoso", "Grand et musclé", "Grande e muscoloso", "大きくて筋肉質"},
     {0x18C13462, 0x03A55FEE}},     /* 58 Nappa, 68 Recoome */
    {0, 10, {"Small Creature", "Kleines Wesen", "Criatura pequeña", "Petite créature", "Piccola creatura", "小さな生き物"},
     {0x550B17DD, NOBODY}},         /* 60 Saibaman */
    {0, 11, {"Big Boned", "Schwere Knochen", "Huesos anchos", "Forte ossature", "Ossa grosse", "骨太"}, {0x982C65F1, NOBODY}}, /* 76 Android 19 */
    {0, 15, {"Child", "Kind", "Infantil", "Enfant", "Bambino", "子ども"}, {0x4B8FABC2, NOBODY}},         /* 22 Goten */
    {0, 16, {"Tiny", "Winzig", "Diminuto", "Minuscule", "Minuscolo", "とても小さい"}, {0xCE936925, NOBODY}}, /* 48 Chiaotzu */
    {0, 18, {"Giant", "Riese", "Gigante", "Géant", "Gigante", "ジャイアント"}, {0x99C6B9B9, NOBODY}},   /* 101 Magetta */
    {1, 4, {"Fat", "Dick", "Gordo", "Gros", "Grasso", "太め"}, {0xB4A31EF6, NOBODY}},                /* 85 Majin Buu: Good */
    {1, 7, {"Very Fat", "Sehr dick", "Muy gordo", "Très gros", "Molto grasso", "とても太い"}, {0x0AC62778, NOBODY}}, /* 63 Dodoria */
    {1, 8, {"Short And Wide", "Klein und breit", "Bajo y ancho", "Petit et large", "Basso e largo", "低くて広い"},
     {0xF41FEC63, NOBODY}},         /* 65 Guldo */
    {1, 14, {"Core Day", 0, 0, 0, 0, "コアデー"}, {0x32610F5D, NOBODY}},                    /* 96 Champa */
    {1, 17, {"Gorilla", 0, 0, "Gorille", 0, "ゴリラ"}, {0xF981380D, NOBODY}},                    /* 102 Botamo */
};
/* the game's four, by the messages of its table 0x5E3490: "Small", "Normal", "Large", "Huge" */
static const struct { uint32_t name, examples[EXAMPLES]; } heights[GAME_HEIGHTS] = {
    {0x3864C07D, {0x04B75603, 0x70601F6E}},     /* 43 Krillin, 17 Gohan */
    {0xA16D91C7, {0x171612FC, NOBODY}},         /* 2 Pinich */
    {0xD66AA151, {0x63C490AC, 0x8AEE9154}},     /* 4 Goku, 24 Vegeta; his own name message, 0x89C6A4DA, came with 2.2.0 to Japan */
    {0x480E34F2, {0x7E0C14A3, 0x0DC59FB2}},     /* 83 Cell, 64 Captain Ginyu */
};
enum { BODIES = sizeof bodies / sizeof *bodies, ROWS = GAME_HEIGHTS + BODIES };
static const char *const TITLE[LANGUAGES] = {"Body Type", "Körperbau", "Complexión", "Morphologie", "Corporatura", "体型"};
static const char *const PROMPT[LANGUAGES] = {"Choose your body type!", "Wähle deinen Körperbau!", "¡Elige tu complexión!",
    "Choisis ta morphologie !", "Scegli la corporatura!", "体型を選ぼう！"};
enum { HEIGHT_TEXT = BODIES, TITLE_TEXT = HEIGHT_TEXT + GAME_HEIGHTS, PROMPT_TEXT, TEXTS };

_Static_assert(OUR_MAGIC >= HEIGHT_ROWS + ROWS * ROW_SIZE, "our data would overlap the rows we use");
_Static_assert(OUR_ENTRIES + BODIES * 8 <= POSE_LABELS, "entries overlap the texts");
_Static_assert(OUR_TEXTS + TEXTS * TEXT_SLOT <= OUR_END, "texts run into the next list");

static struct {
    uint32_t maker;                 /* the last maker we put our rows into */
    int pending_class;              /* -1, or the class 0x3FF6C0 is to write into the new character's row */
    int lines;
} state = {0, -1, 0};

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known && !fusions_feature_off("body_types");
}

#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_BODY_LOG") != 0; \
    if (wanted && state.lines < LOG_LIMIT) { state.lines++; fprintf(stderr, "body types: " __VA_ARGS__); fflush(stderr); } \
} while (0)

/* one of our slots: own words, or a message of the game's, and the characters who have that body behind it: "Tiny (Chiaotzu)".
 * A second one only where the line stays short enough to be read in the list */
enum { SLOT_LETTERS = TEXT_SLOT / 2 - 1, LINE_LETTERS = 30 };
static void write_slot(Context *ctx, uint32_t maker, int slot, const char *const *own, uint32_t message, const uint32_t *examples) {
    uint32_t at = maker + OUR_TEXTS + slot * TEXT_SLOT;
    int count = own ? fusions_write_own(ctx, at, SLOT_LETTERS, fusions_own_text(ctx, own)) : fusions_write_message(ctx, at, SLOT_LETTERS, message);
    for (int i = 0, shown = 0; examples && i < EXAMPLES && examples[i]; i++) {
        int more = count - shown;       /* the next one goes over the bracket that closes */
        more += fusions_write_own(ctx, at + 2 * more, SLOT_LETTERS - more, shown ? ", " : " (");
        int name = fusions_write_message(ctx, at + 2 * more, SLOT_LETTERS - more, examples[i]);
        if (!name) {            /* not in this version of the game */
            if (shown) fusions_write_own(ctx, at + 2 * (count - 1), 1, ")");
            continue;
        }
        if (more + name + 1 > (shown ? LINE_LETTERS : SLOT_LETTERS)) {
            if (shown) fusions_write_own(ctx, at + 2 * (count - 1), 1, ")");
            break;
        }
        count = more + name;
        count += fusions_write_own(ctx, at + 2 * count, 1, ")");
        shown = 1;
    }
    mem_write16(ctx, at + 2 * count, 0);
}

static int has_our_rows(Context *ctx, uint32_t maker) {
    return maker && mem_read32(ctx, maker + OUR_MAGIC) == MAGIC;
}

/* the maker's mode byte, 2 in the Changing Room (0x368C10 takes the room's step list when it is 2). The room has no height
 * page of its own; mods/pose_options lends that page to the poses and needs its rows untouched, so nothing here runs there */
#define MAKER_MODE 0x006FDD25u
enum { MODE_CHANGING_ROOM = 2 };
static int in_changing_room(Context *ctx) {
    return mem_read8(ctx, MAKER_MODE) == MODE_CHANGING_ROOM;
}

/* entries, names and rows 4..20; the row count only while the height page is built, 0x3FE378 sets it back to 4 */
static void put_rows(Context *ctx, uint32_t maker) {
    if (!has_our_rows(ctx, maker)) {
        for (uint32_t i = 0; i < BODIES; i++) {
            mem_write32(ctx, maker + OUR_ENTRIES + i * 8, bodies[i].size);
            mem_write32(ctx, maker + OUR_ENTRIES + i * 8 + 4, OUR_MESSAGES + i);
            write_slot(ctx, maker, i, bodies[i].name, 0, bodies[i].examples);
        }
        for (int i = 0; i < GAME_HEIGHTS; i++) write_slot(ctx, maker, HEIGHT_TEXT + i, 0, heights[i].name, heights[i].examples);
        write_slot(ctx, maker, TITLE_TEXT, TITLE, 0, 0);
        write_slot(ctx, maker, PROMPT_TEXT, PROMPT, 0, 0);
        mem_write32(ctx, maker + OUR_MAGIC, MAGIC);
        LOG("maker %08X: our %d bodies written\n", maker, BODIES);
    }
    for (uint32_t i = 0; i < BODIES; i++) {
        uint32_t row = maker + HEIGHT_ROWS + (GAME_HEIGHTS + i) * ROW_SIZE;
        mem_write32(ctx, row + ROW_ENTRY, maker + OUR_ENTRIES + i * 8);
        mem_write32(ctx, row + ROW_INDEX, GAME_HEIGHTS + i);
        mem_write8(ctx, row + ROW_ON, 1);
    }
    state.maker = maker;
}

/* for mods/pose_options: the height list is as the game and this mod want it again */
void fusions_body_rows(Context *ctx, uint32_t maker) {
    if (enabled() && !in_changing_room(ctx)) put_rows(ctx, maker);
}

/* for mods/pose_options: the body class of a row of the height list, -1 for the game's own rows */
int fusions_body_class(uint32_t row) {
    return enabled() && row >= GAME_HEIGHTS && row < ROWS ? bodies[row - GAME_HEIGHTS].class_ : -1;
}

/* 0x3FE378 fills the maker's lists when the race changes, the first time too. It zeroes 0x37AD4 bytes from +0x4C0 first
 * (0x301E60 at 0x3FE3BC), so our rows go in after that: at its call of 0x386CE0(maker + 0x88, ...), which comes after the
 * clear and before it writes rows 0..3 (it touches no row past 3). Our texts are then there before the step menu asks */
#define LISTS_FILLED_RETURN 0x003FE46Cu
enum { MAKER_MODEL = 0x88 };
RECOMP_OVERRIDE(0x00386CE0) {
    if (ctx->r[14] == LISTS_FILLED_RETURN && enabled() && !in_changing_room(ctx)) put_rows(ctx, ctx->r[0] - MAKER_MODEL);
    TAIL_CALL(RECOMP_ORIGINAL(0x00386CE0));
}

/* the generic part page builds its list from the row count: the height page gets all of ours */
RECOMP_OVERRIDE(0x0036A05C) {
    /* row 0 still pointing at the game's table: state.maker is a maker that is still alive */
    if (enabled() && !in_changing_room(ctx) && state.maker && mem_read32(ctx, state.maker + HEIGHT_ROWS + ROW_ENTRY) == GAME_HEIGHT_TABLE
        && mem_read8(ctx, state.maker + KIND) == KIND_HEIGHT) {
        put_rows(ctx, state.maker);
        mem_write32(ctx, state.maker + HEIGHT_COUNT, ROWS);
        LOG("height page opens on maker %08X: %d rows\n", state.maker, ROWS);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0036A05C));
}

/* the text lookup: our names, and the page's new title and prompt, while the maker that holds them is alive; the game's four names
 * with their characters only on the page itself, they are plain words like "Normal" */
RECOMP_OVERRIDE(0x00170598) {
    uint32_t id = ctx->r[1];
    int text = -1;
    if (id - OUR_MESSAGES < BODIES) text = id - OUR_MESSAGES;
    else if (id == TITLE_MESSAGE) text = TITLE_TEXT;
    else if (id == PROMPT_MESSAGE) text = PROMPT_TEXT;
    else for (int i = 0; i < GAME_HEIGHTS; i++) if (id == heights[i].name) text = HEIGHT_TEXT + i;
    if (text >= HEIGHT_TEXT && text < TITLE_TEXT && (!state.maker || mem_read8(ctx, state.maker + KIND) != KIND_HEIGHT)) text = -1;
    if (text >= 0 && enabled() && !in_changing_room(ctx) && has_our_rows(ctx, state.maker)) {
        ctx->r[0] = state.maker + OUR_TEXTS + text * TEXT_SLOT;
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00170598));
}

/* creation ends: remember the class of the picked body for the row 0x42C4D4 gets next */
RECOMP_OVERRIDE(0x003FF6C0) {
    uint32_t maker = ctx->r[0];
    state.pending_class = -1;
    if (enabled() && has_our_rows(ctx, maker)) {
        uint32_t picked = mem_read32(ctx, maker + HEIGHT_PICKED);
        if (picked >= GAME_HEIGHTS && picked < ROWS) state.pending_class = bodies[picked - GAME_HEIGHTS].class_;
        LOG("creation ends with row %u%s\n", picked, state.pending_class >= 0 ? " (one of ours)" : "");
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003FF6C0));
}

RECOMP_OVERRIDE(0x0042C4D4) {
    if (ctx->r[14] == FINISH_ROW_CALL_RETURN) {
        if (state.pending_class >= 0) mem_write8(ctx, ctx->r[1] + ROW_BODY_CLASS, (uint8_t)state.pending_class);
        LOG("new character's row %08X: body class %d\n", ctx->r[1], state.pending_class);
        state.pending_class = -1;
        fusions_pose_finish(ctx, ctx->r[1]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0042C4D4));
}

/* Mod: "Special Move Storage" holds thousands of moves instead of 30. All with the same name are one row, with the grades there are
 * and how many of each ("Gx2 Ax1"). When they aren't all the same, choosing the row opens it: each kind gets a row of its own below it, further
 * in, and those are taught or erased. Choosing the upper one again closes it (user 2026-12-29; until then X and Y went through them).
 * mods/character_search finds rows by their names. README.md has more. All addresses are v2.2.0's.
 *
 * The save has a list of moves and the game's functions for it take a position in that list. Here a position is that of a row, one
 * for each different name and for each kind below an open one, so the game's pages work as they are. The list itself stays as the game has it: loader/ex_save.rs leaves
 * its first 30 in the game's own save file and puts the others into ex.jprm.
 *
 * The page makes all pictures of every row at once, and a menu's memory ends between 30 and 100 rows. So it only gets WINDOW of them,
 * and when the cursor reaches the first or last of those while there are more, the next ones, two of them the same. The list is filled again
 * in one go then and stays where it is on the screen ("the list's way" below), so nothing of that is seen.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum {
    CHARACTERS_POINTER = 0x6FC1D0,  /* what 0x422EF0 returns. In one piece: older versions have it 4 lower from 0x6FC1B4 on */
    CHARACTERS_STORAGE = 0xC34,     /* 0x429EB4: the storage object, "storage" below */
    CHARACTERS_MOVES = 0xC0,        /* 0x59175C: rows of ex_skill_equip_param by index */
    MOVE_ROW = 0x3C,
    MOVE_ID = 0x4,                  /* 0x58B4FC */
    MOVE_NAME = 0xC, MOVE_GRADE = 0x10, /* 0x3EB50C: a text's id, and 1 to 5 for C, B, A, S, G; 0 = none */
    GRADES = 6,
    NAMES_MOST = 0x4000,            /* of a power of two: names there can be, the game has 572 */

    STORAGE_LIST = 0x4,             /* 0x41DA84: a u32 with how many there are, then their u16 indices */
    LIST_MOVES = 0x4,

    /* the save's fields as 0x12ABF0 finds them */
    SAVE_MANAGER = 0x6FD854,
    CHARACTER_TABLE = 0x594, TABLE_COUNT = 0x0, TABLE_ENTRIES = 0x8,
    FIELD_SIZE = 0x10, FIELD_TYPE = 0x4, FIELD_LENGTH = 0x6, FIELD_DATA = 0x8, FIELDS_MOST = 0x400,
    STORAGE_LIST_IN_FIELD = 0x40,
    GAME_ROOM = 30,
    ROOM_MOST = 8000,

    /* a row of the page (cell, move row): its name is set in 0x3EC148, called from 0x3EB560 */
    NAME_SET = 0x3EC234,            /* where 0x13CBE0 returns to there; the cell is in r5 */
    ROWS_FILLED = 0x394864, ROWS_FILLED_AGAIN = 0x394D78, /* 0x3946F8 and 0x394CB0: behind their calls of 0x3EB50C */
    TEXT_LETTERS = 0x33C,           /* 0x156410 doesn't copy a text that is there already */
    LETTERS_MOST = 0x60,

    /* the page's numbers: 0x1256AC(text, number, ...) */
    ROOM_SHOWN = 0x394904, HELD_SHOWN = 0x394928, HELD_SHOWN_AGAIN = 0x394DD0,
    /* the Special Moves page (0x38E49C) asks how many there are to show it as a number: "mov r2, r0" comes next there and nowhere else.
     * By that and not by the place, as only the American v2.2.0 asks twice */
    HELD_ASKED_THEN = (int)0xE1A02000,

    /* the page, class 0x6D93B8: 0x3946F8 opens it, 0x125734 updates it, 0x3944A8 hears of its rows */
    /* 0x109DD4, once at the game's start, makes the drawer of the pictures in texts (message/icon.jarc) with 0x113CF0(drawer, pictures drawn
     * at once, 40, the same again) and room for 40. Past that the texts lose their pictures and the letters after those lie on each other */
    PICTURES_MADE = 0x109DF8,
    PICTURES_ROOM = 152,            /* WINDOW rows with a picture for each of 5 grades, and the button in the line below */
    WINDOW = 30,
    WINDOW_STEP = WINDOW - 2,
    PAGE_CAME_FROM = 0x34,          /* 0x39475C: the page before this one */
    PAGE_LIST = 0xBF4,
    PAGE_FILLS = 0x50AC,            /* byte, after a move was erased: 0 no, 1 the list fades and is filled then (0x394CB0), 2 it comes back */
    PANE_ROW = 0x64,
    ROW_PRESSED = 1, ROW_FOCUSED = 2, /* r2 of 0x3944A8 */
    FIRST_ROW_TAKEN = 0x394E24,     /* 0x394CB0 puts the cursor on the row that 0x13C9DC finds */
    ROW_PANE = 0x0013C9DC,
    FILL_LIST = 0x00394CB0,         /* f(page): makes the list's rows again, fills them and puts the cursor on one */
    UPDATE_PAGE = 0x00125734, UPDATE_LIST = 0x0053F1AC,
    PAGE_ABOUT = 0xC04,             /* the text with what the move does, 0x3A7038 */
    ABOUT_SET = 0x3EC918,           /* where 0x13CBE0 returns to there */
    PAGE_ROW = 0xBFC,               /* the row it shows the values of */
    PAGE_STATE = 0x2C, PAGE_SHOWN = 2,
    PAGE_LEARNERS = 0x88,           /* "Teachable Characters", a part that 0x3BA05C's page has too */
    LEARNERS_MOVE = 0x748,          /* the row of the move that they learn */
    LEARNERS_STEP = 0x740,          /* byte: 0 nothing, 1 it fades and is made again then (0x3A72D8), 2 it comes back */
    LEARNERS_WAIT = 3, LEARNERS_NOW = 5, /* mods/character_search: it waits, it needn't any more */

    LIST_SCROLL_TO = 0x9C,          /* the list's f(list, row), as 0x3F48CC calls it. The cursor can't go to a row that isn't seen */
};
#define STORAGE_FIELD 0x792C770Eu
#define LEARN_PAGE 0xA2A9DE06u

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known;
}

/* how many moves the save has room for */
static uint32_t room(Context *ctx, uint32_t list) {
    uint32_t manager = mem_read32(ctx, SAVE_MANAGER);
    if (!manager) return GAME_ROOM;
    uint32_t count = mem_read32(ctx, manager + CHARACTER_TABLE + TABLE_COUNT), fields = mem_read32(ctx, manager + CHARACTER_TABLE + TABLE_ENTRIES);
    for (uint32_t i = 0; i < count && i < FIELDS_MOST; i++) {
        uint32_t field = fields + i * FIELD_SIZE;
        if (mem_read32(ctx, field) != STORAGE_FIELD || !mem_read8(ctx, field + FIELD_TYPE)) continue;
        uint32_t moves = (mem_read16(ctx, field + FIELD_LENGTH) - STORAGE_LIST_IN_FIELD - LIST_MOVES) / 2;
        int fits = mem_read32(ctx, field + FIELD_DATA) + STORAGE_LIST_IN_FIELD == list && moves >= GAME_ROOM && moves <= ROOM_MOST;
        return fits ? moves : GAME_ROOM;
    }
    return GAME_ROOM;
}

static uint32_t held(Context *ctx, uint32_t list) {
    uint32_t count = mem_read32(ctx, list);
    return count < ROOM_MOST ? count : ROOM_MOST;
}
static uint32_t move_at(uint32_t list, uint32_t at) { return list + LIST_MOVES + at * 2; }

static uint32_t move_row(Context *ctx, uint32_t move) {
    return mem_read32(ctx, mem_read32(ctx, CHARACTERS_POINTER) + CHARACTERS_MOVES) + move * MOVE_ROW;
}

/* a number for each name, always the same one */
static uint32_t names[NAMES_MOST];
static uint32_t name_of(Context *ctx, uint32_t move) {
    uint32_t name = mem_read32(ctx, move_row(ctx, move) + MOVE_NAME), slot = (name ^ name >> 15) % NAMES_MOST;
    if (!name) name = 1;
    for (uint32_t tries = 0; tries < NAMES_MOST && names[slot] != name; tries++) {
        if (!names[slot]) names[slot] = name;
        else slot = (slot + 1) % NAMES_MOST;
    }
    return slot;
}

/* is the name's row open, with a row for each kind below it */
static uint8_t opened[NAMES_MOST];
enum { KINDS_MOST = 64 };       /* different moves with one name: the game has 17 at most */
#define NAME_ITSELF 0x10000u    /* in the place of a move: the row with the name */

/* higher grades first, then as the game's table has them. Is `move` before `other`? */
static int is_before(Context *ctx, uint32_t move, uint32_t other) {
    uint32_t grade = mem_read32(ctx, move_row(ctx, move) + MOVE_GRADE), others = mem_read32(ctx, move_row(ctx, other) + MOVE_GRADE);
    return grade != others ? grade > others : move < other;
}

/* mods/character_search: the box that is above the list */
void fusions_move_search_opens(void);
void fusions_move_search_updates(void);
void fusions_move_search_found(int shown, int total);
unsigned fusions_move_search_version(void);
int fusions_move_search_fits(Context *ctx, uint32_t name_message_id);

/* does the name fit what was typed? Remembered for each name until something else is typed */
static int is_searched(Context *ctx, uint32_t name, uint32_t move) {
    static uint8_t known[NAMES_MOST];   /* 0 not asked yet, 1 no, 2 yes */
    static unsigned version;
    if (version != fusions_move_search_version()) version = fusions_move_search_version(), memset(known, 0, sizeof known);
    if (!known[name]) known[name] = fusions_move_search_fits(ctx, mem_read32(ctx, move_row(ctx, move) + MOVE_NAME)) ? 2 : 1;
    return known[name] == 2;
}

/* the different moves with this name, best first; the answer is how many */
static uint32_t kinds(Context *ctx, uint32_t list, uint32_t name, uint32_t found[KINDS_MOST]) {
    uint32_t count = 0, before = NAME_ITSELF;
    for (uint32_t at = 0, all = held(ctx, list); at < all && count < KINDS_MOST; at++) {
        uint32_t move = mem_read16(ctx, move_at(list, at)), to = 0;
        if (move == before) continue;
        before = move;
        if (name_of(ctx, move) != name) continue;
        while (to < count && found[to] != move && is_before(ctx, found[to], move)) to++;
        if (to < count && found[to] == move) continue;
        for (uint32_t i = count++; i > to; i--) found[i] = found[i - 1];
        found[to] = move;
    }
    return count;
}

static uint32_t names_held, names_found;    /* of the last rows(): all names, and those that are searched for */

/* a row: a name, or below it one of its moves */
struct row { uint32_t name, move; };

/* The rows: each different name that is searched for, in the order of the first move with it, and the kinds of the open ones. The answer is how
 * many there are. `row` >= 0: `is` becomes that row */
static uint32_t rows(Context *ctx, uint32_t list, int row, struct row *is) {
    static uint16_t seen[NAMES_MOST], turn;  /* the turn a name was last seen in */
    if (!mem_read32(ctx, CHARACTERS_POINTER)) return 0;
    if (!++turn) memset(seen, 0, sizeof seen), turn = 1;
    uint32_t count = held(ctx, list), found = 0, before = NAME_ITSELF, slot = 0;
    names_held = names_found = 0;
    for (uint32_t at = 0; at < count; at++) {
        uint32_t move = mem_read16(ctx, move_at(list, at));
        if (move != before) slot = name_of(ctx, move), before = move;
        if (seen[slot] == turn) continue;
        seen[slot] = turn;
        names_held++;
        if (!is_searched(ctx, slot, move)) continue;
        names_found++;
        if ((int)found++ == row) *is = (struct row){slot, NAME_ITSELF};
        if (!opened[slot]) continue;
        uint32_t below[KINDS_MOST], different = kinds(ctx, list, slot, below);
        if (different < 2) continue;
        if (row >= (int)found && row < (int)(found + different)) *is = (struct row){slot, below[row - (int)found]};
        found += different;
    }
    return found;
}

/* the move a row shows: the best one of a name */
static uint32_t move_of(Context *ctx, uint32_t list, struct row row) {
    uint32_t found[KINDS_MOST];
    if (row.move != NAME_ITSELF) return row.move;
    return kinds(ctx, list, row.name, found) ? found[0] : 0;
}

/* ---- the rows the page has ---- */
static struct {
    unsigned searched;  /* fusions_move_search_version() when it was filled */
    uint32_t first;     /* the first of them among all rows */
    int cursor;         /* the row it was on last */
    int next, next_row; /* where the window goes, -1 when it doesn't, and the row in it for the cursor then */
    int next_scroll;    /* the row the list is scrolled to first, which it puts in its middle */
} window = { 0, 0, 0, -1, 0, 0 };

static uint32_t rows_of_page(Context *ctx, uint32_t list) {
    uint32_t all = rows(ctx, list, -1, 0);
    fusions_move_search_found((int)names_found, (int)names_held);
    if (all <= WINDOW) window.first = 0;
    else if (window.first > all - WINDOW) window.first = all - WINDOW;
    return all < WINDOW ? all : WINDOW;
}

static uint32_t list_of(Context *ctx) { return mem_read32(ctx, ctx->r[0] + STORAGE_LIST); }

/* f(storage, more): are there 30 and that many more? */
RECOMP_OVERRIDE(0x0058B4BC) {
    if (!enabled()) TAIL_CALL(RECOMP_ORIGINAL(0x0058B4BC));
    uint32_t list = list_of(ctx);
    ctx->r[0] = held(ctx, list) >= room(ctx, list) + ctx->r[1];
    RETURN_TO(ctx->r[14]);
}

/* how many rows the page has */
RECOMP_OVERRIDE(0x0058B504) {
    if (!enabled()) TAIL_CALL(RECOMP_ORIGINAL(0x0058B504));
    uint32_t list = list_of(ctx);
    int as_number = mem_read32(ctx, ctx->r[14]) == (uint32_t)HELD_ASKED_THEN;
    ctx->r[0] = as_number ? held(ctx, list) : rows_of_page(ctx, list);
    RETURN_TO(ctx->r[14]);
}

/* f(storage, row): the id of its move */
RECOMP_OVERRIDE(0x0058B4D8) {
    if (!enabled()) TAIL_CALL(RECOMP_ORIGINAL(0x0058B4D8));
    uint32_t list = list_of(ctx), row = window.first + ctx->r[1];
    struct row is;
    if ((int)row < 0 || rows(ctx, list, (int)row, &is) <= row) ctx->r[0] = 0;      /* 0x590348 finds no move for it */
    else ctx->r[0] = mem_read32(ctx, move_row(ctx, move_of(ctx, list, is)) + MOVE_ID);
    RETURN_TO(ctx->r[14]);
}

/* f(storage, row): takes that row's move out, the last one of its kind */
RECOMP_OVERRIDE(0x0041D808) {
    if (!enabled()) TAIL_CALL(RECOMP_ORIGINAL(0x0041D808));
    uint32_t list = list_of(ctx), row = window.first + ctx->r[1];
    struct row is;
    if ((int)row >= 0 && rows(ctx, list, (int)row, &is) > row) {
        uint32_t move = move_of(ctx, list, is), count = held(ctx, list) - 1, last = count;
        while (last && mem_read16(ctx, move_at(list, last)) != move) last--;
        for (uint32_t at = last; at < count; at++) mem_write16(ctx, move_at(list, at), mem_read16(ctx, move_at(list, at + 1)));
        mem_write16(ctx, move_at(list, count), 0);
        mem_write32(ctx, list, count);
    }
    RETURN_TO(ctx->r[14]);
}

/* a row chosen while "Teachable Characters" isn't there yet (mods/character_search makes it wait for the end of the list's way to the
 * row), for when it is: the page asks it if there is anybody */
static struct { uint32_t page, pane; } pressed;

static int learners_wait(Context *ctx, uint32_t page) {
    uint32_t step = mem_read8(ctx, page + PAGE_LEARNERS + LEARNERS_STEP);
    return step == 1 || step == LEARNERS_WAIT || step == LEARNERS_NOW;
}

/* The line about the move says at a name with several kinds what choosing it does, so that nobody has to know it. In the game's texts 7 is a
 * picture, its first the A button */
static struct { uint32_t pane; char text[0x20]; } hint;

static uint32_t storage_list(Context *ctx) {
    return mem_read32(ctx, mem_read32(ctx, mem_read32(ctx, CHARACTERS_POINTER) + CHARACTERS_STORAGE) + STORAGE_LIST);
}
/* the page's row; is it there? */
static int row_of_page(Context *ctx, uint32_t row, struct row *is) {
    return row < WINDOW && mem_read32(ctx, CHARACTERS_POINTER) && rows(ctx, storage_list(ctx), (int)(window.first + row), is) > window.first + row;
}

/* ---- what a row's name gets: how many of each grade behind it, the grade's picture and "x2". A kind below its name begins further in ---- */
static struct { uint32_t cell; const char *before; char text[0x50]; } filled;

/* A kind's button is smaller, with its right end where the others have it. The panes are used again for other rows, so all of them are set */
enum { PANE_CHILD = 0x8, PANE_BROTHER = 0xC, PANE_LINK = 0x4, PANE_NAME = 0x18, PANE_X = 0x68, PANE_SCALE_X = 0x78, PANE_SCALE_Y = 0x7C, BUTTON_WIDTH = 202 };
#define KIND_SCALE 0.86f
static uint32_t pane_in(Context *ctx, uint32_t pane, const char *name, int depth) {
    uint32_t link = mem_read32(ctx, pane + PANE_CHILD);
    for (int i = 0; link && i < 32; i++) {
        uint32_t child = link - PANE_LINK, at = 0;
        while (name[at] && mem_read8(ctx, child + PANE_NAME + at) == (uint8_t)name[at]) at++;
        if (!name[at] && !mem_read8(ctx, child + PANE_NAME + at)) return child;
        uint32_t found = depth ? pane_in(ctx, child, name, depth - 1) : 0;
        if (found) return found;
        link = mem_read32(ctx, child + PANE_BROTHER);
    }
    return 0;
}
static void write_float(Context *ctx, uint32_t at, float value) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof bits);
    mem_write32(ctx, at, bits);
}
static void indent(Context *ctx, uint32_t cell, int is_kind) {
    static const char *const parts[] = {"Null_finisher_button", "Part_cursor_waku01"};
    for (int i = 0; i < 2; i++) {
        uint32_t pane = pane_in(ctx, cell, parts[i], 1);
        if (!pane) continue;
        write_float(ctx, pane + PANE_X, is_kind ? BUTTON_WIDTH * (1 - KIND_SCALE) / 2 : 0);
        write_float(ctx, pane + PANE_SCALE_X, is_kind ? KIND_SCALE : 1);
        write_float(ctx, pane + PANE_SCALE_Y, is_kind ? KIND_SCALE : 1);
    }
}

/* r0 = cell, r1 = the move's row in the game's table, as 0x3EB50C gets them */
static void fill_name(Context *ctx) {
    static const int pictures[GRADES] = {0, 9, 8, 7, 11, 10}; /* C B A S G. The place in message/icon.jarc, icon_msg_default01_finisher_rarity_* */
    uint32_t same[GRADES] = {0}, all = 0, before = NAME_ITSELF, grade = 0, list = storage_list(ctx), found[KINDS_MOST];
    struct row is;
    int ours = 0, several;
    filled.cell = 0;
    if (!row_of_page(ctx, mem_read32(ctx, ctx->r[0] + PANE_ROW), &is)) return;
    indent(ctx, ctx->r[0], is.move != NAME_ITSELF);
    for (uint32_t at = 0, count = held(ctx, list); at < count; at++) {
        uint32_t move = mem_read16(ctx, move_at(list, at));
        if (move != before) {
            ours = is.move == NAME_ITSELF ? name_of(ctx, move) == is.name : move == is.move, before = move;
            grade = mem_read32(ctx, move_row(ctx, move) + MOVE_GRADE);
            if (grade >= GRADES) grade = 0;
        }
        if (ours) same[grade]++, all++;
    }
    several = is.move == NAME_ITSELF && kinds(ctx, list, is.name, found) > 1;
    filled.before = several ? opened[is.name] ? "- " : "+ " : "";
    if (all < 2 && !*filled.before) return;     /* its grade is in front of the name */
    filled.cell = ctx->r[0];
    filled.text[0] = 0;
    if (is.move != NAME_ITSELF) {
        if (all > 1) snprintf(filled.text, sizeof filled.text, " x%u", (unsigned)all);
        return;
    }
    int length = 0;
    for (int i = GRADES - 1; i >= 0; i--) {
        if (!same[i]) continue;
        length += i ? snprintf(filled.text + length, sizeof filled.text - (size_t)length, " <7=%d>x%u", pictures[i], (unsigned)same[i])
                    : snprintf(filled.text + length, sizeof filled.text - (size_t)length, " x%u", (unsigned)same[i]);
        if (length >= (int)sizeof filled.text) break;
    }
}

/* ---- the list's way ----
 * The game's list goes to another row in two frames and lets rows appear and disappear beside it. Here its place on the screen follows the
 * game's in small steps, and what is outside of the list is cut off, with the rectangle that the game's panes hand down to those in them
 * (its own class for that, 0x6DF54C, does the same in 0x54918C). A name's kinds come out from behind it like a drawer, and the rows below
 * move along; when it is closed the drawer goes back first and the rows are taken out then (user 2026-12-29). */
enum {
    LIST_TOP = 0x384, LIST_PLACE = 0x420, LIST_GOES_TO = 0x3E8, LIST_GOES = 0x3ED, /* 0x53F1AC; 0x5442D0 with the list's 0x1C8 */
    LIST_ROWS = 0x3F8, LIST_ROWS_SHOWN = 0x408, LIST_SPACING = 0x418, LIST_ALPHA = 0x1C4,
    PANE_Y = 0x6C, PANE_HEIGHT = 0x74, PANE_ALPHA = 0x94, PANE_FLAGS = 0x170, PANE_FLAGS_2 = 0x171, PANE_IS_OFF = 0x10, /* 0x53D234 */
    PANE_PLACE = 0x164,             /* the function that finds its place on the screen, 0x53BBB0 */
    SCREEN_Y = 0x178, SCREEN_SCALE_Y = 0x180, CUT_Y = 0x198, CUT_HEIGHT = 0x1A0, CUT_FLAGS = 0x1A4, IS_CUT = 8, /* 0x53A7E0 */
    PLACE_PANE = 0x0053A7E0,
    DRAWER_MOST = 4,                /* rows the drawer goes: one more than are seen */
    DRAWER_TIME = 10,               /* updates, the menus have 30 a second */
    WAY_MOST = 3,                   /* rows: it is never further behind the game's list than this */
};
#define WAY_STEP 0.42f              /* of the rest of the way in each update */
#define CUT_MORE 4.0f               /* what the rows may reach over the list's edges */
#define CURSOR_MORE 16.0f           /* and the row with the cursor: its frame glows 15 around it (Window_cursor_waku01, 225x65 around 193x35; user 2026-12-29) */
static struct {
    uint32_t list;                  /* the page's, while the page is updated */
    int seen;                       /* the updates it is still that one for */
    int is_ready;                   /* the page is there and doesn't fade */
    int snaps;                      /* the next time it is where the game has it */
    float place;                    /* the row at its top, among all rows, with the part of a row */
    int drawer;                     /* 0 none, 1 comes out, -1 goes back */
    int time;
    uint32_t name;                  /* the drawer's name, and its row among all rows */
    int name_row, kinds;
    float cut;                      /* on the screen: the lower edge of the name's row */
    float written, base;            /* the first row's place in the list: ours, and the game's */
    uint32_t place_pane;            /* the PANE_PLACE of the rows */
    struct { uint32_t pane; int in_drawer; } cuts[WINDOW]; /* the rows that are cut in this frame, each on its own */
    int cut_count;
    float cursor_out;               /* how far the cursor's row is outside of the list */
    float top, bottom;              /* on the screen: where the other rows are cut */
} way = { .place_pane = PLACE_PANE };

static float read_float(Context *ctx, uint32_t at) {
    uint32_t bits = mem_read32(ctx, at);
    float value;
    memcpy(&value, &bits, sizeof value);
    return value;
}

/* the row at the list's top where the game has it or is taking it, among all rows */
static float game_place(Context *ctx, uint32_t list, int in_the_end) {
    float spacing = read_float(ctx, list + LIST_SPACING), top = read_float(ctx, list + LIST_TOP);
    float at = read_float(ctx, list + (in_the_end && mem_read8(ctx, list + LIST_GOES) & 1 ? LIST_GOES_TO : LIST_PLACE));
    return spacing > 0 ? (float)window.first + (top - at) / spacing : (float)window.first;
}
static int rows_shown(Context *ctx, uint32_t page) { return (int)mem_read32(ctx, mem_read32(ctx, page + PAGE_LIST) + LIST_ROWS_SHOWN); }

/* the next part of the rows, with the cursor on `row` of all rows and `top` as the list's first */
static void fill_from(int first, int row, int top) {
    window.next = first;
    window.next_row = row - first;
    window.next_scroll = top - first + 1;
}

/* The part of the rows that the page gets when a name at `at` is or was open: all of its kinds, and some rows more */
static int part_with(int at, int below, int all) {
    int first = (int)window.first;
    if (at + below + DRAWER_MOST >= first + WINDOW || at < first + WAY_MOST) first = at > WINDOW / 4 ? at - WINDOW / 4 : 0;
    if (first > all - WINDOW) first = all - WINDOW;
    return first < 0 ? 0 : first;
}

/* A name was chosen: its kinds come or go, and the cursor stays */
static void open_or_close(Context *ctx, uint32_t page, uint32_t row, uint32_t name) {
    uint32_t list = storage_list(ctx), found[KINDS_MOST];
    way.name = name;
    way.name_row = (int)(window.first + row);
    way.kinds = (int)kinds(ctx, list, name, found);
    way.time = 0;
    if (opened[name]) {         /* the rows go when the drawer is in */
        way.drawer = -1;
        return;
    }
    way.drawer = 1;
    opened[name] = 1;
    int all = (int)rows(ctx, list, -1, 0), below = rows_shown(ctx, page) - 1;
    int top = (int)(game_place(ctx, mem_read32(ctx, page + PAGE_LIST), 1) + 0.5f), last = way.name_row + (way.kinds < below ? way.kinds : below);
    if (top + below < last) top = last - below;     /* so that as many of them as possible are seen */
    fill_from(part_with(way.name_row, way.kinds, all), way.name_row, top);
}

/* the drawer is in: its rows go */
static void closed(Context *ctx, uint32_t page) {
    int cursor = (int)window.first + window.cursor, top = (int)(game_place(ctx, mem_read32(ctx, page + PAGE_LIST), 1) + 0.5f);
    if (cursor > way.name_row) cursor = cursor > way.name_row + way.kinds ? cursor - way.kinds : way.name_row;
    if (top > way.name_row) top = top > way.name_row + way.kinds ? top - way.kinds : way.name_row;
    opened[way.name] = 0;
    way.drawer = 0;
    int all = (int)rows(ctx, storage_list(ctx), -1, 0), shown = rows_shown(ctx, page);
    if (top > all - shown) top = all > shown ? all - shown : 0;
    fill_from(part_with(way.name_row, 0, all), cursor, top);
}

/* after the game's own update of the page's list, before those of the rows in it */
static void place_rows(Context *ctx, uint32_t list) {
    uint32_t count = mem_read32(ctx, list + LIST_ROWS), link = mem_read32(ctx, list + PANE_CHILD);
    float spacing = read_float(ctx, list + LIST_SPACING), shown = (float)mem_read32(ctx, list + LIST_ROWS_SHOWN);
    float game = game_place(ctx, list, 0), to = game_place(ctx, list, 1), rest = to - way.place, out = 1;
    way.cut_count = 0;
    way.cursor_out = 0;
    if (!way.is_ready || !count || count > WINDOW || !link || !(spacing > 0)) {
        way.snaps = 1;
        return;
    }
    if (way.snaps) rest = 0, way.snaps = 0;
    if (rest > WAY_MOST) rest = WAY_MOST;
    if (rest < -WAY_MOST) rest = -WAY_MOST;
    rest *= 1 - WAY_STEP;
    if (rest * spacing < 0.4f && rest * spacing > -0.4f) rest = 0;
    way.place = to - rest;
    if (way.drawer) {
        float left = 1 - (float)way.time / DRAWER_TIME;
        if (way.time < DRAWER_TIME) way.time++;
        else if (way.drawer > 0) way.drawer = 0;
        out = way.drawer > 0 ? 1 - left * left * left : left * left * left;
    }
    int drawer = way.kinds < DRAWER_MOST ? way.kinds : DRAWER_MOST;
    uint32_t first = link - PANE_LINK;
    if (read_float(ctx, first + PANE_Y) != way.written) way.base = read_float(ctx, first + PANE_Y);   /* new rows */
    float scale = read_float(ctx, list + SCREEN_SCALE_Y), middle = read_float(ctx, list + SCREEN_Y);
    for (uint32_t i = 0; i < count && link; i++) {
        uint32_t pane = link - PANE_LINK;
        int row = (int)(window.first + i), hides = 0, comes_out = 0;
        float at = (float)row - way.place;      /* in rows, from the top of what is seen */
        if (way.drawer && row > way.name_row) {
            int in_drawer = row <= way.name_row + way.kinds;
            at += in_drawer ? (float)drawer * (out - 1) : (float)drawer * out - (float)way.kinds;
            hides = in_drawer && row > way.name_row + drawer;
            comes_out = in_drawer && !hides;
        }
        float out_of_list = at < 0 ? -at : at > shown - 1 ? at - (shown - 1) : 0;
        int has_cursor = (int)i == window.cursor;
        if (has_cursor) way.cursor_out = out_of_list * spacing;
        if (comes_out || (out_of_list > 0 && out_of_list < 1 && !has_cursor)) {
            uint32_t place_pane = mem_read32(ctx, pane + PANE_PLACE);
            if (place_pane != UPDATE_LIST) way.place_pane = place_pane;
            way.cuts[way.cut_count].pane = pane;
            way.cuts[way.cut_count++].in_drawer = comes_out;
            mem_write32(ctx, pane + PANE_PLACE, UPDATE_LIST);   /* see its override */
        }
        float y = way.base + (at + game - (float)window.first) * spacing;
        write_float(ctx, pane + PANE_Y, y);
        if (!i) way.written = read_float(ctx, pane + PANE_Y);
        if (way.drawer && row == way.name_row)
            way.cut = middle + (way.base + at * spacing + read_float(ctx, pane + PANE_HEIGHT) / 2) * scale;
        /* the rows that the game sees too: it puts the cursor only on one that is there */
        float games = (float)row - game;
        int is_there = !hides && ((at > -1 && at < shown) || (games > -1 && games < shown));
        write_float(ctx, pane + PANE_ALPHA, is_there ? read_float(ctx, list + LIST_ALPHA) : 0);
        mem_write8(ctx, pane + PANE_FLAGS, (mem_read8(ctx, pane + PANE_FLAGS) & ~1) | is_there);
        mem_write8(ctx, pane + PANE_FLAGS_2, (mem_read8(ctx, pane + PANE_FLAGS_2) & ~PANE_IS_OFF) | (is_there ? 0 : PANE_IS_OFF));
        link = mem_read32(ctx, pane + PANE_BROTHER);
    }
}

/* what is above `top` or below `bottom` on the screen isn't drawn, of the pane and all in it */
static void cut(Context *ctx, uint32_t pane, float top, float bottom) {
    float from = read_float(ctx, pane + CUT_Y), to = from + read_float(ctx, pane + CUT_HEIGHT);
    if (from < top) from = top;
    if (to > bottom) to = bottom;
    write_float(ctx, pane + CUT_Y, from);
    write_float(ctx, pane + CUT_HEIGHT, to > from ? to - from : 0);
    mem_write8(ctx, pane + CUT_FLAGS, mem_read8(ctx, pane + CUT_FLAGS) | IS_CUT);
}

/* f(list): updates a list. The page's own is placed after it. And f(pane), as the PANE_PLACE of single rows: their place on the
 * screen, cut off at the list's edge, those of a drawer also where the name is that they come from. The whole list is cut further out, so that the
 * cursor's frame is whole; less so while its row is still on the way in. Both come back here from the game's function: known by r13, as r14 isn't kept */
RECOMP_OVERRIDE(0x0053F1AC) {
    static struct { uint32_t sp, back, pane; int is_list; } inside;
    if (!(inside.sp && inside.sp == ctx->r[13])) {
        uint32_t pane = ctx->r[0], went_to;
        int is_list = mem_read32(ctx, pane + PANE_PLACE) != UPDATE_LIST;
        if (is_list && (pane != way.list || way.seen <= 0 || !enabled())) TAIL_CALL(RECOMP_ORIGINAL(0x0053F1AC));
        inside.sp = ctx->r[13], inside.back = ctx->r[14], inside.pane = pane, inside.is_list = is_list;
        ctx->r[14] = UPDATE_LIST;
        if (is_list) went_to = RECOMP_ORIGINAL(0x0053F1AC)(ctx);
        else {
            mem_write32(ctx, pane + PANE_PLACE, way.place_pane);
            ctx->r[15] = way.place_pane;
            ctx->thumb = 0;
            went_to = recomp_call(ctx);
        }
        if (went_to != UPDATE_LIST) return went_to;
    }
    uint32_t pane = inside.pane, back = inside.back;
    inside.sp = 0;
    if (inside.is_list) {
        float middle = read_float(ctx, pane + SCREEN_Y), half = read_float(ctx, pane + PANE_HEIGHT) / 2, scale = read_float(ctx, pane + SCREEN_SCALE_Y);
        way.seen--;
        way.top = middle - (half + CUT_MORE) * scale, way.bottom = middle + (half + CUT_MORE) * scale;
        place_rows(ctx, pane);
        float more = CURSOR_MORE - 2 * way.cursor_out;
        if (more < CUT_MORE) more = CUT_MORE;
        cut(ctx, pane, middle - (half + more) * scale, middle + (half + more) * scale);
    } else for (int i = 0; i < way.cut_count; i++) {
        if (way.cuts[i].pane != pane) continue;
        cut(ctx, pane, way.cuts[i].in_drawer && way.cut > way.top ? way.cut : way.top, way.bottom);
        break;
    }
    RETURN_TO(back);
}

/* f(page, row, not now): shows the values of a row, and makes "Teachable Characters" again unless `not now`. They stay when the cursor comes
 * back to the same move after the list was filled again */
RECOMP_OVERRIDE(0x003A6FE4) {
    struct row is;
    uint32_t found[KINDS_MOST], different;
    hint.pane = 0;
    if (enabled() && row_of_page(ctx, ctx->r[1], &is) && is.move == NAME_ITSELF && (different = kinds(ctx, storage_list(ctx), is.name, found)) > 1) {
        hint.pane = mem_read32(ctx, ctx->r[0] + PAGE_ABOUT);
        if (opened[is.name]) snprintf(hint.text, sizeof hint.text, "   <7=0> Close");
        else snprintf(hint.text, sizeof hint.text, "   <7=0> Show all %u", (unsigned)different);
    }
    if (enabled() && way.is_ready && row_of_page(ctx, ctx->r[1], &is)
        && mem_read32(ctx, ctx->r[0] + PAGE_LEARNERS + LEARNERS_MOVE) == move_row(ctx, move_of(ctx, storage_list(ctx), is))) ctx->r[2] = 1;
    TAIL_CALL(RECOMP_ORIGINAL(0x003A6FE4));
}

/* opens the page: from the start, or where it was when it was left for the page that teaches one */
RECOMP_OVERRIDE(0x003946F8) {
    fusions_move_search_opens();
    window.searched = fusions_move_search_version();
    if (mem_read32(ctx, ctx->r[0] + PAGE_CAME_FROM) != LEARN_PAGE) window.first = 0;
    window.cursor = 0;
    window.next = -1;
    window.next_scroll = 0;
    way.drawer = 0;
    way.snaps = 1;
    way.seen = 0;
    pressed.pane = 0;
    if (mem_read32(ctx, ctx->r[0] + PAGE_CAME_FROM) != LEARN_PAGE) memset(opened, 0, sizeof opened);
    TAIL_CALL(RECOMP_ORIGINAL(0x003946F8));
}

/* f(page, pane, what happened to it) */
RECOMP_OVERRIDE(0x003944A8) {
    struct row is;
    uint32_t found[KINDS_MOST];
    if (enabled() && ctx->r[2] == ROW_PRESSED && row_of_page(ctx, mem_read32(ctx, ctx->r[1] + PANE_ROW), &is) && is.move == NAME_ITSELF
        && kinds(ctx, storage_list(ctx), is.name, found) > 1) {
        if (!mem_read8(ctx, ctx->r[0] + PAGE_FILLS) && window.next < 0 && !way.drawer) open_or_close(ctx, ctx->r[0], mem_read32(ctx, ctx->r[1] + PANE_ROW), is.name);
        ctx->r[0] = 1;
        RETURN_TO(ctx->r[14]);
    }
    if (enabled() && ctx->r[2] == ROW_PRESSED && learners_wait(ctx, ctx->r[0])) {
        pressed.page = ctx->r[0], pressed.pane = ctx->r[1];
        mem_write8(ctx, ctx->r[0] + PAGE_LEARNERS + LEARNERS_STEP, LEARNERS_NOW);
        ctx->r[0] = 1;
        RETURN_TO(ctx->r[14]);
    }
    uint32_t page = ctx->r[0], row = mem_read32(ctx, ctx->r[1] + PANE_ROW), characters = mem_read32(ctx, CHARACTERS_POINTER);
    if (enabled() && ctx->r[2] == ROW_FOCUSED && row < WINDOW && characters && !mem_read8(ctx, page + PAGE_FILLS) && window.next < 0) {
        int all = (int)rows(ctx, storage_list(ctx), -1, 0);
        int before = window.cursor, first = (int)window.first, last = all - WINDOW, below = rows_shown(ctx, page) - 1;
        window.cursor = (int)row;
        if (last > 0 && !way.drawer) {
            int next = first, on_first = row == 0, on_last = row == WINDOW - 1;
            if (on_first && before == WINDOW - 1) next = 0;             /* round the end */
            else if (on_last && before == 0) next = last;
            else if (on_first) next = first > WINDOW_STEP ? first - WINDOW_STEP : 0;
            else if (on_last) next = first + WINDOW_STEP < last ? first + WINDOW_STEP : last;
            if (next != first) {
                int to = on_first && before == WINDOW - 1 ? 0 : on_last && before == 0 ? all - 1 : first + (int)row;
                fill_from(next, to, on_first ? to : to - below);    /* where the list has it already */
            }
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003944A8));
}

/* updates the page */
RECOMP_OVERRIDE(0x00125734) {
    static struct { uint32_t sp, page, back; } filling;
    if (!(filling.sp && filling.sp == ctx->r[13])) {
        uint32_t page = ctx->r[0];
        fusions_move_search_updates();
        if (pressed.pane && (pressed.page != page || mem_read8(ctx, page + PAGE_STATE) != PAGE_SHOWN)) pressed.pane = 0;
        if (pressed.pane && !learners_wait(ctx, page)) {
            ctx->r[1] = pressed.pane;
            ctx->r[2] = ROW_PRESSED;
            pressed.pane = 0;
            TAIL_CALL(RECOMP_ORIGINAL(0x003944A8));
        }
        int is_searched_again = window.searched != fusions_move_search_version() && window.next < 0 && !pressed.pane;
        way.list = mem_read32(ctx, page + PAGE_LIST);
        way.seen = 2;
        way.is_ready = mem_read8(ctx, page + PAGE_STATE) == PAGE_SHOWN && !mem_read8(ctx, page + PAGE_FILLS);
        if (way.drawer && (!way.is_ready || is_searched_again)) {
            if (way.drawer < 0) opened[way.name] = 0;
            way.drawer = 0;
        }
        if (is_searched_again && way.is_ready) {
            window.searched = fusions_move_search_version();
            window.next = window.next_row = window.next_scroll = 0;
            way.snaps = 1;
        }
        if (way.drawer < 0 && way.time >= DRAWER_TIME && window.next < 0) closed(ctx, page);
        if (window.next < 0 || mem_read8(ctx, page + PAGE_FILLS)) TAIL_CALL(RECOMP_ORIGINAL(0x00125734));
        window.first = (uint32_t)window.next;
        window.next = -1;
        filling.sp = ctx->r[13], filling.page = page, filling.back = ctx->r[14];
        ctx->r[14] = UPDATE_PAGE;
        ctx->r[15] = FILL_LIST;
        ctx->thumb = 0;
        uint32_t went_to = recomp_call(ctx);
        if (went_to != UPDATE_PAGE) return went_to;
    }
    ctx->r[0] = filling.page, ctx->r[14] = filling.back;    /* the list is filled again */
    filling.sp = 0;
    TAIL_CALL(RECOMP_ORIGINAL(0x00125734));
}

/* f(list, row): the pane of that row */
RECOMP_OVERRIDE(0x0013C9DC) {
    static struct { uint32_t sp, list, row; } scrolled;
    if (ctx->r[14] == FIRST_ROW_TAKEN) {
        uint32_t list = ctx->r[0], row = (uint32_t)window.next_row;
        int to = window.next_scroll;
        window.cursor = window.next_row;
        window.next_row = window.next_scroll = 0;
        ctx->r[1] = row;
        if (to) {
            scrolled.sp = ctx->r[13], scrolled.list = list, scrolled.row = row;
            ctx->r[1] = (uint32_t)to;
            ctx->r[14] = ROW_PANE;
            ctx->r[15] = mem_read32(ctx, mem_read32(ctx, list) + LIST_SCROLL_TO);
            ctx->thumb = 0;
            uint32_t went_to = recomp_call(ctx);
            if (went_to != ROW_PANE) return went_to;
        }
    }
    if (scrolled.sp && scrolled.sp == ctx->r[13]) {     /* back from there, at once or after a pause in the middle of it. r14 is the list's by now */
        ctx->r[0] = scrolled.list, ctx->r[1] = scrolled.row, ctx->r[14] = FIRST_ROW_TAKEN;
        scrolled.sp = 0;
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0013C9DC));
}

/* f(cell, move row, icons, icon, 1): fills a row of a list of moves */
RECOMP_OVERRIDE(0x003EB50C) {
    filled.cell = 0;
    if (enabled() && ctx->r[1] && mem_read32(ctx, CHARACTERS_POINTER) && (ctx->r[14] == ROWS_FILLED || ctx->r[14] == ROWS_FILLED_AGAIN)) {
        fill_name(ctx);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003EB50C));
}

/* 0x13CBE0 gets its text with these before and behind it */
static void add_text(Context *ctx, const char *before, const char *more) {
    uint32_t from = ctx->r[1], to = ctx->r[0] + TEXT_LETTERS, at = 0;
    for (; *before; before++) mem_write16(ctx, to + at++ * 2, (uint8_t)*before);
    for (uint32_t letter; at < LETTERS_MOST && (letter = mem_read16(ctx, from)); at++, from += 2) mem_write16(ctx, to + at * 2, letter);
    for (;; more++) {
        mem_write16(ctx, to + at++ * 2, (uint8_t)*more);
        if (!*more) break;
    }
    ctx->r[1] = to;
}

/* f(pane, text, ...) */
RECOMP_OVERRIDE(0x0013CBE0) {
    if (filled.cell && ctx->r[14] == NAME_SET && ctx->r[5] == filled.cell) {
        add_text(ctx, filled.before, filled.text);
        filled.cell = 0;
    } else if (hint.pane && ctx->r[0] == hint.pane && ctx->r[14] == ABOUT_SET) {
        add_text(ctx, "", hint.text);
        hint.pane = 0;
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0013CBE0));
}

/* f(text, number, ...): "how many / of how many" above the list */
RECOMP_OVERRIDE(0x001256AC) {
    uint32_t back = ctx->r[14];
    if ((back == ROOM_SHOWN || back == HELD_SHOWN || back == HELD_SHOWN_AGAIN) && enabled()) {
        uint32_t list = storage_list(ctx);
        ctx->r[1] = back == ROOM_SHOWN ? room(ctx, list) : held(ctx, list);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x001256AC));
}

RECOMP_OVERRIDE(0x00113CF0) {
    if (enabled() && ctx->r[14] == PICTURES_MADE) ctx->r[1] = ctx->r[2] = PICTURES_ROOM;
    TAIL_CALL(RECOMP_ORIGINAL(0x00113CF0));
}

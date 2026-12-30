/* Mod: the character's number, "No.0043", at the top right of the profile box on the Character List's top screen, and under
 * the ??? of one the player hasn't met a hint where to find them (mods/character_hints).
 *
 * The profile page has no spare text. The same screen has one that says "There are no characters to sort", which is only
 * shown while no character is, so this moves that text into the profile box and puts it back when the list is empty.
 * What it was like is kept behind the number in the text's own memory, so nothing has to be remembered here.
 * Nothing is written to the save. How the screen is built: README.md. Addresses are v2.2.0's.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

/* mods/character_hints: up to `most` letters with the 0 at the end */
void fusions_character_hint(unsigned number, char *to, int most);
uint32_t fusions_name_text(Context *ctx, uint32_t key); /* mods/character_search */

/* f(screen, player, not met): fills the profile. f(screen, player, ...): shows a character, or none (player 0).
 * f(screen, index, ., ., say when empty): the same by the place in the character table, -1 for none. It only uses the first
 * one for characters the player has met and writes the ??? of the others itself. */
#define FILL_PROFILE 0x003AD018u
#define SHOW_CHARACTER 0x003ADA5Cu
#define SHOW_INDEX 0x003AE860u
#define SET_TEXT 0x0013CBE0u /* f(text, wide string, 1, 0); doesn't copy when the string is the text's own buffer */
/* f(pane): ends the animations of it and what is in it. After an empty list the game has just started the one that takes
 * the text away (0x1257F4 with 4), and the number would go with it. The game does the same when it shows no animation. */
#define END_ANIMATIONS 0x00118F38u

/* Where the functions we call return to. The other mods use a lone `bx lr` for it, and there is no third one in code.bin.
 * This is a small function of the same screen (which kind of page is it): called by the game, our frame isn't at sp. */
#define BACK 0x003AD320u

enum {
    SCREEN_EMPTY_TEXT = 0x24,   /* Text_nolist */
    SCREEN_PROFILE = 0x78,      /* Null_profile, 256x140 */
    SCREEN_CHARACTERS = 0x2E4,  /* the character manager */
    SCREEN_ABOUT = 0x27C,       /* the text about the character. 0x3AED44: ??? for one that wasn't met */

    /* the character manager's rows by index, as 0x58FE18 finds them: the player's own two are apart from the table */
    CHARACTERS_OWN_ROWS = 0x350, CHARACTERS_TABLE = 0x78, CHARACTERS_SYSTEM_TABLE = 0x80, ROW_SIZE = 0x54,
    /* 0x58FE3C: cmp r1, #limit. 0x440, more in a code.bin of mods/character_limit, which moves it in all functions */
    LIMIT_INSTRUCTION = 0x58FE3C,

    PLAYER_ROW = 0x08,          /* its row of base_param.bin, as 0x5890B0 reads it */
    ROW_NUMBER = 0x4C,          /* halfword, "No.%03u" on the cards of the list */
    NO_NUMBER = 0xFFFF,

    /* a pane of the layout. The links of the tree point at the node inside the pane, not at its start */
    PANE_NODE = 0x04,
    NODE_PARENT = 0x00, NODE_FIRST_CHILD = 0x04, NODE_NEXT = 0x08,
    PANE_NAME = 0x18,           /* ASCII */
    PANE_X = 0x68, PANE_Y = 0x6C, PANE_WIDTH = 0x70, PANE_HEIGHT = 0x74, /* floats, from the parent's centre, y down */
    PANE_SCALE_X = 0x78, PANE_SCALE_Y = 0x7C,
    PANE_SET_VISIBLE = 0x38,    /* in its vtable: f(pane, 0 or 1) */
    TEXT_LETTERS = 0x33C,       /* 0x200 wide letters, used by 0x156410 */
    TEXT_ALIGNMENT = 0x740,

    /* what we keep in the second half of those letters */
    KEPT = TEXT_LETTERS + 0x300,
    KEPT_MAGIC = KEPT, KEPT_PARENT = KEPT + 4, KEPT_PANE = KEPT + 8 /* 7 words */, KEPT_LETTERS = KEPT + 0x24,
    MOST_LETTERS = 0x60,
    MAGIC_KEPT = 0x6E756D62,    /* "numb" */
    MOST_PANES = 256,           /* next to each other; the screen has about 12 there */
};
/* the place of the number: the box reaches from -128 to 128 across, the race and the gender icon are at y -57 */
static const uint32_t PANE_FIELDS[7] = { PANE_X, PANE_Y, PANE_WIDTH, PANE_HEIGHT, PANE_SCALE_X, PANE_SCALE_Y, TEXT_ALIGNMENT };
static uint32_t our_field(int index) {
    static const float PLACE[6] = { 84.0f, -57.0f, 80.0f, 27.0f, 0.8f, 0.8f }; /* letters as big as the race's */
    uint32_t word = 0x102; /* alignment: to the right, in the middle up and down */
    if (index < 6) memcpy(&word, &PLACE[index], 4);
    return word;
}

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known;
}

/* an ARM immediate: 8 bits, turned right by twice the 4 above them */
static uint32_t immediate(uint32_t instruction) {
    uint32_t value = instruction & 0xFF, turn = (instruction >> 8 & 0xF) * 2;
    return turn ? value >> turn | value << (32 - turn) : value;
}
static uint32_t row_at(Context *ctx, uint32_t characters, uint32_t index) {
    uint32_t limit = immediate(mem_read32(ctx, LIMIT_INSTRUCTION));
    if (index < 2) return characters + CHARACTERS_OWN_ROWS + index * ROW_SIZE;
    if (index < limit) return mem_read32(ctx, characters + CHARACTERS_TABLE) + index * ROW_SIZE;
    return mem_read32(ctx, characters + CHARACTERS_SYSTEM_TABLE) + (index - limit) * ROW_SIZE;
}

/* ---- the text ---- */
static int is_borrowed(Context *ctx, uint32_t text) { return mem_read32(ctx, text + KEPT_MAGIC) == MAGIC_KEPT; }

/* the screen's text, 0 when it isn't the one we know */
static uint32_t empty_text(Context *ctx, uint32_t screen) {
    static const char NAME[] = "Text_nolist";
    uint32_t text = mem_read32(ctx, screen + SCREEN_EMPTY_TEXT);
    if (!text) return 0;
    for (uint32_t i = 0; i < sizeof NAME; i++)
        if (mem_read8(ctx, text + PANE_NAME + i) != (uint8_t)NAME[i]) return 0;
    return text;
}

/* takes the pane out of the tree and makes it the last child of `parent` (a node); 0 when the tree isn't as expected */
static int move_pane(Context *ctx, uint32_t pane, uint32_t parent) {
    uint32_t node = pane + PANE_NODE, link = mem_read32(ctx, node + NODE_PARENT) + NODE_FIRST_CHILD, last = parent + NODE_FIRST_CHILD;
    int count = 0;
    while (mem_read32(ctx, link) != node) {
        link = mem_read32(ctx, link) + NODE_NEXT;
        if (link == NODE_NEXT || ++count > MOST_PANES) return 0;
    }
    for (count = 0; mem_read32(ctx, last); last = mem_read32(ctx, last) + NODE_NEXT)
        if (++count > MOST_PANES) return 0;
    mem_write32(ctx, link, mem_read32(ctx, node + NODE_NEXT));
    mem_write32(ctx, last, node);
    mem_write32(ctx, node + NODE_PARENT, parent);
    mem_write32(ctx, node + NODE_NEXT, 0);
    return 1;
}

static int borrow(Context *ctx, uint32_t text, uint32_t profile) {
    if (is_borrowed(ctx, text)) return 1;
    uint32_t length = 0, parent = mem_read32(ctx, text + PANE_NODE + NODE_PARENT);
    while (length < MOST_LETTERS && mem_read16(ctx, text + TEXT_LETTERS + 2 * length)) length++;
    if (length == MOST_LETTERS || !parent || !move_pane(ctx, text, profile + PANE_NODE)) return 0;
    for (uint32_t i = 0; i <= length; i++)
        mem_write16(ctx, text + KEPT_LETTERS + 2 * i, mem_read16(ctx, text + TEXT_LETTERS + 2 * i));
    for (int i = 0; i < 7; i++) {
        mem_write32(ctx, text + KEPT_PANE + 4 * i, mem_read32(ctx, text + PANE_FIELDS[i]));
        mem_write32(ctx, text + PANE_FIELDS[i], our_field(i));
    }
    mem_write32(ctx, text + KEPT_PARENT, parent);
    mem_write32(ctx, text + KEPT_MAGIC, MAGIC_KEPT);
    return 1;
}
static int give_back(Context *ctx, uint32_t text) {
    if (!move_pane(ctx, text, mem_read32(ctx, text + KEPT_PARENT))) return 0;
    for (int i = 0; i < 7; i++) mem_write32(ctx, text + PANE_FIELDS[i], mem_read32(ctx, text + KEPT_PANE + 4 * i));
    for (uint32_t i = 0; i < MOST_LETTERS; i++) {
        uint32_t letter = mem_read16(ctx, text + KEPT_LETTERS + 2 * i);
        mem_write16(ctx, text + TEXT_LETTERS + 2 * i, letter);
        if (!letter) break;
    }
    mem_write32(ctx, text + KEPT_MAGIC, 0);
    return 1;
}
/* "No.0043"; 1024 and on are characters of mods */
static void write_number(Context *ctx, uint32_t text, uint32_t number) {
    uint16_t letters[9] = { 'N', 'o', '.' };
    int at = 3;
    for (uint32_t unit = number > 9999 ? 10000 : 1000; unit; unit /= 10) letters[at++] = (uint16_t)('0' + number / unit % 10);
    letters[at] = 0;
    for (int i = 0; i <= at; i++) mem_write16(ctx, text + TEXT_LETTERS + 2 * i, letters[i]);
}

/* ---- the hint ---- */
enum { HINT_MOST = 0x100 };
#define FULL_WIDTH_QUESTION_MARK 0xFF1Fu

/* A mod's character that a fusion makes: which two it takes. The game's own have that among the texts of mods/character_hints */
enum {
    FIRST_OF_MODS = 1024,       /* the number */
    ROW_ID = 0x00, ROW_NAME_KEY = 0x18,
    CHARACTERS_BATTLE_FUSIONS = 0x2F0,  /* rows of fusion_chara_no_param: the two, then two results; their count in the next word */
    BATTLE_ROW_SIZE = 0x8C, BATTLE_RESULTS = 8,
    CHARACTERS_EX_FUSIONS = 0x2FC,      /* the object with the rows of ex_fusion_chara_no_param at +4: the result, then the two */
    EX_ROWS = 4, EX_ROW_SIZE = 0x4C, EX_MEMBERS = 4,
    FUSIONS_MOST = 20000,
    NAME_MOST = 21,             /* letters of a name, " No.1024 +" has to fit on the same line */
};
static uint32_t write_plain(Context *ctx, uint32_t to, const char *from) {
    for (; *from; from++, to += 2) mem_write16(ctx, to, (uint8_t)*from);
    return to;
}
static uint32_t write_member(Context *ctx, uint32_t to, uint32_t characters, uint32_t id) {
    uint32_t limit = immediate(mem_read32(ctx, LIMIT_INSTRUCTION)), row = 0;
    if (!id) return write_plain(ctx, to, "Your hero"); /* the created character has id 0 */
    for (uint32_t index = 2; !row && index < limit; index++)
        if (mem_read32(ctx, row_at(ctx, characters, index) + ROW_ID) == id) row = row_at(ctx, characters, index);
    uint32_t name = row ? fusions_name_text(ctx, mem_read32(ctx, row + ROW_NAME_KEY)) : 0;
    if (!name) return write_plain(ctx, to, "somebody");
    for (int i = 0; i < NAME_MOST; i++, name += 2, to += 2) {
        uint16_t letter = mem_read16(ctx, name);
        if (!letter) break;
        mem_write16(ctx, to, letter);
    }
    uint32_t number = mem_read16(ctx, row + ROW_NUMBER);
    if (number > 9999) return to;
    to = write_plain(ctx, to, " No.");
    for (uint32_t unit = number > 999 ? 1000 : 100; unit; unit /= 10, to += 2) mem_write16(ctx, to, (uint16_t)('0' + number / unit % 10));
    return to;
}
/* where the text ends then, 0 for one who isn't made by a fusion */
static uint32_t write_members(Context *ctx, uint32_t to, uint32_t characters, uint32_t id) {
    uint32_t object = mem_read32(ctx, characters + CHARACTERS_EX_FUSIONS), two = 0;
    uint32_t row = object ? mem_read32(ctx, object + EX_ROWS) : 0, count = row ? mem_read32(ctx, object + EX_ROWS + 4) : 0;
    for (uint32_t i = 0; !two && i < count && i < FUSIONS_MOST; i++, row += EX_ROW_SIZE) if (mem_read32(ctx, row) == id) two = row + EX_MEMBERS;
    int in_battle = !two;
    row = mem_read32(ctx, characters + CHARACTERS_BATTLE_FUSIONS), count = row ? mem_read32(ctx, characters + CHARACTERS_BATTLE_FUSIONS + 4) : 0;
    for (uint32_t i = 0; !two && i < count && i < FUSIONS_MOST; i++, row += BATTLE_ROW_SIZE)
        if ((mem_read32(ctx, row + BATTLE_RESULTS) & 0xFFFFFF) == id || (mem_read32(ctx, row + BATTLE_RESULTS + 4) & 0xFFFFFF) == id) two = row;
    if (!two) return 0;
    to = write_plain(ctx, to, in_battle ? "Fusion in battle:\n" : "EX Fusion:\n");
    to = write_member(ctx, to, characters, mem_read32(ctx, two) & 0xFFFFFF);
    to = write_plain(ctx, to, " +\n");
    return write_member(ctx, to, characters, mem_read32(ctx, two + 4) & 0xFFFFFF);
}

/* the text about a character that is still only ??? gets the hint below it. Was there one to write? */
static int write_hint(Context *ctx, uint32_t text, uint32_t number, uint32_t characters, uint32_t id) {
    uint32_t at = 0;
    char hint[HINT_MOST];
    for (uint32_t letter; (letter = mem_read16(ctx, text + TEXT_LETTERS + 2 * at)) == '?' || letter == FULL_WIDTH_QUESTION_MARK;)
        if (++at > 3) return 0;
    if (at != 3 || mem_read16(ctx, text + TEXT_LETTERS + 2 * at)) return 0;
    uint32_t end = number >= FIRST_OF_MODS ? write_members(ctx, text + TEXT_LETTERS + 2 * (at + 1), characters, id) : 0;
    if (end) {
        mem_write16(ctx, text + TEXT_LETTERS + 2 * at, '\n');
        mem_write16(ctx, end, 0);
        return 1;
    }
    fusions_character_hint(number, hint, HINT_MOST);
    if (!hint[0]) return 0;
    mem_write16(ctx, text + TEXT_LETTERS + 2 * at++, '\n');
    for (int i = 0; i < HINT_MOST; i++) {
        mem_write16(ctx, text + TEXT_LETTERS + 2 * at++, (uint8_t)hint[i]);
        if (!hint[i]) break;
    }
    return 1;
}

/* ---- calling the game's functions ----
 * As in mods/uncensored/uncensored.c: the host can stop the game inside a function we call and go on later without us, so what
 * we need afterwards is in a frame on the game's stack. */
#define MAGIC 0x6E6F2E20u
enum job { JOB_NUMBER, JOB_GIVE_BACK };
enum {
    FRAME_STACK_ARGUMENT = 0x00, /* SHOW_INDEX has one, it finds it here */
    FRAME_MAGIC = 0x04, FRAME_ENTRY = 0x08, FRAME_RETURN = 0x0C, FRAME_JOB = 0x10, FRAME_STEP = 0x14, FRAME_TEXT = 0x18,
    FRAME_ARGUMENTS = 0x1C, /* r0 to r3 */
    FRAME_FUNCTION = 0x2C,  /* the overridden one, its own work is done before or after ours */
    FRAME_SIZE = 0x30,
};
static int has_frame(Context *ctx) {
    uint32_t sp = ctx->r[13];
    return mem_read32(ctx, sp + FRAME_MAGIC) == MAGIC && mem_read32(ctx, sp + FRAME_ENTRY) == sp + FRAME_SIZE;
}
static void open_frame(Context *ctx, enum job job, uint32_t function, uint32_t text) {
    uint32_t entry = ctx->r[13], sp = entry - FRAME_SIZE;
    mem_write32(ctx, sp + FRAME_STACK_ARGUMENT, mem_read32(ctx, entry));
    mem_write32(ctx, sp + FRAME_MAGIC, MAGIC);
    mem_write32(ctx, sp + FRAME_FUNCTION, function);
    mem_write32(ctx, sp + FRAME_ENTRY, entry);
    mem_write32(ctx, sp + FRAME_RETURN, ctx->r[14]);
    mem_write32(ctx, sp + FRAME_JOB, job);
    mem_write32(ctx, sp + FRAME_STEP, 0);
    mem_write32(ctx, sp + FRAME_TEXT, text);
    for (int i = 0; i < 4; i++) mem_write32(ctx, sp + FRAME_ARGUMENTS + 4 * i, ctx->r[i]);
    ctx->r[13] = sp;
}
static void close_frame(Context *ctx) {
    uint32_t sp = ctx->r[13];
    for (int i = 0; i < 4; i++) ctx->r[i] = mem_read32(ctx, sp + FRAME_ARGUMENTS + 4 * i);
    ctx->r[14] = mem_read32(ctx, sp + FRAME_RETURN);
    ctx->r[13] = sp + FRAME_SIZE;
    mem_write32(ctx, sp + FRAME_MAGIC, 0);
}
static void prepare_call(Context *ctx, uint32_t function, uint32_t r0, uint32_t r1, uint32_t r2) {
    ctx->r[0] = r0, ctx->r[1] = r1, ctx->r[2] = r2, ctx->r[3] = 0;
    ctx->r[14] = BACK;
    ctx->r[15] = function;
    ctx->thumb = 0;
}

/* the game's own code of the overridden function, with the arguments that are in the registers */
static uint32_t run_original(Context *ctx, uint32_t function) {
    ctx->r[15] = function;
    if (function == FILL_PROFILE) return RECOMP_ORIGINAL(0x003AD018)(ctx);
    if (function == SHOW_CHARACTER) return RECOMP_ORIGINAL(0x003ADA5C)(ctx);
    return RECOMP_ORIGINAL(0x003AE860)(ctx);
}

static uint32_t go_on(Context *ctx) {
    for (;;) {
        uint32_t sp = ctx->r[13], step = mem_read32(ctx, sp + FRAME_STEP), text = mem_read32(ctx, sp + FRAME_TEXT), went_to;
        uint32_t function = mem_read32(ctx, sp + FRAME_FUNCTION);
        mem_write32(ctx, sp + FRAME_STEP, step + 1);
        if (mem_read32(ctx, sp + FRAME_JOB) == JOB_GIVE_BACK) {
            if (step) {
                close_frame(ctx);
                return run_original(ctx, function);
            }
            prepare_call(ctx, SET_TEXT, text, text + TEXT_LETTERS, 1);
            went_to = recomp_call(ctx);
        } else if (step == 0) { /* the game's own work, its arguments are still in r0 to r3 */
            ctx->r[14] = BACK;
            went_to = run_original(ctx, function);
        } else if (step == 1) {
            prepare_call(ctx, END_ANIMATIONS, text, 0, 0);
            went_to = recomp_call(ctx);
        } else {
            uint32_t screen = mem_read32(ctx, sp + FRAME_ARGUMENTS), who = mem_read32(ctx, sp + FRAME_ARGUMENTS + 4);
            uint32_t row = function == SHOW_INDEX ? row_at(ctx, mem_read32(ctx, screen + SCREEN_CHARACTERS), who)
                                                  : mem_read32(ctx, who + PLAYER_ROW);
            uint32_t number = row ? mem_read16(ctx, row + ROW_NUMBER) : NO_NUMBER;
            int shown = number != NO_NUMBER;
            uint32_t about = mem_read32(ctx, screen + SCREEN_ABOUT);
            int finished = step == 5 || (step == 4 && !(shown && function == SHOW_INDEX && about && write_hint(ctx, about, number, mem_read32(ctx, screen + SCREEN_CHARACTERS), mem_read32(ctx, row + ROW_ID))));
            if (finished || (step == 2 && !borrow(ctx, text, mem_read32(ctx, screen + SCREEN_PROFILE)))) {
                close_frame(ctx);
                RETURN_TO(ctx->r[14]);
            }
            if (step == 2) {
                if (shown) write_number(ctx, text, number);
                prepare_call(ctx, SET_TEXT, text, text + TEXT_LETTERS, 1);
            } else if (step == 4) {
                prepare_call(ctx, SET_TEXT, about, about + TEXT_LETTERS, 1);
            } else {
                prepare_call(ctx, mem_read32(ctx, mem_read32(ctx, text) + PANE_SET_VISIBLE), text, shown, 0);
            }
            went_to = recomp_call(ctx);
        }
        if (went_to != BACK) return went_to; /* stopped, or the rest ran already (glue/CALLS_PLAN.md) */
    }
}

RECOMP_OVERRIDE(0x003AD320) {
    if (has_frame(ctx)) return go_on(ctx);
    TAIL_CALL(RECOMP_ORIGINAL(0x003AD320));
}

/* what an override does before the game: 1 when it has opened a frame */
static int begin(Context *ctx, uint32_t function, int nobody) {
    /* the original that we called can stop right at its start, then the host looks its address up again */
    if (!enabled() || (ctx->r[14] == BACK && has_frame(ctx))) return 0;
    uint32_t screen = ctx->r[0], text = empty_text(ctx, screen);
    if (!text || !mem_read32(ctx, screen + SCREEN_PROFILE)) return 0;
    if (!nobody) open_frame(ctx, JOB_NUMBER, function, text);
    else if (is_borrowed(ctx, text) && give_back(ctx, text)) open_frame(ctx, JOB_GIVE_BACK, function, text);
    else return 0;
    return 1;
}

RECOMP_OVERRIDE(0x003AD018) {
    if (ctx->r[1] && begin(ctx, FILL_PROFILE, 0)) return go_on(ctx);
    TAIL_CALL(RECOMP_ORIGINAL(0x003AD018));
}

RECOMP_OVERRIDE(0x003ADA5C) {
    /* a character's number comes with its profile, 0x3AD018 */
    if (!ctx->r[1] && begin(ctx, SHOW_CHARACTER, 1)) return go_on(ctx);
    TAIL_CALL(RECOMP_ORIGINAL(0x003ADA5C));
}

RECOMP_OVERRIDE(0x003AE860) {
    const uint32_t nobody = 0xFFFFFFFF;
    if (begin(ctx, SHOW_INDEX, ctx->r[1] == nobody)) return go_on(ctx);
    TAIL_CALL(RECOMP_ORIGINAL(0x003AE860));
}

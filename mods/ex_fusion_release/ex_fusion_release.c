/* Mod: an EX fusion can have a fused character in it, and whoever is inside an EX fusion that isn't there any more is free again after loading.
 *
 * A character in an EX fusion is marked as inside one and can't be used until the fusion is taken apart. When the game loads, it takes
 * away a fused character whose fusion doesn't add up, but leaves the marks of the two it was made of: they would be lost for good.
 * That can't happen with the game's own fusions. With those of mods it can: the mod is off.
 * "Doesn't add up" is also what it says of a fused character who is inside another fusion, as he isn't available: the game has no such
 * fusion. Here he stays, so that fusions of fusions work (user, 2026-12-29).
 * For the same reason the pages of the machine never ask if a fused character is inside a fusion: he could be fused again while he was in one,
 * and "EX Fused" didn't show. Here they get the answer from his mark, as for everybody else (user, 2026-12-29).
 * And the page that undoes fusions leaves out who is inside another one: taken apart in there, he would be back once the outer one is undone,
 * beside the two he was made of.
 * On these pages the portraits of those inside a fusion have the orange "!" of the label "EX Fused" (user, 2026-12-29).
 * Addresses are v2.2.0's. README.md has how the game goes about it.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum {
    CHARACTERS_TABLE = 0x78,        /* 0x58FE18: records by index, from 2 to the limit */
    CHARACTERS_FUSIONS = 0x2FC,     /* the object of the EX fusions */
    CHARACTERS_CREATED = 0xC2C,     /* the created characters */
    CHARACTERS_OWNED = 0xC30,       /* its first word points to an entry for each index */
    RECORD_SIZE = 0x54,
    FIRST_IN_TABLE = 2,

    FUSIONS_ROWS = 0x4,             /* rows of ex_fusion_chara_no_param, their count in the next word */
    ROW_SIZE = 0x4C,
    ROW_RESULT = 0x0, ROW_FIRST = 0x4, ROW_SECOND = 0x8,
    ROWS_MOST = 20000,

    ENTRY_SIZE = 0x10,
    ENTRY_FLAGS = 0xC,
    ENTRY_OWNED = 1,                /* 0x5914A8 */
    ENTRY_AVAILABLE = 8,            /* 0x5912FC */
    ENTRY_INSIDE = 0x10,            /* 0x591554; only 0x4249B4 sets it, which makes an EX fusion */

    CREATED_SAVED = 2,              /* the created heroes of a save */
    CREATED_SIZE = 0x228,
    CREATED_PARTNER = 0x8,
    CREATED_FLAGS = 0x20,
    CREATED_IS_FUSED = 2,

    HERO = 0,

    /* a character as the pages have it */
    PERSON_IS_THERE = 0x0,          /* a byte */
    PERSON_ID = 0x4,                /* its low 24 bits, and what kind he is above that */
    PERSON_MEMBERS = 0xC,           /* what he is made of, 0 for nobody's fusion */
    ID_BITS = 0xFFFFFF, KIND_BITS = 0xF0FFFFFF,
    FREE_FUSION = 1, FREE_FUSION_2 = 0x60000, HERO_ALONE = 0x30000, HERO_ALONE_2 = 0x40000, NOBODY = 0x400001, /* 0x5883A4, 0x590D98 */
    CHARACTERS_POINTER = 0x6FC1D0,  /* the character manager, 0x422EF0 returns it. In one piece: older versions have it 4 lower from 0x6FC1B4 on */
    IS_INSIDE = 0x591554,           /* f(manager, id): is he marked as inside one? */

    /* the page of the machine where one picks whose fusion to undo (0xCD22A387) */
    UNDO_PAGE = 0x6DAB60,           /* its functions, the first word of the page */
    PAGE_LIST = 0x6D4,              /* its list of characters */
    LIST_CHARACTERS = 0x14,         /* the character manager */
    UNDO_PAGE_COUNTS = 0x3C90BC,    /* where 0x3C9024 counts up to the character it starts with, asking who is a fusion */
    NOT_IN_LIST = 0xFFFFFFFF,

    /* 0x429598 sets up the characters of a save. After 0x42592C, which puts them in order, it calls 0x42B9A4 from here */
    SET_UP_RETURNS = 0x42A324,
    /* where 0x42592C asks if the result of an EX fusion is available; with no as the answer it takes him away */
    RESULT_ASKED = 0x425C6C,

    /* 0x58FE3C: cmp r1, #limit. 0x440, more in a code.bin of mods/character_limit */
    LIMIT_INSTRUCTION = 0x58FE3C,
    LIMIT_INSTRUCTION_CMP_R1 = 0xE3510,
    LIMIT_MOST = 4096,

    /* the hero: index 0, and in the lists the one of HERO_ALONE, which is the limit + this (0x381428) */
    HERO_SYSTEM_INDEX = 0xC,
    CREATED_IN_USE = 0xF20,         /* 0x590D98: which created character the player is, 0 or 1 for those of the save */

    /* a character's card, 0x37FA3C sets it up */
    CARD_LAYOUT = 0x4,              /* the layout it is in; the first word of that is the menu */
    CARD_PANE = 0xC,
    /* who calls 0x37EC08, start and end: the raised limit moves the calls within a function */
    LIST_CARDS = 0x380EC8, LIST_CARDS_END = 0x38103C,       /* r4 is the list */
    TREE_CARDS = 0x3D4D6C, TREE_CARDS_END = 0x3D4EDC,       /* the tree of partners */
    FIRST_CARD = 0x3CDCD0, FIRST_CARD_END = 0x3CDF1C,       /* the first person beside the list or tree of partners */
    FIRST_PAGE = 0x6DB344, SECOND_PAGE = 0x6DC19C,      /* the pages with a list, by their functions, as UNDO_PAGE */

    /* menus, layouts and panes as in mods/one_screen */
    MENU_LAYOUTS = 0x1008, MENU_LAYOUT_COUNT = 16,
    LAYOUT_ROOT = 0x08, LAYOUT_HASH = 0x10C,
    PANE_FIRST_CHILD = 0x08, PANE_NEXT = 0x0C,          /* both point at the other pane's +4 */
    PANE_NAME = 0x18, NAME_MOST = 48,
    PANE_X = 0x68, PANE_Y = 0x6C, PANE_WIDTH = 0x70, PANE_HEIGHT = 0x74,
    PANE_SHOWN = 0x170,
    PANE_MOST_CHILDREN = 32,
    /* a picture's own part: 0x547D78 gives it another texture, these are what it writes */
    PICTURE_CLASS = 0x6DF4B4,
    PICTURE_ITEM = 0x1B0, ITEM_TEXTURE = 0x34,
    PICTURE_TEXTURE = 0x1B8, PICTURE_CORNERS = 0x208,   /* left, top, right, bottom in the texture */
};
#define STATUS_LAYOUT 0x2CFDCF90u   /* the top screen of the pages, with the label "EX Fused" */
#define LABEL_MARK "Part_status01/Null_fusion/Null_fusion_now01/Part_mokuteki01/Null_0/Picture_mokuteki01_icon01"
/* A card's place for a picture that these pages never use. The game's red "!" for somebody new is above it */
#define CARD_SPARE "Button_0/Null_cost/Picture_cost01"
#define TREE_CARD "Part_button_char01"  /* the card's pane is the one above it in the tree of partners */
static const float MARK_X = -17, MARK_Y = -14, MARK_SIZE = 18; /* the card is 50 x 72, from its middle */

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known;
}

static uint32_t character_limit(Context *ctx) {
    uint32_t instruction = mem_read32(ctx, LIMIT_INSTRUCTION), value = instruction & 0xFF, turn = (instruction >> 8 & 15) * 2;
    if (turn) value = value >> turn | value << (32 - turn);
    return instruction >> 12 == LIMIT_INSTRUCTION_CMP_R1 && value <= LIMIT_MOST ? value : 0;
}

typedef struct { uint32_t characters, records, entries, limit; } Cast;

static int is_owned(Context *ctx, Cast cast, uint32_t id) {
    for (uint32_t index = FIRST_IN_TABLE; index < cast.limit; index++)
        if (mem_read32(ctx, cast.records + index * RECORD_SIZE) == id) return mem_read8(ctx, cast.entries + index * ENTRY_SIZE + ENTRY_FLAGS) & ENTRY_OWNED;
    return 0;
}

/* is there a fusion now that has this character in it? Yes when it can't be told */
static int is_in_fusion(Context *ctx, Cast cast, uint32_t id) {
    uint32_t created = mem_read32(ctx, cast.characters + CHARACTERS_CREATED), heroes = created ? mem_read32(ctx, created) : 0;
    if (!heroes) return 1;
    for (uint32_t hero = heroes; hero < heroes + CREATED_SAVED * CREATED_SIZE; hero += CREATED_SIZE)
        if (mem_read8(ctx, hero + CREATED_FLAGS) & CREATED_IS_FUSED && mem_read32(ctx, hero + CREATED_PARTNER) == id) return 1;
    uint32_t fusions = mem_read32(ctx, cast.characters + CHARACTERS_FUSIONS), row = fusions ? mem_read32(ctx, fusions + FUSIONS_ROWS) : 0;
    uint32_t count = row ? mem_read32(ctx, fusions + FUSIONS_ROWS + 4) : 0;
    if (!count || count > ROWS_MOST) return 1;
    for (uint32_t i = 0; i < count; i++, row += ROW_SIZE) {
        uint32_t result = mem_read32(ctx, row + ROW_RESULT);
        if (result == HERO || (mem_read32(ctx, row + ROW_FIRST) != id && mem_read32(ctx, row + ROW_SECOND) != id)) continue;
        if (is_owned(ctx, cast, result)) return 1;
    }
    return 0;
}

/* f(owned characters, id): is he available? r4 is the character manager where 0x42592C asks */
RECOMP_OVERRIDE(0x005912FC) {
    if (enabled() && ctx->r[14] == RESULT_ASKED) {
        uint32_t entries = mem_read32(ctx, ctx->r[0]), records = mem_read32(ctx, ctx->r[4] + CHARACTERS_TABLE), limit = character_limit(ctx);
        for (uint32_t index = FIRST_IN_TABLE; entries && records && index < limit; index++) {
            if (mem_read32(ctx, records + index * RECORD_SIZE) != ctx->r[1]) continue;
            if (!(mem_read8(ctx, entries + index * ENTRY_SIZE + ENTRY_FLAGS) & ENTRY_INSIDE)) break;
            ctx->r[0] = 1;
            RETURN_TO(ctx->r[14]);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x005912FC));
}

/* f(created characters, .., ..): r4 is the character manager where 0x429598 calls it */
RECOMP_OVERRIDE(0x0042B9A4) {
    if (enabled() && ctx->r[14] == SET_UP_RETURNS) {
        Cast cast = {ctx->r[4], mem_read32(ctx, ctx->r[4] + CHARACTERS_TABLE), 0, character_limit(ctx)};
        uint32_t owned = mem_read32(ctx, cast.characters + CHARACTERS_OWNED);
        cast.entries = owned ? mem_read32(ctx, owned) : 0;
        for (uint32_t index = FIRST_IN_TABLE; cast.records && cast.entries && index < cast.limit; index++) {
            uint32_t flags_at = cast.entries + index * ENTRY_SIZE + ENTRY_FLAGS, flags = mem_read8(ctx, flags_at);
            if (!(flags & ENTRY_INSIDE) || !(flags & ENTRY_OWNED)) continue;
            if (!is_in_fusion(ctx, cast, mem_read32(ctx, cast.records + index * RECORD_SIZE)))
                mem_write8(ctx, flags_at, (uint8_t)((flags & ~ENTRY_INSIDE) | ENTRY_AVAILABLE));
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0042B9A4));
}

/* f(character): is he inside an EX fusion? The game says no to everybody who is a fusion himself */
RECOMP_OVERRIDE(0x00590D98) {
    uint32_t person = ctx->r[0];
    if (enabled() && mem_read32(ctx, person + PERSON_MEMBERS) && mem_read8(ctx, person + PERSON_IS_THERE)) {
        uint32_t kind = mem_read32(ctx, person + PERSON_ID) & KIND_BITS, id = kind & ID_BITS;
        if (kind != FREE_FUSION && kind != FREE_FUSION_2 && id != HERO && id != HERO_ALONE && id != HERO_ALONE_2 && id != NOBODY) {
            ctx->r[0] = mem_read32(ctx, CHARACTERS_POINTER);
            ctx->r[1] = id;
            ctx->r[15] = IS_INSIDE;
            return recomp_call(ctx);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00590D98));
}

/* f(list, indices): takes everybody out of a list being made whom the player doesn't have */
RECOMP_OVERRIDE(0x00380D28) {
    uint32_t list = ctx->r[0], indices = ctx->r[1];
    if (enabled() && mem_read32(ctx, list - PAGE_LIST) == UNDO_PAGE) {
        uint32_t characters = mem_read32(ctx, list + LIST_CHARACTERS), owned = characters ? mem_read32(ctx, characters + CHARACTERS_OWNED) : 0;
        uint32_t entries = owned ? mem_read32(ctx, owned) : 0, limit = character_limit(ctx);
        for (uint32_t i = 0; entries && i < limit; i++) {
            uint32_t index = mem_read32(ctx, indices + i * 4);
            if (index >= FIRST_IN_TABLE && index < limit && mem_read8(ctx, entries + index * ENTRY_SIZE + ENTRY_FLAGS) & ENTRY_INSIDE)
                mem_write32(ctx, indices + i * 4, NOT_IN_LIST);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00380D28));
}

/* f(character): is he a fusion? The same ones have to be left out where the page counts */
RECOMP_OVERRIDE(0x005879A8) {
    if (ctx->r[14] == UNDO_PAGE_COUNTS && enabled()) {
        uint32_t person = ctx->r[0], characters = mem_read32(ctx, CHARACTERS_POINTER);
        uint32_t owned = characters ? mem_read32(ctx, characters + CHARACTERS_OWNED) : 0, entries = owned ? mem_read32(ctx, owned) : 0;
        uint32_t index = ctx->r[5];     /* what the page counts with */
        if (entries && index >= FIRST_IN_TABLE && index < character_limit(ctx) && mem_read32(ctx, person + PERSON_MEMBERS)
            && mem_read8(ctx, entries + index * ENTRY_SIZE + ENTRY_FLAGS) & ENTRY_INSIDE) {
            ctx->r[0] = 0;
            RETURN_TO(ctx->r[14]);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x005879A8));
}

/* ---- the mark on the portraits ---- */
static uint32_t pane_at(Context *ctx, uint32_t pane, const char *path) {
    while (pane && *path) {
        uint32_t length = (uint32_t)strcspn(path, "/"), node = mem_read32(ctx, pane + PANE_FIRST_CHILD), found = 0;
        if (length >= NAME_MOST) return 0;
        for (int i = 0; node && !found && i < PANE_MOST_CHILDREN; i++) {
            uint32_t child = node - 4, k = 0;
            while (k < length && mem_read8(ctx, child + PANE_NAME + k) == (uint8_t)path[k]) k++;
            if (k == length && !mem_read8(ctx, child + PANE_NAME + k)) found = child;
            node = mem_read32(ctx, child + PANE_NEXT);
        }
        pane = found;
        path += length + (path[length] == '/');
    }
    return pane;
}

static uint32_t label_mark(Context *ctx, uint32_t menu) {
    for (uint32_t i = 0; menu && i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (layout && mem_read32(ctx, layout + LAYOUT_HASH) == STATUS_LAYOUT) return pane_at(ctx, mem_read32(ctx, layout + LAYOUT_ROOT), LABEL_MARK);
    }
    return 0;
}

/* the same answer as the label's, for a card's index */
static int is_marked_inside(Context *ctx, uint32_t index) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER), limit = character_limit(ctx);
    if (!characters || !limit || index == NOT_IN_LIST) return 0;
    if (index == HERO || index == limit + HERO_SYSTEM_INDEX) {
        uint32_t created = mem_read32(ctx, characters + CHARACTERS_CREATED), heroes = created ? mem_read32(ctx, created) : 0;
        uint32_t which = heroes ? mem_read32(ctx, created + CREATED_IN_USE) : CREATED_SAVED, hero = heroes + which * CREATED_SIZE;
        return which < CREATED_SAVED && mem_read8(ctx, hero + CREATED_FLAGS) & CREATED_IS_FUSED && mem_read32(ctx, hero + CREATED_PARTNER) != 0xFFFFFFFF;
    }
    uint32_t owned = mem_read32(ctx, characters + CHARACTERS_OWNED), entries = owned ? mem_read32(ctx, owned) : 0;
    return entries && index >= FIRST_IN_TABLE && index < limit && mem_read8(ctx, entries + index * ENTRY_SIZE + ENTRY_FLAGS) & ENTRY_INSIDE;
}

static int is_card_of_machine(Context *ctx) {
    uint32_t from = ctx->r[14];
    if ((from > TREE_CARDS && from < TREE_CARDS_END) || (from > FIRST_CARD && from < FIRST_CARD_END)) return 1;
    if (from <= LIST_CARDS || from >= LIST_CARDS_END) return 0;
    uint32_t page = mem_read32(ctx, ctx->r[4] - PAGE_LIST);
    return page == FIRST_PAGE || page == SECOND_PAGE || page == UNDO_PAGE;
}

static void write_float(Context *ctx, uint32_t at, float value) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof bits);
    mem_write32(ctx, at, bits);
}

/* f(card, index, ..): puts a character on a card. It hides the spare picture first (0x37F948), so the mark comes after that, below */
static uint32_t card_of_machine;
RECOMP_OVERRIDE(0x0037EC08) {
    card_of_machine = enabled() && is_card_of_machine(ctx) ? ctx->r[0] : 0;
    TAIL_CALL(RECOMP_ORIGINAL(0x0037EC08));
}

/* f(card, index, ..): the rank and the text of a card, what 0x37EC08 does last */
RECOMP_OVERRIDE(0x0037E798) {
    uint32_t card = ctx->r[0], pane = card && card == card_of_machine && is_marked_inside(ctx, ctx->r[1]) ? mem_read32(ctx, card + CARD_PANE) : 0;
    uint32_t layout = pane ? mem_read32(ctx, card + CARD_LAYOUT) : 0;
    uint32_t spare = layout ? pane_at(ctx, pane, CARD_SPARE) : 0;
    if (layout && !spare) spare = pane_at(ctx, pane_at(ctx, pane, TREE_CARD), CARD_SPARE);
    uint32_t mark = spare ? label_mark(ctx, mem_read32(ctx, layout)) : 0;
    card_of_machine = 0;
    if (mark && mem_read32(ctx, mark) == PICTURE_CLASS && mem_read32(ctx, spare) == PICTURE_CLASS) {
        write_float(ctx, spare + PANE_X, MARK_X);
        write_float(ctx, spare + PANE_Y, MARK_Y);
        write_float(ctx, spare + PANE_WIDTH, MARK_SIZE);
        write_float(ctx, spare + PANE_HEIGHT, MARK_SIZE);
        for (uint32_t i = 0; i < 4; i++) mem_write32(ctx, spare + PICTURE_CORNERS + 4 * i, mem_read32(ctx, mark + PICTURE_CORNERS + 4 * i));
        mem_write32(ctx, spare + PICTURE_TEXTURE, mem_read32(ctx, mark + PICTURE_TEXTURE));
        mem_write32(ctx, mem_read32(ctx, spare + PICTURE_ITEM) + ITEM_TEXTURE, mem_read32(ctx, mem_read32(ctx, mark + PICTURE_ITEM) + ITEM_TEXTURE));
        mem_write8(ctx, spare + PANE_SHOWN, mem_read8(ctx, spare + PANE_SHOWN) | 1);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0037E798));
}

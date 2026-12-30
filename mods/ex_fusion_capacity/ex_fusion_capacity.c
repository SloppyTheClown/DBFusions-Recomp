/* Mod: room for more EX fusions of one character. The game collects them in arrays of fixed size and checks none of them:
 * 344 for the created hero, 10 for everyone else, and the hero's "done" marks end after 352. Every character a mod adds can fuse
 * with the hero, so a bigger roster needs more (README.md).
 *
 * What only looks something up goes through the game's table here and needs no array. The fusion screen gets the hero's whole
 * list in memory that was the game's cache for one of those searches. The arrays that are left get what they have room for.
 * Nothing here calls the game's code, so nothing can be interrupted halfway. Addresses are v2.2.0's.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum {
    CHARACTERS_POINTER = 0x6FC1D0, /* what 0x422EF0 returns. In one piece: older versions have it 4 lower from 0x6FC1B4 on */
    CHARACTERS_TABLE = 0x78,        /* 0x58FE18: records by index, from 2 to the limit */
    CHARACTERS_HERO = 0x350,        /* the records of the indices 0 and 1 */
    CHARACTERS_SECOND = 0x3A4,
    CHARACTERS_FUSIONS = 0x2FC,     /* the object of the EX fusions, "table" below */
    CHARACTERS_CREATED = 0xC2C,     /* 0x592590: the created characters */
    CHARACTERS_OWNED = 0xC30,       /* 0x58F3B8: its first word points to an entry for each index */
    RECORD_SIZE = 0x54,

    TABLE_ROWS = 0x4,               /* rows of ex_fusion_chara_no_param, their count in the next word */
    TABLE_CHARACTERS = 0xC,
    TABLE_CACHE = 0x18,             /* the cache of 0x42FF08 and 0x590824, to the end of the object */
    TABLE_SIZE_WORD = 0x42A448,     /* the size 0x429598 allocates it with; a code.bin of mods/character_limit has more */
    TABLE_SIZE_MOST = 0x10000,
    ROW_SIZE = 0x4C,
    ROW_RESULT = 0x0,
    ROW_FIRST = 0x4,
    ROW_SECOND = 0x8,
    ROWS_MOST = 20000,
    GAME_ROOM = 0x158,              /* entries in the arrays of the hero's fusions */

    ENTRY_SIZE = 0x10,
    ENTRY_FLAGS = 0xC,
    ENTRY_OWNED = 1,
    ENTRY_FUSED = 0x20,             /* 0x591660: a fusion with this result was done */
    ENTRY_HERO_FUSED = 0xD,         /* ours, always 0 in the game: a bit for each saved created character. loader/ex_save.rs keeps it
                                     * out of the game's own files */

    CREATED_CHOSEN = 0xF20,         /* 0x42B060: 0 and 1 are saved, those from 12 on are for a while */
    CREATED_CHANGED = 0xF24,
    CREATED_SAVED = 2,
    CREATED_FIRST_OTHER = 12,
    CREATED_SIZE = 0x228,
    CREATED_PARTNER = 0x8,
    CREATED_FLAGS = 0x20,
    CREATED_IS_FUSED = 2,
    CREATED_DONE = 0x24,            /* a bit for each of the hero's fusions, by position; his own record is at +0x50 */
    CREATED_DONE_ROOM = 352,

    ID_MASK = 0xF0FFFFFF,           /* as 0x58FFF4 does it */
    HERO = 0, HERO_ALONE = 0x30000, HERO_OTHER = 0x40000,

    /* 0x58FE3C: cmp r1, #limit. 0x440, more in a code.bin of mods/character_limit */
    LIMIT_INSTRUCTION = 0x58FE3C,
    LIMIT_INSTRUCTION_CMP_R1 = 0xE3510,
    LIMIT_MOST = 4096,
};
#define NOBODY 0xFFFFFFFFu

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

typedef struct { uint32_t at, count; } Rows;
static Rows rows_of(Context *ctx, uint32_t table) {
    Rows rows = {mem_read32(ctx, table + TABLE_ROWS), mem_read32(ctx, table + TABLE_ROWS + 4)};
    if (!rows.at || rows.count > ROWS_MOST) rows.count = 0;
    return rows;
}

/* the other one of a row somebody takes part in, NOBODY when he doesn't. The first member counts first, as in 0x5929B4 */
static uint32_t partner_in(Context *ctx, uint32_t row, uint32_t id) {
    uint32_t first = mem_read32(ctx, row + ROW_FIRST), second = mem_read32(ctx, row + ROW_SECOND);
    return first == id ? second : second == id ? first : NOBODY;
}

/* ---- the save's entry of a character ---- 0 for those that have none */
static uint32_t entry_of(Context *ctx, uint32_t characters, uint32_t id) {
    uint32_t owned = mem_read32(ctx, characters + CHARACTERS_OWNED), entries = owned ? mem_read32(ctx, owned) : 0;
    uint32_t records = mem_read32(ctx, characters + CHARACTERS_TABLE), limit = character_limit(ctx);
    id &= ID_MASK;
    if (!entries || !records) return 0;
    if (id < 2) return entries + id * ENTRY_SIZE;
    for (uint32_t index = 2; index < limit; index++)
        if (mem_read32(ctx, records + index * RECORD_SIZE) == id) return entries + index * ENTRY_SIZE;
    return 0;
}

/* ---- the hero's "done" marks ---- the first ones where the game has them, by position; the others at the partner */
typedef struct { uint32_t at, chosen; } Created;
static Created created_of(Context *ctx, uint32_t created) {
    Created hero = {0, mem_read32(ctx, created + CREATED_CHOSEN)};
    if (hero.chosen < CREATED_SAVED) hero.at = mem_read32(ctx, created) + hero.chosen * CREATED_SIZE;
    else if (hero.chosen >= CREATED_FIRST_OTHER) hero.at = created + (hero.chosen - CREATED_FIRST_OTHER) * CREATED_SIZE + 4;
    return hero;
}

/* where the mark of his fusion at this position with this partner is; at: a byte, 0 when there is no place */
typedef struct { uint32_t at, bit; } Mark;
static Mark mark_at(Context *ctx, uint32_t characters, Created hero, uint32_t position, uint32_t partner) {
    if (position < CREATED_DONE_ROOM) return (Mark){hero.at + CREATED_DONE + position / 8, 1u << position % 8};
    uint32_t entry = hero.chosen < CREATED_SAVED ? entry_of(ctx, characters, partner) : 0;
    return (Mark){entry ? entry + ENTRY_HERO_FUSED : 0, 1u << hero.chosen % 8};
}

static Mark mark_of(Context *ctx, uint32_t characters, Created hero, uint32_t partner) {
    Rows rows = rows_of(ctx, mem_read32(ctx, characters + CHARACTERS_FUSIONS));
    uint32_t position = 0;
    for (uint32_t i = 0, row = rows.at; i < rows.count; i++, row += ROW_SIZE) {
        if (partner_in(ctx, row, HERO) == NOBODY) continue;
        if (mem_read32(ctx, row + ROW_SECOND) == partner) return mark_at(ctx, characters, hero, position, partner);
        position++;
    }
    return (Mark){0, 0};
}

static int is_set(Context *ctx, Mark mark) { return mark.at && mem_read8(ctx, mark.at) & mark.bit; }

static int hero_has_done(Context *ctx, uint32_t characters, uint32_t created, uint32_t partner) {
    Created hero = created_of(ctx, created);
    return hero.at && is_set(ctx, mark_of(ctx, characters, hero, partner));
}

/* f(created characters, partner): 1 if the chosen one has fused with that partner */
RECOMP_OVERRIDE(0x00590F40) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER);
    if (!enabled() || !characters) TAIL_CALL(RECOMP_ORIGINAL(0x00590F40));
    ctx->r[0] = hero_has_done(ctx, characters, ctx->r[0], ctx->r[1]);
    RETURN_TO(ctx->r[14]);
}

/* f(created characters, partner): the chosen one is fused with that partner now */
RECOMP_OVERRIDE(0x0042B060) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER), created = ctx->r[0], partner = ctx->r[1];
    Created hero = created_of(ctx, created);
    if (!enabled() || !characters || !hero.at) TAIL_CALL(RECOMP_ORIGINAL(0x0042B060));
    mem_write32(ctx, hero.at + CREATED_PARTNER, partner);
    mem_write8(ctx, hero.at + CREATED_FLAGS, mem_read8(ctx, hero.at + CREATED_FLAGS) | CREATED_IS_FUSED);
    Mark mark = mark_of(ctx, characters, hero, partner);
    if (mark.at) mem_write8(ctx, mark.at, mem_read8(ctx, mark.at) | mark.bit);
    mem_write8(ctx, created + CREATED_CHANGED + hero.chosen, 0);
    RETURN_TO(ctx->r[14]);
}

/* f(table, one, the other): 1 if these two have fused */
static int is_hero(uint32_t id) { return id == HERO || id == HERO_ALONE || id == HERO_OTHER; }
static int result_is_done(Context *ctx, uint32_t characters, uint32_t row) {
    uint32_t entry = entry_of(ctx, characters, mem_read32(ctx, row + ROW_RESULT));
    return entry && mem_read8(ctx, entry + ENTRY_FLAGS) & ENTRY_FUSED;
}
RECOMP_OVERRIDE(0x00592590) {
    uint32_t table = ctx->r[0], one = ctx->r[1], other = ctx->r[2], characters = mem_read32(ctx, table + TABLE_CHARACTERS);
    if (!enabled() || !characters) TAIL_CALL(RECOMP_ORIGINAL(0x00592590));
    int done = 0;
    if (is_hero(one) || is_hero(other)) {
        done = hero_has_done(ctx, characters, mem_read32(ctx, characters + CHARACTERS_CREATED), is_hero(one) ? other : one);
    } else {
        Rows rows = rows_of(ctx, table);
        for (uint32_t i = 0, row = rows.at; i < rows.count && !done; i++, row += ROW_SIZE)
            done = one != NOBODY && partner_in(ctx, row, other) == one && result_is_done(ctx, characters, row);
    }
    ctx->r[0] = done;
    RETURN_TO(ctx->r[14]);
}

/* ---- the row of a pair ---- the game keeps the last one's whole list for this, in the cache */
static uint32_t row_of_pair(Context *ctx, uint32_t table, uint32_t one, uint32_t other) {
    Rows rows = rows_of(ctx, table);
    if (one == HERO_ALONE) one = HERO;
    for (uint32_t i = 0, row = rows.at; i < rows.count && other != NOBODY; i++, row += ROW_SIZE)
        if (partner_in(ctx, row, one) == other) return row;
    return 0;
}
RECOMP_OVERRIDE(0x0042FF08) { /* f(table, one, the other) */
    if (!enabled()) TAIL_CALL(RECOMP_ORIGINAL(0x0042FF08));
    ctx->r[0] = row_of_pair(ctx, ctx->r[0], ctx->r[1], ctx->r[2]);
    RETURN_TO(ctx->r[14]);
}
RECOMP_OVERRIDE(0x00590824) { /* f(characters, one, the other) */
    if (!enabled()) TAIL_CALL(RECOMP_ORIGINAL(0x00590824));
    ctx->r[0] = row_of_pair(ctx, mem_read32(ctx, ctx->r[0] + CHARACTERS_FUSIONS), ctx->r[1], ctx->r[2]);
    RETURN_TO(ctx->r[14]);
}

/* ---- somebody's list ---- f(table, id, rows or 0, partners or 0, [sp] room) -> how many. The game writes them all, whatever the
 * room. The callers with an array only ask whether one of them fits, so when there are too many the likely ones go in: done, then with
 * a partner the player has, then the rest */
enum { NOT_IN_IT, DONE, HAS_PARTNER, REST };
static uint8_t kinds[ROWS_MOST];
static void find_kinds(Context *ctx, uint32_t characters, uint32_t id, Rows rows) {
    Created hero = created_of(ctx, mem_read32(ctx, characters + CHARACTERS_CREATED));
    uint32_t position = 0;
    for (uint32_t i = 0, row = rows.at; i < rows.count; i++, row += ROW_SIZE) {
        uint32_t partner = partner_in(ctx, row, id);
        kinds[i] = NOT_IN_IT;
        if (partner == NOBODY) continue;
        int done = id != HERO ? result_is_done(ctx, characters, row) : hero.at && is_set(ctx, mark_at(ctx, characters, hero, position, partner));
        uint32_t entry = done ? 0 : entry_of(ctx, characters, partner);
        kinds[i] = done ? DONE : entry && mem_read8(ctx, entry + ENTRY_FLAGS) & ENTRY_OWNED ? HAS_PARTNER : REST;
        position++;
    }
}
RECOMP_OVERRIDE(0x005929B4) {
    if (!enabled()) TAIL_CALL(RECOMP_ORIGINAL(0x005929B4));
    uint32_t table = ctx->r[0], id = ctx->r[1], to_rows = ctx->r[2], to_partners = ctx->r[3], room = mem_read32(ctx, ctx->r[13]);
    uint32_t characters = mem_read32(ctx, table + TABLE_CHARACTERS), found = 0;
    Rows rows = rows_of(ctx, table);
    if (id == HERO_ALONE) id = HERO;
    for (uint32_t i = 0; i < rows.count; i++) found += partner_in(ctx, rows.at + i * ROW_SIZE, id) != NOBODY;
    if (to_rows || to_partners) {
        int sorted = found > room && characters;
        uint32_t written = 0;
        if (sorted) find_kinds(ctx, characters, id, rows);
        for (int kind = DONE; kind <= (sorted ? REST : DONE); kind++)
            for (uint32_t i = 0, row = rows.at; i < rows.count && written < room; i++, row += ROW_SIZE) {
                if (sorted && kinds[i] != kind) continue;
                uint32_t partner = partner_in(ctx, row, id);
                if (partner == NOBODY) continue;
                if (to_rows) mem_write32(ctx, to_rows + written * 4, row);
                if (to_partners) mem_write32(ctx, to_partners + written * 4, partner);
                written++;
            }
        found = written;
    }
    ctx->r[0] = found;
    RETURN_TO(ctx->r[14]);
}

/* ---- the fusion screen ---- f(screen, .., .., branch, [sp] rows, [sp + 4] how many) hangs the fusions into a tree and calls itself for
 * each with the same list. 0x3D6494 gives it the array; when that was too small the whole list goes in. */
enum { SCREEN_MENU = 0x18, MENU_CHARACTERS = 0x2A14, SCREEN_CHARACTER = 0xD0 };
RECOMP_OVERRIDE(0x003D659C) {
    uint32_t sp = ctx->r[13], menu = mem_read32(ctx, ctx->r[0] + SCREEN_MENU);
    uint32_t characters = menu ? mem_read32(ctx, menu + MENU_CHARACTERS) : 0, table = characters ? mem_read32(ctx, characters + CHARACTERS_FUSIONS) : 0;
    /* a list of this length is the array, full; ours is longer. Only the hero can have so many */
    if (enabled() && table && mem_read32(ctx, sp + 4) == GAME_ROOM && mem_read32(ctx, ctx->r[0] + SCREEN_CHARACTER) == 0) {
        uint32_t size = mem_read32(ctx, TABLE_SIZE_WORD), list = table + TABLE_CACHE, count = 0;
        uint32_t room = size > TABLE_CACHE && size <= TABLE_SIZE_MOST ? (size - TABLE_CACHE) / 4 : 0;
        Rows rows = rows_of(ctx, table);
        for (uint32_t i = 0, row = rows.at; i < rows.count && count < room; i++, row += ROW_SIZE)
            if (partner_in(ctx, row, HERO) != NOBODY) mem_write32(ctx, list + count++ * 4, row);
        if (count > GAME_ROOM) {
            mem_write32(ctx, sp, list);
            mem_write32(ctx, sp + 4, count);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003D659C));
}

/* f(list of indices): whoever has no fusion with the hero is taken out */
RECOMP_OVERRIDE(0x003E7AA0) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER), limit = character_limit(ctx), list = ctx->r[0];
    if (!enabled() || !characters || !limit) TAIL_CALL(RECOMP_ORIGINAL(0x003E7AA0));
    uint32_t table = mem_read32(ctx, characters + CHARACTERS_FUSIONS), records = mem_read32(ctx, characters + CHARACTERS_TABLE);
    for (uint32_t i = 0; i < limit; i++) {
        uint32_t index = mem_read32(ctx, list + i * 4);
        if (index >= limit) continue; /* NOBODY; these lists hold no others */
        uint32_t id = mem_read32(ctx, index == 0 ? characters + CHARACTERS_HERO : index == 1 ? characters + CHARACTERS_SECOND : records + index * RECORD_SIZE);
        if (!id || !row_of_pair(ctx, table, HERO, id)) mem_write32(ctx, list + i * 4, NOBODY);
    }
    RETURN_TO(ctx->r[14]);
}

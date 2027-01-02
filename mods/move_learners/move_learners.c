/* Mod: "Teachable Characters" without the wait. For every special move the cursor stops at, the game asks each of its 1088 characters
 * whether they can learn it, and for everyone who isn't in the team it builds a complete character first (file names, parts, moves), asks,
 * and throws it away. Everything stands still for that long, on the console too.
 *
 * Who can't learn a move is known without that, from the game's own table of learners. Those are answered here at once; whoever may be
 * able to is still asked the game's way, with level and story, so the list is the same.
 *
 * FUSIONS_OVERRIDE=original or FUSIONS_LEARNERS=0 keeps the mod out, FUSIONS_LEARNERS_LOG=1 says what it found. All addresses are v2.2.0's, README.md has more. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum {
    CHARACTERS_POINTER = 0x6FC1D0, /* what 0x422EF0 returns. In one piece: older versions have it 4 lower from 0x6FC1B4 on */
    CHARACTERS_TABLE = 0x78,            /* 0x58FE18: records by index, from 2 to the limit */
    CHARACTERS_FUSIONS = 0xE8,          /* 0x422F0C: rows of ex_fusion_chara_no_param, their count in the next word */
    CHARACTERS_COMBINED = 0x300,        /* object with rows and their count: a move that two moves of the parents make together (0x58AFEC) */
    CHARACTERS_LEARNERS = 0x304,        /* the same for chara_ex_skill_learn_param (0x58A4F0) */
    RECORD_SIZE = 0x54,

    LEARNER_SIZE = 0x88,                /* +0 id, +8 sixteen moves with their levels */
    LEARNER_MOVES = 0x8,
    LEARNER_MOVE_COUNT = 16,
    FUSION_SIZE = 0x4C,                 /* +0 result, +4 and +8 who fuses */
    COMBINED_SIZE = 0xC,                /* +0 result, +4 and +8 of what */
    ROWS_MOST = 20000,

    ID_MASK = 0xFFFFFF,
    /* The hero, the fusions made while playing and other ids with rules of their own (0x422F0C, 0x411220) are 0, 1 and those from
     * here on. They are always asked the game's way */
    ID_FIRST_SPECIAL = 0x30000,

    /* 0x58FE3C: cmp r1, #limit. 0x440, more in a code.bin of mods/character_limit */
    LIMIT_INSTRUCTION = 0x58FE3C,
    LIMIT_INSTRUCTION_CMP_R1 = 0xE3510,

    MOVE_ID = 0x8,                      /* of the move's record */
    PAGE_MOVE = 0xE34,                  /* 0x3CFD94: a page with the list in it */
};
#define NOBODY 0xFFFFFFFFu

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        const char *mine = getenv("FUSIONS_LEARNERS");
        known = !(code && !strcmp(code, "original")) && !(mine && !strcmp(mine, "0"));
    }
    return known;
}

/* a bit for each id below ID_FIRST_SPECIAL */
typedef struct { uint32_t bit[ID_FIRST_SPECIAL / 32]; int found, special; } Ids;  /* special: also one of the ids with rules of their own */
static Ids may;                         /* who may be able to learn the move */
static struct { uint32_t move, characters, rows, count; int asked; } made;
enum { ASKED_MOST = 4096 };             /* made again after so many questions: a loaded state can have other tables at the same place */

static int special(uint32_t id) { return id < 2 || id >= ID_FIRST_SPECIAL; }
static int has(const Ids *ids, uint32_t id) { return special(id) ? ids->special : ids->bit[id / 32] >> id % 32 & 1; }
static void add(Ids *ids, uint32_t id) {
    if (special(id) || has(ids, id)) return;
    ids->bit[id / 32] |= 1u << id % 32;
    ids->found++;
}

typedef struct { uint32_t at, count; } Rows;
static Rows rows_of(Context *ctx, uint32_t object) {
    Rows rows = {object ? mem_read32(ctx, object) : 0, 0};
    if (rows.at) rows.count = mem_read32(ctx, object + 4);
    return rows;
}

/* where FUSIONS_LEARNED has a move of a mod that characters are taught (mods/learned_moves): "move,row:character@level,...;..." */
static const char *from_mod(uint32_t move) {
    for (const char *at = getenv("FUSIONS_LEARNED"); at && *at;) {
        if (strtoul(at, NULL, 16) == move) return at;
        at = strchr(at, ';');
        if (at) at++;
    }
    return NULL;
}

/* those a mod names for its move */
static void add_named(Ids *ids, const char *text) {
    for (const char *at = strchr(text, ':'); at && (*at == ':' || *at == ',');) {
        char *end;
        uint32_t id = strtoul(at + 1, &end, 16) & ID_MASK;
        if (*end != '@') break;
        ids->special |= special(id);
        add(ids, id);
        at = end + strcspn(end, ",;");
    }
}

/* those with the move in their own row, and those a mod names */
static void add_learners(Context *ctx, Ids *ids, Rows learners, uint32_t move) {
    const char *named = from_mod(move);
    if (named) add_named(ids, named);
    for (uint32_t i = 0, row = learners.at; i < learners.count; i++, row += LEARNER_SIZE)
        for (int k = 0; k < LEARNER_MOVE_COUNT; k++)
            if (mem_read32(ctx, row + LEARNER_MOVES + k * 8) == move) {
                uint32_t id = mem_read32(ctx, row) & ID_MASK;
                ids->special |= special(id);
                add(ids, id);
                break;
            }
}

/* and the fusions of those, and the fusions of these fusions: again until nothing is added */
static void add_fusions(Context *ctx, Ids *ids, Rows fusions) {
    for (int before = -1; before != ids->found;) {
        before = ids->found;
        for (uint32_t i = 0, at = fusions.at; i < fusions.count; i++, at += FUSION_SIZE)
            if (has(ids, mem_read32(ctx, at + 4) & ID_MASK) || has(ids, mem_read32(ctx, at + 8) & ID_MASK))
                add(ids, mem_read32(ctx, at) & ID_MASK);
    }
}

/* 0 when the tables are not as expected or say nothing about the move; then the game does it all */
static int find_learners(Context *ctx, uint32_t characters, uint32_t move) {
    /* then mods/learned_moves knows, and is asked for everybody */
    if (from_mod(move)) return 0;
    Rows learners = rows_of(ctx, mem_read32(ctx, characters + CHARACTERS_LEARNERS));
    if (!learners.at || learners.count > ROWS_MOST) return 0;
    if (made.move == move && made.characters == characters && made.rows == learners.at && made.count == learners.count && made.asked++ < ASKED_MOST)
        return 1;
    Rows combined = rows_of(ctx, mem_read32(ctx, characters + CHARACTERS_COMBINED)), fusions = rows_of(ctx, characters + CHARACTERS_FUSIONS);
    if (combined.count > ROWS_MOST || fusions.count > ROWS_MOST) return 0;
    memset(&may, 0, sizeof may);
    made.move = 0, made.characters = characters, made.rows = learners.at, made.count = learners.count, made.asked = 0;
    add_learners(ctx, &may, learners, move);
    /* two moves of a fusion's parents can make this one together. 0x410DB4 takes those two from the same rows, so only fusions that have
     * both among themselves and their parents come into question. If one of the two is such a move itself, every fusion is asked */
    for (uint32_t i = 0; i < combined.count; i++) {
        uint32_t pair = combined.at + i * COMBINED_SIZE;
        if (mem_read32(ctx, pair) != move) continue;
        static Ids half[2];
        int every = 0;
        memset(half, 0, sizeof half);
        for (int k = 0; k < 2; k++) {
            uint32_t part = mem_read32(ctx, pair + 4 + k * 4);
            for (uint32_t j = 0; j < combined.count; j++) every |= mem_read32(ctx, combined.at + j * COMBINED_SIZE) == part;
            add_learners(ctx, &half[k], learners, part);
            add_fusions(ctx, &half[k], fusions);
        }
        for (uint32_t j = 0, at = fusions.at; j < fusions.count; j++, at += FUSION_SIZE) {
            uint32_t id = mem_read32(ctx, at) & ID_MASK;
            if (every || (has(&half[0], id) && has(&half[1], id))) add(&may, id);
        }
    }
    add_fusions(ctx, &may, fusions);
    made.move = move;
    static int lines, wanted = -1;
    if (wanted < 0) wanted = getenv("FUSIONS_LEARNERS_LOG") != 0;
    if (wanted && lines++ < 200)
        fprintf(stderr, "learners: move %X, %u rows, %u fusions, %u combined: %d ids to ask\n", move, learners.count, fusions.count, combined.count, may.found);
    return 1;
}

static uint32_t character_limit(Context *ctx) {
    uint32_t instruction = mem_read32(ctx, LIMIT_INSTRUCTION), value = instruction & 0xFF, turn = (instruction >> 8 & 15) * 2;
    if (turn) value = value >> turn | value << (32 - turn);
    return instruction >> 12 == LIMIT_INSTRUCTION_CMP_R1 ? value : 0;
}

/* only when it is certain; find_learners comes first */
static int cannot_learn(Context *ctx, uint32_t characters, uint32_t limit, uint32_t index) {
    if (index < 2 || index >= limit) return 0;
    uint32_t id = mem_read32(ctx, mem_read32(ctx, characters + CHARACTERS_TABLE) + index * RECORD_SIZE) & ID_MASK;
    return !special(id) && !has(&may, id);
}

/* asks one: r0 heap, r1 the move's record, r2 the character's index. Returns 1 or 0 */
RECOMP_OVERRIDE(0x003CFD34) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER), limit = character_limit(ctx);
    if (enabled() && ctx->r[1] && characters && limit && find_learners(ctx, characters, mem_read32(ctx, ctx->r[1] + MOVE_ID))
        && cannot_learn(ctx, characters, limit, ctx->r[2])) {
        ctx->r[0] = 0;
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003CFD34));
}

/* asks a whole list: r0 its indices, r1 the page. Whoever can't is taken out, as it does itself; it passes over those */
RECOMP_OVERRIDE(0x003CFD94) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER), limit = character_limit(ctx);
    uint32_t indices = ctx->r[0], move = mem_read32(ctx, ctx->r[1] + PAGE_MOVE);
    if (enabled() && move && characters && limit && find_learners(ctx, characters, mem_read32(ctx, move + MOVE_ID)))
        for (uint32_t i = 0; i < limit; i++) {
            uint32_t index = mem_read32(ctx, indices + i * 4);
            if (index != NOBODY && cannot_learn(ctx, characters, limit, index)) mem_write32(ctx, indices + i * 4, NOBODY);
        }
    TAIL_CALL(RECOMP_ORIGINAL(0x003CFD94));
}

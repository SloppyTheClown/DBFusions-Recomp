/* Mod: moves of mods that are learned into one of a character's three slots (mod.json item "move" with "learned": "slot",
 * loader/moves.rs). The rows of the move and its versions are in the game's tables; who can be taught it is not, and is said here.
 *
 *   - 0x58A3E8 (can this character learn it?), which the teaching lists ask, and 0x58A424 (the same of a filled learn object and a
 *     level), which StreetPass and Mimicry ask, say yes for a learner of FUSIONS_LEARNED. The first runs on into the second without a
 *     call, so an override of the second alone is never reached from it. As with the game's moves a fusion can learn what one of its two can,
 *     and what two moves make together (mods/move_fusions) when each of the two can learn one of them. The game does that with its own
 *     table of learners only.
 *   - 0x58B510 (was a move of this kind ever owned?) says yes for the rows behind the game's. The bits of those would reach the
 *     Special Move Storage's count behind them (0x41DA94 sets one for each row, there are 512, 495 are the game's).
 *
 * The loader says who learns what in FUSIONS_LEARNED (as move_text in loader/moves.rs). Without it only the second is changed.
 * FUSIONS_OVERRIDE=original keeps the mod out. All addresses are v2.2.0's. Notes: README.md. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

/* same as in loader/moves.rs and loader/battle.rs */
enum { MOST_MOVES = 64, MOST_LEARNERS = 64 };

enum {
    CHARACTERS_POINTER = 0x6FC1D0,  /* what 0x422EF0 returns */
    MOVE_TABLE = 0xB8, MOVE_COUNT = 0xBC, /* 0x58FE6C: the rows of ex_skill_param and how many */
    MOVE_SIZE = 0x158,
    MOVE_KEY = 0xA0,
    GAME_MOVES = 495,               /* rows of the game's table (v2.2.0) */
    /* the learn object, as 0x411220 fills it: whom it is for, then the rows of those whose moves count, each starts with an id */
    LEARNER_ID = 0x30, LEARNER_ROWS = 0x34, LEARNER_ROW = 0x38, MOST_ROWS = 2,
    /* a character: its id (0x588454), who is fused in it (0x58963C) and its record with the level */
    CHARACTER_ID = 0x4, CHARACTER_MEMBERS = 0xC, MEMBER_1 = 0x4, MEMBER_2 = 0x8, CHARACTER_RECORD = 0x18, RECORD_LEVEL = 0x10,
    ID_MASK = 0xFFFFFF,
    HERO = 0,
    LEARNS = 0x304,                 /* the object of the rows of learners, where 0x58A3E8 fills in whom it is about */
    LEARN_PAIRS = 0x8, MOST_PAIRS = 16, /* in a row: a move and its level */
    MIXED = 0x300, MIXED_SIZE = 0xC, /* rows and their count: a move that two others make (0x58AFEC) */
};

/* mods/unlock_needs: has everything been done that the mod asks for? */
int fusions_needs_met(Context *ctx, uint32_t move, uint32_t character, int of_player);
int fusions_has_needs(uint32_t move);

struct learned {
    uint32_t move;
    int learners;
    struct { uint32_t id, level; } who[MOST_LEARNERS];
};
static struct learned moves[MOST_MOVES];
static int move_count;

static int enabled(void) {
    static int on = -1;
    if (on < 0) {
        const char *which = getenv("FUSIONS_OVERRIDE");
        on = !(which && !strcmp(which, "original"));
    }
    return on;
}

/* move,its row:character@level,...;... */
static void read_moves(void) {
    static int read;
    if (read) return;
    read = 1;
    const char *text = getenv("FUSIONS_LEARNED");
    while (text && *text && move_count < MOST_MOVES) {
        struct learned *one = &moves[move_count];
        unsigned move, row;
        int length = 0;
        if (sscanf(text, "%x,%u:%n", &move, &row, &length) == 2 && length) {
            const char *at = text + length;
            one->move = move;
            while (one->learners < MOST_LEARNERS) {
                unsigned id, level;
                if (sscanf(at, "%x@%u%n", &id, &level, &length) != 2) break;
                one->who[one->learners].id = id;
                one->who[one->learners++].level = level;
                at += length;
                if (*at != ',') break;
                at++;
            }
            move_count++;
        }
        text = strchr(text, ';');
        if (text) text++;
    }
}

/* the hero goes by these ids too: alone (0x30000, 0x40000) and fused with others (0x411220, 0x58ECB8) */
static uint32_t known_as(uint32_t id) {
    id &= ID_MASK;
    return id == 0x30000 || id == 0x40000 || id == 0x80000 || id == 0x200000 || id == 0x300000 ? HERO : id;
}

static int can_learn(uint32_t id, uint32_t level, uint32_t move) {
    read_moves();
    id = known_as(id);
    for (int i = 0; i < move_count; i++)
        if (moves[i].move == move)
            for (int k = 0; k < moves[i].learners; k++)
                if (moves[i].who[k].id == id && level >= moves[i].who[k].level) return 1;
    return 0;
}

/* where ex_skill_param has the move; 0xFFFF when it doesn't, as 0x58FE6C */
static uint32_t row_of(Context *ctx, uint32_t move) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER);
    if (!characters) return 0;
    uint32_t rows = mem_read32(ctx, characters + MOVE_TABLE), count = mem_read32(ctx, characters + MOVE_COUNT);
    for (uint32_t i = 0; rows && i < count; i++)
        if (mem_read32(ctx, rows + i * MOVE_SIZE + MOVE_KEY) == move) return i;
    return 0xFFFF;
}

static int character_can_learn(Context *ctx, uint32_t character, uint32_t move) {
    uint32_t record = mem_read32(ctx, character + CHARACTER_RECORD), members = mem_read32(ctx, character + CHARACTER_MEMBERS);
    uint32_t level = record ? mem_read32(ctx, record + RECORD_LEVEL) : 0;
    int can = can_learn(mem_read32(ctx, character + CHARACTER_ID), level, move)
        || (members && (can_learn(mem_read32(ctx, members + MEMBER_1), level, move) || can_learn(mem_read32(ctx, members + MEMBER_2), level, move)));
    return can && fusions_needs_met(ctx, move, character, 1);
}

static int object_can_learn(Context *ctx, uint32_t object, uint32_t level, uint32_t move) {
    /* there is no character to ask about here, and nobody gets by chance what has to be earned */
    if (fusions_has_needs(move)) return 0;
    if (can_learn(mem_read32(ctx, object + LEARNER_ID), level, move)) return 1;
    uint32_t rows = mem_read32(ctx, object + LEARNER_ROWS);
    for (uint32_t i = 0; i < rows && i < MOST_ROWS; i++) {
        uint32_t row = mem_read32(ctx, object + LEARNER_ROW + i * 4);
        if (row && can_learn(mem_read32(ctx, row), level, move)) return 1;
    }
    return 0;
}

/* can the one of this row learn it, at any level? The game doesn't ask for one here either */
static int row_has(Context *ctx, uint32_t row, uint32_t move) {
    for (int i = 0; i < MOST_PAIRS; i++)
        if (mem_read32(ctx, row + LEARN_PAIRS + i * 8) == move) return 1;
    return can_learn(mem_read32(ctx, row), 0xFFFFFFFFu, move);
}

/* do two moves make it that the two in the learn object can learn? object 0: does any pair make it at all? */
static int is_mixed(Context *ctx, uint32_t object, uint32_t move) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER), mixed = characters ? mem_read32(ctx, characters + MIXED) : 0;
    uint32_t at = mixed ? mem_read32(ctx, mixed) : 0, count = at ? mem_read32(ctx, mixed + 4) : 0;
    if (!move || (object && mem_read32(ctx, object + LEARNER_ROWS) != 2)) return 0;
    for (uint32_t i = 0; i < count; i++, at += MIXED_SIZE) {
        if (mem_read32(ctx, at) != move) continue;
        if (!object) return 1;
        uint32_t one = mem_read32(ctx, object + LEARNER_ROW), other = mem_read32(ctx, object + LEARNER_ROW + 4);
        uint32_t first = mem_read32(ctx, at + 4), second = mem_read32(ctx, at + 8);
        if (one && other && ((row_has(ctx, one, first) && row_has(ctx, other, second)) || (row_has(ctx, one, second) && row_has(ctx, other, first))))
            return 1;
    }
    return 0;
}

/* r0 character, r1 move */
RECOMP_OVERRIDE(0x0058A3E8) {
    uint32_t character = ctx->r[0], move = ctx->r[1], back = ctx->r[14];
    if (enabled() && character && character_can_learn(ctx, character, move)) {
        ctx->r[0] = 1;
        RETURN_TO(back);
    }
    if (!enabled() || !character || !is_mixed(ctx, 0, move)) TAIL_CALL(RECOMP_ORIGINAL(0x0058A3E8));
    uint32_t went_to = RECOMP_ORIGINAL(0x0058A3E8)(ctx);
    if (went_to != back) return went_to; /* stopped, or the rest ran already */
    if (!ctx->r[0]) {
        uint32_t object = mem_read32(ctx, mem_read32(ctx, CHARACTERS_POINTER) + LEARNS);
        ctx->r[0] = object && is_mixed(ctx, object, move);
    }
    if (ctx->r[0]) ctx->r[0] = fusions_needs_met(ctx, move, character, 1) != 0;
    RETURN_TO(back);
}

/* r0 learn object, r1 level, r2 move */
RECOMP_OVERRIDE(0x0058A424) {
    if (enabled() && ctx->r[0] && object_can_learn(ctx, ctx->r[0], ctx->r[1], ctx->r[2])) {
        ctx->r[0] = 1;
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0058A424));
}

/* r0 the storage's bits, r1 move */
RECOMP_OVERRIDE(0x0058B510) {
    if (enabled() && row_of(ctx, ctx->r[1]) >= GAME_MOVES) {
        ctx->r[0] = 1;
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0058B510));
}

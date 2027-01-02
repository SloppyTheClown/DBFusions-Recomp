/* Mod: what has to be done before somebody has a transformation or move of a mod ("needs" in mod.json, loader/unlocks.rs).
 *
 * The game asks only for a level. The loader says what else a mod wants in FUSIONS_NEEDS, one entry for each form or move:
 *     <general move id>:<letter><value>,<letter><value>;...        3C3B6FF1:MCD2B854,K358B3033,P50
 * All have to be met. Two kinds:
 *   - asked when a battle starts or a move is taught (fusions_needs_met, by mods/battle_forms and mods/learned_moves):
 *       M mission done   O character recruited   D defeated   F its EX fusion made   A so many allies   T line of the Training List done
 *       C<counter>-<at least> what the game counts   R rank of the character   K it has this move
 *   - asked each time it could be used (0x484C34, the game's "can this be chosen now?"): I the form the fighter is in   P health below percent
 * Everything is read from what the game keeps anyway, nothing is written and nothing of the game is called.
 * The player's save says nothing about an enemy, and in a multiplayer battle each game knows only its own player's save: there the needs of
 * the first line and C count as met for all, as the game does with its own moves that wait for the story (0x58A424).
 *
 * FUSIONS_OVERRIDE=original keeps the mod out, FUSIONS_FORMS_LOG=1 writes up to 100 lines to stderr.
 * All addresses are v2.2.0's. Notes: README.md. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 100 };
/* MOST_NEEDS in loader/unlocks.rs; the forms and both kinds of moves (MOST_GIVEN in loader/moves.rs) */
enum { MOST_NEEDS = 6, MOST_THINGS = 4 + 64 + 64 };

enum {
    /* the saved events: *(*GAME_POINTER + EVENTS_OF_GAME) */
    GAME_POINTER = 0x6FCDF4, EVENTS_OF_GAME = 0x4988,
    MISSION_FLAGS = 0x10, MISSION_ID = 0x18, MISSION_SIZE = 0xC, MISSION_COUNT = 0x100, MISSION_DONE = 2, /* 0x17FE00 */
    TRAININGS_DONE = 0x3254,        /* a bit for each line (0x4F3EBC) */
    COUNTERS = 0x327C,              /* a word for each (0x4F33FC) */
    /* the characters' manager (0x422EF0) */
    CHARACTERS_POINTER = 0x6FC1D0,
    CHARACTERS_TABLE = 0x78,        /* their rows by index, and how many (0x58FFF4) */
    CHARACTERS_COUNT = 0x7C,
    CHARACTERS_MOVES = 0xC0,        /* ex_skill_equip_param (0x59175C) */
    CHARACTERS_OWNED = 0xC30,       /* the saved ones: 0x10 bytes each, flags at +0xC (0x5914A8, 0x591378, 0x591660) */
    RECORD_SIZE = 0x54, OWNED_SIZE = 0x10, OWNED_FLAGS = 0xC,
    MET = 1, DEFEATED = 4, FUSED = 0x20,
    /* a character: its row of base_param with the rank, and its moves (0x588004) */
    CHARACTER_BASE = 0x8, BASE_RANK = 5, CHARACTER_MOVES = 0xC2, CHARACTER_MOVE_COUNT = 0xD7, MOST_CHARACTER_MOVES = 7,
    EQUIP_SIZE = 0x3C, EQUIP_MOVE = 8,
    /* a fighter: its form as in mods/battle_forms, its health now and at most (0x479208) */
    ACTOR_LEVEL = 0x180, ACTOR_HEALTH = 0x256C, ACTOR_FULL_HEALTH = 0x2570,
    MOVE_KEY = 0xA0                 /* the general id in a row of ex_skill_param */
};
#define NETWORK 0x006FE838u         /* as in mods/shared_content: a multiplayer game is on when the bytes +0 and +3 are both set */

struct need { char letter; uint32_t value, least; };
struct thing { uint32_t move; int count, broken; struct need need[MOST_NEEDS]; };
static struct thing things[MOST_THINGS];
static int thing_count;
static char known_text[32767];      /* LONGEST_VALUE in loader/features.rs and the end */

static unsigned log_lines;
#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_FORMS_LOG") != NULL; \
    if (wanted && log_lines < LOG_LIMIT) { log_lines++; fprintf(stderr, "needs: " __VA_ARGS__); fflush(stderr); } \
} while (0)

static int enabled(void) {
    static int on = -1;
    if (on < 0) {
        const char *which = getenv("FUSIONS_OVERRIDE");
        on = !(which && !strcmp(which, "original"));
    }
    return on;
}

/* one need, and where it ends; an unknown letter or no value: NULL */
static const char *read_need(const char *text, struct need *need) {
    char *end;
    need->letter = *text;
    if (!*text || !strchr("MODFKATCRIP", *text)) return NULL;
    need->value = strtoul(text + 1, &end, strchr("MODFK", *text) ? 16 : 10);
    if (end == text + 1) return NULL;
    need->least = 0;
    if (need->letter == 'C') {
        if (*end != '-') return NULL;
        const char *least = end + 1;
        need->least = strtoul(least, &end, 10);
        if (end == least) return NULL;
    }
    return *end == ',' || *end == ';' || !*end ? end : NULL;
}
/* the player can start another game with other mods in the same program, so the text is looked at again */
static void read_needs(void) {
    const char *text = getenv("FUSIONS_NEEDS");
    if (!text || !enabled()) text = "";
    if (!strncmp(text, known_text, sizeof known_text - 1)) return;
    strncpy(known_text, text, sizeof known_text - 1);
    thing_count = 0;
    for (const char *at = known_text; at && *at && thing_count < MOST_THINGS;) {
        struct thing *thing = &things[thing_count++];
        char *end;
        memset(thing, 0, sizeof *thing);
        thing->move = strtoul(at, &end, 16);
        const char *next = end;
        /* what can't be read is never met: better no form than one for nothing */
        if (*next != ':') thing->broken = 1;
        while (!thing->broken && (*next == ':' || *next == ',')) {
            if (thing->count >= MOST_NEEDS || !(next = read_need(next + 1, &thing->need[thing->count++]))) thing->broken = 1;
        }
        if (thing->broken) LOG("can't read %.60s\n", at);
        at = strchr(at, ';');
        if (at) at++;
    }
    LOG("%d things with needs\n", thing_count);
}
static const struct thing *thing_of(uint32_t move) {
    for (int i = 0; i < thing_count; i++) if (things[i].move == move) return &things[i];
    return NULL;
}

/* ---- what the save says ---- */
static uint32_t events(Context *ctx) {
    uint32_t game = mem_read32(ctx, GAME_POINTER);
    return game ? mem_read32(ctx, game + EVENTS_OF_GAME) : 0;
}
static int mission_done(Context *ctx, uint32_t id) {
    uint32_t at = events(ctx);
    for (int i = 0; at && i < MISSION_COUNT; i++, at += MISSION_SIZE)
        if (mem_read32(ctx, at + MISSION_ID) == id) return (mem_read8(ctx, at + MISSION_FLAGS) & MISSION_DONE) != 0;
    return 0;
}
static uint32_t owned(Context *ctx) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER), field = characters ? mem_read32(ctx, characters + CHARACTERS_OWNED) : 0;
    return field ? mem_read32(ctx, field) : 0;
}
static uint32_t character_count(Context *ctx) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER);
    return characters ? mem_read32(ctx, characters + CHARACTERS_COUNT) : 0;
}
static int has_flag(Context *ctx, uint32_t id, int flag) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER), saved = owned(ctx), count = character_count(ctx);
    uint32_t rows = characters ? mem_read32(ctx, characters + CHARACTERS_TABLE) : 0;
    for (uint32_t i = 0; rows && saved && i < count; i++)
        if (mem_read32(ctx, rows + i * RECORD_SIZE) == id) return (mem_read8(ctx, saved + i * OWNED_SIZE + OWNED_FLAGS) & flag) != 0;
    return 0;
}
static int has_allies(Context *ctx, uint32_t wanted) {
    uint32_t saved = owned(ctx), count = character_count(ctx), found = 0;
    for (uint32_t i = 0; saved && i < count; i++) found += mem_read8(ctx, saved + i * OWNED_SIZE + OWNED_FLAGS) & MET;
    return found >= wanted;
}

/* ---- for the other mods ---- */
/* does the character have the move (general id) among those it can use? */
int fusions_knows(Context *ctx, uint32_t character, uint32_t move) {
    uint32_t characters = mem_read32(ctx, CHARACTERS_POINTER), rows = characters ? mem_read32(ctx, characters + CHARACTERS_MOVES) : 0;
    if (!rows || !character) return 0;
    uint32_t count = mem_read8(ctx, character + CHARACTER_MOVE_COUNT);
    for (uint32_t i = 0; i < count && i < MOST_CHARACTER_MOVES; i++)
        if (mem_read32(ctx, rows + mem_read16(ctx, character + CHARACTER_MOVES + i * 2) * EQUIP_SIZE + EQUIP_MOVE) == move) return 1;
    return 0;
}

/* does a mod want something before this move? */
int fusions_has_needs(uint32_t move) {
    read_needs();
    return thing_of(move) != NULL;
}

/* may the character have the move (or form) now? of_player: 0 for somebody the player's save says nothing about */
int fusions_needs_met(Context *ctx, uint32_t move, uint32_t character, int of_player) {
    read_needs();
    const struct thing *thing = thing_of(move);
    if (!thing) return 1;
    if (thing->broken) return 0;
    int ask_save = of_player && !(mem_read8(ctx, NETWORK) && mem_read8(ctx, NETWORK + 3));
    for (int i = 0; i < thing->count; i++) {
        const struct need *need = &thing->need[i];
        uint32_t base, saved;
        int met = 1;
        switch (need->letter) {
        case 'M': met = !ask_save || mission_done(ctx, need->value); break;
        case 'O': met = !ask_save || has_flag(ctx, need->value, MET); break;
        case 'D': met = !ask_save || has_flag(ctx, need->value, DEFEATED); break;
        case 'F': met = !ask_save || has_flag(ctx, need->value, FUSED); break;
        case 'A': met = !ask_save || has_allies(ctx, need->value); break;
        case 'T':
            if (!ask_save) break;
            saved = events(ctx);
            met = saved && mem_read32(ctx, saved + TRAININGS_DONE + (need->value >> 5) * 4) >> (need->value & 31) & 1;
            break;
        case 'C':
            if (!ask_save) break;
            saved = events(ctx);
            met = saved && mem_read32(ctx, saved + COUNTERS + need->value * 4) >= need->least;
            break;
        case 'R':
            base = character ? mem_read32(ctx, character + CHARACTER_BASE) : 0;
            met = base && mem_read8(ctx, base + BASE_RANK) >= need->value;
            break;
        case 'K': met = fusions_knows(ctx, character, need->value); break;
        }
        if (!met) {
            LOG("move %08X: %c%X is not met\n", move, need->letter, need->value);
            return 0;
        }
    }
    LOG("move %08X: its needs are met\n", move);
    return 1;
}

/* 0x484C34(battle, row of the move, who uses it, on whom, ask about them too) -> 1 when it can be used now. The menu shows one that can't
 * greyed out (0x3CF874), and the computer's choice asks the same (0x47B880, 0x47C898) */
RECOMP_OVERRIDE(0x00484C34) {
    uint32_t row = ctx->r[1], actor = ctx->r[2];
    const struct thing *thing = thing_count && row && actor ? thing_of(mem_read32(ctx, row + MOVE_KEY)) : NULL;
    for (int i = 0; thing && i < thing->count; i++) {
        const struct need *need = &thing->need[i];
        int met = 1;
        if (need->letter == 'I') met = (int8_t)mem_read8(ctx, actor + ACTOR_LEVEL) == (int)need->value;
        if (need->letter == 'P')
            met = (int64_t)(int32_t)mem_read32(ctx, actor + ACTOR_HEALTH) * 100 < (int64_t)(int32_t)mem_read32(ctx, actor + ACTOR_FULL_HEALTH) * need->value;
        if (!met) {
            ctx->r[0] = 0;
            RETURN_TO(ctx->r[14]);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00484C34));
}

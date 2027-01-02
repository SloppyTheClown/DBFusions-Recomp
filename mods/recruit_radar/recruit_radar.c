/* Mod: the Ziku-kan Radar with more characters than the game has.
 * Each time the radar starts, 0x46E944 makes seven lists of who can turn up: one for each of the five races, one of EX fusions, one of everybody.
 * 0x46DB1C fills one. It shuffles the numbers of all characters in an array on the stack with room for 1124, and notes who can be recruited
 * in an array of 0x465 bytes. With the raised character limit (mods/character_limit) there are 2496, so it wrote over its own stack and the
 * lists stayed empty. This does the same work with room for all, in place of both functions.
 *
 * FUSIONS_OVERRIDE=original keeps the mod out. All addresses are v2.2.0's. Notes: README.md. */
/* The other versions keep the game's limit, and the two without the update have another radar. */
/* retarget: only v2.2.0 (USA) */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

#define CHARACTERS_POINTER 0x006FC1D0u /* what 0x422EF0 returns */
#define RECRUITS_POINTER 0x006FCEB0u   /* whose rows of scout_param.bin 0x44595C looks through */
#define GAME_POINTER 0x006FCDF4u       /* where 0x17FE00 finds the missions that are done */
#define RANDOM 0x00771588u             /* the state of the game's random numbers, 0x56B2C0 */

enum {
    /* the object in r0: seven lists of up to 80 characters (id, rank), how many are in each */
    LISTS = 0xD3A0, LIST_SIZE = 0x280, LIST_ROOM = 80, COUNTS = 0xE7A0, LIST_COUNT = 7,
    FUSIONS = 5, EVERYBODY = 6,     /* the lists behind those of the five races */
    WANTED = 5,                     /* a shorter list gets others too: that many fight at once */
    HIGHEST_RANK = 4,
    /* characters */
    ROWS = 0x78, ROW_COUNT = 0x7C, ROW_SIZE = 0x54, FIRST_ROW = 2, /* the first two are the created hero */
    ROW_KIND = 4, ROW_RANK = 5, ROW_RACE = 6, KIND_NONE = 0, KIND_FUSION = 1,
    FUSION_TABLE = 0x2FC, FUSION_ROWS = 4, FUSION_COUNT = 8, FUSION_SIZE = 0x4C, /* 0x591C14: a row starts with what the fusion gives */
    OWNED = 0xC30, OWNED_SIZE = 0x10, OWNED_FLAGS = 0xC, /* 0x5914A8: bit 0 */
    /* scout_param.bin */
    SCOUT_COUNT = 0x40, SCOUT_ROWS = 0x208, SCOUT_SIZE = 0x48, SCOUT_WHO = 4, SCOUT_FIRST = 0xC, SCOUT_LATER = 0x18, SCOUT_CONDITION = 0xC,
    NEVER = 0x1A, STORY_EVENT = 0x18, SUB_EVENT = 0x19,
    /* missions */
    EVENTS = 0x4988, EVENT_COUNT = 0x100, EVENT_SIZE = 12, EVENT_ID = 0x18, EVENT_FLAGS = 0x10, EVENT_DONE = 2,
    MOST = 4096,                    /* more than any character limit */
};

struct who {
    uint32_t id;
    uint8_t kind, rank, race, owned;
    uint8_t recruitable, fused;     /* can be recruited now; comes from an EX fusion */
};
static struct who all[MOST];

static int enabled(void) {
    static int on = -1;
    if (on < 0) {
        const char *which = getenv("FUSIONS_OVERRIDE");
        on = !(which && !strcmp(which, "original"));
    }
    return on;
}

/* as 0x17FE00 */
static int is_done(Context *ctx, uint32_t mission) {
    uint32_t game = mem_read32(ctx, GAME_POINTER), events = game ? mem_read32(ctx, game + EVENTS) : 0;
    for (uint32_t i = 0; events && i < EVENT_COUNT; i++)
        if (mem_read32(ctx, events + EVENT_ID + i * EVENT_SIZE) == mission && (mem_read8(ctx, events + EVENT_FLAGS + i * EVENT_SIZE) & EVENT_DONE)) return 1;
    return 0;
}

/* as 0x44595C, of the character's row. Both missions have to be done, as in a battle (0x47B4EC); when the second is a side mission
 * 0x44595C doesn't mind about the first, which would show three characters of the game on the radar that can't be recruited yet */
static int can_be_recruited(Context *ctx, uint32_t row) {
    uint32_t first = mem_read32(ctx, row + SCOUT_FIRST);
    if (!first || first == NEVER) return 0;
    for (int i = 0; i < 2; i++) {
        uint32_t at = row + SCOUT_LATER + i * SCOUT_CONDITION, what = mem_read32(ctx, at);
        if ((what == STORY_EVENT || what == SUB_EVENT) && !is_done(ctx, mem_read32(ctx, at + 4))) return 0;
    }
    return 1;
}

static uint32_t read_all(Context *ctx, uint32_t characters) {
    uint32_t rows = mem_read32(ctx, characters + ROWS), count = mem_read32(ctx, characters + ROW_COUNT), found = 0;
    uint32_t owned = mem_read32(ctx, characters + OWNED);
    if (owned) owned = mem_read32(ctx, owned);
    for (uint32_t i = FIRST_ROW; rows && owned && i < count && found < MOST; i++) {
        uint32_t row = rows + i * ROW_SIZE;
        struct who one = { mem_read32(ctx, row), mem_read8(ctx, row + ROW_KIND), mem_read8(ctx, row + ROW_RANK), mem_read8(ctx, row + ROW_RACE),
                           mem_read8(ctx, owned + i * OWNED_SIZE + OWNED_FLAGS) & 1, 0, 0 };
        if (one.id && one.kind != KIND_NONE) all[found++] = one;
    }
    uint32_t recruits = mem_read32(ctx, RECRUITS_POINTER);
    uint32_t scouts = recruits ? mem_read32(ctx, recruits + SCOUT_ROWS) : 0, scout_count = scouts ? mem_read32(ctx, recruits + SCOUT_COUNT) : 0;
    uint32_t table = mem_read32(ctx, characters + FUSION_TABLE);
    uint32_t fusions = table ? mem_read32(ctx, table + FUSION_ROWS) : 0, fusion_count = fusions ? mem_read32(ctx, table + FUSION_COUNT) : 0;
    for (uint32_t i = 0; i < found; i++) {
        if (all[i].owned) continue; /* nobody asks about them */
        for (uint32_t k = 0; k < scout_count; k++)
            if (mem_read32(ctx, scouts + k * SCOUT_SIZE + SCOUT_WHO) == all[i].id) {
                all[i].recruitable = can_be_recruited(ctx, scouts + k * SCOUT_SIZE);
                break; /* the first row counts */
            }
        for (uint32_t k = 0; !all[i].recruitable && !all[i].fused && k < fusion_count; k++)
            all[i].fused = mem_read32(ctx, fusions + k * FUSION_SIZE) == all[i].id;
    }
    return found;
}

static void shuffle(Context *ctx, uint32_t count) {
    static uint32_t state;
    state = (state ^ mem_read32(ctx, RANDOM) ^ mem_read32(ctx, RANDOM + 4)) | 1;
    for (uint32_t i = count; i > 1; i--) {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        uint32_t other = state % i;
        struct who one = all[i - 1];
        all[i - 1] = all[other];
        all[other] = one;
    }
}

/* as 0x46DB1C: up to `most` more for the list, of this race or kind. Others: no longer those who can be recruited, but the rest that can fight */
static void fill(Context *ctx, uint32_t object, uint32_t count, uint32_t list, uint32_t kind, int others, uint32_t most) {
    uint32_t start = object + LISTS + list * LIST_SIZE, length = mem_read32(ctx, object + COUNTS + list * 4);
    shuffle(ctx, count);
    for (uint32_t i = 0; i < count && length < LIST_ROOM && most; i++) {
        const struct who *one = &all[i];
        int is_fusion = one->kind == KIND_FUSION;
        if (kind != EVERYBODY && (kind == FUSIONS ? !is_fusion : is_fusion || one->race != kind)) continue;
        /* everybody can be met again, or is a fusion nobody can recruit */
        if (others && kind != EVERYBODY ? !one->owned && !one->fused : one->owned || !one->recruitable) continue;
        int is_there = 0;
        for (uint32_t k = 0; k < length && !is_there; k++) is_there = mem_read32(ctx, start + k * 8) == one->id;
        if (is_there) continue;
        mem_write32(ctx, start + length * 8, one->id);
        mem_write32(ctx, start + length * 8 + 4, one->rank < HIGHEST_RANK ? one->rank : HIGHEST_RANK);
        length++;
        most--;
    }
    mem_write32(ctx, object + COUNTS + list * 4, length);
}

/* r0 the object of the field's fights: makes the lists of the radar */
RECOMP_OVERRIDE(0x0046E944) {
    uint32_t object = ctx->r[0], characters = mem_read32(ctx, CHARACTERS_POINTER);
    if (!enabled() || !characters) TAIL_CALL(RECOMP_ORIGINAL(0x0046E944));
    uint32_t count = read_all(ctx, characters);
    for (uint32_t i = 0; i < LIST_COUNT * LIST_SIZE; i += 4) mem_write32(ctx, object + LISTS + i, 0);
    for (uint32_t list = 0; list < LIST_COUNT; list++) {
        uint32_t counter = object + COUNTS + list * 4;
        mem_write32(ctx, counter, 0);
        fill(ctx, object, count, list, list, 0, LIST_ROOM);
        /* the list of everybody is filled up with fusions */
        uint32_t kind = list == EVERYBODY ? FUSIONS : list;
        if (list == EVERYBODY && mem_read32(ctx, counter) < WANTED) fill(ctx, object, count, list, kind, 0, WANTED - mem_read32(ctx, counter));
        uint32_t length = mem_read32(ctx, counter);
        if (length < WANTED) fill(ctx, object, count, list, kind, 1, length ? WANTED - length : LIST_ROOM);
    }
    RETURN_TO(ctx->r[14]);
}

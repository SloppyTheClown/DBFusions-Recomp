/* Mod: what a cheat unlocked is there while you play, but isn't saved. README.md has more. All addresses are v2.2.0's.
 *
 * cheats/lua/library.lua marks what a cheat of the menu unlocks, in bytes of the save's memory that the game never uses. Saving (0x5019F0)
 * copies each save file's fields into a buffer, then asks for its checksum. That is where this takes the marked things out of the buffer;
 * the game's own memory stays as it is. When the game itself gives the same thing, its mark goes and it is saved from then on.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum {
    /* the save's fields as 0x12ABF0 finds them */
    SAVE_MANAGER = 0x6FD854,
    CHARACTER_TABLE = 0x594, TABLE_COUNT = 0x0, TABLE_ENTRIES = 0x8,
    FIELD_SIZE = 0x10, FIELD_DATA = 0x8, FIELDS_MOST = 0x400,
    /* a save file, also in the buffer: how many rows, then the rows, then the data */
    FILE_ROWS = 0xA, FILE_HEADER = 0xC, ROW_SIZE = 0x10, ROW_LENGTH = 0x6, ROW_OFFSET = 0x8,

    SAVE_COPIED = 0x501AC4,         /* where 0x156D18 returns to in 0x5019F0, once for each of the four files */
    FUSED = 0x424A3C,               /* where 0x42D678 returns to in 0x4249B4, which makes an EX fusion */

    /* an owned character, 16 bytes */
    OWNED_SIZE = 0x10, OWNED_ORDER = 0xA, OWNED_FLAGS = 0xC,
    OWNED_MARK = 0xE,               /* ours: MARKED, HAD_ORDER and the flags from before the cheat */
    FLAG_OWNED = 0x01, FLAG_AVAILABLE = 0x08, FLAG_IN_FUSION = 0x10, FLAGS_CHEATED = 0x0B /* what recruiting sets */,
    MARKED = 0x80, HAD_ORDER = 0x40, FLAGS_KEPT = 0x3F,
    NO_ORDER = 0xFFFF,

    /* what else is marked, in the unused field, as library.lua writes it */
    MARKS_ANY = 0x0, MARKS_CLOTHES = 0x4, CLOTHES_WORDS = 5, MARKS_TRAININGS = 0x18, TRAINING_WORDS = 4, MARKS_BALLS = 0x28, MARKS_SIZE = 0x2C,

    CLOTHES_OWNED = 0x14,           /* the second of the four sets of the field, 0x42ABA8 with bit 1 of r2 */
    CLOTHES_OWNED_BIT = 2,
    TRAININGS = 0x3254, DRAGON_BALLS = 0x14D8, BALLS = 7,

    TEAMS = 8, TEAM_COUNTS = 0xA4, TEAM_MEMBERS = 0xAC, TEAM_SIZE = 5,
    HERO = 0,                       /* as a team member */

    HEROES = 3, HERO_SIZE = 0x228, HERO_PARENTS = 0x4 /* two */, HERO_FLAGS = 0x20, HERO_IS_FUSED = 0x02 | 0x10,

    CHARACTERS_POINTER = 0x6FC1D0, CHARACTERS_TABLE = 0x78, CHARACTERS_COUNT = 0x7C, CHARACTERS_FUSIONS = 0x2FC,
    RECORD_SIZE = 0x54,             /* starts with the id */
    ID_MASK = 0xFFFFFF, NOBODY = 0xFFFFFFFF,
    EX_ROWS = 0x4, EX_COUNT = 0x8, EX_SIZE = 0x4C, EX_RESULT = 0x0, EX_FIRST = 0x4, EX_SECOND = 0x8, EX_MOST = 20000,

    CHARACTERS_MOST = 4096,
};
#define FIELD_HEROES 0x04B8EA06u
#define FIELD_OWNED 0x622B6251u
#define FIELD_TEAMS 0xAA0BF71Bu
#define FIELD_CLOTHES 0x5A8012E7u
#define FIELD_UNUSED 0x9730FEADu    /* 0x9F0 bytes in character.jprm, 0 in every save */
#define FIELD_EVENTS 0x768A76B7u    /* in game.jprm */

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known;
}

/* the marks in the running game's memory, 0 for none */
static uint32_t marks(Context *ctx) {
    uint32_t manager = mem_read32(ctx, SAVE_MANAGER);
    if (!manager) return 0;
    uint32_t count = mem_read32(ctx, manager + CHARACTER_TABLE + TABLE_COUNT), fields = mem_read32(ctx, manager + CHARACTER_TABLE + TABLE_ENTRIES);
    for (uint32_t i = 0; i < count && i < FIELDS_MOST; i++)
        if (mem_read32(ctx, fields + i * FIELD_SIZE) == FIELD_UNUSED) return mem_read32(ctx, fields + i * FIELD_SIZE + FIELD_DATA);
    return 0;
}

/* a field's data in a copied file, 0 when it isn't there in full */
static uint32_t in_file(Context *ctx, uint32_t file, uint32_t size, uint32_t name, uint32_t *length) {
    uint32_t count = mem_read16(ctx, file + FILE_ROWS), data = FILE_HEADER + count * ROW_SIZE;
    if (data > size) return 0;
    for (uint32_t i = 0; i < count; i++) {
        uint32_t row = file + FILE_HEADER + i * ROW_SIZE;
        if (mem_read32(ctx, row) != name) continue;
        uint32_t at = data + mem_read32(ctx, row + ROW_OFFSET);
        *length = mem_read16(ctx, row + ROW_LENGTH);
        return at < size && *length <= size - at ? file + at : 0;
    }
    return 0;
}

/* the place of a character in the table, the hero and the free fusion have the first two; NOBODY for none */
static uint32_t index_of(Context *ctx, uint32_t characters, uint32_t id) {
    uint32_t table = mem_read32(ctx, characters + CHARACTERS_TABLE), count = mem_read32(ctx, characters + CHARACTERS_COUNT);
    for (uint32_t i = 2; i < count && i < CHARACTERS_MOST; i++)
        if (((mem_read32(ctx, table + i * RECORD_SIZE) ^ id) & ID_MASK) == 0) return i;
    return NOBODY;
}

/* ---- the copy of character.jprm ---- */
static uint8_t taken[CHARACTERS_MOST / 8];

/* someone a created character is fused with stays: the record of that one names him */
static int is_in_hero(Context *ctx, uint32_t heroes, uint32_t length, uint32_t id) {
    for (uint32_t i = 0; heroes && i < HEROES && (i + 1) * HERO_SIZE <= length; i++) {
        uint32_t hero = heroes + i * HERO_SIZE;
        if (!(mem_read8(ctx, hero + HERO_FLAGS) & HERO_IS_FUSED)) continue;
        for (uint32_t parent = 0; parent < 2; parent++) {
            uint32_t who = mem_read32(ctx, hero + HERO_PARENTS + parent * 4);
            if (who != NOBODY && ((who ^ id) & ID_MASK) == 0) return 1;
        }
    }
    return 0;
}

/* the order numbers count on without the ones that were taken out, the next character gets how many there are */
static void close_order(Context *ctx, uint32_t owned, uint32_t count) {
    static uint32_t used[CHARACTERS_MOST / 32];     /* small, the console has little memory: a bit for each number */
    static uint16_t before[CHARACTERS_MOST / 32];   /* how many are used in the words in front of this one */
    memset(used, 0, sizeof used);
    for (uint32_t i = 0; i < count; i++) {
        uint32_t order = mem_read16(ctx, owned + i * OWNED_SIZE + OWNED_ORDER);
        if (order < CHARACTERS_MOST) used[order / 32] |= 1u << order % 32;
    }
    uint32_t all = 0;
    for (int word = 0; word < CHARACTERS_MOST / 32; word++) {
        before[word] = (uint16_t)all;
        for (uint32_t bits = used[word]; bits; bits &= bits - 1) all++;
    }
    for (uint32_t i = 0; i < count; i++) {
        uint32_t at = owned + i * OWNED_SIZE + OWNED_ORDER, order = mem_read16(ctx, at), place;
        if (order >= CHARACTERS_MOST) continue;
        place = before[order / 32];
        for (uint32_t bits = used[order / 32] & ((1u << order % 32) - 1); bits; bits &= bits - 1) place++;
        mem_write16(ctx, at, (uint16_t)place);
    }
}

/* as 0x42D3D4 takes somebody out of the teams. A team always has somebody, else the hero */
static void clean_teams(Context *ctx, uint32_t teams, uint32_t characters) {
    for (uint32_t team = 0; team < TEAMS; team++) {
        uint32_t members = teams + TEAM_MEMBERS + team * TEAM_SIZE * 4, count = mem_read8(ctx, teams + TEAM_COUNTS + team), left = 0;
        if (count > TEAM_SIZE) continue;
        for (uint32_t i = 0; i < count; i++) {
            uint32_t id = mem_read32(ctx, members + i * 4), index = id == NOBODY ? NOBODY : index_of(ctx, characters, id);
            if (index != NOBODY && taken[index / 8] >> index % 8 & 1) continue;
            mem_write32(ctx, members + left++ * 4, id);
        }
        if (left == count) continue;
        if (!left) mem_write32(ctx, members + left++ * 4, HERO);
        mem_write8(ctx, teams + TEAM_COUNTS + team, (uint8_t)left);
        while (left < TEAM_SIZE) mem_write32(ctx, members + left++ * 4, NOBODY);
    }
}

static void clean_characters(Context *ctx, uint32_t file, uint32_t size) {
    uint32_t owned_length, heroes_length = 0, length, characters = mem_read32(ctx, CHARACTERS_POINTER);
    uint32_t owned = in_file(ctx, file, size, FIELD_OWNED, &owned_length), heroes = in_file(ctx, file, size, FIELD_HEROES, &heroes_length);
    if (!owned || !characters) return;
    uint32_t count = owned_length / OWNED_SIZE, table = mem_read32(ctx, characters + CHARACTERS_TABLE), any = 0;
    if (count > CHARACTERS_MOST) count = CHARACTERS_MOST;
    memset(taken, 0, sizeof taken);
    for (uint32_t i = 0; i < count; i++) {
        uint32_t entry = owned + i * OWNED_SIZE, mark = mem_read8(ctx, entry + OWNED_MARK);
        if (!mark) continue;
        mem_write8(ctx, entry + OWNED_MARK, 0);
        if (!(mark & MARKED) || i < 2) continue;
        if (!(mark & FLAG_OWNED) && is_in_hero(ctx, heroes, heroes_length, mem_read32(ctx, table + i * RECORD_SIZE))) continue;
        /* only what the cheat added goes: the player may have fused or undone something since */
        uint32_t flags = mem_read8(ctx, entry + OWNED_FLAGS), added = FLAGS_CHEATED & ~mark;
        if (mark & FLAG_IN_FUSION && !(flags & FLAG_IN_FUSION)) added &= ~FLAG_AVAILABLE;   /* the game made him free */
        if (!(flags & added & FLAG_OWNED)) {    /* had been met before, or is gone already */
            mem_write8(ctx, entry + OWNED_FLAGS, (uint8_t)(flags & ~added));
            continue;
        }
        mem_write8(ctx, entry + OWNED_FLAGS, (uint8_t)(mark & FLAGS_KEPT));     /* in no fusion either */
        /* experience and moves stay: the game sets both when the character really joins (0x423DC8) */
        if (!(mark & HAD_ORDER)) mem_write16(ctx, entry + OWNED_ORDER, NO_ORDER);
        taken[i / 8] |= (uint8_t)(1 << i % 8);
        any = 1;
    }
    if (!any) return;
    close_order(ctx, owned, count);
    uint32_t teams = in_file(ctx, file, size, FIELD_TEAMS, &length);
    if (teams && length >= TEAM_MEMBERS + TEAMS * TEAM_SIZE * 4) clean_teams(ctx, teams, characters);
}

/* takes the bits that are marked out of the copy */
static void clean_bits(Context *ctx, uint32_t bits, uint32_t marked, int words) {
    for (int i = 0; i < words; i++) mem_write32(ctx, bits + i * 4, mem_read32(ctx, bits + i * 4) & ~mem_read32(ctx, marked + i * 4));
}

static void clean_copy(Context *ctx, uint32_t file, uint32_t size) {
    uint32_t marked = marks(ctx), length;
    if (!marked || !mem_read32(ctx, marked + MARKS_ANY)) return;
    uint32_t unused = in_file(ctx, file, size, FIELD_UNUSED, &length);
    if (unused && length >= MARKS_SIZE) {           /* character.jprm */
        for (int i = 0; i < MARKS_SIZE; i += 4) mem_write32(ctx, unused + i, 0);
        clean_characters(ctx, file, size);
        uint32_t clothes = in_file(ctx, file, size, FIELD_CLOTHES, &length);
        if (clothes && length >= CLOTHES_OWNED + CLOTHES_WORDS * 4) clean_bits(ctx, clothes + CLOTHES_OWNED, marked + MARKS_CLOTHES, CLOTHES_WORDS);
    }
    uint32_t events = in_file(ctx, file, size, FIELD_EVENTS, &length);
    if (events && length >= TRAININGS + TRAINING_WORDS * 4) {   /* game.jprm */
        clean_bits(ctx, events + TRAININGS, marked + MARKS_TRAININGS, TRAINING_WORDS);
        uint32_t balls = mem_read32(ctx, marked + MARKS_BALLS);
        for (int i = 0; i < BALLS; i++)
            if (balls >> i & 1) mem_write32(ctx, events + DRAGON_BALLS + i * 4, 0);
    }
}

/* f(data, size): its checksum */
RECOMP_OVERRIDE(0x00156D18) {
    if (ctx->r[14] == SAVE_COPIED && enabled()) clean_copy(ctx, ctx->r[0], ctx->r[1]);
    TAIL_CALL(RECOMP_ORIGINAL(0x00156D18));
}

/* ---- the game gives something itself ---- */

/* is somebody in the EX fusion with this result only there by a cheat? Then the fusion is too */
static int made_of_marked(Context *ctx, uint32_t characters, uint32_t owned, uint32_t result) {
    uint32_t helper = mem_read32(ctx, characters + CHARACTERS_FUSIONS);
    uint32_t row = helper ? mem_read32(ctx, helper + EX_ROWS) : 0, count = row ? mem_read32(ctx, helper + EX_COUNT) : 0;
    for (uint32_t i = 0; i < count && i < EX_MOST; i++, row += EX_SIZE) {
        if ((mem_read32(ctx, row + EX_RESULT) ^ result) & ID_MASK) continue;
        for (int member = 0; member < 2; member++) {
            uint32_t index = index_of(ctx, characters, mem_read32(ctx, row + (member ? EX_SECOND : EX_FIRST)));
            if (index != NOBODY && mem_read8(ctx, owned + index * OWNED_SIZE + OWNED_MARK)) return 1;
        }
    }
    return 0;
}

/* f(pointer to the owned characters, id): owns one. The cheats call it too, library.lua marks them afterwards */
RECOMP_OVERRIDE(0x0042D678) {
    uint32_t marked = enabled() ? marks(ctx) : 0, characters = mem_read32(ctx, CHARACTERS_POINTER);
    if (marked && mem_read32(ctx, marked + MARKS_ANY) && characters) {
        uint32_t owned = mem_read32(ctx, ctx->r[0]), index = index_of(ctx, characters, ctx->r[1]);
        if (index != NOBODY) {
            uint32_t entry = owned + index * OWNED_SIZE;
            if (ctx->r[14] != FUSED || !made_of_marked(ctx, characters, owned, ctx->r[1])) mem_write8(ctx, entry + OWNED_MARK, 0);
            else if (!mem_read8(ctx, entry + OWNED_MARK)) mem_write8(ctx, entry + OWNED_MARK, (uint8_t)(MARKED | (mem_read8(ctx, entry + OWNED_FLAGS) & FLAGS_KEPT) |
                    (mem_read16(ctx, entry + OWNED_ORDER) != NO_ORDER ? HAD_ORDER : 0)));
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0042D678));
}

/* f(clothes, number, which of the four sets): puts a piece in them */
RECOMP_OVERRIDE(0x0042ABA8) {
    uint32_t marked = enabled() && ctx->r[2] & CLOTHES_OWNED_BIT && ctx->r[1] < CLOTHES_WORDS * 32 ? marks(ctx) : 0;
    if (marked) {
        uint32_t word = marked + MARKS_CLOTHES + ctx->r[1] / 32 * 4;
        mem_write32(ctx, word, mem_read32(ctx, word) & ~(1u << ctx->r[1] % 32));
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0042ABA8));
}

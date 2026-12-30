/* Mod: characters a mod package adds can be looked at in the Character List from the start, without having them.
 *
 * The game leaves a character from index 0x3FC on out of the list, and darkens every other card, until the player has the
 * character or has done the EX fusion that makes it. Added characters are all behind that index, so they were nowhere.
 * 0x591654 answers "has that fusion been done" and only the lists and cards call it (README.md); the rules for fusions call
 * 0x591660 behind it. So this says yes for added characters there: they are shown, and nobody has them because of it.
 * What a fusion makes, an EX fusion or one in battle, is in the list as well, as a dark card until it was done, like the game's own
 * (user 2026-12-29: "all characters including fusions should show up in the character list"). From 2026-12-24 to then those were left out.
 * A fusion in battle can have several results with the same name, one for each version of the two: only the first is listed (user
 * 2026-12-24, Kallohan was there more than once).
 * Nothing is written, not in memory and not in the save. Addresses are v2.2.0's.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way */
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum {
    CHARACTERS_TABLE = 0x78,    /* 0x5904F0: the records, rows of base_param.bin */
    RECORD_SIZE = 0x54,
    RECORD_ID = 0x00,
    RECORD_NAME_KEY = 0x18,     /* CRC-32 of the name's key, mods/character_search */
    RECORD_NUMBER = 0x4C,       /* halfword, "No.%03u" on the card */
    NO_NUMBER = 0xFFFF,         /* the game's fillers have this; the list leaves those out itself (0x381398) */
    ID_MASK = 0xFFFFFF,         /* as 0x591654 does it */

    CHARACTERS_BATTLE_FUSIONS = 0x2F0,     /* 0x429598: the fusions in battle, fusion_chara_no_param; their count is in the next word */
    FUSION_SIZE = 0x8C,
    FUSION_RESULTS = 0x08,      /* two */
    FUSIONS_MOST = 20000,

    CHARACTERS_FUSIONS = 0x2FC,         /* the object of the EX fusions: its rows, their count in the next word (mods/ex_fusion_capacity) */
    EX_ROWS = 0x4,
    EX_ROW_SIZE = 0x4C,         /* starts with the result */

    /* The list and its two ways of sorting ask whether to leave somebody out. By the whole function: in a code.bin of mods/character_limit
     * the call in the list's is 0x24 further up than in the game's own (seen 2026-12-29) */
    LIST_BUILD = 0x381398, LIST_BUILD_SIZE = 0x268,
    LIST_SORT = 0x381FF8, LIST_SORT_SIZE = 0x10C,
    LIST_OTHER_SORT = 0x382954, LIST_OTHER_SORT_SIZE = 0x194,

    /* loader/characters.rs puts new characters in the places of the fillers: index 1034 on, with ids in this range, in
     * which the game has no character of its own (loader/ex_save.rs, MOD_IDS) */
    FIRST_FILLER = 1034,
    FIRST_ADDED_ID = 0x4580,
    LAST_ADDED_ID = 0x8FFF,

    /* 0x58FE3C: cmp r1, #limit. 0x440, more in a code.bin of mods/character_limit, which moves it in all functions */
    LIMIT_INSTRUCTION = 0x58FE3C,
    LIMIT_INSTRUCTION_CMP_R1 = 0xE3510,
    LIMIT_MOST = 4096,
};

int fusions_feature_off(const char *name); /* mods/features */
static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known && !fusions_feature_off("added_characters");
}

static uint32_t character_limit(Context *ctx) {
    uint32_t instruction = mem_read32(ctx, LIMIT_INSTRUCTION), value = instruction & 0xFF, turn = (instruction >> 8 & 15) * 2;
    if (turn) value = value >> turn | value << (32 - turn);
    return instruction >> 12 == LIMIT_INSTRUCTION_CMP_R1 && value <= LIMIT_MOST ? value : 0;
}

static int is_added(Context *ctx, uint32_t characters, uint32_t id) {
    if (id < FIRST_ADDED_ID || id > LAST_ADDED_ID) return 0;
    uint32_t table = mem_read32(ctx, characters + CHARACTERS_TABLE), limit = character_limit(ctx);
    for (uint32_t index = FIRST_FILLER; table && index < limit; index++) {
        uint32_t record = table + index * RECORD_SIZE;
        if (mem_read32(ctx, record + RECORD_ID) == id) return mem_read16(ctx, record + RECORD_NUMBER) != NO_NUMBER;
    }
    return 0;
}

static int is_made_in_battle(Context *ctx, uint32_t characters, uint32_t id);
/* has a character before this one, made in battle as well, the same name? */
static int is_another_version(Context *ctx, uint32_t characters, uint32_t id) {
    uint32_t table = mem_read32(ctx, characters + CHARACTERS_TABLE), limit = character_limit(ctx), key = 0;
    for (uint32_t index = FIRST_FILLER; table && index < limit; index++)
        if (mem_read32(ctx, table + index * RECORD_SIZE + RECORD_ID) == id) key = mem_read32(ctx, table + index * RECORD_SIZE + RECORD_NAME_KEY);
    for (uint32_t index = FIRST_FILLER; table && index < limit; index++) {
        uint32_t record = table + index * RECORD_SIZE, other = mem_read32(ctx, record + RECORD_ID);
        if (other == id) return 0;
        if (other >= FIRST_ADDED_ID && other <= LAST_ADDED_ID && mem_read32(ctx, record + RECORD_NAME_KEY) == key
            && mem_read16(ctx, record + RECORD_NUMBER) != NO_NUMBER && is_made_in_battle(ctx, characters, other)) return 1;
    }
    return 0;
}

static int is_made_in_battle(Context *ctx, uint32_t characters, uint32_t id) {
    uint32_t fusion = mem_read32(ctx, characters + CHARACTERS_BATTLE_FUSIONS), count = fusion ? mem_read32(ctx, characters + CHARACTERS_BATTLE_FUSIONS + 4) : 0;
    for (uint32_t i = 0; i < count && i < FUSIONS_MOST; i++, fusion += FUSION_SIZE)
        for (int result = 0; result < 2; result++)
            if ((mem_read32(ctx, fusion + FUSION_RESULTS + result * 4) & ID_MASK) == id) return 1;
    return 0;
}

static int is_made_by_ex_fusion(Context *ctx, uint32_t characters, uint32_t id) {
    uint32_t fusions = mem_read32(ctx, characters + CHARACTERS_FUSIONS), row = fusions ? mem_read32(ctx, fusions + EX_ROWS) : 0;
    uint32_t count = row ? mem_read32(ctx, fusions + EX_ROWS + 4) : 0;
    for (uint32_t i = 0; i < count && i < FUSIONS_MOST; i++, row += EX_ROW_SIZE)
        if (mem_read32(ctx, row) == id) return 1;
    return 0;
}

static int is_list_asking(uint32_t from) {
    return from - LIST_BUILD < LIST_BUILD_SIZE || from - LIST_SORT < LIST_SORT_SIZE || from - LIST_OTHER_SORT < LIST_OTHER_SORT_SIZE;
}

/* f(character manager, id): 1 if the EX fusion with this result has been done; the save says that of a fusion in battle too once it was done.
 * One that the player has never gets this far (0x58F3B8 is asked first) */
RECOMP_OVERRIDE(0x00591654) {
    uint32_t id = ctx->r[1] & ID_MASK;
    if (enabled() && is_added(ctx, ctx->r[0], id)) {
        int in_battle = is_made_in_battle(ctx, ctx->r[0], id);
        if (in_battle || is_made_by_ex_fusion(ctx, ctx->r[0], id)) {
            /* the list has it, its card (and those on the fusion screen and in conditions) is dark until it was done, as the game's are */
            if (!is_list_asking(ctx->r[14])) TAIL_CALL(RECOMP_ORIGINAL(0x00591654));
            ctx->r[0] = !(in_battle && is_another_version(ctx, ctx->r[0], id));
            RETURN_TO(ctx->r[14]);
        }
        ctx->r[0] = 1;
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00591654));
}

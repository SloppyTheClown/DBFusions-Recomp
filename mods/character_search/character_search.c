/* Mod: a search box for the game's character lists. The box itself is in the port's window
 * (runtime/zakuro_patches/0007-Search-box.patch, joined to this by recompiler/src/main.rs); this says when a list is open and
 * leaves only the characters in it that fit what was typed. Addresses and field offsets are v2.2.0's: README.md says where
 * each was found.
 *
 * The game builds a list in 0x381398: all characters, then its own filters, then the list's filter callback, then it closes
 * the gaps. The callback is where this one filters. Typing makes the game build the open list again the way it does after its
 * Sort window: by the step its update function (0x3802E8 and 0x3A72D8) goes through.
 *
 * Every word typed has to fit the character, or one of the two characters it is a fusion of: as a part of the name, or as the
 * number on the card.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way
 *   FUSIONS_SEARCH=<a;b;c>      searches for these one after the other while a list is open, for tests without a window. "moves:a" is
 *                               for the list of moves
 *   FUSIONS_SEARCH_LOG=1        what it did, on stderr, LOG_LIMIT lines at most */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 300 };
/* shown frames a list counts as open after its last update; the game updates at 30 a second and drops some */
enum { OPEN_FRAMES = 8 };
/* the same while the game builds the list again: it doesn't update meanwhile, and a box gone in between loses the keyboard
 * (user 2026-12-22). Only a limit, the list's next update ends it */
enum { BUILDING_FRAMES = 300 };
/* The box comes when the rest of a page is there, and goes before the rest does (user 2026-12-28). A page's state is "shown" from
 * its first update, but its parts fade in one after the other for about 50 frames; and it changes with the press that leaves the
 * page, about 20 frames before anything fades (measured 2026-12-28 on both pages of the EX fusion). In updates, 30 a second: */
enum { SETTLES_NEW = 24, SETTLES_AGAIN = 6 };   /* after the page came, and after something above it went away */
enum { TEST_UPDATES_EACH = 60 };    /* FUSIONS_SEARCH: updates of the open list from one search to the next */

/* ---- the list, made by 0x382CC4 and built by 0x381398 ---- */
enum {
    LIST_BUILD = 0x381398,
    CHARACTER_LIST = 0x6FE16C,      /* pointer to the list made last, 0x382CC4 sets it */
    LIST_CHARACTERS = 0x14,         /* the character manager */
    LIST_SHOWN = 0x6E8,             /* pointer to the indices shown, -1 for none */
    LIST_COUNT = 0x6F0,
    LIST_CALLBACK = 0x70C,          /* f(indices, argument), called before the gaps are closed */
    LIST_ARGUMENT = 0x710,
    NO_CHARACTER = 0xFFFFFFFF,
};

/* ---- the two kinds of owner, by update function ---- */
enum {
    PAGE_LIST = 0x6D4,              /* 0x3802E8: a page with the list in it */
    PAGE_STATE = 0x2C,
    PAGE_STATE_SHOWN = 2,          /* 0 and 1 before that, 3 to 6 while the page ends */
    PAGE_STATE_COVERED = 7,         /* from this on: something above it comes, is there, goes */
    PAGE_LAYOUTS = 0x3C,
    LAYOUT_COUNT = 12,
    LAYOUT_FLAGS = 0x118,
    LAYOUT_FLAGS_OFF = 0xD7,        /* what 0x3F49F0(page, 0) leaves of them: no touch until the list is there */
    PAGE_REBUILD = 0xE14,           /* word: 0 nothing, 1 build it again, 2 cards coming in; 0x3F49F0(page, 1) after that */

    PANEL_LIST = 0xC,               /* 0x3A72D8: the list as a part of another page */
    PANEL_REBUILD = 0x740,          /* byte, the same steps */
    PANEL_LAYOUT = 0x744,

    REBUILD_NONE = 0,
    REBUILD_BUILD = 1,
};

/* ---- characters ---- */
enum {
    CHARACTERS_TABLE = 0x78,        /* 0x5904F0 */
    CHARACTERS_SYSTEM_TABLE = 0x80, /* index CHARACTER_LIMIT on */
    CHARACTERS_NORMAL_FUSIONS = 0x2F0, /* 0x429598: fusion_chara_no_param, and its count in the next word */
    CHARACTERS_EX_FUSIONS = 0x2FC,  /* object with the table of ex_fusion_chara_no_param at +4 and its count at +8 */
    CHARACTERS_CREATED = 0xC2C,     /* the player's own; first word points to them */
    CREATED_NAME = 0xC,             /* 0x42B1E4 */
    CREATED_NAME_LENGTH = 10,

    RECORD_SIZE = 0x54,
    RECORD_ID = 0x00,
    RECORD_NAME_KEY = 0x18,         /* 0x588C34: CRC-32 of the name's key without its ending, see name_message */
    RECORD_NUMBER = 0x4C,           /* halfword, "No.%03u" on the card */

    ID_MASK = 0xFFFFFF,
    ID_HERO = 0x30000,              /* also 0 */
    HERO_SYSTEM_INDEX = 0xC,        /* 0x381428: the list has index LIMIT + 0xC in the place of 0 */

    /* 0x58FE3C: cmp r1, #limit. 0x440, more in a code.bin of mods/character_limit, which moves it in all functions */
    LIMIT_INSTRUCTION = 0x58FE3C,
    LIMIT_INSTRUCTION_CMP_R1 = 0xE3510, /* its upper 20 bits, the rest is the immediate */
#ifdef FUSIONS_CONSOLE
    LIMIT_MOST = 1152,              /* there the limit is always 1088, and memory is short */
#else
    LIMIT_MOST = 4096,
#endif

    EX_FUSION_SIZE = 0x4C,
    EX_FUSION_RESULT = 0x00,
    EX_FUSION_FIRST = 0x04,
    EX_FUSION_SECOND = 0x08,
    NORMAL_FUSION_SIZE = 0x8C,
    NORMAL_FUSION_FIRST = 0x00,
    NORMAL_FUSION_SECOND = 0x04,
    NORMAL_FUSION_RESULTS = 0x08,   /* two */
    FUSIONS_MOST = 20000,
};

/* ---- texts, 0x170598 finds one in the message file of the game ---- */
enum {
    MESSAGES_POINTER = 0x6FE9B8,
    MESSAGES_FILE = 0x4,
    MESSAGES_LANGUAGE = 0x8,
    FILE_ENTRIES = 0x8,             /* of each language */
    FILE_LANGUAGES = 0xC,           /* a bit for each one in the file */
    FILE_FLAGS = 0x11,
    FILE_FLAG_SORTED = 2,
    FILE_TABLE = 0x18,              /* id and offset from here */
};

enum { NAME_LENGTH = 64, QUERY_LENGTH = 64, WORDS_MOST = 8 };
typedef struct { uint16_t text[QUERY_LENGTH + 1]; int length; int number; } Word;   /* number: -1 for a word that isn't one */

static struct {
    Word words[WORDS_MOST];
    int count;
    unsigned version;       /* one more with every change; 0 until the first */
    unsigned session;       /* one more with every list made, the box starts empty in each */
    int open;               /* frames left in which a list counts as open */
    int waited;             /* frames since the open list's last update */
    int shown, total;       /* of the open list, total before searching */
    unsigned lines;
} search;

/* "Special Move Storage" (mods/move_storage) has a list of moves and one of characters, each with a box of its own */
static struct {
    Word words[WORDS_MOST];
    int count;
    unsigned version;
    int updating, here;     /* that page's update has begun; the open list is on that page */
    int shown, total;
} moves;

/* the callback of the list the game is building, put back as soon as it calls the one put in */
static struct { uint32_t list, callback, argument; } building;

/* which version of the search the lists were built for */
enum { LISTS_KNOWN = 4 };
static struct { uint32_t list; unsigned version; int total; } lists[LISTS_KNOWN];
static unsigned next_list;

int fusions_feature_off(const char *name); /* mods/features */
static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known && !fusions_feature_off("character_search");
}

#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_SEARCH_LOG") != 0; \
    if (wanted && search.lines < LOG_LIMIT) { search.lines++; fprintf(stderr, "search: " __VA_ARGS__); fflush(stderr); } \
} while (0)

/* ---- what was typed ---- */

/* lower case and without accents, for comparing */
static uint16_t folded(uint32_t letter) {
    static const char latin[] = "aaaaaaaceeeeiiiidnooooo*ouuuuypsaaaaaaaceeeeiiiidnooooo/ouuuuypy";    /* U+00C0 to U+00FF */
    if (letter >= 'A' && letter <= 'Z') return (uint16_t)(letter + 32);
    if (letter >= 0xC0 && letter <= 0xFF) return (uint16_t)latin[letter - 0xC0];
    if (letter == 0x2019) return '\'';
    if (letter == 0x2010 || letter == 0x2011) return '-';
    return letter < 0x10000 ? (uint16_t)letter : '?';
}

static uint32_t next_letter(const unsigned char **text) {
    uint32_t first = *(*text)++;
    int more = first >= 0xF0 ? 3 : first >= 0xE0 ? 2 : first >= 0xC0 ? 1 : 0;
    uint32_t letter = more ? first & (0x3F >> more) : first;
    while (more-- && (**text & 0xC0) == 0x80) letter = letter << 6 | (*(*text)++ & 0x3F);
    return letter;
}

/* "12", "#12", "no.12" */
static int number_in(const Word *word) {
    int at = 0, number = 0;
    if (word->length && word->text[0] == '#') at = 1;
    else if (word->length > 2 && word->text[0] == 'n' && word->text[1] == 'o') at = word->text[2] == '.' ? 3 : 2;
    if (at == word->length || word->length - at > 5) return -1;
    for (; at < word->length; at++) {
        if (word->text[at] < '0' || word->text[at] > '9') return -1;
        number = number * 10 + word->text[at] - '0';
    }
    return number;
}

/* how many words */
static int split(const char *typed, Word words[WORDS_MOST]) {
    const unsigned char *text = (const unsigned char *)typed;
    int count = 0;
    memset(words, 0, WORDS_MOST * sizeof *words);
    Word *word = 0;
    while (*text) {
        uint16_t letter = folded(next_letter(&text));
        if (letter <= ' ' || letter == '+' || letter == 0x3000) word = 0;
        else {
            if (!word && count == WORDS_MOST) break;
            if (!word) word = &words[count++];
            if (word->length < QUERY_LENGTH) word->text[word->length++] = letter;
        }
    }
    for (int i = 0; i < count; i++) words[i].number = number_in(&words[i]);
    return count;
}

static void clear_characters(void) {
    search.count = 0;
    search.version++;
}
static void clear_moves(void) {
    if (moves.count) moves.version++;
    moves.count = 0;
}

/* for src/main.rs, when the text in a box changed (UTF-8): the one for characters, or the one for moves */
void fusions_search_set(int of_moves, const char *typed) {
    if (of_moves) {
        moves.count = split(typed, moves.words);
        moves.version++;
    } else {
        search.count = split(typed, search.words);
        search.version++;
    }
}

/* for src/main.rs, once a shown frame: 0 without a list on the screen, else the number of the list, and how much is in it */
unsigned fusions_search_frame(int *shown, int *total) {
    if (search.open <= 0) return 0;
    search.open--;
    search.waited++;
    *shown = search.shown;
    *total = search.total;
    return search.session;
}

/* for src/main.rs, after that one: does the page have a list of moves too, and how much is in that */
int fusions_search_moves(int *shown, int *total) {
    *shown = moves.shown;
    *total = moves.total;
    return moves.here;
}

/* ---- the game's characters ---- */

/* Message id of a name: the CRC-32 (0x56AF38) of its key, which the record has up to the ending. With this ending it is the
 * name in full, "Super Saiyan 4 Goku"; without any it would be "Goku" */
static uint32_t name_message(uint32_t key) {
    uint32_t crc = ~key;
    for (const char *letter = "_forEX"; *letter; letter++) {
        crc ^= (uint8_t)*letter;
        for (int bit = 0; bit < 8; bit++) crc = crc >> 1 ^ (crc & 1 ? 0xEDB88320 : 0);
    }
    return ~crc;
}

/* address of a text as 0x170598 finds it, 0 for none */
static uint32_t message(Context *ctx, uint32_t id) {
    uint32_t messages = mem_read32(ctx, MESSAGES_POINTER), file = messages ? mem_read32(ctx, messages + MESSAGES_FILE) : 0;
    if (!file) return 0;
    uint32_t language = mem_read8(ctx, messages + MESSAGES_LANGUAGE), languages = mem_read32(ctx, file + FILE_LANGUAGES);
    if (language > 31 || !(languages >> language & 1)) return 0;
    uint32_t entries = mem_read32(ctx, file + FILE_ENTRIES), table = file + FILE_TABLE, column = 0;
    for (uint32_t i = 0; i < language; i++) column += languages >> i & 1;
    table += entries * column * 8;
    if (mem_read8(ctx, file + FILE_FLAGS) & FILE_FLAG_SORTED) {
        uint32_t low = 0, high = entries;
        while (low < high) {
            uint32_t middle = (low + high) / 2, found = mem_read32(ctx, table + middle * 8);
            if (found == id) return file + FILE_TABLE + mem_read32(ctx, table + middle * 8 + 4);
            if (found < id) low = middle + 1;
            else high = middle;
        }
        return 0;
    }
    for (uint32_t i = 0; i < entries; i++)
        if (mem_read32(ctx, table + i * 8) == id) return file + FILE_TABLE + mem_read32(ctx, table + i * 8 + 4);
    return 0;
}

/* for mods/character_numbers: where a character's whole name is, in wide letters, by the key in its record */
uint32_t fusions_name_text(Context *ctx, uint32_t key) { return message(ctx, name_message(key)); }

static int read_text(Context *ctx, uint32_t from, int most, uint16_t *text) {
    int length = 0;
    while (from && length < most) {
        uint16_t letter = mem_read16(ctx, from + length * 2);
        if (!letter) break;
        text[length++] = folded(letter);
    }
    return length;
}

/* ---- for mods/move_storage ---- */
void fusions_move_search_opens(void) {
    clear_moves();
    search.session++;
}
/* its page's update begins; the one of the character list on it comes next */
void fusions_move_search_updates(void) { moves.updating = 1; }
void fusions_move_search_found(int shown, int total) { moves.shown = shown, moves.total = total; }
/* one more with every change */
unsigned fusions_move_search_version(void) { return moves.version; }
/* does every word fit the name? */
int fusions_move_search_fits(Context *ctx, uint32_t name_message_id) {
    uint16_t name[NAME_LENGTH];
    if (!moves.count) return 1;
    int length = read_text(ctx, message(ctx, name_message_id), NAME_LENGTH, name);
    for (int i = 0; i < moves.count; i++) {
        const Word *word = &moves.words[i];
        int fits = 0;
        for (int at = 0; !fits && at + word->length <= length; at++) fits = !memcmp(name + at, word->text, word->length * 2);
        if (!fits) return 0;
    }
    return 1;
}

static uint32_t character_limit(Context *ctx) {
    uint32_t instruction = mem_read32(ctx, LIMIT_INSTRUCTION), value = instruction & 0xFF, turn = (instruction >> 8 & 15) * 2;
    if (turn) value = value >> turn | value << (32 - turn);
    return instruction >> 12 == LIMIT_INSTRUCTION_CMP_R1 ? value : 0;
}

/* for the console's menus, which have only plain letters: the text of a message, or of a name's key; how long it is, 0 for none */
int fusions_text_of_message(uint32_t id, char *text, int most) {
#ifdef FUSIONS_CONSOLE
    Context *ctx = 0;       /* not looked at there */
    uint32_t from = message(ctx, id);
    int length = 0;
    while (from && length < most - 1) {
        uint16_t letter = mem_read16(ctx, from + length * 2);
        if (!letter) break;
        if (letter > 126) letter = folded(letter);
        text[length++] = letter >= ' ' && letter <= 126 ? (char)letter : letter == 0x3B1 ? 'a' : letter == 0x3B2 ? 'b' : ' ';
    }
    text[length] = 0;
    return length;
#else
    (void)id, (void)most;
    text[0] = 0;
    return 0;
#endif
}
int fusions_text_of_key(uint32_t key, char *text, int most) { return fusions_text_of_message(name_message(key), text, most); }

/* which of the words (a bit each) fit this character itself */
static uint32_t words_fitting(Context *ctx, uint32_t characters, uint32_t record, int hero) {
    uint16_t name[NAME_LENGTH];
    /* the hero's card says No.000, whatever its record says */
    uint32_t number = hero ? 0 : mem_read16(ctx, record + RECORD_NUMBER), fitting = 0;
    int length;
    if (hero) {
        uint32_t created = mem_read32(ctx, characters + CHARACTERS_CREATED);
        created = created ? mem_read32(ctx, created) : 0;
        length = read_text(ctx, created ? created + CREATED_NAME : 0, CREATED_NAME_LENGTH, name);
    } else {
        uint32_t key = mem_read32(ctx, record + RECORD_NAME_KEY);
        length = read_text(ctx, key ? message(ctx, name_message(key)) : 0, NAME_LENGTH, name);
    }
    for (int i = 0; i < search.count; i++) {
        const Word *word = &search.words[i];
        int fits = word->number >= 0 && (uint32_t)word->number == number;
        for (int at = 0; !fits && at + word->length <= length; at++) fits = !memcmp(name + at, word->text, word->length * 2);
        if (fits) fitting |= 1u << i;
    }
    return fitting;
}

/* ---- characters by id, to get from a fusion to who is in it ---- */
enum { SLOTS = LIMIT_MOST * 2 };
static struct { uint32_t id; int index; } by_id[SLOTS];     /* index -1 for a free slot */
static uint32_t own[LIMIT_MOST], with_fusions[LIMIT_MOST];  /* words that fit, by index; the hero's at 0 */

static uint32_t plain_id(uint32_t id) {
    id &= ID_MASK;
    return id == ID_HERO ? 0 : id;
}

static int *slot_of(uint32_t id) {
    uint32_t at = id * 2654435761u % SLOTS;
    while (by_id[at].index >= 0 && by_id[at].id != id) at = (at + 1) % SLOTS;
    by_id[at].id = id;
    return &by_id[at].index;
}

static void add_fusion(uint32_t result, uint32_t first, uint32_t second) {
    int into = *slot_of(plain_id(result)), one = *slot_of(plain_id(first)), other = *slot_of(plain_id(second));
    /* 273 of the EX fusions are the hero's with someone: they only change the hero for a time */
    if (into <= 0) return;
    if (one >= 0) with_fusions[into] |= own[one];
    if (other >= 0) with_fusions[into] |= own[other];
}

static void find_fitting(Context *ctx, uint32_t characters, uint32_t limit) {
    uint32_t table = mem_read32(ctx, characters + CHARACTERS_TABLE), system = mem_read32(ctx, characters + CHARACTERS_SYSTEM_TABLE);
    for (int i = 0; i < SLOTS; i++) by_id[i].index = -1;
    for (uint32_t i = 0; i < limit; i++) {
        uint32_t record = i ? table + i * RECORD_SIZE : system + HERO_SYSTEM_INDEX * RECORD_SIZE;
        own[i] = with_fusions[i] = words_fitting(ctx, characters, record, i == 0);
        int *slot = slot_of(i ? plain_id(mem_read32(ctx, record + RECORD_ID)) : 0);
        if (*slot < 0) *slot = (int)i;
    }
    uint32_t helper = mem_read32(ctx, characters + CHARACTERS_EX_FUSIONS);
    uint32_t fusion = helper ? mem_read32(ctx, helper + 4) : 0, count = fusion ? mem_read32(ctx, helper + 8) : 0;
    for (uint32_t i = 0; i < count && i < FUSIONS_MOST; i++, fusion += EX_FUSION_SIZE)
        add_fusion(mem_read32(ctx, fusion + EX_FUSION_RESULT), mem_read32(ctx, fusion + EX_FUSION_FIRST), mem_read32(ctx, fusion + EX_FUSION_SECOND));
    fusion = mem_read32(ctx, characters + CHARACTERS_NORMAL_FUSIONS);
    count = fusion ? mem_read32(ctx, characters + CHARACTERS_NORMAL_FUSIONS + 4) : 0;
    for (uint32_t i = 0; i < count && i < FUSIONS_MOST; i++, fusion += NORMAL_FUSION_SIZE)
        for (int result = 0; result < 2; result++)
            add_fusion(mem_read32(ctx, fusion + NORMAL_FUSION_RESULTS + result * 4), mem_read32(ctx, fusion + NORMAL_FUSION_FIRST),
                       mem_read32(ctx, fusion + NORMAL_FUSION_SECOND));
}

/* ---- the lists ---- */

/* mods/one_screen: the Character List has one long row with one screen */
void fusions_one_screen_character_list(Context *ctx, uint32_t list);
void fusions_one_screen_character_count(Context *ctx, uint32_t list, int count);
int fusions_one_screen_character_list_differs(Context *ctx, uint32_t list);

static int known_list(uint32_t list) {
    for (int i = 0; i < LISTS_KNOWN; i++) if (lists[i].list == list) return i;
    int i = (int)(next_list++ % LISTS_KNOWN);
    lists[i].list = list;
    lists[i].version = 0;   /* one of a saved state, built for who knows what */
    lists[i].total = 0;
    return i;
}

static void filter(Context *ctx, uint32_t list, uint32_t indices) {
    uint32_t characters = mem_read32(ctx, list + LIST_CHARACTERS), limit = character_limit(ctx);
    int total = 0, left = 0;
    if (!characters || !limit || limit > LIMIT_MOST) return;
    uint32_t all = search.count ? (1u << search.count) - 1 : 0;
    if (all) find_fitting(ctx, characters, limit);
    for (uint32_t i = 0; i < limit; i++) {
        uint32_t index = mem_read32(ctx, indices + i * 4);
        if (index == NO_CHARACTER) continue;
        total++;
        if (index == limit + HERO_SYSTEM_INDEX) index = 0;
        if (all && (index >= limit || (with_fusions[index] & all) != all)) {
            mem_write32(ctx, indices + i * 4, NO_CHARACTER);
            continue;
        }
        left++;
        if (all && left <= 12) LOG("  No.%03u id %X\n", index ? mem_read16(ctx, mem_read32(ctx, characters + CHARACTERS_TABLE) + index * RECORD_SIZE + RECORD_NUMBER) : 0,
                                   index ? mem_read32(ctx, mem_read32(ctx, characters + CHARACTERS_TABLE) + index * RECORD_SIZE + RECORD_ID) : 0);
    }
    lists[known_list(list)].total = total;
    fusions_one_screen_character_count(ctx, list, left);
    LOG("list %08X, %d words: %d of %d, limit %u\n", list, search.count, left, total, limit);
}

/* Whether this is the game calling the callback put in below: its argument is the list then. Told from memory alone, so a
 * state saved in the middle of a build can go on in a program started later. The builder itself is given nothing in r1 */
static int is_callback(Context *ctx) {
    uint32_t indices = ctx->r[0], list = ctx->r[1];
    return list && (list == building.list || list == mem_read32(ctx, CHARACTER_LIST)) && mem_read32(ctx, list + LIST_CALLBACK) == LIST_BUILD
        && mem_read32(ctx, list + LIST_SHOWN) == indices;
}

RECOMP_OVERRIDE(0x00381398) {
    if (is_callback(ctx)) {
        uint32_t list = ctx->r[1], indices = ctx->r[0];
        int known = building.list == list;
        uint32_t callback = known ? building.callback : 0, argument = known ? building.argument : 0;
        mem_write32(ctx, list + LIST_CALLBACK, callback);
        mem_write32(ctx, list + LIST_ARGUMENT, argument);
        building.list = 0;
        filter(ctx, list, indices);
        if (!callback) RETURN_TO(ctx->r[14]);
        ctx->r[1] = argument;
        ctx->r[15] = callback & ~1u;
        ctx->thumb = callback & 1;
        return recomp_call(ctx);
    }
    uint32_t list = ctx->r[0];
    fusions_one_screen_character_list(ctx, list);
    if (enabled()) {
        building.list = list;
        building.callback = mem_read32(ctx, list + LIST_CALLBACK);
        building.argument = mem_read32(ctx, list + LIST_ARGUMENT);
        mem_write32(ctx, list + LIST_CALLBACK, LIST_BUILD);
        mem_write32(ctx, list + LIST_ARGUMENT, list);
        lists[known_list(list)].version = search.version;
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00381398));
}

/* Makes a list: the search starts over with it */
RECOMP_OVERRIDE(0x00382CC4) {
    if (enabled()) {
        int at = known_list(ctx->r[0]);
        search.session++;
        clear_characters();
        lists[at].version = search.version;
        LOG("list %08X made\n", ctx->r[0]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00382CC4));
}

/* tests without a window */
static void search_from_environment(void) {
    static const char *rest;
    static int asked, updates;
    if (!asked) { asked = 1; rest = getenv("FUSIONS_SEARCH"); }
    if (!rest || ++updates % TEST_UPDATES_EACH) return;
    char typed[256] = "";
    size_t length = strcspn(rest, ";");
    if (length < sizeof typed) memcpy(typed, rest, length);
    rest = rest[length] ? rest + length + 1 : 0;
    LOG("for \"%s\"\n", typed);
    static const char for_moves[] = "moves:";
    int of_moves = !strncmp(typed, for_moves, sizeof for_moves - 1);
    fusions_search_set(of_moves, of_moves ? typed + sizeof for_moves - 1 : typed);
}

/* whether the open list has to be built again */
static int list_open(Context *ctx, uint32_t list) {
    int at = known_list(list);
    if (!search.session) search.session = 1;    /* a saved state with a list open */
    if (search.waited > OPEN_FRAMES) LOG("the list was not updated for %d frames\n", search.waited);
    search.waited = 0;
    search.open = OPEN_FRAMES;
    search.shown = (int)mem_read32(ctx, list + LIST_COUNT);
    search.total = lists[at].total > search.shown ? lists[at].total : search.shown;
    search_from_environment();
    return lists[at].version != search.version || fusions_one_screen_character_list_differs(ctx, list);
}

/* while the open list is about to be built or its cards come in */
static void list_building(void) {
    search.open = BUILDING_FRAMES;
}

/* At a page's update, once list_open and list_building were asked: no box until the page has settled, nor from the moment it is left */
static void only_when_settled(Context *ctx, uint32_t page) {
    static struct { uint32_t page; int updates, needed; } now;
    uint32_t state = mem_read8(ctx, page + PAGE_STATE);
    int shown = state == PAGE_STATE_SHOWN;
    if (shown && now.page != page) now.page = page, now.updates = 0, now.needed = SETTLES_NEW;
    if (now.page != page) return;       /* one below the page that is shown */
    if (!shown) {
        /* the next page often gets this one's address, so a page that ends is forgotten here */
        if (state < PAGE_STATE_COVERED) now.needed = SETTLES_NEW;
        else if (now.updates >= now.needed) now.needed = SETTLES_AGAIN;
        now.updates = 0;
    } else if (now.updates < now.needed) {
        now.updates++;
    }
    if (now.updates < now.needed) search.open = 0;
    static int may_show;
    if (may_show != (now.updates >= now.needed)) {
        may_show = !may_show;
        LOG("page %08X: the box %s\n", page, may_show ? "may show" : "goes");
    }
}

RECOMP_OVERRIDE(0x003802E8) {
    uint32_t page = ctx->r[0];
    if (mem_read8(ctx, page + PAGE_STATE) == PAGE_STATE_SHOWN) moves.here = 0;
    if (enabled() && mem_read8(ctx, page + PAGE_STATE) == PAGE_STATE_SHOWN && list_open(ctx, page + PAGE_LIST)
        && mem_read32(ctx, page + PAGE_REBUILD) == REBUILD_NONE) {
        for (uint32_t i = 0; i < LAYOUT_COUNT; i++) {
            uint32_t layout = mem_read32(ctx, page + PAGE_LAYOUTS + i * 4);
            if (layout) mem_write8(ctx, layout + LAYOUT_FLAGS, mem_read8(ctx, layout + LAYOUT_FLAGS) & LAYOUT_FLAGS_OFF);
        }
        mem_write32(ctx, page + PAGE_REBUILD, REBUILD_BUILD);
    }
    if (enabled() && mem_read8(ctx, page + PAGE_STATE) == PAGE_STATE_SHOWN
        && mem_read32(ctx, page + PAGE_REBUILD) != REBUILD_NONE)
        list_building();
    if (enabled()) only_when_settled(ctx, page);
    TAIL_CALL(RECOMP_ORIGINAL(0x003802E8));
}

/* The game makes "Teachable Characters" again for every move the cursor comes to: everybody is asked if they can learn it. That takes the
 * time of some pictures, in the middle of the list's way to that move. So it waits until the list is there. */
enum {
    PANEL_MOVE = 0x748,             /* the move it is made for */
    REBUILD_STARTS = 1,             /* the old one fades, then it is made */
    REBUILD_WAITS = 3, REBUILD_NOW = 5, /* ours, none of the game's. move_storage.c sets the second when a move is chosen meanwhile */
    SCROLL_TIME = 9,                /* updates; a list's way to the next row takes 5 to 8 */
};
static void wait_for_the_list(Context *ctx, uint32_t panel) {
    static uint32_t of_panel, ready_for;
    static int left;
    uint32_t now = mem_read8(ctx, panel + PANEL_REBUILD), move = mem_read32(ctx, panel + PANEL_MOVE);
    if (of_panel != panel) of_panel = panel, ready_for = 0;
    if (now == REBUILD_STARTS && ready_for != move + 1) left = SCROLL_TIME;    /* the cursor has just moved */
    else if (now == REBUILD_WAITS) left--;
    else if (now == REBUILD_NOW) left = 0;
    else {
        if (now != REBUILD_STARTS) ready_for = 0;
        return;
    }
    if (left <= 0) ready_for = move + 1;
    mem_write8(ctx, panel + PANEL_REBUILD, left > 0 ? REBUILD_WAITS : REBUILD_STARTS);
}

RECOMP_OVERRIDE(0x003A72D8) {
    uint32_t panel = ctx->r[0];
    moves.here = moves.updating;
    moves.updating = 0;
    if (enabled() && mem_read32(ctx, panel + PANEL_LAYOUT) && list_open(ctx, panel + PANEL_LIST)
        && mem_read8(ctx, panel + PANEL_REBUILD) == REBUILD_NONE)
        mem_write8(ctx, panel + PANEL_REBUILD, REBUILD_BUILD);
    if (enabled() && mem_read32(ctx, panel + PANEL_LAYOUT)
        && mem_read8(ctx, panel + PANEL_REBUILD) != REBUILD_NONE)
        list_building();
    /* both that call this, 0x125734 and 0x3BA05C, have their page in r4 */
    if (enabled() && mem_read32(ctx, panel + PANEL_LAYOUT)) only_when_settled(ctx, ctx->r[4]);
    if (enabled()) wait_for_the_list(ctx, panel);
    TAIL_CALL(RECOMP_ORIGINAL(0x003A72D8));
}

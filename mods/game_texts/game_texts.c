/* For the other mods: texts in the language the game is played in. Replaces nothing in the game. Addresses are v2.2.0's.
 *
 * Names of characters come from the game's own message file, so they are what the player knows from everywhere else in the game; what the
 * mods say themselves has a line for each language in the mod (LANGUAGES of them, English counts where one is missing).
 *
 * The language is found by a word of the game's, not by the byte that says which file was loaded: the American, European and Japanese games
 * number their files differently, and a translated game file is right by itself this way. */
#include "overrides.h"

enum { ENGLISH, GERMAN, SPANISH, FRENCH, ITALIAN, JAPANESE, LANGUAGES };

/* the message file in memory, as 0x170598 looks things up in it: the object says which of the file's languages counts */
#define MESSAGES 0x006FE9B8u
enum {
    MESSAGES_FILE = 0x4, MESSAGES_LANGUAGE = 0x8,
    FILE_COUNT = 0x8, FILE_LANGUAGES = 0xC, FILE_BITS = 0x11, FILE_ENTRIES = 0x18, /* a pair for each: the id, where its text is from here */
    FILE_IS_SORTED = 2, MOST_LANGUAGES = 11,
};

/* the address of a message's UTF-16 text, 0 for none: the game's 0x170598, which body_types.c replaces */
uint32_t fusions_message(Context *ctx, uint32_t id) {
    uint32_t messages = mem_read32(ctx, MESSAGES), file = messages ? mem_read32(ctx, messages + MESSAGES_FILE) : 0;
    if (!file) return 0;
    uint32_t language = mem_read8(ctx, messages + MESSAGES_LANGUAGE), has = mem_read32(ctx, file + FILE_LANGUAGES), count = mem_read32(ctx, file + FILE_COUNT);
    if (language >= MOST_LANGUAGES || !(has & 1u << language) || !(mem_read8(ctx, file + FILE_BITS) & FILE_IS_SORTED)) return 0;
    uint32_t before = 0; /* languages with a table of their own in front of this one's */
    for (uint32_t i = 0; i < language; i++) before += has >> i & 1;
    uint32_t table = file + FILE_ENTRIES + before * count * 8, first = 0, end = count;
    while (first < end) {
        uint32_t middle = first + (end - first) / 2, found = mem_read32(ctx, table + middle * 8);
        if (found == id) return file + FILE_ENTRIES + mem_read32(ctx, table + middle * 8 + 4);
        if (found < id) first = middle + 1;
        else end = middle;
    }
    return 0;
}

/* "Voice", a page of the character's creation: Voice, Stimme, Voz, Voix, Voce, and nothing of our letters in Japanese */
#define VOICE 0x393408EAu
int fusions_language(Context *ctx) {
    uint32_t text = fusions_message(ctx, VOICE);
    if (!text) return ENGLISH;
    uint32_t letters[4];
    for (int i = 0; i < 4; i++) {
        letters[i] = mem_read16(ctx, text + 2 * i);
        if (!letters[i]) for (; i < 4; i++) letters[i] = 0;
    }
    if (letters[0] >= 0x3000) return JAPANESE;
    if (letters[0] == 'S') return GERMAN;
    if (letters[2] == 'z') return SPANISH;
    if (letters[3] == 'x') return FRENCH;
    return letters[2] == 'c' ? ITALIAN : ENGLISH;
}

/* one of a mod's own texts: a line for each language */
const char *fusions_own_text(Context *ctx, const char *const lines[LANGUAGES]) {
    int language = fusions_language(ctx);
    return lines[language] ? lines[language] : lines[ENGLISH];
}

/* The American game's Spanish texts have no "upside-down" exclamation mark, nor has its font: seen in its prompt "Choose your height!" */
#define HEIGHT_PROMPT 0xC2D0FF9Eu
enum { UPSIDE_DOWN = 0xA1 };
static int has_upside_down(Context *ctx) {
    uint32_t text = fusions_message(ctx, HEIGHT_PROMPT);
    return text && mem_read16(ctx, text) == UPSIDE_DOWN;
}

/* Both write at most `room` letters without an ending and return how many. The caller puts its own 0 behind the last one. */
int fusions_write_own(Context *ctx, uint32_t at, int room, const char *text) { /* UTF-8, without letters beyond 16 bits */
    int count = 0;
    for (const uint8_t *from = (const uint8_t *)text; *from && count < room;) {
        uint32_t letter = *from++;
        if (letter >= 0xE0 && from[0] && from[1]) letter = (letter & 0xF) << 12 | (from[0] & 0x3Fu) << 6 | (from[1] & 0x3Fu), from += 2;
        else if (letter >= 0xC0 && from[0]) letter = (letter & 0x1F) << 6 | (from[0] & 0x3Fu), from++;
        if (letter == UPSIDE_DOWN && !has_upside_down(ctx)) continue;
        mem_write16(ctx, at + 2 * count++, (uint16_t)letter);
    }
    return count;
}

/* A name of the game's, without the small letters over Japanese ones that say how they are read: "<6=what is written,how it is read>" */
int fusions_write_message(Context *ctx, uint32_t at, int room, uint32_t id) {
    enum { MOST = 128 };
    uint32_t text = fusions_message(ctx, id);
    int count = 0, reading = 0;
    for (int i = 0; text && i < MOST && count < room; i++) {
        uint32_t letter = mem_read16(ctx, text + 2 * i);
        if (!letter) break;
        if (letter == '<' && mem_read16(ctx, text + 2 * i + 2) == '6' && mem_read16(ctx, text + 2 * i + 4) == '=') {
            i += 2;
            reading = 1;            /* inside of one, before the comma */
        } else if (reading && letter == ',') reading = 2;
        else if (reading && letter == '>') reading = 0;
        else if (reading != 2) mem_write16(ctx, at + 2 * count++, (uint16_t)letter);
    }
    return count;
}

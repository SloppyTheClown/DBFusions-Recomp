/* Mod: StreetPass over the internet.
 *
 * On the 3DS the system swapped the game's passes with consoles nearby (nn::cec). Here the program does it through our relay
 * (runtime/street_pass.rs, relay/). This mod is the console's mailbox: the game's own functions that read and write it work on a folder,
 * FUSIONS_STREETPASS, instead. Without that variable the game's code stays as it was.
 *   own.pass    the pass the game made at the last save, the program sends it
 *   in/<n>.pass passes of other players, each is deleted when the game has read it and its page is left
 *   off         StreetPass was switched off in the game (Undo StreetPass Registration). Then the program sends nothing
 *
 * Passes come from strangers. Everything the game would look up in a table is checked before the game sees it.
 * FUSIONS_OVERRIDE=original keeps the mod out, FUSIONS_STREETPASS_LOG=1 writes up to 100 lines to stderr.
 * All addresses are v2.2.0's. Notes: README.md. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 100, PASS_SIZE = 0x408, PASSES_AT_ONCE = 5 /* 0x506668 has room for five */, NEWEST_NAMES = 64 };

/* the pass as 0x5060AC writes it. The hero is in it twice, as he is now (perhaps fused) and as he is alone */
enum { PASS_NAME = 0, NAME_LETTERS = 12 };
static const uint16_t looks[] = { 0x68, 0x184, 0x1E4, 0x354 };           /* 0x60 bytes each (0x427F00) */
enum { LOOK_MOVES = 0x54, LOOK_SKILLS = 0x5A, LOOK_CHOICES = 3 };        /* rows, 16 bits, NONE for empty */
static const uint16_t outfits[] = { 0xC8, 0x244, 0x298, 0x2EC, 0x3B4 };  /* 0x54 bytes each (0x4276DC) */
enum { OUTFIT_PARTS = 6 };
enum { PASS_PARTNER = 0x11C, PASS_PARTNER_LEVEL = 0x120, PASS_PARTNER_AGAIN = 0x340, HIGHEST_LEVEL = 99 };
enum { NONE = 0xFFFF };

/* the manager of characters, 0x6FC1B4 + 0x1C (0x422EF0): the rows of moves (0x58FECC) and of passive skills (0x427F00) */
#define CHARACTER_MANAGER 0x006FC1D0u
enum { MANAGER_MOVES = 0xC0, MANAGER_MOVE_COUNT = 0xC4, MOVE_ROW = 0x3C, MANAGER_SKILL_COUNT = 0xCC };
/* points to the tables of parts (0x41ECE8, 0x58C398). A part's kind is the low four bits of its id: 1 to 7 are rows of 0x1C bytes, 8 to 14 sets */
#define PART_TABLES 0x006FC140u
enum { TABLES_FIRST = 0x78, TABLES_EACH = 8, FIRST_SET = 8, LAST_KIND = 14, PART_ROW = 0x1C, SET_ROW = 0xF4 };

/* what nn::cec's message has where the game looks: 0x506668 asks the size at +0xC, 0x57EE54 copies the body */
enum { MESSAGE_SIZE = 0xC, BOX_MESSAGE_SIZE = 0x500 /* with the system's header, only for a buffer nobody reads here */ };
enum { SOMETHING_WRONG = 11 }; /* 0x56F5BC's answer for all it has no number for */

static unsigned char passes[PASSES_AT_ONCE][PASS_SIZE];
static char pass_paths[PASSES_AT_ONCE][640];
static int was_read[PASSES_AT_ONCE];
static int pass_count, open_pass;
static int lines;

#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_STREETPASS_LOG") != NULL; \
    if (wanted && lines < LOG_LIMIT) { lines++; fprintf(stderr, "street pass: " __VA_ARGS__); fflush(stderr); } \
} while (0)

#ifdef _WIN32
/* not getenv: a library with a C runtime of its own (tests) doesn't see what the program sets */
__declspec(dllimport) unsigned long __stdcall GetEnvironmentVariableA(const char *name, char *value, unsigned long size);
#endif
static const char *named_folder(void) {
#ifdef _WIN32
    static char text[600]; /* the names put after it fit the 640 the paths have */
    unsigned long length = GetEnvironmentVariableA("FUSIONS_STREETPASS", text, sizeof text);
    return length && length < sizeof text ? text : NULL;
#else
    return getenv("FUSIONS_STREETPASS");
#endif
}
static const char *folder(void) {
    static const char *path;
    static int known;
    if (!known) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        path = code && !strcmp(code, "original") ? NULL : named_folder();
        if (path && !*path) path = NULL;
        known = 1;
    }
    return path;
}

static int switched_off(void) {
    char path[640];
    snprintf(path, sizeof path, "%s/off", folder());
    FILE *file = fopen(path, "rb");
    if (file) fclose(file);
    return file != NULL;
}

static uint16_t get16(const unsigned char *at) { return (uint16_t)(at[0] | at[1] << 8); }
static uint32_t get32(const unsigned char *at) { return get16(at) | (uint32_t)get16(at + 2) << 16; }
static void put16(unsigned char *at, uint32_t value) { at[0] = (unsigned char)value; at[1] = (unsigned char)(value >> 8); }
static void put32(unsigned char *at, uint32_t value) { put16(at, value); put16(at + 2, value >> 16); }

static int known_move(Context *ctx, uint32_t manager, uint16_t move) {
    uint32_t rows = mem_read32(ctx, manager + MANAGER_MOVES), count = mem_read32(ctx, manager + MANAGER_MOVE_COUNT);
    for (uint32_t i = 0; i < count; i++) if (mem_read16(ctx, rows + i * MOVE_ROW) == move) return 1;
    return 0;
}

/* 0x58AD00: the fields of two ids are the same, or one has all bits of a field set, which stands for any */
static int same_part(uint32_t a, uint32_t b) {
    static const struct { uint8_t shift; uint16_t mask; } fields[] = { { 0, 0xF }, { 4, 0x1FF }, { 13, 0xFF }, { 21, 3 }, { 23, 0xF }, { 27, 0xF } };
    if (a == 0 || a == 0xFFFFFFFFu || b == 0 || b == 0xFFFFFFFFu) return 0;
    for (int i = 0; i < 6; i++) {
        uint32_t mask = fields[i].mask, x = a >> fields[i].shift & mask, y = b >> fields[i].shift & mask;
        if (x != y && x != mask && y != mask) return 0;
    }
    return 1;
}

static int known_part(Context *ctx, uint32_t part) {
    uint32_t kind = part & 15;
    if (part == 0 || part == 0xFFFFFFFFu) return 1; /* nothing worn there (0x58A70C) */
    if (!kind || kind > LAST_KIND) return 0;
    uint32_t at = mem_read32(ctx, PART_TABLES) + TABLES_FIRST + (kind - 1) * TABLES_EACH, size = kind < FIRST_SET ? PART_ROW : SET_ROW;
    uint32_t count = mem_read32(ctx, at), rows = mem_read32(ctx, at + 4);
    for (uint32_t i = 0; i < count; i++) if (same_part(part, mem_read32(ctx, rows + i * size))) return 1;
    return 0;
}

/* 1 when the game can show the pass. Moves that this game doesn't have are taken out; with a part it doesn't have the pass is refused */
static int check(Context *ctx, unsigned char *pass) {
    uint32_t manager = mem_read32(ctx, CHARACTER_MANAGER);
    int length = 0;
    if (!manager) return 0;
    for (; length < NAME_LETTERS && get16(pass + PASS_NAME + 2 * length); length++) {
        uint16_t letter = get16(pass + PASS_NAME + 2 * length);
        /* no control characters: the game's texts have commands in them (0x1B) */
        if (letter < ' ' || (letter >= 0x7F && letter < 0xA0) || (letter >= 0xD800 && letter < 0xF900) || letter >= 0xFFF0) return 0;
    }
    if (!length || length == NAME_LETTERS) return 0;
    for (; length < NAME_LETTERS; length++) put16(pass + PASS_NAME + 2 * length, 0);
    for (unsigned i = 0; i < sizeof looks / sizeof *looks; i++)
        for (int k = 0; k < LOOK_CHOICES; k++) {
            unsigned char *move = pass + looks[i] + LOOK_MOVES + 2 * k, *skill = pass + looks[i] + LOOK_SKILLS + 2 * k;
            if (get16(move) != NONE && !known_move(ctx, manager, get16(move))) put16(move, NONE);
            if (get16(skill) != NONE && get16(skill) >= mem_read32(ctx, manager + MANAGER_SKILL_COUNT)) put16(skill, NONE);
        }
    for (unsigned i = 0; i < sizeof outfits / sizeof *outfits; i++)
        for (int k = 0; k < OUTFIT_PARTS; k++) {
            uint32_t part = get32(pass + outfits[i] + 4 * k);
            if (!known_part(ctx, part)) {
                LOG("no part %08X\n", part);
                return 0;
            }
        }
    uint32_t level = get32(pass + PASS_PARTNER_LEVEL);
    if (level < 1 || level > HIGHEST_LEVEL) { /* no partner then: 0x506668 leaves -1 out. It looks other ids up itself (0x506E04) */
        put32(pass + PASS_PARTNER, 0xFFFFFFFFu);
        put32(pass + PASS_PARTNER_AGAIN, 0xFFFFFFFFu);
    }
    return 1;
}

/* the passes that wait. The program gives them the lowest free numbers */
static void collect(Context *ctx) {
    char path[640];
    pass_count = open_pass = 0;
    for (int i = 0; i < NEWEST_NAMES && pass_count < PASSES_AT_ONCE; i++) {
        unsigned char *pass = passes[pass_count];
        snprintf(path, sizeof path, "%s/in/%d.pass", folder(), i);
        FILE *file = fopen(path, "rb");
        if (!file) continue;
        size_t size = fread(pass, 1, PASS_SIZE, file);
        int more = fgetc(file) != EOF;
        fclose(file);
        if (size != PASS_SIZE || more || !check(ctx, pass)) {
            LOG("%s is no pass for this game\n", path);
            remove(path);
        } else {
            was_read[pass_count] = 0;
            strcpy(pass_paths[pass_count++], path);
        }
    }
    LOG("%d passes\n", pass_count);
}

static void write_own(Context *ctx, uint32_t body) {
    static unsigned char pass[PASS_SIZE];
    char path[640], unfinished[650];
    for (int i = 0; i < PASS_SIZE; i++) pass[i] = mem_read8(ctx, body + i);
    snprintf(path, sizeof path, "%s/own.pass", folder());
    snprintf(unfinished, sizeof unfinished, "%s.part", path);
    FILE *file = fopen(unfinished, "wb");
    size_t written = file ? fwrite(pass, 1, PASS_SIZE, file) : 0;
    if (file && fclose(file)) written = 0;
    if (written == PASS_SIZE) remove(path); /* Windows doesn't rename onto a file */
    if (written != PASS_SIZE || rename(unfinished, path)) {
        remove(unfinished);
        LOG("can't write %s\n", path);
    } else LOG("own pass written, %s for this game itself\n", check(ctx, pass) ? "good" : "not good");
}

#define ANSWER(value) do { ctx->r[0] = (uint32_t)(value); RETURN_TO(ctx->r[14]); } while (0)

/* is StreetPass on for this game (does the system have its box) */
RECOMP_OVERRIDE(0x0056F8E4) {
    if (folder()) ANSWER(!switched_off());
    TAIL_CALL(RECOMP_ORIGINAL(0x0056F8E4));
}
/* the title and pictures of the box */
RECOMP_OVERRIDE(0x0056F90C) {
    if (folder()) RETURN_TO(ctx->r[14]);
    TAIL_CALL(RECOMP_ORIGINAL(0x0056F90C));
}
/* has the player agreed to the newest terms of Nintendo's network, which the system keeps in a file that isn't there. Asked before anything
 * is sent (0x5071E4). Nothing here goes to Nintendo, so only this caller gets a yes, for the internet play it stays a no */
RECOMP_OVERRIDE(0x0012DD18) {
    enum { AFTER_THE_SENDER_ASKED = 0x00507244 }; /* in 0x5071E4 */
    if (folder() && ctx->r[14] == AFTER_THE_SENDER_ASKED) ANSWER(1);
    TAIL_CALL(RECOMP_ORIGINAL(0x0012DD18));
}
/* opens the box, makes it when there is none: the page's "activate", every other caller has asked 0x56F8E4 first. 0 is fine */
RECOMP_OVERRIDE(0x0056F708) {
    if (folder()) {
        char path[640];
        snprintf(path, sizeof path, "%s/off", folder());
        if (!remove(path)) LOG("switched on\n");
        ANSWER(0);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0056F708));
}
/* removes the box: "Undo StreetPass Registration" (0x3EDC54), and a new game (0x5070E8) */
RECOMP_OVERRIDE(0x002AA160) {
    if (folder()) {
        char path[640];
        snprintf(path, sizeof path, "%s/off", folder());
        FILE *file = fopen(path, "wb");
        if (file) fclose(file);
        snprintf(path, sizeof path, "%s/own.pass", folder());
        remove(path);
        LOG("switched off\n");
        ANSWER(0);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x002AA160));
}
/* deletes the passes that were read, when the page is left */
RECOMP_OVERRIDE(0x0056F6C4) {
    if (folder()) {
        for (int i = 0; i < pass_count; i++) if (was_read[i]) remove(pass_paths[i]);
        pass_count = 0;
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0056F6C4));
}
/* closes the box */
RECOMP_OVERRIDE(0x0056F8BC) {
    if (folder()) RETURN_TO(ctx->r[14]);
    TAIL_CALL(RECOMP_ORIGINAL(0x0056F8BC));
}
/* deletes what waits in the outbox, before the new pass goes in */
RECOMP_OVERRIDE(0x002AA2CC) {
    if (folder()) ANSWER(0);
    TAIL_CALL(RECOMP_ORIGINAL(0x002AA2CC));
}
/* how many passes there are. 0x506668 asks once and then reads each */
RECOMP_OVERRIDE(0x00597640) {
    if (folder()) {
        collect(ctx);
        ANSWER(pass_count);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00597640));
}
/* (box, number of the pass) -> its size with the system's header, for a buffer */
RECOMP_OVERRIDE(0x0057E990) {
    if (folder()) ANSWER(BOX_MESSAGE_SIZE);
    TAIL_CALL(RECOMP_ORIGINAL(0x0057E990));
}
/* (box, message, number) reads it into the message */
RECOMP_OVERRIDE(0x0056F5BC) {
    if (folder()) {
        int number = (int)ctx->r[2];
        if (number < 0 || number >= pass_count) ANSWER(SOMETHING_WRONG);
        open_pass = number;
        mem_write32(ctx, ctx->r[1] + MESSAGE_SIZE, PASS_SIZE);
        was_read[number] = 1;
        ANSWER(0);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0056F5BC));
}
/* (message, buffer, size) copies the body */
RECOMP_OVERRIDE(0x0057EE54) {
    if (folder()) {
        uint32_t size = ctx->r[2] < PASS_SIZE ? ctx->r[2] : PASS_SIZE;
        for (uint32_t i = 0; i < size; i++) mem_write8(ctx, ctx->r[1] + i, passes[open_pass][i]);
        ANSWER(PASS_SIZE);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0057EE54));
}
/* (box, what to send: body, size, ...) */
RECOMP_OVERRIDE(0x0056F458) {
    if (folder()) {
        if (mem_read32(ctx, ctx->r[1] + 4) == PASS_SIZE) write_own(ctx, mem_read32(ctx, ctx->r[1]));
        ANSWER(0);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0056F458));
}

/* 0x46FEF4 puts the hero of a pass in the leader's place in 30 groups of opponents (0x5E1770). In two of them, timespace hole 23 in
 * area C, the leader is Trunks (Character List No. 34), who can be recruited nowhere else but in the radar. With passes that come by
 * themselves he would be gone for good, so he stays. +0x60 = 0 is the function's own answer for a group without a pass */
RECOMP_OVERRIDE(0x0046FEF4) {
    enum { GROUP = 0xA4, HAS_PASS = 0x60 };
    uint32_t group = mem_read32(ctx, ctx->r[0] + GROUP);
    if (folder() && (group == 0xC357D2B8u || group == 0xB450E22Eu)) {
        mem_write32(ctx, ctx->r[0] + HAS_PASS, 0);
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0046FEF4));
}

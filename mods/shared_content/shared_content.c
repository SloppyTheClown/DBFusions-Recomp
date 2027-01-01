/* Mod: battles and trades with other players only with what everyone in the room has.
 *
 * Every player's game knows only its own mods. A character, move or part that somebody lacks would be another one in their game.
 * The program compares the players' lists (loader/shared_content.rs, runtime/scripts.rs) and says the result here in
 * FUSIONS_NOT_SHARED: "teams in hex;1 when the battle rules differ;transformations in hex;rows of moves", empty when all is shared;
 *   * instead of the rows: more than fit here, no move is shared
 * or without a room.
 *   - a team that isn't shared can't be chosen: the game's own check of a team (its cost, 5 members) says no, with our text. Only when a
 *     team is chosen, not when "Multiplayer Battle" is: nobody has been met in the game then, and the one the program found may be the
 *     last opponent, who is still in the room for a while (user, 2026-12-30)
 *   - a transformation that isn't shared isn't there in battles with others (mods/battle_forms asks fusions_form_shared)
 *   - a special move that isn't shared isn't offered in a trade: the trade's pages see a shorter list of the character's moves
 * New characters and parts of mods have other numbers in other installs. FUSIONS_THEIR_NUMBERS says which ("theirs=ours,..." in hex), and the
 * team another player sends gets our numbers when it arrives.
 * On a 3DS there is no program beside the game: console/shared.c compares and is asked directly.
 *
 * FUSIONS_OVERRIDE=original keeps the mod out, FUSIONS_SHARED_LOG=1 writes up to 100 lines of what it does to stderr.
 * All addresses are v2.2.0's. Notes: README.md. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

#ifdef FUSIONS_CONSOLE
enum { LOG_LIMIT = 100, MOST_MOVES = 256 /* SHARED_MOST in console/online.h */ };
/* console/shared.c and lua_host.c */
int console_not_shared(int *rules, uint32_t *forms, uint16_t *moves, int most);
int console_renumbered(void);
uint32_t console_our_number(uint32_t theirs);
extern uint32_t console_refused_teams;
#else
enum { LOG_LIMIT = 100, MOST_MOVES = 4096 };
#endif

/* the message the game's check is followed by */
#define TEAM_COSTS_TOO_MUCH 0x1FF47C7Eu /* "You cannot fight using this team. Its Cost is too high." (0x3E66B4) */

/* 0x3730F8 copies a message to POPUP_TEXT (0x200 letters) before it shows it. We write ours there and return its address */
#define POPUP_ASKS_TEXT 0x00373128u
#define POPUP_TEXT 0x008AD53Cu

/* the manager of characters is at 0x6FC1B4 + 0x1C (0x422EF0) */
enum { TEAMS = 8, FULL_TEAM = 5 };
#define CHARACTER_MANAGER 0x006FC1D0u
enum { MANAGER_MOVES = 0xC0, MOVE_ROW = 0x3C, MOVE_ID = 4 }; /* ex_skill_equip_param (0x59175C) */

/* a character's moves: how many, their rows, and for each whether it is a learned one (0) (0x588A28) */
enum { CHARACTER_MOVE_COUNT = 0xD7, CHARACTER_MOVES = 0xC2, CHARACTER_MOVE_KINDS = 0xD0 };

static struct {
#ifndef FUSIONS_CONSOLE
    char text[32768];
#endif
    uint32_t teams;
    int rules;
    uint32_t forms;                 /* bit 1 is level 1 */
    int moves, no_move;             /* no_move: none is shared */
    uint16_t move[MOST_MOVES];
} now, trade; /* trade: as it was when the list of moves was built, the place in the list is used until the trade is over */
static int refused; /* the last check said no because of us */
static int lines;

#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_SHARED_LOG") != NULL; \
    if (wanted && lines < LOG_LIMIT) { lines++; fprintf(stderr, "shared content: " __VA_ARGS__); fflush(stderr); } \
} while (0)

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known;
}

#ifdef FUSIONS_CONSOLE
static void read_state(void) {
    now.teams = console_refused_teams;
    now.moves = console_not_shared(&now.rules, &now.forms, now.move, MOST_MOVES);
    if ((now.no_move = now.moves < 0)) now.moves = 0;
}
#else
#ifdef _WIN32
/* not getenv: it changes while the game runs, and a library with a C runtime of its own (tests) keeps the variables it started with */
__declspec(dllimport) unsigned long __stdcall GetEnvironmentVariableA(const char *name, char *value, unsigned long size);
#endif
static void read_variable(const char *name, char *text, unsigned long size) {
    text[0] = 0;
#ifdef _WIN32
    /* too long gives the size it needs and no text; the program's lists never are */
    if (enabled() && GetEnvironmentVariableA(name, text, size) >= size) text[0] = 0;
#else
    const char *value = enabled() ? getenv(name) : NULL;
    if (value && strlen(value) < size) strcpy(text, value);
#endif
}
static void read_state(void) {
    static char text[sizeof now.text];
    read_variable("FUSIONS_NOT_SHARED", text, sizeof text);
    if (!strcmp(text, now.text)) return;
    memset(&now, 0, sizeof now);
    strcpy(now.text, text);
    char *at;
    now.teams = strtoul(text, &at, 16);
    if (*at == ';') now.rules = strtoul(at + 1, &at, 10) != 0;
    if (*at == ';') now.forms = strtoul(at + 1, &at, 16);
    now.no_move = *at == ';' && at[1] == '*';
    while (!now.no_move && (*at == ';' || *at == ',') && at[1] && now.moves < MOST_MOVES) now.move[now.moves++] = (uint16_t)strtoul(at + 1, &at, 10);
    LOG("teams %02X, rules %d, forms %X, %d moves\n", now.teams, now.rules, now.forms, now.moves);
}
#endif

/* ---- transformations ---- for mods/battle_forms, when a battle is set up. Only a multiplayer game counts: a player in a room
 * can play alone too */
#define NETWORK 0x006FE838u          /* 0x108404: a multiplayer game is on when the bytes +0 and +3 are both set */
int fusions_form_shared(Context *ctx, int level) {
    if (!mem_read8(ctx, NETWORK) || !mem_read8(ctx, NETWORK + 3)) return 1;
    read_state();
    int shared = !(now.forms >> (level & 31) & 1);
    if (!shared) LOG("transformation %d is off in this battle\n", level);
    return shared;
}
/* the same for a move that a mod gives; row: its place in ex_skill_equip_param */
int fusions_move_shared(Context *ctx, int row) {
    if (!mem_read8(ctx, NETWORK) || !mem_read8(ctx, NETWORK + 3)) return 1;
    read_state();
    int shared = !now.no_move;
    for (int i = 0; i < now.moves; i++) if (now.move[i] == row) shared = 0;
    if (!shared) LOG("move %d is off in this battle\n", row);
    return shared;
}

/* ---- the teams ---- 0x3EA808(cost limit, whose, team or -1 = is there any) -> 1 when it can fight */
RECOMP_OVERRIDE(0x003EA808) {
    int team = (int)ctx->r[2];
    read_state();
    /* -1: "Multiplayer Battle" was chosen (0x3CA004, 0x3DD4C4), a team comes later (0x3CA5C8, 0x3E667C) */
    refused = team >= 0 && team < TEAMS && (now.rules || now.teams >> team & 1);
    if (refused) {
        LOG("team %d is refused\n", team);
        ctx->r[0] = 0;
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003EA808));
}

/* 0x158EE0(messages, id) -> the text */
RECOMP_OVERRIDE(0x00158EE0) {
    uint32_t id = ctx->r[1];
    if (refused && ctx->r[14] == POPUP_ASKS_TEXT && id == TEAM_COSTS_TOO_MUCH) {
        const char *text = now.rules ? "Not everyone in the room has\nthe same battle mods."
                         : "Someone in the room is missing\nmod content used by this team.";
        uint32_t i = 0;
        for (; text[i]; i++) mem_write16(ctx, POPUP_TEXT + i * 2, (uint8_t)text[i]);
        mem_write16(ctx, POPUP_TEXT + i * 2, 0);
        refused = 0;
        ctx->r[0] = POPUP_TEXT;
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00158EE0));
}

/* ---- the other player's team ---- 0x503854(this, what, from, data) puts away what arrives. 0x11 is a team as 0x3E9C74 writes it:
 * the hero at +8 and alone at +0xB8 (0x50 bytes each, +4 and +8 are ids when he is fused), his outfit at
 * +0x168 (its first six words are parts), five members at +0x1BC. The games without the update have other places (versions/offsets.tsv) */
enum { A_TEAM = 0x11, TEAM_SIZE = 0x22C, THEIR_TEAMS = 0x2234, OWN_SIDE = 0x27C0 };
enum { TEAM_HERO = 0x8, TEAM_HERO_ALONE = 0xB8, TEAM_OUTFIT = 0x168, TEAM_PARTS = 6, TEAM_MEMBERS = 0x1BC, MEMBER_SIZE = 0x14, NUMBERS_TEXT = 32768 };
#ifdef FUSIONS_CONSOLE
static int numbers_differ(void) { return console_renumbered(); }
static uint32_t our_number(uint32_t theirs) { return console_our_number(theirs); }
#else
static char numbers[NUMBERS_TEXT];
static int numbers_differ(void) {
    read_variable("FUSIONS_THEIR_NUMBERS", numbers, sizeof numbers);
    return *numbers != 0;
}
static uint32_t our_number(uint32_t theirs) {
    for (char *at = numbers; *at; at++) {
        uint32_t from = strtoul(at, &at, 16);
        if (*at != '=') break;
        uint32_t to = strtoul(at + 1, &at, 16);
        if (from == theirs) return to;
        if (*at != ',') break;
    }
    return theirs;
}
#endif
RECOMP_OVERRIDE(0x00503854) {
    static const uint16_t fused[] = { TEAM_HERO + 4, TEAM_HERO + 8, TEAM_HERO_ALONE + 4, TEAM_HERO_ALONE + 8 };
    uint32_t network = ctx->r[0], from = ctx->r[2], data = ctx->r[3];
    /* 0x2FEF04 keeps the own team at 0 when this isn't 0, else at 1 */
    if (ctx->r[1] == A_TEAM && from == (mem_read8(ctx, network + OWN_SIDE) != 0)) {
        if (numbers_differ()) {
            uint32_t team = network + THEIR_TEAMS + from * TEAM_SIZE;
            for (uint32_t i = 0; i < TEAM_SIZE; i += 4) mem_write32(ctx, team + i, mem_read32(ctx, data + i));
            for (uint32_t i = 0; i < 4 + TEAM_PARTS + FULL_TEAM; i++) {
                uint32_t at = team + (i < 4 ? fused[i] : i < 4 + TEAM_PARTS ? TEAM_OUTFIT + (i - 4) * 4 : TEAM_MEMBERS + (i - 4 - TEAM_PARTS) * MEMBER_SIZE);
                uint32_t theirs = mem_read32(ctx, at), ours = our_number(theirs);
                if (ours != theirs) LOG("their %X is our %X\n", theirs, ours);
                mem_write32(ctx, at, ours);
            }
            RETURN_TO(ctx->r[14]);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00503854));
}

/* ---- the trade ----
 * Its pages ask 0x588CC4(character, 1) how many learned moves there are and 0x588A28(character, place, 1) for one, and keep only
 * the place in the list (0x6FDFC0). All of them get the same shorter list, so the place stays right. */
#define LIST_COUNTS 0x003E46ECu
static int in_trade(uint32_t from) {
    switch (from) {
    case LIST_COUNTS: case 0x003E4718: /* the list of moves; 0x3E46F0's loop */
    case 0x003E48AC:                   /* "Trade this move?" was answered with yes */
    case 0x003AB144: case 0x003ABE14: case 0x003ABEF0: case 0x003ABFD8: /* the pages after it */
    case 0x003E21F8:                   /* choosing the character: are there moves at all */
        return 1;
    }
    return 0;
}
static int is_shared(uint32_t row) {
    if (trade.no_move) return 0;
    for (int i = 0; i < trade.moves; i++) if (trade.move[i] == row) return 0;
    return 1;
}
/* learned moves come first, as 0x588A28 has it: the row of the shared one at this place, or -1; *count = how many there are */
static int shared_move(Context *ctx, uint32_t character, uint32_t place, uint32_t *count) {
    int found = -1;
    uint32_t moves = mem_read8(ctx, character + CHARACTER_MOVE_COUNT);
    *count = 0;
    for (uint32_t i = 0; i < moves && !mem_read8(ctx, character + CHARACTER_MOVE_KINDS + i); i++) {
        uint32_t row = mem_read16(ctx, character + CHARACTER_MOVES + i * 2);
        if (!is_shared(row)) continue;
        if ((*count)++ == place) found = (int)row;
    }
    return found;
}
RECOMP_OVERRIDE(0x00588CC4) {
    uint32_t from = ctx->r[14];
    if (ctx->r[1] && in_trade(from)) {
        if (from == LIST_COUNTS || from == 0x003E21F8) {
            read_state();
            trade = now;
        }
        if (trade.moves || trade.no_move) {
            uint32_t count;
            shared_move(ctx, ctx->r[0], 0, &count);
            LOG("%u moves to trade\n", count);
            ctx->r[0] = count;
            RETURN_TO(from);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00588CC4));
}
RECOMP_OVERRIDE(0x00588A28) {
    if ((trade.moves || trade.no_move) && ctx->r[2] && in_trade(ctx->r[14])) {
        uint32_t count, manager = mem_read32(ctx, CHARACTER_MANAGER);
        int row = shared_move(ctx, ctx->r[0], ctx->r[1], &count);
        ctx->r[0] = row < 0 || !manager ? 0 : mem_read32(ctx, mem_read32(ctx, manager + MANAGER_MOVES) + row * MOVE_ROW + MOVE_ID);
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00588A28));
}

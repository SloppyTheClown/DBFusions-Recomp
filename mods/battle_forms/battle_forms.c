/* Mod: transformations that mods add (a mod.json item "transformation", loader/battle.rs).
 *
 * How the game does Super Saiyan: a move gives its user a status effect, one of six, and the "level" of that effect (0 Super Saiyan
 * .. 5 SSGSS) picks nothing but the boost. Hair (0x40B510) and aura (0x479208) are the same for all six, and only characters who
 * learned the move have it. The loader turns the four levels the game never uses into the forms of mods: their move, texts, Ki,
 * boost and turns are rows of the game's tables. This file does what is no table:
 *   - gives the move to its characters when a battle starts, the way the game gives Fusion to two who can fuse
 *   - hair, eyes and aura of the form instead of Super Saiyan's
 *   - other clothes, head, face..: every part someone wears can become another one, by a list of the form
 *   - another effect as the aura, or none
 *   - "gradient" and "rainbow": colours of aura and body that run through a list, round and round
 * It also gives the special moves of mods (mod.json item "move", loader/moves.rs) to their characters, the same way.
 *
 * The loader says which forms there are in FUSIONS_FORMS (form_text in loader/battle.rs) and which moves in FUSIONS_MOVES
 * (move_text in loader/moves.rs), read again at every battle's start: the
 * player can start another game with other mods in the same program. Without it nothing here does anything.
 * FUSIONS_OVERRIDE=original keeps the mod out, FUSIONS_FORMS_LOG=1 writes up to 200 lines of what it does to stderr.
 * All addresses are v2.2.0's. Notes: transformations.md. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 200 };
/* same as in loader/battle.rs */
enum { MOST_FORMS = 4, MOST_LEARNERS = 64, MOST_STOPS = 12, MOST_GIVEN = 64 /* loader/moves.rs */ };

/* a fighter in a battle */
enum {
    ACTOR_MODEL_KIND = 0x146,   /* u16, IS_CHARACTER when ACTOR_MODEL is one (0x42EFB0) */
    ACTOR_MODEL = 0x148,
    ACTOR_LEVEL = 0x180,        /* the transformation's level, -1 none (set in 0x4DEBA4, back in 0x4B2274) */
    ACTOR_DRAW_INDEX = 0xB90,   /* which of its draw structs is used (0x591994) */
    ACTOR_AURA = 0xDF0,         /* handle of the aura's effect, 0 none (0x42EA94) */
    ACTOR_LOOKS = 0xE14,        /* what 0x42F640 passes to 0x40B510 */
    ACTOR_SIDE = 0x2568,        /* a byte, 0 is the player's (0x47B880) */
    ACTOR_MOVES = 0x2FE8,       /* how many moves its list has (0x476198) */
    ACTOR_CHARACTER = 0x3BD4,
    ACTOR_ID = 0x3BF8
};
enum { IS_CHARACTER = 0x202 };
enum { DRAW_FIRST = 0x2F0, DRAW_SIZE = 0x2E0, DRAW_SHINE = 0xB0, DRAW_AURA = 0xBC }; /* 3 floats each, from the look's +E0 and +EC */
/* a character: its level is in the record at +0x18, its battle moves are counted at +0xD7. Both lists of moves have room for 7 */
enum { CHARACTER_RECORD = 0x18, RECORD_LEVEL = 0x10, CHARACTER_MOVES = 0xD7, MOST_MOVES = 7 };
/* of the object at ACTOR_LOOKS: the look's hair and colours (its copy of the look is at +0x324) */
enum { LOOKS_COLOURS = 0x324, LOOKS_HAIR_COLOUR = 0x35C, LOOKS_HAIR_COLOUR_2 = 0x368, LOOKS_EYES = 0x3F8 };
/* its parts: body, leg, head, hair, face, exfp, item (LOOK_SLOTS in loader/battle.rs) */
enum { LOOKS_PARTS = 0x41C, LOOK_SLOTS = 7, SLOT_HAIR = 3 };
/* where a look has its colours, from LOOKS_COLOURS on (LOOK_COLOURS in loader/mod_converter.rs, FORM_COLOURS in loader/battle.rs) */
static const uint8_t look_colours[] = { 0x20, 0x2C, 0x38, 0x44, 0x50, 0x5C, 0x68, 0x74, 0x80, 0x8C, 0x98 };

enum { GIVE_EQUIPPED = 0x0040C83C, GIVE_LISTED = 0x00476198 }; /* (character, move, 1), (fighter, move, 0): as 0x4810B8 for Fusion */

int fusions_form_shared(Context *ctx, int level); /* mods/shared_content: has everyone in the room this one? */
int fusions_move_shared(Context *ctx, int row);   /* and this row of ex_skill_equip_param? */
/* mods/unlock_needs: has everything been done for it? of_player: 0 when the save says nothing about the character */
int fusions_needs_met(Context *ctx, uint32_t move, uint32_t character, int of_player);
int fusions_knows(Context *ctx, uint32_t character, uint32_t move); /* does the character have this one already? */

/* ---- the forms ---- */
enum { KEEP = -1 }; /* a colour that stays the character's own */
enum hair { HAIR_OWN, HAIR_SUPER, HAIR_PART };
/* colours that run (gradient_text in loader/battle.rs; the Studio's preview has the same sums in gradient.rs) */
struct gradient {
    int hundredths;                         /* of a second, for one round */
    int spread;                             /* percent of a round each particle is ahead of the one before it */
    int aura;                               /* do the flames have it? */
    int body;                               /* percent, how strongly it dyes the body; 0 leaves it alone */
    int stops;
    struct { int at, colour; } stop[MOST_STOPS]; /* percent of a round, going up; RRGGBB */
};
/* "rainbow": true, the first of PRESETS in gradient.rs */
static const struct gradient rainbow = { 300, 9, 1, 30, 6, { { 0, 0xFF0000 }, { 17, 0xFFFF00 }, { 33, 0x00FF00 }, { 50, 0x00FFFF }, { 67, 0x0000FF }, { 83, 0xFF00FF } } };
/* a move and who has it in battles */
struct given {
    uint32_t move;
    int learners;
    struct { uint32_t id, level; } who[MOST_LEARNERS];
};
struct form {
    int level;
    struct given given;
    enum hair hair;
    uint32_t part;                          /* HAIR_PART: a part_vhair id */
    int hair_colour, hair_colour_2, eyes;   /* RRGGBB or KEEP */
    int aura, shine;                        /* RRGGBB: the particles, the light on the body */
    int running;                            /* do the colours run? Then through this: */
    struct gradient gradient;
    const char *changes;                    /* in known_text, after the "|" (changes_text in loader/battle.rs); "" when there are none */
    int has_effect;
    uint32_t effect;                        /* has_effect: the aura's, 0 none */
};
static struct form forms[MOST_FORMS];
static int form_count;
static char known_text[32767];              /* LONGEST_VALUE in loader/features.rs and the end */
static struct given moves[MOST_GIVEN];
static int move_rows[MOST_GIVEN];           /* where ex_skill_equip_param has them */
static int move_count;

static unsigned log_lines;
#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_FORMS_LOG") != NULL; \
    if (wanted && log_lines < LOG_LIMIT) { \
        log_lines++; \
        fprintf(stderr, "battle forms: " __VA_ARGS__); \
        fflush(stderr); \
    } \
} while (0)

static int enabled(void) {
    static int on = -1;
    if (on < 0) {
        const char *which = getenv("FUSIONS_OVERRIDE");
        on = !(which && !strcmp(which, "original"));
    }
    return on;
}

static int colour_of(const char *text) { return *text == '-' ? KEEP : (int)strtoul(text, NULL, 16); }

/* the entry after this one, NULL when it was the last of its form */
static const char *next_change(const char *text) {
    while (*text && *text != ',' && *text != ';') text++;
    return *text == ',' ? text + 1 : NULL;
}
static int is_change(const char *text) { return *text && *text != ';'; }

/* hundredths/spread/aura/body/place-RRGGBB/... ; 0 when it isn't one */
static int read_gradient(const char *text, struct gradient *to) {
    int length = 0;
    memset(to, 0, sizeof *to);
    if (sscanf(text, "%d/%d/%d/%d%n", &to->hundredths, &to->spread, &to->aura, &to->body, &length) != 4 || !length) return 0;
    for (text += length; *text == '/' && to->stops < MOST_STOPS; text += length) {
        int at;
        unsigned colour;
        if (sscanf(text, "/%d-%x%n", &at, &colour, &length) != 2) return 0;
        to->stop[to->stops].at = at;
        to->stop[to->stops++].colour = (int)colour;
    }
    return to->stops > 0 && to->hundredths > 0;
}

/* character@level,... ; where it ends */
static const char *read_learners(const char *text, struct given *given) {
    int length;
    while (given->learners < MOST_LEARNERS) {
        unsigned id, level;
        if (sscanf(text, "%x@%u%n", &id, &level, &length) != 2) break;
        given->who[given->learners].id = id;
        given->who[given->learners++].level = level;
        text += length;
        if (*text != ',') break;
        text++;
    }
    return text;
}
/* level,move,hair,hair's colour,its second,eyes,aura,shine,running:character@level,...|changes ; 0 when it isn't one */
static int read_form(const char *text, struct form *form) {
    char hair[12], colour[3][8];
    unsigned move, aura, shine;
    int length = 0;
    memset(form, 0, sizeof *form);
    if (sscanf(text, "%d,%x,%11[^,],%7[^,],%7[^,],%7[^,],%x,%x,%d:%n", &form->level, &move, hair, colour[0], colour[1], colour[2],
               &aura, &shine, &form->running, &length) != 9 || !length)
        return 0;
    form->given.move = move;
    form->aura = (int)aura;
    form->shine = (int)shine;
    form->hair = !strcmp(hair, "own") ? HAIR_OWN : !strcmp(hair, "super") ? HAIR_SUPER : HAIR_PART;
    if (form->hair == HAIR_PART) form->part = strtoul(hair, NULL, 16);
    form->hair_colour = colour_of(colour[0]);
    form->hair_colour_2 = colour_of(colour[1]);
    form->eyes = colour_of(colour[2]);
    text = read_learners(text + length, &form->given);
    form->gradient = rainbow;
    form->changes = "";
    if (*text == '|') form->changes = text + 1;
    for (const char *at = is_change(form->changes) ? form->changes : NULL; at; at = next_change(at)) {
        if (!strncmp(at, "g=", 2)) {
            struct gradient own;
            if (read_gradient(at + 2, &own)) form->gradient = own;
            else LOG("can't read the gradient %.40s\n", at);
        }
        if (strncmp(at, "e=", 2)) continue;
        form->has_effect = 1;
        form->effect = strtoul(at + 2, NULL, 16);
    }
    return form->given.learners > 0;
}
/* move,its row:character@level,...;... */
static void read_moves(void) {
    const char *text = getenv("FUSIONS_MOVES");
    move_count = 0;
    if (!enabled()) return;
    while (text && *text && move_count < MOST_GIVEN) {
        struct given *given = &moves[move_count];
        unsigned move;
        int length = 0;
        memset(given, 0, sizeof *given);
        if (sscanf(text, "%x,%d:%n", &move, &move_rows[move_count], &length) == 2 && length) {
            given->move = move;
            read_learners(text + length, given);
        }
        if (given->learners) move_count++;
        else LOG("can't read the move %.60s\n", text);
        if ((text = strchr(text, ';'))) text++;
    }
}
static void read_forms(void) {
    const char *text = getenv("FUSIONS_FORMS");
    if (!text || !enabled()) text = "";
    if (!strncmp(text, known_text, sizeof known_text - 1)) return;
    strncpy(known_text, text, sizeof known_text - 1);
    form_count = 0;
    text = known_text; /* the forms point into it */
    while (*text && form_count < MOST_FORMS) {
        if (read_form(text, &forms[form_count])) form_count++;
        else LOG("can't read %.60s\n", text);
        text = strchr(text, ';');
        if (!text++) break;
    }
    LOG("%d forms\n", form_count);
}
static const struct form *form_of_level(int level) {
    for (int i = 0; i < form_count; i++) if (forms[i].level == level) return &forms[i];
    return NULL;
}
static const struct form *form_of(Context *ctx, uint32_t actor) { return form_of_level((int8_t)mem_read8(ctx, actor + ACTOR_LEVEL)); }

/* ---- colours ---- */
enum { CHANNELS = 3 };
static void to_channels(int colour, float out[CHANNELS]) {
    for (int i = 0; i < CHANNELS; i++) out[i] = (float)(colour >> (16 - 8 * i) & 0xFF) / 255.0f;
}
static void write_float(Context *ctx, uint32_t at, float value) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof bits);
    mem_write32(ctx, at, bits);
}
static float read_float(Context *ctx, uint32_t at) {
    uint32_t bits = mem_read32(ctx, at);
    float value;
    memcpy(&value, &bits, sizeof value);
    return value;
}
static void write_channels(Context *ctx, uint32_t at, const float colour[CHANNELS]) {
    for (int i = 0; i < CHANNELS; i++) write_float(ctx, at + 4 * i, colour[i]);
}
static void write_colour(Context *ctx, uint32_t at, int colour) {
    float channels[CHANNELS];
    if (colour == KEEP) return;
    to_channels(colour, channels);
    write_channels(ctx, at, channels);
}

/* the fighters whose colours run; an aura that starts again brings one back that was lost (a loaded state) */
enum { MOST_RUNNING = 8 };
static uint32_t running[MOST_RUNNING];

/* ---- the move ----
 * 0x42ECA8 runs once for every fighter when a battle is set up, right before 0x4810B8 looks for partners to fuse with. First two
 * functions of the game for every form the fighter has, then its own work. The host can stop the game inside them and go on without
 * us, so what is left to do is on the game's stack and they return to 0x42ECA8, where we take over again (as character_pictures). */
#define BACK 0x0042ECA8u
#define MAGIC 0x666F726Du /* "form" */
enum { FRAME_MAGIC = 0x00, FRAME_ENTRY = 0x04, FRAME_RETURN = 0x08, FRAME_ACTOR = 0x0C, FRAME_STEP = 0x10, FRAME_SIZE = 0x18 };

static int has_frame(Context *ctx) {
    uint32_t sp = ctx->r[13];
    return mem_read32(ctx, sp + FRAME_MAGIC) == MAGIC && mem_read32(ctx, sp + FRAME_ENTRY) == sp + FRAME_SIZE;
}
/* what mods give: first the forms, then the moves */
static const struct given *given_at(int index) { return index < form_count ? &forms[index].given : &moves[index - form_count]; }
/* does the fighter have this one, and is there room for it? */
static int has_given(Context *ctx, uint32_t actor, int index) {
    const struct given *given = given_at(index);
    if (!(index < form_count ? fusions_form_shared(ctx, forms[index].level) : fusions_move_shared(ctx, move_rows[index - form_count]))) return 0;
    uint32_t id = mem_read32(ctx, actor + ACTOR_ID), character = mem_read32(ctx, actor + ACTOR_CHARACTER);
    if (!character) return 0;
    uint32_t record = mem_read32(ctx, character + CHARACTER_RECORD), level = record ? mem_read32(ctx, record + RECORD_LEVEL) : 0;
    for (int i = 0; i < given->learners; i++) {
        if (given->who[i].id != id || level < given->who[i].level) continue;
        /* the second round comes by again */
        if (fusions_knows(ctx, character, given->move)) return 0;
        if (!fusions_needs_met(ctx, given->move, character, !mem_read8(ctx, actor + ACTOR_SIDE))) return 0;
        int room = mem_read32(ctx, actor + ACTOR_MOVES) < MOST_MOVES && mem_read8(ctx, character + CHARACTER_MOVES) < MOST_MOVES;
        LOG("character %X, level %u: %s move %08X\n", id, level, room ? "gets" : "has no room for", given->move);
        return room;
    }
    return 0;
}
/* one that needs another one ("knows") may come before it */
enum { ROUNDS = 2 };
static uint32_t go_on(Context *ctx) {
    for (;;) {
        uint32_t sp = ctx->r[13], step = mem_read32(ctx, sp + FRAME_STEP), actor = mem_read32(ctx, sp + FRAME_ACTOR);
        /* two steps for each: the even one asks */
        uint32_t things = form_count + move_count, steps = ROUNDS * 2u * things;
        while (step < steps && !(step & 1) && !has_given(ctx, actor, step / 2 % things)) step += 2;
        mem_write32(ctx, sp + FRAME_STEP, step + 1);
        if (step >= steps) {
            ctx->r[0] = actor;
            ctx->r[14] = mem_read32(ctx, sp + FRAME_RETURN);
            ctx->r[13] = sp + FRAME_SIZE;
            mem_write32(ctx, sp + FRAME_MAGIC, 0);
            ctx->r[15] = BACK;
            TAIL_CALL(RECOMP_ORIGINAL(0x0042ECA8));
        }
        ctx->r[0] = step & 1 ? actor : mem_read32(ctx, actor + ACTOR_CHARACTER);
        ctx->r[1] = given_at(step / 2 % things)->move;
        ctx->r[2] = !(step & 1);
        ctx->r[14] = BACK;
        ctx->thumb = 0;
        ctx->r[15] = step & 1 ? GIVE_LISTED : GIVE_EQUIPPED;
        uint32_t went_to = recomp_call(ctx);
        if (went_to != BACK) return went_to; /* stopped, or the rest ran already */
    }
}
RECOMP_OVERRIDE(0x0042ECA8) {
    if (has_frame(ctx)) return go_on(ctx);
    read_forms();
    read_moves();
    memset(running, 0, sizeof running);
    if (!form_count && !move_count) TAIL_CALL(RECOMP_ORIGINAL(0x0042ECA8));
    uint32_t entry = ctx->r[13], sp = entry - FRAME_SIZE;
    mem_write32(ctx, sp + FRAME_MAGIC, MAGIC);
    mem_write32(ctx, sp + FRAME_ENTRY, entry);
    mem_write32(ctx, sp + FRAME_RETURN, ctx->r[14]);
    mem_write32(ctx, sp + FRAME_ACTOR, ctx->r[0]);
    mem_write32(ctx, sp + FRAME_STEP, 0);
    ctx->r[13] = sp;
    return go_on(ctx);
}

/* ---- parts and colours ----
 * 0x40B510 makes a look's model. With a level of 0 or more it takes the hair's Super Saiyan hair and writes gold and green over the
 * colours of the look; with -1 it takes the look as it is, so the form's own go into the look. The game loads the character's look
 * again when a transformation ends. */
#define FROM_BATTLE 0x0042F6A8u /* 0x42F640, the only caller with a fighter's level */
/* what the form makes of the part someone wears; 0 when nothing in its list is about it */
static uint32_t changed_part(const struct form *form, int slot, uint32_t part, uint32_t character) {
    for (const char *at = is_change(form->changes) ? form->changes : NULL; at; at = next_change(at)) {
        char *end;
        if (at[0] != '0' + slot || (at[1] != '=' && at[1] != '@')) continue;
        if (at[2] == '*') return strtoul(at + 4, NULL, 16);
        if (strtoul(at + 2, &end, 16) == (at[1] == '@' ? character : part) && *end == '>') return strtoul(end + 1, NULL, 16);
    }
    return 0;
}
static void change_look(Context *ctx, const struct form *form, uint32_t looks) {
    /* 0x42F640 passes the looks that are part of the fighter */
    uint32_t character = mem_read32(ctx, looks - ACTOR_LOOKS + ACTOR_ID);
    for (int slot = 0; slot < LOOK_SLOTS; slot++) {
        uint32_t at = looks + LOOKS_PARTS + 4 * slot, part = mem_read32(ctx, at), changed = changed_part(form, slot, part, character);
        if (!changed && slot == SLOT_HAIR && form->hair == HAIR_PART) changed = form->part;
        if (!changed) continue;
        LOG("level %d, character %X: part %d was %08X, is %08X\n", form->level, character, slot, part, changed);
        mem_write32(ctx, at, changed);
    }
    for (const char *at = is_change(form->changes) ? form->changes : NULL; at; at = next_change(at)) {
        char *end;
        if (at[0] != 'c') continue;
        unsigned long section = strtoul(at + 1, &end, 10);
        if (section < sizeof look_colours && *end == '=')
            write_colour(ctx, looks + LOOKS_COLOURS + look_colours[section], (int)strtoul(end + 1, NULL, 16));
    }
}
enum { STACK_LEVEL = 0x0C };
RECOMP_OVERRIDE(0x0040B510) {
    uint32_t looks = ctx->r[0], level = ctx->r[13] + STACK_LEVEL;
    if (!form_count || ctx->r[14] != FROM_BATTLE) TAIL_CALL(RECOMP_ORIGINAL(0x0040B510));
    const struct form *form = form_of_level((int32_t)mem_read32(ctx, level));
    if (form) change_look(ctx, form, looks);
    if (form && form->hair != HAIR_SUPER) {
        write_colour(ctx, looks + LOOKS_HAIR_COLOUR, form->hair_colour);
        write_colour(ctx, looks + LOOKS_HAIR_COLOUR_2, form->hair_colour_2);
        write_colour(ctx, looks + LOOKS_EYES, form->eyes);
        mem_write32(ctx, level, (uint32_t)-1);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0040B510));
}

/* ---- the aura ----
 * 0x479208(fighter, kind) starts it in the two colours of the fighter's look. Kind 4 is the one with light on the body. */
enum { KIND_TRANSFORMED = 4 };
#define NO_AURA_COLOUR 0x004793CCu  /* points to the colour that means "no aura" to 0x479208 */
#define AURA_START 0x0042EA94u      /* (fighter, kind) starts the effect ... */
#define AURA_START_END 0x0042EBCCu
static uint32_t aura_effect;        /* ... this one instead of the game's; 0 the game's */
RECOMP_OVERRIDE(0x00479208) {
    uint32_t actor = ctx->r[0];
    const struct form *form = form_count ? form_of(ctx, actor) : NULL;
    aura_effect = form && form->has_effect ? form->effect : 0;
    if (form) {
        uint32_t draw = actor + mem_read32(ctx, actor + ACTOR_DRAW_INDEX) * DRAW_SIZE + DRAW_FIRST;
        ctx->r[1] = KIND_TRANSFORMED;
        write_colour(ctx, draw + DRAW_SHINE, form->shine);
        write_colour(ctx, draw + DRAW_AURA, form->aura);
        if (form->has_effect && !form->effect)
            for (int i = 0; i < CHANNELS; i++)
                mem_write32(ctx, draw + DRAW_AURA + 4 * i, mem_read32(ctx, mem_read32(ctx, NO_AURA_COLOUR) + 4 * i));
        LOG("aura of level %d for %X\n", form->level, mem_read32(ctx, actor + ACTOR_ID));
        if (form->running) {
            int at = 0;
            for (int i = 0; i < MOST_RUNNING; i++) if (running[i] == actor || (!running[i] && running[at] && running[at] != actor)) at = i;
            running[at] = actor;
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00479208));
}

/* 0x500D54(effect, ...) starts any effect by its id */
RECOMP_OVERRIDE(0x00500D54) {
    if (aura_effect && ctx->r[14] > AURA_START && ctx->r[14] < AURA_START_END) {
        LOG("aura effect %08X instead of %08X\n", aura_effect, ctx->r[0]);
        ctx->r[0] = aura_effect;
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00500D54));
}

/* ---- from one form to the next ----
 * 0x40D610 takes the old form's effect off before it puts the new one on, and taking one off queues "back to normal", so the new form
 * lost its look at once. 0x4B285C(queue, entry) does the change back: 0 means there is nothing to do, and the queue goes on. */
enum { ENTRY_TYPE = 0x124, TYPE_NORMAL = 1 };   /* entry: [0] the fighter */
enum { CHARACTER_STATES = 0x20, STATE_SIZE = 0x48, STATE_ON = 0x41, STATE_STARTS = 0x42, FIRST_FORM_STATE = 0x12, LAST_FORM_STATE = 0x17 };
RECOMP_OVERRIDE(0x004B285C) {
    uint32_t entry = ctx->r[1], actor = mem_read32(ctx, entry), character = actor ? mem_read32(ctx, actor + ACTOR_CHARACTER) : 0;
    if (form_count && character && mem_read32(ctx, entry + ENTRY_TYPE) == TYPE_NORMAL && (int8_t)mem_read8(ctx, actor + ACTOR_LEVEL) >= 0) {
        uint32_t states = mem_read32(ctx, character + CHARACTER_STATES);
        for (uint32_t i = FIRST_FORM_STATE; states && i <= LAST_FORM_STATE; i++) {
            uint32_t state = states + i * STATE_SIZE;
            if (!mem_read8(ctx, state + STATE_ON) && !mem_read8(ctx, state + STATE_STARTS)) continue;
            LOG("character %X stays transformed, state %X is on\n", mem_read32(ctx, actor + ACTOR_ID), i);
            ctx->r[0] = 0;
            ctx->r[15] = ctx->r[14];
            RETURN_TO(ctx->r[14]);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x004B285C));
}

/* ---- colours that run ----
 * Every frame, before the game's step of all effects (0x55E2D0, its argument is the pool), the light on the body gets its colour
 * where 0x42EFB0 put it, and the aura's effects are looked up. Their particles are painted when they are drawn. */
enum { POOL_ENTRIES = 0xE04, POOL_COUNT = 0xE08, ENTRY_SIZE = 0x218, ENTRY_HANDLE = 0x0C, ENTRY_EFFECT = 0x18 };
enum { EFFECT_FLAGS = 0x0C, HAS_COLOUR = 0x20000000, EFFECT_COLOUR = 0x1F0, EFFECT_CHILDREN = 0x1C0, EFFECT_HANDLES = 0x1C4 };
/* an effect's particles are a ring of records: in use, colour. (+4 is a particle's age in hundredths of a step, 0x562970 counts it, no number of its own) */
enum { EFFECT_PARTICLES = 0x190, EFFECT_PARTICLE_ROOM = 0x194, PARTICLE_SIZE = 0xA8, PARTICLE_COLOUR = 0x80, MOST_PARTICLES = 256 };
enum { MOST_CHILDREN = 64, MOST_DEPTH = 4 };
enum { MODEL_PARTS = 0x554, MODEL_PART_LIST = 0x55C, PART_MATERIALS = 0x3C, PART_MATERIAL_LIST = 0x40, MATERIAL_SIZE = 0x98, MATERIAL_COLOUR = 0x1C };
enum { MOST_PARTS = 64, MOST_MATERIALS = 64 };
#define SHINE_MATERIAL 0x006FC164u /* the id of "CellRimBlendByTexAlphaColorShade", what 0x42EFB0 gives the shining materials */
enum { FRAMES_A_SECOND = 30 };      /* how often 0x55E2D0 runs in a battle */

static unsigned frame;
static uint32_t logged_aura; /* the log has each aura once */

/* where a gradient is now, for the particle at this place in its ring; it goes from the last colour back to the first */
static void running_colour(const struct gradient *gradient, uint32_t particle, float out[CHANNELS]) {
    uint32_t round = (uint32_t)gradient->hundredths * FRAMES_A_SECOND; /* in hundredths of a frame */
    float place = (float)(uint32_t)((uint64_t)frame * 100 % round) / (float)round * 100.0f + (float)(particle * gradient->spread % 100);
    if (place >= 100.0f) place -= 100.0f;
    int last = gradient->stops - 1, after = 0;
    while (after <= last && (float)gradient->stop[after].at <= place) after++;
    int from = after ? after - 1 : last, to = after <= last ? after : 0;
    float start = (float)gradient->stop[from].at - (after ? 0.0f : 100.0f), end = (float)gradient->stop[to].at + (after <= last ? 0.0f : 100.0f);
    float part = end > start ? (place - start) / (end - start) : 0.0f, a[CHANNELS], b[CHANNELS];
    to_channels(gradient->stop[from].colour, a);
    to_channels(gradient->stop[to].colour, b);
    for (int i = 0; i < CHANNELS; i++) out[i] = a[i] + (b[i] - a[i]) * part;
}
static uint32_t effect_of(Context *ctx, uint32_t pool, uint32_t handle) {
    uint32_t entry = mem_read32(ctx, pool + POOL_ENTRIES) + (mem_read32(ctx, pool + POOL_COUNT) - 1 & handle) * ENTRY_SIZE;
    return handle && mem_read32(ctx, entry + ENTRY_HANDLE) == handle ? entry + ENTRY_EFFECT : 0;
}
/* the effect and its parts: white, as this is multiplied with the colour of every particle, and noted for paint_particles */
enum { MOST_PAINTED = 64 };
static struct { uint32_t effect; const struct gradient *gradient; } painted[MOST_PAINTED];
static int painted_count;
static void paint_effect(Context *ctx, uint32_t pool, uint32_t effect, const struct gradient *gradient, int depth) {
    static const float white[CHANNELS] = { 1.0f, 1.0f, 1.0f };
    uint32_t slots = mem_read32(ctx, effect + EFFECT_CHILDREN), handles = mem_read32(ctx, effect + EFFECT_HANDLES);
    write_channels(ctx, effect + EFFECT_COLOUR, white);
    write_float(ctx, effect + EFFECT_COLOUR + 4 * CHANNELS, 1.0f);
    mem_write32(ctx, effect + EFFECT_FLAGS, mem_read32(ctx, effect + EFFECT_FLAGS) | HAS_COLOUR);
    if (painted_count < MOST_PAINTED) {
        painted[painted_count].effect = effect;
        painted[painted_count++].gradient = gradient;
    }
    if (depth >= MOST_DEPTH || !handles) return;
    for (uint32_t i = 0; i < slots && i < MOST_CHILDREN; i++) {
        uint32_t child = effect_of(ctx, pool, mem_read32(ctx, handles + 4 * i));
        if (child) paint_effect(ctx, pool, child, gradient, depth + 1);
    }
}
/* As bright as the game has it: its own colours can fade a particle. One can be drawn again before the game gave it a new colour, so
 * what was painted is kept: read back it would get darker each time. */
enum { MOST_KEPT = 1024 };
static struct { uint32_t particle; uint32_t painted[CHANNELS]; float bright; } kept[MOST_KEPT];
static void paint_particles(Context *ctx, uint32_t effect, const struct gradient *gradient) {
    uint32_t list = mem_read32(ctx, effect + EFFECT_PARTICLES), room = mem_read32(ctx, effect + EFFECT_PARTICLE_ROOM);
    for (uint32_t i = 0; list && i < room && i < MOST_PARTICLES; i++) {
        uint32_t particle = list + i * PARTICLE_SIZE, slot = particle / PARTICLE_SIZE % MOST_KEPT;
        float colour[CHANNELS], bright = 0.0f;
        int is_painted = kept[slot].particle == particle;
        if (!mem_read8(ctx, particle)) continue; /* not in use */
        for (int j = 0; j < CHANNELS; j++) {
            float value = read_float(ctx, particle + PARTICLE_COLOUR + 4 * j);
            if (value > bright) bright = value;
            is_painted = is_painted && mem_read32(ctx, particle + PARTICLE_COLOUR + 4 * j) == kept[slot].painted[j];
        }
        if (is_painted) bright = kept[slot].bright;
        running_colour(gradient, i, colour);
        for (int j = 0; j < CHANNELS; j++) colour[j] *= bright;
        write_channels(ctx, particle + PARTICLE_COLOUR, colour);
        kept[slot].particle = particle;
        kept[slot].bright = bright;
        memcpy(kept[slot].painted, colour, sizeof kept[slot].painted);
    }
}
/* 0x55FF54(effect) draws its particles, whatever their kind (0x5644EC, 0x5661B0, 0x566D20) */
RECOMP_OVERRIDE(0x0055FF54) {
    for (int i = 0; i < painted_count; i++) if (painted[i].effect == ctx->r[0]) paint_particles(ctx, ctx->r[0], painted[i].gradient);
    TAIL_CALL(RECOMP_ORIGINAL(0x0055FF54));
}
static void paint_body(Context *ctx, uint32_t actor, const float colour[CHANNELS]) {
    uint32_t model = mem_read32(ctx, actor + ACTOR_MODEL), shining = mem_read32(ctx, SHINE_MATERIAL);
    if (mem_read16(ctx, actor + ACTOR_MODEL_KIND) != IS_CHARACTER || !model || !shining) return;
    uint32_t parts = mem_read32(ctx, model + MODEL_PARTS), list = mem_read32(ctx, model + MODEL_PART_LIST);
    for (uint32_t i = 0; list && i < parts && i < MOST_PARTS; i++) {
        uint32_t part = mem_read32(ctx, list + 4 * i);
        if (!part) continue;
        uint32_t materials = mem_read32(ctx, part + PART_MATERIALS), at = mem_read32(ctx, part + PART_MATERIAL_LIST);
        for (uint32_t j = 0; at && j < materials && j < MOST_MATERIALS; j++, at += MATERIAL_SIZE)
            if (mem_read32(ctx, at) == shining) write_channels(ctx, at + MATERIAL_COLOUR, colour);
    }
}
RECOMP_OVERRIDE(0x0055E2D0) {
    uint32_t pool = ctx->r[0];
    if (!form_count) TAIL_CALL(RECOMP_ORIGINAL(0x0055E2D0));
    frame++;
    painted_count = 0;
    for (int i = 0; i < MOST_RUNNING; i++) {
        uint32_t actor = running[i];
        if (!actor) continue;
        const struct form *form = form_of(ctx, actor);
        uint32_t aura = mem_read32(ctx, actor + ACTOR_AURA), effect = effect_of(ctx, pool, aura);
        if (!form || !form->running || !aura) { /* over, or the battle is */
            running[i] = 0;
            continue;
        }
        const struct gradient *gradient = &form->gradient;
        if (effect && gradient->aura) paint_effect(ctx, pool, effect, gradient, 0);
        if (effect && painted_count && logged_aura != aura) {
            logged_aura = aura;
            LOG("running colours: effect %08X, %d painted\n", effect, painted_count);
            for (int j = 0; j < painted_count; j++)
                LOG("  %08X has room for %u particles\n", painted[j].effect, mem_read32(ctx, painted[j].effect + EFFECT_PARTICLE_ROOM));
        }
        if (gradient->body > 0) { /* mixed with white: the shine is multiplied with the hair's and the clothes' colours */
            float shine[CHANNELS];
            running_colour(gradient, 0, shine);
            for (int j = 0; j < CHANNELS; j++) shine[j] = 1.0f - (1.0f - shine[j]) * (float)gradient->body / 100.0f;
            paint_body(ctx, actor, shine);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0055E2D0));
}

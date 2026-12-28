/* Mod: transformations that mods add (a mod.json item "transformation", loader/battle.rs).
 *
 * How the game does Super Saiyan: a move gives its user a status effect, one of six, and the "level" of that effect (0 Super Saiyan
 * .. 5 SSGSS) picks nothing but the boost. Hair (0x40B510) and aura (0x479208) are the same for all six, and only characters who
 * learned the move have it. The loader turns the four levels the game never uses into the forms of mods: their move, texts, Ki,
 * boost and turns are rows of the game's tables. This file does what is no table:
 *   - gives the move to its characters when a battle starts, the way the game gives Fusion to two who can fuse
 *   - hair, eyes and aura of the form instead of Super Saiyan's
 *   - "rainbow": colours that change every frame
 *
 * The loader says which forms there are in FUSIONS_FORMS (form_text in loader/battle.rs), read again at every battle's start: the
 * player can start another game with other mods in the same program. Without it nothing here does anything.
 * FUSIONS_OVERRIDE=original keeps the mod out, FUSIONS_FORMS_LOG=1 writes up to 200 lines of what it does to stderr.
 * All addresses are v2.2.0's. Notes: transformations.md. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 200 };
/* same as in loader/battle.rs */
enum { MOST_FORMS = 4, MOST_LEARNERS = 32 };

/* a fighter in a battle */
enum {
    ACTOR_MODEL_KIND = 0x146,   /* u16, IS_CHARACTER when ACTOR_MODEL is one (0x42EFB0) */
    ACTOR_MODEL = 0x148,
    ACTOR_LEVEL = 0x180,        /* the transformation's level, -1 none (set in 0x4DEBA4, back in 0x4B2274) */
    ACTOR_DRAW_INDEX = 0xB90,   /* which of its draw structs is used (0x591994) */
    ACTOR_AURA = 0xDF0,         /* handle of the aura's effect, 0 none (0x42EA94) */
    ACTOR_LOOKS = 0xE14,        /* what 0x42F640 passes to 0x40B510 */
    ACTOR_MOVES = 0x2FE8,       /* how many moves its list has (0x476198) */
    ACTOR_CHARACTER = 0x3BD4,
    ACTOR_ID = 0x3BF8
};
enum { IS_CHARACTER = 0x202 };
enum { DRAW_FIRST = 0x2F0, DRAW_SIZE = 0x2E0, DRAW_SHINE = 0xB0, DRAW_AURA = 0xBC }; /* 3 floats each, from the look's +E0 and +EC */
/* a character: its level is in the record at +0x18, its battle moves are counted at +0xD7. Both lists of moves have room for 7 */
enum { CHARACTER_RECORD = 0x18, RECORD_LEVEL = 0x10, CHARACTER_MOVES = 0xD7, MOST_MOVES = 7 };
/* of the object at ACTOR_LOOKS: the look's hair and colours (its copy of the look is at +0x324) */
enum { LOOKS_HAIR_COLOUR = 0x35C, LOOKS_HAIR_COLOUR_2 = 0x368, LOOKS_EYES = 0x3F8, LOOKS_HAIR = 0x428 };

enum { GIVE_EQUIPPED = 0x0040C83C, GIVE_LISTED = 0x00476198 }; /* (character, move, 1), (fighter, move, 0): as 0x4810B8 for Fusion */

#ifdef FUSIONS_CONSOLE
static int fusions_form_shared(Context *ctx, int level) { (void)ctx, (void)level; return 1; }
#else
int fusions_form_shared(Context *ctx, int level); /* mods/shared_content: has everyone in the room this one? */
#endif

/* ---- the forms ---- */
enum { KEEP = -1 }; /* a colour that stays the character's own */
enum hair { HAIR_OWN, HAIR_SUPER, HAIR_PART };
struct form {
    int level;
    uint32_t move;
    enum hair hair;
    uint32_t part;                          /* HAIR_PART: a part_vhair id */
    int hair_colour, hair_colour_2, eyes;   /* RRGGBB or KEEP */
    int aura, shine;                        /* RRGGBB: the particles, the light on the body */
    int rainbow;
    int learners;
    struct { uint32_t id, level; } who[MOST_LEARNERS];
};
static struct form forms[MOST_FORMS];
static int form_count;
static char known_text[MOST_FORMS * (MOST_LEARNERS * 20 + 80)];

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

/* level,move,hair,hair's colour,its second,eyes,aura,shine,rainbow:character@level,... ; 0 when it isn't one */
static int read_form(const char *text, struct form *form) {
    char hair[12], colour[3][8];
    unsigned move, aura, shine;
    int length = 0;
    memset(form, 0, sizeof *form);
    if (sscanf(text, "%d,%x,%11[^,],%7[^,],%7[^,],%7[^,],%x,%x,%d:%n", &form->level, &move, hair, colour[0], colour[1], colour[2],
               &aura, &shine, &form->rainbow, &length) != 9 || !length)
        return 0;
    form->move = move;
    form->aura = (int)aura;
    form->shine = (int)shine;
    form->hair = !strcmp(hair, "own") ? HAIR_OWN : !strcmp(hair, "super") ? HAIR_SUPER : HAIR_PART;
    if (form->hair == HAIR_PART) form->part = strtoul(hair, NULL, 16);
    form->hair_colour = colour_of(colour[0]);
    form->hair_colour_2 = colour_of(colour[1]);
    form->eyes = colour_of(colour[2]);
    for (text += length; form->learners < MOST_LEARNERS;) {
        unsigned id, level;
        if (sscanf(text, "%x@%u%n", &id, &level, &length) != 2) break;
        form->who[form->learners].id = id;
        form->who[form->learners++].level = level;
        text += length;
        if (*text++ != ',') break;
    }
    return form->learners > 0;
}
static void read_forms(void) {
    const char *text = getenv("FUSIONS_FORMS");
    if (!text || !enabled()) text = "";
    if (!strncmp(text, known_text, sizeof known_text - 1)) return;
    strncpy(known_text, text, sizeof known_text - 1);
    form_count = 0;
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

/* the fighters with a rainbow; an aura that starts again brings one back that was lost (a loaded state) */
enum { MOST_RAINBOWS = 8 };
static uint32_t rainbows[MOST_RAINBOWS];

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
/* does the fighter have this form, and is there room for its move? */
static int has_form(Context *ctx, uint32_t actor, const struct form *form) {
    if (!fusions_form_shared(ctx, form->level)) return 0;
    uint32_t id = mem_read32(ctx, actor + ACTOR_ID), character = mem_read32(ctx, actor + ACTOR_CHARACTER);
    if (!character) return 0;
    uint32_t record = mem_read32(ctx, character + CHARACTER_RECORD), level = record ? mem_read32(ctx, record + RECORD_LEVEL) : 0;
    for (int i = 0; i < form->learners; i++) {
        if (form->who[i].id != id || level < form->who[i].level) continue;
        int room = mem_read32(ctx, actor + ACTOR_MOVES) < MOST_MOVES && mem_read8(ctx, character + CHARACTER_MOVES) < MOST_MOVES;
        LOG("character %X, level %u: %s move %08X\n", id, level, room ? "gets" : "has no room for", form->move);
        return room;
    }
    return 0;
}
static uint32_t go_on(Context *ctx) {
    for (;;) {
        uint32_t sp = ctx->r[13], step = mem_read32(ctx, sp + FRAME_STEP), actor = mem_read32(ctx, sp + FRAME_ACTOR);
        /* two steps a form: the even one asks */
        while (step < 2u * form_count && !(step & 1) && !has_form(ctx, actor, &forms[step / 2])) step += 2;
        mem_write32(ctx, sp + FRAME_STEP, step + 1);
        if (step >= 2u * form_count) {
            ctx->r[0] = actor;
            ctx->r[14] = mem_read32(ctx, sp + FRAME_RETURN);
            ctx->r[13] = sp + FRAME_SIZE;
            mem_write32(ctx, sp + FRAME_MAGIC, 0);
            ctx->r[15] = BACK;
            TAIL_CALL(RECOMP_ORIGINAL(0x0042ECA8));
        }
        ctx->r[0] = step & 1 ? actor : mem_read32(ctx, actor + ACTOR_CHARACTER);
        ctx->r[1] = forms[step / 2].move;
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
    memset(rainbows, 0, sizeof rainbows);
    if (!form_count) TAIL_CALL(RECOMP_ORIGINAL(0x0042ECA8));
    uint32_t entry = ctx->r[13], sp = entry - FRAME_SIZE;
    mem_write32(ctx, sp + FRAME_MAGIC, MAGIC);
    mem_write32(ctx, sp + FRAME_ENTRY, entry);
    mem_write32(ctx, sp + FRAME_RETURN, ctx->r[14]);
    mem_write32(ctx, sp + FRAME_ACTOR, ctx->r[0]);
    mem_write32(ctx, sp + FRAME_STEP, 0);
    ctx->r[13] = sp;
    return go_on(ctx);
}

/* ---- hair and eyes ----
 * 0x40B510 makes a look's model. With a level of 0 or more it takes the hair's Super Saiyan hair and writes gold and green over the
 * colours of the look; with -1 it takes the look as it is, so the form's own go into the look. The game loads the character's look
 * again when a transformation ends. */
#define FROM_BATTLE 0x0042F6A8u /* 0x42F640, the only caller with a fighter's level */
enum { STACK_LEVEL = 0x0C };
RECOMP_OVERRIDE(0x0040B510) {
    uint32_t looks = ctx->r[0], level = ctx->r[13] + STACK_LEVEL;
    if (!form_count || ctx->r[14] != FROM_BATTLE) TAIL_CALL(RECOMP_ORIGINAL(0x0040B510));
    const struct form *form = form_of_level((int32_t)mem_read32(ctx, level));
    if (form && form->hair != HAIR_SUPER) {
        LOG("hair of level %d: was %08X, part %08X\n", form->level, mem_read32(ctx, looks + LOOKS_HAIR), form->part);
        if (form->hair == HAIR_PART) mem_write32(ctx, looks + LOOKS_HAIR, form->part);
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
RECOMP_OVERRIDE(0x00479208) {
    uint32_t actor = ctx->r[0];
    const struct form *form = form_count ? form_of(ctx, actor) : NULL;
    if (form) {
        uint32_t draw = actor + mem_read32(ctx, actor + ACTOR_DRAW_INDEX) * DRAW_SIZE + DRAW_FIRST;
        ctx->r[1] = KIND_TRANSFORMED;
        write_colour(ctx, draw + DRAW_SHINE, form->shine);
        write_colour(ctx, draw + DRAW_AURA, form->aura);
        LOG("aura of level %d for %X\n", form->level, mem_read32(ctx, actor + ACTOR_ID));
        if (form->rainbow) {
            int at = 0;
            for (int i = 0; i < MOST_RAINBOWS; i++) if (rainbows[i] == actor || (!rainbows[i] && rainbows[at] && rainbows[at] != actor)) at = i;
            rainbows[at] = actor;
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00479208));
}

/* ---- the rainbow ----
 * Every frame, before the game's step of all effects (0x55E2D0, its argument is the pool), the light on the body gets its colour
 * where 0x42EFB0 put it, and the aura's effects are looked up. Their particles are painted when they are drawn. */
enum { POOL_ENTRIES = 0xE04, POOL_COUNT = 0xE08, ENTRY_SIZE = 0x218, ENTRY_HANDLE = 0x0C, ENTRY_EFFECT = 0x18 };
enum { EFFECT_FLAGS = 0x0C, HAS_COLOUR = 0x20000000, EFFECT_COLOUR = 0x1F0, EFFECT_CHILDREN = 0x1C0, EFFECT_HANDLES = 0x1C4 };
/* an effect's particles are a ring of records: in use, running number, colour */
enum { EFFECT_PARTICLES = 0x190, EFFECT_PARTICLE_ROOM = 0x194, PARTICLE_SIZE = 0xA8, PARTICLE_NUMBER = 4, PARTICLE_COLOUR = 0x80, MOST_PARTICLES = 256 };
enum { MOST_CHILDREN = 64, MOST_DEPTH = 4 };
enum { MODEL_PARTS = 0x554, MODEL_PART_LIST = 0x55C, PART_MATERIALS = 0x3C, PART_MATERIAL_LIST = 0x40, MATERIAL_SIZE = 0x98, MATERIAL_COLOUR = 0x1C };
enum { MOST_PARTS = 64, MOST_MATERIALS = 64 };
#define SHINE_MATERIAL 0x006FC164u /* the id of "CellRimBlendByTexAlphaColorShade", what 0x42EFB0 gives the shining materials */
enum { TURN = 90 };                 /* frames for all colours */
enum { HUE_STEP = 8 };             /* of TURN, how much further each particle is */

static unsigned frame;
static uint32_t logged_aura; /* the log has each aura once */

/* hue 0..1, white 0..1: how much of it is white */
static void rainbow_colour(float hue, float white, float out[CHANNELS]) {
    for (int i = 0; i < CHANNELS; i++) {
        float place = hue * 6.0f + (i == 0 ? 0.0f : i == 1 ? 4.0f : 2.0f); /* red, green and blue peak a third apart */
        while (place >= 6.0f) place -= 6.0f;
        float away = place > 3.0f ? 6.0f - place : place, value = 2.0f - away;
        value = value < 0.0f ? 0.0f : value > 1.0f ? 1.0f : value;
        out[i] = white + (1.0f - white) * value;
    }
}
static uint32_t effect_of(Context *ctx, uint32_t pool, uint32_t handle) {
    uint32_t entry = mem_read32(ctx, pool + POOL_ENTRIES) + (mem_read32(ctx, pool + POOL_COUNT) - 1 & handle) * ENTRY_SIZE;
    return handle && mem_read32(ctx, entry + ENTRY_HANDLE) == handle ? entry + ENTRY_EFFECT : 0;
}
/* the effect and its parts: in the aura's own colour, which is multiplied with that of every particle, and noted for paint_particles */
enum { MOST_PAINTED = 64 };
static uint32_t painted[MOST_PAINTED];
static int painted_count;
static void paint_effect(Context *ctx, uint32_t pool, uint32_t effect, const float base[CHANNELS], int depth) {
    uint32_t slots = mem_read32(ctx, effect + EFFECT_CHILDREN), handles = mem_read32(ctx, effect + EFFECT_HANDLES);
    write_channels(ctx, effect + EFFECT_COLOUR, base);
    write_float(ctx, effect + EFFECT_COLOUR + 4 * CHANNELS, 1.0f);
    mem_write32(ctx, effect + EFFECT_FLAGS, mem_read32(ctx, effect + EFFECT_FLAGS) | HAS_COLOUR);
    if (painted_count < MOST_PAINTED) painted[painted_count++] = effect;
    if (depth >= MOST_DEPTH || !handles) return;
    for (uint32_t i = 0; i < slots && i < MOST_CHILDREN; i++) {
        uint32_t child = effect_of(ctx, pool, mem_read32(ctx, handles + 4 * i));
        if (child) paint_effect(ctx, pool, child, base, depth + 1);
    }
}
/* A particle is a whole ring of flames, a few of them lie over each other. One stays white, the next has a strong colour, not far
 * from that of the one after it: with more different ones the layers would mix to grey. As bright as the game has it: its own colours can fade a particle, and a
 * painted one that is painted again must not get darker (the brightest channel of rainbow_colour is always 1). */
static void paint_particles(Context *ctx, uint32_t effect) {
    uint32_t list = mem_read32(ctx, effect + EFFECT_PARTICLES), room = mem_read32(ctx, effect + EFFECT_PARTICLE_ROOM);
    for (uint32_t i = 0; list && i < room && i < MOST_PARTICLES; i++) {
        uint32_t particle = list + i * PARTICLE_SIZE;
        float colour[CHANNELS], bright = 0.0f, hue = (float)((mem_read32(ctx, particle + PARTICLE_NUMBER) * HUE_STEP + frame) % TURN) / TURN;
        if (!mem_read8(ctx, particle) || !(mem_read32(ctx, particle + PARTICLE_NUMBER) & 1)) continue; /* not in use, or a white one */
        for (int j = 0; j < CHANNELS; j++) {
            float value = read_float(ctx, particle + PARTICLE_COLOUR + 4 * j);
            if (value > bright) bright = value;
        }
        rainbow_colour(hue, 0.0f, colour);
        for (int j = 0; j < CHANNELS; j++) colour[j] *= bright;
        write_channels(ctx, particle + PARTICLE_COLOUR, colour);
    }
}
/* 0x55FF54(effect) draws its particles, whatever their kind (0x5644EC, 0x5661B0, 0x566D20) */
RECOMP_OVERRIDE(0x0055FF54) {
    for (int i = 0; i < painted_count; i++) if (painted[i] == ctx->r[0]) paint_particles(ctx, ctx->r[0]);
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
    for (int i = 0; i < MOST_RAINBOWS; i++) {
        uint32_t actor = rainbows[i];
        if (!actor) continue;
        const struct form *form = form_of(ctx, actor);
        uint32_t aura = mem_read32(ctx, actor + ACTOR_AURA), effect = effect_of(ctx, pool, aura);
        if (!form || !form->rainbow || !aura) { /* over, or the battle is */
            rainbows[i] = 0;
            continue;
        }
        float hue = (float)(frame % TURN) / TURN, base[CHANNELS], shine[CHANNELS];
        to_channels(form->aura, base);
        rainbow_colour(hue, 0.7f, shine); /* mostly white: it lies over the hair's colours too */
        if (effect) {
            paint_effect(ctx, pool, effect, base, 0);
        }
        if (effect && painted_count && logged_aura != aura) {
            logged_aura = aura;
            LOG("rainbow: effect %08X, %d painted\n", effect, painted_count);
            for (int j = 0; j < painted_count; j++)
                LOG("  %08X has room for %u particles\n", painted[j], mem_read32(ctx, painted[j] + EFFECT_PARTICLE_ROOM));
        }
        paint_body(ctx, actor, shine);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0055E2D0));
}

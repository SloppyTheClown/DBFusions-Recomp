/* Mod: skip cutscenes. Start during a dialogue or an animated scene makes the port ask "Skip cutscene?" (fix_zakuro.py has
 * that part); this file tells it when one is on and skips it. Addresses and field offsets are v2.2.0's:
 * README.md says where each was found.
 *
 * Two functions of the game run once a frame while a cutscene is on, and both get a few lines in front of them:
 *   0x37A028  update of the dialogue object (every conversation, story or not)
 *   0x499828  update of the special scene manager (story animations, but battle attacks too)
 * Nothing is cut out of the game: dialogue is moved to its last line, and the scene manager is told what the game's own skip
 * of battle attacks tells it, so the retail code ends both with its own fades and callbacks.
 *
 *   FUSIONS_OVERRIDE=original    the mod stays out of the way
 *   FUSIONS_SKIP_CUTSCENES=auto  skips everything without asking, for tests without a window
 *   FUSIONS_SKIP_CUTSCENES=<n>   the same from the n-th update of a cutscene on, to test a skip in the middle of one
 *   FUSIONS_SKIP_YES=<n>         one yes, as from a player, at the first question from the n-th drawn picture on (a list: 100,900)
 *   FUSIONS_SKIP_LOG=1           what it saw and did, on stderr, LOG_LIMIT lines at most */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

/* skip_notifications.c: the port has one question to ask, both mods go through the two functions it calls here */
int fusions_notifications_frame(void);
void fusions_notifications_skip(void);

enum { LOG_LIMIT = 400 };
/* shown frames a cutscene counts as on after its last update; the game updates at 30 a second and drops some */
enum { ON_FRAMES = 8 };
/* ---- the dialogue object, constructor 0x37A7E8 ---- */
enum {
    DIALOGUE_PARAMETERS = 0x24,     /* pointer to the caller's block */
    PARAMETERS_LINE_CALLBACK = 0x20,
    DIALOGUE_LINE_COUNT = 0x100,
    DIALOGUE_LINES = 0x104,
    LINE_SIZE = 0x60,
    LINE_COMMAND = 0x3C,            /* u16; 4 to 10 fade the screen out or in around the line */
    COMMAND_FIRST_FADE = 4,
    COMMAND_LAST_FADE = 10,
    LINE_SCENE = 0x3E,              /* text, the special scene that this line plays ("evn_fs_0000"), empty for almost all */
    DIALOGUE_HAS_CHOICES = 0x1918,  /* the event ends in a question */
    DIALOGUE_WINDOW_STATE = 0x273C, /* 1: the line is fully shown, or the choices are */
    DIALOGUE_WINDOW_REQUEST = 0x273E,
    WINDOW_IDLE = 1,
    /* the line on the screen, a copy of its LINE_SIZE bytes in the window (0x3F5AE0 makes it) */
    SHOWN_LINE = 0x2740,
    LINE_KIND = 0x00,               /* whose bubble opens: 1 left, 2 right. 0 none; 3 none and it goes on by itself once both characters
                                     * have done what they do, 4 the same at once */
    KIND_NO_BUBBLE = 0,
    LINE_SPEAKER = 0x1C,            /* whose name is on the bubble, -1: nobody's. 0x3F74D4 changes the name when it differs from the line before */
    LINE_TEXT = 0x20,               /* 0x38991C fills both in */
    DIALOGUE_PRESSED = 0x6D30,      /* the player pressed a button, or the line goes on by itself */
    DIALOGUE_LINE = 0x6DF4,
    DIALOGUE_STATE = 0x6DF8,
    STATE_PLAY_LINE = 3,
    STATE_WAIT_FOR_PLAYER = 4,
};

/* ---- the special scene manager ---- */
enum {
    SCENE_ENDED = 0x2C0,
    SCENE_ENDED_TOO = 0x2C1,
    SCENE_LENGTH = 0x2C4,
    SCENE_TIME = 0x2C8,
    SCENE_PHASE = 0x2D4,            /* 0x499828 animates from 2 on, before it's loading */
    SCENE_PHASE_ANIMATED = 2,
    SCENE_PHASE_PLAYING = 3,        /* the only one 0x499828 starts an exit fade from; a skip in 2 would wait for it forever */
    SCENE_STOPPED = 0x3B1,
    SCENE_EXIT_FADE = 0x3B8,
    SCENE_EXIT_FADE_TIME = 0x3BC,
    SCENE_CALLBACK = 0x4468,
    SCENE_ENTRY_SIZE = 0x228,
    SCENE_ENTRY_FILE = 0x4474,      /* name of the first entry's file */
    SCENE_ENTRY_COUNT = 0x80D8,
    SCENE_LAST_EXIT_FADE = 0x442C,  /* + count * SCENE_ENTRY_SIZE, so the last entry's */
    SCENE_LAST_EXIT_FADE_TIME = 0x4430,
    SCENE_EVENT = 0x81C8,
    SCENE_EVENT_COUNT = 0x81CC,
    SCENE_RUNNING = 0x9501,
    STORY_CALLBACK = 0x481EB0,      /* what 0x480FAC, the start of story scenes, has called at the end */
};

static struct {
    int dialogue_on;    /* frames left in which a dialogue counts as on */
    int scene_on;       /* the same for a scene */
    /* What the player said yes to: the conversation or the scene that was on, never what comes after it. The next one asks again.
     * (Until 2026-12-23 one yes went on through everything that followed within 15 seconds: a user lost scenes they had not asked to skip.) */
    int skip_dialogue, skip_scene;
    int until_auto;     /* tests only: updates left before everything gets skipped */
    unsigned lines;
} skip;

enum { OFF, ASK, ALWAYS };
int fusions_feature_off(const char *name); /* mods/features */
int fusions_battle_on(Context *ctx);       /* mods/battle_speed */
static int mode(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE"), *wanted = getenv("FUSIONS_SKIP_CUTSCENES");
        known = code && !strcmp(code, "original") ? OFF : wanted ? ALWAYS : ASK;
        skip.until_auto = wanted ? atoi(wanted) : 0; /* 0 for "auto" */
    }
    return fusions_feature_off("skip_cutscenes") ? OFF : known;
}

#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_SKIP_LOG") != 0; \
    if (wanted && skip.lines < LOG_LIMIT) { skip.lines++; fprintf(stderr, "skip: " __VA_ARGS__); fflush(stderr); } \
} while (0)

/* what the port asks about, src/main.rs has the texts */
enum { ASK_NOTHING, ASK_CUTSCENE, ASK_NOTIFICATIONS };
static int asked;

/* called by the port once a shown frame, pressed is whether the player holds anything: is there something to ask about */
int fusions_cutscene_frame(int pressed) {
    (void)pressed;
    if (fusions_notifications_frame()) return asked = ASK_NOTIFICATIONS;
    asked = ASK_CUTSCENE;
    if (skip.dialogue_on > 0) skip.dialogue_on--;
    else skip.skip_dialogue = 0;
    if (skip.scene_on > 0) skip.scene_on--;
    else skip.skip_scene = 0;
    int left = (skip.dialogue_on > 0 && !skip.skip_dialogue) || (skip.scene_on > 0 && !skip.skip_scene);
    return left ? ASK_CUTSCENE : ASK_NOTHING;
}

/* called by the port when the player said yes */
void fusions_cutscene_skip(void) {
    if (asked == ASK_NOTIFICATIONS) {
        fusions_notifications_skip();
        return;
    }
    skip.skip_scene = skip.scene_on > 0;
    skip.skip_dialogue = skip.dialogue_on > 0 && !skip.skip_scene; /* a scene in a conversation: only the scene */
    LOG("asked to, dialogue %d scene %d\n", skip.skip_dialogue, skip.skip_scene);
}

/* Without a window nobody calls the two above. For tests one_screen.c calls this for each drawn picture, which stays for 2 frames. */
void fusions_cutscene_test_picture(void) {
    static const char *next;
    static int known, picture;
    if (!known) { known = 1; next = getenv("FUSIONS_SKIP_YES"); }
    if (!next) return;
    picture++;
    fusions_cutscene_frame(0);
    static int last_answer;
    int answer = fusions_cutscene_frame(0);
    if (answer != last_answer) LOG("picture %d: %s\n", picture, answer ? "there is something to ask" : "nothing to ask");
    last_answer = answer;
    if (answer != ASK_NOTHING && *next && picture >= atoi(next)) {
        fusions_cutscene_skip();
        while (*next && *next != ',') next++;
        if (*next) next++;
    }
}

static int skipping(int this_one) {
    if (mode() == ALWAYS) {
        if (skip.until_auto > 0) skip.until_auto--;
        return skip.until_auto == 0;
    }
    return this_one;
}

static int plays_scene(Context *ctx, uint32_t dialogue, uint32_t line) {
    return mem_read8(ctx, dialogue + DIALOGUE_LINES + line * LINE_SIZE + LINE_SCENE) != 0;
}

/* the next line from first on that has to be played all the same, the line count when none has */
static uint32_t next_needed_line(Context *ctx, uint32_t dialogue, uint32_t first, uint32_t count) {
    uint32_t parameters = mem_read32(ctx, dialogue + DIALOGUE_PARAMETERS);
    /* whoever started it wants to hear of each line */
    if (parameters && mem_read32(ctx, parameters + PARAMETERS_LINE_CALLBACK)) return first;
    for (uint32_t line = first; line < count; line++) {
        uint32_t command = mem_read16(ctx, dialogue + DIALOGUE_LINES + line * LINE_SIZE + LINE_COMMAND);
        /* it plays a scene, Gohan's and Trunks' fusion in Hercule City: that is seen, and can be skipped by itself (user, 2026-12-29) */
        if (plays_scene(ctx, dialogue, line)) return line;
        /* a screen faded out has to come back */
        if (command >= COMMAND_FIRST_FADE && command <= COMMAND_LAST_FADE) return line;
        /* the question the choices belong to */
        if (line + 1 == count && mem_read8(ctx, dialogue + DIALOGUE_HAS_CHOICES)) return line;
    }
    return count;
}

void fusions_one_screen_waits(Context *ctx); /* mods/one_screen: shows the star */

/* A line can have no bubble: only a figure moves, or nothing is there but the background, and the console waits for a button with a turning star on
 * its bottom screen (Gohan's quest in Hercule City, user, 2026-12-26). One Screen shows that star. The player still presses the button for every line:
 * on 2026-12-26 such lines went on by themselves for a day, and the test for them took the speaker (LINE_SPEAKER) for the text, so everything said by
 * somebody without a name went on after half a second (user: "I do not want that"). Nothing goes on by itself here any more. */
static void show_waiting_star(Context *ctx, uint32_t dialogue) {
    enum { REST = 15 };             /* updates, half a second: not between two lines */
    static uint32_t last_line;
    static int rested;
    uint32_t line = mem_read32(ctx, dialogue + DIALOGUE_LINE), kind = mem_read8(ctx, dialogue + SHOWN_LINE + LINE_KIND);
    if (mem_read8(ctx, dialogue + DIALOGUE_STATE) != STATE_WAIT_FOR_PLAYER || line >= mem_read32(ctx, dialogue + DIALOGUE_LINE_COUNT)
        || mem_read8(ctx, dialogue + DIALOGUE_WINDOW_STATE) != WINDOW_IDLE || mem_read8(ctx, dialogue + DIALOGUE_WINDOW_REQUEST)
        || last_line != line) {
        last_line = line;
        rested = 0;
        return;
    }
    if (rested <= REST) {
        if (!rested++) LOG("line %u waits: kind %u speaker %d text %08X command %u\n", line, kind, (int)mem_read32(ctx, dialogue + SHOWN_LINE + LINE_SPEAKER),
            mem_read32(ctx, dialogue + SHOWN_LINE + LINE_TEXT), mem_read16(ctx, dialogue + SHOWN_LINE + LINE_COMMAND));
        return;
    }
    /* a bubble has a star of its own, and lines of kind 3 and 4 wait for nobody */
    if (kind == KIND_NO_BUBBLE && !mem_read8(ctx, dialogue + DIALOGUE_PRESSED)) fusions_one_screen_waits(ctx);
}

void fusions_one_screen_choices(Context *ctx, uint32_t dialogue), fusions_one_screen_busy(void); /* mods/one_screen */

RECOMP_OVERRIDE(0x0037A028) {
    uint32_t dialogue = ctx->r[0];
    uint32_t now = mem_read8(ctx, dialogue + DIALOGUE_STATE);
    show_waiting_star(ctx, dialogue);
    if (now && now <= STATE_WAIT_FOR_PLAYER) fusions_one_screen_busy();
    if (mem_read8(ctx, dialogue + DIALOGUE_STATE) == STATE_WAIT_FOR_PLAYER
        && mem_read32(ctx, dialogue + DIALOGUE_LINE) >= mem_read32(ctx, dialogue + DIALOGUE_LINE_COUNT)) fusions_one_screen_choices(ctx, dialogue);
    if (mode() != OFF) {
        uint32_t state = mem_read8(ctx, dialogue + DIALOGUE_STATE);
        uint32_t line = mem_read32(ctx, dialogue + DIALOGUE_LINE), count = mem_read32(ctx, dialogue + DIALOGUE_LINE_COUNT);
        int choices = state == STATE_WAIT_FOR_PLAYER && line >= count;
        if (state && state <= STATE_WAIT_FOR_PLAYER) {
            if (choices) skip.skip_dialogue = 0; /* what comes behind the answer asks again */
            else if (!fusions_battle_on(ctx)) skip.dialogue_on = ON_FRAMES; /* there holding START makes everything faster instead */
            if (skipping(skip.skip_dialogue)) {
                /* with the window closed or a line on its way in, the retail code goes first */
                int idle = mem_read8(ctx, dialogue + DIALOGUE_WINDOW_STATE) == WINDOW_IDLE
                    && !mem_read8(ctx, dialogue + DIALOGUE_WINDOW_REQUEST);
                int waiting = state == STATE_WAIT_FOR_PLAYER && !choices;
                if (idle && (waiting || (state == STATE_PLAY_LINE && line < count))) {
                    uint32_t next = next_needed_line(ctx, dialogue, waiting ? line + 1 : line, count);
                    LOG("dialogue %08X line %u to %u of %u\n", dialogue, line, next, count);
                    mem_write32(ctx, dialogue + DIALOGUE_LINE, next);
                    mem_write8(ctx, dialogue + DIALOGUE_STATE, STATE_PLAY_LINE);
                    /* the yes ends before a scene: the scene asks again, and so does what is said after it */
                    if (next < count && plays_scene(ctx, dialogue, next)) skip.skip_dialogue = 0;
                }
            }
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0037A028));
}

/* a story scene, not an attack in a battle: those have the game's own skip */
static int is_story_scene(Context *ctx, uint32_t manager, char name[24]) {
    static const char *const story[] = { "snr_", "evn_", "get_", "oth_" };
    uint32_t file = mem_read32(ctx, manager + SCENE_ENTRY_FILE);
    int length = 0;
    /* a name is in the game's static data or its heap, all from 0x100000 up */
    for (uint32_t at = file; file >= 0x100000 && length < 23; at++) {
        char c = (char)mem_read8(ctx, at);
        if (!c) break;
        if (c == '/') { length = 0; continue; }
        name[length++] = c;
    }
    name[length] = 0;
    if (mem_read32(ctx, manager + SCENE_CALLBACK) == STORY_CALLBACK) return 1;
    for (unsigned i = 0; i < sizeof story / sizeof *story; i++)
        if (!strncmp(name, story[i], 4)) return 1;
    return 0;
}

RECOMP_OVERRIDE(0x00499828) {
    uint32_t manager = ctx->r[0];
    if (mem_read8(ctx, manager + SCENE_RUNNING)) fusions_one_screen_busy();
    if (mode() != OFF && mem_read8(ctx, manager + SCENE_RUNNING)) {
        static uint32_t last_phase = ~0u;
        uint32_t phase = mem_read32(ctx, manager + SCENE_PHASE);
        int ended = mem_read8(ctx, manager + SCENE_ENDED);
        char name[24];
        int story = is_story_scene(ctx, manager, name);
        if (phase != last_phase)
            LOG("scene %s story %d phase %u ended %d entries %u callback %08X time %08X of %08X\n", name, story, phase, ended,
                mem_read32(ctx, manager + SCENE_ENTRY_COUNT), mem_read32(ctx, manager + SCENE_CALLBACK),
                mem_read32(ctx, manager + SCENE_TIME), mem_read32(ctx, manager + SCENE_LENGTH));
        last_phase = phase;
        if (story && !ended) {
            if (!fusions_battle_on(ctx)) skip.scene_on = ON_FRAMES;
            if (skipping(skip.skip_scene)) {
                uint32_t last = manager + mem_read32(ctx, manager + SCENE_ENTRY_COUNT) * SCENE_ENTRY_SIZE;
                int fades_out = mem_read8(ctx, last + SCENE_LAST_EXIT_FADE) != 0;
                if (phase == SCENE_PHASE_PLAYING || (phase == SCENE_PHASE_ANIMATED && !fades_out)) {
                    /* what the game's skip of battle attacks, 0x499130, writes */
                    mem_write32(ctx, manager + SCENE_TIME, mem_read32(ctx, manager + SCENE_LENGTH));
                    mem_write8(ctx, manager + SCENE_ENDED, 1);
                    mem_write8(ctx, manager + SCENE_STOPPED, 1);
                    mem_write8(ctx, manager + SCENE_ENDED_TOO, 1);
                    mem_write32(ctx, manager + SCENE_EVENT, mem_read32(ctx, manager + SCENE_EVENT_COUNT));
                    mem_write8(ctx, manager + SCENE_EXIT_FADE, mem_read8(ctx, last + SCENE_LAST_EXIT_FADE));
                    mem_write32(ctx, manager + SCENE_EXIT_FADE_TIME, mem_read32(ctx, last + SCENE_LAST_EXIT_FADE_TIME));
                    skip.skip_scene = 0;
                    LOG("scene %s skipped in phase %u, exit fade %u\n", name, phase, mem_read8(ctx, manager + SCENE_EXIT_FADE));
                }
            }
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00499828));
}

/* Mod: pictures for characters that mods add. The game has one picture file per character (ui/picture/char_icon_<index>.jtex),
 * made once by its developers from the 3D model. It also has the machine for it: the object that photographs the player's own
 * avatar for the menus, and in chara/param/capture_param.bin the camera "char_icon". This lends that machine the look of a new
 * character and writes the photo to a file; the port turns it into the picture file.
 * Addresses are v2.2.0's.
 *
 *   FUSIONS_PICTURES=<folder>    wanted.txt in it has a line per picture: <look CRC, hex> <name>; the photo goes to <name>.rgba.
 *                                Six more numbers change the photo, -1 keeps: size body_class pose second_pose motion gender (struct changes)
 * The port's sharp portraits (loader/portraits.rs) are photos of this kind too: fusions_portrait_want says which one is next.
 *   FUSIONS_OVERRIDE=original    the mod stays out of the way
 *   FUSIONS_PICTURES_LOG=1       what it did, on stderr, LOG_LIMIT lines at most
 *   FUSIONS_PICTURES_HOLD=<n>    game frames the photo of a stance waits (SHOOT_HOLD when not set), for measuring */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

__declspec(dllimport) unsigned long long __stdcall GetTickCount64(void);

enum { LOG_LIMIT = 200, MOST_WANTED = 1024, NAME_SIZE = 64 };

/* ---- the object that takes photos, 0x38B79C runs it every frame ---- */
enum {
    CAPTURE_PICTURE_CACHE = 0x04, /* it's a part of the scene's context, 0x3711A0 makes both */
    CAPTURE_STATE = 0x10,       /* a byte */
    STATE_NEW = 0, STATE_CHOOSE = 1, STATE_LOAD = 2, STATE_SHOOT = 3, STATE_WAIT = 4, STATE_IDLE = 5,
    CAPTURE_WANTED = 0x14,      /* a bit per slot */
    CAPTURE_FINISHED = 0x18,
    CAPTURE_SLOT = 0x1C,
    CAPTURE_PICTURE = 0x20,     /* which of the slot's pictures is next */
    CAPTURE_TEXTURES = 0x24,    /* [slot][picture] */
    SLOTS = 6,
    PICTURES = 4,
    LAST_PICTURE = PICTURES - 1,
    CAPTURE_MODEL = 0x88,
};
/* the scene's context; when its scene closes, 0x370E50 first stops the photo and then frees it all. A look that starts to load in
 * between is loaded into memory that isn't there any more */
enum { CONTEXT_PICTURE_CACHE = 0xF44, CONTEXT_CLOSING = 0x1001 };
/* CRC32 of "char_icon", the camera in capture_param.bin that fits the shipped pictures: 96x160, see-through background */
#define CAMERA 0x15515787u
enum { WIDTH = 96, HEIGHT = 160, PHOTO_SIZE = WIDTH * HEIGHT * 4, TILE_SIZE = 8 * 8 * 2 };
/* a texture object, made by 0x11442C */
enum {
    TEXTURE_PIXELS = 0xB8,
    TEXTURE_FORMAT = 0xBC,      /* as OpenGL numbers them */
    TEXTURE_HEADER = 0xE8,      /* a jIMG header */
    HEADER_SIZE = 8,            /* width, height: u16 each */
};
#define FORMAT_RGBA4 0x8056u
#define JIMG 0x474D496Au
/* (model): unloads it. The game's own way to stop with a photo is this and then idle, 0x38B744; its other half, the queued photo at
 * +0x398, is only there in STATE_WAIT and we stop in STATE_LOAD. The Japanese v1.0.0 doesn't have 0x38B744 */
#define UNLOAD_MODEL 0x003860ECu
/* queues a photo, arguments of 0x407AF4 on the stack: the texture whose alpha cuts the photo to the shape of a menu button
 * (ui/common/button_char01_charalpha01.jtex, 0 for none) and the background's colours, RGBA floats for each corner */
enum { ARGUMENT_MASK = 0x0C, ARGUMENT_BACKGROUND = 0x10, CORNERS = 4, CHANNELS = 4 };
/* the photo's alpha is 1 everywhere, also behind the character, whatever the background's is. So the background gets a colour
 * that no character has, full magenta, and where the photo has it nothing is drawn. The edge is smoothed into
 * it: loader/pictures.rs takes that out again */
static const uint32_t BACKGROUND[CHANNELS] = { 0x3F800000u, 0, 0x3F800000u, 0x3F800000u };
enum { BACKGROUND_PIXEL = 0xF0FF };
/* how long a look may take; one that the game doesn't have never loads */
enum { MOST_FRAMES_LOADING = 600 };

static int enabled(void) {
    static int on = -1;
    if (on < 0) {
        const char *which = getenv("FUSIONS_OVERRIDE");
        on = !(which && !strcmp(which, "original"));
    }
    return on;
}
static int logging(void) {
    static int on = -1;
    if (on < 0) on = getenv("FUSIONS_PICTURES_LOG") != NULL;
    return on;
}
static unsigned log_lines;
#define LOG(...) do { \
    if (logging() && log_lines < LOG_LIMIT) { \
        log_lines++; \
        fprintf(stderr, "pictures: " __VA_ARGS__); \
        fflush(stderr); \
    } \
} while (0)

/* what a wanted line may change in the photo, KEEP: what the look has. The loader's pictures of body builds and poses use them on one
 * plain look (Notes: character-icons.md, "Pose and body in a photo") */
enum { KEEP = -1 };
struct changes {
    int size;       /* model +0x34, the row of the body-size table (look u16 +0x114, put there by 0x38652C) */
    int body_class; /* character object +0x184, look record +9: with gender it picks the stance in motion_change_param.bin */
    int pose;       /* character object +0x170, look record +0xA: the standing pose */
    int second_pose;/* character object +0x174, look record +0xB: changes motion 0x27 */
    int motion;     /* the motion the photo plays instead of 0, the stance */
    int gender;     /* character object +0x16C, look record +8: 0 male, 1 female, the stance's other column */
};

static struct {
    int on, chosen, loading;
    int portrait;        /* for loader/portraits.rs, not from wanted.txt */
    int held;            /* game frames the photo has waited, see shoot_hold */
    int others;          /* steps of other photographers since ours had one */
    uint32_t capture, slot, look;
    char name[NAME_SIZE];
    struct changes changes;
} job;

/* the game takes its photos without motions, standing as the model is made. Pose, body class and motion only show with them */
static struct {
    uint32_t look, finished;
    int sex, build;
} portrait;
/* The port calls these between two frames. The look whose photo is done, whether it came out or not, 0 for none: */
uint32_t fusions_portrait_finished(void) {
    uint32_t finished = portrait.finished;
    portrait.finished = 0;
    return finished;
}
/* and the look to photograph next, 0 for none, the same one until it is done. Zakuro has kept the photo as large as it was drawn when
 * write_photo touched it. Sex and build pick the icon's standing pose, pose 0 of motion 0 in motion_change_param.bin */
void fusions_portrait_want(uint32_t look, int sex, int build) {
    portrait.look = look;
    portrait.sex = sex;
    portrait.build = build;
}

static int moves(const struct changes *changes) {
    return changes->body_class != KEEP || changes->pose != KEEP || changes->second_pose != KEEP || changes->motion != KEEP
        || changes->gender != KEEP;
}

static uint32_t textures(uint32_t capture, uint32_t slot) { return capture + CAPTURE_TEXTURES + slot * PICTURES * 4; }
static int state_of(Context *ctx, uint32_t capture) { return mem_read8(ctx, capture + CAPTURE_STATE); }

/* ---- our texture ----
 * 30 KB plus 488 bytes of the game's main heap. It's freed as soon as the photo is written: the game frees the textures with the
 * object, which is after the next scene has asked for nearly the whole heap in one piece (title -> game, 0x3A523C crashes then). */
static int in_linear_heap(uint32_t at) { return at >= 0x30000000u && at < 0x40000000u; }
static int is_photo(Context *ctx, uint32_t texture) {
    if (!in_linear_heap(texture)) return 0;
    uint32_t header = mem_read32(ctx, texture + TEXTURE_HEADER);
    return in_linear_heap(header) && mem_read32(ctx, header) == JIMG && mem_read32(ctx, header + HEADER_SIZE) == (HEIGHT << 16 | WIDTH)
        && mem_read32(ctx, texture + TEXTURE_FORMAT) == FORMAT_RGBA4;
}
static uint32_t last_texture(uint32_t capture, uint32_t slot) { return textures(capture, slot) + 4 * LAST_PICTURE; }
static int is_free(Context *ctx, uint32_t capture, uint32_t slot) {
    uint32_t used = (mem_read32(ctx, capture + CAPTURE_FINISHED) | mem_read32(ctx, capture + CAPTURE_WANTED)) >> slot & 1;
    for (int i = 0; i < PICTURES; i++) used |= mem_read32(ctx, textures(capture, slot) + 4 * i);
    return !used;
}
/* SLOTS: none. The last ones are used the least, they are for a second created hero */
static uint32_t free_slot(Context *ctx, uint32_t capture) {
    for (uint32_t slot = SLOTS; slot--;)
        if (is_free(ctx, capture, slot)) return slot;
    return SLOTS;
}
/* a photo of ours that is over, written or not. The slot is the game's again and the caller frees the texture; 0: there is none */
static uint32_t take_texture(Context *ctx, uint32_t capture) {
    for (uint32_t slot = 0; slot < SLOTS; slot++) {
        uint32_t texture = mem_read32(ctx, last_texture(capture, slot));
        if (mem_read32(ctx, textures(capture, slot)) || !is_photo(ctx, texture)) continue;
        mem_write32(ctx, last_texture(capture, slot), 0);
        mem_write32(ctx, capture + CAPTURE_FINISHED, mem_read32(ctx, capture + CAPTURE_FINISHED) & ~(1u << slot));
        return texture;
    }
    return 0;
}

static const char *folder(void) {
    const char *path = getenv("FUSIONS_PICTURES");
    return path && *path ? path : NULL;
}

/* once per session each, a photo that fails isn't taken over and over */
static char tried[MOST_WANTED][NAME_SIZE];
static int tried_count;

/* the first wanted picture that has no photo yet. A line: <look CRC, hex> <name> [size body_class pose second_pose motion gender], -1 keeps */
static int next_wanted(uint32_t *look, char name[NAME_SIZE], struct changes *changes) {
    char path[600], line[200];
    const char *in = folder();
    if (!in || tried_count == MOST_WANTED) return 0;
    snprintf(path, sizeof path, "%s/wanted.txt", in);
    FILE *list = fopen(path, "r");
    if (!list) return 0;
    int found = 0;
    while (!found && tried_count < MOST_WANTED && fgets(line, sizeof line, list)) {
        *changes = (struct changes){ KEEP, KEEP, KEEP, KEEP, KEEP, KEEP };
        if (sscanf(line, "%x %63s %d %d %d %d %d %d", look, name, &changes->size, &changes->body_class, &changes->pose,
                   &changes->second_pose, &changes->motion, &changes->gender) < 2)
            continue;
        int known = 0;
        for (int i = 0; i < tried_count && !known; i++) known = !strcmp(tried[i], name);
        if (known) continue;
        strcpy(tried[tried_count++], name);
        snprintf(path, sizeof path, "%s/%s.rgba", in, name);
        FILE *photo = fopen(path, "rb");
        if (photo) fclose(photo);
        else found = 1;
    }
    fclose(list);
    return found;
}

/* the GPU keeps textures in tiles of 8x8, the pixels in a tile in Z order */
static void write_photo(Context *ctx, uint32_t texture) {
    static unsigned char photo[PHOTO_SIZE];
    char path[600], unfinished[610];
    uint32_t pixels = mem_read32(ctx, texture + TEXTURE_PIXELS), seen = 0;
    /* Zakuro leaves what the GPU drew on the host's GPU until the game writes there, a read isn't enough */
    for (uint32_t at = 0; at < WIDTH * HEIGHT * 2; at += TILE_SIZE) mem_write32(ctx, pixels + at, mem_read32(ctx, pixels + at));
    if (job.portrait) {
        LOG("%s: taken\n", job.name);
        return;
    }
    for (uint32_t at = 0; at < WIDTH * HEIGHT; at += 2) {
        uint32_t two = mem_read32(ctx, pixels + 2 * at);
        for (uint32_t n = at; n < at + 2; n++, two >>= 16) {
            uint32_t pixel = (two & 0xFFFF) == BACKGROUND_PIXEL ? 0 : two & 0xFFFF;
            uint32_t tile = n / 64, x = tile % (WIDTH / 8) * 8, y = tile / (WIDTH / 8) * 8;
            for (int bit = 0; bit < 3; bit++) {
                x += (n >> (2 * bit) & 1) << bit;
                y += (n >> (2 * bit + 1) & 1) << bit;
            }
            unsigned char *out = photo + (y * WIDTH + x) * 4;
            for (int channel = 0; channel < 4; channel++) out[channel] = (pixel >> (12 - 4 * channel) & 15) * 17;
            seen |= out[3];
        }
    }
    if (!seen) {
        LOG("%s: the photo is empty\n", job.name);
        return;
    }
    snprintf(path, sizeof path, "%s/%s.rgba", folder(), job.name);
    snprintf(unfinished, sizeof unfinished, "%s.part", path);
    FILE *file = fopen(unfinished, "wb");
    size_t written = file ? fwrite(photo, 1, PHOTO_SIZE, file) : 0;
    if (file && fclose(file)) written = 0;
    if (written != PHOTO_SIZE || rename(unfinished, path)) {
        remove(unfinished);
        LOG("%s: can't write %s\n", job.name, path);
    } else LOG("%s: done\n", job.name);
}

/* the scene closed before the photo was there: it isn't the look's fault, the next scene tries again */
static void interrupted(void) {
    if (!job.on) return;
    job.on = 0;
    if (!job.portrait && tried_count && !strcmp(tried[tried_count - 1], job.name)) tried_count--;
    LOG("%s: stopped\n", job.name);
}

static int closing(Context *ctx, uint32_t capture) {
    return mem_read8(ctx, mem_read32(ctx, capture + CAPTURE_PICTURE_CACHE) - CONTEXT_PICTURE_CACHE + CONTEXT_CLOSING) != 0;
}

/* the tables that a look is put together from. The object at 0x6FC140 (0x41ECE8 gives it) has their addresses: body sizes first, as
 * 0x58CB10 reads them, then the parts, 0x58C398. They load while the first logos show, a model made before reads from address 0 */
static int tables_loaded(Context *ctx) {
    enum { LOOK_TABLES = 0x006FC140, BODY_SIZES = 0x74, FIRST_PARTS = 0x7C, LAST_PARTS = 0xAC, NEXT_TABLE = 8 };
    uint32_t tables = mem_read32(ctx, LOOK_TABLES);
    if (!tables || !mem_read32(ctx, tables + BODY_SIZES)) return 0;
    for (uint32_t table = FIRST_PARTS; table <= LAST_PARTS; table += NEXT_TABLE)
        if (!mem_read32(ctx, tables + table)) return 0;
    return 1;
}

/* The battle's timeline photographs the fighters all the time (0x3F81C8, 0x3F8404), with the same photo queue and motions as ours.
 * With a photo of ours in between, its portraits stayed dark for as long as ours took, and 0x386710 once crashed starting our motion
 * (2026-12-22, saved battle e1). So none in a battle: this points to the battle, 0 outside one (seen in 50 saved scenes) */
#define BATTLE 0x007417DCu
static int in_battle(Context *ctx) { return mem_read32(ctx, BATTLE) != 0; }

/* A portrait's model has motions. While Character Creation opened with a 3D model of its own, moving ours for the photo (0x512978) read
 * bad addresses, and the game could stand still for good: the American one without the update, most starts with One Screen, which seems to
 * change only the timing (2026-12-26; why the motion is bad is not known). So no portrait while a page opens, and one that is under way is given up */
int fusions_menu_page_opens(void); /* mods/one_screen */

/* The photographer that is there while a battle loads, before BATTLE is set, finishes photos that is_photo doesn't know, and the
 * fourth one crashed the game (e1 with FUSIONS_PICTURES_HOLD=0). So one that gave no photo gets no more of ours. 0: none */
static uint32_t gave_no_photo;

static void start(Context *ctx, uint32_t capture) {
    static unsigned long long next_look;
    int state = state_of(ctx, capture);
    if (state > STATE_CHOOSE && state != STATE_IDLE) return;
    if (state == STATE_NEW) gave_no_photo = 0; /* a new one can have the same address */
    if (capture == gave_no_photo) return;
    if (in_battle(ctx) || mem_read32(ctx, capture + CAPTURE_WANTED)) return; /* the game's own come first */
    unsigned long long now = GetTickCount64();
    if (closing(ctx, capture) || !tables_loaded(ctx)) return;
    uint32_t slot = free_slot(ctx, capture);
    if (slot == SLOTS) return;
    int wanted = 0;
    if (now >= next_look && folder()) {
        wanted = next_wanted(&job.look, job.name, &job.changes);
        if (!wanted) next_look = now + 1000;
    }
    job.portrait = !wanted;
    if (!wanted) {
        /* finished: the port hasn't been told yet, it still asks for the last one */
        if (!portrait.look || portrait.finished || fusions_menu_page_opens()) return;
        job.look = portrait.look;
        job.changes = (struct changes){ KEEP, portrait.build, 0, 0, 0, portrait.sex };
        snprintf(job.name, sizeof job.name, "portrait %08X", job.look);
    }
    job.on = 1;
    job.chosen = job.loading = job.held = job.others = 0;
    job.capture = capture;
    job.slot = slot;
    mem_write32(ctx, capture + CAPTURE_WANTED, 1u << slot);
    mem_write8(ctx, capture + CAPTURE_STATE, STATE_CHOOSE);
    LOG("%s: look %08X in slot %u\n", job.name, job.look, slot);
}

/* the game asked for a picture in the slot we have: ours moves to another */
static void change_slot(Context *ctx) {
    uint32_t other = free_slot(ctx, job.capture);
    if (other == SLOTS) return;
    mem_write32(ctx, last_texture(job.capture, other), mem_read32(ctx, last_texture(job.capture, job.slot)));
    mem_write32(ctx, last_texture(job.capture, job.slot), 0);
    mem_write32(ctx, job.capture + CAPTURE_SLOT, other);
    LOG("%s: from slot %u to %u\n", job.name, job.slot, other);
    job.slot = other;
}

/* our part of a frame, before the game's; 0: give up, the look doesn't load or the game needs the photographer */
static int work(Context *ctx) {
    int state = state_of(ctx, job.capture);
    uint32_t bit = 1u << job.slot;
    if (!job.chosen || mem_read32(ctx, job.capture + CAPTURE_SLOT) != job.slot || state == STATE_NEW || state == STATE_IDLE) {
        interrupted(); /* the menu was closed, or a save state loaded */
        return 1;
    }
    if (state == STATE_CHOOSE) {
        uint32_t texture = mem_read32(ctx, last_texture(job.capture, job.slot));
        if (mem_read32(ctx, job.capture + CAPTURE_FINISHED) & bit && is_photo(ctx, texture)) {
            write_photo(ctx, texture);
            if (job.portrait) portrait.finished = job.look;
            job.on = 0;
        } else {
            LOG("%s: no photo\n", job.name);
            gave_no_photo = job.capture;
            interrupted(); /* another photographer tries again */
        }
        return 1;
    }
    if (mem_read32(ctx, job.capture + CAPTURE_WANTED) & bit) change_slot(ctx);
    if (state == STATE_LOAD && ++job.loading > MOST_FRAMES_LOADING) {
        LOG("%s: the look doesn't load\n", job.name);
        if (job.portrait) portrait.finished = job.look;
        job.on = 0;
        return 0;
    }
    /* a portrait of the game doesn't wait for a stance of ours to play on. Nothing is queued yet before the photo is taken */
    if ((state == STATE_LOAD || state == STATE_SHOOT)
        && (in_battle(ctx) || job.portrait && fusions_menu_page_opens() || job.held && mem_read32(ctx, job.capture + CAPTURE_WANTED))) {
        interrupted();
        return 0;
    }
    if (state == STATE_SHOOT) mem_write32(ctx, job.capture + CAPTURE_PICTURE, LAST_PICTURE);
    return 1;
}

/* ---- freeing the texture ----
 * Two functions of the game, then its own step. The host can stop the game inside them and go on without us, so what is left to do
 * is on the game's stack, and they return to an address where we take over again (the same way as mods/uncensored). */
#define BACK 0x0059D17Cu /* a lone `bx lr` that nothing refers to */
#define MAGIC 0x746F6870u /* "phot" */
enum { DESTROY_TEXTURE = 0x00123F8C, FREE_MEMORY = 0x0030089C, CAPTURE_STEP = 0x0038B79C }; /* as 0x38BB14 does */
enum { FRAME_MAGIC = 0x00, FRAME_ENTRY = 0x04, FRAME_RETURN = 0x08, FRAME_CAPTURE = 0x0C, FRAME_TEXTURE = 0x10, FRAME_STEP = 0x14, FRAME_SIZE = 0x18 };

static int has_frame(Context *ctx) {
    uint32_t sp = ctx->r[13];
    return mem_read32(ctx, sp + FRAME_MAGIC) == MAGIC && mem_read32(ctx, sp + FRAME_ENTRY) == sp + FRAME_SIZE;
}
static uint32_t go_on(Context *ctx) {
    for (;;) {
        uint32_t sp = ctx->r[13], step = mem_read32(ctx, sp + FRAME_STEP);
        mem_write32(ctx, sp + FRAME_STEP, step + 1);
        if (step == 2) {
            ctx->r[0] = mem_read32(ctx, sp + FRAME_CAPTURE);
            ctx->r[14] = mem_read32(ctx, sp + FRAME_RETURN);
            ctx->r[13] = sp + FRAME_SIZE;
            mem_write32(ctx, sp + FRAME_MAGIC, 0);
            ctx->r[15] = CAPTURE_STEP;
            TAIL_CALL(RECOMP_ORIGINAL(0x0038B79C));
        }
        ctx->r[0] = mem_read32(ctx, sp + FRAME_TEXTURE);
        ctx->r[14] = BACK;
        ctx->thumb = 0;
        ctx->r[15] = step ? FREE_MEMORY : DESTROY_TEXTURE;
        uint32_t went_to = recomp_call(ctx);
        if (went_to != BACK) return went_to; /* stopped, or the rest ran already */
    }
}
static uint32_t free_texture_and_step(Context *ctx, uint32_t capture, uint32_t texture) {
    uint32_t entry = ctx->r[13], sp = entry - FRAME_SIZE;
    mem_write32(ctx, sp + FRAME_MAGIC, MAGIC);
    mem_write32(ctx, sp + FRAME_ENTRY, entry);
    mem_write32(ctx, sp + FRAME_RETURN, ctx->r[14]);
    mem_write32(ctx, sp + FRAME_CAPTURE, capture);
    mem_write32(ctx, sp + FRAME_TEXTURE, texture);
    mem_write32(ctx, sp + FRAME_STEP, 0);
    ctx->r[13] = sp;
    return go_on(ctx);
}
RECOMP_OVERRIDE(0x0059D17C) {
    if (has_frame(ctx)) return go_on(ctx);
    RETURN_TO(ctx->r[14]);
}

/* game frames, 3 s at 60 fps. Each stance plays an intro, then loops its idle; the loader's pictures should show the idle (user
 * 2026-12-21). Headless, Bardock No.74, poses 0/4/5/11/14/17/21 held 30..360 frames (Tools/analysis/pose_hold_measure.py): pose 17's
 * arms and pose 21's crouch still change up to 90-120 frames, from 120 on every pose only sways in its loop. 180 for margin; the
 * pose photos are taken once for all characters (one reference look), so the cost is about 44 x 3 s once */
enum { SHOOT_HOLD = 180 };
static int shoot_hold(void) {
    static int hold = -1;
    if (hold < 0) {
        const char *text = getenv("FUSIONS_PICTURES_HOLD");
        hold = text ? atoi(text) : SHOOT_HOLD;
        if (hold < 0) hold = SHOOT_HOLD;
    }
    return hold;
}
/* Two scenes can be there at once, each with a photographer that has its step every frame. Until 2026-12-22 a step of the other one
 * stopped our photo, which then started again on that one, and so on. When ours is gone with its scene, only the others have steps */
enum { MOST_STEPS_OF_OTHERS = 8 };
RECOMP_OVERRIDE(0x0038B79C) {
    uint32_t capture = ctx->r[0];
    if (!enabled()) TAIL_CALL(RECOMP_ORIGINAL(0x0038B79C));
    if (job.on && job.capture != capture) {
        if (++job.others <= MOST_STEPS_OF_OTHERS) TAIL_CALL(RECOMP_ORIGINAL(0x0038B79C));
        interrupted();
    }
    job.others = 0;
    if (job.on && !work(ctx)) {
        mem_write8(ctx, capture + CAPTURE_STATE, STATE_IDLE);
        ctx->r[0] = capture + CAPTURE_MODEL;
        ctx->r[15] = UNLOAD_MODEL;
        TAIL_CALL(recomp_call);
    }
    if (!job.on) {
        uint32_t texture = take_texture(ctx, capture);
        if (texture) return free_texture_and_step(ctx, capture, texture);
        start(ctx, capture);
    }
    /* what the game asked for before we gave up */
    if (!job.on && state_of(ctx, capture) == STATE_IDLE && !closing(ctx, capture) && mem_read32(ctx, capture + CAPTURE_WANTED))
        mem_write8(ctx, capture + CAPTURE_STATE, STATE_CHOOSE);
    /* The capture loads and shoots in the same game frame, so the stance motion is still at its start, where many stances look
     * alike (poses 4/5/6, 11/12/13, 14/15/16, 17/18/19 gave near-identical photos, user test 2026-12-20). The game's motion manager
     * advances the active motion controllers (list membership: mode byte +0x1D == 2, see 0x517724) once per game frame, not the
     * capture's own LOAD step (stepping 0x537A68 more there changed nothing). So the capture waits SHOOT_HOLD frames in SHOOT
     * first; the photos then differ (headless 2026-12-21) */
    /* the icons were taken at the stance's start (loader/portraits.rs) */
    if (job.on && job.chosen && !job.portrait && moves(&job.changes) && state_of(ctx, capture) == STATE_SHOOT) {
        if (job.held < shoot_hold()) { job.held++; RETURN_TO(ctx->r[14]); }
        LOG("%s: photo after %d held frames\n", job.name, job.held);
    }
    job.held = 0;
    TAIL_CALL(RECOMP_ORIGINAL(0x0038B79C));
}

/* (model loader, look CRC, ...) */
RECOMP_OVERRIDE(0x00387178) {
    if (job.on && !job.chosen && ctx->r[0] == job.capture + CAPTURE_MODEL && state_of(ctx, job.capture) == STATE_CHOOSE
        && mem_read32(ctx, job.capture + CAPTURE_SLOT) == job.slot) {
        ctx->r[1] = job.look;
        job.chosen = 1;
        /* the 5th argument, on the stack: nonzero keeps the look's CRC in model +0x308, and then 0x3857E0 loads its motions and
         * 0x386710 plays the stance. The game's photo step passes 0 (0x38B888), a menu with a 3D model 1 (0x3AE860) */
        if (moves(&job.changes)) mem_write32(ctx, ctx->r[13], 1);
        /* a request for the slot from now on is the game's */
        mem_write32(ctx, job.capture + CAPTURE_WANTED, mem_read32(ctx, job.capture + CAPTURE_WANTED) & ~(1u << job.slot));
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00387178));
}

/* our model, from the look chosen until the photo */
static int is_our_model(Context *ctx, uint32_t model) {
    return job.on && job.chosen && model == job.capture + CAPTURE_MODEL && mem_read32(ctx, job.capture + CAPTURE_SLOT) == job.slot;
}
/* the character object of our model, model +0x14 (0x386710 reads it there) */
enum { MODEL_CHARACTER = 0x14, MODEL_SIZE = 0x34 };
static int is_our_character(Context *ctx, uint32_t character) {
    return character && is_our_model(ctx, job.capture + CAPTURE_MODEL) && character == mem_read32(ctx, job.capture + CAPTURE_MODEL + MODEL_CHARACTER);
}

/* (model, ...): builds the model from what 0x38652C put in it, right after it in 0x387178. The size row is read here (0x58CB10) */
RECOMP_OVERRIDE(0x003857E0) {
    if (job.changes.size != KEEP && is_our_model(ctx, ctx->r[0])) mem_write32(ctx, ctx->r[0] + MODEL_SIZE, (uint32_t)job.changes.size);
    TAIL_CALL(RECOMP_ORIGINAL(0x003857E0));
}

void fusions_creation_character(Context *ctx, uint32_t character); /* mods/pose_options: Character Creation's preview */

/* (motions, character, 1, 0, 1, ...): 0x386710 makes the character's motion player once it has copied gender, poses, race and body
 * class from the look record into the character. motion_change_param.bin is matched against them when a motion plays (0x587720) */
enum { CHARACTER_GENDER = 0x16C, CHARACTER_POSE = 0x170, CHARACTER_SECOND_POSE = 0x174, CHARACTER_BODY_CLASS = 0x184 };
RECOMP_OVERRIDE(0x00537D8C) {
    uint32_t character = ctx->r[1];
    fusions_creation_character(ctx, character);
    if (is_our_character(ctx, character)) {
        if (job.changes.pose != KEEP) mem_write32(ctx, character + CHARACTER_POSE, (uint32_t)job.changes.pose);
        if (job.changes.second_pose != KEEP) mem_write32(ctx, character + CHARACTER_SECOND_POSE, (uint32_t)job.changes.second_pose);
        if (job.changes.body_class != KEEP) mem_write32(ctx, character + CHARACTER_BODY_CLASS, (uint32_t)job.changes.body_class);
        if (job.changes.gender != KEEP) mem_write32(ctx, character + CHARACTER_GENDER, (uint32_t)job.changes.gender);
        LOG("%s: pose %d, second pose %d, body class %d, size %d, motion %d, gender %d\n", job.name, job.changes.pose,
            job.changes.second_pose, job.changes.body_class, job.changes.size, job.changes.motion, job.changes.gender);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00537D8C));
}

void fusions_pose_motion(Context *ctx); /* mods/pose_options: the Changing Room's second-pose preview */

/* (character, 0, motion, ...): plays a motion; 0x386710 asks for 0, the stance. With r1 nonzero it is another kind of call */
RECOMP_OVERRIDE(0x0042EA28) {
    fusions_pose_motion(ctx);
    if (job.changes.motion != KEEP && ctx->r[1] == 0 && is_our_character(ctx, ctx->r[0])) ctx->r[2] = (uint32_t)job.changes.motion;
    TAIL_CALL(RECOMP_ORIGINAL(0x0042EA28));
}

static int shoots(Context *ctx) {
    return job.on && job.chosen && state_of(ctx, job.capture) == STATE_SHOOT && mem_read32(ctx, job.capture + CAPTURE_SLOT) == job.slot;
}

/* (manager of capture_param.bin, name CRC, flags) */
RECOMP_OVERRIDE(0x0058EFB0) {
    if (shoots(ctx)) ctx->r[1] = CAMERA;
    TAIL_CALL(RECOMP_ORIGINAL(0x0058EFB0));
}

/* (texture, ...): the shipped pictures have the whole character and nothing behind it */
RECOMP_OVERRIDE(0x00407AF4) {
    if (shoots(ctx) && ctx->r[0] == mem_read32(ctx, last_texture(job.capture, job.slot))) {
        uint32_t stack = ctx->r[13], background = mem_read32(ctx, stack + ARGUMENT_BACKGROUND);
        mem_write32(ctx, stack + ARGUMENT_MASK, 0);
        for (int n = 0; n < CORNERS * CHANNELS; n++) mem_write32(ctx, background + 4 * n, BACKGROUND[n % CHANNELS]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00407AF4));
}

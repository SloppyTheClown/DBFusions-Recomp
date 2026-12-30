/* Mod: any colour in the character maker, not only the game's swatches. The panel with the colour wheel and the custom slots
 * is in the port's window (runtime/zakuro_patches/0010-Colour-panel.patch, joined to this by recompiler/src/main.rs); this says
 * when the game's colour page is open, what it shows, and puts the chosen colour into the game. Addresses and offsets are
 * v2.2.0's.
 *
 * How the game does colours: the maker object copies the rows of make_color_*_param.bin into six arrays of 200 rows (hair,
 * skin, cloth1, cloth2, cloth3, eye). A row is 0xA8 bytes of 13 float RGB triples and flags, then the row's position (+0xA8).
 * The maker keeps an index into each array; 0x3FF2C4 builds the model from the rows the indices point at, and 0x3FF6C0
 * copies those rows' colours into the character's look when the player is done. Saves keep the colours themselves (RGBA8),
 * so any colour stays.
 *
 * This puts a custom colour into the last row of an array (199, never used: the files have at most 72 rows) and points the
 * index at it, the way the game's own confirm (0x3FDD18) points it at a swatch's row. Its own copy of that row is written
 * back each frame, in case the game copies its rows again. When a character with a colour that is no swatch is edited again,
 * 0x3FFF30 finds no row for it; then this makes the custom row from the character's look, so the colour isn't lost.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way
 *   FUSIONS_COLOURS_LOG=1       what it did, on stderr, LOG_LIMIT lines at most */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 200 };
/* shown frames the colour page counts as open after its last update; the game updates at 30 a second and drops some */
enum { OPEN_FRAMES = 8 };
/* the model is built again by a job of the game's builder (0x386360 queues it with 0x4218E4, 0x421AC0 copies the result back),
 * and it is hidden till the job is done: a new colour each frame of a drag hid it for good (user test 2026-12-21). A colour
 * from the wheel waits till it has stayed the same this many maker frames */
enum { SETTLE_FRAMES = 6 };

/* ---- the maker object (r0 of 0x3FF2C4, 0x3FFF30, 0x3FDD18) ---- */
enum {
    ROW_SIZE = 0xB0,                /* in the maker's arrays: the file's 0xA8 bytes, then the position and a byte */
    ROW_POSITION = 0xA8,            /* int; 0x3FDD18 copies it to the ID field */
    ROW_CHANNEL_SWATCH = 0x00,      /* float RGB, the swatch the page shows; negative: use the channel's own */
    CUSTOM_ROW = 199,               /* the last of 200 rows; the eye array's ends at +0x37F94, right where the next field is */
    ARRAY_ROWS = 200,

    KIND = 0x4BC,                   /* byte: which page of the maker is open, 0x4011B0 maps it to a category */
    DIRTY = 0x3801A,                /* byte: 0x3FF2C4 builds the model again; every confirm in 0x3FDD18 sets it */
    DIRTY_CLEAR = 0x3801C,          /* byte: 0x3FDD18 clears it next to DIRTY */
    ACTIVE = 0x3801D,               /* byte: 0x3FF2C4 does nothing while it is 0 */
    PICKS = 0x444,                  /* what is picked in the 15 lists, and */
    OPENED_WITH = 0x37FDC,          /* what was picked when the page opened (0x3FE33C). The Changing Room's back button (0x368FDC) compares the two */
    PICKS_COUNT = 15,
    PLACED = 0x3801E,               /* byte: 0x3FFF30 puts the cursors once, while it is 0 */
    BUILT_MODE = 0x37F98,           /* int: 0x3FF2C4 skips the build while it equals +0x404 and the indices didn't change */
    PART_TABLE_TOP = 0x33D4,        /* 0x3FDD18 case 10: part entry (stride 0xC) of the top, by the index at +0x464 */
    PART_INDEX_TOP = 0x464,
    PART_TABLE_BOTTOM = 0x3D34,     /* case 0xB: of the bottom, by +0x468 */
    PART_INDEX_BOTTOM = 0x468,
    PART_ONE_PIECE = 0x16,          /* byte of the part: 1 = its colours are the whole outfit's, the game uses category 9 */
};

/* the six arrays, in the order of the maker's groups (+0x4C0 + 0x41D4, stride 0x8980) */
enum { HAIR, SKIN, CLOTH1, CLOTH2, CLOTH3, EYE, ARRAYS };
static const struct {
    uint32_t rows;                  /* first row */
    uint32_t count;                 /* int: rows in it */
    uint32_t current, saved, id;    /* index the model shows, index the page goes back to, row's position (0 = none) */
} arrays[ARRAYS] = {
    [HAIR] = {0x4694, 0x4DC, 0x45C, 0x498, 0x420},
    [SKIN] = {0xD014, 0x4E0, 0x454, 0x490, 0x418},
    [CLOTH1] = {0x15994, 0x4E4, 0x46C, 0x4A8, 0},
    [CLOTH2] = {0x1E314, 0x4E8, 0x470, 0x4AC, 0x434},
    [CLOTH3] = {0x26C94, 0x4EC, 0x474, 0x4B0, 0x438},
    [EYE] = {0x2F614, 0x4F0, 0x47C, 0x4B8, 0x440},
};

/* categories of 0x3FDD18 / 0x3FEA9C that are colours, by the kind at KIND (0x4011B0) */
enum {
    CATEGORY_CLOTH_ALL = 9, CATEGORY_TOP = 10, CATEGORY_BOTTOM = 0xB,
    CATEGORY_SKIN = 0xC, CATEGORY_HAIR = 0xD, CATEGORY_EYE = 0xE,
};

/* ---- the colours of a category: where each is in a row, and in the character's look (0x386D30) ---- */
enum { GLOVES, TOP1, TOP2, BOTTOM1, BOTTOM2, BOOTS1, BOOTS2, CHANNELS_MOST = 7 };
typedef struct { uint8_t array; uint8_t row; uint8_t look; } Channel;    /* look: offset in the look record (0x120) */
static const Channel skin_channels[] = {{SKIN, 0x0C, 0x20}};
static const Channel hair_channels[] = {{HAIR, 0x24, 0x38}, {HAIR, 0x30, 0x44}};
static const Channel eye_channels[] = {{EYE, 0x90, 0xD4}};
/* 0x400B68 takes gloves and the top from the cloth2 row, the bottom and boots from cloth3; cloth1 isn't used for colours */
static const Channel cloth_channels[] = {
    {CLOTH2, 0x18, 0x2C}, {CLOTH2, 0x3C, 0x50}, {CLOTH2, 0x48, 0x5C},
    {CLOTH3, 0x54, 0x68}, {CLOTH3, 0x60, 0x74}, {CLOTH3, 0x6C, 0x80}, {CLOTH3, 0x78, 0x8C},
};

typedef struct {
    int category;
    const Channel *channels;
    int count;
    int arrays[3], array_count;     /* the arrays the category's index is in */
} Category;

static int category_of(int category, Category *out) {
    memset(out, 0, sizeof *out);
    out->category = category;
    switch (category) {
    case CATEGORY_SKIN: out->channels = skin_channels; out->count = 1; out->arrays[0] = SKIN; out->array_count = 1; return 1;
    case CATEGORY_HAIR: out->channels = hair_channels; out->count = 2; out->arrays[0] = HAIR; out->array_count = 1; return 1;
    case CATEGORY_EYE: out->channels = eye_channels; out->count = 1; out->arrays[0] = EYE; out->array_count = 1; return 1;
    case CATEGORY_TOP: out->channels = cloth_channels; out->count = 3; out->arrays[0] = CLOTH2; out->array_count = 1; return 1;
    case CATEGORY_BOTTOM: out->channels = cloth_channels + 3; out->count = 4; out->arrays[0] = CLOTH3; out->array_count = 1; return 1;
    case CATEGORY_CLOTH_ALL:
        out->channels = cloth_channels; out->count = 7;
        out->arrays[0] = CLOTH1; out->arrays[1] = CLOTH2; out->arrays[2] = CLOTH3; out->array_count = 3;
        return 1;
    }
    return 0;
}

/* ---- the page ---- */
enum {
    SAVED_INDEX = 0x3FEA9C,         /* (maker, category): the saved index; the pages focus that swatch */
    /* its callers are the maker's pages, 0x3681D8 to 0x36AE50 (0x36AE50: the colour page's setup); they would show the
     * page of swatches that 199 is on, with none of them there */
    PAGES_FIRST = 0x368000, PAGES_END = 0x36B440,
    MAKER_BUILD = 0x3FF2C4,         /* the maker, each frame (from 0x401374 at 0x4013F8) */
    MAKER_PLACE = 0x3FFF30,         /* puts the cursors on the character's rows, once */
    /* the colour page's event handler 0x36B084 (vtable 0x6D85D4 slot 13), by the return address of its calls:
     * A on "part_setting_color" confirms the swatch at the cursor, 0x3FDD18(maker, category, index), BL at 0x36B150;
     * the cursor moving onto a swatch shows it, 0x401880(maker, category, index, 0, 0), BL at 0x36B264 */
    CONFIRM = 0x3FDD18, CONFIRM_FROM_PAGE = 0x36B154,
    PREVIEW = 0x401880, PREVIEW_FROM_PAGE = 0x36B268,
    /* the page opening (0x36AD64) reads the category's saved index with 0x3FEA9C, BL at 0x36AE50, to put the cursor
     * there; its first preview, from PREVIEW_FROM_PAGE, follows (window probe 2026-12-21) */
    SAVED_FROM_OPEN = 0x36AE54,
    ROW_COMPARE = 0x596E24,         /* (row colour, look colour): equal within a little */
    /* 0x3FFF30's first two calls of it: the hair's colours against the look's hair1 (+0x38) and hair2 (+0x44), the pointers
     * 0x386D30 put in its struct; the others are the cloth's, see LOOK_FROM */
    /* 0x6FDD24 byte +1 == 2: 0x3FFF30 edits the hero's own look 0x1677722F. It is 2 in Character Creation AND in the Changing
     * Room (window probe 2026-12-21), so it does not mean "new character": the mod no longer looks at it */
};
static const struct { uint32_t return_address; uint32_t look_offset; } LOOK_FROM[] = {
    {0x4003F0, 0x38}, {0x40040C, 0x44},                                      /* hair */
    {0x400498, 0x50}, {0x4004B4, 0x5C}, {0x4004D0, 0x2C},                    /* top: top1, top2, gloves */
    {0x40055C, 0x68}, {0x400578, 0x74}, {0x400594, 0x80}, {0x4005B0, 0x8C},  /* bottom, boots */
};

/* ---- state ---- */
static struct {
    uint32_t maker;                 /* the last one 0x3FF2C4 ran for */
    int open;                       /* shown frames left in which the colour page counts as open */
    unsigned session;               /* goes up for each page opened, for the panel's id */
    int last_category;
    /* our copy of each array's custom row, written back each frame while an index points at it */
    uint8_t custom[ARRAYS][ROW_SIZE];
    int custom_valid[ARRAYS];
    /* asked for by the panel, done in the next 0x3FF2C4 */
    int pick;                       /* a swatch's row, -1 none */
    float wanted[CHANNELS_MOST][3];
    int wanted_set[CHANNELS_MOST];
    int wanted_category;
    int quiet;                      /* maker frames since the wheel's colour last changed */
    /* the panel's last choice, which the game's A confirms in place of the swatch at its cursor: a row (CUSTOM_ROW for colours
     * of the player's own) of category chosen_category; 0 when the game's cursor moved since */
    int chosen_row, chosen_category;
    /* re-editing: the look 0x3FFF30 compared against */
    uint32_t restore_maker, restore_look;
    /* what the panel shows, made in the 0x3FF2C4 before */
    int category;                   /* 0: no colour page */
    int channel_count;
    float channels[CHANNELS_MOST][3];
    int swatch_count;
    float swatches[ARRAY_ROWS][CHANNELS_MOST][3];   /* each set's colour of each channel */
    int picked;                     /* the swatch row the model shows, -1 for a custom colour */
    int lines;
} state = {.pick = -1, .picked = -1};

/* the colour page (see "the page" below) */
static struct {
    uint32_t page;                  /* the last one 0x36B2A0 ran for */
    int custom;                     /* the port's page is open (fusions_colours_page) */
    int hidden;                     /* the buttons are hidden, was_visible says which were shown before */
    uint8_t was_visible[12];      /* SWATCH_BUTTONS, below */
    int back;                       /* the game's back button was pressed while the port's page was open */
    int sound;                      /* SOUND_* the port's page asked for, played on the maker's next frame */
    /* the page opened on a custom row: the game's cursor stands on swatch 0 for it, but the character keeps the custom
     * colours (no preview) and A saves the custom row, till the port hands the cursor back (fusions_colours_release) */
    int hold_custom;
} page_state;

int fusions_feature_off(const char *name); /* mods/features */
static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known && !fusions_feature_off("custom_colours");
}

#define LOG(...) do { \
    static int wanted = -1; \
    if (wanted < 0) wanted = getenv("FUSIONS_COLOURS_LOG") != 0; \
    if (wanted && state.lines < LOG_LIMIT) { state.lines++; fprintf(stderr, "colours: " __VA_ARGS__); fflush(stderr); } \
} while (0)

static float read_float(Context *ctx, uint32_t at) {
    uint32_t bits = mem_read32(ctx, at);
    float value;
    memcpy(&value, &bits, 4);
    return value;
}

static void write_float(Context *ctx, uint32_t at, float value) {
    uint32_t bits;
    memcpy(&bits, &value, 4);
    mem_write32(ctx, at, bits);
}

static float in_range(float value) {
    return value != value ? 0.0f : value < 0.0f ? 0.0f : value > 1.0f ? 1.0f : value;
}

/* ---- for src/main.rs (between frames, on the game's thread) ---- */

/* once a shown frame: 0 without a colour page, else an id that changes with the page and its category (the category in the
 * low byte, 0xC skin, 0xD hair, 0xE eyes, 10 top, 0xB bottom, 9 the whole outfit). channels: CHANNELS_MOST RGB triples,
 * swatches: up to `most` sets of CHANNELS_MOST RGB triples (the first channel_count used), picked: the set the character
 * has, -1 for colours of the player's own */
unsigned fusions_colours_frame(int *channel_count, float *channels, int *swatch_count, float *swatches, int most, int *picked) {
    if (state.open <= 0 || !state.category) {
        page_state.custom = 0;      /* the page is gone, so are its buttons */
        return 0;
    }
    state.open--;
    *channel_count = state.channel_count;
    memcpy(channels, state.channels, sizeof state.channels);
    int count = state.swatch_count < most ? state.swatch_count : most;
    *swatch_count = count;
    memcpy(swatches, state.swatches, (size_t)count * CHANNELS_MOST * 3 * sizeof(float));
    *picked = state.picked;
    return state.session << 8 | (unsigned)state.category;
}

/* a colour from the wheel or a custom slot for channel `channel` of the category the page is on */
void fusions_colours_set(int channel, float red, float green, float blue) {
    if (channel < 0 || channel >= CHANNELS_MOST || !state.category) return;
    state.wanted[channel][0] = in_range(red);
    state.wanted[channel][1] = in_range(green);
    state.wanted[channel][2] = in_range(blue);
    state.wanted_set[channel] = 1;
    state.wanted_category = state.category;
    state.pick = -1;
    state.quiet = 0;
}

/* one of the game's swatches, as if it was confirmed on the page */
void fusions_colours_pick(int row) {
    if (row < 0 || row >= state.swatch_count || !state.category) return;
    state.pick = row;
    state.wanted_category = state.category;
    memset(state.wanted_set, 0, sizeof state.wanted_set);
}

/* ---- the maker ---- */

static uint32_t row_at(uint32_t maker, int array, int index) {
    return maker + arrays[array].rows + (uint32_t)index * ROW_SIZE;
}

static int valid_index(Context *ctx, uint32_t maker, int array, int index) {
    int count = (int)mem_read32(ctx, maker + arrays[array].count);
    return index == CUSTOM_ROW || (index >= 0 && index < count && count <= CUSTOM_ROW);
}

/* the category the page's kind means, the way 0x3FDD18 takes it: a one-piece outfit's top or bottom is the whole outfit */
static int colour_category(Context *ctx, uint32_t maker) {
    int category = 0;
    switch (mem_read8(ctx, maker + KIND)) {     /* 0x4011B0 */
    case 3: category = CATEGORY_HAIR; break;
    case 5: category = CATEGORY_SKIN; break;
    case 7: category = CATEGORY_CLOTH_ALL; break;
    case 9: category = CATEGORY_TOP; break;
    case 0xB: category = CATEGORY_BOTTOM; break;
    case 0xC: category = CATEGORY_EYE; break;
    default: return 0;
    }
    if (category == CATEGORY_TOP || category == CATEGORY_BOTTOM) {
        uint32_t table = category == CATEGORY_TOP ? PART_TABLE_TOP : PART_TABLE_BOTTOM;
        uint32_t index = mem_read32(ctx, maker + (category == CATEGORY_TOP ? PART_INDEX_TOP : PART_INDEX_BOTTOM));
        uint32_t part = mem_read32(ctx, maker + table + index * 0xC);
        if (part && mem_read8(ctx, part + PART_ONE_PIECE) == 1) category = CATEGORY_CLOTH_ALL;
    }
    return category;
}

/* points the category's indices at `index`, like 0x3FDD18 */
static void select_row(Context *ctx, uint32_t maker, const Category *category, int index) {
    for (int i = 0; i < category->array_count; i++) {
        int array = category->arrays[i];
        mem_write32(ctx, maker + arrays[array].current, (uint32_t)index);
        mem_write32(ctx, maker + arrays[array].saved, (uint32_t)index);
        if (arrays[array].id) mem_write32(ctx, maker + arrays[array].id, mem_read32(ctx, row_at(maker, array, index) + ROW_POSITION));
    }
    /* 0x3FDD18 case 9 also sets the top's and bottom's IDs, the arrays loop does that */
    mem_write8(ctx, maker + DIRTY, 1);
    mem_write8(ctx, maker + DIRTY_CLEAR, 0);
    mem_write32(ctx, maker + BUILT_MODE, 0xFFFFFFFF);    /* the row's colours changed even if the index didn't */
}

/* our custom row of an array, made from the row the model shows now if there's none yet */
static uint8_t *custom_row(Context *ctx, uint32_t maker, int array) {
    if (!state.custom_valid[array]) {
        int index = (int)mem_read32(ctx, maker + arrays[array].current);
        if (!valid_index(ctx, maker, array, index) || index == CUSTOM_ROW) index = 0;
        uint32_t from = row_at(maker, array, index);
        for (int at = 0; at < ROW_SIZE; at++) state.custom[array][at] = mem_read8(ctx, from + at);
        uint32_t position = CUSTOM_ROW;
        memcpy(&state.custom[array][ROW_POSITION], &position, 4);
        state.custom_valid[array] = 1;
    }
    return state.custom[array];
}

static void set_custom(uint8_t *row, uint32_t offset, const float rgb[3]) {
    memcpy(row + offset, rgb, 3 * sizeof(float));
}

/* writes our custom rows back where an index points at them; 1 if one was different */
static int keep_custom_rows(Context *ctx, uint32_t maker) {
    int changed = 0;
    for (int array = 0; array < ARRAYS; array++) {
        if (!state.custom_valid[array]) continue;
        if ((int)mem_read32(ctx, maker + arrays[array].current) != CUSTOM_ROW
            && (int)mem_read32(ctx, maker + arrays[array].saved) != CUSTOM_ROW) continue;
        uint32_t to = row_at(maker, array, CUSTOM_ROW);
        for (int at = 0; at < ROW_SIZE; at += 4) {
            uint32_t word;
            memcpy(&word, &state.custom[array][at], 4);
            if (mem_read32(ctx, to + at) != word) {
                mem_write32(ctx, to + at, word);
                changed = 1;
            }
        }
    }
    return changed;
}

/* the panel's colours for a category into our custom rows, and the indices onto them */
static void apply_wanted(Context *ctx, uint32_t maker, const Category *category) {
    /* an array with more rows than CUSTOM_ROW has no room for ours */
    for (int i = 0; i < category->array_count; i++)
        if (!valid_index(ctx, maker, category->arrays[i], 0)) return;
    /* the colours the panel didn't change are the ones the model shows now */
    float colours[CHANNELS_MOST][3];
    for (int c = 0; c < category->count; c++) {
        const Channel *channel = &category->channels[c];
        int index = (int)mem_read32(ctx, maker + arrays[channel->array].current);
        if (!valid_index(ctx, maker, channel->array, index)) index = 0;
        for (int k = 0; k < 3; k++) colours[c][k] = read_float(ctx, row_at(maker, channel->array, index) + channel->row + k * 4);
        if (state.wanted_set[c]) memcpy(colours[c], state.wanted[c], sizeof colours[c]);
    }
    for (int i = 0; i < category->array_count; i++) {
        int array = category->arrays[i];
        uint8_t *row = custom_row(ctx, maker, array);
        /* every cloth array gets every cloth colour, the game reads each from one of them */
        for (int c = 0; c < category->count; c++) set_custom(row, category->channels[c].row, colours[c]);
        float swatch[3];
        memcpy(swatch, row + ROW_CHANNEL_SWATCH, sizeof swatch);
        if (swatch[0] >= 0.0f) set_custom(row, ROW_CHANNEL_SWATCH, colours[category->category == CATEGORY_BOTTOM ? 0 : category->count > 1 ? 1 : 0]);
    }
    /* already shown: building the model again would only hide it a moment */
    int shown = 1;
    for (int i = 0; i < category->array_count && shown; i++) {
        int array = category->arrays[i];
        if ((int)mem_read32(ctx, maker + arrays[array].current) != CUSTOM_ROW) shown = 0;
        for (int at = 0; at < ROW_SIZE && shown; at += 4) {
            uint32_t word;
            memcpy(&word, &state.custom[array][at], 4);
            if (mem_read32(ctx, row_at(maker, array, CUSTOM_ROW) + at) != word) shown = 0;
        }
    }
    if (shown) return;
    /* the indices don't point at them yet, keep_custom_rows would leave them out */
    for (int i = 0; i < category->array_count; i++) {
        int array = category->arrays[i];
        uint32_t to = row_at(maker, array, CUSTOM_ROW);
        for (int at = 0; at < ROW_SIZE; at += 4) {
            uint32_t word;
            memcpy(&word, &state.custom[array][at], 4);
            mem_write32(ctx, to + at, word);
        }
    }
    select_row(ctx, maker, category, CUSTOM_ROW);
    LOG("category %X: custom colour, %d channels\n", category->category, category->count);
}

/* re-editing a character whose colours are no swatch's: the custom rows from its look */
static void restore_look(Context *ctx, uint32_t maker, uint32_t look) {
    static const int categories[] = {CATEGORY_SKIN, CATEGORY_HAIR, CATEGORY_EYE, CATEGORY_TOP, CATEGORY_BOTTOM};
    for (unsigned i = 0; i < sizeof categories / sizeof *categories; i++) {
        Category category;
        category_of(categories[i], &category);
        int array = category.arrays[0];
        int index = (int)mem_read32(ctx, maker + arrays[array].current);
        if (!valid_index(ctx, maker, array, index) || index == CUSTOM_ROW) continue;
        int differs = 0;
        memset(state.wanted_set, 0, sizeof state.wanted_set);
        for (int c = 0; c < category.count; c++) {
            const Channel *channel = &category.channels[c];
            for (int k = 0; k < 3; k++) {
                float kept = read_float(ctx, look + channel->look + k * 4);
                float shown = read_float(ctx, row_at(maker, channel->array, index) + channel->row + k * 4);
                state.wanted[c][k] = in_range(kept);
                /* the game's own tolerance in 0x3FFF30 (0x4006E4 = 1/510, half a step of the save's 8 bits) */
                if (kept - shown > 0.5f / 255 || shown - kept > 0.5f / 255) differs = 1;
            }
            state.wanted_set[c] = 1;
        }
        if (differs) {
            LOG("look %08X: category %X has a colour of its own\n", look, categories[i]);
            apply_wanted(ctx, maker, &category);
        }
    }
    memset(state.wanted_set, 0, sizeof state.wanted_set);
    /* these colours are the character's own, nothing the player changed: without this the Changing Room asked "This will undo your current settings"
     * every time a hero with such a colour left it (user, 2026-12-28) */
    for (int i = 0; i < PICKS_COUNT; i++) mem_write32(ctx, maker + OPENED_WITH + 4 * i, mem_read32(ctx, maker + PICKS + 4 * i));
}

/* what the panel shows */
static void describe(Context *ctx, uint32_t maker, int category_number) {
    Category category;
    state.category = 0;
    if (!category_of(category_number, &category)) return;
    int array = category.arrays[category.array_count > 1 ? 1 : 0];
    int count = (int)mem_read32(ctx, maker + arrays[array].count);
    if (count <= 0 || count > CUSTOM_ROW) return;   /* no room for the custom row */
    state.channel_count = category.count;
    for (int c = 0; c < category.count; c++) {
        const Channel *channel = &category.channels[c];
        int index = (int)mem_read32(ctx, maker + arrays[channel->array].current);
        if (!valid_index(ctx, maker, channel->array, index)) index = 0;
        for (int k = 0; k < 3; k++)
            state.channels[c][k] = in_range(read_float(ctx, row_at(maker, channel->array, index) + channel->row + k * 4));
    }
    state.swatch_count = count;
    /* a set is a row of each array: every colour it gives (picking one changes all of a top's colours, user test 2026-12-21) */
    for (int row = 0; row < count; row++)
        for (int c = 0; c < category.count; c++) {
            uint32_t from = row_at(maker, category.channels[c].array, row) + category.channels[c].row;
            for (int k = 0; k < 3; k++) state.swatches[row][c][k] = in_range(read_float(ctx, from + k * 4));
        }
    int index = (int)mem_read32(ctx, maker + arrays[array].current);
    state.picked = index >= 0 && index < count ? index : -1;
    state.category = category_number;
}

static void forget_panel(void) {
    state.pick = -1;
    memset(state.wanted_set, 0, sizeof state.wanted_set);
    state.wanted_category = 0;
    state.quiet = 0;
}

/* what the panel asked for into the maker now, the set or the colours; it becomes the choice A saves */
static void apply_panel(Context *ctx, uint32_t maker, int category_number) {
    Category category;
    if (category_of(category_number, &category)) {
        if (state.pick >= 0) {
            if (valid_index(ctx, maker, category.arrays[0], state.pick) && state.pick != CUSTOM_ROW) {
                select_row(ctx, maker, &category, state.pick);
                state.chosen_row = state.pick;
                state.chosen_category = category_number;
                LOG("category %X: set %d\n", category_number, state.pick);
            }
        } else {
            int any = 0;
            for (int c = 0; c < CHANNELS_MOST; c++) any |= state.wanted_set[c];
            if (any) {
                apply_wanted(ctx, maker, &category);
                state.chosen_row = CUSTOM_ROW;
                state.chosen_category = category_number;
            }
        }
    }
    forget_panel();
}

/* Sounds for the port's page: the game's own decide and back sounds.
 * The game plays them in its page button handler 0x3F3048 through 0x11ED10
 * (play a sound effect: r0 = cue name hash, r1-r3 = 0, three stack words).
 * Its two tails do exactly that and return:
 *   0x3F3124 (decide, cue 0x078492F3) and 0x3F30FC (back, cue 0xF1763E0B):
 *     str r6,[sp]; stm sp+4,{r6,r8}; bl 0x11ED10; add sp,#0xC; pop {r4-r9,pc}
 * with r6 = 0 and r8 = -1 (set at 0x3F30B0/0x3F30B4).
 * A nested guest call from a hook is not safe (a budget or SVC exit would
 * lose the hook's frame), so the hook jumps into the tail instead with a
 * frame it built: 3 argument words, then r4-r9 and lr for the pop. The pop
 * returns straight to the caller of 0x3FF2C4 (0x4013F8, which ignores r0),
 * so the maker skips its build for this one frame. */
enum { SOUND_NONE, SOUND_DECIDE, SOUND_BACK };
enum { SOUND_DECIDE_TAIL = 0x3F3124, SOUND_BACK_TAIL = 0x3F30FC };
static uint32_t play_page_sound(Context *ctx) {
    uint32_t tail = page_state.sound == SOUND_BACK ? SOUND_BACK_TAIL : SOUND_DECIDE_TAIL;
    page_state.sound = SOUND_NONE;
    uint32_t frame = ctx->r[13] - 0x28;     /* 0xC of arguments + 7 popped words */
    for (int reg = 4; reg <= 9; reg++) mem_write32(ctx, frame + 0xC + (reg - 4) * 4, ctx->r[reg]);
    mem_write32(ctx, frame + 0x24, ctx->r[14]);
    ctx->r[13] = frame;
    ctx->r[6] = 0;
    ctx->r[8] = 0xFFFFFFFF;
    ctx->r[15] = tail;
    ctx->thumb = 0;
    return recomp_call(ctx);
}

RECOMP_OVERRIDE(0x003FF2C4) {
    uint32_t maker = ctx->r[0];
    if (enabled()) {
        static int last_kind = -1;
        if (mem_read8(ctx, maker + KIND) != last_kind) {
            last_kind = mem_read8(ctx, maker + KIND);
            LOG("maker %08X page kind %d, colour page open %d\n", maker, last_kind, state.open);
        }
        if (maker != state.maker) {
            state.maker = maker;
            memset(state.custom_valid, 0, sizeof state.custom_valid);
        }
        if (state.restore_maker == maker && state.restore_look) {
            restore_look(ctx, maker, state.restore_look);
            state.restore_maker = state.restore_look = 0;
        }
        if (keep_custom_rows(ctx, maker)) {
            mem_write8(ctx, maker + DIRTY, 1);
            mem_write32(ctx, maker + BUILT_MODE, 0xFFFFFFFF);
        }
        int category_number = state.open > 0 ? colour_category(ctx, maker) : 0;
        if (category_number && category_number == state.wanted_category) {
            if (state.pick >= 0) apply_panel(ctx, maker, category_number);
            else if (++state.quiet >= SETTLE_FRAMES) apply_panel(ctx, maker, category_number);
        } else {
            forget_panel();
        }
        if (category_number != state.last_category) {
            state.last_category = category_number;
            state.session++;
            state.chosen_category = 0;
        }
        if (category_number) describe(ctx, maker, category_number);
        else state.category = 0;
        if (page_state.sound && state.open) return play_page_sound(ctx);
    }
    page_state.sound = 0;
    TAIL_CALL(RECOMP_ORIGINAL(0x003FF2C4));
}

/* ---- the page: the game's colour page, vtable 0x6D85D4. 0x36B2A0 (slot 2, a lone "b 0x3F3494", the base page's update) runs
 * each frame it is on screen; it is Character Creation's "Choose your hair color!" page and the shop's colour page alike (window
 * probe 2026-12-20). 0x36B440 (vtable 0x6D861C) is a countdown page, not a colour page ----
 *
 * The port's page of custom colours replaces the game's 12 swatch buttons on that screen and keeps the rest (background,
 * header, back button). The buttons are found like 0x13CC5C finds them: by name hash (pane +0x58) and index (+0x64, -1 = any),
 * depth first over the children (+8) and the siblings (+0xC), both links pointing 4 bytes into the next pane; the root is
 * *(*(page+0x98)+8), as 0x36B084 searches it. The buttons' class (vtable 0x6DF0E0) sets its visibility in +0x38 = 0x53BC50,
 * which only puts bit 0 of +0x170 (probe 2026-12-21), so that bit is written here directly */
enum { PANE_HASH = 0x58, PANE_INDEX = 0x64, PANE_CHILDREN = 0x08, PANE_NEXT = 0x0C, BUTTON_FLAGS = 0x170, BUTTON_VISIBLE = 1,
       PAGE_LAYOUT = 0x98, LAYOUT_ROOT = 0x08, SWATCH_BUTTON = 0x032A251C, SWATCH_BUTTONS = 12,
       BUTTON_NAME = 0x1B0,         /* the button's name, 0x36B084 compares it with "back" (literal at BACK_NAME) */
       BACK_NAME = 0x36B274, EVENT_PRESSED = 1 };


static uint32_t find_pane(Context *ctx, uint32_t pane, uint32_t hash, uint32_t index, int depth) {
    if (!pane || depth > 32) return 0;
    uint32_t own = mem_read32(ctx, pane + PANE_INDEX);
    if (own == index) { if (mem_read32(ctx, pane + PANE_HASH) == hash) return pane; }
    else if (own != 0xFFFFFFFFu) return 0;
    uint32_t link = mem_read32(ctx, pane + PANE_CHILDREN);
    uint32_t child = link ? link - 4 : 0;
    if (!child) return 0;
    uint32_t found = find_pane(ctx, child, hash, index, depth + 1);
    if (found) return found;
    for (int guard = 0; guard < 256; guard++) {
        link = mem_read32(ctx, child + PANE_NEXT);
        child = link ? link - 4 : 0;
        if (!child) return 0;
        if ((found = find_pane(ctx, child, hash, index, depth + 1))) return found;
    }
    return 0;
}

/* hides the swatch buttons while the port's page is open, and shows the ones that were shown when it closes */
static void swatch_buttons(Context *ctx, uint32_t page) {
    if (page_state.custom == page_state.hidden) return;
    uint32_t layout = mem_read32(ctx, page + PAGE_LAYOUT);
    uint32_t root = layout ? mem_read32(ctx, layout + LAYOUT_ROOT) : 0;
    if (!root) return;
    for (uint32_t i = 0; i < SWATCH_BUTTONS; i++) {
        uint32_t button = find_pane(ctx, root, SWATCH_BUTTON, i, 0);
        if (!button) continue;
        uint8_t flags = mem_read8(ctx, button + BUTTON_FLAGS);
        if (page_state.custom) {
            page_state.was_visible[i] = flags & BUTTON_VISIBLE;
            mem_write8(ctx, button + BUTTON_FLAGS, flags & ~BUTTON_VISIBLE);
        } else if (page_state.was_visible[i]) {
            mem_write8(ctx, button + BUTTON_FLAGS, flags | BUTTON_VISIBLE);
        }
    }
    page_state.hidden = page_state.custom;
    LOG("page %08X: swatch buttons %s\n", page, page_state.custom ? "hidden" : "shown");
}

RECOMP_OVERRIDE(0x0036B2A0) {
    uint32_t page = ctx->r[0];
    if (enabled()) {
        if (state.open <= 0) LOG("colour page opens, page %08X, maker %08X kind %d\n", page, state.maker,
                                 state.maker ? mem_read8(ctx, state.maker + KIND) : -1);
        state.open = OPEN_FRAMES;
        if (page != page_state.page) {
            /* another page object: the one the buttons were hidden on is gone */
            page_state.page = page;
            page_state.hidden = 0;
        }
        swatch_buttons(ctx, page);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0036B2A0));
}

/* the page's event handler (slot 14): r0 page, r1 the button, r2 the event. While the port's page is open the game's back button
 * goes to it (it puts the colours back first), not to the game; the handler always returns 1 */
RECOMP_OVERRIDE(0x0036B084) {
    if (enabled() && page_state.custom && ctx->r[2] == EVENT_PRESSED && ctx->r[1]) {
        int back = 1;
        for (uint32_t at = 0; at < 5 && back; at++) {
            uint8_t ours = mem_read8(ctx, ctx->r[1] + BUTTON_NAME + at);
            if (ours != mem_read8(ctx, BACK_NAME + at)) back = 0;
            else if (!ours) break;
        }
        if (back) {
            page_state.back = 1;
            LOG("back pressed on the custom page\n");
            ctx->r[0] = 1;
            RETURN_TO(ctx->r[14]);
        }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0036B084));
}

/* for src/main.rs: the port's page opens (1) or closes (0); the buttons follow in the page's next frame */
/* the port's page plays the game's decide (kind 0) or back (kind 1) sound */
void fusions_colours_sound(int kind) {
    page_state.sound = kind ? SOUND_BACK : SOUND_DECIDE;
}

void fusions_colours_page(int on) {
    page_state.custom = on != 0;
    page_state.back = 0;
}

/* the player moved the game's cursor: what it is on is the choice again (it shows on the next cursor move) */
void fusions_colours_release(void) {
    page_state.hold_custom = 0;
}

/* 1 once after the game's back button was pressed on the port's page */
int fusions_colours_back(void) {
    int back = page_state.back;
    page_state.back = 0;
    return back;
}

/* the saved index for the maker's pages: a custom row has no swatch to focus, the first one stands in for it */
RECOMP_OVERRIDE(0x003FEA9C) {
    uint32_t maker = ctx->r[0], category = ctx->r[1], caller = ctx->r[14];
    static const uint16_t saved_of[15] = {0x480, 0x484, 0x488, 0x494, 0x49C, 0x4A0, 0x4A4, 0x48C, 0x4B4, 0x4A8, 0x4AC, 0x4B0,
                                          0x490, 0x498, 0x4B8};
    if (enabled() && caller >= PAGES_FIRST && caller < PAGES_END && category < 15) {
        uint32_t index = mem_read32(ctx, maker + saved_of[category]);
        ctx->r[0] = index == CUSTOM_ROW ? 0 : index;
        if (caller == SAVED_FROM_OPEN) {
            page_state.hold_custom = index == CUSTOM_ROW;
            if (page_state.hold_custom) LOG("the page opens on the custom row: the cursor's swatch 0 stands in for it\n");
        }
        RETURN_TO(ctx->r[14]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003FEA9C));
}

/* a new editing session: our custom rows were for the one before */
RECOMP_OVERRIDE(0x003FFF30) {
    uint32_t maker = ctx->r[0];
    if (enabled() && mem_read8(ctx, maker + PLACED) == 0) {
        memset(state.custom_valid, 0, sizeof state.custom_valid);
        state.maker = maker;
        state.restore_maker = state.restore_look = 0;
        state.restore_maker = maker;   /* a look whose colours no row has gets its custom rows back (a new character has none) */
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003FFF30));
}

/* 0x3FFF30 comparing the rows with the character's look: where the look is */
RECOMP_OVERRIDE(0x00596E24) {
    if (enabled() && state.restore_maker && !state.restore_look) {
        for (unsigned i = 0; i < sizeof LOOK_FROM / sizeof *LOOK_FROM; i++)
            if (ctx->r[14] == LOOK_FROM[i].return_address) {
                state.restore_look = ctx->r[1] - LOOK_FROM[i].look_offset;
                break;
            }
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00596E24));
}


/* A on the colour page: the panel's last choice is saved, not the swatch the game's cursor is on behind the panel (user test
 * 2026-12-21: A saved the swatch at the cursor). A colour still settling is put in first */
RECOMP_OVERRIDE(0x003FDD18) {
    uint32_t maker = ctx->r[0];
    if (enabled() && ctx->r[14] == CONFIRM_FROM_PAGE && maker == state.maker) {
        int category_number = colour_category(ctx, maker);
        if (category_number && category_number == state.wanted_category) apply_panel(ctx, maker, category_number);
        if (category_number && category_number == state.chosen_category) {
            LOG("A saves the panel's row %d, not %d\n", state.chosen_row, (int)ctx->r[2]);
            ctx->r[2] = (uint32_t)state.chosen_row;
        } else if (page_state.hold_custom) {
            LOG("A keeps the custom row, not swatch %d\n", (int)ctx->r[2]);
            ctx->r[2] = CUSTOM_ROW;
        }
        page_state.hold_custom = 0;
        state.chosen_category = 0;
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x003FDD18));
}

/* the game's cursor moved onto a swatch: that swatch is the choice again */
RECOMP_OVERRIDE(0x00401880) {
    if (enabled() && ctx->r[14] == PREVIEW_FROM_PAGE && page_state.hold_custom) {
        /* swatch 0 stands in for the custom row (0x3FEA9C above); the cursor on any other is the player's choice */
        if (ctx->r[2] == 0) {
            LOG("the page's cursor on swatch 0 leaves the custom colours on\n");
            RETURN_TO(ctx->r[14]);
        }
        page_state.hold_custom = 0;
    }
    if (enabled() && ctx->r[14] == PREVIEW_FROM_PAGE) {
        state.chosen_category = 0;
        forget_panel();
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00401880));
}

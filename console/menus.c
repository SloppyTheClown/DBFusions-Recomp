/* What the port does in its own window, on the bottom screen: the question before something is skipped, a keyboard for the character
 * search, a colour mixer for the character maker, and the menu with the mods, the cheats, the Save Editor and the test save.
 * Buttons and the touch screen both work. */
#include "console.h"
#include <stdio.h>
#include <string.h>

/* mods/skip_cutscene, character_search and custom_colours; the port calls these from recompiler/src/main.rs */
int fusions_cutscene_frame(int pressed);
void fusions_cutscene_skip(void);
unsigned fusions_search_frame(int *shown, int *total);
int fusions_search_moves(int *shown, int *total);
void fusions_search_set(int of_moves, const char *typed);
unsigned fusions_colours_frame(int *channel_count, float *channels, int *swatch_count, float *swatches, int most, int *picked);
void fusions_colours_set(int channel, float red, float green, float blue);
void fusions_colours_pick(int row);
extern const char console_version[];

enum { NOTHING, QUESTION, KEYBOARD, MIXER, MENU, MODS, TEST, SCRIPTS, TYPING };
static int open;                        /* one of these */

static int touches(const Input *input, int x, int y, int width, int height) {
    return input->touched && input->x >= x && input->x < x + width && input->y >= y && input->y < y + height;
}
/* a held direction counts again and again after a while */
static uint32_t repeated(const Input *input) {
    enum { WAIT = 10, AGAIN = 3 };
    static uint32_t held;
    static int updates;
    uint32_t arrows = input->held & (KEY_LEFT | KEY_RIGHT | KEY_UP | KEY_DOWN);
    updates = arrows && arrows == held ? updates + 1 : 0;
    held = arrows;
    return input->pressed | (updates >= WAIT && (updates - WAIT) % AGAIN == 0 ? arrows : 0);
}
static void button(int x, int y, int width, int height, uint32_t colour, const char *text) {
    screen_box(x, y, width, height, colour);
    screen_text(x + (width - (int)strlen(text) * LETTER) / 2, y + (height - LETTER) / 2, 1, WHITE, text);
}
static void hint(const char *text) {
    popup_note(text);
}

/* a line of a list: the label, and the value at the right */
enum { ROW_LETTERS = 38, VALUE_LETTERS = 24 };
static void row_draw(int y, int height, int chosen, const char *label, const char *value, uint32_t colour) {
    char text[ROW_LETTERS + 1];
    int length = (int)strlen(value);
    if (length > VALUE_LETTERS) length = VALUE_LETTERS;
    if (chosen) screen_box(4, y, BOTTOM_WIDTH - 8, height - 2, CHOSEN);
    snprintf(text, (unsigned)(ROW_LETTERS - length + (length ? 0 : 1)), "%s", label);
    screen_text(8, y + (height - 2 - LETTER) / 2, 1, WHITE, text);
    snprintf(text, VALUE_LETTERS + 1, "%s", value);
    screen_text(BOTTOM_WIDTH - 8 - length * LETTER, y + (height - 2 - LETTER) / 2, 1, colour, text);
}
/* what is to be said, below a list: two lines, broken at a space */
static void note_draw(int y, uint32_t colour, const char *text) {
    char part[ROW_LETTERS + 1];
    for (int i = 0; i < 2 && *text; i++) {
        int length = (int)strlen(text);
        if (length > ROW_LETTERS) for (length = ROW_LETTERS; length > 20 && text[length] != ' '; length--) {}
        snprintf(part, (unsigned)length + 1, "%s", text);
        screen_text(8, y + i * 11, 1, colour, part);
        text += length;
        while (*text == ' ') text++;
    }
}

/* ---- a line for a while, whatever is on the screen ---- */
static struct { char text[ROW_LETTERS + 1]; int updates; } notice;
void console_notice(const char *text) {
    enum { SHOWN = 900 /* updates; it comes at the start, before there is a picture */ };
    snprintf(notice.text, sizeof notice.text, "%s", text);
    notice.updates = SHOWN;
}

/* ---- "Skip cutscene?" ---- */
enum { ASK_NOTIFICATIONS = 2 };         /* same as in skip_cutscene.c */
static int asked, yes_chosen;
static const char *question(void) { return asked == ASK_NOTIFICATIONS ? "Skip notifications?" : "Skip cutscene?"; }

static int question_input(const Input *input) {
    int answer = input->tapped ? popup_touched(question(), input->x, input->y) : POPUP_NOTHING;
    if (input->pressed & (KEY_UP | KEY_LEFT)) yes_chosen = 1;
    if (input->pressed & (KEY_DOWN | KEY_RIGHT)) yes_chosen = 0;
    if (input->pressed & KEY_A) answer = yes_chosen ? POPUP_YES : POPUP_NO;
    if (input->pressed & (KEY_B | KEY_START)) answer = POPUP_NO;
    if (answer == POPUP_YES) fusions_cutscene_skip();
    if (answer || !asked) open = NOTHING;
    return MENU_HIDES;
}
static void question_draw(void) { popup_question(question(), yes_chosen); }

/* ---- the keyboard ---- */
static const char KEYS[4][11] = {"1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm.- "};
enum { COLUMNS = 10, ROWS = 4, KEY_WIDTH = 32, KEY_HEIGHT = 25, KEYS_Y = 140, MOST_TYPED = 24 };
typedef struct { char text[MOST_TYPED + 1]; int length, most, capitals /* it has them */, upper; } Typed;
enum { TYPED_NOTHING, TYPED_CHANGED, TYPED_DONE, TYPED_LEFT /* B with nothing to delete */ };
static struct { int column, row; } keys;

static char key_at(const Typed *typed, int row, int column) {
    char key = KEYS[row][column];
    return typed->upper && key >= 'a' && key <= 'z' ? (char)(key - ('a' - 'A')) : key;
}
static int type(Typed *typed, char letter) {
    if (typed->length >= typed->most) return TYPED_NOTHING;
    typed->text[typed->length++] = letter;
    typed->text[typed->length] = 0;
    typed->upper = typed->capitals && letter == ' ';    /* the next word starts with one */
    return TYPED_CHANGED;
}
static int keys_input(const Input *input, Typed *typed) {
    uint32_t pressed = repeated(input);
    if (pressed & (KEY_SELECT | KEY_START)) return TYPED_DONE;
    if (pressed & KEY_LEFT) keys.column = (keys.column + COLUMNS - 1) % COLUMNS;
    if (pressed & KEY_RIGHT) keys.column = (keys.column + 1) % COLUMNS;
    if (pressed & KEY_UP) keys.row = (keys.row + ROWS - 1) % ROWS;
    if (pressed & KEY_DOWN) keys.row = (keys.row + 1) % ROWS;
    if (typed->capitals && pressed & (KEY_L | KEY_R)) typed->upper = !typed->upper;
    int tapped = input->tapped && touches(input, 0, KEYS_Y, BOTTOM_WIDTH, ROWS * KEY_HEIGHT);
    if (tapped) {
        keys.column = input->x / KEY_WIDTH;
        keys.row = (input->y - KEYS_Y) / KEY_HEIGHT;
    }
    if (tapped || pressed & KEY_A) return type(typed, key_at(typed, keys.row, keys.column));
    if (pressed & KEY_Y) return type(typed, ' ');
    if (pressed & KEY_X && typed->length) {
        typed->length = typed->text[0] = 0;
        typed->upper = typed->capitals;
        return TYPED_CHANGED;
    }
    if (pressed & KEY_B) {
        if (!typed->length) return TYPED_LEFT;
        typed->text[--typed->length] = 0;
        return TYPED_CHANGED;
    }
    return TYPED_NOTHING;
}
static void keys_draw(const Typed *typed, const char *right, int lists /* L and R go to the other one */) {
    screen_box(0, 104, BOTTOM_WIDTH, SCREEN_HEIGHT - 104, PANEL);
    screen_box(0, 104, BOTTOM_WIDTH, 1, ORANGE);
    int end = screen_text(6, 110, 1, WHITE, typed->text);
    screen_box(end, 110, 2, LETTER, YELLOW);
    screen_text(BOTTOM_WIDTH - 6 - (int)strlen(right) * LETTER, 110, 1, GREY, right);
    screen_text(6, 126, 1, GREY, typed->capitals ? "A type B delete L/R Aa  SELECT done" : lists ? "B delete X clear L/R list SELECT done" : "A type  B delete  X clear  SELECT done");
    for (int row = 0; row < ROWS; row++)
        for (int column = 0; column < COLUMNS; column++) {
            char key[2] = {key_at(typed, row, column), 0};
            int chosen = row == keys.row && column == keys.column;
            if (!typed->capitals && key[0] >= 'a' && key[0] <= 'z') key[0] -= 'a' - 'A';
            button(column * KEY_WIDTH + 1, KEYS_Y + row * KEY_HEIGHT + 1, KEY_WIDTH - 2, KEY_HEIGHT - 2, chosen ? ORANGE : CHOSEN, key[0] == ' ' ? "___" : key);
        }
}

/* ---- the search ---- */
enum { TYPING_ENDS = 8 /* updates; building the list takes a moment */ };
/* two lists, each with its own text: 0 characters, 1 the moves of Special Move Storage */
static struct { unsigned list; int has_moves, of_moves /* the one that is typed for */; struct { int shown, total, waits; Typed typed; } lists[2]; } search = {
    .lists = {{.typed.most = MOST_TYPED}, {.typed.most = MOST_TYPED}}};

static void search_frame(void) {
    unsigned list = fusions_search_frame(&search.lists[0].shown, &search.lists[0].total);
    int has_moves = fusions_search_moves(&search.lists[1].shown, &search.lists[1].total);
    int is_new = list != search.list && list;       /* each list starts with everything */
    if (is_new || has_moves != search.has_moves) search.of_moves = has_moves;
    search.list = list;
    search.has_moves = has_moves;
    for (int i = 0; i < 2; i++) {
        if (is_new) search.lists[i].typed.length = search.lists[i].typed.text[0] = search.lists[i].waits = 0;
        if (search.lists[i].waits && !--search.lists[i].waits && list) fusions_search_set(i, search.lists[i].typed.text);
    }
}
static int keyboard_input(const Input *input) {
    if (search.has_moves && input->pressed & (KEY_L | KEY_R)) search.of_moves = !search.of_moves;
    int did = search.list ? keys_input(input, &search.lists[search.of_moves].typed) : TYPED_DONE;
    if (did == TYPED_CHANGED) search.lists[search.of_moves].waits = TYPING_ENDS;
    else if (did) open = NOTHING;
    return MENU_HIDES;
}
static void keyboard_draw(void) {
    char text[48];
    int shown = search.lists[search.of_moves].shown, total = search.lists[search.of_moves].total;
    if (search.has_moves) snprintf(text, sizeof text, "%s %d/%d", search.of_moves ? "moves" : "people", shown, total);
    else snprintf(text, sizeof text, "%d of %d", shown, total);
    keys_draw(&search.lists[search.of_moves].typed, text, search.has_moves);
}

/* ---- the colour mixer ---- */
/* what a page's colours are for, as colour_names of recompiler/src/main.rs */
static const char *const *part_names(unsigned page, const char **title) {
    static const char *const skin[] = {"Skin"}, *const hair[] = {"Hair", "Hair 2"}, *const eyes[] = {"Eyes"},
        *const top[] = {"Gloves", "Top", "Top 2"}, *const bottom[] = {"Bottom", "Bottom 2", "Boots", "Boots 2"},
        *const all[] = {"Gloves", "Top", "Top 2", "Bottom", "Bottom 2", "Boots", "Boots 2"};
    switch (page & 0xFF) {
    case 0xC: *title = "Skin color"; return skin;
    case 0xD: *title = "Hair color"; return hair;
    case 0xE: *title = "Eye color"; return eyes;
    case 10: *title = "Top color"; return top;
    case 0xB: *title = "Bottom color"; return bottom;
    }
    *title = "Outfit color";
    return all;
}
/* left the parts, right a field with all shades of the hue (more colour to the right, lighter to the top), below it the hues, then what was kept */
enum {
    MOST_CHANNELS = 8 /* more than custom_colours.c has */,
    PARTS_X = 4, PARTS_Y = 34, PART_WIDTH = 124, PART_HEIGHT = 18,
    FIELD_X = 136, FIELD_Y = 34, FIELD_WIDTH = 176, FIELD_HEIGHT = 96, FIELD_PIECE = 8,
    HUES_Y = 138, HUES_HEIGHT = 20,
    KEPT_X = 4, KEPT_Y = 180, KEPT_STEP = 39, KEPT_WIDTH = 36, KEPT_HEIGHT = 20,
    OUTFIT = 9 /* the category of a whole outfit, custom_colours.c */,
};
static struct {
    unsigned page;
    int channel_count, picked, picked_before, channel, kept;
    float now[MOST_CHANNELS][3], before[MOST_CHANNELS][3];
    float hsv[MOST_CHANNELS][3];
} mixer;

static void to_rgb(const float hsv[3], float rgb[3]) {
    for (int i = 0; i < 3; i++) {
        float place = hsv[0] * 6.0f + (i == 0 ? 0.0f : i == 1 ? 4.0f : 2.0f); /* red, green and blue peak a third apart */
        while (place >= 6.0f) place -= 6.0f;
        float full = 2.0f - (place > 3.0f ? 6.0f - place : place);
        full = full < 0.0f ? 0.0f : full > 1.0f ? 1.0f : full;
        rgb[i] = hsv[2] * (1.0f - hsv[1] * (1.0f - full));
    }
}
static void to_hsv(const float rgb[3], float hsv[3]) {
    float most = rgb[0], least = rgb[0], hue = 0.0f;
    for (int i = 1; i < 3; i++) {
        if (rgb[i] > most) most = rgb[i];
        if (rgb[i] < least) least = rgb[i];
    }
    float range = most - least;
    if (range > 0.0f) {
        if (most == rgb[0]) hue = (rgb[1] - rgb[2]) / range;
        else if (most == rgb[1]) hue = 2.0f + (rgb[2] - rgb[0]) / range;
        else hue = 4.0f + (rgb[0] - rgb[1]) / range;
        if (hue < 0.0f) hue += 6.0f;
    }
    hsv[0] = hue / 6.0f;
    hsv[1] = most > 0.0f ? range / most : 0.0f;
    hsv[2] = most;
}
static uint32_t colour_of(const float hsv[3]) {
    float rgb[3];
    to_rgb(hsv, rgb);
    return RGB((int)(rgb[0] * 255.0f + 0.5f), (int)(rgb[1] * 255.0f + 0.5f), (int)(rgb[2] * 255.0f + 0.5f));
}

static void mixer_frame(void) {
    int swatches;
    float none[3];
    mixer.page = fusions_colours_frame(&mixer.channel_count, mixer.now[0], &swatches, none, 0, &mixer.picked);
}
static void mixer_start(void) {
    open = MIXER;
    mixer.channel = 0;
    mixer.picked_before = mixer.picked;
    memcpy(mixer.before, mixer.now, sizeof mixer.before);
    for (int i = 0; i < mixer.channel_count; i++) to_hsv(mixer.now[i], mixer.hsv[i]);
}
static int mixer_input(const Input *input) {
    static int held;
    static unsigned page;
    if (!mixer.page || (page && page != mixer.page) || input->pressed & (KEY_A | KEY_SELECT)) {
        int chosen = mixer.page && input->pressed & KEY_A;
        page = 0;
        open = NOTHING;
        return chosen ? MENU_PASSES_ON : MENU_HIDES;    /* the game's own A keeps the colour (custom_colours.c, 0x3FDD18) */
    }
    page = mixer.page;
    if (input->pressed & KEY_B) {
        if (mixer.picked_before >= 0) fusions_colours_pick(mixer.picked_before);
        else for (int i = 0; i < mixer.channel_count; i++) fusions_colours_set(i, mixer.before[i][0], mixer.before[i][1], mixer.before[i][2]);
        page = 0;
        open = NOTHING;
        return MENU_HIDES;
    }
    /* L and R go through the parts, the arrows through the shades, with Y held through the hues */
    if (input->pressed & KEY_R) mixer.channel = (mixer.channel + 1) % mixer.channel_count;
    if (input->pressed & KEY_L) mixer.channel = (mixer.channel + mixer.channel_count - 1) % mixer.channel_count;
    if (input->tapped && touches(input, PARTS_X, PARTS_Y, PART_WIDTH, mixer.channel_count * PART_HEIGHT)) mixer.channel = (input->y - PARTS_Y) / PART_HEIGHT;
    float *hsv = mixer.hsv[mixer.channel], wanted[3];
    memcpy(wanted, hsv, sizeof wanted);
    if (input->held & (KEY_LEFT | KEY_RIGHT | KEY_UP | KEY_DOWN)) {
        int steps = ++held > 20 ? 4 : held > 8 ? 2 : held == 1 || held > 5; /* one step a press, faster and faster when held */
        float step = (float)steps / 255.0f;
        if (input->held & KEY_Y) {
            if (input->held & (KEY_RIGHT | KEY_UP)) wanted[0] += step;
            else wanted[0] -= step;
            if (wanted[0] < 0.0f) wanted[0] += 1.0f;
            if (wanted[0] > 1.0f) wanted[0] -= 1.0f;
        } else {
            if (input->held & KEY_RIGHT) wanted[1] += step;
            if (input->held & KEY_LEFT) wanted[1] -= step;
            if (input->held & KEY_UP) wanted[2] += step;
            if (input->held & KEY_DOWN) wanted[2] -= step;
        }
    } else held = 0;
    /* a stroke that began in the field or in the hues stays with it */
    static int stroke;
    enum { NOWHERE, IN_FIELD, IN_HUES };
    if (input->tapped) stroke = touches(input, FIELD_X, FIELD_Y, FIELD_WIDTH, FIELD_HEIGHT) ? IN_FIELD
                              : touches(input, FIELD_X, HUES_Y, FIELD_WIDTH, HUES_HEIGHT) ? IN_HUES : NOWHERE;
    if (input->touched && stroke == IN_FIELD) {
        wanted[1] = (float)(input->x - FIELD_X) / (FIELD_WIDTH - 1);
        wanted[2] = 1.0f - (float)(input->y - FIELD_Y) / (FIELD_HEIGHT - 1);
    }
    if (input->touched && stroke == IN_HUES) wanted[0] = (float)(input->x - FIELD_X) / (FIELD_WIDTH - 1);
    /* X keeps the colour in the next place, a touch takes one from there */
    if (input->pressed & KEY_X) {
        settings.colours[mixer.kept] = COLOUR_USED | colour_of(hsv);
        mixer.kept = (mixer.kept + 1) % COLOURS_KEPT;
    }
    if (input->tapped && touches(input, KEPT_X, KEPT_Y, COLOURS_KEPT * KEPT_STEP, KEPT_HEIGHT)) {
        uint32_t kept = settings.colours[(input->x - KEPT_X) / KEPT_STEP];
        if (kept & COLOUR_USED) {
            float rgb[3] = {(float)(kept >> 16 & 255) / 255.0f, (float)(kept >> 8 & 255) / 255.0f, (float)(kept & 255) / 255.0f};
            to_hsv(rgb, wanted);
        } else mixer.kept = (input->x - KEPT_X) / KEPT_STEP;
    }
    for (int i = 0; i < 3; i++) wanted[i] = wanted[i] < 0.0f ? 0.0f : wanted[i] > 1.0f ? 1.0f : wanted[i];
    if (memcmp(wanted, hsv, sizeof wanted)) {
        float rgb[3];
        memcpy(hsv, wanted, sizeof wanted);
        to_rgb(hsv, rgb);
        fusions_colours_set(mixer.channel, rgb[0], rgb[1], rgb[2]);
    }
    return MENU_HIDES;
}
static void mixer_draw(void) {
    char text[48];
    const char *title, *const *names = part_names(mixer.page, &title);
    const float *now = mixer.hsv[mixer.channel];
    uint32_t colour = colour_of(now);
    screen_box(0, 0, BOTTOM_WIDTH, SCREEN_HEIGHT, PANEL);
    screen_text(8, 6, 1, ORANGE, title);
    snprintf(text, sizeof text, "R%d G%d B%d", (int)(colour >> 16 & 255), (int)(colour >> 8 & 255), (int)(colour & 255));
    screen_text(BOTTOM_WIDTH - 8 - (int)strlen(text) * LETTER, 6, 1, WHITE, text);
    if ((mixer.page & 0xFF) == OUTFIT) screen_text(8, 20, 1, GREY, "One piece: a color can be on all of it");
    /* seen with the outfit of an EX fusion, with the game's own swatches too */
    else if ((mixer.page & 0xFF) == 10) screen_text(8, 20, 1, GREY, "\"Top 2\" can be on the bottom too");
    for (int i = 0; i < mixer.channel_count; i++) {
        int y = PARTS_Y + i * PART_HEIGHT;
        if (i == mixer.channel) screen_box(PARTS_X, y, PART_WIDTH, PART_HEIGHT - 2, CHOSEN);
        screen_box(PARTS_X + 4, y + 2, 28, PART_HEIGHT - 6, colour_of(mixer.hsv[i]));
        screen_text(PARTS_X + 38, y + 4, 1, i == mixer.channel ? WHITE : GREY, names[i]);
    }
    for (int x = 0; x < FIELD_WIDTH; x += FIELD_PIECE)
        for (int y = 0; y < FIELD_HEIGHT; y += FIELD_PIECE) {
            float shade[3] = {now[0], (float)x / (FIELD_WIDTH - FIELD_PIECE), 1.0f - (float)y / (FIELD_HEIGHT - FIELD_PIECE)};
            screen_box(FIELD_X + x, FIELD_Y + y, FIELD_PIECE, FIELD_PIECE, colour_of(shade));
        }
    int at_x = FIELD_X + (int)(now[1] * (FIELD_WIDTH - 1)), at_y = FIELD_Y + (int)((1.0f - now[2]) * (FIELD_HEIGHT - 1));
    screen_box(at_x - 6, at_y - 6, 13, 13, BLACK);
    screen_box(at_x - 5, at_y - 5, 11, 11, WHITE);
    screen_box(at_x - 3, at_y - 3, 7, 7, colour);
    for (int x = 0; x < FIELD_WIDTH; x += 4) {
        float hue[3] = {(float)x / (FIELD_WIDTH - 4), 1.0f, 1.0f};
        screen_box(FIELD_X + x, HUES_Y, 4, HUES_HEIGHT, colour_of(hue));
    }
    at_x = FIELD_X + (int)(now[0] * (FIELD_WIDTH - 1));
    screen_box(at_x - 2, HUES_Y - 2, 5, HUES_HEIGHT + 4, BLACK);
    screen_box(at_x - 1, HUES_Y - 1, 3, HUES_HEIGHT + 2, WHITE);
    screen_text(8, KEPT_Y - 12, 1, GREY, "Kept (touch one to use it)");
    for (int i = 0; i < COLOURS_KEPT; i++) {
        int x = KEPT_X + i * KEPT_STEP;
        screen_box(x, KEPT_Y, KEPT_WIDTH, KEPT_HEIGHT, i == mixer.kept ? WHITE : GREY);
        screen_box(x + 1, KEPT_Y + 1, KEPT_WIDTH - 2, KEPT_HEIGHT - 2, settings.colours[i] & COLOUR_USED ? settings.colours[i] & 0xFFFFFF : PANEL);
    }
    screen_text(8, 208, 1, GREY, "L/R part  arrows shade  Y+arrows hue");
    screen_text(8, 222, 1, WHITE, "A use it   B undo   X keep");
}

/* ---- lists of our own: the menu, the mods, the test save ---- */
enum { LINES_Y = 40, LINE_HEIGHT = 20 };
/* moves in a list of `count` lines; 1: something is to be done with the line */
static int list_input(const Input *input, uint32_t pressed, int *line, int count) {
    if (pressed & KEY_DOWN) *line = (*line + 1) % count;
    if (pressed & KEY_UP) *line = (*line + count - 1) % count;
    int tapped = input->tapped && touches(input, 0, LINES_Y, BOTTOM_WIDTH, count * LINE_HEIGHT);
    if (tapped) *line = (input->y - LINES_Y) / LINE_HEIGHT;
    return tapped || pressed & (KEY_A | KEY_LEFT | KEY_RIGHT);
}
static void list_begin(const char *title, const char *beside) {
    screen_box(0, 0, BOTTOM_WIDTH, SCREEN_HEIGHT, PANEL);
    int end = screen_text(8, 10, 1, ORANGE, title);
    screen_text(end + LETTER, 10, 1, GREY, beside);
}
static void list_end(const char *buttons) {
    if (settings_failed) screen_text(8, 222, 1, ORANGE, "Could not save to the SD card!");
    else screen_text(8, 222, 1, WHITE, buttons);
}

enum { TO_MODS, TO_CHEATS, TO_EDITOR, TO_TEST, TO_ONLINE, MENU_LINES };
static int menu_line;
static struct { const char *wanted, *problem; struct lua_page page; int shown, fresh; Typed typed; } scripts;

static int menu_input(const Input *input) {
    uint32_t pressed = repeated(input);
    if (pressed & (KEY_B | KEY_SELECT | KEY_START)) open = NOTHING;
    else if (list_input(input, pressed & ~(uint32_t)(KEY_LEFT | KEY_RIGHT), &menu_line, MENU_LINES)) {
        if (menu_line == TO_MODS) open = MODS;
        else if (menu_line == TO_TEST) open = TEST;
        else if (menu_line == TO_ONLINE) settings.nearby = !settings.nearby;
        else {
            open = SCRIPTS;
            scripts.wanted = menu_line == TO_CHEATS ? "cheats" : "save";
            scripts.problem = 0;
            scripts.shown = 0;
        }
    }
    return MENU_HIDES;
}
static void menu_draw(void) {
    static const char *const labels[MENU_LINES] = {"Mods on and off", "Cheats", "Save Editor", "Test save", "Play online"};
    list_begin("Dragon Ball Fusions Mods", console_version);
    for (int i = 0; i < MENU_LINES; i++)
        row_draw(LINES_Y + i * LINE_HEIGHT, LINE_HEIGHT, i == menu_line, labels[i],
            i == TO_TEST && settings_test ? "in use" : i == TO_ONLINE ? settings.nearby ? "off" : "on" : "", i == TO_ONLINE && settings.nearby ? GREY : YELLOW);
    if (menu_line == TO_ONLINE) note_draw(170, GREY, settings.nearby ? "Local Multiplayer only finds other 3DS consoles nearby." : "Local Multiplayer finds players over the internet. Not encrypted.");
    else note_draw(170, GREY, "Pictures of characters are made by the PC program, not here.");
    list_end("A open   B close");
}

static int mods_line;
static int mods_input(const Input *input) {
    uint32_t pressed = repeated(input);
    if (pressed & (KEY_B | KEY_SELECT | KEY_START)) open = pressed & KEY_B ? MENU : NOTHING;
    else if (list_input(input, pressed, &mods_line, FEATURE_COUNT)) settings.off ^= 1u << mods_line;
    return MENU_HIDES;
}
static void mods_draw(void) {
    list_begin("Mods", "");
    for (int i = 0; i < FEATURE_COUNT; i++) {
        int off = settings.off >> i & 1;
        row_draw(LINES_Y + i * LINE_HEIGHT, LINE_HEIGHT, i == mods_line, features[i].label, off ? "off" : "on", off ? GREY : YELLOW);
    }
    screen_text(8, 204, 1, GREY, "From the next start of the game on.");
    list_end("A change   B back");
}

static int test_line;
static int test_input(const Input *input) {
    uint32_t pressed = repeated(input);
    if (pressed & (KEY_B | KEY_SELECT | KEY_START)) open = pressed & KEY_B ? MENU : NOTHING;
    else if (list_input(input, pressed, &test_line, 2)) {
        if (!test_line) settings.test_save = !settings.test_save;
        else settings.test_next = (settings.test_next + (pressed & KEY_LEFT ? 2 : 1)) % 3;
    }
    return MENU_HIDES;
}
static void test_draw(void) {
    static const char *const next[] = {"go on with it", "start a new one", "copy my real save"};
    list_begin("Test save", settings_test ? "(in use now)" : "(now: your real save)");
    row_draw(LINES_Y, LINE_HEIGHT, test_line == 0, "Use the test save", settings.test_save ? "on" : "off", settings.test_save ? YELLOW : GREY);
    row_draw(LINES_Y + LINE_HEIGHT, LINE_HEIGHT, test_line == 1, "And then", next[settings.test_next % 3], settings.test_save ? YELLOW : GREY);
    note_draw(100, GREY, "From the next start of the game on. The title screen says TEST SAVE then.");
    note_draw(130, GREY, "Your real save is not touched meanwhile. The test save is on the SD card:");
    screen_text(8, 156, 1, GREY, "/3ds/DBFusions_test");
    if (settings.test_next) note_draw(176, ORANGE, "The test save there is now gets replaced.");
    list_end("A change   B back");
}

/* ---- cheats and Save Editor: lists made by console/pages.lua ---- */
static void scripts_problem(void) { scripts.problem = lua_problem(); }

/* "Are you sure?" of a page, with what it is about below */
static const char *page_question(void) {
    static char text[sizeof scripts.page.title + sizeof scripts.page.note];
    snprintf(text, sizeof text, scripts.page.note[0] ? "%s\n%s" : "%s", scripts.page.title, scripts.page.note);
    return text;
}

static int scripts_input(const Input *input) {
    uint32_t pressed = repeated(input);
    int ready = lua_ready();
    if (scripts.problem || ready < 0) {
        if (!scripts.problem) scripts_problem();
        if (input->pressed || input->tapped) {
            /* a list that is still there can go on */
            if (scripts.shown && ready > 0) scripts.problem = 0;
            else open = MENU;
        }
        return MENU_HIDES;
    }
    if (pressed & (KEY_SELECT | KEY_START) || (!ready && pressed & KEY_B)) {
        open = pressed & KEY_B ? MENU : NOTHING;
        return MENU_HIDES;
    }
    if (!ready) return MENU_HIDES;
    if (scripts.wanted) {
        const char *wanted = scripts.wanted;
        scripts.wanted = 0;
        scripts.fresh = 0;
        if (!lua_page_open(wanted)) {
            scripts_problem();
            return MENU_HIDES;
        }
    }
    enum { LINES_AT = 26, LINE = 18, REFRESH = 30 /* updates; the values can change without us */ };
    int key = 0, amount = 0, far = input->held & (KEY_L | KEY_R) ? 10 : 1;
    if (pressed & KEY_UP) key = PAGE_MOVE, amount = -(far > 1 ? PAGE_LINES : 1);
    else if (pressed & KEY_DOWN) key = PAGE_MOVE, amount = far > 1 ? PAGE_LINES : 1;
    else if (pressed & KEY_LEFT) key = PAGE_CHANGE, amount = -far;
    else if (pressed & KEY_RIGHT) key = PAGE_CHANGE, amount = far;
    else if (pressed & KEY_A) key = PAGE_OPEN;
    else if (pressed & KEY_B) key = PAGE_BACK;
    else if (pressed & KEY_X) key = PAGE_SEARCH;
    else if (input->tapped && scripts.page.asks) {
        int answer = popup_touched(page_question(), input->x, input->y);
        if (answer == POPUP_NO) key = PAGE_BACK;
        else if (answer == POPUP_YES) {
            lua_page_key(PAGE_MOVE, -PAGE_LINES);
            key = PAGE_OPEN;
        }
    } else if (input->tapped && touches(input, 0, LINES_AT, BOTTOM_WIDTH, PAGE_LINES * LINE)) key = PAGE_TAP, amount = (input->y - LINES_AT) / LINE + 1;
    if (key) {
        int on = lua_page_key(key, amount);
        if (!on) open = MENU;
        if (on < 0) scripts_problem();
        if (on <= 0) return MENU_HIDES;
    }
    if (key || --scripts.fresh <= 0) {
        scripts.fresh = REFRESH;
        scripts.shown = lua_page_show(&scripts.page);
        if (!scripts.shown) scripts_problem();
        else if (scripts.page.typing) {
            Typed *typed = &scripts.typed;
            open = TYPING;
            typed->most = scripts.page.most_typed < MOST_TYPED ? scripts.page.most_typed : MOST_TYPED;
            snprintf(typed->text, (unsigned)typed->most + 1, "%s", scripts.page.typed);
            typed->length = (int)strlen(typed->text);
            typed->capitals = 1;
            typed->upper = !typed->length;
        }
    }
    return MENU_HIDES;
}
static int typing_input(const Input *input) {
    int did = keys_input(input, &scripts.typed);
    if (did != TYPED_DONE && did != TYPED_LEFT) return MENU_HIDES;
    open = SCRIPTS;
    scripts.fresh = 0;
    if (!lua_page_typed(did == TYPED_DONE ? scripts.typed.text : 0)) scripts_problem();
    return MENU_HIDES;
}
static void scripts_draw(void) {
    enum { LINES_AT = 26, LINE = 18 };
    char text[24];
    const struct lua_page *page = &scripts.page;
    if (scripts.problem || !scripts.shown) {
        list_begin(scripts.problem ? "That did not work" : "One moment...", "");
        if (scripts.problem) {
            note_draw(60, WHITE, scripts.problem);
            screen_text(8, 222, 1, WHITE, "B back");
        }
        return;
    }
    list_begin(page->asks ? "" : page->title, "");
    if (page->asks) {
        popup_question(page_question(), page->line == 1);
        return;
    }
    if (page->count > PAGE_LINES) {
        snprintf(text, sizeof text, "%d/%d", page->line, page->count);
        screen_text(BOTTOM_WIDTH - 8 - (int)strlen(text) * LETTER, 10, 1, GREY, text);
    }
    for (int i = 0; i < PAGE_LINES && page->first + i <= page->count; i++)
        row_draw(LINES_AT + i * LINE, LINE, page->first + i == page->line, page->lines[i].label, page->lines[i].value, YELLOW);
    if (!page->count) screen_text(8, LINES_AT + 6, 1, GREY, "(nothing found)");
    note_draw(194, GREY, page->note);
    screen_text(8, 224, 1, WHITE, "A choose  B back  <> change  L/R fast");
}

/* ---- */
int menus_input(const Input *input) {
    asked = fusions_cutscene_frame(input->held != 0);
    search_frame();
    mixer_frame();
    if (notice.updates) notice.updates--;
    switch (open) {
    case QUESTION: return question_input(input);
    case KEYBOARD: return keyboard_input(input);
    case MIXER: return mixer_input(input);
    case MENU: return menu_input(input);
    case MODS: return mods_input(input);
    case TEST: return test_input(input);
    case SCRIPTS: return scripts_input(input);
    case TYPING: return typing_input(input);
    }
    if (input->pressed & KEY_SELECT && (input->held & (KEY_L | KEY_R)) == (KEY_L | KEY_R)) open = MENU;
    else if (input->pressed & KEY_START && asked) open = QUESTION, yes_chosen = 1;
    else if (input->pressed & KEY_SELECT && mixer.page) mixer_start();
    else if (input->pressed & KEY_SELECT && search.list) open = KEYBOARD;
    return open ? MENU_HIDES : MENU_CLOSED;
}

int menus_open(void) { return open || mixer.page || search.list || notice.updates; }

void menus_draw(void) {
    char text[64];
    switch (open) {
    case QUESTION: question_draw(); return;
    case KEYBOARD: keyboard_draw(); return;
    case MIXER: mixer_draw(); return;
    case MENU: menu_draw(); return;
    case MODS: mods_draw(); return;
    case TEST: test_draw(); return;
    case SCRIPTS: scripts_draw(); return;
    case TYPING: keys_draw(&scripts.typed, "", 0); return;
    }
    if (notice.updates) hint(notice.text);
    else if (mixer.page) hint("SELECT: mix a color");
    else if (search.list && search.lists[search.of_moves].typed.length) {
        snprintf(text, sizeof text, "SELECT: \"%s\" %d of %d", search.lists[search.of_moves].typed.text, search.lists[search.of_moves].shown,
                 search.lists[search.of_moves].total);
        hint(text);
    } else if (search.list) hint("SELECT: search");
}

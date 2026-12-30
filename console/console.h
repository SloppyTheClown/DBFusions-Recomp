/* The console's own parts (README.md): buttons, text on the screens, settings on the SD card. */
#pragma once
#include <stdint.h>

/* nn::hid's button bits, as the game gets them */
enum {
    KEY_A = 1 << 0, KEY_B = 1 << 1, KEY_SELECT = 1 << 2, KEY_START = 1 << 3, KEY_RIGHT = 1 << 4, KEY_LEFT = 1 << 5, KEY_UP = 1 << 6,
    KEY_DOWN = 1 << 7, KEY_R = 1 << 8, KEY_L = 1 << 9, KEY_X = 1 << 10, KEY_Y = 1 << 11,
};
/* one update of the game: what is held, what was pressed since the last one, and where the touch screen is touched */
typedef struct { uint32_t held, pressed; int touched, tapped, x, y; } Input;

/* menus.c, called by frame.c */
enum { MENU_CLOSED, MENU_HIDES /* the game must not see this input */, MENU_PASSES_ON /* it gets even what was pressed in a menu */ };
int menus_input(const Input *input);    /* one of these */
int menus_open(void);                   /* is there something to draw on the bottom screen */
void menus_draw(void);

/* screen.c: draws into the picture that is about to be shown */
enum { TOP_WIDTH = 400, BOTTOM_WIDTH = 320, SCREEN_HEIGHT = 240, LETTER = 8 };
#define RGB(r, g, b) ((uint32_t)(r) << 16 | (uint32_t)(g) << 8 | (uint32_t)(b))
enum { WHITE = 0xFFFFFF, BLACK = 0, YELLOW = 0xFFD84A, GREY = 0x9A9AA8, PANEL = 0x14182C, CHOSEN = 0x2C4C8C, ORANGE = 0xFF8A1E };
void screen_begin(uint32_t picture, uint32_t line, uint32_t format, int width);
void screen_box(int x, int y, int width, int height, uint32_t colour);
int screen_text(int x, int y, int scale, uint32_t colour, const char *text); /* scale 1 = 8 dots a letter; gives where the next one would be */
void screen_blend(int x, int y, uint32_t colour, int opacity); /* one dot mixed with what is there, 0 to 255: only for edges and letters */
void screen_flash(float strength);
uint32_t screen_drawn(uint32_t *start); /* size and start of the part drawn into, for the caches; 0 when nothing was drawn */

/* popup.c: questions and notes that look like the game's own, on the bottom screen. Whatever comes up in the game uses them */
enum { POPUP_NOTHING, POPUP_YES, POPUP_NO };
void popup_question(const char *text, int yes); /* its lines end with \n; yes: that answer is chosen */
int popup_touched(const char *text, int x, int y); /* the answer at that place */
void popup_note(const char *text);
int popup_text_width(const char *text);

/* settings.c: /3ds/DBFusions_mods.bin on the SD card. New ones go to the end, an older file has 0 for them */
enum { FEATURE_COUNT = 8, CHEATS_ON = 32, COLOURS_KEPT = 8, COLOUR_USED = 1 << 24 /* above 0xRRGGBB */ };
enum { TEST_KEEP, TEST_NEW, TEST_COPY };        /* what the next start does with the test save */
extern struct settings {
    uint32_t magic, off, censored;
    uint32_t test_save, test_next;              /* both count from the next start */
    uint32_t starts, saved[2];                  /* test_save.c's log: a number for what the save and the test save had in them last */
    uint32_t cheats[CHEATS_ON];                 /* CRC-32 of the names of those that are on, 0: nothing there */
    uint32_t colours[COLOURS_KEPT];
    uint32_t was_online;                        /* "Play online" when it was off by default, no longer read */
    uint32_t nearby;                            /* wireless.c: Local Multiplayer is the console's own wireless, "Play online" is off */
} settings;
extern const struct feature { const char *name, *label; } features[FEATURE_COUNT];
extern int settings_failed;             /* the SD card didn't take them */
int settings_load(void);                /* 1 when they are there */
void settings_frame(void);              /* saves them when they changed */
extern int settings_test;               /* test_save.c: this start has the test save */

/* files.c: whole files of the SD card */
int file_read(const char *path, void *to, uint32_t size);           /* how much, below 0: there is none */
int file_write(const char *path, const void *from, uint32_t size);  /* 1: it worked */

/* frame.c */
extern uint32_t console_held;           /* the buttons, as the player holds them */
uint32_t console_ticks(void);           /* 268 a microsecond */
void console_notice(const char *text);  /* menus.c: a line on the bottom screen for a while */

/* lua_host.c: the port's Lua scripts, and the lists cheats/lua/console/pages.lua makes for the menus */
enum { PAGE_LINES = 9 };
enum { PAGE_MOVE = 1, PAGE_CHANGE, PAGE_OPEN, PAGE_BACK, PAGE_SEARCH, PAGE_TAP /* a line that is shown, from 1 */ };
struct lua_page {
    char title[40], note[80], typed[32];
    int count, first, line, typing, most_typed;
    int asks;                           /* it is a question: line 1 is Yes and line 2 No */
    struct { char label[40], value[40]; } lines[PAGE_LINES];
};
void lua_frame(void);
int lua_ready(void);                    /* 1, 0: not yet, -1: it can't (lua_problem) */
const char *lua_problem(void);
int lua_page_open(const char *which);
int lua_page_key(int key, int amount);  /* 1, 0: the page is closed, -1: lua_problem */
int lua_page_typed(const char *text);   /* 0: nothing */
int lua_page_show(struct lua_page *page);
/* lua_memory.c */
void lua_memory_start(void);
void *lua_memory(void *unused, void *data, __SIZE_TYPE__ old_size, __SIZE_TYPE__ size);
uint32_t lua_memory_most(void);

void join_frame(void);                  /* join.c */

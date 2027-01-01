/* Mod: with only the top screen shown (Zakuro's "Top only" arrangement), the title screen's menus and the answers to pick
 * from in a conversation are drawn on that screen too. The game has them on the bottom screen, which nobody sees then.
 * Any other arrangement leaves the game as it was. Addresses and offsets are v2.2.0's; README.md says where each was found.
 *
 *   FUSIONS_OVERRIDE=original   the mod stays out of the way
 *   FUSIONS_ONE_SCREEN=1        as if only the top screen was shown, for tests without a window. =<n>: only until the n-th picture
 *   FUSIONS_SCREEN_LOG=1        what it did, on stderr, LOG_LIMIT lines at most */
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { LOG_LIMIT = 200 };
/* pictures of the top screen in which the menu counts as on after its last update */
enum { ON_FRAMES = 4 };
/* The field's state, and in it the byte that 0x43AAD4 gives the game: is this place indoors (0 outside and on the first field, 1 in the
 * ship, 2026-12-23) */
#define FIELD_STATE 0x006FCDF4u
enum { FIELD_PLACE = 0x4988, PLACE_INDOORS = 0x35E0 };

/* ---- the title scene's menu: a stack of pages, and the layouts they are made of ---- */
enum {
    MENU_CLASS = 0x6D8834,
    MENU_FIRST_PAGE = 0x30,         /* hash of the page it was opened with */
    MENU_DEPTH = 0x508,
    MENU_PAGE = 0x448,              /* the first page's object; the hash is behind it */
    PAGE_STATE = 0x2C,              /* a byte: 3 to 5 it ends, 7 to 9 another page covers it */
    PAGE_IS_SHOWN = 2,
    WARP_STAYS_AFTER = 3,
    MENU_MOST_PAGES = 8,
    MENU_PAGE_HASH = 0x44C,         /* of the lowest entry */
    MENU_PAGE_SIZE = 0x18,
    MENU_LAYOUTS = 0x1008,          /* pointers, zero or a layout */
    MENU_LAYOUT_COUNT = 16,

    LAYOUT_ROOT = 0x08,
    LAYOUT_HASH = 0x10C,
    LAYOUT_ORDER = 0x110,           /* as the game chose it */
    LAYOUT_PAGE_DEPTH = 0x114,
    LAYOUT_FLAGS = 0x118,
    LAYOUT_IS_TOP = 1,
    LAYOUT_IN_USE = 2,
};
#define START_PAGE 0xCCA336D1u      /* the logo and "Press Button To Start!"; the main menu takes its place */
#define MAIN_MENU_PAGE 0xB6F5052Bu  /* a new menu begins with it after the Multiplayer room */
/* the start page's layouts; these names are only unique within one page */
#define LOGO_PICTURE "Model_title_logo01"
#define LOGO_LAYOUT 0x1ED91FCAu     /* top screen: logo, copyright, version. Stays there under the main menu */
#define PRESS_LAYOUT 0x895F72A4u    /* bottom screen: "Press Button To Start!" */

/* The title scene's step 0x4FD8B8 makes its menu (0x4FDA28 calls 0x3711A0); over 50 other places make a menu of the same class. The
 * step's own code differs in the versions before the update, so this counts from the function in front of it, which all of them
 * have: the call is 0x28C or 0x2A8 behind that, the next one 0xC60 or more (checked in the code.bin of all six versions). */
#define BEFORE_TITLE_STEP 0x004FD780u
enum { TITLE_STEP_REACH = 0x340 };

/* ---- panes ---- */
enum {
    PANE_PARENT = 0x04,             /* 0 for a tree's root */
    PANE_FIRST_CHILD = 0x08,        /* this and the next point at the other pane's +4 */
    PANE_NEXT = 0x0C,
    PANE_NAME = 0x18,
    PANE_X = 0x68, PANE_Y = 0x6C,   /* floats, from the parent's middle, down is more */
    PANE_WIDTH = 0x70, PANE_HEIGHT = 0x74,
    PANE_SCALE_X = 0x78, PANE_SCALE_Y = 0x7C,
    PANE_SHOWN = 0x170,             /* bit 0, set by 0x53BC50 */
    PANE_SEEN_ALPHA = 0x18C,        /* float, 0 to 1: its own and its parents' */
    PANE_MOST_CHILDREN = 32,
    MODEL_CLASS = 0x6DF210,         /* a pane with a 3D model */
    MODEL_SCALING = 0x2BC,          /* its bits, 0x542924 reads them: */
    SCALE_DEPTH_TOO = 0x40,         /* the scale across counts for all three directions, else the depth stays as it is */
    PICTURE_ITEM = 0x290,           /* what draws a picture, in its pane, */
    PICTURE_CLASS = 0x6DF488,       /* and its class */
    OUT_OF_PICTURE = 1000,
};

/* ---- drawing: one list of items for both screens, sorted by their order, which 0x559880 goes through group by group ---- */
#define BOTTOM_MENUS 0x01600000u    /* the bottom screen's flat menus: bit 24 is the screen, the rest of the upper half the group */
/* 0x3F3C78 gives a layout 0x600800, 0x100 more for each one of the page before it and 0x2400 for each page below */
/* the bottom screen's background: clouds on the title, the field's map and texts in a conversation (the black there is a picture of
 * the answers' own layout, see covers_all). The top screen has a scene of its own there */
#define BACKGROUND_ORDER 0x01600800u
enum {
    DRAWER_LIST = 0x50C,
    LIST_FIRST = 0x04,              /* this and the next point at the item's +4 */
    LIST_SHOWN = 0x14,              /* bits; an item is drawn when all it needs are there */
    LIST_MOST_ITEMS = 20000,
    ITEM_NODE = 0x04, ITEM_NEXT = 0x08, ITEM_ORDER = 0x0C, ITEM_NEEDS = 0x14,
    ITEM_DRAW = 0x08,               /* in its class */
    ITEM_PANE = 0x28,               /* a picture's */
    ITEM_OF = 0x24,                 /* some items: the thing that they draw */
};
/* what 0x13B44C gives for screen 0 and 1 */
#define TOP_SCREEN 0x007737C0u
#define BOTTOM_SCREEN 0x007737DCu
enum {
    SCREEN_WIDTH = 0x08,            /* the drawing of a picture, 0x547144, leaves out what is beside this */
    SCREEN_FLAT_CAMERA = 0x10,
};
enum { TOP_COLUMNS = 400, BOTTOM_COLUMNS = 320, BOTTOM_LINES = 240 };

/* ---- the touch object at *(0x6FEC40), read by 0x1134E4 and worked out by 0x11355C ---- */
enum { TOUCH_READ_BITS = 0x28, TOUCH_READ_X = 0x2C };

static struct {
    int wanted;                     /* only the top screen is shown: said by the port, every frame */
    int on;                         /* pictures left in which the title's menu counts as shown */
    int start_page;                 /* that menu shows "Press Button To Start!", which takes a touch anywhere */
    int waits;                      /* and for a conversation that waits without a text */
    int choices;                    /* the same for the answers of a conversation */
    uint32_t title_menu;            /* the menu the title scene made last */
    uint32_t last_menu;             /* updated last, of any scene */
    uint32_t dialogue;              /* the conversation that showed answers last */
    int radar;                      /* pictures left in which the field's map counts as running */
    int menu;                       /* the same for a menu of any scene, */
    uint32_t battle;                /* the tree of a battle's display, 0 without one */
    uint32_t battle_first_order;    /* the first order of its pictures */
    int battle_phase;               /* 0 close-ups and everything else, 1 turns, 2 a command is chosen */
    int faded;                      /* the screen is black, or on its way there or back */
    int indoors;                    /* the player walks here, everywhere else it flies */
    int forgets;                    /* "Special Move Learning" asks which move to forget: its list of characters is gone */
    int asks;                       /* a text or a question is above the page of the menu being placed */
    uint32_t page;                  /* the page on top of that menu, for fusions_one_screen_map and the pictures behind the lists */
    uint32_t below;                 /* the page below the texts and questions, or the same one */
    uint32_t kept_from, kept_to;    /* orders of the page below a question that are drawn all the same */
    int warp_asked;                 /* pictures left in which "Warp" stays out of sight after its question */
    int art_only;                   /* "Dragon Ball History" shows its pictures without the texts: until it is opened anew, */
    int history_seen;               /* the picture it was seen in last, */
    uint32_t held;                  /* and the buttons that were held there */
    int changing;                   /* the menu being placed is the changing room's */
    int busy;                       /* and for a conversation or a story scene */
    int pictures;                   /* of the top screen drawn until now */
    int no_scene;                   /* shown frames since the top screen's scene was drawn: the start of the game has none */
    int message;                    /* frames for which a message of the start counts as shown */
    uint32_t lowest_order;          /* a question is up: menus below this order wait unseen */
    int drew_menus;                 /* the top screen of this frame has the bottom one's menus */
    unsigned lines;
} screen;

static int enabled(void) {
    static int known = -1;
    if (known < 0) {
        const char *code = getenv("FUSIONS_OVERRIDE");
        known = !(code && !strcmp(code, "original"));
    }
    return known;
}

static int wanted(void) {
    static int tested = -1;
    if (tested < 0) {
        const char *until = getenv("FUSIONS_ONE_SCREEN");
        tested = !until ? 0 : atoi(until) == 1 ? INT_MAX : atoi(until);
    }
    return enabled() && (screen.pictures < tested || screen.wanted);
}

#define LOG(...) do { \
    static int logged = -1; \
    if (logged < 0) logged = getenv("FUSIONS_SCREEN_LOG") != 0; \
    if (logged && screen.lines < LOG_LIMIT) { screen.lines++; fprintf(stderr, "screen: " __VA_ARGS__); fflush(stderr); } \
} while (0)

/* A conversation's answers are in its menu, which says so by itself (screen.on). Until 2026-12-23 the conversation's own word was enough, and
 * then everything on the bottom screen came along, the black behind its text too. */
static int menus_on_top(void) { return wanted() && screen.on > 0; }

int fusions_one_screen_message(void);
static int battle_on_top(void);
float fusions_battle_flash(void); /* battle_camera.c */

/* for the port, once a shown frame: is only the top screen shown. The answer: does the top screen take touches now */
int fusions_one_screen_frame(int top_only) {
    screen.wanted = top_only;
    if (screen.no_scene < 1000) screen.no_scene++;
    if (screen.message > 0) screen.message--;
    return menus_on_top() || fusions_one_screen_message();
}

/* for the port, after the one above: before the title the game has nothing on the top screen but a warning and the makers' logos, and says on
 * the bottom one "No initialized save data detected" (it waits for a button there), "Saving..." and "Loading save data". Nothing of
 * that goes through 0x4F6C18, so the port shows the whole bottom screen on the top one meanwhile. (User 2026-12-23: a new save "took a
 * long time to load". It was waiting for that button, behind a black screen.) Never in a conversation, whose bottom screen is black: busy
 * only counts down while the top screen is drawn, so it still says so then. */
int fusions_one_screen_message(void) { return wanted() && screen.no_scene > 10 && screen.message > 0 && !screen.busy; }

/* for the port, once a shown frame after the one above: does the bottom screen show the field's map and nothing else that matters, so
 * that it goes into the corner of the top one: 1 for the field's map, 2 for a battle's round one */
int fusions_one_screen_map(void) {
    static int last;
    if (battle_on_top()) return 2;
    int shown = wanted() && screen.radar > 0 && screen.no_scene < 3 && !screen.faded && !screen.menu && !screen.busy && !screen.choices;
    if (shown != last) LOG("picture %d: map %s (radar %d faded %d menu %d busy %d choices %d)\n", screen.pictures, shown ? "shown" : "gone", screen.radar,
        screen.faded, screen.menu, screen.busy, screen.choices);
    last = shown;
    return shown;
}

/* Is the player flying about? Outdoors it always does: the circle pad turns the camera there and the D-pad moves, indoors the circle pad walks.
 * The port exchanged the two sticks for that from 2026-12-23 to 12-25. The controls are the console's again until there is a better idea
 * (user), so nothing asks for this now. */
int fusions_one_screen_flying(void) {
    return enabled() && screen.radar > 0 && !screen.indoors && !screen.faded && !screen.menu && !screen.busy && !screen.choices && !screen.battle;
}

/* skip_cutscene.c calls this before each update of a conversation (0x37A028) or a story scene (0x499828) */
void fusions_one_screen_busy(void) { screen.busy = ON_FRAMES; }

/* The update of the task "FieldCharaRadar", which draws the map: made by 0x449164, class 0x6DCA3C, its third function. */
RECOMP_OVERRIDE(0x00446194) {
    screen.radar = ON_FRAMES;
    uint32_t field = mem_read32(ctx, FIELD_STATE), place = field ? mem_read32(ctx, field + FIELD_PLACE) : 0;
    screen.indoors = !place || mem_read8(ctx, place + PLACE_INDOORS);
    TAIL_CALL(RECOMP_ORIGINAL(0x00446194));
}

static int is_title_menu(Context *ctx, uint32_t menu) {
    if (mem_read32(ctx, menu) != MENU_CLASS) return 0;
    /* its first page says so too: a saved state may be loaded into a program that never saw the menu being made */
    return menu == screen.title_menu || mem_read32(ctx, menu + MENU_FIRST_PAGE) == START_PAGE
        || mem_read32(ctx, menu + MENU_PAGE_HASH) == MAIN_MENU_PAGE || mem_read32(ctx, menu + MENU_PAGE_HASH) == START_PAGE;
}

/* makes a menu, r0 where */
RECOMP_OVERRIDE(0x003711A0) {
    if (ctx->r[14] - BEFORE_TITLE_STEP < TITLE_STEP_REACH) screen.title_menu = ctx->r[0];
    else if (screen.title_menu == ctx->r[0]) screen.title_menu = 0;
    TAIL_CALL(RECOMP_ORIGINAL(0x003711A0));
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

/* does this pane have the name; one that ends with a star stands for all that start like it */
static int is_named(Context *ctx, uint32_t pane, const char *name) {
    unsigned k = 0;
    while (name[k] && name[k] != '*' && mem_read8(ctx, pane + PANE_NAME + k) == (uint8_t)name[k]) k++;
    return name[k] == '*' || (!name[k] && !mem_read8(ctx, pane + PANE_NAME + k));
}

static uint32_t child_named(Context *ctx, uint32_t pane, const char *name) {
    uint32_t node = mem_read32(ctx, pane + PANE_FIRST_CHILD);
    for (int i = 0; node && i < PANE_MOST_CHILDREN; i++) {
        if (is_named(ctx, node - 4, name)) return node - 4;
        node = mem_read32(ctx, node - 4 + PANE_NEXT);
    }
    return 0;
}

/* the next pane beside this one with that name */
static uint32_t next_named(Context *ctx, uint32_t pane, const char *name) {
    uint32_t node = mem_read32(ctx, pane + PANE_NEXT);
    for (int i = 0; node && i < PANE_MOST_CHILDREN; i++) {
        if (is_named(ctx, node - 4, name)) return node - 4;
        node = mem_read32(ctx, node - 4 + PANE_NEXT);
    }
    return 0;
}

static void place(Context *ctx, uint32_t pane, float x, float y, float scale) {
    if (!pane) return;
    write_float(ctx, pane + PANE_X, x);
    write_float(ctx, pane + PANE_Y, y);
    write_float(ctx, pane + PANE_SCALE_X, scale);
    write_float(ctx, pane + PANE_SCALE_Y, scale);
}

/* The logo leaves room for "Press Button To Start!" above the copyright, or takes its own place again (the game's numbers). */
static void place_logo(Context *ctx, uint32_t root, int smaller) {
    uint32_t effects = child_named(ctx, root, "Null_0"), logo = child_named(ctx, root, LOGO_PICTURE);
    place(ctx, effects, smaller ? -6.4f : -8, smaller ? -50.8f : -24, smaller ? 0.8f : 1);
    place(ctx, logo, 0, smaller ? -46.8f : -19, smaller ? 0.8f : 1);
}

/* ---- where the parts of the two screens' menus go when both are drawn on the top one ----
 *
 * A menu is a stack of pages, a page has layouts for either screen, a layout is a tree of named panes. PLACES lists the panes to move:
 * the game's own place and ours. Before each update of a menu they get ours, or the game's again where ours is still written, so F2
 * works at any time and a saved state may be loaded with the other arrangement on: nothing has to be remembered. Only panes that no
 * animation moves can be here.
 * What there is to pick or press is at the left or the right edge of the screen, never in the middle, and beside the box of a text when there is
 * room (user, 2026-12-26: a rule for all of them). Only the tips are in the middle, as the user picked them.
 * Places are from the parent's middle, right and down are more; a layout's root is in pixels of the screen. Scale 0 hides: a pane that
 * is really switched off stops its animations, and the page waits for those.
 *
 * The game's places are from FUSIONS_SCREEN_DUMP (screen_dump.c), v2.2.0. */
/* pages, by the hash of their name. The first entry that fits a pane counts: a page's own, the menu's it is in, any */
#define ANY_PAGE 0
#define MESSAGE_PAGE 0x3FF5896Cu    /* a text over whatever is below it, with or without answers */
#define ALLY_PAGE 0x837920D1u       /* a character's values, here for a new ally */
#define NOTICES_PAGE 0x18CBF136u    /* the notifications after loading come up above this one */
#define RACE_PAGE 0x5586C692u
#define GENDER_PAGE 0xCC8F9728u
#define WARP_LEAVES 5u               /* not the game's either: the page "Warp" right after its question, until it is certain that the page stays */
#define MOVES_ASKS 3u                /* and "Special Move Storage" while it asks what to do with one */
#define EMPTY_WAIT 4u                /* a conversation that waits for a button without a text, see fusions_one_screen_waits */
#define CHANGING_ROOM 1u             /* not the game's: the same menu for clothes and the like, it has no line for the race */
#define CREATION_MENU 0x56DB2348u   /* the first page of the character's creation; every choice has a page of its own above it */
#define PHOTO_FUSION_PAGE 0x94D94220u
#define ROOM_PAGE 0xE0B19D16u       /* the Multiplayer room */
#define HISTORY_ART 7u               /* "Dragon Ball History" with its texts put away, in the list and in a story, */
#define HISTORY_STORY 8u             /* and while a story is read */
#define ROOM_PAGES 6u                /* not the game's: the room and the pages of choices after it, see is_room_page */
#define LOCAL_PAGE 0xEAB27167u      /* "Local Multiplayer": battle or trade, */
#define ONLINE_PAGE 0x7B486264u     /* the other two of the table 0x5E3A4C, */
#define RANKING_PAGE 0x7BC2EA95u
#define FIND_OPPONENT_PAGE 0xC38A745Du /* "Select Opponent": those who wait, and "Wait for opponent." */
#define FIND_PARTNER_PAGE 0x4ADD79BAu  /* "Trading Partner", the same for a trade */
#define OPPONENT_PAGE 0xFEE94331u   /* "Opponent Name": who waits for whom, above the room */
#define PARTNER_PAGE 0x7ACF44A8u    /* "Trading Partners", the same for a trade */
#define STAGE_PAGE 0x846139C4u      /* "Stage Select" before a multiplayer battle */
#define BATTLE_TEAM_PAGE 0x8D4B083Au /* and "Select team!", with the title "Team Edit" */
#define TEAMS_PAGE 0xC2C3A4A8u      /* "Team Edit" of the machine in the base: which team, */
#define SWITCH_PAGE 0xE28027B6u     /* and "Switch Characters", who is in it */
#define TRADE_PAGE 0x7CB147F6u      /* "Special Move Trading": whose move to give */
#define TRADE_MOVE_PAGE 0xB26C9162u /* which of its moves, with the layouts of forgetting one in LEARN_PAGE, */
#define TRADE_CHECK_PAGE 0xA0109652u /* and both moves: "Trade if it looks good!" */
#define TITLES_PAGE 0x9D1F9FF0u     /* "Change Title", which takes the room's place */
#define OPTIONS_PAGE 0x0DDEC888u
#define CONVERSATION_PAGE 0x1236D4C4u /* its text is on the top screen, the bottom one is black; its answers are a MESSAGE_PAGE above it */
/* the pause menu; each page takes the place of the one before */
#define PAUSE_PAGE 0x23C17DE7u
#define TEAM_PAGE 0xE3AB83FEu
#define EVENTS_PAGE 0x3AC8710Bu     /* "To-Do List" and "Completion Results" */
#define MOVES_PAGE 0xC5CFEB28u      /* "Special Move Storage" */
#define LEARN_PAGE 0xA2A9DE06u      /* "Special Move Learning": who, and which move to forget */
#define WARP_PAGE 0xDF61B09Bu
#define CHARACTERS_PAGE 0x75AD07CFu
#define FUSION_FIRST_PAGE 0xB6E1C2BBu   /* the EX Fusion machine: "Pick 1st person!", */
#define FUSION_SECOND_PAGE 0xD8EA73B5u  /* "Pick 2nd person!" with the first one, the requirements and the energy, */
#define FUSION_PARTNER_PAGE 0x376A86ACu /* the second person when the first one is not the hero: a tree of fusions, cards side by side, */
#define FUSION_UNDO_PAGE 0xCD22A387u    /* and "Pick who to revert!" */
#define FUSING_PAGE 0x0C7D948Fu         /* the animation of a fusion, then "A mighty new warrior named ... is born!" */
#define LEARNED_PAGE 0x00F1C3F6u        /* "Acquired Special Moves", after learning one */
#define SORT_PAGE 0x75BEB734u       /* "Sort Refine", above the one before */
#define TRAINING_PAGE 0xC6E07822u   /* what it brought, */
#define TRAININGS_PAGE 0x7CEC35C1u  /* and the list of all */
#define GAME_OPTIONS_PAGE 0xD859F6DDu
#define SHOP_PAGE 0x486438B1u       /* "Clothing Shop": buy or change clothes */
#define BUY_PAGE 0x688D994Bu        /* "Pick an outfit to buy!" */

#define BATTLE_RESULT_PAGE 0xBF9DA386u  /* after an online battle: a profile, "Melee Power Level" and what it is made of, */
#define REMATCH_PAGE 0xE0E646F0u        /* then "Rematch Menu" with the same profile */
#define PLAYERS_MET_PAGE 0xC014A5ACu    /* everyone met online, with their profiles */

#define HISTORY_PAGE 0xE9BFDC3Au        /* "Dragon Ball History": pictures of the series, each with a story */
#define BONUS_PAGE 0x10C1EB7Bu          /* "Adventure Bonus": three cards to pick from, */
#define BONUS_WON_PAGE 0xE4B83995u      /* and the band that says what it was, above it */

#define LOGOS_PAGE 0x7AE797C4u      /* the makers' logos, nothing to choose there */

/* layouts */
#define BACKGROUND 0xF9DBAAE2u      /* bottom screen: clouds or the blue pattern, the top screen has its own */
#define MESSAGE 0x9E68602Eu         /* the text */
#define MESSAGE_COVER 0xBC68B450u   /* the bottom screen in black while the text is on the top one */
#define MAXIMUMS_COVER 0x19E2EC3Cu  /* the same for "Max Energy Increase" */
#define ANSWERS 0x77F46530u
#define CREATION_TOP 0x0BD336A4u
#define CREATION_HEAD 0x44DDADA3u   /* bottom screen: "Pick your race!" */
#define CREATION_LIST 0xDDD4FC19u
#define PHOTO_TOP 0x8819E989u
#define ROOM_CARD 0x1ED91FCAu       /* top screen: the player's profile */
#define OPPONENT_CARD 0x1375EF6Fu   /* the same of the one who came, the other way round: the values on the left */
#define OWN_CARD 0x3ED53C7Cu        /* the player's profile after an online battle; ROOM_CARD's panes in a layout of another name */
#define ROOM_CIRCLE 0xE027238Eu
#define ROOM_HEAD 0x9C923779u       /* the title, and what the selected line does */
#define ROOM_LIST 0x895F72A4u
#define BATTLE_TEAM_BACKGROUND 0xFE67D53Cu
#define BATTLE_TEAMS 0x1C29B1A2u
#define TRADE_CHECK_HELP 0x015C2C06u
#define TRADE_CHECK 0x98557DBCu
/* the pause menu's; what a page has on a screen is often under the names of the room's */
#define TOP_PAGE ROOM_CARD
#define CIRCLE ROOM_CIRCLE          /* bottom screen: the yellow circle on green */
#define HELP_LINE ROOM_HEAD
#define LISTS ROOM_LIST
#define HEADING 0xDD1B4B5Bu         /* bottom screen */
#define STATUS 0x2CFDCF90u          /* top screen: a character with its values */
#define TOP_BACKGROUND 0xCD2D37FFu  /* top screen: the blue pattern; the map's picture on the page "Warp" */
#define STATUS_MOVES 0xFD113528u    /* top screen: the moves in there */
#define SPEECH_LEFT 0x1C0CDE08u     /* top screen, a conversation: what the one on the left says, */
#define SPEECH_RIGHT 0xB3BECE1Au    /* and the one on the right */
#define FORGET_HELP 0xC746E16Bu
#define FORGET_LIST 0x5E4FB0D1u
#define WARP_FRAME 0xE4CDCC03u      /* top screen: the map's lines and floors */
#define WARP_BACKGROUND 0x9693407Cu
#define WARP_LISTS 0x0F9A11C6u
#define EVENTS_BACKGROUND 0xED7A6A69u
#define EVENTS_LIST 0x74733BD3u
#define BUY_ENERGY 0xBE29D11Fu      /* top screen: the energy a piece costs and the energy there is */
#define HISTORY_HEAD 0x52EED734u
#define HISTORY_LIST 0xCBE7868Eu
#define BONUS_GIVER 0x1D9467B5u     /* top screen: who gives the bonus, */
#define BONUS_NUMBERS 0xFFB1C523u   /* bottom screen, in front of the cards */
#define BONUS_BAND 0xE5EC7051u
#define BONUS_MOVE_PAGE 0xAFB7F36Du     /* "Choose a Special Move to learn." after a card with a move; who can learn it is on the top screen */
#define LEARNERS_HEADING "Part_kirikae_obi01/Null_midasi"
#define TRAINING_HEADING 0x11669F43u
#define TRAINING_LIST 0x886FCEF9u

#define SWITCH_SIZE 0.86f           /* of the cards on SWITCH_PAGE */
#define DIALOGUE 0.75f              /* the size of texts and questions */
#define STAR_X 67
struct place { float x, y, scale, wider; }; /* wider: how much more it is scaled across than down, 0 = the same */
struct change {
    uint32_t page, layout;
    int top;                        /* the layout is one of the top screen */
    const char *pane;               /* names from the root down, "" for the root, "?<name>" for a root that has a child of that name */
    struct place game, ours;
    float game_width, our_width;    /* zero, or how wide a bar or a scissor is: see set_bar_width. FROM_LEFT: see there */
};
#define FROM_LEFT (-1)              /* as game_width: both x are of the left edge, for a text whose box the game makes wider or narrower */

#define OPPONENT "PartRoot_0/Part_profile01/"
/* The player's profile: the figure is in the middle between the left edge and the values, those are in the upper right corner beside the
 * title without their heading, and large enough to read; the choices below them are smaller (user, 2026-12-23). The title's big star would
 * be in front of the figure (models are drawn before all pictures, see the Photo Fusions below), so it is small and ends above it. */
#define PROFILE(page) \
    { page, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} }, \
    { page, ROOM_CARD, 1, "Part_profile_card_parts01/Null_2d", {0, 0, 1}, {72, -60, 0.58f} }, \
    { page, ROOM_CARD, 1, "Part_profile_card_parts01/Null_2d/Null_midasi", {0, -99, 1}, {0, -99, 0} }, \
    { page, ROOM_CARD, 1, "Part_profile_card_parts01/Null_2d/List_playinfo", {90, -13, 1}, {90, -19, 1} }, \
    { page, ROOM_CARD, 1, "Part_profile_card_parts01/Null_2d/Null_netinfo", {58, 44, 1}, {58, 31, 1} }, \
    { page, ROOM_CARD, 1, "Part_profile_card_parts01/Null_2d/Window_frame_black", {0, 0, 1}, {0, 0, 0} }, \
    { page, ROOM_CARD, 1, "Part_profile_card_parts01/Null_model/Model_status_char_bottom01", {0, 0, 1}, {0, 0, 0} }, \
    { page, ROOM_CARD, 1, "Part_profile_card_parts01/Null_model/Null_color_back01", {0, 0, 1}, {0, 0, 0} }, \
    { page, ROOM_CARD, 1, "Part_profile_card_parts01/Null_model/Null_color_back02", {0, 0, 1}, {0, 0, 0} }, \
    { page, ROOM_CARD, 1, "Part_profile_card_parts01/Null_model", {0, 0, 1}, {26, 5, 1} }, \
    { page, ROOM_HEAD, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} }, \
    { page, ROOM_CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} }

/* the same of the one who came, see OPPONENT_CARD */
#define OPPONENT_PROFILE(page) \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_2d", {0, 0, 1}, {72, -60, 0.58f} }, \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_2d/Null_midasi", {0, -99, 1}, {0, -99, 0} }, \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_2d/HorizontalBar_charaname", {-90, -60, 1}, {90, -60, 1} }, \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_2d/List_playinfo", {-90, -13, 1}, {90, -19, 1} }, \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_2d/Null_netinfo", {-56, 44, 1}, {58, 31, 1} }, \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_2d/Window_frame_black", {0, 0, 1}, {0, 0, 0} }, \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_model/Model_status_char_bottom01", {0, 0, 1}, {0, 0, 0} }, \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_model/Null_color_back01", {0, 0, 1}, {0, 0, 0} }, \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_model/Null_color_back02", {0, 0, 1}, {0, 0, 0} }, \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_model", {0, 0, 1}, {-190, 5, 1} }

/* After an online battle (user, 2026-12-30): the figure at the left edge, the profile in two columns at the top beside it, below that the points or
 * what there is to choose. The winner sees OPPONENT_CARD, the other one OWN_CARD, whose figures and values are at opposite sides. */
#define AFTER_BATTLE_CARD(page, card, parts, bar_x, info_x, info_y, net_x, figure_x) \
    { page, card, 1, parts "Null_2d/Null_midasi", {0, -99, 1}, {0, -99, 0} }, \
    { page, card, 1, parts "Null_2d/HorizontalBar_charaname", {bar_x, -60, 1}, {-27, -99, 0.6f} }, \
    { page, card, 1, parts "Null_2d/List_playinfo", {bar_x, -13, 1}, {-27, -74, 0.62f} }, \
    { page, card, 1, parts "Null_2d/Null_netinfo", {info_x, info_y, 1}, {net_x, -97, 0.55f} }, \
    { page, card, 1, parts "Null_2d/Window_frame_black", {0, 0, 1}, {0, 0, 0} }, \
    { page, card, 1, parts "Null_model/Model_status_char_bottom01", {0, 0, 1}, {0, 0, 0} }, \
    { page, card, 1, parts "Null_model/Null_color_back01", {0, 0, 1}, {0, 0, 0} }, \
    { page, card, 1, parts "Null_model/Null_color_back02", {0, 0, 1}, {0, 0, 0} }, \
    { page, card, 1, parts "Null_model", {0, 0, 1}, {figure_x, 0, 1} }
#define AFTER_BATTLE(page) \
    { page, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} }, \
    { page, ROOM_CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} }, \
    AFTER_BATTLE_CARD(page, OWN_CARD, "Part_profile_card_parts01/", 90, 58, 44, 123, -27), \
    AFTER_BATTLE_CARD(page, OPPONENT_CARD, OPPONENT, -90, -56, 44, 123, -268), \
    { page, OPPONENT_CARD, 1, OPPONENT "Null_2d/Null_netinfo/Window_status01_window01", {-10, 32, 1, -1}, {14, 32, 1, -1} } /* it is mirrored */

/* The trade: the character and its moves on the left. The moves' window ends where the cards begin, at 215. */
#define TRADE_STATUS(page) CHARACTER_STATUS(page, -23, -32)
#define CHARACTER_STATUS(page, x, y) \
    { page, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} }, \
    { page, STATUS, 1, "Part_status01/Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} }, \
    { page, STATUS, 1, "Part_status01/Model_char", {0, 0, 1}, {x, y, 0.65f} }, \
    { page, STATUS, 1, "Part_status01/Model_status_char_bottom01", {0, 0, 1}, {x, y, 0.65f} }, \
    { page, STATUS, 1, "Part_status01/HorizontalBar_charaname", {-75, -61, 1}, {-103, -69, 0.7f} }, \
    { page, STATUS, 1, "Part_status01/Null_status", {-72, 43, 1}, {-133, 14, 0.53f} }

/* "Event" is one of six layouts of the top screen at a time: a text, a map, a picture... */
#define EVENT_CARD(layout) { EVENTS_PAGE, layout, 1, "", {200, 120, 1}, {107, 122, 0.53f} }

/* The clothing shop's two pages (user, 2026-12-26): what to pick on the left, the character on the right. It is at the same place in both, so it
 * stands still when one takes the place of the other: between the list and the energies of the second page. */
#define SHOP(page) \
    { page, TOP_PAGE, 1, "PartRoot_0/Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} }, /* it went down behind the list (user) */ \
    { page, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} }, \
    { page, CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} }, \
    { page, TOP_PAGE, 1, "PartRoot_0/Part_window_dra01", {0, 0, 1}, {0, 0, 0} }, \
    { page, TOP_PAGE, 1, "PartRoot_0/Null_model_char", {0, 0, 1}, {SHOP_CHARACTER_X, 0, 1} }, \
    { page, TOP_PAGE, 1, "PartRoot_0/Null_model_char/Model_status_char_bottom01", {0, 0, 1}, {SHOP_STAR_X, 0, 1} }
#define WARP_MAP "Part_adv_map_parts01/Null_0/"
#define WARP_MAP_X 84               /* the map's middle, from the screen's */

/* "Dragon Ball History" (user, 2026-12-30: the artwork as large as possible, and a button that puts the texts away). The list on a card at the left
 * and the picture at the right edge; a story beside its picture, so that neither covers the other; without the texts the picture in its full
 * height. Its texture is as wide as the screen, with black at both sides of the 291 columns that are painted. The cards lie over that black. */
#define HISTORY_SCALE 0.62f         /* of a story's text, less where its lines are longer: fit_history */
#define HISTORY_BUTTON "Part_midasi01/Null_0/Text_help_1"  /* a line of the heading that this page doesn't use, see fusions_one_screen_text */
#define HISTORY_HEADING(page, seen) \
    { page, HISTORY_HEAD, 0, "Part_window_dra01", {0, 0, 1}, {0, 0, 0} }, \
    { page, HISTORY_HEAD, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, (seen) * 0.36f} }, \
    { page, HISTORY_HEAD, 0, "Part_midasi01/Null_0/Text_midaisi_0", {9, 0, 1}, {9, 0, seen} }, \
    { page, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} }
#define HISTORY_TEXT(page, seen) \
    { page, MESSAGE, 0, "Button_0/Null_message", {0, 0, 1}, {0, 0, seen} }, \
    { page, MESSAGE, 0, "Button_0/Null_cursor", {0, 0, 1}, {-32, 23, 1} }, \
    { page, MESSAGE, 0, "?Button_0", {160, 120, 1}, {311, 124, HISTORY_SCALE} }

/* The EX fusion's three lists of characters, like the Character List (user, 2026-12-28): name and values on the left, one row of cards along the
 * lower edge, the character in the space at the upper right. Until then the cards were in front of the character. */
#define FUSION_LIST(page, x) \
    /* "Pick 1st person!" is the heading in place of "Status" */ \
    { page, STATUS, 1, "Part_status01/Part_midasi01/Null_0/Text_midaisi_0", {8, 0, 1}, {8, 0, 0} }, \
    { page, LISTS, 0, "Part_button_shortcut_set01/Text_short_help01", {-158, -105.5f, 1}, {-142, -104, 1.25f}, FROM_LEFT }, \
    { page, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} }, \
    { page, STATUS, 1, "Part_status01/Model_char", {0, 0, 1}, {x, -32, 0.65f} }, \
    /* the star on the floor lies under the list and showed for a moment whenever that faded */ \
    { page, STATUS, 1, "Part_status01/Model_status_char_bottom01", {0, 0, 1}, {0, 0, 0} }, \
    { page, STATUS, 1, "Part_status01/HorizontalBar_charaname", {-75, -61, 1}, {-103, -69, 0.7f} }, \
    { page, STATUS, 1, "Part_status01/Null_status", {-72, 43, 1}, {-108, 8, 0.7f} }, \
    { page, LISTS, 0, "Part_button_shortcut_set01", {0, 0, 1}, {-29, -28, 0.72f} }
/* "Fusion Target 2" and the like, and "EX Fused": in one row right under the feet, line 140, above the search box, which begins at 148 and covered
 * them (user, 2026-12-29). They are at 129, 70 and 128, 100 in the pane; x1 and x2 are the middles of the two, right of the screen's */
#define FUSION_LABELS(page, x1, x2, size) \
    { page, STATUS, 1, "Part_status01/Null_fusion", {0, 0, 1}, {0, 0, size} }, \
    { page, STATUS, 1, "Part_status01/Null_fusion/Null_fusion_info01", {0, 0, 1}, {(x1) / size - 129, 20 / size - 70, 1} }, \
    { page, STATUS, 1, "Part_status01/Null_fusion/Null_fusion_now01", {0, 0, 1}, {(x2) / size - 128, 20 / size - 100, 1} }
/* the second page's column at the right edge, from the heading "First-Person" down */
#define FUSION_COLUMN(page, pane, y, our_y) { page, LISTS, 0, "Part_fusion01_joken_parts01/" pane, {108, y, 1}, {207, our_y, 0.62f} }
#define BUY_LIST_SCALE 0.72f
#define ROOM_LIST_X 161
#define ROOM_LIST_Y 47
#define ROOM_LIST_SCALE 0.68f
#define SHOP_CHARACTER_X 68
#define SHOP_STAR_X 62              /* right below the feet, see STAR_X */

static const struct change PLACES[] = {
    /* the few cards of these two can be larger than the lists of the pages after them */
    { RACE_PAGE, CREATION_LIST, 0, "", {160, 120, 1}, {114, 116, 0.82f} },
    { GENDER_PAGE, CREATION_LIST, 0, "", {160, 120, 1}, {122, 122, 0.92f} },
    { CREATION_MENU, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    /* the changing room: in the middle of what the list leaves (user, 2026-12-23) */
    { CHANGING_ROOM, CREATION_TOP, 1, "PartRoot_0/Null_model_char", {0, 0, 1}, {92, 0, 1} },
    /* the star on the ground: the character stands nearer to the viewer and moves further on the screen for the same place */
    { CHANGING_ROOM, CREATION_TOP, 1, "PartRoot_0/Null_model_char/Model_status_char_bottom01", {0, 0, 1}, {STAR_X, 0, 1} },
    { CREATION_MENU, CREATION_TOP, 1, "PartRoot_0/Null_model_char", {0, 0, 1}, {28, 0, 1} },
    /* the race, only as wide as the longest one ("Offworlder"): the colors' own button is beside it (the port draws that, user 2026-12-23).
     * A shorter bar's middle is further left, and the texts in it are placed from there. */
    { CREATION_MENU, CREATION_TOP, 1, "PartRoot_0/HorizontalBar_obi01", {-122.5f, 57, 1}, {-149, 67, 0.84f}, 145, 107 },
    { CREATION_MENU, CREATION_TOP, 1, "PartRoot_0/HorizontalBar_obi01/Text_1", {0, -4, 1}, {19, -4, 1} },
    { CREATION_MENU, CREATION_TOP, 1, "PartRoot_0/HorizontalBar_obi01/Text_2", {45, 36, 1}, {88, 36, 1} },
    { CREATION_MENU, CREATION_TOP, 1, "PartRoot_0/HorizontalBar_charaname", {-140, -52, 1}, {12, 67, 0.6f} },
    { CREATION_MENU, CREATION_TOP, 1, "PartRoot_0/Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} }, /* not down behind the choices */
    { CREATION_MENU, CREATION_HEAD, 0, "Part_window_dra01", {0, 0, 1}, {0, 0, 0} },
    { CREATION_MENU, CREATION_HEAD, 0, "Part_midasi01/Null_0", {-135, -103, 1}, {-146, -75, 0.8f} },
    { CREATION_MENU, CREATION_HEAD, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { CREATION_MENU, CREATION_LIST, 0, "", {160, 120, 1}, {106, 113, 0.74f} },
    { CREATION_MENU, CREATION_LIST, 0, "Part_button_shortcut_set01", {0, 0, 1}, {227, 5, 1} },
    { CREATION_MENU, CREATION_LIST, 0, "Part_button_decide01", {-86, 0, 1}, {234, 41, 1} },

    { PHOTO_FUSION_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { PHOTO_FUSION_PAGE, PHOTO_TOP, 1, "PartRoot_0/Null_char/Null_model_char01", {-125, 0, 1}, {-172, -24, 0.8f} },
    { PHOTO_FUSION_PAGE, PHOTO_TOP, 1, "PartRoot_0/Null_char/Null_model_char02", {125, 0, 1}, {4, -24, 0.8f} },
    /* the heading's big star is in front of the left character, and it can't go behind: models are drawn before all pictures, one that is
     * put in between them in the list isn't drawn (tried 2026-12-23). So it is small here and ends above the character. */
    { PHOTO_FUSION_PAGE, PHOTO_TOP, 1, "PartRoot_0/Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },

    /* one place for the choices of all these pages (user, 2026-12-30), see also place_room_list */
    PROFILE(ROOM_PAGES),
    { ROOM_PAGES, ROOM_HEAD, 0, "Part_help01", {0, 0, 1}, {40, 40, 0.84f} },
    { ROOM_PAGES, ROOM_LIST, 0, "List_0", {-14, -7, 1}, {ROOM_LIST_X, ROOM_LIST_Y, ROOM_LIST_SCALE} },
    /* the opponent's profile takes the place of the player's own, as small as that; it was behind the names at its full size */
#define SMALL_STAR(page) { page, ROOM_HEAD, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} }
    SMALL_STAR(OPPONENT_PAGE), SMALL_STAR(PARTNER_PAGE),
    OPPONENT_PROFILE(OPPONENT_PAGE), OPPONENT_PROFILE(PARTNER_PAGE),
    AFTER_BATTLE(BATTLE_RESULT_PAGE),
    { BATTLE_RESULT_PAGE, ROOM_HEAD, 0, "", {160, 120, 1}, {160, 120, 0} }, /* a star without a text */
    { BATTLE_RESULT_PAGE, ROOM_LIST, 0, "Part_btl_result_parts/HorizontalBar_obi02", {-23, -92, 1}, {53, -37, 0.96f} },
    { BATTLE_RESULT_PAGE, ROOM_LIST, 0, "Part_btl_result_parts/List_0", {-14, 6, 1}, {53, 41, 0.96f} },
    { BATTLE_RESULT_PAGE, ROOM_LIST, 0, "Part_btl_result_parts/Part_button_shortcut_a01", {0, 0, 1}, {80, 0, 1} },
    AFTER_BATTLE(REMATCH_PAGE),
    { REMATCH_PAGE, ROOM_HEAD, 0, "Part_midasi01/Null_0", {-135, -103, 1}, {-16, -34, 0.95f} },
    { REMATCH_PAGE, ROOM_HEAD, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { REMATCH_PAGE, ROOM_HEAD, 0, "Part_help01", {0, 0, 1}, {40, 40, 0.84f} },
    { REMATCH_PAGE, ROOM_LIST, 0, "List_0", {-10, -12, 1}, {90, 43, 1} },
    /* the players on the left in a card (BACKDROPS), the profile of the chosen one on the right, "Favorites" below its figure (user, 2026-12-30) */
    { PLAYERS_MET_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { PLAYERS_MET_PAGE, CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} },
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_2d/Null_midasi", {0, -99, 1}, {97, -109, 0.52f} }, /* when they were met */
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_2d/HorizontalBar_charaname", {-90, -60, 1}, {97, -80, 0.76f} },
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_2d/List_playinfo", {-90, -13, 1}, {136, -45, 0.62f} },
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_2d/Null_netinfo", {-56, 44, 1}, {131, 4, 0.52f} },
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_2d/Null_netinfo/Window_status01_window01", {-10, 32, 1, -1}, {14, 32, 1, -1} },
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_2d/Window_frame_black", {0, 0, 1}, {0, 0, 0} },
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_model/Model_status_char_bottom01", {0, 0, 1}, {0, 0, 0} },
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_model/Null_color_back01", {0, 0, 1}, {0, 0, 0} },
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_model/Null_color_back02", {0, 0, 1}, {0, 0, 0} },
    { PLAYERS_MET_PAGE, TOP_PAGE, 1, OPPONENT "Null_model", {0, 0, 1}, {-89, 9, 1} },
    { PLAYERS_MET_PAGE, HEADING, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { PLAYERS_MET_PAGE, LISTS, 0, "List_0", {-14, 4, 1}, {-70, 4, 0.74f} },
    { PLAYERS_MET_PAGE, LISTS, 0, "Null_deside01/Part_button_shortcut_a01", {0, 0, 1}, {-44, 0, 1} },
    /* The multiplayer battle's two pages (2026-12-30): the bottom screen's yellow circle covered the stage and the team. The stages are where the
     * room's choices are (their list has 5 lines and begins higher), the map and the name at the left of them. */
    { STAGE_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { STAGE_PAGE, ROOM_CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} },
    { STAGE_PAGE, ROOM_CARD, 1, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { STAGE_PAGE, ROOM_CARD, 1, "Null_map", {0, 0, 1}, {-218, 14, 1} },
    { STAGE_PAGE, ROOM_CARD, 1, "HorizontalBar_stagename", {40, 97, 1}, {-141, 97, 1} },
    { STAGE_PAGE, ROOM_HEAD, 0, "Part_midasi01/Null_0", {-135, -103, 1}, {-146, -77, 0.8f} },
    { STAGE_PAGE, ROOM_HEAD, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { STAGE_PAGE, ROOM_LIST, 0, "List_0", {-8, 10, 1}, {150, 55, ROOM_LIST_SCALE} },
    /* the teams above the band with the characters of the chosen one */
    { BATTLE_TEAM_PAGE, BATTLE_TEAM_BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { BATTLE_TEAM_PAGE, ROOM_CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} },
    { BATTLE_TEAM_PAGE, ROOM_CARD, 1, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { BATTLE_TEAM_PAGE, BACKGROUND, 0, "Part_midasi01/Null_0", {-135, -103, 1}, {-146, -77, 0.8f} },
    { BATTLE_TEAM_PAGE, BACKGROUND, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { BATTLE_TEAM_PAGE, BATTLE_TEAMS, 0, "List_adventure", {0, -33, 1}, {145, -77, 0.6f} },
    { BATTLE_TEAM_PAGE, BATTLE_TEAMS, 0, "List_network", {0, 56, 1}, {145, -23.6f, 0.6f} },
    { BATTLE_TEAM_PAGE, BATTLE_TEAMS, 0, "Null_0", {0, -33, 1}, {145, -77, 0.6f} }, /* both headings */
    /* the same teams at the machine in the base (user, 2026-12-30), with two more buttons */
    { TEAMS_PAGE, TOP_BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { TEAMS_PAGE, TOP_PAGE, 1, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { TEAMS_PAGE, BACKGROUND, 0, "Part_window_dra01", {0, 0, 1}, {0, 0, 0} },
    { TEAMS_PAGE, BACKGROUND, 0, "Part_midasi01/Null_0", {-135, -103, 1}, {-146, -77, 0.8f} },
    { TEAMS_PAGE, BACKGROUND, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { TEAMS_PAGE, BATTLE_TEAMS, 0, "List_adventure", {0, -33, 1}, {145, -77, 0.6f} },
    { TEAMS_PAGE, BATTLE_TEAMS, 0, "List_network", {0, 56, 1}, {145, -23.6f, 0.6f} },
    { TEAMS_PAGE, BATTLE_TEAMS, 0, "Null_0", {0, -33, 1}, {145, -77, 0.6f} },
    { TEAMS_PAGE, BATTLE_TEAMS, 0, "Part_button_shortcut_set01/Part_button_shortcut_x01", {116, -111, 1}, {12, -106, 0.75f} },
    { TEAMS_PAGE, BATTLE_TEAMS, 0, "Part_button_shortcut_set01/Part_button_shortcut_y01", {24, -111, 1}, {12, -76, 0.75f} },
    /* who is in it: the values on the left, the figure beside the name, the team below it and everybody else along the lower edge */
    CHARACTER_STATUS(SWITCH_PAGE, -78, -55),
    /* the page as a whole is smaller: the game makes the row of cards larger while it is the one to choose from, by its own scale */
    { SWITCH_PAGE, LISTS, 0, "", {160, 120, 1}, {160, 120, SWITCH_SIZE} },
    { SWITCH_PAGE, LISTS, 0, "list_nakama01", {0, 32, 0.9f}, {95 / SWITCH_SIZE, 82 / SWITCH_SIZE, 0.9f} },
    { SWITCH_PAGE, LISTS, 0, "Part_team01", {0, -45, 1}, {145 / SWITCH_SIZE, 15 / SWITCH_SIZE, 0.7f / SWITCH_SIZE} },
    { SWITCH_PAGE, LISTS, 0, "Part_team01/Part_window_obi01/Null_obi", {0, 0, 1}, {0, 0, 0} }, /* the band covered the moves on the left */
    { SWITCH_PAGE, LISTS, 0, "Part_button_shortcut_set01/Part_button_shortcut_y01", {116, -111, 1}, {172 / SWITCH_SIZE, -107 / SWITCH_SIZE, 0.8f / SWITCH_SIZE} },
    { SWITCH_PAGE, LISTS, 0, "Part_button_decide01", {-106, 0, 1}, {132.5f / SWITCH_SIZE, -141 / SWITCH_SIZE, 0.6f / SWITCH_SIZE} },
    { SWITCH_PAGE, LISTS, 0, "Null_deside01", {0, 0, 1}, {102 / SWITCH_SIZE, -135.6f / SWITCH_SIZE, 0.8f / SWITCH_SIZE} },
    /* the trade: the character and its moves like the Character List, the cards in the lower right corner */
    /* only the two moves count at the end: large enough to read in place of the ones that the character keeps */
    { TRADE_CHECK_PAGE, STATUS, 1, "Part_status01/Null_status", {-72, 43, 1}, {-72, 43, 0} },
    TRADE_STATUS(TRADE_PAGE), TRADE_STATUS(TRADE_MOVE_PAGE), TRADE_STATUS(TRADE_CHECK_PAGE),
    { TRADE_PAGE, LISTS, 0, "List_0", {1, -9, 1}, {146, 65, 0.56f} },
    { TRADE_PAGE, LISTS, 0, "Part_button_shortcut_set01", {0, 0, 1}, {71, -28, 0.72f} },
    { TRADE_MOVE_PAGE, FORGET_HELP, 0, "Part_window_dra01", {0, 0, 1}, {0, 0, 0} },
    { TRADE_MOVE_PAGE, FORGET_HELP, 0, "Part_midasi01/Null_0", {-135, -103, 1}, {-140, -40, 0.7f} },
    { TRADE_MOVE_PAGE, FORGET_HELP, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { TRADE_MOVE_PAGE, FORGET_LIST, 0, "Null_window", {-160, -7, 1}, {-160, 28, 0.62f} },
    /* both moves at the left of the character; the buttons are in the same layout, so their places are reckoned from its root */
    { TRADE_CHECK_PAGE, LISTS, 0, "", {160, 120, 1}, {160, 120, 0} },
    { TRADE_CHECK_PAGE, TRADE_CHECK_HELP, 0, "Part_midasi01/Null_0", {-135, -103, 1}, {-146, -48, 0.7f} },
    { TRADE_CHECK_PAGE, TRADE_CHECK_HELP, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { TRADE_CHECK_PAGE, TRADE_CHECK_HELP, 0, "Part_finisher_strength01_help01", {0, -26, 1}, {0, 0, 1} },
    { TRADE_CHECK_PAGE, TRADE_CHECK_HELP, 0, "Part_help01", {0, -22, 1}, {0, 0, 1} },
    { TRADE_CHECK_PAGE, TRADE_CHECK, 0, "", {160, 120, 1}, {125, 146, 0.72f} },
    { TRADE_CHECK_PAGE, TRADE_CHECK, 0, "Part_button_decide01", {-70, 0, 1}, {201, -16, 1.11f} },
    { TRADE_CHECK_PAGE, TRADE_CHECK, 0, "Part_button_shortcut_set01", {0, 0, 1}, {164, -68, 1.04f} },
    PROFILE(TITLES_PAGE),
    { TITLES_PAGE, HEADING, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { TITLES_PAGE, ROOM_LIST, 0, "List_0", {-14, 4, 1}, {151, 62, 0.66f} },

    { OPTIONS_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { OPTIONS_PAGE, LISTS, 0, "List_0", {-2, 7, 1}, {-30, 7, 1} },
    { OPTIONS_PAGE, LISTS, 0, "Part_button_decide01", {-30, 0, 1}, {77, 0, 1} },
    { OPTIONS_PAGE, LISTS, 0, "Part_button_shortcut_set01", {0, 0, 1}, {80, 0, 1} },

    /* ---- the pause menu (first pass, 2026-12-23): what was on the bottom screen on one side, the top screen's part smaller on the other ---- */
    { PAUSE_PAGE, CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} },
    { PAUSE_PAGE, HEADING, 0, "", {160, 120, 1}, {160, 120, 0} },
    { PAUSE_PAGE, TOP_PAGE, 1, "Part_adv_pause_energy01/List_0", {-89, 53.5f, 1}, {-115, -2, 0.74f} },
    { PAUSE_PAGE, TOP_PAGE, 1, "Part_dragonball01/HorizontalBar_obi02", {104, 101, 1}, {-115, 69, 0.8f} },
    { PAUSE_PAGE, HELP_LINE, 0, "Part_help01", {0, 0, 1}, {0, 22, 1} },
    { PAUSE_PAGE, LISTS, 0, "List_0", {0, -10, 1}, {122, -2, 0.88f} },

    { TEAM_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { TEAM_PAGE, LISTS, 0, "Part_team01/Part_window_obi01/Null_obi", {0, 0, 1}, {0, 0, 0} },
    { TEAM_PAGE, LISTS, 0, "Part_team01/Part_window_obi01/List_char01", {2, -5, 1}, {111, -94.5f, 0.43f} },
    /* "Leader" would be behind the name; the values at three quarters of their size leave some room below the team (user, 2026-12-24) */
    { TEAM_PAGE, LISTS, 0, "Part_team01/Part_window_obi01/List_char01/Text_leader", {-106, 39.8f, 1}, {-106, 39.8f, 0} },
    { TEAM_PAGE, STATUS, 1, "Part_status01/HorizontalBar_charaname", {-75, -61, 1}, {-106, -42, 0.75f} },
    { TEAM_PAGE, STATUS, 1, "Part_status01/Null_status", {-72, 43, 1}, {-104, 47, 0.75f} },
    { TEAM_PAGE, STATUS, 1, "Part_status01/Model_char", {0, 0, 1}, {-20, 0, 1} },
    { TEAM_PAGE, STATUS, 1, "Part_status01/Model_status_char_bottom01", {0, 0, 1}, {-20, 0, 1} },

    { EVENTS_PAGE, EVENTS_BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    EVENT_CARD(0x1FCB3BACu), EVENT_CARD(0xB116323Cu), EVENT_CARD(0x7AB91A5Bu), EVENT_CARD(0x4AC54BD0u), EVENT_CARD(0x4314A9E6u), EVENT_CARD(0xF2827D28u),
    { EVENTS_PAGE, 0x1FCB3BACu, 1, "Part_eventlist01_parts01/Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { EVENTS_PAGE, 0xB116323Cu, 1, "Part_eventlist01_parts01/Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { EVENTS_PAGE, HEADING, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { EVENTS_PAGE, EVENTS_LIST, 0, "List_0", {-9, 8, 1}, {142, 8, 0.72f} },
    { EVENTS_PAGE, EVENTS_LIST, 0, "Part_button_shortcut_set01", {0, 0, 1}, {80, 0, 1} },
    { EVENTS_PAGE, EVENTS_LIST, 0, "Part_button_shortcut_a01", {0, 0, 1}, {80, 0, 1} },

    { MOVES_PAGE, CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} },
    { MOVES_PAGE, HEADING, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} }, /* the star is in front of the card */
    { MOVES_PAGE, TOP_PAGE, 1, "List_0", {1, 7, 1}, {104, -4, 0.5f} },
    { MOVES_PAGE, TOP_PAGE, 1, "Part_kirikae_obi01/Null_midasi", {0, -99, 1}, {104, -58, 0.48f} },
    { MOVES_PAGE, LISTS, 0, "List_0", {-17, -11, 1}, {-65, -4, 0.8f} },
    { MOVES_PAGE, LISTS, 0, "List_0/Part_scrollbar01", {117, 0, 1}, {111, 0, 1} },

    /* what to do with a move is asked where the moves are (user, 2026-12-25): the box at the lower edge of their card, the answers above it */
    { MOVES_ASKS, MESSAGE, 0, "?PartRoot_0", {160, 120, 1}, {100, 95, 0.6f} },

    { LEARN_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { LEARN_PAGE, STATUS, 1, "Part_status01/Model_char", {0, 0, 1}, {-15, -38, 0.66f} },
    { LEARN_PAGE, STATUS, 1, "Part_status01/Model_status_char_bottom01", {0, 0, 1}, {-15, -38, 0.66f} },
    { LEARN_PAGE, STATUS, 1, "Part_status01/HorizontalBar_charaname", {-75, -61, 1}, {-103, -63, 0.72f} },
    { LEARN_PAGE, STATUS, 1, "Part_status01/Null_status", {-72, 43, 1}, {-133, -2, 0.52f} },
    { LEARN_PAGE, STATUS, 1, "Part_status01/Null_finisher02", {-72, 73, 1}, {83, 49, 0.5f} },
    { LEARN_PAGE, STATUS_MOVES, 1, "PartRoot_0/Null_status", {-72, 43, 1}, {-133, -2, 0.52f} },
    { LEARN_PAGE, LISTS, 0, "list_nakama01", {0, 46, 0.9f}, {-34, 80, 0.6f} },
    { LEARN_PAGE, LISTS, 0, "Text_midasi02", {-64.8f, 6, 1}, {-90, 50, 0.7f} },
    { LEARN_PAGE, LISTS, 0, "Part_waza01", {0, -47, 1}, {140, 72, 0.6f} },
    { LEARN_PAGE, LISTS, 0, "Part_waza01/Part_window_obi01/Null_obi", {0, 0, 1}, {0, 0, 0} },
    { LEARN_PAGE, LISTS, 0, "Part_button_shortcut_set01/Part_button_shortcut_y01", {116, -111, 1}, {162, -117, 0.7f} },
    { LEARN_PAGE, FORGET_HELP, 0, "Part_window_dra01", {0, 0, 1}, {0, 0, 0} },
    { LEARN_PAGE, FORGET_HELP, 0, "Part_midasi01/Null_0", {-135, -103, 1}, {-140, -40, 0.7f} },
    { LEARN_PAGE, FORGET_HELP, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { LEARN_PAGE, FORGET_LIST, 0, "Null_window", {-160, -7, 1}, {-160, 28, 0.62f} },

    { WARP_PAGE, WARP_BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    /* The map in its full size over the whole picture (user, 2026-12-30: "as large as we can get it"): it is 240 wide in the game too, with a bar of
     * floors beside it that the numbers above our list already are. So it only goes to the side, into the space right of the list. The question
     * comes over it. (Until then it was in the glass of the radar, a third as large.) */
    { WARP_LEAVES, WARP_LISTS, 0, "", {160, 120, 1}, {OUT_OF_PICTURE, 120, 1} },
    { WARP_PAGE, WARP_LISTS, 0, "", {160, 120, 1}, {160, 120, 1} },
    { WARP_PAGE, TOP_BACKGROUND, 1, WARP_MAP "Part_map_back01/Null_0/Picture_map", {28, 13, 1}, {WARP_MAP_X, 13, 1} },
    { WARP_PAGE, TOP_BACKGROUND, 1, WARP_MAP "Null_icon", {28, 13, 1}, {WARP_MAP_X, 13, 1} },
    { WARP_PAGE, WARP_FRAME, 1, "Null_0/Null_map_waku", {0, 0, 1}, {0, 0, 0} },
    { WARP_PAGE, WARP_FRAME, 1, "Null_0/Null_areamap", {-172, 0, 1}, {-172, 0, 0} },
    { WARP_PAGE, WARP_FRAME, 1, "Null_0/Part_map_info01", {-77, -107, 1}, {134, -107, 1} },
    { WARP_PAGE, HEADING, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { WARP_PAGE, WARP_LISTS, 0, "List_0", {-7, 33, 1}, {-79, 28, 0.7f} },
    { WARP_PAGE, WARP_LISTS, 0, "Part_button_tab_set01", {0, -66, 1}, {-75, -51, 0.51f} },

    HISTORY_HEADING(HISTORY_ART, 0),
    HISTORY_TEXT(HISTORY_ART, 0),
    { HISTORY_ART, HISTORY_HEAD, 0, HISTORY_BUTTON, {0, 0, 1}, {323, 208, 0.62f}, FROM_LEFT }, /* in the black beside the picture */
    { HISTORY_ART, TOP_PAGE, 1, "Null_0", {0, 0, 1}, {0, 0, 1} },
    { HISTORY_ART, TOP_PAGE, 1, "Part_eventlist_text_parts01", {0, 105, 1}, {0, -108, 0} },
    { HISTORY_ART, HISTORY_LIST, 0, "List_0", {-14, 5, 1}, {-14, 5, 0} },
    { HISTORY_ART, HISTORY_LIST, 0, "Part_button_shortcut_a01", {0, 0, 1}, {0, 0, 0} },
    HISTORY_HEADING(HISTORY_STORY, 0),
    HISTORY_TEXT(HISTORY_STORY, 1),
    { HISTORY_STORY, HISTORY_HEAD, 0, HISTORY_BUTTON, {0, 0, 1}, {207, 212, 0.75f}, FROM_LEFT },
    { HISTORY_STORY, TOP_PAGE, 1, "Null_0", {0, 0, 1}, {-86, 4, 0.77f} },
    { HISTORY_STORY, TOP_PAGE, 1, "Part_eventlist_text_parts01", {0, 105, 1}, {0, -108, 1} },
    HISTORY_HEADING(HISTORY_PAGE, 1),
    { HISTORY_PAGE, HISTORY_HEAD, 0, HISTORY_BUTTON, {0, 0, 1}, {89, 208, 0.7f}, FROM_LEFT },
    { HISTORY_PAGE, TOP_PAGE, 1, "Null_0", {0, 0, 1}, {84, 18, 0.8f} },
    { HISTORY_PAGE, TOP_PAGE, 1, "Part_eventlist_text_parts01", {0, 105, 1}, {0, -108, 0} }, /* the name of the line that is picked */
    { HISTORY_PAGE, HISTORY_LIST, 0, "List_0", {-14, 5, 1}, {-80, 6, 0.66f} },
    { HISTORY_PAGE, HISTORY_LIST, 0, "Part_button_shortcut_a01", {0, 0, 1}, {-182, 18, 0.8f} },

    /* who gives the bonus at the left above the box, the cards at the right as large as the box leaves room */
    { BONUS_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { BONUS_PAGE, TOP_PAGE, 1, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { BONUS_PAGE, BONUS_GIVER, 1, "Model_char", {110, 0, 0.3f}, {-110, 0, 0.3f} },
    { BONUS_PAGE, HEADING, 0, "Part_window_dra01", {0, 0, 1}, {0, 0, 0} },
    { BONUS_PAGE, HEADING, 0, "Part_midasi01/Null_0", {-135, -103, 1}, {60, -92, 0.8f} },
    { BONUS_PAGE, HEADING, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { BONUS_PAGE, LISTS, 0, "", {160, 120, 1}, {285, 100, 0.74f} },
    { BONUS_PAGE, BONUS_NUMBERS, 0, "", {160, 120, 1}, {285, 100, 0.74f} },
    { BONUS_PAGE, MAXIMUMS_COVER, 0, "Null_0/Part_msg_back01", {0, 0, 1}, {0, 0, 0} },
    { BONUS_PAGE, MAXIMUMS_COVER, 0, "Null_0/Part_cursor02", {143, 105, 1}, {223, 105, 1} },
    { BONUS_WON_PAGE, BONUS_BAND, 0, "", {160, 120, 1}, {200, 100, 1} },
    /* the moves at the left, who can learn the one that is picked at the right; until 2026-12-30 the moves lay over the characters */
    { BONUS_MOVE_PAGE, FORGET_HELP, 0, "Part_window_dra01", {0, 0, 1}, {0, 0, 0} },
    { BONUS_MOVE_PAGE, FORGET_HELP, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { BONUS_MOVE_PAGE, FORGET_LIST, 0, "List_0", {-20, -5, 1}, {-71, 5, 0.74f} },
    { BONUS_MOVE_PAGE, TOP_PAGE, 1, "List_0", {1, 7, 1}, {89, 9, 0.6f} },
    { BONUS_MOVE_PAGE, TOP_PAGE, 1, LEARNERS_HEADING, {0, -99, 1}, {89, -49, 0.7f} },
    { BONUS_MOVE_PAGE, TOP_PAGE, 1, LEARNERS_HEADING "/midasi02_Picture_line_out01", {0, 0, 1}, {0, 0, 0} }, /* the line across the whole screen */
    { BONUS_WON_PAGE, BONUS_BAND, 0, "Part_window_obi01", {0, 0, 1}, {0, 0, 1, 1.25f} }, /* from edge to edge */

    { CHARACTERS_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { CHARACTERS_PAGE, STATUS, 1, "Part_status01/Model_char", {0, 0, 1}, {-23, -32, 0.65f} },
    { CHARACTERS_PAGE, STATUS, 1, "Part_status01/Model_status_char_bottom01", {0, 0, 1}, {-23, -32, 0.65f} },
    { CHARACTERS_PAGE, STATUS, 1, "Part_status01/HorizontalBar_charaname", {-75, -61, 1}, {-103, -69, 0.7f} },
    { CHARACTERS_PAGE, STATUS, 1, "Part_status01/Null_status", {-72, 43, 1}, {-108, 8, 0.7f} },
    /* one row over the whole width, see fusions_one_screen_character_list; "Sort" beside the title, the search box is above the row (the port's) */
    { CHARACTERS_PAGE, LISTS, 0, "List_0", {1, -9, 1}, {57, 87, 0.58f} },
    { CHARACTERS_PAGE, LISTS, 0, "List_0/Part_scrollbar02", {0, 87, 1}, {0, 44, 1} },
    { CHARACTERS_PAGE, LISTS, 0, "Part_button_shortcut_set01", {0, 0, 1}, {-29, -28, 0.72f} },

    FUSION_LIST(FUSION_FIRST_PAGE, -23),
    FUSION_LABELS(FUSION_FIRST_PAGE, 77, 77, 0.65f),
    { FUSION_FIRST_PAGE, LISTS, 0, "List_0", {1, -9, 1}, {57, 87, 0.58f} },
    { FUSION_FIRST_PAGE, LISTS, 0, "List_0/Part_scrollbar02", {0, 87, 1}, {0, 44, 1} },
    FUSION_LIST(FUSION_UNDO_PAGE, -23),
    FUSION_LABELS(FUSION_UNDO_PAGE, 40, 128, 0.65f),
    { FUSION_UNDO_PAGE, LISTS, 0, "Part_button_shortcut_set01/Part_button_shortcut_y01", {24, -111, 1}, {116, -111, 1} }, /* room for the heading */
    { FUSION_UNDO_PAGE, LISTS, 0, "Part_button_shortcut_set01/Part_button_shortcut_x01", {116, -111, 1}, {208, -111, 1} },
    { FUSION_UNDO_PAGE, LISTS, 0, "List_0", {1, -9, 1}, {57, 87, 0.58f} },
    { FUSION_UNDO_PAGE, LISTS, 0, "List_0/Part_scrollbar02", {0, 87, 1}, {0, 44, 1} },
    FUSION_LIST(FUSION_SECOND_PAGE, -48),
    FUSION_LABELS(FUSION_SECOND_PAGE, 32, 104, 0.54f),
    { FUSION_SECOND_PAGE, LISTS, 0, "Part_button_shortcut_set01/Part_button_shortcut_y01", {24, -111, 1}, {116, -111, 1} }, /* room for the heading */
    { FUSION_SECOND_PAGE, LISTS, 0, "Part_button_shortcut_set01/Part_button_shortcut_x01", {116, -111, 1}, {208, -111, 1} },
    { FUSION_SECOND_PAGE, LISTS, 0, "List_0", {-49, -9, 1}, {23, 87, 0.58f} },
    { FUSION_SECOND_PAGE, LISTS, 0, "List_0/Part_scrollbar02", {0, 74, 1}, {0, 44, 1} },
    FUSION_COLUMN(FUSION_SECOND_PAGE, "Null_button_char_base01", -50, -2),
    FUSION_COLUMN(FUSION_SECOND_PAGE, "Null_jouken", 3, 38),
    FUSION_COLUMN(FUSION_SECOND_PAGE, "Null_energy", 73, 88),
    FUSION_LIST(FUSION_PARTNER_PAGE, -48),
    FUSION_LABELS(FUSION_PARTNER_PAGE, 32, 104, 0.54f),
    { FUSION_PARTNER_PAGE, LISTS, 0, "Part_button_shortcut_set01/Part_button_shortcut_y01", {24, -111, 1}, {116, -111, 1} },
    { FUSION_PARTNER_PAGE, LISTS, 0, "Part_button_shortcut_set01/Part_button_shortcut_x01", {116, -111, 1}, {208, -111, 1} },
    { FUSION_PARTNER_PAGE, LISTS, 0, "Scissor_0", {-53, 0, 1}, {21, 73, 0.58f}, 224, 516 }, /* what is seen of the tree, as wide as the card */
    FUSION_COLUMN(FUSION_PARTNER_PAGE, "Null_button_char_base01", -50, -2),
    FUSION_COLUMN(FUSION_PARTNER_PAGE, "Null_jouken", 3, 38),
    FUSION_COLUMN(FUSION_PARTNER_PAGE, "Null_energy", 73, 88),
    /* the black of the bottom screen, which was a box in front of the animation (user, 2026-12-28) */
    { FUSING_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { FUSING_PAGE, LISTS, 0, "Null_0/Part_msg_back01", {0, 0, 1}, {0, 0, 0} },
    { FUSING_PAGE, LISTS, 0, "Null_0/Part_cursor02", {143, 105, 1}, {223, 105, 1} },
    { FUSING_PAGE, MESSAGE, 0, "?Button_0", {160, 120, 1}, {200, 216, 0.55f} }, /* small and at the bottom: more of the new fighter is seen (user, 2026-12-28) */

    /* the same black: it covered half of the move that was learned, and the whole picture when the page came up (tests/dark_pictures_test.py) */
    { LEARNED_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { LEARNED_PAGE, LISTS, 0, "Null_0/Part_msg_back01", {0, 0, 1}, {0, 0, 0} },
    { LEARNED_PAGE, LISTS, 0, "Null_0/Part_cursor02", {143, 105, 1}, {223, 105, 1} },

    /* "Reset" beside the type triangle of the page below */
    { SORT_PAGE, LISTS, 0, "List_0", {-15, -3, 1}, {-30, -3, 1} },
    { SORT_PAGE, LISTS, 0, "Part_button_decide01", {-51, 0, 1}, {77, 0, 1} },
    { SORT_PAGE, LISTS, 0, "Part_button_shortcut_set01", {0, 0, 1}, {42, 0, 1} },

    { TRAINING_PAGE, CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} },
    /* the results in the middle, their box as wide as they are and without the round end it has at the left edge, the button centered under it (user, 2026-12-29) */
    { TRAINING_PAGE, TOP_PAGE, 1, "PartRoot_0/Null_status", {-72, 43, 1}, {-4, 13, 0.82f} },
    { TRAINING_PAGE, TOP_PAGE, 1, "PartRoot_0/Null_status/Null_window/Window_status01_window01", {51, 0, 1}, {132, 0, 1, 0.62f} },
    { TRAINING_PAGE, TOP_PAGE, 1, "PartRoot_0/Null_status/Null_window/Picture_status01_kirikae_ba*", {20, 0, 1}, {20, 0, 0} },
    { TRAINING_PAGE, TRAINING_HEADING, 0, "", {160, 120, 1}, {160, 120, 0} },
    { TRAINING_PAGE, TRAINING_LIST, 0, "List_0", {-14, -17, 1}, {41, 95, 0.75f} },

    { TRAININGS_PAGE, CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} },
    { TRAININGS_PAGE, TOP_PAGE, 1, "", {200, 120, 1}, {293, 116, 0.53f} },
    { TRAININGS_PAGE, TOP_PAGE, 1, "PartRoot_0/Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    { TRAININGS_PAGE, TRAINING_LIST, 0, "List_0", {0, 17, 1}, {-71, 15, 0.7f} },
    { TRAININGS_PAGE, TRAINING_LIST, 0, "Part_button_shortcut_set01", {0, 0, 1}, {80, 0, 1} },

    { GAME_OPTIONS_PAGE, CIRCLE, 0, "", {160, 120, 1}, {160, 120, 0} },
    { GAME_OPTIONS_PAGE, TOP_PAGE, 1, "Part_midasi01", {0, 0, 1}, {0, 0, 0} },
    { GAME_OPTIONS_PAGE, TOP_PAGE, 1, "Part_adv_pause_energy01", {0, 0, 1}, {0, 0, 0} },
    { GAME_OPTIONS_PAGE, TOP_PAGE, 1, "Part_dragonball01", {0, 0, 1}, {0, 0, 0} },
    { GAME_OPTIONS_PAGE, LISTS, 0, "List_0", {-2, 7, 1}, {-30, 7, 1} },
    { GAME_OPTIONS_PAGE, LISTS, 0, "Part_button_decide01", {-30, 0, 1}, {77, 0, 1} },
    { GAME_OPTIONS_PAGE, LISTS, 0, "Part_button_shortcut_set01", {0, 0, 1}, {80, 0, 1} },

    SHOP(SHOP_PAGE),
    { SHOP_PAGE, HEADING, 0, "", {160, 120, 1}, {160, 120, 0} },
    { SHOP_PAGE, LISTS, 0, "List_0", {-14, -17, 1}, {-56, 0, 0.8f} },
    SHOP(BUY_PAGE),
    { BUY_PAGE, TOP_PAGE, 1, "PartRoot_0/Text_nocos", {0, 10, 1}, {72, 0, 0.55f} }, /* "You can't wear this...", in the character's place */
    { BUY_PAGE, HEADING, 0, "", {160, 120, 1}, {160, 120, 0} },
    { BUY_PAGE, LISTS, 0, "List_0", {-10, 5, 1}, {-60, 7, BUY_LIST_SCALE} },
    { BUY_PAGE, BUY_ENERGY, 1, "List_energy01", {-134, 42.5f, 1}, {165, 22, 0.62f} },
    { BUY_PAGE, BUY_ENERGY, 1, "Null_energy/Part_energy01/List_0", {156, 78, 1}, {160, 88, 0.62f} },

    { NOTICES_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    /* a new ally: name and values at three quarters of their size, the character in what that leaves (user, 2026-12-24) */
    { ALLY_PAGE, BACKGROUND, 0, "", {160, 120, 1}, {160, 120, 0} },
    { ALLY_PAGE, STATUS, 1, "Part_status01/HorizontalBar_charaname", {-75, -61, 1}, {-106, -42, 0.75f} },
    { ALLY_PAGE, STATUS, 1, "Part_status01/Null_status", {-72, 43, 1}, {-104, 47, 0.75f} },
    { ALLY_PAGE, STATUS, 1, "Part_status01/Model_char", {0, 0, 1}, {-20, 0, 1} },
    { ALLY_PAGE, STATUS, 1, "Part_status01/Model_status_char_bottom01", {0, 0, 1}, {-20, 0, 1} },
    { ALLY_PAGE, MESSAGE, 0, "?Button_0", {160, 120, 1}, {92, 46, DIALOGUE} },
    { ALLY_PAGE, MESSAGE, 0, "Button_0/Window_0", {0, 0, 1}, {0, 0, 0} },
    { ALLY_PAGE, MESSAGE, 0, "Button_0/Null_cursor", {0, 0, 1}, {0, 0, 0} },

    /* ---- texts and questions, at three quarters of their size (user, 2026-12-24). A box stays in its corner of the picture ---- */
    { ANY_PAGE, SPEECH_LEFT, 1, "", {200, 120, 1}, {150, 150, DIALOGUE} },
    { ANY_PAGE, SPEECH_RIGHT, 1, "", {200, 120, 1}, {250, 150, DIALOGUE} },
    /* a text over everything goes to the middle; one in a box stays at the left edge, which cuts off the box's circle */
    { ANY_PAGE, MESSAGE, 1, "Button_0/Null_message", {0, 0, 1}, {0, 0, DIALOGUE} }, /* the news after loading, over a dark picture of their own */
    /* Its window is a slanted one, larger than the bottom screen, whose edges cut it off so that only two corners are seen. The top screen is
     * wider and showed most of it: "the entire screen is rotated" (user, 2026-12-28). A straight band takes its place, see add_band */
    { ANY_PAGE, MESSAGE, 0, "Button_0/Window_0", {0, 0, 1}, {0, 0, 0} },
    { ANY_PAGE, MESSAGE, 0, "Button_0/Null_cursor", {0, 0, 1}, {94, -81, 1} },
    /* boxes with a tail on the top screen: see place_box */
    { ANY_PAGE, MESSAGE, 0, "?Button_0", {160, 120, 1}, {200, 120, DIALOGUE} },
    { ANY_PAGE, MESSAGE, 0, "?PartRoot_0", {160, 120, 1}, {120, 150, DIALOGUE} },
    /* the answers themselves: see place_answers */
    { ANY_PAGE, ANSWERS, 0, "Part_window_dra01", {90, 90, 1}, {90, 90, 0} },
    { ANY_PAGE, ANSWERS, 0, "Part_msg_back01", {0, 0, 1}, {0, 0, 0} },
    { ANY_PAGE, MESSAGE_COVER, 0, "Null_0/Part_msg_back01", {0, 0, 1}, {0, 0, 0} },
    /* the turning star that waits for a button. The text has one too; without a text this one is shown, in the same corner (user, 2026-12-26) */
    { ANY_PAGE, MESSAGE_COVER, 0, "", {160, 120, 1}, {240, 120, 1} },
    { EMPTY_WAIT, MESSAGE_COVER, 0, "Null_0/Part_cursor02", {143, 105, 1}, {143, 105, 1} },
    { ANY_PAGE, MESSAGE_COVER, 0, "Null_0/Part_cursor02", {143, 105, 1}, {143, 105, 0} },
    { ANY_PAGE, MAXIMUMS_COVER, 0, "Null_0/Part_msg_back01", {0, 0, 1}, {0, 0, 0} },
    { ANY_PAGE, MAXIMUMS_COVER, 0, "Null_0/Part_cursor02", {143, 105, 1}, {143, 105, 0} },
};
enum { PLACE_COUNT = sizeof PLACES / sizeof *PLACES };

/* for the port, once a shown frame: where the box to search characters goes. at gets its left end, its upper or lower edge and its width in the
 * top screen's columns and lines. 0: its usual place, 1: at[1] is its upper edge, 2: its lower one. Always beside the list it is for
 * (user, 2026-12-24): right above the row of the page "Character List", below the characters who can learn a special move. */
enum { SEARCH_WAITS = 4,            /* added to the edge: a question is up, the box stays where it is, gray, and takes nothing */
       SEARCH_HIDDEN = 8 };         /* there is no list to search at the moment */
int fusions_one_screen_search_place(int of_moves, float at[3]) {
    if (!menus_on_top()) return 0;
    if (screen.page == CHARACTERS_PAGE) return at[0] = 196, at[1] = 178, at[2] = 168, 2;
    int waits = screen.page != screen.below ? SEARCH_WAITS : 0;
    /* between the headings "Teachable Characters", which ends at 130, and "Special Move to Learn", which begins at 211 */
    if (screen.below == LEARN_PAGE) return screen.forgets ? SEARCH_HIDDEN : (at[0] = 143, at[1] = 179, at[2] = 65, 2 | waits);
    if (screen.below == FUSION_FIRST_PAGE || screen.below == FUSION_UNDO_PAGE) return at[0] = 196, at[1] = 178, at[2] = 168, 2 | waits;
    if (screen.below == FUSION_SECOND_PAGE) return at[0] = 196, at[1] = 178, at[2] = 134, 2 | waits;
    /* both in one line and as wide as each other, each under its list, above the bar (user, 2026-12-29) */
    if (screen.below == MOVES_PAGE) return at[0] = of_moves ? 13 : 215, at[1] = 175, at[2] = 172, 1 | waits;
    return 0;
}

static uint32_t page_at(Context *ctx, uint32_t menu, uint32_t depth) {
    return mem_read32(ctx, menu + MENU_PAGE_HASH + MENU_PAGE_SIZE * depth);
}

/* The page whose places count for a layout of the page at this depth: a message is arranged for what is below it. */
static uint32_t page_below_messages(Context *ctx, uint32_t menu, uint32_t depth) {
    while (depth && page_at(ctx, menu, depth) == MESSAGE_PAGE) depth--;
    return page_at(ctx, menu, depth);
}

static uint32_t pane_at(Context *ctx, uint32_t pane, const char *path) {
    char name[48];
    if (*path == '?') return pane && child_named(ctx, pane, path + 1) ? pane : 0;
    while (pane && *path) {
        size_t length = strcspn(path, "/");
        if (length >= sizeof name) return 0;
        memcpy(name, path, length);
        name[length] = 0;
        int second = length > 2 && !strcmp(name + length - 2, "#2"); /* "#2": the second one of that name */
        if (second) name[length - 2] = 0;
        pane = child_named(ctx, pane, name);
        if (second && pane) pane = next_named(ctx, pane, name);
        path += length + (path[length] == '/');
    }
    return pane;
}

static int is_room_page(uint32_t page) {
    return page == ROOM_PAGE || page == LOCAL_PAGE || page == ONLINE_PAGE || page == RANKING_PAGE || page == FIND_OPPONENT_PAGE || page == FIND_PARTNER_PAGE;
}

/* is this entry about a layout of this page, in a menu that starts with that one */
static int is_for(const struct change *change, uint32_t page, uint32_t first_page) {
    /* a switch, so that two of our own numbers that are the same don't compile: WARP_LEAVES had EMPTY_WAIT's for a while, and a conversation
     * that waits without a text had no star (user, 2026-12-29) */
    switch (change->page) {
    case WARP_LEAVES: return page == WARP_PAGE && !screen.asks && screen.warp_asked;
    case HISTORY_ART: return page == HISTORY_PAGE && screen.art_only;
    case HISTORY_STORY: return page == HISTORY_PAGE && screen.asks;
    case MOVES_ASKS: return page == MOVES_PAGE && screen.asks;
    case EMPTY_WAIT: return screen.waits > 0;
    case CHANGING_ROOM: return first_page == CREATION_MENU && screen.changing;
    case ROOM_PAGES: return is_room_page(page);
    }
    return change->page == ANY_PAGE || change->page == page || (change->page == CREATION_MENU && first_page == CREATION_MENU);
}

/* A "HorizontalBar" (class 0x6DFBD0) has three pictures: its left end, its middle and its right end. The game works out their places once, from the
 * bar's width; the middle is made narrower and the ends come closer. (Seen in memory, 2026-12-23.)
 * They are a block of memory of their own, most of the time right behind the bar but not always equally far (0x278, 0x2E0 and 0x310 seen), so only
 * the bar's own pointers count. With fixed distances this wrote into the heap's lists, and the game stood still when the character's creation
 * closed (user, 2026-12-31). */
enum { BAR_CLASS = 0x6DFBD0, BAR_PARTS = 0x1A8, BAR_PART_COUNT = 0x1AC, BAR_HAS_PARTS = 3 };
/* the panes of the left end, the middle and the right end; 0 if this isn't a bar with all of them */
static int bar_parts(Context *ctx, uint32_t bar, uint32_t part[BAR_HAS_PARTS]) {
    if (!bar || mem_read32(ctx, bar) != BAR_CLASS || mem_read32(ctx, bar + BAR_PART_COUNT) != BAR_HAS_PARTS) return 0;
    uint32_t parts = mem_read32(ctx, bar + BAR_PARTS);
    for (int i = 0; i < BAR_HAS_PARTS; i++) {
        part[i] = parts ? mem_read32(ctx, parts + 4 * i) : 0;
        if (!part[i]) return 0;
    }
    return 1;
}
static void set_bar_width(Context *ctx, uint32_t bar, float game, float width) {
    enum { SCISSOR_CLASS = 0x6DF54C };  /* what is outside of it isn't drawn: its own size counts */
    if (mem_read32(ctx, bar) == SCISSOR_CLASS) {
        write_float(ctx, bar + PANE_WIDTH, width);
        return;
    }
    uint32_t part[BAR_HAS_PARTS];
    if (!bar_parts(ctx, bar, part)) return;
    float end = read_float(ctx, part[0] + PANE_WIDTH), middle = game - 2 * end;
    if (end <= 0 || middle <= 0) return;    /* not set up yet */
    write_float(ctx, part[0] + PANE_X, -(width - end) / 2);
    write_float(ctx, part[1] + PANE_SCALE_X, (width - 2 * end) / middle);
    write_float(ctx, part[2] + PANE_X, (width - end) / 2);
}

/* A model that is smaller only across and down keeps its whole depth, which comes to the side when it turns: a head as long as a loaf (user,
 * 2026-12-25). The game can scale the depth too, by a bit of the pane. The model is in this pane or somewhere below: a page that is made smaller as a
 * whole has it several panes down (user, 2026-12-30: the team's page was still stretched). */
enum { MODEL_DEEPEST = 8 };
static void scale_depth_below(Context *ctx, uint32_t pane, int ours, int deep) {
    if (mem_read32(ctx, pane) == MODEL_CLASS) {
        uint8_t bits = mem_read8(ctx, pane + MODEL_SCALING);
        mem_write8(ctx, pane + MODEL_SCALING, (uint8_t)(ours ? bits | SCALE_DEPTH_TOO : bits & ~SCALE_DEPTH_TOO));
        return;
    }
    uint32_t node = mem_read32(ctx, pane + PANE_FIRST_CHILD);
    for (int i = 0; node && i < PANE_MOST_CHILDREN; i++) {
        if (deep < MODEL_DEEPEST) scale_depth_below(ctx, node - 4, ours, deep + 1);
        node = mem_read32(ctx, node - 4 + PANE_NEXT);
    }
}
static void scale_depth(Context *ctx, uint32_t pane, int ours) { scale_depth_below(ctx, pane, ours, 0); }

/* Writes our place, or the game's where ours is still written. Hiding leaves the place alone: the game may have more than one for it,
 * like the circle behind two answers or three. */
static void move_pane(Context *ctx, uint32_t pane, const struct change *change, int ours) {
    struct place left[2] = { change->game, change->ours };
    if (change->game_width == FROM_LEFT) for (int i = 0; i < 2; i++) left[i].x += read_float(ctx, pane + PANE_WIDTH) / 2 * left[i].scale;
    const struct place *own = &left[1], *to = &left[ours != 0];
    int hides = own->scale == 0;
    if (!ours) {
        if (read_float(ctx, pane + PANE_SCALE_Y) != own->scale) return;
        if (!hides && (read_float(ctx, pane + PANE_X) != own->x || read_float(ctx, pane + PANE_Y) != own->y)) return;
    }
    if (change->our_width) set_bar_width(ctx, pane, change->game_width, ours ? change->our_width : change->game_width);
    if (hides) {
        /* put away where another page of ours had it (a story's title, then Y): back to the game's place as well */
        if (!ours && read_float(ctx, pane + PANE_X) == own->x && read_float(ctx, pane + PANE_Y) == own->y) {
            write_float(ctx, pane + PANE_X, to->x);
            write_float(ctx, pane + PANE_Y, to->y);
        }
        write_float(ctx, pane + PANE_SCALE_X, to->scale);
        write_float(ctx, pane + PANE_SCALE_Y, to->scale);
    } else {
        place(ctx, pane, to->x, to->y, to->scale);
        if (to->wider) write_float(ctx, pane + PANE_SCALE_X, to->scale * to->wider);
        if (own->scale != change->game.scale) scale_depth(ctx, pane, ours);
    }
}

/* The room's list begins at its upper end (-52), a list of who waits is centered: its only line was a line and a half lower than the choices before
 * it. The first line is always at the same place, so the player's finger or eyes stay there. A list that scrolls has its first line above the end. */
static float room_list_y(Context *ctx, uint32_t list) {
    enum { FIRST_LINE = -52 };
    uint32_t node = mem_read32(ctx, list + PANE_FIRST_CHILD);
    float first = node ? read_float(ctx, node - 4 + PANE_Y) : FIRST_LINE;
    return ROOM_LIST_Y + (first > FIRST_LINE && first <= 0 ? (FIRST_LINE - first) * ROOM_LIST_SCALE : 0);
}

/* Is this a menu to show whole on one screen, in any scene: its upper page (messages aside) or its first one has places here. */
static int has_places(Context *ctx, uint32_t menu, uint32_t depth) {
    uint32_t page = page_below_messages(ctx, menu, depth - 1), first = page_at(ctx, menu, 0);
    if (is_room_page(page) || is_room_page(first)) return 1;
    for (int i = 0; i < PLACE_COUNT; i++) if (PLACES[i].page != ANY_PAGE && (PLACES[i].page == page || PLACES[i].page == first)) return 1;
    return 0;
}

/* Does this menu have answers to pick from: the field's questions ("Go outside?") and conversations, which are menus of the same class.
 * (Until 2026-12-23 only conversations were known, by their own object: the field's questions had no Yes and No.) */
static int shows_answers(Context *ctx, uint32_t menu) {
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (layout && mem_read32(ctx, layout + LAYOUT_HASH) == ANSWERS
            && (mem_read8(ctx, layout + LAYOUT_FLAGS) & (LAYOUT_IN_USE | LAYOUT_IS_TOP)) == LAYOUT_IN_USE) return 1;
    }
    return 0;
}

/* Is a text of the bottom screen up in this menu: "Save complete." and the like, which wait for a button (user, 2026-12-24: after "Save and
 * continue" the game seemed to be frozen). A conversation has its own texts on the top screen. */
static int shows_message(Context *ctx, uint32_t menu, uint32_t depth) {
    if (page_at(ctx, menu, depth - 1) != MESSAGE_PAGE) return 0;
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (layout && mem_read32(ctx, layout + LAYOUT_HASH) == MESSAGE
            && (mem_read8(ctx, layout + LAYOUT_FLAGS) & (LAYOUT_IN_USE | LAYOUT_IS_TOP)) == LAYOUT_IN_USE) return 1;
    }
    return 0;
}

static int is_changing_room(Context *ctx, uint32_t menu) {
    if (page_at(ctx, menu, 0) != CREATION_MENU) return 0;
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (!layout || !(mem_read8(ctx, layout + LAYOUT_FLAGS) & LAYOUT_IN_USE) || mem_read32(ctx, layout + LAYOUT_HASH) != CREATION_TOP) continue;
        uint32_t root = mem_read32(ctx, layout + LAYOUT_ROOT);
        if (root && !pane_at(ctx, root, "PartRoot_0/HorizontalBar_obi01")) return 1;
    }
    return 0;
}

/* The box of a text on the top screen, of any page (the field's questions, Giru's quiz has layouts of its own): three quarters of its size, in the
 * lower corner of the side it has its tail on (user, 2026-12-26: all of them). The game has the box's middle left or right of the screen's.
 * Returns -1 or 1 for the side, 0 when the layout is no such box. */
static int box_side(Context *ctx, uint32_t root) {
    uint32_t box = pane_at(ctx, root, "PartRoot_0/Button_0/HorizontalBar_0");
    if (!box || !child_named(ctx, box, "Null_message")) return 0;
    return read_float(ctx, box + PANE_X) > 0 ? 1 : -1;
}

static void place_box(Context *ctx, uint32_t root, int side, int ours) {
    float x = side < 0 ? 150 : 250;
    if (ours) place(ctx, root, x, 150, DIALOGUE);
    else if (read_float(ctx, root + PANE_SCALE_Y) == DIALOGUE && read_float(ctx, root + PANE_X) == x) place(ctx, root, 200, 120, 1);
}

/* The box of a question on the bottom screen, which is always in the lower left corner here. Some have their round end at the left (Warp's), others
 * at the right, where the bottom screen's edge cuts it off. Here nothing did: a straight cut in the middle of the picture (the shop's, 2026-12-30).
 * Those are turned round, so that the end is at the left edge like the others', and what is written in them back again. */
enum { BOX_X = 11,                  /* the box's middle, right or left of the layout's */
       BOX_WRITING = 29 };          /* its writing is that much further right in a box with its end at the left */
static void turn_question_box(Context *ctx, uint32_t root, int ours) {
    uint32_t box = pane_at(ctx, root, "PartRoot_0/Button_0/HorizontalBar_0");
    if (!box) return;
    int turned = read_float(ctx, box + PANE_SCALE_X) < 0;
    if (ours ? turned || read_float(ctx, box + PANE_X) != BOX_X : !turned) return;
    write_float(ctx, box + PANE_X, ours ? -BOX_X : BOX_X);
    write_float(ctx, box + PANE_SCALE_X, ours ? -1 : 1);
    uint32_t node = mem_read32(ctx, box + PANE_FIRST_CHILD);
    for (int i = 0; node && i < PANE_MOST_CHILDREN; i++) {
        write_float(ctx, node - 4 + PANE_X, ours ? -BOX_WRITING : 0);   /* the game has 0 for all of them */
        write_float(ctx, node - 4 + PANE_SCALE_X, ours ? -1 : 1);
        node = mem_read32(ctx, node - 4 + PANE_NEXT);
    }
}

/* The answers are at the edge of the screen, beside the box with the question: at the right one, or at the left one when the box is on the right (user,
 * 2026-12-26). Where a character or values are beside the box, they are above it at its own edge. Their list is filled from its upper end in a
 * conversation and from its lower one over a page, so the lowest answer is looked for. On the bottom screen they are cut off by its right edge;
 * here they are whole. */
enum {
    ANSWERS_X = 73, ANSWERS_WIDTH = 193, ANSWER_HEIGHT = 35, /* the list's middle from the layout's, and an answer */
    QUESTION_TOP = 190,                                      /* the box of a question, in the top screen's pixels */
    ANSWERS_GAP = 3,                                         /* to the edges and to the box */
};
#define MOVES_ANSWERS 0.5f              /* their size on the card of the moves, where there are up to three */
#define MOVES_ANSWERS_LEFT 14           /* and their left end, inside the card's */
static void place_answers(Context *ctx, uint32_t menu, uint32_t root, uint32_t page, uint32_t first_page, int ours) {
    if (!ours) {
        float scale = read_float(ctx, root + PANE_SCALE_Y);
        if (scale == DIALOGUE || scale == MOVES_ANSWERS) place(ctx, root, 160, 120, 1);
        return;
    }
    uint32_t list = child_named(ctx, root, "List_0"), pane = list ? child_named(ctx, list, "Part_button_default02") : 0;
    if (!pane) return;
    float half = read_float(ctx, list + PANE_HEIGHT) / 2, lowest = -half;
    for (int i = 0; pane && i < PANE_MOST_CHILDREN; i++, pane = next_named(ctx, pane, "Part_button_default02")) {
        float end = read_float(ctx, pane + PANE_Y) + ANSWER_HEIGHT / 2.0f;
        if (mem_read8(ctx, pane + PANE_SHOWN) & 1 && end > lowest) lowest = end;
    }
    if (lowest > half) lowest = half; /* more than there is room for */
    int right = 0;
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i), speech = layout ? mem_read32(ctx, layout + LAYOUT_ROOT) : 0;
        if (!speech || (mem_read8(ctx, layout + LAYOUT_FLAGS) & (LAYOUT_IN_USE | LAYOUT_IS_TOP)) != (LAYOUT_IN_USE | LAYOUT_IS_TOP)) continue;
        if (!(mem_read8(ctx, speech + PANE_SHOWN) & 1)) continue;
        uint32_t name = mem_read32(ctx, layout + LAYOUT_HASH);
        right |= name == SPEECH_RIGHT || box_side(ctx, speech) > 0;
    }
    float at_left = ANSWERS_GAP - DIALOGUE * (ANSWERS_X - ANSWERS_WIDTH / 2.0f), x = TOP_COLUMNS - ANSWERS_GAP - DIALOGUE * (ANSWERS_X + ANSWERS_WIDTH / 2.0f);
    float bottom = BOTTOM_LINES - ANSWERS_GAP;
    if (page == MOVES_PAGE) { /* in the card, at its left */
        place(ctx, root, MOVES_ANSWERS_LEFT - MOVES_ANSWERS * (ANSWERS_X - ANSWERS_WIDTH / 2.0f), 117 - MOVES_ANSWERS * (read_float(ctx, list + PANE_Y) + lowest), MOVES_ANSWERS);
        return;
    }
    if (right) x = at_left;
    /* no room beside the box: the character stands there, or the energies are */
    else if (first_page == CREATION_MENU || page == BUY_PAGE || page == SHOP_PAGE) x = at_left, bottom = QUESTION_TOP - ANSWERS_GAP;
    place(ctx, root, x, bottom - DIALOGUE * (read_float(ctx, list + PANE_Y) + lowest), DIALOGUE);
}

enum { SEEN_ROWS = 0x408,           /* of a list's pane: how many rows of it are seen */
       BUY_GAME_ROWS = 5, BUY_OUR_ROWS = 7 }; /* of the shop's outfits, see 0x3EA0E0 below */

/* The scroll bar beside more rows than the game has: the game works out its knob and the black behind it from the height of the bar's own pane at every
 * update, 140 for five rows. (Seen in memory, 2026-12-26.) */
enum { SCROLL_CLASS = 0x6DFC6C, SCROLL_HEIGHT = 140, ROW_PITCH = 32 };
static void set_scroll_height(Context *ctx, uint32_t list, int more_rows) {
    uint32_t bar = pane_at(ctx, list, "Part_scrollbar01/VerticalScrollBar_0");
    if (bar && mem_read32(ctx, bar) == SCROLL_CLASS) write_float(ctx, bar + PANE_HEIGHT, SCROLL_HEIGHT + more_rows * ROW_PITCH);
}

/* Where the list itself takes touches: a rectangle from its pane's middle, x, y, width, height. The game makes it as high as the rows but begins it
 * at the top of the pane, which has the height of five: with more it went down over the back button. (Seen in memory, 2026-12-26.) */
enum { LIST_TOUCH_Y = 0x3AC, LIST_TOUCH_HEIGHT = 0x3B4 };
static void center_list_touch(Context *ctx, uint32_t list) {
    float height = BUY_OUR_ROWS * ROW_PITCH;
    if (read_float(ctx, list + LIST_TOUCH_HEIGHT) == height) write_float(ctx, list + LIST_TOUCH_Y, -height / 2);
}

/* The game's back button is in the lower left corner of the bottom screen on every page, and that is where it is here (user, 2026-12-26: "in the bottom
 * left at all times"): at the same distance from the edges and as large, wherever the rest of its layout went. In all the pages its pane is at 0, 0
 * and the button in it at -145.5, 103. A text in the box of the one on the left fills that corner; the button is right above it then. */
#define BACK_GAME_X (-145.5f)
#define BACK_GAME_Y 103
#define BACK_X (160 + BACK_GAME_X)
#define BACK_Y (120 + BACK_GAME_Y)
enum { BACK_ABOVE_BOX = 152 };
static void place_back_button(Context *ctx, uint32_t root, int above_box, int ours) {
    uint32_t pane = child_named(ctx, root, "Part_button_back01");
    if (!pane) pane = child_named(ctx, root, "button_back01");
    if (!pane) return;
    if (!ours) {
        place(ctx, pane, 0, 0, 1);
        return;
    }
    float scale = read_float(ctx, root + PANE_SCALE_Y);
    if (!(scale > 0.1f)) return;
    place(ctx, pane, (BACK_X - read_float(ctx, root + PANE_X) - BACK_GAME_X) / scale, ((above_box ? BACK_ABOVE_BOX : BACK_Y) - read_float(ctx, root + PANE_Y) - BACK_GAME_Y) / scale, 1 / scale);
}

/* After "Yes" to "Warp to this point?" the page comes back only to leave: its list and the radar were there again for a moment (user,
 * 2026-12-28). It counts as asked until it has been shown as it is for some updates in a row, as after "No". */
static void note_warp_question(Context *ctx, uint32_t menu, uint32_t depth) {
    if (page_below_messages(ctx, menu, depth - 1) != WARP_PAGE) screen.warp_asked = 0;
    else if (screen.asks) screen.warp_asked = WARP_STAYS_AFTER;
    else if (screen.warp_asked) {
        uint32_t page = mem_read32(ctx, menu + MENU_PAGE + MENU_PAGE_SIZE * (depth - 1)), state = page ? mem_read8(ctx, page + PAGE_STATE) : 0;
        LOG("picture %d: \"Warp\" after its question, state %u\n", screen.pictures, state);
        screen.warp_asked = state == PAGE_IS_SHOWN ? screen.warp_asked - 1 : WARP_STAYS_AFTER;
    }
}

/* ---- the button that puts the texts of "Dragon Ball History" away ---- */
enum { PAD_OBJECT = 0x6FEC3C, PAD_STATUS = 0x54,    /* what is held, as in battle_speed.c */
       PAD_Y = 0x800,
       HISTORY_CLOSED = 30 };                       /* pictures without the page until its texts are back */
static void note_history(Context *ctx, uint32_t menu, uint32_t depth) {
    if (page_below_messages(ctx, menu, depth - 1) != HISTORY_PAGE) return;
    if (screen.pictures - screen.history_seen > HISTORY_CLOSED) screen.art_only = 0;
    screen.history_seen = screen.pictures;
    uint32_t object = mem_read32(ctx, PAD_OBJECT), pad = object ? mem_read32(ctx, object + PAD_STATUS) : 0, held = pad ? mem_read32(ctx, pad) : 0;
    if (wanted() && held & ~screen.held & PAD_Y) screen.art_only = !screen.art_only;
    screen.held = held;
}

static void show_history_button(Context *ctx, uint32_t root, int ours) {
    uint32_t pane = pane_at(ctx, root, HISTORY_BUTTON);
    if (!pane) return;
    uint32_t shown = mem_read8(ctx, pane + PANE_SHOWN);
    mem_write8(ctx, pane + PANE_SHOWN, (uint8_t)(ours ? shown | 1 : shown & ~1u));
}

/* Its text has to be set by the game, 0x13CBE0. That is called before the update of the menu (0x370E50, replaced in skip_notifications.c) and comes
 * back to its beginning; what it needs then is on the game's stack, as the host can stop the game in between and go on without us. */
#define MENU_UPDATE 0x00370E50u
#define SET_TEXT 0x0013CBE0u            /* pane, UTF-16 text, 1, 0 */
#define TEXT_MAGIC 0x74786574u          /* "text" */
enum { TEXT_FRAME_MAGIC = 0x00, TEXT_FRAME_ENTRY = 0x04, TEXT_FRAME_REGISTERS = 0x08, TEXT_FRAME_RETURN = 0x18, TEXT_FRAME_TEXT = 0x20, TEXT_FRAME_SIZE = 0x60 };

/* <7=28> is the picture of the button Y (message/icon.jarc). mods/game_texts */
static const char *const HISTORY_BUTTON_TEXT[] = {"<7=28> Text", "<7=28> Text", "<7=28> Texto", "<7=28> Texte", "<7=28> Testo", "<7=28> 文章"};
const char *fusions_own_text(Context *ctx, const char *const *lines);
int fusions_write_own(Context *ctx, uint32_t at, int room, const char *text);

int fusions_one_screen_text_is_set(Context *ctx) {
    uint32_t sp = ctx->r[13];
    if (mem_read32(ctx, sp + TEXT_FRAME_MAGIC) != TEXT_MAGIC || mem_read32(ctx, sp + TEXT_FRAME_ENTRY) != sp + TEXT_FRAME_SIZE) return 0;
    for (int i = 0; i < 4; i++) ctx->r[i] = mem_read32(ctx, sp + TEXT_FRAME_REGISTERS + 4 * i);
    ctx->r[14] = mem_read32(ctx, sp + TEXT_FRAME_RETURN);
    mem_write32(ctx, sp + TEXT_FRAME_MAGIC, 0);
    ctx->r[13] = sp + TEXT_FRAME_SIZE;
    return 1;
}

/* the pane that needs a text, or 0: one without a text has no height */
static uint32_t empty_history_button(Context *ctx, uint32_t menu) {
    if (!wanted() || mem_read32(ctx, menu) != MENU_CLASS) return 0;
    uint32_t depth = mem_read32(ctx, menu + MENU_DEPTH);
    if (!depth || depth > MENU_MOST_PAGES || page_below_messages(ctx, menu, depth - 1) != HISTORY_PAGE) return 0;
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i), root = layout ? mem_read32(ctx, layout + LAYOUT_ROOT) : 0;
        if (!root || !(mem_read8(ctx, layout + LAYOUT_FLAGS) & LAYOUT_IN_USE) || mem_read32(ctx, layout + LAYOUT_HASH) != HISTORY_HEAD) continue;
        uint32_t pane = pane_at(ctx, root, HISTORY_BUTTON);
        return pane && read_float(ctx, pane + PANE_HEIGHT) == 0 ? pane : 0;
    }
    return 0;
}

/* 1: the text is being set, and *went_to says where the game is now */
int fusions_one_screen_text(Context *ctx, uint32_t *went_to) {
    uint32_t pane = empty_history_button(ctx, ctx->r[0]);
    if (!pane) return 0;
    uint32_t sp = ctx->r[13] - TEXT_FRAME_SIZE;
    mem_write32(ctx, sp + TEXT_FRAME_MAGIC, TEXT_MAGIC);
    mem_write32(ctx, sp + TEXT_FRAME_ENTRY, ctx->r[13]);
    for (int i = 0; i < 4; i++) mem_write32(ctx, sp + TEXT_FRAME_REGISTERS + 4 * i, ctx->r[i]);
    mem_write32(ctx, sp + TEXT_FRAME_RETURN, ctx->r[14]);
    int letters = fusions_write_own(ctx, sp + TEXT_FRAME_TEXT, (TEXT_FRAME_SIZE - TEXT_FRAME_TEXT) / 2 - 1, fusions_own_text(ctx, HISTORY_BUTTON_TEXT));
    mem_write16(ctx, sp + TEXT_FRAME_TEXT + 2 * letters, 0);
    ctx->r[0] = pane;
    ctx->r[1] = sp + TEXT_FRAME_TEXT;
    ctx->r[2] = 1;
    ctx->r[3] = 0;
    ctx->r[13] = sp;
    ctx->r[14] = MENU_UPDATE;
    ctx->r[15] = SET_TEXT;
    ctx->thumb = 0;
    *went_to = recomp_call(ctx);
    return 1;
}

/* The lines of a story end where they do in the game's file, in the other languages later than in English: as large as the card has room for.
 * The pane is as wide as its longest line. */
#define HISTORY_LINES "Button_0/Null_message/Text_0"
enum { HISTORY_ROOM = 164 };        /* columns of the card for the text */
static void fit_history(Context *ctx, uint32_t root, int ours) {
    uint32_t pane = pane_at(ctx, root, HISTORY_LINES);
    if (!pane) return;
    float columns = read_float(ctx, pane + PANE_WIDTH) * HISTORY_SCALE;
    place(ctx, pane, read_float(ctx, pane + PANE_X), read_float(ctx, pane + PANE_Y), ours && columns > HISTORY_ROOM ? HISTORY_ROOM / columns : 1);
}

static void place_menu(Context *ctx, uint32_t menu, uint32_t depth, int ours) {
    screen.changing = is_changing_room(ctx, menu);
    screen.asks = page_at(ctx, menu, depth - 1) == MESSAGE_PAGE;
    note_warp_question(ctx, menu, depth);
    screen.forgets = 0;
    int left_box = 0;
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i), root = layout ? mem_read32(ctx, layout + LAYOUT_ROOT) : 0;
        if (!root || (mem_read8(ctx, layout + LAYOUT_FLAGS) & (LAYOUT_IN_USE | LAYOUT_IS_TOP)) != (LAYOUT_IN_USE | LAYOUT_IS_TOP)) continue;
        if (mem_read32(ctx, layout + LAYOUT_PAGE_DEPTH) < depth && mem_read8(ctx, root + PANE_SHOWN) & 1 && box_side(ctx, root) < 0) left_box = 1;
    }
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (!layout) continue;
        uint32_t flags = mem_read8(ctx, layout + LAYOUT_FLAGS), root = mem_read32(ctx, layout + LAYOUT_ROOT);
        uint32_t of_page = mem_read32(ctx, layout + LAYOUT_PAGE_DEPTH), name = mem_read32(ctx, layout + LAYOUT_HASH);
        if (!(flags & LAYOUT_IN_USE) || !root || of_page >= depth) continue;
        uint32_t page = page_below_messages(ctx, menu, of_page);
        /* the page keeps the list of characters, but doesn't show it from "can't learn any more" on (flag 1 seen changing there, 2026-12-25) */
        if (name == LISTS && page == LEARN_PAGE && !(mem_read8(ctx, root + PANE_SHOWN) & 1)) screen.forgets = 1;
        int side = flags & LAYOUT_IS_TOP ? box_side(ctx, root) : 0;
        if (side) place_box(ctx, root, side, ours);
        if (name == MESSAGE && !(flags & LAYOUT_IS_TOP)) turn_question_box(ctx, root, ours);
        if (name == HISTORY_HEAD && page == HISTORY_PAGE) show_history_button(ctx, root, ours);
        if (name == ANSWERS && !(flags & LAYOUT_IS_TOP)) place_answers(ctx, menu, root, page, page_at(ctx, menu, 0), ours);
        for (int k = 0; k < PLACE_COUNT; k++) {
            const struct change *change = &PLACES[k];
            /* the options keep the pause menu's top part, which has to go back with them */
            int kept = !ours && page == GAME_OPTIONS_PAGE && name == TOP_PAGE && change->page == PAUSE_PAGE;
            if (change->layout != name || change->top != (flags & LAYOUT_IS_TOP) || !(kept || is_for(change, page, page_at(ctx, menu, 0)))) continue;
            int earlier = 0;
            for (int j = 0; j < k && !earlier; j++)
                earlier = PLACES[j].layout == name && PLACES[j].top == change->top && !strcmp(PLACES[j].pane, change->pane)
                    && is_for(&PLACES[j], page, page_at(ctx, menu, 0));
            if (earlier) continue;
            uint32_t pane = pane_at(ctx, root, change->pane);
            if (!pane) continue;
            int room_list = name == ROOM_LIST && change->page == ROOM_PAGES;
            /* back to the place that move_pane knows, so that it finds ours again */
            if (room_list && !ours && read_float(ctx, pane + PANE_X) == ROOM_LIST_X) write_float(ctx, pane + PANE_Y, ROOM_LIST_Y);
            move_pane(ctx, pane, change, ours);
            if (room_list && ours) write_float(ctx, pane + PANE_Y, room_list_y(ctx, pane));
            if (name == LISTS && page == BUY_PAGE && !strcmp(change->pane, "List_0")) {
                int more = mem_read32(ctx, pane + SEEN_ROWS) == BUY_OUR_ROWS;
                set_scroll_height(ctx, pane, more ? BUY_OUR_ROWS - BUY_GAME_ROWS : 0);
                if (more) center_list_touch(ctx, pane);
                /* filled for One Screen and shown on two again: smaller, until the page is opened anew */
                if (!ours && more) place(ctx, pane, change->game.x, change->game.y, (float)BUY_GAME_ROWS / BUY_OUR_ROWS);
            }
        }
        if (name == MESSAGE && page == HISTORY_PAGE && !(flags & LAYOUT_IS_TOP)) fit_history(ctx, root, ours);
        if (!(flags & LAYOUT_IS_TOP)) place_back_button(ctx, root, left_box, ours);
    }
}

/* The text of a question is on the top screen's part of the page, so the lists of the pages below would lie over it (user, 2026-12-23, "Wear
 * this clothing?" and the end of the character's creation). While one is up they aren't drawn: the lowest order that still is, or 0. */
static uint32_t lowest_order(Context *ctx, uint32_t menu, uint32_t depth) {
    uint32_t lowest = 0, message = depth - 1;
    if (!message || (page_at(ctx, menu, message) != MESSAGE_PAGE && page_at(ctx, menu, message) != SORT_PAGE)) return 0;
    while (message > 1 && page_at(ctx, menu, message - 1) == MESSAGE_PAGE) message--;
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (!layout || (mem_read8(ctx, layout + LAYOUT_FLAGS) & (LAYOUT_IN_USE | LAYOUT_IS_TOP)) != LAYOUT_IN_USE) continue;
        uint32_t order = BOTTOM_MENUS | mem_read32(ctx, layout + LAYOUT_ORDER);
        if (mem_read32(ctx, layout + LAYOUT_PAGE_DEPTH) >= message && (!lowest || order < lowest)) lowest = order;
    }
    return lowest;
}

/* The heading of "Special Move Storage" and what the move does stay under its questions, which take the place of the list (user, 2026-12-25) */
static void keep_below_question(Context *ctx, uint32_t menu) {
    screen.kept_from = screen.kept_to = 0;
    if (!screen.lowest_order || (screen.below != MOVES_PAGE && screen.below != HISTORY_PAGE && screen.below != BONUS_MOVE_PAGE)) return;
    uint32_t kept = screen.below == MOVES_PAGE ? HEADING : screen.below == BONUS_MOVE_PAGE ? FORGET_LIST : HISTORY_HEAD; /* the last one for its button */
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (!layout || mem_read32(ctx, layout + LAYOUT_HASH) != kept || (mem_read32(ctx, layout + LAYOUT_PAGE_DEPTH) && screen.below != BONUS_MOVE_PAGE)) continue; /* that one lies on another page */
        if ((mem_read8(ctx, layout + LAYOUT_FLAGS) & (LAYOUT_IN_USE | LAYOUT_IS_TOP)) != LAYOUT_IN_USE) continue;
        screen.kept_from = BOTTOM_MENUS | mem_read32(ctx, layout + LAYOUT_ORDER);
        screen.kept_to = screen.kept_from + 0x100; /* the next layout's */
    }
}

/* ---- pages that have no places of their own (shops, the arena, Shenron's wishes, ...) ----
 * They are all built alike. What the top screen shows goes to the left, what the bottom one shows to the right, both smaller and whole. A menu
 * with nothing on the top screen goes to the right edge too. Seen with every page the game can make opened in place of "Event" (2026-12-26).
 * Only roots at the game's own place are moved, one that the game moves about itself stays. FUSIONS_ONE_SCREEN_REST=0 leaves such pages alone. */
static const struct place REST_GAME[2] = { { 160, 120, 1, 0 }, { 200, 120, 1, 0 } }; /* bottom, top */
static const struct place REST_TOP = { 100, 124, 0.49f, 0 }, REST_BOTTOM = { 299, 124, 0.62f, 0 }, REST_ALONE = { 286, 124, 0.85f, 0 };
/* Pages whose top part stays as large as it is, or is arranged by REST_PANES; what the bottom screen shows goes where room is, by layout (0: all that
 * have no line of their own). The arena's pages, the tips, the hundred fights and StreetPass were hard to read in two small halves (2026-12-26). */
#define QUIZ_PAGE 0x3CF11F97u           /* "Choose quiz genre!" */
#define QUIZ_ANSWERS_PAGE 0x4C8BF713u
#define HOLE_PAGE 0xAB2C8F4Eu           /* a Timespace Hole and the energy for it */
#define TIPS_PAGE 0x4DDDD86Cu
#define TODAY_PAGE 0xD12D3F7Eu          /* "Today's Tournament", rules and prizes; the second one is of the running one */
#define TOURNAMENT_PAGE 0xE9C567A8u
#define FIGHTERS_PAGE 0xF2ED8689u       /* the arena's "Fighting Team" */
#define OUTLOOK_PAGE 0xDAFE5D35u        /* "Ranking Outlook" */
#define HUNDRED_PAGE 0xD55EA0F4u        /* "100 Man Fight" */
#define STREETPASS_PAGE 0x9257695Fu
#define STREETPASS_LIST_PAGE 0x23EA170Du /* "StreetPass Character List" */
#define WISH_PAGE 0xE6443857u           /* "Choose your wish!" */
#define ARENA_TEXTS 0xB4DE68ABu         /* the arena's pages, bottom screen: headings, rules, */
#define ARENA_LISTS 0x2DD73911u         /* and what there is to pick or press */
static const struct { uint32_t page, layout; struct place place; } REST_KEEPS_TOP[] = {
    /* Giru speaks in a box in the lower left corner: what there is to pick is in the lower right one beside it (user, 2026-12-26) */
    { QUIZ_PAGE, LISTS, { 321, 179, 0.62f, 0 } }, { QUIZ_PAGE, 0, { 321.5f, 181, 0.6f, 0 } },
    { QUIZ_ANSWERS_PAGE, LISTS, { 200, 120, DIALOGUE, 0 } }, /* the ring of a right answer, in the middle */
    { QUIZ_ANSWERS_PAGE, 0, { 270, 205, DIALOGUE, 0 } },
    { HOLE_PAGE, 0, { 220, 96, 0.55f, 0 } },
    /* everything of the tips in the middle: the text, "Choose a tip to view!", the list (user, 2026-12-26) */
    { TIPS_PAGE, LISTS, { 219, 178, 0.66f, 0 } }, { TIPS_PAGE, 0, { 257, 187, 0.7f, 0 } },
    /* the wishes at the right edge, their heading and the line that explains them where the bottom screen has them */
    { WISH_PAGE, LISTS, { 307, 118, 0.8f, 0 } }, { WISH_PAGE, 0, { 160, 120, 1, 0 } },
    /* "Enter" at the right edge between the fights and the prizes */
    { TODAY_PAGE, ARENA_LISTS, { 294, 76, 0.66f, 0 } }, { TODAY_PAGE, 0, { 200, 204, 0.66f, 0 } },
    { TOURNAMENT_PAGE, ARENA_LISTS, { 294, 76, 0.66f, 0 } }, { TOURNAMENT_PAGE, 0, { 200, 204, 0.66f, 0 } },
    { FIGHTERS_PAGE, ARENA_LISTS, { 200, 95, 0.7f, 0 } }, { FIGHTERS_PAGE, 0, { 316, 95, 0.62f, 0 } },
    { OUTLOOK_PAGE, ARENA_LISTS, { 200, 95, 0.7f, 0 } }, { OUTLOOK_PAGE, 0, { 316, 95, 0.62f, 0 } },
    { HUNDRED_PAGE, ARENA_LISTS, { 333, 74, 0.55f, 0 } }, { HUNDRED_PAGE, 0, { 305, 76, 0.6f, 0 } },
    { STREETPASS_PAGE, LISTS, { 331, 92, 0.68f, 0 } }, { STREETPASS_PAGE, 0, { 297, 92, 0.68f, 0 } },
    /* as the top screen has it, in its own size and without the bottom one's heading; the characters met are at the lower right (user, 2026-12-26) */
    { STREETPASS_LIST_PAGE, LISTS, { 318, 160, 0.62f, 0 } }, { STREETPASS_LIST_PAGE, HELP_LINE, { 160, 120, 0, 0 } },
};
/* in every layout: the yellow circle, the black behind the tournament, and the heading's big star */
#define CIRCLE_PANE "Part_window_dra01"
static const struct change REST_PANES[] = { /* the first one that fits a pane counts */
    { STREETPASS_LIST_PAGE, 0, 1, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 1} },
    { STREETPASS_LIST_PAGE, 0, 0, "Part_button_shortcut_a01", {0, 0, 1}, {-34, -2, 1} },
    { ANY_PAGE, 0, 0, CIRCLE_PANE, {0, 0, 1}, {0, 0, 0} },
    { ANY_PAGE, 0, 1, CIRCLE_PANE, {0, 0, 1}, {0, 0, 0} },
    /* the tip's text below the title, the list below that */
    { TIPS_PAGE, 0, 1, "Part_window_obi01", {0, 10, 1}, {15, -46, 0.72f} },
    { TIPS_PAGE, 0, 1, "Null_window", {0, 10, 1}, {15, -46, 0.72f} },
    { TIPS_PAGE, 0, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-4, -4, 0} },
    /* the fights in the upper part, below them the rules on the left and the prizes on the right */
#define TOURNAMENT(page) \
    { page, 0, 1, "Part_tournament01", {10, 0, 1}, {6, -14, 0.72f} }, \
    { page, 0, 0, "List_0", {-43, -23.5f, 1}, {-140, 31, 1} }, \
    { page, 0, 0, "List_1", {-43, 40.5f, 1}, {131, 31, 1} }
    TOURNAMENT(TODAY_PAGE), TOURNAMENT(TOURNAMENT_PAGE),
    { STREETPASS_PAGE, 0, 1, "List_0", {-89, 91, 1}, {-60, 91, 1} }, /* the back button is at its left */
    /* the fights above the team */
    { FIGHTERS_PAGE, 0, 1, "Part_team01", {0, 52, 1}, {0, 70, 0.75f} },
    { OUTLOOK_PAGE, 0, 1, "Part_team01", {0, 52, 1}, {0, 70, 0.75f} },
    { OUTLOOK_PAGE, 0, 0, "Part_button_decide01", {-30, 0, 1}, {120, 76, 1} },
    { QUIZ_PAGE, 0, 0, "Part_help01/HorizontalBar_help01_back01", {0, 80, 1}, {0, 80, 1}, 480, 262 }, /* only beside the box */
    { ANY_PAGE, 0, 0, "Part_tournament01_back01/Window_0", {0, 0, 1}, {0, 0, 0} },
    { ANY_PAGE, 0, 0, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { ANY_PAGE, 0, 1, "Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
    { ANY_PAGE, 0, 1, "Part_tournament01_back01/Part_midasi01/Null_0/Null_midasi_back", {-4, -4, 1}, {-12, -8, 0.36f} },
};

/* does a layout show anything but a background: the pattern is one model, the circle a pane of its own */
static int has_content(Context *ctx, uint32_t root) {
    uint32_t node = mem_read32(ctx, root + PANE_FIRST_CHILD);
    uint32_t circle = child_named(ctx, root, CIRCLE_PANE), pattern = child_named(ctx, root, "Model_0");
    for (int i = 0; node && i < PANE_MOST_CHILDREN; i++) {
        uint32_t pane = node - 4;
        if (pane != circle && pane != pattern) return 1;
        node = mem_read32(ctx, pane + PANE_NEXT);
    }
    return 0;
}

static int is_at(Context *ctx, uint32_t pane, const struct place *place) {
    return read_float(ctx, pane + PANE_X) == place->x && read_float(ctx, pane + PANE_Y) == place->y && read_float(ctx, pane + PANE_SCALE_Y) == place->scale;
}

/* returns if the bottom screen has anything of the page */
static int rest_layouts(Context *ctx, uint32_t menu, uint32_t depth, int ours) {
    static int allowed = -1;
    static uint32_t moved_menu;     /* only what was moved here is put back: a pane of the game may be small for its own reasons */
    if (allowed < 0) {
        const char *rest = getenv("FUSIONS_ONE_SCREEN_REST");
        allowed = !(rest && !strcmp(rest, "0"));
    }
    if (!allowed || page_at(ctx, menu, 0) == LOGOS_PAGE) return 0;
    struct { uint32_t root, name; int top, content; } found[MENU_LAYOUT_COUNT];
    int count = 0, content[2] = { 0, 0 };
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (!layout) continue;
        uint32_t flags = mem_read8(ctx, layout + LAYOUT_FLAGS), root = mem_read32(ctx, layout + LAYOUT_ROOT), name = mem_read32(ctx, layout + LAYOUT_HASH);
        if (!(flags & LAYOUT_IN_USE) || !root || mem_read32(ctx, layout + LAYOUT_PAGE_DEPTH) >= depth) continue;
        if (name == MESSAGE || name == MESSAGE_COVER || name == MAXIMUMS_COVER || name == ANSWERS || name == SPEECH_LEFT || name == SPEECH_RIGHT) continue;
        found[count].root = root, found[count].name = name, found[count].top = (flags & LAYOUT_IS_TOP) != 0;
        found[count].content = has_content(ctx, root);
        content[found[count].top] |= found[count].content;
        count++;
    }
    if (!content[0] || (!ours && moved_menu != menu)) return content[0];
    const struct place *bottom = content[1] ? &REST_BOTTOM : &REST_ALONE, *top = &REST_TOP;
    uint32_t page = page_below_messages(ctx, menu, depth - 1);
    enum { OWN_COUNT = sizeof REST_KEEPS_TOP / sizeof *REST_KEEPS_TOP };
    for (int i = 0; i < OWN_COUNT; i++) if (REST_KEEPS_TOP[i].page == page) top = 0;
    for (int i = 0; i < count; i++) {
        uint32_t root = found[i].root;
        int is_top = found[i].top;
        for (unsigned k = 0; k < sizeof REST_PANES / sizeof *REST_PANES; k++) {
            if (REST_PANES[k].top != is_top || (REST_PANES[k].page != ANY_PAGE && REST_PANES[k].page != page)) continue;
            int earlier = 0;
            for (unsigned j = 0; j < k && !earlier; j++)
                earlier = REST_PANES[j].top == is_top && REST_PANES[j].page == page && !strcmp(REST_PANES[j].pane, REST_PANES[k].pane);
            uint32_t pane = earlier ? 0 : pane_at(ctx, root, REST_PANES[k].pane);
            if (pane) move_pane(ctx, pane, &REST_PANES[k], ours);
        }
        struct change change = { ANY_PAGE, found[i].name, is_top, "", REST_GAME[is_top], { 0, 0, 0, 0 }, 0, 0 };
        if (!found[i].content) {
            if (is_top) continue;   /* the top screen's pattern is behind both parts */
            move_pane(ctx, root, &change, ours);
        } else if (!is_top || top) {
            change.ours = is_top ? *top : *bottom;
            for (int k = OWN_COUNT - 1; !is_top && k >= 0; k--) /* the line for this layout stands before the one for all */
                if (REST_KEEPS_TOP[k].page == page && (!REST_KEEPS_TOP[k].layout || REST_KEEPS_TOP[k].layout == found[i].name)) change.ours = REST_KEEPS_TOP[k].place;
            if (is_at(ctx, root, ours ? &change.game : &change.ours)) move_pane(ctx, root, &change, ours);
            else if (ours && is_at(ctx, root, &change.ours)) scale_depth(ctx, root, 1); /* a model that came later */
        }
    }
    moved_menu = ours ? menu : 0;
    return 1;
}

/* asked instead of remembered: the picture may come from a state saved with One Screen on */
static int logo_is_smaller(Context *ctx, uint32_t root) {
    uint32_t logo = child_named(ctx, root, LOGO_PICTURE);
    return logo && read_float(ctx, logo + PANE_SCALE_X) < 1;
}

/* Is a menu's page just opening, or the character's creation there at all? Pages load models of their own then, and character_pictures.c
 * must not have one that moves at the same time. With any arrangement of the screens. */
enum { PAGE_OPENS = 90 };               /* pictures, 1.5 s */
static struct {
    struct { uint32_t menu, page; } seen[4]; /* several menus can be there at once, each is updated every frame */
    int next, opened, creation;         /* the last two: screen.pictures when it was seen */
} pages = { .opened = -PAGE_OPENS, .creation = -PAGE_OPENS };
int fusions_menu_page_opens(void) {
    return screen.pictures - pages.opened < PAGE_OPENS || screen.pictures - pages.creation < PAGE_OPENS;
}
static void note_page(Context *ctx, uint32_t menu, uint32_t depth) {
    enum { SEEN = sizeof pages.seen / sizeof *pages.seen };
    uint32_t page = page_at(ctx, menu, depth - 1);
    if (page_at(ctx, menu, 0) == CREATION_MENU) pages.creation = screen.pictures;
    int at = 0;
    while (at < SEEN && pages.seen[at].menu != menu) at++;
    if (at == SEEN) {
        at = pages.next;
        pages.next = (at + 1) % SEEN;
        pages.seen[at].menu = menu;
        pages.seen[at].page = 0;
    }
    if (pages.seen[at].page == page) return;
    pages.seen[at].page = page;
    pages.opened = screen.pictures;
}

/* skip_notifications.c calls this before each update of the menu (0x370E50 can only be replaced once) */
void fusions_one_screen_menu(Context *ctx, uint32_t menu) {
    screen.last_menu = menu;
    screen.menu = ON_FRAMES;
    if (!enabled() || mem_read32(ctx, menu) != MENU_CLASS) return;
    uint32_t depth = mem_read32(ctx, menu + MENU_DEPTH);
    if (!depth || depth > MENU_MOST_PAGES) return;
    note_page(ctx, menu, depth);
    note_history(ctx, menu, depth);
    if (screen.no_scene > 10 && page_at(ctx, menu, 0) == MESSAGE_PAGE) {
        for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
            uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
            if (!layout || mem_read32(ctx, layout + LAYOUT_HASH) != MESSAGE) continue;
            if ((mem_read8(ctx, layout + LAYOUT_FLAGS) & (LAYOUT_IN_USE | LAYOUT_IS_TOP)) == LAYOUT_IN_USE) screen.message = ON_FRAMES;
        }
        return;
    }
    /* nothing of a conversation belongs on the top screen but its answers (user, 2026-12-23: the black of its bottom screen was in front of
     * everything while talking to Bulma. Not seen here, so nothing is left that could bring it) */
    if (page_at(ctx, menu, 0) == CONVERSATION_PAGE && (depth < 2 || !shows_answers(ctx, menu)) && !screen.waits) {
        place_menu(ctx, menu, depth, wanted()); /* the size of its texts */
        return;
    }
    int rest = !is_title_menu(ctx, menu) && !has_places(ctx, menu, depth);
    if (rest) {
        static uint32_t last_page;
        uint32_t page = page_at(ctx, menu, depth - 1);
        int any = rest_layouts(ctx, menu, depth, wanted());
        if (page != last_page) LOG("page %08X has no places, first %08X, %s\n", last_page = page, page_at(ctx, menu, 0), any ? "bottom screen used" : "nothing below");
        if (!any && !shows_answers(ctx, menu) && !shows_message(ctx, menu, depth) && !screen.waits) {
            place_menu(ctx, menu, depth, wanted()); /* the size of its text */
            return;
        }
    }
    place_menu(ctx, menu, depth, wanted());
    screen.page = page_at(ctx, menu, depth - 1);
    screen.below = page_below_messages(ctx, menu, depth - 1);
    screen.on = ON_FRAMES;
    screen.lowest_order = lowest_order(ctx, menu, depth);
    keep_below_question(ctx, menu);
    int on_start_page = mem_read32(ctx, menu + MENU_PAGE_HASH) == START_PAGE, now = wanted();
    screen.start_page = on_start_page;
    uint32_t seen = depth * 2 + now;
    float top_black = 0; /* how much of the title is still under the top screen's black cover; its layout comes before the text's */
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (!layout) continue;
        uint32_t flags = mem_read8(ctx, layout + LAYOUT_FLAGS), root = mem_read32(ctx, layout + LAYOUT_ROOT);
        if (!(flags & LAYOUT_IN_USE) || !root) continue;
        uint32_t name = mem_read32(ctx, layout + LAYOUT_HASH);
        seen = seen * 31 + (flags & (LAYOUT_IS_TOP | LAYOUT_IN_USE)) + name + root;
        if (mem_read32(ctx, layout + LAYOUT_PAGE_DEPTH)) continue;
        /* The names are only unique within a page: the room's profile and "Teachable Characters" have the logo's, so its picture counts */
        if (name == LOGO_LAYOUT && (flags & LAYOUT_IS_TOP) && child_named(ctx, root, LOGO_PICTURE) && (now || read_float(ctx, root + PANE_X) == OUT_OF_PICTURE || logo_is_smaller(ctx, root))) {
            /* Behind the menus it goes out of the picture. Not hidden: a hidden layout's animation stands still, and coming back from
             * the Multiplayer room the menu takes no answer before the logo's has ended. */
            place(ctx, root, 200, now && !on_start_page ? OUT_OF_PICTURE : 120, 1);
            /* While the top screen is still black the logo waits below its edge, in our smaller size it would stick out there. */
            uint32_t black = child_named(ctx, root, "Picture_black01");
            if (on_start_page && black) top_black = read_float(ctx, black + PANE_SEEN_ALPHA);
            place_logo(ctx, root, now && top_black < 1);
        } else if (name == PRESS_LAYOUT && !(flags & LAYOUT_IS_TOP) && on_start_page && (now || read_float(ctx, root + PANE_Y) == 163)) {
            /* The whole bottom screen is under a black cover until the logo's effects are over, a box in front of them here. It's made
             * too small to see (a hidden one wouldn't get lighter), and the text waits until it is gone. The text is also away while
             * the notifications are up, which have their own black on the bottom screen. All by the size: whether the text is switched
             * on is the game's to say, it has it off while the title comes back between two rounds of notifications. */
            uint32_t cover = child_named(ctx, root, "Picture_black01");
            int waits = depth > 1 || top_black > 0.5f || (cover && read_float(ctx, cover + PANE_SEEN_ALPHA) > 0.5f);
            place(ctx, root, now ? 200 : 160, now ? 163 : 120, !now ? 1 : waits ? 0 : 0.7f);
            if (cover) {
                write_float(ctx, cover + PANE_SCALE_X, now ? 0 : 1);
            }
        }
    }
    static uint32_t last_seen;
    if (seen == last_seen) return;
    last_seen = seen;
    for (int i = 0; i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (!layout || !(mem_read8(ctx, layout + LAYOUT_FLAGS) & LAYOUT_IN_USE)) continue;
        LOG("%u pages from %08X, layout %d: %08X flags %02X page %u order %08X\n", depth, mem_read32(ctx, menu + MENU_PAGE_HASH), i,
            mem_read32(ctx, layout + LAYOUT_HASH), mem_read8(ctx, layout + LAYOUT_FLAGS), mem_read32(ctx, layout + LAYOUT_PAGE_DEPTH),
            mem_read32(ctx, layout + LAYOUT_ORDER));
    }
}

/* and this one before each update of one that waits for a button and has no text to read */
void fusions_one_screen_waits(Context *ctx) {
    (void)ctx;
    screen.waits = ON_FRAMES;
}

/* skip_cutscene.c calls this before each update of a conversation that waits for an answer (0x37A028) */
void fusions_one_screen_choices(Context *ctx, uint32_t dialogue) {
    (void)ctx;
    screen.choices = ON_FRAMES;
    screen.dialogue = dialogue;
}

/* ---- drawing the bottom screen's menus once more, on the top screen ----
 * 0x4F6C18 draws one screen. Behind the top one's own groups this draws the group with the bottom screen's menus into the same
 * picture. Nothing about the menus changes, not where they are and not where they are touched, so it can start and stop at any frame.
 * As in mods/uncensored/uncensored.c: the host can stop the game inside a function we call and go on later without us, so what we
 * need afterwards is in a frame on the game's stack. */
#define MAGIC 0x6F736372u
#define DRAW_SCREEN 0x004F6C18u
#define BACK DRAW_SCREEN
enum {
    FRAME_MAGIC = 0x00, FRAME_ENTRY = 0x04, FRAME_RETURN = 0x08, FRAME_LIST = 0x0C,
    FRAME_ITEM = 0x10,              /* the one drawn last, 0 before the first */
    FRAME_CAMERA = 0x14,            /* the bottom screen's own */
    FRAME_WIDTH = 0x18,             /* and its width */
    FRAME_LINK = 0x1C,              /* the drawn item's own ITEM_NEXT */
    FRAME_STAGE = 0x20,             /* see draw_on */
    FRAME_FLASH = 0x24,             /* nothing but the flash is drawn */
    FRAME_SIZE = 0x28,              /* the stack keeps to 8 */
};
/* Draws in this order: nothing yet, what is behind the lists, items that go behind the others, the others, items that go in front of them, the flash
 * after a transformation */
enum { STAGE_NONE, STAGE_BACKDROPS, STAGE_FIRST, STAGE_REST, STAGE_LAST, STAGE_FLASH };

/* The game's own drawing returns to where it starts, so a stop of the host right at its first instruction looks like its end, and the whole top
 * screen was left out of that picture: black with one team on it, once in some hundred pictures (user, 2026-12-24). r12 is free for a call
 * and used by everything that draws, so with this mark still in it nothing was drawn yet. */
#define NOT_BEGUN 0x6E6F7421u
static int is_not_begun(Context *ctx) {
    return ctx->r[12] == NOT_BEGUN && ctx->r[14] == BACK && !ctx->r[1] && mem_read32(ctx, ctx->r[13] + FRAME_STAGE) == STAGE_NONE;
}

void fusions_screen_dump(Context *ctx, uint32_t list, uint32_t menu, uint32_t dialogue); /* screen_dump.c */
void fusions_cutscene_test_picture(void); /* skip_cutscene.c */

static int has_frame(Context *ctx) {
    uint32_t sp = ctx->r[13];
    return mem_read32(ctx, sp + FRAME_MAGIC) == MAGIC && mem_read32(ctx, sp + FRAME_ENTRY) == sp + FRAME_SIZE;
}

/* The answers and some messages have a black picture of their own behind them ("Picture_0"), as large as the bottom screen or larger. On
 * the top screen it would cover the scene, which has its own black when it wants to be black. A picture's item is a part of its pane. */
static int covers_all(Context *ctx, uint32_t item) {
    if (mem_read32(ctx, item) != PICTURE_CLASS) return 0;
    uint32_t pane = item - PICTURE_ITEM;
    float width = read_float(ctx, pane + PANE_WIDTH), height = read_float(ctx, pane + PANE_HEIGHT);
    return (width >= BOTTOM_COLUMNS && height >= BOTTOM_LINES) /* or a small one drawn as large as that */
        || (width * read_float(ctx, pane + PANE_SCALE_X) >= BOTTOM_COLUMNS && height * read_float(ctx, pane + PANE_SCALE_Y) >= BOTTOM_LINES);
}

/* Is the picture anything but clear: every way to another place goes through black, with loading in between, while the map's task runs on.
 * Each screen has one thing for that, the last of its list. Its halfword at +0x50 is 0x001 clear, 0x100 getting dark, 0x101 black and
 * 0x000 getting light again (watched while leaving the ship, 2026-12-23; frames gone at +0x4C of the number at +0x48). */
#define FADE_ORDER (0x70u << 16 | 0xFF) /* the groups are written apart: versions/retarget.py would take 0x7000FF for an address */
#define FADE_ITEM_CLASS 0x006DEF58u
#define FADE_STATE 0x50
#define FADE_CLEAR 1
static int is_faded(Context *ctx, uint32_t list) {
    uint32_t node = mem_read32(ctx, list + LIST_FIRST);
    for (int i = 0; node && i < LIST_MOST_ITEMS; i++) {
        uint32_t item = node - ITEM_NODE, order = mem_read32(ctx, item + ITEM_ORDER);
        if (order > FADE_ORDER) return 0;
        if (order == FADE_ORDER && mem_read32(ctx, item) == FADE_ITEM_CLASS)
            return mem_read16(ctx, mem_read32(ctx, item + ITEM_OF) + FADE_STATE) != FADE_CLEAR;
        node = mem_read32(ctx, item + ITEM_NEXT);
    }
    return 0;
}

/* ---- battles ----
 *
 * The bottom screen of a battle is two trees of panes: "btl_map_b", the round map with its background, and "btl_order_t", everything else.
 * With the top screen alone the port puts the map into the radar (fusions_one_screen_map gives 2), and the second tree's parts are drawn on
 * the top screen in the places below (the user's wish, 2026-12-23). Which ones depends on what the top screen shows, by its own trees:
 * "timeline_top" while the turns go on, "btl_order01_tb" or another number while a command is chosen, which has its list on the left and
 * the fighter on the right. In a close-up there is neither, and it stays free of all this, like the game's own order of turns. */
struct battle_place { const char *pane; struct place game, turns, command; };
#define GOAL_BAR "Part_btl_order_top_parts01/HorizontalBar_btl_order_ter*"
enum { GOAL_BAR_OURS = 344 };        /* the game's is 280 wide; ours is so wide that the cut-off end, with an arrow in it, is beyond the edge */
#define TYPES_PICTURE "Part_type_all01"
/* in a pane, bits that its picture is drawn with: 0x547144 */
enum { PANE_DRAWN = 0x1A4, DRAWN_MIRRORED = 2, PANE_SEEN_X = 0x174, PANE_SEEN_SCALE_X = 0x17C }; /* and where that is on the screen */
/* The teams are below the list of commands, on either side of the order of turns and as far from their edge ("Lv. 100" needs the room), in
 * the same places while the turns go on (user, 2026-12-23). A row's middle is not the list's. */
#define ENEMIES { 195, 37, 0.56f }
#define ENEMIES_GAUGE { 199, -42, 0.5f }
#define TEAM { -119, 37, 0.56f }
#define TEAM_GAUGE { -119, -42, 0.5f }
enum { TEAMS_FROM = 124 };          /* the line where these begin */
static const struct battle_place BATTLE_PLACES[] = {
    /* "Defeat all enemies!" over the radar, turned around: its round end on the left, on the right it goes on to the screen's edge. The picture of
     * what is strong against what is in front of it there (user, 2026-12-24) */
    { GOAL_BAR, {-20, -102, 1}, {172.6f, -110, 0.48f}, {172.6f, -110, 0.48f} },
    { GOAL_BAR "/Text_terms01", {10, -2, 1}, {-27, -2, 1}, {-27, -2, 1} },
    { "Part_btl_order_top_parts01/Part_type_all01", {145, -105.7f, 0.7f}, {227, -109, 0.5f}, {227, -109, 0.5f} },
    { "Part_btl_order_top_parts01/Null_status/List_status_enemy01", {118, 0, 1}, ENEMIES, ENEMIES },
    { "Part_btl_order_top_parts01/Null_status/List_status_player01", {-118, 0, 1}, TEAM, TEAM },
    { "Part_btl_order_top_parts01/Null_maxfusion01/Part_btl_order_gauge_maxfus*", {-84, -120, 1}, TEAM_GAUGE, TEAM_GAUGE },
    { "Part_btl_order_top_parts01/Null_maxfusion01/Part_btl_order_gauge_maxfus*#2", {84, -120, 1}, ENEMIES_GAUGE, ENEMIES_GAUGE },
    /* battles against the clock or for points: in the middle of the upper edge (not seen yet) */
    { "Part_btl_order_top_parts01/Null_time01", {0, 0, 1}, {47, -196, 0.8f}, {47, -196, 0.8f} },
    { "Part_btl_order_top_parts01/Null_score01", {0, 54, 1}, {40, -19, 0.8f}, {40, -19, 0.8f} },
    /* energy that flies to a gauge: the game works out its way from the places on the bottom screen */
    { "Part_btl_order_top_parts01/Null_energy_efc_set", {0, 0, 1}, {0, 0, 0}, {0, 0, 0} },
};
enum { BATTLE_PLACE_COUNT = sizeof BATTLE_PLACES / sizeof *BATTLE_PLACES };
/* the top screen's own trees in a battle */
static const struct { const char *tree, *pane; struct place game, ours; } BATTLE_TOP_PLACES[] = {
    /* the list of commands smaller in its corner, so that the team is below it */
    { "btl_order0*", "", {200, 120, 1}, {140, 84, 0.7f} },
    { "timeline_top", "PartRoot_0/Null_timeline01", {0, 85, 1}, {0, 92, 0.75f} },
    /* the way back while a target is chosen: between the team and the order of turns */
    { "btl_order_button_back_tb", "Part_button_back01/Button_0", {-185.5f, 103, 1}, {-125, 103, 1} },
    /* a passive skill that comes into effect, an enemy's: below the radar */
    { "", "List_enemy", {125, 27, 1}, {125, 58, 1} },
};
enum { BATTLE_TOP_PLACE_COUNT = sizeof BATTLE_TOP_PLACES / sizeof *BATTLE_TOP_PLACES };
#define TEAM_LIST "Part_btl_order_top_parts01/Null_status/List_status_player01"
#define TEAM_GAUGE_PANE "Part_btl_order_top_parts01/Null_maxfusion01/Part_btl_order_gauge_maxfus*"
#define ENEMY_LIST "Part_btl_order_top_parts01/Null_status/List_status_enemy01"
#define ENEMY_GAUGE_PANE TEAM_GAUGE_PANE "#2"
#define BATTLE_LAST_ORDER 0x016000D1u   /* behind it is only the start of the next group */
#define TOP_PICTURES (0x60u << 16)
#define TOP_PICTURES_END (0x70u << 16)

/* The bar's ends change places, each as in a mirror. The game sets the parts anew in every update, so this changes what that came to, for the
 * drawing only: their places and sizes on the screen. */
static void turn_goal_bar(Context *ctx, uint32_t bar) {
    uint32_t part[BAR_HAS_PARTS];
    if (!bar_parts(ctx, bar, part)) return;
    float x = read_float(ctx, bar + PANE_SEEN_X), scale = read_float(ctx, bar + PANE_SEEN_SCALE_X), width[3];
    for (int i = 0; i < 3; i++) {
        width[i] = read_float(ctx, part[i] + PANE_WIDTH);
    }
    if (width[1] <= 0) return;
    float middle = GOAL_BAR_OURS - width[0] - width[2];
    write_float(ctx, part[2] + PANE_SEEN_X, x + (width[2] - GOAL_BAR_OURS) / 2 * scale);
    write_float(ctx, part[1] + PANE_SEEN_X, x + (width[2] - width[0]) / 2 * scale);
    write_float(ctx, part[1] + PANE_SEEN_SCALE_X, middle / width[1] * scale);
    write_float(ctx, part[0] + PANE_SEEN_X, x + (GOAL_BAR_OURS - width[0]) / 2 * scale);
    for (int i = 0; i < 3; i++) mem_write32(ctx, part[i] + PANE_DRAWN, mem_read32(ctx, part[i] + PANE_DRAWN) | DRAWN_MIRRORED);
}

/* the tree that a picture's pane is in */
static uint32_t root_of(Context *ctx, uint32_t item) {
    uint32_t pane = mem_read32(ctx, item + ITEM_PANE);
    for (int up = 0; pane && up < 24; up++) {
        uint32_t parent = mem_read32(ctx, pane + PANE_PARENT);
        if (!parent) return pane;
        pane = parent - 4;
    }
    return 0;
}

/* Does this list of passive skills that come into effect reach down to where the teams are now? It has up to six lines, clear when they
 * aren't used. Nothing may cover them (user, 2026-12-23), and the teams are drawn after all of the top screen's own pictures. */
static int skills_reach_teams(Context *ctx, uint32_t tree, const char *name) {
    uint32_t skills = child_named(ctx, tree, name);
    if (!skills) return 0;
    float middle = read_float(ctx, tree + PANE_Y) + read_float(ctx, skills + PANE_Y);
    uint32_t node = mem_read32(ctx, skills + PANE_FIRST_CHILD);
    for (int i = 0; node && i < PANE_MOST_CHILDREN; i++) {
        uint32_t line = node - 4;
        node = mem_read32(ctx, line + PANE_NEXT);
        if (is_named(ctx, line, "Null_skill*") && read_float(ctx, line + PANE_SEEN_ALPHA) > 0.02f
            && middle + read_float(ctx, line + PANE_Y) + 10 > TEAMS_FROM) return 1;
    }
    return 0;
}

/* a side's list and gauge away for this picture. Only across: move_pane knows a pane that is where we put it by the other scale */
static void hide_team(Context *ctx, uint32_t tree, const char *list, const char *gauge) {
    uint32_t panes[] = { pane_at(ctx, tree, list), pane_at(ctx, tree, gauge) };
    for (int i = 0; i < 2; i++) if (panes[i]) write_float(ctx, panes[i] + PANE_SCALE_X, 0);
}

/* finds the battle's tree among what is drawn now, and what kind of picture the top screen has */
static void look_for_battle(Context *ctx, uint32_t list) {
    uint32_t node = mem_read32(ctx, list + LIST_FIRST), tree = 0, first = 0, last_root = 0;
    int turns = 0, command = 0, ours = wanted(), team_hidden = 0, enemies_hidden = 0;
    for (int i = 0; node && i < LIST_MOST_ITEMS; i++) {
        uint32_t item = node - ITEM_NODE, order = mem_read32(ctx, item + ITEM_ORDER);
        node = mem_read32(ctx, item + ITEM_NEXT);
        if (order > BATTLE_LAST_ORDER) break;
        int on_top = order >= TOP_PICTURES && order < TOP_PICTURES_END;
        if ((!on_top && order < BOTTOM_MENUS) || mem_read32(ctx, item) != PICTURE_CLASS) continue;
        uint32_t root = root_of(ctx, item);
        if (!root || root == last_root) continue;
        last_root = root;
        if (on_top) {
            turns |= is_named(ctx, root, "timeline_top");
            command |= is_named(ctx, root, "btl_order0*");
            for (int k = 0; k < BATTLE_TOP_PLACE_COUNT; k++) {
                if (!is_named(ctx, root, BATTLE_TOP_PLACES[k].tree)) continue;
                const struct change change = { 0, 0, 1, BATTLE_TOP_PLACES[k].pane, BATTLE_TOP_PLACES[k].game, BATTLE_TOP_PLACES[k].ours };
                uint32_t pane = pane_at(ctx, root, change.pane);
                if (pane) move_pane(ctx, pane, &change, ours);
            }
            if (ours) team_hidden |= skills_reach_teams(ctx, root, "List_player"), enemies_hidden |= skills_reach_teams(ctx, root, "List_enemy");
        } else if (is_named(ctx, root, "btl_order_t")) {
            tree = root;
            first = order;
            break;
        }
    }
    int phase = !tree ? 0 : command ? 2 : turns ? 1 : 0;
    if (phase != screen.battle_phase || tree != screen.battle) LOG("picture %d: battle %08X, phase %d\n", screen.pictures, tree, phase);
    screen.battle = tree;
    screen.battle_first_order = first;
    screen.battle_phase = phase;
    if (!tree) return;
    for (int i = 0; i < BATTLE_PLACE_COUNT; i++) {
        const struct battle_place *entry = &BATTLE_PLACES[i];
        uint32_t pane = pane_at(ctx, tree, entry->pane);
        if (!pane) continue;
        const struct change turns_place = { 0, 0, 0, entry->pane, entry->game, entry->turns };
        const struct change command_place = { 0, 0, 0, entry->pane, entry->game, entry->command };
        move_pane(ctx, pane, phase == 2 ? &command_place : &turns_place, ours);
        if (!ours) move_pane(ctx, pane, &command_place, 0);
    }
    if (ours) turn_goal_bar(ctx, pane_at(ctx, tree, GOAL_BAR));
    if (team_hidden) hide_team(ctx, tree, TEAM_LIST, TEAM_GAUGE_PANE);
    if (enemies_hidden) hide_team(ctx, tree, ENEMY_LIST, ENEMY_GAUGE_PANE);
}

/* not under a question's answers ("Are you sure you want to flee?"), which need the right side; and not after a reset in a battle, when the start of
 * the game draws no scene for a while and the battle's tree is still the last one seen (user, 2026-12-24: a radar over the opening film) */
static int battle_on_top(void) { return wanted() && screen.battle && screen.battle_phase && screen.no_scene < 3 && !screen.faded && !menus_on_top(); }

/* The bottom screen's picture goes into the radar, small or large, and there only the map belongs: the rest of a battle's display was in front
 * of it (user, 2026-12-23). Its items get a need that the list only has while the top screen is drawn. All lists have all 32 bits, so an
 * item that keeps the need, in a saved state too, is drawn like any other.
 * A picture waits to be drawn together with the next item if that is a picture too, wanted or not (0x546714), so the map's last markers
 * would be lost with the first picture behind them. The ones up to the first text stay: "Defeat all enemies!" at the upper edge, which
 * the radar doesn't show. */
#define ON_TOP_ONLY 0x80000000u
static void leave_out_of_map(Context *ctx, uint32_t list) {
    uint32_t node = mem_read32(ctx, list + LIST_FIRST);
    int behind_text = 0;
    for (int i = 0; node && i < LIST_MOST_ITEMS; i++) {
        uint32_t item = node - ITEM_NODE, order = mem_read32(ctx, item + ITEM_ORDER);
        if (order > BATTLE_LAST_ORDER) break;
        if (order >= screen.battle_first_order && mem_read32(ctx, item) != PICTURE_CLASS) behind_text = 1;
        if (behind_text) mem_write32(ctx, item + ITEM_NEEDS, mem_read32(ctx, item + ITEM_NEEDS) | ON_TOP_ONLY);
        node = mem_read32(ctx, item + ITEM_NEXT);
    }
    mem_write32(ctx, list + LIST_SHOWN, mem_read32(ctx, list + LIST_SHOWN) & ~ON_TOP_ONLY);
}

/* is this picture in a pane of that name */
static int is_under(Context *ctx, uint32_t item, const char *name) {
    if (mem_read32(ctx, item) != PICTURE_CLASS) return 0;
    uint32_t pane = mem_read32(ctx, item + ITEM_PANE);
    for (int up = 0; pane && up < 24; up++) {
        if (is_named(ctx, pane, name)) return 1;
        uint32_t parent = mem_read32(ctx, pane + PANE_PARENT);
        pane = parent ? parent - 4 : 0;
    }
    return 0;
}

static int stage_of(Context *ctx, uint32_t item) {
    if (battle_on_top()) return is_under(ctx, item, TYPES_PICTURE) ? STAGE_LAST : STAGE_REST;
    /* the scroll bar is beside the moves here, so the chosen one's frame goes over it (user, 2026-12-24) */
    if (screen.page == MOVES_PAGE && is_under(ctx, item, "Part_scrollbar01")) return STAGE_FIRST;
    return STAGE_REST;
}

/* the next menu to draw in this stage from this place of the list on, 0 at the end */
static uint32_t next_item(Context *ctx, uint32_t list, uint32_t node, int stage) {
    uint32_t shown = mem_read32(ctx, list + LIST_SHOWN);
    for (int i = 0; node && i < LIST_MOST_ITEMS; i++) {
        uint32_t item = node - ITEM_NODE, order = mem_read32(ctx, item + ITEM_ORDER), needs = mem_read32(ctx, item + ITEM_NEEDS);
        if (order >> 16 > BOTTOM_MENUS >> 16) return 0;
        /* below the menus are the bottom screen's background and in the field its map and texts (orders up to 0x22B), hidden or not */
        int waits = screen.on > 0 && order < screen.lowest_order && !(order >= screen.kept_from && order < screen.kept_to);
        int behind = order <= BACKGROUND_ORDER || waits || covers_all(ctx, item);
        if (battle_on_top()) behind = order < screen.battle_first_order || order > BATTLE_LAST_ORDER;
        if (order >> 16 == BOTTOM_MENUS >> 16 && (shown & needs) == needs && !behind && stage_of(ctx, item) == stage) return item;
        node = mem_read32(ctx, item + ITEM_NEXT);
    }
    return 0;
}

/* ---- what is behind the lists: cards like the game's own yellow ones, and a strip whose ends fade out (user, 2026-12-24) ----
 *
 * They are rectangles in the table of the game's pictures without texture: 0x546B1C adds one, 0x5464DC draws some. Six corners each, of which
 * each has its place in pixels and its color. The lists' pages use 27 of the 200 there are. */
#define FLAT_DRAWING 0x006FE8E4u
enum {
    FLAT_SOLID = 0x08,              /* the material of pictures without texture */
    FLAT_SOLID_COUNT = 0x10,        /* rectangles in its table */
    SOLID_MOST = 180,
    MATERIAL_CORNERS = 0x30, MATERIAL_COLORS = 0x38, MATERIAL_CHANGED = 0x8E0, MATERIAL_COUNT = 0x8E8, MATERIAL_STATE = 0x98C,
    SOLID_CHANGED = 9,              /* corners and colors */
    STATE_TEXTURE = 0x08, STATE_CLIP = 0x60, STATE_BLEND = 0x65,
    BLEND_BY_ALPHA = 1,             /* as almost all of the menus' pictures have it, at +0x38 of the item */
    CORNERS = 6, CORNER_SIZE = 12, COLOR_SIZE = 4,
};
#define DRAW_MATERIAL 0x0050DCFCu   /* r0 the material, r1 the first corner, r2 how many */

enum backdrop_kind { CARD, STRIP, DARK_CARD };
enum { STRIP_FADES = 15 };          /* columns at either end in which a strip fades out */
static const struct backdrop {
    uint32_t page, layout;
    const char *pane;               /* it comes and goes with this one (not with the list: that stays as it is while all in it fades), */
    int kind;
    float left, top, right, bottom; /* and is here, in the top screen's pixels */
} BACKDROPS[] = {
    { PLAYERS_MET_PAGE, LISTS, "List_0/Part_scrollbar01/VerticalScrollBar_0", CARD, 4, 54, 188, 194 },
    { TEAM_PAGE, LISTS, "Part_team01/Part_window_obi01/List_char01", STRIP, 190, 0, 352, 42 }, /* between the title and the types' picture, 4 lines above the team and below it (half of before: user, 2026-12-25) */
    { EVENTS_PAGE, EVENTS_LIST, "List_0/Part_scrollbar01/VerticalScrollBar_0", CARD, 214, 56, 397, 200 },
    { MOVES_PAGE, LISTS, "List_0/Part_scrollbar01/VerticalScrollBar_0", CARD, 4, 58, 196, 172 },
    { WARP_PAGE, WARP_LISTS, "List_0/Part_scrollbar01/VerticalScrollBar_0", CARD, 3, 46, 168, 200 },
    { HISTORY_PAGE, HISTORY_LIST, "List_0/Part_scrollbar01/VerticalScrollBar_0", CARD, 3, 38, 168, 238 },   /* as high as the picture, whose black it covers */
    { HISTORY_STORY, MESSAGE, "Button_0/Null_message/Text_0", DARK_CARD, 222, 28, 398, 220 },
    { CHARACTERS_PAGE, LISTS, "List_0/Part_scrollbar02/HorizontalScrollBar_0", CARD, 32, 180, 412, 252 },
    { FUSION_FIRST_PAGE, LISTS, "List_0/Part_scrollbar02/HorizontalScrollBar_0", CARD, 32, 180, 412, 252 },
    { FUSION_UNDO_PAGE, LISTS, "List_0/Part_scrollbar02/HorizontalScrollBar_0", CARD, 32, 180, 412, 252 },
    { FUSION_SECOND_PAGE, LISTS, "List_0/Part_scrollbar02/HorizontalScrollBar_0", CARD, 32, 180, 334, 252 },
    { FUSION_PARTNER_PAGE, LISTS, "Scissor_0/Null_tree_pos", CARD, 32, 180, 334, 252 },
};
enum { BACKDROP_COUNT = sizeof BACKDROPS / sizeof *BACKDROPS };
/* like the box of an event: red, green, blue, alpha */
static const uint8_t CARD_BORDER[4] = { 255, 236, 130, 255 }, CARD_TOP[4] = { 255, 206, 34, 236 }, CARD_BOTTOM[4] = { 250, 168, 0, 236 };
static const uint8_t LIST_TOP[4] = { 38, 40, 52, 244 }, LIST_BOTTOM[4] = { 14, 14, 20, 244 };  /* behind white text */
static const uint8_t STRIP_COLOR[4] = { 255, 190, 0, 235 }, STRIP_LINE[4] = { 255, 240, 150, 255 };

struct solids { Context *ctx; uint32_t corners, colors; int count; float alpha; };

/* upper left, upper right, lower right, lower left */
static void add_solid(struct solids *solids, const float x[4], const float y[4], const uint8_t *const colors[4], const float alphas[4]) {
    static const int order[CORNERS] = { 0, 1, 2, 0, 2, 3 };
    if (solids->count >= SOLID_MOST) return;
    for (int i = 0; i < CORNERS; i++) {
        int from = order[i], at = solids->count * CORNERS + i;
        write_float(solids->ctx, solids->corners + at * CORNER_SIZE, x[from]);
        write_float(solids->ctx, solids->corners + at * CORNER_SIZE + 4, y[from]);
        write_float(solids->ctx, solids->corners + at * CORNER_SIZE + 8, 0);
        for (int k = 0; k < 3; k++) mem_write8(solids->ctx, solids->colors + at * COLOR_SIZE + k, colors[from][k]);
        mem_write8(solids->ctx, solids->colors + at * COLOR_SIZE + 3, (uint8_t)(colors[from][3] * alphas[from] * solids->alpha));
    }
    solids->count++;
}

static void add_strip(struct solids *solids, float left, float top, float right, float bottom, const uint8_t *color, float faded) {
    const float x[] = { left, left + faded, right - faded, right }, alpha[] = { 0, 1, 1, 0 };
    const uint8_t *const colors[] = { color, color, color, color };
    for (int i = 0; i < 3; i++) add_solid(solids, (float[]){ x[i], x[i + 1], x[i + 1], x[i] }, (float[]){ top, top, bottom, bottom },
        colors, (float[]){ alpha[i], alpha[i + 1], alpha[i + 1], alpha[i] });
}

/* a rectangle with round corners, in slices; its color goes from one to the other on the way down */
static void add_card(struct solids *solids, float left, float top, float right, float bottom, float radius, const uint8_t from[4], const uint8_t to[4]) {
    /* the quarter of a circle in steps of 18 degrees: how far down, and how far in from the side */
    static const float down[] = { 0, 0.049f, 0.191f, 0.412f, 0.691f, 1 }, in[] = { 1, 0.691f, 0.412f, 0.191f, 0.049f, 0 };
    enum { STEPS = 5, LINES = 2 * (STEPS + 1) };
    float y[LINES], inset[LINES];
    uint8_t color[LINES][4];
    for (int i = 0; i < LINES; i++) {
        int step = i <= STEPS ? i : LINES - 1 - i;
        y[i] = i <= STEPS ? top + down[step] * radius : bottom - down[step] * radius;
        inset[i] = in[step] * radius;
        float share = (y[i] - top) / (bottom - top);
        for (int k = 0; k < 4; k++) color[i][k] = (uint8_t)(from[k] + (to[k] - from[k]) * share);
    }
    for (int i = 0; i + 1 < LINES; i++) {
        const uint8_t *const colors[] = { color[i], color[i], color[i + 1], color[i + 1] };
        add_solid(solids, (float[]){ left + inset[i], right - inset[i], right - inset[i + 1], left + inset[i + 1] },
            (float[]){ y[i], y[i], y[i + 1], y[i + 1] }, colors, (float[]){ 1, 1, 1, 1 });
    }
}

/* how much of this pane is to be seen in the menu that is shown, 0 without it */
static float seen_alpha(Context *ctx, uint32_t menu, uint32_t name, const char *path, uint32_t is_top) {
    for (int i = 0; menu && i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (!layout || mem_read32(ctx, layout + LAYOUT_HASH) != name) continue;
        if ((mem_read8(ctx, layout + LAYOUT_FLAGS) & (LAYOUT_IN_USE | LAYOUT_IS_TOP)) != (LAYOUT_IN_USE | is_top)) continue;
        uint32_t root = mem_read32(ctx, layout + LAYOUT_ROOT), pane = root ? pane_at(ctx, root, path) : 0;
        if (pane) return read_float(ctx, pane + PANE_SEEN_ALPHA);
    }
    return 0;
}

/* The band behind a text over everything ("... learned!", "A mighty new warrior ... is born!"), as high as the text needs. A long one
 * ("Three Special Moves from both characters may be transferred, ...") goes up with its band until all of it is on the screen */
static void add_band(struct solids *solids) {
    static const uint8_t DARK[4] = { 0, 0, 0, 205 };
    const float BAND_LEAST = 34 / DIALOGUE, BAND_EDGE = 16 / DIALOGUE;      /* in the text's own size */
    Context *ctx = solids->ctx;
    uint32_t menu = screen.last_menu;
    if (screen.below == ALLY_PAGE || screen.below == HISTORY_PAGE) return;  /* its text stands beside the new ally's values, or on a card beside a picture */
    for (int i = 0; menu && i < MENU_LAYOUT_COUNT; i++) {
        uint32_t layout = mem_read32(ctx, menu + MENU_LAYOUTS + 4 * i);
        if (!layout || mem_read32(ctx, layout + LAYOUT_HASH) != MESSAGE) continue;
        if ((mem_read8(ctx, layout + LAYOUT_FLAGS) & (LAYOUT_IN_USE | LAYOUT_IS_TOP)) != LAYOUT_IN_USE) continue;
        uint32_t root = mem_read32(ctx, layout + LAYOUT_ROOT), text = root ? pane_at(ctx, root, "Button_0/Null_message/Text_0") : 0;
        if (!text || !pane_at(ctx, root, "Button_0/Window_0")) continue;
        solids->alpha = read_float(ctx, text + PANE_SEEN_ALPHA);
        if (!(solids->alpha > 0.01f && solids->alpha <= 1)) continue;
        float size = read_float(ctx, root + PANE_SCALE_Y), middle = read_float(ctx, root + PANE_Y);
        if (!(size > 0.1f && size <= 1)) continue;
        float half = (read_float(ctx, text + PANE_HEIGHT) / 2 + BAND_EDGE) * size;
        if (half < BAND_LEAST * size) half = BAND_LEAST * size;
        float up = middle + half > BOTTOM_LINES ? middle + half - BOTTOM_LINES : 0;
        middle -= up;
        write_float(ctx, pane_at(ctx, root, "Button_0/Null_message") + PANE_Y, -up / size);     /* the game has 0 there */
        add_strip(solids, 0, middle - half, TOP_COLUMNS, middle + half, DARK, 0);
        add_strip(solids, 0, middle - half, TOP_COLUMNS, middle - half + 2.5f, CARD_TOP, 0);
        add_strip(solids, 0, middle + half - 2.5f, TOP_COLUMNS, middle + half, CARD_TOP, 0);
        return;
    }
}

/* the last colour of a transformation's animation, "Potential Unleashed" (from pictures of it) */
static const uint8_t FLASH_COLOR[4] = { 255, 254, 216, 255 };

/* Puts them, or the flash after a transformation (battle_camera.c), into the table; gives the material and sets r0 to r2 for DRAW_MATERIAL, or 0
 * when there is nothing of it. */
static int is_page_of(uint32_t backdrop) {
    if (backdrop == HISTORY_PAGE) return screen.page == HISTORY_PAGE && !screen.art_only;
    if (backdrop == HISTORY_STORY) return screen.page == MESSAGE_PAGE && screen.below == HISTORY_PAGE && !screen.art_only;
    return backdrop == screen.page || (backdrop == MOVES_PAGE && screen.below == MOVES_PAGE);
}

static uint32_t prepare_backdrops(Context *ctx, int flash) {
    if (flash ? fusions_battle_flash() <= 0 : !menus_on_top() || battle_on_top()) return 0;
    uint32_t material = mem_read32(ctx, FLAT_DRAWING + FLAT_SOLID);
    int first = (int)mem_read32(ctx, FLAT_DRAWING + FLAT_SOLID_COUNT);
    if (!material || first < 0 || first >= SOLID_MOST) return 0;
    struct solids solids = { ctx, mem_read32(ctx, material + MATERIAL_CORNERS), mem_read32(ctx, material + MATERIAL_COLORS), first, 0 };
    uint32_t state = mem_read32(ctx, material + MATERIAL_STATE);
    if (!solids.corners || !solids.colors || !state) return 0;
    if (flash) {
        const uint8_t *const colors[] = { FLASH_COLOR, FLASH_COLOR, FLASH_COLOR, FLASH_COLOR };
        solids.alpha = fusions_battle_flash();
        add_solid(&solids, (float[]){ 0, TOP_COLUMNS, TOP_COLUMNS, 0 }, (float[]){ 0, 0, BOTTOM_LINES, BOTTOM_LINES }, colors, (float[]){ 1, 1, 1, 1 });
    }
    for (int i = 0; !flash && i < BACKDROP_COUNT; i++) {
        const struct backdrop *drop = &BACKDROPS[i];
        if (!is_page_of(drop->page)) continue;
        solids.alpha = seen_alpha(ctx, screen.last_menu, drop->layout, drop->pane, 0);
        if (!(solids.alpha > 0.01f && solids.alpha <= 1)) continue;
        if (drop->kind == STRIP) {
            add_strip(&solids, drop->left, drop->top, drop->right, drop->bottom, STRIP_COLOR, STRIP_FADES);
            add_strip(&solids, drop->left, drop->top, drop->right, drop->top + 1.5f, STRIP_LINE, STRIP_FADES);
            add_strip(&solids, drop->left, drop->bottom - 1.5f, drop->right, drop->bottom, STRIP_LINE, STRIP_FADES);
        } else {
            int dark = drop->kind == DARK_CARD;
            add_card(&solids, drop->left, drop->top, drop->right, drop->bottom, 8, CARD_BORDER, CARD_BORDER);
            add_card(&solids, drop->left + 1.5f, drop->top + 1.5f, drop->right - 1.5f, drop->bottom - 1.5f, 6.5f, dark ? LIST_TOP : CARD_TOP, dark ? LIST_BOTTOM : CARD_BOTTOM);
        }
    }
    if (!flash) add_band(&solids);
    if (solids.count == first) return 0;
    mem_write32(ctx, FLAT_DRAWING + FLAT_SOLID_COUNT, (uint32_t)solids.count);
    mem_write32(ctx, material + MATERIAL_CHANGED, SOLID_CHANGED);
    mem_write32(ctx, material + MATERIAL_COUNT, (uint32_t)solids.count * CORNERS);
    mem_write8(ctx, state + STATE_BLEND, BLEND_BY_ALPHA);
    mem_write32(ctx, state + STATE_CLIP, 0);
    mem_write32(ctx, state + STATE_TEXTURE, 0);
    ctx->r[0] = material;
    ctx->r[1] = (uint32_t)first * CORNERS;
    ctx->r[2] = (uint32_t)(solids.count - first) * CORNERS;
    return material;
}

static uint32_t draw_on(Context *ctx) {
    for (;;) {
        uint32_t sp = ctx->r[13], list = mem_read32(ctx, sp + FRAME_LIST), last = mem_read32(ctx, sp + FRAME_ITEM);
        int stage = (int)mem_read32(ctx, sp + FRAME_STAGE);
        if (last) mem_write32(ctx, last + ITEM_NEXT, mem_read32(ctx, sp + FRAME_LINK));
        if (stage == STAGE_NONE) {
            /* The two screens' cameras for flat things differ in the width only, both look at the middle. With the top one's a
             * menu made for 320 columns keeps its size and its place from the left edge, and the circles behind it fill all 400
             * (seen in the game). The items look the camera up here. */
            mem_write32(ctx, sp + FRAME_CAMERA, mem_read32(ctx, BOTTOM_SCREEN + SCREEN_FLAT_CAMERA));
            mem_write32(ctx, BOTTOM_SCREEN + SCREEN_FLAT_CAMERA, mem_read32(ctx, TOP_SCREEN + SCREEN_FLAT_CAMERA));
            mem_write32(ctx, sp + FRAME_WIDTH, mem_read32(ctx, BOTTOM_SCREEN + SCREEN_WIDTH));
            mem_write32(ctx, BOTTOM_SCREEN + SCREEN_WIDTH, mem_read32(ctx, TOP_SCREEN + SCREEN_WIDTH));
            stage = mem_read32(ctx, sp + FRAME_FLASH) ? STAGE_FLASH : STAGE_BACKDROPS;
            mem_write32(ctx, sp + FRAME_STAGE, (uint32_t)stage);
            if (!prepare_backdrops(ctx, stage == STAGE_FLASH)) continue;
            ctx->r[14] = BACK;
            ctx->r[15] = DRAW_MATERIAL;
            ctx->thumb = 0;
            uint32_t went_to = recomp_call(ctx);
            if (went_to != BACK) return went_to;
            continue;
        }
        uint32_t item = stage < STAGE_FIRST || stage > STAGE_LAST ? 0 : next_item(ctx, list, mem_read32(ctx, last ? last + ITEM_NEXT : list + LIST_FIRST), stage);
        if (!item && stage < STAGE_FLASH) {
            mem_write32(ctx, sp + FRAME_STAGE, (uint32_t)stage + 1);
            mem_write32(ctx, sp + FRAME_ITEM, 0);
            if (stage + 1 != STAGE_FLASH || !prepare_backdrops(ctx, 1)) continue;
            ctx->r[14] = BACK;
            ctx->r[15] = DRAW_MATERIAL;
            ctx->thumb = 0;
            uint32_t went_to = recomp_call(ctx);
            if (went_to != BACK) return went_to;
            continue;
        }
        if (!item) {
            mem_write32(ctx, BOTTOM_SCREEN + SCREEN_FLAT_CAMERA, mem_read32(ctx, sp + FRAME_CAMERA));
            mem_write32(ctx, BOTTOM_SCREEN + SCREEN_WIDTH, mem_read32(ctx, sp + FRAME_WIDTH));
            ctx->r[14] = mem_read32(ctx, sp + FRAME_RETURN);
            ctx->r[13] = sp + FRAME_SIZE;
            mem_write32(ctx, sp + FRAME_MAGIC, 0);
            RETURN_TO(ctx->r[14]);
        }
        mem_write32(ctx, sp + FRAME_ITEM, item);
        /* A picture leaves the drawing to the next item of the list if that is a picture too (0x546714). When we leave that one out nothing
         * would come: "Press Button To Start!" was away, whose black cover is behind it. So it sees the end of the list then. */
        uint32_t link = mem_read32(ctx, item + ITEM_NEXT);
        mem_write32(ctx, sp + FRAME_LINK, link);
        if (link && next_item(ctx, list, link, stage) != link - ITEM_NODE) mem_write32(ctx, item + ITEM_NEXT, 0);
        ctx->r[0] = item;
        ctx->r[14] = BACK;
        ctx->r[15] = mem_read32(ctx, mem_read32(ctx, item) + ITEM_DRAW);
        ctx->thumb = 0;
        uint32_t went_to = recomp_call(ctx);
        if (went_to != BACK) return went_to; /* stopped, or the rest ran already (glue/CALLS_PLAN.md) */
    }
}

/* ---- "Character List": one row over the whole width instead of two short ones (user, 2026-12-24) ----
 *
 * The page (class 0x6DC6F0) has at +0x6D4 what fills the list: +0x0C how it is arranged (0x38216C: 0 one row, others two), +0x18 the list's
 * pane. In that +0x404 and +0x408 are how many columns and rows are seen. There are portraits for 16 cards, not more, so two rows can't fill
 * 400 columns with small cards; one row with 12 of them can, as many as the two rows have.
 * character_search.c calls these three where the list is made, when it is known how many characters are in it, and to see if it has to be made anew. */
enum {
    CHARACTERS_LIST = 0x6D4, LIST_ARRANGED = 0x0C, LIST_PANE = 0x18,
    ARRANGED_ONE_ROW = 0, SEEN_COLUMNS = 0x404,
    GAME_ROWS = 2, FULL_ROW = 7,    /* one row's length is a multiple of this */
};
static struct row_page {
    uint32_t class, game_columns, our_columns;
    uint32_t arranged;              /* the game's own, written down when it is seen */
} ROW_PAGES[] = {
    { 0x6DC6F0, 6, 12, 1 },         /* CHARACTERS_PAGE */
    { 0x6DB344, 6, 12, 1 },         /* FUSION_FIRST_PAGE */
    { 0x6DAB60, 6, 12, 1 },         /* FUSION_UNDO_PAGE */
    { 0x6DC19C, 5, 9, 2 },          /* FUSION_SECOND_PAGE: the first person and the energy are to the right of the row */
};
static struct row_page *row_page(Context *ctx, uint32_t list) {
    uint32_t class = enabled() ? mem_read32(ctx, list - CHARACTERS_LIST) : 0;
    for (unsigned i = 0; class && i < sizeof ROW_PAGES / sizeof *ROW_PAGES; i++) if (ROW_PAGES[i].class == class) return &ROW_PAGES[i];
    return 0;
}

void fusions_one_screen_character_list(Context *ctx, uint32_t list) {
    struct row_page *page = row_page(ctx, list);
    if (!page) return;
    uint32_t pane = mem_read32(ctx, list + LIST_PANE), arranged = mem_read32(ctx, list + LIST_ARRANGED);
    if (!pane) return;
    if (arranged != ARRANGED_ONE_ROW) {
        if (!wanted()) return;
        page->arranged = arranged;
        LOG("character list: arranged %u, %u columns and %u rows seen\n", arranged, mem_read32(ctx, pane + SEEN_COLUMNS), mem_read32(ctx, pane + SEEN_ROWS));
    }
    mem_write32(ctx, list + LIST_ARRANGED, wanted() ? ARRANGED_ONE_ROW : page->arranged);
    mem_write32(ctx, pane + SEEN_COLUMNS, wanted() ? page->our_columns : page->game_columns);
    mem_write32(ctx, pane + SEEN_ROWS, wanted() ? 1 : GAME_ROWS);
}

void fusions_one_screen_character_count(Context *ctx, uint32_t list, int count) {
    struct row_page *page = row_page(ctx, list);
    if (!page || mem_read32(ctx, list + LIST_ARRANGED) != ARRANGED_ONE_ROW) return;
    uint32_t pane = mem_read32(ctx, list + LIST_PANE);
    if (pane) mem_write32(ctx, pane + SEEN_COLUMNS, count > FULL_ROW ? page->our_columns : FULL_ROW);
}

int fusions_one_screen_character_list_differs(Context *ctx, uint32_t list) {
    return row_page(ctx, list) && (mem_read32(ctx, list + LIST_ARRANGED) == ARRANGED_ONE_ROW) != wanted();
}

/* The shop's outfits: the list goes from the title to the lower edge, so more of them are seen at once. Its panes are made for as many rows as
 * the pane says when it is filled (0x54B5C0), so that is written right before. 0x3EA0E0 fills any list: r1 its pane, r3 how many rows; the page
 * that fills this one (0x3C7340) has itself in r4. The console's place has room for five, see also place_menu. */
enum { BUY_CLASS = 0x6DAA10 };
RECOMP_OVERRIDE(0x003EA0E0) {
    uint32_t page = ctx->r[4];
    if (enabled() && page >= 0x30000000u && page < 0x40000000u && !(page & 3) && mem_read32(ctx, page) == BUY_CLASS)
        mem_write32(ctx, ctx->r[1] + SEEN_ROWS, wanted() ? BUY_OUR_ROWS : BUY_GAME_ROWS);
    TAIL_CALL(RECOMP_ORIGINAL(0x003EA0E0));
}

/* Has a page come up whose bottom screen is all black? The menu opens it in its update, it gets its places before the next one, so it would be in front of
 * everything for one picture ("Acquired Special Moves", tests/dark_pictures_test.py, 2026-12-28). */
static int black_page_opens(Context *ctx) {
    uint32_t menu = screen.last_menu;
    if (screen.menu <= 0 || !menu || mem_read32(ctx, menu) != MENU_CLASS) return 0;
    uint32_t depth = mem_read32(ctx, menu + MENU_DEPTH), page = depth && depth <= MENU_MOST_PAGES ? page_at(ctx, menu, depth - 1) : 0;
    return page != screen.page && (page == LEARNED_PAGE || page == FUSING_PAGE);
}

/* The same after an online battle: out of the black a menu comes up with a page that has no places yet, so the profile was there for one picture as
 * large as the top screen has it, with its yellow back (seen 2026-12-30). Nothing is drawn then, it is black for that picture more. */
static int room_page_opens(Context *ctx) {
    uint32_t menu = screen.last_menu;
    if (!wanted() || screen.on > 0 || screen.menu <= 0 || !menu || mem_read32(ctx, menu) != MENU_CLASS) return 0;
    uint32_t depth = mem_read32(ctx, menu + MENU_DEPTH), page = depth && depth <= MENU_MOST_PAGES ? page_at(ctx, menu, depth - 1) : 0;
    return page == FIND_OPPONENT_PAGE || page == STAGE_PAGE || page == BATTLE_RESULT_PAGE;
}

/* draws a screen: r0 what draws, r1 0 for the top one */
RECOMP_OVERRIDE(0x004F6C18) {
    if (has_frame(ctx)) {
        if (!is_not_begun(ctx)) return draw_on(ctx);
        uint32_t went_to = RECOMP_ORIGINAL(0x004F6C18)(ctx);
        return went_to != BACK ? went_to : draw_on(ctx);
    }
    uint32_t list = mem_read32(ctx, ctx->r[0] + DRAWER_LIST);
    /* The bottom screen comes after the top one. What that drew already it must not draw again: all flat pictures of a frame go into
     * one table (0x546824, its count is at 0x6FE8F0) without a check for its end. The page of the hair colors has 489 of them; twice
     * that wrote over what is behind the table, and pictures stayed away until the page was made anew (seen 2026-12-23).
     * Not menus_on_top(): that could have changed since the top screen of this frame. */
    if (ctx->r[1] && screen.drew_menus) {
        screen.drew_menus = 0;
        RETURN_TO(ctx->r[14]);
    }
    int top = !ctx->r[1], draws;
    if (top && room_page_opens(ctx)) {
        screen.pictures++;
        screen.menu--;
        screen.drew_menus = 1;      /* nothing on the bottom screen either */
        RETURN_TO(ctx->r[14]);
    }
    if (top && list && mem_read32(ctx, list + LIST_SHOWN)) mem_write32(ctx, list + LIST_SHOWN, mem_read32(ctx, list + LIST_SHOWN) | ON_TOP_ONLY);
    if (!top && list && wanted() && screen.battle) leave_out_of_map(ctx, list);
    if (top) screen.pictures++;
    if (top) screen.no_scene = 0;
    if (top) screen.faded = !list || is_faded(ctx, list);
    if (top && list) look_for_battle(ctx, list);
    /* When the page "Warp" is taken away after a Yes, its faded parts are back at full strength for its last picture or two: heading, card and
     * back button flashed up right before the picture goes dark (user, 2026-12-29). Nothing of it is drawn from the question's end on */
    int warp_leaves = screen.page == WARP_PAGE && screen.warp_asked && !screen.asks;
    draws = top && list && (menus_on_top() || battle_on_top()) && !black_page_opens(ctx) && !warp_leaves;
    /* a battle's bottom screen is drawn too: the port takes the radar's picture from it. It has far fewer pictures (about 150) */
    if (top) screen.drew_menus = draws && !battle_on_top();
    if (top) fusions_cutscene_test_picture();
    if (top && list) fusions_screen_dump(ctx, list, screen.menu > 0 ? screen.last_menu : 0, screen.choices > 0 ? screen.dialogue : 0);
    if (top) fusions_one_screen_map();
    if (top && screen.on > 0) screen.on--;
    if (top && screen.radar > 0) screen.radar--;
    if (top && screen.menu > 0) screen.menu--;
    if (top && screen.busy > 0) screen.busy--;
    if (top && screen.waits > 0) screen.waits--;
    if (top && screen.choices > 0) screen.choices--;
    int flash_only = !draws && top && list && fusions_battle_flash() > 0; /* with any arrangement of the screens */
    if (!draws && !flash_only) TAIL_CALL(RECOMP_ORIGINAL(0x004F6C18));
    uint32_t entry = ctx->r[13], sp = entry - FRAME_SIZE;
    mem_write32(ctx, sp + FRAME_MAGIC, MAGIC);
    mem_write32(ctx, sp + FRAME_ENTRY, entry);
    mem_write32(ctx, sp + FRAME_RETURN, ctx->r[14]);
    mem_write32(ctx, sp + FRAME_LIST, list);
    mem_write32(ctx, sp + FRAME_ITEM, 0);
    mem_write32(ctx, sp + FRAME_STAGE, STAGE_NONE);
    mem_write32(ctx, sp + FRAME_FLASH, (uint32_t)flash_only);
    ctx->r[12] = NOT_BEGUN;
    ctx->r[13] = sp;
    ctx->r[14] = BACK;
    ctx->r[15] = DRAW_SCREEN;
    uint32_t went_to = RECOMP_ORIGINAL(0x004F6C18)(ctx);
    if (went_to != BACK) return went_to;
    return draw_on(ctx);
}

/* The slots of the Ki are a picture with holes in front of a gray and an orange strip. Those are 9 high and the holes a little more, which the
 * console's whole pixels hide. So here they are higher and begin further left, by parts of their height. (user, 2026-12-24 and 2026-12-25) */
#define KI_STRIPS "Picture_energy_o*"   /* ..._off and ..._on */
#define KI_STRIP_UP (0.7f / 9)
#define KI_STRIP_DOWN (1.1f / 9)
#define KI_STRIP_LEFT (0.6f / 9)
static void widen_ki_strip(Context *ctx, uint32_t corners) {
    float left = read_float(ctx, corners), top = read_float(ctx, corners + 4), bottom = top;
    for (int i = 1; i < 4; i++) {
        float x = read_float(ctx, corners + i * CORNER_SIZE), y = read_float(ctx, corners + i * CORNER_SIZE + 4);
        if (x < left) left = x;
        if (y < top) top = y;
        if (y > bottom) bottom = y;
    }
    float height = bottom - top;
    for (int i = 0; i < 4; i++) {
        uint32_t corner = corners + i * CORNER_SIZE;
        float y = read_float(ctx, corner + 4);
        if (read_float(ctx, corner) == left) write_float(ctx, corner, left - height * KI_STRIP_LEFT);
        write_float(ctx, corner + 4, y == top ? y - height * KI_STRIP_UP : y + height * KI_STRIP_DOWN);
    }
}

/* ---- the box of the moves question (cheats/lua/fusion.lua) ----
 * The script makes the game's text box as high as the screen. Its picture is made for two lines: drawn out, its edges were wide blurs and its left
 * end was cut off (user, 2026-12-29). A card with the border of the game's yellow ones and a dark middle for the white text comes instead, on either
 * screen. The box is three pictures in one item; the item is drawn without texture once its own (+0x34) is 0, with the rectangles it was given
 * (0x5464DC reads that after this). It is told by its shape: nothing else draws a text box out in one direction only. */
enum {
    ITEM_PANE_OF_PARTS = 0x2C,      /* instead of ITEM_PANE when several pictures are drawn at once */
    ITEM_TEXTURE = 0x34, ITEM_FIRST = 0x40, ITEM_COUNT = 0x44,  /* the first of its rectangles in the table, -1 for none yet */
    BAR_WIDTH = 338, BAR_DISC = 80, BAR_ABOVE = 30, BAR_BELOW = 44, /* the box around its middle, BOX in fusion.lua */
};
#define SCREEN_PLACE_X 0x174            /* of a pane: where it is on the screen, then y and the two scales */
#define DRAWN_OUT 2                     /* times as high as wide */
#define DRAWN_OUT_HIGH 1.5f             /* and larger than the game's own: a gauge that is nearly empty is narrow too, but no higher than 1 */
#define CARD_AIR 4.0f                   /* to the screen's edge */
#define CARD_FRAME 3.0f
static int draws_list_card(Context *ctx) {
    static struct { uint32_t item, texture; } taken;    /* a texture that was taken out, for when the box is a text box again */
    uint32_t item = ctx->r[0], bar = mem_read32(ctx, item + ITEM_PANE_OF_PARTS);
    if (!bar || mem_read32(ctx, bar) != BAR_CLASS) return 0;
    float x = read_float(ctx, bar + SCREEN_PLACE_X), y = read_float(ctx, bar + SCREEN_PLACE_X + 4);
    float wide = read_float(ctx, bar + SCREEN_PLACE_X + 8), high = read_float(ctx, bar + SCREEN_PLACE_X + 12);
    if (!(high > DRAWN_OUT * wide && high > DRAWN_OUT_HIGH) || !enabled()) {
        if (taken.item == item && !mem_read32(ctx, item + ITEM_TEXTURE)) mem_write32(ctx, item + ITEM_TEXTURE, taken.texture);
        return 0;
    }
    uint32_t material = mem_read32(ctx, FLAT_DRAWING + FLAT_SOLID), texture = mem_read32(ctx, item + ITEM_TEXTURE);
    int first = (int)mem_read32(ctx, FLAT_DRAWING + FLAT_SOLID_COUNT);
    if (!material || first < 0 || first >= SOLID_MOST) return 0;
    if (texture) taken.item = item, taken.texture = texture;
    mem_write32(ctx, item + ITEM_TEXTURE, 0);
    if (mem_read32(ctx, item + ITEM_COUNT)) return 1;   /* all of it comes with the first of the three */
    struct solids solids = { ctx, mem_read32(ctx, material + MATERIAL_CORNERS), mem_read32(ctx, material + MATERIAL_COLORS), first, read_float(ctx, bar + PANE_SEEN_ALPHA) };
    float right = x + BAR_WIDTH / 2.0f * wide, left = right - (BAR_WIDTH - BAR_DISC) * wide + CARD_AIR, top = y - BAR_ABOVE * high, bottom = y + BAR_BELOW * high;
    if (!(solids.alpha >= 0 && solids.alpha <= 1)) solids.alpha = 1;
    add_card(&solids, left, top, right, bottom, 9, CARD_BORDER, CARD_BORDER);
    add_card(&solids, left + 1, top + 1, right - 1, bottom - 1, 8, CARD_TOP, CARD_BOTTOM);
    add_card(&solids, left + CARD_FRAME + 1, top + CARD_FRAME + 1, right - CARD_FRAME - 1, bottom - CARD_FRAME - 1, 6, LIST_TOP, LIST_BOTTOM);
    if (mem_read32(ctx, item + ITEM_FIRST) == 0xFFFFFFFFu) mem_write32(ctx, item + ITEM_FIRST, (uint32_t)first);
    mem_write32(ctx, item + ITEM_COUNT, mem_read32(ctx, item + ITEM_COUNT) + (uint32_t)(solids.count - first));
    mem_write32(ctx, FLAT_DRAWING + FLAT_SOLID_COUNT, (uint32_t)solids.count);
    mem_write32(ctx, material + MATERIAL_CHANGED, SOLID_CHANGED);
    mem_write32(ctx, material + MATERIAL_COUNT, (uint32_t)solids.count * CORNERS);
    return 1;
}

/* These two add a picture to the table of a frame's flat pictures, one with a texture and one without. r0 its material, r1 its four corners, and in
 * sp[0] or r3: put them on whole pixels. That keeps the console's own menus sharp. In ours a picture is often a few pixels high, and each corner
 * went to a side of its own: the slots of the Ki were beside their holes, by another part of a pixel for each move of a list (user, 2026-12-25).
 * Here every picture is where its pane is. The places that call them (in 0x547144 and 0x547D78) have the pane in r4. */
RECOMP_OVERRIDE(0x00546824) {
    if (draws_list_card(ctx)) RETURN_TO(ctx->r[14]);
    if (menus_on_top() || battle_on_top()) mem_write32(ctx, ctx->r[13], 0);
    TAIL_CALL(RECOMP_ORIGINAL(0x00546824));
}

RECOMP_OVERRIDE(0x00546B1C) {
    if (menus_on_top() || battle_on_top()) {
        ctx->r[3] = 0;
        if (is_named(ctx, ctx->r[4], KI_STRIPS)) widen_ki_strip(ctx, ctx->r[1]);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00546B1C));
}

/* Works out this frame's touch from what was read. The port gives a place on the top screen as if that was 320 wide. The game takes
 * columns beyond the bottom screen's 320 as they are, so buttons that were moved there work (tried: "Auto Set", the way back).
 * A touch is read anew each frame. */
RECOMP_OVERRIDE(0x0011355C) {
    uint32_t touch = ctx->r[0];
    if (menus_on_top() && mem_read32(ctx, touch + TOUCH_READ_BITS)) {
        int column = mem_read16(ctx, touch + TOUCH_READ_X) * TOP_COLUMNS / BOTTOM_COLUMNS;
        /* "Press Button To Start!" takes a touch anywhere on its 320 columns */
        if (screen.on && screen.start_page && column >= BOTTOM_COLUMNS) column = BOTTOM_COLUMNS - 1;
        mem_write16(ctx, touch + TOUCH_READ_X, (uint16_t)column);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0011355C));
}

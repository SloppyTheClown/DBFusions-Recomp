/* Characters that join on their own arrive the way an update's reward does, on the title screen. The same as joins.step in
 * cheats/lua/library.lua, which says where each of these was found and why the logo is hidden piece by piece. */
#include "console.h"

extern const uint32_t console_joining[];        /* ids, 0 behind the last (build_code.py --join) */

enum {
    SCENES = 0x6FD868, SCENE = 0x460, SCENE_MENU = 0xEC, MENU_TABLE = 0x6D8834, MENU_DEPTH = 0x508, ENTRY_PAGE = 0x448, ENTRY_HASH = 0x44C,
    PAGE_STATE = 0x2C, PAGE_SHOWN = 2, START_STEP = 0x8C, HIDDEN_STEP = 2,
    REWARD_BLOCK = 0x44F0, REWARD_COUNT = 0x48AC, REWARD_IDS = 0x48B0, REWARD_LEVELS = 0x48D8, MOST_REWARDS = 10,
    SAVE_OBJECT = 0x6FCDF4, SAVE_OF_OBJECT = 0x4988, GIVEN_FIRST = 0x3B48, GIVEN_SECOND = 0x3B49,
    CHARACTERS = 0x6FC1D0, SAVE_MANAGER = 0x6FD854, SAVE_CHARACTERS = 0x594, FIELD_SIZE = 6, FIELD_DATA = 8,
    OWNED_FIELD = 0x622B6251, OWNED_ENTRY = 16, OWNED_FLAGS = 0xC, MET = 1,
    FIRST_CHILD = 8, NEXT_SIBLING = 0xC, VISIBLE = 0x170, SET_VISIBLE = 0x38, PICTURE_TABLE = 0x6DF4B4,
    LOGO_NAME = 0x4038A8, TEXT_NAME = 0x4038F4, COPYRIGHT_NAME = 0x4038B0, VERSION_NAME = 0x4038C0,
};
/* A character that a done mission gave and the save never met: Pinich No.003, main mission 52 (MISSION_REWARDS in library.lua) */
enum {
    SAVE_GAME = 0x578, EVENTS_FIELD = 0x768A76B7, MISSIONS = 0x100, MISSION_SIZE = 0xC, MISSION_FLAGS = 0x10, MISSION_ID = 0x18, MISSION_DONE = 2,
    REWARD_CHARACTER = 0x4440,
};
#define NOBODY 0xFFFFFFFFu
#define REWARD_MISSION 0xB944DD53u
#define START_HASH 0xCCA336D1u
#define REWARD_HASH 0x18CBF136u
#define LOGO_LAYOUT 0x1ED91FCAu
#define TEXT_LAYOUT 0x895F72A4u

/* functions of the game */
#define find_field ((uint32_t (*)(uint32_t, uint32_t, uint32_t))0x12ABF0)
#define index_of_id ((uint32_t (*)(uint32_t, uint32_t))0x58FFF4)
#define reset_reward ((void (*)(uint32_t))0x36B94C)
#define open_page ((void (*)(uint32_t, uint32_t, uint32_t, uint32_t))0x3F2A54)
#define layout_of ((uint32_t (*)(uint32_t, uint32_t))0x3F2F10)
#define find_part ((uint32_t (*)(uint32_t, uint32_t, uint32_t))0x541CF8)
#define play_anim ((void (*)(uint32_t, uint32_t, uint32_t))0x1257F4)
#define word(at) (*(volatile uint32_t *)(at))
#define byte(at) (*(volatile uint8_t *)(at))

enum { MOST_PARTS = 32, MOST_JOINING = 32, MOST_CHILDREN = 64, EVERY = 15 /* updates between two looks, as the port does */ };
static uint32_t hidden, parts[MOST_PARTS], given;
static int part_count, done;

/* the start page, when the title screen is shown with nothing on it */
static uint32_t start_page(void) {
    uint32_t scenes = word(SCENES), scene = scenes ? word(scenes + SCENE) : 0, menu = scene ? word(scene + SCENE_MENU) : 0;
    if (!menu || word(menu) != MENU_TABLE || word(menu + MENU_DEPTH) != 1 || word(menu + ENTRY_HASH) != START_HASH) return 0;
    uint32_t start = word(menu + ENTRY_PAGE), object = word(SAVE_OBJECT), save = object ? word(object + SAVE_OF_OBJECT) : 0;
    if (!start || byte(start + PAGE_STATE) != PAGE_SHOWN || byte(start + START_STEP)) return 0;
    return save && byte(save + GIVEN_FIRST) && byte(save + GIVEN_SECOND) ? start : 0;
}

static void set_visible(uint32_t part, uint32_t shown) {
    if (part) ((void (*)(uint32_t, uint32_t))word(word(part) + SET_VISIBLE))(part, shown);
}
static void add_part(uint32_t part) {
    if (part && byte(part + VISIBLE) & 1 && part_count < MOST_PARTS) parts[part_count++] = part;
}
static uint32_t part_of(uint32_t start, uint32_t layout, uint32_t name) {
    uint32_t found = layout_of(start, layout);
    return found ? find_part(found, name, 0xFFFFFFFF) : 0;
}

static void hide_title(uint32_t start) {
    if (byte(start + START_STEP)) return;
    uint32_t logo = part_of(start, LOGO_LAYOUT, LOGO_NAME), link = logo ? word(logo + FIRST_CHILD) : 0;
    part_count = 0;
    add_part(part_of(start, LOGO_LAYOUT, COPYRIGHT_NAME));
    add_part(part_of(start, LOGO_LAYOUT, VERSION_NAME));
    for (int i = 0; link && i < MOST_CHILDREN; i++) {
        uint32_t child = link - 4;
        if (word(child) == PICTURE_TABLE) add_part(child);
        link = word(child + NEXT_SIBLING);
    }
    for (int i = 0; i < part_count; i++) set_visible(parts[i], 0);
    set_visible(part_of(start, TEXT_LAYOUT, TEXT_NAME), 0);
    byte(start + START_STEP) = HIDDEN_STEP;
    hidden = start;
}
static void show_title(uint32_t start) {
    if (hidden != start) return;
    for (int i = 0; i < part_count; i++) set_visible(parts[i], 1);
    uint32_t logo = part_of(start, LOGO_LAYOUT, LOGO_NAME);
    if (logo) {
        play_anim(logo, 2, 0);
        play_anim(logo, 0, 0);
    }
    hidden = 0;
}

static int mission_done(uint32_t manager) {
    uint32_t field = find_field(manager + SAVE_GAME, EVENTS_FIELD, 0), events = field ? word(field + FIELD_DATA) : 0;
    for (uint32_t i = 0; events && i < MISSIONS; i++, events += MISSION_SIZE)
        if (word(events + MISSION_ID) == REWARD_MISSION) return byte(events + MISSION_FLAGS) & MISSION_DONE;
    return 0;
}

void join_frame(void) {
    static int updates;
    if (done || ++updates % EVERY) return;
    uint32_t start = start_page(), characters = word(CHARACTERS), manager = word(SAVE_MANAGER);
    if (!start || !characters || !manager) return;
    uint32_t field = find_field(manager + SAVE_CHARACTERS, OWNED_FIELD, 0), giving[MOST_REWARDS], count = 0;
    if (!field) return;
    show_title(start);
    uint32_t owned = word(field + FIELD_DATA), room = *(volatile uint16_t *)(field + FIELD_SIZE) / OWNED_ENTRY;
    uint32_t joining[MOST_JOINING], joins = 0;
    joining[joins++] = mission_done(manager) ? REWARD_CHARACTER : NOBODY;   /* always the first, as `given` has a bit for each */
    for (uint32_t i = 0; joins < MOST_JOINING && console_joining[i]; i++) joining[joins++] = console_joining[i];
    for (uint32_t i = 0; i < joins && count < MOST_REWARDS; i++) {
        if (joining[i] == NOBODY) continue;
        uint32_t index = index_of_id(characters, joining[i]);
        /* never twice, even if one doesn't count as met afterwards */
        if (given >> i & 1 || index >= room || byte(owned + index * OWNED_ENTRY + OWNED_FLAGS) & MET) continue;
        given |= 1u << i;
        giving[count++] = joining[i];
    }
    if (!count) {
        done = 1;
        return;
    }
    reset_reward(start + REWARD_BLOCK);
    for (uint32_t i = 0; i < count; i++) {
        word(start + REWARD_IDS + i * 4) = giving[i];
        byte(start + REWARD_LEVELS + i) = 0; /* the character's own */
    }
    word(start + REWARD_COUNT) = count;
    open_page(start, REWARD_HASH, start + REWARD_BLOCK, 1);
    hide_title(start);
}

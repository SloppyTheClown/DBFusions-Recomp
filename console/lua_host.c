/* Runs the port's Lua scripts (cheats/lua) on the console: the cheats, and pages.lua, which makes the lists of the menus "Cheats" and
 * "Save Editor" out of them. What a script can call is the same as in the port (runtime/scripts.rs, described in cheats/lua/library.lua).
 *
 * Lua starts when it is first needed, one file each update. A script that reads where nothing is ends for this update, like in the port;
 * without that check the console would show its crash screen. */
#include "console.h"
#include "online.h"
#include <string.h>
#include <stdio.h>
#include "lua/lua.h"
#include "lua/lauxlib.h"
#include "lua/lualib.h"

extern const struct script { const char *name, *text; uint32_t size; } console_scripts[];  /* build_code.py; ends with a name of 0 */
int fusions_text_of_key(uint32_t key, char *text, int most);    /* mods/character_search */
int fusions_text_of_message(uint32_t id, char *text, int most);
const char *fusions_pose_name(int victory, int row);            /* mods/pose_options, 0 behind the last */

enum { MOST_CHEATS = 400, HOOK_EVERY = 5000, MOST_INSTRUCTIONS = 3000000 };
/* a cheat that takes longer than SLOW waits a few times as long before it runs again, so that the game stays playable on an Old 3DS */
enum { TICKS_A_MS = 268112, SLOW = TICKS_A_MS, REST = 10, NOT_LONGER = TICKS_A_MS * 1000 };
enum { OFF, LOADING, READY, BROKEN };

static lua_State *lua;
static int state, next_script, cheat_count, waiting;
static uint32_t instructions, updates;
static char problem[96];
static struct { uint32_t name, last, rest; uint8_t on, every, broken; } cheats[MOST_CHEATS];
static int cheats_table, pages_table;   /* in Lua's registry */

/* ---- the game's memory ---- */
enum { CAN_READ = 1, CAN_WRITE = 2 };
static struct { uint32_t base, size, rights; } regions[8];
static int region_count;

static uint32_t rights_at(uint32_t address) {
    for (int i = 0; i < region_count; i++) if (address - regions[i].base < regions[i].size) return regions[i].rights;
    register uint32_t r0 __asm__("r0"), r1 __asm__("r1"), r2 __asm__("r2") = address, r3 __asm__("r3");
    __asm__ volatile("svc 0x02" : "=r"(r0), "=r"(r1), "+r"(r2), "=r"(r3) : : "r4", "r5", "r12", "cc", "memory");    /* QueryMemory */
    uint32_t result = r0, base = r1, size = r2, rights = r3 & 3;
    if ((int)result < 0 || !size) return 0;
    int at = region_count < 8 ? region_count++ : 7;
    regions[at].base = base;
    regions[at].size = size;
    regions[at].rights = rights;
    return rights;
}
static int mapped(uint32_t address, uint32_t size, uint32_t wanted) {
    return size && address + size - 1 >= address && (rights_at(address) & wanted) == wanted && (rights_at(address + size - 1) & wanted) == wanted;
}

/* ends the script for this update, it is tried again */
static int wait(lua_State *L, const char *why) {
    waiting = 1;
    return luaL_error(L, "%s", why);
}
static uint32_t place(lua_State *L, uint32_t size, uint32_t wanted) {
    uint32_t address = (uint32_t)luaL_checkinteger(L, 1);
    if (!mapped(address, size, wanted) || address & (size - 1)) wait(L, "The game is not there yet");
    return address;
}
static uint32_t whole(lua_State *L, int at) {
    if (lua_isboolean(L, at)) return (uint32_t)lua_toboolean(L, at);
    lua_Integer number = luaL_checkinteger(L, at);
    if (number < -(1LL << 31) || number >= 1LL << 32) luaL_error(L, "a number does not fit in 32 bits");
    return (uint32_t)number;
}
static int read8(lua_State *L) { lua_pushinteger(L, *(volatile uint8_t *)place(L, 1, CAN_READ)); return 1; }
static int read16(lua_State *L) { lua_pushinteger(L, *(volatile uint16_t *)place(L, 2, CAN_READ)); return 1; }
static int read32(lua_State *L) { lua_pushinteger(L, *(volatile uint32_t *)place(L, 4, CAN_READ)); return 1; }
static int readfloat(lua_State *L) { lua_pushnumber(L, (lua_Number)*(volatile float *)place(L, 4, CAN_READ)); return 1; }
static int write8(lua_State *L) { uint32_t value = whole(L, 2); *(volatile uint8_t *)place(L, 1, CAN_WRITE) = (uint8_t)value; return 0; }
static int write16(lua_State *L) { uint32_t value = whole(L, 2); *(volatile uint16_t *)place(L, 2, CAN_WRITE) = (uint16_t)value; return 0; }
static int write32(lua_State *L) { uint32_t value = whole(L, 2); *(volatile uint32_t *)place(L, 4, CAN_WRITE) = value; return 0; }
static int writefloat(lua_State *L) { float value = (float)luaL_checknumber(L, 2); *(volatile float *)place(L, 4, CAN_WRITE) = value; return 0; }
static int is_mapped(lua_State *L) {
    lua_pushboolean(L, mapped((uint32_t)luaL_checkinteger(L, 1), (uint32_t)luaL_optinteger(L, 2, 1), CAN_READ));
    return 1;
}

/* ---- the game ---- */
enum { CODE_START = 0x100000, CODE_END = 0x5DF3C0 };
static int call(lua_State *L) {
    uint32_t address = (uint32_t)luaL_checkinteger(L, 1), values[4] = {0};
    int count = lua_gettop(L) - 1;
    if (count > 4) return luaL_error(L, "a game function can get 4 values at most");
    if (address < CODE_START || address >= CODE_END || address & 3) return wait(L, "There is no such function in the game");
    for (int i = 0; i < count; i++) values[i] = whole(L, i + 2);
    uint32_t answer = ((uint32_t (*)(uint32_t, uint32_t, uint32_t, uint32_t))address)(values[0], values[1], values[2], values[3]);
    region_count = 0;       /* it may have asked for memory */
    lua_pushinteger(L, answer);
    return 1;
}
static int wait_for(lua_State *L) { return wait(L, luaL_optstring(L, 1, "The game is not there yet")); }
static int pad_bits(lua_State *L) { lua_pushinteger(L, console_held); return 1; }
static int nothing(lua_State *L) { (void)L; return 0; }

static uint32_t sum_of(const char *text) {      /* CRC-32 */
    uint32_t crc = ~0u;
    for (; *text; text++) {
        crc ^= (uint8_t)*text;
        for (int bit = 0; bit < 8; bit++) crc = crc >> 1 ^ (crc & 1 ? 0xEDB88320 : 0);
    }
    return ~crc;
}
static int setting_of(uint32_t name) {          /* its place in the settings, -1: it is off */
    for (int i = 0; i < CHEATS_ON; i++) if (settings.cheats[i] == name) return i;
    return -1;
}
static int cheat(lua_State *L) {
    luaL_checktype(L, 1, LUA_TTABLE);
    lua_getfield(L, 1, "name");
    const char *name = luaL_checkstring(L, -1);
    if (lua_getfield(L, 1, "run") != LUA_TFUNCTION) return luaL_error(L, "the cheat %s needs a function called run", name);
    if (cheat_count == MOST_CHEATS) return luaL_error(L, "too many cheats");
    lua_getfield(L, 1, "every");
    lua_Integer every = luaL_optinteger(L, -1, 1);
    memset(&cheats[cheat_count], 0, sizeof *cheats);
    cheats[cheat_count].name = sum_of(name);
    cheats[cheat_count].every = (uint8_t)(every < 1 ? 1 : every > 255 ? 255 : every);
    cheats[cheat_count].on = setting_of(cheats[cheat_count].name) >= 0;
    lua_rawgeti(L, LUA_REGISTRYINDEX, cheats_table);
    lua_pushvalue(L, 1);
    lua_rawseti(L, -2, ++cheat_count);
    return 0;
}

/* ---- what only the console's own pages.lua uses ---- */
static int checked_cheat(lua_State *L) {
    lua_Integer number = luaL_checkinteger(L, 1);
    luaL_argcheck(L, number >= 1 && number <= cheat_count, 1, "no such cheat");
    return (int)number - 1;
}
static int cheat_state(lua_State *L) {          /* (number): "on", "off" or "error" */
    int at = checked_cheat(L);
    lua_pushstring(L, cheats[at].broken ? "error" : cheats[at].on ? "on" : "off");
    return 1;
}
static int cheat_switch(lua_State *L) {         /* (number, on): false when too many are on already */
    int at = checked_cheat(L), on = lua_toboolean(L, 2), kept = setting_of(cheats[at].name);
    if (on && kept < 0) {
        if ((kept = setting_of(0)) < 0) {
            lua_pushboolean(L, 0);
            return 1;
        }
        settings.cheats[kept] = cheats[at].name;
    } else if (!on && kept >= 0) settings.cheats[kept] = 0;
    cheats[at].on = (uint8_t)on;
    cheats[at].broken = 0;
    cheats[at].rest = 0;
    lua_pushboolean(L, 1);
    return 1;
}
static int all_cheats(lua_State *L) { lua_rawgeti(L, LUA_REGISTRYINDEX, cheats_table); return 1; }

enum { CHARACTERS = 0x6FC1D0, MOVES = 0xC0 /* 0x590348: rows, then how many */, MOVE_SIZE = 0x3C, MOVE_NAME = 0xC, MOVE_RANK = 0x10 };
enum { RECORDS = 0x78, RECORD_COUNT = 0x7C, RECORD_SIZE = 0x54, RECORD_NAME_KEY = 0x18, RECORD_NUMBER = 0x4C, FIRST_CHARACTER = 2 };
#define word(at) (*(volatile uint32_t *)(at))
#define half(at) (*(volatile uint16_t *)(at))
#define byte(at) (*(volatile uint8_t *)(at))
static uint32_t characters(lua_State *L) {
    uint32_t all = word(CHARACTERS);
    if (!all || !word(all + RECORDS) || !word(all + MOVES)) wait(L, "Load your save first");
    return all;
}

/* does the text have this part in it, whatever the size of the letters */
static int has(const char *text, const char *part) {
    if (!*part) return 1;
    for (; *text; text++) {
        int i = 0;
        while (part[i] && text[i] && (text[i] | 32) == (part[i] | 32)) i++;
        if (!part[i]) return 1;
    }
    return 0;
}
static int move_text(uint32_t row, char *text, int most) {
    static const char ranks[] = "CBASG";
    uint32_t rank = byte(row + MOVE_RANK);
    int length = fusions_text_of_message(word(row + MOVE_NAME), text, most - 4);
    if (length && rank >= 1 && rank <= 5) length += snprintf(text + length, 5, " (%c)", ranks[rank - 1]);
    return length;
}
static int move_name(lua_State *L) {            /* (the number a save has for it): text or nil */
    uint32_t wanted = (uint32_t)luaL_checkinteger(L, 1), all = characters(L), row = word(all + MOVES), count = word(all + MOVES + 4);
    char text[48];
    for (uint32_t i = 0; i < count; i++, row += MOVE_SIZE)
        if (half(row) == wanted) {
            if (!move_text(row, text, sizeof text)) break;
            lua_pushstring(L, text);
            return 1;
        }
    return 0;
}
static int find_moves(lua_State *L) {           /* (part of a name, most): numbers */
    const char *part = luaL_checkstring(L, 1);
    int most = (int)luaL_checkinteger(L, 2), found = 0;
    uint32_t all = characters(L), row = word(all + MOVES), count = word(all + MOVES + 4);
    char text[48];
    lua_newtable(L);
    for (uint32_t i = 0; i < count && found < most; i++, row += MOVE_SIZE)
        if (half(row) != 0xFFFF && move_text(row, text, sizeof text) && has(text, part)) {
            lua_pushinteger(L, half(row));
            lua_rawseti(L, -2, ++found);
        }
    return 1;
}
static int character_text(uint32_t record, char *text, int most) {
    uint32_t key = word(record + RECORD_NAME_KEY);
    return key ? fusions_text_of_key(key, text, most) : 0;
}
static int character_name(lua_State *L) {       /* (index): name or nil, number in the character list, id */
    uint32_t index = (uint32_t)luaL_checkinteger(L, 1), all = characters(L), record = word(all + RECORDS) + index * RECORD_SIZE;
    char text[48];
    if (index >= word(all + RECORD_COUNT)) return 0;
    if (character_text(record, text, sizeof text)) lua_pushstring(L, text);
    else lua_pushnil(L);
    lua_pushinteger(L, half(record + RECORD_NUMBER));
    lua_pushinteger(L, word(record));
    return 3;
}
static int find_characters(lua_State *L) {      /* (part of a name, or a number): their indices, in the order of the character list */
    enum { MOST = 1152 };
    static struct { uint16_t number, index; } found[MOST];
    const char *part = luaL_checkstring(L, 1);
    uint32_t all = characters(L), records = word(all + RECORDS), last = word(all + RECORD_COUNT), wanted = 0;
    int count = 0, digits = 0;
    while (part[digits] >= '0' && part[digits] <= '9') wanted = wanted * 10 + (uint32_t)(part[digits++] - '0');
    if (part[digits]) digits = 0;
    for (uint32_t i = FIRST_CHARACTER; i < last && count < MOST; i++) {
        uint32_t record = records + i * RECORD_SIZE, number = half(record + RECORD_NUMBER);
        char text[48];
        if (number == 0xFFFF || (digits && number != wanted) || !character_text(record, text, sizeof text)) continue;
        if (!digits && !has(text, part)) continue;
        int at = count++;
        for (; at && found[at - 1].number > number; at--) found[at] = found[at - 1];
        found[at].number = (uint16_t)number;
        found[at].index = (uint16_t)i;
    }
    lua_createtable(L, count, 0);
    for (int i = 0; i < count; i++) {
        lua_pushinteger(L, found[i].index);
        lua_rawseti(L, -2, i + 1);
    }
    return 1;
}
static int pose_name(lua_State *L) {            /* (is it a victory pose, value): name, nil behind the last */
    lua_pushstring(L, fusions_pose_name(lua_toboolean(L, 1), (int)luaL_checkinteger(L, 2)));
    return 1;
}

/* ---- starting ---- */
static void count_instructions(lua_State *L, lua_Debug *unused) {
    (void)unused;
    if ((instructions += HOOK_EVERY) > MOST_INSTRUCTIONS) luaL_error(L, "it takes too long");
}
static void set_functions(const char *name, const luaL_Reg *functions) {
    lua_newtable(lua);
    luaL_setfuncs(lua, functions, 0);
    lua_setglobal(lua, name);
}
static void start(void) {
    static const luaL_Reg mem[] = {{"read8", read8}, {"read16", read16}, {"read32", read32}, {"readfloat", readfloat}, {"write8", write8},
        {"write16", write16}, {"write32", write32}, {"writefloat", writefloat}, {"mapped", is_mapped}, {0, 0}};
    static const luaL_Reg game[] = {{"call", call}, {"wait", wait_for}, {0, 0}};
    static const luaL_Reg pad[] = {{"bits", pad_bits}, {0, 0}};
    static const luaL_Reg console[] = {{"cheats", all_cheats}, {"cheat_state", cheat_state}, {"cheat_switch", cheat_switch}, {"move_name", move_name},
        {"find_moves", find_moves}, {"character_name", character_name}, {"find_characters", find_characters}, {"pose_name", pose_name}, {0, 0}};
    static const luaL_Reg libraries[] = {{"_G", luaopen_base}, {"table", luaopen_table}, {"string", luaopen_string}, {"math", luaopen_math}, {"utf8", luaopen_utf8}};
    static const char *const without[] = {"dofile", "loadfile", "load", "collectgarbage"};
    lua_memory_start();
    if (!(lua = lua_newstate(lua_memory, 0))) {
        state = BROKEN;
        return;
    }
    for (unsigned i = 0; i < sizeof libraries / sizeof *libraries; i++) {
        luaL_requiref(lua, libraries[i].name, libraries[i].func, 1);
        lua_pop(lua, 1);
    }
    for (unsigned i = 0; i < sizeof without / sizeof *without; i++) {
        lua_pushnil(lua);
        lua_setglobal(lua, without[i]);
    }
    lua_pushcfunction(lua, nothing);
    lua_setglobal(lua, "print");
    lua_pushcfunction(lua, cheat);
    lua_setglobal(lua, "cheat");
    set_functions("mem", mem);
    set_functions("game", game);
    set_functions("pad", pad);
    set_functions("console", console);
    lua_getglobal(lua, "game");
    lua_pushstring(lua, "2.2.0");
    lua_setfield(lua, -2, "version");
    lua_pop(lua, 1);
    lua_newtable(lua);
    cheats_table = luaL_ref(lua, LUA_REGISTRYINDEX);
    lua_sethook(lua, count_instructions, LUA_MASKCOUNT, HOOK_EVERY);
    state = LOADING;
    next_script = cheat_count = 0;
}

/* calls the function under `values` values on the stack; its answers are there afterwards, or 0 and `problem` says why */
static int run(int values, int answers) {
    instructions = 0;
    waiting = 0;
    region_count = 0;
    if (lua_pcall(lua, values, answers, 0) == LUA_OK) return 1;
    const char *text = lua_tostring(lua, -1);
    snprintf(problem, sizeof problem, "%s", text ? text : "a script stopped");
    online_trace(problem, 0, 0);
    lua_pop(lua, 1);
    return 0;
}

/* the player's own cheats, if there are any on the SD card */
enum { OWN_MOST = 0x6000 };
static const char OWN_FILE[] = "/3ds/DBFusions_cheats.lua";

static void load_script(const char *name, const char *text, uint32_t size, int library) {
    char chunk[40];
    snprintf(chunk, sizeof chunk, "=%s", name);
    int good = luaL_loadbufferx(lua, text, size, chunk, "t") == LUA_OK;
    if (good && !library) {     /* its own globals, as in the port: two files can't get in each other's way */
        lua_newtable(lua);
        lua_newtable(lua);
        lua_pushglobaltable(lua);
        lua_setfield(lua, -2, "__index");
        lua_setmetatable(lua, -2);
        lua_setupvalue(lua, -2, 1);
    }
    if (!good) {
        const char *why = lua_tostring(lua, -1);
        snprintf(problem, sizeof problem, "%s", why ? why : "a script could not be read");
        lua_pop(lua, 1);
    } else good = run(0, 0);
    if (!good && library) state = BROKEN;
}
static void load_next(void) {
    const struct script *script = &console_scripts[next_script];
    if (script->name) {
        load_script(script->name, script->text, script->size, !next_script);
        next_script++;
        return;
    }
    char *own_text = lua_memory(0, 0, 0, OWN_MOST);     /* out of Lua's own block, only for this moment */
    int size = own_text ? file_read(OWN_FILE, own_text, OWN_MOST) : 0;
    if (size > 0) load_script("DBFusions_cheats.lua", own_text, (uint32_t)size, 0);
    if (own_text) lua_memory(0, own_text, OWN_MOST, 0);
    lua_getglobal(lua, "pages");        /* pages.lua */
    pages_table = luaL_ref(lua, LUA_REGISTRYINDEX);
    if (state == LOADING) state = READY;
}

/* fusion.lua's questions after an EX fusion: its step runs once an update while a menu of the ship, where the machine is, may be open */
enum { SHIP_SCENE = 0x6FDCAC, SCENE_MENU = 0x12C };     /* as in fusion.lua */
static int fusion_stopped;

static int ship_menu_open(void) {
    region_count = 0;
    uint32_t scene = *(volatile uint32_t *)SHIP_SCENE;
    return scene && !(scene & 3) && mapped(scene, SCENE_MENU + 4, CAN_READ) && *(volatile uint32_t *)(scene + SCENE_MENU);
}
static void fusion_step(void) {
    lua_getglobal(lua, "fusion");
    if (lua_type(lua, -1) != LUA_TTABLE) {
        lua_pop(lua, 1);
        fusion_stopped = 1;
        return;
    }
    lua_getfield(lua, -1, "step");
    lua_remove(lua, -2);
    if (!run(0, 0) && !waiting) fusion_stopped = 1;
}

/* Which teams have something the other one in the room lacks, shared.teams of library.lua, as the port does it (runtime/scripts.rs,
 * teams_not_shared). Only asked while something differs: with the same mods Lua isn't even started */
uint32_t console_refused_teams;             /* bit 0 is team A; mods/shared_content */
static void teams_step(void) {
    enum { CHARACTER = 1, PAIR = 4, LISTS = 4 /* characters, moves, parts, pairs */, EVERY = 120 /* updates: the player may change a team */, AGAIN = 10 };
    static uint32_t of_change, last;
    if (!shared_differs()) {
        console_refused_teams = 0;
        return;
    }
    if (state == OFF) start();
    if (state != READY || updates - last < (of_change == shared_changes() ? EVERY : AGAIN)) return;
    last = updates;
    uint32_t change = shared_changes(), kind, id, other;
    int count[LISTS] = {0};
    lua_getglobal(lua, "shared");
    lua_getfield(lua, -1, "teams");
    lua_remove(lua, -2);
    for (int i = 0; i < LISTS; i++) lua_newtable(lua);
    for (int i = 0; shared_different(i, &kind, &id, &other); i++) {
        if (kind < CHARACTER || kind > PAIR) continue;
        int list = (int)kind - CHARACTER, at = list - LISTS;
        lua_pushinteger(lua, id);
        lua_rawseti(lua, at - 1, ++count[list]);
        if (kind != PAIR) continue;
        lua_pushinteger(lua, other);
        lua_rawseti(lua, at - 1, ++count[list]);
    }
    if (!run(LISTS, 1)) return;             /* no save is loaded yet: again in a while */
    console_refused_teams = (uint32_t)lua_tointeger(lua, -1);
    lua_pop(lua, 1);
    of_change = change;
}

/* once an update: are there cheats to run */
void lua_frame(void) {
    static int ship_menu;       /* one update more than it is open: the script forgets what it kept */
    updates++;
    int open = !fusion_stopped && ship_menu_open(), fusions = open || ship_menu;
    ship_menu = open;
    teams_step();
    if (state == OFF) {
        if (open) start();
        else for (int i = 0; i < CHEATS_ON; i++) if (settings.cheats[i]) { start(); break; }
        return;
    }
    if (state == LOADING) load_next();
    if (state != READY || online_in_room(0)) return;    /* cheats rest while others play along, as in the port */
    if (fusions && !fusion_stopped) fusion_step();
    for (int i = 0; i < cheat_count; i++) {
        if (!cheats[i].on || cheats[i].broken || updates % cheats[i].every) continue;
        uint32_t begin = console_ticks();
        if (cheats[i].rest && begin - cheats[i].last < cheats[i].rest) continue;
        lua_rawgeti(lua, LUA_REGISTRYINDEX, cheats_table);
        lua_rawgeti(lua, -1, i + 1);
        lua_getfield(lua, -1, "run");
        if (!run(0, 0) && !waiting) cheats[i].broken = 1;
        lua_pop(lua, 2);
        uint32_t took = console_ticks() - begin;
        cheats[i].last = begin;
        cheats[i].rest = took < SLOW ? 0 : took < NOT_LONGER / REST ? took * REST : NOT_LONGER;
    }
}

/* ---- for menus.c: a list made by pages.lua ---- */
int lua_ready(void) {
    if (state == OFF) start();
    return state == READY ? 1 : state == BROKEN ? -1 : 0;
}
const char *lua_problem(void) { return problem; }

static int page_call(const char *name, int values, int answers) {   /* the values are on the stack already */
    lua_rawgeti(lua, LUA_REGISTRYINDEX, pages_table);
    if (lua_type(lua, -1) != LUA_TTABLE) {
        lua_pop(lua, 1 + values);
        snprintf(problem, sizeof problem, "%s", "pages.lua is missing");
        return 0;
    }
    lua_getfield(lua, -1, name);
    lua_remove(lua, -2);
    lua_insert(lua, -1 - values);
    return run(values, answers);
}
int lua_page_open(const char *which) {
    lua_pushstring(lua, which);
    return page_call("open", 1, 0);
}
/* one of the keys of console.h: 1 the page goes on, 0 it is closed, -1 something went wrong (lua_problem) */
int lua_page_key(int key, int amount) {
    lua_pushinteger(lua, key);
    lua_pushinteger(lua, amount);
    if (!page_call("key", 2, 1)) return -1;
    int open = lua_toboolean(lua, -1);
    lua_pop(lua, 1);
    return open;
}
int lua_page_typed(const char *text) {      /* 0: nothing was typed after all */
    if (text) lua_pushstring(lua, text);
    else lua_pushnil(lua);
    return page_call("typed", 1, 0);
}
static void take_text(int at, char *to, int size) {
    const char *text = lua_tostring(lua, at);
    snprintf(to, (unsigned)size, "%s", text ? text : "");
}
int lua_page_show(struct lua_page *page) {
    lua_pushinteger(lua, PAGE_LINES);
    if (!page_call("show", 1, 6 + PAGE_LINES * 2)) return 0;
    int at = lua_gettop(lua) - (6 + PAGE_LINES * 2) + 1;
    take_text(at, page->title, sizeof page->title);
    take_text(at + 1, page->note, sizeof page->note);
    page->count = (int)lua_tointeger(lua, at + 2);
    page->first = (int)lua_tointeger(lua, at + 3);
    page->line = (int)lua_tointeger(lua, at + 4);
    page->asks = lua_toboolean(lua, at + 5);
    for (int i = 0; i < PAGE_LINES; i++) {
        take_text(at + 6 + i * 2, page->lines[i].label, sizeof page->lines[i].label);
        take_text(at + 7 + i * 2, page->lines[i].value, sizeof page->lines[i].value);
    }
    lua_settop(lua, at - 1);
    /* does it want something typed: pages.typing = {text = ..., most = ...} */
    lua_rawgeti(lua, LUA_REGISTRYINDEX, pages_table);
    page->typing = lua_getfield(lua, -1, "typing") == LUA_TTABLE;
    if (page->typing) {
        lua_getfield(lua, -1, "text");
        take_text(-1, page->typed, sizeof page->typed);
        lua_getfield(lua, -2, "most");
        page->most_typed = (int)lua_tointeger(lua, -1);
        lua_pop(lua, 2);
    }
    lua_pop(lua, 2);
    return 1;
}

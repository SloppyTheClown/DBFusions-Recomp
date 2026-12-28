/* Memory for Lua: one fixed block, so that nothing a script does can take memory from the game. Blocks lie behind each other, each with
 * its own size and the size of the one before it in front; free ones are also in a list for their size. */
#include "console.h"
#include <string.h>

/* The scripts and the Save Editor keep 229 KB at most (2026-12-27); when the block is full Lua clears up by itself. Every byte here is one less
 * for the game, and a multiplayer battle needs nearly all it has: see MOST_TAKEN in build_code.py. */
enum { ARENA = 0x60000, UNIT = 16, HEAD = 8, SMALL_LISTS = 32, LISTS = SMALL_LISTS + 16 };
typedef struct Block { uint32_t before, size; /* with the head; bit 0: in use */ struct Block *next, *previous; /* free ones only */ } Block;
_Static_assert(sizeof(Block) == UNIT, "a free block needs its links");

static uint8_t arena[ARENA] __attribute__((aligned(16)));
static Block *lists[LISTS];
static uint32_t used, most;

static Block *behind(Block *block) { return (Block *)((uint8_t *)block + (block->size & ~1u)); }
static int list_of(uint32_t size) {     /* one for each size up to 512, then one for each power of two */
    if (size / UNIT < SMALL_LISTS) return (int)(size / UNIT);
    int list = SMALL_LISTS + 22 - __builtin_clz(size);
    return list < LISTS ? list : LISTS - 1;
}
static void put_in(Block *block) {
    Block **list = &lists[list_of(block->size)];
    block->next = *list;
    block->previous = 0;
    if (*list) (*list)->previous = block;
    *list = block;
}
static void take_out(Block *block) {
    if (block->previous) block->previous->next = block->next;
    else lists[list_of(block->size)] = block->next;
    if (block->next) block->next->previous = block->previous;
}

/* the data of a block starts HEAD behind it, so blocks sit 8 off a multiple of 16; the last one is an end mark that is always in use */
void lua_memory_start(void) {
    memset(lists, 0, sizeof lists);
    Block *first = (Block *)(arena + HEAD);
    first->before = 0;
    first->size = ARENA - UNIT - HEAD - HEAD;
    first->size &= ~(uint32_t)(UNIT - 1);
    behind(first)->before = first->size;
    behind(first)->size = UNIT | 1;
    put_in(first);
    used = most = 0;
}

static void *get(uint32_t bytes) {
    uint32_t size = (bytes + HEAD + UNIT - 1) & ~(uint32_t)(UNIT - 1);
    for (int list = list_of(size); list < LISTS; list++)
        for (Block *block = lists[list]; block; block = block->next) {
            if (block->size < size) continue;
            take_out(block);
            if (block->size - size >= UNIT) {
                Block *rest = (Block *)((uint8_t *)block + size);
                rest->before = size;
                rest->size = block->size - size;
                behind(rest)->before = rest->size;
                block->size = size;
                put_in(rest);
            }
            used += block->size;
            if (used > most) most = used;
            block->size |= 1;
            return (uint8_t *)block + HEAD;
        }
    return 0;
}
static void give_back(void *data) {
    Block *block = (Block *)((uint8_t *)data - HEAD);
    block->size &= ~1u;
    used -= block->size;
    Block *next = behind(block);
    if (!(next->size & 1)) {
        take_out(next);
        block->size += next->size;
    }
    if (block->before) {
        Block *before = (Block *)((uint8_t *)block - block->before);
        if (!(before->size & 1)) {
            take_out(before);
            before->size += block->size;
            block = before;
        }
    }
    behind(block)->before = block->size;
    put_in(block);
}

/* a lua_Alloc */
void *lua_memory(void *unused, void *data, size_t old_size, size_t size) {
    (void)unused;
    (void)old_size;
    if (!size) {
        if (data) give_back(data);
        return 0;
    }
    if (!data) return size < ARENA ? get(size) : 0;
    uint32_t room = (((Block *)((uint8_t *)data - HEAD))->size & ~1u) - HEAD;
    if (size <= room && size * 2 > room) return data;
    void *moved = size < ARENA ? get(size) : 0;
    if (!moved) return size <= room ? data : 0;     /* making one smaller must not fail */
    memcpy(moved, data, size < room ? size : room);
    give_back(data);
    return moved;
}
uint32_t lua_memory_most(void) { return most; }

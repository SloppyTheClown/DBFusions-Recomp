/* For working on this mod: writes what both screens are made of at chosen moments.
 *   FUSIONS_SCREEN_DUMP=<file>        where to
 *   FUSIONS_SCREEN_DUMP_AT=<n,n,..>   at which pictures of the top screen, counted from the program's start (at most 32)
 *   FUSIONS_SCREEN_SKIP=<order>       leaves out the things with this order or of this class (hex): shows what draws what
 * Each block has the title menu's layouts with their panes, then the list of things drawn in its order. Without the variables it does nothing. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "overrides.h"

enum { MOST_PANES = 4000, MOST_DEPTH = 24, MOST_ITEMS = 20000 };
static uint32_t panes[MOST_PANES];
static unsigned pane_count;
static int deepest;                 /* panes further down aren't written */

static float number(Context *ctx, uint32_t at) {
    uint32_t bits = mem_read32(ctx, at);
    float value;
    memcpy(&value, &bits, sizeof value);
    return value;
}

static void name_of(Context *ctx, uint32_t pane, char name[28]) {
    unsigned k = 0;
    for (; k < 27; k++) {
        char c = (char)mem_read8(ctx, pane + 0x18 + k);
        if (c < 32 || c > 126) break;
        name[k] = c;
    }
    name[k] = 0;
}

static void write_pane(Context *ctx, FILE *file, uint32_t pane, int depth) {
    char name[28];
    if (pane_count >= MOST_PANES || depth > deepest) return;
    panes[pane_count++] = pane;
    name_of(ctx, pane, name);
    fprintf(file, "%*s%-24s %08X class %06X at %.1f %.1f size %.0f %.0f scale %.2f %.2f shown %02X alpha %.2f\n", depth * 2 + 2, "", name, pane,
        mem_read32(ctx, pane), number(ctx, pane + 0x68), number(ctx, pane + 0x6C), number(ctx, pane + 0x70), number(ctx, pane + 0x74),
        number(ctx, pane + 0x78), number(ctx, pane + 0x7C), mem_read8(ctx, pane + 0x170), number(ctx, pane + 0x18C));
    uint32_t node = mem_read32(ctx, pane + 8);
    for (int i = 0; node && i < 200; i++) {
        write_pane(ctx, file, node - 4, depth + 1);
        node = mem_read32(ctx, node - 4 + 0x0C);
    }
}

static void skip_items(Context *ctx, uint32_t list) {
    static const char *order;
    static int read;
    if (!read) order = getenv("FUSIONS_SCREEN_SKIP"), read = 1;
    if (!order || !*order) return;
    uint32_t skipped = (uint32_t)strtoul(order, 0, 16), node = mem_read32(ctx, list + 4);
    for (int i = 0; node && i < MOST_ITEMS; i++) {
        uint32_t item = node - 4;
        if (mem_read32(ctx, item + 0xC) == skipped || mem_read32(ctx, item) == skipped) mem_write32(ctx, item + 0xC, 1); /* a group that is never drawn */
        node = mem_read32(ctx, item + 8);
    }
}

/* one_screen.c calls this when the top screen is drawn; menu and dialogue (a conversation showing answers) may be 0 */
void fusions_screen_dump(Context *ctx, uint32_t list, uint32_t menu, uint32_t dialogue) {
    static int moments[32], count = -1, now;
    static const char *path;
    if (count < 0) {
        const char *at = getenv("FUSIONS_SCREEN_DUMP_AT");
        path = getenv("FUSIONS_SCREEN_DUMP");
        count = 0;
        while (path && at && *at && count < 32) {
            moments[count++] = (int)strtol(at, (char **)&at, 10);
            if (*at == ',') at++;
            else break;
        }
    }
    skip_items(ctx, list);
    if (!count) return;
    now++;
    int wanted = 0;
    for (int i = 0; i < count; i++) wanted |= moments[i] == now;
    if (!wanted) return;
    FILE *file = fopen(path, "a");
    if (!file) return;
    fprintf(file, "==== picture %d, menu %08X\n", now, menu);
    uint32_t depth = menu ? mem_read32(ctx, menu + 0x508) : 0;
    for (uint32_t i = 0; i < depth && i < 8; i++) {
        uint32_t page = mem_read32(ctx, menu + 0x448 + 0x18 * i);
        fprintf(file, "page %u: %08X class %08X at %08X\n", i, mem_read32(ctx, menu + 0x44C + 0x18 * i), page ? mem_read32(ctx, page) : 0, page);
    }
    pane_count = 0;
    deepest = MOST_DEPTH;
    for (int i = 0; menu && i < 16; i++) {
        uint32_t layout = mem_read32(ctx, menu + 0x1008 + 4 * i);
        if (!layout || !mem_read32(ctx, layout + 8)) continue;
        fprintf(file, "layout %d: %08X %08X flags %02X page %u order %08X\n", i, layout, mem_read32(ctx, layout + 0x10C), mem_read8(ctx, layout + 0x118),
            mem_read32(ctx, layout + 0x114), mem_read32(ctx, layout + 0x110));
        write_pane(ctx, file, mem_read32(ctx, layout + 8), 0);
    }
    /* a conversation keeps its layouts' roots somewhere in its 0x7000 bytes */
    for (uint32_t at = 0; dialogue && at < 0x7000; at += 4) {
        uint32_t root = mem_read32(ctx, dialogue + at);
        if (root & 3 || root < 0x30000000 || root > 0x38000000 - 0x400) continue;
        if (mem_read32(ctx, root) != 0x6DF0E0) root = mem_read32(ctx, root + 8); /* or of a layout */
        if (root & 3 || root < 0x30000000 || root > 0x38000000 - 0x400 || mem_read32(ctx, root) != 0x6DF0E0) continue;
        char name[28];
        name_of(ctx, root, name);
        if (strncmp(name, "root", 4)) continue;
        fprintf(file, "dialogue +%04X:\n", at);
        write_pane(ctx, file, root, 0);
    }
    /* the trees that the pictures are in: the field's map, a battle's display; of the top screen's only the upper panes */
    static uint32_t roots[64];
    unsigned root_count = 0;
    uint32_t next = mem_read32(ctx, list + 4);
    for (int i = 0; next && i < MOST_ITEMS; i++) {
        uint32_t item = next - 4, order = mem_read32(ctx, item + 0xC), root = mem_read32(ctx, item + 0x28), parent = 0;
        next = mem_read32(ctx, item + 8);
        if (mem_read32(ctx, item) != 0x6DF488 || (order >> 16 & 0xFF) != 0x60) continue;
        for (int up = 0; up < 24 && (parent = mem_read32(ctx, root + 4)) > 0x30000000 && parent < 0x38000000; up++) root = parent - 4;
        unsigned k = 0;
        while (k < root_count && roots[k] != root) k++;
        if (k < root_count || root_count == 64) continue;
        roots[root_count++] = root;
        fprintf(file, "tree with order %08X:\n", order);
        deepest = order < 0x01000000 ? 3 : MOST_DEPTH;
        write_pane(ctx, file, root, 0);
    }
    uint32_t node = mem_read32(ctx, list + 4), shown = mem_read32(ctx, list + 0x14);
    for (int i = 0; node && i < MOST_ITEMS; i++) {
        uint32_t item = node - 4, needs = mem_read32(ctx, item + 0x14), best = 0;
        char name[28] = "";
        for (unsigned k = 0; k < pane_count; k++)
            if (panes[k] <= item && panes[k] > best && item - panes[k] < 0x600) best = panes[k];
        if (best) name_of(ctx, best, name);
        /* a picture's draw, 0x5464DC, hands the rectangle at +0x3C on as what to draw inside of */
        char clip[80] = "";
        uint32_t rectangle = mem_read32(ctx, item) == 0x6DF488 ? mem_read32(ctx, item + 0x3C) : 0;
        if (rectangle) snprintf(clip, sizeof clip, " inside %.0f %.0f %.0f %.0f", number(ctx, rectangle), number(ctx, rectangle + 4), number(ctx, rectangle + 8), number(ctx, rectangle + 12));
        fprintf(file, "item %08X order %08X class %06X draw %06X needs %X of %X %s%s +%X%s\n", item, mem_read32(ctx, item + 0xC), mem_read32(ctx, item),
            mem_read32(ctx, mem_read32(ctx, item) + 8), needs, shown, (shown & needs) == needs ? "" : "(off) ", name, best ? item - best : 0, clip);
        node = mem_read32(ctx, item + 8);
    }
    fclose(file);
}

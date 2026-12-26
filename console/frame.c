/* The two places every update of the game goes through: where its buttons are read, and where a finished picture is shown. */
#include "console.h"
#include "overrides.h"
#include <stdio.h>

void fusions_version_set(const char *text);     /* mods/title_version */
float fusions_battle_flash(void);               /* mods/battle_camera */
extern const char console_version[];

uint32_t console_held;
uint32_t console_ticks(void) {
    register uint32_t low __asm__("r0");
    __asm__ volatile("svc 0x28" : "=r"(low) : : "r1", "r2", "r3", "r12", "cc", "memory");   /* GetSystemTick */
    return low;
}

/* 0x10A2D8, once an update in both of the game's loops (0x10477C and 0x105258): 0x113A54 has nn::hid read the buttons and the touch
 * screen, then 0x113774 takes the buttons over and 0x1134E4 the touch. Between these two they can still be changed. */
enum {
    PAD_STATUS = 0x54,              /* of 0x113774's object: nn::hid::CTR::PadStatus or 0: words held, pressed, released, then the stick */
    PAD_STATUS_SIZE = 16,
    TOUCH_OBJECT = 0x7724C0,        /* 0x1134E4's */
    TOUCH_STATUS = 0x58,            /* nn::hid::CTR::TouchPanelStatus or 0: halfwords x and y, byte touched */
    SELECT_ENABLED = 0x6FFB4E,      /* byte, read at 0x11C6F0: 0 (the game never sets it) has nn::hid turn SELECT into START */
    GATHER_START_AND_SELECT = 0x1528A4, /* (PadStatus): the function that does so */
};

RECOMP_OVERRIDE(0x00113774) {
    static uint32_t held_before;
    static int touched_before, hiding, started;
    uint32_t pad = mem_read32(ctx, ctx->r[0] + PAD_STATUS), touch = mem_read32(ctx, TOUCH_OBJECT + TOUCH_STATUS);
    if (!started) {
        started = 1;
        mem_write8(ctx, SELECT_ENABLED, 1);
    }
    static int told = -1;
    if (told != settings_test) {        /* known when the game opens its save */
        char version[40];
        told = settings_test;
        snprintf(version, sizeof version, "%s%s", console_version, told ? " TEST SAVE" : "");
        fusions_version_set(version);
    }
    settings_frame();
    join_frame();
    lua_frame();
    if (pad) {
        Input input = { .held = mem_read32(ctx, pad) };
        console_held = input.held;
        input.pressed = input.held & ~held_before;
        if (touch) {
            input.touched = mem_read8(ctx, touch + 4) != 0;
            input.x = mem_read16(ctx, touch);
            input.y = mem_read16(ctx, touch + 2);
            input.tapped = input.touched && !touched_before;
        }
        held_before = input.held;
        touched_before = input.touched;
        /* what was pressed in one of our menus stays hidden till it is let go, or the B that closes it would reach the game */
        int answer = menus_input(&input);
        if (answer) hiding = answer == MENU_HIDES;
        else if (!input.held && !input.touched) hiding = 0;
        if (hiding) {
            for (int i = 0; i < PAD_STATUS_SIZE; i += 4) mem_write32(ctx, pad + i, 0);
            if (touch) {
                mem_write32(ctx, touch, 0);
                mem_write8(ctx, touch + 4, 0);
            }
        } else ((void (*)(uint32_t))GATHER_START_AND_SELECT)(pad);  /* for the game SELECT stays a second START */
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x00113774));
}

/* (screen, picture, picture for the right eye, dots a line, GL format on the stack): shows it from the next refresh on */
enum { TOP_SCREEN = 0x400, WAIT_FOR_GPU = 0x12C0B8, WRITE_BACK = 0x1510C0 /* (start, size): GSP's FlushDataCache */ };

RECOMP_OVERRIDE(0x0010FD1C) {
    int top = ctx->r[0] == TOP_SCREEN;
    uint32_t start, size;
    if (ctx->r[1] && (top ? fusions_battle_flash() > 0 : menus_open())) {
        /* the GPU may still be copying the picture there; the game itself waits like this right after */
        ((void (*)(void))WAIT_FOR_GPU)();
        screen_begin(ctx->r[1], ctx->r[3], mem_read32(ctx, ctx->r[13]), top ? TOP_WIDTH : BOTTOM_WIDTH);
        if (top) screen_flash(fusions_battle_flash());
        else menus_draw();
        if ((size = screen_drawn(&start))) ((void (*)(uint32_t, uint32_t))WRITE_BACK)(start, size);
    }
    TAIL_CALL(RECOMP_ORIGINAL(0x0010FD1C));
}

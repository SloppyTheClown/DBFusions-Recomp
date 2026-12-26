/* The 3DS stand-in for the recompiler's overrides.h: the same mods/<name>/<name>.c compiled for the console itself (README.md).
 * There the game's memory is our memory, and its functions are called directly. */
#pragma once
#include <stddef.h>
#include <stdint.h>

/* runtime.S fills and empties this, the offsets are in both */
typedef struct Context {
    uint32_t r[16];     /* 0x00; r[13] = the game's sp when the hooked function was called */
    uint32_t thumb;     /* 0x40, unused: the game is ARM code only */
    uint32_t flags;     /* 0x44 */
    uint32_t fpscr;     /* 0x48 */
    uint32_t unused;    /* 0x4C */
    double d[8];        /* 0x50, the float registers a function may change */
} Context;
_Static_assert(sizeof(Context) == 0x90 && offsetof(Context, d) == 0x50, "runtime.S has these offsets");

#define mem_read8(c, at) (*(volatile uint8_t *)(at))
#define mem_read16(c, at) (*(volatile uint16_t *)(at))
#define mem_read32(c, at) (*(volatile uint32_t *)(at))
#define mem_write8(c, at, value) ((void)(*(volatile uint8_t *)(at) = (uint8_t)(value)))
#define mem_write16(c, at, value) ((void)(*(volatile uint16_t *)(at) = (uint16_t)(value)))
#define mem_write32(c, at, value) ((void)(*(volatile uint32_t *)(at) = (uint32_t)(value)))

/* An override returns where the game goes on. original_X(ctx) calls the game's function and comes back;
 * TAIL_CALL(original_X) leaves it to runtime.S to jump there with everything of ours off the stack. */
uint32_t console_call(Context *ctx, uint32_t function);
#define RECOMP_OVERRIDE(address) uint32_t override_##address(Context *ctx)
#define RECOMP_ORIGINAL(address) original_##address
#define TAIL_CALL(original) TAIL_CALL_(original)
#define TAIL_CALL_(original) return (uint32_t)original##_code
#define RETURN_TO(address) return (address)
static inline uint32_t recomp_call(Context *ctx) { return console_call(ctx, ctx->r[15]); }

#include "hooks.h" /* made by build_code.py: original_X and original_X_code of every hook */

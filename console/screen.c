/* Draws boxes and 8x8 letters right into the picture the game is about to show. The 3DS keeps pictures turned: column by column from the
 * left, each from the bottom up. */
#include "console.h"

static
#include "font8x8_basic.h" /* public domain, by Daniel Hepper */

static struct { uint8_t *picture; uint32_t line; int bytes, format, width, first, last; } screen;

/* the game passes GL's names on (0x10FD1C compares them) */
enum { GL_RGB8 = 0x8051, GL_RGB5_A1 = 0x8057, GL_RGBA8 = 0x8058, GL_RGB565 = 0x8D62 };

void screen_begin(uint32_t picture, uint32_t line, uint32_t format, int width) {
    screen.picture = (uint8_t *)picture;
    screen.format = (int)format;
    screen.bytes = format == GL_RGB8 ? 3 : format == GL_RGBA8 ? 4 : 2;
    screen.line = line * screen.bytes;
    screen.width = width;
    screen.first = width;
    screen.last = -1;
}

static void column(int x, int y, int height, uint32_t colour) {
    volatile uint8_t *at = screen.picture + (uint32_t)x * screen.line + (uint32_t)(SCREEN_HEIGHT - y - height) * screen.bytes;
    uint32_t r = colour >> 16 & 255, g = colour >> 8 & 255, b = colour & 255;
    if (screen.bytes == 2) {
        uint32_t dot = screen.format == GL_RGB565 ? r >> 3 << 11 | g >> 2 << 5 | b >> 3 : r >> 3 << 11 | g >> 3 << 6 | b >> 3 << 1 | 1;
        for (; height; height--, at += 2) *(volatile uint16_t *)at = (uint16_t)dot;
        return;
    }
    for (; height; height--) {
        if (screen.bytes == 4) *at++ = 255;
        *at++ = (uint8_t)b;
        *at++ = (uint8_t)g;
        *at++ = (uint8_t)r;
    }
}

void screen_box(int x, int y, int width, int height, uint32_t colour) {
    if (x < 0) width += x, x = 0;
    if (y < 0) height += y, y = 0;
    if (x + width > screen.width) width = screen.width - x;
    if (y + height > SCREEN_HEIGHT) height = SCREEN_HEIGHT - y;
    if (width <= 0 || height <= 0) return;
    if (x < screen.first) screen.first = x;
    if (x + width - 1 > screen.last) screen.last = x + width - 1;
    for (int i = 0; i < width; i++) column(x + i, y, height, colour);
}

void screen_blend(int x, int y, uint32_t colour, int opacity) {
    if (x < 0 || x >= screen.width || y < 0 || y >= SCREEN_HEIGHT || opacity <= 0) return;
    if (opacity < 255) {
        volatile uint8_t *at = screen.picture + (uint32_t)x * screen.line + (uint32_t)(SCREEN_HEIGHT - y - 1) * screen.bytes;
        uint32_t r, g, b;
        if (screen.bytes == 2) {
            uint32_t dot = *(volatile uint16_t *)at;
            r = dot >> 11 << 3;
            g = screen.format == GL_RGB565 ? (dot >> 5 & 63) << 2 : (dot >> 6 & 31) << 3;
            b = screen.format == GL_RGB565 ? (dot & 31) << 3 : (dot >> 1 & 31) << 3;
        } else {
            if (screen.bytes == 4) at++;
            b = at[0], g = at[1], r = at[2];
        }
        uint32_t left = 255 - (uint32_t)opacity, part = (uint32_t)opacity;
        colour = RGB((r * left + (colour >> 16 & 255) * part) / 255, (g * left + (colour >> 8 & 255) * part) / 255, (b * left + (colour & 255) * part) / 255);
    }
    screen_box(x, y, 1, 1, colour);
}

int screen_text(int x, int y, int scale, uint32_t colour, const char *text) {
    for (; *text; text++, x += LETTER * scale) {
        const char *rows = font8x8_basic[*text & 127];
        for (int i = 0; i < LETTER; i++)
            for (int j = 0; j < LETTER; j++) {
                int from = j;
                while (j < LETTER && rows[j] >> i & 1) j++;
                if (j > from) screen_box(x + i * scale, y + from * scale, scale, (j - from) * scale, colour);
            }
    }
    return x;
}

/* white over the whole picture; when it fades, over fewer and fewer of its columns: mixing would mean reading the picture, which is slow */
void screen_flash(float strength) {
    static const uint8_t order[8] = {0, 4, 2, 6, 1, 5, 3, 7};
    int most = (int)(strength * 8.0f + 0.5f);
    for (int x = 0; x < screen.width; x++) if (order[x & 7] < most) screen_box(x, 0, 1, SCREEN_HEIGHT, WHITE);
}

uint32_t screen_drawn(uint32_t *start) {
    if (screen.last < screen.first) return 0;
    *start = (uint32_t)screen.picture + (uint32_t)screen.first * screen.line;
    return (uint32_t)(screen.last - screen.first + 1) * screen.line;
}

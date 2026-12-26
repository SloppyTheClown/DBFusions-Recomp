// Boxes and text straight into the picture memory. font.h is made by make_font.py: coverage values of each letter, in two sizes.
#include "app.h"
#include "font.h"

static u8 *picture;
static int width_now;

void draw_open(gfxScreen_t screen)
{
	picture = gfxGetFramebuffer(screen, GFX_LEFT, NULL, NULL);
	width_now = screen == GFX_TOP ? 400 : 320;
}

// the picture memory is turned: columns from the left, each from the bottom up, blue green red
static u8 *pixel(int x, int y) { return picture + (x * 240 + 239 - y) * 3; }

void fill(int x, int y, int width, int height, u32 color)
{
	for (int i = x < 0 ? 0 : x; i < x + width && i < width_now; i++)
		for (int j = y < 0 ? 0 : y; j < y + height && j < 240; j++) {
			u8 *p = pixel(i, j);
			p[0] = color, p[1] = color >> 8, p[2] = color >> 16;
		}
}

static const Glyph *glyph(Size size, char letter)
{
	int number = (u8)letter - FONT_FIRST;
	return &fonts[size].glyphs[number >= 0 && number < FONT_COUNT ? number : '?' - FONT_FIRST];
}

int text_width(Size size, const char *words)
{
	int width = 0;
	while (*words) width += glyph(size, *words++)->advance;
	return width;
}

int text(int x, int y, Size size, u32 color, const char *words)
{
	for (; *words; words++) {
		const Glyph *g = glyph(size, *words);
		const u8 *cover = fonts[size].cover + g->offset;
		for (int j = 0; j < g->height; j++)
			for (int i = 0; i < g->width; i++) {
				int px = x + g->left + i, py = y + g->top + j, a = *cover++;
				if (!a || px < 0 || px >= width_now || py < 0 || py >= 240) continue;
				u8 *p = pixel(px, py);
				for (int c = 0; c < 3; c++) p[c] += ((int)(u8)(color >> 8 * c) - p[c]) * a / 255;
			}
		x += g->advance;
	}
	return x;
}

int paragraph(int x, int y, int width, Size size, u32 color, const char *words)
{
	char line[96];
	while (*words) {
		size_t fits = 0, at = 0;
		while (words[at] && at < sizeof line - 1) {   // word by word
			size_t end = at + 1;
			while (words[end] && words[end] != ' ' && end < sizeof line - 1) end++;
			memcpy(line, words, end);
			line[end] = 0;
			if (fits && text_width(size, line) > width) break;
			fits = at = end;
		}
		memcpy(line, words, fits);
		line[fits] = 0;
		text(x, y, size, color, line);
		y += fonts[size].line;
		words += fits;
		while (*words == ' ') words++;
	}
	return y;
}

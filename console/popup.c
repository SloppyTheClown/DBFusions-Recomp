/* Questions and notes that look like the game's own: a dark box with the red and orange corner, black answers, the chosen one red with a
 * star. The PC port draws the same (runtime/game_popup.rs), both take the measures from runtime/popup/popup_style.h.
 * The picture is kept column by column, so everything is drawn as upright strips, with soft ends where an edge is round. */
#include "console.h"
#include <string.h>
#include "../runtime/popup/popup_style.h"
#include "../runtime/popup/popup_letters.h"

enum { ALL = 255 };

/* a strip of one column between two heights that need not be whole dots */
static void strip(int x, float top, float bottom, uint32_t colour, int opacity) {
    if (top < 0) top = 0;
    if (bottom > SCREEN_HEIGHT) bottom = SCREEN_HEIGHT;
    if (bottom <= top) return;
    int first = (int)top + ((float)(int)top < top), last = (int)bottom;
    if (first > last) {
        screen_blend(x, last, colour, (int)((bottom - top) * opacity));
        return;
    }
    if (first > top) screen_blend(x, first - 1, colour, (int)((first - top) * opacity));
    if (bottom > last) screen_blend(x, last, colour, (int)((bottom - last) * opacity));
    if (opacity == ALL) screen_box(x, first, 1, last - first, colour);
    else for (int y = first; y < last; y++) screen_blend(x, y, colour, opacity);
}

/* how far the edge of a round corner is from the straight one, in the column that far from the side */
static float corner(int column, float round) {
    float from = round - ((float)column + 0.5f);
    return from <= 0 ? 0 : from >= round ? round : round - __builtin_sqrtf(round * round - from * from);
}

static void rounded(int x, int y, int width, int height, float round, uint32_t colour, int opacity) {
    for (int i = 0; i < width; i++) {
        float cut = corner(i < width - 1 - i ? i : width - 1 - i, round);
        strip(x + i, y + cut, y + height - cut, colour, opacity);
    }
}

/* the part of a circle that is inside the box */
static void circle(float x, float y, float radius, int box_top, int box_width, uint32_t colour) {
    for (int i = 0; i < box_width && i < x + radius; i++) {
        float across = (float)i + 0.5f - x, inside = radius * radius - across * across;
        if (inside <= 0) continue;
        float half = __builtin_sqrtf(inside), top = y - half;
        strip(i, top < box_top ? box_top : top, y + half, colour, ALL);
    }
}

/* a ring with a star in it */
static void star(int x, int y, uint32_t colour) {
    /* the star's upper and lower edges in each column from the middle on, for POPUP_STAR_SIZE 5 */
    static const float edges[5][2] = {{-4.1f, 2.0f}, {-1.9f, 2.6f}, {-1.55f, 3.4f}, {-1.55f, 1.2f}, {-1.5f, -0.6f}};
    float outer = POPUP_STAR_RING + 0.7f, inner = POPUP_STAR_RING - 0.6f;
    for (int i = -8; i < 8; i++) {
        float across = (float)i + 0.5f, out = outer * outer - across * across, in = inner * inner - across * across;
        if (out <= 0) continue;
        out = __builtin_sqrtf(out);
        if (in > 0) {
            in = __builtin_sqrtf(in);
            strip(x + i, y - out, y - in, colour, ALL);
            strip(x + i, y + in, y + out, colour, ALL);
        } else strip(x + i, y - out, y + out, colour, ALL);
        int column = i < 0 ? -1 - i : i;
        if (column < 5) strip(x + i, y + edges[column][0], y + edges[column][1], colour, ALL);
    }
}

static int letter_of(char letter) {
    return letter >= LETTERS_FIRST && letter <= LETTERS_LAST ? letter - LETTERS_FIRST : '?' - LETTERS_FIRST;
}

int popup_text_width(const char *text) {
    int width = 0;
    for (; *text && *text != '\n'; text++) width += letters[letter_of(*text)].step;
    return width;
}

/* a line of text, y is its upper edge */
static void letters_draw(int x, int y, const char *text, uint32_t colour) {
    for (; *text && *text != '\n'; text++) {
        int which = letter_of(*text), dot = letters[which].first;
        for (int i = 0; i < letters[which].width; i++)
            for (int j = LETTERS_HEIGHT - 1; j >= 0; j--, dot++) {
                int strength = letter_dots[dot >> 1] >> (dot & 1 ? 4 : 0) & 15;
                if (strength) screen_blend(x + i, y + j, colour, strength * 17);
            }
        x += letters[which].step;
    }
}

/* ---- where everything is, on the bottom screen ---- */
static int lines_of(const char *text) {
    int lines = 1;
    for (; *text; text++) lines += *text == '\n';
    return lines;
}
static int box_top(const char *text) {
    int height = lines_of(text) * POPUP_LINE_HEIGHT + 16;
    return SCREEN_HEIGHT - (height > POPUP_BOX_HEIGHT ? height : POPUP_BOX_HEIGHT);
}
enum { ANSWER_X = BOTTOM_WIDTH - POPUP_ANSWER_RIGHT - POPUP_ANSWER_WIDTH };
static int answer_top(const char *text, int yes) {
    return box_top(text) - POPUP_ANSWER_UP - POPUP_ANSWER_HEIGHT - (yes ? POPUP_ANSWER_STEP : 0);
}

int popup_touched(const char *text, int x, int y) {
    for (int yes = 0; yes < 2; yes++) {
        int top = answer_top(text, yes);
        if (x >= ANSWER_X && x < ANSWER_X + POPUP_ANSWER_WIDTH && y >= top && y < top + POPUP_ANSWER_HEIGHT) return yes ? POPUP_YES : POPUP_NO;
    }
    return POPUP_NOTHING;
}

static void answer(int y, const char *text, int chosen) {
    enum { X = ANSWER_X, WIDTH = POPUP_ANSWER_WIDTH, HEIGHT = POPUP_ANSWER_HEIGHT };
    if (chosen) {
        rounded(X - 4, y - 4, WIDTH + 8, HEIGHT + 8, 7, POPUP_CHOSEN_GLOW_COLOUR, 120);
        rounded(X - 3, y - 3, WIDTH + 6, HEIGHT + 6, 6, POPUP_CHOSEN_GLOW_COLOUR, ALL);
        rounded(X - 2, y - 2, WIDTH + 4, HEIGHT + 4, 5, POPUP_CHOSEN_EDGE_COLOUR, ALL);
    }
    rounded(X + 1, y + 1, WIDTH, HEIGHT, POPUP_ANSWER_ROUND, chosen ? POPUP_CHOSEN_SHADOW_COLOUR : POPUP_ANSWER_SHADOW_COLOUR, ALL);
    rounded(X, y, WIDTH, HEIGHT, POPUP_ANSWER_ROUND, chosen ? POPUP_CHOSEN_COLOUR : POPUP_ANSWER_COLOUR, ALL);
    letters_draw(X + POPUP_ANSWER_TEXT_X, y + (HEIGHT - LETTERS_HEIGHT) / 2, text, chosen ? POPUP_CHOSEN_TEXT_COLOUR : POPUP_ANSWER_TEXT_COLOUR);
    if (chosen) star(X + WIDTH - POPUP_STAR_X, y + HEIGHT / 2, POPUP_CHOSEN_TEXT_COLOUR);
}

void popup_question(const char *text, int yes) {
    int top = box_top(text), lines = lines_of(text), y = top + (SCREEN_HEIGHT - top - lines * POPUP_LINE_HEIGHT) / 2;
    /* all of the box covers what is behind it: mixing so many dots each time would take too long here */
    for (int x = 0; x < POPUP_BOX_WIDTH_BOTTOM; x++)
        strip(x, top + corner(POPUP_BOX_WIDTH_BOTTOM - 1 - x, POPUP_BOX_ROUND), SCREEN_HEIGHT, POPUP_BOX_COLOUR, ALL);
    circle(POPUP_DARK_X, SCREEN_HEIGHT - POPUP_DARK_UP, POPUP_DARK_RADIUS, top, POPUP_BOX_WIDTH_BOTTOM, POPUP_DARK_COLOUR);
    circle(POPUP_RED_X, SCREEN_HEIGHT - POPUP_RED_UP, POPUP_RED_RADIUS, top, POPUP_BOX_WIDTH_BOTTOM, POPUP_RED_COLOUR);
    circle(POPUP_ORANGE_X, SCREEN_HEIGHT - POPUP_ORANGE_UP, POPUP_ORANGE_RADIUS, top, POPUP_BOX_WIDTH_BOTTOM, POPUP_ORANGE_COLOUR);
    for (const char *line = text; line; line = strchr(line, '\n'), line = line ? line + 1 : 0, y += POPUP_LINE_HEIGHT) {
        static const signed char edge[4][2] = {{-1, 0}, {1, 0}, {0, -1}, {0, 1}};
        /* the letters on the red corner have a black edge, on the box it would not be seen */
        for (int i = 0; i < 4; i++) letters_draw(POPUP_TEXT_X + edge[i][0], y + edge[i][1], line, BLACK);
        letters_draw(POPUP_TEXT_X, y, line, POPUP_TEXT_COLOUR);
    }
    answer(answer_top(text, !yes), yes ? "No" : "Yes", 0);
    answer(answer_top(text, yes), yes ? "Yes" : "No", 1);
}

/* a line in the upper left corner */
void popup_note(const char *text) {
    int width = popup_text_width(text) + 14;
    if (width > BOTTOM_WIDTH - 6) width = BOTTOM_WIDTH - 6;
    rounded(3, 3, width, 20, POPUP_ANSWER_ROUND, POPUP_ANSWER_SHADOW_COLOUR, ALL);
    rounded(2, 2, width, 20, POPUP_ANSWER_ROUND, POPUP_ANSWER_COLOUR, ALL);
    letters_draw(9, 4, text, POPUP_ANSWER_TEXT_COLOUR);
}

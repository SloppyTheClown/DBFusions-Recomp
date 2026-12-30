/* How our own questions and notes look, in dots of the game's screens: like the game's, measured on 2026-12-28 in pictures of "Warp to this
 * point?" and of the Changing Room's "This will undo your current settings". One file for both ports, so they stay the same:
 * runtime/game_popup.rs (PC) reads it when it is built, console/popup.c (3DS) includes it. Only lines "#define NAME number" count. */
#pragma once

/* the text's box is at the lower edge, with a red and an orange circle cut off by the screen's corner */
#define POPUP_BOX_COLOUR 0x0A0C0A
#define POPUP_BOX_OPACITY 217           /* of 255 */
#define POPUP_BOX_ROUND 4
#define POPUP_BOX_WIDTH_TOP 236         /* on the top screen: the answers are beside it */
#define POPUP_BOX_WIDTH_BOTTOM 316      /* on the bottom one: they are above it */
#define POPUP_BOX_HEIGHT 50             /* with one or two lines, more make it higher */
#define POPUP_LINE_HEIGHT 17
#define POPUP_TEXT_X 20
#define POPUP_TEXT_SIZE 12
#define POPUP_TEXT_COLOUR 0xFFFFFF

/* the middles count from the left and up from the lower edge */
#define POPUP_ORANGE_COLOUR 0xFFB800
#define POPUP_ORANGE_X -20
#define POPUP_ORANGE_UP 28
#define POPUP_ORANGE_RADIUS 33
#define POPUP_RED_COLOUR 0xFF0000
#define POPUP_RED_X -35
#define POPUP_RED_UP 8
#define POPUP_RED_RADIUS 62
#define POPUP_DARK_COLOUR 0xAF0000
#define POPUP_DARK_X -21
#define POPUP_DARK_UP -1
#define POPUP_DARK_RADIUS 63

/* the answers, one below the other */
#define POPUP_ANSWER_WIDTH 143
#define POPUP_ANSWER_HEIGHT 25
#define POPUP_ANSWER_STEP 28
#define POPUP_ANSWER_ROUND 4
#define POPUP_ANSWER_RIGHT 5            /* from the screen's right edge */
#define POPUP_ANSWER_UP 6               /* the lowest one from the screen's lower edge or from the box */
#define POPUP_ANSWER_TEXT_X 9
#define POPUP_ANSWER_COLOUR 0x000000
#define POPUP_ANSWER_TEXT_COLOUR 0xEC7414
#define POPUP_ANSWER_SHADOW_COLOUR 0xFF0000
#define POPUP_CHOSEN_COLOUR 0xFF0000
#define POPUP_CHOSEN_TEXT_COLOUR 0xFFFFFF
#define POPUP_CHOSEN_SHADOW_COLOUR 0x000000
#define POPUP_CHOSEN_EDGE_COLOUR 0xFFFFFF
#define POPUP_CHOSEN_GLOW_COLOUR 0xFFC81E

/* the star in a ring at the right end of the chosen one */
#define POPUP_STAR_X 18                 /* its middle from the right end */
#define POPUP_STAR_RING 7
#define POPUP_STAR_SIZE 5

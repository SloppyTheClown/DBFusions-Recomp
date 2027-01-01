/* Parts of the port the console doesn't have: mods/one_screen, which other mods tell what is going on. */
#include "overrides.h"
/* mods/pose_options */
void fusions_pose_motion(Context *ctx);
void fusions_creation_character(Context *ctx, uint32_t character);

void fusions_one_screen_choices(Context *ctx, uint32_t dialogue) { (void)ctx; (void)dialogue; }
void fusions_one_screen_waits(Context *ctx) { (void)ctx; }
void fusions_one_screen_busy(void) {}
void fusions_one_screen_menu(Context *ctx, uint32_t menu) { (void)ctx; (void)menu; }
void fusions_title_first_menu(Context *ctx, uint32_t menu) { (void)ctx; (void)menu; }
void fusions_one_screen_character_list(Context *ctx, uint32_t list) { (void)ctx; (void)list; }
void fusions_one_screen_character_count(Context *ctx, uint32_t list, int count) { (void)ctx; (void)list; (void)count; }
int fusions_one_screen_character_list_differs(Context *ctx, uint32_t list) { (void)ctx; (void)list; return 0; }

int fusions_one_screen_text(Context *ctx, uint32_t *went_to) { (void)ctx; (void)went_to; return 0; }
int fusions_one_screen_text_is_set(Context *ctx) { (void)ctx; return 0; }

/* mods/character_pictures has these two on the PC; the pictures are ready made here, only the previews of mods/pose_options need them */
RECOMP_OVERRIDE(0x00537D8C) {
    fusions_creation_character(ctx, ctx->r[1]);
    TAIL_CALL(RECOMP_ORIGINAL(0x00537D8C));
}
RECOMP_OVERRIDE(0x0042EA28) {
    fusions_pose_motion(ctx);
    TAIL_CALL(RECOMP_ORIGINAL(0x0042EA28));
}

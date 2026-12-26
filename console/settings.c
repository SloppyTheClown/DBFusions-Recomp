/* What the player chose, in a small file on the SD card. */
#include "console.h"
#include "files.h"
#include <string.h>

void fusions_censored_set(int value);           /* mods/uncensored */
int fusions_censored_changed(void);

const struct feature features[FEATURE_COUNT] = {
    {"skip_cutscenes", "Skip cutscenes (START)"},
    {"skip_notifications", "Skip notifications (START)"},
    {"character_search", "Character search (SELECT)"},
    {"added_characters", "List added characters"},
    {"custom_colours", "Custom colors (SELECT)"},
    {"pose_options", "Poses in the Changing Room"},
    {"body_types", "More body types"},
    {"battle_speed", "Fast battles (hold START)"},
};
struct settings settings;
int settings_failed;
static struct settings saved;
static uint32_t off_now;                        /* what was off when the game started: a mod can't go away in the middle of a menu */
static int loaded;

int fusions_feature_off(const char *name) {
    for (int i = 0; i < FEATURE_COUNT; i++) if (off_now >> i & 1 && !strcmp(name, features[i].name)) return 1;
    return 0;
}

enum { SETTINGS_MAGIC = 0x31464244 /* "DBF1" */, FIRST_SIZE = 16 /* of version 0.2.0's file, the rest is 0 then */ };
static const char FILE_NAME[] = "/3ds/DBFusions_mods.bin";

/* test_save.c needs them before the first update */
int settings_load(void) {
    static struct settings read;
    if (loaded) return 1;
    if (!files_ready()) return 0;
    loaded = 1;
    if (file_read(FILE_NAME, &read, sizeof read) >= FIRST_SIZE && read.magic == SETTINGS_MAGIC) settings = read;
    settings.magic = SETTINGS_MAGIC;
    saved = settings;
    off_now = settings.off;
    return 1;
}

void settings_frame(void) {
    static int started;
    if (!started) {
        if (!settings_load()) return;
        started = 1;
        fusions_censored_set((int)settings.censored);
        return;
    }
    int censored = fusions_censored_changed();
    if (censored >= 0) settings.censored = (uint32_t)censored;
    if (memcmp(&saved, &settings, sizeof saved)) {
        saved = settings;                       /* one try for each change */
        settings_failed = !file_write(FILE_NAME, &saved, sizeof saved);
    }
}

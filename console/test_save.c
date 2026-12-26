/* A second save to try things with, and a log of what happened to the save.
 *
 * TEST SAVE: the game has its save in archive 4 of the file system. While the test save is on it gets the SD card's archive instead, and
 * every path in it is led to /3ds/DBFusions_test. The real save isn't written then, only read when the player wants a copy of it. The
 * game's functions that talk to the file system put their request into the thread's buffer and send it; the hooks here are on the
 * instruction before that (ldr r0, [r0], the connection), where the whole request can still be changed.
 *
 * LOG: /3ds/DBFusions_log.txt says for each start of the game what was saved, and whether the save found at the next start is that one. */
#include "console.h"
#include "files.h"
#include "overrides.h"
#include <stdio.h>
#include <string.h>

#define TEST_FOLDER "/3ds/DBFusions_test"
static const char *const SAVE_FILES[] = {"/system.jprm", "/network.jprm", "/character.jprm", "/game.jprm"};
enum { FILE_COUNT = 4 };
#define NOT_FORMATTED ((int)0xC8A04554) /* what the system says when a game has no save yet; the game makes one then */

int settings_test;                      /* on since this start */
static Archive save;                    /* the archive the game has open for its save */
static int save_open;
static uint8_t block[0x4000];

/* ---- the log ---- */
enum { LOG_SIZE = 0x2000 };
static void log_line(const char *line) {
    static char text[LOG_SIZE + 1];
    static int length = -1;
    int more = (int)strlen(line);
    if (length < 0) {
        length = file_read("/3ds/DBFusions_log.txt", text, LOG_SIZE);
        if (length < 0) length = 0;
    }
    while (length && length + more + 1 > LOG_SIZE) {    /* the oldest lines go */
        int gone = 0;
        while (gone < length && text[gone++] != '\n') {}
        for (int i = gone; i < length; i++) text[i - gone] = text[i];
        length -= gone;
    }
    memcpy(text + length, line, (size_t)more);
    length += more;
    text[length++] = '\n';
    file_write("/3ds/DBFusions_log.txt", text, (uint32_t)length);
}

/* a number for what is in the save, 0 when there is nothing */
static uint32_t save_sum(void) {
    uint32_t sum = 2166136261u, file;   /* FNV-1a, by words */
    int found = 0;
    for (int i = 0; i < FILE_COUNT; i++) {
        char path[64];
        snprintf(path, sizeof path, "%s%s", settings_test ? TEST_FOLDER : "", SAVE_FILES[i]);
        if (file_open(save, path, OPEN_READ, &file) < 0) continue;
        int got;
        for (uint32_t at = 0; (got = file_get(file, at, block, sizeof block)) > 0; at += sizeof block) {
            int last = got < (int)sizeof block;
            while (got & 3) block[got++] = 0;
            for (int j = 0; j < got; j += 4) sum = (sum ^ *(uint32_t *)(block + j)) * 16777619u;
            if (last) break;
        }
        file_close(file);
        found = 1;
    }
    return found ? sum | 1 : 0;
}
static void check_found(int result) {
    static int checked;
    char line[96];
    if (checked) return;
    checked = 1;
    settings.starts++;
    uint32_t wanted = settings.saved[settings_test], sum = result < 0 ? 0 : save_sum();
    const char *kind = settings_test ? "test save" : "save";
    if (result < 0) snprintf(line, sizeof line, "Start %d: no %s (%X)", (int)settings.starts, kind, (unsigned)result);
    else snprintf(line, sizeof line, "Start %d: %s %X found%s", (int)settings.starts, kind, (unsigned)sum,
                  !wanted ? "" : wanted == sum ? ", the one saved last" : ", NOT the one saved last");
    log_line(line);
    if (wanted && wanted != sum) {
        snprintf(line, sizeof line, "  saved last was %X", (unsigned)wanted);
        log_line(line);
        if (!settings_test) console_notice("This is not the save from last time!");
        settings.saved[settings_test] = sum;
    }
}
static void check_saved(int result) {
    char line[96];
    if (result < 0) {
        snprintf(line, sizeof line, "  SAVING FAILED (%X)", (unsigned)result);
        log_line(line);
        return;
    }
    uint32_t sum = save_sum();
    if (sum == settings.saved[settings_test]) return;   /* nothing new */
    snprintf(line, sizeof line, "  saved %X", (unsigned)sum);
    log_line(line);
    settings.saved[settings_test] = sum;
}

/* ---- the test save ---- */
static int copy_file(Archive from, Archive to, const char *name) {
    char path[64];
    uint32_t in, out, at = 0;
    snprintf(path, sizeof path, "%s%s", TEST_FOLDER, name);
    if (file_open(from, name, OPEN_READ, &in) < 0) return 0;
    int got = -1;
    if (file_open(to, path, OPEN_WRITE | OPEN_CREATE, &out) >= 0) {
        while ((got = file_get(in, at, block, sizeof block)) > 0) {
            if (file_put(out, at, block, (uint32_t)got) < 0) {
                got = -1;
                break;
            }
            at += (uint32_t)got;
            if (got < (int)sizeof block) break;
        }
        file_close(out);
    }
    file_close(in);
    return got >= 0 && at;
}
static void prepare_test(Archive card) {
    Archive real;
    if (settings.test_next != TEST_KEEP) {
        folder_delete(card, TEST_FOLDER);
        settings.saved[1] = 0;
    }
    if (settings.test_next == TEST_COPY) {
        int copied = 0;
        if (archive_open(ARCHIVE_SAVE, &real) >= 0) {   /* the real one is only read */
            folder_make(card, TEST_FOLDER);
            for (int i = 0; i < FILE_COUNT; i++) copied += copy_file(real, card, SAVE_FILES[i]);
            archive_close(real);
        }
        if (copied != FILE_COUNT) folder_delete(card, TEST_FOLDER);
        log_line(copied == FILE_COUNT ? "  the test save is a copy of the save" : "  COULD NOT COPY the save for the test save");
    }
    settings.test_next = TEST_KEEP;
}

RECOMP_OVERRIDE(0x00178CB0) {           /* OpenArchive */
    static int prepared;
    volatile uint32_t *words = fs_buffer();
    if (words[1] != ARCHIVE_SAVE) TAIL_CALL(RECOMP_ORIGINAL(0x00178CB0));
    files_session(mem_read32(ctx, ctx->r[0]));
    settings_load();                    /* from here on the buffer is ours, the request is made anew */
    if (!prepared) settings_test = settings.test_save != 0;
    int result = archive_open(settings_test ? ARCHIVE_SD : ARCHIVE_SAVE, &save);
    if (settings_test && result >= 0) {
        if (!prepared) prepare_test(save);
        if (!folder_there(save, TEST_FOLDER)) {
            archive_close(save);
            result = NOT_FORMATTED;
        }
    }
    prepared = 1;
    save_open = result >= 0;
    check_found(result);
    words[1] = (uint32_t)result;
    words[2] = save.low;
    words[3] = save.high;
    ctx->r[0] = 0;                      /* what the system call says */
    RETURN_TO(0x00178CB8);              /* behind it */
}
static int is_save(uint32_t low, uint32_t high) { return save_open && low == save.low && high == save.high; }

RECOMP_OVERRIDE(0x001ABEF8) {           /* FormatSaveData */
    enum { REQUEST = 12 };
    volatile uint32_t *words = fs_buffer();
    if (words[1] != ARCHIVE_SAVE) TAIL_CALL(RECOMP_ORIGINAL(0x001ABEF8));
    if (!settings_test) {
        uint32_t kept[REQUEST];
        for (int i = 0; i < REQUEST; i++) kept[i] = words[i];
        log_line("  the game makes a new save");
        for (int i = 0; i < REQUEST; i++) words[i] = kept[i];
        TAIL_CALL(RECOMP_ORIGINAL(0x001ABEF8));
    }
    Archive card;
    int result = archive_open(ARCHIVE_SD, &card);
    if (result >= 0) {
        folder_make(card, "/3ds");
        folder_delete(card, TEST_FOLDER);
        result = folder_make(card, TEST_FOLDER);
        archive_close(card);
    }
    log_line("  a new test save");
    words[1] = (uint32_t)result;
    ctx->r[0] = 0;
    RETURN_TO(0x001ABF00);
}
RECOMP_OVERRIDE(0x001ABEA0) {           /* ControlArchive: keeps for good what was written */
    volatile uint32_t *words = fs_buffer();
    if (!is_save(words[1], words[2])) TAIL_CALL(RECOMP_ORIGINAL(0x001ABEA0));
    int sent = 0, result = 0;           /* on the SD card there is nothing to do for it */
    if (!settings_test) {
        sent = fs_send(mem_read32(ctx, ctx->r[0]));
        result = (int)words[1];
    }
    check_saved(sent < 0 ? sent : result);
    words[1] = (uint32_t)result;
    ctx->r[0] = (uint32_t)sent;
    RETURN_TO(0x001ABEA8);
}
RECOMP_OVERRIDE(0x00178CEC) {           /* CloseArchive */
    volatile uint32_t *words = fs_buffer();
    if (is_save(words[1], words[2])) save_open = 0;
    TAIL_CALL(RECOMP_ORIGINAL(0x00178CEC));
}

/* puts our folder in front of the path of the request that is in the buffer; more than one thread can be here */
static void lead_away(int archive_at, int type_at, int path_at) {
    enum { PATHS = 8, LONGEST = 0x100 };
    static uint16_t paths[PATHS][LONGEST];
    static unsigned next;
    volatile uint32_t *words = fs_buffer();
    if (!settings_test || !is_save(words[archive_at], words[archive_at + 1])) return;
    uint32_t type = words[type_at], from = words[path_at + 1], length = 0;
    if (type != PATH_WIDE && type != PATH_ASCII) return;
    uint16_t *path = paths[__atomic_fetch_add(&next, 1, __ATOMIC_RELAXED) % PATHS];
    for (const char *letter = TEST_FOLDER; *letter; letter++) path[length++] = (uint8_t)*letter;
    for (int i = 0;; i++) {
        uint16_t letter = type == PATH_WIDE ? ((const uint16_t *)from)[i] : ((const uint8_t *)from)[i];
        if (!i && letter && letter != '/') path[length++] = '/';
        if (length == LONGEST - 1) letter = 0;
        path[length++] = letter;
        if (!letter) break;
    }
    words[type_at] = PATH_WIDE;
    words[type_at + 1] = length * 2;
    words[path_at] = length * 2 << 14 | 2;
    words[path_at + 1] = (uint32_t)path;
}
RECOMP_OVERRIDE(0x00178D58) {           /* OpenFile */
    lead_away(2, 4, 8);
    TAIL_CALL(RECOMP_ORIGINAL(0x00178D58));
}
RECOMP_OVERRIDE(0x002A6C90) {           /* CreateFile */
    lead_away(2, 4, 9);
    TAIL_CALL(RECOMP_ORIGINAL(0x002A6C90));
}
RECOMP_OVERRIDE(0x002A6CE0) {           /* DeleteFile */
    lead_away(2, 4, 6);
    TAIL_CALL(RECOMP_ORIGINAL(0x002A6CE0));
}
RECOMP_OVERRIDE(0x002A6D3C) {           /* OpenDirectory */
    lead_away(1, 3, 5);
    TAIL_CALL(RECOMP_ORIGINAL(0x002A6D3C));
}
RECOMP_OVERRIDE(0x002A6D98) {           /* CreateDirectory */
    lead_away(2, 4, 7);
    TAIL_CALL(RECOMP_ORIGINAL(0x002A6D98));
}
RECOMP_OVERRIDE(0x002A6DE8) {           /* DeleteDirectory */
    lead_away(2, 4, 6);
    TAIL_CALL(RECOMP_ORIGINAL(0x002A6DE8));
}

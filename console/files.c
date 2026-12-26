/* Files on the SD card. The game's own connection to the file system is used (its handle, our requests): it is made at the start and has
 * the right to use the SD card. Requests as on 3dbrew, "Filesystem services" and "FSFile". */
#include "console.h"
#include "files.h"
#include <string.h>

enum { FS_USER = 0x6FEF4C /* handle of fs:USER, 0x11BBE8 gets it */ };
static const char NOTHING[4];
static uint32_t early_session;      /* the handle test_save.c saw in use, in case the game doesn't have it in its place yet */

void files_session(uint32_t session) { early_session = session; }
uint32_t files_ready(void) {
    uint32_t session = *(volatile uint32_t *)FS_USER;
    return session ? session : early_session;
}

/* each thread's place for requests */
volatile uint32_t *fs_buffer(void) {
    uint32_t local;
    __asm__("mrc p15, 0, %0, c13, c0, 3" : "=r"(local));
    return (uint32_t *)(local + 0x80);
}
int fs_send(uint32_t handle) {
    register uint32_t r0 __asm__("r0") = handle;
    __asm__ volatile("svc 0x32" : "+r"(r0) : : "r1", "r2", "r3", "r12", "cc", "memory");
    return (int)r0;
}
static int request(uint32_t handle) {
    int sent = fs_send(handle);
    return sent < 0 ? sent : (int)fs_buffer()[1];
}
static void close_handle(uint32_t handle) {
    register uint32_t r0 __asm__("r0") = handle;
    __asm__ volatile("svc 0x23" : "+r"(r0) : : "r1", "r2", "r3", "r12", "cc", "memory");
}

int archive_open(uint32_t id, Archive *archive) {
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x080C00C2;      /* OpenArchive */
    words[1] = id;
    words[2] = PATH_EMPTY;
    words[3] = 1;
    words[4] = 1 << 14 | 2;
    words[5] = (uint32_t)NOTHING;
    int result = request(files_ready());
    archive->low = words[2];
    archive->high = words[3];
    return result;
}
void archive_close(Archive archive) {
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x080E0080;      /* CloseArchive */
    words[1] = archive.low;
    words[2] = archive.high;
    request(files_ready());
}

/* the first words of the requests that have a file or folder, and its path */
static volatile uint32_t *about(uint32_t header, Archive archive, const char *path, int path_at) {
    volatile uint32_t *words = fs_buffer();
    uint32_t size = strlen(path) + 1;
    words[0] = header;
    words[1] = 0;
    words[2] = archive.low;
    words[3] = archive.high;
    words[4] = PATH_ASCII;
    words[5] = size;
    words[path_at] = size << 14 | 2;
    words[path_at + 1] = (uint32_t)path;
    return words;
}
int folder_make(Archive archive, const char *path) {    /* an error when it is there already */
    about(0x08090182, archive, path, 7)[6] = 0;
    return request(files_ready());
}
int folder_delete(Archive archive, const char *path) {  /* with everything in it */
    about(0x08070142, archive, path, 6);
    return request(files_ready());
}
int folder_there(Archive archive, const char *path) {
    volatile uint32_t *words = fs_buffer();
    uint32_t size = strlen(path) + 1;
    words[0] = 0x080B0102;      /* OpenDirectory */
    words[1] = archive.low;
    words[2] = archive.high;
    words[3] = PATH_ASCII;
    words[4] = size;
    words[5] = size << 14 | 2;
    words[6] = (uint32_t)path;
    if (request(files_ready()) < 0) return 0;
    uint32_t folder = words[3];
    words[0] = 0x08020000;      /* Close */
    request(folder);
    close_handle(folder);
    return 1;
}

int file_open(Archive archive, const char *path, uint32_t flags, uint32_t *file) {
    volatile uint32_t *words = about(0x080201C2, archive, path, 8);
    words[6] = flags;
    words[7] = 0;
    int result = request(files_ready());
    *file = words[3];
    return result;
}
void file_close(uint32_t file) {
    fs_buffer()[0] = 0x08080000;
    request(file);
    close_handle(file);
}
int file_get(uint32_t file, uint32_t at, void *to, uint32_t size) {     /* how much was read, below 0 an error */
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x080200C2;      /* Read */
    words[1] = at;
    words[2] = 0;
    words[3] = size;
    words[4] = size << 4 | 0xC;
    words[5] = (uint32_t)to;
    int result = request(file);
    return result < 0 ? result : (int)words[2];
}
int file_put(uint32_t file, uint32_t at, const void *from, uint32_t size) {
    enum { FLUSH = 0x10001 };
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x08030102;      /* Write */
    words[1] = at;
    words[2] = 0;
    words[3] = size;
    words[4] = FLUSH;
    words[5] = size << 4 | 0xA;
    words[6] = (uint32_t)from;
    return request(file);
}
static int file_cut(uint32_t file, uint32_t size) {
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x08050080;      /* SetSize */
    words[1] = size;
    words[2] = 0;
    return request(file);
}

/* a whole file of the SD card: how much was read, below 0 when there is none */
int file_read(const char *path, void *to, uint32_t size) {
    Archive card;
    uint32_t file;
    if (!files_ready() || archive_open(ARCHIVE_SD, &card) < 0) return -1;
    int got = file_open(card, path, OPEN_READ, &file);
    if (got >= 0) {
        got = file_get(file, 0, to, size);
        file_close(file);
    }
    archive_close(card);
    return got;
}
int file_write(const char *path, const void *from, uint32_t size) {     /* 1: it worked */
    Archive card;
    uint32_t file;
    if (!files_ready() || archive_open(ARCHIVE_SD, &card) < 0) return 0;
    int good = file_open(card, path, OPEN_WRITE | OPEN_CREATE, &file);
    if (good < 0) {
        folder_make(card, "/3ds");
        good = file_open(card, path, OPEN_WRITE | OPEN_CREATE, &file);
    }
    if (good >= 0) {
        good = file_put(file, 0, from, size);
        if (good >= 0) good = file_cut(file, size);
        file_close(file);
    }
    archive_close(card);
    return good >= 0;
}

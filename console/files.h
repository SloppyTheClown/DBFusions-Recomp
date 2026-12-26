/* files.c, for the parts of the console build that need more than file_read and file_write of console.h */
#pragma once
#include <stdint.h>

enum { ARCHIVE_SAVE = 4, ARCHIVE_SD = 9, PATH_EMPTY = 1, PATH_ASCII = 3, PATH_WIDE = 4, OPEN_READ = 1, OPEN_WRITE = 2, OPEN_CREATE = 4 };
typedef struct { uint32_t low, high; } Archive;

void files_session(uint32_t session);
uint32_t files_ready(void);             /* the connection, 0 before the game made it */
volatile uint32_t *fs_buffer(void);
int fs_send(uint32_t handle);
int archive_open(uint32_t id, Archive *archive);
void archive_close(Archive archive);
int folder_make(Archive archive, const char *path);
int folder_delete(Archive archive, const char *path);
int folder_there(Archive archive, const char *path);
int file_open(Archive archive, const char *path, uint32_t flags, uint32_t *file);
void file_close(uint32_t file);
int file_get(uint32_t file, uint32_t at, void *to, uint32_t size);
int file_put(uint32_t file, uint32_t at, const void *from, uint32_t size);

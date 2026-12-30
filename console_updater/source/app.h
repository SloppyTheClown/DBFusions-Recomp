// DBFusions Updater: takes the console build of the port over the local network, installs it and starts the game.
// Two threads: main.c draws and reads the buttons, net.c talks to the PC and installs. They share `app` below.
#pragma once
#include <3ds.h>
#include <stdbool.h>
#include <string.h>

#ifndef APP_VERSION
#define APP_VERSION "test"
#endif

// this program itself (app.rsf: UniqueId 0xDBF05), and the largest .cia of it that is taken
#define SELF_TITLE 0x000400000DBF0500ULL
#define SELF_LARGEST (16 << 20)

// US version: the installed game (or cartridge) and its update, the only title this program ever writes
#define GAME_TITLE 0x00040000001AA900ULL
#define UPDATE_TITLE 0x0004000E001AA900ULL

#define FOLDER "/3ds/DBFusionsUpdater"

#define SHA_SIZE 32
#define ID_SIZE 16
#define NAME_SIZE 64
#define MAX_CHUNK 0x40000           // 256 KB, the PC cuts no larger (loader/console_sync.rs)
#define MAX_CHUNKS 8192
#define BLOCK 0x40000               // what the SD card is read and written in, see store.c

typedef struct {
	u32 state[8], used;
	u64 length;
	u8 block[64];
} Sha;
void sha_start(Sha *sha);
void sha_add(Sha *sha, const void *data, size_t length);
void sha_end(Sha *sha, u8 out[SHA_SIZE]);
void sha256(const void *data, size_t length, u8 out[SHA_SIZE]);
typedef struct { Sha inner; u8 outer_key[64]; } Hmac;
void hmac_start(Hmac *hmac, const u8 key[SHA_SIZE]);
void hmac_add(Hmac *hmac, const void *data, size_t length);
void hmac_end(Hmac *hmac, u8 out[SHA_SIZE]);
bool same_bytes(const u8 *a, const u8 *b, size_t length);   // takes the same time wherever they differ

typedef struct { u32 length; u8 sha[SHA_SIZE]; } __attribute__((packed)) Chunk;   // as in the OFFER message
typedef struct {
	char name[NAME_SIZE];
	u64 size;
	u32 count;
	Chunk chunks[MAX_CHUNKS];
} __attribute__((packed)) Table;     // as in the OFFER message and in the .tbl files
size_t table_size(const Table *table);
bool table_ok(const Table *table, size_t size);
void table_id(const Table *table, u8 id[SHA_SIZE]);

// ---- store.c: SD card and installing. All give an error text, or NULL when it worked
typedef struct {
	u32 magic;
	u8 device[ID_SIZE];
	u8 installed[SHA_SIZE];          // build id, zeros: none
	char installed_name[NAME_SIZE];
	u64 installed_size;              // as the system reports it: another update installed since then has another size
	u32 pending;                     // cache.cia is complete and has to be installed
} State;
extern State state;
void random_bytes(u8 *out, size_t length);
const char *problem(const char *what, Result code);   // the text with the system's error number
bool load(const char *path, void *data, u32 most, u32 *length);
const char *save(const char *path, const void *data, u32 length);   // there always is a whole file, the old or the new one
const char *store_open(void);
const char *state_save(void);
bool update_present(void);           // the installed update is the one in `state`
bool game_place(FS_MediaType *place);
const u8 *pair_find(const u8 id[ID_SIZE]);
const char *pair_add(const u8 id[ID_SIZE], const u8 key[SHA_SIZE]);
void pairs_forget(void);
bool cache_table(Table *table);
bool part_table(Table *table);
const char *part_start(const Table *table, bool resume, Handle *file);
const char *open_cache(Handle *file);
void cache_drop(void);
const char *read_at(Handle file, u64 at, void *data, u32 length);
const char *write_at(Handle file, u64 at, const void *data, u32 length);
void blocks_forget(void);            // before the first of these for a file. One file is read and one written at a time
const char *read_ahead(Handle file, u64 at, void *data, u32 length);
const char *write_behind_start(Handle file, u64 at);
const char *write_behind(Handle file, const void *data, u32 length);
const char *write_behind_end(Handle file);
const char *part_finish(Handle file);   // part becomes cache, `pending` is set
const char *install_cache(void (*progress)(u64 done, u64 total));
// a newer version of this program: written to the card as it arrives, then checked and installed over itself
u16 self_version(void);              // the installed one's title version, 0: not installed
const char *self_start(u32 size, Handle *file);
void self_drop(Handle file);         // closes and deletes what arrived
const char *self_install(Handle file, u32 size, const u8 sha[SHA_SIZE], void (*progress)(u64 done, u64 total));

// ---- save.c: copies of the game's save in saves/<date and time> of the program's folder. The save itself is only ever read
#define MOST_SAVE_FILES 32
#define MOST_KEPT 100
typedef struct { char name[NAME_SIZE]; u32 size; u8 sha[SHA_SIZE]; } SaveFile;
typedef struct {
	char folder[24];                 // of the copy, empty: the game has no save
	bool same;                       // the newest copy was of this save already
	u32 count;
	SaveFile files[MOST_SAVE_FILES];
} Backup;
void saves_open(FS_Archive card);
void saves_keep(u8 count);           // how many copies stay from now on
const char *save_backup(Backup *backup);
const char *save_read(const Backup *backup, u32 file, u32 at, void *data, u32 length);

// ---- what the two threads share
typedef enum { WAIT_WIFI, WAIT_PC, ASKING, RECEIVING, INSTALLING, ASKING_SELF, PREPARING, CHECKING, BACKING_UP, ASKING_SAVE } Phase;
typedef struct {
	LightLock lock;
	Phase phase;
	char address[24], pc[33], build[NAME_SIZE], message[160];
	bool failed;                     // the message is an error
	u64 done, total, sent;           // sent: bytes that came from the PC, the rest was here already
	u32 code;                        // the four digits while asking
	int answer;                      // 1 yes, -1 no
	bool install_again;              // Y was pressed
	bool back_up;                    // SELECT was pressed
	bool have_cache;
	u32 changes;                     // goes up with every change, main.c draws again
	volatile bool quit, woke;
	volatile bool restart;           // this program was updated: it ends and starts again
} App;
extern App app;
void say(bool failed, const char *format, ...) __attribute__((format(printf, 2, 3)));
void set_phase(Phase phase, u64 done, u64 total);

void net_thread(void *);

// ---- draw.c
typedef enum { SMALL, LARGE } Size;
void draw_open(gfxScreen_t screen);
void fill(int x, int y, int width, int height, u32 color);
int text(int x, int y, Size size, u32 color, const char *words);        // gives the x behind it
int text_width(Size size, const char *words);
int paragraph(int x, int y, int width, Size size, u32 color, const char *words);   // gives the y below it

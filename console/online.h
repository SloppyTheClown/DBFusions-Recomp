/* online.c is the way to the relay, wireless.c the game's local wireless over it */
#pragma once
#include <stdint.h>

enum { NODE_SIZE = 0x28, NETWORK_SIZE = 0x108, MAX_NODES = 16, MOST_FRAME = 0x400 /* a beacon */, MOST_DATA = 0x5C6 /* one piece of the game's */ };

/* kernel calls, online.c */
int kernel_event(uint32_t *event);                      /* one that resets itself */
void kernel_signal(uint32_t event);
int kernel_wait(uint32_t handle, int64_t nanoseconds);  /* 0: it came; below 0 nanoseconds: forever */
void kernel_sleep(int64_t nanoseconds);
uint32_t kernel_copy(uint32_t handle);                  /* another handle of the same thing, for the game to close */
void kernel_close(uint32_t handle);
uint64_t kernel_ticks(void);
enum { TICKS_A_MILLISECOND = 268112 };                  /* SYSCLOCK_ARM11 is 268111856 Hz, libctru os.h */

/* online.c */
int online_start(void);                                 /* the thread and its handles; 1 when there */
void online_lock(void);
void online_unlock(void);
void online_want(int wanted);                           /* a room is wanted, or no longer */
int online_in_room(const uint8_t **mac);
/* shared.c: what of our mods the other one in the room lacks. The first four are for online.c's thread, while locked */
enum { SHARED_MOST = 256 /* differences, with more of them nothing is shared */, SHARED_OWN_MOST = 128 /* build_code.py stops above it */ };
void shared_begin(void);                                /* the other one's list comes, in pieces */
void shared_take(const uint8_t *bytes, uint32_t size);
void shared_end(void);
void shared_forget(void);                               /* nobody else is there */
uint32_t shared_changes(void);                          /* another number after each comparison */
int shared_differs(void);
int shared_different(int index, uint32_t *kind, uint32_t *id, uint32_t *other);  /* 0: there are no more */
#ifdef ONLINE_TRACE
void online_trace(const char *what, uint32_t a, uint32_t b);
#else
#define online_trace(what, a, b) ((void)(a), (void)(b))
#endif
/* one message to another player or to all of them (mac 0), while locked: begin, put..., end */
void online_begin(const uint8_t *mac);
void put_bytes(const void *bytes, uint32_t size);
void put_byte(uint8_t value);
void put_number(uint32_t value);
void put_block(const void *bytes, uint32_t size);       /* with its size before it */
int online_end(void);                                   /* 0: it could not be sent */

/* what came, read piece by piece; bad: it ended too early */
typedef struct { const uint8_t *at, *end; int bad; } Reader;
uint32_t take_number(Reader *from);
const uint8_t *take_bytes(Reader *from, uint32_t size);     /* never 0; zeroes when there is not that much */
const uint8_t *take_block(Reader *from, uint32_t *size);

/* wireless.c, called by the thread while locked */
void wireless_take(const uint8_t *from, Reader *message);
void wireless_tick(void);
void wireless_members(const uint8_t *here, int count);  /* who is in the room now, Mac by Mac */
void wireless_lost(void);                               /* the room is gone */

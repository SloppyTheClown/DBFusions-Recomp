/* The way to the relay (relay/ of this repo), so that the console plays with the PC port and other consoles over the internet.
 *
 * What is said is the port's own: relay/src/wire.rs in postcard's format (a number is 7 bits a byte, lowest first; text and lists have
 * their length before them; an enum is its place in the list), each message one WebSocket message.
 * The connection is a plain one, ws:// and not wss://: the console's own encryption is too old for today's servers. Nothing secret is
 * sent, only the game's battle and trade data.
 *
 * A thread of ours has the connection and nobody else touches it. The game's calls (wireless.c) leave messages for it and read what it
 * kept, under one lock. Requests to the system as in libctru 2.7.1: services/soc/, services/ac.c, srv.c. */
#include "console.h"
#include "files.h"
#include "online.h"
#include <stdio.h>
#include <string.h>

extern const char online_relay[];                       /* build_code.py: host:port */
extern const uint32_t shared_own[][6], shared_own_count;/* build_code.py: what our mods add, see shared.c */
enum { ROOM_VERSION = 3, RELAY_VERSION = 1 };           /* wire.rs */
static const char RELAY_FILE[] = "/3ds/DBFusions_online.txt";   /* another host:port in its first line */

/* ---- the kernel ---- */
#define REGISTERS(a, b, c, d, e) \
    register uint32_t r0 __asm__("r0") = (uint32_t)(a), r1 __asm__("r1") = (uint32_t)(b), r2 __asm__("r2") = (uint32_t)(c), \
        r3 __asm__("r3") = (uint32_t)(d), r4 __asm__("r4") = (uint32_t)(e)
#define KERNEL_CALL(number) \
    __asm__ volatile("svc " #number : "+r"(r0), "+r"(r1), "+r"(r2), "+r"(r3), "+r"(r4) : : "r5", "r12", "cc", "memory")

int kernel_event(uint32_t *event) {
    REGISTERS(0, 0 /* one shot */, 0, 0, 0);
    KERNEL_CALL(0x17);
    *event = r1;
    return (int)r0;
}
void kernel_signal(uint32_t event) {
    REGISTERS(event, 0, 0, 0, 0);
    KERNEL_CALL(0x18);
}
int kernel_wait(uint32_t handle, int64_t nanoseconds) {
    REGISTERS(handle, 0, (uint64_t)nanoseconds, (uint64_t)nanoseconds >> 32, 0);
    KERNEL_CALL(0x24);                          /* WaitSynchronization1 */
    return (int)r0;                             /* a timeout is no error to the kernel, but it isn't 0 */
}
void kernel_sleep(int64_t nanoseconds) {
    REGISTERS((uint64_t)nanoseconds, (uint64_t)nanoseconds >> 32, 0, 0, 0);
    KERNEL_CALL(0x0A);
}
uint32_t kernel_copy(uint32_t handle) {
    REGISTERS(0, handle, 0, 0, 0);
    KERNEL_CALL(0x27);                          /* DuplicateHandle */
    return (int)r0 < 0 ? 0 : r1;
}
void kernel_close(uint32_t handle) {
    REGISTERS(handle, 0, 0, 0, 0);
    KERNEL_CALL(0x23);
}
uint64_t kernel_ticks(void) {
    REGISTERS(0, 0, 0, 0, 0);
    KERNEL_CALL(0x28);
    return (uint64_t)r1 << 32 | r0;
}
static int create_mutex(uint32_t *mutex) {
    REGISTERS(0, 0, 0, 0, 0);
    KERNEL_CALL(0x13);
    *mutex = r1;
    return (int)r0;
}
static void release_mutex(uint32_t mutex) {
    REGISTERS(mutex, 0, 0, 0, 0);
    KERNEL_CALL(0x14);
}
static int create_thread(void (*entry)(void), uint32_t *stack_top, int priority) {
    enum { THE_GAMES = -2 };                    /* processor */
    REGISTERS(priority, entry, 0, stack_top, THE_GAMES);
    KERNEL_CALL(0x08);
    return (int)r0;
}
/* new memory for the sockets: only a program's heap can be shared with the system, and our pages count as the program itself */
static uint32_t heap_pages(uint32_t size) {
    enum { HEAP = 0x08000000, HEAP_END = 0x0E000000, FREE = 0, ALLOCATE = 3, READ_WRITE = 3 };
    for (uint32_t at = HEAP; at < HEAP_END;) {
        uint32_t start, length, state;
        {
            REGISTERS(0, 0, at, 0, 0);
            KERNEL_CALL(0x02);                  /* QueryMemory: start, size, permission, state */
            if ((int)r0 < 0 || !r2) return 0;
            start = r1;
            length = r2;
            state = r4;
        }
        uint32_t from = start < at ? at : start, end = start + length;
        if (state == FREE && end - from >= size) {
            REGISTERS(ALLOCATE, from, 0, size, READ_WRITE);
            KERNEL_CALL(0x01);                  /* ControlMemory */
            return (int)r0 < 0 ? 0 : r1;
        }
        at = end;
    }
    return 0;
}
static int create_block(uint32_t *block, uint32_t memory, uint32_t size) {
    enum { NONE = 0, READ_WRITE = 3 };
    REGISTERS(READ_WRITE /* for the service */, memory, size, NONE /* for us */, 0);
    KERNEL_CALL(0x1E);                          /* CreateMemoryBlock */
    *block = r1;
    return (int)r0;
}

/* ---- tests ---- */
#ifdef ONLINE_TRACE     /* build_code.py --trace: into an emulator's log */
void online_trace(const char *what, uint32_t a, uint32_t b) {
    char line[96];
    int size = snprintf(line, sizeof line, "online: %s %X %X", what, (unsigned)a, (unsigned)b);
    register char *text __asm__("r0") = line;
    register int length __asm__("r1") = size;
    __asm__ volatile("svc 0x3D" : "+r"(text), "+r"(length) : : "r2", "r3", "r12", "cc", "memory");    /* OutputDebugString */
    kernel_close(0xBAD);                        /* Azahar writes its log out at an error only */
}
#endif

/* ---- the lock ---- */
static uint32_t lock_handle, wake;
void online_lock(void) { kernel_wait(lock_handle, -1); }
void online_unlock(void) { release_mutex(lock_handle); }

/* ---- the system's services ---- */
enum { THIS_PROCESS = 0x20, STATIC_BUFFERS = 0x40 /* words behind the request: where answers with bytes go */ };
#define BYTES(size, number) ((uint32_t)(size) << 14 | (number) << 10 | 2)
static uint32_t sockets, connection_service;

static int ask(uint32_t service) {
    uint32_t asked = fs_buffer()[0];
    int sent = fs_send(service);
    if (asked != 0x00080102 && asked != 0x000A0106)     /* not every piece of data */
        online_trace("asked", asked, sent < 0 ? (uint32_t)sent : fs_buffer()[1]);
    return sent < 0 ? sent : (int)fs_buffer()[1];
}
static uint32_t service_find(const char *name) {
    static const char port_name[] = "srv:";
    static uint32_t directory;
    volatile uint32_t *words = fs_buffer();
    if (!directory) {
        REGISTERS(0, port_name, 0, 0, 0);
        KERNEL_CALL(0x2D);                      /* ConnectToPort */
        if ((int)r0 < 0) return 0;
        directory = r1;
        words[0] = 0x00010002;                  /* RegisterClient */
        words[1] = THIS_PROCESS;
        if (ask(directory) < 0) return 0;
    }
    uint32_t padded[2] = {0}, length = strlen(name);
    memcpy(padded, name, length);
    words[0] = 0x00050100;                      /* GetServiceHandle */
    words[1] = padded[0];
    words[2] = padded[1];
    words[3] = length;
    words[4] = 0;
    return ask(directory) < 0 ? 0 : words[3];
}

/* asks for the internet connection the console has settings for; it stays while this program runs */
static uint32_t wifi(void) {
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x000D0000;                      /* GetWifiStatus, 0: not connected */
    return ask(connection_service) < 0 ? 0 : words[2];
}
static int wifi_connect(void) {
    enum { CONFIG_SIZE = 0x200 };
    static uint8_t config[CONFIG_SIZE] __attribute__((aligned(4)));
    static uint32_t done;
    volatile uint32_t *words = fs_buffer();
    if (!connection_service && !(connection_service = service_find("ac:u"))) return 0;
    if (wifi()) return 1;
    if (!done && kernel_event(&done) < 0) return 0;
    words[0] = 0x00010000;                      /* CreateDefaultConfig */
    words[STATIC_BUFFERS] = BYTES(CONFIG_SIZE, 0);
    words[STATIC_BUFFERS + 1] = (uint32_t)config;
    if (ask(connection_service) < 0) return 0;
    words[0] = 0x00040006;                      /* ConnectAsync */
    words[1] = THIS_PROCESS;
    words[3] = 0;
    words[4] = done;
    words[5] = BYTES(CONFIG_SIZE, 1);
    words[6] = (uint32_t)config;
    if (ask(connection_service) >= 0) kernel_wait(done, 15000000000ll);
    return wifi() != 0;
}

/* ---- sockets ---- */
enum { SOCKET_MEMORY = 0x40000 /* build_code.py leaves this much more free */, PIECE = 0x1000 /* the calls used here take less than 0x2000 */ };
static int sockets_start(void) {
    static uint32_t memory, block;
    volatile uint32_t *words = fs_buffer();
    if (sockets) return 1;
    if (!memory && !(memory = heap_pages(SOCKET_MEMORY))) return 0;
    if (!block && create_block(&block, memory, SOCKET_MEMORY) < 0) {
        block = 0;
        return 0;
    }
    uint32_t service = service_find("soc:U");
    if (!service) return 0;
    words[0] = 0x00010044;                      /* InitializeSockets */
    words[1] = SOCKET_MEMORY;
    words[2] = THIS_PROCESS;
    words[4] = 0;
    words[5] = block;
    if (ask(service) < 0) {
        kernel_close(service);
        return 0;
    }
    sockets = service;
    return 1;
}
/* what the call gave, below 0 the console's error number */
static int socket_result(void) {
    int result = ask(sockets);
    return result < 0 ? result : (int)fs_buffer()[2];
}
enum { ERROR_AGAIN = -6 };                      /* soc_common.c's table */
static int socket_open(void) {
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x000200C2;
    words[1] = 2;                               /* AF_INET */
    words[2] = 1;                               /* SOCK_STREAM */
    words[3] = 0;
    words[4] = THIS_PROCESS;
    return socket_result();
}
static int socket_connect(int which, const uint8_t *address, uint32_t port) {
    uint8_t to[8] __attribute__((aligned(4))) = {8, 2 /* AF_INET */, (uint8_t)(port >> 8), (uint8_t)port, address[0], address[1], address[2], address[3]};
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x00060084;
    words[1] = (uint32_t)which;
    words[2] = sizeof to;
    words[3] = THIS_PROCESS;
    words[5] = BYTES(sizeof to, 0);
    words[6] = (uint32_t)to;
    return socket_result();
}
static int socket_no_waiting(int which) {
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x001300C2;                      /* fcntl */
    words[1] = (uint32_t)which;
    words[2] = 4;                               /* F_SETFL */
    words[3] = 4;                               /* O_NONBLOCK as the console has it, soc_fcntl.c */
    words[4] = THIS_PROCESS;
    return socket_result();
}
static int socket_send(int which, const void *bytes, uint32_t size) {
    static uint8_t nobody[4] __attribute__((aligned(4)));
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x000A0106;                      /* sendto */
    words[1] = (uint32_t)which;
    words[2] = size;
    words[3] = 0;
    words[4] = 0;
    words[5] = THIS_PROCESS;
    words[7] = BYTES(size, 2);
    words[8] = (uint32_t)bytes;
    words[9] = BYTES(0, 1);
    words[10] = (uint32_t)nobody;
    return socket_result();
}
static int socket_receive(int which, void *bytes, uint32_t size) {
    static uint8_t nobody[0x1C] __attribute__((aligned(4)));
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x00080102;                      /* recvfrom */
    words[1] = (uint32_t)which;
    words[2] = size;
    words[3] = 0;
    words[4] = 0;
    words[5] = THIS_PROCESS;
    words[STATIC_BUFFERS] = BYTES(size, 0);
    words[STATIC_BUFFERS + 1] = (uint32_t)bytes;
    words[STATIC_BUFFERS + 2] = BYTES(0, 0);
    words[STATIC_BUFFERS + 3] = (uint32_t)nobody;
    return socket_result();
}
static void socket_close(int which) {
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x000B0042;
    words[1] = (uint32_t)which;
    words[2] = THIS_PROCESS;
    ask(sockets);
}
static int address_of(const char *host, uint8_t *address) {
    enum { ANSWER_SIZE = 0x1A88, COUNT = 4, FIRST = 0x1908 };   /* soc_gethostbyname.c */
    static uint8_t answer[ANSWER_SIZE] __attribute__((aligned(4)));
    uint32_t parts[4] = {0}, dots = 0, length = strlen(host) + 1;
    const char *at = host;
    for (; (*at >= '0' && *at <= '9') || *at == '.'; at++) {    /* 192.168.1.2 needs nobody to look it up */
        if (*at == '.') dots++;
        else if (dots < 4) parts[dots] = parts[dots] * 10 + (uint32_t)(*at - '0');
    }
    if (!*at && dots == 3) {
        for (int i = 0; i < 4; i++) address[i] = (uint8_t)parts[i];
        return 1;
    }
    volatile uint32_t *words = fs_buffer();
    words[0] = 0x000D0082;                      /* gethostbyname */
    words[1] = length;
    words[2] = ANSWER_SIZE;
    words[3] = BYTES(length, 3);
    words[4] = (uint32_t)host;
    words[STATIC_BUFFERS] = BYTES(ANSWER_SIZE, 0);
    words[STATIC_BUFFERS + 1] = (uint32_t)answer;
    if (socket_result() < 0 || !*(uint32_t *)(answer + COUNT)) return 0;
    memcpy(address, answer + FIRST, 4);
    return 1;
}

/* ---- messages out ---- */
enum { MOST_MESSAGE = 0x800, HEAD = 8 /* of a WebSocket message as long as ours: 2 bytes, 2 of length, 4 of mask */, OUT_SIZE = 0x8000 };
typedef struct { uint32_t size; int too_long; uint8_t bytes[HEAD + MOST_MESSAGE]; } Builder;
static Builder message, body;                   /* body: what goes into a Packet, which has its length in front */
static uint8_t body_for[6];
static uint8_t out[OUT_SIZE];                   /* whole messages that wait for the thread */
static uint32_t out_from, out_to;

static void add(Builder *to, const void *bytes, uint32_t size) {
    if (to->size + size > sizeof to->bytes) {
        to->too_long = 1;
        return;
    }
    memcpy(to->bytes + to->size, bytes, size);
    to->size += size;
}
static void add_number(Builder *to, uint32_t value) {
    uint8_t bytes[5];
    uint32_t count = 0;
    for (; value >= 0x80; value >>= 7) bytes[count++] = (uint8_t)(value | 0x80);
    bytes[count++] = (uint8_t)value;
    add(to, bytes, count);
}
static void add_text(Builder *to, const char *text) {
    uint32_t length = strlen(text);
    add_number(to, length);
    add(to, text, length);
}
static void message_begin(void) {
    message.size = HEAD;
    message.too_long = 0;
}
/* RFC 6455: what a client sends is masked, so that nothing on the way takes it for something else */
enum { BINARY = 2, CLOSE = 8, PING = 9, PONG = 10 };
static int message_end(int kind) {
    static uint32_t mask;
    uint32_t size = message.size - HEAD, head = size < 126 ? HEAD - 2 : HEAD;
    uint8_t *at = message.bytes + HEAD - head;
    if (message.too_long) return 0;
    mask = mask * 1664525u + 1013904223u + (uint32_t)kernel_ticks();
    at[0] = (uint8_t)(0x80 | kind);
    if (size < 126) at[1] = (uint8_t)(0x80 | size);
    else {
        at[1] = 0x80 | 126;
        at[2] = (uint8_t)(size >> 8);
        at[3] = (uint8_t)size;
    }
    for (uint32_t i = 0; i < 4; i++) at[head - 4 + i] = (uint8_t)(mask >> i * 8);
    for (uint32_t i = 0; i < size; i++) at[head + i] ^= (uint8_t)(mask >> i % 4 * 8);
    size += head;
    if (out_to + size > OUT_SIZE) {
        for (uint32_t i = out_from; i < out_to; i++) out[i - out_from] = out[i];
        out_to -= out_from;
        out_from = 0;
        if (out_to + size > OUT_SIZE) return 0;
    }
    memcpy(out + out_to, at, size);
    out_to += size;
    return 1;
}

/* wire.rs */
enum { TO_HELLO, TO_PLAYING, TO_PACKET, TO_CONTENT };
enum { FROM_WELCOME, FROM_REFUSED, FROM_MEMBERS, FROM_PACKET, FROM_CONTENT };
enum { WANT_MATCH };
enum { ANSWER_ROOM, ANSWER_PASSES, ANSWER_REFUSED };

static int in_room;
static uint8_t own_mac[6];
int online_in_room(const uint8_t **mac) {
    if (mac) *mac = own_mac;
    return in_room;
}
void online_begin(const uint8_t *mac) {
    body.size = 0;
    body.too_long = 0;
    if (mac) memcpy(body_for, mac, sizeof body_for);
    else memset(body_for, 0xFF, sizeof body_for);
}
void put_bytes(const void *bytes, uint32_t size) { add(&body, bytes, size); }
void put_byte(uint8_t value) { add(&body, &value, 1); }
void put_number(uint32_t value) { add_number(&body, value); }
void put_block(const void *bytes, uint32_t size) {
    add_number(&body, size);
    add(&body, bytes, size);
}
int online_end(void) {
    if (!in_room || body.too_long) return 0;
    message_begin();
    add_number(&message, TO_PACKET);
    add(&message, body_for, sizeof body_for);
    add_number(&message, body.size);
    add(&message, body.bytes, body.size);
    int kept = message_end(BINARY);
    kernel_signal(wake);
    return kept;
}

/* ---- messages in ---- */
uint32_t take_number(Reader *from) {
    uint32_t value = 0;
    for (int shift = 0; shift < 35 && from->at < from->end; shift += 7) {
        uint8_t byte = *from->at++;
        value |= (uint32_t)(byte & 0x7F) << shift;
        if (!(byte & 0x80)) return value;
    }
    from->bad = 1;
    return 0;
}
const uint8_t *take_bytes(Reader *from, uint32_t size) {
    static const uint8_t zeroes[NODE_SIZE];     /* the most anyone asks for without looking at bad: a Mac or a number */
    if (from->bad || (uint32_t)(from->end - from->at) < size) {
        from->bad = 1;
        return zeroes;
    }
    const uint8_t *bytes = from->at;
    from->at += size;
    return bytes;
}
const uint8_t *take_block(Reader *from, uint32_t *size) {
    *size = take_number(from);
    const uint8_t *bytes = take_bytes(from, *size);
    if (from->bad) *size = 0;
    return bytes;
}

static enum { ASKED, GREETED, INSIDE, REFUSED } step;
static char problem[40];
static void refused(Reader *from) {
    uint32_t size;
    const uint8_t *why = take_block(from, &size);
    if (size > sizeof problem - 1) size = sizeof problem - 1;
    memcpy(problem, why, size);
    problem[size] = 0;
    step = REFUSED;
}
static void message_came(Reader *from) {
    uint32_t kind = take_number(from), size;
    if (step == ASKED) {
        if (kind != ANSWER_ROOM) {
            refused(from);
            return;
        }
        message_begin();
        add_number(&message, TO_HELLO);
        add_number(&message, ROOM_VERSION);
        add_text(&message, "3DS");              /* the name in the room, the game shows the main character's */
        add_text(&message, "");
        message_end(BINARY);
        step = GREETED;
    } else if (step == GREETED) {
        if (kind != FROM_WELCOME) {
            refused(from);
            return;
        }
        memcpy(own_mac, take_bytes(from, sizeof own_mac), sizeof own_mac);
        message_begin();
        add_number(&message, TO_PLAYING);
        add_text(&message, "Dragon Ball Fusions");
        message_end(BINARY);
        /* What our mods add, also when it is nothing: who says nothing is taken for one who has the same as the others */
        online_begin(0);
        put_number(shared_own_count);
        for (uint32_t i = 0; i < shared_own_count; i++) for (int j = 0; j < 6; j++) put_number(shared_own[i][j]);
        message_begin();
        add_number(&message, TO_CONTENT);
        add_number(&message, body.size);
        add(&message, body.bytes, body.size);
        message_end(BINARY);
        step = INSIDE;
        in_room = 1;
        console_notice("Online: connected");
    } else if (kind == FROM_MEMBERS) {
        enum { MOST_MEMBERS = 16 };             /* a room of the relay has two */
        static uint8_t here[MOST_MEMBERS * 6];
        uint32_t count = take_number(from);
        if (count > MOST_MEMBERS) return;
        for (uint32_t i = 0; i < count; i++) {  /* name, Mac, game */
            take_block(from, &size);
            memcpy(here + i * 6, take_bytes(from, 6), 6);
            take_block(from, &size);
        }
        if (!from->bad) wireless_members(here, (int)count);
        if (count < 2) shared_forget();
    } else if (kind == FROM_PACKET) {
        uint8_t mac[6];
        memcpy(mac, take_bytes(from, sizeof mac), sizeof mac);
        const uint8_t *bytes = take_block(from, &size);
        Reader inner = {bytes, bytes + size, 0};
        if (!from->bad) wireless_take(mac, &inner);
    }
}

/* the relay's WebSocket messages out of what came. Another player's list of mods can be longer than `in` and goes on to shared.c as it
 * comes; anything else that is too long is left out */
enum { IN_SIZE = 0x1800 };
static uint8_t in[IN_SIZE];
static uint32_t in_size, skipping, list_left;
static int messages_read(void) {                /* 0: the relay ends the connection */
    uint32_t at = 0;
    for (;;) {
        uint32_t gone = in_size - at < skipping ? in_size - at : skipping;
        skipping -= gone;
        at += gone;
        if (list_left) {
            uint32_t piece = in_size - at < list_left ? in_size - at : list_left;
            shared_take(in + at, piece);
            at += piece;
            list_left -= piece;
            if (list_left) break;
            shared_end();
        }
        uint32_t there = in_size - at, head = 2;
        if (there < head) break;
        uint32_t kind = in[at] & 15, size = in[at + 1] & 0x7F;
        if (size >= 126) {
            uint32_t length_bytes = size == 126 ? 2 : 8;
            head += length_bytes;
            if (there < head) break;
            size = 0;
            for (uint32_t i = 0; i < length_bytes; i++) size = size << 8 | in[at + 2 + i];
            if (size > 0x100000) return 0;      /* the relay sends 64 KB at most, and head + size has to fit in 32 bits */
        }
        if (kind == BINARY && size && step == INSIDE) {
            if (there == head) break;
            if (in[at + head] == FROM_CONTENT) {
                shared_begin();
                at += head;
                list_left = size;
                continue;
            }
        }
        if (head + size > IN_SIZE) {
            skipping = head + size;
            continue;
        }
        if (there < head + size) break;
        Reader from = {in + at + head, in + at + head + size, 0};
        if (kind == CLOSE) return 0;
        if (kind == PING) {
            message_begin();
            add(&message, from.at, size);
            message_end(PONG);
        } else if (kind == BINARY) message_came(&from);
        at += head + size;
    }
    for (uint32_t i = at; i < in_size; i++) in[i - at] = in[i];
    in_size -= at;
    return 1;
}

/* ---- the connection ---- */
static volatile int wanted;
static char host[80];
static uint32_t port;
static void relay_read(void) {
    static char text[96];
    int size = file_read(RELAY_FILE, text, sizeof text - 1);
    text[size > 0 ? size : 0] = 0;
    text[strcspn(text, "\r\n ")] = 0;
    const char *chosen = *text ? text : online_relay;
    uint32_t length = strcspn(chosen, ":");
    if (length > sizeof host - 1) length = sizeof host - 1;
    memcpy(host, chosen, length);
    host[length] = 0;
    port = 0;
    for (const char *at = chosen + length; *at; at++) if (*at >= '0' && *at <= '9') port = port * 10 + (uint32_t)(*at - '0');
    if (!port) port = 80;
}
static int send_all(int which, const uint8_t *bytes, uint32_t size) {
    enum { TRIES = 2000 };                      /* 2 ms each: the line may be stuck for 4 s */
    for (int tries = 0; size && tries < TRIES;) {
        int sent = socket_send(which, bytes, size < PIECE ? size : PIECE);
        if (sent > 0) {
            bytes += sent;
            size -= (uint32_t)sent;
            tries = 0;
        } else if (sent == ERROR_AGAIN) {
            tries++;
            kernel_sleep(2000000);
        } else return 0;
    }
    return !size;
}
static void ask_for_match(void) {
    /* online.rs, game_key: the game and its version, not the port's. This build is always the American v2.2.0 */
    static const char game[] = "00040000001AA900-2.2.0";
    message_begin();
    add_number(&message, RELAY_VERSION);
    add_text(&message, game);
    add_number(&message, WANT_MATCH);
    message_end(BINARY);
}
/* from the open connection on, until it ends or nobody wants it any more; gives what went wrong */
static const char *talk(int which) {
    enum { ANSWER_WITHIN = 8000, SILENT = 60000 };  /* ms; the relay pings when it has nothing to say */
    static uint8_t going[PIECE];
    int answered = 0;
    uint64_t heard = kernel_ticks();
    in_size = skipping = list_left = 0;
    step = ASKED;
    while (wanted) {
        while (in_size < IN_SIZE) {
            uint32_t left = IN_SIZE - in_size;
            int got = socket_receive(which, in + in_size, left < PIECE ? left : PIECE);
            if (got == ERROR_AGAIN) break;
            if (got <= 0) return "the connection broke";
            in_size += (uint32_t)got;
            heard = kernel_ticks();
            if (!answered) {
                uint32_t end = 0;
                while (end + 4 <= in_size && memcmp(in + end, "\r\n\r\n", 4)) end++;
                if (end + 4 > in_size) continue;
                if (memcmp(in, "HTTP/1.1 101", 12)) return "the server refuses";
                answered = 1;
                in_size -= end + 4;
                for (uint32_t i = 0; i < in_size; i++) in[i] = in[i + end + 4];
                online_lock();
                out_from = out_to = 0;
                ask_for_match();
                online_unlock();
            }
            online_lock();
            int goes_on = messages_read();
            online_unlock();
            if (step == REFUSED) return problem;
            if (!goes_on) return "the server ended it";
        }
        online_lock();
        if (step == INSIDE) wireless_tick();
        uint32_t size = !answered ? 0 : out_to - out_from < PIECE ? out_to - out_from : PIECE;
        memcpy(going, out + out_from, size);
        out_from += size;
        int more = out_from < out_to;
        online_unlock();
        if (size && !send_all(which, going, size)) return "the connection broke";
        if (kernel_ticks() - heard > (uint64_t)(step == INSIDE ? SILENT : ANSWER_WITHIN) * TICKS_A_MILLISECOND) return "the server is silent";
        if (!more) kernel_wait(wake, 3000000);  /* the game wakes us when it sends; what comes in waits 3 ms at most */
    }
    return 0;
}
static const char NO_INTERNET[] = "no internet connection";
static const char *stay(void) {
    static char text[256];
    uint8_t address[4];
    if (!wifi_connect()) return NO_INTERNET;
    if (!sockets_start()) return "no sockets";
    if (!address_of(host, address)) return "the server is not found";
    int which = socket_open();
    if (which < 0) return "no socket";
    const char *why = "the server is not reached";
    if (socket_connect(which, address, port) >= 0 && socket_no_waiting(which) >= 0) {
        /* the key is any 16 bytes, it proves nothing to anyone (RFC 6455, 1.3) */
        int length = snprintf(text, sizeof text, "GET /fusions HTTP/1.1\r\nHost: %s\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            "Sec-WebSocket-Key: REJGdXNpb25zM0RTb25saQ==\r\nSec-WebSocket-Version: 13\r\n\r\n", host);
        if (send_all(which, (const uint8_t *)text, (uint32_t)length)) why = talk(which);
    }
    socket_close(which);
    return why;
}

static void thread_main(void) {
    relay_read();       /* here and not in online_start: reading a file needs the buffer the game's request is in */
    for (;;) {
        if (!wanted) {
            kernel_wait(wake, -1);
            continue;
        }
        online_trace("begins", 0, 0);
        const char *why = stay();
        online_trace(why ? why : "left", 0, 0);
        online_lock();
        if (in_room) {
            in_room = 0;
            shared_forget();
            wireless_lost();
        }
        online_unlock();
        if (!why) continue;
        char line[64];
        /* without the internet the switch in our menu leaves "Local Multiplayer" to the console's own wireless */
        if (!strcmp(why, NO_INTERNET)) snprintf(line, sizeof line, "%s", "No internet. L + R + SELECT: settings");
        else snprintf(line, sizeof line, "Online: %s", why);
        console_notice(line);
        for (int i = 0; i < 50 && wanted; i++) kernel_sleep(100000000);     /* again after 5 s */
    }
}

int online_start(void) {
    enum { STACK_WORDS = 0x1000, PRIORITY = 0x28 /* above the game's main thread, 0x30: there is only a moment's work each time */ };
    static uint32_t stack[STACK_WORDS] __attribute__((aligned(8)));
    static int state;
    if (!state) {
        state = create_mutex(&lock_handle) >= 0 && kernel_event(&wake) >= 0 && create_thread(thread_main, stack + STACK_WORDS, PRIORITY) >= 0 ? 1 : -1;
    }
    return state > 0;
}
void online_want(int now) {
    wanted = now;
    kernel_signal(wake);
}

/* The game's local wireless over the relay (online.c): "Local Multiplayer" finds players anywhere.
 *
 * The game talks to the system's service nwm::UDS in about twenty small functions, each of which writes a request and sends it. With
 * "Play online" on, none is sent: the hooks are on the instruction before (ldr r0, [r0], the connection), the request is answered here,
 * and the game goes on behind the svc with our answer in the same place.
 *
 * The answers and what consoles say to each other are those of the PC port: services/uds.rs in the Zakuro it is built from. A change
 * there of `Wireless` or of what an answer holds belongs here too. The PC port's players can't tell a console from another PC. */
#include "console.h"
#include "files.h"
#include "online.h"
#include "overrides.h"
#include <string.h>

/* GetConnectionStatus: what the console is, and why that changed last */
enum { NOT_CONNECTED = 3, HOST = 6, CONNECTING = 7, CLIENT = 9, SPECTATOR = 10 };
enum { ESTABLISHED = 1, LOST = 4 };
enum { BROADCAST_NODE = 0xFFFF, HOST_NODE = 1, DEFAULT_CHANNEL = 11 };
/* NetworkInfo */
enum { NET_HOST = 0, NET_CHANNEL = 6, NET_OUI = 0xC, NET_ATTRIBUTES = 0x16, NET_ID = 0x18, NET_NODES = 0x1C, NET_MOST_NODES = 0x1D,
       NET_HASH = 0x2B, NET_DATA_SIZE = 0x3F, NET_DATA = 0x40, MOST_NET_DATA = 0xC8 };
enum { MOST_PASSPHRASE = 0xFF, NODE_ID = 0x20 /* in a NodeInfo */ };

/* results: module 68 is UDS */
#define RESULT(level, summary, description) ((uint32_t)(level) << 27 | (summary) << 21 | 68 << 10 | (description))
enum { STATUS = 25, USAGE = 28, OUT_OF_RESOURCE = 3, INVALID_STATE = 5, WRONG_ARGUMENT = 8, CANCELED = 9 };
#define NOT_AUTHORIZED RESULT(STATUS, INVALID_STATE, 1002)
#define WRONG_STATUS RESULT(STATUS, INVALID_STATE, 490)
#define TOO_LARGE RESULT(USAGE, WRONG_ARGUMENT, 1001)
#define TIMEOUT RESULT(STATUS, CANCELED, 1022)

/* what goes between consoles, `Wireless` in uds.rs. Those after DATA are Download Play's, which this game doesn't have */
enum { BEACON, JOIN, WELCOME, REFUSED, PEERS, LEAVE, DATA };

typedef struct { uint16_t id; uint8_t mac[6]; uint8_t node[NODE_SIZE]; } Peer;
typedef struct { uint32_t status, reason; uint16_t own, changed, nodes[MAX_NODES]; uint8_t total, most; uint16_t mask; } Status;
_Static_assert(sizeof(Status) == 0x30, "as the game reads it");

static int ours;                        /* since the game's Initialize: this service, not the system's */
static uint32_t status_event;
static uint8_t own_node[NODE_SIZE];
static Status status;
static uint8_t network[NETWORK_SIZE], passphrase[MOST_PASSPHRASE], host[6];
static uint32_t passphrase_size;
static int have_network;
static Peer peers[MAX_NODES];
static int peer_count;
static uint64_t next_beacon, unused_since;
static struct { int waits, spectator, joined; uint32_t event; } joining;

enum { MOST_BINDS = 16, MOST_BEACONS = 4 /* a match has two players */ };
static struct bind { uint32_t id, event; uint8_t channel; uint16_t from; } binds[MOST_BINDS];
static struct { uint8_t mac[6], channel; uint32_t size; uint8_t frame[MOST_FRAME]; } beacons[MOST_BEACONS];
static int beacon_count;

/* the data that came, for all binds: each piece with its bind in front, oldest first */
enum { DATA_SIZE = 0xC000 };
typedef struct { uint32_t bind; uint16_t from, size; } Piece;
static uint8_t data[DATA_SIZE] __attribute__((aligned(4)));
static uint32_t data_size;

static uint32_t network_id(void) { return (uint32_t)network[NET_ID] << 24 | network[NET_ID + 1] << 16 | network[NET_ID + 2] << 8 | network[NET_ID + 3]; }
static int connected(void) { return have_network && (status.status == HOST || status.status == CLIENT || status.status == SPECTATOR); }
static int same_mac(const uint8_t *a, const uint8_t *b) { return !memcmp(a, b, 6); }

/* ---- the data that waits ---- */
static uint32_t piece_length(const Piece *piece) { return sizeof(Piece) + ((piece->size + 3u) & ~3u); }
static void data_remove(uint32_t at) {
    uint32_t next = at + piece_length((Piece *)(data + at));
    for (uint32_t i = next; i < data_size; i += 4) *(uint32_t *)(data + at + i - next) = *(uint32_t *)(data + i);
    data_size -= next - at;
}
static Piece *data_find(uint32_t bind, uint32_t *at) {
    for (*at = 0; *at < data_size; *at += piece_length((Piece *)(data + *at))) {
        Piece *piece = (Piece *)(data + *at);
        if (piece->bind == bind) return piece;
    }
    return 0;
}
static void data_forget(uint32_t bind) {
    uint32_t at;
    while (data_find(bind, &at)) data_remove(at);
}
static void data_keep(uint32_t bind, uint16_t from, const uint8_t *bytes, uint32_t size) {
    Piece piece = {bind, from, (uint16_t)size};
    while (data_size + piece_length(&piece) > DATA_SIZE) {  /* a game that stopped taking them */
        online_trace("DROPPED old data", data_size, size);
        data_remove(0);
    }
    memcpy(data + data_size, &piece, sizeof piece);
    memcpy(data + data_size + sizeof piece, bytes, size);
    data_size += piece_length(&piece);
}

/* ---- the network ---- */
/* the nodes as the status lists them, and what changed */
static void status_peers(void) {
    uint16_t before = status.mask;
    memset(status.nodes, 0, sizeof status.nodes);
    status.mask = 0;
    status.total = 0;
    for (int i = 0; i < peer_count; i++) {
        uint32_t id = peers[i].id;
        if (id < 1 || id > MAX_NODES || status.mask >> (id - 1) & 1) continue;
        status.nodes[id - 1] = (uint16_t)id;
        status.mask |= (uint16_t)(1 << (id - 1));
        status.total++;
    }
    status.changed |= before ^ status.mask;
}
static void status_new(uint32_t what, uint32_t reason, uint32_t own, uint32_t most) {
    memset(&status, 0, sizeof status);
    status.status = what;
    status.reason = reason;
    status.own = (uint16_t)own;
    status.most = (uint8_t)most;
}
static void join_ends(int joined) {
    if (!joining.waits) return;
    joining.waits = 0;
    joining.joined = joined;
    kernel_signal(joining.event);
}
/* out of the network, and the game is told */
static void end(uint32_t reason) {
    uint32_t was = status.status;
    join_ends(0);
    peer_count = 0;
    data_size = 0;
    passphrase_size = 0;
    memset(host, 0, sizeof host);
    status_new(NOT_CONNECTED, reason, status.own, 0);
    if (was != NOT_CONNECTED) kernel_signal(status_event);
}
static void say(const uint8_t *mac, uint32_t kind) {
    online_begin(mac);
    put_number(kind);
    online_end();
}
static void leave(void) {
    if (status.status == HOST) {
        for (int i = 0; i < peer_count; i++) if (peers[i].id != HOST_NODE) say(peers[i].mac, LEAVE);
    } else if (status.status == CLIENT || status.status == SPECTATOR || status.status == CONNECTING) say(host, LEAVE);
    end(status.reason);
}
static void put_peers(void) {
    put_number((uint32_t)peer_count);
    for (int i = 0; i < peer_count; i++) {
        put_number(peers[i].id);
        put_bytes(peers[i].mac, sizeof peers[i].mac);
        put_block(peers[i].node, NODE_SIZE);
    }
}
static int take_peers(Reader *from) {
    uint32_t count = take_number(from);
    if (from->bad || count > MAX_NODES) return 0;
    static Peer taken[MAX_NODES];
    for (uint32_t i = 0; i < count; i++) {
        uint32_t size;
        memset(&taken[i], 0, sizeof taken[i]);
        taken[i].id = (uint16_t)take_number(from);
        memcpy(taken[i].mac, take_bytes(from, sizeof taken[i].mac), sizeof taken[i].mac);
        const uint8_t *node = take_block(from, &size);
        memcpy(taken[i].node, node, size < NODE_SIZE ? size : NODE_SIZE);
    }
    if (from->bad) return 0;
    memcpy(peers, taken, sizeof peers);
    peer_count = (int)count;
    return 1;
}
static void tell_peers(void) {
    for (int i = 0; i < peer_count; i++) {
        if (peers[i].id == HOST_NODE) continue;
        online_begin(peers[i].mac);
        put_number(PEERS);
        put_peers();
        online_end();
    }
}
static void peers_changed(void) {
    status_peers();
    network[NET_NODES] = status.total;
    tell_peers();
    kernel_signal(status_event);
}
static void drop_peer(const uint8_t *mac) {
    for (int i = 0; i < peer_count; i++) {
        if (peers[i].id == HOST_NODE || !same_mac(peers[i].mac, mac)) continue;
        for (int j = i + 1; j < peer_count; j++) peers[j - 1] = peers[j];
        peer_count--;
        peers_changed();
        return;
    }
}
static void node_of(const Peer *peer, uint8_t *node) {     /* with the number it has in the network */
    memcpy(node, peer->node, NODE_SIZE);
    node[NODE_ID] = (uint8_t)peer->id;
    node[NODE_ID + 1] = (uint8_t)(peer->id >> 8);
}

/* ---- the host's beacon ---- */
static void sha1(const uint8_t *bytes, uint32_t size, uint8_t *digest) {     /* FIPS 180-4; only for short texts */
    uint32_t h[5] = {0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0}, w[80];
    uint32_t blocks = (size + 8) / 64 + 1;
#define ROTATE(x, n) ((x) << (n) | (x) >> (32 - (n)))
    for (uint32_t block = 0; block < blocks; block++) {
        for (uint32_t i = 0; i < 16; i++) {
            w[i] = 0;
            for (uint32_t j = 0; j < 4; j++) {
                uint32_t at = block * 64 + i * 4 + j;
                w[i] = w[i] << 8 | (at < size ? bytes[at] : at == size ? 0x80 : 0);
            }
        }
        if (block == blocks - 1) w[15] = size * 8;
        for (int i = 16; i < 80; i++) w[i] = ROTATE(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1);
        uint32_t a = h[0], b = h[1], c = h[2], d = h[3], e = h[4];
        for (int i = 0; i < 80; i++) {
            uint32_t f = i < 20 ? (b & c) | (~b & d) : i < 40 || i >= 60 ? b ^ c ^ d : (b & c) | (b & d) | (c & d);
            uint32_t k = i < 20 ? 0x5A827999 : i < 40 ? 0x6ED9EBA1 : i < 60 ? 0x8F1BBCDC : 0xCA62C1D6;
            uint32_t next = ROTATE(a, 5) + f + e + k + w[i];
            e = d; d = c; c = ROTATE(b, 30); b = a; a = next;
        }
        h[0] += a; h[1] += b; h[2] += c; h[3] += d; h[4] += e;
    }
    for (int i = 0; i < 20; i++) digest[i] = (uint8_t)(h[i / 4] >> (24 - i % 4 * 8));
}
/* beacon() of uds.rs: an 802.11 beacon's fixed fields, a name of eight zeroes, then Nintendo's tags with the network and its nodes */
enum { TAG = 0xDD, NODE_ENTRY = 0x1E, NODES_HEAD = 0x12, FIRST_TAG_DATA = 0xFA, NAME_LETTERS = 10 };
static const uint8_t OUI[3] = {0x00, 0x1F, 0x32};
static uint32_t beacon_make(uint8_t *frame) {
    static const uint8_t fixed[] = {
        0x00, 0xE9, 0xA4, 0x35, 0, 0, 0, 0,             /* up for 900,000,000 microseconds */
        100, 0, 0x31, 0x04,                             /* every 100 time units; what it can do */
        0, 8, 0, 0, 0, 0, 0, 0, 0, 0,
        TAG, 7, 0x00, 0x1F, 0x32, 20, 0x0A, 0x00, 0x00,
    };
    enum { INFO = 0x34 /* from the OUI on, up to the game's data */, HASH_SIZE = 0x14 };
    uint32_t at = sizeof fixed, game_data = network[NET_DATA_SIZE] < MOST_NET_DATA ? network[NET_DATA_SIZE] : MOST_NET_DATA;
    memcpy(frame, fixed, sizeof fixed);
    frame[at++] = TAG;
    frame[at++] = (uint8_t)(INFO + game_data);
    uint8_t *info = frame + at;
    memcpy(info, network + NET_OUI, NET_HASH - NET_OUI);
    memset(info + NET_HASH - NET_OUI, 0, HASH_SIZE);
    info[INFO - 1] = (uint8_t)game_data;
    memcpy(info + INFO, network + NET_DATA, game_data);
    uint8_t hash[HASH_SIZE];
    sha1(info, INFO + game_data, hash);
    memcpy(info + NET_HASH - NET_OUI, hash, sizeof hash);
    at += INFO + game_data;

    /* the nodes, big endian */
    static uint8_t nodes[NODES_HEAD + MAX_NODES * NODE_ENTRY];
    uint32_t most = network[NET_MOST_NODES] < MAX_NODES ? network[NET_MOST_NODES] : MAX_NODES, size = NODES_HEAD + most * NODE_ENTRY;
    memset(nodes, 0, sizeof nodes);
    nodes[0x10] = (uint8_t)(status.mask >> 8);
    nodes[0x11] = (uint8_t)status.mask;
    for (int i = 0; i < peer_count; i++) {
        uint32_t id = peers[i].id;
        if (id < 1 || id > most) continue;
        uint8_t *entry = nodes + NODES_HEAD + (id - 1) * NODE_ENTRY;
        for (int j = 0; j < 8; j++) entry[j] = peers[i].node[7 - j];
        for (int j = 0; j < NAME_LETTERS * 2; j++) entry[8 + j] = peers[i].node[8 + (j ^ 1)];
        entry[0x1C] = (uint8_t)(id >> 8);
        entry[0x1D] = (uint8_t)id;
    }
    for (uint32_t kind = 24, from = 0; from < size; kind++) {
        uint32_t part = size - from < FIRST_TAG_DATA ? size - from : FIRST_TAG_DATA;
        frame[at++] = TAG;
        frame[at++] = (uint8_t)(4 + part);
        memcpy(frame + at, OUI, sizeof OUI);
        frame[at + 3] = (uint8_t)kind;
        memcpy(frame + at + 4, nodes + from, part);
        at += 4 + part;
        from += part;
    }
    return at;
}

/* ---- what the others say ---- */
static void take_beacon(const uint8_t *from, Reader *message) {
    uint32_t channel = *take_bytes(message, 1), size;
    const uint8_t *frame = take_block(message, &size);
    if (message->bad || size > MOST_FRAME || status.status == HOST) return;
    int i = 0;
    while (i < beacon_count && !same_mac(beacons[i].mac, from)) i++;
    if (i == MOST_BEACONS) i = 0;
    else if (i == beacon_count) beacon_count++;
    memcpy(beacons[i].mac, from, 6);
    beacons[i].channel = (uint8_t)channel;
    beacons[i].size = size;
    memcpy(beacons[i].frame, frame, size);
}
static void take_join(const uint8_t *from, Reader *message) {
    uint32_t size, node_size, id = take_number(message), spectator = *take_bytes(message, 1), number = 0;
    const uint8_t *phrase = take_block(message, &size), *node = take_block(message, &node_size);
    if (message->bad || status.status != HOST) return;
    int wrong = id != network_id() || size != passphrase_size || memcmp(phrase, passphrase, size), known = 0;
    for (int i = 0; i < peer_count; i++) if (same_mac(peers[i].mac, from)) {
        known = 1;
        number = peers[i].id;
    }
    if (!known && !spectator) {
        for (number = 2; number <= status.most && status.mask >> (number - 1) & 1; number++) {}
        if (number > status.most || peer_count >= MAX_NODES) wrong = 1;
    }
    if (wrong) {
        say(from, REFUSED);
        return;
    }
    if (!known && number) {
        Peer *peer = &peers[peer_count++];
        memset(peer, 0, sizeof *peer);
        peer->id = (uint16_t)number;
        memcpy(peer->mac, from, sizeof peer->mac);
        memcpy(peer->node, node, node_size < NODE_SIZE ? node_size : NODE_SIZE);
        status_peers();
        network[NET_NODES] = status.total;
    }
    online_begin(from);
    put_number(WELCOME);
    put_number(number);
    put_block(network, NETWORK_SIZE);
    put_peers();
    online_end();
    tell_peers();
    kernel_signal(status_event);
}
static void take_welcome(const uint8_t *from, Reader *message) {
    uint32_t size, number = take_number(message);
    const uint8_t *info = take_block(message, &size);
    if (!joining.waits || !same_mac(host, from) || size != NETWORK_SIZE) return;
    if (!take_peers(message)) return;
    memcpy(network, info, NETWORK_SIZE);
    have_network = 1;
    status_new(joining.spectator ? SPECTATOR : CLIENT, ESTABLISHED, number, network[NET_MOST_NODES]);
    status_peers();
    join_ends(1);
    kernel_signal(status_event);
}
static void take_data(const uint8_t *from, Reader *message) {
    uint32_t id = take_number(message), channel = *take_bytes(message, 1), node = take_number(message), to = take_number(message), size;
    const uint8_t *bytes = take_block(message, &size);
    int known = same_mac(host, from);
    for (int i = 0; i < peer_count; i++) known |= same_mac(peers[i].mac, from);
    if (message->bad || size > MOST_DATA || !connected() || !known || id != network_id() || (to != BROADCAST_NODE && to != status.own)) {
        online_trace("DROPPED data", size, status.status);
        return;
    }
    for (int i = 0; i < MOST_BINDS; i++) {
        struct bind *bind = &binds[i];
        if (!bind->id || bind->channel != channel || (bind->from != BROADCAST_NODE && bind->from != node)) continue;
        data_keep(bind->id, (uint16_t)node, bytes, size);
        kernel_signal(bind->event);
    }
}
void wireless_take(const uint8_t *from, Reader *message) {
    if (!ours) return;
    switch (take_number(message)) {
    case BEACON: take_beacon(from, message); break;
    case JOIN: take_join(from, message); break;
    case WELCOME: take_welcome(from, message); break;
    case REFUSED:
        if (joining.waits && same_mac(host, from)) end(ESTABLISHED);
        break;
    case PEERS:
        if ((status.status == CLIENT || status.status == SPECTATOR) && same_mac(host, from) && take_peers(message)) {
            status_peers();
            kernel_signal(status_event);
        }
        break;
    case LEAVE:
        if (status.status == HOST) drop_peer(from);
        else if (status.status != NOT_CONNECTED && same_mac(host, from)) end(LOST);
        break;
    case DATA: take_data(from, message); break;
    }
}
void wireless_tick(void) {
    enum { BEACON_EVERY = 102 /* ms, 100 time units of 1.024 */, UNUSED = 15000 /* as the port's lib.rs */ };
    static uint8_t frame[MOST_FRAME];
    const uint8_t *mac;
    uint64_t now = kernel_ticks();
    if (!ours) {
        /* the game closes its wireless between two menus, the room is kept for a while */
        if (now - unused_since > (uint64_t)UNUSED * TICKS_A_MILLISECOND) online_want(0);
        return;
    }
    if (status.status != HOST || now < next_beacon) return;
    next_beacon = now + (uint64_t)BEACON_EVERY * TICKS_A_MILLISECOND;
    online_in_room(&mac);
    if (!same_mac(host, mac)) {                 /* the network was up before the room, nobody else is in it */
        memcpy(host, mac, sizeof host);
        memcpy(network + NET_HOST, mac, 6);
        memcpy(peers[0].mac, mac, 6);
    }
    uint32_t size = beacon_make(frame);
    online_begin(0);
    put_number(BEACON);
    put_byte(network[NET_CHANNEL]);
    put_block(frame, size);
    online_end();
}
/* Players who left the room without a goodbye are out of the network too. here: the Macs of those still in it, count of them */
void wireless_members(const uint8_t *here, int count) {
    if (!ours || !count) return;
    if (status.status == HOST) {
        for (int i = peer_count; i--;) {
            int there = peers[i].id == HOST_NODE;
            for (int j = 0; j < count; j++) there |= same_mac(peers[i].mac, here + j * 6);
            if (!there) drop_peer(peers[i].mac);
        }
    } else if (status.status != NOT_CONNECTED) {
        for (int j = 0; j < count; j++) if (same_mac(host, here + j * 6)) return;
        end(LOST);
    }
}
/* A real host never loses its own network, it only sees the others leave: told that it isn't connected any more, the game stays at
 * "Transmitting..." for ever (2026-12-27). Its network goes on in the next room. Everyone else is told. */
void wireless_lost(void) {
    beacon_count = 0;
    if (!ours || status.status == NOT_CONNECTED) return;
    if (status.status != HOST) {
        end(LOST);
        return;
    }
    if (peer_count <= 1) return;
    for (int i = 0; i < peer_count; i++) if (peers[i].id == HOST_NODE) peers[0] = peers[i];
    peer_count = 1;
    data_size = 0;
    peers_changed();
}

/* ---- the game's requests ---- */
enum { STATIC_BUFFERS = 0x40 };                 /* words behind the request: where the game wants answers with bytes */
static void answer(volatile uint32_t *words, uint32_t command, uint32_t result) {
    words[0] = command << 16 | 0x40;
    words[1] = result;
}
static void answer_event(volatile uint32_t *words, uint32_t command, uint32_t event) {
    words[0] = command << 16 | 0x42;
    words[1] = 0;
    words[2] = 0;                               /* one handle, which is the game's to close */
    words[3] = kernel_copy(event);
}
/* bytes into the game's buffer, as many as length with zeroes behind them; the words before it are the caller's */
static void answer_bytes(volatile uint32_t *words, uint32_t command, uint32_t normal, const uint8_t *bytes, uint32_t size, uint32_t length) {
    uint32_t room = words[STATIC_BUFFERS] >> 14;
    uint8_t *to = (uint8_t *)words[STATIC_BUFFERS + 1];
    if (length > room) length = room;
    if (size > length) size = length;
    memcpy(to, bytes, size);
    memset(to + size, 0, length - size);
    words[0] = command << 16 | normal << 6 | 2;
    words[1] = 0;
    words[normal + 1] = length << 14 | 2;
    words[normal + 2] = (uint32_t)to;
}
static uint32_t begin_hosting(const uint8_t *info, const uint8_t *phrase, uint32_t size) {
    const uint8_t *mac;
    memcpy(network, info, NETWORK_SIZE);
    if (network[NET_MOST_NODES] < 2) network[NET_MOST_NODES] = 2;
    if (network[NET_MOST_NODES] > MAX_NODES) network[NET_MOST_NODES] = MAX_NODES;
    online_in_room(&mac);
    memcpy(host, mac, sizeof host);
    memcpy(network + NET_HOST, mac, 6);
    if (!network[NET_CHANNEL]) network[NET_CHANNEL] = DEFAULT_CHANNEL;
    memcpy(network + NET_OUI, OUI, sizeof OUI);
    network[NET_OUI + 3] = 21;
    network[NET_NODES] = 1;
    if (network[NET_DATA_SIZE] > MOST_NET_DATA) network[NET_DATA_SIZE] = MOST_NET_DATA;
    passphrase_size = size;
    memcpy(passphrase, phrase, size);
    memset(&peers[0], 0, sizeof peers[0]);
    peers[0].id = HOST_NODE;
    memcpy(peers[0].mac, mac, 6);
    memcpy(peers[0].node, own_node, NODE_SIZE);
    peer_count = 1;
    have_network = 1;
    status_new(HOST, ESTABLISHED, HOST_NODE, network[NET_MOST_NODES]);
    status_peers();
    next_beacon = 0;
    kernel_signal(status_event);
    return 0;
}
/* the game waits here until the host answers, 5 s at most */
static uint32_t join(const uint8_t *info, const uint8_t *phrase, uint32_t size, int spectator) {
    if (!online_in_room(0) || (!joining.event && kernel_event(&joining.event) < 0)) return TIMEOUT;
    memcpy(network, info, NETWORK_SIZE);
    memcpy(host, info + NET_HOST, sizeof host);
    have_network = 1;
    online_begin(host);
    put_number(JOIN);
    put_number(network_id());
    put_byte((uint8_t)spectator);
    put_block(phrase, size);
    put_block(own_node, NODE_SIZE);
    online_end();
    kernel_wait(joining.event, 0);              /* nothing is left of the last time */
    status.status = CONNECTING;
    joining.spectator = spectator;
    joining.joined = 0;
    joining.waits = 1;
    online_unlock();
    kernel_wait(joining.event, 5000000000ll);
    online_lock();
    if (joining.waits) {
        say(host, LEAVE);                       /* it may have let us in too late, and would wait for us */
        end(status.reason);
    }
    return joining.joined ? 0 : TIMEOUT;
}
static uint32_t send_data(uint32_t to, uint32_t channel, uint32_t flags, const uint8_t *bytes, uint32_t size) {
    const uint32_t not_found = RESULT(STATUS, WRONG_ARGUMENT, 1018);
    const uint8_t *mac = 0;
    int everyone = to == BROADCAST_NODE || flags & 2;
    if (status.status != HOST && status.status != CLIENT) return NOT_AUTHORIZED;
    online_trace("  sends, to", size, to | channel << 16 | flags << 24);
    if (!to || to == status.own) return not_found;
    if (size > MOST_DATA) return TOO_LARGE;
    if (!everyone && to == HOST_NODE) mac = host;
    else if (!everyone) {
        for (int i = 0; i < peer_count; i++) if (peers[i].id == to) mac = peers[i].mac;
        if (!mac) return not_found;
    }
    online_begin(mac);
    put_number(DATA);
    put_number(network_id());
    put_byte((uint8_t)channel);
    put_number(status.own);
    put_number(everyone ? BROADCAST_NODE : to);
    put_block(bytes, size);
    online_end();
    return 0;
}
static void put_word(uint8_t *to, uint32_t value) { memcpy(to, &value, 4); }
/* the beacons heard since the last scan */
static void scan(uint8_t *to, uint32_t size, const uint8_t *wanted) {
    static const uint8_t any[6] = {0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF};
    enum { SCAN_HEAD = 0xC, ENTRY_HEAD = 0x1C };
    uint32_t at = SCAN_HEAD, count = 0;
    int kept = 0;
    for (int i = 0; i < beacon_count; i++) {
        uint32_t length = ENTRY_HEAD + beacons[i].size;
        if ((!same_mac(wanted, any) && !same_mac(wanted, beacons[i].mac)) || at + length > size) {
            if (kept != i) beacons[kept] = beacons[i];
            kept++;
            continue;
        }
        uint8_t *entry = to + at;
        memset(entry, 0, ENTRY_HEAD);
        put_word(entry, length);
        entry[5] = beacons[i].channel;
        memcpy(entry + 8, beacons[i].mac, 6);
        put_word(entry + 0x14, length);
        put_word(entry + 0x18, ENTRY_HEAD);
        memcpy(entry + ENTRY_HEAD, beacons[i].frame, beacons[i].size);
        at += length;
        count++;
    }
    beacon_count = kept;
    put_word(to, size);
    put_word(to + 4, at);
    put_word(to + 8, count);
}
/* the nodes in a beacon's two tags, as sixteen NodeInfo */
static void nodes_read(volatile uint32_t *words) {
    static uint8_t bytes[2 * 0x100], nodes[MAX_NODES * NODE_SIZE];
    const uint8_t *info = (const uint8_t *)words[2];
    uint32_t size = 0, most = info[NET_MOST_NODES] < MAX_NODES ? info[NET_MOST_NODES] : MAX_NODES;
    for (int i = 3; i <= 5; i += 2) {
        uint32_t tag = words[i] >> 14;
        if (tag > 0x100) tag = 0x100;
        if (tag <= 4) continue;
        memcpy(bytes + size, (const uint8_t *)words[i + 1] + 4, tag - 4);
        size += tag - 4;
    }
    memset(nodes, 0, sizeof nodes);
    for (uint32_t i = 0; i < most && NODES_HEAD + (i + 1) * NODE_ENTRY <= size; i++) {
        const uint8_t *entry = bytes + NODES_HEAD + i * NODE_ENTRY;
        uint8_t *node = nodes + i * NODE_SIZE;
        for (int j = 0; j < 8; j++) node[j] = entry[7 - j];
        for (int j = 0; j < NAME_LETTERS * 2; j++) node[8 + j] = entry[8 + (j ^ 1)];
        node[NODE_ID] = entry[0x1D];
        node[NODE_ID + 1] = entry[0x1C];
    }
    answer_bytes(words, 0x1F, 1, nodes, sizeof nodes, sizeof nodes);
}
static uint32_t bind_new(uint32_t id, uint32_t size, uint32_t channel, uint32_t from, uint32_t *event) {
    enum { LEAST_BUFFER = 0x5F4 };
    struct bind *place = 0;
    if (!id || !channel) return RESULT(USAGE, WRONG_ARGUMENT, 1002);
    if (size < LEAST_BUFFER) return TOO_LARGE;
    for (int i = 0; i < MOST_BINDS; i++) if (binds[i].id == id) place = &binds[i];
    for (int i = 0; i < MOST_BINDS && !place; i++) if (!binds[i].id) place = &binds[i];
    if (!place || (!place->event && kernel_event(&place->event) < 0)) return RESULT(STATUS, OUT_OF_RESOURCE, 1011);
    kernel_wait(place->event, 0);               /* the event is kept for the next bind in this place */
    data_forget(id);
    place->id = id;
    place->channel = (uint8_t)channel;
    place->from = (uint16_t)from;
    *event = place->event;
    return 0;
}
static void unbind(uint32_t id) {
    for (int i = 0; i < MOST_BINDS; i++) if (binds[i].id == id) binds[i].id = 0;
    data_forget(id);
}
static void initialize(volatile uint32_t *words) {
    for (int i = 0; i < NODE_SIZE / 4; i++) put_word(own_node + i * 4, words[2 + i]);
    leave();
    for (int i = 0; i < MOST_BINDS; i++) binds[i].id = 0;
    beacon_count = 0;
    status_new(NOT_CONNECTED, 0, 0, 0);
    ours = 1;
    online_trace("status before", status.status, (uint32_t)&status);
    online_want(1);
    online_trace("status after", status.status, status_event);
}
static void pull(volatile uint32_t *words) {
    enum { COMMAND = 0x14, MOST_WORDS = 0x172 };
    uint32_t id = words[1], room = (words[2] < MOST_WORDS ? words[2] : MOST_WORDS) * 4, most = words[3], at;
    int bound = 0;
    for (int i = 0; i < MOST_BINDS; i++) bound |= binds[i].id == id;
    if (!id || !bound || !connected()) {
        answer(words, COMMAND, NOT_AUTHORIZED);
        return;
    }
    Piece *piece = data_find(id, &at);
    if (piece && piece->size > most) {
        answer(words, COMMAND, TOO_LARGE);
        return;
    }
    words[2] = piece ? piece->size : 0;
    words[3] = piece ? piece->from : 0;
    answer_bytes(words, COMMAND, 3, piece ? (const uint8_t *)(piece + 1) : data, piece ? piece->size : 0, room);
    if (piece) {
        online_trace("  takes, from", piece->size, piece->from);
        data_remove(at);
    }
}

/* handle() of uds.rs, the same requests in the same order */
static void request(volatile uint32_t *words) {
    uint32_t command = words[0] >> 16, event = 0, result = 0;
    switch (command) {
    case 0x01: case 0x1B:                       /* Initialize, InitializeWithVersion */
        initialize(words);
        answer_event(words, command, status_event);
        return;
    case 0x02: case 0x03:                       /* Scrap, Finalize */
        leave();
        for (int i = 0; i < MOST_BINDS; i++) binds[i].id = 0;
        beacon_count = 0;
        ours = 0;
        unused_since = kernel_ticks();
        break;
    case 0x1D:                                  /* CreateNetwork2(passphrase size, network, passphrase) */
        result = begin_hosting((const uint8_t *)words[3], (const uint8_t *)words[5], words[1] < MOST_PASSPHRASE ? words[1] : MOST_PASSPHRASE);
        break;
    case 0x08:                                  /* DestroyNetwork */
        if (status.status == HOST) leave();
        else result = WRONG_STATUS;
        break;
    case 0x0A:                                  /* DisconnectNetwork, not for a host */
        if (status.status != HOST) leave();
        else result = WRONG_STATUS;
        break;
    case 0x05:                                  /* EjectClient(node) */
        for (int i = 0; status.status == HOST && i < peer_count; i++) if (peers[i].id == (uint16_t)words[1] && peers[i].id != HOST_NODE) {
            uint8_t mac[6];
            memcpy(mac, peers[i].mac, sizeof mac);
            say(mac, LEAVE);
            drop_peer(mac);
        }
        break;
    case 0x07:                                  /* UpdateNetworkAttribute(bits, set) */
        if (status.status == HOST) {
            uint32_t bits = words[1] & 0xFFFF, now = (uint32_t)network[NET_ATTRIBUTES] << 8 | network[NET_ATTRIBUTES + 1];
            now = words[2] & 0xFF ? now | bits : now & ~bits;
            network[NET_ATTRIBUTES] = (uint8_t)(now >> 8);
            network[NET_ATTRIBUTES + 1] = (uint8_t)now;
        }
        break;
    case 0x0B:                                  /* GetConnectionStatus tells of a change once */
        words[0] = command << 16 | 0x340;
        words[1] = 0;
        for (uint32_t i = 0; i < sizeof status / 4; i++) words[2 + i] = ((uint32_t *)&status)[i];
        status.changed = 0;
        return;
    case 0x0D:                                  /* GetNodeInformation(node) */
        result = RESULT(USAGE, WRONG_ARGUMENT, 1018);
        for (int i = 0; i < peer_count; i++) if (peers[i].id == (uint16_t)words[1]) {
            uint32_t node[NODE_SIZE / 4];
            node_of(&peers[i], (uint8_t *)node);
            words[0] = command << 16 | 0x2C0;
            words[1] = 0;
            for (int j = 0; j < NODE_SIZE / 4; j++) words[2 + j] = node[j];
            return;
        }
        break;
    case 0x0F: {                                /* StartScan(size, ..., buffer); the radio listens for a while */
        uint32_t wanted[2] = {words[4], words[5]};
        uint8_t *to = (uint8_t *)words[20];
        scan(to, words[1], (const uint8_t *)wanted);
        online_unlock();
        kernel_sleep(300000000);
        online_lock();
        break;
    }
    case 0x10:                                  /* SetApplicationData(size, data) */
        if (words[1] > MOST_NET_DATA) result = TOO_LARGE;
        else if (have_network) {
            network[NET_DATA_SIZE] = (uint8_t)words[1];
            memcpy(network + NET_DATA, (const void *)words[3], words[1]);
        }
        break;
    case 0x11: {                                /* GetApplicationData(size) */
        uint32_t size = have_network ? network[NET_DATA_SIZE] : 0;
        if (size > MOST_NET_DATA) size = MOST_NET_DATA;
        if (words[1] < size) size = 0;
        words[2] = size;
        answer_bytes(words, command, 2, network + NET_DATA, size, size);
        return;
    }
    case 0x12:                                  /* Bind(id, buffer size, channel, node) */
        result = bind_new(words[1], words[2], words[3] & 0xFF, words[4] & 0xFFFF, &event);
        if (!result) {
            answer_event(words, command, event);
            return;
        }
        break;
    case 0x13:                                  /* Unbind(id); four words of numbers come back, nobody reads them */
        unbind(words[1]);
        for (int i = 2; i < 6; i++) words[i] = 0;
        break;
    case 0x14: pull(words); return;
    case 0x17:                                  /* SendTo(?, node, channel, words, size, flags, data) */
        result = send_data(words[2] & 0xFFFF, words[3] & 0xFF, words[6], (const uint8_t *)words[8], words[5]);
        break;
    case 0x1A:                                  /* GetChannel */
        words[2] = connected() ? network[NET_CHANNEL] ? network[NET_CHANNEL] : DEFAULT_CHANNEL : 0;
        words[0] = command << 16 | 0x80;
        words[1] = 0;
        return;
    case 0x1E:                                  /* ConnectNetwork2(kind, passphrase size, network, passphrase) */
        result = join((const uint8_t *)words[4], (const uint8_t *)words[6], words[2] < MOST_PASSPHRASE ? words[2] : MOST_PASSPHRASE, (words[1] & 0xFF) == 2);
        break;
    case 0x1F: nodes_read(words); return;       /* GetNodeInformationList(network, tag, tag) */
    }
    answer(words, command, result);             /* the rest are settings of the radio */
}

int online_chosen;                              /* "Online Multiplayer" was chosen in the game: mods/online_multiplayer */
static int plays_online(void) { return !settings.nearby || online_chosen; }

/* 1: it was answered here. "Play online" counts from the game's next Initialize on */
static int served(void) {
    volatile uint32_t *words = fs_buffer();
    uint32_t command = words[0] >> 16;
    if (command == 0x01 || command == 0x1B) {
        if (!plays_online() || !online_start()) return 0;
        if (!status_event && kernel_event(&status_event) < 0) return 0;
    } else if (!ours) return 0;
    online_lock();
    request(words);
    if (command != 0x14) {
        online_trace("request", command, words[1]);
        online_trace("  status, word 2", status.status, words[2]);
    }
    online_unlock();
    return 1;
}
/* at: the svc behind the hooked instruction */
#define ANSWERED(address, at) \
    if (!served()) TAIL_CALL(RECOMP_ORIGINAL(address)); \
    ctx->r[0] = 0; \
    RETURN_TO((at) + 4)

RECOMP_OVERRIDE(0x0033DB34) { ANSWERED(0x0033DB34, 0x33DB38); }     /* PullPacket */
RECOMP_OVERRIDE(0x0033DB7C) { ANSWERED(0x0033DB7C, 0x33DB80); }     /* EjectClient */
RECOMP_OVERRIDE(0x0033DBD0) { ANSWERED(0x0033DBD0, 0x33DBD4); }     /* CreateNetwork2 */
RECOMP_OVERRIDE(0x0033DC00) { ANSWERED(0x0033DC00, 0x33DC04); }     /* DestroyNetwork */
RECOMP_OVERRIDE(0x0033DC58) { ANSWERED(0x0033DC58, 0x33DC5C); }     /* ConnectNetwork2 */
RECOMP_OVERRIDE(0x0033DCD8) { ANSWERED(0x0033DCD8, 0x33DCDC); }     /* 0x22 */
RECOMP_OVERRIDE(0x0033DD04) { ANSWERED(0x0033DD04, 0x33DD08); }     /* DisconnectNetwork */
RECOMP_OVERRIDE(0x0033DD54) { ANSWERED(0x0033DD54, 0x33DD58); }     /* GetApplicationData */
RECOMP_OVERRIDE(0x0033DD98) { ANSWERED(0x0033DD98, 0x33DD9C); }     /* GetNodeInformation */
RECOMP_OVERRIDE(0x0033DDE0) { ANSWERED(0x0033DDE0, 0x33DDE4); }     /* GetConnectionStatus */
RECOMP_OVERRIDE(0x0033DE64) { ANSWERED(0x0033DE64, 0x33DE68); }     /* InitializeWithVersion */
RECOMP_OVERRIDE(0x0033DEB8) { ANSWERED(0x0033DEB8, 0x33DEBC); }     /* 0x21, SetProbeResponseParam */
RECOMP_OVERRIDE(0x0033DEF8) { ANSWERED(0x0033DEF8, 0x33DEFC); }     /* UpdateNetworkAttribute */
RECOMP_OVERRIDE(0x0033DF64) { ANSWERED(0x0033DF64, 0x33DF68); }     /* GetNodeInformationList */
RECOMP_OVERRIDE(0x0033DFB4) { ANSWERED(0x0033DFB4, 0x33DFB8); }     /* Bind */
RECOMP_OVERRIDE(0x0033E02C) { ANSWERED(0x0033E02C, 0x33E030); }     /* SendTo */
RECOMP_OVERRIDE(0x0033E064) { ANSWERED(0x0033E064, 0x33E068); }     /* Unbind */
RECOMP_OVERRIDE(0x0033E0A4) { ANSWERED(0x0033E0A4, 0x33E0A8); }     /* Finalize */
RECOMP_OVERRIDE(0x0033E130) { ANSWERED(0x0033E130, 0x33E134); }     /* StartScan */

/* (mode): the game asks the system's ndm:u for the wireless to be its own alone (at 0x33C0E8 before Initialize), and the system then
 * leaves the access point. Online it asks for the mode that keeps the internet; leaving either mode is the same call. */
RECOMP_OVERRIDE(0x001798A4) {
    enum { INFRASTRUCTURE = 1, LOCAL_COMMUNICATIONS = 2 };  /* libctru ndm.h */
    if (plays_online() && ctx->r[0] == LOCAL_COMMUNICATIONS) ctx->r[0] = INFRASTRUCTURE;
    TAIL_CALL(RECOMP_ORIGINAL(0x001798A4));
}

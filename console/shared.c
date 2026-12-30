/* What our mods add to the game that another player would have to have too, and what of it the other one in the room doesn't have.
 *
 * On the PC loader/shared_content.rs does this. Here the game files are finished when this is built, so our own list is built in
 * (build_code.py --content), and the other one's is compared piece by piece as it comes in: it can be 64 KB long, and there is no room for it.
 * mods/shared_content and lua_host.c (which teams) ask for the result. Until 2026-12-30 an empty list was said here, and a PC refused every
 * team with something of a mod against a 3DS with the same mods. */
#include "console.h"
#include "online.h"
#include <string.h>

/* build_code.py; an Entry of shared_content.rs: kind, id, other, same[0], same[1], hash */
enum { FIELDS = 6 };
extern const uint32_t shared_own[][FIELDS], shared_own_count;
enum { KIND, ID, OTHER, SAME, SAME_OTHER, HASH };
enum { RULES, CHARACTER, MOVE, PART, PAIR, FORM };          /* Kind in shared_content.rs */
#define BY_NAME 0x80000000u                                 /* set in SAME of a new character or part: its number is another one in each install */

/* the comparison: the thread of online.c makes it, the game reads it, both while locked */
static struct {
    int rules, count;                                       /* rules: nothing is shared */
    struct { uint32_t kind, id, other; } different[SHARED_MOST];
    uint32_t theirs[SHARED_OWN_MOST];                       /* the other one's number of our entry, 0: the same or not there */
} result;
static volatile uint32_t changes;                           /* another number after each comparison */
static volatile int differs, renumbered;

static struct {
    enum { NOTHING_COMES, HEAD_COMES, SIZE_COMES, COUNT_COMES, ENTRIES_COME } step;
    uint32_t skip, size, left, value, shift, field, entry[FIELDS];
    int bad;
    uint8_t found[SHARED_OWN_MOST];
} coming;

static int by_name(const uint32_t *own) { return own[SAME] & BY_NAME && (own[KIND] == CHARACTER || own[KIND] == PART); }

static void add_different(uint32_t kind, uint32_t id, uint32_t other) {
    if (kind == RULES || result.count == SHARED_MOST) {
        result.rules = 1;
        return;
    }
    result.different[result.count].kind = kind;
    result.different[result.count].id = id;
    result.different[result.count++].other = other;
}
static void finished(void) {
    int numbers = 0;
    for (uint32_t i = 0; i < shared_own_count; i++) numbers |= result.theirs[i] != 0;
    differs = result.rules || result.count;
    renumbered = numbers;
    changes++;
}
void shared_forget(void) {
    coming.step = NOTHING_COMES;
    memset(&result, 0, sizeof result);
    if (differs || renumbered) finished();
}

/* a number of the other one's as it is here, as_here() of shared_content.rs. 0: it is something new that isn't here at all */
static int as_here(uint32_t same, uint32_t *here) {
    *here = same;
    if (!(same & BY_NAME)) return 1;
    for (uint32_t i = 0; i < shared_own_count; i++) if (by_name(shared_own[i]) && shared_own[i][SAME] == same) {
        *here = shared_own[i][ID];
        return 1;
    }
    return 0;
}
static void entry_came(void) {
    const uint32_t *their = coming.entry;
    uint32_t id, other;
    int same = 0;
    for (uint32_t i = 0; i < shared_own_count; i++) {
        const uint32_t *own = shared_own[i];
        if (own[KIND] != their[KIND] || own[SAME] != their[SAME] || own[SAME_OTHER] != their[SAME_OTHER]) continue;
        if (by_name(own) && own[ID] != their[ID]) result.theirs[i] = their[ID];
        if (own[HASH] == their[HASH]) coming.found[i] = same = 1;
    }
    /* a character only they changed is another one here */
    if (!same && as_here(their[SAME], &id) && as_here(their[SAME_OTHER], &other)) add_different(their[KIND], id, other);
}
static void all_came(void) {
    /* no list at all: whoever says nothing has the same, as the PC takes it */
    if (coming.size) for (uint32_t i = 0; i < shared_own_count; i++)
        if (!coming.found[i]) add_different(shared_own[i][KIND], shared_own[i][ID], shared_own[i][OTHER]);
    if (coming.bad) result.rules = 1;
    coming.step = NOTHING_COMES;
    finished();
    online_trace("not shared, rules", (uint32_t)result.count, (uint32_t)result.rules);
}

/* FromRoom::Content of wire.rs: its number and who says it (7 bytes), the size of the list, how many entries, six numbers each */
void shared_begin(void) {
    memset(&coming, 0, sizeof coming);
    memset(&result, 0, sizeof result);
    coming.step = HEAD_COMES;
    coming.skip = 7;
}
void shared_take(const uint8_t *bytes, uint32_t size) {
    for (uint32_t i = 0; i < size && coming.step != NOTHING_COMES; i++) {
        if (coming.step == HEAD_COMES) {
            if (!--coming.skip) coming.step = SIZE_COMES;
            continue;
        }
        if (coming.shift < 32) coming.value |= (uint32_t)(bytes[i] & 0x7F) << coming.shift;
        coming.shift += 7;
        if (bytes[i] & 0x80) continue;
        uint32_t value = coming.value;
        coming.value = coming.shift = 0;
        if (coming.step == SIZE_COMES) {
            coming.size = value;
            coming.step = COUNT_COMES;
            continue;
        }
        if (coming.step == COUNT_COMES) {
            coming.left = value;
            coming.step = ENTRIES_COME;
        } else {
            coming.entry[coming.field++] = value;
            if (coming.field < FIELDS) continue;
            coming.field = 0;
            if (coming.entry[KIND] > FORM) coming.bad = 1;
            else entry_came();
            coming.left--;
        }
        if (!coming.left) all_came();
    }
}
/* the message is over: a list that ends too early can't be read, nothing is shared then */
void shared_end(void) {
    if (coming.step == NOTHING_COMES) return;
    if (coming.size) coming.bad = 1;
    all_came();
}

/* ---- for the game's side ---- */
uint32_t shared_changes(void) { return changes; }
int shared_differs(void) { return differs; }
int shared_different(int index, uint32_t *kind, uint32_t *id, uint32_t *other) {
    online_lock();
    int there = index < result.count;
    if (there) {
        *kind = result.different[index].kind;
        *id = result.different[index].id;
        *other = result.different[index].other;
    }
    online_unlock();
    return there;
}

/* mods/shared_content: the rules, the transformations (bit 1 is level 1) and the rows of the moves; gives how many moves, -1: more than fit */
int console_not_shared(int *rules, uint32_t *forms, uint16_t *moves, int most) {
    int count = 0;
    *rules = 0;
    *forms = 0;
    if (!differs) return 0;
    online_lock();
    *rules = result.rules;
    if (*rules) *forms = ~0u;
    for (int i = 0; i < result.count && count >= 0; i++) {
        uint32_t id = result.different[i].id;
        if (result.different[i].kind == FORM) *forms |= 1u << (id & 31);
        else if (result.different[i].kind == MOVE) {
            if (count == most) count = -1;
            else moves[count++] = (uint16_t)id;
        }
    }
    online_unlock();
    return count;
}
int console_renumbered(void) { return renumbered; }
uint32_t console_our_number(uint32_t theirs) {
    uint32_t ours = theirs;
    if (!theirs) return 0;
    online_lock();
    for (uint32_t i = 0; i < shared_own_count; i++) if (result.theirs[i] == theirs) ours = shared_own[i][ID];
    online_unlock();
    return ours;
}

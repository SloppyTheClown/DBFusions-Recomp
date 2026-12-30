// The thread that waits for the port on the PC, takes a build and installs it. The protocol: README.md, and the PC's side in
// loader/console_sync.rs. The 3DS is the one that listens, so that the PC needs no opening in its firewall.
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <malloc.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>
#include "app.h"

#define PORT 5790
#define PROTOCOL 2
// From this one on the messages up to UPDATER and ANSWER never change: a PC with a newer port can always replace this program first,
// whatever else its protocol does. A PC with the first one (1) hangs up by itself.
#define UPDATES_SINCE 2
#define NOT_WANTED 0xFFFF         // said as the own version after "not now": nothing is newer than that
#define SOC_MEMORY 0x100000         // what homebrew servers usually give the socket service
#define SILENCE 45000               // ms without a word from the PC: it is gone
#define ASK_TIME 60000              // ms the question for a new PC stays
#define STATUS_TIME 500             // ms between two reports to the PC
#define LAST_WORDS_TIME 3000        // ms the PC has to take the last message
#define BEAT_TIME 1000              // and the longest time without one, see beat_thread
#define TICKS_PER_MS (SYSCLOCK_ARM11 / 1000)

enum { HELLO_PC = 1, HELLO_3DS, AUTH_PC, AUTH_3DS, ASK, KEY, OFFER, NEED, DATA, STATUS, RESULT, UPDATER, ANSWER, SAVES, SAVE_FILE, SAVES_DONE };
enum { FEATURE_SAVES = 1 };          // HELLO, features: knows SAVES
enum { DONE_INSTALLED, DONE_ALREADY, DONE_REFUSED, DONE_FAILED };
enum { SAVED, NO_SAVE, SAVE_FAILED, WITHOUT_SAVE };   // SAVES_DONE

typedef struct { u16 version; u8 id[ID_SIZE], nonce[ID_SIZE]; char name[32]; } __attribute__((packed)) HelloPc;
typedef struct { u16 version; u8 id[ID_SIZE], nonce[ID_SIZE], known, installed[SHA_SIZE]; u16 updater; u8 features; } __attribute__((packed)) Hello3ds;
typedef struct { u16 version; char name[NAME_SIZE]; u32 size; u8 sha[SHA_SIZE]; } __attribute__((packed)) Newer;   // the UPDATER message
typedef struct { u8 phase; u64 done, total; } __attribute__((packed)) Status;

static u8 frame[SHA_SIZE + sizeof(Table)] __attribute__((aligned(8)));   // the longest message is an offer
static Table offer, cached;
static u8 piece[MAX_CHUNK];
static u32 *soc_memory;
static int connection = -1;
static u64 last_status;
static LightLock sending;           // one message at a time, the thread below sends too
static Status said;                 // the last report
static volatile bool beats;         // the PC expects reports now
static HelloPc pc;
static Hello3ds own;
static Backup backup;
static bool backed_up;              // since this program began, and the game cannot run meanwhile
static bool goes_without;           // the player wants to install without a backup; the PC may ask for one again after a cut connection
static bool declined;               // a newer version of this program was not wanted, until it is closed

static u64 now(void) { return svcGetSystemTick() / TICKS_PER_MS; }

// where the time of a transfer went, in ms: the PC writes it into its log. Without it nobody could tell the network from the card
static struct { u64 read, checked, written, waited, installed; } spent;
#define TIMED(part, what) ({ u64 begun = now(); __typeof__(what) got = (what); spent.part += now() - begun; got; })

// ---- messages. A socket error or silence ends the session: false all the way up

/// also when the connection was cut off: there is nothing to read then, and only send or recv say so. Without it a session of a PC that
/// is gone went on until SILENCE, and the same PC could not come back so long (2026-12-26)
static bool ready(int socket, int events, int time)
{
	struct pollfd one = {socket, events, 0};
	return poll(&one, 1, time) > 0 && one.revents & (events | POLLERR | POLLHUP | POLLNVAL);
}

static bool put(const void *data, size_t length)
{
	const u8 *p = data;
	u64 since = now();
	while (length) {
		if (app.quit || !ready(connection, POLLOUT, SILENCE)) return false;
		ssize_t sent = send(connection, p, length > 0x4000 ? 0x4000 : length, 0);
		if (sent < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
			if (now() - since > SILENCE) return false;
			svcSleepThread(5000000);
			continue;
		}
		if (sent <= 0) return false;
		p += sent, length -= sent;
		since = now();
	}
	return true;
}

static bool get(void *data, size_t length)
{
	u8 *p = data;
	u64 since = now();
	while (length) {
		if (app.quit || app.woke) return false;
		if (!ready(connection, POLLIN, 250)) {
			if (now() - since > SILENCE) return false;
			continue;
		}
		ssize_t got = recv(connection, p, length, 0);
		if (got < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
			if (now() - since > SILENCE) return false;
			svcSleepThread(5000000);
			continue;
		}
		if (got <= 0) return false;
		p += got, length -= got;
		since = now();
	}
	return true;
}

static bool tell_locked(u8 type, const void *data, u32 length)
{
	u8 head[5];
	memcpy(head, &length, 4);
	head[4] = type;
	return put(head, 5) && (!length || put(data, length));
}

static bool tell(u8 type, const void *data, u32 length)
{
	LightLock_Lock(&sending);
	bool sent = tell_locked(type, data, length);
	LightLock_Unlock(&sending);
	return sent;
}

/// the next message, whatever it is; its content is in `frame`
static bool hear_any(u8 *type, u32 *length)
{
	u8 head[5];
	if (!get(head, 5)) return false;
	memcpy(length, head, 4);
	*type = head[4];
	return *length <= sizeof frame && get(frame, *length);
}

/// the next message, which has to be of this type
static bool hear(u8 type, u32 *length)
{
	u8 got;
	return hear_any(&got, length) && got == type;
}

static bool report(u8 phase, u64 done, u64 total, bool always)
{
	if (!always && now() - last_status < STATUS_TIME) return true;
	last_status = now();
	Status status = {phase, done, total};
	LightLock_Lock(&sending);
	said = status;
	bool sent = tell_locked(STATUS, &status, sizeof status);
	LightLock_Unlock(&sending);
	return sent;
}

/// Some steps take a minute without a word: making the file as large as the build, asking for the card's free space, deleting the old update,
/// finishing the new one. The last report is said again then, so that the PC knows that this 3DS is still there
static void beat_thread(void *unused)
{
	while (!app.quit) {
		svcSleepThread(200000000);
		if (!beats || now() - last_status < BEAT_TIME) continue;
		LightLock_Lock(&sending);
		if (beats && connection >= 0 && ready(connection, POLLOUT, 0)) {
			last_status = now();
			tell_locked(STATUS, &said, sizeof said);
		}
		LightLock_Unlock(&sending);
	}
}

/// from here on there are reports, the first one now
static bool begin_reports(u8 phase, u64 total)
{
	bool sent = report(phase, 0, total, true);
	beats = true;
	return sent;
}

static bool result(u8 kind, const char *words)
{
	u8 message[1 + 160];
	size_t length = strnlen(words, 160);
	LightLock_Lock(&sending);
	beats = false;   // nothing comes after a result
	LightLock_Unlock(&sending);
	message[0] = kind;
	memcpy(message + 1, words, length);
	return tell(RESULT, message, 1 + length);
}

static void proof(const u8 *key, const char *who, u8 out[SHA_SIZE])
{
	Hmac hmac;
	hmac_start(&hmac, key);
	hmac_add(&hmac, who, strlen(who));
	hmac_add(&hmac, pc.nonce, ID_SIZE);
	hmac_add(&hmac, own.nonce, ID_SIZE);
	hmac_end(&hmac, out);
}

// ---- a session

/// asks the player about a PC that was not here before
static bool ask(u8 key[SHA_SIZE])
{
	u8 mixed[SHA_SIZE];
	Sha sha;
	sha_start(&sha);   // the PC works out the same digits
	sha_add(&sha, pc.id, ID_SIZE);
	sha_add(&sha, own.id, ID_SIZE);
	sha_add(&sha, pc.nonce, ID_SIZE);
	sha_add(&sha, own.nonce, ID_SIZE);
	sha_end(&sha, mixed);
	u16 code = (mixed[0] << 8 | mixed[1]) % 10000;
	LightLock_Lock(&app.lock);
	app.code = code;
	app.answer = 0;
	LightLock_Unlock(&app.lock);
	set_phase(ASKING, 0, 0);
	if (!tell(ASK, &code, 2)) return false;
	for (u64 start = now(); !app.answer && now() - start < ASK_TIME; svcSleepThread(50000000))
		if (app.quit || app.woke || !report(1, 0, 0, false)) return false;
	if (app.answer != 1) {
		say(false, "%s was not allowed", app.pc);
		result(DONE_REFUSED, "Not allowed on the 3DS");
		return false;
	}
	random_bytes(key, SHA_SIZE);
	const char *error = pair_add(pc.id, key);
	if (error) {
		say(true, "%s", error);
		result(DONE_FAILED, error);
		return false;
	}
	return tell(KEY, key, SHA_SIZE);
}

static void received(u64 done, u64 total, u32 from_pc)
{
	LightLock_Lock(&app.lock);
	app.sent += from_pc;
	LightLock_Unlock(&app.lock);
	set_phase(RECEIVING, done, total);
}

static void installing(u64 done, u64 total)
{
	set_phase(INSTALLING, done, total);
	if (connection >= 0) report(3, done, total, false);   // the install goes on without the PC
}

/// where a piece of the new build is in the copy we have, -1: nowhere
static s64 in_cache(const Chunk *wanted, const u16 *order, const u64 *places)
{
	int low = 0, high = (int)cached.count - 1;
	while (low <= high) {
		int middle = (low + high) / 2, difference = memcmp(wanted->sha, cached.chunks[order[middle]].sha, SHA_SIZE);
		if (!difference) return cached.chunks[order[middle]].length == wanted->length ? (s64)places[order[middle]] : -1;
		if (difference < 0) high = middle - 1;
		else low = middle + 1;
	}
	return -1;
}

static int by_sum(const void *a, const void *b)
{
	return memcmp(cached.chunks[*(const u16 *)a].sha, cached.chunks[*(const u16 *)b].sha, SHA_SIZE);
}

static bool good(const Chunk *chunk)
{
	u8 sum[SHA_SIZE];
	sha256(piece, chunk->length, sum);
	return !memcmp(sum, chunk->sha, SHA_SIZE);
}

/// puts the new build together from what the PC sends and what is here. `error` stays NULL when only the connection ended
static bool receive(const char **error)
{
	static u16 order[MAX_CHUNKS];
	static u64 places[MAX_CHUNKS];
	static u8 needed[MAX_CHUNKS / 8];
	u8 id[SHA_SIZE], other[SHA_SIZE];
	Handle part, cache = 0;
	u64 place = 0;
	u32 first = 0, length;

	static u8 arrived_id[SHA_SIZE];   // the build that was interrupted since this program began, and how many of its pieces are right
	static u32 arrived;

	table_id(&offer, id);
	bool resume = part_table(&cached) && (table_id(&cached, other), !memcmp(id, other, SHA_SIZE)) && cached.size == offer.size;
	if ((*error = part_start(&offer, resume, &part))) return false;
	if (resume && !memcmp(id, arrived_id, SHA_SIZE))   // no need to read all of it again
		while (first < arrived) place += offer.chunks[first++].length;
	memcpy(arrived_id, id, SHA_SIZE);
	arrived = first;
	memset(&spent, 0, sizeof spent);
	blocks_forget();
	set_phase(CHECKING, place, offer.size);
	// an interrupted build: go on behind the last piece that is right
	while (resume && first < offer.count && !TIMED(read, read_ahead(part, place, piece, offer.chunks[first].length)) && TIMED(checked, good(&offer.chunks[first]))) {
		place += offer.chunks[first++].length;
		arrived = first;
		set_phase(CHECKING, place, offer.size);
		if (!report(2, place, offer.size, false)) goto lost;
	}
	blocks_forget();   // the next file to be read is the copy
	if ((*error = write_behind_start(part, place))) goto lost;
	if (cache_table(&cached) && !open_cache(&cache)) {
		u64 at = 0;
		for (u32 i = 0; i < cached.count; i++) order[i] = i, places[i] = at, at += cached.chunks[i].length;
		qsort(order, cached.count, sizeof order[0], by_sum);
	} else {
		cached.count = 0;
	}
	memset(needed, 0, sizeof needed);
	for (u32 i = first; i < offer.count; i++)
		if (in_cache(&offer.chunks[i], order, places) < 0) needed[i / 8] |= 1 << i % 8;
	received(place, offer.size, 0);
	if (!tell(NEED, needed, (offer.count + 7) / 8)) goto lost;

	for (u32 i = first; i < offer.count; i++) {
		const Chunk *chunk = &offer.chunks[i];
		bool from_pc = needed[i / 8] >> i % 8 & 1;
		if (app.quit || app.woke) goto lost;
		if (from_pc) {
			u32 number;
			if (!TIMED(waited, hear(DATA, &length))) goto lost;
			memcpy(&number, frame, 4);
			if (length != 4 + chunk->length || number != i) goto lost;
			memcpy(piece, frame + 4, chunk->length);
		} else {
			*error = TIMED(read, read_ahead(cache, in_cache(chunk, order, places), piece, chunk->length));
		}
		if (!*error && !TIMED(checked, good(chunk))) {
			*error = from_pc ? "A piece arrived damaged, trying again" : "The old copy was damaged, trying again without it";
			if (!from_pc) cache_drop();
		}
		if (!*error) *error = TIMED(written, write_behind(part, piece, chunk->length));
		if (*error) goto lost;
		place += chunk->length;
		arrived = i + 1;
		received(place, offer.size, from_pc ? chunk->length : 0);
		if (!report(2, place, offer.size, false)) goto lost;
	}
	if (cache) FSFILE_Close(cache);
	arrived = 0;
	if ((*error = write_behind_end(part))) {
		FSFILE_Close(part);
		return false;
	}
	*error = part_finish(part);
	return !*error;

lost:
	if (cache) FSFILE_Close(cache);
	if (write_behind_end(part)) arrived = 0;   // what is on the card is looked at anew then
	FSFILE_Flush(part);
	FSFILE_Close(part);
	return false;
}

// ---- the save

/// asks the player whether to install although there is no backup
static bool ask_without(const char *why)
{
	say(true, "%s", why);
	LightLock_Lock(&app.lock);
	app.answer = 0;
	LightLock_Unlock(&app.lock);
	set_phase(ASKING_SAVE, 0, 0);
	for (u64 start = now(); !app.answer && now() - start < ASK_TIME; svcSleepThread(50000000)) {
		if (app.quit) return false;
		if (connection >= 0 && (app.woke || !report(1, 0, 0, false))) return false;
	}
	return app.answer == 1;
}

/// before anything is installed: a backup of the save, or the player's word that it goes without. False: do not install
static bool save_first(void)
{
	if (backed_up) return true;
	set_phase(BACKING_UP, 0, 0);
	const char *error = save_backup(&backup);
	backed_up = !error || ask_without(error);   // asked once
	if (backed_up) {
		LightLock_Lock(&app.lock);
		app.message[0] = 0;
		LightLock_Unlock(&app.lock);
	}
	return backed_up;
}

static const char no_backup[] = "Not installed, because your save could not be backed up";

/// SELECT on the 3DS
static void back_up_now(void)
{
	set_phase(BACKING_UP, 0, 0);
	const char *error = save_backup(&backup);
	backed_up |= !error;
	if (error) say(true, "%s", error);
	else if (!backup.count) say(false, "The game has no save yet");
	else say(false, "%s: saves/%s", backup.same ? "This save is backed up already" : "Your save is backed up", backup.folder);
}

/// the PC's message SAVES: makes the backup and sends it. False: the session ends
static bool saves(bool for_install)
{
	struct { u8 kind, sha[SHA_SIZE]; char words[160]; } __attribute__((packed)) done = {SAVED};
	Sha whole;
	set_phase(BACKING_UP, 0, 0);
	const char *error = save_backup(&backup);
	sha_start(&whole);
	if (error) {
		snprintf(done.words, sizeof done.words, "%s", error);
		done.kind = SAVE_FAILED;
		if (for_install) {
			if (!goes_without && !(goes_without = ask_without(done.words))) {
				say(true, "%s", no_backup);
				result(DONE_REFUSED, no_backup);
				return false;
			}
			done.kind = WITHOUT_SAVE;
			backed_up = true;
		}
	} else {
		backed_up = true;
		if (!backup.count) done.kind = NO_SAVE;
		else memcpy(done.words, backup.folder, sizeof backup.folder);
		for (u32 i = 0; i < backup.count; i++) {
			const SaveFile *file = &backup.files[i];
			u32 at = 0;
			do {   // a file longer than a message goes on in the next one of the same name
				u32 part = file->size - at < MAX_CHUNK - NAME_SIZE ? file->size - at : MAX_CHUNK - NAME_SIZE;
				memcpy(piece, file->name, NAME_SIZE);
				const char *unread = part ? save_read(&backup, i, at, piece + NAME_SIZE, part) : NULL;
				if (unread) {
					say(true, "%s", unread);
					result(DONE_FAILED, unread);
					return false;
				}
				sha_add(&whole, piece, NAME_SIZE + part);
				if (!tell(SAVE_FILE, piece, NAME_SIZE + part)) return false;
				at += part;
			} while (at < file->size);
		}
	}
	sha_end(&whole, done.sha);
	if (error) say(true, "%s", error);
	else if (!backup.count) say(false, "The game has no save yet");
	else say(false, "Your save is backed up: saves/%s", backup.folder);
	return tell(SAVES_DONE, &done, sizeof done);
}

static void install(void)
{
	if (!save_first()) {
		say(true, "%s. Press Y to try again.", no_backup);
		return;
	}
	// HOME and the lid wait: the system may not be interrupted between deleting the old update and finishing the new one
	aptSetHomeAllowed(false);
	aptSetSleepAllowed(false);
	set_phase(INSTALLING, 0, 1);
	if (connection >= 0) report(3, 0, 1, true);
	const char *error = TIMED(installed, install_cache(installing));
	aptSetSleepAllowed(true);
	aptSetHomeAllowed(true);
	if (error) say(true, "%s. Press Y to install the copy on the SD card again.", error);
	else say(false, "%s is installed", state.installed_name);
	char words[160];
	// the PC shows the build's name itself; this goes into its log
	snprintf(words, sizeof words, "SD card read %lu s, checked %lu s, written %lu s, waited for the PC %lu s, installed %lu s", (unsigned long)(spent.read / 1000),
	         (unsigned long)(spent.checked / 1000), (unsigned long)(spent.written / 1000), (unsigned long)(spent.waited / 1000), (unsigned long)(spent.installed / 1000));
	if (connection >= 0) result(error ? DONE_FAILED : DONE_INSTALLED, error ? error : words);
	LightLock_Lock(&app.lock);
	app.have_cache = cache_table(&cached);
	LightLock_Unlock(&app.lock);
}

// ---- a newer version of this program

/// the HMAC of a message of the PC whose content begins with it
static bool signed_by_pc(const u8 *key, const char *what, u32 length)
{
	u8 sum[SHA_SIZE];
	Hmac hmac;
	if (length < SHA_SIZE) return false;
	hmac_start(&hmac, key);
	hmac_add(&hmac, what, strlen(what));
	hmac_add(&hmac, pc.nonce, ID_SIZE);
	hmac_add(&hmac, own.nonce, ID_SIZE);
	hmac_add(&hmac, frame + SHA_SIZE, length - SHA_SIZE);
	hmac_end(&hmac, sum);
	return same_bytes(sum, frame, SHA_SIZE);
}

/// asks the player, and takes and installs it. True: the session goes on with the game's build
static bool update_self(const Newer *newer)
{
	static const char damaged[] = "The new version is too large";
	Handle file;
	u32 length;

	LightLock_Lock(&app.lock);
	// a name from the PC, as much of it as is a version
	snprintf(app.build, sizeof app.build, "%.*s", NAME_SIZE - 1, newer->name);
	app.answer = 0;
	app.message[0] = 0;
	LightLock_Unlock(&app.lock);
	set_phase(ASKING_SELF, 0, 0);
	for (u64 start = now(); !app.answer && now() - start < ASK_TIME; svcSleepThread(50000000))
		if (app.quit || app.woke || !report(1, 0, 0, false)) return false;
	u8 yes = app.answer == 1;
	if (!tell(ANSWER, &yes, 1)) return false;
	if (!yes) {
		declined = true;
		return true;
	}

	const char *error = newer->size && newer->size <= SELF_LARGEST ? self_start(newer->size, &file) : damaged;
	if (error) {
		say(true, "%s", error);
		result(DONE_FAILED, error);
		return false;
	}
	aptSetSleepAllowed(false);
	received(0, newer->size, 0);
	begin_reports(2, newer->size);
	u32 done = 0;
	for (u32 i = 0; done < newer->size; i++) {
		u32 number, part = newer->size - done < MAX_CHUNK ? newer->size - done : MAX_CHUNK;
		if (!hear(DATA, &length)) break;
		memcpy(&number, frame, 4);
		if (length != 4 + part || number != i) break;
		if ((error = write_at(file, done, frame + 4, part))) break;
		done += part;
		received(done, newer->size, part);
		if (!report(2, done, newer->size, false)) break;
	}
	if (done == newer->size) {
		aptSetHomeAllowed(false);
		set_phase(INSTALLING, 0, 1);
		report(3, 0, 1, true);
		error = self_install(file, newer->size, newer->sha, installing);
		aptSetHomeAllowed(true);
		if (!error) {
			say(false, "%s is installed, starting again", app.build);
			result(DONE_INSTALLED, app.build);
			app.restart = true;   // main.c ends the program and asks the system for it again
		}
	} else {
		self_drop(file);
	}
	aptSetSleepAllowed(true);
	if (error) {
		say(true, "%s", error);
		result(DONE_FAILED, error);
	} else if (done != newer->size && !app.quit) {
		say(true, "The connection ended. This version stays.");
	}
	return false;
}

static void session(void)
{
	u8 key[SHA_SIZE], sum[SHA_SIZE], id[SHA_SIZE];
	u32 length;
	const u8 *known;
	const char *error = NULL;
	u8 type;

	if (!hear(HELLO_PC, &length) || length != sizeof pc) return;
	memcpy(&pc, frame, sizeof pc);
	LightLock_Lock(&app.lock);
	memcpy(app.pc, pc.name, 32);
	app.pc[32] = 0;
	for (char *c = app.pc; *c; c++)
		if (*c < ' ') *c = '?';
	app.sent = 0;
	app.build[0] = 0;
	LightLock_Unlock(&app.lock);
	own.version = PROTOCOL;
	memcpy(own.id, state.device, ID_SIZE);
	random_bytes(own.nonce, ID_SIZE);
	known = pair_find(pc.id);
	own.known = known != NULL;
	memset(own.installed, 0, SHA_SIZE);
	if (update_present() && !state.pending) memcpy(own.installed, state.installed, SHA_SIZE);
	own.updater = declined ? NOT_WANTED : self_version();
	own.features = FEATURE_SAVES;
	if (!tell(HELLO_3DS, &own, sizeof own)) return;
	if (pc.version < UPDATES_SINCE) {
		say(true, "The port on %s is older than this program (" APP_VERSION "). Update the port.", app.pc);
		return;
	}
	if (known) {
		memcpy(key, known, SHA_SIZE);
	} else if (!ask(key)) {
		return;
	}
	if (!hear(AUTH_PC, &length) || length != SHA_SIZE) return;
	proof(key, "pc", sum);
	if (!same_bytes(sum, frame, SHA_SIZE)) {
		say(true, "%s could not prove who it is. X forgets all PCs, then allow it again.", app.pc);
		result(DONE_REFUSED, "Wrong key: press X on the 3DS and allow this PC again");
		return;
	}
	proof(key, "3ds", sum);
	if (!tell(AUTH_3DS, sum, SHA_SIZE)) return;

	if (!hear_any(&type, &length)) return;
	if (type == UPDATER) {
		Newer newer;
		if (length != SHA_SIZE + sizeof newer || !signed_by_pc(key, "updater", length)) return;
		memcpy(&newer, frame + SHA_SIZE, sizeof newer);
		// only with an installed version to replace, and only a newer one
		if (!own.updater || newer.version <= own.updater || !update_self(&newer)) return;
		LightLock_Lock(&app.lock);
		app.build[0] = 0;
		LightLock_Unlock(&app.lock);
		set_phase(WAIT_PC, 0, 0);
		if (!hear_any(&type, &length)) return;
	}
	if (pc.version != PROTOCOL) {
		say(true, "The port on %s is newer than this program (" APP_VERSION ") and had no newer one in its folder 3ds.", app.pc);
		result(DONE_REFUSED, "DBFusions Updater " APP_VERSION " is too old for this port");
		return;
	}
	if (type == SAVES) {
		if (length != SHA_SIZE + 2 || !signed_by_pc(key, "saves", length)) return;
		saves_keep(frame[SHA_SIZE]);
		if (!saves(frame[SHA_SIZE + 1])) return;
		set_phase(WAIT_PC, 0, 0);
		if (!hear_any(&type, &length)) return;   // it only wanted the backup
	}
	if (type != OFFER || !signed_by_pc(key, "offer", length)) return;
	memcpy(&offer, frame + SHA_SIZE, length - SHA_SIZE);
	if (!table_ok(&offer, length - SHA_SIZE)) {
		result(DONE_REFUSED, "The list of pieces is wrong");
		return;
	}
	table_id(&offer, id);
	if (!memcmp(id, own.installed, SHA_SIZE)) {
		say(false, "%s is the newest build", state.installed_name);
		result(DONE_ALREADY, state.installed_name);
		return;
	}
	if (!save_first()) {   // a port that does not know SAVES yet
		say(true, "%s", no_backup);
		result(DONE_REFUSED, no_backup);
		return;
	}
	LightLock_Lock(&app.lock);
	memcpy(app.build, offer.name, NAME_SIZE);
	app.message[0] = 0;
	LightLock_Unlock(&app.lock);
	set_phase(PREPARING, 0, offer.size);
	if (!begin_reports(4, offer.size)) return;
	aptSetSleepAllowed(false);
	bool whole = receive(&error);
	aptSetSleepAllowed(true);
	if (whole) {
		install();
	} else if (error) {
		say(true, "%s", error);
		result(DONE_FAILED, error);
	} else if (!app.quit) {
		say(true, "The connection ended. It goes on from here when the PC is back.");
	}
}

// ---- waiting

static int listener = -1, probes = -1;

static void net_close(void)
{
	if (listener >= 0) close(listener);
	if (probes >= 0) close(probes);
	listener = probes = -1;
	socExit();
}

static bool net_open(void)
{
	u32 wifi = 0;
	if (R_FAILED(ACU_GetWifiStatus(&wifi)) || !wifi) return false;
	if (R_FAILED(socInit(soc_memory, SOC_MEMORY))) return false;
	struct sockaddr_in here = {.sin_family = AF_INET, .sin_port = htons(PORT)};
#ifdef LOOPBACK   // tests in an emulator: no question from the PC's firewall
	here.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
#else
	here.sin_addr.s_addr = gethostid();
#endif
	listener = socket(AF_INET, SOCK_STREAM, 0);
	probes = socket(AF_INET, SOCK_DGRAM, 0);
	if (listener < 0 || probes < 0 || bind(listener, (struct sockaddr *)&here, sizeof here) || listen(listener, 1)) {
		net_close();
		return false;
	}
#ifndef LOOPBACK
	here.sin_addr.s_addr = INADDR_ANY;   // broadcasts do not reach a socket bound to one address
#endif
	if (bind(probes, (struct sockaddr *)&here, sizeof here)) {
		net_close();
		return false;
	}
#ifdef LOOPBACK   // the emulator has none: an example, for the pictures in the wiki
	struct in_addr address = {htonl(0xC0A80114)};   // 192.168.1.20
#else
	struct in_addr address = {gethostid()};
#endif
	LightLock_Lock(&app.lock);
	snprintf(app.address, sizeof app.address, "%s", inet_ntoa(address));
	LightLock_Unlock(&app.lock);
	return true;
}

static void answer_probe(void)
{
	char words[16];
	struct sockaddr_in from;
	socklen_t size = sizeof from;
	ssize_t length = recvfrom(probes, words, sizeof words, 0, (struct sockaddr *)&from, &size);
	if (length != 6 || memcmp(words, "DBFU?", 5)) return;
	u8 answer[6 + ID_SIZE] = {'D', 'B', 'F', 'U', '!', PROTOCOL};
	memcpy(answer + 6, state.device, ID_SIZE);
	sendto(probes, answer, sizeof answer, 0, (struct sockaddr *)&from, sizeof from);
}

/// The PC hangs up when it has the result. Closing before that can lose it, and the PC waited for minutes at 100 % when this program
/// restarted into its new version (user, 2026-12-26). A PC that is gone is not waited for longer than this
static void last_words(void)
{
	u8 rest[256];
	shutdown(connection, SHUT_WR);   // nothing more comes from here
	for (u64 since = now(); now() - since < LAST_WORDS_TIME;) {
		if (!ready(connection, POLLIN, 100)) continue;
		ssize_t got = recv(connection, rest, sizeof rest, 0);
		if (got == 0 || (got < 0 && errno != EAGAIN && errno != EWOULDBLOCK)) break;
	}
}

static void serve(void)
{
	struct sockaddr_in from;
	socklen_t size = sizeof from;
	connection = accept(listener, (struct sockaddr *)&from, &size);
	if (connection < 0) return;
	fcntl(connection, F_SETFL, fcntl(connection, F_GETFL, 0) | O_NONBLOCK);
	int room = 0x8000;
	setsockopt(connection, SOL_SOCKET, SO_RCVBUF, &room, sizeof room);
	session();
	last_words();
	LightLock_Lock(&sending);
	beats = false;
	close(connection);
	connection = -1;
	LightLock_Unlock(&sending);
	set_phase(WAIT_PC, 0, 0);
}

void net_thread(void *unused)
{
	bool open = false;
	s32 priority = 0x30;
	LightLock_Init(&sending);
	svcGetThreadPriority(&priority, CUR_THREAD_HANDLE);
	// goes before this thread, which may be busy with a checksum. Without it there are only the usual reports
	Thread beat = threadCreate(beat_thread, NULL, 0x2000, priority - 1, -2, false);
	soc_memory = memalign(0x1000, SOC_MEMORY);
	const char *error = store_open();
	if (error || !soc_memory) {
		say(true, "%s", error ? error : "Not enough memory");
		goto end;
	}
	LightLock_Lock(&app.lock);
	app.have_cache = cache_table(&cached);
	LightLock_Unlock(&app.lock);
	if (state.pending && app.have_cache) install();   // the last one was interrupted
	else if (state.pending) say(true, "The last update was not finished. Send it from the PC again before you play.");
	while (!app.quit && !app.restart) {
		if (app.back_up) {
			app.back_up = false;
			back_up_now();
		}
		if (app.install_again) {
			app.install_again = false;
			install();
		}
		if (open && app.woke) {   // sleep mode ended all connections
			net_close();
			open = false;
		}
		app.woke = false;
		if (!open && !(open = net_open())) {
			set_phase(WAIT_WIFI, 0, 0);
			svcSleepThread(1000000000);
			continue;
		}
		set_phase(WAIT_PC, 0, 0);
		struct pollfd both[2] = {{listener, POLLIN, 0}, {probes, POLLIN, 0}};
		int count = poll(both, 2, 250);
		u32 wifi = 0;
		if (count < 0 || (both[0].revents | both[1].revents) & (POLLERR | POLLNVAL) || (!count && (R_FAILED(ACU_GetWifiStatus(&wifi)) || !wifi))) {
			net_close();
			open = false;
			continue;
		}
		if (both[1].revents & POLLIN) answer_probe();
		if (both[0].revents & POLLIN) serve();
	}
	if (open) net_close();
end:
	if (beat) {
		beats = false;
		while (!app.quit) svcSleepThread(100000000);   // it runs as long as the program does
		threadJoin(beat, U64_MAX);
		threadFree(beat);
	}
}

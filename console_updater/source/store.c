// The SD card folder and installing. The order of steps matters: a build is complete and checked on the SD card, and `pending`
// is saved, before the installed update is deleted. After a power cut the program goes on from there.
#include <stddef.h>
#include <stdio.h>
#include "app.h"

#define STATE_MAGIC 0x31554244      // "DBU1"
#define PAIRS 8

State state;
static struct { u8 id[ID_SIZE], key[SHA_SIZE]; } pairs[PAIRS];   // newest first, an id of zeros: free
static FS_Archive sd;
static u8 buffer[BLOCK] __attribute__((aligned(0x1000)));    // installing, and write_behind before that

static FS_Path at(const char *path) { return fsMakePath(PATH_ASCII, path); }

const char *problem(const char *what, Result code)
{
	static char words[96];
	snprintf(words, sizeof words, "%s (error %08lX)", what, (unsigned long)code);
	return words;
}

const char *read_at(Handle file, u64 place, void *data, u32 length)
{
	u32 got = 0;
	Result code = FSFILE_Read(file, &got, place, data, length);
	return R_FAILED(code) || got != length ? problem("The SD card could not be read", code) : NULL;
}

const char *write_at(Handle file, u64 place, const void *data, u32 length)
{
	u32 put = 0;
	Result code = FSFILE_Write(file, &put, place, data, length, 0);
	return R_FAILED(code) || put != length ? problem("The SD card could not be written", code) : NULL;
}

// ---- whole blocks. Pieces have any length and begin anywhere, and the system seems to read and write what is not aligned with the card's
// sectors very slowly: putting a build of 88 MB together from the old one took 1298 s, installing the same file, in whole blocks, 82 s (the
// user's 3DS, 2026-12-30). So reading gets the block around a piece and keeps it for the next one, and writing waits until a block is full.

static u8 ahead[BLOCK] __attribute__((aligned(0x1000)));
static u64 ahead_at;
static u32 ahead_length;
static u64 behind_at;
static u32 behind_length;           // the block that is being filled is `buffer`

void blocks_forget(void) { ahead_length = behind_length = 0; }

const char *read_ahead(Handle file, u64 place, void *data, u32 length)
{
	u8 *out = data;
	while (length) {
		if (place < ahead_at || place >= ahead_at + ahead_length) {
			ahead_at = place - place % BLOCK;
			ahead_length = 0;
			Result code = FSFILE_Read(file, &ahead_length, ahead_at, ahead, BLOCK);   // the last one of a file is shorter
			if (R_FAILED(code) || place >= ahead_at + ahead_length) {
				ahead_length = 0;
				return problem("The SD card could not be read", code);
			}
		}
		u32 from = place - ahead_at, part = ahead_length - from < length ? ahead_length - from : length;
		memcpy(out, ahead + from, part);
		out += part, place += part, length -= part;
	}
	return NULL;
}

const char *write_behind_start(Handle file, u64 place)
{
	behind_at = place - place % BLOCK;
	behind_length = 0;
	const char *error = place % BLOCK ? read_at(file, behind_at, buffer, place % BLOCK) : NULL;   // what an earlier connection brought
	if (!error) behind_length = place % BLOCK;
	return error;
}

const char *write_behind(Handle file, const void *data, u32 length)
{
	const u8 *from = data;
	while (length) {
		u32 part = BLOCK - behind_length < length ? BLOCK - behind_length : length;
		memcpy(buffer + behind_length, from, part);
		behind_length += part, from += part, length -= part;
		if (behind_length < BLOCK) break;
		const char *error = write_at(file, behind_at, buffer, BLOCK);
		if (error) return error;
		behind_at += BLOCK;
		behind_length = 0;
	}
	return NULL;
}

const char *write_behind_end(Handle file)
{
	const char *error = behind_length ? write_at(file, behind_at, buffer, behind_length) : NULL;
	behind_length = 0;
	return error;
}

bool load(const char *path, void *data, u32 most, u32 *length)
{
	Handle file;
	u64 size = 0;
	if (R_FAILED(FSUSER_OpenFile(&file, sd, at(path), FS_OPEN_READ, 0))) return false;
	bool ok = R_SUCCEEDED(FSFILE_GetSize(file, &size)) && size <= most && !read_at(file, 0, data, size);
	FSFILE_Close(file);
	*length = size;
	return ok;
}

// written beside the old file and then exchanged, so there always is a whole one
const char *save(const char *path, const void *data, u32 length)
{
	Handle file;
	FSUSER_DeleteFile(sd, at(FOLDER "/new.tmp"));
	Result code = FSUSER_OpenFile(&file, sd, at(FOLDER "/new.tmp"), FS_OPEN_WRITE | FS_OPEN_CREATE, 0);
	if (R_FAILED(code)) return problem("The SD card could not be written", code);
	const char *error = write_at(file, 0, data, length);
	FSFILE_Flush(file);
	FSFILE_Close(file);
	if (error) return error;
	FSUSER_DeleteFile(sd, at(path));
	code = FSUSER_RenameFile(sd, at(FOLDER "/new.tmp"), sd, at(path));
	return R_FAILED(code) ? problem("The SD card could not be written", code) : NULL;
}

void random_bytes(u8 *out, size_t length)
{
	// the system's generator, and the clock at this moment in case it refuses
	struct { u8 system[SHA_SIZE]; u64 ticks, time; u32 round; } seed;
	memset(&seed, 0, sizeof seed);
	if (R_SUCCEEDED(psInit())) {
		PS_GenerateRandomBytes(seed.system, sizeof seed.system);
		psExit();
	}
	for (seed.round = 0; length; seed.round++) {
		u8 block[SHA_SIZE];
		seed.ticks = svcGetSystemTick();
		seed.time = osGetTime();
		sha256(&seed, sizeof seed, block);
		size_t part = length < SHA_SIZE ? length : SHA_SIZE;
		memcpy(out, block, part);
		out += part, length -= part;
	}
}

const char *state_save(void) { return save(FOLDER "/state.bin", &state, sizeof state); }

const char *store_open(void)
{
	u32 length;
	Result code = FSUSER_OpenArchive(&sd, ARCHIVE_SDMC, fsMakePath(PATH_EMPTY, ""));
	if (R_FAILED(code)) return problem("There is no SD card", code);
	FSUSER_CreateDirectory(sd, at("/3ds"), 0);
	FSUSER_CreateDirectory(sd, at(FOLDER), 0);
	saves_open(sd);
	if (!load(FOLDER "/pairs.bin", pairs, sizeof pairs, &length) || length != sizeof pairs) memset(pairs, 0, sizeof pairs);
	if (load(FOLDER "/state.bin", &state, sizeof state, &length) && length == sizeof state && state.magic == STATE_MAGIC) {
		state.installed_name[NAME_SIZE - 1] = 0;
		return NULL;
	}
	memset(&state, 0, sizeof state);
	state.magic = STATE_MAGIC;
	random_bytes(state.device, ID_SIZE);
	return state_save();
}

const u8 *pair_find(const u8 id[ID_SIZE])
{
	static const u8 none[ID_SIZE];
	if (!memcmp(id, none, ID_SIZE)) return NULL;
	for (int i = 0; i < PAIRS; i++)
		if (!memcmp(pairs[i].id, id, ID_SIZE)) return pairs[i].key;
	return NULL;
}

const char *pair_add(const u8 id[ID_SIZE], const u8 key[SHA_SIZE])
{
	int i = 0;
	while (i < PAIRS - 1 && memcmp(pairs[i].id, id, ID_SIZE)) i++;   // its old place, or the oldest
	memmove(pairs + 1, pairs, i * sizeof pairs[0]);
	memcpy(pairs[0].id, id, ID_SIZE);
	memcpy(pairs[0].key, key, SHA_SIZE);
	return save(FOLDER "/pairs.bin", pairs, sizeof pairs);
}

void pairs_forget(void)
{
	memset(pairs, 0, sizeof pairs);
	FSUSER_DeleteFile(sd, at(FOLDER "/pairs.bin"));
}

// ---- lists of pieces

size_t table_size(const Table *table) { return offsetof(Table, chunks) + table->count * sizeof(Chunk); }

bool table_ok(const Table *table, size_t size)
{
	u64 sum = 0;
	if (size < offsetof(Table, chunks) || !table->count || table->count > MAX_CHUNKS || size != table_size(table)) return false;
	for (u32 i = 0; i < table->count; i++) {
		if (!table->chunks[i].length || table->chunks[i].length > MAX_CHUNK) return false;
		sum += table->chunks[i].length;
	}
	return sum == table->size && !table->name[NAME_SIZE - 1];
}

void table_id(const Table *table, u8 id[SHA_SIZE]) { sha256(table->chunks, table->count * sizeof(Chunk), id); }

static bool load_table(const char *path, Table *table)
{
	u32 length;
	return load(path, table, sizeof *table, &length) && table_ok(table, length);
}
bool cache_table(Table *table) { return load_table(FOLDER "/cache.tbl", table); }
bool part_table(Table *table) { return load_table(FOLDER "/part.tbl", table); }

void cache_drop(void) { FSUSER_DeleteFile(sd, at(FOLDER "/cache.tbl")); }

const char *open_cache(Handle *file)
{
	Result code = FSUSER_OpenFile(file, sd, at(FOLDER "/cache.cia"), FS_OPEN_READ, 0);
	return R_FAILED(code) ? problem("The copy on the SD card is gone", code) : NULL;
}

static u64 free_space(void)
{
	FS_ArchiveResource room;
	return R_SUCCEEDED(FSUSER_GetSdmcArchiveResource(&room)) ? (u64)room.freeClusters * room.clusterSize : 0;
}

const char *part_start(const Table *table, bool resume, Handle *file)
{
	if (!resume) {
		FSUSER_DeleteFile(sd, at(FOLDER "/part.tbl"));
		FSUSER_DeleteFile(sd, at(FOLDER "/part.cia"));
		u64 needed = 2 * table->size + (8 << 20);   // this copy and the installed title, the old one of which goes only later
		if (free_space() < needed) {
			static char words[96];
			snprintf(words, sizeof words, "The SD card needs %lu MB of free space", (unsigned long)(needed >> 20));
			return words;
		}
	}
	Result code = FSUSER_OpenFile(file, sd, at(FOLDER "/part.cia"), FS_OPEN_READ | FS_OPEN_WRITE | FS_OPEN_CREATE, 0);
	if (R_FAILED(code)) return problem("The SD card could not be written", code);
	const char *error = resume ? NULL : save(FOLDER "/part.tbl", table, table_size(table));
	if (!error && R_FAILED(code = FSFILE_SetSize(*file, table->size))) error = problem("The SD card could not be written", code);
	if (error) FSFILE_Close(*file);
	return error;
}

const char *part_finish(Handle file)
{
	FSFILE_Flush(file);
	FSFILE_Close(file);
	// without its list a copy counts as not there, so the list goes first and comes last
	FSUSER_DeleteFile(sd, at(FOLDER "/cache.tbl"));
	FSUSER_DeleteFile(sd, at(FOLDER "/cache.cia"));
	Result code = FSUSER_RenameFile(sd, at(FOLDER "/part.cia"), sd, at(FOLDER "/cache.cia"));
	if (R_SUCCEEDED(code)) code = FSUSER_RenameFile(sd, at(FOLDER "/part.tbl"), sd, at(FOLDER "/cache.tbl"));
	if (R_FAILED(code)) return problem("The SD card could not be written", code);
	state.pending = 1;
	return state_save();
}

// ---- this program's own update. Until the system finishes the install, the old version stays as it is

u16 self_version(void)
{
	AM_TitleInfo info;
	u64 title = SELF_TITLE;
	return R_SUCCEEDED(AM_GetTitleInfo(MEDIATYPE_SD, 1, &title, &info)) ? info.version : 0;
}

const char *self_start(u32 size, Handle *file)
{
	FSUSER_DeleteFile(sd, at(FOLDER "/self.cia"));
	Result code = FSUSER_OpenFile(file, sd, at(FOLDER "/self.cia"), FS_OPEN_READ | FS_OPEN_WRITE | FS_OPEN_CREATE, 0);
	if (R_FAILED(code)) return problem("The SD card could not be written", code);
	if (R_FAILED(code = FSFILE_SetSize(*file, size))) {
		self_drop(*file);
		return problem("The SD card could not be written", code);
	}
	return NULL;
}

void self_drop(Handle file)
{
	FSFILE_Close(file);
	FSUSER_DeleteFile(sd, at(FOLDER "/self.cia"));
}

static const char *copy_into(Handle cia, Handle file, u64 size, void (*progress)(u64, u64));

const char *self_install(Handle file, u32 size, const u8 sha[SHA_SIZE], void (*progress)(u64, u64))
{
	AM_TitleInfo info;
	Handle cia;
	u8 sum[SHA_SIZE];
	Sha whole;
	const char *error = NULL;
	FSFILE_Flush(file);
	// what is checked is what the card gives back, not what was received
	sha_start(&whole);
	for (u32 done = 0, part; !error && done < size; done += part) {
		part = size - done < sizeof buffer ? size - done : sizeof buffer;
		if (!(error = read_at(file, done, buffer, part))) sha_add(&whole, buffer, part);
	}
	sha_end(&whole, sum);
	if (!error && memcmp(sum, sha, SHA_SIZE)) error = "The new version arrived damaged";
	if (!error) {
		Result code = AM_GetCiaFileInfo(MEDIATYPE_SD, &info, file);
		if (R_FAILED(code)) error = problem("The new version is not an installable file", code);
		else if (info.titleID != SELF_TITLE) error = "The new version is another program";
	}
	if (!error) {
		// the old title is not deleted first: a higher version replaces it, and until then it stays
		Result code = AM_StartCiaInstall(MEDIATYPE_SD, &cia);
		if (R_FAILED(code)) error = problem("The system did not start the installation", code);
		else if ((error = copy_into(cia, file, size, progress))) AM_CancelCIAInstall(cia);
		else if (R_FAILED(code = AM_FinishCiaInstall(cia))) error = problem("The system did not finish the installation", code);
	}
	self_drop(file);
	return error;
}

// ---- titles

static u64 title_size(FS_MediaType place, u64 title)
{
	AM_TitleInfo info;
	return R_SUCCEEDED(AM_GetTitleInfo(place, 1, &title, &info)) ? info.size : 0;
}

bool update_present(void)
{
	static const u8 none[SHA_SIZE];
	return memcmp(state.installed, none, SHA_SIZE) && state.installed_size && title_size(MEDIATYPE_SD, UPDATE_TITLE) == state.installed_size;
}

bool game_place(FS_MediaType *place)
{
	u64 title = 0;
	u32 count = 0;
	bool card = false;
	if (title_size(MEDIATYPE_SD, GAME_TITLE)) {
		*place = MEDIATYPE_SD;
		return true;
	}
	*place = MEDIATYPE_GAME_CARD;
	return R_SUCCEEDED(FSUSER_CardSlotIsInserted(&card)) && card && R_SUCCEEDED(AM_GetTitleList(&count, MEDIATYPE_GAME_CARD, 1, &title)) &&
	       count == 1 && title == GAME_TITLE;
}

static const char *copy_into(Handle cia, Handle file, u64 size, void (*progress)(u64, u64))
{
	for (u64 done = 0; done < size;) {
		u32 part = size - done < sizeof buffer ? size - done : sizeof buffer, put = 0;
		const char *error = read_at(file, done, buffer, part);
		if (error) return error;
		Result code = FSFILE_Write(cia, &put, done, buffer, part, 0);
		if (R_FAILED(code) || put != part) return problem("The system refused the update", code);
		done += part;
		progress(done, size);
	}
	return NULL;
}

const char *install_cache(void (*progress)(u64, u64))
{
	static Table table;
	AM_TitleInfo info;
	Handle file, cia;
	u64 size = 0;
	if (!cache_table(&table)) return "There is no whole copy on the SD card";
	const char *error = open_cache(&file);
	if (error) return error;
	// nothing is deleted before the copy is known to be the right title
	Result code = AM_GetCiaFileInfo(MEDIATYPE_SD, &info, file);
	if (R_FAILED(code)) error = problem("The copy is not an installable file", code);
	else if (info.titleID != UPDATE_TITLE) error = "The copy is not the game's update";
	else if (R_FAILED(FSFILE_GetSize(file, &size)) || size != table.size) error = "The copy on the SD card is not whole";
	if (error) {
		FSFILE_Close(file);
		return error;
	}
	memset(state.installed, 0, SHA_SIZE);
	state.pending = 1;
	if ((error = state_save())) {
		FSFILE_Close(file);
		return error;
	}
	// the system does not put a title over one of the same version. Both fail when no update was there
	AM_DeleteTitle(MEDIATYPE_SD, UPDATE_TITLE);
	AM_DeleteTicket(UPDATE_TITLE);
	code = AM_StartCiaInstall(MEDIATYPE_SD, &cia);
	if (R_FAILED(code)) error = problem("The system did not start the installation", code);
	else if ((error = copy_into(cia, file, size, progress))) AM_CancelCIAInstall(cia);
	else if (R_FAILED(code = AM_FinishCiaInstall(cia))) error = problem("The system did not finish the installation", code);
	FSFILE_Close(file);
	if (error) return error;
	state.installed_size = title_size(MEDIATYPE_SD, UPDATE_TITLE);
	if (!state.installed_size) return "The update is not there after installing it";
	table_id(&table, state.installed);
	memcpy(state.installed_name, table.name, NAME_SIZE);
	state.pending = 0;
	return state_save();
}

// Backups of the game's save, made before anything is installed. The save is opened for reading only and nothing is ever written to it:
// putting a copy back is the player's to do, with a save manager.
#include <stdio.h>
#include <stdlib.h>
#include "app.h"

#define SAVES FOLDER "/saves"
#define UNFINISHED SAVES "/unfinished"
#define KEEP FOLDER "/keep.bin"
#define KEPT_AT_FIRST 10
#define MOST_COPIES 256              // folders looked at, more than MOST_KEPT
#define STAMP 19                     // 2026-12-26_18-05-09
#define DAYS_TO_1970 25567           // the 3DS counts from 1900
#define NOT_FORMATTED 340            // the description in the system's error for a save that was never made

static FS_Archive sd;
static u8 block[0x4000];
static char names[MOST_COPIES][STAMP + 1];

static FS_Path at(const char *path) { return fsMakePath(PATH_ASCII, path); }

void saves_open(FS_Archive card)
{
	sd = card;
	FSUSER_CreateDirectory(sd, at(SAVES), 0);
}

static u8 kept(void)
{
	u8 count = 0;
	u32 length;
	return load(KEEP, &count, 1, &length) && length == 1 && count && count <= MOST_KEPT ? count : KEPT_AT_FIRST;
}

void saves_keep(u8 count)
{
	if (count && count <= MOST_KEPT && count != kept()) save(KEEP, &count, 1);
}

/// the time as the 3DS shows it, sorts as text
static void stamp(char out[STAMP + 1])
{
	u64 seconds = osGetTime() / 1000;
	u32 rest = seconds % 86400;
	// days to a date in the calendar with years that begin in March (Howard Hinnant, chrono-compatible date algorithms)
	u32 z = seconds / 86400 - DAYS_TO_1970 + 719468, era = z / 146097, doe = z - era * 146097;
	u32 yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365, doy = doe - (365 * yoe + yoe / 4 - yoe / 100), mp = (5 * doy + 2) / 153;
	u32 day = doy - (153 * mp + 2) / 5 + 1, month = mp < 10 ? mp + 3 : mp - 9, year = yoe + era * 400 + (month <= 2);
	snprintf(out, STAMP + 1, "%04lu-%02lu-%02lu_%02lu-%02lu-%02lu", (unsigned long)(year % 10000), (unsigned long)(month % 100), (unsigned long)(day % 100),
	         (unsigned long)(rest / 3600), (unsigned long)(rest / 60 % 60), (unsigned long)(rest % 60));
}

/// makes the time later than another one, by counting its digits up. Backups go by their names, so one made after the clock was set back
/// would be taken for the oldest and deleted first
static void after(char name[STAMP + 1], const char *other)
{
	if (strcmp(name, other) > 0) return;
	memcpy(name, other, STAMP + 1);
	for (int i = STAMP - 1; i >= 0; i--) {
		if (name[i] < '0' || name[i] > '9') continue;
		if (name[i]++ < '9') return;
		name[i] = '0';
	}
}

/// a folder this program made. Others, like a copy the player renamed to keep it, are neither counted nor deleted
static bool is_ours(const u16 *name)
{
	static const char like[] = "0000-00-00_00-00-00";
	for (int i = 0; i < STAMP; i++)
		if (like[i] == '0' ? name[i] < '0' || name[i] > '9' : name[i] != like[i]) return false;
	return !name[STAMP];
}

static int by_name(const void *a, const void *b) { return strcmp(a, b); }

/// the copies, the oldest first
static u32 copies(void)
{
	static FS_DirectoryEntry entry;
	Handle folder;
	u32 count = 0, got = 0;
	if (R_FAILED(FSUSER_OpenDirectory(&folder, sd, at(SAVES)))) return 0;
	while (count < MOST_COPIES && R_SUCCEEDED(FSDIR_Read(folder, &got, 1, &entry)) && got) {
		if (!(entry.attributes & FS_ATTRIBUTE_DIRECTORY) || !is_ours(entry.name)) continue;
		for (int i = 0; i <= STAMP; i++) names[count][i] = entry.name[i];
		count++;
	}
	FSDIR_Close(folder);
	qsort(names, count, sizeof names[0], by_name);
	return count;
}

/// reads a whole file for its checksum, and writes it to `copy` when there is one
static const char *read_whole(Handle file, u32 size, Handle copy, u8 sha[SHA_SIZE])
{
	Sha sum;
	sha_start(&sum);
	for (u32 done = 0, part; done < size; done += part) {
		u32 got = 0;
		part = size - done < sizeof block ? size - done : sizeof block;
		Result code = FSFILE_Read(file, &got, done, block, part);
		if (R_FAILED(code) || got != part) return problem("The save could not be read", code);
		const char *error = copy ? write_at(copy, done, block, part) : NULL;
		if (error) return error;
		sha_add(&sum, block, part);
	}
	sha_end(&sum, sha);
	return NULL;
}

static const char *open_save_file(FS_Archive archive, const char *name, Handle *file)
{
	u16 path[NAME_SIZE + 1] = {'/'};
	for (int i = 0; name[i]; i++) path[i + 1] = name[i];
	Result code = FSUSER_OpenFile(file, archive, fsMakePath(PATH_UTF16, path), FS_OPEN_READ, 0);
	return R_FAILED(code) ? problem("The save could not be read", code) : NULL;
}

/// what is in the save, with checksums. The game keeps its files side by side, without folders
static const char *list_save(FS_Archive archive, Backup *backup)
{
	static FS_DirectoryEntry entry;
	static const u16 root[] = {'/', 0};
	Handle folder;
	u32 got = 0;
	const char *error = NULL;
	Result code = FSUSER_OpenDirectory(&folder, archive, fsMakePath(PATH_UTF16, root));
	if (R_FAILED(code)) return problem("The save could not be read", code);
	while (!error && R_SUCCEEDED(code = FSDIR_Read(folder, &got, 1, &entry)) && got) {
		if (backup->count == MOST_SAVE_FILES) {
			error = "The save has more files than this program knows";
			break;
		}
		SaveFile *file = &backup->files[backup->count];
		int length = 0;
		while (length < NAME_SIZE && entry.name[length] > ' ' && entry.name[length] < 0x7F && entry.name[length] != '/') file->name[length] = entry.name[length], length++;
		if (entry.attributes & FS_ATTRIBUTE_DIRECTORY || !length || length == NAME_SIZE || entry.name[length])
			error = "The save holds something this program does not know";
		else file->name[length] = 0, file->size = entry.fileSize, backup->count++;
	}
	if (!error && R_FAILED(code)) error = problem("The save could not be read", code);
	FSDIR_Close(folder);
	for (u32 i = 0; !error && i < backup->count; i++) {
		Handle file;
		if ((error = open_save_file(archive, backup->files[i].name, &file))) break;
		error = read_whole(file, backup->files[i].size, 0, backup->files[i].sha);
		FSFILE_Close(file);
	}
	return error;
}

/// is this file of a copy on the card what the save has?
static bool same_file(const char *folder, const SaveFile *wanted)
{
	char path[sizeof SAVES + STAMP + NAME_SIZE + 4];
	Handle file;
	u64 size = 0;
	u8 sha[SHA_SIZE];
	snprintf(path, sizeof path, "%s/%s", folder, wanted->name);
	if (R_FAILED(FSUSER_OpenFile(&file, sd, at(path), FS_OPEN_READ, 0))) return false;
	bool same = R_SUCCEEDED(FSFILE_GetSize(file, &size)) && size == wanted->size && !read_whole(file, size, 0, sha) && !memcmp(sha, wanted->sha, SHA_SIZE);
	FSFILE_Close(file);
	return same;
}

static bool same_copy(const char *folder, const Backup *backup)
{
	static FS_DirectoryEntry entry;
	Handle list;
	u32 count = 0, got = 0;
	if (R_FAILED(FSUSER_OpenDirectory(&list, sd, at(folder)))) return false;
	while (R_SUCCEEDED(FSDIR_Read(list, &got, 1, &entry)) && got) count++;
	FSDIR_Close(list);
	for (u32 i = 0; i < backup->count; i++)
		if (!same_file(folder, &backup->files[i])) return false;
	return count == backup->count;
}

static const char *copy_file(FS_Archive archive, const SaveFile *wanted)
{
	char path[sizeof UNFINISHED + NAME_SIZE + 1];
	Handle from, to;
	u8 sha[SHA_SIZE];
	snprintf(path, sizeof path, UNFINISHED "/%s", wanted->name);
	const char *error = open_save_file(archive, wanted->name, &from);
	if (error) return error;
	Result code = FSUSER_OpenFile(&to, sd, at(path), FS_OPEN_WRITE | FS_OPEN_CREATE, 0);
	if (R_FAILED(code)) {
		error = problem("The backup could not be written", code);
	} else {
		error = read_whole(from, wanted->size, to, sha);
		FSFILE_Flush(to);
		FSFILE_Close(to);
	}
	FSFILE_Close(from);
	return error;
}

static const char *copy_save(FS_Archive archive, Backup *backup)
{
	char path[sizeof SAVES + STAMP + 2];
	u32 count = copies();
	if (count) {
		snprintf(path, sizeof path, SAVES "/%s", names[count - 1]);
		if ((backup->same = same_copy(path, backup))) {
			memcpy(backup->folder, names[count - 1], STAMP + 1);
			return NULL;
		}
	}
	FSUSER_DeleteDirectoryRecursively(sd, at(UNFINISHED));
	Result code = FSUSER_CreateDirectory(sd, at(UNFINISHED), 0);
	if (R_FAILED(code)) return problem("The backup could not be written", code);
	const char *error = NULL;
	for (u32 i = 0; !error && i < backup->count; i++) error = copy_file(archive, &backup->files[i]);
	// what counts is what the card gives back
	if (!error && !same_copy(UNFINISHED, backup)) error = "The backup on the SD card is not the same as the save";
	if (error) return error;
	char name[STAMP + 1];
	stamp(name);
	if (count) after(name, names[count - 1]);
	snprintf(path, sizeof path, SAVES "/%s", name);
	code = FSUSER_RenameDirectory(sd, at(UNFINISHED), sd, at(path));
	if (R_FAILED(code)) return problem("The backup could not be written", code);
	memcpy(backup->folder, name, STAMP + 1);
	// the new one is there, so the oldest can go
	count = copies();
	for (u32 i = 0, most = kept(), there = count; i < count && there > most; i++) {
		if (!strcmp(names[i], name)) continue;
		snprintf(path, sizeof path, SAVES "/%s", names[i]);
		FSUSER_DeleteDirectoryRecursively(sd, at(path));
		there--;
	}
	return NULL;
}

const char *save_backup(Backup *backup)
{
	FS_MediaType place;
	FS_Archive archive;
	memset(backup, 0, sizeof *backup);
	if (!game_place(&place)) return "The game was not found, so its save could not be backed up. Is the cartridge in?";
	const u32 where[3] = {place, (u32)GAME_TITLE, GAME_TITLE >> 32};
	FS_Path path = {PATH_BINARY, sizeof where, where};
	Result code = FSUSER_OpenArchive(&archive, ARCHIVE_USER_SAVEDATA, path);
	if (R_FAILED(code)) {
		// the game was never played, or its save was deleted
		if (R_SUMMARY(code) == RS_NOTFOUND || R_DESCRIPTION(code) == NOT_FORMATTED) return NULL;
		return problem("The save could not be opened", code);
	}
	const char *error = list_save(archive, backup);
	if (!error && backup->count) error = copy_save(archive, backup);
	FSUSER_CloseArchive(archive);
	return error;
}

const char *save_read(const Backup *backup, u32 number, u32 place, void *data, u32 length)
{
	char path[sizeof SAVES + STAMP + NAME_SIZE + 4];
	Handle file;
	snprintf(path, sizeof path, SAVES "/%s/%s", backup->folder, backup->files[number].name);
	Result code = FSUSER_OpenFile(&file, sd, at(path), FS_OPEN_READ, 0);
	if (R_FAILED(code)) return problem("The backup could not be read", code);
	const char *error = read_at(file, place, data, length);
	FSFILE_Close(file);
	return error;
}

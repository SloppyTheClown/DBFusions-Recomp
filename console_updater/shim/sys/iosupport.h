/* The part of devkitPro's <sys/iosupport.h> that libctru's sockets use, for a plain arm-none-eabi newlib (../shim.c has the code).
   Written from what libctru calls, not copied. */
#pragma once
#include <sys/reent.h>
#include <sys/types.h>

typedef struct {
	const char *name;
	size_t structSize;
	void *open_r;
	int (*close_r)(struct _reent *, void *);
	ssize_t (*write_r)(struct _reent *, void *, const char *, size_t);
	ssize_t (*read_r)(struct _reent *, void *, char *, size_t);
	void *seek_r, *fstat_r, *stat_r, *link_r, *unlink_r, *chdir_r, *rename_r, *mkdir_r;
	size_t dirStateSize;
	void *diropen_r, *dirreset_r, *dirnext_r, *dirclose_r, *statvfs_r, *ftruncate_r, *fsync_r;
	void *deviceData;
	void *chmod_r, *fchmod_r;
} devoptab_t;

typedef struct {
	unsigned int device;
	unsigned int refcount;
	void *fileStruct;
} __handle;

extern const devoptab_t *devoptab_list[];
int FindDevice(const char *name);
int AddDevice(const devoptab_t *device);
int RemoveDevice(const char *name);
int __alloc_handle(int device);
__handle *__get_handle(int fd);
void __release_handle(int fd);

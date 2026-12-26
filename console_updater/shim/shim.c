// What libctru expects from devkitPro's newlib, for a plain arm-none-eabi newlib: start of a thread, heap, malloc lock,
// a small table of open sockets. No files through stdio: the program uses the FS service directly.
#include <errno.h>
#include <reent.h>
#include <string.h>
#include <netinet/in.h>
#include <sys/iosupport.h>
#include <sys/stat.h>
#include <3ds.h>
#include "internal.h"   // libctru's own

const size_t __tdata_align = 8;
char *fake_heap_start, *fake_heap_end;   // set by libctru's allocateHeaps.c, the stack is taken from its start

void __ctru_exit(int rc);

void initThreadVars(struct Thread_tag *thread)
{
	ThreadVars *vars = getThreadVars();
	vars->magic = THREADVARS_MAGIC;
	vars->reent = thread ? &thread->reent : _impure_ptr;
	vars->thread_ptr = thread;
	// 8 bytes header, as the ARM ABI has it
	vars->tls_tp = (void *)((u32)(thread ? (u8 *)thread->stacktop : __tls_start) - 8);
	vars->srv_blocking_policy = false;
	// the kernel leaves the float settings as they were: default NaN, flush to zero, round to nearest (as libctru's syscalls.c)
	__builtin_arm_set_fpscr(BIT(25) | BIT(24));
}

// libctru's own versions of these two would also bring in the SD card for stdio
void __appInit(void)
{
	srvInit();
	aptInit();
	hidInit();
	fsInit();
}
void __appExit(void)
{
	fsExit();
	hidExit();
	aptExit();
	srvExit();
}

struct in_addr __3dslink_host;   // initArgv.c fills it when a program is sent by 3dslink, which never happens to a title

void __system_initSyscalls(void) { initThreadVars(NULL); }

void *_sbrk(ptrdiff_t more)
{
	static char *top;
	if (!top) top = fake_heap_start;
	if (top + more > fake_heap_end || top + more < fake_heap_start) {
		errno = ENOMEM;
		return (void *)-1;
	}
	char *old = top;
	top += more;
	return old;
}

// two threads use malloc
static RecursiveLock malloc_lock;
static bool malloc_lock_ready;
void __malloc_lock(struct _reent *r)
{
	if (!malloc_lock_ready) {   // the first malloc happens before there is a second thread
		RecursiveLock_Init(&malloc_lock);
		malloc_lock_ready = true;
	}
	RecursiveLock_Lock(&malloc_lock);
}
void __malloc_unlock(struct _reent *r) { RecursiveLock_Unlock(&malloc_lock); }

#define DEVICES 4
#define HANDLES 16
#define FIRST_FD 3
const devoptab_t *devoptab_list[DEVICES];
static struct {
	__handle handle;
	u32 data;   // libctru keeps the socket in the word behind the handle
	bool used;
} handles[HANDLES];

int FindDevice(const char *name)
{
	size_t length = strcspn(name, ":");
	for (int i = 0; i < DEVICES; i++)
		if (devoptab_list[i] && strlen(devoptab_list[i]->name) == length && !strncmp(devoptab_list[i]->name, name, length)) return i;
	return -1;
}

int AddDevice(const devoptab_t *device)
{
	for (int i = 0; i < DEVICES; i++)
		if (!devoptab_list[i]) {
			devoptab_list[i] = device;
			return i;
		}
	return -1;
}

int RemoveDevice(const char *name)
{
	int i = FindDevice(name);
	if (i < 0) return -1;
	devoptab_list[i] = NULL;
	return 0;
}

int __alloc_handle(int device)
{
	for (int i = 0; i < HANDLES; i++)
		if (!handles[i].used) {
			handles[i].used = true;
			handles[i].handle = (__handle){device, 1, &handles[i].data};
			return i + FIRST_FD;
		}
	errno = ENFILE;
	return -1;
}

__handle *__get_handle(int fd)
{
	fd -= FIRST_FD;
	return fd >= 0 && fd < HANDLES && handles[fd].used ? &handles[fd].handle : NULL;
}

void __release_handle(int fd)
{
	if (__get_handle(fd)) handles[fd - FIRST_FD].used = false;
}

int _close(int fd)
{
	__handle *handle = __get_handle(fd);
	if (!handle) {
		errno = EBADF;
		return -1;
	}
	const devoptab_t *device = devoptab_list[handle->device];
	int result = device ? device->close_r(_REENT, handle->fileStruct) : 0;
	__release_handle(fd);
	return result;
}

int _read(int fd, char *data, int length)
{
	errno = ENOSYS;
	return -1;
}
int _write(int fd, const char *data, int length)
{
	svcOutputDebugString(data, length);
	return length;
}
int _lseek(int fd, int offset, int from)
{
	errno = ENOSYS;
	return -1;
}
int _fstat(int fd, struct stat *info)
{
	info->st_mode = S_IFCHR;
	return 0;
}
int _isatty(int fd) { return 1; }
int _getpid(void) { return 1; }
int _kill(int pid, int signal)
{
	svcBreak(USERBREAK_PANIC);
	return -1;
}
void _exit(int rc)
{
	__ctru_exit(rc);
	for (;;);
}
void _init(void) {}
void _fini(void) {}

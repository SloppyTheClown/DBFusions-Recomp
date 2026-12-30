// The one function of Windows the mods' C code calls (mods/features, mods/character_pictures), for the Linux program.
#include <time.h>

// milliseconds since the PC started
unsigned long long GetTickCount64(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (unsigned long long)now.tv_sec * 1000 + (unsigned long long)now.tv_nsec / 1000000;
}

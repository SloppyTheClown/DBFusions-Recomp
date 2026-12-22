/* Which of the port's own additions the player switched off in the mod loader (features.json, loader/features.rs).
 * The port passes them on as FUSIONS_OFF=<name;name> before the game starts. The mods ask here by name; a build with one
 * of them alone needs this file too.
 * The game can be started again in the same program, with other ones off, so the variable is read again every second. */
#include <stdlib.h>
#include <string.h>

__declspec(dllimport) unsigned long long __stdcall GetTickCount64(void);

int fusions_feature_off(const char *name) {
    static unsigned long long next_look;
    static char off[256] = ";"; /* each name between two semicolons */
    unsigned long long now = GetTickCount64();
    if (now >= next_look) {
        const char *names = getenv("FUSIONS_OFF");
        size_t length = names ? strlen(names) : 0;
        if (length > sizeof off - 3) length = 0;
        if (length) memcpy(off + 1, names, length);
        off[length + 1] = length ? ';' : 0;
        off[length + 2] = 0;
        next_look = now + 1000;
    }
    const char *at = off;
    size_t size = strlen(name);
    while ((at = strstr(at, name))) {
        if (at > off && at[-1] == ';' && at[size] == ';') return 1;
        at += size;
    }
    return 0;
}

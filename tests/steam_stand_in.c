/* A stand-in for Valve's steam_api64.dll with only the lobbies, for runtime/matchmaking.rs' ignored test. Made from the names and types that
 * Valve documents (steam_api_flat.h), nothing of Valve's is in it. One lobby, which another start in the same process sees while it is open.
 * zig cc -shared -o steam_api64.dll tests/steam_stand_in.c, for Linux -target x86_64-linux-gnu -fPIC -o libsteam_api.so */
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
__declspec(dllimport) unsigned long __stdcall GetEnvironmentVariableA(const char *name, char *value, unsigned long size);
#define API __declspec(dllexport)
#else
#pragma pack(4)     /* VALVE_CALLBACK_PACK_SMALL, steamclientpublic.h: Linux and macOS */
static void GetEnvironmentVariableA(const char *name, char *value, unsigned long size) { strncpy(value, getenv(name) ? getenv(name) : "", size - 1); }
#define API __attribute__((visibility("default")))
#endif

typedef struct { int32_t user; int kind; uint8_t *content; int size; } Message;
typedef struct { uint64_t call; int kind; uint32_t size; } Completed;
typedef struct { int32_t result; uint64_t lobby; } Created;

static char keys[4][32], values[4][64], wanted_key[32], wanted[64], started;
static int used, matches;
static uint64_t lobby;
static Completed completed;
static bool waiting;

static uint64_t answer(int kind, uint32_t size) {
    static uint64_t calls = 0x1234567890ull;
    completed = (Completed){ ++calls, kind, size };
    waiting = true;
    return calls;
}
static const char *value(const char *key) {
    for (int i = 0; i < used; i++) if (!strcmp(keys[i], key)) return values[i];
    return "";
}
API int SteamAPI_InitFlat(char *why) {
    char app[8] = "";
    GetEnvironmentVariableA("SteamAppId", app, sizeof app); /* not getenv: several C runtimes in a process have a copy each */
    if (started || strcmp(app, "480")) { strcpy(why, "no app id, or started twice"); return 1; }
    started = 1;
    return 0;
}
API void SteamAPI_Shutdown(void) { started = 0; }
API void SteamAPI_ManualDispatch_Init(void) {}
API void SteamAPI_ManualDispatch_RunFrame(int32_t pipe) { (void)pipe; }
API bool SteamAPI_ManualDispatch_GetNextCallback(int32_t pipe, Message *message) {
    if (pipe != 7 || !waiting) return false;
    waiting = false;
    *message = (Message){ 1, 703, (uint8_t *)&completed, sizeof completed };
    return true;
}
API void SteamAPI_ManualDispatch_FreeLastCallback(int32_t pipe) { (void)pipe; }
API bool SteamAPI_ManualDispatch_GetAPICallResult(int32_t pipe, uint64_t call, void *result, int size, int kind, bool *failed) {
    (void)pipe;
    *failed = false;
    if (call != completed.call || kind != completed.kind || (uint32_t)size != completed.size) return false;
    if (kind == 510) memcpy(result, &matches, 4);
    if (kind == 513) { Created made = { 1, lobby }; memcpy(result, &made, sizeof made); }
    return true;
}
API int32_t SteamAPI_GetHSteamPipe(void) { return 7; }
API void *SteamAPI_SteamMatchmaking_v009(void) { return &lobby; }
API void SteamAPI_ISteamMatchmaking_AddRequestLobbyListStringFilter(void *self, const char *key, const char *text, int how) {
    (void)self; (void)how;
    strcpy(wanted_key, key); strcpy(wanted, text);
}
API void SteamAPI_ISteamMatchmaking_AddRequestLobbyListDistanceFilter(void *self, int distance) { (void)self; (void)distance; }
API void SteamAPI_ISteamMatchmaking_AddRequestLobbyListResultCountFilter(void *self, int most) { (void)self; (void)most; }
API uint64_t SteamAPI_ISteamMatchmaking_RequestLobbyList(void *self) {
    (void)self;
    matches = lobby && !strcmp(value(wanted_key), wanted);
    return answer(510, 4);
}
API uint64_t SteamAPI_ISteamMatchmaking_GetLobbyByIndex(void *self, int index) { (void)self; return index ? 0 : lobby; }
API const char *SteamAPI_ISteamMatchmaking_GetLobbyData(void *self, uint64_t which, const char *key) { (void)self; return which == lobby ? value(key) : ""; }
API uint64_t SteamAPI_ISteamMatchmaking_CreateLobby(void *self, int type, int members) {
    (void)self; (void)type; (void)members;
    lobby = 0x0186000012345678ull; used = 0;
    return answer(513, sizeof(Created));
}
API bool SteamAPI_ISteamMatchmaking_SetLobbyData(void *self, uint64_t which, const char *key, const char *text) {
    (void)self;
    if (which != lobby || used == 4 || strlen(key) > 31 || strlen(text) > 63) return false;
    strcpy(keys[used], key); strcpy(values[used++], text);
    return true;
}
API void SteamAPI_ISteamMatchmaking_LeaveLobby(void *self, uint64_t which) { (void)self; if (which == lobby) lobby = 0; }

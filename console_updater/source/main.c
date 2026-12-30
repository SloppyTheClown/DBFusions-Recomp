// Screens and buttons. The work is done by the thread in net.c.
#include <stdarg.h>
#include <stdio.h>
#include "app.h"

#define BACK 0x10141F
#define PANEL 0x1C2333
#define LINE 0x2E3850
#define WORDS 0xF2F4F8
#define QUIET 0x9AA5BD
#define ORANGE 0xFF9A1F
#define GREEN 0x6BD68A
#define RED 0xFF7A70

App app;

void say(bool failed, const char *format, ...)
{
	va_list values;
	va_start(values, format);
	LightLock_Lock(&app.lock);
	vsnprintf(app.message, sizeof app.message, format, values);
	app.failed = failed;
	app.changes++;
	LightLock_Unlock(&app.lock);
	va_end(values);
}

void set_phase(Phase phase, u64 done, u64 total)
{
	LightLock_Lock(&app.lock);
	// a new picture for a new phase or another percent, not for every piece
	u32 before = app.total ? app.done * 100 / app.total : 0, after = total ? done * 100 / total : 0;
	if (app.phase != phase || before != after || app.total != total) app.changes++;
	app.phase = phase;
	app.done = done;
	app.total = total;
	LightLock_Unlock(&app.lock);
}

static void bar(int x, int y, int width, u64 done, u64 total)
{
	fill(x, y, width, 12, LINE);
	if (total) fill(x, y, (int)(done * width / total), 12, ORANGE);
}

static void draw_top(const App *now, bool game)
{
	static const char *const titles[] = {"Waiting for Wi-Fi", "Waiting for your PC", "Allow this PC?", "Receiving the update", "Installing",
		"Update this program?", "Making room on the SD card", "Checking what is here already", "Backing up your save", "Install without a backup?"};
	char words[160];
	draw_open(GFX_TOP);
	fill(0, 0, 400, 240, BACK);
	fill(0, 0, 400, 34, PANEL);
	fill(0, 34, 400, 2, ORANGE);
	text(14, 6, LARGE, WORDS, "DBFusions Updater");
	text(386 - text_width(SMALL, APP_VERSION), 11, SMALL, QUIET, APP_VERSION);

	text(14, 48, LARGE, WORDS, titles[now->phase]);
	int y = 78;
	switch (now->phase) {
	case WAIT_WIFI:
		y = paragraph(14, y, 372, SMALL, QUIET, "Turn on wireless communication and set up an internet connection in the System Settings.");
		break;
	case WAIT_PC:
		y = paragraph(14, y, 372, SMALL, QUIET, "On the PC open Dragon Ball Fusions Recompiled, choose Nintendo 3DS in its menu and press Connect. "
		              "New versions of the game's build and of this program are offered then; the PC asks before it sends the game's.");
		snprintf(words, sizeof words, "Address of this 3DS: %s", now->address);
		text(14, y + 4, SMALL, QUIET, words);
		y += 24;
		if (!now->message[0])
			y = paragraph(14, y + 2, 372, SMALL, ORANGE, "Experimental: installing could damage the game or its save. The save is backed up to the SD card first.");
		break;
	case BACKING_UP:
		y = paragraph(14, y, 372, SMALL, QUIET, "A copy goes to 3ds/DBFusionsUpdater/saves on the SD card. The save itself is only read.");
		break;
	case ASKING_SAVE:
		y = paragraph(14, y, 372, SMALL, QUIET, "Your save could not be backed up. Installing could damage it, and there would be no copy. Install anyway?");
		break;
	case ASKING:
		snprintf(words, sizeof words, "\"%s\" wants to install updates on this 3DS. Allow it only if the PC shows the same number:", now->pc);
		y = paragraph(14, y, 372, SMALL, QUIET, words);
		snprintf(words, sizeof words, "%04lu", (unsigned long)now->code);
		text(14, y + 6, LARGE, ORANGE, words);
		y += 36;
		break;
	case PREPARING:
		y = paragraph(14, y, 372, SMALL, QUIET, "This can take a minute on a large card.");
		break;
	case CHECKING:
	case RECEIVING:
	case INSTALLING:
		text(14, y, SMALL, QUIET, now->phase != INSTALLING || now->build[0] ? now->build : "From the copy on the SD card");
		bar(14, y + 24, 372, now->done, now->total);
		// this program's own update is smaller than a MB
		int shift = now->total >> 20 ? 20 : 10;
		const char *unit = shift == 20 ? "MB" : "KB";
		// the same words as in the PC's window (progress_text in console_sync.rs)
		if (now->total <= 1) snprintf(words, sizeof words, "0 %%");
		else if (now->done == now->total) snprintf(words, sizeof words, "100 %%, %lu %s", (unsigned long)(now->total >> shift), unit);
		else snprintf(words, sizeof words, "%lu %%, %lu of %lu %s", (unsigned long)(now->done * 100 / now->total), (unsigned long)(now->done >> shift),
		              (unsigned long)(now->total >> shift), unit);
		text(14, y + 42, SMALL, QUIET, words);
		if (now->phase == RECEIVING) snprintf(words, sizeof words, "%lu %s over Wi-Fi", (unsigned long)(now->sent >> shift), unit);
		else if (now->phase == CHECKING) words[0] = 0;
		else snprintf(words, sizeof words, "Do not switch the 3DS off");
		text(386 - text_width(SMALL, words), y + 42, SMALL, now->phase == INSTALLING ? ORANGE : QUIET, words);
		y += 66;
		break;
	case ASKING_SELF:
		// the name ends with the version (console_sync.rs)
		snprintf(words, sizeof words, "A newer version of this program is here: %.8s (this is %s). Install it? The program restarts afterwards.",
		         strrchr(now->build, ' ') ? strrchr(now->build, ' ') + 1 : now->build, APP_VERSION);
		y = paragraph(14, y, 372, SMALL, QUIET, words);
		break;
	}
	if (now->message[0]) paragraph(14, y + 6, 372, SMALL, now->failed ? RED : GREEN, now->message);

	fill(0, 210, 400, 30, PANEL);
	if (!game) snprintf(words, sizeof words, "Dragon Ball Fusions (US) is not on this 3DS");
	else if (state.pending) snprintf(words, sizeof words, "The update is not finished");
	else snprintf(words, sizeof words, "Installed: %s", now->build[0] || state.installed_name[0] ? state.installed_name : "nothing from this program yet");
	text(14, 217, SMALL, game && !state.pending ? QUIET : RED, words);
}

static void button(int y, const char *key, const char *words, bool on)
{
	fill(14, y, 292, 34, PANEL);
	fill(14, y, 34, 34, on ? ORANGE : LINE);
	text(31 - text_width(LARGE, key) / 2, y + 6, LARGE, on ? BACK : QUIET, key);
	text(60, y + 9, SMALL, on ? WORDS : QUIET, words);
}

static void draw_bottom(const App *now, bool playable, bool forget)
{
	bool idle = now->phase <= WAIT_PC;
	draw_open(GFX_BOTTOM);
	fill(0, 0, 320, 240, BACK);
	if (now->phase == ASKING) {
		button(20, "A", "Allow this PC from now on", true);
		button(62, "B", "Do not allow it", true);
		return;
	}
	if (now->phase == ASKING_SELF) {
		button(20, "A", "Yes, install it", true);
		button(62, "B", "Not now", true);
		return;
	}
	if (now->phase == ASKING_SAVE) {
		button(20, "A", "Install without a backup", true);
		button(62, "B", "Do not install", true);
		return;
	}
	if (forget) {
		text(14, 20, SMALL, WORDS, "Forget all PCs that may send updates?");
		button(50, "A", "Forget them", true);
		button(92, "B", "Back", true);
		return;
	}
	button(12, "A", "Start the game", playable);
	button(52, "Y", "Install the copy on the SD card again", idle && now->have_cache);
	button(92, "X", "Forget the PCs", idle);
	button(132, "-", "SELECT backs up the save", idle);
	button(172, "+", "START closes this program", now->phase != INSTALLING);
}

static void on_apt(APT_HookType kind, void *unused)
{
	if (kind == APTHOOK_ONWAKEUP) app.woke = true;
	if (kind == APTHOOK_ONRESTORE) app.changes++;
}

int main(void)
{
	aptHookCookie hook;
	FS_MediaType place = MEDIATYPE_SD;
	bool forget = false, start = false, game = false;
	u32 drawn = ~0u, frames = 0;

	LightLock_Init(&app.lock);
	osSetSpeedupEnable(true);   // a New 3DS works out the checksums faster
	gfxInitDefault();
	acInit();
	Result am = amInit();
	aptHook(&hook, on_apt, NULL);
	Thread worker = NULL;
	if (R_FAILED(am)) {
		say(true, "The system does not let this program install titles (error %08lX). It needs custom firmware (Luma3DS).", (unsigned long)am);
	} else {
		s32 priority = 0x30;
		svcGetThreadPriority(&priority, CUR_THREAD_HANDLE);
		worker = threadCreate(net_thread, NULL, 0x8000, priority + 1, -2, false);   // below the screens, on the same core
		if (!worker) say(true, "Not enough memory");
	}

	while (!app.restart && aptMainLoop()) {
		if (frames++ % 120 == 0 && app.phase <= WAIT_PC) {   // a cartridge can come and go; not while the card and the system are busy
			bool there = R_SUCCEEDED(am) && game_place(&place);
			if (there != game) app.changes++;
			game = there;
		}
		LightLock_Lock(&app.lock);
		App now = app;
		LightLock_Unlock(&app.lock);
		bool idle = now.phase <= WAIT_PC, playable = idle && game && !state.pending;

		hidScanInput();
		u32 down = hidKeysDown();
		if (now.phase == ASKING || now.phase == ASKING_SELF || now.phase == ASKING_SAVE) {
			forget = false;
			if (down & (KEY_A | KEY_B)) app.answer = down & KEY_A ? 1 : -1;
		} else if (forget) {
			if (down & KEY_A && idle) {
				pairs_forget();
				say(false, "All PCs are forgotten");
			}
			if (down & (KEY_A | KEY_B)) forget = false, app.changes++;
		} else if (down & KEY_A && playable) {
			start = true;
			break;
		} else if (down & KEY_Y && idle && now.have_cache) {
			app.install_again = true;
		} else if (down & KEY_SELECT && idle) {
			app.back_up = true;
		} else if (down & KEY_X && idle) {
			forget = true, app.changes++;
		} else if (down & KEY_START && now.phase != INSTALLING) {
			break;
		}
		if (drawn != app.changes) {
			drawn = app.changes;
			LightLock_Lock(&app.lock);
			now = app;
			LightLock_Unlock(&app.lock);
			draw_top(&now, game);
			draw_bottom(&now, now.phase <= WAIT_PC && game && !state.pending, forget);
			gfxFlushBuffers();
			gfxSwapBuffers();
		}
		gspWaitForVBlank();
	}

	app.quit = true;
	if (worker) {   // an install that has begun is finished first
		threadJoin(worker, U64_MAX);
		threadFree(worker);
	}
	aptUnhook(&hook);
	if (R_SUCCEEDED(am)) amExit();
	acExit();
	gfxExit();
	if (start) aptSetChainloader(GAME_TITLE, place);   // libctru starts it when this program ends
	else if (app.restart) aptSetChainloader(SELF_TITLE, MEDIATYPE_SD);   // the new version
#ifdef LOOPBACK   // an emulator without a HOME Menu, which libctru wants to see for this: the same request made here
	if (start) {
		static u8 nothing[0x300];
		APT_PrepareToDoApplicationJump(0, GAME_TITLE, place);
		APT_DoApplicationJump(nothing, sizeof nothing, nothing);
	}
#endif
	return 0;
}

Dragon Ball Fusions Recompiled, @VERSION@, for Linux (64 bit)

EXPERIMENTAL: the Linux program is new. If it makes trouble, the Windows release runs on Linux too, with Proton.
Keep copies of a save you care about. Report problems at github.com/SloppyTheClown/DBFusions-Recomp/issues: press Escape in
the game and choose "Copy info for a report", then paste that into the report. Never attach ROMs or game files.

Make the .AppImage executable (file manager: Properties, or chmod +x) and start it. It needs glibc 2.31 or newer (Ubuntu 20.04,
SteamOS 3 and later), ALSA (PipeWire and PulseAudio have it too), and a graphics driver with Vulkan 1.3 or OpenGL.
Where AppImages don't start, "--appimage-extract" unpacks it into the folder squashfs-root: start AppRun in it.

It needs the game's ROM (.3ds), and its update v2.2.0 (.cia) if you want to play that version: American, European or Japanese,
both of the same region and both decrypted. The first window lists each file, green when it can be used and red when not, and
"Add files..." copies them into the folder roms. No ROMs come with this program, and requests for them are not answered.
If you share the program, share it without those.

Everything is in Documents/DbFusions in your home folder: roms, saves, mods, logs/zakuro.log. The settings are in .config/zakuro.
A folder named "documents" beside the AppImage keeps all of it there instead, with roms and logs beside it. The mod loader is in the
game's menu (Escape). Arguments go to the game, e.g. --fullscreen or --mute.

"Add to Steam" in the first window puts the AppImage into your Steam library, without Proton. It needs python3. Don't move the
AppImage afterwards, or add it again. An update keeps the file's name, so the number in it can be older than the program. It
needs curl or wget, and a folder you can write in. Mods packed as .rar or .7z need bsdtar (libarchive) or 7z; zips always work.

For a 3DS with custom firmware (experimental): the folder 3ds beside roms has DBFusions_Updater.cia.

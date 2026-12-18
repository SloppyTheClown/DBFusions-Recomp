r"""Append (or update) a non-Steam shortcut in Steam's binary shortcuts.vdf.

Usage: python add_steam_shortcut.py <shortcuts.vdf> <app name> <exe path> [start dir] [launch options]

Point the shortcut at the real program (e.g. azahar.exe), not a .bat: Steam
Input only uses the game's layout while a window of a process it registered as
the game has focus, and children started by a .bat (cmd.exe) were not
registered (2026-11-24, logs\console_log.txt: only the .bat was "Game process
added"), so Azahar got the Desktop layout (keyboard keys).

Steam must be closed (it rewrites shortcuts.vdf from memory on exit). The
script refuses to write unless parsing + re-serialising the existing file gives
back the exact same bytes, and keeps a timestamped .bak next to it.
Prints the shortcut's appid and the steam://rungameid/ id.

Binary VDF: 0x00 = map (name, children, 0x08 end), 0x01 = string, 0x02 = int32.
appid = crc32(quoted exe + app name) | 0x80000000 (Steam's legacy shortcut id);
rungameid = appid << 32 | 0x02000000 (Steam's shortcut game id type).
"""
import shutil, struct, subprocess, sys, time, zlib


def read_cstr(b, i):
    j = b.index(b"\x00", i)
    return b[i:j].decode("utf-8"), j + 1


def parse_map(b, i):
    items = []
    while True:
        t = b[i]; i += 1
        if t == 0x08:
            return items, i
        key, i = read_cstr(b, i)
        if t == 0x00:
            val, i = parse_map(b, i)
        elif t == 0x01:
            val, i = read_cstr(b, i)
        elif t == 0x02:
            val = struct.unpack_from("<i", b, i)[0]; i += 4
        else:
            raise ValueError(f"unknown vdf type 0x{t:02x} at {i - 1}")
        items.append((t, key, val))


def dump_map(items):
    out = bytearray()
    for t, key, val in items:
        out += bytes([t]) + key.encode("utf-8") + b"\x00"
        if t == 0x00:
            out += dump_map(val)
        elif t == 0x01:
            out += val.encode("utf-8") + b"\x00"
        else:
            out += struct.pack("<i", val)
    return bytes(out + b"\x08")


def get(items, key):
    return next((v for t, k, v in items if k.lower() == key.lower()), None)


def main():
    if len(sys.argv) < 4:
        print(__doc__); return 2
    vdf_path, name, exe = sys.argv[1], sys.argv[2], sys.argv[3]
    start_dir = sys.argv[4] if len(sys.argv) > 4 and sys.argv[4] else exe.rsplit("\\", 1)[0]
    launch_options = sys.argv[5] if len(sys.argv) > 5 else ""
    tasks = subprocess.run(["tasklist", "/FI", "IMAGENAME eq steam.exe"], capture_output=True, text=True).stdout
    if "steam.exe" in tasks.lower():
        print("Steam is running - close it first."); return 1

    data = open(vdf_path, "rb").read()
    root, end = parse_map(data, 0)
    if end != len(data) or dump_map(root) != data:
        print("round trip of shortcuts.vdf does not match - not touching it."); return 1
    shortcuts = get(root, "shortcuts")
    if shortcuts is None:
        print("no 'shortcuts' map in file"); return 1

    quoted_exe, quoted_dir = f'"{exe}"', f'"{start_dir}"'
    appid_u = (zlib.crc32((quoted_exe + name).encode("utf-8")) & 0xFFFFFFFF) | 0x80000000
    appid = struct.unpack("<i", struct.pack("<I", appid_u))[0]
    entry = [
        (0x02, "appid", appid), (0x01, "AppName", name), (0x01, "Exe", quoted_exe),
        (0x01, "StartDir", quoted_dir), (0x01, "icon", ""), (0x01, "ShortcutPath", ""),
        (0x01, "LaunchOptions", launch_options), (0x02, "IsHidden", 0), (0x02, "AllowDesktopConfig", 1),
        (0x02, "AllowOverlay", 1), (0x02, "OpenVR", 0), (0x02, "Devkit", 0),
        (0x01, "DevkitGameID", ""), (0x02, "DevkitOverrideAppID", 0), (0x02, "LastPlayTime", 0),
        (0x01, "FlatpakAppID", ""), (0x00, "tags", []),
    ]
    for idx, (t, k, v) in enumerate(shortcuts):
        if (get(v, "AppName") or "") == name:
            shortcuts[idx] = (t, k, entry); print("updated existing entry", k); break
    else:
        shortcuts.append((0x00, str(len(shortcuts)), entry)); print("appended entry", len(shortcuts) - 1)

    backup = f"{vdf_path}.{time.strftime('%Y%m%d_%H%M%S')}.bak"
    shutil.copy2(vdf_path, backup)
    new = dump_map(root)
    if parse_map(new, 0)[1] != len(new):
        print("new file does not parse - not written"); return 1
    open(vdf_path, "wb").write(new)
    print("backup:", backup)
    print("appid:", appid_u, "rungameid:", (appid_u << 32) | 0x02000000)
    return 0


if __name__ == "__main__":
    sys.exit(main())

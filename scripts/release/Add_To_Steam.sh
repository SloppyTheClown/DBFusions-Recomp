#!/bin/bash
# Linux and Steam Deck version of Add_To_Steam.bat: adds Dragon Ball Fusions, a Windows program, to Steam as a non-Steam shortcut
# under Proton Experimental, with library pictures. Needs python3 and Steam (its own package, Flatpak or Snap).
#   bash tools/Add_To_Steam.sh          add it (or update the one already there)
#   bash tools/Add_To_Steam.sh remove   take it out of Steam again
# On a Steam Deck: run it in Desktop Mode. The shortcut has "(Deck)" in its name there, as a PC's own shortcut shows up on the Deck too,
# for Remote Play. Steam is closed while its shortcuts change, after asking, and started again.

# The Linux program (AppImage) runs this from its "Add to Steam" button, without Proton: DBF_PROGRAM is the AppImage, DBF_DATA the folder of
# its saves, DBF_CLOSE_STEAM=1 says that the player was asked already.

# started from the file manager: show the output in a terminal window
if [ ! -t 1 ] && [ -z "$DBF_IN_TERM" ] && [ -z "$DBF_CLOSE_STEAM" ] && [ -n "$DISPLAY$WAYLAND_DISPLAY" ]; then
    for terminal in konsole gnome-terminal ptyxis xfce4-terminal kitty alacritty x-terminal-emulator xterm; do
        command -v "$terminal" >/dev/null || continue
        case $terminal in
            gnome-terminal|ptyxis) exec "$terminal" -- env DBF_IN_TERM=1 bash "$0" "$@" ;;
            xfce4-terminal) exec "$terminal" -x env DBF_IN_TERM=1 bash "$0" "$@" ;;
            kitty) exec "$terminal" env DBF_IN_TERM=1 bash "$0" "$@" ;;
            *) exec "$terminal" -e env DBF_IN_TERM=1 bash "$0" "$@" ;;
        esac
    done
fi

if ! command -v python3 >/dev/null; then
    echo 'python3 is needed. Install it with your package manager, then run this again.'
    if [ -n "$DBF_IN_TERM" ]; then read -r -p 'Press Enter to close.'; fi
    exit 1
fi

python3 - "$0" "$@" <<'PY'
import os, re, shutil, struct, subprocess, sys, time, urllib.request, zlib

here = os.path.dirname(os.path.abspath(sys.argv[1]))
remove = len(sys.argv) > 2 and sys.argv[2].lower() == 'remove'
PROTON = 'proton_experimental'

def paint(color, msg):
    return '\033[%dm%s\033[0m' % (color, msg) if sys.stdout.isatty() else msg

def fail(msg):
    print(paint(31, msg))
    sys.exit(1)

root = os.path.dirname(here)   # (this script is in tools/)
native = os.environ.get('DBF_PROGRAM')
game_exe = native or os.path.join(root, 'DragonBallFusions.exe')
start_folder = os.path.dirname(native) if native else root
data_option = '--data "%s"' % os.environ.get('DBF_DATA', '') if native else None    # the mod loader looks for it (steam.rs)
art_dir = os.path.join(root, 'tools', 'steam_art')
if not os.path.isfile(game_exe):
    fail('Not found: %s\nKeep this script in the tools folder of the game.' % game_exe)

def on_steam_deck():
    try:
        return 'steamdeck' in open('/etc/os-release', encoding='utf-8').read()   # VARIANT_ID=steamdeck
    except OSError:
        return False

# Only what comes behind the program, without %command%: from "%command% --data ..." Steam makes "--data ... <program>" when it is a Linux program,
# which ends at once (Steam Deck, 2026-12-30). With Proton %command% is right.
LAUNCHERS = [dict(name='Dragon Ball Fusions (Deck)' if on_steam_deck() else 'Dragon Ball Fusions', exe=game_exe, start=start_folder,
                  options=data_option if native else '%command%', marker=data_option)]
# grid file suffix -> image in tools/steam_art (the same files Add_To_Steam.bat uses on Windows)
ART = [('p', 'capsule_600x900.png'), ('', 'header_920x430.png'), ('_hero', 'hero.png'), ('_logo', 'logo.png')]
ICON = os.path.join(art_dir, 'icon.png')
IMAGE_EXTS = ('.png', '.jpg', '.jpeg')

# --- Steam and its accounts -------------------------------------------------

FLATPAK = '~/.var/app/com.valvesoftware.Steam'
steam = os.environ.get('DBF_STEAM')
if not steam:
    for d in ('~/.local/share/Steam', '~/.steam/steam', FLATPAK + '/.local/share/Steam', FLATPAK + '/data/Steam',
              '~/snap/steam/common/.local/share/Steam'):
        d = os.path.realpath(os.path.expanduser(d))
        if os.path.isdir(os.path.join(d, 'userdata')):
            steam = d
            break
if not steam or not os.path.isdir(os.path.join(steam, 'userdata')):
    fail('Could not find Steam.')

# how this Steam is started
if '/com.valvesoftware.Steam/' in steam: STEAM = ['flatpak', 'run', 'com.valvesoftware.Steam']
elif '/snap/steam/' in steam: STEAM = ['snap', 'run', 'steam']
else: STEAM = ['steam']
if native and STEAM != ['steam']:
    LAUNCHERS[0]['options'] = '--appimage-extract-and-run ' + data_option    # nothing can be mounted in there

users = [d for d in sorted(os.listdir(os.path.join(steam, 'userdata')))
         if d.isdigit() and d != '0' and os.path.isdir(os.path.join(steam, 'userdata', d))]
if not users:
    fail('No Steam accounts found. Start Steam and log in once first.')
names = {}
try:
    text = open(os.path.join(steam, 'config', 'loginusers.vdf'), encoding='utf-8', errors='replace').read()
    for sid, acct in re.findall(r'"(7656\d{13})"\s*\{[^}]*?"AccountName"\s*"([^"]*)"', text):
        names[str(int(sid) - 76561197960265728)] = acct
except OSError:
    pass

# --- binary VDF (shortcuts.vdf): lists of [type, key, value], in file order --

def read_vdf(b):
    pos = 0
    def cstr():
        nonlocal pos
        e = b.index(b'\0', pos)
        s = b[pos:e].decode('utf-8', 'surrogateescape')
        pos = e + 1
        return s
    def rmap(top):
        nonlocal pos
        out = []
        while True:
            if pos >= len(b):
                if top: return out
                raise ValueError('the file ends early')
            t = b[pos]; pos += 1
            if t == 8: return out
            k = cstr()
            if t == 0: v = rmap(False)
            elif t == 1: v = cstr()
            elif t == 2: v = struct.unpack_from('<i', b, pos)[0]; pos += 4
            elif t == 3: v = b[pos:pos + 4]; pos += 4
            elif t in (7, 10): v = b[pos:pos + 8]; pos += 8
            else: raise ValueError('unknown entry type %d' % t)
            out.append([t, k, v])
    return rmap(True)

def write_vdf(m):
    out = bytearray()
    def cstr(s): out.extend(s.encode('utf-8', 'surrogateescape') + b'\0')
    def wmap(m):
        for t, k, v in m:
            out.append(t); cstr(k)
            if t == 0: wmap(v)
            elif t == 1: cstr(v)
            elif t == 2: out.extend(struct.pack('<i', v))
            else: out.extend(v)
        out.append(8)
    wmap(m)
    return bytes(out)

def field(m, key):
    for e in m:
        if e[1].lower() == key.lower(): return e
    return None

def get(m, key, default=''):
    e = field(m, key)
    return e[2] if e else default

def set_field(m, t, key, val):
    e = field(m, key)
    if e: e[2] = val
    else: m.append([t, key, val])

def shortcut_id(exe, name):
    # Steam's id for a shortcut: crc32(exe + name) with the top bit set, stored signed
    u = zlib.crc32((exe + name).encode('utf-8')) | 0x80000000
    return u - 0x100000000

def exe_of(m):
    e = get(m, 'exe').strip()
    if e.startswith('"') and e.find('"', 1) > 0: e = e[1:e.find('"', 1)]
    return os.path.realpath(e) if e else ''

def which_launcher(m):
    # an entry that runs this copy's DragonBallFusions.exe
    for l in LAUNCHERS:
        exe = exe_of(m)
        if exe == os.path.realpath(l['exe']): return l
        # an older AppImage that is gone: this one takes its place
        if native and re.fullmatch(r'DragonBallFusions.*\.AppImage', os.path.basename(exe)) and not os.path.exists(exe): return l
    return None

def clear_art(grid, uid):
    for suffix, _ in ART:
        for ext in IMAGE_EXTS:
            f = os.path.join(grid, '%d%s%s' % (uid, suffix, ext))
            if os.path.isfile(f): os.remove(f)

# Without tools/steam_art the pictures come from SteamGridDB, the same ones as in Add_To_Steam.bat (by The_Maxious,
# steamgriddb.com/game/5258549). They are kept for the next time, one that can't be had is left out.
PICTURES = {'capsule_600x900.png': 'grid/188001cc2188fd200c43e2ccc15619b9.png', 'header_920x430.png': 'grid/cc2de98ed0d4bd0e0a0d9aac3d9cbb5a.png',
            'hero.png': 'hero/9103c8c82514f39d8360c7430c4ee557.png', 'logo.png': 'logo/7c1bbdaebec5e20e91db1fe61221228f.png'}
if not remove and not os.path.isdir(art_dir):
    # a Flatpak or Snap Steam can't read ~/.local/share, where the shortcut's icon would be
    art_dir = os.path.expanduser('~/.local/share/dbf_steam_art') if STEAM == ['steam'] else os.path.join(steam, 'dbf_steam_art')
    ICON = os.path.join(art_dir, 'icon.png')
    os.makedirs(art_dir, exist_ok=True)
    for name, address in PICTURES.items():
        if os.path.isfile(os.path.join(art_dir, name)): continue
        try:
            request = urllib.request.Request('https://cdn2.steamgriddb.com/' + address, headers={'User-Agent': 'Add_To_Steam'})
            content = urllib.request.urlopen(request, timeout=30).read()
            if content[:4] != b'\x89PNG': raise ValueError('not a picture')
            with open(os.path.join(art_dir, name), 'wb') as f: f.write(content)
        except Exception as ex:
            print('Could not get %s: %s' % (name, ex))
    # the program's own icon, beside this script; copied each time, a new release may have another
    own_icon = os.path.join(root, 'tools', 'icon.png')
    if os.path.isfile(own_icon): shutil.copyfile(own_icon, ICON)
art = {s: os.path.join(art_dir, f) for s, f in ART if os.path.isfile(os.path.join(art_dir, f))}
if not remove and not art:
    print(paint(33, 'No art downloaded, there is none in %s. The shortcut works without it.' % art_dir))

# --- Proton for the shortcuts (config/config.vdf, text VDF) ------------------

def set_compat(text, ids, add):
    # CompatToolMapping holds one block per app id; shortcut ids are unsigned
    def section():
        m = re.search(r'"CompatToolMapping"\s*\{', text)
        if not m: return None
        depth, i = 1, m.end()
        while depth:
            if i >= len(text): raise ValueError('config.vdf ends early')
            depth += {'{': 1, '}': -1}.get(text[i], 0)
            i += 1
        return m.end(), i - 1   # inside the braces
    if not section():
        if not add: return text
        s = re.search(r'"Steam"\s*\{', text)
        if not s: raise ValueError('config.vdf has no "Steam" section')
        text = text[:s.end()] + '\n\t\t\t\t"CompatToolMapping"\n\t\t\t\t{\n\t\t\t\t}' + text[s.end():]
    for i in ids:
        a, b = section()
        found = re.search(r'\n[ \t]*"%d"\s*\{[^{}]*\}' % i, text[a:b])
        if add and not found:
            text = text[:a] + ('\n\t\t\t\t\t"%d"\n\t\t\t\t\t{\n\t\t\t\t\t\t"name"\t\t"%s"\n'
                               '\t\t\t\t\t\t"config"\t\t""\n\t\t\t\t\t\t"priority"\t\t"250"\n\t\t\t\t\t}'
                               % (i, PROTON)) + text[a:]
        elif not add and found:
            text = text[:a + found.start()] + text[a + found.end():]
    return text

# --- Steam must be closed: it rewrites shortcuts.vdf and config.vdf on exit ---

def steam_running():
    return subprocess.run(['pgrep', '-x', 'steam'], stdout=subprocess.DEVNULL).returncode == 0

# DBF_STEAM points at a copy of a Steam folder (testing): leave Steam alone
restart = False
if not os.environ.get('DBF_STEAM') and steam_running():
    print('Steam has to be closed while its shortcuts are changed. It is started again afterwards.')
    try:
        if os.environ.get('DBF_CLOSE_STEAM') == '1':
            answer = 'y'
        else:
            with open('/dev/tty') as tty:
                print('Close Steam now? [Y/N] ', end='', flush=True)
                answer = tty.readline()
    except OSError:
        answer = ''
    if not answer.strip().lower().startswith('y'):
        fail('Nothing was changed.')
    subprocess.Popen(STEAM + ['-shutdown'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    deadline = time.time() + 60
    while steam_running():
        if time.time() > deadline:
            fail('Steam did not close within a minute. Close it yourself and run this again.')
        time.sleep(0.5)
    time.sleep(1)
    restart = True

# --- per account --------------------------------------------------------------

failed = False
compat_ids = set()
new_here = True   # no account had the shortcut yet
removed_ids = set()
for u in users:
    who = names.get(u, u)
    config = os.path.join(steam, 'userdata', u, 'config')
    path = os.path.join(config, 'shortcuts.vdf')
    grid = os.path.join(config, 'grid')
    try:
        root_vdf = read_vdf(open(path, 'rb').read()) if os.path.isfile(path) else []
        sc = field(root_vdf, 'shortcuts')
        if not sc:
            sc = [0, 'shortcuts', []]
            root_vdf.append(sc)
        lst = sc[2]
        done = []

        for l in LAUNCHERS:
            entry = None
            for e in list(lst):
                if e[0] != 0 or which_launcher(e[2]) is not l: continue
                if remove:
                    uid = get(e[2], 'appid', 0) & 0xffffffff
                    if uid and os.path.isdir(grid): clear_art(grid, uid)
                    if uid: removed_ids.add(uid)
                    lst.remove(e)
                    done.append('removed ' + get(e[2], 'appname'))
                elif entry is None:
                    entry = e[2]
            if remove: continue

            exe = '"' + l['exe'] + '"'
            start_dir = '"' + l['start'] + '"'
            # another copy of the game that is still there keeps its shortcut (an older version, the Windows program): two of one name can't be told apart
            wanted = l['name']
            if any(e[0] == 0 and e[2] is not entry and get(e[2], 'appname') == wanted for e in lst):
                wanted += ' - Linux' if native else ' - 2'
            if entry is not None:
                what = 'updated'
                new_here = False
                if get(entry, 'appname') != wanted:
                    what = 'renamed %s to' % get(entry, 'appname')
                    set_field(entry, 1, 'appname', wanted)   # its appid stays, so art and Proton stay
                set_field(entry, 1, 'exe', exe)
                set_field(entry, 1, 'StartDir', start_dir)
                opts = get(entry, 'LaunchOptions')
                if l['marker'] and (l['marker'] not in opts or '%command% ' + l['marker'] in opts):   # the second is ours of before
                    set_field(entry, 1, 'LaunchOptions', l['options'])
                elif not l['marker'] and '%command%' not in opts:
                    set_field(entry, 1, 'LaunchOptions', (opts + ' %command%').strip())
            else:
                what = 'added'
                entry = [[2, 'appid', shortcut_id(exe, wanted)], [1, 'appname', wanted], [1, 'exe', exe],
                         [1, 'StartDir', start_dir], [1, 'icon', ''], [1, 'ShortcutPath', ''],
                         [1, 'LaunchOptions', l['options']], [2, 'IsHidden', 0], [2, 'AllowDesktopConfig', 1],
                         [2, 'AllowOverlay', 1], [2, 'OpenVR', 0], [2, 'Devkit', 0], [1, 'DevkitGameID', ''],
                         [2, 'DevkitOverrideAppID', 0], [2, 'LastPlayTime', 0], [1, 'FlatpakAppID', ''],
                         [1, 'sortas', ''], [0, 'tags', []]]
                lst.append([0, '', entry])
            if os.path.isfile(ICON): set_field(entry, 1, 'icon', ICON)
            name = get(entry, 'appname')
            if not field(entry, 'appid'): entry.insert(0, [2, 'appid', shortcut_id(exe, name)])
            uid = get(entry, 'appid') & 0xffffffff
            compat_ids.add(uid)
            if art:
                os.makedirs(grid, exist_ok=True)
                clear_art(grid, uid)
                for suffix, src in art.items():
                    shutil.copyfile(src, os.path.join(grid, '%d%s%s' % (uid, suffix, os.path.splitext(src)[1].lower())))
            done.append('%s %s' % (what, name))

        for i, e in enumerate(lst): e[1] = str(i)   # entries are keyed 0, 1, 2 ...
        os.makedirs(config, exist_ok=True)
        if os.path.isfile(path): shutil.copyfile(path, path + '.bak')
        data = write_vdf(root_vdf)
        with open(path + '.tmp', 'wb') as f: f.write(data)
        os.replace(path + '.tmp', path)
        print('%s: %s' % (who, ', '.join(done) or 'nothing to remove'))
    except Exception as ex:
        print(paint(31, '%s: FAILED, left unchanged - %s' % (who, ex)))
        failed = True

# Proton Experimental for every shortcut that was added or updated
cfg = os.path.join(steam, 'config', 'config.vdf')
ids = set() if native else removed_ids if remove else compat_ids
if ids and os.path.isfile(cfg):
    try:
        text = open(cfg, encoding='utf-8', errors='surrogateescape').read()
        new = set_compat(text, sorted(ids), not remove)
        if new != text:
            shutil.copyfile(cfg, cfg + '.bak')
            with open(cfg + '.tmp', 'w', encoding='utf-8', errors='surrogateescape') as f: f.write(new)
            os.replace(cfg + '.tmp', cfg)
        if not remove: print('Proton: set to Proton Experimental where none was chosen.')
    except Exception as ex:
        print(paint(31, 'Proton setting FAILED, left unchanged - %s' % ex))
        print('Pick Proton yourself: shortcut > Properties > Compatibility.')
        failed = True

# Game Mode starts Steam again by itself; Desktop Mode needs it started
if restart:
    time.sleep(3)
    if not steam_running():
        subprocess.Popen(STEAM, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         stdin=subprocess.DEVNULL, start_new_session=True)
if failed: sys.exit(1)
if not remove:
    # else the save would be in the Proton prefix of this shortcut, which goes when the shortcut does. Who played already has
    # saves there, which the folder would hide
    if not native and new_here and not os.path.isdir(os.path.join(root, 'documents')):
        os.mkdir(os.path.join(root, 'documents'))
        print('Made the folder documents beside the game: saves, mods and settings are kept there.')
    print('Done. Library art: %d of %d images found.' % (len(art), len(ART)))
    if STEAM[0] != 'steam':
        print('This Steam may only read some folders. If the game does not start, allow it to use this one:')
        print('  flatpak override --user --filesystem="%s" com.valvesoftware.Steam' % start_folder if STEAM[0] == 'flatpak' else
              '  move the game into your home folder, not into a hidden one')
PY
rc=$?
if [ -n "$DBF_IN_TERM" ]; then read -r -p 'Press Enter to close.'; fi
exit $rc

"""Boots a build of the port without a window, with mod packages, on a new save and on an old one, both at once.

Usage: python tests/modpack_boot.py <port.exe> [--frames 3000] <package.zip ...>
Exit 1 if the game crashed or a package was not read. This shows that the game starts with the packages, not how they look.
Each boot has its own data folder in F:/dbf_assets/modpacks/boot, emptied first; the player's own is not touched.
"""
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import ASSETS, OLD_SAVE, RELEASE  # noqa: E402

ROM = RELEASE / 'game/Dragon Ball Fusions (USA) (Decrypted).3ds'      # the update is beside it
SAVE_IN_DATA = 'user/savedata'      # same as SAVE_IN_SET in mod_files.py
WORK = ASSETS / 'modpacks/boot'


def boot(port, frames, packages, name, seconds=60):
    folder = WORK / name
    (folder / 'mods').mkdir(parents=True)
    for package in packages:
        shutil.copy(package, folder / 'mods')
    if name == 'old_save':
        shutil.copytree(OLD_SAVE, folder / SAVE_IN_DATA)
    command = [str(port), '--data', str(folder), '--mute', '--headless', str(frames), str(ROM)]
    try:
        done = subprocess.run(command, cwd=ROM.parent, capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=seconds)
    except subprocess.TimeoutExpired:       # run() has ended the port
        return False, f'{name}: HANGS, stopped after {seconds} s, {folder / "zakuro.log"}'
    text = re.sub(r'\x1b\[[0-9;]*m', '', done.stdout + done.stderr)
    (folder / 'boot.txt').write_text(text, encoding='utf-8')
    about_mods = [line for line in text.splitlines() if 'mods: ' in line]
    # the port exits 0 when the game inside it crashes; only its log says so
    bad = done.returncode != 0 or re.search(r'fatal errors?:|undefined instruction', text, re.I) is not None
    unread = [package.name for package in packages if package.name not in '\n'.join(about_mods)] if packages else []
    warned = any('WARN' in line for line in about_mods)
    good = not (bad or warned or unread)
    lines = [f'{name}: {"CRASHED" if bad else "boots"}, exit {done.returncode}, {folder / "boot.txt"}']
    if unread:
        lines.append(f'  not mentioned in the log: {", ".join(unread)}')
    return good, '\n'.join(lines + ['  ' + line[-220:] for line in about_mods[:12]])


def main():
    arguments, frames = sys.argv[1:], 3000
    if '--frames' in arguments:
        at = arguments.index('--frames')
        frames = int(arguments[at + 1])
        del arguments[at:at + 2]
    paths = [Path(argument).resolve() for argument in arguments]
    if not paths:
        raise SystemExit(__doc__)
    for path in (*paths, ROM):
        if not path.is_file():
            raise SystemExit(f'error: {path} not found')
    if WORK.exists():
        shutil.rmtree(WORK)
    with ThreadPoolExecutor() as pool:
        results = list(pool.map(lambda name: boot(paths[0], frames, paths[1:], name), ('new_save', 'old_save')))
    for _, text in results:
        print(text)
    raise SystemExit(not all(good for good, _ in results))


if __name__ == '__main__':
    main()

"""Shows that the running game reads files from packages: system.jarc is packed twice, whole and damaged.

Usage: python tests/modpack_read_check.py <port.exe>      half a minute
The loader reports damage only when the game asks for the file, so the message proves the read. The game then waits forever
and is stopped. system.jarc is read before the title screen, root.jarc only after it. The work folder
F:/dbf_assets/modpacks/read_check is emptied first. Holds game data: not for sharing.
"""
import shutil
import sys
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import ASSETS  # noqa: E402
import modpack_boot  # noqa: E402
from cpk import Cpk  # noqa: E402
from modpack import GAME_CPKS  # noqa: E402
from modpack_test import package  # noqa: E402

WORK = ASSETS / 'modpacks/read_check'


def main():
    if len(sys.argv) != 2 or not Path(sys.argv[1]).is_file():
        raise SystemExit(__doc__)
    if WORK.exists():
        shutil.rmtree(WORK)
    WORK.mkdir(parents=True)
    modpack_boot.WORK = WORK / 'boot'
    patch = Cpk(GAME_CPKS[1])
    name = next(path for path in patch.files if path.endswith('system.jarc'))
    content = patch.read(name)
    package(WORK / 'whole.zip', 1, {name: (content, 'replace')}, stored=True)
    package(WORK / 'damaged.zip', 1, {name: (content, 'replace')}, stored=True)
    data = bytearray((WORK / 'damaged.zip').read_bytes())
    with zipfile.ZipFile(WORK / 'damaged.zip') as archive:
        data[archive.getinfo(f'files/{name}').header_offset + 30 + len(f'files/{name}') + len(content) // 2] ^= 1
    (WORK / 'damaged.zip').write_bytes(data)
    good = []
    port = Path(sys.argv[1]).resolve()
    with ThreadPoolExecutor() as pool:
        booted = {which: pool.submit(modpack_boot.boot, port, 3000, [WORK / f'{which}.zip'], which, 25) for which in ('whole', 'damaged')}
    for which, result in booted.items():
        text = result.result()[1]
        reported = 'it is damaged' in (modpack_boot.WORK / which / 'zakuro.log').read_text(encoding='utf-8')
        good.append(reported == (which == 'damaged') and (which == 'damaged' or 'boots' in text))
        print(f'{"ok  " if good[-1] else "FAIL"} {which} {name}: damage {"" if reported else "not "}reported\n{text}')
    raise SystemExit(not all(good))


if __name__ == '__main__':
    main()

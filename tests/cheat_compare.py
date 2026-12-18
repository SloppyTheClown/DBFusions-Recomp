"""cheat_compare.py <old boot.exe> [first [last]] - do the Lua cheats change the same memory as the codes they replace?

Runs vanilla v2.2.0 from one saved state, once with the codes of cheats/00040000001AA900.txt in Zakuro's own test
program and once with the Lua scripts in the port's, and compares the whole heap after some frames. Each run has on at most
one cheat of every folder (the k-th of each), so all 252 take as many runs as the biggest folder has cheats. With ONE=1 in
the environment every cheat runs alone, and the numbers count cheats (about 1 s each).
BUTTONS=<ZAKURO_INPUT> in the environment holds buttons. Prints one line per run, details in drive/compare.txt.
"""
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths  # noqa: E402

BUILDS = port_paths.WORK
TITLE = '00040000001AA900'
NEW_BOOT = BUILDS / 't_zakuro_port/release/examples/boot.exe'
STATE, LAST_FRAME = BUILDS / 'drive/d_new.st', 9012  # the state is at frame 8990, in the game's first area
RECOMPILED = BUILDS / f'skip_dll3/{TITLE}.dll'
HEAP, HEAP_SIZE = 0x30000000, 0x2000000
OUT = BUILDS / 'drive/compare'


def run(name, boot, cheats_file, text):
    folder = OUT / name
    shutil.rmtree(folder, ignore_errors=True)
    (folder / 't').mkdir(parents=True)
    target = folder / 'data/cheats' / cheats_file
    target.parent.mkdir(parents=True)
    target.write_text(text, 'utf-8')
    env = dict(os.environ, TMP=str(folder / 't'), TEMP=str(folder / 't'), ZAKURO_DATA=str(folder / 'data'),
               ZAKURO_UPDATE=str(port_paths.GAME_UPDATE), ZAKURO_RASTERIZER='hardware',
               ZAKURO_CLOCK='3944678400000', RUST_LOG='info,cranelift_jit=off,wgpu_core=warn,wgpu_hal=warn',
               ZAKURO_LOAD=str(STATE), ZAKURO_RECOMPILED=str(RECOMPILED), ZAKURO_DUMP_MEM=f'{HEAP:x},{HEAP_SIZE}')
    if os.environ.get('BUTTONS'):
        env['ZAKURO_INPUT'] = os.environ['BUTTONS']
    with open(folder / 'log.txt', 'wb') as log:
        subprocess.run([str(boot), str(port_paths.GAME), str(LAST_FRAME)],
                       env=env, cwd=folder, stdout=log, stderr=log, timeout=120)
    dump = folder / f't/zakuro-dump-0x{HEAP:08X}.bin'
    data = np.fromfile(dump, dtype='<u4').copy()
    stopped = re.findall(r'cheat .* stopped: .*', (folder / 'log.txt').read_text('utf-8', 'replace'))
    if not stopped:
        shutil.rmtree(folder)  # 32 MB each
    return data, stopped


def main():
    old_boot = Path(sys.argv[1])
    codes = (port_paths.PORT / f'cheats/{TITLE}.txt').read_text('utf-8')
    folders = {}
    for name in re.findall(r'^\[(.*)\]$', codes, re.M):
        folders.setdefault(name if name.startswith('Misc') else name.rsplit(' / ', 1)[0], []).append(name)
    groups = [[names[k] for names in folders.values() if k < len(names)] for k in range(max(map(len, folders.values())))]
    # one at a time for Misc, some write the same values
    single = [name for name in groups[0] if name.startswith('Misc')]
    groups[0] = [name for name in groups[0] if name not in single]
    groups = [[name] for name in single] + groups
    if os.environ.get('ONE'):
        groups = [[name] for names in folders.values() for name in names]
    first, last = (int(a) for a in (sys.argv[2:4] + ['0', str(len(groups))][len(sys.argv) - 2:]))

    def old(name, on):
        text = re.sub(r'^\[(.*)\]$', lambda m: m[0] + ('\n*citra_enabled' if m[1] in on else ''), codes, flags=re.M)
        return run(name, old_boot, f'{TITLE}.txt', text)

    def new(name, on):
        return run(name, NEW_BOOT, f'{TITLE}/on.txt', '\n'.join(on))

    base = old('base_old', [])[0]
    other = new('base_new', [])[0]
    print('without cheats, words that differ between the two programs:', int((base != other).sum()), flush=True)

    def compare(k):
        a, _ = old(f'{k}_old', groups[k])
        b, stopped = new(f'{k}_new', groups[k])
        wrong = np.flatnonzero(a != b)
        lines = [f'{k}: {", ".join(groups[k])}'] + stopped
        lines += [f'  {HEAP + int(i) * 4:08X} without {base[i]:08X} codes {a[i]:08X} lua {b[i]:08X}' for i in wrong[:60]]
        return (f'{k}: {len(groups[k])} cheats, codes changed {int((a != base).sum())} words, lua {int((b != base).sum())}, '
                f'{len(wrong)} differ{" STOPPED" if stopped else ""} - {groups[k][0][:70]}'), lines

    with ThreadPoolExecutor(5) as pool, open(BUILDS / 'drive/compare.txt', 'a', encoding='utf-8') as details:
        for line, more in pool.map(compare, range(first, min(last, len(groups)))):
            print(line, flush=True)
            details.write('\n'.join(more) + '\n')


main()

"""Writes licenses/rust-crates.txt: every Rust library in the released program, with its licence texts.

    python scripts/release/make_crate_licences.py      after scripts/port.sh, run it again when Cargo.lock changed
    python scripts/release/make_crate_licences.py --linux      the same for the AppImage, scripts/linux/rust-crates.txt, after scripts/linux/build.py
    ... --out <file>      writes it there, to compare (tests/release)

Texts that are the same are written once. A library that ships no licence file is listed with its authors and the licence it declares.
"""
import json
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths

LINUX = '--linux' in sys.argv
TARGET = 'x86_64-unknown-linux-gnu' if LINUX else 'x86_64-pc-windows-msvc'
NAMES = ('licen', 'copying', 'unlicense', 'notice', 'copyright', 'ofl')
OUT = port_paths.PORT / ('scripts/linux/rust-crates.txt' if LINUX else 'licenses/rust-crates.txt')
PROJECT = port_paths.WORK / ('linux/port' if LINUX else 'port')
if '--out' in sys.argv:
    OUT = Path(sys.argv[sys.argv.index('--out') + 1])


def cargo(*arguments):
    environment = {name: value for name, value in os.environ.items() if name != 'CC'}      # CC is Zig in our shell scripts
    done = subprocess.run(['cargo', *arguments], cwd=PROJECT, env=environment, capture_output=True, text=True, encoding='utf-8')
    if done.returncode:
        raise SystemExit(f'error: cargo {arguments[0]}: {done.stderr[-400:]}')
    return done.stdout


# the libraries that end up in the program; metadata alone also has those only used for building
used = {tuple(line.split()[:2]) for line in cargo('tree', '--prefix', 'none', '-e', 'normal', '--target', TARGET, '-f', '{p}').splitlines() if line}
packages = [package for package in json.loads(cargo('metadata', '--format-version', '1', '--filter-platform', TARGET))['packages']
            if (package['name'], 'v' + package['version']) in used and package['license']]
texts, listing, without = {}, [], 0
for package in sorted(packages, key=lambda package: (package['name'], package['version'])):
    folder = Path(package['manifest_path']).parent
    files = [path for path in folder.rglob('*') if path.is_file() and path.name.lower().startswith(NAMES)
             and path.suffix.lower() in ('', '.md', '.txt', '.mit', '.apache', '.zlib')]
    if not files and 'registry' not in (package['source'] or ''):      # from git or a folder: the licence of its repository
        for parent in list(folder.parents)[:3]:
            if files := [path for path in parent.iterdir() if path.is_file() and path.name.lower().startswith('licen')]:
                break
    numbers = []
    for path in sorted(files):
        text = '\n'.join(line.rstrip() for line in path.read_text(encoding='utf-8', errors='replace').strip().splitlines())
        if text:
            numbers.append(texts.setdefault(text, len(texts) + 1))
    if package['name'].startswith(('zakuro', 'recomp')):       # they don't name an author or address themselves
        package['authors'] = ['fearkov']
        package['repository'] = 'https://github.com/fearkov/' + ('zakuro' if package['name'].startswith('zakuro') else '3dsrecomp')
    authors = ', '.join(author.split(' <')[0] for author in package['authors']) or 'its contributors'
    where = package['repository'] or f"https://crates.io/crates/{package['name']}"
    without += not numbers
    listing.append(f"{package['name']} {package['version']}\n    {package['license']}; {authors}; {where}\n    "
                   + (f"texts: {', '.join(map(str, sorted(set(numbers))))}" if numbers else 'no licence file in the library, see the texts of the same licence below'))
if len(listing) < 100:
    raise SystemExit(f'error: only {len(listing)} libraries found, something is wrong')
parts = ['Rust libraries in Dragon Ball Fusions Recompiled, and their licences.\n'
         'The source of each is at its address and on https://crates.io (that is also where the source of those under the MPL-2.0 is).\n'
         'Where a library offers a choice of licences, we use it under the MIT licence if that is one of them, else the Apache-2.0.\n',
         *listing, *(f"\n{'=' * 30} text {number} {'=' * 30}\n{text}" for text, number in texts.items())]
OUT.write_text('\n'.join(parts) + '\n', encoding='utf-8', newline='\n')
print(f'{OUT.name}: {len(listing)} libraries, {len(texts)} texts, {without} without a licence file, {OUT.stat().st_size // 1024} KB')

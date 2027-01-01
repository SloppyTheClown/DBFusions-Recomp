"""The Rust libraries of our programs: which there are, what changed since somebody looked, and which have a known hole.

    python -X utf8 tests/release/libraries.py changes                 against libraries/<program>.txt
    python -X utf8 tests/release/libraries.py accept "<why>"          those are fine: writes the lists and a line in libraries/changes.md
    python -X utf8 tests/release/libraries.py holes                   asks osv.dev, which gets nothing but the libraries' names and versions

libraries/judged.tsv has the holes we looked at and why they don't matter here. Exit 1 when there is something to look at.
"""
import json
import sys
import time
import tomllib
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths  # noqa: E402

LISTS = Path(__file__).resolve().parent / 'libraries'
PROGRAMS = {
    'game': (port_paths.WORK / 'port/Cargo.lock', port_paths.WORK / 'linux/port/Cargo.lock'),     # Windows and Linux, made by scripts/port.sh and scripts/linux/build.py
    'relay': (port_paths.PORT / 'relay/Cargo.lock',),
    '3DS update sender': (port_paths.PORT / 'console_updater/sender/Cargo.lock',),
}
OSV = 'https://api.osv.dev/v1/'


def locked(program):
    """{'name version': checksum} of everything the program is built from; ours and changed copies have no checksum."""
    found = {}
    for path in PROGRAMS[program]:
        if not path.is_file():
            raise SystemExit(f'error: {path} is not there, build the program first')
        for package in tomllib.loads(path.read_text(encoding='utf-8'))['package']:
            if not package.get('source') and package['name'].startswith(('zakuro', 'fusions', 'dragon-ball')):
                continue
            key, checksum = f'{package["name"]} {package["version"]}', package.get('checksum', package.get('source', 'a copy of ours'))
            if found.setdefault(key, checksum) != checksum:
                raise SystemExit(f'error: {key} has two checksums')
    return found


def list_file(program):
    return LISTS / f'{program.replace(" ", "_")}.txt'


def changes(program):
    """What is different from the list somebody looked at."""
    path, now = list_file(program), locked(program)
    known = dict(line.rsplit(' ', 1) if 'a copy of ours' not in line else (line.removesuffix(' a copy of ours'), 'a copy of ours')
                 for line in path.read_text(encoding='utf-8').splitlines()) if path.is_file() else {}
    return [f'{program}: {"new" if key not in known else "gone" if key not in now else "OTHER CONTENT under the same version"}: {key}'
            for key in sorted(known.keys() | now.keys()) if known.get(key) != now.get(key)]


def accept(why):
    LISTS.mkdir(exist_ok=True)
    log = LISTS / 'changes.md'
    text = log.read_text(encoding='utf-8') if log.is_file() else '# Changes of libraries, newest last (written by libraries.py accept)\n'
    for program in PROGRAMS:
        found = changes(program)
        if found:
            text += f'\n## {time.strftime("%Y-%m-%d")}, {program}: {why}\n' + (
                f'* first list, {len(found)} libraries\n' if not list_file(program).is_file() else ''.join(f'* {line.split(": ", 1)[1]}\n' for line in found))
        list_file(program).write_text(''.join(f'{key} {value}\n' for key, value in sorted(locked(program).items())), encoding='utf-8', newline='\n')
    log.write_text(text, encoding='utf-8', newline='\n')


def ask(path, question=None):
    request = urllib.request.Request(OSV + path, json.dumps(question).encode() if question else None, {'User-Agent': 'release-test', 'Content-Type': 'application/json'})
    with urllib.request.urlopen(request, timeout=60) as answer:
        return json.load(answer)


def judged():
    path = LISTS / 'judged.tsv'
    return {tuple(line.split('\t')[:2]): line.split('\t')[2] for line in path.read_text(encoding='utf-8').splitlines()[1:] if line} if path.is_file() else {}


def holes(program, libraries=None):
    """Known holes nobody has judged for this version. libraries: other ones than the program's, for testing this."""
    names = [key.rsplit(' ', 1) for key in (libraries or sorted(locked(program)))]
    found, known = [], judged()
    for start in range(0, len(names), 500):
        some = names[start:start + 500]
        results = ask('querybatch', {'queries': [{'package': {'name': name, 'ecosystem': 'crates.io'}, 'version': version} for name, version in some]})['results']
        assert len(results) == len(some), 'osv.dev answered fewer than were asked'
        for (name, version), result in zip(some, results):
            for hole in result.get('vulns', []):
                # the same one often has a GHSA number as well, RustSec's is the one to judge
                if hole['id'].startswith('RUSTSEC') and (hole['id'], f'{name} {version}') not in known:
                    about = ask(f'vulns/{hole["id"]}')
                    fixed = [event['fixed'] for one in about['affected'] for ranges in one.get('ranges', []) for event in ranges['events'] if 'fixed' in event]
                    found.append(f'{program}: {name} {version}: {hole["id"]} {about.get("summary", "")} (fixed in {", ".join(fixed) or "no version"})')
    return found


if __name__ == '__main__':
    what = sys.argv[1:2]
    if what == ['accept'] and len(sys.argv) == 3 and sys.argv[2].strip():
        accept(sys.argv[2])
        lines = []
    elif what in (['changes'], ['holes']):
        lines = [line for program in PROGRAMS for line in (changes if what == ['changes'] else holes)(program)]
    else:
        raise SystemExit(__doc__)
    print('\n'.join(lines) or 'nothing')
    raise SystemExit(bool(lines))

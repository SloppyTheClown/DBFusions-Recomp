"""Releases for testers, from the branch dev: <last public release>-dev-1, -dev-2 and so on; after the next public release it starts at 1 again.

    python scripts/release/dev_release.py next                              writes the next number into VERSION; then build, commit and push
    python scripts/release/dev_release.py publish <notes.md> <file> ...     puts the finished files on GitHub as a pre-release

--repo <folder>: another repository of ours that has a file VERSION, e.g. DBFusions-Studio. Needs GitHub's program gh, signed in.
`publish` refuses files of another version, and anything but a clean branch dev that GitHub has too: testers must be able to see what they run.
"""
import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from versions import dev_number, order  # noqa: E402

BRANCH = 'dev'
# The updater up to 0.3.2 reads only the 10 newest releases, and would not find the public one behind more dev releases than that
MOST = 9


def stop(message):
    raise SystemExit(f'error: {message}')


def run(*command, folder):
    done = subprocess.run(command, cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding='utf-8',
                          creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
    if done.returncode:
        stop(f'{" ".join(command[:3])}: {done.stderr.strip()}')
    return done.stdout.strip()


def next_version(releases, tags):
    """releases: as GitHub's API lists them; tags: also those whose release is gone, a number is never used twice"""
    public = [one['tag_name'] for one in releases if not one['draft'] and not one['prerelease'] and dev_number(one['tag_name']) is None]
    if not public:
        stop('there is no public release yet')
    last = max(public, key=order).removeprefix('v')
    used = [dev_number(tag) for tag in tags if re.fullmatch(rf'v?{re.escape(last)}-dev-[0-9]+', tag)]
    return f'{last}-dev-{max(used, default=0) + 1}'


def publish(repo, name, version, releases, notes, files):
    for file in (notes, *files):
        if not file.is_file():
            stop(f'{file} is not there')
    written = (repo / 'VERSION').read_text(encoding='utf-8').strip()
    if written != version:
        stop(f'VERSION says {written}, the next dev release is {version}')
    wrong = [file.name for file in files if f'-{version}-' not in file.name]
    if wrong:
        stop(f'not of version {version}: {", ".join(wrong)}')
    if not any(file.name.endswith('-windows-x64.zip') for file in files):
        stop('the -windows-x64.zip is missing, which the updater looks for')
    if run('git', 'rev-parse', '--abbrev-ref', 'HEAD', folder=repo) != BRANCH:
        stop(f'dev releases are made from the branch {BRANCH}')
    if run('git', 'status', '--porcelain', folder=repo):
        stop('there are changes that are not committed')
    run('git', 'fetch', '-q', 'origin', folder=repo)
    commit = run('git', 'rev-parse', 'HEAD', folder=repo)
    if commit != run('git', 'rev-parse', f'origin/{BRANCH}', folder=repo):
        stop(f'push {BRANCH} first')
    for_testers = [one['tag_name'] for one in releases if dev_number(one['tag_name']) is not None]
    if len(for_testers) >= MOST:
        stop(f'{len(for_testers)} dev releases are on GitHub, {MOST} is the most (see MOST). Delete old ones first: {", ".join(sorted(for_testers, key=order)[:3])}')

    paths = [str(file.resolve()) for file in files]
    print(run('gh', 'release', 'create', f'v{version}', *paths, '-R', name, '--target', commit, '--prerelease', '--title', version, '--notes-file', str(notes.resolve()), folder=repo))
    there = json.loads(run('gh', 'api', f'repos/{name}/releases/tags/v{version}', folder=repo))
    digests = {one['name']: one['digest'] for one in there['assets']}
    for file in files:
        ours = 'sha256:' + hashlib.sha256(file.read_bytes()).hexdigest()
        if digests.get(file.name) != ours:
            stop(f'{file.name} on GitHub is not the file here: {digests.get(file.name)}, {ours}')
        print(f'{file.name} {ours}')


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument('do', choices=('next', 'publish'))
    options.add_argument('notes', nargs='?', type=Path)
    options.add_argument('files', nargs='*', type=Path)
    options.add_argument('--repo', type=Path, default=Path(__file__).resolve().parents[2])
    given = options.parse_args()
    repo = given.repo.resolve()
    name = re.search(r'github\.com[:/](.+?)(?:\.git)?$', run('git', 'remote', 'get-url', 'origin', folder=repo))[1]
    releases = json.loads(run('gh', 'api', f'repos/{name}/releases?per_page=100', folder=repo))
    tags = [line.rsplit('/', 1)[1] for line in run('git', 'ls-remote', '--tags', '--refs', 'origin', folder=repo).splitlines()]
    version = next_version(releases, tags)
    if given.do == 'next':
        (repo / 'VERSION').write_text(version + '\n', encoding='utf-8', newline='\n')
        print(f'{repo / "VERSION"}: {version}')
    elif given.notes and given.files:
        publish(repo, name, version, releases, given.notes, given.files)
    else:
        stop('publish needs the notes and the files')


if __name__ == '__main__':
    main()

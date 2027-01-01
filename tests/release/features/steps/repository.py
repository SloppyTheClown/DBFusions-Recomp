"""01: what is on GitHub and what a push would add."""
import functools
import os
import re
import subprocess

from behave import given, then, when

import port_paths
import support

REPOSITORIES = (port_paths.PORT, port_paths.DECOMP)
SECRETS = r'gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[0-9A-Z]{16}|xox[abpr]-[A-Za-z0-9-]{20,}|sk-[A-Za-z0-9_-]{30,}|BEGIN [A-Z ]*PRIVATE KEY'
# starts of files that are made from the game: 3DS cartridge, title, CIA's certificates, CRI archive, compiled ARM code list
GAME_FILES = {0x100: (b'NCSD', b'NCCH'), 0: (b'CPK ', b'JARC', b'\x20\x20\x00\x00')}


def git(folder, *command, codes=(0,)):
    done = subprocess.run(['git', *command], cwd=folder, capture_output=True, stdin=subprocess.DEVNULL, creationflags=support.NO_WINDOW, timeout=300)
    assert done.returncode in codes, f'git {" ".join(command[:3])}: {done.stderr.decode("utf-8", "replace")[-500:]}'
    return done.stdout


def check_script():
    # FUSIONS_GITHUB_CHECK: the maintainer's github_check.py, which compares GitHub with what was there after our last push
    path = support.own_setting('FUSIONS_GITHUB_CHECK')
    assert path.is_file(), f'{path} is missing'
    return path


@functools.cache
def github():
    """Asked once for a run. Exit 2: it could not check."""
    code, text = support.run(port_paths.Path(support.sys.base_prefix) / 'python.exe', '-X', 'utf8', check_script(), 'check', *REPOSITORIES)
    assert code in (0, 1), text[-2000:]
    return text


def nothing_about(*words):
    lines = [line for line in github().splitlines() if line.strip().startswith(words)]
    assert not lines, '\n'.join(lines)


@given('the state of GitHub after our last push')
def _(context):
    kept = list((check_script().parent / 'state').glob('*.json'))
    assert len(kept) >= len(REPOSITORIES), 'no known state, see github_check.py record'


@when('we are about to push')
@when('the release files on GitHub are compared with the list from our last release')
def _(context):
    github()


@then('every commit, branch and tag on GitHub is one this PC knows')
def _(context):
    nothing_about('UNKNOWN', 'PUSH NOT', 'ANOTHER ACCOUNT', 'NEW TAG', 'TAG MOVED', 'GONE')


@then('no history was rewritten')
def _(context):
    nothing_about('REWRITTEN', 'HISTORY CHANGED')


@then('the people and keys with write access are the same as before')
def _(context):
    nothing_about('ACCESS')


@then('each has the same SHA-256 and was uploaded by us')
def _(context):
    nothing_about('RELEASE')


@given('somebody pushed a commit and removed it with a force push')
def _(context):
    # in made-up repositories, among other attacks
    context.planted = support.script(check_script().with_name('test_github_check.py'))


@then('the check names the push and we do not push')
def _(context):
    right, planted = re.search(r'(\d+) of (\d+) cases right', context.planted).groups()
    assert right == planted, context.planted


@when('everything about to be pushed is searched')
def _(context):
    """The files git has now, and each commit GitHub doesn't have yet: what a later commit takes out again would still be public."""
    context.found = {}


def new_too(folder):
    """In the port also files git doesn't know yet, they are in the next commit. The decomp has some that are held back."""
    return folder == port_paths.PORT


def search(pattern):
    found = []
    for folder in REPOSITORIES:
        # -I: text only. The working files too, they are the next commit; licence texts name people on purpose
        lines = git(folder, 'grep', *(['--untracked'] if new_too(folder) else []), '-I', '-n', '-i', '-E', '-e', pattern, '--', ':!licenses', ':!*LICENSE*', ':!*rust-crates.txt', codes=(0, 1)).decode('utf-8', 'replace').splitlines()
        added = git(folder, 'log', '-p', '--no-ext-diff', '--no-textconv', '--format=commit %h %ae %ce', 'HEAD', '--not', '--remotes=origin', '--', ':!licenses').decode('utf-8', 'replace').splitlines()
        lines += [f'unpushed commit: {line}' for line in added if line[:1] in '+c' and re.search(pattern, line, re.IGNORECASE)]
        found += [f'{folder.name}: {line[:200]}' for line in lines]
    return found


@then('there is no {private_thing} in it')
def _(context, private_thing):
    escaped = lambda words: '|'.join(re.escape(word).replace('/', r'[\\/]+') for word in words)     # noqa: E731
    if private_thing.startswith('game file'):
        found = []
        for folder in REPOSITORIES:
            for name in git(folder, 'ls-files', '-z', *(['-c', '-o', '--exclude-standard'] if new_too(folder) else [])).decode().split('\0'):
                path = folder / name
                if name and path.is_file() and path.suffix not in ('.c', '.cpp', '.h', '.rs', '.py', '.md', '.txt', '.inc', '.s'):
                    with open(path, 'rb') as file:
                        start = file.read(0x200)
                    if any(start[at:].startswith(marks) for at, marks in GAME_FILES.items()):
                        found.append(f'{folder.name}: {name}')
    elif private_thing.startswith('password'):
        found = search(SECRETS)
    elif private_thing.startswith('name or folder'):
        found = search(escaped([os.environ['USERNAME']]) + r'|[A-Z]:[\\/]+Users[\\/]+[A-Za-z0-9]{2}')     # one letter: made-up names in unit tests
    elif private_thing.startswith('e-mail'):
        found = [line for line in search(r'[A-Z0-9._%+-]+@[A-Z0-9-]+(\.[A-Z0-9-]+)*\.(com|org|net|de|io|dev|me|edu)\b')
                 if not re.search(r'@(users\.noreply\.github|example)\.', line) and ': libs/' not in line and ': console/font8x8_basic.h:' not in line]       # other people's code with their names
    else:
        # FUSIONS_PRIVATE_WORDS: names of the maintainer's folders, separated by ;
        found = search(escaped(str(support.own_setting('FUSIONS_PRIVATE_WORDS')).split(';')))
    assert not found, f'{len(found)} places:\n' + '\n'.join(found[:25])


@when('the workflow files are read')
def _(context):
    context.workflows = [path for folder in REPOSITORIES for path in (folder / '.github/workflows').glob('*.y*ml')]


@then('each has read-only permissions')
def _(context):
    for path in context.workflows:
        text = path.read_text(encoding='utf-8')
        assert re.search(r'^permissions:\s*(read-all|\{\}|\n\s+contents: read)\s*$', text, re.M) and not re.search(r':\s*write\b', text), f'{path.name} may write'


@then('each outside action is pinned to an exact commit')
def _(context):
    loose = [f'{path.parents[2].name}/{path.name}: {used}' for path in context.workflows for used in re.findall(r'uses:\s*(\S+)', path.read_text(encoding='utf-8'))
             if not used.startswith('./') and not re.search(r'@[0-9a-f]{40}$', used)]
    assert not loose, 'a tag can be moved to other code:\n' + '\n'.join(loose)

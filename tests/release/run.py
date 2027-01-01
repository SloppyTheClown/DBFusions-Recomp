"""Runs the release scenarios (features/*.feature) and writes a report. Windows.

    python -X utf8 tests/release/run.py push                              before a push: the repository, quick
    python -X utf8 tests/release/run.py build   <zip> <AppImage>          a build for testing
    python -X utf8 tests/release/run.py release <zip> <AppImage>          everything, on the finished files; publish_check.py wants this one
    python -X utf8 tests/release/run.py after   <zip> <AppImage>          what can be checked only when it is published
        --only <text>       only scenarios with this in their name or file, several with | between (and 14, always), for working on them; never counts for a release

    run.py answer <version> "<scenario>" passed|failed --note "<who, what was seen>"        a scenario a person has to look at
    run.py answer <version> "<scenario>" "let through" --note "<why>"                       only when the maintainer said so, for these files

The report: <parent>/_Releases/reports/<version>/report.html. Exit 0: every scenario passed. 1: something failed or is open. 2: wrong use.
A scenario without a script, broken off or missing is open, never passed. It works in <RECOMP_WORK>/release_tests, with the Python
packages of requirements.txt in env there:
    python -m venv <RECOMP_WORK>/release_tests/env
    <RECOMP_WORK>/release_tests/env/Scripts/python -m pip install --only-binary :all: -r tests/release/requirements.txt
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parents[1])]
import port_paths  # noqa: E402
import results  # noqa: E402
from support import VERSION_IN_NAME  # noqa: E402

BASE = port_paths.WORK / 'release_tests'
REPORTS = port_paths.WORKSPACE / '_Releases/reports'
NO_WINDOW = 0x08000000
AT_ONCE = 4             # features that are not @heavy; those run alone
LONGEST = 45 * 60       # seconds for one feature
SAFETY = '14_testing_is_safe.feature'   # judges the run, so it comes last


def use_environment():
    """Starts the script again with the Python that has behave, unless it is this one."""
    if Path(sys.prefix).resolve() == (BASE / 'env').resolve():
        return
    python = BASE / 'env/Scripts/python.exe'
    if not python.is_file():
        raise SystemExit(f'error: {python} is missing, see the top of run.py')
    # without a console of its own the program gets no output unless it is handed over
    raise SystemExit(subprocess.run([str(python), '-X', 'utf8', *sys.argv], stdout=sys.stdout, stderr=sys.stderr, creationflags=NO_WINDOW).returncode)


def own_setting(name):
    """A setting of local_settings.txt that has no default, None when it isn't there."""
    value = str(port_paths.setting(name, ''))
    return None if value == '.' else value


def progress(title, total):
    """The maintainer's progress panel, when FUSIONS_PROGRESS_PANEL names its folder."""
    if folder := own_setting('FUSIONS_PROGRESS_PANEL'):
        sys.path.append(folder)
        try:
            from jobpanel import Job
            return Job(title, total=total)
        except ImportError:
            pass


def run_feature(name, chosen, folder, job, environment, longest):
    """One behave for a feature. Gives key -> (result, message, seconds)."""
    output, log = folder / f'{name}.json', folder / f'{name}.log'
    where = [f'features/{name}:{one["line"]}' for one in chosen]
    command = [sys.executable, '-X', 'utf8', '-m', 'behave', '--no-color', '--no-snippets', '--no-summary', '-f', 'json', '-o', str(output), *where]
    with open(log, 'wb') as text:
        process = subprocess.Popen(command, cwd=folder, env=environment, stdin=subprocess.DEVNULL, stdout=text, stderr=subprocess.STDOUT, creationflags=NO_WINDOW)
        job.add(process)
        try:
            process.wait(longest)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            print(f'{name}: broken off after {longest} seconds')
    found = results.read_behave(output)
    if len(found) < len(chosen):
        print(f'{name}: {len(chosen) - len(found)} scenarios without a result, see {log}\n{log.read_text(encoding="utf-8", errors="replace")[-1500:]}')
    return found


def test(run, files, features, folder, only=None, longest=LONGEST, protected=None, reports=REPORTS):
    """Runs the scenarios in `features` (folders, the first has steps/ too). Gives the report, which is written to `reports`."""
    import watch
    if folder.exists():
        shutil.rmtree(folder)       # only ever <RECOMP_WORK>/release_tests/run or a test's temporary folder
    shutil.copytree(features[0], folder / 'features', ignore=shutil.ignore_patterns('__pycache__'))
    for more in features[1:]:
        for path in Path(more).glob('*.feature'):
            shutil.copy(path, folder / 'features')
    expected = results.scenarios(folder / 'features', run)
    chosen = [one for one in expected if not only or one['file'] == SAFETY or any(part.lower() in f'{one["file"]} {one["name"]}'.lower() for part in only.split('|'))]
    if all(one['file'] == SAFETY for one in chosen) and only:
        raise SystemExit('error: no scenario fits')
    hashes = {Path(file).name: results.sha256(file) for file in files}
    screen = watch.test_screen()
    environment = dict(os.environ, PYTHONPATH=os.pathsep.join((str(HERE), str(port_paths.PORT))), PYTHONUTF8='1', FUSIONS_RUN=str(folder), FUSIONS_FILES=json.dumps([str(Path(file).resolve()) for file in files]),
                       # test_screen.ps1 and the program itself read it; with one screen test_screen.ps1 finds another way
                       **({'FUSIONS_TEST_WINDOW': f'{screen[0] + 20},{screen[1] + 20}'} if screen else {}))
    if protected is None:
        protected = watch.places_of_the_user(port_paths.RELEASE, (own_setting('FUSIONS_PROTECTED') or '').split(';') if own_setting('FUSIONS_PROTECTED') else ())
    before = watch.state_of(protected)
    groups = {}
    for one in chosen:
        groups.setdefault(one['file'], []).append(one)
    judge = groups.pop(SAFETY, None)
    panel, found, job = progress(f'Release tests ({run})', len(groups) + bool(judge)), {}, watch.Job()
    windows = watch.WindowWatch(job, filter(None, (own_setting('FUSIONS_TEST_PROGRAMS') or '').split(';')))
    windows.start()

    def one_group(name):
        if windows.screen_gone:
            return {}       # the user needs the screen: the rest stays open
        got = run_feature(name, groups[name], folder, job, environment, longest)
        if panel:
            panel.step(name)
        return got
    try:
        heavy = [name for name, ones in groups.items() if any(one['heavy'] for one in ones)]
        with ThreadPoolExecutor(AT_ONCE) as pool:
            for got in pool.map(one_group, [name for name in groups if name not in heavy]):
                found.update(got)
        for name in heavy:
            found.update(one_group(name))
        if windows.screen_gone:
            print('broken off: the screen for tests is gone, the user has started to use it. Run again later.')
        time.sleep(1)       # a program that is just ending is not one that was left running
        left = job.end()
        windows.stop()
        state = {'left_running': left, 'focus': windows.focus, 'place': windows.place, 'windows': len(windows.windows), 'protected': len(before),
                 'changed': watch.changes(before, watch.state_of(protected))}
        (folder / 'state.json').write_text(json.dumps(state), encoding='utf-8')
        if judge:
            job = watch.Job()
            found.update(run_feature(SAFETY, judge, folder, job, environment, longest))
            job.end()
    finally:
        windows.stop()
        job.end()
    for one in chosen:
        one['result'], one['message'], one['seconds'] = found.get(one['key'], (results.NOT_RUN, '', 0))
        if one['person'] and one['result'] == results.NO_SCRIPT:
            one['result'] = results.PERSON
    if panel:
        panel.__exit__(None, None, None)
    version = next((match[1] for name in hashes if (match := VERSION_IN_NAME.fullmatch(name))), 'no-version')
    git = subprocess.run(['git', 'describe', '--always', '--dirty', '--abbrev=12', '--exclude=*'], cwd=port_paths.PORT, capture_output=True, text=True, creationflags=NO_WINDOW)
    report = {'version': version, 'run': run, 'only': only, 'time': time.strftime('%Y-%m-%d %H:%M'), 'commit': git.stdout.strip() or 'unknown', 'files': hashes,
              'fingerprint': results.fingerprint(expected), 'scenarios': chosen}
    # a run of another kind must not take the place of the one a release needs
    results.write_report(report, Path(reports) / version / ('' if run == 'release' and not only else 'some' if only else run))
    return report


def answer(given, reports=REPORTS):
    folder = Path(reports) / given.version
    try:
        report = json.loads((folder / 'report.json').read_text(encoding='utf-8'))
    except OSError:
        raise SystemExit(f'error: no release run of {given.version} in {folder}')
    if not any(one['name'] == given.scenario and (one['person'] or given.answer == 'let through') for one in report['scenarios']):
        raise SystemExit('error: the report has no such scenario' + ('' if given.answer == 'let through' else ' for a person'))
    path = folder / 'answers.json'
    answers = json.loads(path.read_text(encoding='utf-8')) if path.is_file() else []
    answers.append({'scenario': given.scenario, 'answer': given.answer, 'note': given.note, 'files': report['files'], 'time': time.strftime('%Y-%m-%d %H:%M')})
    path.write_text(json.dumps(answers, indent=1), encoding='utf-8')
    results.write_report(report, folder)
    print(f'written to {folder / "report.html"}')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    kinds = parser.add_subparsers(dest='run', required=True)
    for name in (*results.RUNS, 'after'):
        kind = kinds.add_parser(name)
        kind.add_argument('files', nargs='*', type=Path)
        kind.add_argument('--only')
    kind = kinds.add_parser('answer')
    kind.add_argument('version')
    kind.add_argument('scenario')
    kind.add_argument('answer', choices=('passed', 'failed', 'let through'))
    kind.add_argument('--note', required=True)
    given = parser.parse_args()
    if given.run == 'answer':
        return answer(given)
    for file in given.files:
        if not file.is_file():
            parser.error(f'{file} is not there')
    if given.run in ('release', 'after') and {file.suffix for file in given.files} != {'.zip', '.AppImage'}:
        parser.error('needs the Windows zip and the Linux AppImage')
    features = [HERE / 'features', *([own_setting('FUSIONS_MORE_FEATURES')] if own_setting('FUSIONS_MORE_FEATURES') else [])]
    report = test(given.run, given.files, features, BASE / 'run', given.only)
    for one in report['scenarios']:
        if one['result'] in (results.FAILED, results.NOT_RUN):
            print(f'{one["result"].upper()} {one["file"]}: {one["name"]}\n    ' + '\n    '.join(one['message'].splitlines()[:4] if one['message'].startswith('ASSERT') else one['message'].splitlines()[-4:]))
    count = {}
    for one in report['scenarios']:
        count[one['result']] = count.get(one['result'], 0) + 1
    print(', '.join(f'{number} {result}' for result, number in sorted(count.items())))
    print(f'report: {REPORTS / report["version"]}')
    return int(set(count) != {results.PASSED})


if __name__ == '__main__':
    if sys.argv[1:2] != ['answer']:
        use_environment()
    raise SystemExit(main())

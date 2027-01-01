"""Plants faults in made-up runs and checks that a release is refused for each: python -X utf8 tests/release/test_runner.py

No game, no window; needs the environment of run.py. Exit 1 when a fault was not noticed.
"""
import argparse
import contextlib
import io
import json
import shutil
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import run
import results
import publish_check
import watch

STEPS = '''
import os, subprocess, sys, time
from pathlib import Path
from behave import given, when, then
@given('a start')
@when('it works')
@then('it is right')
def _(context): pass
@then('it is wrong')
def _(context): assert False, 'planted'
@then('behave dies')
def _(context): os._exit(1)
@then('it hangs')
def _(context): time.sleep(60)
@then('it gives up')
def _(context): context.scenario.skip('planted')
@then('a program stays')
def _(context): subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'], creationflags=0x08000000)
@then('a save is overwritten')
def _(context): (Path(os.environ['FUSIONS_RUN']).parent / 'save.bin').write_text('other')
'''
SAFETY = '''@run-push
Feature: Safety
  @blocker
  Scenario: Nothing changed
    Given the SHA-256 of the user's saves, settings, mods and Steam shortcuts
    When the whole test run is over
    Then none of them has changed

  @blocker
  Scenario: Nothing left
    When the test run is over or was broken off
    Then every program it started has ended by itself
'''
GOOD = 'Scenario: Good\n    Given a start\n    When it works\n    Then it is right\n'


class Made:
    """A made-up release with scenarios of its own."""

    def __init__(self, root, scenario, tags):
        self.root, self.reports = Path(root), Path(root) / 'reports'
        self.features = self.root / 'features'
        (self.features / 'steps').mkdir(parents=True)
        (self.features / 'steps/planted.py').write_text(STEPS)
        for name in ('environment.py', 'steps/safety.py'):
            shutil.copy(run.HERE / 'features' / name, self.features / name)
        self.write(f'  @blocker\n  {GOOD}\n  {tags}\n  {scenario}')
        (self.features / run.SAFETY).write_text(SAFETY)
        self.save = self.root / 'save.bin'
        self.save.write_text('mine')
        self.files = [self.root / f'DragonBallFusions-9.9.9-{end}' for end in ('windows-x64.zip', 'Linux-x86_64.AppImage')]
        for file in self.files:
            file.write_text(file.name)

    def write(self, text):
        (self.features / '01_made.feature').write_text(f'@run-release\nFeature: Made\n{text}')

    def run(self, kind='release', only=None):
        return run.test(kind, self.files, [self.features], self.root / 'run', only, longest=8, protected=[self.save], reports=self.reports)

    def answer(self, answer, other_files=False):
        run.answer(argparse.Namespace(version='9.9.9', scenario='Planted', answer=answer, note='planted'), self.reports)
        if other_files:
            path = self.reports / '9.9.9/answers.json'
            answers = json.loads(path.read_text())
            answers[0]['files'][self.files[0].name] = '0' * 64
            path.write_text(json.dumps(answers))


def planted(ending):
    return f'Scenario: Planted\n    Given a start\n    When it works\n    Then {ending}\n'


def after(change=lambda made: None, **how):
    def do(made):
        made.run(**how)
        change(made)
    return do


# name: (the last step, tags, what is done, may it be published, words in the answer)
CASES = {
    'everything is right': ('it is right', '@blocker', after(), True, 'YES'),
    'a scenario fails': ('it is wrong', '@blocker', after(), False, 'Planted: failed'),
    'one that is no blocker fails': ('it is wrong', '', after(), True, 'YES'),
    'a step has no script': ('nobody wrote this', '@blocker', after(), False, 'Planted: no script yet'),
    'the test program dies': ('behave dies', '@blocker', after(), False, 'did not finish'),
    'a test hangs': ('it hangs', '@blocker', after(), False, 'did not finish'),
    'a test skips itself': ('it gives up', '@blocker', after(), False, 'Planted: no script yet'),
    'a program is left running': ('a program stays', '', after(), False, 'Nothing left: failed'),
    'a save of the user changes': ('a save is overwritten', '', after(), False, 'Nothing changed: failed'),
    'other files than the tested ones': ('it is right', '@blocker', after(lambda made: made.files[0].write_text('rebuilt')), False, 'no report'),
    'a scenario is taken out after the run': ('it is wrong', '@blocker', after(lambda made: made.write(f'  @blocker\n  {GOOD}')), False, 'were changed'),
    'only a build run': ('it is right', '@blocker', after(kind='build'), False, 'no report'),
    'only some scenarios': ('it is wrong', '@blocker', after(only='Good'), False, 'no report'),
    'a person has not looked': ('somebody likes it', '@blocker @person', after(), False, 'a person has to look'),
    'a person has looked': ('somebody likes it', '@blocker @person', after(lambda made: made.answer('passed')), True, 'YES'),
    'the maintainer lets it through': ('it is wrong', '@blocker', after(lambda made: made.answer('let through')), True, 'let through: Planted'),
    'it was let through for other files': ('it is wrong', '@blocker', after(lambda made: made.answer('let through', True)), False, 'Planted: failed'),
}


def prepare(name, root):
    """The slow part, several at once."""
    ending, tags, do, _, _ = CASES[name]
    made = Made(root, planted(ending), tags)
    do(made)
    return made


def judge(name, made):
    _, _, _, may, words = CASES[name]
    text = io.StringIO()
    with contextlib.redirect_stdout(text):
        code = publish_check.main(made.files, made.reports, [made.features])
    return None if (code == 0) == may and words in text.getvalue() else f'{name}: exit {code}\n{text.getvalue()}'


def windows():
    """The watch for windows, with a window that is open anyway in the part of a bad test window: none is opened for this."""
    class Pretend:
        def __init__(self, process):
            self.process = process

        def has(self, process):
            return process == self.process

        def stop_program(self, process):
            self.stopped = process

        def stop_all(self):
            self.stopped = 'all'
    front, process = watch.user.GetForegroundWindow(), watch.wintypes.DWORD()
    watch.user.GetWindowThreadProcessId(front, watch.ctypes.byref(process))
    if not process.value:
        return 'windows: no window is in front, the check could not be made'
    guilty, innocent = watch.WindowWatch(Pretend(process.value)), watch.WindowWatch(Pretend(-1))
    for one in (guilty, innocent):
        one.on_focus(None, None, front)
        one.look()
        for window in one.wrong_since:
            one.wrong_since[window] -= 2 * watch.GRACE
        one.look()
    wrong = []
    usual, watch.test_screen = watch.test_screen, lambda: None
    guilty_job, innocent.had_screen = guilty.job, True
    innocent.look()
    watch.test_screen = usual
    if not innocent.screen_gone or innocent.job.stopped != 'all':
        wrong.append('nothing was ended when the screen for tests went away')
    if getattr(guilty_job, 'stopped', None) != process.value:
        wrong.append('a program that got the focus was not ended')
    if not guilty.focus:
        wrong.append('the focus was not noticed')
    if watch.test_screen() and not guilty.place:
        wrong.append('a window at the wrong place was not noticed')
    if innocent.focus or innocent.place:
        wrong.append('blamed for a window of somebody else')
    return 'windows: ' + ', '.join(wrong) if wrong else None


def main():
    run.progress = lambda *_: None      # made-up runs are not for the maintainer's panel
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        roots = [Path(folder) / str(number) for number in range(len(CASES))]
        with contextlib.redirect_stdout(io.StringIO()), ThreadPoolExecutor(6) as pool:
            made = list(pool.map(prepare, CASES, roots))
        wrong = [text for text in (*map(judge, CASES, made), windows()) if text]
    print('\n'.join(wrong + [f'{len(CASES) + 1 - len(wrong)} of {len(CASES) + 1} cases right']))
    return int(bool(wrong))


if __name__ == '__main__':
    run.use_environment()
    raise SystemExit(main())

"""behave reads this by itself: what every scenario gets."""
import os
import shutil
import traceback
from pathlib import Path

from behave.model_core import Status

import window


def before_scenario(context, scenario):
    # a scenario with a step nobody has written yet is not started half: run.py reports it as open
    if any(context._runner.step_registry.find_match(step) is None for step in scenario.all_steps):
        scenario.skip('no script yet')
        return
    context.folder = Path(os.environ['FUSIONS_RUN']) / 'work' / f'{Path(scenario.filename).stem}_{scenario.line}'
    context.folder.mkdir(parents=True)


def after_scenario(context, scenario):
    # an unpacked release has 240 MB; what failed is kept to look at
    if hasattr(context, 'folder') and scenario.status.name == 'passed':
        shutil.rmtree(context.folder, ignore_errors=True)


def after_step(context, step):
    # behave's JSON has the message of a failed step only, not of one that stopped on another error
    if step.status.name == 'error':
        step.status = Status.failed
        step.error_message = ''.join(traceback.format_exception(step.exception))[-3000:]


def after_all(context):
    window.Reader.end()

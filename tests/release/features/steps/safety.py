"""14: run.py watched the whole run and wrote state.json; this feature comes last and judges it. Also the scenarios that are one script of ours."""
import json
import os
from pathlib import Path

from behave import given, then, when

import port_paths
import support


def state():
    return json.loads((Path(os.environ['FUSIONS_RUN']) / 'state.json').read_text(encoding='utf-8'))


@given("the SHA-256 of the user's saves, settings, mods and Steam shortcuts")
def _(context):
    assert state()['protected'], 'no file of the user was found to watch'


@when('the whole test run is over')
@when('the test run is over or was broken off')
@when('the test run opens windows')
def _(context):
    context.state = state()


def nothing(found):
    assert not found, '\n'.join(found[:25])


@then('none of them has changed')
def _(context):
    nothing(context.state['changed'])


@then('none ever takes the focus')
def _(context):
    nothing(context.state['focus'])


@then("all of them lie on the test screen, behind the user's windows")
def _(context):
    nothing(context.state['place'])


@then('every program it started has ended by itself')
def _(context):
    nothing(context.state['left_running'])


@when('a scenario is skipped, missing its script or broken off')
def _(context):
    # with made-up scenarios, among other faults
    context.planted = support.run(support.sys.executable, '-X', 'utf8', port_paths.PORT / 'tests/release/test_runner.py')


@then('the report shows it as open and the release is refused')
def _(context):
    assert context.planted[0] == 0, context.planted[1][-3000:]


@when('recomplauncher.json is compared with the program')
def _(context):
    context.text = support.script(port_paths.PORT / 'tests/launcher_file_test.py')


@then('every option, setting and folder in it exists')
def _(context):
    pass    # the script ends with an error when one does not


@given('real and made-up saves with characters from mods')
def _(context):
    pass    # ex_save_test.py makes them and takes copies of the real ones


@when('they are split for the original game and joined again')
def _(context):
    support.script(port_paths.PORT / 'tests/ex_save_test.py')
    support.script(port_paths.PORT / 'tests/ex_save_port_test.py')


@then('they are the same as before, byte for byte')
def _(context):
    pass    # both scripts end with an error when they are not

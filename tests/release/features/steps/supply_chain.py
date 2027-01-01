"""02: libraries.py has the lists and asks osv.dev."""
import os

from behave import given, then, when

import libraries
import port_paths
import support


@when('the libraries of the {program} are looked up in the OSV database')
def _(context, program):
    # one with a hole everybody knows first: an answer without holes must mean that there are none
    assert libraries.holes(program, ['time 0.1.42']), 'osv.dev does not know a hole it had, so its answer says nothing'
    context.holes = libraries.holes(program)


@then('none has a known hole that we have not judged and written down')
def _(context):
    assert not context.holes, '\n'.join(context.holes)


@when('the lock files are compared with the last release')
def _(context):
    context.changes = [line for program in libraries.PROGRAMS for line in libraries.changes(program)]


@then('each new or changed library is listed in the report with the reason')
def _(context):
    # after a look at them: libraries.py accept "<why>" writes libraries/changes.md, which goes with the release's commit
    assert not context.changes, 'nobody has looked at these:\n' + '\n'.join(context.changes)


@then('the build uses exactly the locked versions')
def _(context):
    for project, target in (('port', 'x86_64-pc-windows-msvc'), ('linux/port', 'x86_64-unknown-linux-gnu')):
        environment = {name: value for name, value in os.environ.items() if name != 'CC'}
        code, text = support.run('cargo', 'tree', '--locked', '--offline', '--target', target, '--depth', '0', folder=port_paths.WORK / project, env=environment)
        assert code == 0, f'{project}: {text[-800:]}'


@when('the licence list is made again')
def _(context):
    context.made = {}
    for ending, options in (('.zip', ()), ('.AppImage', ('--linux',))):
        context.made[ending] = context.folder / f'crates{ending}.txt'
        support.script(port_paths.PORT / 'scripts/release/make_crate_licences.py', *options, '--out', context.made[ending])


@then('it equals the one in the release')
def _(context):
    support.unpack_zip(support.file_under_test('.zip'), context.folder / 'zip')
    support.unpack_appimage(support.file_under_test('.AppImage'), context.folder / 'appimage')
    for ending, place in (('.zip', 'zip/DragonBallFusions/licenses/rust-crates.txt'), ('.AppImage', 'appimage/usr/share/doc/DragonBallFusions/licenses/rust-crates.txt')):
        made, shipped = (set(path.read_text(encoding='utf-8').split('\n\n')[0].splitlines()) for path in (context.made[ending], context.folder / place))
        lists = [{line for line in path.read_text(encoding='utf-8').splitlines() if line and not line.startswith(' ') and line.count(' ') == 1 and line[-1].isdigit()}
                 for path in (context.made[ending], context.folder / place)]
        assert lists[0] == lists[1], f'{ending}: not in the release: {sorted(lists[0] - lists[1])}, only in the release: {sorted(lists[1] - lists[0])}'
        assert made and shipped


@given('a fresh copy of the emulator at the version we use')
def _(context):
    context.zakuro = port_paths.WORKSPACE / 'References/zakuro'
    assert (context.zakuro / 'Cargo.toml').is_file()


@when('all our patches are applied')
def _(context):
    context.said = support.script(port_paths.PORT / 'runtime/fix_zakuro.py', context.zakuro, context.folder / 'zakuro', port_paths.PORT / 'cheats/lua')


@then('none is refused and none is left out')
def _(context):
    # the script ends with an error when one doesn't fit; each leaves its lines behind
    patches = sorted((port_paths.PORT / 'runtime/zakuro_patches').glob('*.patch'))
    numbers = [int(path.name[:4]) for path in patches]
    assert numbers == list(range(numbers[0], numbers[0] + len(numbers))), f'numbers are missing or there twice: {numbers}'
    assert (context.folder / 'zakuro/crates/zakuro/src/updater.rs').is_file(), context.said[-500:]

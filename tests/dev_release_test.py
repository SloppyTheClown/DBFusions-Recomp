"""The numbers of dev releases: python tests/dev_release_test.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts/release'))
from dev_release import next_version  # noqa: E402
from versions import order  # noqa: E402

# as in versions_are_in_order of runtime/update_files.rs
ORDER = ['0.1.0-alpha.1', 'v0.1.0-alpha.2', '0.1.0-alpha.10', '0.1.0-beta', '0.1.0', '0.1.0.1', '0.1.0.2', '0.1.0.10', '0.1.0-dev-1', '0.1.0-dev-2', '0.1.0-dev-10',
         '0.1.1-alpha', '0.2', '1.0.0']
for one, other in zip(ORDER, ORDER[1:]):
    assert order(one) < order(other), (one, other)


def release(tag, before=False, draft=False):
    return {'tag_name': tag, 'prerelease': before, 'draft': draft}


public = [release('v0.3.1'), release('v0.3.2'), release('v0.4.0-alpha', True), release('v0.5.0', draft=True)]
assert next_version(public, ['v0.3.1', 'v0.3.1-dev-7', 'v0.3.2']) == '0.3.2-dev-1'
assert next_version(public, ['v0.3.2-dev-9', 'v0.3.2-dev-10', 'v0.3.2']) == '0.3.2-dev-11'
# forgotten to mark as a pre-release: still no public one
assert next_version([*public, release('v0.3.2-dev-1')], ['v0.3.2-dev-1']) == '0.3.2-dev-2'
assert next_version([*public, release('v0.3.3')], ['v0.3.2-dev-10']) == '0.3.3-dev-1'
print('dev releases: numbers right')

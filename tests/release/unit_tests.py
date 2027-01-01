"""The Rust tests inside our sources, for scenarios about what no window shows. They run on a copy of their own, <RECOMP_WORK>/release_tests/build."""
import os
import re
import subprocess
import threading

import updater_build

LOCK = threading.Lock()


def run(package, words, options=(), ignored=False):
    """Runs the tests of a package with `words` in their name; ignored: those marked #[ignore], which take long. Gives the names of those that passed; a failed one is an AssertionError."""
    with LOCK:
        zakuro = updater_build.sources()
        environment = {name: value for name, value in os.environ.items() if name not in ('CC', 'FUSIONS_DEVELOPER', 'PYTHONPATH')}
        done = subprocess.run(['cargo', 'test', '-j', str(updater_build.WORKERS), '-p', package, *options, '--target-dir', str(updater_build.PLACE / 't_test'), words, *(['--', '--ignored'] if ignored else [])],
                              cwd=zakuro, env=environment, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              creationflags=updater_build.HIDDEN | updater_build.BELOW_NORMAL)
    text = done.stdout.decode('utf-8', 'replace')
    passed = re.findall(r'^test (\S+) \.\.\. ok', text, re.M)
    assert done.returncode == 0 and passed, text[-2500:]
    return ' '.join(passed)

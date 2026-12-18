"""Checks mods/character_limit/build_code.py: 0x800 builds, unusable limits and a wrong row of the site list are refused.

Usage: python tests/limit_code_test.py      about 15 s; needs the decomp set up (its configure.py) with your code.bin
"""
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths  # noqa: E402
import limit_sites  # noqa: E402

BUILD = 'import build_code, sys; build_code.build(int(sys.argv[1], 0), sys.argv[2], sys.argv[3])'
failures = []


def check(condition, what):
    print(('ok   ' if condition else 'FAIL ') + what)
    if not condition:
        failures.append(what)


def build(limit):
    """Exit code and output. The decomp's src/ and the site list are always used, so an empty source folder is enough."""
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / 'empty').mkdir()
        done = subprocess.run([sys.executable, '-c', BUILD, limit, f'{folder}/empty', f'{folder}/out'],
                              cwd=port_paths.PORT / 'mods/character_limit', capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr


# 0x440 is retail's value, 0x801 does not fit the instructions, 0x2000 is above LARGEST_LIMIT
with ThreadPoolExecutor(4) as pool:
    good, *refused = pool.map(build, ('0x800', '0x440', '0x801', '0x2000'))
check(good[0] == 0 and 'OK: ' in good[1], 'character limit 0x800 builds')
for limit, (code, output) in zip(('0x440', '0x801', '0x2000'), refused):
    check(code != 0 and 'FAILED: ' in output, f'character limit {limit} refused')

# cmp r0, #0x440 encodes as E3500E44
row = {'address': '100000', 'second': '', 'form': 'immediate', 'value': 'LIMIT'}
check(limit_sites.new_words(lambda address: 0xE3500E44, row, 0x800) == {0x100000: 0xE3500B02},
      'site row moves cmp #0x440 to #0x800')
try:
    limit_sites.new_words(lambda address: 0xE3500E44, dict(row, value='LIMIT+0x10'), 0x800)
    check(False, 'site row with the wrong retail value refused')
except ValueError:
    check(True, 'site row with the wrong retail value refused')
if failures:
    sys.exit(f'{len(failures)} check(s) failed')
print('all checks passed')

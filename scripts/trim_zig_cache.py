"""Empty Zig's compile cache when it has grown too big. Zig never removes anything from it by itself.

    trim_zig_cache.py <cache folder> [--max-gb N] [--empty]

port.sh and rbuild (test_env.sh) run this before they compile. Limit: --max-gb, else ZIG_CACHE_MAX_GB, else 40: a few days of
builds; without a limit it was 137 GB after two weeks (2026-12-31). --empty: whatever the size.
The whole cache goes, never a part of it: Zig's lists in h/ name the files in o/. The next build is slow once.
While a compiler runs the cache is left alone; the next build tries again. Exit 0 also then, a build must not fail over this;
1 = the folder is not a Zig cache, or it could not be removed.
"""
import argparse
import concurrent.futures
import os
import pathlib
import random
import shutil
import stat
import subprocess
import sys

GB = 2 ** 30
SAMPLE = 8000  # folders measured of a big cache: all 470,000 take minutes, this many a few seconds
COMPILERS = {'zig.exe', 'recomp_fusions.exe'}


def folder_size(path):
    try:
        return sum(f.stat().st_size for f in os.scandir(path) if f.is_file(follow_symlinks=False))
    except FileNotFoundError:
        return 0


def cache_size(cache):
    """Size of o/, where nearly everything is; estimated from a random sample when there are many folders."""
    folders = [e.path for e in os.scandir(cache / 'o') if e.is_dir(follow_symlinks=False)]
    sample = folders if len(folders) <= SAMPLE else random.sample(folders, SAMPLE)
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        total = sum(pool.map(folder_size, sample, chunksize=100))
    return total * len(folders) / max(1, len(sample))


def compiler_running():
    if os.name != 'nt':
        return False  # there the rename below is safe: open files stay readable
    listed = subprocess.run(['tasklist', '/fo', 'csv', '/nh'], capture_output=True, text=True, errors='replace',
                            creationflags=subprocess.CREATE_NO_WINDOW, check=True).stdout
    return any(line.split('","')[0].strip('"').lower() in COMPILERS for line in listed.splitlines())


def make_writable_and_retry(action, path, _error):
    os.chmod(path, stat.S_IWRITE)
    action(path)


def remove(folder):
    """Remove a cache that was moved aside, 8 folders at once (one after the other takes many minutes)."""
    for part in ('o', 'h', 'z', 'b', 'tmp'):
        if (folder / part).is_dir():
            inner = [e.path for e in os.scandir(folder / part) if e.is_dir(follow_symlinks=False)]
            with concurrent.futures.ThreadPoolExecutor(8) as pool:
                list(pool.map(lambda p: shutil.rmtree(p, onexc=make_writable_and_retry), inner))
    shutil.rmtree(folder, onexc=make_writable_and_retry)


def main():
    args = argparse.ArgumentParser()
    args.add_argument('cache', type=pathlib.Path)
    args.add_argument('--max-gb', type=float, default=float(os.environ.get('ZIG_CACHE_MAX_GB') or 40))
    args.add_argument('--empty', action='store_true')
    args = args.parse_args()
    cache = args.cache.absolute()
    aside = cache.with_name(cache.name + '_old')
    if aside.is_dir():  # an earlier run was stopped while it removed this
        remove(aside)
    if not cache.exists():
        return 0
    if cache.is_symlink() or cache.is_junction() or not ((cache / 'o').is_dir() and (cache / 'h').is_dir()):
        print(f'not a Zig cache, left alone: {cache}', file=sys.stderr)
        return 1
    size = cache_size(cache)
    if size <= args.max_gb * GB and not args.empty:
        return 0
    if compiler_running():
        print(f"Zig's cache has about {size / GB:.0f} GB, but a compiler is running: left alone")
        return 0
    print(f"emptying Zig's cache, about {size / GB:.0f} GB (limit {args.max_gb:g} GB); this build takes longer", flush=True)
    try:
        cache.rename(aside)  # fails while a program has a file open in it, so a build that just started keeps its cache
    except PermissionError:
        print('it is in use: left alone')
        return 0
    cache.mkdir()
    remove(aside)
    return 0


if __name__ == '__main__':
    sys.exit(main())

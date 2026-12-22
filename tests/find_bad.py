"""find_bad.py <dll> [first last [first last ..]]   which of our functions break the running game: runs slices of them alone, split until single.

Slices are positions in glue_functions[] (functions with calls), see FUSIONS_OVERRIDE_RANGE. A slice is bad when the game
aborts or draws over 5% more or less than with the original code (a little varies by itself: our code costs other cycles). """
import concurrent.futures, os, pathlib, re, shutil, subprocess, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import port_paths
dll = sys.argv[1]
work = port_paths.WORK
tools = pathlib.Path(__file__).resolve().parent
source = (work / 'mod_ov/mod.c').read_text(encoding='utf-8')
table = re.search(r'const GlueFunction glue_functions\[\] = \{\n(.*?)\n\};', source, re.S)[1].splitlines()
names = [re.search(r'RECOMP_ORIGINAL\(0x([0-9A-F]+)\)', line)[1] for line in table]
bash = shutil.which('bash')
FRAMES = int(os.environ.get('FRAMES', 12001))
def settings():
    """the variables rrun of test_env.sh works with, as Windows paths"""
    out = subprocess.run([bash, '-c', f'. "{(tools.parent / "scripts/test_env.sh").as_posix()}"; printf "%s\\n" "$ZAKURO_BOOT" "$GAME" "$GAME_UPDATE"'], capture_output=True, text=True).stdout
    return [str(pathlib.Path(x)) for x in out.splitlines()]
def run(first, last):
    """as rrun, but stops as soon as the game has aborted (the program itself goes on waiting)"""
    out = work / f'run_bad_{first}_{last}'
    shutil.rmtree(out, ignore_errors=True)
    (out / 'data').mkdir(parents=True)
    env = dict(os.environ, FUSIONS_OVERRIDE='original' if last < first else 'ours', FUSIONS_OVERRIDE_RANGE=f'{first}-{last}', TMP=str(out), TEMP=str(out),
               ZAKURO_UPDATE=update, ZAKURO_RECOMPILED=str(pathlib.Path(dll)), ZAKURO_DATA=str(out / 'data'), ZAKURO_RASTERIZER='hardware',
               ZAKURO_MASH_BUTTONS='1', ZAKURO_DUMP_AT=str(FRAMES - 1), RUST_LOG='info,cranelift_jit=off,wgpu_core=warn,wgpu_hal=warn')
    env.pop('FUSIONS_OVERRIDE_LOG', None)
    log = out / 'log.txt'
    with open(log, 'wb') as f:
        p = subprocess.Popen([boot, game, str(FRAMES)], env=env, stdout=f, stderr=subprocess.STDOUT)
        for _ in range(180):
            try: p.wait(0.5); break
            except subprocess.TimeoutExpired:
                if b'abort: ' in log.read_bytes(): p.kill(); p.wait()
        else: p.kill(); p.wait()
    text = log.read_text(encoding='utf-8', errors='replace')
    draws = re.findall(r'\| (\d+) draws', text)
    shutil.rmtree(out, ignore_errors=True)
    return (draws[-1] if draws else '?', 'abort: ' in text, re.findall(r'abort: (.*)', text)[:1])
if __name__ == '__main__':
    boot, game, update = settings()
    given = [int(x) for x in sys.argv[2:]]
    spans = list(zip(given[::2], given[1::2])) or [(i * len(names) // 8, (i + 1) * len(names) // 8 - 1) for i in range(8)]
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        good = pool.submit(run, 1, 0).result()
        print('original', good, len(names), 'functions', flush=True)
        while spans:
            results, spans = list(zip(spans, pool.map(lambda s: run(*s), spans))), []
            for (a, b), r in results:
                if not r[1] and r[0] != '?' and abs(int(r[0]) - int(good[0])) < int(good[0]) / 20: continue
                print(a, b, names[a] if a == b else '', r, flush=True)
                if a < b:
                    parts = min(4, b - a + 1)
                    spans += [(a + i * (b - a + 1) // parts, a + (i + 1) * (b - a + 1) // parts - 1) for i in range(parts)]

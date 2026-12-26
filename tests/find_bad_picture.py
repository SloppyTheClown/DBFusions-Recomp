"""find_bad_picture.py <dll> <glue.c> <state> <frames past the state> <good.png> <bad.png>   which of our functions causes a fault that shows
in a saved scene (tests/scenes.sh): runs slices of glue_functions[] alone (FUSIONS_OVERRIDE_RANGE), split until single.

good.png and bad.png are strips of scenes.sh, original and ours, of the same scene and length. A slice is bad when the bottom screen of its
last picture is nearer to the bad one, so the fault has to show there.
The first range holds nothing: when that is bad too, the fault is in a function without calls (FUSIONS_OVERRIDE_RANGE leaves those on) or in a mod
(FUSIONS_OVERRIDE=original turns the mods off as well; FUSIONS_OFF=<mod> one alone)."""
import concurrent.futures, os, pathlib, re, shutil, subprocess, sys
import numpy as np
from PIL import Image
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import port_paths
dll, glue, state, frames, good, bad = sys.argv[1:7]
table = re.search(r'const GlueFunction glue_functions\[\] = \{\n(.*?)\n\};', pathlib.Path(glue).read_text(encoding='utf-8'), re.S)[1].splitlines()
names = [re.search(r'RECOMP_ORIGINAL\(0x([0-9A-F]+)\)', line)[1] for line in table]
bash = shutil.which('bash')
def bottom(path): return np.asarray(Image.open(path).convert('RGB')).astype(int)[158:302, 480:720]
good, bad = bottom(good), bottom(bad)
def is_bad(span):
    tag = f'bis{span[0]}_{span[1]}'
    env = dict(os.environ, FUSIONS_OVERRIDE_RANGE=f'{span[0]}-{span[1]}')
    subprocess.run([bash, str(pathlib.Path(__file__).with_name('scenes.sh')), 'ours', dll, tag, frames, '1', state], env=env, capture_output=True)
    strip = port_paths.WORK / f'drive/d_nw_{tag}_ours_{state}.png'
    if not strip.exists(): return 'no picture'
    seen = bottom(strip)
    return 'bad' if np.abs(seen - bad).mean() < np.abs(seen - good).mean() else 'good'
with concurrent.futures.ThreadPoolExecutor(6) as pool:
    n = len(names)
    spans = [(n + 1, n + 1)] + [(i * n // 5, (i + 1) * n // 5 - 1) for i in range(5)]
    print(n, 'functions', flush=True)
    while spans:
        results, spans = list(zip(spans, pool.map(is_bad, spans))), []
        for (a, b), r in results:
            if r == 'no picture' or a > n and r == 'bad': sys.exit(f'{a}-{b}: {r}; with a > {n} none of the slices is ours, so the fault is not in these functions, see the top of this file')
            print(a, b, names[a] if a == b and a < n else '', r, flush=True)
            if r != 'good' and a < b:
                parts = min(6, b - a + 1)
                spans += [(a + i * (b - a + 1) // parts, a + (i + 1) * (b - a + 1) // parts - 1) for i in range(parts)]

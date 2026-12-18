"""Share of differing pixels per frame between picture strips of two port runs (port_drive.py's d_<name>.png).

  python compare_pictures.py <a.png> <b.png> [<a> <b>...]     240 pixels per frame, top and bottom screen

Moving scenes differ a little between any two runs that are not in step: look at what is over a few percent.
"""
import sys
import numpy as np
from PIL import Image

for a, b in zip(sys.argv[1::2], sys.argv[2::2]):
    x, y = (np.asarray(Image.open(p).convert('RGB')).astype(int) for p in (a, b))
    if x.shape != y.shape: print(a, 'sizes differ', x.shape, y.shape); continue
    different = np.abs(x - y).max(axis=2) > 24
    print(a.split('/')[-1], ' '.join(f'{different[14:158, i:i + 240].mean():.1%}/{different[158:, i:i + 240].mean():.1%}'
                                     for i in range(0, x.shape[1], 240)))

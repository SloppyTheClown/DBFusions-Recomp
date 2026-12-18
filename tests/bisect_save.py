"""bisect_save.py <dll> <mod.c it was built from> <frames> <frame to look at> <x0,y0,x1,y1 of the top screen> <in=...> : which of our functions, run alone, change that part of the picture.
Continues the later save (with_save.sh). Positions are those of glue_functions[] in mod.c (the stats file has another order)."""
import os,re,subprocess,sys,concurrent.futures as cf
from pathlib import Path
from PIL import Image,ImageChops,ImageStat
dll,glue,frames,look,box,inp=sys.argv[1:7]; box=tuple(map(int,box.split(',')))
table=open(glue,encoding='utf8').read().split('const GlueFunction glue_functions[] = {',1)[1].split('\n};',1)[0]
names=re.findall(r'RECOMP_ORIGINAL\((0x[0-9A-Fa-f]+)\)',table)
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths
drive=port_paths.WORK/'drive'
def run(a,b):
    n=f'bis_{a}_{b}'; e=dict(os.environ,FUSIONS_OVERRIDE='original' if b<a else 'ours',FUSIONS_OVERRIDE_RANGE=f'{max(a,0)}-{max(b,0)}'); e.pop('FUSIONS_OVERRIDE_LOG',None)
    r=subprocess.run([sys.executable,'-X','utf8',str(Path(__file__).with_name('port_drive.py')),frames,'80','mash=1500','at='+look,'dll='+dll,inp,f'{n}=-@{port_paths.ASSETS}/mods/repack'],env=e,capture_output=True,text=True,encoding='utf8')
    p=drive/f'd_{n}/t/zakuro-top-{look}.ppm'
    im=Image.open(p).convert('RGB').crop(box) if p.exists() else None
    if im: im.load()
    return im
with cf.ThreadPoolExecutor(8) as pool:
    good=run(1,0); n=len(names); spans=[(i*n//8,(i+1)*n//8-1) for i in range(8)]
    while spans:
        res=list(zip(spans,pool.map(lambda s:run(*s),spans))); spans=[]
        for (a,b),im in res:
            d=999 if im is None else sum(ImageStat.Stat(ImageChops.difference(im,good)).mean)/3
            print(a,b,names[a] if a==b else '',round(d,2),flush=True)
            if d>10 and a<b:
                k=min(4,b-a+1); spans+=[(a+i*(b-a+1)//k,a+(i+1)*(b-a+1)//k-1) for i in range(k)]

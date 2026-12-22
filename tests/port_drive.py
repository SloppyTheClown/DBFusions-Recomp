"""port_drive.py <frames> <seconds> key=value... name=code.bin@set ...
Parallel scripted runs of the port's test program; contact sheets in <RECOMP_WORK>/drive/d_<name>.png. code '-' = retail, set '-' = retail files.
keys: in=<ZAKURO_INPUT> mash=<until> at=<f,f,..> mem=<addr,len;..> save=<frame> (state d_<name>.st) load=<state file> dll=<recompiled code of that code.bin, else interpreted> nosave=1 lua=<folder of scripts, over those built into boot.exe> on=<cheat name>|<name> or on=@<file of names>
pack=<package.zip>|<zip>  savedata=<folder> (a copy, in place of the set's)  pictures=<folder> (photos from an earlier run, copied)  mods=<a data folder's mods folder> (order and all)"""
import os,shutil,subprocess,sys,glob,re
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from PIL import Image,ImageDraw
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths
S=port_paths.WORK/'drive'; S.mkdir(parents=True,exist_ok=True)  # same disk as the sets: files are hard-linked
M='mods/00040000001AA900'
BOOT=str(port_paths.WORK/'t_zakuro_port/release/examples/boot.exe')  # of the copy with our changes (runtime/fix_zakuro.py), the cheat scripts are in it
G=port_paths.GAME; U=port_paths.GAME_UPDATE
frames,limit,*rest=sys.argv[1:]; o={}; runs=[]
for a in rest:
    k,v=a.split('=',1)
    if k in('in','mash','at','mem','save','load','dll','nosave','scale','lua','on','pack','savedata','pictures','mods'): o[k]=v
    else: runs.append((k,*v.split('@')))
def one(r):
    name,code,src=r; d=S/('d_'+name); shutil.rmtree(d,ignore_errors=True); (S/f'd_{name}.png').unlink(missing_ok=True); (d/'t').mkdir(parents=True); (d/'data'/M/'exefs').mkdir(parents=True)
    if src!='-':
        src=Path(src)
        for f in (src/M/'romfs').rglob('*'):
            if f.is_file():
                t=d/'data'/M/'romfs'/f.relative_to(src/M/'romfs'); t.parent.mkdir(parents=True,exist_ok=True); os.link(f,t)
        if not o.get('nosave'): shutil.copytree(src/'user/savedata',d/'data/user/savedata')
    if 'mods' in o: shutil.copytree(o['mods'],d/'data/mods',dirs_exist_ok=True)
    for zipped in o['pack'].split('|') if 'pack' in o else []: shutil.copy(zipped,d/'data/mods')
    if 'savedata' in o: shutil.copytree(o['savedata'],d/'data/user/savedata')
    if 'pictures' in o: shutil.copytree(o['pictures'],d/'data/character_pictures')
    if code!='-': shutil.copy(code,d/'data'/M/'exefs/code.bin')
    if 'on' in o or 'lua' in o:
        scripts=d/'data/cheats/00040000001AA900'; scripts.mkdir(parents=True)
        for f in Path(o['lua']).glob('*.lua') if 'lua' in o else []: shutil.copy(f,scripts)
        on=o.get('on',''); (scripts/'on.txt').write_text(Path(on[1:]).read_text('utf-8') if on[:1]=='@' else on.replace('|','\n'),'utf-8')
    e=dict(os.environ,TMP=str(d/'t'),TEMP=str(d/'t'),ZAKURO_UPDATE=str(U),ZAKURO_DATA=str(d/'data'),ZAKURO_RASTERIZER=os.environ.get('ZAKURO_RASTERIZER','hardware'),ZAKURO_CLOCK='3944678400000',RUST_LOG=os.environ.get('RUST_LOG','info,cranelift_jit=off,wgpu_core=warn,wgpu_hal=warn'),ZAKURO_KEYBOARD='Test')
    if 'in' in o: e['ZAKURO_INPUT']=o['in']
    if 'mash' in o: e['ZAKURO_MASH_BUTTONS']='1'; e['ZAKURO_MASH_UNTIL']=o['mash']
    if 'at' in o: e['ZAKURO_DUMP_AT']=o['at']
    if 'mem' in o: e['ZAKURO_DUMP_MEM']=o['mem']
    if 'save' in o: e['ZAKURO_SAVE_AT']=o['save']+':'+str(S/f'd_{name}.st')
    if 'load' in o: e['ZAKURO_LOAD']=o['load'].replace('NAME',name)
    if 'dll' in o: e['ZAKURO_RECOMPILED']=o['dll']
    with open(d/'log.txt','wb') as log:
        p=subprocess.Popen([BOOT,str(G),frames],env=e,cwd=d,stdout=log,stderr=log)
        import time; end=time.time()+float(limit); st=''
        while p.poll() is None and not st:
            time.sleep(.2); st='TIMEOUT' if time.time()>end else 'LOG FLOOD' if (d/'log.txt').stat().st_size>5e6 else ''
        if st: p.kill(); p.wait()
        else: st=f'exit {p.returncode}'
    t=(d/'log.txt').read_text('utf8','replace')
    shots=[]
    for f in (d/'t').glob('zakuro-top-*.ppm'):
        n=re.fullmatch(r'zakuro-top-(\d+)\.ppm',f.name)
        if n: shots.append(int(n[1]))
    shots.sort()
    if shots:
        z=float(o.get('scale','0.6')); w,h=int(400*z),int(240*z); cols=6
        sheet=Image.new('RGB',(w*cols,(2*h+14)*((len(shots)+cols-1)//cols))); dr=ImageDraw.Draw(sheet)
        for i,n in enumerate(shots):
            x,y=w*(i%cols),(2*h+14)*(i//cols); dr.text((x,y),str(n),fill='yellow')
            sheet.paste(Image.open(d/f't/zakuro-top-{n}.ppm').resize((w,h)),(x,y+14))
            b=d/f't/zakuro-bottom-{n}.ppm'
            if b.exists(): sheet.paste(Image.open(b).resize((int(320*z),h)),(x+int(40*z),y+14+h))
        sheet.save(S/f'd_{name}.png')
    return f'{name}: {st} '+' | '.join(l[:150] for l in t.splitlines() if re.search('outcome|fatal|undefined|speed:|changed since|could not|loaded the state|cheats from|cheat .* stopped|script:',l))[:700]
with ThreadPoolExecutor(6) as x:
    for l in x.map(one,runs): print(l)

# leaf ARM game functions we matched: no BL/BLX, no branch out, size 40..400
import csv,struct,sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import DECOMP,GAME_CODE
CONFIG=DECOMP/'config/v2.2.0'
code=open(GAME_CODE,'rb').read()
mode={r['address']:r['mode'] for r in csv.DictReader(open(CONFIG/'functions.csv'))}
side={r['address']:(r['side'],r['name']) for r in csv.DictReader(open(CONFIG/'report_functions.csv'))}
out=[]
for r in csv.DictReader(open(CONFIG/'matched.csv')):
    a=int(r['address'],16); n=int(r['size'],16)
    if not 40<=n<=400 or mode.get(r['address'])!='arm': continue
    ok=True
    for i in range(a,a+n,4):
        w=struct.unpack_from('<I',code,i-0x100000)[0]
        c=w>>28
        if c!=15 and (w>>24)&15==11: ok=False
        if c!=15 and (w>>24)&15==10:
            o=((w&0xffffff)^0x800000)-0x800000
            if not a<=i+8+o*4<a+n: ok=False
        if (w&0x0ffffff0)==0x012fff30: ok=False
    if ok: out.append((a,n,side.get(r['address'],('?','?')),r['source']))
open(sys.argv[1],'w').write('\n'.join(f'{a:08X} {n} {s[0]} {s[1]} {p}' for a,n,s,p in out))
print(len(out))
from collections import Counter
print(Counter(s[0] for _,_,s,_ in out))

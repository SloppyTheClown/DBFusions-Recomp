"""Matched functions defined as `void` although another source file declares them with a result and uses it.

Run from the decomp checkout: python <this repo>/glue/dropped_results.py > list.txt
Text search only, so a hit needs a look at the function's code. One line per function: name, file, users.
"""
import re,glob,collections
fs=[f for d in ('src','libs','include') for e in ('cpp','c','h','hpp') for f in glob.glob(d+'/**/*.'+e,recursive=True)]
D={};N=collections.defaultdict(list)
for f in fs:
    t=re.sub(r'//.*','',open(f,encoding='utf-8',errors='replace').read())
    for m in re.finditer(r'(?:extern "C"\s+)?(?:__softfp\s+)?([\w*&]+(?:\s+[\w*&]+)*[\s*&]+)(FUN_[0-9a-f]{8})\s*\([^;{}]*?\)\s*([;{])',t):
        ty=re.sub(r'\b(extern|inline|static|return|__softfp)\b','',m[1]).split()
        ty=' '.join(ty)
        if not ty or m[1].strip().startswith('return'): continue
        if m[3]=='{': D[m[2]]=(ty,f)
        elif ty!='void':
            x=t.count('\n',0,m.start()); used=len(re.findall(r'(?<![;{}\n)])[^;{}\n]*\S[ (]*'+m[2]+r'\(',t[m.end():]))
            N[m[2]].append((ty,f,used))
for k,(ty,f) in sorted(D.items()):
    users=sorted({(t,u.replace('\\','/')) for t,u,used in N[k] if used and t!='else'})
    if ty=='void' and users: print(k,f.replace('\\','/'),'; '.join(f'{t} in {u}' for t,u in users))

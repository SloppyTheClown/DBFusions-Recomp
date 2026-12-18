"""Missing arguments in the functions make_glue.py refuses (it never compares those), by comparing the source's
declarations with the registers the callee's code reads.

Run from the decomp checkout: python <this repo>/glue/refused_args.py <make_glue output>... > report.txt
MISSING = look at the callee. Known noise: structs passed by value, struct results (hidden pointer in r0), coprocessor
reads (mrc), jumps into a shared tail. undeclared = no plain declaration found (methods, templates): not checked.
"""
import re,sys,csv,pathlib
import callee_reads as C, original_calls as O
rows={r[0]:(int(r[1],16),r[2]) for r in list(csv.reader(open('config/v2.2.0/matched.csv')))[1:]}
names={}
hdr='\n'.join(p.read_text(encoding='utf-8',errors='replace') for d in('include','libs') for p in pathlib.Path(d).rglob('*.h*'))
und=0; hits=0; looked=0
for a in sorted({l.split()[1].strip(':') for f in sys.argv[1:] for l in open(f) if l.startswith('refused')}):
    size,src=rows[a]; t=pathlib.Path(src).read_text(encoding='utf-8',errors='replace'); at=int(a,16); looked+=1
    for c in set(O.calls(at,size)[0]):
        if at<=(c&~1)<at+size: continue
        need=C.reads(c)
        if not need: continue
        f=f'FUN_{c&~1:08x}'
        d=re.findall(r'\b'+f+r'\s*\(([^()]*)\)\s*(?:const)?\s*[;{]',t) or re.findall(r'\b'+f+r'\s*\(([^()]*)\)\s*[;{]',hdr)
        if not d: und+=1; print('undeclared',a,src,f,sorted(need)); continue
        ps=[x.strip() for x in d[0].split(',') if x.strip() and x.strip()!='void']
        if '...' in ps: continue
        fl=sum(1 for x in ps if re.match(r'(const )?float\b(?!\s*\*)',x)); core=len(ps)-fl
        miss=[r for r in need if (r[0]=='r' and int(r[1:])>=core) or (r[0]=='s' and int(r[1:])>=fl)]
        if miss: hits+=1; print('MISSING',a,src,f,d[0],sorted(miss))
print(looked,'functions',hits,'hits',und,'undeclared')

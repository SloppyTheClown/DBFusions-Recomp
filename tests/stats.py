"""stats.py <stats file>...   sums the per-function statistics the glue writes to FUSIONS_OVERRIDE_LOG, lists functions with differences"""
import sys
for p in sys.argv[1:]:
    rows=[l.split() for l in open(p)]; h=rows[0]; d=[dict(zip(h[1:-1],map(int,r[1:-1])),name=r[0],first_bad=r[-1]) for r in rows[1:]]
    print(p.split('/')[-1],'functions',len(d),{k:sum(x[k] for x in d) for k in h[1:-1] if sum(x[k] for x in d)})
    bad=[x for x in d if any(x[k] for k in('wrong_result','wrong_write','missed_write','wrong_call','abandoned')) or x['sabotaged']>x['caught']]
    for x in bad[:25]: print('  ',x['name'],{k:v for k,v in x.items() if v and k not in('name','our_cost','real_cost','no_effect')})
    if len(bad)>25: print('  ...',len(bad))

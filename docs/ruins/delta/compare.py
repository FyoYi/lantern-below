"""Compare the two exported playable surveys using identical masks."""
from collections import Counter, deque
from pathlib import Path
import re

root = Path(__file__).parent
for folder in (root.parent / 'delta193', root):
    rows = (folder / 'survey.txt').read_text(encoding='utf8').splitlines()
    g = [line[4:] for line in rows if line.startswith('VAL ')]
    n = len(g)
    assert all(len(row)==n for row in g)
    spawn = [tuple(map(int, line.split()[1:3])) for line in rows if line.startswith('START ')]
    assert len(spawn)==32
    protected = {(x+i, y+j) for x,y in spawn for i in range(-3,4) for j in range(-3,4)}
    walk = {(x,y) for y,row in enumerate(g) for x,c in enumerate(row) if c in '.gufirmsdp=~'}
    outside = {p for p in walk if g[p[1]][p[0]] not in 'id=~' and p not in protected}
    def neighbors(x,y):
        yield x+1,y
        yield x-1,y
        yield x,y+1
        yield x,y-1
    cover = {(x,y) for y,row in enumerate(g) for x,c in enumerate(row) if c in 'tkol'
             and (x,y) not in protected and any(q in outside for q in neighbors(x,y))}
    d = {q:0 for p in cover for q in neighbors(*p) if q in walk}
    queue = deque(d)
    while queue:
        p = queue.popleft()
        for q in neighbors(*p):
            if q in walk and q not in d:
                d[q] = d[p]+1
                queue.append(q)
    vals = sorted(d[p] for p in outside)
    roads = [len(m[0]) for row in g+[''.join(r) for r in zip(*g)] for m in re.finditer('[rp]+',row)]
    print(n,'walk',len(walk),'outdoor floor',len(outside),'usable',len(cover),
          Counter(g[y][x] for x,y in cover),'density %',round(100*len(cover)/(len(cover)+len(outside)),2))
    print('to cover mean/p90/max',round(sum(vals)/len(vals),2),vals[len(vals)*9//10],max(vals),
          'road max / runs >=60',max(roads),sum(x>=60 for x in roads))
    print('board bytes',n*n+2,'u16 distances',2*n*n,'fog bool payload',n*n*(4*34+33))

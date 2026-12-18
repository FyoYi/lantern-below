"""Data-driven diagrams and eight-seat opening estimates. Run from repo root."""
import csv, heapq, math, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from exposure import ray

board = (HERE.parents[2]/'src/editor/moon.txt').read_text().splitlines()
assert ''.join(board) == next(line.split()[-1] for line in (HERE/'audit.txt').read_text('utf8').splitlines() if 'Moon BBB' in line)
seats = [tuple(map(int, line.split()[1:])) for line in (HERE/'audit.txt').read_text('utf8').splitlines() if line.split(' ')[0].isdigit()][:8]
west,east = seats[::2],seats[1::2]
A,M,B = (24,9),(24,24),(24,37)
def floor(p):
    return board[p[1]][p[0]] == '.'
def paths(start, valid=lambda x,y: True):
    costs={start:0}
    todo=[(0,start)]
    prev={}
    while todo:
        dist,p=heapq.heappop(todo)
        if dist>costs[p]:continue
        x,y=p
        for dx,dy in [(1,0),(-1,0),(0,1),(0,-1),(1,1),(-1,1),(1,-1),(-1,-1)]:
            q=x+dx,y+dy
            t=dist+math.hypot(dx,dy)*32/132
            if (t<costs.get(q,999) and floor(q) and valid(*q)
                    and floor((x+dx,y)) and floor((x,y+dy))):
                costs[q]=t
                prev[q]=p
                heapq.heappush(todo,(t,q))
    return costs,prev
def route(*via,valid=lambda x,y: True):
    line=[via[0]]
    for start,goal in zip(via,via[1:]):
        _,prev=paths(start,valid)
        seg=[goal]
        while seg[-1]!=start:seg.append(prev[seg[-1]])
        line+=seg[-2::-1]
    return line
def length(line):
    return sum(math.dist(a,b)*32/132 for a,b in zip(line,line[1:]))
from functools import lru_cache
@lru_cache(None)
def trace(dx,dy):
    return list(ray(dx,dy))

def visible(eye, target, jump, camera=True, reach=420):
    x,y=eye
    dx,dy=target[0]-x,target[1]-y
    if math.hypot(dx,dy)*32>reach:return False
    if camera:
        left=max(-8,min(49*32+8-480,32*x+16-240))
        top=max(-8,min(49*32+8-270,32*y+16-135))
        if not (left<=target[0]*32+16<left+480 and top<=target[1]*32+16<top+270):return False
    walls='BSW' if jump else 'BSWsw'
    return not any(all(board[y+j][x+i] in walls for j,i in cells) for cells in trace(dx,dy))

def opening(own,enemy):
    # Enemy can reach any viewpoint by any route, and wait for the runner.
    opp=[paths(p)[0] for p in enemy]
    soon={p:min(d[p] for d in opp) for p in opp[0]}
    @lru_cache(None)
    def risk(target,jump,camera):
        x,y=target
        return min((soon[q] for q in soon if abs(q[0]-x)<=13 and abs(q[1]-y)<=13
                    and visible(q,target,jump,camera)),default=999)
    for k,p in enumerate(own):
        d=paths(p)[0]
        for name,goal in zip(('A','M','B'),(A,M,B)):
            line=route(p,goal)
            times=[min(max(d[q],risk(q,jump,camera)) for q in line)
                   for jump,camera in ((False,True),(True,True),(True,False))]
            yield [k+1,name,round(d[goal],3),*[round(t,3) for t in times]]
        best=999
        for q in sorted(d,key=d.get):
            if d[q]>=best:break
            best=min(best,max(d[q],risk(q,True,True)))
        print('first unrestricted jump view',p,round(best,3))

def lines():
    return [route(west[2],A),route(west[0],M),route(west[3],B),
            [(48-x,y) for x,y in route(A,B)],
            route(A,(13,16),(14,28),(16,36),B,valid=lambda x,y: y<17 or y>31 or x<=15),
            [(48-x,y) for x,y in route(west[1],(6,33),(10,34),(13,42),(19,43),(24,41),B)]]
if __name__=='__main__':
    import networkx as nx
    grid=nx.grid_2d_graph(49,49)
    grid.remove_nodes_from([p for p in grid if not floor(p)])
    assert nx.is_connected(grid)
    links=[nx.node_connectivity(grid,p,q) for p in seats for q in (A,M,B)]
    assert min(links)>=3
    print('floor cells, minimum independent paths',len(grid),min(links))
    assert visible((16,7),(32,7),False,False,1000)
    assert not visible((16,7),(32,7),False,False,420)
    assert visible((9,6),(39,6),True,False,1000)
    assert not visible((9,6),(39,6),False,False,1000)
    assert visible((15,36),(22,36),False,False,420)
    for line in lines():print('route',line[0],line[-1],round(length(line),3))
    with (HERE/'timing.csv').open('w',newline='') as out:
        table=csv.writer(out)
        table.writerow(['team','rank','zone','arrival','stand','jump','blind420'])
        for name,own,enemy in [('W',west,east),('E',east,west)]:
            for row in opening(own,enemy):table.writerow([name,*row])

"""Compare all enemy pairs. Inputs are geometry exports from the two builds."""
import csv
from heapq import heappush, heappop
from math import hypot, isqrt
from pathlib import Path

import numpy as np

ROOT = Path(__file__).parent
NAMES = {"Kiln": 6, "Court": 12, "Bridge": 16}
SPEED = 132


def layout(lines, key):
    i = next(i for i, s in enumerate(lines) if key + " BBB" in s)
    grid = lines[i].split()[-1]
    n = isqrt(len(grid))
    return (np.array(list(grid)).reshape(n, n),
            [tuple(map(int, s.split()[1:])) for s in lines[i+1:i+33]])


def travel(grid, points):
    """Eight directions. A diagonal must clear both adjoining cardinal cells."""
    n = len(grid)
    d = np.full((32, n, n), np.inf)
    for i, (x, y) in enumerate(points):
        d[i, y, x] = 0
        queue = [(0, x, y)]
        while queue:
            cost, x, y = heappop(queue)
            if cost > d[i, y, x]:
                continue
            for a, b in ((1,0), (-1,0), (0,1), (0,-1), (1,1), (-1,-1), (1,-1), (-1,1)):
                t = cost + hypot(a,b)*32/SPEED
                if (t < d[i,y+b,x+a] and grid[y+b,x+a] == "."
                        and grid[y+b,x] == grid[y,x+a] == "."):
                    d[i,y+b,x+a] = t
                    heappush(queue, (t, x+a, y+b))
    return d


def ray(dx, dy):
    """Grid DDA from center to center. A corner closes only with both sides solid."""
    x = y = 0
    sx, sy = np.sign(dx), np.sign(dy)
    while (x,y) != (dx,dy):
        u = (2*abs(x)+1)*abs(dy)
        v = (2*abs(y)+1)*abs(dx)
        if u == v:
            yield ((y, x+sx), (y+sy, x))
        if u <= v:
            x += sx
        if u >= v:
            y += sy
        yield ((y,x),)


def encounters(grid, points):
    n = len(grid)
    d = travel(grid, points)
    y, x = np.where(grid == ".")
    dist = d[:,y,x]
    # For each shooter cell and each target seat, earliest reachable visible target.
    visible = np.full((3,32,len(x)), np.inf)
    left = np.clip(32*x+16-240, -8, 32*n+8-480)
    top = np.clip(32*y+16-135, -8, 32*n+8-270)
    high = np.isin(grid, list("BSW"))
    solid = grid != "."
    for dx in range(-13,14):
        for dy in range(-13,14):
            if not 0 < hypot(dx,dy)*32 <= 420:
                continue
            tx, ty = x+dx, y+dy
            ok = (tx>=0) & (ty>=0) & (tx<n) & (ty<n)
            ids = np.where(ok)[0]
            ids = ids[grid[ty[ids],tx[ids]] == "."]
            cx, cy = x[ids], y[ids]
            vision = ((tx[ids]*32+16 >= left[ids]) & (tx[ids]*32+16 < left[ids]+480)
                      & (ty[ids]*32+16 >= top[ids]) & (ty[ids]*32+16 < top[ids]+270))
            jump = np.ones(len(ids), dtype=bool)
            stand = vision.copy()
            for cells in ray(dx,dy):
                for walls, mask in ((high,jump),(solid,stand)):
                    a,b = cells[0]
                    blocked = walls[cy+a,cx+b]
                    if len(cells) == 2:
                        a,b = cells[1]
                        blocked &= walls[cy+a,cx+b]
                    mask &= ~blocked
            for k, mask in enumerate((stand, jump & vision, jump)):
                j = ids[mask]
                visible[k][:,j] = np.minimum(visible[k][:,j], d[:,ty[j],tx[j]])
    result = {}
    for k, metric in enumerate(("stand","jump","blind420")):
        # directed observation by i of j. Both move and may wait at any reachable cell.
        result[metric] = np.array([np.maximum(t,visible[k]).min(axis=1) for t in dist])
    # i stays in shelter, j approaches. j must have i in its view.
    result["hold"] = np.array([dist[:,visible[1,i] == 0].min(axis=1) for i in range(32)])
    result["meet"] = np.array([[d[i,y,x]/2 for x,y in points] for i in range(32)])
    result["exposed"] = result["jump"].T
    return result


def seats(lines,key,n,mode,old):
    if old:
        size = {"CP":(n+1)//2, "Solo":1, "Squad":4, "Duo":2}[mode]
        return [(i,i//size) for i in sorted(range(n), key=lambda i:(i%size,i//size))]
    row = next(s for s in lines if s.startswith(f"ORDER {key} {n} {mode} "))
    return [tuple(map(int,x.split(":"))) for x in row.split()[4:]]


def main():
    before = (ROOT/"baseline.txt").read_text("utf8").splitlines()
    after = (ROOT/"geometry.txt").read_text("utf8").splitlines()
    with open(ROOT/"exposure.csv","w",newline="") as f, open(ROOT/"worst.csv","w",newline="") as g:
        out, summaries = csv.writer(f), csv.writer(g)
        fields = ["stand","exposed","hold","meet","blind420"]
        out.writerow(["map","players","mode","point","slot","team","enemy_point"]
                     + [k+"_"+v for k in fields for v in ("old","new")])
        summaries.writerow(["map","players","mode"]+[k+"_"+v for k in fields for v in ("old","new")])
        for key, limit in NAMES.items():
            metrics = [encounters(*layout(lines,key)) for lines in (before,after)]
            for n in range(2,33):
                for mode, minimum in (("Solo",2),("Duo",4),("Squad",8),("CP",2)):
                    if n < minimum:
                        continue
                    orders = [seats(lines,key,n,mode,i==0) for i,lines in enumerate((before,after))]
                    rows = []
                    for p,(slot,team) in enumerate(orders[1]):
                        enemies = [[j for j,(_,t) in enumerate(order) if t!=order[p][1]] for order in orders]
                        nearest = min(enemies[1],key=lambda j:metrics[1]["exposed"][p,j])
                        row = [round(metrics[i][k][p,enemies[i]].min(),3) for k in fields for i in (0,1)]
                        rows.append(row)
                        out.writerow([key,n,mode,p+1,slot,team,nearest+1,*row])
                    worst = np.min(rows,axis=0)
                    summaries.writerow([key,n,mode,*worst])
                    if mode=="Solo" and n in (3,limit,32):
                        print(key,n,worst)


if __name__ == "__main__":
    main()

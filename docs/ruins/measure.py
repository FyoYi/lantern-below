"""Run after cargo test --lib ruins_geometry -- --nocapture > geometry.log."""
import csv,heapq,math,sys
from pathlib import Path
data=Path(sys.argv[1]).read_bytes()
lines=data.decode('utf-16' if data.startswith(b'\xff\xfe') else 'utf-8').splitlines()
root=Path(__file__).parent
out=open(root/'routes.csv','w',encoding='utf-8-sig',newline='')
table=csv.writer(out)
table.writerow('map point pair x y exits hard_cover_s altar_s north_s south_s reserve_N_s reserve_S_s mirror_contact_s delta_altar_s delta_mirror_contact_s'.split())
teams=csv.writer(open(root/'teams.csv','w',encoding='utf-8-sig',newline=''))
teams.writerow('map players mode team points cover_s center_s north_s south_s first_contact_s center_gap_s contact_gap_s'.split())
with open(root/'exposure.csv',encoding='utf8') as f:
 seen={(r['map'],int(r['players']),r['mode'],int(r['point'])-1):float(r['exposed_new']) for r in csv.DictReader(f)}
for key,title in zip(['Kiln','Court','Bridge'],['灰烬窑','三灯庭','断星桥']):
 i=next(i for i,row in enumerate(lines) if key+' BBB' in row)
 plan=lines[i].split()[-1]
 n=math.isqrt(len(plan));m=n//2
 assert n*n==len(plan)
 ps=[tuple(map(int,row.split()[1:])) for row in lines[i+1:i+33]]
 floor={(x,y) for y in range(n) for x in range(n) if plan[x+y*n]=='.'}
 def neighbors(p):
  x,y=p
  for dx,dy in [(1,0),(-1,0),(0,1),(0,-1),(1,1),(-1,-1),(1,-1),(-1,1)]:
   q=x+dx,y+dy
   if q in floor and (x+dx,y) in floor and (x,y+dy) in floor:
    yield q,math.hypot(dx,dy)*32/132
 def flood(p,avoid=None):
  times={p:0};prev={};todo=[(0,p)]
  while todo:
   d,a=heapq.heappop(todo)
   if d>times[a]:continue
   for q,t in neighbors(a):
    if avoid not in (q,(a[0],q[1]),(q[0],a[1])) and d+t<times.get(q,1e9):
     times[q]=d+t;prev[q]=a;heapq.heappush(todo,(d+t,q))
  return times,prev
 def path(p,q):
  times,prev=flood(p);line=[q]
  while line[-1]!=p:line.append(prev[line[-1]])
  return line[::-1]
 def contact(x,y,vertical):
  a=y if vertical else x
  return 0<abs(a-m)*64<=(135 if vertical else 240) and all(((x,j) if vertical else (j,y)) in floor for j in range(m-abs(a-m),m+abs(a-m)+1))
 goals=[(m,m+j) for j in [0,-6,6,-12,12]]
 rows=[]
 for j,p in enumerate(ps):
  times,_=flood(p);assert len(times)==len(floor)
  exits=[q for q,t in neighbors(p) if t<.25]
  assert all(goals[0] in flood(p,avoid=q)[0] for q in exits)
  zones=[min(d for q,d in times.items() if math.dist(g,q)*32<=72) for g in goals]
  fire=min(d for (x,y),d in times.items() if contact(x,y,False))
  assert any(plan[(p[0]+dx)+(p[1]+dy)*n]=='S' for dx,dy in [(1,0),(-1,0),(0,1),(0,-1)])
  rows.append([len(exits),0,*zones,fire])
 for j,(p,row) in enumerate(zip(ps,rows)):
  delta=[abs(row[k]-rows[j^1][k]) for k in (2,-1)]
  assert all(abs(a-b)<1e-7 for a,b in zip(row,rows[j^1]))
  table.writerow([title,j+1,(j^1)+1,*p,*[round(t,3) for t in row+delta]])
 print(key,'exits',min(r[0] for r in rows),'center/contact',[(round(min(r[k] for r in rows),2),round(max(r[k] for r in rows),2))for k in (2,-1)])
 # Use the real Rust seat allocation, including incomplete squads.
 for line in lines:
  if not line.startswith('ORDER '+key+' '):continue
  _,_,count,mode,*order=line.split()
  count=int(count)
  factions=[int(t.split(':')[1]) for t in order]
  first=[seen[key,count,mode,i] for i in range(count)]
  for team in sorted(set(factions)):
   ids=[i for i,t in enumerate(factions) if t==team]
   fastest=[min(rows[i][k] for i in ids) for k in [1,2,3,4]]+[min(first[i] for i in ids)]
   delta=[fastest[1]-min(row[2] for row in rows[:count]),fastest[-1]-min(first)]
   teams.writerow([title,count,mode,team,' '.join(str(i+1) for i in ids),*[round(v,3) for v in fastest+delta]])
 # Overview with paths computed on the actual layout.
 scale=20;w=n*scale;h=w+144
 def center(t):return t*scale+10
 svg=[f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-family="Microsoft YaHei, sans-serif"><rect width="100%" height="100%" fill="#101b22"/><text x="20" y="37" font-size="26" fill="#ffda92">{title}　/　{n} × {n}</text><text x="20" y="66" font-size="16" fill="#d0dee2">路线示意　　青金数字为对称出生对　　圆环为夺点区域　　虚线环为轮换候选</text><g transform="translate(0 82)">']
 for k,c in enumerate(plan):
  color={'S':'#728899','B':'#374b57','s':'#afc8c4','W':'#9f6335','w':'#d69e6b','.':'#182a30'}[c]
  svg.append(f'<rect x="{k%n*20}" y="{k//n*20}" width="19.5" height="19.5" fill="{color}"/>')
 for j,(x,y) in enumerate(goals):
  dash='stroke-dasharray="5 6"' if j>2 else ''
  svg.append(f'<circle cx="{center(x)}" cy="{center(y)}" r="45" fill="#ffd976" fill-opacity=".09" stroke="#ffd976" stroke-width="2" {dash}/>')
 for j,color in enumerate(['#62efe4','#ff997b','#b3a1ff']):
  a,b=[(0,1),(4,5),(6,7)][j]
  points=' '.join(f'{center(x)},{center(y)}' for x,y in path(ps[a],goals[j])+path(goals[j],ps[b])[1:])
  svg.append(f'<polyline points="{points}" stroke="{color}" stroke-width="4" stroke-linejoin="round" fill="none"/>')
 for j,(x,y) in enumerate(ps):
  color=['#62efe4','#ffda92'][j%2]
  svg.append(f'<circle cx="{center(x)}" cy="{center(y)}" r="10" fill="{color}"/><text x="{center(x)}" y="{center(y)+4}" text-anchor="middle" font-size="12" font-weight="bold">{j+1}</text>')
 for j,color in enumerate(['#728899','#afc8c4','#9f6335','#62efe4','#ff997b','#b3a1ff']):
  label=['高石墙','低石掩体','木掩体','中线','北线','南线'][j]
  svg.append(f'<rect x="{20+j*w//6}" y="{w+20}" width="16" height="16" fill="{color}"/><text x="{44+j*w//6}" y="{w+34}" fill="#d0dee2" font-size="15">{label}</text>')
 (root/(key+'.svg')).write_text(''.join(svg)+ '</g></svg>',encoding='utf8')

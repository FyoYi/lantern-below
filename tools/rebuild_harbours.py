"""Rebuild runtime landscapes from the previous release. Requires scipy and numpy."""
from pathlib import Path
import json
import subprocess
import numpy as np
import scipy.ndimage as nd
from scipy.sparse import csr_matrix
from scipy.sparse.csgraph import dijkstra
D=Path('src/editor')
def old(f):return subprocess.check_output(['git','show','9f4505bff46eab91725ba93043175c54c84d425a:src/editor/'+f]).decode()
def load(f):return np.array(list(map(list,old(f+'.txt').splitlines())))
def save(f): (D/(f+'.txt')).write_text(''.join(''.join(r)+'\n' for r in a),newline='\n')
def mask(s):return np.isin(a,list(s))
Y,X=np.indices((384,384)); rng=np.random.default_rng(925)
def noise(n):return nd.zoom(rng.normal(size=(n,n)),384/n)
a=load('valley_v2')
a[a=='S']='g';a[a=='P']='r'
for x,y,w,h in [(52,46,41,28),(130,40,38,23),(295,37,58,30),(344,61,27,16),(81,159,33,28),(319,311,42,23)]:
 field=(((X-x)/w)**2+((Y-y)/h)**2<1+.14*noise(36))&mask('gutlfmok')
 rail=(X+x//12)%14
 a[field]=np.where((rail==0)&(Y%10!=0),'j',np.where((rail==1)|(Y%10==0),'h','q'))[field]
# Dry threshing aprons: a window, door or wall always looks out onto a clear verge.
a[mask('qjh')&nd.maximum_filter(mask('HJGd'),5)]='h'
save('valley_v2')
a=load('frost384')
# Group spruce and bare clearings. Preserve paths, windows and door aprons.
z=noise(22)+.32*noise(58)
a[(z<-.24)&mask('t')]='S'
extra=(z>.45)&mask('S')&(rng.random(X.shape)<.3)&~nd.maximum_filter(mask('iHJGdPXM'),5)
# No adjacent added obstacles that could close a route.
for y,x in zip(*np.where(extra)):
 if np.all(a[y-1:y+2,x-1:x+2]=='S'):a[y,x]='t'
a[mask('S')&(nd.distance_transform_edt(~mask('I'))<2.8)]='z'
a[mask('S')&(z>1.15)]='e'
# Irregular recesses and sidings in the ore cut. Keep the packed-snow route open.
mine=(X>228)&(X<309)&(Y<125)
a[mine&mask('ok')&(nd.distance_transform_edt(~mask('M'))<3.5)&(noise(77)>.1)]='S'
for x,y in [(262,56),(266,64),(260,70),(258,47),(156,297),(175,312),(168,325),(152,284),(166,299)]:
 for i in range(3):
  if a[y+i,x]=='S' and np.all(np.isin(a[y+i-1:y+i+2,x-1:x+2],list('SeXo'))):a[y+i,x]='o'
save('frost384')
a=load('islands_v2');m=json.loads(old('routes.json'))
land=mask('sgumfortklp=');water=mask('W~')
# Replace detached round skerries with branching headlands.
protected=nd.maximum_filter(mask('HJidGaAbcVBECLFQ#D'),9)
labels,n=nd.label(~water)
for i,size in enumerate(np.bincount(labels.flatten())[1:],1):
 if size<900 and not np.any(protected&(labels==i)):a[labels==i]='W'
z=noise(23)*3.6+noise(54)*1.8+noise(108)*.7
for x,y,w,h,s in [(172,195,47,45,1),(208,213,46,21,1),(153,226,32,42,1),(129,231,20,17,1),(201,151,37,27,1),(192,249,27,12,1),(163,256,14,19,1),(204,202,12,26,-1),(157,215,13,20,-1),(38,88,15,33,1),(61,96,29,12,1),(322,64,39,20,1),(340,99,13,29,1),(294,59,10,21,-1),(58,245,22,36,1),(36,236,11,21,-1),(102,342,42,14,1),(38,306,13,20,-1),(245,341,21,22,1),(221,311,16,14,-1),(321,167,20,37,1),(352,143,19,11,1),(281,194,22,10,-1),(41,343,9,12,1),(87,128,10,6,1),(145,120,11,7,1),(257,117,7,11,1),(305,300,9,16,1)]:
 b=(((X-x)/w)**2+((Y-y)/h)**2<1+z/min(w,h))&~protected
 if s<0:a[b&land]='W'
 else:a[b&mask('W~')]='g'
new=water&mask('g')
a[new&(nd.distance_transform_edt(~mask('W~'))<3)]='s'
a[new&(rng.random(X.shape)<.20)]='u'
for y,x in zip(*np.where(new&(rng.random(X.shape)<.14))):
 if np.all(np.isin(a[y-1:y+2,x-1:x+2],list('gus'))):a[y,x]=rng.choice(list('ttko'))
# Keep launch approaches open.
for x,y,_,_,u,v in m['ports']:
 a[((X-u)**2+(Y-v)**2<=8)&~protected]='W'
a[71,79]='s'
a[70:73,78:80]='s'
dist=nd.distance_transform_edt(mask('W~'))
labels,_=nd.label(dist>=5.7);nav=labels==np.argmax(np.bincount(labels.flatten())[1:])+1

# Dock centers are in the largest component of the swept navigable water.
def berth(x,y):
 d,idx=nd.distance_transform_edt(~mask('sgup='),return_indices=True)
 v,u=np.unravel_index(np.argmin(np.where(nav&(d<7.3)&(dist>5.7)&(d==dist),(X-x)**2+(Y-y)**2,np.inf)),X.shape)
 by,bx=idx[:,v,u];return [int(u),int(v)],[int(bx),int(by)]
st=[([93,84],[93,90]),([148,79],[150,73])]+[berth(x,y) for x,y in [(265,107),(284,238),(244,297),(180,293),(108,296),(105,195),(181,93),(189,131),(97,151),(143,156),(190,289),(193,248),(250,114),(215,133)]]
for (x,y),(u,v) in st[:2]:
 a[((X-x)**2+(Y-y)**2<34)&~mask('HJidG')]='W';a[v,u]='s'

dist=nd.distance_transform_edt(mask('W~'))

# Prefer water, allow small dredged cuts, exclude occupied buildings.
cost=np.where(nd.maximum_filter(mask('HJidGaAbcVBECLFQ#D'),13),np.inf,1+np.maximum(0,6-dist)*.28)
cost[dist>=5.7]=1.
cost[0,:]=cost[-1,:]=cost[:,0]=cost[:,-1]=np.inf
i=np.arange(a.size).reshape(a.shape);rows=[];cols=[];vals=[]
for dy,dx in [(0,1),(1,0),(1,1),(1,-1)]:
 j=np.roll(i,(dy,dx),(0,1));c=(cost+cost.flat[j])*(1.414 if dy and dx else 1)
 k=np.isfinite(c);rows.extend(i[k]);cols.extend(j[k]);vals.extend(c[k])
g=csr_matrix((vals,(rows,cols)),(a.size,a.size))
routes=[];gang=[];times=[]
names=[0,1,3,9,7,6,5,4,1,10,4,12,6,11,9,13]
forbidden=mask('HJidGaAbcVBECLFQ#D')
for i,j in [(i,(i+1)%8) for i in range(8)]+[(8,9),(10,11),(12,13),(14,15)]:
 pts=[y*384+x for (x,y),_ in st]
 _,pred=dijkstra(g,directed=False,indices=pts[i],return_predecessors=True)
 k=pts[j];p=[]
 while k!=pts[i]:
  assert k>=0,(i,j)
  p.append([int(k%384),int(k//384)]);k=pred[k]
 p.append(st[i][0]);p.reverse();q=[p[0]];k=0
 while k<len(p)-1:
  for l in range(len(p)-1,k,-1):
   xx,yy=np.rint(np.linspace(p[k],p[l],4*(l-k)+1)).astype(int).T
   if np.all(dist[yy,xx]>=5.7) or (l-k<10 and np.isfinite(cost[yy,xx]).all()):break
  k=l;q.append(p[k])
 for start,end in zip(q,q[1:]):
  for x,y in np.linspace(start,end,1+int(np.linalg.norm(np.subtract(end,start))*4)):
   sl=np.s_[int(y)-6:int(y)+7,int(x)-6:int(x)+7]
   a[sl][((X[sl]-x)**2+(Y[sl]-y)**2<5.53**2)&~forbidden[sl]]='W'
 length=np.linalg.norm(np.diff(q,axis=0),axis=1).sum()
 print(i,j,round(length),q)
 routes.append([names[i],names[j],q]);gang.extend([st[i][1],st[j][1]]);times.append([7,13 if not i else min(21,max(12,round(length/9)))])
for x,y in gang:a[y,x]='s'
for x,y in json.loads(Path('docs/tasks/archipelago/archipelago_meta.json').read_text(encoding='utf8'))['spawns']:
 if a[y,x] in 'W~tok':
  a[y-2:y+3,x-2:x+3][np.isin(a[y-2:y+3,x-2:x+3],list('W~tok'))]='s'

# Place launches only within shore interaction distance and away from traffic.
lane=np.zeros_like(X,bool)
for _,_,q in routes:
 for p,r in zip(q,q[1:]):
  xx,yy=np.rint(np.linspace(p,r,300)).astype(int).T;lane[yy,xx]=True
away=nd.distance_transform_edt(~lane)
water=mask('W~')
shore,ind=nd.distance_transform_edt(~mask('gsupr='),return_indices=True)
valid=(shore<=3.55)&(nd.distance_transform_edt(water)>=2.9)&(away>7)&(shore==nd.distance_transform_edt(water))
for z in m['ports']:
 u,v=z[-2:]
 y,x=np.unravel_index(np.argmin(np.where(valid,(X-u)**2+(Y-v)**2,np.inf)),X.shape)
 by,bx=ind[:,y,x]
 z[2:]=[int(bx),int(by),int(x),int(y)]
 valid&=(X-x)**2+(Y-y)**2>36
print(m['ports'])
m.update(routes=routes,gangways=gang,timetable=times)
# Relocate intact building footprints to the two new headlands.
atlas=json.loads(Path('docs/tasks/archipelago/archipelago_meta.json').read_text(encoding='utf8'))
for n,tx,ty in [(16,168,218),(45,143,227),(22,167,244),(50,198,231),(28,213,135)]:
 x,y,w,h=atlas['homes'][n]
 options=[]
 for r in range(ty-18,ty+18):
  for c in range(tx-18,tx+18):
   if np.isin(a[r-1:r+h+1,c-1:c+w+1],list('sgtumokfl')).all() and not any(c<=p<c+w and r<=q<r+h for p,q in atlas['spawns']):
    options.append(((r-ty)**2+(c-tx)**2,c,r))
 if not options:continue
 _,c,r=min(options)
 a[r-1:r+h+1,c-1:c+w+1]='p'
 a[r:r+h,c:c+w]=a[y:y+h,x:x+w];a[y:y+h,x:x+w]='g'
 atlas['homes'][n][:2]=[c,r];print('moved',n,c,r)
(D/'harbours.json').write_text(json.dumps(atlas,ensure_ascii=False),encoding='utf8')
# Stray tidal outlines from vanished skerries should become deep sea.
a[mask('~')&(nd.distance_transform_edt(mask('W~'))>3.5)]='W'
save('islands_v2')

# Maximise the closest approach over a four-minute timetable. The Rust test
# subsequently checks the actual starting positions and every 60 Hz step.
t=np.arange(0,241,.05)
def pos(i,tm):
 path=np.array(m['routes'][i][2])
 length=np.r_[0,np.cumsum(np.linalg.norm(np.diff(path,axis=0),axis=1))]
 du=m['timetable'][i][1];u=np.clip(tm,0,du)
 x=np.where(u<1.5,u*u/3,np.where(du-u<1.5,du-1.5-(du-u)**2/3,u-.75))*length[-1]/(du-1.5)
 return np.array([np.interp(x,length,c) for c in path.T]).T
ships=[]
for i in range(0,8,2):
 w=(t-7+i*30)%240
 p=np.zeros((len(t),2))
 for j in range(8):
  k=w//30==j;p[k]=pos(j,w[k]%30)
 ships.append(p)
for i in range(8,12):
 def draft(s):
  w=(t-s)%60
  return np.where((w<30)[:,None],pos(i,w),pos(i,m['timetable'][i][1]-(w-30)))
 gap,s=max((min(np.linalg.norm(draft(s)-p,axis=1).min() for p in ships)*32,s) for s in range(5,31))
 print('schedule',i,gap,s);ships.append(draft(s));m['timetable'][i][0]=s
Path('src/editor/routes.json').write_text(json.dumps(m,ensure_ascii=False),encoding='utf8')
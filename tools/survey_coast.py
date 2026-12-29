"""Runtime map survey, source ce54ddb. Run from the repository root with NumPy/SciPy."""
from pathlib import Path
import subprocess, json, re
import scipy.ndimage as nd
import numpy as np
from scipy.sparse import csr_matrix
from scipy.sparse.csgraph import dijkstra
D=Path("src/editor")
def old(name):
    return subprocess.check_output(["git","show","ce54ddb6b604855743819ac8cf2ae01f5003cb1e:src/editor/"+name]).decode()
def load(name):
    return np.array(list(map(list,old(name+".txt").splitlines())))
def keys(a,s):
    return np.isin(a,list(s))
def save(name,a):
    (D/(name+".txt")).write_text("".join("".join(r)+"\n" for r in a),newline="\n")
def meta(name,m):
    (D/(name+".json")).write_text(json.dumps(m,ensure_ascii=False),encoding="utf8")
Y,X=np.indices((384,384))
rng=np.random.default_rng(517)
def noise(n):
    return nd.zoom(rng.normal(size=(n,n)),384/n)
def marks(seq):
    m=np.zeros_like(X,bool)
    for x,y in seq:m[y,x]=True
    return m
def paint(a,p,q,c):
    x,y=np.rint(np.linspace(p,q,max(abs(np.subtract(q,p)))*3+1)).astype(int).T
    a[y,x]=c

# (ship center, heading vector, left/right landing, name). Each approach has
# two straight final leads, exactly parallel with the quay face.
stops=[
 (93,84,1,0,1,'北滩'),(150,79,1,0,-1,'松岬'),
 (238,102,1,0,-1,'东湾'),(244,184,0,1,-1,'浮木村'),
 (297,269,0,1,-1,'鹭湾'),(170,295,-1,0,-1,'南灯'),
 (76,298,-1,0,1,'南堡'),(40,174,0,-1,-1,'西市'),
 (173,77,1,0,-1,'松岬南'),(170,124,-1,0,-1,'北门'),
 (245,160,0,-1,1,'浮木北'),(202,169,0,1,1,'东门'),
 (145,305,-1,0,-1,'灯塔西'),(141,263,1,0,-1,'南门'),
 (53,135,0,1,-1,'渔港北'),(92,170,0,1,-1,'西门')]
bends=[
 [(110,84),(121,82),(129,79)],
 [(178,79),(195,83),(211,95),(224,102)],
 [(254,102),(263,111),(263,121),(255,131),(244,144)],
 [(244,209),(254,223),(277,231),(292,239),(297,251)],
 [(297,282),(289,294),(268,306),(232,309),(202,298),(187,295)],
 [(144,295),(119,303),(92,298)],
 [(57,298),(48,288),(43,255),(50,219),(40,192)],
 [(40,145),(57,113),(70,89),(79,84)],
 [(185,77),(192,86),(192,104),(184,119),(178,124)],
 [(245,143),(232,134),(219,134),(209,142),(202,154)],
 [(130,305),(120,296),(120,277),(131,263)],
 [(53,153),(63,157),(77,151),(87,154)]]
links=[(i,(i+1)%8) for i in range(8)]+[(i,i+1) for i in range(8,16,2)]
quays=[[x-6*dy*s,y+6*dx*s] for x,y,dx,dy,s,_ in stops]
routes=[];lane=np.zeros_like(X,bool)
for k,(i,j) in enumerate(links):
    x,y,dx,dy,*_=stops[i];u,v,du,dv,*_=stops[j]
    path=[(x,y),(x+6*dx,y+6*dy),*bends[k],(u-6*du,v-6*dv),(u,v)]
    routes.append([i,j,path])
    for p,q in zip(path,path[1:]):paint(lane,p,q,True)
away=nd.distance_transform_edt(~lane)
# The islands are a long sheltered western barrier, a fractured northern
# escarpment, and an asymmetric south-west mainland with an eastern fjord.
base=load("islands_v2")
a=np.full_like(base,'W');a[base=='D']='D';a[0,0]='Z'
h=np.full(X.shape,-100.)
def bank(x,y,w,b,ang,cut=False):
    t=np.deg2rad(ang);c,s=np.cos(t),np.sin(t)
    f=(1-np.hypot(((X-x)*c+(Y-y)*s)/w,((Y-y)*c-(X-x)*s)/b))*min(w,b)
    if cut:np.minimum(h,-f,out=h)
    else:np.maximum(h,f,out=h)
for shape in [
 (135,212,87,52,-36),(109,244,63,36,-29),(86,260,48,25,-63),
 (112,184,58,33,-34),(165,157,51,30,16),(186,214,64,30,37),
 (198,237,51,17,12),(147,242,42,22,-7),(100,274,33,11,-23),
 (93,122,37,23,-32),(66,90,23,11,14),(123,111,31,12,-19),
 (52,43,35,21,24),(28,44,13,11,5),(78,58,9,7,-48),
 (181,42,64,26,-13),(148,56,28,20,8),(206,54,28,17,3),
 (232,70,51,25,33),(265,74,34,14,-8),(277,86,22,11,24),
 (30,154,34,15,-75),(26,194,32,12,86),(30,233,17,7,-43),
 (287,182,40,29,-20),(311,171,46,21,-33),(328,158,16,14,-5),
 (276,154,17,15,-35),(281,206,32,14,31),(318,204,12,9,0),
 (226,245,16,10,5),(325,272,28,14,-24),(343,253,14,15,24),(310,289,11,8,-31),
 (164,333,59,26,-21),(135,339,38,30,19),(189,328,29,13,37),
 (77,357,14,8,8),(60,342,8,6,3),(224,341,11,7,44),
 (339,43,21,8,-49),(353,91,6,4,-42),(329,60,10,7,-14),
 (309,107,12,5,-48),(315,122,6,5,11),(335,224,8,5,65),
 (249,336,11,6,56),(278,348,6,4,30),(187,308,7,4,13),
 (229,268,9,7,55),(202,280,17,5,24),(70,322,8,4,56),
 (40,309,18,10,-47),(59,24,11,5,43),(91,31,7,4,-20)]:bank(*shape)
for shape in [(131,170,34,8,-56),(183,214,43,10,18),(92,225,20,8,-27),
 (231,63,18,7,-13),(158,314,16,6,-21),(308,182,19,7,-19),
 (106,97,11,8,66),(65,50,18,6,-11),(89,263,16,5,-48),(142,217,36,7,38)]:bank(*shape,cut=True)
h+=2.6*noise(26)+1.55*noise(68)+.65*noise(140)
a[(h>0)&(a=='W')]='g'
# Reserve approach channels; quay fronts remain flush over five tiles.
a[away<5.9]='W'
for i,(x,y,dx,dy,side,_) in enumerate(stops):
    for u in range(-5,6):
        for v in range(6,14):
            r=x+dx*u-dy*side*v;t=y+dy*u+dx*side*v
            if away[t,r]>=5.8:a[t,r]='s' if v<8 else 'g'
    assert a[quays[i][1],quays[i][0]]=='s'
a[70:73,77:80]='s';a[68:79,80:99]='W'
a[156:165,251:274]='s'
a[156:165,256:274]='g'
a[(a=='g')&(nd.distance_transform_edt(a!='W')<3.7)]='s'
a[(a=='W')&(nd.distance_transform_edt(~keys(a,'gs'))<=2.1)&(away>3.7)]='~'
# Preserve the stilt walkways and their fire-spread fixture.
sl=np.s_[150:220,253:323];a[sl][base[sl]=='=']='='


# Keep the physical stilt village and transplant the other floor plans. A
# building's complete aperture and furniture mask moves with the building.
m=json.loads(old('harbours.json'))
m['towns']=[[x,y,n] for x,y,n in [
 (170,167,'潮汐灯塔岛'),(283,181,'浮木水上村'),(93,247,'棕榈潟湖'),(165,53,'北礁船坞'),
 (88,119,'沉船暗礁'),(238,74,'珊瑚环礁'),(84,278,'南堡炮台'),(148,333,'渔火湾'),
 (43,47,'盐田双洲'),(24,181,'孤礁灯站')]]
# Preferred neighbourhoods; margins include entrances, window landings and dockheads.
centers=[
 (146,147),(167,153),(184,178),(110,166),(99,194),(134,205),(182,146),(176,232),(150,180),
 *([None]*7),(169,241),(143,46),(159,42),(187,35),(204,42),(138,59),(133,236),(233,52),
 (77,179),(93,157),(108,186),(21,181),(217,241),(70,245),(86,239),
 (231,72),(252,74),(201,54),(244,80),(223,61),(48,49),(64,55),(69,38),(88,102),(69,128),
 (152,317),(171,319),(138,327),(132,344),(119,255),(168,335),(66,260),(84,266),(95,261),
 (103,247),(192,322),(118,336),(80,117),(102,114),(121,109),(330,270),(310,276),(290,188),
 (279,201),(26,151),(115,239),(128,155),(169,180)]
assert len(centers)==len(m['homes'])
blocked=nd.maximum_filter(marks(quays+[(79,71),(184,174),(154,73)]),7)
stamp=np.zeros_like(blocked)
for i,(x,y,w,b) in enumerate(m['homes']):
    if centers[i] is None:
        p,q=x,y
    else:
        u,v=centers[i]
        # A sliding summed area avoids thousands of trial placements.
        invalid=blocked|stamp|~keys(a,'gs')
        sums=np.pad(invalid.cumsum(0).cumsum(1),((1,0),(1,0)))
        W=w+2;H=b+2
        free=sums[H:,W:]+sums[:-H,:-W]-sums[H:,:-W]-sums[:-H,W:]==0
        ys,xs=np.nonzero(free)
        score=(xs+1+w/2-u)**2+(ys+1+b/2-v)**2
        j=score.argmin()
        p,q=int(xs[j]+1),int(ys[j]+1)
        if score[j]>35**2:print("displaced",i,p,q)
    m['homes'][i][:2]=[p,q]
    stamp[q-1:q+b+1,p-1:p+w+1]=True
    a[q:q+b,p:p+w]=base[y:y+b,x:x+w]
    if centers[i] is None:
        area=a[q-1:q+b+1,p-1:p+w+1];area[keys(area,'W~')]='='
# Clear the dry frontage of each quay and build short transverse stone aprons.
for i,(x,y,dx,dy,side,_) in enumerate(stops):
    for u in range(-3,4):
        for v in range(6,9):
            r=x+dx*u-dy*side*v;t=y+dy*u+dx*side*v
            assert a[t,r] in 'sg'
            a[t,r]='K'
habitat=nd.maximum_filter(stamp,3)|blocked
soil=keys(a,'g')&~habitat
grove=noise(30)+.51*noise(89)
a[soil&(grove>.65)]='u'
a[soil&(grove<-.6)]='m'
a[soil&(grove<-.95)]='f'
for y,x in zip(*np.where(soil&(rng.random(X.shape)<(.12+.15*(grove>.45))))):
    local=a[y-1:y+2,x-1:x+2]
    if not keys(local,'tkol').any():a[y,x]=rng.choice(list('ttttttkol'))
# Keep the original spawn count, sampled across settlement edges rather than mid-ocean.
seeds=[(184,174),(147,164),(91,233),(166,243),(151,48),(194,56),(211,41),(227,82),
 (69,57),(92,98),(128,112),(29,183),(262,168),(294,172),(313,189),(92,165),
 (104,193),(74,229),(98,268),(284,176),(264,197),(315,158),(287,215),(322,275),
 (89,127),(48,46),(110,253),(165,327),(120,341),(194,331),(78,277),(148,320)]
land=keys(a,'gsumf')&~stamp
m['spawns']=[]
for x,y in seeds:
    score=(X-x)**2+(Y-y)**2
    q,p=np.unravel_index(np.argmin(np.where(land,score,np.inf)),X.shape)
    m['spawns'].append([int(p),int(q)])
    land&=(X-p)**2+(Y-q)**2>144
    a[q,p]='g'
print("water",keys(a,'W~').sum(),"mainland and outer land masses",sorted(np.bincount(nd.label(~keys(a,'W~D'))[0].flatten())[1:])[-9:])


def graph(cost, diagonal=True):
    h,w=cost.shape
    ids=np.arange(cost.size).reshape(cost.shape)
    rows=[];cols=[];weights=[]
    for dy,dx in ([(0,1),(1,0),(1,1),(1,-1)] if diagonal else [(0,1),(1,0)]):
        j=np.roll(ids,(dy,dx),(0,1))
        v=(cost+cost.flat[j])*(.70710678 if dy*dx else .5)
        ok=np.isfinite(v)
        if dx*dy:ok&=np.isfinite(np.roll(cost,dx,1))&np.isfinite(np.roll(cost,dy,0))
        rows.append(ids[ok]);cols.append(j[ok]);weights.append(v[ok])
    return csr_matrix((np.concatenate(weights),(np.concatenate(rows),np.concatenate(cols))),shape=(cost.size,)*2)

def roads(a,m,name,lines):
    snow=name=='frost384'
    islands=name=='islands_v2'
    hard=keys(a,'W~D#IJGHidcbaABCQEVFLYNKTj')
    if name=='valley_v2':
        # Preserve the western reed bed and riverbank concealment at the old ford.
        hard |= keys(a,'fm') & (((X-57)**2+(Y-127)**2 < 49) | ((X-219)**2+(Y-81)**2 < 25))
    homes=np.zeros_like(hard)
    for x,y,w,b in m['homes']: homes[y:y+b,x:x+w]=True
    # Protect both the footprint and external landing cells. Existing open
    # ground can be narrowed into a trail; only new roads cut scrub.
    edge=nd.maximum_filter(homes,5)
    blocked=hard|edge
    narrow=keys(a,'MX=')
    a[keys(a,'Prp')]='S' if snow else 'g'
    coast=nd.distance_transform_edt(~keys(a,'W~IjD#'))
    elevation=nd.gaussian_filter(keys(a,'ok').astype(float),3)*4+.32*noise(15)+.08*noise(35)
    slope=np.hypot(*np.gradient(elevation))
    cover=nd.gaussian_filter(keys(a,'tklmo').astype(float),2.8)
    cost=1+cover*1.7+np.clip(slope*4,0,1.8)+np.abs(coast-6).clip(0,14)*.015
    cost+=keys(a,'q')*.55+keys(a,'ok')*.95+keys(a,'X')*.7
    # Existing rail beds and bridges are connectors, not new pavement.
    # Surveyed winter fords lead onto the glide surface; ice remains ice.
    ford=np.zeros_like(blocked)
    if snow:
        for x,y in [(151,130),(192,183),(232,213),(303,275),(57,149),(165,169)]:
            ford|=(a=='I')&((X-x)**2+(Y-y)**2<=12**2)
    strict=~nd.maximum_filter(blocked,3)
    permit=~(hard|homes)|ford|keys(a,'K')
    grade=noise(15)
    cost+=np.minimum(np.abs(grade)*.55,1.4)+np.where(strict,0,np.where(edge,1.6,.45))
    g=graph(np.where(permit,cost,np.inf))
    labels,n=nd.label(permit)
    trunk=np.zeros_like(homes)
    for line in lines:
        last=None;linepath=[]
        for x,y in line:
            val=(X-x)**2+(Y-y)**2
            t=np.argmin(np.where(permit,val+np.where(strict,0,15),np.inf))
            if last is not None and t!=last:
                if labels.flat[t]!=labels.flat[last]:
                    print('pass break',name,(last%384,last//384),(x,y))
                else:
                    dist,parent=dijkstra(g,indices=last,directed=False,return_predecessors=True)
                    j=t;path=[]
                    while j!=last:
                        path.append((j%384,j//384));j=parent[j]
                    path.append((last%384,last//384))
                    linepath.extend(path[::-1])
            last=t
        if not linepath:continue
        xy=np.array(linepath,dtype=float)
        # Fair the polyline locally without moving its ends or violating the
        # surveyed clearance envelope. Radius grows toward open terrain.
        for scale in [9,5,2]:
            fair=nd.gaussian_filter1d(xy,scale,axis=0,mode='nearest')
            blend=np.ones(len(xy))
            blend[[0,-1]]=0
            for _ in range(14):
                candidate=xy+(fair-xy)*blend[:,None]
                cx,cy=np.rint(candidate).astype(int).T
                bad=~permit[cy,cx]|(edge[cy,cx]&~edge[tuple(np.rint(xy).astype(int).T[::-1])])
                if not bad.any():break
                blend*=1-nd.maximum_filter1d(bad.astype(float),3)
                blend=np.minimum(blend,nd.gaussian_filter1d(blend,2))
            xy=candidate
        path=np.rint(xy).astype(int)
        for u,v in zip(path,path[1:]):paint(trunk,u,v,True)
    # Full width up to the protected setback. The last few meters
    # through tight courtyards are footways rather than through roads.
    foot=trunk&edge&~homes&~hard
    trunk=nd.maximum_filter(trunk,3)&~blocked
    trunk|=keys(a,'=M')
    main='P' if snow else 'r'
    a[trunk&~narrow]=main
    # Multi-source shortest path forest. Every approach joins the first
    # existing track it reaches and never forks again to rejoin downstream.
    safe=~(hard|homes)
    roots=trunk|keys(a,'MX=')|foot
    safe|=keys(a,'K')
    src=np.flatnonzero(roots)
    cost=1+.2*cost+keys(a,'otlk')*3+keys(a,'q')*.9
    g=graph(np.where(safe,cost,np.inf),False)
    dist,parent,_=dijkstra(g,directed=False,indices=src,min_only=True,return_predecessors=True)
    # Attach short paths from doors and quays, grouped by their common
    # downstream flow. Islands with no arterial route use a local footpath.
    trail=np.zeros_like(homes)
    sources=[]
    for y,x in zip(*np.where(a=='d')):
        adj=[(y+dy)*384+x+dx for dx,dy in [(0,1),(0,-1),(1,0),(-1,0)] if safe[y+dy,x+dx]]
        if adj:sources.append(min(adj,key=lambda k:dist[k]))
    if islands:
        for x,y in quays:
            # Terminate branches at the dry end of the pier.
            sources.append(y*384+x)
    def trace(t):
        while t>=0 and not trail.flat[t]:
            if not np.isfinite(dist[t]):return False
            trail.flat[t]=True
            t=parent[t]
        return True
    for t in sources:trace(t)
    # Where several courtyards share a dry component off the main network,
    # route them toward the closest village, not across a lake or a cliff.
    todo=sorted(set(t for t in sources if not np.isfinite(dist[t])))
    while todo:
        t=todo.pop()
        dist,parent=dijkstra(g,indices=t,directed=False,return_predecessors=True)
        trace(t)
        for j in todo.copy():
            if trace(j):todo.remove(j)
    # Connect all the landing pads at overlapping roads and all disconnected
    # tract ends in the same dry catchment through sparse secondary paths.
    targets=roots|trail|keys(a,'K')
    for _ in range(64):
        pieces,n=nd.label(targets)
        sizes=np.bincount(pieces.ravel());sizes[0]=0
        if n<2:break
        seeds=np.flatnonzero(targets)
        dist,parent,origin=dijkstra(g,directed=False,indices=seeds,min_only=True,return_predecessors=True)
        tags=np.where(np.isfinite(dist),pieces.ravel()[origin.clip(0)],0).reshape(X.shape)
        best={}
        for dy,dx in [(1,0),(0,1)]:
            nxt=np.roll(tags,(dy,dx),(0,1))
            for k in np.flatnonzero((tags!=nxt)&(tags>0)&(nxt>0)):
                j=k-dy*384-dx
                e=tuple(sorted([tags.flat[k],tags.flat[j]]))
                best[e]=min(best.get(e,(np.inf,0,0)),(dist[k]+dist[j],k,j))
        if not best:break
        groups=list(range(n+1))
        def group(j):
            while groups[j]!=j:j=groups[j]
            return j
        for length,k,j in sorted(best.values()):
            u,v=group(tags.flat[k]),group(tags.flat[j])
            if u==v:continue
            groups[u]=v
            trace(k);trace(j)
        if np.all(targets|~trail):break
        targets|=trail
    a[(foot|(trail&~roots))&~narrow&~keys(a,'K')]='x' if snow else 'p'
    print(name,'trunk',np.sum(a==main),'frontages',len(sources),'trail',np.sum(trail))
    return a


def valley():
    a=load('valley_v2')
    homes=[list(map(int,x)) for x in re.findall(r'\((\d+),\s*(\d+),\s*(\d+),\s*(\d+)\)',old('delta.rs').split('homes: vec![')[1].split('],')[0])]
    assert len(homes)==56
    # River spine, terraced west, coast highway, bridge approaches.
    lines=[
     [(49,58),(87,63),(133,49),(180,51),(202,43),(225,36)],
     [(262,36),(289,46),(311,55),(329,93),(326,134),(294,173),(298,222),(329,260),(337,293),(316,330),(280,347),(260,357)],
     [(49,58),(42,100),(69,122),(58,169),(82,211),(70,265),(98,309),(137,335),(177,357)],
     [(180,51),(172,92),(153,126),(150,173),(161,215),(146,260),(139,301),(137,335)],
     [(69,122),(101,145),(150,173),(220,194)],
     [(153,126),(187,135)],[(213,135),(251,122),(289,127),(326,134)],
     [(252,194),(298,222)],[(70,265),(116,251),(146,260),(179,266)],
     [(211,266),(252,257),(277,242),(298,222)],
     [(196,357),(204,343),(228,357)]]
    previous=keys(a,'rp')
    a=roads(a,dict(homes=homes),'valley_v2',lines)
    # Abandoned grades through paddy country revert to crops, using the
    # existing field survey to continue bunds and drainage across the scar.
    parcels=np.random.default_rng(925)
    retired=previous&(a=='g')
    for x,y,w,h in [(52,46,41,28),(130,40,38,23),(295,37,58,30),(344,61,27,16),(81,159,33,28),(319,311,42,23)]:
        boundary=nd.zoom(parcels.normal(size=(36,36)),384/36)
        patch=retired&(((X-x)/w)**2+((Y-y)/h)**2<1+.14*boundary)
        row=(X+x//12)%14
        plants=np.where((row==0)&(Y%10!=0),'j',np.where((row==1)|(Y%10==0),'h','q'))
        a[patch]=plants[patch]
    a[retired&keys(a,'qjh')&nd.maximum_filter(keys(a,'HJGd'),5)]='h'
    # Restore scrub in old upland clearings without creating new walls.
    a[retired&(a=='g')&(nd.uniform_filter(keys(a,'utfmk').astype(float),13)>.32)]='u'
    return a
def frost():
    a=load('frost384');m=json.loads(old('frost.json'))
    return roads(a,m,'frost384',[
      [(62,62),(102,60),(148,44),(174,50),(201,45),(228,30),(265,57),(290,77)],
      [(62,62),(69,83),(80,105),(106,118),(118,133),(155,130),(171,146),(190,170),(192,194),(185,203)],
      [(118,133),(139,92),(138,65),(148,44)],[(69,83),(46,117),(54,145),(60,162),(83,190),(117,198)],
      [(290,77),(287,120),(295,154),(327,173),(282,186),(268,219)],[(155,130),(191,124),(224,135),(245,123),(258,92),(265,57)],
      [(185,203),(212,205),(232,213),(268,219),(289,239),(301,259),(304,280),(284,307),(275,320)],
      [(185,203),(161,244),(160,275),(164,314),(193,301),(235,310),(275,320)],
      [(160,275),(128,293),(92,280),(56,265)],[(58,344),(31,317),(40,285),(56,265),(91,253),(115,225),(117,198),(139,189),(157,192),(185,203)]])
def islands():
    return roads(a.copy(),m,'islands_v2',[
      [(93,94),(89,116),(62,135)],[(150,68),(161,57),(174,67)],
      [(43,47),(63,51)],[(125,47),(161,57),(215,63),(238,92)],
      [(256,160),(269,176),(254,184)],[(27,147),(32,174),(26,193)],
      [(170,134),(168,157),(192,169)],[(168,157),(133,163),(100,170),(87,200),(80,238),(76,287)],
      [(80,238),(119,235),(142,253),(170,237),(220,243)],
      [(145,316),(157,330),(170,305)],[(304,269),(317,271),(334,261)]])


def shipping(a):
    # Space 15 independent launches near walkable shoreline. The chosen water
    # cell needs both a clear turning circle and room to enter the open sea.
    water=keys(a,"W~")
    safe=nd.distance_transform_edt(water)>=2.9
    comps,n=nd.label(safe)
    safe&=comps==1+np.argmax(np.bincount(comps.flatten())[1:])
    shore,ind=nd.distance_transform_edt(~keys(a,'gsumfrp'),return_indices=True)
    safe&=(shore<3.55)&(away>7)&(shore==nd.distance_transform_edt(water))
    ports=[]
    for i,(x,y) in enumerate([(82,71),(126,60),(216,71),(280,135),(299,225),
            (321,273),(197,313),(124,313),(60,267),(40,200),(66,111),(109,175),(170,135),(165,196),(212,248)]):
        v,u=np.unravel_index(np.argmin(np.where(safe,(X-x)**2+(Y-y)**2,np.inf)),X.shape)
        j,k=ind[:,v,u]
        ports.append(list(map(int,[x+2,y,k,j,u,v])))
        safe&=(X-u)**2+(Y-v)**2>144
    print("Launch",ports[0]);assert ports[0][2:]==[79,71,82,71]
    timetable=[[7,z] for z in [13,14,14,15,18,14,17,17,12,12,12,12]]
    t=np.arange(0,240,.05)
    def position(i,tm):
        path=np.array(routes[i][2])
        length=np.r_[0,np.cumsum(np.linalg.norm(np.diff(path,axis=0),axis=1))]
        du=timetable[i][1];u=np.clip(tm,0,du)
        x=np.where(u<1.5,u*u/3,np.where(du-u<1.5,du-1.5-(du-u)**2/3,u-.75))*length[-1]/(du-1.5)
        return np.array([np.interp(x,length,c) for c in path.T]).T
    ships=[]
    for i in range(0,8,2):
        w=(t-7+i*30)%240
        p=np.zeros((len(t),2))
        for j in range(8):
            k=w//30==j;p[k]=position(j,w[k]%30)
        ships.append(p)
    for i in range(8,12):
        def draft(s):
            w=(t-s)%60
            return np.where((w<30)[:,None],position(i,w),position(i,timetable[i][1]-(w-30)))
        choices=[]
        for s in range(6,30):
            points=draft(s)
            gap=min(np.linalg.norm(points-p,axis=1).min() for p in ships)*32
            choices.append((gap,s))
        gap,s=max(choices)
        print("C",i-7,s,gap);ships.append(draft(s));timetable[i][0]=s
    return dict(ports=ports,names=[e[-1] for e in stops],routes=routes,
        gangways=[quays[k] for e in links for k in e],timetable=timetable)

isles=islands()
# West Market's ticket booth shields the quay from the diagonal sightline
# down the lighthouse road. Leave both the road and central ramp lane open.
assert (isles[175:177,32]=='K').all()
isles[175:177,32]='k'
# Stacked salt chests outside the fish hall break the axial firing lane
# from the west. Keep the two approaches across the road itself clear.
assert (isles[173:175,27]=='g').all()
isles[173:175,27]='k'
# Dredge a small pocket ahead of each cargo bow and inside the two tightest bends.
# Keep the western footpath connected around the expanded basin.
isles[178,87:94]='p'
isles[177,88:94]='s'
for y,x0,x1 in [
    (129,55,57),(146,47,47),(147,47,47),(148,47,47),(149,47,47),
    (150,47,47),(151,46,46),(176,89,94),(177,90,93),
    (175,199,205),(176,200,204),(260,125,125),(261,124,124),
    (257,132,137),(311,132,134),(261,147,147),(262,147,148),
    (263,147,148),(264,147,148),(265,147,147)
]:
    band = isles[y,x0:x1+1]
    assert keys(band,'s~W').all(),(x0,y,band)
    band[:]='W'
vales=valley()
winter=frost()
fleet=shipping(isles)
meta('routes',fleet)
meta('harbours',m)
save('islands_v2',isles)
save('valley_v2',vales)
save('frost384',winter)

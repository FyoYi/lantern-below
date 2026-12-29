"""Compare the old and new road surfaces with identical raster metrics."""
import numpy as np,scipy.ndimage as nd,subprocess
from pathlib import Path
for n in ['valley_v2','frost384','islands_v2']:
 for mode in ['old','current']:
    f='src/editor/'+n+'.txt'
    a=np.array(list(map(list,(subprocess.check_output(['git','show','ce54ddb6b604855743819ac8cf2ae01f5003cb1e:'+f]).decode() if mode=='old' else Path(f).read_text()).splitlines())))
    def mark(s):return np.isin(a,list(s))
    main=mark('Pr')
    allroads=mark('Prpx=KM')
    # Measure straight runs in the interior of a carriageway, excluding
    # bridges. An axis must have continuous shoulders on both sides.
    spans=[]
    for surface in [main,main.T]:
        road=nd.minimum_filter(surface,(3,1))
        spans.extend([s[1].stop-s[1].start for s in nd.find_objects(nd.label(road,[[0,0,0],[1,1,1],[0,0,0]])[0])])
    counts=nd.uniform_filter(main.astype(float),25)
    dist=nd.distance_transform_edt(~allroads)
    dry=~mark('W~D#I')
    doors=dist[a=='d']
    # Count internal short loops around dry, unbuilt land (not courtyards).
    inv=~allroads
    lab,_=nd.label(inv,np.ones((3,3)))
    size=np.bincount(lab.ravel())
    size[np.unique(lab[mark('GHJdW~IKD#')])]=0
    islands=np.sort(np.bincount(nd.label(~mark('W~D#'))[0].ravel())[1:])[::-1]
    print(n,mode,'roads',allroads.sum(),'main',main.sum(),'straight max,>=24',max(spans,default=0),sum(i>=24 for i in spans),'crowded',(counts>.27).sum(),'loops',((size<160)&(size>0)).sum(),'doors',len(doors),'max/within1',round(max(doors),1),(doors<=1).sum(),'dry95',round(np.percentile(dist[dry],95),1),'largest',islands[:5])

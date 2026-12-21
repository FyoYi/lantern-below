from pathlib import Path
import numpy as np
from PIL import Image
def rgb(name):
    return np.array(Image.open(Path(__file__).parent/'after'/(name+'.png')).convert('RGB'),float)
def luma(a):
    c=a/255
    return np.where(c<=.04045,c/12.92,((c+.055)/1.055)**2.4)@np.array([.2126,.7152,.0722])
for scene in ['valley','kiln','base']:
    a=rgb(scene)
    head=a[6:79,80:1400]
    bg=luma(head)
    # brightest background in two clear pixel bands next to the lettering
    gap=np.concatenate([a[5:10,80:1400],a[70:76,80:1400]])
    worst=luma(gap).max()
    fore=[]
    for color in [[255,206,122],[240,236,225]]:
        core=head[np.max(np.abs(head-color),axis=2)<=4]
        assert len(core)>10
        fore.append(luma(core).min())
    contrast=(min(fore)+.05)/(worst+.05)
    assert contrast>7
    stage=a[108:660,450:1365]
    print(scene,'bar gap peak linear Y',round(worst,5),'text core Y',np.round(fore,4),'min contrast',round(contrast,2),'scene mean RGB',np.round(stage.mean((0,1)),2),'Y p10/50/90',np.round(np.percentile(luma(stage),[10,50,90]),4))
def roi(name):return rgb(name)[110:650,910:1390]
for name in ['modes','hover-mid','hover-kiln','hover-base']:
    a=roi(name)
    print(name,'MAE to valley, kiln, base',*[round(np.abs(a-roi(s)).mean(),3) for s in ['valley','kiln','base']])
print('half fade MAE to arithmetic midpoint',round(np.abs(roi('hover-mid')-(roi('valley')+roi('kiln'))*.5).mean(),3))
assert np.abs(roi('hover-mid')-(roi('valley')+roi('kiln'))*.5).mean()<3
assert np.abs(roi('hover-kiln')-roi('kiln')).mean()<1 and np.abs(roi('hover-base')-roi('base')).mean()<1

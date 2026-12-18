"""Build a clean relief plan and two separate overlays from the verified Rust cells."""
from plan import HERE, board, west, east, A, B, M, lines, length
from PIL import Image,ImageDraw,ImageFont,ImageFilter
from math import sin,cos,atan2,pi
import random
T=48
PAD=92
SIZE=49*T+2*PAD
rng=random.Random(74)
ink='#081921'
ivory='#ffedc9'
muted='#9bb6b6'
gold='#ffcf7a'
teal='#51f6d2'
rose='#ff997e'
purple='#cbb0ff'
def pt(p):return tuple(int(PAD+(v+.5)*T) for v in p)
def box(x,y,r):return x-r,y-r,x+r,y+r
def font(size,bold=False):
    return ImageFont.truetype('msyhbd.ttc' if bold else 'msyh.ttc',size)
def relief():
    im=Image.new('RGB',(SIZE,SIZE),ink)
    d=ImageDraw.Draw(im)
    for y in range(SIZE):
        a=y/SIZE
        d.line((0,y,SIZE,y),(9+int(9*a),28+int(10*(1-a)),38+int(12*(1-a))))
    for j in range(0,SIZE,24):
        for x in range(rng.randrange(-75,12),SIZE,117):
            d.line([(x+i,j+5*sin((x+i)/47+j/13)) for i in range(rng.randint(25,88))],(23,53,63),2)
    cells=[(*pt((x,y)),c) for y,row in enumerate(board) for x,c in enumerate(row) if c!='B']
    for radius,offset,color in [(43,17,'#061824'),(39,5,'#3c595e'),(34,3,'#8e8a70'),(31,1,'#203940')]:
        for x,y,c in cells:d.rectangle(box(x,y+offset,radius),color)
    for x,y,c in cells:
        shade=rng.randrange(-6,7)
        tone=(150,149,125) if y<870 else (135,148,139) if y<1590 else (155,136,114)
        d.rectangle(box(x,y,24),tuple(v+shade for v in tone))
        if rng.random()<.45:
            d.line((x-24,y-23,x+23,y-23),tuple(v-13 for v in tone),1)
        for _ in range(6):
            i=x+rng.randrange(-23,22);j=y+rng.randrange(-23,22)
            d.line((i,j,i+rng.randrange(1,4),j),tuple(v-21 for v in tone),1)
    shade=Image.new('L',im.size)
    sh=ImageDraw.Draw(shade)
    for x,y,c in cells:
        if c!='.':sh.rectangle(box(x+6,y+10,25),160 if c.isupper() else 90)
    im=Image.composite(Image.new('RGB',im.size,'#011019'),im,shade.filter(ImageFilter.GaussianBlur(6)))
    d=ImageDraw.Draw(im)
    for x,y,c in cells:
        if c=='.':continue
        wood=c in 'wW'
        low=c.islower()
        lift=3 if low else 9
        d.rectangle(box(x,y,24),'#503022' if wood else '#0e212b')
        y-=lift
        d.rectangle(box(x,y,24),'#301e19' if wood else '#112630')
        color=('#d69b5c' if low else '#b27342') if wood else ('#6b8e8e' if low else '#354e5a')
        d.rectangle(box(x,y,22),color)
        d.line((x-21,y+21,x-21,y-21,x+21,y-21),'#fed58f' if wood else '#809697',3)
        if wood:
            for a in (-9,8):d.line((x+a,y-20,x+a,y+21),'#71432a',2)
            d.line((x-19,y+19,x+19,y-19),'#664531',9)
            d.line((x-19,y+17,x+17,y-19),'#ebae65',5)
        elif low:
            for j in [-10,0,10]:d.line((x-16,y+j,x+16,y+j),'#a1c4b9',3)
        else:
            d.line((x+20,y-18,x+20,y+20,x-20,y+20),'#233944',3)
            if rng.random()<.28:
                for i,j in [(-14,-14),(14,14)]:d.ellipse(box(x+i,y+j,2),'#7f9392')
    # Small lantern accents are diagram ornament, never collision.
    glow=Image.new('L',im.size)
    gd=ImageDraw.Draw(glow)
    for i,j in [(20,8),(28,8),(24,19),(24,31),(17,35),(31,35),(8,21),(40,21),(8,26),(40,26),(24,4),(24,44)]:
        x,y=pt((i,j));y-=8
        gd.ellipse(box(x,y,46),165)
        d.ellipse(box(x,y,12),'#142b34','#b58945',3)
        d.ellipse(box(x,y,6),'#ffef9b')
    return Image.composite(Image.new('RGB',im.size,'#ffc050'),im,glow.filter(ImageFilter.GaussianBlur(39)))
def save(im,name):
    im.resize((im.width*2//3,im.height*2//3),Image.Resampling.LANCZOS).save(HERE/(name+'.png'))
def arrows(d,line,col):
    coords=list(map(pt,line))
    for w,c in [(25,ink),(13,col)]:
        d.line(coords,c,w,joint='curve')
    for i in range(4,len(coords)-1,7):
        x,y=coords[i];u,v=coords[i-1];a=atan2(y-v,x-u)
        def wing(b,r):return (x+r*cos(a+b),y+r*sin(a+b))
        for r,c in [(29,ink),(21,col)]:
            d.polygon([wing(0,r),wing(2.42,r),wing(-2.42,r)],c)
def overlay(base,transfer):
    im=Image.new('RGB',(SIZE+894,SIZE),ink)
    im.paste(Image.blend(base,Image.new('RGB',base.size,ink),.27))
    d=ImageDraw.Draw(im)
    def text(x,y,s,size,col=ivory,bold=False,anchor='lm'):
        d.text((x,y),s,font=font(size,bold),fill=col,anchor=anchor)
    def badge(p,s,c,r):
        x,y=pt(p)
        d.ellipse(box(x,y,r+5),ink)
        d.ellipse(box(x,y,r),ink,c,5)
        text(x,y-2,s,r,c,True,'mm')
    paths=lines()
    if transfer:
        for i,c in [(4,teal),(3,gold),(5,purple)]:arrows(d,paths[i],c)
    else:
        for line in paths[:3]:
            arrows(d,line,teal)
            arrows(d,[(48-x,y) for x,y in line],rose)
    for arr,c in [(west,teal),(east,rose)]:
        for i,p in enumerate(arr):badge(p,str(2*i+(1 if arr==west else 2)),c,31)
    for p,s in [(A,'A'),(M,'M'),(B,'B')]:badge(p,s,gold,47)
    x=SIZE+68
    d.line((SIZE,100,SIZE,SIZE-100),'#39505a',3)
    text(x,160,'灯下遗迹    /    04      +      4 v 4',40,gold,True)
    text(x,335,'蚀月坞',132,ivory,True)
    text(x,487,'02   回防与绕行' if transfer else '01   开局分线',61,muted,True)
    d.line((x,585,x+720,585),'#47606a',3)
    entries=([
        (gold,'中穿灯井',f'月牙堤 → 染坊    {length(paths[3]):.2f} 秒','最短路线，两侧都能截击。'),
        (teal,'西侧回廊',f'绕开中庭    {length(paths[4]):.2f} 秒','借长墙遮身，防对手抄后。'),
        (purple,'南埠绕后',f'东 4 → 染坊    {length(paths[5]):.2f} 秒','贴外墙进后门，避开正口。')
    ] if transfer else [
        (gold,'A    月牙堤','北面开阔，绕至石堤内弯。','木箱失守时可退到堤背。'),
        (gold,'M    灯井','中路先接火，低栏可跳射。','破侧口能同时威胁两翼。'),
        (gold,'B    染坊','折巷窄门，注意近身交叉火。','南面的外埠可绕过正门。')
    ])
    for i,(col,title,l1,l2) in enumerate(entries):
        y=698+344*i
        text(x,y,title,58,col,True)
        text(x,y+100,l1,42,ivory)
        text(x,y+176,l2,42,muted)
    d.line((x,1722,x+720,1722),'#47606a',3)
    for i,(col,s) in enumerate([(teal,'西庭   1   3   5   7'),(rose,'东庭   2   4   6   8')]):
        y=1825+98*i
        d.ellipse(box(x+18,y,14),col)
        text(x+62,y,s,46,col,True)
    for i,(col,s) in enumerate([('#354e5a','高石墙'),('#6b8e8e','低石栏'),('#b27342','木箱')]):
        x0=x+255*i
        d.rectangle((x0,2050,x0+48,2098),col,'#89a0a0',2)
        text(x0+65,2074,s,39)
    text(x,2255,'圆圈编号对应游戏出生点。',39,muted)
    text(x,2330,'分区仅作地名，箭头为行进示例。',39,muted)
    return im
if __name__=='__main__':
    base=relief()
    save(base,'clean')
    for mode,name in enumerate(('routes','rotate')):save(overlay(base,mode),name)

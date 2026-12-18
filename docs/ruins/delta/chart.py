from pathlib import Path
import heapq, math, csv
root=Path(__file__).parent
s=(root/'survey.txt').read_text().splitlines()
g=[l.split('VAL ')[-1] for l in s if 'VAL ' in l]

ps=[tuple(map(int,l.split()[1:3])) for l in s if l.startswith('START ')]
def ground(x,y):return g[y][x] in '.fir=~sdgump'
def path(p):
 d={p:0};q=[(0,p)];pr={}
 while q:
  t,u=heapq.heappop(q)
  if t>d[u]:continue
  x,y=u
  for a,b in ((1,0),(-1,0),(0,1),(0,-1),(1,1),(-1,1),(1,-1),(-1,-1)):
   v=x+a,y+b
   nt=t+math.hypot(a,b)*32/132
   if nt<d.get(v,999) and ground(*v) and ground(x+a,y) and ground(x,y+b):
    d[v]=nt;pr[v]=u;heapq.heappush(q,(nt,v))
 return d,pr
if __name__=='__main__':
 d=[path((127,y))[0] for y in [127,121,133]]
 from PIL import Image,ImageDraw,ImageFont
 import random
 assert len(g)==255 and all(len(r)==255 for r in g)
 assert len(d[0])==sum(ground(x,y) for x in range(255) for y in range(255))
 crosses=(23,56,89,128,150,176,209,237)
 def crossing(y):
  xs=[x for x,k in enumerate(g[y]) if k in '=~']
  return (min(xs)+max(xs))//2,y
 far=[path(crossing(y))[0] for y in crosses]
 with (root/'access.csv').open('w',newline='') as f:
  out=csv.writer(f);out.writerow(['point','x','y','center','north','south','fastest_crossing','to_crossing'])
  for i,p in enumerate(ps):
   t,k=min((r[p],j+1) for j,r in enumerate(far))
   out.writerow([i+1,*p,*[round(r[p],3) for r in d],k,round(t,3)])
 print('across',path((1,128))[0][253,128])
 print('pair gaps',[max(abs(r[p]-r[q]) for p,q in zip(ps[::2],ps[1::2])) for r in d])
 rng=random.Random(72)
 ink='#0b2026';ivory='#ffedca';gold='#ffc775';blue='#71ffe9'
 pal=dict(zip('.firsW=~tobckHJd#',['#597957','#ba9344','#7d5840','#ab9063','#c8b37e','#226680','#d38a46','#76beb0','#203f36','#76847b','#447680','#c9894b','#3e4b4e','#e4b478','#c87554','#ffe19a','#182e30'],strict=True))

 pal.update(g='#729052',u='#3e654b',p='#97815a',m='#87975e',l='#75472a')
 im=Image.new('RGB',(2550,2550),ink);z=ImageDraw.Draw(im)
 for j,row in enumerate(g):
  for i,c in enumerate(row):
   x=i*10;y=j*10
   z.rectangle((x,y,x+9,y+9),pal[c])
   if c in '.f':
    z.line((x+2,y+4,x+rng.randrange(4,9),y+4),'#699063' if c=='.' else '#e4bd61',2)
    if c=='f':z.line((x+1,y+1,x+1,y+9),'#8f773a',2)
   if c in 'W~':z.line((x+1,y+rng.randrange(2,6),x+6,y+5),'#397f96' if c=='W' else '#ead5a2',2)
   if c in 'oJHk=':z.line((x,y,x+9,y),'#a3a89a' if c in 'ok' else '#ffce84',2)
   if c=='t':z.polygon([(x,y+8),(x+5,y),(x+9,y+8)],'#3d6544')
 im.save(root/'clean.png')
 def font(n):return ImageFont.truetype('msyhbd.ttc',n)
 for spawns in (False,True):
  atlas=Image.new('RGB',(3190,2690),ink);atlas.paste(im,(70,70));z=ImageDraw.Draw(atlas)
  def xy(x,y):return 75+x*10,75+y*10
  def txt(x,y,s,n,c=ivory,a='lm'):z.text((x,y),s,font=font(n),fill=c,anchor=a)
  def tag(x,y,s,c):
   u,v=xy(x,y);w=18+len(s)*16
   z.rounded_rectangle((u-w,v-25,u+w,v+25),10,ink,c,3);txt(u,v,s,30,c,'mm')
  txt(2680,135,'灯下遗迹    /    05',37,gold)
  txt(2680,264,'雾汀河谷',90)
  txt(2680,398,'部署与地形' if spawns else '聚落与渡口',52,blue)
  txt(2680,485,'255 × 255 格    /    北 ↑',31)
  if spawns:
   for i,(x,y) in enumerate(ps):
    u,v=xy(x,y);col=gold if i%2 else blue
    z.ellipse((u-27,v-27,u+27,v+27),ink,col,4);txt(u,v,str(i+1),30,col,'mm')
   for i,s0 in enumerate(['数字对应出生点号','青色奇数 · 西岸','金色偶数 · 东岸','前 N 点供 N 人参战','以实际分队为准']):txt(2680,700+115*i,s0,35)
  else:
   for x,y,name in [(32,38,'松塔寨'),(93,36,'旧磨坊'),(198,27,'北港'),(219,78,'赤瓦镇'),(39,112,'梯田'),(101,115,'灯站'),(198,150,'盐仓'),(46,176,'石场'),(91,223,'苇洲'),(211,221,'南埠')]:tag(x,y,name,ivory)
   for i,y in enumerate(crosses):
    x,_=crossing(y);col=blue if i in (1,4,6) else gold
    u,v=xy(x,y)
    bank=[j for j,c in enumerate(g[y]) if c in '=~']
    span=(xy(min(bank),y),xy(max(bank),y))
    z.line(span,ink,16);z.line(span,col,7)
    tag(x,y-4,str(i+1),col)
    txt(2680,686+i*108,f'0{i+1}    '+('浅滩' if i in (1,4,6) else '木桥')+f'    Y {y}',38,col)
  z.line((2680,1630,3090,1630),'#55747b',3)
  for i,(s0,c) in enumerate([('深水 · 禁行','W'),('浅滩 · 徒步','~'),('木桥 · 通行','='),('屋墙 · 门洞可进','H'),('林地 · 树干遮挡','t'),('倒木 · 可破坏','l'),('岩群 · 低石可跳射','o'),('麦田 · 可步行','f')]):
   v=1710+i*88;z.rectangle((2680,v-23,2726,v+23),pal[c]);txt(2750,v,s0,34)
  atlas.save(root/('starts.png' if spawns else 'routes.png'))

"""Render the headless Board capture. Run from this directory with Python 3."""
from pathlib import Path
from html import escape
import json

data = json.loads(Path("base.json").read_text(encoding="utf8"))
rooms = data["rooms"]
palette = ["#64e2c2", "#f4bf6c", "#acaaff", "#ff917b", "#77caff"]
bounds = [(0,0,22,14),(19,0,25,27),(0,14,19,13),(0,27,22,17),(22,27,22,17)]
ink, muted, white = "#0b1520", "#a7b8c8", "#f2f5ef"
svg = ['<svg xmlns="http://www.w3.org/2000/svg" width="1500" height="1910" viewBox="0 0 1500 1910" font-family="Microsoft YaHei, Noto Sans CJK SC, sans-serif">']
def box(x,y,w,h,c,r=0,alpha=1):
    svg.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{c}" opacity="{alpha}"/>')
def label(x,y,s,size=18,c=white,bold=400):
    svg.append(f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{bold}" fill="{c}">{escape(s)}</text>')
def dot(x,y,r,c):
    svg.append(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{c}" stroke="#101722" stroke-width="1.5"/>')
def plan(x,y,w,h,room=None):
    a,b,n,m = bounds[room] if room is not None else (0,0,44,44)
    if room == 1:
        m = 38
        x -= 47
    k=min(w/n,h/m)
    x+=(w-n*k)/2-a*k
    y+=(h-m*k)/2-b*k
    selected=range(5) if room is None else [room]
    for i in selected:
        l,t,u,v=bounds[i]
        if i==1:
            box(x+22*k,y,22*k,14*k,palette[i],0,.12)
            t,v=14,13
        box(x+l*k,y+t*k,u*k,v*k,palette[i],0,.12)
    if 1 in selected:
        box(x+23*k,y+27*k,3*k,10*k,palette[1],0,.22)
        cx,cy = data["datum"]
        sx,sy = x+cx*k/32,y+cy*k/32
        box(sx-.8,sy,1.6,max(data["marks"])*k/32,palette[1],0,.85)
        for mark in data["marks"]:
            yy = sy+mark*k/32
            box(sx-k*.45,yy,.9*k,1.2,palette[1],0)
        if room == 1:
            label(sx+108,sy+27,"向北对正",15,palette[1],700)
            label(sx+108,sy+51,"48–1050 px",15,white)
            label(sx+108,sy+132,"1000 px  射程",14,palette[1])
            label(sx+108,sy+155,"1050 px  超程",14,white)
    for l,t,kind in data["tiles"]:
        if room == 1 and t >= 27 and not 22 <= l <= 25:
            continue
        if a<=l<a+n and b<=t<b+m:
            box(x+l*k,y+t*k,k-.5,k-.5,["",ink,"#637588","#667b90","#4c6476","#ba8357","#f4b16a"][kind])
    if room in (None,0,1,2):
        for row in [3,4,18,19]:
            if b<=row<b+m:
                box(x+(22 if row<14 else 19)*k,y+row*k,k-.5,k-.5,"#72ede7")
    if 0 in selected:
        for l,t in data["racks"]:
            box(x+l*k/32-k*.31,y+t*k/32-k*.2,k*.62,k*.4,palette[0],1)
    for i in selected:
        for j,(l,t) in enumerate(rooms[i]["actors"]):
            dot(x+l*k/32,y+t*k/32,max(k*.34,2.9),white if j==0 else palette[i])
        for path in rooms[i]["paths"]:
            points=" ".join(f"{x+l*k/32},{y+t*k/32}" for l,t in path)
            svg.append(f'<polyline points="{points}" fill="none" stroke="{palette[i]}" stroke-width="3"/>')
            l,t=path[-1]
            dot(x+l*k/32,y+t*k/32,k*.32,palette[i])
        if room is None:
            l,t,u,v=bounds[i]
            label(x+(l+(8 if i in [1,4] else 1.5))*k,y+(t+2.2)*k,f"0{i+1}  {rooms[i]['name']}",16,palette[i],700)
box(0,0,1500,1910,ink)
label(52,58,"灯下遗迹   /   综合训练基地",35,white,700)
label(52,96,"离屏数据导览     ·     实测地图与首帧位置     /     界面排版与配色为示意",19,muted)
label(1215,62,"44 × 44    /    32 PX",21,palette[0],700)
box(48,128,688,668,"#122331",18)
plan(72,148,640,628)
label(786,178,"左上小地图    /    M 基地导览",28,white,700)
label(786,217,"按住地图键，点色块或左栏传送。右栏可独立开关两项补给。",19,muted)
for i,room in enumerate(rooms):
    y=257+i*102
    box(786,y,5,70,palette[i])
    label(807,y+24,f"0{i+1}    {room['name']}",21,palette[i],700)
    label(807,y+57,"  /  ".join(room["choices"]),16)
label(786,784,"白点落位   /   青色观察窗与补给架   /   金色长道   /   紫色声路",17,muted)
captions=["F 取用    ·    I 附近列表    ·    六槽试装","四甲  ·  经典靶  ·  滑轨跟枪  ·  标距换位","绕墙听声    ·    拉枪清点    ·    盲区刷新","默认实弹    ·    致命伤撤回入口","密集阵列    ·    木障与东侧跑道"]
for i in range(6):
    x=48+(i%3)*474
    y=828+(i//3)*316
    box(x,y,456,298,"#152738",16)
    if i<5:
        label(x+24,y+40,rooms[i]["name"],22,palette[i],700)
        plan(x+20,y+55,416,184,i)
        label(x+24,y+272,captions[i],17,muted)
    else:
        label(x+24,y+40,"配置商店   /   上传分享",22,white,700)
        for j,(name,desc) in enumerate([("差异补丁包（推荐）","跟随新版默认值，仅覆盖改动项"),("完整快照包","锁定当前全部数值")]):
            yy=y+61+j*88
            box(x+22,yy,412,76,ink,9)
            label(x+40,yy+30,name,19,palette[0] if not j else white,700)
            label(x+40,yy+58,desc,16,muted)
        label(x+24,y+272,"本地另存与导出也可切换模式",17,muted)
shots = json.loads(Path("range.json").read_text(encoding="utf8"))
label(52,1517,"实射记录   /   100 HP 无甲人偶",27,white,700)
label(52,1552,"横条显示衰减后原伤，白色刻度为实扣。命中轮廓早于人物中心，飞行距离通常短于标位。",18,muted)
for gun,x,title,color in [("Rifle",48,"普通狙",palette[4]),("Frost",759,"霜降",palette[1])]:
    box(x,1574,691,294,"#152738",16)
    label(x+22,1610,title,21,color,700)
    for dx,name in [(100,"标位 px"),(196,"飞行 px"),(319,"原伤"),(403,"实扣"),(486,"实测伤害  /  160")]:
        label(x+dx,1610,name,16,muted)
    for j,s in enumerate(shots[gun]):
        yy = 1648+j*38
        raw,hp=s["raw"],s["hp"]
        label(x+22,yy,"命中" if s["hits"] else "超程",16,color if s["hits"] else palette[3])
        for dx,v in [(100,s["mark"]),(196,f"{s['travel']:.3f}"),(319,f"{raw:.2f}"),(403,f"{hp:.2f}")]:
            label(x+dx,yy,str(v),17)
        box(x+486,yy-13,176,12,ink,4)
        if raw:
            box(x+486,yy-13,raw*1.1,12,color,4)
            box(x+485+hp*1.1,yy-16,2,18,white)
svg.append("</svg>")
Path("guide.svg").write_text("\n".join(svg),encoding="utf8")

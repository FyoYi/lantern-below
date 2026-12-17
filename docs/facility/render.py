"""Render the headless Board capture. Run from this directory with Python 3."""
from pathlib import Path
from html import escape
import json

data = json.loads(Path("base.json").read_text(encoding="utf8"))
rooms = data["rooms"]
palette = ["#64e2c2", "#f4bf6c", "#acaaff", "#ff917b", "#77caff"]
bounds = [(0,0,19,14),(19,0,25,27),(0,14,19,13),(0,27,22,17),(22,27,22,17)]
ink, muted, white = "#0b1520", "#a7b8c8", "#f2f5ef"
svg = ['<svg xmlns="http://www.w3.org/2000/svg" width="1500" height="1490" viewBox="0 0 1500 1490" font-family="Microsoft YaHei, Noto Sans CJK SC, sans-serif">']
def box(x,y,w,h,c,r=0,alpha=1):
    svg.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{c}" opacity="{alpha}"/>')
def label(x,y,s,size=18,c=white,bold=400):
    svg.append(f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{bold}" fill="{c}">{escape(s)}</text>')
def dot(x,y,r,c):
    svg.append(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{c}" stroke="#101722" stroke-width="1.5"/>')
def plan(x,y,w,h,room=None):
    a,b,n,m = bounds[room] if room is not None else (0,0,44,44)
    k=min(w/n,h/m)
    x+=(w-n*k)/2-a*k
    y+=(h-m*k)/2-b*k
    selected=range(5) if room is None else [room]
    for i in selected:
        l,t,u,v=bounds[i]
        box(x+l*k,y+t*k,u*k,v*k,palette[i],0,.12)
    for l,t,kind in data["tiles"]:
        if a<=l<a+n and b<=t<b+m:
            box(x+l*k,y+t*k,k-.5,k-.5,["",ink,"#637588","#667b90","#4c6476","#ba8357","#f4b16a"][kind])
    if 0 in selected:
        for l,t in data["racks"]:
            box(x+l*k/32-k*.31,y+t*k/32-k*.2,k*.62,k*.4,palette[0],1)
    for i in selected:
        for j,(l,t) in enumerate(rooms[i]["actors"]):
            dot(x+l*k/32,y+t*k/32,k*.34,white if j==0 else palette[i])
        for path in rooms[i]["paths"]:
            points=" ".join(f"{x+l*k/32},{y+t*k/32}" for l,t in path)
            svg.append(f'<polyline points="{points}" fill="none" stroke="{palette[i]}" stroke-width="3"/>')
            l,t=path[-1]
            dot(x+l*k/32,y+t*k/32,k*.32,palette[i])
        if room is None:
            l,t,u,v=bounds[i]
            label(x+(l+1.5)*k,y+(t+2.2)*k,f"0{i+1}  {rooms[i]['name']}",16,palette[i],700)
box(0,0,1500,1490,ink)
label(52,58,"灯下遗迹   /   综合训练基地",35,white,700)
label(52,96,"离屏数据导览     ·     实测地图与首帧位置     /     界面排版与配色为示意",19,muted)
label(1215,62,"44 × 44    /    32 PX",21,palette[0],700)
box(48,128,688,668,"#122331",18)
plan(72,148,640,628)
label(786,178,"M   基地导览",28,white,700)
label(786,217,"按住地图键点击房间，或点顶部区域名。白点为到达位置。",19,muted)
for i,room in enumerate(rooms):
    y=257+i*102
    box(786,y,5,70,palette[i])
    label(807,y+24,f"0{i+1}    {room['name']}",21,palette[i],700)
    label(807,y+57,"   /   ".join(room["choices"]),17)
label(786,784,"青色短条为补给架，橙色方块为木障，紫线为声源绕墙路径。",17,muted)
captions=["F 取用    ·    I 附近列表    ·    六槽试装","人偶 100 HP    ·    固定靶与移动靶","指向声源按 V    ·    揭晓 2 秒","一至四台    ·    三档速度与反击","密集阵列    ·    木障与东侧跑道"]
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
svg.append("</svg>")
Path("guide.svg").write_text("\n".join(svg),encoding="utf8")

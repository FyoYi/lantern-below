"""Extract the headless render-input traces from a serial cargo test log."""
from pathlib import Path
import re
import sys

root = Path(__file__).resolve().parent
def read_log(path):
    buf = Path(path).read_bytes()
    return buf.decode("utf-16" if buf.startswith(b"\xff\xfe") else "utf-8").splitlines()

def extract(lines, tag):
    return [line[line.index(tag):] for line in lines if tag in line]

def save(name, lines):
    (root / name).write_text("\n".join(lines)+"\n", encoding="utf-8")

if len(sys.argv)>1:
    log = read_log(sys.argv[1])
    assert any("test result: ok." in line for line in log), "incomplete or failing run"
    save("after.txt",extract(log,"frame,"))
    rows = extract(log,"udp,")
    assert len(rows)==720, len(rows)
    save("udp.csv",["trace,mode,frame,self_tick,peer_tick,observer_tick,self_x,peer_x,observer_x,shots"]+rows)
    save("summary.txt",[line for line in log if re.search(r"^(?:result,|wall,|damage,|parity,|playback,|test result:|range |600 frames)|\.\.\. (?:wall|parity|playback),|match started",line)])

rows = [list(map(float,line.split(",")[1:])) for line in (root/"udp.csv").read_text().splitlines()[1:]]
def stats(xs):
    steps = [b-a for a,b in zip(xs,xs[1:]) if a and b and b>=a]
    shown = [i for i,x in enumerate(xs) if x]
    holes = [b-a-1 for a,b in zip(shown, shown[1:]) if 1 < b-a <= 10]
    return (shown[0]-30, len(shown), sum(holes),
            sum(d==0 for d in steps),sum(d>35 for d in steps),round(max(steps),2))
print("first extra frames, visible frames, short blank frames, holds, jumps >35, max X step")
for mode in range(4):
    print(mode, [stats([r[i] for r in rows if r[0]==mode]) for i in (5,6,7)])

# Resample the exact same unobstructed 60 Hz observer trace at the old cadence.
sample=[r[7] for r in rows if r[0]==0]
old=[sample[i-i%2] for i in range(len(sample))]
print("30 Hz hold model",stats(old))
svg=['<svg xmlns="http://www.w3.org/2000/svg" width="920" height="470" viewBox="0 0 920 470">',
     '<rect width="920" height="470" fill="#101d2b"/>',
     '<g font-family="Microsoft JhengHei, sans-serif" fill="#f1f5f9">',
     '<text x="48" y="46" font-size="23">UDP loopback   /   carbine   /   first flight</text>',
     '<text x="48" y="78" fill="#91abc5">Head X in world pixels     ·     60 frames/s     ·     trigger at frame 30</text>']
for x in range(300,601,100):
    y=390-(x-300)*0.82
    svg+= [f'<path d="M80 {y} H874" stroke="#31465c"/>',f'<text x="34" y="{y+6}">{x}</text>']
for j,(xs,title,color) in enumerate([(old,"30 Hz hold model","#fda467"),(sample,"v13 observer","#65ddd3"),([r[5] for r in rows if r[0]==0],"v13 shooter","#b3a5ff")]):
    svg.append(f'<text x="{86+j*245}" y="115" fill="{color}">{title}</text>')
    points=[]
    for i in range(30,52):
        x=90+36*i-36*30
        if not j and i%2==0:svg.append(f'<text x="{x-9}" y="441">{i}</text>')
        if not xs[i]:continue
        y=390-(xs[i]-300)*0.82
        points.append(f"{x},{y:.2f}")
        svg.append(f'<circle cx="{x}" cy="{y:.2f}" r="3.8" fill="{color}"/>')
    svg.append(f'<polyline points="{" ".join(points)}" stroke="{color}" stroke-width="2.5" fill="none"/>')
save("flight.svg",svg+['</g></svg>'])

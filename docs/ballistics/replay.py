"""Read serial cargo logs, or recompute packet and playout delays from saved traces."""
from pathlib import Path
import csv
import re
import sys
from collections import Counter, defaultdict

root = Path(__file__).resolve().parent


def extract(path, name):
    buf = Path(path).read_bytes()
    log = buf.decode("utf-16" if buf.startswith(b"\xff\xfe") else "utf-8")
    assert "test result: ok." in log
    runs = Counter()
    rows, events = [], []
    for line in log.splitlines():
        match = re.search(r"\b(udp|result|ids|damage|shot|fixed|playback|parity|wall),.*", line)
        if not match:
            continue
        entry = match.group()
        if match[1] != "udp":
            events.append(entry)
            continue
        mode, frame, *data = entry.split(",")[1:]
        if frame == "0":
            runs[mode] += 1
        rows.append([mode, runs[mode], frame, *data])
    assert runs["2"] == 3
    with (root / f"{name}.csv").open("w", newline="", encoding="utf-8") as f:
        out = csv.writer(f, lineterminator="\n")
        out.writerow("mode run frame self_tick peer_tick observer_tick self_x peer_x observer_x shots".split())
        out.writerows(rows)
    (root / f"{name}.txt").write_text("\n".join(events) + "\n", encoding="utf-8")


def report(name):
    delays = []
    samples = defaultdict(list)
    with (root / f"{name}.csv").open(encoding="utf-8") as f:
        for row in csv.DictReader(f):
            samples[row["mode"], int(row["run"])].append(row)
    runs = Counter()
    print(name, "mode/run, peer arrival, first draw, post-arrival delay, blank frames, holds, >35px, max dx")
    for line in (root / f"{name}.txt").read_text(encoding="utf-8").splitlines():
        match = re.match(r"result,(\d+),\w+,\[\d+, (\d+), \d+\]", line)
        if not match:
            continue
        mode, arrival = match.groups()
        runs[mode] += 1
        key = mode, runs[mode]
        rows = samples[key]
        assert len(rows) == {"7": 90, "8": 360}.get(mode, 180)
        if mode not in ("0", "1", "2", "3"):
            continue
        xs = [float(r["peer_x"]) for r in rows]
        shown = [i for i, x in enumerate(xs) if x]
        if mode == "2":
            delays.append((int(arrival), shown[0]))
        gaps = sum(b - a - 1 for a, b in zip(shown, shown[1:]) if b - a <= 10)
        steps = [b - a for a, b in zip(xs, xs[1:]) if a and b and b >= a]
        print(f"{mode}/{key[1]}", arrival, shown[0], shown[0] - int(arrival), gaps,
              steps.count(0), sum(d > 35 for d in steps), round(max(steps), 2))
    return delays


def chart(groups):
    lines = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="840" height="355" viewBox="0 0 840 355">',
        '<rect width="840" height="355" fill="#132436"/>',
        '<g font-family="Segoe UI, sans-serif" fill="#e3f2ff" font-size="15">',
        '<text x="30" y="38" font-size="22">Peer first flight ? 60 Hz ? UDP jitter and loss</text>',
        '<text x="30" y="67" fill="#84daca">Time to first packet</text>',
        '<text x="230" y="67" fill="#fdba70">Extra frames until first draw</text>',
    ]
    for j, group in enumerate(groups):
        for i, (arrival, first) in enumerate(group):
            y = 92 + 123 * j + i * 34
            a = (arrival - 30) * 23
            b = (first - arrival) * 23
            title = ["f72839d", "Fixed"][j]
            lines.extend([
                f'<text x="30" y="{y+15}">{title} ? {i+1}</text>',
                f'<rect x="160" y="{y}" width="{a}" height="18" fill="#84daca"/>',
                f'<rect x="{160+a}" y="{y}" width="{b}" height="18" fill="#fdba70"/>',
                f'<text x="{172+a+b}" y="{y+15}">{arrival-30} + {first-arrival} = {first-30}</text>',
            ])
    lines.append("</g></svg>")
    (root / "first-draw.svg").write_text("\n".join(lines) + "\n", encoding="utf-8")


if __name__ == "__main__":
    if len(sys.argv) > 1:
        extract(sys.argv[1], "fixed")
    if len(sys.argv) > 2:
        extract(sys.argv[2], "idle")
    chart([report(name) for name in ("idle", "fixed")])

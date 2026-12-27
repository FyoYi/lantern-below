"""Check the two unmodified input replays and regenerate the comparison table."""
import csv
from pathlib import Path
import re

root = Path(__file__).resolve().parent


def replay(commit):
    raw = root.joinpath(commit + '.txt').read_bytes()
    data = raw.decode('utf-16' if raw.startswith(b'\xff\xfe') else 'utf-8')
    rows = re.findall(r'cadence,(true|false),(true|false),(\d+),(\d+),(\d+)', data)
    assert len(rows) == 480
    series = {}
    for legacy, server, tick, ammo, damage in rows:
        frame = int(tick)
        # First shot on the rising edge and the final held sample on tick 84.
        interval = 6 if legacy == 'true' else 7
        assert int(ammo) == 29 - min(84, frame) // interval
        key = (legacy, server, frame)
        assert key not in series
        series[key] = int(ammo), int(damage)
    for legacy in ('true', 'false'):
        for frame in range(120):
            assert series[legacy,'true',frame] == series[legacy,'false',frame]
    return series


old, new = map(replay, ('11f7573','b358914'))
with root.joinpath('cadence.csv').open('w', newline='', encoding='utf-8') as out:
    writer = csv.writer(out, lineterminator='\n')
    writer.writerow(['interval_ticks','tick','trigger_held','old_ammo','new_ammo',
                     'old_damage','new_damage'])
    for legacy, interval in [('true',6),('false',7)]:
        for t in range(120):
            before = old[legacy,'false',t]
            after = new[legacy,'false',t]
            assert before[0] == after[0]
            writer.writerow([interval,t,int(t<=84),before[0],after[0],before[1],after[1]])
print("960 samples, local/authoritative parity and per-tick ammo verified")

"""Verify both screenshot indexes. Regenerate from the same PNGs with --write."""
import argparse
import hashlib
from pathlib import Path
import re

from PIL import Image, ImageChops

parser = argparse.ArgumentParser()
parser.add_argument("--write", action="store_true")
parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1] / "docs/v23")
args = parser.parse_args()
root = args.root
directory = root / "images"
paths = sorted(directory.glob("*.png"))
links = re.findall(r"\((images/[^)]+\.png)\)", (root / "SCREENSHOTS.md").read_text("utf-8"))
if len(paths) != 60 or sorted(links) != [f"images/{p.name}" for p in paths]:
    raise SystemExit("Expected 60 PNGs linked exactly once in SCREENSHOTS.md")
manifest, report = [], []
for p in paths:
    scene, scale = p.stem.rsplit("-", 1)
    if scale not in ("2", "3") or not (directory / f"{scene}-{5-int(scale)}.png").is_file():
        raise SystemExit(f"Missing resolution pair for {p.name}")
    with Image.open(p) as image:
        image.load()
        w, h = image.size
        if (w, h) != (480 * int(scale), 270 * int(scale)):
            raise SystemExit(f"Unexpected dimensions for {p.name}")
    sha = hashlib.sha256(p.read_bytes()).hexdigest()
    manifest.append(f"{sha}  images/{p.name}")
    report.append(f"{p.name} {w}x{h} sha256={sha}")

for scale in (2, 3):
    for scene in ("valley", "room"):
        a, b = [Image.open(directory / f"{scene}{suffix}-{scale}.png").convert("RGB")
                for suffix in ("", "-motion")]
        r, g, b_channel = ImageChops.difference(a, b).split()
        changed = a.width * a.height - ImageChops.lighter(r, ImageChops.lighter(g, b_channel)).histogram()[0]
        if changed == 0:
            raise SystemExit(f"Identical motion pair for {scene}-{scale}")
        report.append(f"{scene}-{scale} changed RGB pixels (whole frame) {changed}")

for path, lines in [(directory / "images-sha256.txt", manifest), (root / "logs/images.txt", report)]:
    if args.write:
        path.write_bytes(("\n".join(lines) + "\n").encode())
    if path.read_text("utf-8").splitlines() != lines:
        raise SystemExit(f"Stale index: {path}")
print("OK: 60 PNGs, 30 resolution pairs, 4 motion comparisons, 2 matching indexes")

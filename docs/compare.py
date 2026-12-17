#!/usr/bin/env python3
"""Draws docs/compare.svg: download size of each clipboard manager's latest release.

Sizes are the smallest installer on each project's latest GitHub release
(checked December 2026). Run: python3 docs/compare.py
"""
from html import escape
from pathlib import Path

# (name, size in MB, installer it was measured from, is this Satchel)
DATA = [
    ("Satchel", 3.1, "Windows setup .exe", True),
    ("cliphist", 3.1, "Linux binary, needs a launcher", False),
    ("Maccy", 5.0, "macOS .app.zip", False),
    ("Ditto", 5.5, "Windows setup .exe", False),
    ("EcoPaste", 5.9, "macOS .dmg", False),
    ("CopyQ", 18.3, "Windows setup .exe", False),
]

W, ROW, TOP, LEFT, BAR = 760, 40, 64, 120, 430
H = TOP + ROW * len(DATA) + 44
MAX = 20

css = """
  .bg { fill: #ffffff; } .t1 { fill: #1f2328; } .t2 { fill: #59636e; } .grid { stroke: #d1d9e0; }
  .bar { fill: #c8d1da; } .me { fill: #c98f2c; }
  @media (prefers-color-scheme: dark) {
    .bg { fill: #0d1117; } .t1 { fill: #f0f6fc; } .t2 { fill: #9198a1; } .grid { stroke: #3d444d; }
    .bar { fill: #3d444d; } .me { fill: #f0b44c; }
  }
  text { font-family: -apple-system, 'Segoe UI', Helvetica, Arial, sans-serif; }
"""

out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" '
       f'aria-label="Download size of the latest release: ' + ", ".join(f"{n} {s} MB" for n, s, _, _ in DATA) + '">',
       f"<style>{css}</style>", f'<rect class="bg" width="{W}" height="{H}" rx="8"/>',
       '<text class="t1" x="24" y="32" font-size="16" font-weight="600">Download size of the latest release</text>',
       '<text class="t2" x="24" y="50" font-size="12">Smallest installer on each project\'s GitHub releases, in MB, December 2026</text>']
for t in range(0, MAX + 1, 5):
    x = LEFT + BAR * t / MAX
    out.append(f'<line class="grid" x1="{x:.1f}" y1="{TOP - 6}" x2="{x:.1f}" y2="{TOP + ROW * len(DATA)}" stroke-width="1" stroke-dasharray="2 3"/>')
    out.append(f'<text class="t2" x="{x:.1f}" y="{TOP + ROW * len(DATA) + 18}" font-size="11" text-anchor="middle">{t}</text>')
for i, (name, size, what, me) in enumerate(DATA):
    y = TOP + i * ROW
    w = BAR * size / MAX
    out.append(f'<text class="t1" x="{LEFT - 14}" y="{y + 21}" font-size="13" font-weight="{600 if me else 400}" text-anchor="end">{escape(name)}</text>')
    out.append(f'<rect class="{"me" if me else "bar"}" x="{LEFT}" y="{y + 8}" width="{w:.1f}" height="18" rx="3"/>')
    out.append(f'<text class="t1" x="{LEFT + w + 8:.1f}" y="{y + 21}" font-size="12" font-weight="600">{size:g} MB</text>')
    out.append(f'<text class="t2" x="{LEFT + w + 62:.1f}" y="{y + 21}" font-size="11">{escape(what)}</text>')
out.append("</svg>")
Path(__file__).with_name("compare.svg").write_text("".join(out))
print("wrote docs/compare.svg")

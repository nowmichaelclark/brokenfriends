#!/usr/bin/env python3
"""Adds up the tables of the touch check (rust/game/src/touch_check.rs).

  tools/touch-table.py FILE... [--worst N]

For each thing (a part of the bear, or the rope) and each state of the bear: how
many times it was too deep in the rock, for how long, and the deepest one. Then
the worst times, with the place.
"""

import argparse
import collections
import pathlib

parser = argparse.ArgumentParser()
parser.add_argument("files", nargs="+")
parser.add_argument("--worst", type=int, default=12)
args = parser.parse_args()
rows, steps = [], 0
for name in args.files:
    last = 0
    for line in pathlib.Path(name).read_text().splitlines():
        part = line.split("\t")
        if part[0] == "steps":
            last = int(part[1])
        elif len(part) == 6:
            what, state, start, long, deep, at = part
            rows.append((float(deep), float(long), what, state, float(start), at, name))
    steps += last
print(f"{steps / 3600:.1f} minutes, {len(rows)} times over 2 cm")
groups = collections.defaultdict(list)
for r in rows:
    groups[(r[2], r[3])].append(r)
print("\n| What | State | Times | Seconds | Deepest cm | Over 5 cm |\n|---|---|---|---|---|---|")
for (what, state), g in sorted(groups.items(), key=lambda i: -sum(r[1] for r in i[1])):
    big = sum(r[0] > 0.05 for r in g)
    print(f"| {what} | {state} | {len(g)} | {sum(r[1] for r in g):.1f} | {100 * max(r[0] for r in g):.0f} | {big} |")
print("\nThe worst:")
for deep, long, what, state, start, at, name in sorted(rows, reverse=True)[: args.worst]:
    print(f"  {100 * deep:5.1f} cm  {long:5.2f} s  {what} ({state}) at {start:.2f} s, {at}  {name}")

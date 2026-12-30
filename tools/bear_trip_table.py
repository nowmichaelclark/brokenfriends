#!/usr/bin/env python3
"""Reads the traces of `tools/bear-trip.sh` and says how each trip felt.

    tools/bear_trip_table.py DIR [DIR ...] [--out report.md] [--json report.json]

Each DIR has a trace.tsv. The numbers of a trip:

- moves %: the part of the time in which the bear goes at 0.8 m/s or more, or
  climbs, and is not in a tumble. A stop to look at a view does not count.
- m/s: the path of the bear for each second.
- dead stops: from 2 m/s or more to less than 0.4 m/s in 0.25 s, with the stick
  held and no tumble: a wall of some kind that takes all the speed.
- stuck s: the time in which the bear comes less than 0.5 m on in 3 s, with the
  stick held.
- dull s: the longest time with nothing but walk, jog and idle, and dull %, the
  part of the trip in such times of 8 s or more.
- empty %: the part of the time with nothing to slide on, climb, leap from,
  dive in or swing from near the bear.
- moves: how many different movements the trip has.
- throws, no hold: throws of the rope, and presses of the rope button in the air
  that found nothing.
- tumbles, limbs, deaths: and for each lost limb what came before it.
- camera %: the part of the time in which the camera does not see the bear, and
  near %, in which it is nearer than 0.7 m.

Below the table, for each trip:

- hard falls: each stop of a fall of more than 11 m/s, and what came of it. A
  slide, a jump or the rope that takes such a fall for nothing is a fault.
- sticks: the times over 0.7 s in which a bear on its seat does not slide,
  though the ground is steep.
- whirls: the time in which the bear flies round its stake on a short rope.
- flips: the time with four or more changes of the movement in one second, on
  the same spot.
"""
import json
import math
import sys
from collections import Counter

STOPS = {"top", "fall"}
PLAIN = {"idle", "walk", "jog"}


def read(folder):
    trip = {"plan": [], "events": [], "stops": [], "rows": [], "world": "", "seed": 0}
    head = []
    for line in open(f"{folder}/trace.tsv", encoding="utf-8"):
        f = line.rstrip("\n").split("\t")
        if f[0] == "head":
            head = f[1].split()
        elif f[0] == "world":
            trip["seed"], trip["world"] = int(f[1]), f[2]
        elif f[0] == "plan":
            trip["plan"].append((f[2], f[4]))
        elif f[0] == "event":
            trip["events"].append((float(f[1]), f[2]))
        elif f[0] == "stop":
            trip["stops"].append((float(f[1]), f[3], f[4]))
        elif f[0] == "t" and len(f) == len(head) + 1:
            row = {}
            for k, v in zip(head, f[1:]):
                try:
                    row[k] = float(v)
                except ValueError:
                    row[k] = v
            trip["rows"].append(row)
    return trip


def spans(flags, rows):
    """The times (from, to) in which the flag is on."""
    out, start = [], None
    for on, r in zip(flags, rows):
        if on and start is None:
            start = r["t"]
        elif not on and start is not None:
            out.append((start, r["t"]))
            start = None
    if start is not None:
        out.append((start, rows[-1]["t"]))
    return out


def score(trip):
    rows, events = trip["rows"], trip["events"]
    n = len(rows)
    if n < 60:
        return None
    dt = (rows[-1]["t"] - rows[0]["t"]) / max(n - 1, 1)
    # A bear that climbs has no velocity, so the speed comes from the places.
    speed = []
    for i, r in enumerate(rows):
        a, b = rows[max(i - 6, 0)], rows[min(i + 6, n - 1)]
        way = math.dist((a["x"], a["y"], a["z"]), (b["x"], b["y"], b["z"]))
        speed.append(min(way / max(b["t"] - a["t"], dt), 40.0))
    flat = [math.hypot(r["vx"], r["vz"]) for r in rows]
    held = [math.hypot(r["stick_x"], r["stick_z"]) > 0.3 for r in rows]
    path = 0.0
    for a, b in zip(rows, rows[1:]):
        d = math.dist((a["x"], a["y"], a["z"]), (b["x"], b["y"], b["z"]))
        path += d if d < 1.0 else 0.0
    active = [h or r["state"] in ("rope", "tumble", "swim") for h, r in zip(held, rows)]
    goes = [
        (s > 0.8 or r["state"] in ("climb", "mantle", "swim", "rope") and s > 0.25) and r["state"] != "tumble"
        for s, r in zip(speed, rows)
    ]
    out = {"seconds": n * dt, "mps": path / (n * dt)}
    out["moves_pct"] = 100 * sum(g for g, a in zip(goes, active) if a) / max(sum(active), 1)
    # Dead stops.
    k, stops, last = round(0.25 / dt), [], -9
    for i in range(k, n):
        same = rows[i]["state"] not in ("tumble", "climb", "mantle", "rope", "swim", "slide")
        if flat[i - k] > 2 and flat[i] < 0.4 and held[i] and held[i - k] and same:
            if rows[i]["t"] - last > 1:
                stops.append(rows[i]["t"])
            last = rows[i]["t"]
    out["dead_stops"] = stops
    k = round(3 / dt)
    stuck = [False] * n
    for i in range(k, n):
        a, b = rows[i - k], rows[i]
        if (
            math.dist((a["x"], a["y"], a["z"]), (b["x"], b["y"], b["z"])) < 0.5
            and all(held[i - k : i : 10])
            and b["state"] != "tumble"
        ):
            stuck[i] = True
    out["stuck"] = []
    for a, b in spans(stuck, rows):
        if out["stuck"] and a - 3 <= out["stuck"][-1][1]:
            out["stuck"][-1] = (out["stuck"][-1][0], b)
        else:
            out["stuck"].append((a - 3, b))
    out["stuck_s"] = sum(b - a for a, b in out["stuck"])
    # Dull stretches: a jump on the way does not end one.
    plain = [r["state"] in PLAIN or r["state"] in ("jump", "fall") for r in rows]
    dull = [(a, b) for a, b in spans(plain, rows) if b - a >= 8]
    out["dull"] = dull
    out["dull_s"] = max([b - a for a, b in spans(plain, rows)] or [0])
    out["dull_pct"] = 100 * sum(b - a for a, b in dull) / (n * dt)
    out["empty_pct"] = 100 * sum(int(r["options"]) == 0 for r in rows) / n
    states = Counter(r["state"] for r in rows)
    out["states"] = {s: round(100 * c / n, 1) for s, c in states.most_common()}
    names = [e.split(":")[0] for _, e in events]
    kinds = Counter(names)
    out["kinds"] = len({s for s, c in states.items() if c * dt > 0.4})
    out["throws"] = kinds["rope_throw"]
    out["no_target"] = kinds["rope_no_target"]
    out["no_hold"] = kinds["rope_no_hold"] + kinds["rope_loose"]
    out["tumbles"] = [(t, e) for t, e in events if e.startswith("tumble")]
    out["deaths"] = [(t, e) for t, e in events if e.startswith("death")]
    out["tired"] = [(t, e) for t, e in events if e.startswith("tired")]
    lost = []
    for a, b in zip(rows, rows[1:]):
        if b["limbs"] < a["limbs"]:
            before = [f"{t:.1f} {e}" for t, e in events if b["t"] - 3 < t <= b["t"] + 0.05]
            lost.append((b["t"], int(a["limbs"] - b["limbs"]), "; ".join(before[-6:])))
    out["lost"] = lost
    out["limbs_end"] = int(rows[-1]["limbs"])
    out["seam_low"] = min(r["seam"] for r in rows)
    blind = [r["seen"] < 2 for r in rows]
    out["camera_pct"] = 100 * sum(blind) / n
    out["blind"] = [(a, b) for a, b in spans(blind, rows) if b - a > 0.7]
    out["near_pct"] = 100 * sum(r["cam_far"] < 0.7 for r in rows) / n
    out["top_speed"] = max(speed)
    out["deep_fall"] = max((r["below"] for r in rows if r["state"] == "fall"), default=0)
    came = [s for s in trip["stops"] if s[2] == "came"]
    out["stops"] = f"{len(came)} of {len(trip['plan'])}"
    out["done"] = [(round(t, 1), k, h) for t, k, h in trip["stops"]]
    out["cave_pct"] = 100 * sum(r["cave"] for r in rows) / n
    out["cost_us"] = {
        k: [
            round(sum(r[k] for r in rows) / n, 1),
            round(sorted(r[k] for r in rows)[int(n * 0.99)], 1),
        ]
        for k in ("us_bear", "us_camera", "us_rope")
        if any(r[k] for r in rows)
    }
    return out


def speed3(r):
    return math.hypot(r["vx"], r["vy"], r["vz"])


def faults(rows):
    """Falls that cost nothing, and times in which the rules fight the player."""
    falls, i, n = [], 0, len(rows)
    while i < n - 40:
        a, b = rows[i], rows[i + 1]
        if a["vy"] < -11 and b["vy"] > a["vy"] + 7:
            then = [r["state"] for r in rows[i + 1 : i + 31]]
            end = "tumble" if "tumble" in then else "swim" if "swim" in then[:6] else then[0]
            falls.append((a["t"], round(-a["vy"], 1), end))
            i += 30
        i += 1
    seat = [r["state"] == "seat_slide" and speed3(r) < 0.3 for r in rows]
    sticks = [(a, b) for a, b in spans(seat, rows) if b - a > 0.7]
    whirl, flips = 0.0, 0.0
    for i in range(0, n - 60, 30):
        q = rows[i : i + 60]
        room = max(max(r[k] for r in q) - min(r[k] for r in q) for k in "xyz")
        if all(r["state"] == "rope" for r in q) and room < 1.2:
            whirl += 0.5 * (sum(map(speed3, q)) / 60 > 3)
        flips += 0.5 * (room < 0.8 and sum(a["state"] != b["state"] for a, b in zip(q, q[1:])) >= 4)
    return {"falls": falls, "sticks": sticks, "whirl_s": whirl, "flips_s": flips}


def show(x):
    return ", ".join(f"{a:.0f}-{b:.0f}" for a, b in x[:6]) or "-"


def main():
    args, out, js = [], None, None
    it = iter(sys.argv[1:])
    for a in it:
        if a == "--out":
            out = next(it)
        elif a == "--json":
            js = next(it)
        else:
            args.append(a)
    table, more, every = [], [], {}
    for folder in args:
        try:
            trip = read(folder)
        except OSError:
            continue
        s = score(trip)
        name = folder.rstrip("/").split("/")[-1]
        if not s:
            table.append(f"| {name} | no trace |")
            continue
        s.update(faults(trip["rows"]))
        every[name] = {**s, "world": trip["world"], "plan": trip["plan"]}
        table.append(
            f"| {name} | {s['seconds']:.0f} | {s['stops']} | {s['moves_pct']:.0f} | {s['mps']:.1f} | "
            f"{len(s['dead_stops'])} | {s['stuck_s']:.0f} | {s['dull_s']:.0f} | {s['dull_pct']:.0f} | "
            f"{s['empty_pct']:.0f} | {s['kinds']} | {s['throws']} | {s['no_target']} | {len(s['tumbles'])} | "
            f"{sum(c for _, c, _ in s['lost'])} | {len(s['deaths'])} | {s['camera_pct']:.0f} | {s['near_pct']:.0f} |"
        )
        more.append(f"\n## {name}\n\n{trip['world']}\n")
        more.append("Plan: " + ", ".join(f"{k} ({v})" for k, v in trip["plan"]) + "\n")
        more.append("Came to: " + (", ".join(f"{k} at {t} s{'' if h == 'came' else ' (gave up)'}" for t, k, h in s["done"]) or "nothing"))
        more.append("\nTime %: " + ", ".join(f"{k} {v}" for k, v in s["states"].items()))
        more.append(f"\nDead stops: {', '.join(f'{t:.1f}' for t in s['dead_stops']) or '-'}. Stuck: {show(s['stuck'])}. Dull: {show(s['dull'])}. Camera blind: {show(s['blind'])}.")
        more.append(f"\nTumbles: {', '.join(f'{t:.1f} {e}' for t, e in s['tumbles']) or '-'}. Deaths: {', '.join(f'{t:.1f} {e}' for t, e in s['deaths']) or '-'}. Tired: {len(s['tired'])}. Lowest seam {s['seam_low']:.2f}, limbs at the end {s['limbs_end']}.")
        for t, c, before in s["lost"]:
            more.append(f"\nLost {c} at {t:.1f} s: {before}")
        ends = ", ".join(f"{t:.1f} s {v} m/s {e}" for t, v, e in s["falls"]) or "-"
        more.append(f"\nHard falls: {ends}. Sticks: {show(s['sticks'])}. Whirls {s['whirl_s']:.0f} s, flips {s['flips_s']:.0f} s.")
        if s["cost_us"]:
            more.append(f"\nCost for each step in microseconds (mean, worst 1%): {s['cost_us']}")
    head = [
        "# Trips",
        "",
        "`tools/bear_trip_table.py` explains the numbers.",
        "",
        "| Trip | s | stops | moves % | m/s | dead stops | stuck s | dull s | dull % | empty % | moves | throws | no target | tumbles | limbs lost | deaths | camera blind % | near % |",
        "|" + "---|" * 18,
    ]
    ends = Counter(e for s in every.values() for _, _, e in s["falls"])
    total = [
        f"\nAll {len(every)} trips, {sum(s['seconds'] for s in every.values()) / 60:.0f} min: "
        f"{sum(len(s['tumbles']) for s in every.values())} tumbles, "
        f"{sum(c for s in every.values() for _, c, _ in s['lost'])} limbs lost, hard falls that end in "
        + (", ".join(f"{e} {c}" for e, c in ends.most_common()) or "nothing")
        + f"; sticks {sum(b - a for s in every.values() for a, b in s['sticks']):.0f} s, "
        f"whirls {sum(s['whirl_s'] for s in every.values()):.0f} s, flips {sum(s['flips_s'] for s in every.values()):.0f} s."
    ]
    text = "\n".join(head + table + total + more) + "\n"
    if out:
        open(out, "w", encoding="utf-8").write(text)
    else:
        print(text)
    if js:
        json.dump(every, open(js, "w", encoding="utf-8"), indent=1)


if __name__ == "__main__":
    main()

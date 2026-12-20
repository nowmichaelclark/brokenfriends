#!/usr/bin/env python3
"""Adds the symbols, the legend and the scale to the world maps, and makes a
contact sheet. It only reads the output of the Rust example `world_map`.

Run: python3 tools/world_map_sheet.py DIR
(`tools/world-map.sh` runs the example and then this script.)

For each `seed_N_features.json` in DIR it writes `seed_N_world_map.png`:
the ground map on the left, the cave depth map on the right, a header
with the numbers of the zone and a legend. It also writes
`contact_sheet.png` (all ground maps, small) and `summary.md` (one line
for each seed).

Needs Pillow. The font is DejaVu Sans if the system has it.
"""

import json
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

FONT_PATHS = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "C:/Windows/Fonts/arial.ttf",
]
BOLD_PATHS = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "C:/Windows/Fonts/arialbd.ttf",
]


def font(size, bold=False):
    for p in BOLD_PATHS if bold else FONT_PATHS:
        if Path(p).exists():
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()


# The colours of the symbols.
RED = (220, 30, 30)
WET = (40, 120, 255)
DRY = (250, 250, 245)
HILL = (255, 140, 0)
SINK = (20, 20, 20)
HEAD = (20, 200, 60)
RAPID = (255, 150, 40)
OBST = (200, 200, 200)
OBST_ROCK = (90, 55, 30)
ROCK = (40, 30, 25)
HOOK_SPRING = (0, 230, 230)
HOOK_SINK = (30, 30, 30)
HOOK_INSIDE = (255, 255, 255)
ROCK_OBSTACLES = {"rock_teeth", "falling_rocks", "rolling_stones", "stepping_stones"}

# The same ramps as `world_map.rs`.
HEIGHT_RAMP = [(0.36, 0.42, 0.26), (0.52, 0.56, 0.34), (0.74, 0.69, 0.46),
               (0.72, 0.56, 0.40), (0.60, 0.50, 0.46), (0.92, 0.91, 0.89)]
DEPTH_RAMP = [(1.00, 0.95, 0.45), (0.99, 0.66, 0.20), (0.90, 0.33, 0.22),
              (0.72, 0.15, 0.48), (0.38, 0.12, 0.58), (0.10, 0.10, 0.36)]


def ramp(colours, t):
    t = max(0.0, min(1.0, t)) * (len(colours) - 1)
    i = min(int(t), len(colours) - 2)
    f = t - i
    a, b = colours[i], colours[i + 1]
    return tuple(int((a[k] + (b[k] - a[k]) * f) * 255) for k in range(3))


class Map:
    """Turns world metres into pixels of one map."""

    def __init__(self, d, ox, oy):
        self.half = d["world_m"] * 0.5
        self.px = d["px_m"]
        self.ox, self.oy = ox, oy

    def __call__(self, x, z):
        return (self.ox + (x + self.half) / self.px, self.oy + (z + self.half) / self.px)

    def m(self, metres):
        return metres / self.px


def circle(dr, p, r, fill=None, outline=None, width=1):
    dr.ellipse([p[0] - r, p[1] - r, p[0] + r, p[1] + r], fill=fill, outline=outline, width=width)


def triangle(dr, p, r, fill, outline=(0, 0, 0)):
    pts = [(p[0], p[1] - r), (p[0] - r * 0.9, p[1] + r * 0.6), (p[0] + r * 0.9, p[1] + r * 0.6)]
    dr.polygon(pts, fill=fill, outline=outline)


def diamond(dr, p, r, fill, outline=(0, 0, 0)):
    pts = [(p[0], p[1] - r), (p[0] + r, p[1]), (p[0], p[1] + r), (p[0] - r, p[1])]
    dr.polygon(pts, fill=fill, outline=outline)


def cross(dr, p, r, colour, width=2):
    dr.line([(p[0] - r, p[1] - r), (p[0] + r, p[1] + r)], fill=colour, width=width)
    dr.line([(p[0] - r, p[1] + r), (p[0] + r, p[1] - r)], fill=colour, width=width)


def star(dr, p, r, fill, outline=(255, 255, 255)):
    pts = []
    for k in range(10):
        a = -math.pi / 2 + k * math.pi / 5
        rr = r if k % 2 == 0 else r * 0.45
        pts.append((p[0] + rr * math.cos(a), p[1] + rr * math.sin(a)))
    dr.polygon(pts, fill=fill, outline=outline)


def dashed_circle(dr, p, r, colour, n=72):
    for k in range(0, n, 2):
        a0, a1 = 2 * math.pi * k / n, 2 * math.pi * (k + 1) / n
        dr.line([(p[0] + r * math.cos(a0), p[1] + r * math.sin(a0)),
                 (p[0] + r * math.cos(a1), p[1] + r * math.sin(a1))], fill=colour, width=2)


def draw_mouth(dr, M, m):
    p = M(m["pos"][0], m["pos"][2])
    fill = WET if m["wet"] else DRY
    if m["kind"] == "hillside":
        f = m["facing"]
        # The line shows the way into the hill.
        dr.line([p, (p[0] + f[0] * 12, p[1] + f[1] * 12)], fill=(0, 0, 0), width=3)
        circle(dr, p, 6, fill=fill, outline=HILL, width=3)
    else:
        circle(dr, p, 6, fill=fill, outline=SINK, width=3)
    if m["drop"]:
        cross(dr, p, 8, RED, 3)


def draw_fall(dr, M, f):
    t = M(f["top"][0], f["top"][2])
    b = M(f["bottom"][0], f["bottom"][2])
    dr.line([t, b], fill=RED, width=3)
    if f["feature"] == "tall":
        star(dr, t, 11, RED)
    elif f["feature"] == "wide":
        dx, dz = b[0] - t[0], b[1] - t[1]
        n = math.hypot(dx, dz) or 1.0
        w = M.m(f["width_m"]) * 0.5
        nx, nz = -dz / n * w, dx / n * w
        dr.line([(t[0] - nx, t[1] - nz), (t[0] + nx, t[1] + nz)], fill=RED, width=6)
        dr.line([(t[0] - nx, t[1] - nz), (t[0] + nx, t[1] + nz)], fill=(255, 255, 255), width=2)
    else:
        circle(dr, t, 3, fill=RED)


def draw_ground_symbols(dr, d, M):
    for x, z, _ in d["rock_props"]["large"]:
        p = M(x, z)
        dr.point(p, fill=ROCK)
        dr.point((p[0] + 1, p[1]), fill=ROCK)
    for kind, x, z in d["obstacles"]:
        p = M(x, z)
        c = OBST_ROCK if kind in ROCK_OBSTACLES else OBST
        dr.rectangle([p[0] - 2, p[1] - 2, p[0] + 2, p[1] + 2], fill=c, outline=(0, 0, 0))
    for x, z, _ in d["rapids"]:
        p = M(x, z)
        dr.rectangle([p[0] - 1, p[1] - 1, p[0] + 1, p[1] + 1], fill=RAPID)
    for b in d["bodies"]:
        if b["kind"] == "river":
            continue
        p = M(*b["deepest"])
        c = tuple(int(v * 255) for v in b["colour"])
        r = 5 if b["kind"] == "lake" else 3.5
        circle(dr, p, r, fill=c, outline=(0, 255, 255) if b["glow"] else (0, 0, 0), width=2)
    for x, z, _, _ in d["river_heads"]:
        triangle(dr, M(x, z), 6, HEAD)
    for f in d["falls"]:
        draw_fall(dr, M, f)
    for h in d["hooks"]:
        if h["kind"] == "Spring":
            diamond(dr, M(h["top"][0], h["top"][2]), 5, HOOK_SPRING)
        elif h["kind"] == "Sink":
            diamond(dr, M(h["top"][0], h["top"][2]), 5, HOOK_SINK, outline=(255, 255, 255))
    for m in d["mouths"]:
        draw_mouth(dr, M, m)
    draw_start(dr, d, M)


def draw_start(dr, d, M):
    c = M(0.0, 0.0)
    dashed_circle(dr, c, M.m(d["safe_radius_m"]), (255, 255, 255))
    if "reach_radius_m" in d:
        dashed_circle(dr, c, M.m(d["reach_radius_m"]), (120, 200, 255))
    if "smoke_front" in d:
        pts = [M(x, z) for x, z in d["smoke_front"]]
        dr.line(pts + pts[:1], fill=(240, 140, 30), width=3)
    s = M(*d["start"])
    dr.line([(s[0] - 10, s[1]), (s[0] + 10, s[1])], fill=(0, 0, 0), width=5)
    dr.line([(s[0], s[1] - 10), (s[0], s[1] + 10)], fill=(0, 0, 0), width=5)
    dr.line([(s[0] - 9, s[1]), (s[0] + 9, s[1])], fill=(255, 255, 255), width=2)
    dr.line([(s[0], s[1] - 9), (s[0], s[1] + 9)], fill=(255, 255, 255), width=2)


def draw_cave_symbols(dr, d, M, small):
    placed = []
    chambers = [c for s in d["cave_systems"] for c in s["chamber_list"]]
    for x, z, floor, r, below in sorted(chambers, key=lambda c: -c[3]):
        p = M(x, z)
        if M.m(r) < 6 or any(math.hypot(p[0] - q[0], p[1] - q[1]) < 34 for q in placed):
            continue
        placed.append(p)
        dr.text((p[0], p[1]), f"{below:.0f}", fill=(255, 255, 255), font=small, anchor="mm",
                stroke_width=2, stroke_fill=(0, 0, 0))
    for s in d["cave_systems"]:
        if s["cavern"]:
            x, z, _, r = s["cavern"]
            circle(dr, M(x, z), M.m(r), outline=(255, 255, 255), width=2)
        # The system number near its first chamber.
        if s["chamber_list"]:
            x, z, _, r, _ = s["chamber_list"][0]
            p = M(x, z)
            dr.text((p[0] - M.m(r) - 4, p[1] - M.m(r) - 4), f"S{s['index']}", fill=(255, 255, 0),
                    font=small, anchor="rb", stroke_width=2, stroke_fill=(0, 0, 0))
    for h in d["hooks"]:
        if h["kind"] in ("Ledge", "WallOutlet"):
            diamond(dr, M(h["top"][0], h["top"][2]), 4, HOOK_INSIDE)
        elif h["kind"] == "Spring":
            diamond(dr, M(h["top"][0], h["top"][2]), 5, HOOK_SPRING)
        elif h["kind"] == "Sink":
            diamond(dr, M(h["top"][0], h["top"][2]), 5, HOOK_SINK, outline=(255, 255, 255))
    for m in d["mouths"]:
        draw_mouth(dr, M, m)
    draw_start(dr, d, M)


def scale_bar(dr, M, x, y, metres, f):
    w = M.m(metres)
    dr.rectangle([x, y, x + w, y + 8], fill=(255, 255, 255), outline=(0, 0, 0))
    dr.rectangle([x, y, x + w / 2, y + 8], fill=(0, 0, 0))
    dr.text((x + w + 8, y + 4), f"{metres} m", fill=(255, 255, 255), font=f, anchor="lm",
            stroke_width=2, stroke_fill=(0, 0, 0))


def colour_bar(dr, x, y, w, h, colours, lo, hi, label, f):
    for k in range(w):
        dr.line([(x + k, y), (x + k, y + h)], fill=ramp(colours, k / (w - 1)))
    dr.rectangle([x, y, x + w, y + h], outline=(0, 0, 0))
    dr.text((x, y + h + 4), lo, fill=(230, 230, 230), font=f, anchor="lt")
    dr.text((x + w, y + h + 4), hi, fill=(230, 230, 230), font=f, anchor="rt")
    dr.text((x + w / 2, y - 4), label, fill=(230, 230, 230), font=f, anchor="mb")


def summary(d):
    """The numbers of one zone, for the header and summary.md."""
    bodies = d["bodies"]
    lakes = [b for b in bodies if b["kind"] == "lake"]
    ponds = [b for b in bodies if b["kind"] == "pond"]
    rivers = [b for b in bodies if b["kind"] == "river"]
    looks = sorted({b["look"] for b in bodies})
    falls = d["falls"]
    tall = [f for f in falls if f["feature"] == "tall"]
    wide = [f for f in falls if f["feature"] == "wide"]
    mouths = d["mouths"]
    wet = sum(1 for m in mouths if m["wet"])
    hill = sum(1 for m in mouths if m["kind"] == "hillside")
    sink = sum(1 for m in mouths if m["kind"] == "sinkhole")
    drops = sum(1 for m in mouths if m["drop"])
    g = d["ground"]
    hooks = {}
    for h in d["hooks"]:
        hooks[h["kind"]] = hooks.get(h["kind"], 0) + 1
    rocks = {}
    for s in d["cave_systems"]:
        for k, v in s["rocks"].items():
            rocks[k] = rocks.get(k, 0) + v
    return {
        "seed": d["seed"],
        "relief": g["high_m"] - g["low_m"],
        "low": g["low_m"],
        "high": g["high_m"],
        "walk": g["walk_pct"],
        "climb": g["climb_pct"],
        "lakes": len(lakes),
        "ponds": len(ponds),
        "rivers": len(rivers),
        "lake_area": sum(b["area_m2"] for b in lakes),
        "biggest_lake": max((b["area_m2"] for b in lakes), default=0),
        "river_km": d["river_length_m"] / 1000,
        "heads": len(d["river_heads"]),
        "rapids": len(d["rapids"]),
        "falls": len(falls),
        "tall": f"{tall[0]['height_m']:.0f} m" if tall else "none",
        "wide": f"{wide[0]['width_m']:.0f} m wide" if wide else "none",
        "glow": sum(1 for b in bodies if b["glow"]),
        "looks": looks,
        "systems": len(d["cave_systems"]),
        "chambers": d["chambers_total"],
        "caverns": d["caverns"],
        "mouths": len(mouths),
        "hill": hill,
        "sink": sink,
        "drops": drops,
        "wet": wet,
        "dry": len(mouths) - wet,
        "cave_pct": d["cave_footprint"]["pct"],
        "hooks": hooks,
        "cave_rocks": rocks,
        "obstacles": len(d["obstacles"]),
        "rock_props": d["rock_props"]["count"],
        "large_rocks": d["rock_props"]["large_count"],
        "dials": d["dials"],
        "heroes": d["heroes"],
    }


def legend(dr, x, y, f, fb):
    """The legend of the symbols, in three columns."""
    items_a = [
        ("tri", HEAD, "River head (where a river starts)"),
        ("dot", RED, "Waterfall (line: lip to pool)"),
        ("star", RED, "Tall fall of the zone"),
        ("bar", RED, "Wide fall of the zone (bar = its width)"),
        ("sq1", RAPID, "Rapid"),
        ("look", (160, 110, 60), "Lake or pond look colour (cyan ring: glows)"),
    ]
    items_b = [
        ("hill", DRY, "Hillside mouth, dry (line points into the hill)"),
        ("hill", WET, "Hillside mouth with water at it"),
        ("sinkm", DRY, "Sinkhole mouth"),
        ("drop", DRY, "Drop hole (red cross)"),
        ("dia", HOOK_SPRING, "Spring place (cave can let water out)"),
        ("diak", HOOK_SINK, "Sink place (water could fall in)"),
    ]
    items_c = [
        ("diaw", HOOK_INSIDE, "Ledge or wall outlet in a cave (depth map)"),
        ("sq", OBST_ROCK, "Rock obstacle (teeth, falling, rolling, stepping)"),
        ("sq", OBST, "Other obstacle"),
        ("pt", ROCK, "Large rock prop (2.5 m or more)"),
        ("start", None, "Start point; white ring: mouths stay in; blue ring: caves stay in"),
        ("pt", (240, 140, 30), "Orange line: smoke front at the start"),
        ("tint", None, "Purple tint: cave under the ground; black: hole"),
    ]
    for col, items in enumerate([items_a, items_b, items_c]):
        cx = x + col * 640
        for k, (kind, c, text) in enumerate(items):
            p = (cx + 12, y + 14 + k * 26)
            if kind == "tri":
                triangle(dr, p, 7, c)
            elif kind == "dot":
                dr.line([(p[0], p[1]), (p[0] + 10, p[1] + 8)], fill=c, width=3)
                circle(dr, p, 3, fill=c)
            elif kind == "star":
                star(dr, p, 10, c)
            elif kind == "bar":
                dr.line([(p[0] - 10, p[1]), (p[0] + 10, p[1])], fill=c, width=6)
                dr.line([(p[0] - 10, p[1]), (p[0] + 10, p[1])], fill=(255, 255, 255), width=2)
            elif kind == "sq1":
                dr.rectangle([p[0] - 2, p[1] - 2, p[0] + 2, p[1] + 2], fill=c)
            elif kind == "look":
                circle(dr, p, 6, fill=c, outline=(0, 0, 0), width=2)
            elif kind == "hill":
                dr.line([p, (p[0] + 12, p[1])], fill=(0, 0, 0), width=3)
                circle(dr, p, 6, fill=c, outline=HILL, width=3)
            elif kind == "sinkm":
                circle(dr, p, 6, fill=c, outline=SINK, width=3)
            elif kind == "drop":
                circle(dr, p, 6, fill=c, outline=SINK, width=3)
                cross(dr, p, 8, RED, 3)
            elif kind == "dia":
                diamond(dr, p, 6, c)
            elif kind == "diak":
                diamond(dr, p, 6, c, outline=(255, 255, 255))
            elif kind == "diaw":
                diamond(dr, p, 5, c)
            elif kind == "sq":
                dr.rectangle([p[0] - 3, p[1] - 3, p[0] + 3, p[1] + 3], fill=c, outline=(0, 0, 0))
            elif kind == "pt":
                circle(dr, p, 2, fill=c)
            elif kind == "start":
                dr.line([(p[0] - 9, p[1]), (p[0] + 9, p[1])], fill=(255, 255, 255), width=3)
                dr.line([(p[0], p[1] - 9), (p[0], p[1] + 9)], fill=(255, 255, 255), width=3)
            elif kind == "tint":
                dr.rectangle([p[0] - 8, p[1] - 6, p[0] + 1, p[1] + 6], fill=(170, 90, 160))
                dr.rectangle([p[0] + 1, p[1] - 6, p[0] + 9, p[1] + 6], fill=(10, 5, 10))
            dr.text((p[0] + 26, p[1]), text, fill=(230, 230, 230), font=f, anchor="lm")


def wrap(dr, text, f, width):
    """Splits a text into lines that fit the width."""
    lines, line = [], ""
    for word in text.split(" "):
        test = f"{line} {word}" if line else word
        if dr.textlength(test, font=f) > width and line:
            lines.append(line)
            line = word
        else:
            line = test
    if line:
        lines.append(line)
    return lines


def make_sheet(path, d):
    seed = d["seed"]
    base = Image.open(path / f"seed_{seed}_map_base.png").convert("RGB")
    depth = Image.open(path / f"seed_{seed}_cave_depth_base.png").convert("RGB")
    n = base.width
    head, foot, gap = 230, 250, 16
    W = n * 2 + gap * 3
    H = head + n + foot
    img = Image.new("RGB", (W, H), (28, 28, 32))
    img.paste(base, (gap, head))
    img.paste(depth, (gap * 2 + n, head))
    dr = ImageDraw.Draw(img)
    big, f, small, fb = font(40, True), font(19), font(15), font(19, True)
    s = summary(d)
    dr.text((gap, 18), f"Seed {seed}", fill=(255, 255, 255), font=big)
    line1 = (f"Ground {s['low']:.0f} to {s['high']:.0f} m (relief {s['relief']:.0f} m), "
             f"walkable {s['walk']:.0f}%, steeper than 50° {s['climb']:.0f}%.   "
             f"Water: {s['lakes']} lakes, {s['ponds']} ponds, {s['rivers']} river systems "
             f"({s['river_km']:.1f} km, {s['heads']} heads), {s['falls']} falls "
             f"(tall: {s['tall']}; wide: {s['wide']}), {s['rapids']} rapids, {s['glow']} glowing bodies.")
    hooks = ", ".join(f"{v} {k.lower()}" for k, v in sorted(s["hooks"].items()))
    line2 = (f"Caves: {s['systems']} systems, {s['chambers']} chambers, {s['caverns']} caverns, "
             f"{s['mouths']} mouths ({s['hill']} hillside, {s['sink']} sinkhole, {s['drops']} drop holes; "
             f"{s['wet']} with water, {s['dry']} dry), under {s['cave_pct']:.1f}% of the zone. "
             f"Water places: {hooks or 'none'}.")
    rocks = ", ".join(f"{v} {k}" for k, v in sorted(s["cave_rocks"].items()) if v)
    dials = ", ".join(f"{k} {v:+.2f}" for k, v in s["dials"].items())
    line3 = (f"Cave rock forms: {rocks or 'none'}.   Surface: {s['rock_props']} rock props "
             f"({s['large_rocks']} large), {s['obstacles']} obstacles.   "
             f"Looks: {', '.join(s['looks'])}.")
    line4 = (f"Recipe dials this seed would get (not active yet, all knob tables are empty): {dials}; "
             f"heroes {', '.join(s['heroes'])}.")
    yy = 12
    for k, t in enumerate([line1, line2, line3, line4]):
        ff = small if k == 3 else f
        for part in wrap(dr, t, ff, W - gap - 200 - gap):
            dr.text((gap + 200, yy), part, fill=(225, 225, 225), font=ff)
            yy += 24
    # Titles on the maps.
    for k, t in enumerate(["Ground, water and surface (contours "
                           f"{d['contours_m'][0]:.0f} m, thick {d['contours_m'][1]:.0f} m)",
                           "Caves: depth of the cave roof below the ground (numbers: chamber floor "
                           "depth in m)"]):
        x = gap + k * (n + gap) + 10
        dr.text((x, head + 10), t, fill=(255, 255, 255), font=fb, stroke_width=3, stroke_fill=(0, 0, 0))
    draw_ground_symbols(dr, d, Map(d, gap, head))
    draw_cave_symbols(dr, d, Map(d, gap * 2 + n, head), small)
    for k in range(2):
        scale_bar(dr, Map(d, 0, 0), gap + k * (n + gap) + 20, head + n - 30, 500, f)
        dr.text((gap + k * (n + gap) + n - 20, head + n - 30), "+X right, +Z down", fill=(255, 255, 255),
                font=small, anchor="rm", stroke_width=2, stroke_fill=(0, 0, 0))
    y = head + n + 18
    colour_bar(dr, gap + 30, y + 22, 300, 16, HEIGHT_RAMP, f"{s['low']:.0f} m", f"{s['high']:.0f} m",
               "Ground height", small)
    colour_bar(dr, gap * 2 + n + 30, y + 22, 300, 16, DEPTH_RAMP, "0 m", f"{d['depth_max_m']:.0f}+ m",
               "Cave roof below the ground", small)
    water = [((34, 92, 199), "Lake"), ((97, 168, 240), "Pond"), ((41, 133, 230), "River")]
    for k, (c, t) in enumerate(water):
        x = gap + 400 + k * 110
        dr.rectangle([x, y + 22, x + 22, y + 38], fill=c, outline=(0, 0, 0))
        dr.text((x + 28, y + 30), t, fill=(230, 230, 230), font=small, anchor="lm")
    legend(dr, gap + 10, y + 70, small, fb)
    out = path / f"seed_{seed}_world_map.png"
    img.save(out, optimize=True)
    return out, s


def contact_sheet(path, datas):
    tile = 512
    cols = 4 if len(datas) > 6 else 3
    rows = math.ceil(len(datas) / cols)
    label = 64
    W, H = cols * (tile + 12) + 12, rows * (tile + label + 12) + 70
    img = Image.new("RGB", (W, H), (28, 28, 32))
    dr = ImageDraw.Draw(img)
    f, fb, big = font(15), font(20, True), font(28, True)
    dr.text((12, 18), "Broken Friends world maps: ground, water, falls, mouths (cave tint purple)",
            fill=(255, 255, 255), font=big)
    for k, d in enumerate(datas):
        s = summary(d)
        x = 12 + (k % cols) * (tile + 12)
        y = 70 + (k // cols) * (tile + label + 12)
        base = Image.open(path / f"seed_{d['seed']}_map_base.png").convert("RGB")
        layer = Image.new("RGB", base.size)
        layer.paste(base)
        ld = ImageDraw.Draw(layer)
        M = Map(d, 0, 0)
        for fall in d["falls"]:
            draw_fall(ld, M, fall)
        for x0, z0, _, _ in d["river_heads"]:
            triangle(ld, M(x0, z0), 7, HEAD)
        for m in d["mouths"]:
            draw_mouth(ld, M, m)
        draw_start(ld, d, M)
        img.paste(layer.resize((tile, tile), Image.LANCZOS), (x, y))
        dr.text((x, y + tile + 4), f"Seed {d['seed']}", fill=(255, 255, 255), font=fb)
        dr.text((x + dr.textlength(f"Seed {d['seed']}", font=fb) + 10, y + tile + 7),
                f"relief {s['relief']:.0f} m, walk {s['walk']:.0f}%, {s['lakes']}L {s['ponds']}P "
                f"{s['rivers']}R, {s['falls']} falls", fill=(220, 220, 220), font=f)
        dr.text((x, y + tile + 30),
                f"caves {s['systems']} sys / {s['chambers']} ch / {s['mouths']} mouths ({s['wet']} wet), "
                f"tall {s['tall']}, wide {s['wide']}", fill=(220, 220, 220), font=f)
    out = path / "contact_sheet.png"
    img.save(out, optimize=True)
    return out


def main():
    path = Path(sys.argv[1] if len(sys.argv) > 1 else "world-maps")
    datas = []
    for p in sorted(path.glob("seed_*_features.json"), key=lambda p: int(p.name.split("_")[1])):
        datas.append(json.loads(p.read_text()))
    if not datas:
        sys.exit(f"no seed_*_features.json in {path}")
    rows = []
    for d in datas:
        out, s = make_sheet(path, d)
        print(f"wrote {out}")
        rows.append(s)
    print(f"wrote {contact_sheet(path, datas)}")
    lines = ["| Seed | Relief m | Walk % | Lakes | Ponds | Rivers | River km | Heads | Falls | Tall | Wide | "
             "Glow | Systems | Chambers | Caverns | Mouths | Wet | Drop | Spring places | Cave % | "
             "Obstacles | Large rocks | Heroes |",
             "|" + "---|" * 23]
    for s in rows:
        lines.append(
            f"| {s['seed']} | {s['relief']:.0f} | {s['walk']:.0f} | {s['lakes']} | {s['ponds']} | {s['rivers']} | "
            f"{s['river_km']:.1f} | {s['heads']} | {s['falls']} | {s['tall']} | {s['wide']} | {s['glow']} | "
            f"{s['systems']} | {s['chambers']} | {s['caverns']} | {s['mouths']} | {s['wet']} | {s['drops']} | "
            f"{s['hooks'].get('Spring', 0)} | {s['cave_pct']:.1f} | {s['obstacles']} | {s['large_rocks']} | "
            f"{', '.join(s['heroes'])} |")
    (path / "summary.md").write_text("\n".join(lines) + "\n")
    print(f"wrote {path / 'summary.md'}")


if __name__ == "__main__":
    main()

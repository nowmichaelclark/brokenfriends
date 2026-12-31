#!/usr/bin/env python3
"""Reads the trace of the bear course (tools/bear-course.sh) and scores it.

  tools/bear_course_table.py DIR [--compare OLD_DIR] [--out FILE.md] [--case NAME]

DIR has trace.tsv, or one folder with a trace.tsv for each part of a run.
It writes a Markdown report: a table of the cases, the worst moments, and
the answer time of each change of the input. With --compare, each number of
the table also shows the number of the old run. --case prints each step of
one case.

The measures (60 steps each second, the bear is 40 cm tall):
- pop: the largest sudden change in the path of a paw, a sole, the nose or
  the top of the body against the feet of the bear, in cm in one step (the
  second difference). A smooth move has less than about 1 cm.
- turn: the largest turn of one part in one step, in degrees.
- jolt: the largest change of the speed of the bear in one step, in m/s.
- slide: how far the soles (or the paws of a bear that crawls) slide while
  they touch the ground, in % of the way of the bear.
- stand: the slide of the soles of a bear that stands, in cm.
- in: how deep a paw or a sole goes into a surface, in cm (the deepest).
- stiff: the part of the moving time in which no limb moves against the
  body, in %.
- lost: the time without control (a tumble, a pull onto a ledge), in s.
- stop: the time that the player pushes the stick and the bear does not
  move, in s (not in a tumble).
"""

import argparse
import json
import pathlib
import sys

import numpy as np

PARTS = ["body", "head", "left ear", "right ear", "left arm", "right arm", "left leg", "right leg"]
LIMB = [4, 5, 6, 7]
HZ = 60.0
# A value over its limit is a fault that a viewer can see.
LIMITS = {"pop": 1.5, "turn": 16.0, "jolt": 1.2}
TOUCH_M = 0.005
# In a tumble the parts hit things, so only a large snap counts.
TUMBLE_FACTOR = 5.0


def quat_mul(a, b):
    ax, ay, az, aw = np.moveaxis(a, -1, 0)
    bx, by, bz, bw = np.moveaxis(b, -1, 0)
    return np.stack(
        [
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ],
        -1,
    )


def turn_vector(a, b):
    """The turn from a to b as a vector in the world, in degrees."""
    d = quat_mul(b, a * np.array([-1, -1, -1, 1]))
    d = np.where(d[..., 3:4] < 0, -d, d)
    s = np.linalg.norm(d[..., :3], axis=-1, keepdims=True)
    angle = 2 * np.arctan2(s, d[..., 3:4])
    return np.degrees(np.where(s > 1e-9, d[..., :3] / np.maximum(s, 1e-9) * angle, 0))


def rotate(q, v):
    u, w = q[..., :3], q[..., 3:4]
    return v + 2 * np.cross(u, np.cross(u, v) + w * v)


class Case:
    def __init__(self, head):
        self.name, self.place, self.seed, self.lost = head[1:5]
        self.start = np.array([float(x) for x in head[5:8]])
        self.way = np.array([float(x) for x in head[8:10]])
        self.steps, self.events, self.states, rows = [], [], [], []
        self.rows = rows

    def key(self):
        return self.name if self.seed == "1" or "Stage" in self.place else f"{self.name}@{self.seed}"

    def close(self):
        r = np.array(self.rows, dtype=float)
        self.n = len(r)
        self.tick = r[:, 0].astype(int)
        self.floor, self.swim, self.dive = r[:, 1] > 0, r[:, 2] > 0, r[:, 3] > 0
        self.pos, self.vel = r[:, 4:7], r[:, 7:10]
        self.yaw, self.stamina = r[:, 10], r[:, 11]
        self.stick, self.jog = r[:, 12:14], r[:, 14] > 0
        self.cam = r[:, 17:20]
        p = r[:, 20 : 20 + 72].reshape(self.n, 8, 9)
        self.on = p[:, :, 0] > 0
        self.at, self.q, self.high = p[:, :, 1:4], p[:, :, 4:8], p[:, :, 8]
        tips = r[:, 92 : 92 + 20].reshape(self.n, 4, 5)
        self.tip, self.room, self.slid = tips[:, :, :3], tips[:, :, 3], tips[:, :, 4]
        self.state = np.array(self.states)
        self.measure()

    def measure(self):
        n = self.n
        zero = lambda *s: np.zeros((n, *s))
        # The markers: the 4 tips, the nose, the top of the body.
        nose = self.at[:, 1] + rotate(self.q[:, 1], np.tile([0, 0.03, 0.09], (n, 1)))
        top = self.at[:, 0] + rotate(self.q[:, 0], np.tile([0, 0.12, 0], (n, 1)))
        self.markers = np.concatenate([self.tip, nose[:, None], top[:, None]], 1)
        have = np.concatenate([self.on[:, LIMB], self.on[:, 1:2], self.on[:, :1]], 1)
        # Against a smooth path of the bear: the node of the bear can jump
        # when a tumble starts or ends, and nobody sees that node.
        rel = self.markers - self.at[:, :1]
        self.pop = zero(6)
        d2 = np.linalg.norm(rel[2:] - 2 * rel[1:-1] + rel[:-2], axis=-1) * 100
        self.pop[2:] = np.where(have[2:] & have[1:-1] & have[:-2], d2, 0)
        self.turns = zero(8)
        w = zero(8, 3)
        w[1:] = turn_vector(self.q[:-1], self.q[1:])
        both = self.on.copy()
        both[1:] &= self.on[:-1]
        both[0] = False
        self.turns = np.where(both, np.linalg.norm(w, axis=-1), 0)
        # The turn of each limb against the body.
        inner = w - w[:, :1]
        self.inner = np.where(both, np.linalg.norm(inner, axis=-1), 0)
        # The speed of the body that the eye sees.
        v = zero(3)
        v[1:] = (self.at[1:, 0] - self.at[:-1, 0]) * HZ
        v[0] = v[1] if n > 1 else 0
        self.seen = v
        feet = zero(3)
        feet[1:] = (self.pos[1:] - self.pos[:-1]) * HZ
        self.move = feet
        self.speed = np.linalg.norm(feet[:, [0, 2]], axis=1)
        self.jolt = zero()
        self.jolt[2:] = np.linalg.norm(v[2:] - v[1:-1], axis=1)
        self.free = ~np.isin(self.state, ["tumble", "mantle"])
        grounded = np.isin(self.state, ["idle", "walk", "jog"]) & self.floor
        self.grounded = grounded
        legs = [i for i in (2, 3) if self.on[:, LIMB[i]].any()] or [0, 1]
        # A sole touches the ground in this step and in the last one. A foot
        # that skims the ground for one step of its swing does not count.
        low = (self.room[:, legs] < TOUCH_M) & (self.room[:, legs] > -0.05)
        touch = low & grounded[:, None]
        touch[1:] &= low[:-1]
        self.touch = touch
        slid = np.where(touch, self.slid[:, legs], 0)
        slid[slid > 0.2] = 0
        moving = grounded & (self.speed > 0.15)
        way = self.speed[moving].sum() / HZ
        # The way that a sliding sole makes, against the way of the bear.
        share = touch[moving].any(1)
        self.slide = 100 * (slid[moving].max(1)[share].sum() / max(self.speed[moving][share].sum() / HZ, 1e-6)) if way > 0.3 and share.any() else 0.0
        still = grounded & (self.speed <= 0.15) & (np.hypot(*self.stick.T) < 0.1)
        self.stand = 100 * slid[still].sum()
        # Both soles in the air in a walk or while it stands.
        both_up = grounded & ~self.jog & (self.room[:, legs] > 0.015).all(1)
        self.hover = 100 * both_up.sum() / max((grounded & ~self.jog).sum(), 1)
        inside = np.where(self.on[:, LIMB] & (self.room < 5), -self.room, 0)
        inside[~self.free] = 0
        self.inside = inside * 100
        # No limb moves against the body while the bear moves.
        active = np.linalg.norm(self.seen, axis=1) > 0.4
        limbs = [k for k in LIMB if self.on[:, k].any()] or [1]
        quiet = np.convolve(self.inner[:, limbs].max(1), np.ones(5) / 5, "same") < 0.35
        self.frozen = active & quiet & self.free
        self.stiff = 100 * self.frozen.sum() / max(active.sum(), 1)
        self.lost_s = (~self.free).sum() / HZ
        push = np.hypot(*self.stick.T) > 0.4
        slow = np.linalg.norm(feet, axis=1) < 0.08
        self.stuck = push & slow & self.free
        self.stop_s = self.stuck.sum() / HZ

    def table(self):
        return {
            "pop": self.pop.max(),
            "turn": self.turns.max(),
            "jolt": self.jolt.max(),
            "slide": self.slide,
            "stand": self.stand,
            "in": max(self.inside.max(), 0),
            "stiff": self.stiff,
            "lost": self.lost_s,
            "stop": self.stop_s,
        }

    def change_at(self, i):
        """What the bear changes from and to around a step."""
        a, b = self.state[max(i - 3, 0)], self.state[min(i + 3, self.n - 1)]
        return a if a == b else f"{a} to {b}"

    def step_at(self, i):
        now = [s for s in self.steps if s[0] <= i]
        return now[-1] if now else self.steps[0]

    def steady(self):
        """The steps of an even gait: after the start, before the stop."""
        t0, t1 = self.steps[1][0] + 40, self.steps[2][0]
        return slice(t0, t1)

    def moments(self, usual):
        """The peaks over a limit, one for each half second. `usual` has the
        largest value of each kind in an even walk and an even jog: the gait
        itself is not a snap."""
        out = []
        gait = np.array(["jog" if s == "jog" else "walk" if s in ("walk", "idle") else "" for s in self.state])
        tumble = self.state == "tumble"
        tumble[1:] &= self.state[:-1] == "tumble"
        names = ["left paw", "right paw", "left sole", "right sole", "nose", "top of the body"]
        for kind, rows, labels in [
            ("pop", self.pop, names),
            ("turn", self.turns, PARTS),
            ("jolt", self.jolt[:, None], ["the bear"]),
        ]:
            limit = np.full(self.n, LIMITS[kind])
            for g in ("walk", "jog"):
                limit[gait == g] = max(LIMITS[kind], 1.15 * usual.get((g, kind), 0))
            limit[tumble] *= TUMBLE_FACTOR
            best = rows.max(1) / limit
            while True:
                i = int(best.argmax())
                if best[i] <= 1:
                    break
                out.append(
                    dict(case=self.key(), tick=i, kind=kind, value=float(rows[i].max()),
                         over=float(best[i]), part=labels[int(rows[i].argmax())],
                         change=self.change_at(i)))
                best[max(i - 15, 0) : i + 16] = 0
        return out

    def answers(self):
        """For each labeled change of the input: the time to a visible
        answer, the speed before, the least speed and the speed after."""
        out = []
        for k, (t, _, label, *_rest) in enumerate(self.steps):
            if label == "-" or t < 4 or t + 3 >= self.n:
                continue
            end = self.n
            v0 = self.seen[max(t - 6, 1) : t].mean(0)
            still = np.linalg.norm(v0) < 0.08
            up = rotate(self.q[:, 0], np.tile([0.0, 1, 0], (self.n, 1)))
            face = rotate(self.q[:, 0], np.tile([0.0, 0, 1], (self.n, 1)))
            up0 = up[max(t - 24, 0) : t].mean(0)
            up0 /= np.linalg.norm(up0)
            wobble = np.degrees(np.arccos(np.clip(up[max(t - 24, 0) : t] @ up0, -1, 1))).max()
            answer = None
            for i in range(t, min(t + 60, end)):
                dv = np.linalg.norm(self.seen[i] - v0)
                lean = np.degrees(np.arccos(np.clip(up[i] @ up0, -1, 1)))
                spin = np.degrees(np.arccos(np.clip(face[i] @ face[t - 1], -1, 1)))
                moved = np.linalg.norm((self.markers[i] - self.markers[t - 1]), axis=1).max() if still else 0
                if dv > max(0.25, 0.12 * np.linalg.norm(v0)) or lean > wobble + 3 or spin > wobble + 6 or moved > 0.006:
                    answer = i - t + 1
                    break
            flat = lambda a, b: float(self.speed[max(a, 1) : max(b, 2)].mean()) if b > a else 0.0
            out.append(
                dict(case=self.key(), tick=t, label=label,
                     ms=None if answer is None else 1000 * answer / HZ,
                     before=flat(t - 6, t), least=float(self.speed[t : min(t + 45, end)].min()),
                     after=flat(min(t + 40, end - 6), min(t + 46, end))))
        return out


def gait_row(c, s):
    down = c.room[s][:, 2:] < TOUCH_M
    steps = (down[1:] & ~down[:-1]).sum() / (len(down) / HZ)
    up = rotate(c.q[s][:, 0], np.tile([0.0, 1, 0], (len(down), 1)))
    way = np.array([c.way[0], 0, c.way[1]])
    lean = np.degrees(np.arctan2(up @ way, up[:, 1])).mean()
    bob = 100 * np.ptp(c.at[s][:, 0, 1] - c.pos[s][:, 1])
    return (f"| {c.name} | {c.speed[s].mean():.1f} | {steps:.1f} | {100 * (~down).all(1).mean():.0f} | "
            f"{c.turns[s][:, 6:].max():.0f} | {c.turns[s][:, 4:6].max():.0f} | {bob:.1f} | {lean:.0f} | {c.slide:.0f} |")


def read(folder):
    folder = pathlib.Path(folder)
    files = [folder / "trace.tsv"] if (folder / "trace.tsv").exists() else sorted(folder.glob("*/trace.tsv"))
    if not files:
        sys.exit(f"no trace.tsv in {folder}")
    cases, build = [], "?"
    for file in files:
        cur = None
        for line in file.read_text().splitlines():
            f = line.split("\t")
            if f[0] == "case":
                if cur:
                    cases.append(cur)
                cur = Case(f)
            elif f[0] == "build":
                build = f[1]
            elif f[0] == "step":
                cur.steps.append((int(f[1]), int(f[2]), f[3], f[4], f[5], f[6] if len(f) > 6 else ""))
            elif f[0] == "event":
                if not f[2].startswith("obstacle"):
                    cur.events.append((int(f[1]), f[2]))
            elif f[0] == "t" and cur is not None:
                cur.states.append(f[2])
                cur.rows.append([f[1], *f[3:]])
        if cur:
            cases.append(cur)
    cases = [c for c in cases if len(c.rows) > 5]
    for c in cases:
        c.close()
    return cases, build


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dir")
    ap.add_argument("--compare")
    ap.add_argument("--out")
    ap.add_argument("--case")
    ap.add_argument("--worst", type=int, default=40)
    a = ap.parse_args()
    cases, build = read(a.dir)
    if a.case:
        for c in cases:
            if c.key() != a.case:
                continue
            print("tick state speed vy pop(part) turn(part) jolt rooms(cm) slid(cm) limb-turn")
            for i in range(c.n):
                e = " ".join(x[1] for x in c.events if x[0] == i)
                s = " ".join(f"<{x[4]} {x[5]} {x[2]}>" for x in c.steps if x[0] == i)
                print(f"{i:4} {c.state[i]:7} {c.speed[i]:5.2f} {c.move[i,1]:6.2f}  {c.pop[i].max():5.2f}({c.pop[i].argmax()}) "
                      f"{c.turns[i].max():5.1f}({c.turns[i].argmax()}) {c.jolt[i]:5.2f}  "
                      + "/".join(f"{x*100:.1f}" if x < 5 else "-" for x in c.room[i]) + "  "
                      + "/".join(f"{x*100:.1f}" for x in c.slid[i]) + f"  {c.inner[i][LIMB].max():.1f} {s} {e}")
        return
    old = {}
    if a.compare:
        old = {c.key(): c.table() for c in read(a.compare)[0]}
    out = [f"# Bear course: build {build}", ""]
    cols = ["pop", "turn", "jolt", "slide", "stand", "in", "stiff", "lost", "stop"]
    units = ["pop cm", "turn °", "jolt m/s", "slide %", "stand cm", "in cm", "stiff %", "lost s", "stop s"]
    out += ["| Case | " + " | ".join(units) + " |", "|---" * (len(cols) + 1) + "|"]
    tables = {}
    for c in cases:
        t = tables[c.key()] = {k: round(float(v), 2) for k, v in c.table().items()}
        cells = []
        for k in cols:
            text = f"{t[k]:.1f}"
            if c.key() in old:
                text += f" ({old[c.key()][k]:.1f})"
            cells.append(text)
        out.append(f"| {c.key()} | " + " | ".join(cells) + " |")
    if old:
        out += ["", "In brackets: the old run. Mean over the cases of both runs:", ""]
        both = [k for k in tables if k in old]
        for k in cols:
            now, then = (np.mean([d[c][k] for c in both]) for d in (tables, old))
            out.append(f"- {k}: {now:.2f} (was {then:.2f})")
    usual, gaits = {}, []
    for c in cases:
        if c.name in ("walk", "jog") and len(c.steps) > 2:
            s = c.steady()
            for kind, rows in (("pop", c.pop), ("turn", c.turns), ("jolt", c.jolt)):
                usual[(c.name, kind)] = float(rows[s].max())
            gaits.append(gait_row(c, s))
    if gaits:
        out += ["", "## The even gaits", "",
                "| Gait | Speed m/s | Steps each s | Both soles up % | Leg turn ° | Arm turn ° | Body up and down cm | Lean ° | Slide % |",
                "|---|---|---|---|---|---|---|---|---|", *gaits]
    moments = sorted((m for c in cases for m in c.moments(usual)), key=lambda m: -m["over"])
    out += ["", f"## The largest snaps ({len(moments)} over the limits)", "",
            "| Case | At s | What | Value | Part | Change |", "|---|---|---|---|---|---|"]
    unit = {"pop": "cm", "turn": "°", "jolt": "m/s"}
    for m in moments[: a.worst]:
        out.append(f"| {m['case']} | {m['tick']/HZ:.2f} | {m['kind']} | {m['value']:.1f} {unit[m['kind']]} | {m['part']} | {m['change']} |")
    answers = [r for c in cases for r in c.answers()]
    out += ["", "## Each change of the input", "",
            "The time to a visible answer, and the speed over the ground before, the least in the next 0.75 s, and 0.7 s after.", "",
            "| Case | At s | Change | Answer ms | Before | Least | After |", "|---|---|---|---|---|---|---|"]
    for r in answers:
        ms = "none" if r["ms"] is None else f"{r['ms']:.0f}"
        out.append(f"| {r['case']} | {r['tick']/HZ:.2f} | {r['label']} | {ms} | {r['before']:.1f} | {r['least']:.1f} | {r['after']:.1f} |")
    text = "\n".join(out) + "\n"
    if a.out:
        pathlib.Path(a.out).write_text(text)
        data = dict(build=build, cases=tables, moments=moments, answers=answers)
        pathlib.Path(a.out).with_suffix(".json").write_text(json.dumps(data, indent=1))
        print(a.out)
    else:
        print(text)


if __name__ == "__main__":
    main()

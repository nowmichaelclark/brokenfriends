//! The deep part of a large cave: it goes on down from the lowest rooms of its
//! kind, to 80 to 250 m under its mouths, in levels. Between two levels lies a
//! **climax**: a place to remember, much larger than the ways to it, and each
//! of another form. A last way can break into a cave of another kind that is
//! near: a window high in the wall of its hall.

use super::super::build::Rng;
use super::super::NodeKind;
use super::dig::{dir, flat, go, heading, up, Dig, Sect, Step, V3};
use super::flow::meander;
use super::Size;
use crate::detmath::sin_cos;
use crate::geology::Rock;
use std::f32::consts::{PI, TAU};

/// A room of a finished cave that a way of another cave can break into.
#[derive(Clone, Copy, Debug)]
pub(super) struct Room {
    pub floor: V3,
    pub half: f32,
    pub high: f32,
    pub kind: super::CaveKind,
}

/// The farthest room that a way goes to, in metres on the plan, and the
/// steepest way there.
const JOIN_MOST_M: f32 = 210.0;
const JOIN_SLOPE: f32 = 0.75;
/// Ways shorter than this do not count as a level.
const LEAST_STEPS: usize = 3;

/// The section of a deep way in this rock.
pub(super) fn way_of(d: &Dig, r: &mut Rng, at: V3) -> (Sect, f32) {
    let rock = if d.one_rock {
        d.rock
    } else {
        d.on.geology.rock_at(at[0], at[2])
    };
    // The section, and how much the way swings.
    match rock {
        Rock::Limestone if r.f() < 0.5 => (Sect::oval(r.range(2.6, 4.6), r.range(3.8, 6.4)), 0.9),
        Rock::Limestone => (
            Sect::slot(r.range(1.5, 2.3), r.range(10.0, 24.0)).prof([0.8, 1.0, 0.75, 1.5]),
            1.1,
        ),
        Rock::Marble => (
            Sect::slot(r.range(1.7, 2.8), r.range(9.0, 20.0)).prof([0.7, 1.0, 1.1, 0.5]),
            0.5,
        ),
        Rock::Gypsum => (
            Sect::slot(r.range(1.5, 2.2), r.range(4.0, 9.0)).round(0.3),
            0.3,
        ),
        Rock::Salt | Rock::Mudstone => (
            Sect::slot(r.range(1.5, 2.3), r.range(9.0, 20.0)).prof([1.2, 0.7, 1.2, 0.7]),
            1.4,
        ),
        Rock::Sandstone | Rock::Quartzite => (
            Sect::slot(r.range(4.0, 8.0), r.range(3.6, 5.6)).round(0.5),
            0.4,
        ),
        Rock::Granite => {
            let lean = dir(r.range(0.0, TAU)).map(|v| v * r.range(0.0, 0.3));
            (
                Sect::slot(r.range(1.6, 2.6), r.range(12.0, 28.0))
                    .prof([0.7, 1.0, 1.0, 0.7])
                    .round(0.3)
                    .lean(lean),
                0.15,
            )
        }
        Rock::Basalt => (
            Sect::slot(r.range(2.8, 5.0), r.range(5.0, 8.0))
                .prof([0.95, 1.0, 0.9, 0.55])
                .round(1.0),
            0.6,
        ),
        Rock::Ironstone => (Sect::oval(r.range(3.0, 5.5), r.range(3.4, 4.6)), 0.8),
        Rock::Ice => (
            Sect::slot(r.range(1.5, 2.4), r.range(9.0, 19.0)).prof([0.8, 1.2, 0.8, 0.4]),
            1.5,
        ),
    }
}

/// How far the middle of a hall is from the end of the way that comes in, so
/// that the way ends well inside its wall and the grain cannot close it.
fn past_wall(half: f32) -> f32 {
    (0.9 * half - 2.2).max(0.5 * half)
}

/// Where a deep part goes on: a node, the floor there and the heading.
type End = (usize, V3, f32);

/// A slab that sticks out of a wall at `q`, toward the heading `a`.
fn shelf(d: &mut Dig, q: V3, a: f32, long: f32, r: &mut Rng) {
    d.block(
        q,
        [long, long * 0.62, r.range(0.7, 1.2)],
        a,
        r.range(-0.08, 0.08),
    );
}

/// A round hall like a well: the way comes in as a window in its wall, with
/// ledges that wind down to the floor.
fn well(d: &mut Dig, r: &mut Rng, from: End, big: f32) -> Option<End> {
    let (node, at, way) = from;
    let half = r.range(8.0, 15.0) * big;
    let drop = r.range(28.0, 52.0) * big;
    let over = r.range(8.0, 24.0) * big;
    let c = go(at, way, past_wall(0.8 * half));
    let floor = up(c, -drop);
    let s = Sect::slot(half, drop + over)
        .prof([1.0, r.range(0.75, 1.1), 1.0, 0.3])
        .round(1.5);
    if !d.fits(floor, &s) {
        return None;
    }
    let room = d.room(floor, s.half, s.high);
    d.add(room, floor, floor, s);
    d.inside(node, room);
    // A second well beside it makes an arch between the two.
    if r.f() < 0.6 {
        let q = go(floor, way + r.range(-1.2, 1.2), half * 1.25);
        let t = Sect {
            half: half * 0.62,
            high: s.high * r.range(0.45, 0.8),
            ..s
        };
        if d.fits(q, &t) {
            d.add(room, q, q, t);
        }
    }
    let turns = (drop / 5.0) as i32;
    let side = if r.f() < 0.5 { 1.0 } else { -1.0 };
    for i in 0..turns {
        let y = drop * (1.0 - (i as f32 + 0.6) / turns as f32);
        let a = way + PI + side * (0.35 + i as f32 * 0.55);
        let q = up(go(floor, a, half * 0.95), y);
        shelf(d, q, a, r.range(3.0, 5.0), r);
    }
    d.rubble(r, floor, half * 0.7, 12, (1.0, 3.2), 2.5);
    if r.f() < 0.5 {
        d.pool(up(floor, 0.4), floor[1] + 1.4);
    }
    leave(d, r, room, floor, way, half)
}

/// The place where a way goes on from a hall.
fn leave(d: &mut Dig, r: &mut Rng, room: usize, floor: V3, way: f32, half: f32) -> Option<End> {
    let w = way + r.range(-1.3, 1.3);
    let q = go(floor, w, half * 0.55);
    let j = d.joint(q, &Sect::slot(2.0, 4.0));
    d.inside(room, j);
    Some((j, q, w))
}

/// A canyon 40 to 70 m high that the way meets half way up: a ledge runs on
/// along its wall, and slabs lie across it.
fn gorge(d: &mut Dig, r: &mut Rng, from: End, big: f32) -> Option<End> {
    let (node, at, way) = from;
    let half = (r.range(4.0, 7.0) * big).max(3.4);
    let high = r.range(40.0, 68.0) * big;
    let drop = high * r.range(0.4, 0.6);
    let lean = dir(r.range(0.0, TAU)).map(|v| v * r.range(0.0, 0.16));
    let s = Sect::slot(half, high)
        .prof([0.75, 1.1, 0.85, 0.55])
        .round(1.0)
        .lean(lean);
    // It lies across the way, so the eye sees along it from the window.
    let run = way + r.range(0.5, 1.1) * if r.f() < 0.5 { 1.0 } else { -1.0 };
    let shift = [lean[0] * drop, lean[1] * drop];
    let c = go(at, way, past_wall(half));
    let first = [c[0] - shift[0], at[1] - drop, c[2] - shift[1]];
    let mut line: Vec<V3> = vec![first];
    let (mut w, mut p) = (run, first);
    for _ in 0..r.below(3) + 3 {
        let mut q = go(p, w, 20.0);
        q[1] -= r.range(0.5, 4.0);
        if !d.fits(q, &s) {
            break;
        }
        line.push(q);
        p = q;
        w += r.range(-0.55, 0.55);
    }
    if line.len() < 3 || !d.fits(first, &s) {
        return None;
    }
    let mid = line[line.len() / 2];
    let room = d.room(mid, half, high);
    // The middle of the air leans too.
    d.nodes[room].pos[0] += lean[0] * 0.4 * high;
    d.nodes[room].pos[2] += lean[1] * 0.4 * high;
    for v in line.windows(2) {
        d.add(room, v[0], v[1], s);
    }
    d.inside(node, room);
    // A piece the other way, so the window is not in a corner.
    let back = go(first, run + PI, 14.0);
    if d.fits(back, &s) {
        d.add(room, back, first, s);
    }
    // Slabs across it at many heights, and blocks that stuck between the walls.
    for v in line.windows(2) {
        for _ in 0..3 {
            let t = r.f();
            let y = high * r.range(0.12, 0.8);
            let q = [0, 1, 2].map(|i| v[0][i] + (v[1][i] - v[0][i]) * t);
            let q = [q[0] + lean[0] * y, q[1] + y, q[2] + lean[1] * y];
            let a = heading([v[1][0] - v[0][0], v[1][2] - v[0][2]]) + PI * 0.5;
            let long = half * 1.35;
            d.block(
                q,
                [long, r.range(1.4, 3.0), r.range(0.8, 1.8)],
                a + r.range(-0.4, 0.4),
                r.range(-0.3, 0.3),
            );
        }
    }
    let end = line[line.len() - 1];
    d.rubble(r, mid, half, 8, (1.0, 2.8), 1.5);
    let j = d.joint(end, &Sect::slot(2.0, 4.0));
    d.inside(room, j);
    Some((j, end, w))
}

/// A dome 40 to 90 m wide over a hill of blocks. The way comes in at the foot
/// of the roof, on the hill side.
fn dome(d: &mut Dig, r: &mut Rng, from: End, big: f32) -> Option<End> {
    let (node, at, way) = from;
    let half = r.range(20.0, 40.0) * big;
    let high = half * r.range(0.8, 1.1);
    let drop = high * r.range(0.15, 0.4);
    let c = go(at, way, past_wall(half));
    let floor = up(c, -drop);
    let s = Sect::slot(half, high)
        .prof([1.0, 0.97, 0.78, 0.25])
        .round(2.0);
    if !d.fits(floor, &s) {
        return None;
    }
    let room = d.room(floor, half, high);
    d.add(room, floor, floor, s);
    d.inside(node, room);
    // The middle of its air is over the hill.
    d.nodes[room].pos[1] = floor[1] + 0.62 * high;
    d.nodes[room].half_height_m = 0.38 * high;
    let peak = high * r.range(0.24, 0.34);
    let hill = Sect::slot(half * 0.66, peak)
        .prof([1.0, 0.7, 0.4, 0.1])
        .round(1.5);
    let foot = up(go(floor, way + r.range(-2.0, 2.0), half * 0.12), -1.0);
    d.pillar(foot, foot, hill);
    for _ in 0..(half * 1.6) as usize {
        let a = r.range(0.0, TAU);
        let t = r.f().max(r.f()) * 0.9;
        let size = r.range(1.2, 2.6) + half * 0.13 * r.f() * r.f();
        let y = peak * (1.0 - t / 0.66).max(0.0) + size * 0.15;
        let q = up(go(floor, a, t * half), y);
        let half = [size, size * r.range(0.6, 0.9), size * r.range(0.35, 0.6)];
        d.block(q, half, a, r.range(-0.7, 0.3));
    }
    let w = way + r.range(0.7, 1.5) * if r.f() < 0.5 { 1.0 } else { -1.0 };
    leave(d, r, room, go(floor, w, half * 0.3), w, half)
}

/// A hall with a lake: islands and a shore. The deep ways end here.
fn lake(d: &mut Dig, r: &mut Rng, from: End, big: f32) -> Option<End> {
    let (node, at, way) = from;
    let half = r.range(15.0, 26.0) * big;
    let deep = r.range(3.0, 6.5);
    // The window lies over the water and under the roof.
    let high = (r.range(14.0, 24.0) * big).max(deep + 7.0);
    let c = go(at, way, past_wall(0.95 * half));
    let floor = up(c, -deep - 1.0);
    let s = Sect::slot(half, high)
        .prof([0.85, 1.0, 0.8, 0.3])
        .round(2.0);
    if !d.fits(floor, &s) {
        return None;
    }
    let room = d.room(floor, half, high);
    let far = go(floor, way + r.range(-0.7, 0.7), half * r.range(0.5, 1.4));
    let far = if d.fits(far, &s) { far } else { floor };
    d.add(room, floor, far, s);
    d.inside(node, room);
    for _ in 0..4 {
        let thick = r.range(0.1, 0.2) * half;
        let off = (half * r.range(0.25, 0.75)).max(1.5 * thick + 3.5);
        let q = go(floor, r.range(0.0, TAU), off);
        // Some reach the roof, some are islands.
        let tall = if r.f() < 0.4 {
            high + 2.0
        } else {
            deep + r.range(0.6, 3.0)
        };
        let p = Sect::slot(thick.max(1.3), tall).prof([1.4, 0.95, 0.85, 1.1]);
        d.pillar(up(q, -0.8), up(q, -0.8), p);
    }
    d.pool(up(floor, 0.5), at[1] - 0.6);
    leave(d, r, room, far, way, half)
}

/// A drowned gallery: the way goes on, but its floor is under still water from
/// wall to wall. The bear swims, with rocks to rest on and the roof near in some
/// parts, and walks out on a beach at the other end.
fn canal(d: &mut Dig, r: &mut Rng, from: End, big: f32) -> Option<End> {
    let (node, at, way) = from;
    let deep = r.range(2.6, 5.5);
    let half = r.range(3.2, 6.0) * big.max(0.7);
    let high = r.range(3.4, 7.5);
    let n = 8 + r.below(8) as usize;
    let (phase, long) = (r.range(0.0, TAU), r.range(34.0, 60.0));
    let hall = 3 + r.below(3) as usize;
    let (mut steps, w) = d.grow(at, way, n, 6.0, |i| {
        // In one place it opens to a small round lake.
        let wide = if i % 7 == hall {
            1.9
        } else {
            1.0 + 0.2 * sin_cos(i as f32 * 1.3 + phase).0
        };
        let s = Sect::slot(half * wide, high * (0.6 + 0.4 * wide))
            .prof([0.75, 1.0, 0.85, 0.45])
            .round(1.0);
        (s, meander(i, 6.0, 0.9, long, phase), 0.0)
    });
    if steps.len() < 7 {
        return None;
    }
    // The floor goes down into the water and up out of it. The roof stays.
    let last = steps.len() - 1;
    for (i, (p, s)) in steps.iter_mut().enumerate() {
        let down = deep * (0.5 * i.min(last - i) as f32).min(1.0);
        p[1] -= down;
        s.high += down;
    }
    let level = at[1] - 0.6;
    let mid = steps[last / 2].0;
    for (i, (p, s)) in steps.iter().enumerate().take(last - 1).skip(2) {
        if !(i + n).is_multiple_of(3) {
            continue;
        }
        let (dx, dz) = (steps[i + 1].0[0] - p[0], steps[i + 1].0[2] - p[2]);
        let side = r.range(-0.75, 0.75) * s.half;
        let l = dx.hypot(dz).max(0.1);
        let q = [p[0] - dz / l * side, p[1] - 0.8, p[2] + dx / l * side];
        let tall = if r.f() < 0.3 {
            s.high + 2.0
        } else {
            level - p[1] + r.range(0.9, 1.7)
        };
        d.pillar(
            q,
            q,
            Sect::slot(r.range(0.8, 1.6), tall).prof([1.6, 1.1, 0.9, 0.9]),
        );
    }
    let stops = d.chain(node, &steps, 5);
    let (end, q) = stops[stops.len() - 1];
    d.pool(up(mid, 0.5), level);
    Some((end, q, w))
}

/// Rooms one on the other, each open to the next through a hole in its floor:
/// the bear goes down as in a house that fell in.
fn floors(d: &mut Dig, r: &mut Rng, from: End, big: f32) -> Option<End> {
    let (node, at, way) = from;
    let half = r.range(9.0, 15.0) * big;
    let n = 3 + r.below(2) as i32;
    let high = r.range(6.0, 9.0);
    let mut c = go(at, way, past_wall(0.8 * half));
    let mut last = node;
    let mut w = way;
    for k in 0..n {
        let s = Sect::slot(half * r.range(0.8, 1.15), high).round(0.7);
        if !d.fits(c, &s) {
            return (k > 1).then_some((last, up(c, high + 3.0), w));
        }
        let room = d.room(c, s.half, high);
        d.add(room, c, go(c, w, half * r.range(0.0, 1.0)), s);
        d.inside(last, room);
        // The next hole, away from the place under the last one.
        let to = w + r.range(-1.2, 1.2);
        for _ in 0..4 {
            let a = r.range(0.0, TAU);
            // No pillar stands in a hole.
            let near = |b: f32| sin_cos(a - b + PI * 0.5).0 > 0.35;
            if near(to) || near(w + PI) {
                continue;
            }
            let q = go(c, a, s.half * r.range(0.5, 0.85));
            let p = Sect::slot(r.range(1.4, 2.4), high + 2.0).prof([1.5, 0.9, 0.9, 1.6]);
            d.pillar(up(q, -1.0), up(q, -1.0), p);
        }
        last = room;
        if k + 1 < n {
            // The floor broke: a hole into the room under it, with its rock on
            // the floor there.
            let gap = r.range(3.5, 6.0);
            w = to;
            let q = go(c, w, s.half * 0.45);
            let low = up(q, -high - gap);
            let hole = Sect::slot(r.range(3.0, 5.0), gap + 4.0).prof([1.2, 1.0, 1.0, 1.15]);
            let foot = up(q, -gap - 2.5);
            d.add(room, foot, foot, hole);
            d.rubble(r, low, hole.half, 6, (0.9, 2.2), 1.2);
            c = go(low, w, half * 0.3);
        }
    }
    leave(d, r, last, c, w, half)
}

/// Digs a way from `from` for `n` steps of 7 m that goes down `fall` for each
/// metre. Gives its end.
fn way_down(d: &mut Dig, r: &mut Rng, from: End, n: usize, fall: f32) -> Option<End> {
    let (node, at, way) = from;
    let (s, amp) = way_of(d, r, at);
    let phase = r.range(0.0, TAU);
    let long = r.range(40.0, 75.0);
    let (steps, w) = d.grow(at, way, n, 7.0, |i| {
        let swell = 1.0 + 0.25 * sin_cos(i as f32 * 0.9 + phase).0;
        let s = Sect {
            half: s.half * swell,
            high: s.high * (0.75 + 0.25 * swell),
            ..s
        };
        // Steps and gentle parts: no even ramp.
        let drop = if i % 3 == 2 { 2.0 } else { 0.5 };
        (s, meander(i, 7.0, amp, long, phase), -7.0 * fall * drop)
    });
    if steps.len() < LEAST_STEPS {
        return None;
    }
    let stops = d.chain(node, &steps, 5);
    let (end, q) = stops[stops.len() - 1];
    Some((end, q, w))
}

/// Goes down from the deepest place of a cave: ways, climaxes, side ways, and
/// a lake at the end.
pub(super) fn go_deep(d: &mut Dig, r: &mut Rng, size: Size) {
    let goal = size.of([0.0, r.range(45.0, 95.0), r.range(110.0, 230.0)]);
    let big = size.of([0.6, 0.72, 1.0]);
    let floor_of = |d: &Dig, n: usize| {
        let c = &d.nodes[n];
        let y = if c.kind == NodeKind::Chamber {
            c.floor_y
        } else {
            c.pos[1] - c.radius_m
        };
        [c.pos[0], y, c.pos[2]]
    };
    let doors: Vec<usize> = d.mouths.iter().map(|m| m.node).collect();
    let Some(top) = d.mouths.iter().map(|m| m.pos[1]).reduce(f32::max) else {
        return;
    };
    // From the lowest places first.
    let mut starts: Vec<(f32, usize)> = (0..d.nodes.len())
        .filter(|n| !doors.contains(n))
        .map(|n| (floor_of(d, n)[1] + 14.0 * r.f(), n))
        .collect();
    starts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut end = None;
    for &(_, n) in starts.iter().take(8) {
        let at = floor_of(d, n);
        let a = r.range(0.0, TAU);
        let j = d.joint(at, &Sect::slot(1.6, 3.4));
        for k in 0..5 {
            let e = (j, at, a + k as f32 * 1.26);
            let steps = 5 + r.below(4) as usize;
            end = way_down(d, r, e, steps, 0.22);
            if end.is_some() {
                break;
            }
        }
        if end.is_some() {
            d.inside(n, j);
            break;
        }
        d.nodes.pop();
    }
    let Some(mut at) = end else { return };
    let mut last = 9;
    let mut faults = 0;
    while top - at.1[1] < goal && faults < 7 {
        let form = r.pick(&[1.2, 1.2, 1.0, 0.8, 1.0]);
        if form == last {
            continue;
        }
        let made = match form {
            0 => well(d, r, at, big),
            1 => gorge(d, r, at, big),
            2 => dome(d, r, at, big),
            3 => floors(d, r, at, big),
            _ => canal(d, r, at, big),
        };
        let Some(next) = made else {
            faults += 1;
            at.2 += 1.0;
            continue;
        };
        last = form;
        // A level: galleries go off from the hall, nearly flat, and end in a
        // smaller hall. Then one way goes deeper.
        let sides = size.of([0, 1, 2]) + (r.f() < 0.35) as i32;
        for k in 0..sides {
            let turn = if k % 2 == 0 { 1.0 } else { -1.0 };
            let side = (next.0, next.1, next.2 + turn * r.range(1.2, 2.4));
            let rise = r.range(-0.12, 0.06);
            let n = size.of([4, 6, 9]) + r.below(8) as usize;
            let Some(e) = way_down(d, r, side, n, rise) else {
                continue;
            };
            let small = (big * r.range(0.45, 0.8)).max(0.45);
            let _ = match r.below(6) {
                0 => lake(d, r, e, small),
                1 => well(d, r, e, small),
                2 => gorge(d, r, e, small),
                3 => dome(d, r, e, small),
                4 => canal(d, r, e, small),
                _ => None,
            };
        }
        let n = 4 + r.below(size.of([3, 5, 9])) as usize;
        let fall = r.range(0.1, 0.3);
        at = match way_down(d, r, next, n, fall) {
            Some(e) => e,
            None => {
                faults += 1;
                (next.0, next.1, next.2 + 1.3)
            }
        };
    }
    for _ in 0..5 {
        if lake(d, r, at, big).is_some() {
            break;
        }
        at.2 += 1.26;
    }
}

/// Digs a way from this cave into the nearest hall of a cave of another kind.
/// It comes in as a window in the wall, about half way up. True if it did.
pub(super) fn break_into(d: &mut Dig, r: &mut Rng, kind: super::CaveKind) -> bool {
    let mut pairs: Vec<(f32, usize, V3, Room)> = Vec::new();
    for (n, c) in d.nodes.iter().enumerate() {
        if d.mouths.iter().any(|m| m.node == n) {
            continue;
        }
        let y = if c.kind == NodeKind::Chamber {
            c.floor_y
        } else {
            c.pos[1] - c.radius_m
        };
        let p = [c.pos[0], y, c.pos[2]];
        for room in d.on.rooms.iter().filter(|o| o.kind != kind) {
            let l = flat(p, room.floor) - room.half;
            let to = room.floor[1] + 0.45 * room.high;
            if l > 12.0 && l < JOIN_MOST_M && (to - y).abs() < JOIN_SLOPE * l {
                // A high hall is a better end than a low one.
                let cost = l + 1.5 * (to - y).abs() - 2.0 * room.high.min(40.0);
                pairs.push((cost, n, p, *room));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, n, p, room) in pairs.into_iter().take(12) {
        let (s, _) = way_of(d, r, p);
        let s = Sect {
            high: s.high.min(8.0),
            ..s
        };
        let way = heading([room.floor[0] - p[0], room.floor[2] - p[2]]);
        let l = flat(p, room.floor) - room.half * 0.75;
        let rise = room.floor[1] + 0.45 * room.high - p[1];
        let k = (l / 6.0).ceil().max(2.0) as usize;
        let bend = r.range(-0.16, 0.16) * l;
        let steps: Vec<Step> = (0..=k)
            .map(|i| {
                let t = i as f32 / k as f32;
                let q = up(go(p, way, l * t), rise * t);
                (go(q, way + PI * 0.5, bend * sin_cos(PI * t).0), s)
            })
            .collect();
        if !steps.iter().all(|(q, s)| d.fits(*q, s)) {
            continue;
        }
        d.chain(n, &steps, 6);
        return true;
    }
    false
}

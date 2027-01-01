//! The small caves, the ways through a hill, and the joins between two kinds.

use super::super::build::{seg_dist, Rng};
use super::super::{AirOwner, CaveSystem, EdgeKind, NodeKind};
use super::dig::{flat, go, heading, up, Dig, Ground, Sect, Step, V3};
use super::flow::meander;
use super::{throat, Carve, Place, Size};
use crate::geology::CarveKind;
use std::f32::consts::{PI, TAU};

/// Low rooms on a string behind one lip of hard crust, many with a mouth.
pub(super) fn beads(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let gate = Sect::slot(r.range(1.6, 3.6), 2.9).round(0.9);
    let door = d.door(p, gate, 0.0)?;
    let count = size.of([3, 7, 18]);
    let mut c = door.at;
    let mut node = door.node;
    let mut made = 0;
    let mut opened = 0;
    // To both sides of the door, along the slope.
    for side in [1.0f32, -1.0] {
        let mut w = door.way + side * PI * 0.5;
        if side < 0.0 {
            (c, node) = (door.at, door.node);
        }
        for t in 0..count {
            let rng = &mut r.fork(t + if side < 0.0 { 100 } else { 0 });
            if made >= count {
                break;
            }
            let half = rng.range(3.2, 7.0) * size.of([0.8, 1.0, 1.25]);
            let s = Sect::slot(half, rng.range(2.8, 4.4))
                .prof([1.0, 1.0, 0.9, 0.55])
                .round(1.2);
            // It keeps near the slope, so the day is never far.
            let far = half + rng.range(3.0, 8.0);
            let turns = [0.0f32, 0.5, -0.5, 1.0, -1.0];
            let found = turns
                .iter()
                .map(|t| go(c, w - side * t, far))
                .find(|q| d.fits(*q, &s));
            let Some(mut q) = found else { break };
            // Out to the lip: only the crust lies between the room and the day.
            for _ in 0..12 {
                let near = go(q, door.way + PI, 1.5);
                if !d.fits(near, &s) {
                    break;
                }
                q = near;
            }
            w = heading([q[0] - c[0], q[2] - c[2]]);
            let room = d.room(q, half, s.high);
            d.add(room, q, q, s);
            let lane = Sect::slot(rng.range(1.2, 2.0), 2.7);
            let j = d.joint(q, &lane);
            d.way(node, j, &[(c, lane), (q, lane)]);
            d.inside(j, room);
            let out = door.way + PI;
            let gate = Sect::slot(rng.range(1.4, 4.0), 2.8).round(0.9);
            if rng.f() < 0.8
                && d.exit(
                    j,
                    q,
                    &[out, out + 0.4, out - 0.4, out + 0.8, out - 0.8],
                    gate,
                    33.0,
                )
            {
                opened += 1;
            }
            if rng.f() < 0.4 {
                let half = rng.range(1.4, 2.0);
                d.pillar(
                    up(q, -1.0),
                    up(q, -1.0),
                    Sect::slot(half, s.high + 2.0).prof([1.4, 0.9, 0.9, 1.5]),
                );
            }
            (c, node) = (q, j);
            made += 1;
        }
    }
    (made >= size.of([2, 5, 8]) && opened > 0).then_some(())
}

/// One wide room that is open to the day: high at the front, low at the back.
pub(super) fn shelter(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let wide = size.of([4.5, 8.0, 14.0]) * r.range(0.9, 1.4);
    let high = (wide * r.range(0.6, 1.0)).clamp(4.0, 13.0);
    let front = Sect::slot(wide, high)
        .prof([1.0, 1.0, 0.85, 0.45])
        .round(1.5);
    let door = d.door(p, front, 0.0)?;
    let room = d.room(door.at, wide, high);
    d.add(room, door.at, door.at, front);
    d.inside(door.node, room);
    // The back: two lower steps, and side bays.
    let mut c = door.at;
    let mut h = high;
    for k in 0..3 {
        let q = up(go(c, door.way + r.range(-0.4, 0.4), wide * 0.5), 0.5);
        h *= 0.68;
        let s = Sect::slot(wide * (0.85 - 0.15 * k as f32), h.max(2.8)).round(1.0);
        if !d.fits(q, &s) {
            break;
        }
        d.add(room, q, q, s);
        c = q;
    }
    for side in [1.0f32, -1.0] {
        let q = go(door.at, door.way + side * 1.35, wide * 0.95);
        let s = Sect::slot(wide * 0.55, high * 0.6)
            .prof([1.0, 1.0, 0.9, 0.5])
            .round(1.0);
        if d.fits(q, &s) {
            d.add(room, q, q, s);
        }
    }
    let back = go(door.at, door.way, wide * 0.45);
    d.rubble(r, back, wide * 0.8, 3 + wide as usize / 2, (0.8, 2.2), 0.0);
    Some(())
}

/// A way right through the hill: from one side to the other.
pub(super) fn arch(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let half = size.of([2.2, 4.0, 7.0]) * r.range(0.8, 1.5);
    let high = half * r.range(1.3, 2.4);
    let s = if r.f() < 0.35 {
        Sect::slot(half * 0.7, high * 1.3).prof([1.0, 0.9, 1.0, 0.6])
    } else {
        Sect::slot(half, high).prof([0.95, 1.0, 0.88, 0.45])
    };
    let door = d.door(p, s, 0.0)?;
    let long = size.of([90.0, 150.0, 260.0]);
    let bend = r.range(-0.25, 0.25);
    let ways = [bend, -bend, bend + 0.5, bend - 0.5, bend + 0.9, bend - 0.9].map(|t| door.way + t);
    d.exit(door.node, door.at, &ways, s, long).then_some(())
}

/// A pit that gets wider downward, with a hill of blocks under the hole and a
/// narrow way back up.
pub(super) fn bell_pit(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let deep = size.of([13.0, 24.0, 42.0]) * r.range(0.8, 1.35);
    let half = size.of([6.0, 11.0, 19.0]) * r.range(0.8, 1.3);
    let neck = size.of([2.0, 3.0, 5.0]) * r.range(0.8, 1.6);
    let floor = [p.x, p.y - deep, p.z];
    let bell = Sect::slot(half, deep * 0.7)
        .prof([1.0, 0.95, 0.72, 0.4])
        .round(1.5);
    if !d.fits_with(floor, &bell, 2.5) {
        return None;
    }
    let room = d.room(floor, half, deep * 0.7);
    d.add(room, floor, floor, bell);
    let s = Sect::slot(neck, deep).prof([1.0, 1.0, 1.0, 1.1]);
    if !d.pit(room, up(floor, deep * 0.4), s) {
        return None;
    }
    d.rubble(
        r,
        floor,
        half * 0.6,
        8 + half as usize,
        (0.9, 2.6),
        deep * 0.12,
    );
    // The way back up: a second, straight shaft beside it, or a way out.
    let out = heading([-p.up[0], -p.up[1]]);
    let e = Sect::slot(1.6, 3.4).prof([1.0, 1.0, 0.9, 0.6]);
    let j = d.joint(floor, &e);
    d.inside(j, room);
    if d.exit(
        j,
        floor,
        &[out, out + 0.6, out - 0.6, out + 1.2, out - 1.2],
        e,
        70.0,
    ) {
        return Some(());
    }
    for k in 0..8 {
        let w = out + k as f32 * PI * 0.25;
        let q = go(floor, w, half + 9.0);
        if !d.fits(q, &e) {
            continue;
        }
        let n = d.joint(q, &e);
        let shaft = Sect::slot(1.7, deep).prof([1.0; 4]);
        if d.pit(n, q, shaft) {
            d.way(j, n, &[(floor, e), (q, e)]);
            return Some(());
        }
        d.nodes.pop();
    }
    None
}

/// One small room of a form of its own.
pub(super) fn den(d: &mut Dig, r: &mut Rng, p: &Place) -> Option<()> {
    let gate = match r.below(3) {
        0 => Sect::slot(r.range(1.2, 1.7), r.range(3.5, 7.0)).prof([1.0, 1.0, 0.8, 0.35]),
        1 => Sect::slot(r.range(2.6, 4.5), r.range(2.6, 3.2)).round(1.0),
        _ => Sect::oval(r.range(1.6, 2.4), r.range(3.0, 4.2)),
    };
    let t = throat(r).min(24.0);
    let door = d.door(p, gate, t)?;
    let half = r.range(3.5, 8.0);
    let kind = r.below(4);
    let s = match kind {
        // A bell, a flat room, a long vault, a round room with a pool.
        0 => Sect::slot(half, r.range(9.0, 18.0)).prof([1.0, 0.8, 0.5, 0.25]),
        1 => Sect::slot(half * 1.2, 3.2).round(1.0),
        2 => Sect::slot(half * 0.6, half * 1.3).prof([0.9, 1.0, 0.8, 0.3]),
        _ => Sect::oval(half, half * 1.2),
    };
    let to = d.deeper(door, gate, &s, 30.0)?;
    let q = go(to.at, to.way, half * 0.5);
    let q = if d.fits(q, &s) { q } else { to.at };
    let room = d.room(q, s.half, s.high);
    let end = go(q, to.way + r.range(-0.8, 0.8), half * 1.6);
    let long = kind == 2 && d.fits(end, &s);
    d.add(room, q, if long { end } else { q }, s);
    d.inside(to.node, room);
    match kind {
        3 => {
            let b = up(q, -1.6);
            d.add(room, b, b, Sect::slot(half * 0.6, 3.0));
            d.pool(up(b, 0.3), q[1] - 0.3);
        }
        0 if r.f() < 0.5 => {
            let hole = Sect::slot(1.7, 10.0).prof([0.6, 1.0, 1.0, 1.0]);
            d.pit(room, up(q, 3.0), hole);
        }
        1 => {
            for _ in 0..3 {
                let c = go(q, r.range(0.0, TAU), half * r.range(0.4, 0.9));
                let s = Sect::slot(1.5, 5.0).prof([1.5, 0.9, 0.9, 1.6]);
                d.pillar(up(c, -0.9), up(c, -0.9), s);
            }
        }
        _ => d.rubble(r, q, half, 5, (0.7, 1.8), 0.6),
    }
    Some(())
}

/// Two mouths, one higher than the other, with a shaft between.
pub(super) fn two_doors(d: &mut Dig, r: &mut Rng, p: &Place) -> Option<()> {
    let s = Sect::slot(r.range(1.4, 2.6), r.range(3.0, 4.6)).prof([1.0, 1.0, 0.9, 0.5]);
    let door = d.door(p, s, r.range(0.0, 8.0))?;
    let rise = r.range(8.0, 18.0);
    let n = 2 + r.below(4) as usize;
    let phase = r.range(0.0, TAU);
    let tall = Sect {
        high: rise + 4.0,
        ..s
    };
    let (steps, way) = d.grow(door.at, door.way, n, 5.0, |i| {
        (s, meander(i, 5.0, 0.8, 30.0, phase), 0.1)
    });
    let end = steps[steps.len() - 1].0;
    let node = if steps.len() > 1 {
        let j = d.joint(end, &s);
        d.way(door.node, j, &steps);
        j
    } else {
        door.node
    };
    if !d.fits(end, &tall) {
        return None;
    }
    let floor = up(end, rise);
    let top = d.shaft(
        node,
        end,
        floor[1] + 2.5,
        Sect::slot(r.range(1.6, 2.6), rise),
    );
    let hub = d.joint(floor, &s);
    d.way(top, hub, &[(floor, s), (go(floor, way, 0.4), s)]);
    let out = door.way + PI;
    let ways = [
        out + 0.5,
        out - 0.5,
        out + 1.0,
        out - 1.0,
        out,
        out + 1.5,
        out - 1.5,
    ];
    d.exit(hub, floor, &ways, s, 60.0).then_some(())
}

/// A narrow crack in the ground that the bear climbs down into.
pub(super) fn slit(d: &mut Dig, r: &mut Rng, p: &Place) -> Option<()> {
    let deep = r.range(9.0, 24.0);
    let floor = [p.x, p.y - deep, p.z];
    let way = heading(d.on.geology.joints[r.below(2) as usize]);
    let s = Sect::slot(r.range(1.3, 1.9), deep - 6.5).prof([0.9, 1.0, 0.9, 0.6]);
    if deep < 11.0 || !d.fits(floor, &s) {
        return None;
    }
    let j = d.joint(floor, &s);
    let mut long = 0;
    for side in [0.0, PI] {
        let n = 2 + r.below(5) as usize;
        let (steps, _) = d.grow(floor, way + side, n, 5.0, |_| (s, 0.08, 0.4));
        if steps.len() > 1 {
            long += d.chain(j, &steps, 3).len();
        }
    }
    let hole = Sect::slot(s.half.max(1.6), deep).prof([1.0, 1.0, 1.0, 1.3]);
    (long > 0 && d.pit(j, floor, hole)).then_some(())
}

/// A way that the land asks for (`geology::Carve`): both ends are open.
pub(super) fn carve(d: &mut Dig, c: &Carve) -> Option<()> {
    if c.path.len() < 2 || c.path.len() != c.radii.len() {
        return None;
    }
    // The line of a carve is the middle of its air.
    let steps: Vec<Step> = c
        .path
        .iter()
        .zip(&c.radii)
        .map(|(q, r)| {
            let r = r.max(1.6);
            let s = match c.kind {
                _ if c.tall_m.is_some_and(|t| t > 2.0 * r) => {
                    Sect::slot(r, c.tall_m.unwrap_or(0.0)).prof([1.0, 1.0, 0.95, 0.7])
                }
                CarveKind::Window => Sect::slot(r, 2.0 * r).prof([0.85, 1.0, 0.95, 0.5]),
                CarveKind::Bridge => Sect::slot(r, 2.0 * r).prof([1.0, 1.0, 0.85, 0.45]),
                CarveKind::Tube | CarveKind::Sink => Sect::oval(r, 2.0 * r),
            };
            (up(*q, -r), s)
        })
        .collect();
    // Under a notch in the land its roof comes down a little.
    let mut steps = steps;
    let covered: Vec<f32> = steps.iter().map(|(q, s)| d.cover(*q, s)).collect();
    if let (Some(a), Some(b)) = (
        covered.iter().position(|c| *c > 3.0),
        covered.iter().rposition(|c| *c > 3.0),
    ) {
        let need = covered[a..=b]
            .iter()
            .map(|c| 2.6 - c)
            .fold(0.0f32, f32::max);
        for (_, s) in &mut steps[a..=b] {
            s.high = (s.high - need).max(0.6 * s.high);
        }
    }
    let ends = [steps[0], steps[steps.len() - 1]];
    let nodes = ends.map(|(q, s)| d.joint(q, &s));
    d.way(nodes[0], nodes[1], &steps);
    // From each end inward to the place with rock over it.
    let door = |k: usize| {
        let order: Vec<&Step> = if k == 0 {
            steps.iter().collect()
        } else {
            steps.iter().rev().collect()
        };
        let (mut reach, mut along, mut found) = (0.0f32, 0.0f32, false);
        for w in order.windows(2) {
            let (a, b) = (w[0].0, w[1].0);
            let n = (flat(a, b) / 2.0).ceil().max(1.0) as i32;
            let covered = (0..n).find(|i| {
                let t = *i as f32 / n as f32;
                let c = [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * t);
                d.cover(c, &w[0].1) > 3.0
            });
            if let Some(i) = covered {
                reach = reach.max(flat(ends[k].0, a) + 2.0 * i as f32);
                along += 2.0 * i as f32;
                found = true;
                break;
            }
            reach = reach.max(flat(ends[k].0, b));
            along += flat(a, b);
        }
        (order, reach, along, found)
    };
    let doors = [door(0), door(1)];
    let total: f32 = steps.windows(2).map(|w| flat(w[0].0, w[1].0)).sum();
    for (k, &(q, s)) in ends.iter().enumerate() {
        let (order, reach, along, found) = &doors[k];
        // A way just under the ground is a long trench, and no door.
        let (mut far, mut bare, mut thin, mut best) = (0.0f32, 0.0f32, false, 0.0f32);
        for w in order.windows(2) {
            let (a, b) = (w[0].0, w[1].0);
            let l = flat(a, b);
            let n = (l / 2.0).ceil().max(1.0);
            for i in 0..n as i32 {
                let t = i as f32 / n;
                let c = [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * t);
                if far + l * t < 45.0 && d.ground(c) < c[1] + w[0].1.high + 2.0 {
                    bare += l / n;
                }
                // Past its door the way has a roof all along: a notch in the
                // land over it would open a hole with no rim.
                best = best.max(d.cover(c, &w[0].1));
                thin |= *found
                    && far + l * t > along + 1.0
                    && far + l * t < total - doors[1 - k].2 - 1.0
                    && d.cover(c, &w[0].1) < 2.2;
            }
            far += l;
        }
        let long = bare > 3.6 * s.half + 6.0;
        // With no roof at all it is a trench.
        if best < 1.2 || (long || thin) && c.kind != CarveKind::Bridge {
            return None;
        }
        let into = order[1].0;
        let l = flat(q, into).max(0.1);
        let facing = [(into[0] - q[0]) / l, (into[2] - q[2]) / l];
        d.open_end(nodes[k], q, &s, facing, reach + s.half + 6.0);
    }
    Some(())
}

/// The longest way that joins two systems, and the shortest that counts as
/// one (nearer than that they are joined already).
const JOIN_M: (f32, f32) = (6.0, 85.0);

/// Lets caves of different kinds run into each other: a way from the end of
/// one into a room or a passage of the other.
pub(super) fn melt(g: &Ground, made: &mut [CaveSystem], rng: &mut Rng) {
    let mut left = 3;
    for i in 0..made.len() {
        for k in i + 1..made.len() {
            if left == 0 || made[i].kind == made[k].kind {
                continue;
            }
            let spots = |s: &CaveSystem| -> Vec<(usize, V3)> {
                s.nodes
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| s.mouths.iter().all(|m| m.node != *n))
                    .map(|(n, c)| {
                        let y = if c.kind == NodeKind::Chamber {
                            c.floor_y
                        } else {
                            c.pos[1] - c.radius_m
                        };
                        (n, [c.pos[0], y, c.pos[2]])
                    })
                    .collect()
            };
            let (a, b) = (spots(&made[i]), spots(&made[k]));
            let mut best: Option<(f32, usize, V3, V3)> = None;
            for &(n, p) in &a {
                for &(_, q) in &b {
                    let l = flat(p, q);
                    let rise = (p[1] - q[1]).abs();
                    if l < JOIN_M.0 || l > JOIN_M.1 || rise > 0.75 * l {
                        continue;
                    }
                    if best.is_none_or(|b| l + rise < b.0) {
                        best = Some((l + rise, n, p, q));
                    }
                }
            }
            let Some((_, n, p, q)) = best else { continue };
            let key = made[i].key ^ made[k].key.rotate_left(7);
            let mut d = Dig::new(g, g.geology.rock_at(p[0], p[2]), key);
            let half = rng.range(1.5, 2.8);
            let s = Sect::slot(half, half * rng.range(1.6, 2.6)).prof([1.0, 1.0, 0.85, 0.5]);
            let parts = (flat(p, q) / 7.0).ceil() as i32;
            let steps: Vec<Step> = (0..=parts)
                .map(|j| {
                    let t = j as f32 / parts as f32;
                    ([0, 1, 2].map(|c| p[c] + (q[c] - p[c]) * t), s)
                })
                .collect();
            if !steps.iter().all(|(c, s)| d.fits(*c, s)) {
                continue;
            }
            let (x, y) = (d.joint(p, &s), d.joint(q, &s));
            d.way(x, y, &steps);
            d.inside(x, x);
            // Into the first system: its lists grow, the numbers move.
            let sys = &mut made[i];
            let (nodes, edges) = (sys.nodes.len(), sys.edges.len());
            let far = sys.nodes[n].mouth_path_m;
            for (c, node) in d.nodes.iter_mut().enumerate() {
                node.mouth_path_m = far + 0.5 + c as f32 * d.edges[0].length_m;
            }
            for e in &mut d.edges {
                e.a += nodes;
                e.b += nodes;
            }
            d.edges[1].a = n;
            for f in &mut d.air {
                if let AirOwner::Way(e, _, _) = &mut f.owner {
                    *e += edges;
                }
            }
            debug_assert!(d.edges[1].kind == EdgeKind::Inside);
            sys.nodes.append(&mut d.nodes);
            sys.edges.append(&mut d.edges);
            sys.air.append(&mut d.air);
            // No pillar and no block in the new way, in both systems.
            for s in [i, k] {
                made[s].stones.retain(|stone| {
                    let (c, r) = stone.shape.ball();
                    seg_dist(c, up(p, half), up(q, half)) > r + 1.2
                        || (0..=parts * 5).all(|j| {
                            let t = j as f32 / (parts * 5) as f32;
                            let c = [0, 1, 2].map(|c| p[c] + (q[c] - p[c]) * t);
                            stone.shape.dist(up(c, half)) > 1.2
                        })
                });
            }
            left -= 1;
        }
    }
}

//! The caves that are rooms more than ways: halls with pillars, smooth acid
//! rooms, spheres, bottles, domes, piles of blocks, slits and mazes.

use super::super::build::{rotate, Rng};
use super::dig::{dir, flat, go, heading, up, Dig, Sect, Step, V3};
use super::flow::{meander, to_height};
use super::{throat, Place, Size};
use crate::detmath::sin_cos;
use std::f32::consts::{PI, TAU};

fn mix(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// A grid of slots along the two cracks of the rock, in two or three floors.
pub(super) fn maze(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let g = d.on.geology;
    let p = to_height(d, p, d.on.level_near(p.y) + 0.4);
    let half = r.range(1.15, 1.6);
    let high = r.range(3.4, 6.0);
    let s = Sect::slot(half, high).prof([0.9, 1.0, 1.0, 0.8]);
    let door = d.door(&p, s, 0.0)?;
    // The first axis is the crack that goes into the hill.
    let into = dir(door.way);
    let dot = |a: [f32; 2]| a[0] * into[0] + a[1] * into[1];
    let mut axes = g.joints;
    if dot(axes[0]).abs() < dot(axes[1]).abs() {
        axes.swap(0, 1);
    }
    let axes = axes.map(|a| if dot(a) < 0.0 { a.map(|v| -v) } else { a });
    let gap = g.joint_m.clamp(11.0, 16.0);
    // Wide with two floors, or smaller with three: the walls of a maze are the
    // most triangles that a cave has in view.
    let (n, floors) = match size {
        Size::Small => (3i32, 1),
        Size::Middle => (5, 2),
        Size::Big if r.f() < 0.4 => (6, 3),
        Size::Big => (9, 2),
    };
    let level_m = high + r.range(5.0, 7.0);
    let dip = g.dip.min(0.12);
    let wide = 2 * n + 1;
    let index = |i: i32, j: i32| ((j + n) * wide + i) as usize;
    let mut all: Vec<Vec<Option<(usize, V3)>>> = Vec::new();
    let mut count = 0;
    for level in 0..floors {
        let rng = &mut r.fork(level + 1);
        let base = door.at[1] + level as f32 * level_m;
        let spot = |i: i32, j: i32, rng: &mut Rng| {
            let mut q = door.at;
            for (k, m) in [(0, i as f32 * gap), (1, j as f32 * gap)] {
                q[0] += axes[k][0] * m;
                q[2] += axes[k][1] * m;
            }
            if i > 0 || j != 0 {
                q = go(q, rng.range(0.0, TAU), rng.range(0.0, 1.8));
            }
            let (dx, dz) = (q[0] - door.at[0], q[2] - door.at[2]);
            q[1] = base + dip * (dx * g.dip_dir[0] + dz * g.dip_dir[1]);
            q
        };
        let mut at: Vec<Option<(usize, V3)>> = vec![None; (wide * wide) as usize];
        let mut edges = Vec::new();
        // From the door (or the shaft) the grid spreads as a flood.
        let mut first = (0, 0);
        if level > 0 {
            let below: &Vec<Option<(usize, V3)>> = &all[level as usize - 1];
            let tall = Sect::slot(half + 0.4, high + 1.0);
            let mut found = None;
            for _ in 0..60 {
                let (i, j) = (
                    1 + rng.below(wide as u32 - 2) as i32,
                    rng.below(wide as u32) as i32 - n,
                );
                let Some((node, q)) = below[index(i, j)] else {
                    continue;
                };
                let floor = [q[0], q[1] + level_m, q[2]];
                if d.fits(floor, &tall) {
                    found = Some((i, j, node, q, floor));
                    break;
                }
            }
            let Some((i, j, node, q, floor)) = found else {
                break;
            };
            let top = d.shaft(node, q, floor[1] + 2.5, Sect::slot(1.7, level_m));
            let here = d.joint(floor, &s);
            d.way(top, here, &[(floor, s), (go(floor, 0.0, 0.4), s)]);
            at[index(i, j)] = Some((here, floor));
            first = (i, j);
        } else {
            at[index(0, 0)] = Some((door.node, door.at));
        }
        let mut open = std::collections::VecDeque::from([first]);
        while let Some((i, j)) = open.pop_front() {
            let (node, q) = at[index(i, j)]?;
            for (di, dj) in [(1, 0), (0, 1), (0, -1), (-1, 0)] {
                let (a, b) = (i + di, j + dj);
                if a < 0 || a >= wide || b.abs() > n {
                    continue;
                }
                let old = at[index(a, b)];
                // Not all cracks opened.
                let chance = if old.is_some() { 0.42 } else { 0.8 };
                let key = if di + dj > 0 { (i, j) } else { (a, b) };
                let e = (key, di != 0);
                if edges.contains(&e) {
                    continue;
                }
                edges.push(e);
                if rng.f() > chance {
                    continue;
                }
                let (to, end) = match old {
                    Some(o) => o,
                    None => {
                        let end = spot(a, b, rng);
                        // Round on the plan: the maze has an even edge.
                        let far = flat(end, door.at) > gap * (wide as f32 - 1.0);
                        if far || !d.fits(end, &s) || !d.fits(mix(q, end, 0.5), &s) {
                            continue;
                        }
                        let node = d.joint(end, &s);
                        at[index(a, b)] = Some((node, end));
                        open.push_back((a, b));
                        count += 1;
                        (node, end)
                    }
                };
                let w = half * rng.range(0.85, 1.35);
                let h = high * rng.range(0.7, 1.25);
                let s = Sect {
                    half: w,
                    high: h,
                    ..s
                };
                d.way(node, to, &[(q, s), (end, s)]);
            }
        }
        // Where many slots meet, the roof is high.
        for (k, spot) in at.iter().enumerate() {
            let rng = &mut rng.fork(k as i32 + 50);
            let Some((node, q)) = *spot else { continue };
            if rng.f() < 0.3 {
                let s = Sect::slot(half + rng.range(0.7, 2.4), high + rng.range(1.0, 5.0));
                let s = s.prof([1.0, 1.0, 0.8, 0.4]);
                if d.fits(q, &s) {
                    let room = d.room(q, s.half, s.high);
                    d.add(room, q, q, s);
                    d.inside(node, room);
                }
            }
        }
        all.push(at);
    }
    if count < size.of([5, 24, 60]) {
        return None;
    }
    // Doors on the slope and pits: a maze that a valley cut open.
    let most = size.of([1, 4, 7]);
    let mut made = 0;
    let spots: Vec<(usize, V3)> = all.iter().flatten().flatten().copied().collect();
    let ways: Vec<f32> = axes
        .iter()
        .flat_map(|a| [heading([-a[0], -a[1]]), heading(*a)])
        .collect();
    for k in 0..spots.len() {
        let (node, q) = spots[(k * 17 + 5) % spots.len()];
        if made >= most {
            break;
        }
        if d.exit(
            node,
            q,
            &ways,
            Sect {
                high: high.min(4.5),
                ..s
            },
            24.0,
        ) {
            made += 1;
        }
    }
    for k in 0..size.of([0, 1, 2]) {
        for t in 0..12 {
            let (node, q) = spots[(k * 31 + t * 7 + 11) % spots.len()];
            let s = Sect::slot(r.range(2.5, 5.0), 10.0).prof([1.3, 1.0, 0.9, 0.9]);
            if d.ground(q) - q[1] < 45.0 && d.pit(node, q, s) {
                d.rubble(r, q, s.half * 1.2, 7, (0.9, 2.2), 1.5);
                break;
            }
        }
    }
    Some(())
}

/// A wide low hall in a weak bed, full of pillars like hourglasses. The large
/// one has a second hall under it, and a place where the rock between fell.
pub(super) fn pillars(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let g = d.on.geology;
    let high = size.of([3.2, 5.0, 6.5]) + r.range(0.0, 2.2);
    let lip = Sect::slot(size.of([4.0, 8.0, 12.0]) + r.range(0.0, 5.0), high.min(5.0)).round(0.9);
    let door = d.door(p, lip, 0.0)?;
    let slope = g.dip.min(0.16);
    let y0 = door.at[1];
    let floor = |q: V3, down: f32| {
        let (dx, dz) = (q[0] - door.at[0], q[2] - door.at[2]);
        [
            q[0],
            y0 - down + slope * (dx * g.dip_dir[0] + dz * g.dip_dir[1]),
            q[2],
        ]
    };
    let parts = size.of([2, 6, 16]);
    let wide = size.of([6.0, 11.0, 16.0]);
    let levels = size.of([1, 1, 2]);
    let gap = r.range(11.0, 15.0);
    let mut first_hall: Vec<(V3, V3, f32)> = Vec::new();
    let mut below = 0.0;
    for level in 0..levels {
        let rng = &mut r.fork(10 + level);
        let mut hall: Vec<(V3, V3, f32)> = Vec::new();
        let (mut c, mut w) = (door.at, door.way);
        if level > 0 {
            below = high + rng.range(9.0, 14.0);
            let from = first_hall[first_hall.len() / 2];
            c = from.0;
            w += rng.range(-0.6, 0.6);
        }
        for _ in 0..parts * 4 {
            let half = wide * rng.range(0.8, 1.5);
            let s = Sect::slot(half, high).round(1.0);
            let a = floor(go(c, w, half * rng.range(0.5, 1.0)), below);
            let b = floor(go(a, w + rng.range(-1.4, 1.4), rng.range(4.0, 26.0)), below);
            if d.fits(a, &s) && d.fits(b, &s) {
                hall.push((a, b, half));
                c = b;
                w += rng.range(-0.7, 0.7);
                // The hall grows to all sides, not as a worm.
                if rng.f() < 0.55 {
                    c = hall[rng.below(hall.len() as u32) as usize].1;
                    w += rng.range(-1.9, 1.9);
                }
            } else {
                w += rng.range(0.7, 2.0);
                if let Some(h) = hall.get(rng.below(hall.len().max(1) as u32) as usize) {
                    c = h.0;
                }
            }
            if hall.len() >= parts {
                break;
            }
        }
        if hall.len() < size.of([1, 3, 4]) {
            if level == 0 {
                return None;
            }
            break;
        }
        let near = hall[0].0;
        let room = d.room(near, hall[0].2, high);
        for (a, b, half) in &hall {
            d.add(room, *a, *b, Sect::slot(*half, high).round(1.0));
        }
        d.rough_floor(room, 0.4);
        if level == 0 {
            let s = Sect {
                half: lip.half.min(5.0),
                ..lip
            };
            let j = d.joint(near, &s);
            d.way(door.node, j, &[(door.at, s), (near, s)]);
            d.inside(j, room);
        }
        // The pillars stand on a crooked grid over the whole hall.
        let far = hall
            .iter()
            .map(|h| flat(h.0, near).max(flat(h.1, near)) + h.2);
        let k = (far.fold(0.0, f32::max) / gap).ceil() as i32;
        for j in -k..=k {
            for i in -k..=k {
                let rng = &mut rng.fork(1000 + (j + 60) * 128 + i);
                let x = (i as f32 + 0.5 * (j & 1) as f32) * gap;
                let q = [near[0] + x, 0.0, near[2] + j as f32 * gap * 0.87];
                let q = floor(go(q, rng.range(0.0, TAU), gap * 0.26 * rng.f()), below);
                let thick = rng.range(1.5, 2.6) * if rng.f() < 0.12 { 1.8 } else { 1.0 };
                let inside = hall.iter().any(|(a, b, half)| {
                    let n = super::super::build::seg_dist(
                        [q[0], 0.0, q[2]],
                        [a[0], 0.0, a[2]],
                        [b[0], 0.0, b[2]],
                    );
                    n < half - 1.0
                });
                if !inside || rng.f() < 0.14 {
                    continue;
                }
                let s = Sect::slot(thick, high + 2.4)
                    .prof([1.75, 0.85, 0.75, 1.9])
                    .round(0.6);
                d.pillar(up(q, -1.2), up(q, -1.2), s);
            }
        }
        // A bed that fell in lies as slabs on the floor.
        for (a, b, half) in &hall {
            if rng.f() < 0.6 {
                let q = go(mix(*a, *b, rng.f()), rng.range(0.0, TAU), half * 0.5);
                for _ in 0..3 {
                    let q = go(q, rng.range(0.0, TAU), 4.0);
                    let size = [
                        rng.range(2.0, 4.0),
                        rng.range(1.6, 2.6),
                        rng.range(0.6, 1.1),
                    ];
                    d.block(
                        up(q, 0.7),
                        size,
                        rng.range(0.0, TAU),
                        rng.range(-0.35, 0.35),
                    );
                }
            }
        }
        if level > 0 {
            // The rock between the two halls fell here: a high room with a
            // hill of blocks, and the way down.
            let c = first_hall[first_hall.len() / 2].0;
            let low = floor(c, below);
            let s = Sect::slot(wide * 0.75, below + high).prof([1.1, 1.0, 0.95, 0.9]);
            let hub = d.room(low, s.half, s.high);
            d.add(hub, low, low, s);
            d.rubble(rng, low, s.half * 0.8, 26, (1.4, 4.0), below * 0.75);
            let j = d.joint(low, &Sect::slot(3.0, 6.0));
            d.inside(hub, j);
            d.inside(hub, room);
            d.inside(hub, first_room(d));
        }
        // More lips on the cliff.
        let mut open = 0;
        for (k, h) in hall.iter().enumerate() {
            let s = Sect::slot(lip.half * rng.range(0.5, 1.0), high.min(4.6)).round(0.9);
            let j = d.joint(h.1, &s);
            let ways: Vec<f32> = (0..6).map(|i| k as f32 + i as f32 * TAU / 6.0).collect();
            if open < size.of([1, 2, 3]) && d.exit(j, h.1, &ways, s, 60.0) {
                d.inside(j, room);
                open += 1;
            } else {
                d.nodes.pop();
            }
        }
        // A hole where the roof fell to the day.
        if size != Size::Small && level == 0 {
            for (a, _, half) in hall.iter().skip(1) {
                let s = Sect::slot(half * 0.45, 10.0).prof([1.2, 1.0, 0.9, 0.85]);
                if d.ground(*a) - a[1] < 40.0 && d.pit(room, *a, s) {
                    d.rubble(rng, *a, s.half * 1.3, 16, (1.2, 3.4), high * 0.8);
                    break;
                }
            }
        }
        if level == 0 {
            first_hall = hall;
        }
    }
    Some(())
}

/// The first room of a system.
fn first_room(d: &Dig) -> usize {
    d.nodes
        .iter()
        .position(|n| n.kind == super::super::NodeKind::Chamber)
        .unwrap_or(0)
}

/// Big smooth rooms at one level, with blind cracks in the floor, cupolas in
/// the roof and rock like a sponge at the edge.
pub(super) fn acid(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    d.rough = 1.1;
    let p = to_height(d, p, d.on.level_near(p.y) + 0.4);
    let tube = Sect::oval(r.range(1.5, 2.3), r.range(2.8, 3.6));
    let t = throat(r);
    let door = d.door(&p, tube, t)?;
    let count = size.of([1, 3, 9]);
    let axis = heading(d.on.geology.joints[0]);
    let mut rooms: Vec<(usize, V3, V3, f32, f32)> = Vec::new();
    let (mut c, mut w) = (door.at, door.way);
    for t in 0..count * 5 {
        let rng = &mut r.fork(20 + t as i32);
        let half = size.of([5.0, 9.0, 13.0]) * rng.range(0.8, 1.6);
        let high = half * rng.range(1.0, 1.7);
        let s = Sect::slot(half, high)
            .prof([0.85, 1.05, 0.9, 0.35])
            .round(half * 0.3);
        // The rooms are long along the crack that fed them.
        let long = half * rng.range(0.6, 2.6);
        let a = go(c, w, half * 1.2 + rng.range(3.0, 14.0));
        let b = go(a, if rng.f() < 0.7 { axis } else { w }, long);
        let clear = rooms
            .iter()
            .all(|o| flat(o.1, a).min(flat(o.2, a)) > o.3 + half * 0.7);
        if clear && d.fits(a, &s) && d.fits(b, &s) {
            let room = d.room(a, half, high);
            d.add(room, a, b, s);
            // The door between two rooms: a wide low arch.
            let link = Sect::oval(rng.range(1.8, 4.5), rng.range(3.2, 6.5));
            let (from, start) = match rooms.last() {
                Some(o) => (o.0, c),
                None => (door.node, door.at),
            };
            let link = if rooms.is_empty() { tube } else { link };
            let j = d.joint(a, &link);
            let k = d.joint(start, &link);
            d.inside(from, k);
            d.way(
                k,
                j,
                &[(start, link), (mix(start, a, 0.5), link), (a, link)],
            );
            d.inside(j, room);
            rooms.push((room, a, b, half, high));
            c = b;
            w += rng.range(-0.9, 0.9);
            if rooms.len() >= count {
                break;
            }
        } else {
            w += rng.range(0.6, 1.9);
        }
    }
    if rooms.len() < size.of([1, 2, 4]) {
        return None;
    }
    let old = rooms.clone();
    for (k, &(room, a, b, half, high)) in old.iter().enumerate() {
        let rng = &mut r.fork(300 + k as i32);
        let mid = mix(a, b, 0.5);
        // The cracks that the gas came through: deep slots in the floor.
        for q in 0..size.of([1, 2, 2]) {
            let deep = rng.range(9.0, 26.0) * size.of([0.6, 0.9, 1.3]);
            let c = go(mid, rng.range(0.0, TAU), half * 0.4 * q as f32);
            let l = half * rng.range(0.7, 1.4);
            let w = axis + if q == 1 { PI * 0.5 } else { 0.0 };
            let (e0, e1) = (go(c, w, l), go(c, w + PI, l));
            let s = Sect::slot(rng.range(1.25, 1.9), deep + 3.0).prof([0.75, 0.9, 1.0, 1.25]);
            d.add(room, up(e0, -deep), up(e1, -deep), s);
            // One crack goes on to a lower room.
            if q == 0 && size != Size::Small && rng.f() < 0.5 {
                let low = up(c, -deep);
                let s = Sect::slot(half * 0.5, half * 0.7).prof([0.9, 1.0, 0.9, 0.4]);
                let j = d.room(low, s.half, s.high);
                d.add(j, low, low, s);
                d.inside(room, j);
                d.pool(up(low, 0.3), low[1] + 0.9);
            }
        }
        // Round hollows in the roof.
        for _ in 0..size.of([1, 2, 4]) {
            let q = go(mix(a, b, rng.f()), rng.range(0.0, TAU), half * 0.4);
            let s = Sect::slot(rng.range(2.0, 4.5), high + rng.range(4.0, 11.0))
                .prof([0.2, 0.6, 1.0, 0.5])
                .round(1.5);
            if d.fits(q, &s) {
                let base = up(q, high * 0.45);
                d.add(
                    room,
                    base,
                    base,
                    Sect {
                        high: s.high - high * 0.45,
                        ..s
                    },
                );
            }
        }
        // The sponge round the edge of every second room.
        if k % 2 == 0 {
            let lane = half * 0.72;
            let rx = half + flat(a, b) * 0.5 + 3.0;
            let mut lanes = vec![(up(a, high * 0.4), up(b, high * 0.4), lane)];
            for e in d.edges.iter().filter(|e| e.own) {
                for w in e.path.windows(2) {
                    if flat(w[0], mid).min(flat(w[1], mid)) < rx + 12.0 {
                        lanes.push((w[0], w[1], 3.2));
                    }
                }
            }
            let cell = rng.range(11.0, 15.0);
            d.sponge(up(mid, high * 0.4), rx, high * 0.8, cell, lanes);
        }
        // Side pockets that end blind, or come out.
        let s = Sect::oval(rng.range(1.6, 2.6), 3.2);
        let j = d.joint(b, &s);
        let w = rng.range(0.0, TAU);
        if d.exit(j, b, &[w, w + 1.2, w + 2.4, w + 3.6, w + 4.8], s, 70.0) {
            d.inside(j, room);
        } else {
            d.nodes.pop();
        }
    }
    Some(())
}

/// Spheres on spheres like a bunch of grapes, over a warm lake.
pub(super) fn spheres(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    d.rough = 0.7;
    let big = size.of([3.6, 7.0, 10.0]) * r.range(0.9, 1.3);
    let tube = Sect::oval(1.5, 3.0);
    let door = d.door(p, tube, 0.0)?;
    let count = size.of([5, 18, 56]);
    let ball = |at: V3, rad: f32| (at, rad);
    let fits = |d: &Dig, (c, rad): (V3, f32)| {
        d.fits([c[0], c[1] - rad, c[2]], &Sect::slot(rad, 2.0 * rad))
    };
    // The first ball is behind the door.
    let mut balls: Vec<(usize, V3, f32)> = Vec::new();
    let mut rad = big * 0.55;
    let mut first = None;
    for k in 0..14 {
        let c = go(up(door.at, rad * 0.7), door.way, rad * 0.8 + k as f32 * 2.5);
        if fits(d, ball(c, rad)) {
            first = Some(c);
            break;
        }
        rad = (rad * 0.97).max(3.0);
    }
    let c = first?;
    let n = d.ball(c, rad, 1.0, 0.75);
    let j = d.joint([c[0], c[1] - rad * 0.7, c[2]], &tube);
    let e = [c[0], c[1] - rad * 0.7, c[2]];
    d.way(door.node, j, &[(door.at, tube), (e, tube)]);
    d.inside(j, n);
    balls.push((n, c, rad));
    let mut roots: Vec<(usize, V3, f32)> = Vec::new();
    for t in 0..count as i32 * 9 {
        if balls.len() >= count {
            break;
        }
        let rng = &mut r.fork(t);
        // New balls grow on young ones, so the bush has long arms.
        let k = balls.len() - 1 - (rng.f() * rng.f() * balls.len() as f32) as usize;
        let (from, c, rad) = balls[k];
        let new = (rad * rng.range(0.62, 1.3)).clamp(2.8, big);
        let a = rng.range(0.0, TAU);
        // First down to the lake, then up and out.
        let rise = if balls.len() < count / 3 {
            rng.range(-0.95, 0.1)
        } else {
            rng.range(-0.3, 0.95)
        };
        let side = (1.0 - rise * rise).max(0.05).sqrt();
        let far = (rad + new) * 0.88;
        let mut q = go(c, a, far * side);
        q[1] += far * rise;
        let clear = balls.iter().enumerate().all(|(i, o)| {
            let v = [q[0] - o.1[0], q[1] - o.1[1], q[2] - o.1[2]];
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            i == k || l > o.2 + new + 1.8
        });
        if !clear || !fits(d, ball(q, new)) {
            continue;
        }
        let node = d.ball(q, new, 1.0, 0.8);
        d.tube(from, node, rad.min(new) * 0.42, rad.min(new) * 0.42);
        balls.push((node, q, new));
    }
    if balls.len() < size.of([3, 9, 20]) {
        return None;
    }
    // The lake: the lowest ball, larger and flat.
    let low = balls
        .iter()
        .copied()
        .min_by(|a, b| (a.1[1] - a.2).total_cmp(&(b.1[1] - b.2)))?;
    if size != Size::Small {
        let wide = big * 1.7;
        let c = [low.1[0], low.1[1] - low.2 * 0.6, low.1[2]];
        let lake = d.ball(c, wide, 0.55, 0.9);
        d.inside(low.0, lake);
        let foot = c[1] - 0.9 * wide * 0.55;
        d.pool([c[0], foot + 0.5, c[2]], foot + wide * 0.3);
    } else {
        let foot = low.1[1] - 0.8 * low.2;
        d.pool([low.1[0], foot + 0.3, low.1[2]], foot + 0.9);
    }
    // Some of the outer balls break through to the day.
    roots.extend(balls.iter().copied().skip(2));
    roots.sort_by(|a, b| (b.1[1] + b.2).total_cmp(&(a.1[1] + a.2)));
    let mut open = 0;
    for (node, c, rad) in roots {
        if open >= size.of([1, 3, 5]) {
            break;
        }
        let floor = [c[0], c[1] - 0.8 * rad, c[2]];
        let g = d.ground(c);
        let s = Sect::slot(rad * 0.5, 10.0).prof([1.0, 1.0, 0.9, 1.0]);
        if g - c[1] < rad + 26.0 && d.pit(node, floor, s) {
            open += 1;
        } else {
            let s = Sect::oval(1.5, 3.0);
            let w = heading([c[0] - door.at[0], c[2] - door.at[2]]);
            if d.exit(node, floor, &[w, w + 0.8, w - 0.8], s, 34.0) {
                open += 1;
            }
        }
    }
    Some(())
}

/// A bottle: a small hole over a deep vault, with a way out at its foot.
pub(super) fn vent(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    // A low hill has a small one: the tube at its foot has to come out.
    [1.0, 0.7, 0.5].into_iter().find_map(|k| {
        let before = d.mark();
        let made = vent_of(d, r, p, size, k);
        if made.is_none() {
            d.back_to(before);
        }
        made
    })
}

fn vent_of(d: &mut Dig, r: &mut Rng, p: &Place, size: Size, part: f32) -> Option<()> {
    let deep = part * size.of([22.0, 45.0, 85.0]) * r.range(0.85, 1.25);
    let half = deep * r.range(0.26, 0.36);
    let floor = [p.x, p.y - deep, p.z];
    let vault = Sect::slot(half, deep * 0.86)
        .prof([1.0, 0.86, 0.52, 0.16])
        .round(1.5);
    if !d.fits(floor, &vault) {
        return None;
    }
    let room = d.room(floor, half, deep * 0.86);
    d.add(room, floor, floor, vault);
    // The bear comes out at the foot of the hill: an old tube.
    let s = Sect::slot(r.range(2.0, 3.4), r.range(3.4, 5.0)).prof([0.9, 1.0, 0.9, 0.5]);
    let down = heading([-p.up[0], -p.up[1]]);
    let j = d.joint(floor, &s);
    d.inside(j, room);
    let ways: Vec<f32> = (0..9)
        .map(|i| down + (i as f32 / 2.0).ceil() * 0.4 * if i % 2 == 0 { 1.0 } else { -1.0 })
        .collect();
    // From the wall of the vault, not from its middle.
    let mut out = false;
    'out: for w in ways {
        for lift in [0.0, deep * 0.2, deep * 0.4] {
            let q = up(go(floor, w, half * 0.7), lift);
            let k = d.joint(q, &s);
            if d.exit(k, q, &[w], s, 230.0) {
                d.inside(k, room);
                out = true;
                break 'out;
            }
            d.nodes.pop();
        }
    }
    if !out {
        return None;
    }
    let neck = Sect::slot(r.range(2.0, 3.2), deep).prof([1.0, 1.0, 1.0, 1.2]);
    // The neck starts high in the vault: no air under it changes.
    if !d.pit(room, up(floor, deep * 0.6), neck) {
        return None;
    }
    d.rubble(r, floor, half * 0.55, 22, (1.0, 3.6), deep * 0.12);
    // Shelves on the wall, where the lava stood, and a side bottle.
    for k in 0..size.of([1, 3, 5]) {
        let y = deep * (0.1 + 0.13 * k as f32);
        let a = r.range(0.0, TAU);
        let at = half * (0.98 - 0.2 * y / deep);
        for i in 0..5 {
            let q = up(go(floor, a + i as f32 * 0.24, at), y + i as f32 * 0.9);
            d.block(q, [4.5, 3.2, 1.0], a + i as f32 * 0.24 + PI * 0.5, 0.0);
        }
    }
    if size == Size::Big {
        let q = go(floor, down + 2.2, half * 1.3);
        let h = deep * 0.4;
        let s = Sect::slot(h * 0.4, h).prof([1.0, 0.95, 0.65, 0.2]);
        if d.fits(q, &s) {
            let side = d.room(q, s.half, h);
            d.add(side, q, q, s);
            let l = Sect::slot(2.6, 6.0).prof([1.0, 1.0, 0.8, 0.4]);
            let (a, b) = (d.joint(floor, &l), d.joint(q, &l));
            d.way(a, b, &[(floor, l), (q, l)]);
            d.inside(a, room);
            d.inside(b, side);
        }
    }
    Some(())
}

/// A dome over a hill of tilted blocks, with a crack round it and low pockets
/// under the hill.
pub(super) fn ore_dome(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let half = size.of([9.0, 17.0, 29.0]) * r.range(0.85, 1.25);
    let high = half * r.range(0.95, 1.25);
    let tube = Sect::slot(r.range(1.5, 2.4), r.range(3.2, 4.4)).prof([1.0, 0.95, 0.9, 0.5]);
    let t = throat(r);
    let door = d.door(p, tube, t)?;
    let dome = Sect::slot(half, high)
        .prof([1.0, 0.98, 0.78, 0.22])
        .round(2.0);
    let mut c = None;
    'far: for turn in [0.0f32, 0.4, -0.4] {
        for k in 0..12 {
            let q = go(door.at, door.way + turn, half * 0.9 + k as f32 * 6.0);
            let q = up(q, -half * 0.1);
            if d.fits(q, &dome) {
                c = Some(q);
                break 'far;
            }
        }
    }
    let c = c?;
    let room = d.room(c, half, high);
    d.add(room, c, c, dome);
    let w = heading([c[0] - door.at[0], c[2] - door.at[2]]);
    let edge = up(go(c, w + PI, half * 0.93), half * 0.1);
    let j = d.joint(edge, &tube);
    d.way(door.node, j, &[(door.at, tube), (edge, tube)]);
    d.inside(j, room);
    // The hill: a cone of small rock, with large blocks on it.
    let cone = Sect::slot(half * 0.74, high * 0.42)
        .prof([1.0, 0.72, 0.42, 0.12])
        .round(1.5);
    d.pillar(up(c, -1.0), up(c, -1.0), cone);
    let n = (half * half * 0.09) as usize;
    let hill = |t: f32| high * 0.42 * (1.0 - t / 0.74).max(0.0);
    for _ in 0..n {
        let a = r.range(0.0, TAU);
        let t = r.f().max(r.f()) * 0.92;
        let big = r.range(1.3, 2.6) + half * 0.13 * r.f() * r.f();
        let q = up(go(c, a, t * half), hill(t) + big * 0.2);
        let sizes = [big, big * r.range(0.6, 0.9), big * r.range(0.35, 0.6)];
        // The beds of the blocks lean out from the middle.
        let tilt = r.range(-0.75, 0.35);
        d.block(q, sizes, a, tilt);
    }
    // The crack round the dome, where the plug of rock went down.
    let deep = half * r.range(0.35, 0.6);
    let crack = Sect::slot(r.range(1.2, 1.7), deep + 5.0).prof([0.9, 1.0, 1.0, 1.1]);
    let sides = 14;
    let from = r.range(0.0, TAU);
    let ring = |i: i32| {
        let a = from + i as f32 / sides as f32 * TAU;
        let wave = 1.0 + 0.05 * sin_cos(a * 3.0 + from).0;
        up(go(c, a, half * 1.01 * wave), -deep)
    };
    let first = d.joint(ring(0), &crack);
    d.inside(room, first);
    let steps: Vec<Step> = (0..sides - 2).map(|i| (ring(i), crack)).collect();
    let stops = d.chain(first, &steps, 4);
    // Low pockets go in under the hill from the crack.
    for (k, (node, q)) in stops.iter().enumerate() {
        let w = heading([c[0] - q[0], c[2] - q[2]]);
        let s = Sect::slot(r.range(1.6, 2.4), r.range(2.6, 3.4));
        let to = go(*q, w, half * r.range(0.35, 0.65));
        let j = d.joint(to, &s);
        d.way(*node, j, &[(*q, s), (to, s)]);
        let b = Sect::oval(r.range(3.0, 5.5), r.range(3.2, 4.6));
        let pocket = d.room(to, b.half, b.high);
        d.add(pocket, to, to, b);
        d.inside(j, pocket);
        if k == 1 {
            d.pool(up(to, 0.3), to[1] + 0.8);
        }
    }
    // A pit where the crack came up to the ground.
    let top = up(go(c, w, half * 0.5), hill(0.5));
    let s = Sect::slot(half * r.range(0.14, 0.3), 10.0).prof([1.0, 1.0, 0.9, 0.95]);
    if r.f() < 0.6 && d.ground(c) - c[1] - high < 40.0 {
        d.pit(room, up(top, high * 0.25), s);
    }
    let e = Sect::slot(1.7, 3.4);
    let at = go(c, w, half * 0.9);
    let j = d.joint(at, &e);
    if size != Size::Small && d.exit(j, at, &[w, w + 0.7, w - 0.7, w + 1.4, w - 1.4], e, 90.0) {
        d.inside(j, room);
    } else {
        d.nodes.pop();
    }
    Some(())
}

/// A great hall whose roof fell in. The day comes down through the hole on a
/// hill of broken rock, and the hall goes on into the dark all round it. High in
/// the walls, old ways that the hall cut off look down on it.
pub(super) fn sunken(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let half = size.of([11.0, 20.0, 32.0]) * r.range(0.85, 1.2);
    let high = half * r.range(0.75, 1.15);
    // The roof was thin there: that is why it fell.
    let floor = [p.x, p.y - high - r.range(3.5, 9.0), p.z];
    let dome = Sect::slot(half, high)
        .prof([1.0, 0.97, 0.84, 0.45])
        .round(2.5);
    if !d.fits_with(floor, &dome, 2.8) {
        return None;
    }
    let room = d.room(floor, half, high);
    d.add(room, floor, floor, dome);
    // The hole is not over the middle.
    let turn = r.range(0.0, TAU);
    let hole = half * r.range(0.3, 0.46);
    let under = go(floor, turn, r.range(0.05, 0.3) * half);
    let s = Sect::slot(hole.min(13.0), 0.5 * high).prof([1.05, 1.0, 1.0, 1.0]);
    if !d.pit(room, up(under, 0.55 * high), s) {
        return None;
    }
    // The roof lies under the hole: a hill, steep on one side.
    let hill_high = high * r.range(0.3, 0.5);
    let hill_wide = (1.5 * hole).min(0.72 * half);
    let lean = dir(turn + r.range(-0.8, 0.8));
    let hill = Sect::slot(hill_wide, hill_high + 1.0)
        .prof([1.0, 0.74, 0.46, 0.16])
        .round(1.2)
        .lean([lean[0] * 0.25, lean[1] * 0.25]);
    d.pillar(up(under, -1.0), up(under, -1.0), hill);
    let on = |t: f32| hill_high * (1.0 - t).max(0.0);
    let n = (6.0 + 0.8 * half) as usize;
    for _ in 0..n.min(30) {
        let t = r.f().max(r.f() * 0.8) * 1.25;
        let q = go(under, r.range(0.0, TAU), t * hill_wide);
        let big = r.range(1.1, 2.4) + 0.1 * half * r.f() * r.f();
        let sizes = [big, big * r.range(0.6, 0.95), big * r.range(0.35, 0.7)];
        d.block(
            up(q, on(t) + 0.25 * big),
            sizes,
            r.range(0.0, TAU),
            r.range(-0.5, 0.5),
        );
    }
    // Old ways in the wall: the bear looks down on the hill from there. Each one
    // ends at a bay lower down, or goes on.
    let mut way = turn + r.range(1.2, 2.0);
    for k in 0..size.of([1, 3, 4]) {
        let y = high * r.range(0.22, 0.5);
        let g = Sect::slot(r.range(1.7, 3.0), r.range(3.0, 4.6)).prof([1.0, 1.0, 0.9, 0.55]);
        let from = up(go(floor, way, 0.8 * half), y);
        let wide = half * r.range(0.35, 0.6);
        let to = up(go(floor, way + 0.25, half + wide), y * r.range(0.5, 0.9));
        way += r.range(1.1, 1.7);
        let bay = Sect::slot(wide * 0.62, wide.clamp(3.2, 9.0))
            .prof([1.0, 1.0, 0.85, 0.5])
            .round(1.0);
        if !d.fits(from, &g) || !d.fits(to, &bay) {
            continue;
        }
        let j = d.joint(from, &g);
        d.inside(j, room);
        let side = d.room(to, bay.half, bay.high);
        d.add(side, to, to, bay);
        d.way(j, side, &[(from, g), (to, g)]);
        // One of them comes down to the floor of the hall again.
        if k == 0 {
            let foot = go(floor, way - 0.5, 0.86 * half);
            if d.fits(foot, &g) {
                let low = d.joint(foot, &g);
                d.inside(low, room);
                d.way(side, low, &[(to, g), (foot, g)]);
            }
        }
    }
    // A way out over the ground, for those who do not climb.
    let out = heading([-p.up[0], -p.up[1]]);
    let e = Sect::slot(1.8, 3.6).prof([1.0, 1.0, 0.9, 0.6]);
    let at = go(floor, out, 0.85 * half);
    let j = d.joint(at, &e);
    let ways = [0.0, 0.6, -0.6, 1.2, -1.2, 2.0, -2.0].map(|a| out + a);
    if d.exit(j, at, &ways, e, 110.0) {
        d.inside(j, room);
        return Some(());
    }
    d.nodes.pop();
    // Or a straight shaft beside it, as at the bell pits.
    for k in 0..8 {
        let w = out + k as f32 * PI * 0.25;
        let q = go(floor, w, half + 9.0);
        if !d.fits(q, &e) {
            continue;
        }
        let n = d.joint(q, &e);
        if d.pit(n, q, Sect::slot(1.8, high).prof([1.0; 4])) {
            let foot = go(floor, w, 0.85 * half);
            let j = d.joint(foot, &e);
            d.inside(j, room);
            d.way(j, n, &[(foot, e), (q, e)]);
            return Some(());
        }
        d.nodes.pop();
    }
    None
}

/// The gaps between blocks that fell from a cliff and filled a hollow: up,
/// down and through, with light from many sides.
pub(super) fn blocks(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let half = size.of([5.5, 9.0, 13.0]) * r.range(0.9, 1.2);
    let high = size.of([7.0, 12.0, 18.0]) * r.range(0.9, 1.2);
    let gate = Sect::slot(r.range(2.0, 3.6), r.range(3.4, 5.0)).prof([1.0, 0.9, 0.8, 0.3]);
    let door = d.door(p, gate, 0.0)?;
    let hollow = Sect::slot(half, high)
        .prof([0.8, 1.0, 1.0, 0.75])
        .round(2.0);
    // Along the foot of the cliff.
    let along = door.way + PI * 0.5 * if r.f() < 0.5 { 1.0 } else { -1.0 };
    let mut start = None;
    for k in 0..10 {
        let q = go(door.at, door.way, half * 0.8 + k as f32 * 3.0);
        let q = up(q, (2 - k % 4) as f32 * high * 0.12);
        if d.fits(q, &hollow) {
            start = Some(q);
            break;
        }
    }
    let start = start?;
    let n = size.of([0, 6, 15]);
    // Only a thin roof of small stones lies over the blocks, so the hollow
    // goes up and down with the ground.
    let mut line: Vec<Step> = vec![(start, hollow)];
    let (mut way, mut c) = (along, start);
    let phase = r.range(0.0, TAU);
    for i in 1..=n {
        way += meander(i, 7.0, 0.5, 70.0, phase);
        let next = [0.0f32, 0.4, -0.4, 0.9, -0.9].iter().find_map(|t| {
            let mut q = go(c, way + t, 7.0);
            let want = d.on.low.at(q[0], q[2], half + 1.0) - high - 7.0;
            q[1] += (want - q[1]).clamp(-3.0, 3.0);
            d.fits(q, &hollow).then_some((q, way + t))
        });
        let Some((q, w)) = next else { break };
        (c, way) = (q, w);
        line.push((q, hollow));
    }
    if line.len() < size.of([1, 4, 7]) {
        return None;
    }
    let room = d.room(start, half, high);
    if line.len() == 1 {
        d.add(room, start, start, hollow);
    }
    for w in line.windows(2) {
        d.add(room, w[0].0, w[1].0, hollow);
    }
    // The way that stays free: from side to side, up and down.
    let lane = Sect::slot(1.5, 3.2);
    let mut path: Vec<Step> = vec![(door.at, lane)];
    for (i, (q, _)) in line.iter().enumerate() {
        let side = if i % 2 == 0 { 0.45 } else { -0.45 };
        let q = go(*q, along + PI * 0.5, half * side);
        let h = high * (0.08 + 0.5 * (0.5 + 0.5 * sin_cos(i as f32 * 1.3 + phase).0));
        path.push((up(q, h), lane));
    }
    let stops = d.chain(door.node, &path, 3);
    for s in &stops {
        d.inside(s.0, room);
    }
    // The blocks: a crooked grid, large ones low, so gaps of 2 m stay.
    let cell = size.of([4.6, 5.6, 6.6]);
    let mut k = 0;
    let (k_along, k_up) = ((half / cell).ceil() as i32, (high / cell).ceil() as i32);
    for (i, (q, _)) in line.iter().enumerate() {
        let w = match line.get(i + 1) {
            Some(b) => heading([b.0[0] - q[0], b.0[2] - q[2]]),
            None => along,
        };
        let rows = if line.len() == 1 { k_along } else { 0 };
        for a in -rows..=rows {
            for s in -k_along..=k_along {
                for y in 0..k_up {
                    k += 1;
                    let rng = &mut r.fork(1000 + k);
                    if rng.f() < 0.12 {
                        continue;
                    }
                    let c = go(*q, w, a as f32 * cell + rng.range(-1.2, 1.2));
                    let side = (s as f32 + 0.5 * (y & 1) as f32) * cell + rng.range(-0.9, 0.9);
                    let c = go(c, w + PI * 0.5, side);
                    let c = up(c, (y as f32 + 0.35) * cell + rng.range(-0.8, 0.8));
                    let big = cell * rng.range(0.42, 0.66);
                    let sizes = [big, big * rng.range(0.7, 0.95), big * rng.range(0.55, 0.85)];
                    d.block(c, sizes, rng.range(0.0, TAU), rng.range(-0.7, 0.7));
                }
            }
        }
    }
    // Light from above and more ways out between the blocks.
    let holes = size.of([1, 3, 5]);
    let mut open = 0;
    for (i, (q, _)) in line.iter().enumerate() {
        let s = Sect::slot(r.range(1.6, 3.0), 10.0).prof([0.9, 1.0, 0.9, 1.0]);
        if open < holes && i % 2 == 0 && d.pit(room, up(*q, high * 0.6), s) {
            open += 1;
        }
    }
    let out = door.way + PI;
    for &(node, q) in stops.iter().skip(1) {
        d.exit(
            node,
            q,
            &[out, out + 0.5, out - 0.5],
            Sect::slot(1.6, 3.2),
            45.0,
        );
    }
    Some(())
}

/// One slit: its steps, its joints and its height.
type Slit = (Vec<Step>, Vec<(usize, V3)>, f32);

/// Tall slits side by side along a cliff, with wedged blocks to climb on.
pub(super) fn cracks(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let g = d.on.geology;
    let half = r.range(1.15, 1.7);
    let tall = size.of([10.0, 22.0, 34.0]) * r.range(0.85, 1.25);
    let gate = Sect::slot(half, tall.min(9.0)).prof([0.9, 1.0, 0.9, 0.7]);
    let door = d.door(p, gate, 0.0)?;
    // The slits follow the crack that runs along the cliff.
    let into = dir(door.way);
    let dot = |a: [f32; 2]| (a[0] * into[0] + a[1] * into[1]).abs();
    let along = if dot(g.joints[0]) < dot(g.joints[1]) {
        g.joints[0]
    } else {
        g.joints[1]
    };
    let along = heading(along);
    let count = size.of([1, 3, 6]);
    let lean = rotate(into, 0.0).map(|v| v * r.range(-0.12, 0.12));
    let mut last = (door.node, door.at);
    let mut made: Vec<Slit> = Vec::new();
    for k in 0..count {
        let rng = &mut r.fork(k);
        let want = tall * rng.range(0.75, 1.2);
        let wide = half * rng.range(0.85, 1.4);
        // Into the hill until a slit of this height fits.
        let mut found = None;
        for m in 0..14 {
            let q = go(
                last.1,
                door.way,
                if k == 0 { 1.5 } else { 6.5 } + m as f32 * 1.5,
            );
            let q = up(q, if k == 0 { 0.0 } else { rng.range(-7.0, 7.0) });
            let s = Sect::slot(wide, want)
                .prof([0.75, 1.0, 0.95, 0.7])
                .lean(lean);
            if d.fits(q, &s) {
                found = Some((q, s));
                break;
            }
        }
        let Some((q, s)) = found else { break };
        let j = d.joint(q, &s);
        let link = Sect::slot(1.3, 5.0).prof([1.0, 1.0, 0.9, 0.5]);
        d.way(last.0, j, &[(last.1, link), (q, link)]);
        let mut whole: Vec<Step> = Vec::new();
        let mut stops = vec![(j, q)];
        for side in [0.0, PI] {
            let n = size.of([2, 5, 12]) + rng.below(5) as usize;
            let (steps, _) = d.grow(q, along + side, n, 6.0, |i| {
                (s, 0.12 * sin_cos(i as f32 * 2.1).0, rng.range(-0.9, 0.9))
            });
            if steps.len() > 1 {
                stops.extend(d.chain(j, &steps, 4));
                whole.extend(steps);
            }
        }
        if whole.is_empty() {
            break;
        }
        // Blocks that fell and stuck: bridges and rungs.
        for (i, (c, s)) in whole.iter().enumerate() {
            let rng = &mut rng.fork(i as i32 + 60);
            let mut y = rng.range(5.0, 9.0);
            while y < s.high - 3.0 {
                if rng.f() < 0.62 {
                    let b = [
                        c[0] + s.lean[0] * y + rng.range(-1.5, 1.5),
                        c[1] + y,
                        c[2] + s.lean[1] * y + rng.range(-1.5, 1.5),
                    ];
                    let big = s.half * rng.range(1.1, 1.6);
                    let sizes = [big, big * 0.85, big * rng.range(0.5, 0.8)];
                    d.block(b, sizes, along + rng.range(-0.5, 0.5), rng.range(-0.5, 0.5));
                }
                y += rng.range(4.5, 9.0);
            }
        }
        last = (j, q);
        made.push((whole, stops, want));
    }
    let long: usize = made.iter().map(|m| m.0.len()).sum();
    if made.is_empty() || long < size.of([4, 14, 34]) {
        return None;
    }
    // More links between two slits, higher up, and open ends.
    let mut open = 0;
    let out = door.way + PI;
    for k in 0..made.len() {
        let rng = &mut r.fork(700 + k as i32);
        let stops = made[k].1.clone();
        for (i, &(node, q)) in stops.iter().enumerate() {
            if let Some(next) = made.get(k + 1) {
                let near = next
                    .1
                    .iter()
                    .min_by(|a, b| flat(a.1, q).total_cmp(&flat(b.1, q)));
                if let Some(&(m, e)) = near.filter(|n| flat(n.1, q) < 26.0 && i > 0) {
                    let l = Sect::slot(1.3, rng.range(3.4, 9.0));
                    d.way(node, m, &[(q, l), (e, l)]);
                }
            }
            let most = size.of([1, 4, 7]);
            let s = Sect {
                high: rng.range(4.0, 9.0),
                lean: [0.0; 2],
                ..gate
            };
            if open < most && i > 0 {
                let end = heading([q[0] - stops[0].1[0], q[2] - stops[0].1[2]]);
                if d.exit(node, q, &[end, out], s, 48.0) {
                    open += 1;
                }
            }
        }
        // The slit is open to the sky at one place.
        let (i, tall) = (made[k].0.len() / 2, made[k].2);
        let (q, s) = made[k].0[i];
        let hole = Sect {
            high: tall,
            prof: [1.0, 1.0, 1.0, 1.3],
            half: s.half.max(1.6),
            ..s
        };
        let hole = Sect {
            lean: [0.0; 2],
            ..hole
        };
        let (node, _) = stops[stops.len() / 2];
        if d.ground(q) - q[1] < tall + 24.0 {
            let j = d.joint(q, &s);
            d.inside(node, j);
            d.pit(j, q, hole);
        }
    }
    Some(())
}

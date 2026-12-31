//! The caves that something ran through: a stream, a flood in salt, melt
//! water in ice, lava.

use super::super::build::Rng;
use super::dig::{dir, flat, go, heading, up, Dig, Sect, Step, V3};
use super::{throat, Place, Size};
use crate::detmath::sin_cos;
use std::f32::consts::{PI, TAU};

/// The turn of the heading of a meander at a step. A river bends so that its
/// heading swings like a sine.
pub(super) fn meander(i: usize, step: f32, amp: f32, long: f32, phase: f32) -> f32 {
    let at = |k: f32| amp * sin_cos(phase + k * step / long * TAU).0;
    at(i as f32) - at(i as f32 - 1.0)
}

/// Moves a place along its slope to the height `y`, if that is near.
pub(super) fn to_height(d: &Dig, p: &Place, y: f32) -> Place {
    if p.flat() {
        return *p;
    }
    let s = if p.y < y { 1.0 } else { -1.0 };
    for k in 0..30 {
        let m = s * k as f32 * 1.5;
        let q = [p.x + p.up[0] * m, 0.0, p.z + p.up[1] * m];
        let g = d.ground(q);
        if (g - y) * s >= 0.0 {
            let (u, slope) = d.on.land.uphill(q[0], q[2]);
            return Place {
                x: q[0],
                z: q[2],
                y: g,
                up: u,
                slope,
                ..*p
            };
        }
    }
    *p
}

/// A tree of tubes and canyons, with shafts, levels and a sump.
pub(super) fn stream(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    // Where the hill has two sides, the river goes right through it.
    let clear = d.mark();
    if r.f() < 0.75 {
        if super::river::river(d, &mut r.fork(3000), p, size).is_some() {
            return Some(());
        }
        d.back_to(clear);
        d.extra.beds.clear();
        d.extra.pools.clear();
    }
    let p = if size == Size::Small {
        *p
    } else {
        to_height(d, p, d.on.level_near(p.y) + 0.4)
    };
    let mouth = Sect::oval(r.range(1.8, 3.4), r.range(3.2, 6.0));
    let t = if size == Size::Small { 0.0 } else { throat(r) };
    let door = d.door(&p, mouth, t)?;
    let reaches = size.of([2, 5, 13]);
    let (mut at, mut way, mut node) = (door.at, door.way, door.node);
    let mut length = 0.0;
    // The joints of the main way: (node, floor, heading).
    let mut stops: Vec<(usize, V3, f32)> = Vec::new();
    let mut last = 9;
    let sump = (size != Size::Small && r.f() < 0.6).then(|| 2 + r.below(2) as usize);
    for k in 0..reaches {
        let kind = loop {
            let c = r.pick(&[1.0, 1.5, 1.5, 0.8]);
            if c != last {
                break c;
            }
        };
        last = kind;
        let n = 4 + r.below(5) as usize;
        let phase = r.range(0.0, TAU);
        let (amp, long) = (r.range(0.7, 1.4), r.range(45.0, 80.0));
        let rise = r.range(0.0, 0.05) * 7.0;
        let rng = &mut r.fork(k as i32 * 10);
        let wide = rng.range(1.3, 2.2);
        let tall = rng.range(9.0, 26.0);
        let lean = dir(rng.range(0.0, TAU)).map(|v| v * rng.range(0.0, 0.25));
        // A dip under the water level: a sump that the bear swims through.
        let dip = sump == Some(k);
        let half = rng.range(2.4, 4.6);
        let pick = |i: usize| {
            let t = i as f32 / n as f32;
            let swell = 1.0 + 0.3 * sin_cos(t * 9.0 + phase).0;
            if dip || kind == 0 {
                Sect::oval(half * swell, (half * 1.35 * swell).max(3.2))
            } else {
                // The canyon starts and ends lower.
                let h = tall * (0.55 + 0.45 * (4.0 * t * (1.0 - t)).min(1.0));
                Sect::slot(wide * swell, h)
                    .lean(lean)
                    .prof([0.85, 1.0, 0.75, 0.95])
            }
        };
        let (steps, w) = {
            let try_h = |f: f32| {
                d.grow(at, way, n, 7.0, |i| {
                    let mut s = pick(i);
                    s.high = (s.high * f).max(3.2);
                    let sink = if dip {
                        let bow = |i: usize| -7.0 * sin_cos(PI * i as f32 / n as f32).0;
                        bow(i) - bow(i.saturating_sub(1))
                    } else {
                        rise
                    };
                    (s, meander(i, 7.0, amp, long, phase), sink)
                })
            };
            // A lower canyon where the hill is thin.
            let a = try_h(1.0);
            if a.0.len() > 3 {
                a
            } else {
                try_h(0.35)
            }
        };
        if steps.len() < 3 {
            break;
        }
        let end = steps[steps.len() - 1];
        let next = d.joint(end.0, &end.1);
        let e = d.way(node, next, &steps);
        if dip && steps.len() == n + 1 {
            let low = steps[n / 2].0;
            d.pool(up(low, 0.5), at[1] + 0.5);
        }
        // The old tube still runs over the canyon: a way for a climber.
        if !dip && kind != 0 && rng.f() < 0.65 {
            let tube: Vec<Step> = steps
                .iter()
                .map(|(q, s)| {
                    let t = Sect::oval(wide + 1.7, 4.0);
                    (up(*q, s.high - 2.2), t)
                })
                .collect();
            if tube.iter().all(|(q, s)| d.fits(*q, s)) {
                d.along(e, &tube);
            }
        }
        length += flat(steps[0].0, end.0);
        (at, way, node) = (end.0, w, next);
        stops.push((node, at, way));
    }
    if length < size.of([12.0, 60.0, 120.0]) {
        return None;
    }
    // A room of fallen blocks where two ways meet.
    for (k, &(n, q, w)) in stops.iter().enumerate() {
        let rng = &mut r.fork(500 + k as i32);
        if k % 3 == 1 && rng.f() < 0.8 {
            let (h, high) = (rng.range(7.0, 13.0), rng.range(8.0, 15.0));
            let s = Sect::slot(h, high).prof([1.0, 1.0, 0.8, 0.35]).round(2.0);
            if d.fits(q, &s) {
                let room = d.room(q, h, high);
                d.add(room, q, q, s);
                d.inside(n, room);
                d.rubble(rng, q, h * 0.95, 9 + (h * 1.2) as usize, (1.2, 3.4), 2.5);
            }
        }
        // Side ways.
        for side in [1.0f32, -1.0] {
            if size == Size::Small && k > 0 || rng.f() > 0.62 {
                continue;
            }
            let turn = side * rng.range(0.9, 1.6);
            side_way(d, rng, n, q, w + turn, size);
        }
    }
    // The upper level: a wide dry tube one stand higher.
    if size != Size::Small {
        let levels = 1 + (size == Size::Big && d.on.geology.stands > 1) as i32;
        for k in 0..levels {
            let rng = &mut r.fork(900 + k);
            let Some(&(n, q, w)) = stops.get(1 + 2 * k as usize) else {
                break;
            };
            upper_level(d, rng, n, q, w, size);
        }
        // The far end can come out on the other side of the hill.
        let s = Sect::oval(1.8, 3.4);
        d.exit(node, at, &[way, way + 0.6, way - 0.6], s, 90.0);
    }
    Some(())
}

/// A side way of a stream cave. It ends in a shaft, a room or the day.
pub(super) fn side_way(d: &mut Dig, r: &mut Rng, from: usize, at: V3, way: f32, size: Size) {
    let half = r.range(1.2, 2.0);
    let high = r.range(3.0, 9.0);
    let s = if high > 5.0 {
        Sect::slot(half, high).prof([0.9, 1.0, 0.8, 0.9])
    } else {
        Sect::oval(half + 0.4, high.max(3.0))
    };
    let n = size.of([4, 7, 11]) + r.below(5) as usize;
    let (phase, rise) = (r.range(0.0, TAU), r.range(0.02, 0.12) * 6.0);
    let (steps, w) = d.grow(at, way, n, 6.0, |i| {
        (s, meander(i, 6.0, 0.9, 38.0, phase), rise)
    });
    if steps.len() < 4 {
        return;
    }
    let end = steps[steps.len() - 1].0;
    let node = d.joint(end, &s);
    d.way(from, node, &steps);
    match r.pick(&[1.6, 1.0, 1.0]) {
        // A shaft like a dome, or up to the day.
        0 => {
            let w = r.range(2.2, 5.5);
            let tall = r.range(12.0, 45.0);
            let s = Sect::slot(w, tall).prof([1.0, 0.95, 0.85, 0.5]);
            let y = d.ground(end);
            if y - end[1] < 60.0 && r.f() < 0.75 {
                let s = Sect {
                    prof: [1.0, 0.9, 0.8, 0.8],
                    ..s
                };
                if d.pit(node, end, s) {
                    return;
                }
            }
            if d.fits(end, &s) {
                d.shaft(node, end, end[1] + tall, s);
            }
        }
        1 => {
            d.exit(node, end, &[w, w + 0.7, w - 0.7, w + 1.4, w - 1.4], s, 60.0);
        }
        _ => {
            let (h, high) = (r.range(4.0, 8.0), r.range(4.0, 8.0));
            let s = Sect::oval(h, high);
            if d.fits(end, &s) {
                let room = d.room(end, h, high);
                d.add(room, end, end, s);
                d.inside(node, room);
            }
        }
    }
}

/// A dry tube over the stream, with a shaft up to it.
fn upper_level(d: &mut Dig, r: &mut Rng, from: usize, at: V3, way: f32, size: Size) {
    let step_up = d.on.geology.stand_m.min(30.0);
    let s = Sect::oval(r.range(3.6, 6.0), r.range(4.5, 7.0));
    let shaft = Sect::slot(r.range(1.8, 3.0), step_up);
    let floor = up(at, step_up);
    if !d.fits(floor, &s) {
        return;
    }
    let top = d.shaft(from, at, floor[1] + 2.0, shaft);
    let hub = d.joint(floor, &s);
    d.way(top, hub, &[(floor, s), (go(floor, way, 0.5), s)]);
    for turn in [1.2f32, 1.2 + PI] {
        let n = size.of([4, 9, 16]) + r.below(6) as usize;
        let phase = r.range(0.0, TAU);
        let (steps, w) = d.grow(floor, way + turn, n, 8.0, |i| {
            let swell = 1.0 + 0.25 * sin_cos(i as f32 * 0.9 + phase).0;
            let s = Sect {
                half: s.half * swell,
                high: s.high * swell,
                ..s
            };
            (s, meander(i, 8.0, 0.8, 90.0, phase), 0.0)
        });
        if steps.len() < 4 {
            continue;
        }
        let end = steps[steps.len() - 1].0;
        let node = d.joint(end, &s);
        d.way(hub, node, &steps);
        for q in steps.iter().skip(2).step_by(3) {
            let c = q.0;
            d.rubble(r, c, s.half * 0.9, 3, (0.9, 2.3), 0.0);
        }
        d.exit(node, end, &[w, w + 0.6, w - 0.6, w + 1.2, w - 1.2], s, 70.0);
    }
}

/// Salt: a narrow canyon that winds hard, with holes to the sky, then a vast
/// low hall with a flat roof.
pub(super) fn salt(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let half = r.range(1.2, 1.9);
    let tall = size.of([5.0, 12.0, 16.0]) + r.range(0.0, 8.0);
    let mouth = Sect::slot(half, tall.min(9.0)).prof([1.0, 0.8, 1.1, 0.7]);
    let door = d.door(p, mouth, 0.0)?;
    // The longest known one goes on for 10 km: also a small one winds on.
    let n = size.of([17, 36, 46]) + r.below(10) as usize;
    let (amp, long, phase) = (r.range(1.2, 1.7), r.range(38.0, 60.0), r.range(0.0, TAU));
    let lean = dir(r.range(0.0, TAU)).map(|v| v * 0.15);
    let fall = r.range(-0.06, 0.03) * 4.0;
    let (steps, way) = d.grow(door.at, door.way, n, 4.0, |i| {
        let t = i as f32 / n as f32;
        let h = mouth.high + (tall - mouth.high) * (t * 4.0).min(1.0);
        let s = Sect::slot(half * (1.0 + 0.3 * sin_cos(i as f32 * 0.8).0), h)
            .prof([1.1, 0.75, 1.15, 0.7])
            .lean(lean);
        (s, meander(i, 4.0, amp, long, phase), fall)
    });
    if steps.len() < size.of([5, 12, 14]) {
        return None;
    }
    let end = steps[steps.len() - 1].0;
    let stops = d.chain(door.node, &steps, 5);
    let node = stops[stops.len() - 1].0;
    // Holes in the roof of the canyon.
    let holes = size.of([1, 2, 3]);
    for k in 0..holes {
        let (n, q) = stops[(k * 2 + 1) * stops.len() / (holes * 2 + 1)];
        let s = Sect::slot(r.range(1.8, 3.4), 10.0).prof([0.7, 0.9, 1.0, 1.0]);
        d.pit(n, q, s);
    }
    if size == Size::Small {
        let s = Sect::slot(r.range(5.0, 8.0), 3.4);
        if d.fits(end, &s) {
            let room = d.room(end, s.half, s.high);
            d.add(
                room,
                go(end, way, s.half * 0.6),
                go(end, way, s.half * 0.6),
                s,
            );
            d.inside(node, room);
        }
        return Some(());
    }
    // The hall: overlapping wide parts with one flat roof.
    let high = r.range(4.5, 7.0);
    let parts = size.of([2, 6, 16]);
    let floor = end;
    let mut hall: Vec<(V3, V3, f32)> = Vec::new();
    let (mut c, mut w) = (floor, way);
    for _ in 0..parts * 3 {
        let half = r.range(9.0, 19.0);
        let s = Sect::slot(half, high).round(1.2);
        let q = go(c, w, half * r.range(0.7, 1.1));
        let q2 = go(q, w + r.range(-1.2, 1.2), r.range(5.0, 25.0));
        if d.fits(q, &s) && d.fits(q2, &s) {
            hall.push((q, q2, half));
            c = q2;
            w += r.range(-0.8, 0.8);
        } else {
            w += r.range(0.8, 2.2);
        }
        if hall.len() >= parts {
            break;
        }
    }
    if hall.len() < 2 {
        return None;
    }
    let room = d.room(floor, hall[0].2 * 1.6, high);
    d.inside(node, room);
    for (a, b, half) in &hall {
        let s = Sect::slot(*half, high).round(1.2);
        d.add(room, *a, *b, s);
    }
    let first = hall[0].0;
    d.nodes[room].pos[0] = first[0];
    d.nodes[room].pos[2] = first[2];
    // The way into the hall.
    let to = d.joint(first, &Sect::slot(2.0, 4.0));
    d.way(
        node,
        to,
        &[(end, Sect::slot(2.0, 4.0)), (first, Sect::slot(2.6, 4.0))],
    );
    d.inside(to, room);
    d.rough_floor(room, 0.5);
    // Shafts from the roof to the day, and more ways out.
    let mut open = 0;
    for (k, (a, b, half)) in hall.iter().enumerate() {
        let rng = &mut r.fork(70 + k as i32);
        for t in [0.2, 0.8] {
            let q = [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
            let q = go(q, rng.range(0.0, TAU), half * 0.4);
            let s = Sect::slot(rng.range(1.8, 5.0), 12.0).prof([1.1, 1.0, 0.8, 0.8]);
            if open < 5 && rng.f() < 0.6 && d.ground(q) - q[1] < 65.0 && d.pit(room, q, s) {
                open += 1;
                d.rubble(rng, q, s.half * 1.3, 4, (0.8, 1.8), 1.2);
            }
        }
        // A pillar of salt here and there.
        let q = go(*b, rng.range(0.0, TAU), half * 0.5);
        let s = Sect::slot(rng.range(1.6, 3.0), high + 1.0).prof([1.3, 0.8, 0.8, 1.5]);
        d.pillar(up(q, -0.5), up(q, -0.5), s);
        let e = Sect::slot(rng.range(1.4, 5.0), rng.range(3.0, 4.2));
        let j = d.joint(*b, &e);
        let w = rng.range(0.0, TAU);
        if d.exit(j, *b, &[w, w + 1.6, w + 3.1, w + 4.7], e, 80.0) {
            d.inside(j, room);
        } else {
            d.nodes.pop();
        }
    }
    Some(())
}

/// Ice: a deep round shaft down to a canyon that winds to the foot of the
/// slope. Smooth walls.
pub(super) fn ice(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    d.rough = 0.8;
    let deep = size.of([14.0, 30.0, 58.0]) + r.range(0.0, 22.0);
    let floor = [p.x, p.y - deep, p.z];
    let half = r.range(1.3, 2.1);
    let tall = size.of([5.0, 9.0, 12.0]) + r.range(0.0, 6.0);
    let s = Sect::slot(half, tall).prof([0.8, 1.15, 0.8, 0.35]);
    let shaft_r = r.range(2.5, 3.5) + size.of([0.0, 1.0, 2.5]);
    // The plunge room under the shaft.
    let foot = Sect::slot(shaft_r + 2.5, 8.0).prof([0.8, 1.0, 0.9, 0.7]);
    if !d.fits(floor, &foot) {
        return None;
    }
    let room = d.room(up(floor, -2.0), foot.half, 9.0);
    d.add(
        room,
        up(floor, -2.0),
        up(floor, -2.0),
        Sect { high: 10.0, ..foot },
    );
    let j = d.joint(floor, &foot);
    d.inside(j, room);
    if size != Size::Small {
        d.pool(up(floor, -1.6), floor[1] - 0.3);
    }
    let tube = Sect::slot(shaft_r, deep).prof([1.0, 0.85, 1.0, 1.15]);
    if !d.pit(room, up(floor, -1.0), tube) {
        return None;
    }
    // The canyon runs down and out, with small steps.
    let down = heading([-p.up[0], -p.up[1]]);
    let n = size.of([14, 36, 96]);
    let (amp, long, phase) = (r.range(1.3, 1.7), r.range(40.0, 58.0), r.range(0.0, TAU));
    let steps_at = 8 + r.below(5) as usize;
    let (steps, way) = d.grow(floor, down, n, 4.0, |i| {
        let fall = if i % steps_at == steps_at - 1 {
            -2.6
        } else {
            -0.12
        };
        let swell = 1.0 + 0.25 * sin_cos(i as f32 * 0.7).0;
        (
            Sect {
                half: half * swell,
                ..s
            },
            meander(i, 4.0, amp, long, phase),
            fall,
        )
    });
    if steps.len() < 7 {
        return None;
    }
    // Where the slope cuts it, it comes out. It looks from the far end back.
    let mut stops = vec![(j, steps[0].0)];
    stops.extend(d.chain(j, &steps, 10));
    let mut out = false;
    let low = Sect { high: 4.5, ..s };
    for &(node, at) in stops.iter().rev().take(4) {
        if d.exit(
            node,
            at,
            &[way, down, down + 0.6, down - 0.6, way + 0.8],
            low,
            90.0,
        ) {
            out = true;
            break;
        }
    }
    if !out && size != Size::Small {
        return None;
    }
    // A second shaft over the canyon, and a crevasse across it.
    if size != Size::Small && stops.len() > 2 {
        let (node, at) = stops[stops.len() / 2];
        d.pit(
            node,
            at,
            Sect::slot(r.range(2.0, 4.0), 10.0).prof([1.0, 0.8, 1.0, 1.1]),
        );
        let across = way + PI * 0.5;
        for side in [0.0, PI] {
            let c = Sect::slot(1.3, tall * 1.6).prof([0.8, 1.0, 1.0, 0.8]);
            let (steps, _) = d.grow(at, across + side, 7, 5.0, |i| (c, 0.03 * i as f32, 0.6));
            if steps.len() > 3 {
                let end = d.joint(steps[steps.len() - 1].0, &c);
                d.way(node, end, &steps);
            }
        }
    }
    Some(())
}

/// One long tube down the slope, with benches, steps, holes in the roof and a
/// gallery over it.
pub(super) fn lava_tube(d: &mut Dig, r: &mut Rng, p: &Place, size: Size) -> Option<()> {
    let half = size.of([3.0, 4.6, 6.0]) + r.range(0.0, 2.5);
    let high = half * r.range(1.15, 1.5);
    let n = size.of([8, 24, 64]);
    const STEP: f32 = 9.0;
    let prof = [0.9, 1.0, 0.88, 0.5];
    let s = Sect::slot(half, high).prof(prof).round(half * 0.4);
    let cover = r.range(6.5, 9.0);
    // The floor follows the ground, but it never rises.
    let mut way = heading([-p.up[0], -p.up[1]]);
    let mut at = [p.x, 0.0, p.z];
    let floor_at = |d: &Dig, q: V3| d.on.low.at(q[0], q[2], half + 2.0) - high - cover;
    at[1] = floor_at(d, at);
    let mut steps: Vec<Step> = vec![(at, s)];
    // Where a fall of lava is: the step after which the floor drops.
    let mut falls: Vec<usize> = Vec::new();
    let (phase, every) = (r.range(0.0, TAU), 5 + r.below(4) as usize);
    let shift = r.below(4) as usize;
    for i in 1..=n {
        let swell = 1.0 + 0.18 * sin_cos(i as f32 * 0.55).0;
        // It winds, as all that flows.
        way += 0.8 * meander(i, STEP, 0.75, 150.0, phase);
        // At a fall the lava ate into its bed: a step of a few metres.
        let sunk = d.on.low.at(at[0], at[2], half) - at[1] - high;
        let ate = if size != Size::Small && (i + shift).is_multiple_of(every) && sunk < cover + 16.0
        {
            r.range(4.0, 8.5)
        } else {
            0.0
        };
        let best = [0.0f32, 0.3, -0.3, 0.6, -0.6, 0.95, -0.95]
            .into_iter()
            .filter_map(|t| {
                let q = go(at, way + t, STEP);
                if !d.on.deep_at(q[0], q[2], half + 10.0) || d.wet(q, half + 3.0) {
                    return None;
                }
                let y = floor_at(d, q).min(at[1] - 0.25 - ate);
                let drop = at[1] - y;
                // It likes to go gently down, and straight on.
                let cost =
                    (drop - 0.6 - ate).abs() + 2.2 * t.abs() + if drop > 11.0 { 60.0 } else { 0.0 };
                (cost < 50.0).then_some((cost, t, [q[0], y, q[2]]))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, t, q)) = best else { break };
        way += t * 0.8;
        if at[1] - q[1] > 3.4 {
            falls.push(steps.len() - 1);
        }
        at = q;
        let s = Sect {
            half: half * swell,
            high: high * swell.min(1.0),
            ..s
        };
        steps.push((q, s));
    }
    if steps.len() < size.of([5, 12, 22]) {
        return None;
    }
    // The parts between the falls are gentle: the drop is at one place, and
    // the roof stays high over it.
    let mut parts: Vec<Vec<Step>> = Vec::new();
    let mut part: Vec<Step> = Vec::new();
    for (i, st) in steps.iter().enumerate() {
        part.push(*st);
        if falls.contains(&i) && i + 1 < steps.len() {
            parts.push(std::mem::take(&mut part));
            // The lower part starts under the lip.
            let mut q = steps[i + 1];
            q.0 = [st.0[0], q.0[1], st.0[2]];
            q.1.high = st.0[1] - q.0[1] + st.1.high * 0.9;
            q.1.half *= 1.25;
            part.push(q);
        }
    }
    parts.push(part);
    let mut nodes: Vec<(usize, V3, f32)> = Vec::new();
    let mut before: Option<usize> = None;
    for steps in &parts {
        if steps.len() < 2 {
            continue;
        }
        let first = d.joint(steps[0].0, &steps[0].1);
        if let Some(b) = before {
            d.inside(b, first);
        }
        let mut from = first;
        let mut i = 0;
        while i + 1 < steps.len() {
            let j = (i + 7).min(steps.len() - 1);
            let next = d.joint(steps[j].0, &steps[j].1);
            let e = d.way(from, next, &steps[i..=j]);
            // A channel in the middle leaves a bench at both walls.
            let gutter: Vec<Step> = steps[i..=j]
                .iter()
                .map(|(q, s)| (up(*q, -1.5), Sect::slot(s.half * 0.45, 3.0)))
                .collect();
            if half > 3.0 {
                d.along(e, &gutter);
            }
            let w = heading([steps[j].0[0] - steps[i].0[0], steps[j].0[2] - steps[i].0[2]]);
            nodes.push((next, steps[j].0, w));
            (from, i) = (next, j);
        }
        before = Some(from);
    }
    // The flow split round an island and met again.
    let mut braids = 0;
    for k in 0..nodes.len().saturating_sub(2) {
        let rng = &mut r.fork(140 + k as i32);
        let ((a, p, _), (b, q, _)) = (nodes[k], nodes[k + 2]);
        if braids >= size.of([0, 2, 4]) || rng.f() < 0.4 || (p[1] - q[1]).abs() > 9.0 {
            continue;
        }
        let g = Sect::slot(half * rng.range(0.5, 0.8), high * 0.7).prof(prof);
        let side = heading([q[0] - p[0], q[2] - p[2]]) + if rng.f() < 0.5 { 1.57 } else { -1.57 };
        let wide = rng.range(18.0, 34.0);
        let line: Vec<Step> = (0..=12)
            .map(|i| {
                let t = i as f32 / 12.0;
                let c = [0, 1, 2].map(|j| p[j] + (q[j] - p[j]) * t);
                (go(c, side, wide * sin_cos(PI * t).0), g)
            })
            .collect();
        if line.iter().all(|(c, s)| d.fits(*c, s)) {
            d.way(a, b, &line);
            braids += 1;
        }
    }
    // Holes in the roof with a cone of blocks under them.
    let holes = size.of([1, 3, 5]);
    let mut made = 0;
    let gap = (nodes.len() / holes).max(1);
    for (k, &(node, at, w)) in nodes.iter().enumerate() {
        let rng = &mut r.fork(40 + k as i32);
        if made < holes && k % gap == 0 {
            let s = Sect::slot(rng.range(0.55, 1.0) * half, high).prof([1.0, 1.0, 0.95, 0.9]);
            if d.pit(node, at, s) {
                made += 1;
                let side = go(at, w + PI * 0.5, half * 0.35);
                d.rubble(rng, side, half * 0.8, 12, (0.9, 2.6), high * 0.35);
            }
        } else if rng.f() < 0.45 && size != Size::Small {
            // An older tube beside it, higher: its floor is a balcony.
            let g = Sect::slot(half * 0.55, high * 0.55).prof(prof);
            let q = up(at, high * 0.55);
            let side = if rng.f() < 0.5 { 0.7 } else { -0.7 };
            let (steps, _) = d.grow(q, w + side, 9, 7.0, |i| {
                (g, if i < 4 { 0.0 } else { -side * 0.35 }, -0.2)
            });
            if steps.len() > 4 {
                let end = steps[steps.len() - 1].0;
                let e = d.joint(end, &g);
                d.way(node, e, &steps);
                d.exit(e, end, &[w + side, w + side * 2.0], g, 50.0);
            }
        }
    }
    // The upper end and the toe.
    let (last, q, w) = nodes[nodes.len() - 1];
    let toe = Sect {
        high: high * 0.8,
        ..s
    };
    let out = d.exit(last, q, &[w, w + 0.6, w - 0.6, w + 1.2, w - 1.2], toe, 70.0);
    (out || made > 0).then_some(())
}

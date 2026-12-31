//! Rooms that fell in (2026-12-31).
//!
//! Where ways at two or three heights pass close to each other, the rock between
//! them is thin, and in the end it breaks. What is left is the largest kind of
//! room that there is: a tall space with the old ways as windows and balconies in
//! its walls, a hill of blocks as high as a house in the middle, and the water of
//! the lowest way at the foot of the hill. If the roof broke up to the day too, a
//! shaft of light comes in over the hill. (Hang Son Doong in Vietnam and the
//! Sarawak Chamber are such rooms.)
//!
//! The room has no single floor. Its parts stand beside each other at their own
//! heights, so each has a shelf over the next one, and a ledge goes round along
//! the wall from level to level.

use super::super::build::Rng;
use super::super::forms::PoolPlan;
use super::super::NodeKind;
use super::deep::way_of;
use super::dig::{closes, dir, flat, go, heading, tunnels, up, Dig, Sect, Step, V3};
use super::Size;
use crate::detmath::sin_cos;
use std::f32::consts::{PI, TAU};

/// Two ways are on different levels from this difference on, in metres.
const LEVEL_M: f32 = 9.0;
/// A way at most this far from the wall of the room breaks into it.
const REACH_M: f32 = 34.0;
/// The steepest way to a balcony, and the steepest ledge (rise by run).
const LINK_SLOPE: f32 = 0.55;
const LEDGE_SLOPE: f32 = 0.42;
/// The day comes in if the rock over the room is thinner than this, in metres.
const DAY_M: f32 = 58.0;
/// How many old ways open into one room at most.
const MOST_WINDOWS: usize = 7;
/// How many places get a try.
const TRIES: usize = 60;

/// A place in a way that can break into the room: its node and its floor.
#[derive(Clone, Copy)]
struct Window {
    node: usize,
    at: V3,
}

/// A plan of the room before it is dug.
struct Plan {
    /// The middle of the lowest floor.
    c: V3,
    half: f32,
    high: f32,
    windows: Vec<Window>,
    score: f32,
}

/// The parts of the room: the ends of its line, and its section.
fn parts(p: &Plan, axis: f32, turn: f32) -> [(V3, V3, Sect); 3] {
    let (c, half, high) = (p.c, p.half, p.high);
    let part = |off: f32, a: f32, from: f32, long: f32, wide: f32, tall: f32, top: f32| {
        let m = up(go(c, a, off * half), from * high);
        let s = Sect::slot(wide * half, tall * high)
            .prof([1.0, 1.04, 0.9, top])
            .round(1.6);
        (
            go(m, axis, -0.5 * long * half),
            go(m, axis, 0.5 * long * half),
            s,
        )
    };
    [
        part(0.0, axis, 0.0, 0.5, 0.86, 0.62, 0.7),
        part(0.42, turn, 0.24, 0.45, 0.8, 0.62, 0.55),
        part(0.4, turn + PI, 0.47, 0.3, 0.66, 0.53, 0.3),
    ]
}

/// Looks for the place where the most levels come together.
fn plans(d: &Dig, r: &mut Rng, size: Size) -> Vec<Plan> {
    let doors: Vec<usize> = d.mouths.iter().map(|m| m.node).collect();
    let all: Vec<Window> = d
        .nodes
        .iter()
        .enumerate()
        .filter(|(i, _)| !doors.contains(i))
        .map(|(node, n)| {
            let y = match n.kind {
                NodeKind::Chamber => n.floor_y,
                _ => n.pos[1] - n.radius_m,
            };
            Window {
                node,
                at: [n.pos[0], y, n.pos[2]],
            }
        })
        .collect();
    let mut out = Vec::new();
    for w in &all {
        for _ in 0..2 {
            let half = size.of([10.0, r.range(13.0, 20.0), r.range(19.0, 34.0)]);
            let high = half * r.range(1.5, 2.5);
            let a = r.range(0.0, TAU);
            let far = half + r.range(-0.3, 1.0) * 0.6 * REACH_M;
            let c = up(go(w.at, a, far), -r.range(0.0, 0.6) * high);
            // One window for each level, the nearest first.
            let mut near: Vec<(f32, Window)> = all
                .iter()
                .map(|v| (flat(v.at, c), *v))
                .filter(|(far, v)| {
                    let y = v.at[1] - c[1];
                    *far < half + REACH_M && y > -3.0 && y < 0.8 * high
                })
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut windows: Vec<Window> = Vec::new();
            for (_, v) in &near {
                // Two on one level are on two sides of the room.
                let apart = |o: &Window| {
                    let side = |w: &Window| [w.at[0] - c[0], w.at[2] - c[2]];
                    let (a, b) = (side(o), side(v));
                    let dot = a[0] * b[0] + a[1] * b[1];
                    (o.at[1] - v.at[1]).abs() > LEVEL_M
                        || dot < 0.2 * a[0].hypot(a[1]) * b[0].hypot(b[1])
                };
                if windows.len() < MOST_WINDOWS && windows.iter().all(apart) {
                    windows.push(*v);
                }
            }
            if windows.is_empty() {
                continue;
            }
            // A room with the day in it is a better one.
            let over = d.ground(c) - c[1] - high;
            if over < 9.0 {
                continue;
            }
            let day = if over < DAY_M { 1.2 } else { 0.0 };
            let low = windows.iter().map(|w| w.at[1]).fold(f32::MAX, f32::min);
            let top = windows.iter().map(|w| w.at[1]).fold(f32::MIN, f32::max);
            let levels = (top - low) / (0.5 * high);
            let score = 0.6 * windows.len() as f32 + 1.5 * levels + day + 0.8 * r.f();
            out.push(Plan {
                c,
                half,
                high,
                windows,
                score,
            });
        }
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out.truncate(TRIES);
    out
}

/// Digs one fallen room into a cave that is there already. True if one fits.
pub(super) fn collapse(d: &mut Dig, r: &mut Rng, size: Size) -> bool {
    for p in plans(d, r, size) {
        let axis = heading(d.on.geology.joints[r.below(2) as usize]);
        let turn = axis + PI * 0.5 + r.range(-0.5, 0.5) + if r.f() < 0.5 { PI } else { 0.0 };
        let parts = parts(&p, axis, turn);
        if parts.iter().all(|(a, b, s)| d.fits(*a, s) && d.fits(*b, s)) {
            dig(d, r, &p, &parts, turn);
            return true;
        }
    }
    false
}

/// Where the ray from the middle to the heading `a` leaves the room at the
/// height `y`, in metres from the middle.
fn wall(parts: &[(V3, V3, Sect)], c: V3, a: f32, y: f32) -> f32 {
    let u = dir(a);
    let mut far = 0.0f32;
    let mut t = 0.0;
    while t < 90.0 {
        let q = [c[0] + u[0] * t, y, c[2] + u[1] * t];
        let inside = parts.iter().any(|(a, b, s)| {
            let up = (y - a[1]) / s.high;
            (0.0..0.95).contains(&up)
                && super::super::build::seg_dist(
                    [q[0], 0.0, q[2]],
                    [a[0], 0.0, a[2]],
                    [b[0], 0.0, b[2]],
                ) < s.half * 0.97
        });
        if inside {
            far = t;
        }
        t += 1.0;
    }
    far
}

fn dig(d: &mut Dig, r: &mut Rng, p: &Plan, parts: &[(V3, V3, Sect)], turn: f32) {
    let (c, half, high) = (p.c, p.half, p.high);
    let room = d.room(c, half, high);
    for (a, b, s) in parts {
        d.add(room, *a, *b, *s);
    }
    d.rough_floor(room, 0.5);
    // The middle of its air is over the hill.
    d.nodes[room].pos[1] = c[1] + 0.6 * high;
    d.nodes[room].half_height_m = 0.4 * high;

    // The windows: each old way gets a balcony in the wall, at its own height.
    let mut stops: Vec<(usize, V3, f32)> = Vec::new();
    for w in &p.windows {
        let far = flat(w.at, c);
        let a = heading([w.at[0] - c[0], w.at[2] - c[2]]);
        let y = w.at[1].max(c[1]);
        let edge = wall(parts, c, a, y + 1.5);
        let low = y - c[1] < 2.0;
        let wide = r.range(3.0, 5.5) * (half / 22.0).clamp(0.7, 1.3);
        let tall = (wide * r.range(1.0, 1.6)).max(4.0);
        let foot = [0, 1, 2].map(|k| go(c, a, edge + if low { -2.0 } else { 0.35 * wide })[k]);
        let foot = [foot[0], y, foot[2]];
        if edge < 3.0 {
            continue;
        }
        let nook = Sect::slot(wide, tall).prof([1.0, 1.0, 0.9, 0.5]);
        if far < edge + 2.0 {
            // The way went through the room: its broken ends are windows already.
            d.inside(room, w.node);
            continue;
        }
        let (s, _) = way_of(d, r, w.at);
        let s = Sect {
            half: s.half.min(wide),
            high: s.high.min(7.0),
            ..s
        };
        let long = flat(w.at, foot);
        if (w.at[1] - y).abs() > LINK_SLOPE * long {
            continue;
        }
        let k = (long / 5.0).ceil().max(2.0) as usize;
        let bend = r.range(-0.18, 0.18) * long;
        let steps: Vec<Step> = (0..=k)
            .map(|i| {
                let t = i as f32 / k as f32;
                let q = [0, 1, 2].map(|k| w.at[k] + (foot[k] - w.at[k]) * t);
                (go(q, a + PI * 0.5, bend * sin_cos(PI * t).0), s)
            })
            .collect();
        if !d.fits(foot, &nook) || !steps.iter().all(|(q, s)| d.fits(*q, s)) {
            continue;
        }
        let stop = d.joint(foot, &s);
        d.way(w.node, stop, &steps);
        d.add(room, foot, foot, nook);
        d.inside(room, stop);
        // What is left of the old floor sticks out over the room.
        if !low {
            let lip = go(up(foot, -0.9), a, -0.75 * wide);
            d.block(
                lip,
                [wide * 0.95, wide * 0.8, r.range(0.8, 1.3)],
                a + r.range(-0.3, 0.3),
                r.range(-0.06, 0.06),
            );
        }
        stops.push((stop, foot, a));
    }

    // A ledge goes round along the wall from one balcony to the next.
    stops.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
    // (On the side away from the hill, which covers the floor on its own side.)
    let low = turn + PI + r.range(-1.1, 1.1);
    let floor = go(c, low, wall(parts, c, low, c[1] + 1.5) - 1.0);
    let foot = d.joint(floor, &Sect::slot(2.2, 4.0));
    d.inside(room, foot);
    let mut from = (foot, floor, low);
    for to in stops {
        if to.1[1] - from.1[1] > 4.0 {
            ledge(d, r, parts, c, from, to);
        }
        from = to;
    }

    hill(d, r, p, parts, turn);

    // The lowest way brought water: it stands beside the hill.
    let side = turn + PI + r.range(-0.7, 0.7);
    let q = go(c, side, 0.62 * half);
    d.extra.pools.push(PoolPlan {
        at: up(q, 0.6),
        level: c[1] + r.range(1.6, 0.05 * high + 2.2),
        gour: None,
        note: "a lake in a room that fell in",
        lake: None,
    });
}

/// A ledge in the wall that goes up from one balcony to another: open to the
/// room on its inner side.
fn ledge(
    d: &mut Dig,
    r: &mut Rng,
    parts: &[(V3, V3, Sect)],
    c: V3,
    from: (usize, V3, f32),
    to: (usize, V3, f32),
) {
    let rise = to.1[1] - from.1[1];
    let short = (to.2 - from.2 + PI).rem_euclid(TAU) - PI;
    let s = Sect::slot(r.range(1.9, 2.7), r.range(3.4, 5.0)).prof([1.0, 1.0, 0.9, 0.55]);
    // The short way round first. If that is too steep, the long one, and then
    // once round the whole room.
    let back = short - TAU * short.signum();
    for arc in [short, back, short + TAU * short.signum()] {
        let n = (arc.abs() / 0.16).ceil().max(3.0) as usize;
        let steps: Vec<Step> = (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let y = from.1[1] + rise * t;
                if i == 0 {
                    return (from.1, s);
                }
                if i == n {
                    return (to.1, s);
                }
                let a = from.2 + arc * t;
                let far = wall(parts, c, a, y + 1.5) + 0.55 * s.half;
                let q = go(c, a, far);
                ([q[0], y, q[2]], s)
            })
            .collect();
        let long: f32 = steps.windows(2).map(|w| flat(w[0].0, w[1].0)).sum();
        if rise > LEDGE_SLOPE * long {
            continue;
        }
        // Where the wall jumps, the ledge ends.
        let even = steps.windows(2).all(|w| flat(w[0].0, w[1].0) < 13.0);
        if even && steps.iter().all(|(q, s)| d.fits(*q, s)) {
            let vary = std::mem::replace(&mut d.vary, 0.0);
            d.way(from.0, to.0, &steps);
            d.vary = vary;
            return;
        }
    }
}

/// The hill of what fell down, with the hole that it left in the roof.
fn hill(d: &mut Dig, r: &mut Rng, p: &Plan, parts: &[(V3, V3, Sect)], turn: f32) {
    let (c, half, high) = (p.c, p.half, p.high);
    // It lies where it closes no way: a stone that does goes away again.
    let mut ways = tunnels(&d.edges);
    let joints = d.nodes.iter().filter(|n| n.kind == NodeKind::Joint);
    ways.extend(joints.map(|n| (n.pos, 1.2)));
    let (tall, spin) = (r.range(0.26, 0.4), r.range(-0.3, 0.3));
    let mut found = None;
    for k in 0..24 {
        let part = [1.0, 0.8, 0.6][k / 8];
        let a = turn + spin + [0.0, 0.5, -0.5, 1.0, -1.0, 1.8, -1.8, PI][k % 8];
        let foot = up(go(c, a, (0.22 + 0.4 * (1.0 - part)) * half), -1.0);
        let cone = Sect::slot(0.68 * part * half, tall * part * high)
            .prof([1.0, 0.68, 0.4, 0.1])
            .round(1.5);
        d.pillar(foot, foot, cone);
        if d.stones.last().is_some_and(|s| !closes(s, &ways)) {
            found = Some((foot, 0.68 * part, tall * part * high));
            break;
        }
        d.stones.pop();
    }
    let (foot, wide, peak) = found.unwrap_or((up(c, -1.0), 0.6, 0.0));
    let on_hill = |t: f32| peak * (1.0 - t / wide).max(0.0);
    for _ in 0..(half * 1.7) as usize {
        let a = r.range(0.0, TAU);
        let t = r.f().max(r.f()) * 1.25 * wide;
        // A few are as large as a house.
        let size = r.range(1.1, 2.4) + half * 0.16 * r.f() * r.f() * r.f();
        let q = up(go(foot, a, t * half), on_hill(t) + size * 0.2);
        let half = [size, size * r.range(0.6, 0.9), size * r.range(0.35, 0.65)];
        d.block(q, half, a, r.range(-0.6, 0.3));
    }
    // Whole plates of the old floors lie against the hill.
    for _ in 0..3 {
        let a = r.range(0.0, TAU);
        let q = up(go(foot, a, 0.66 * wide * half), on_hill(0.66 * wide) + 1.0);
        let long = half * r.range(0.2, 0.32);
        d.block(
            q,
            [long, long * r.range(0.5, 0.8), r.range(0.9, 1.7)],
            a,
            -r.range(0.25, 0.6),
        );
    }
    // The hole up to the day, over the top part of the room.
    let (a, b, s) = parts[2];
    let mid = [0, 1, 2].map(|k| 0.5 * (a[k] + b[k]));
    let top = mid[1] + s.high;
    let room = d.nodes.len();
    for k in 0..6 {
        let q = go(
            mid,
            turn + k as f32,
            if k == 0 { 0.0 } else { 0.4 * s.half },
        );
        if d.ground(q) - top > DAY_M {
            continue;
        }
        let wide = (s.half * r.range(0.35, 0.6)).clamp(4.0, 11.0);
        let hole = Sect::slot(wide, 10.0).prof([1.25, 1.0, 0.92, 0.95]);
        let q = [q[0], top - 0.35 * s.high, q[2]];
        // The room is the newest one.
        let Some(own) = (0..room)
            .rev()
            .find(|n| d.nodes[*n].kind == NodeKind::Chamber && flat(d.nodes[*n].pos, c) < 0.1)
        else {
            return;
        };
        if d.pit(own, q, hole) {
            return;
        }
    }
}

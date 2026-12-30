//! Bays in the halls (2026-12-27).
//!
//! A hall that is a ball or a long duct is the same on its left and on its
//! right, and has one floor and one end. A real hall grew along the cracks and
//! the beds that gave way first: it has bays, balconies and slots, most of them
//! on one side. A bay only adds air, so it never closes a way. Its floor lies
//! over the floor of the hall: a ledge to climb to, and no lake runs out there.
//!
//! The ways of the great halls were round pipes. They get the section that the
//! rock breaks into (`widen`).

use super::dig::{dir, flat, go, heading, up, Dig, Ground, Sect, ROOF_M};
use super::{CaveKind, CaveSystem};
use crate::caves::build::Rng;
use crate::caves::duct::{AirForm, AirOwner, Duct};
use crate::caves::{CaveNode, EdgeKind, MouthKind};
use crate::detmath::smoothstep;
use crate::geology::Rock;
use crate::noise::{gradient_noise, hash01};
use rayon::prelude::*;

/// A place: x, y, z.
type V3 = [f32; 3];

/// A hall with a smaller radius gets no bays, in metres.
const LEAST_M: f32 = 5.5;
/// A bay stays this far from a mouth.
const MOUTH_M: f32 = 14.0;
/// Its floor is at least this far over the floor of the hall.
const STEP_M: f32 = 1.2;

/// Opens the bays of all halls.
pub(super) fn open(g: &Ground, made: &mut [CaveSystem], seed: u32) {
    made.par_iter_mut().for_each(|sys| open_one(g, sys, seed));
}

fn open_one(g: &Ground, sys: &mut CaveSystem, seed: u32) {
    // These have a form of their own that a bay would spoil.
    if matches!(
        sys.kind,
        CaveKind::LavaTube | CaveKind::Vent | CaveKind::Spheres | CaveKind::Maze
    ) {
        return;
    }
    if sys.kind == CaveKind::Halls {
        widen(g, sys, seed);
        break_the_mouths(g, sys, seed);
    }
    let halls: Vec<usize> = sys.chambers().collect();
    for n in halls {
        let node = &sys.nodes[n];
        let floor = [node.pos[0], node.floor_y, node.pos[2]];
        let high = node.pos[1] + node.half_height_m - node.floor_y;
        let wide = node.radius_m;
        if wide < LEAST_M || high < 5.0 {
            continue;
        }
        let rock = g.geology.rock_at(floor[0], floor[2]);
        let mut d = Dig::new(g, rock, seed ^ sys.key ^ n as u32);
        let mut r = Rng::new(seed ^ sys.key.rotate_left(9) ^ n as u32, 0xBA5);
        // They lie along one set of cracks, more to one side.
        let crack = g.geology.joints[usize::from(r.f() < 0.5)];
        let turn = if r.f() < 0.5 {
            0.0
        } else {
            std::f32::consts::PI
        };
        let first = heading(crack) + turn;
        let count = 2 + (wide / 9.0) as usize;
        for k in 0..count.min(5) {
            let a = first + (k as f32 - 0.5) * r.range(0.55, 1.05);
            let (low, tall) = match rock {
                // A bed fell out: wide and low.
                Rock::Limestone | Rock::Sandstone | Rock::Gypsum | Rock::Salt => (0.34, 0.3),
                // A block between two cracks fell out: tall and narrow.
                Rock::Granite | Rock::Quartzite | Rock::Basalt => (0.2, 0.62),
                _ => (0.26, 0.42),
            };
            let half = (wide * low * r.range(0.75, 1.3)).clamp(1.7, 8.0);
            let rise = (high * r.range(0.08, 0.5)).clamp(STEP_M, 9.0);
            let own = (high * tall * r.range(0.8, 1.25)).clamp(2.8, 13.0);
            let sect = match rock {
                Rock::Limestone | Rock::Sandstone | Rock::Gypsum => {
                    Sect::slot(half, own).prof([1.0, 1.0, 0.9, 0.8]).round(0.6)
                }
                Rock::Granite | Rock::Quartzite | Rock::Basalt => Sect::slot(half, own)
                    .prof([1.0, 0.95, 0.8, 0.55])
                    .round(0.3)
                    .lean([dir(a)[1] * 0.12, -dir(a)[0] * 0.12]),
                _ => Sect::oval(half, own),
            };
            let from = up(go(floor, a, wide * 0.45), rise);
            let long = wide * r.range(1.05, 1.6) + half * 0.5;
            let end = up(go(floor, a, long), rise + r.range(0.0, 1.6));
            let mid = up(go(floor, a, long * 0.7), rise);
            let clear = sys.mouths.iter().all(|m| {
                let l = (m.pos[0] - mid[0]).hypot(m.pos[2] - mid[2]);
                l > long * 0.6 + MOUTH_M
            });
            if !clear || ![from, mid, end].iter().all(|p| d.fits(*p, &sect)) {
                continue;
            }
            d.add(n, from, end, sect);
        }
        fallen(
            &mut d,
            &mut r,
            floor,
            first + std::f32::consts::PI,
            wide,
            high,
        );
        uneven(&mut d, &mut r, n, floor, first, wide, high);
        // The ways of the whole system stay open.
        d.nodes = sys.nodes.clone();
        d.edges = sys.edges.clone();
        // The floor of a hall can lie under the one of this room.
        let mut air: Vec<Duct> = sys.air.iter().map(|f| f.duct).collect();
        air.extend(sys.chambers().map(|c| hall_air(&sys.nodes[c])));
        d.settle_the_blocks(&air, 80.0);
        d.free_the_ways();
        sys.stones.append(&mut d.stones);
        for f in &d.air {
            sys.highest_y = sys.highest_y.max(f.duct.bounds().1[1]);
        }
        sys.air.append(&mut d.air);
    }
}

/// The mouths of the great halls were round holes: each breaks open to the
/// outline of its rock (`fronts.rs`).
fn break_the_mouths(g: &Ground, sys: &mut CaveSystem, seed: u32) {
    for k in 0..sys.mouths.len() {
        let m = &sys.mouths[k];
        if m.kind != MouthKind::Hillside {
            continue;
        }
        let Some(e) = sys
            .edges
            .iter()
            .position(|e| e.kind == EdgeKind::Tunnel && e.a == m.node)
        else {
            continue;
        };
        let rock = g.geology.rock_at(m.pos[0], m.pos[2]);
        let mut d = Dig::new(g, rock, seed ^ sys.key ^ 0x3F07);
        let s = Sect::oval(m.radius_m, 1.9 * m.radius_m);
        let foot = up(m.pos, -0.3);
        let mut r = Rng::new(seed ^ sys.key ^ k as u32, 0xF207);
        let mut size = [
            m.radius_m * r.range(1.15, 1.55),
            m.radius_m * r.range(1.5, 2.1),
            m.radius_m * r.range(1.6, 3.2),
        ];
        let mut foot = foot;
        if d.wet(foot, size[0] + 4.0) {
            // Over a pool only its sides and its roof break, so no water runs in.
            foot[1] = sys.edges[e].path[0][1] - 0.3 * m.radius_m;
            size[1] *= 0.7;
        }
        let floors = sys.edges[e].path.iter().zip(&sys.edges[e].radii);
        let line: Vec<V3> = floors
            .map(|(p, r)| [p[0], (p[1] - 0.9 * r).max(foot[1]), p[2]])
            .collect();
        let [half, far] = d.break_open(e, foot, &line, &s, size, &mut r);
        if d.air.is_empty() {
            continue;
        }
        // The round way comes out of the broken mouth smaller than it is, so its
        // ring does not show.
        let way = &mut sys.edges[e];
        for i in 0..way.radii.len() {
            let m = (flat(way.path[0], way.path[i]) - far) / size[2];
            way.radii[i] *= 0.62 + 0.38 * smoothstep(0.5, 1.2, m);
        }
        let m = &mut sys.mouths[k];
        m.exempt_radius_m = m.exempt_radius_m.max(2.4 * half + far + 6.0);
        for f in &d.air {
            sys.highest_y = sys.highest_y.max(f.duct.bounds().1[1]);
        }
        sys.air.append(&mut d.air);
        sys.stones.append(&mut d.stones);
        sys.extra.faces.append(&mut d.extra.faces);
    }
}

/// The air of a round hall.
pub(super) fn hall_air(n: &CaveNode) -> Duct {
    let at = [n.pos[0], n.floor_y, n.pos[2]];
    Duct {
        a: at,
        b: at,
        half: [n.radius_m; 2],
        high: [n.pos[1] + n.half_height_m - n.floor_y; 2],
        prof: [1.0, 1.0, 0.9, 0.6],
        lean: [0.0; 2],
        round: 1.0,
        facet: [0.0; 2],
    }
}

/// Breaks up the floor of a hall: beds that stay as terraces against the wall,
/// one over the other, and a channel that the last stream cut across. A wide
/// hall has more of them, so no part of it is a plain.
fn uneven(d: &mut Dig, r: &mut Rng, n: usize, floor: V3, first: f32, wide: f32, high: f32) {
    let tau = std::f32::consts::TAU;
    let count = 1 + (wide / 11.0) as usize;
    for k in 0..count.min(4) {
        let a = first + 1.4 + tau * k as f32 / count.min(4) as f32 + r.range(-0.4, 0.4);
        let mut half = wide * r.range(0.24, 0.42);
        let mut at = go(floor, a, wide - 0.55 * half);
        let mut y = -0.8;
        for _ in 0..1 + r.below(3) {
            let tall = r.range(0.7, 1.3 + 0.05 * wide).min(3.0);
            if half < 1.2 || y + tall > 0.4 * high {
                break;
            }
            // Long along the wall, with a steep edge.
            let side = go([0.0; 3], a + 0.25 * tau, half * r.range(0.3, 0.9));
            let (p, q) = (
                [at[0] - side[0], floor[1] + y, at[2] - side[2]],
                [at[0] + side[0], floor[1] + y, at[2] + side[2]],
            );
            let s = Sect::slot(half, tall + 0.8).prof([1.0, 0.98, 0.96, 0.9]);
            d.pillar(p, q, s.round(0.25));
            y += tall;
            half *= r.range(0.5, 0.75);
            at = go(at, a + r.range(-0.7, 0.7), 0.4 * half);
        }
    }
    // The channel goes in on one side, winds, and leaves on another.
    if wide < 7.0 || r.f() > 0.7 {
        return;
    }
    let turn = first + r.range(-0.6, 0.6);
    let deep = r.range(0.9, 1.6 + 0.05 * wide).min(3.2);
    let half = r.range(0.8, 1.2 + 0.05 * wide);
    let mut last = go(floor, turn, 0.95 * wide);
    let bend = r.range(0.15, 0.4) * wide;
    for (k, along) in [0.45f32, 0.0, -0.45, -0.95].into_iter().enumerate() {
        let side = if k % 2 == 0 { bend } else { -bend };
        let side = if k == 3 { 0.0 } else { side };
        let q = go(go(floor, turn, along * wide), turn + 0.25 * tau, side);
        let s = Sect::slot(half, deep + 1.2).prof([0.7, 0.9, 1.0, 1.1]);
        let low = |p: V3| up(p, -deep);
        if d.fits(low(q), &s) && d.fits(low(last), &s) {
            d.add(n, low(last), low(q), s.round(0.3));
        }
        last = q;
    }
}

/// What fell from the roof lies on the other side of the hall, in the shape
/// that the rock breaks into: a stair for the bear.
fn fallen(d: &mut Dig, r: &mut Rng, floor: V3, a: f32, wide: f32, high: f32) {
    let tau = std::f32::consts::TAU;
    let n = 5 + (wide * 0.6) as usize;
    // (place, reach, top) of the ones that lie there.
    let mut there: Vec<([f32; 2], f32, f32)> = Vec::new();
    let pile = go(floor, a, 0.62 * wide);
    for _ in 0..n.min(16) {
        let t = r.f().sqrt();
        let q = go(pile, r.range(0.0, tau), t * 0.42 * wide);
        let big = (wide * r.range(0.1, 0.24)).clamp(1.1, 4.6);
        let (half, tilt) = match d.rock {
            Rock::Granite | Rock::Quartzite => (
                [big, big * r.range(0.7, 0.95), big * r.range(0.55, 0.85)],
                r.range(-0.45, 0.45),
            ),
            Rock::Limestone | Rock::Sandstone | Rock::Gypsum => (
                [big * 1.25, big * r.range(0.6, 0.9), (0.24 * big).max(0.5)],
                r.range(-0.3, 0.3),
            ),
            // Broken columns.
            Rock::Basalt => {
                let thin = r.range(0.7, 1.1);
                ([(1.5 * big).max(2.2), thin, thin], r.range(-0.5, 0.5))
            }
            _ => return,
        };
        let reach = 0.75 * half[1];
        let under = there
            .iter()
            .filter(|(c, m, _)| (c[0] - q[0]).hypot(c[1] - q[2]) < 0.8 * (m + reach))
            .fold(floor[1], |y, (_, _, top)| y.max(*top));
        let y = under + 0.7 * half[2];
        // A pile is a stair, and it does not fill the hall.
        if y > floor[1] + 0.45 * high {
            continue;
        }
        there.push(([q[0], q[2]], reach, y + 0.75 * half[2]));
        d.block([q[0], y, q[2]], half, r.range(0.0, tau), tilt);
    }
}

/// Opens the round ways of the great halls: low and wide between two beds, or
/// tall between two cracks, and never the same for long. The round way stays as
/// a channel in the floor.
fn widen(g: &Ground, sys: &mut CaveSystem, seed: u32) {
    let mut new: Vec<AirForm> = Vec::new();
    let mut fell = Vec::new();
    for (k, e) in sys.edges.iter().enumerate() {
        if e.kind != EdgeKind::Tunnel || e.own || e.path.len() < 3 {
            continue;
        }
        let key = seed ^ e.noise_seed;
        let rock = g.geology.rock_at(e.path[0][0], e.path[0][2]);
        let mut d = Dig::new(g, rock, key);
        d.vary = 0.9;
        let phase = hash01(k as i32, 3, key) * 40.0;
        // The section at each point of the way, where there is room for it.
        let mut run = 0.0;
        let mut at: Vec<Option<(V3, f32, f32)>> = Vec::new();
        for (i, (p, r)) in e.path.iter().zip(&e.radii).enumerate() {
            if i > 0 {
                run += flat(e.path[i - 1], *p);
            }
            let slow = gradient_noise(run / 17.0 + phase, 0.5, key).value;
            let fast = gradient_noise(run / 7.0 + phase, 4.5, key).value;
            let (wide, tall) = match rock {
                Rock::Limestone | Rock::Sandstone | Rock::Gypsum | Rock::Salt => {
                    (1.55 + 1.1 * slow, 0.95 - 0.4 * slow + 0.3 * fast)
                }
                Rock::Granite | Rock::Quartzite | Rock::Basalt => {
                    (0.95 - 0.4 * slow, 2.1 + 1.6 * slow + 0.5 * fast)
                }
                _ => (1.25 + 0.7 * slow, 1.4 + 0.8 * fast),
            };
            let half = (wide * r).clamp(1.3, 7.0);
            let high = (tall * r).clamp(1.8, 14.0);
            let floor = [p[0], p[1] - 0.45 * r, p[2]];
            let clear = sys
                .mouths
                .iter()
                .all(|m| (m.pos[0] - p[0]).hypot(m.pos[2] - p[2]) > half + 4.0);
            let fits = clear && d.has_room(floor, floor, &Sect::slot(half, high), ROOF_M);
            at.push(fits.then_some((floor, half, high)));
        }
        // Loops, alcoves and falls of rock along each part that has room.
        let along = (at.len() - 1) as f32;
        let mut first = 0;
        for part in at.split(|p| p.is_none()) {
            let steps: Vec<_> = part
                .iter()
                .flatten()
                .map(|(p, half, high)| {
                    let s = Sect::slot(*half, *high).prof([1.0, 1.0, 0.92, 0.7]);
                    (*p, s)
                })
                .collect();
            let last = first + part.len();
            let over = (first as f32 / along, last as f32 / along);
            d.events(k, &steps, over);
            first = last + 1;
        }
        new.append(&mut d.air);
        fell.append(&mut d.stones);
        let mut run = 0.0;
        for i in 1..e.path.len() {
            let long = flat(e.path[i - 1], e.path[i]);
            let t = |m: f32| (m / e.length_m).clamp(0.0, 1.0);
            let part = (t(run), t(run + long));
            run += long;
            let (Some(a), Some(b)) = (at[i - 1], at[i]) else {
                continue;
            };
            // A steep part stays round: it is a slide or a climb.
            if long < 0.5 || (a.0[1] - b.0[1]).abs() > 0.8 * long {
                continue;
            }
            let half = a.1.min(b.1);
            let most = Sect::slot(a.1.max(b.1), a.2.max(b.2));
            if !d.has_room(a.0, b.0, &most, ROOF_M) {
                continue;
            }
            new.push(AirForm {
                duct: Duct {
                    a: a.0,
                    b: b.0,
                    half: [a.1, b.1],
                    high: [a.2, b.2],
                    prof: [1.0, 1.0, 0.92, 0.7],
                    lean: [0.0; 2],
                    round: 0.35 * half.min(a.2.min(b.2) * 0.5),
                    facet: [0.0; 2],
                },
                owner: AirOwner::Way(k, part.0, part.1),
                skin: d.skin(a.0, half, a.2.min(b.2)),
                relief_m: 0.0,
            });
        }
    }
    for f in &new {
        let (lo, hi) = f.duct.bounds();
        sys.lowest_y = sys.lowest_y.min(lo[1]);
        sys.highest_y = sys.highest_y.max(hi[1]);
    }
    sys.air.append(&mut new);
    // They lie on the floor, and the ways stay open.
    let mut d = Dig::new(g, Rock::Granite, seed);
    d.stones = fell;
    d.nodes = sys.nodes.clone();
    d.edges = sys.edges.clone();
    let mut air: Vec<Duct> = sys.air.iter().map(|f| f.duct).collect();
    air.extend(sys.chambers().map(|c| hall_air(&sys.nodes[c])));
    d.settle_the_blocks(&air, 80.0);
    d.free_the_ways();
    sys.stones.append(&mut d.stones);
}

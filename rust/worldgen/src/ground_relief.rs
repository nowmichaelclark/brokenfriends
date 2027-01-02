//! The shape of the ground at the feet of the bear (2026-12-30).
//!
//! The height map has one sample for each metre. For a bear of 0.4 m that is a
//! soft blanket: no crack, no step, no plate. This tile holds the shape between
//! the samples, from 0.3 to 3 m, and the rock makes it: mud curls up in plates,
//! salt pushes up ridges, sandstone comes out in thin steps, limestone has deep
//! clefts between flat blocks, old lava lies in lumps, and the sun melts cups
//! into ice. The terrain shader moves the ground near the eye down by it, never
//! up, so all that stands on the ground stays there.

use crate::geology::Rock;
use crate::highlands::Zone;
use crate::noise::{fbm, hash01};
use rayon::prelude::*;
use std::sync::OnceLock;

/// The side of the tile in pixels, and how much ground it covers in metres.
pub const RELIEF_PX: usize = 1024;
pub const RELIEF_M: f32 = 16.0;
/// The lowest place of the tile is this far under the height map, in metres.
pub const RELIEF_DEEP_M: f32 = 0.36;
/// The steepest slope that the tile can tell.
pub const RELIEF_SLOPE: f32 = 2.0;
/// The mask has one byte for a square of this many samples.
pub const MASK_STEP: usize = 2;

/// Noise of `cells` cells on each side of the tile, that repeats: -0.5 to 0.5.
fn soft(p: [f32; 2], cells: i32, seed: u32) -> f32 {
    let k = cells as f32 / RELIEF_M;
    let (u, v) = (p[0] * k, p[1] * k);
    let (i, j) = (u.floor() as i32, v.floor() as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (s, t) = (ease(u - u.floor()), ease(v - v.floor()));
    let at = |a: i32, b: i32| hash01((i + a).rem_euclid(cells), (j + b).rem_euclid(cells), seed);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * s;
    let low = at(0, 1) + (at(1, 1) - at(0, 1)) * s;
    top + (low - top) * t - 0.5
}

/// One polygon of a net at a point.
struct Plate {
    /// How far the next edge is, in metres.
    edge: f32,
    /// Two numbers of its own from 0 to 1, and a lean of its own.
    own: [f32; 2],
    /// The point from the middle of the polygon, in metres.
    from: [f32; 2],
    /// The middle of the polygon on the tile, in metres.
    middle: [f32; 2],
}

/// A net of polygons, `cells` on each side of the tile. `even` is 1 for a net
/// of squares and 0 for one with no order.
fn net(p: [f32; 2], cells: i32, even: f32, seed: u32) -> Plate {
    let k = cells as f32 / RELIEF_M;
    let bend = 0.3 / k;
    let u = (p[0] + bend * soft(p, cells * 2, seed ^ 21)) * k;
    let v = (p[1] + bend * soft(p, cells * 2, seed ^ 22)) * k;
    let (i, j) = (u.floor() as i32, v.floor() as i32);
    let mut all = [([0.0f32; 2], [0.0f32; 2]); 25];
    let mut best = (f32::MAX, 0);
    for (n, c) in all.iter_mut().enumerate() {
        let (a, b) = (i + n as i32 % 5 - 2, j + n as i32 / 5 - 2);
        let (q, r) = (a.rem_euclid(cells), b.rem_euclid(cells));
        let place = |s: u32| 0.5 + (0.9 - 0.75 * even) * (hash01(q, r, seed ^ s) - 0.5);
        *c = (
            [a as f32 + place(1), b as f32 + place(5)],
            [hash01(q, r, seed ^ 9), hash01(q, r, seed ^ 13)],
        );
        let d = (c.0[0] - u).hypot(c.0[1] - v);
        if d < best.0 {
            best = (d, n);
        }
    }
    let own = all[best.1];
    let mut edge = f32::MAX;
    for (n, c) in all.iter().enumerate() {
        if n != best.1 {
            let (dx, dy) = (c.0[0] - own.0[0], c.0[1] - own.0[1]);
            let l = dx.hypot(dy).max(1e-4);
            let mid = [0.5 * (c.0[0] + own.0[0]), 0.5 * (c.0[1] + own.0[1])];
            edge = edge.min(((mid[0] - u) * dx + (mid[1] - v) * dy) / l);
        }
    }
    Plate {
        edge: edge / k,
        own: own.1,
        from: [(u - own.0[0]) / k, (v - own.0[1]) / k],
        middle: [own.0[0] / k, own.0[1] / k],
    }
}

/// Hard rock does not break in polygons: it splits along straight joints that go
/// on over many blocks, and shorter ones cross them. `strips` long joints on the
/// side of the tile, that climb `turn` strips on its width; `cross` short ones.
fn joints(p: [f32; 2], strips: i32, turn: i32, cross: i32, seed: u32) -> Plate {
    let near = |a: i32, b: i32| {
        let (mut a, mut b) = (a, b);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let same = near(strips, turn);
    // (A joint is a clean break. With bends of half a metre, rock looked like
    // leather.)
    let bend = 0.24 * soft(p, 7, seed ^ 23)
        + 0.08 * soft(p, 19, seed ^ 25)
        + 0.05 * soft(p, 43, seed ^ 24);
    let (x, y) = ((p[0] + bend) / RELIEF_M, (p[1] - bend) / RELIEF_M);
    let v = strips as f32 * y + turn as f32 * x;
    let long = |i: i32| i as f32 + 0.9 * (hash01(i.rem_euclid(same), 3, seed) - 0.5);
    let mut i = v.floor() as i32 + 1;
    while long(i) > v {
        i -= 1;
    }
    let strip = i.rem_euclid(same);
    let u = cross as f32 * x;
    let own = |j: i32, k: u32| hash01(strip, j.rem_euclid(cross), seed ^ k);
    // They do not all cross at the same angle.
    let off = v - 0.5 * (long(i) + long(i + 1));
    let short = |j: i32| j as f32 + 0.8 * (own(j, 31) - 0.5) + 0.5 * off * (own(j, 36) - 0.5);
    // Most of the short joints are missing: slabs, and not the bricks of a wall.
    let gone = |j: i32| own(j, 32) < 0.64;
    let mut a = u.floor() as i32 + 1;
    while short(a) > u || (gone(a) && a > u as i32 - 6) {
        a -= 1;
    }
    let mut b = a + 1;
    while gone(b) && b < a + 7 {
        b += 1;
    }
    // Some joints are open and some are shut: a shut one is only a step.
    let shut = |h: f32| 0.24 * h * h;
    let wide = RELIEF_M / (strips as f32).hypot(turn as f32);
    let deep = RELIEF_M / cross as f32;
    let sides = [
        (v - long(i)) * wide + shut(hash01(strip, 5, seed)),
        (long(i + 1) - v) * wide + shut(hash01((i + 1).rem_euclid(same), 5, seed)),
        (u - short(a)) * deep + shut(own(a, 33)),
        (short(b) - u) * deep + shut(own(b, 33)),
    ];
    // In parts of the ground the rock is whole: no joints and no steps.
    let whole = 0.8
        * smooth(
            0.14,
            0.34,
            soft(p, 5, seed ^ 26) + 0.5 * soft(p, 12, seed ^ 27),
        );
    let part = |k: u32| own(a, k) + (0.5 - own(a, k)) * whole;
    Plate {
        edge: sides.into_iter().fold(f32::MAX, f32::min).max(0.0) + 0.3 * whole,
        own: [part(34), part(35)],
        from: [
            (u - 0.5 * (short(a) + short(b))) * deep,
            (v - 0.5 * (long(i) + long(i + 1))) * wide,
        ],
        middle: {
            let x = 0.5 * (short(a) + short(b)) / cross as f32;
            let y = (0.5 * (long(i) + long(i + 1)) - turn as f32 * x) / strips as f32;
            [x * RELIEF_M, y * RELIEF_M]
        },
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A block leans by less than this from its middle to its end, in metres.
const TILT_M: f32 = 0.15;

/// A block of a net: its own height, its own lean, and a cleft round it.
/// `drop`: how much lower the lowest block is; `cleft`: how deep and how wide.
fn block(c: &Plate, drop: f32, lean: f32, cleft: (f32, f32)) -> f32 {
    let tilt = lean * (c.from[0] * (c.own[0] - 0.5) + c.from[1] * (c.own[1] - 0.5));
    // (The end of a long slab stood over the map, and was cut flat.)
    let tilt = tilt / (1.0 + tilt.abs() / TILT_M);
    let top = -drop * c.own[0] * c.own[1] + tilt;
    top - cleft.0 * (1.0 - smooth(0.25 * cleft.1, cleft.1, c.edge))
}

/// How deep the ground of this rock is under its map at a point, in metres (0
/// and less).
fn shape(rock: Option<Rock>, p: [f32; 2]) -> f32 {
    let rough = 0.05 * soft(p, 23, 3) + 0.03 * soft(p, 61, 5);
    let h = match rock {
        // Plates that curl up at their rims.
        Some(Rock::Mudstone) => {
            let c = net(p, 9, 0.0, 31);
            let curl = 0.09 * smooth(0.75, 0.2, c.edge);
            -0.11 + curl + block(&c, 0.05, 0.05, (0.2, 0.2)) + 0.4 * rough
        }
        // Ridges between flat pans.
        Some(Rock::Salt) => {
            let c = net(p, 6, 0.0, 41);
            let ridge = smooth(0.42, 0.05, c.edge + 0.25 * soft(p, 31, 42));
            -0.2 + 0.2 * ridge + 0.05 * (c.own[0] - 1.0) + 0.5 * rough
        }
        // Blisters that burst along a crack, with thin crust between them.
        Some(Rock::Gypsum) => {
            let c = net(p, 8, 0.0, 51);
            let up = 0.1 + 0.2 * c.own[0];
            let dome = up * smooth(0.0, 0.55, c.edge + 0.2 * soft(p, 29, 52));
            let turn = (c.own[1] - 0.5) * 6.0;
            let along = (c.from[0] + turn * c.from[1]).abs() / (1.0 + turn * turn).sqrt();
            let split = 0.6 * up * (1.0 - smooth(0.04, 0.2, along));
            let plate = net(p, 27, 0.0, 53);
            -0.31 + dome - split * smooth(0.1, 0.4, c.edge)
                + 0.04 * (plate.own[0] - 0.5)
                + 0.4 * rough
        }
        // Cups with sharp rims, that the sun melts.
        Some(Rock::Ice) => {
            let c = net(p, 13, 0.0, 61);
            let cup = smooth(0.0, 0.55, c.edge);
            -(0.12 + 0.14 * c.own[0]) * cup + 0.3 * rough - 0.02
        }
        // The beds come out one over the other, and each one is broken in flags: the
        // edge of a bed goes along the joints, from flag to flag.
        Some(Rock::Sandstone) => {
            let c = joints(p, 10, 5, 9, 71);
            let flag = 0.9 * (c.own[0] - 0.5) + 0.05 * smooth(0.3, 0.0, c.edge);
            let bed = 3.0 * (0.5 + 1.1 * soft(c.middle, 4, 72) + 0.3 * soft(c.middle, 13, 73));
            let step = (bed + flag).floor() + 1.0;
            let joint = 0.05 * (1.0 - smooth(0.03, 0.1, c.edge));
            0.12 * (step.min(3.0) - 3.0) - 0.03 - joint + 0.5 * rough
        }
        // Sharp pieces that lean.
        Some(Rock::Quartzite) => {
            let c = joints(p, 14, 7, 12, 81);
            let small = net(p, 31, 0.2, 82);
            block(&c, 0.42, 0.3, (0.05, 0.12)) - 0.03 + 0.045 * (small.own[0] - 0.5) + 0.3 * rough
        }
        // Round sheets that peel off, one over the other.
        Some(Rock::Granite) => {
            let c = joints(p, 6, 3, 5, 91);
            let round = 0.1 * smooth(0.0, 0.9, c.edge);
            // On a sheet lies a part of the one that was over it.
            let sheet = smooth(
                0.0,
                0.03,
                soft(c.middle, 7, 92) + 0.3 * soft(c.middle, 19, 93) - 0.06,
            );
            block(&c, 0.34, 0.1, (0.05, 0.16)) + round + 0.09 * sheet - 0.2 + 0.6 * rough
        }
        // Flat blocks with deep clefts between them, and pans on them.
        Some(Rock::Limestone | Rock::Marble) => {
            let c = joints(p, 10, 5, 8, 111);
            let pan = smooth(0.12, 0.3, soft(p, 17, 112));
            // Rain cuts small channels to the clefts.
            let runs = net(p, 34, 0.0, 113);
            let run = 0.05 * smooth(0.12, 0.0, runs.edge) * smooth(0.75, 0.3, c.edge);
            block(&c, 0.26, 0.09, (0.12, 0.16)) - 0.07 * pan - run + 0.3 * rough - 0.03
        }
        // Lumps of old lava, with cinders on them.
        Some(Rock::Basalt) => {
            let c = net(p, 11, 0.1, 101);
            let lump = 1.0 - (1.0 - (c.edge / 0.55).min(1.0)).powi(2);
            let cinder = net(p, 41, 0.0, 102);
            -0.31
                + (0.13 + 0.15 * c.own[0]) * lump
                + 0.06 * (cinder.own[0] - 0.5) * smooth(0.0, 0.12, cinder.edge)
                + 0.6 * rough
        }
        // A crust in broken slabs.
        Some(Rock::Ironstone) => {
            let c = joints(p, 14, 7, 9, 121);
            block(&c, 0.36, 0.2, (0.05, 0.12)) - 0.03 + 0.5 * rough
        }
        None => -0.05 + rough,
    };
    // Clods and small stones lie on it in patches.
    let h = if rock.is_some_and(|r| r != Rock::Ice) {
        let c = net(p, 53, 0.0, 7);
        let lies = smooth(0.0, 0.2, soft(p, 6, 8) + 0.5 * soft(p, 15, 9));
        h + lies * (0.075 * c.own[0] * c.own[0] * smooth(0.0, 0.09, c.edge) - 0.02)
    } else {
        h
    };
    h.clamp(-RELIEF_DEEP_M, 0.0)
}

/// The height of the ground of a rock for each pixel, in metres.
fn heights(rock: Option<Rock>) -> &'static [f32] {
    static MADE: [OnceLock<Vec<f32>>; Rock::ALL.len() + 1] =
        [const { OnceLock::new() }; Rock::ALL.len() + 1];
    let i = rock.and_then(|r| Rock::ALL.iter().position(|a| *a == r));
    MADE[i.map_or(0, |i| i + 1)].get_or_init(|| {
        let m = RELIEF_M / RELIEF_PX as f32;
        let mut h: Vec<f32> = (0..RELIEF_PX * RELIEF_PX)
            .into_par_iter()
            .map(|i| {
                let p = [(i % RELIEF_PX) as f32 * m, (i / RELIEF_PX) as f32 * m];
                shape(rock, p)
            })
            .collect();
        // The edge of a crack jumps from one pixel to the next, and close by it
        // looked like the teeth of a zip. Worn by 2 pixels (3 cm) it is a line.
        for step in [1, RELIEF_PX, 1, RELIEF_PX] {
            h = soft_along(&h, step);
        }
        h
    })
}

/// Each height with a part of its two neighbours, along x (1) or z (a row).
fn soft_along(h: &[f32], step: usize) -> Vec<f32> {
    let n = RELIEF_PX;
    (0..n * n)
        .into_par_iter()
        .map(|i| {
            let (x, z) = (i % n, i / n);
            let (a, b) = if step == 1 {
                (z * n + (x + 1) % n, z * n + (x + n - 1) % n)
            } else {
                ((z + 1) % n * n + x, (z + n - 1) % n * n + x)
            };
            0.5 * h[i] + 0.25 * (h[a] + h[b])
        })
        .collect()
}

/// The tone of the ground of a rock, as one byte for each pixel: a tile that is
/// 1/2, 1/4... as wide as the one here.
pub struct Tone<'a> {
    pub bytes: &'a [u8],
    pub px: usize,
    pub m: f32,
}

impl Tone<'_> {
    /// The tone at a place in metres, from 0 to 1, as light (not as sRGB).
    fn at(&self, x: f32, z: f32) -> f32 {
        let k = self.px as f32 / self.m;
        let (u, v) = (x * k - 0.5, z * k - 0.5);
        let (i, j) = (u.floor(), v.floor());
        let (s, t) = (u - i, v - j);
        let on = |c: f32| (c as i32).rem_euclid(self.px as i32) as usize;
        let one = |a: f32, b: f32| f32::from(self.bytes[on(j + b) * self.px + on(i + a)]) / 255.0;
        let top = one(0.0, 0.0) * (1.0 - s) + one(1.0, 0.0) * s;
        let low = one(0.0, 1.0) * (1.0 - s) + one(1.0, 1.0) * s;
        let c = top + (low - top) * t;
        // The curve of sRGB, near enough for a tone over 0.3.
        c * c * (0.305_306_01 * c + 0.682_171_1) + 0.012_522_878 * c
    }
}

/// The tile of a rock for the pixels, RGBA: the tone of the ground, the slope to
/// +X and to +Z, and how much light comes into it.
pub fn tile(rock: Option<Rock>, tone: &Tone) -> Vec<u8> {
    let h = heights(rock);
    let n = RELIEF_PX;
    let m = RELIEF_M / n as f32;
    let at = |x: usize, z: usize| h[(z % n) * n + x % n];
    let mean = |x: usize, z: usize, r: usize| {
        let d = (r * 7).div_ceil(10);
        let (lo, hi) = (r - d, r + d);
        let sides = [(0, r), (r, 0), (2 * r, r), (r, 2 * r)];
        let corners = [(lo, lo), (hi, lo), (lo, hi), (hi, hi)];
        let sum: f32 = (sides.iter().chain(&corners))
            .map(|(a, b)| at(x + n + a - r, z + n + b - r))
            .sum();
        0.125 * sum
    };
    (0..n * n)
        .into_par_iter()
        .flat_map_iter(|i| {
            let (x, z) = (i % n, i / n);
            let dx = (at(x + 1, z) - at(x + n - 1, z)) / (2.0 * m);
            let dz = (at(x, z + 1) - at(x, z + n - 1)) / (2.0 * m);
            let lean = |d: f32| ((0.5 + 0.5 * d / RELIEF_SLOPE).clamp(0.0, 1.0) * 255.0) as u8;
            let y = at(x, z);
            // A place under its neighbours sees less of the sky.
            let low = [4, 9, 16].map(|r| (mean(x, z, r) - y).max(0.0));
            let low = 0.7 * (low[0] + low[1] + low[2]);
            let light = 1.0 - (4.6 * low).min(0.62);
            let tone = tone.at((x as f32 + 0.5) * m, (z as f32 + 0.5) * m);
            [
                (tone * 255.0) as u8,
                lean(dx),
                lean(dz),
                (light * 255.0) as u8,
            ]
        })
        .collect()
}

/// The side in pixels of the tile for the vertices.
pub const LOW_PX: usize = 256;

/// The tile of a rock for the vertices: 255 is the ground of the height map, and 0
/// is `RELIEF_DEEP_M` under it.
pub fn low_tile(rock: Option<Rock>) -> Vec<u8> {
    let h = heights(rock);
    let k = RELIEF_PX / LOW_PX;
    (0..LOW_PX * LOW_PX)
        .map(|i| {
            let (x, z) = (i % LOW_PX * k, i / LOW_PX * k);
            let sum: f32 = (0..k * k)
                .map(|j| h[(z + j / k) * RELIEF_PX + x + j % k])
                .sum();
            let y = sum / (k * k) as f32;
            ((1.0 + y / RELIEF_DEEP_M) * 255.0) as u8
        })
        .collect()
}

/// How much of the tile shows, one byte for each square of `MASK_STEP` samples:
/// all of it on bare rock, less in soil, none in water, in sand and where a cave
/// opens (`edge` is under 255 there).
///
/// `colours`: the ground map of the zone. Turf hides the rock.
pub fn mask(zone: &Zone, edge: Option<&[u8]>, colours: &[[u8; 3]]) -> Vec<u8> {
    let n = zone.heights.size;
    let m = n / MASK_STEP;
    let part = |i: usize| -> f32 {
        let wet = zone.water.owner.get(i).is_some_and(|o| *o != 0);
        let bed = zone.riverbed.get(i).is_some_and(|b| *b > 40);
        if wet || bed || edge.is_some_and(|e| e[i] < 250) {
            return 0.0;
        }
        let bare = zone.bare.get(i).map_or(0.0, |b| f32::from(*b) / 255.0);
        let sand = zone.dunes.get(i).map_or(0.0, |d| f32::from(*d) / 255.0);
        // Soil and dust lie over it in patches.
        let at = |c: usize| (c as f32 - 0.5 * n as f32) * zone.heights.spacing;
        let (x, z) = (at(i % n), at(i / n));
        let soil = fbm(x / 47.0, z / 47.0, zone.seed ^ 0x5011, 2, 2.0, 0.5).value;
        let open = 0.45 + 0.55 * smooth(-0.16, 0.12, soil);
        // None of it stays on a steep slope.
        let high = |dx: isize, dz: isize| {
            let (x, z) = ((i % n) as isize, (i / n) as isize);
            zone.heights
                .get((x + dx).min(n as isize - 1), (z + dz).min(n as isize - 1))
        };
        let here = high(0, 0);
        let slope = (high(1, 0) - here).hypot(high(0, 1) - here) / zone.heights.spacing;
        let turf = colours.get(i).map_or(0.0, |c| {
            let [r, g, b] = c.map(f32::from);
            smooth(1.02, 1.14, g / r.max(b).max(1.0))
        });
        let steep = smooth(0.5, 0.85, slope);
        let turf = 0.75 * turf * (1.0 - steep);
        open.max(bare).max(steep) * (1.0 - sand) * (1.0 - turf)
    };
    // The least of the square and of the squares beside it, so that a shore has
    // none of it.
    let own: Vec<f32> = (0..m * m)
        .into_par_iter()
        .map(|k| {
            let (x, z) = (k % m * MASK_STEP, k / m * MASK_STEP);
            (0..MASK_STEP * MASK_STEP)
                .map(|j| part((z + j / MASK_STEP) * n + x + j % MASK_STEP))
                .fold(1.0, f32::min)
        })
        .collect();
    let near = |v: &[f32], k: usize, f: &dyn Fn(f32, f32) -> f32, first: f32| {
        let (x, z) = ((k % m) as isize, (k / m) as isize);
        let mut out = first;
        for dz in -1..=1 {
            for dx in -1..=1 {
                let q = |c: isize| c.clamp(0, m as isize - 1) as usize;
                out = f(out, v[q(z + dz) * m + q(x + dx)]);
            }
        }
        out
    };
    let least: Vec<f32> = (0..m * m)
        .into_par_iter()
        .map(|k| near(&own, k, &f32::min, 1.0))
        .collect();
    (0..m * m)
        .into_par_iter()
        .map(|k| {
            let mean = near(&least, k, &|a, b| a + b, 0.0) / 9.0;
            (mean.min(2.0 * least[k]) * 255.0) as u8
        })
        .collect()
}

/// The least and the most light of [`hollow_light`].
pub const HOLLOW: (f32, f32) = (0.58, 1.3);

/// How much of the open sky each square sees against a flat face with the same
/// slope, from `HOLLOW.0` (0) to `HOLLOW.1` (255): a gully in a cliff and the
/// back of a ledge are dark, an edge is light. The sky of the renderer is one
/// flat colour, so with no such light a cliff was a sheet with painted bands.
///
/// It is the mean of the ground on rings around a place, against the place. The
/// two sides of a ring cancel the slope, so a smooth steep face gets 1.
///
/// Rock at the water is dark up to where the waves reach: a cliff met a lake in a
/// line with no trace of the water on it.
pub fn hollow_light(zone: &Zone) -> Vec<u8> {
    let heights = &zone.heights;
    const RINGS_M: [f32; 5] = [3.0, 6.0, 12.0, 24.0, 48.0];
    const WAYS: usize = 8;
    let n = heights.size;
    let m = n / MASK_STEP;
    let spacing = heights.spacing;
    let ways: [[f32; 2]; WAYS] = std::array::from_fn(|k| {
        let (sin, cos) = crate::detmath::sin_cos(std::f32::consts::TAU * k as f32 / WAYS as f32);
        [cos, sin]
    });
    let at = |x: isize, z: isize| {
        let q = |v: isize| v.clamp(0, n as isize - 1) as usize;
        heights.data[q(z) * n + q(x)]
    };
    // The level of the water in each square that has some.
    let field = zone.water.level_field();
    let level: Vec<f32> = (0..m * m)
        .into_par_iter()
        .map(|k| {
            let i = k / m * MASK_STEP * n + k % m * MASK_STEP;
            match zone.water.owner.get(i) {
                Some(o) if *o != 0 => field[i],
                _ => f32::MIN,
            }
        })
        .collect();
    let water_near = |k: usize| {
        let (x, z) = (k % m, k / m);
        let mut top = f32::MIN;
        for z in z.saturating_sub(2)..=(z + 2).min(m - 1) {
            for l in &level[z * m + x.saturating_sub(2)..=z * m + (x + 2).min(m - 1)] {
                top = top.max(*l);
            }
        }
        top
    };
    (0..m * m)
        .into_par_iter()
        .map(|k| {
            let (x, z) = ((k % m * MASK_STEP) as isize, (k / m * MASK_STEP) as isize);
            let here = at(x, z);
            let s = 2isize;
            let slope = (at(x + s, z) - at(x - s, z)).hypot(at(x, z + s) - at(x, z - s))
                / (2.0 * s as f32 * spacing);
            let deep: f32 = RINGS_M
                .iter()
                .map(|r| {
                    let sum: f32 = ways
                        .iter()
                        .map(|d| {
                            let step = |v: f32| (v * r / spacing).round() as isize;
                            at(x + step(d[0]), z + step(d[1])) - here
                        })
                        .sum();
                    sum / (WAYS as f32 * r)
                })
                .sum::<f32>()
                / RINGS_M.len() as f32
                / (1.0 + slope * slope).sqrt();
            let light = 1.0 - if deep > 0.0 { 3.4 * deep } else { 1.6 * deep };
            let level = water_near(k);
            let wet = if level > f32::MIN {
                1.0 - smooth(0.8, 2.8, here - level)
            } else {
                0.0
            };
            let light = light * (1.0 - 0.5 * wet);
            let part = (light - HOLLOW.0) / (HOLLOW.1 - HOLLOW.0);
            (part.clamp(0.0, 1.0) * 255.0).round() as u8
        })
        .collect()
}

/// The shape of the ground of one zone, for the feet of the bear.
#[derive(Clone, Debug, Default)]
pub struct Relief {
    rock: Option<Rock>,
    mask: Vec<u8>,
    side: usize,
    cell_m: f32,
}

impl Relief {
    /// Keeps the mask of a zone.
    pub fn new(zone: &Zone, mask: Vec<u8>) -> Self {
        Self {
            rock: zone.geology.as_ref().map(|g| g.rock),
            mask,
            side: zone.heights.size / MASK_STEP,
            cell_m: zone.heights.spacing * MASK_STEP as f32,
        }
    }

    /// False in a world with no geology.
    pub fn shows(&self) -> bool {
        self.rock.is_some() && self.side > 0
    }

    /// The rock that makes the shape.
    pub fn rock(&self) -> Option<Rock> {
        self.rock
    }

    /// How much of the shape shows, `side` squares on each side.
    pub fn mask(&self) -> &[u8] {
        &self.mask
    }

    /// The side of the mask.
    pub fn side(&self) -> usize {
        self.side
    }

    /// How much of the shape shows here, from 0 to 1.
    pub fn part(&self, x: f32, z: f32) -> f32 {
        if self.side == 0 {
            return 0.0;
        }
        let cell = |v: f32| {
            let c = v / self.cell_m + 0.5 * self.side as f32;
            (c as isize).clamp(0, self.side as isize - 1) as usize
        };
        f32::from(self.mask[cell(z) * self.side + cell(x)]) / 255.0
    }

    /// The tile at a place on it, in metres (0 and less).
    pub fn tile_at(&self, u: f32, v: f32) -> f32 {
        let px = |v: f32| (v / RELIEF_M * RELIEF_PX as f32).floor() as isize;
        let on = |v: f32| px(v).rem_euclid(RELIEF_PX as isize) as usize;
        heights(self.rock)[on(v) * RELIEF_PX + on(u)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = Option<Rock>> {
        std::iter::once(None).chain(Rock::ALL.into_iter().map(Some))
    }

    #[test]
    fn each_rock_has_a_shape_and_none_is_over_the_map() {
        for rock in all() {
            let h = heights(rock);
            let (low, high) = h
                .iter()
                .fold((0.0f32, -9.0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
            assert!(high <= 0.0 && low >= -RELIEF_DEEP_M, "{rock:?}");
            let deep = if rock.is_some() { 0.15 } else { 0.03 };
            assert!(high - low > deep, "{rock:?}: {low} to {high}");
            // Not cut flat at one of the two ends.
            let cut = |v: f32| h.iter().filter(|h| (**h - v).abs() < 1e-5).count();
            assert!(cut(0.0) + cut(-RELIEF_DEEP_M) < h.len() / 5, "{rock:?}");
        }
    }

    #[test]
    fn the_tile_fits_to_itself() {
        let n = RELIEF_PX;
        for rock in all() {
            let h = heights(rock);
            let step = |a: usize, b: usize| (h[a] - h[b]).abs();
            let mean = |f: &dyn Fn(usize) -> f32| (0..n).map(f).sum::<f32>() / n as f32;
            let across = mean(&|z| step(z * n, z * n + n - 1));
            let inside = (1..n)
                .map(|x| mean(&|z| step(z * n + x, z * n + x - 1)))
                .fold(0.0, f32::max);
            assert!(across <= inside * 1.3, "{rock:?}: {across} over {inside}");
        }
    }
}

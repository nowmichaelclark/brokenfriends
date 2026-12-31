//! The rock over a way in, for the caves with a shape of their own (2026-12-30).
//!
//! A mouth that is only a hole in a slope looks as if a drill made it. A real
//! one has a story: the soft or broken rock went first, so a hard part hangs out
//! over the way in, and what fell off it lies in front. The rock makes both:
//!
//! - **Beds:** a step at each thick bed, thin in mudstone and thick in quartzite.
//!   All rocks but ice break so at this size (blocks and columns looked melted).
//!   What fell off has the form of the rock: slabs, blocks or short drums.
//! - **Ice:** soft bulges.
//!
//! Only a steep slope gets it: on a gentle one only shreds came out of the ground.
//!
//! The rock is one outcrop round the way in: the face of the hill itself, moved
//! out, most over the way in. So it has the form of its slope and sinks into it at
//! its edge. (Slabs that were put on the slope looked like a wall that somebody had
//! built, and a band only over the hole looked like the brim of a hat.)
//!
//! The way in is found by looking at the cave itself: how wide and how high it is
//! where the hill closes over it. No rock comes in there, nor in the lane before it.

use super::portal::{turned, Outline, Portal, PortalKind};
use super::sdf::{normalize, Part, V3};
use super::{Fabric, Form, Kind, Rng, RockStyle};
use crate::caves::{Caves, Mouth, MouthFront, MouthKind};
use crate::detmath::sin_cos;
use crate::geology::Rock;
use crate::highlands::Zone;
use crate::noise::{gradient_noise, hash01};
use crate::scatter::Exclusion;
use crate::water::WaterKind;

/// The smallest and the largest way in that gets a lintel: half its width, and its
/// height.
const HALF_M: (f32, f32) = (0.7, 8.0);
const HIGH_M: (f32, f32) = (1.1, 13.0);
/// Half the width of the lane before the mouth that stays free.
const LANE_M: f32 = 1.3;
/// The hill round a mouth with bare rock is at least this steep (rise by run).
const STEEP: f32 = 0.85;

/// The way in where the hill closes over it, in the frame of the mouth: X to the
/// side, Z out of the hill.
#[derive(Clone, Copy, Debug)]
struct Door {
    /// The line where the roof starts.
    z: f32,
    /// The height of the floor there, in the world.
    floor: f32,
    left: f32,
    right: f32,
    high: f32,
}

/// Finds the door of a mouth. `at` gives the world place of a local X and Z.
fn door(zone: &Zone, caves: &Caves, at: &dyn Fn(f32, f32) -> [f32; 2], y0: f32) -> Option<Door> {
    let value = |x: f32, y: f32, z: f32| {
        let p = at(x, z);
        caves.cave_value([p[0], y, p[1]])
    };
    let ground = |x: f32, z: f32| {
        let p = at(x, z);
        zone.heights.sample_world(p[0], p[1])
    };
    // The air over a floor point: its lowest and its highest place, if there is
    // rock over it.
    let column = |x: f32, z: f32, from: f32| -> Option<(f32, f32)> {
        let start = (0..8).map(|i| from + 0.4 * i as f32 - 0.8);
        let y = start.into_iter().find(|y| value(x, *y, z) < 0.0)?;
        let mut low = y;
        while value(x, low - 0.2, z) < 0.0 && low > from - 14.0 {
            low -= 0.2;
        }
        let mut top = y;
        while value(x, top + 0.2, z) < 0.0 && top < low + HIGH_M.1 + 2.0 {
            top += 0.2;
        }
        (ground(x, z) > top + 0.5).then_some((low, top))
    };
    let mut z = 5.0;
    while z > -9.0 {
        if let Some((low, top)) = column(0.0, z, y0) {
            let reach = |side: f32| {
                let mut x = 0.0;
                while x < HALF_M.1 + 2.0 && column(side * (x + 0.3), z, low + 0.4).is_some() {
                    x += 0.3;
                }
                x
            };
            let d = Door {
                z,
                floor: low,
                left: reach(-1.0),
                right: reach(1.0),
                high: top - low,
            };
            let half = 0.5 * (d.left + d.right);
            let fits =
                (HALF_M.0..HALF_M.1).contains(&half) && (HIGH_M.0..HIGH_M.1).contains(&d.high);
            return fits.then_some(d);
        }
        z -= 0.4;
    }
    None
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How the face of a band is broken. The number is the size of a piece in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Broken {
    Beds(f32),
    Blocks(f32),
    Columns(f32),
    Soft,
}

/// The bare rock round one mouth.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Outcrop {
    broken: Broken,
    /// Half the way in, and its height.
    half: f32,
    high: f32,
    /// How far the rock goes to the left and to the right, and up.
    left: f32,
    right: f32,
    top: f32,
    /// How far it stands out: beside the way in, and how much more over it.
    out: f32,
    over: f32,
    /// How much higher that part is at one side, how thick it is and how far it
    /// goes to both sides.
    lean: f32,
    thick: f32,
    wide: f32,
    /// How far the rock goes down.
    down: f32,
    seed: u32,
    /// The direction out of the hill, in the world (X, Z).
    way: [f32; 2],
}

/// How far out of the hill, and how far into it, an outcrop goes along the ground.
const FRONT_M: f32 = 3.5;
const BACK_M: f32 = 9.0;

impl Outcrop {
    fn new(
        r: &mut Rng,
        broken: Broken,
        half: f32,
        high: f32,
        out: f32,
        seed: u32,
        way: [f32; 2],
    ) -> Self {
        // Little rock at one side and more at the other: the same on both sides was a
        // ring round the hole.
        let (little, more) = (r.range(0.6, 3.0), r.range(4.5, 11.0));
        let (a, b) = (half + little, 1.4 * half + more);
        let (left, right) = if r.f() < 0.5 { (a, b) } else { (b, a) };
        let top = high + r.range(1.8, 4.0) + 0.4 * half;
        Self {
            thick: top - high - 1.2,
            wide: half + 4.0,
            down: 1000.0,
            broken,
            half,
            high,
            left,
            right,
            top,
            out: r.range(0.25, 0.85) * out,
            over: r.range(0.6, 1.2) * out,
            lean: r.range(-0.3, 0.3),
            seed,
            way,
        }
    }

    /// A shelf on a steep face with no way in: a hard bed that stands out, with the
    /// broken rock over and under it. `size`: 1 on a face of 12 m.
    fn shelf(r: &mut Rng, broken: Broken, out: f32, size: f32, seed: u32, way: [f32; 2]) -> Self {
        let side = |r: &mut Rng| size * r.range(4.5, 13.0);
        let (left, right) = (side(r), side(r));
        Self {
            broken,
            half: 0.0,
            high: 0.0,
            left,
            right,
            top: size * r.range(2.5, 6.0),
            down: size * r.range(1.5, 5.0),
            out: r.range(0.2, 0.7) * out,
            over: r.range(0.8, 1.5) * out * size.sqrt(),
            lean: r.range(-0.16, 0.16),
            thick: r.range(0.5, 1.7) * size.sqrt(),
            wide: r.range(0.75, 1.0) * left.min(right),
            seed,
            way,
        }
    }

    /// How far a world point is out of the face of the hill, about: from 0 on the
    /// ground. Over the foot of a cliff that is the way back to the cliff, so rock
    /// can hang out over the foot.
    pub(super) fn off(&self, w: V3, ground: impl Fn(f32, f32) -> f32) -> f32 {
        let above = w[1] - ground(w[0], w[2]);
        let gx = 0.5 * (ground(w[0] + 1.0, w[2]) - ground(w[0] - 1.0, w[2]));
        let gz = 0.5 * (ground(w[0], w[2] + 1.0) - ground(w[0], w[2] - 1.0));
        let mut off = above / (1.0 + gx * gx + gz * gz).sqrt();
        if above < 0.5 {
            return off;
        }
        for k in 1..=10 {
            let t = 0.5 * k as f32;
            if t >= off {
                break;
            }
            let over = w[1] - ground(w[0] - self.way[0] * t, w[2] - self.way[1] * t);
            off = off.min(t.hypot(over.max(0.0)));
        }
        off
    }

    /// How far into the hill the outcrop goes along the ground: a high one needs
    /// more, as its slope leans back.
    fn back(&self) -> f32 {
        BACK_M.max(1.2 * self.top)
    }

    /// How far the rock of the face goes in or out at a place, and how much wider
    /// (for the sides) and higher (for the top) the way in is there.
    fn pieces(&self, l: V3) -> [f32; 3] {
        let wavy =
            |scale: f32, k: u32| gradient_noise(l[0] / scale, l[1] / scale, self.seed ^ k).value;
        let own = |i: i32, j: i32, k: u32| hash01(i, j, self.seed ^ k) - 0.5;
        let groove = |at: f32, size: f32| {
            let near = (at - at.round()).abs() * size;
            -0.5 * (1.0 - smooth(0.04, 0.3, near))
        };
        let side = if l[0] < 0.0 { 1 } else { 2 };
        let y = l[1] + 0.35 * wavy(5.0, 12) + 0.06 * l[0];
        match self.broken {
            Broken::Beds(s) => {
                let v = y / s;
                let bed = v.floor() as i32;
                let u = l[0] / (3.4 * s) + own(bed, 3, 13) + 0.2 * wavy(1.8, 14);
                let piece = u.floor() as i32;
                let out = 2.0 * own(bed, 0, 15) + 1.1 * own(bed, piece, 16) + groove(v, s);
                [
                    out,
                    0.9 * (own(bed, side, 23) + 0.5),
                    0.5 * s * (own(piece, 1, 24) + 0.5),
                ]
            }
            Broken::Blocks(s) => {
                let v = y / s + 0.16 * l[0] / s;
                let row = v.floor() as i32;
                let u = l[0] / (1.25 * s) - 0.2 * l[1] / s + own(row, 1, 17);
                let block = u.floor() as i32;
                let out = 1.1 * own(row, block, 18) + groove(v, s).min(groove(u, 1.25 * s));
                [
                    out,
                    1.1 * (own(row, side, 23) + 0.5),
                    0.8 * s * (own(block, 1, 24) + 0.5),
                ]
            }
            Broken::Columns(s) => {
                let u = l[0] / s + 0.25 * own((l[1] / 3.0) as i32, 2, 19);
                let c = u.floor() as i32;
                let round = 2.0 * (u - u.floor() - 0.5);
                let out = 1.4 * own(c, 0, 21) - 0.45 * s * round * round;
                [out, 0.3, 1.6 * (own(c, 5, 20) + 0.5)]
            }
            Broken::Soft => [0.6 * wavy(2.2, 22), 0.3, 0.3],
        }
    }

    /// The place on the hill as high as `p`, on the way back into the hill.
    pub(super) fn behind(&self, p: V3, ground: impl Fn(f32, f32) -> f32) -> [f32; 2] {
        let at = |t: f32| [p[0] - self.way[0] * t, p[2] - self.way[1] * t];
        let mut best = (f32::MAX, at(0.0));
        for k in -4..=28i32 {
            let q = at(0.25 * k as f32);
            let miss = (ground(q[0], q[1]) - p[1]).abs() + 0.05 * k.abs() as f32;
            if miss < best.0 {
                best = (miss, q);
            }
        }
        best.1
    }

    /// The distance to the rock, about, for a local point that is `off` metres out
    /// of the face of the hill and `above` metres over the ground.
    pub(super) fn distance(&self, l: V3, off: f32, above: f32) -> f32 {
        // 1 in the middle, 0 at the edge: an uneven round patch on the hill.
        let x = l[0] / if l[0] < 0.0 { self.left } else { self.right };
        let up = l[1] / if l[1] < 0.0 { self.down } else { self.top };
        let z = l[2] / if l[2] < 0.0 { self.back() } else { FRONT_M };
        let edge = gradient_noise(l[0] / 4.3, l[1] / 4.3 + 0.2 * l[2], self.seed ^ 31).value;
        let inside = 1.0 - (x * x + up * up + z * z)
            + (0.15 + 0.45 * smooth(0.0, 1.5 + self.half, l[0].abs())) * edge;
        let far = off - self.out - self.over;
        if inside < -0.6 || far > 2.0 {
            return (1.5 * (-inside - 0.3)).max(far).max(0.6);
        }
        let [more, wider, higher] = self.pieces(l);
        let mut out = self.out * (1.0 - (1.0 - inside.clamp(0.0, 1.0)).powi(2)) + more;
        // The hard part over the way in stands out most.
        let roof = self.high + self.lean * l[0];
        let fall = (0.6 * self.thick).max(0.5);
        let hang = smooth(roof - 0.5, roof + 0.4, l[1])
            * (1.0 - smooth(roof + self.thick, roof + self.thick + fall, l[1]));
        let (from, to) = (self.half + 0.3 * (self.wide - self.half), self.wide);
        out += self.over * hang * (1.0 - smooth(from, to, l[0].abs()));
        // Only a steep face has bare rock: on the flat top of a small hill it would
        // stand up like a hump.
        let steep = 1.0 - off / above.max(0.01);
        out *= smooth(0.0, 0.3, inside)
            * if above > 0.3 {
                smooth(0.04, 0.3, steep)
            } else {
                1.0
            };
        // Under the ground where the patch ends. It goes in steeply there: rock that
        // is only just over the ground is a fringe of thin flakes.
        out -= 1.5 * (1.0 - smooth(-0.2, 0.15, inside));
        if out < 0.45 {
            out = 0.45 - 4.0 * (0.45 - out);
        }
        let rock = off - out;
        if self.half <= 0.0 {
            return rock;
        }
        // The way in: an arch with the steps of its rock.
        let arch = 0.25 * self.high * (l[0] / self.half).powi(2).min(1.0);
        let door = (l[0].abs() - self.half - wider).max(l[1] - self.high - 0.3 - higher + arch);
        rock.max(-door)
    }

    /// The box round the rock. `ground`: the hill in the frame of the mouth.
    fn reach(&self, ground: impl Fn(f32, f32) -> f32) -> (V3, V3) {
        let own = Self {
            way: [0.0, 1.0],
            ..self.clone()
        };
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let step = 0.8;
        let across = ((self.left + self.right) * 1.3 / step) as i32;
        let along = ((self.back() + FRONT_M + 4.0) * 1.3 / step) as i32;
        for i in 0..=across {
            let x = -1.3 * self.left + i as f32 * step;
            for k in 0..=along {
                let z = -1.3 * self.back() + k as f32 * step;
                let mut y = ground(x, z).max(-1.3 * if self.half > 0.0 { 0.8 } else { self.down });
                while y < 1.4 * self.top {
                    let p = [x, y, z];
                    if own.distance(p, own.off(p, &ground), y - ground(x, z)) < 0.3 {
                        for c in 0..3 {
                            lo[c] = lo[c].min(p[c] - step);
                            hi[c] = hi[c].max(p[c] + step);
                        }
                    }
                    y += step;
                }
            }
        }
        (lo, hi)
    }
}

/// Puts the pieces of one lintel together.
struct Pieces<'a> {
    parts: Vec<Part>,
    r: Rng,
    /// The height of the ground at a local point, over the floor of the door.
    ground: &'a dyn Fn(f32, f32) -> f32,
    /// True if a rock of this size can lie at a local point.
    free: &'a dyn Fn(f32, f32, f32) -> bool,
    half: f32,
    high: f32,
}

impl Pieces<'_> {
    /// What fell off: small pieces near the wall, the large ones rolled out
    /// farthest. `form`: the three half sizes of a piece of 1 m.
    fn apron(&mut self, form: V3, round: f32) {
        let n = 7 + (2.0 * self.half) as usize + self.r.int(0, 3) as usize;
        for i in 0..n {
            let t = self.r.f();
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let size = (0.42 + 0.8 * t * t * self.r.range(0.7, 1.2)).min(0.35 * self.high + 0.35);
            let z = 0.6 + t * (2.5 + 1.1 * self.half) + self.r.range(0.0, 0.8);
            let x = side * (LANE_M + size + self.r.f() * (0.6 + self.half + 0.6 * z));
            if !(self.free)(x, z, size) {
                continue;
            }
            let y = (self.ground)(x, z);
            // Not down a drop, and not up on the hill.
            if y.abs() > 2.5 {
                continue;
            }
            let h = form.map(|v| v * size * self.r.range(0.8, 1.2));
            let a = [
                self.r.range(-0.35, 0.35),
                self.r.range(-1.6, 1.6),
                self.r.range(-0.35, 0.35),
            ];
            self.parts
                .push(turned([x, y + 0.35 * h[1], z], h, a, round));
        }
    }
}

/// How a rock breaks: its pieces, how far a hard part stands out (from, to), and
/// the form and the round edge of what fell off.
fn breaks(rock: Rock, r: &mut Rng, big: f32) -> (Broken, (f32, f32), V3, f32) {
    match rock {
        Rock::Limestone | Rock::Sandstone | Rock::Gypsum | Rock::Salt => {
            let bed = r.range(0.75, 1.4);
            (Broken::Beds(bed), (1.3, 2.5), [1.0, 0.42, 0.8], 0.06)
        }
        Rock::Mudstone | Rock::Ironstone => {
            let bed = r.range(0.7, 1.0);
            (Broken::Beds(bed), (0.8, 1.4), [0.8, 0.4, 0.8], 0.12)
        }
        Rock::Granite | Rock::Quartzite | Rock::Marble => {
            let block = r.range(1.1, 1.9) + 0.5 * big;
            (Broken::Blocks(block), (1.2, 2.3), [0.85, 0.65, 0.75], 0.08)
        }
        Rock::Basalt => {
            let wide = r.range(0.8, 1.15);
            (Broken::Columns(wide), (1.1, 2.0), [0.5, 0.75, 0.5], 0.1)
        }
        Rock::Ice => (Broken::Soft, (1.2, 2.0), [0.0; 3], 0.0),
    }
}

/// Quartzite and marble keep their old beds, granite splits in sheets along its
/// face, and basalt lies flow on flow: on a face all of them make steps. (Blocks and
/// columns looked melted at this size.)
fn in_beds(broken: Broken, r: &mut Rng) -> Broken {
    match broken {
        Broken::Beds(s) => Broken::Beds(s),
        Broken::Soft => Broken::Soft,
        _ => Broken::Beds(r.range(1.1, 2.0)),
    }
}

/// Finds the foot of a cliff in a lake or the sea near a place, and gives the point
/// on it about a metre over the water.
///
/// Waves cut a cliff at the height of the water, so a real one has a notch there
/// with the rock over it hanging out.
pub(super) fn notch(zone: &Zone, p: [f32; 2]) -> Option<[f32; 2]> {
    let h = |x: f32, z: f32| zone.heights.sample_world(x, z);
    for k in 0..16 {
        let (s, c) = sin_cos(std::f32::consts::TAU * (k % 8) as f32 / 8.0);
        let far = 7.0 + 7.0 * (k / 8) as f32;
        let Some(water) = zone.water.at(&zone.heights, p[0] + c * far, p[1] + s * far) else {
            continue;
        };
        if water.body.kind == WaterKind::River || water.depth < 0.5 {
            continue;
        }
        let up = water.level + 1.1;
        // From the water back to the place.
        for i in 0..=2 * far as i32 {
            let t = far - 0.5 * i as f32;
            let q = [p[0] + c * t, p[1] + s * t];
            if h(q[0], q[1]) >= up {
                return Some(q);
            }
        }
    }
    None
}

/// Where a shelf is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Site {
    /// Beside a fall: the way to the water (X, Z) and how far it is. No rock goes
    /// past the edge of it.
    Fall([f32; 3]),
    /// Over the water at the foot of a cliff.
    Notch,
    /// On a dry face.
    Face,
}

impl Site {
    /// Which ones come first.
    pub(super) fn rank(self) -> u8 {
        match self {
            Site::Fall(_) => 0,
            Site::Notch => 1,
            Site::Face => 2,
        }
    }
}

/// The hard rock at both sides of the leaps of the falls: the place on the bank,
/// and the way to the water with how far it is.
///
/// A river falls where hard rock holds it up. That bed goes on beside the water, and
/// its broken edge stands out of the banks. With smooth banks a fall was a strip of
/// paper on a hill.
pub(super) fn beside_falls(zone: &Zone) -> Vec<([f32; 2], [f32; 3])> {
    let mut out = Vec::new();
    for f in &zone.water.falls {
        let c = &f.course;
        if f.thick || f.height_m < 7.0 || c.pts.len() < 8 {
            continue;
        }
        // The steepest places, from the lip down, each some way from the last one.
        let mut last = f32::MIN;
        for i in 0..c.pts.len() - 6 {
            let (a, b) = (&c.pts[i], &c.pts[i + 6]);
            let s = c.s_of(i);
            if a.water - b.water < 3.5 || s - last < 9.0 {
                continue;
            }
            last = s;
            let p = c.at(s + 1.0);
            for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                // More rock at one side than at the other.
                let far = 2.4 + 2.6 * hash01(i as i32, k as i32, f.number ^ zone.seed ^ 0xFA15);
                let n = side * (p.half + p.pool + far);
                let at = [p.x - p.dir[1] * n, p.z + p.dir[0] * n];
                out.push((at, [side * p.dir[1], -side * p.dir[0], far]));
            }
        }
    }
    out
}

/// A shelf of hard rock on a steep face at a place, if the face is high enough.
pub(super) fn shelf(
    zone: &Zone,
    at: [f32; 2],
    site: Site,
    style: &RockStyle,
    seed: u32,
) -> Option<Portal> {
    let wet = site == Site::Notch;
    let h = |x: f32, z: f32| zone.heights.sample_world(x, z);
    let slope = |e: f32| {
        [
            (h(at[0] + e, at[1]) - h(at[0] - e, at[1])) / (2.0 * e),
            (h(at[0], at[1] + e) - h(at[0], at[1] - e)) / (2.0 * e),
        ]
    };
    let g = slope(3.0);
    let steep = g[0].hypot(g[1]);
    if steep < 1.1 {
        return None;
    }
    let way = [-g[0] / steep, -g[1] / steep];
    let along = |t: f32| h(at[0] + way[0] * t, at[1] + way[1] * t);
    let face = along(-7.0) - along(7.0);
    let y = h(at[0], at[1]);
    if face < if wet { 5.0 } else { 8.0 } || along(-3.0) - y < 2.0 {
        return None;
    }
    let rock = zone.geology.as_ref()?.rock_at(at[0], at[1]);
    if rock == Rock::Ice {
        // Ice flows: it makes no shelf.
        return None;
    }
    let mut r = Rng::new(seed, 9);
    let size = (face / 13.0).clamp(0.7, 1.7) * r.range(0.7, 1.25);
    let (broken, far, _, _) = breaks(rock, &mut r, 0.5);
    let broken = in_beds(broken, &mut r);
    let far = r.range(far.0, far.1);
    let mut shelf = Outcrop::shelf(&mut r, broken, far, size, seed, way);
    if wet {
        // Nothing hangs in the water, so the bear can swim in under it.
        shelf.down = 0.9;
        shelf.lean = 0.0;
        shelf.over = 1.2 * shelf.over + 0.6;
        shelf.thick += 0.5;
    }
    let turn = [way[1], -way[0]];
    if let Site::Fall([x, z, far]) = site {
        let most = far + 0.5;
        // It shows beside the white water from far away.
        shelf.out = 1.5 * shelf.out + 0.3;
        shelf.over = 1.4 * shelf.over + 0.4;
        shelf.thick += 0.4;
        if x * turn[0] + z * turn[1] > 0.0 {
            shelf.right = shelf.right.min(most);
        } else {
            shelf.left = shelf.left.min(most);
        }
        shelf.wide = 0.9 * shelf.left.min(shelf.right);
    }
    let ground = |x: f32, z: f32| {
        h(
            at[0] + turn[0] * x - turn[1] * z,
            at[1] + turn[1] * x + turn[0] * z,
        ) - y
    };
    let parts_box = shelf.reach(ground);
    if parts_box.0[0] > parts_box.1[0] {
        return None;
    }
    let form = form_of(
        0,
        [at[0], y, at[1]],
        turn,
        Vec::new(),
        parts_box,
        (0.34 + 0.09 * size).min(0.55),
        seed,
    );
    Some(Portal::over_a_door(
        PortalKind::Shelf,
        [at[0], y, at[1]],
        (usize::MAX, 0),
        form,
        &style.look,
        Outline::Open,
        shelf,
    ))
}

/// The form of an outcrop. `parts`: the loose pieces in front.
fn form_of(
    number: usize,
    origin: V3,
    turn: [f32; 2],
    parts: Vec<Part>,
    parts_box: (V3, V3),
    voxel_m: f32,
    seed: u32,
) -> Form {
    let mut form = Form {
        kind: Kind::Tor,
        number: number as u32,
        origin,
        turn,
        parts_box,
        parts,
        holes: Vec::new(),
        blend_m: 0.22,
        fillet_m: 0.5,
        reach_m: 0.0,
        top_m: 0.0,
        size_m: 10.0,
        voxel_m,
        plan_warp_m: 0.0,
        thin_m: 0.8,
        fabric: Fabric::ALL,
        feet: Vec::new(),
        route: None,
        own: None,
        seed,
    };
    form.top_m = form.parts_aabb().1[1];
    form.reach_m = form.parts_radius() + form.fillet_m;
    form
}

/// Makes the rock over one mouth, if it has a door that fits.
pub(super) fn make(
    zone: &Zone,
    caves: &Caves,
    busy: &[Exclusion],
    (system, index): (usize, usize),
    m: &Mouth,
    style: &RockStyle,
    seed: u32,
) -> Option<Portal> {
    if m.kind != MouthKind::Hillside || m.front != MouthFront::Ground {
        return None;
    }
    let rock = zone.geology.as_ref()?.rock_at(m.pos[0], m.pos[2]);
    let out = normalize([-m.facing[0], 0.0, -m.facing[1]]);
    let turn = [out[2], -out[0]];
    let place = |o: [f32; 2], x: f32, z: f32| {
        [
            o[0] + turn[0] * x - turn[1] * z,
            o[1] + turn[1] * x + turn[0] * z,
        ]
    };
    let mouth = [m.pos[0], m.pos[2]];
    let d = door(zone, caves, &|x, z| place(mouth, x, z), m.pos[1])?;
    let o = place(mouth, 0.5 * (d.right - d.left), d.z);
    let ground = |x: f32, z: f32| {
        let p = place(o, x, z);
        zone.heights.sample_world(p[0], p[1]) - d.floor
    };
    let free = |x: f32, z: f32, size: f32| {
        let p = place(o, x, z);
        !crate::caves::wet_near(zone, p[0], p[1], size + 0.5)
            && !busy.iter().any(|b| {
                let away = (b.x - p[0]).hypot(b.z - p[1]);
                // Its own mouth is one of these places.
                (b.x - m.pos[0]).hypot(b.z - m.pos[2]) > 1.0 && away < b.radius + size
            })
            && caves.mouths().all(|a| {
                let own = (a.pos[0] - m.pos[0]).hypot(a.pos[2] - m.pos[2]) < 0.5;
                own || (a.pos[0] - p[0]).hypot(a.pos[2] - p[1]) > a.radius_m + size + 1.5
            })
    };
    let half = 0.5 * (d.left + d.right);
    // On a gentle slope only shreds of the rock came out of the ground.
    let steep = [-1.0f32, 0.0, 1.0].map(|s| {
        let x = s * (half + 3.0);
        (ground(x, -7.0) - ground(x, 1.0)) / 8.0
    });
    // Over a high and narrow crack it was a cap on a mushroom.
    if steep.iter().sum::<f32>() / 3.0 < STEEP || d.high > 4.0 * half {
        return None;
    }
    let mut b = Pieces {
        parts: Vec::new(),
        r: Rng::new(seed, 5),
        ground: &ground,
        free: &free,
        half,
        high: d.high,
    };
    let big = (0.16 * half + 0.1 * d.high).min(1.1);
    let (broken, far, form, round) = breaks(rock, &mut b.r, big);
    let broken = in_beds(broken, &mut b.r);
    let far = b.r.range(far.0, far.1) + 1.2 * big;
    let outcrop = Outcrop::new(&mut b.r, broken, half, d.high, far, seed, [out[0], out[2]]);
    if rock != Rock::Ice {
        b.apron(form, round);
    }
    let parts = b.parts;
    // The box of the form holds the outcrop too.
    let mut parts_box = Form::make_box(&parts);
    let (lo, hi) = outcrop.reach(ground);
    for k in 0..3 {
        parts_box.0[k] = parts_box.0[k].min(lo[k]);
        parts_box.1[k] = parts_box.1[k].max(hi[k]);
    }
    let size = 2.0 * half + d.high;
    let form = form_of(
        system * 100 + index,
        [o[0], d.floor, o[1]],
        turn,
        parts,
        parts_box,
        (0.3 + 0.012 * size).clamp(0.32, 0.6),
        seed,
    );
    Some(Portal::over_a_door(
        PortalKind::Lintel,
        m.pos,
        (system, index),
        form,
        &style.look,
        Outline::Door {
            w: half,
            h: d.high,
            lane: LANE_M,
        },
        outcrop,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The outcrop leaves the way in free, stands out over it and ends in the hill.
    #[test]
    fn an_outcrop_leaves_the_way_in_free() {
        // A steep hill: 60 degrees.
        let hill = |_: f32, z: f32| -1.73 * z;
        let off = |l: V3| (l[1] - hill(l[0], l[2])) * 0.5;
        for seed in 0..40u32 {
            let mut r = Rng::new(seed, 1);
            let (half, high) = (r.range(0.7, 6.0), r.range(1.2, 9.0));
            let broken = [
                Broken::Beds(1.1),
                Broken::Blocks(1.5),
                Broken::Columns(0.9),
                Broken::Soft,
            ][seed as usize % 4];
            let far = r.range(1.0, 2.5);
            let c = Outcrop::new(&mut r, broken, half, high, far, seed, [0.0, 1.0]);
            let mut over = 0;
            for i in 0..=20 {
                let x = (i as f32 / 10.0 - 1.0) * half * 0.95;
                for k in 0..=140 {
                    let z = -10.0 + 0.1 * k as f32;
                    for y in [0.2, 0.4 * high, 0.7 * high] {
                        assert!(
                            c.distance([x, y, z], off([x, y, z]), 2.0 * off([x, y, z])) > 0.0,
                            "{seed}"
                        );
                    }
                    let up = [x, high + 1.5, z];
                    over += (off(up) > 0.4 && c.distance(up, off(up), 2.0 * off(up)) < 0.0) as u32;
                }
                // Far from the way in there is no rock.
                let z = -(high + 2.0) / 1.73;
                let side = [3.0 * c.right, high + 2.0, z];
                assert!(c.distance(side, off(side), 2.0 * off(side)) > 0.0, "{seed}");
            }
            assert!(over > 2, "{seed}: no rock over the way in: {over}");
        }
    }
}

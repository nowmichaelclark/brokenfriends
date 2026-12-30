//! The rock over a way in, for the caves with a shape of their own (2026-12-30).
//!
//! A mouth that is only a hole in a slope looks as if a drill made it. A real
//! one has a story: the soft or broken rock went first, so a hard part hangs out
//! over the way in, and what fell off it lies in front. The rock makes both:
//!
//! - **Beds** (limestone, sandstone, gypsum, salt, ironstone, mudstone): a step at
//!   each thick bed. Slabs lie in front.
//! - **Blocks** (granite, quartzite, marble): blocks between the cracks, some
//!   farther out than others. Blocks lie in front.
//! - **Columns** (basalt): a row of columns, and over the way in hang their broken
//!   ends, as the pipes of an organ. Short drums lie in front.
//! - **Ice**: soft bulges.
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
use crate::geology::Rock;
use crate::highlands::Zone;
use crate::noise::{gradient_noise, hash01};
use crate::scatter::Exclusion;

/// The smallest and the largest way in that gets a lintel: half its width, and its
/// height.
const HALF_M: (f32, f32) = (0.7, 8.0);
const HIGH_M: (f32, f32) = (1.1, 13.0);
/// Half the width of the lane before the mouth that stays free.
const LANE_M: f32 = 1.3;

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
        while value(x, low - 0.2, z) < 0.0 && low > from - 5.0 {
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
    /// How much higher that part is at one side.
    lean: f32,
    seed: u32,
}

/// How far out of the hill, and how far into it, an outcrop goes along the ground.
const FRONT_M: f32 = 3.5;
const BACK_M: f32 = 9.0;

impl Outcrop {
    fn new(r: &mut Rng, broken: Broken, half: f32, high: f32, out: f32, seed: u32) -> Self {
        let side = |r: &mut Rng| half + r.range(2.5, 7.5) + 0.5 * half;
        Self {
            broken,
            half,
            high,
            left: side(r),
            right: side(r),
            top: high + r.range(2.2, 5.0) + 0.5 * half,
            out: 0.5 * out,
            over: r.range(0.6, 1.2) * out,
            lean: r.range(-0.22, 0.22),
            seed,
        }
    }

    /// How far the rock of the face goes in or out at a place, and how much wider
    /// (for the sides) and higher (for the top) the way in is there.
    fn pieces(&self, l: V3) -> [f32; 3] {
        let wavy =
            |scale: f32, k: u32| gradient_noise(l[0] / scale, l[1] / scale, self.seed ^ k).value;
        let own = |i: i32, j: i32, k: u32| hash01(i, j, self.seed ^ k) - 0.5;
        let groove = |at: f32, size: f32| {
            let near = (at - at.round()).abs() * size;
            -0.35 * (1.0 - smooth(0.05, 0.45, near))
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
                let out = 2.2 * own(row, block, 18) + groove(v, s).min(groove(u, 1.25 * s));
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

    /// The distance to the rock, about, for a local point that is `off` metres out
    /// of the face of the hill.
    pub(super) fn distance(&self, l: V3, off: f32) -> f32 {
        // 1 in the middle, 0 at the edge: an uneven round patch on the hill.
        let x = l[0] / if l[0] < 0.0 { self.left } else { self.right };
        let up = (l[1] / self.top).max(0.0);
        let z = l[2] / if l[2] < 0.0 { BACK_M } else { FRONT_M };
        let edge = gradient_noise(l[0] / 3.1, l[1] / 3.1 + 0.3 * l[2], self.seed ^ 31).value;
        let inside = 1.0 - (x * x + up * up + z * z) + 0.35 * edge;
        let far = off - self.out - self.over;
        if inside < -0.6 || far > 2.0 {
            return (1.5 * (-inside - 0.3)).max(far).max(0.6);
        }
        let [more, wider, higher] = self.pieces(l);
        let mut out = self.out * (1.0 - (1.0 - inside.clamp(0.0, 1.0)).powi(2)) + 0.8 * more;
        // The hard part over the way in stands out most.
        let roof = self.high + self.lean * l[0];
        let hang =
            smooth(roof - 0.5, roof + 0.4, l[1]) * (1.0 - smooth(roof + 1.2, self.top, l[1]));
        out += self.over * hang * (1.0 - smooth(self.half + 0.5, self.half + 4.0, l[0].abs()));
        out *= smooth(0.0, 0.35, inside);
        // Under the ground where the patch ends.
        out -= 1.2 * (1.0 - smooth(-0.2, 0.2, inside));
        let rock = off - out;
        // The way in: an arch with the steps of its rock.
        let arch = 0.25 * self.high * (l[0] / self.half).powi(2).min(1.0);
        let door = (l[0].abs() - self.half - wider).max(l[1] - self.high - 0.3 - higher + arch);
        rock.max(-door)
    }

    /// The box round the rock. `ground`: the hill in the frame of the mouth.
    fn reach(&self, ground: impl Fn(f32, f32) -> f32) -> (V3, V3) {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let step = 0.5;
        let across = ((self.left + self.right) * 1.3 / step) as i32;
        let along = ((BACK_M + FRONT_M) * 1.3 / step) as i32;
        for i in 0..=across {
            let x = -1.3 * self.left + i as f32 * step;
            for k in 0..=along {
                let z = -1.3 * BACK_M + k as f32 * step;
                let y = ground(x, z);
                let slope = [y - ground(x + step, z), step, y - ground(x, z + step)];
                let n = normalize(slope);
                // Out of the hill, as far as there is rock.
                let mut off = 0.0;
                while off < 6.0 {
                    let p = [x + n[0] * off, y + n[1] * off, z + n[2] * off];
                    if self.distance(p, off) > 0.3 {
                        break;
                    }
                    for c in 0..3 {
                        lo[c] = lo[c].min(p[c] - 0.6);
                        hi[c] = hi[c].max(p[c] + 0.6);
                    }
                    off += 0.4;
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
    let mut b = Pieces {
        parts: Vec::new(),
        r: Rng::new(seed, 5),
        ground: &ground,
        free: &free,
        half,
        high: d.high,
    };
    let big = (0.16 * half + 0.1 * d.high).min(1.1);
    let (broken, far, form, round) = match rock {
        Rock::Limestone | Rock::Sandstone | Rock::Gypsum | Rock::Salt => {
            let bed = b.r.range(0.75, 1.4);
            (Broken::Beds(bed), (1.3, 2.5), [1.0, 0.42, 0.8], 0.06)
        }
        Rock::Mudstone | Rock::Ironstone => {
            let bed = b.r.range(0.7, 1.0);
            (Broken::Beds(bed), (0.8, 1.4), [0.8, 0.4, 0.8], 0.12)
        }
        Rock::Granite | Rock::Quartzite | Rock::Marble => {
            let block = b.r.range(1.1, 1.9) + 0.5 * big;
            (Broken::Blocks(block), (1.2, 2.3), [0.85, 0.65, 0.75], 0.08)
        }
        Rock::Basalt => {
            let wide = b.r.range(0.8, 1.15);
            (Broken::Columns(wide), (1.1, 2.0), [0.5, 0.75, 0.5], 0.1)
        }
        Rock::Ice => (Broken::Soft, (1.2, 2.0), [0.0; 3], 0.0),
    };
    let far = b.r.range(far.0, far.1) + 1.2 * big;
    let outcrop = Outcrop::new(&mut b.r, broken, half, d.high, far, seed);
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
    let mut form = Form {
        kind: Kind::Tor,
        number: (system * 100 + index) as u32,
        origin: [o[0], d.floor, o[1]],
        turn,
        parts_box,
        parts,
        holes: Vec::new(),
        blend_m: 0.22,
        fillet_m: 0.5,
        reach_m: 0.0,
        top_m: 0.0,
        size_m: size,
        voxel_m: (0.3 + 0.012 * size).clamp(0.32, 0.6),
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
            let c = Outcrop::new(&mut r, broken, half, high, far, seed);
            let mut over = 0;
            for i in 0..=20 {
                let x = (i as f32 / 10.0 - 1.0) * half * 0.95;
                for k in 0..=40 {
                    let z = -4.0 + 0.2 * k as f32;
                    for y in [0.2, 0.4 * high, 0.7 * high] {
                        assert!(c.distance([x, y, z], off([x, y, z])) > 0.0, "{seed}");
                    }
                    let up = [x, high + 1.5, z];
                    over += (off(up) > 0.4 && c.distance(up, off(up)) < 0.0) as u32;
                }
                // Far from the way in there is no rock.
                let z = -(high + 2.0) / 1.73;
                let side = [3.0 * c.right, high + 2.0, z];
                assert!(c.distance(side, off(side)) > 0.0, "{seed}");
            }
            assert!(over > 10, "{seed}: no rock over the way in: {over}");
        }
    }
}

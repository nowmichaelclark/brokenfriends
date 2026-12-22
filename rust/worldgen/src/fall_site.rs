//! The site of a waterfall (2026-12-21): one course for the ground, the
//! water and the falling sheet.
//!
//! Before this module, three parts of the code made a fall: the bed
//! stamps (a capsule along each 2 m river cell), the river levels, and the
//! curtain mesh (rows across the zigzag path of the cells). They did not
//! agree. A fall 138 m wide on a path of 13 m got a pool like a coin and a
//! row of water that stood in the air (seed 5).
//!
//! Now each fall has a [`Course`]: a smooth line from the river above the
//! lip to the river below the pool, with the height of the bed, the height
//! of the water and the half width at each point. All three parts read it:
//!
//! - [`build_sites`] shapes the ground from the course, and gives the river
//!   its wet samples and levels from it,
//! - `water_mesh.rs` leaves out the river quads that the sheet covers
//!   ([`Waterfall::covers`]),
//! - `waterfall_mesh.rs` lets the water run along the course and fall.
//!
//! **Coordinates.** `s` is the distance along the line (0 at the lip), `n`
//! the distance across it. The lip of a real fall is not straight: the
//! middle, where most water flows, wears back fastest. So the bed and the
//! water are functions of `sigma = s - shift(n)`, and the rows of the sheet
//! are lines of equal `sigma`: they follow the lip.
//!
//! **The form** ([`FallForm`]) comes from the ground: how steep and high the
//! reach is, and how hard the rock is there (slow noise). Hard rock over
//! soft gives one plunge, layered rock gives tiers, a smooth massive slope
//! gives a slide, broken rock gives a cascade.
//!
//! **Pools.** A free jet digs a pool. Its depth follows Veronese (1937):
//! `1.9 * H^0.225 * q^0.54`, with roots in place of the powers so that all
//! computers give the same bits. The water line is the bed filled up to
//! the next sill downstream, so a pool is always level and always full.

use crate::fall_shape::{FallShapeParams, Shaped};
use crate::heightmap::HeightMap;
use crate::noise::gradient_noise;
use crate::water::{rand, RiverEdge, Water, WaterKind, WaterParams};
use crate::waterfalls::Waterfall;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The distance between two points of a course, in metres.
pub const COURSE_STEP_M: f32 = 0.5;

/// The width that `fall_shape.rs` wants for a fall, and the coarse cells of
/// its steep reach (as samples, the lip first).
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub top: f32,
    pub bottom: f32,
    pub reach: Vec<(u32, u32)>,
}

/// The form of a fall: how its bed drops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FallForm {
    /// One free drop over a hard edge (or as few as the slope allows).
    #[default]
    Plunge,
    /// Steps of layered rock with a pool on each.
    Tiered,
    /// A smooth steep slope: the water stays on the rock.
    Slide,
    /// Many small steps of broken rock.
    Cascade,
}

impl FallForm {
    pub const ALL: [FallForm; 4] = [
        FallForm::Plunge,
        FallForm::Tiered,
        FallForm::Slide,
        FallForm::Cascade,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FallForm::Plunge => "plunge",
            FallForm::Tiered => "tiered",
            FallForm::Slide => "slide",
            FallForm::Cascade => "cascade",
        }
    }
}

/// One point of a course.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CoursePoint {
    pub x: f32,
    pub z: f32,
    /// The direction of the flow (unit).
    pub dir: [f32; 2],
    /// The height of the bed and of the still water line here.
    pub bed: f32,
    pub water: f32,
    /// Half the width of the stream, and how much further its pool goes.
    pub half: f32,
    pub pool: f32,
}

/// The line of a fall, from the river above it to the river below it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Course {
    /// The points, `COURSE_STEP_M` apart.
    pub pts: Vec<CoursePoint>,
    /// The index of the lip and of the foot in `pts`.
    pub lip: usize,
    pub foot: usize,
    /// How far the sides of the lip stand in front of its middle, in
    /// metres, and the size of its smaller bays.
    pub horseshoe: f32,
    pub bays: f32,
    pub seed: u32,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Course {
    /// The distance along the line at an index (0 at the lip).
    pub fn s_of(&self, i: usize) -> f32 {
        (i as f32 - self.lip as f32) * COURSE_STEP_M
    }

    /// The first and the last distance.
    pub fn range(&self) -> (f32, f32) {
        (self.s_of(0), self.s_of(self.pts.len().saturating_sub(1)))
    }

    /// The point at a distance `s`, between its neighbours.
    pub fn at(&self, s: f32) -> CoursePoint {
        let f = (s / COURSE_STEP_M + self.lip as f32).clamp(0.0, (self.pts.len() - 1) as f32);
        let i = (f as usize).min(self.pts.len().saturating_sub(2));
        let t = f - i as f32;
        let (a, b) = (&self.pts[i], &self.pts[(i + 1).min(self.pts.len() - 1)]);
        let l = |p: f32, q: f32| p + (q - p) * t;
        let d = [l(a.dir[0], b.dir[0]), l(a.dir[1], b.dir[1])];
        let dl = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-6);
        CoursePoint {
            x: l(a.x, b.x),
            z: l(a.z, b.z),
            dir: [d[0] / dl, d[1] / dl],
            bed: l(a.bed, b.bed),
            water: l(a.water, b.water),
            half: l(a.half, b.half),
            pool: l(a.pool, b.pool),
        }
    }

    /// How far the bed at `n` across lags behind the middle, in metres.
    pub fn shift(&self, s: f32, n: f32) -> f32 {
        if self.horseshoe <= 0.0 && self.bays <= 0.0 {
            return 0.0;
        }
        // The width here, not at the lip: a source starts as a thread.
        let half = self.at(s).half.max(self.pts[self.lip].half).max(1.0);
        let u = (n / half).clamp(-1.4, 1.4);
        // The ramps at both ends are long, so `s` to `sigma` never folds.
        let ramp = 6.0 + 3.0 * (self.horseshoe * 2.0 + self.bays);
        let end = self.s_of(self.foot);
        let win = smooth((s + ramp) / ramp) * smooth((end + ramp - s) / ramp);
        let bay = if self.bays > 0.0 {
            let wave = (half * 0.45).max(4.0);
            self.bays
                * gradient_noise(n / wave + 7.3, 0.5, self.seed ^ 0xBA75).value
                * (1.0 - smooth(u.abs() - 0.6) * 0.5)
        } else {
            0.0
        };
        win * (self.horseshoe * u * u + bay)
    }

    /// The bed coordinate of a place.
    pub fn sigma(&self, s: f32, n: f32) -> f32 {
        s - self.shift(s, n)
    }

    /// The place (x, z) and the flow direction at `sigma`, `n`.
    pub fn place(&self, sigma: f32, n: f32) -> ([f32; 2], [f32; 2]) {
        let mut s = sigma;
        for _ in 0..4 {
            s = sigma + self.shift(s, n);
        }
        let p = self.at(s);
        let (lo, hi) = self.range();
        // Past the ends the line goes on straight.
        let over = if s < lo {
            s - lo
        } else if s > hi {
            s - hi
        } else {
            0.0
        };
        (
            [
                p.x + p.dir[0] * over - p.dir[1] * n,
                p.z + p.dir[1] * over + p.dir[0] * n,
            ],
            p.dir,
        )
    }

    /// The nearest point of the line: the distance along it and across it.
    /// `None` if the place is before the start or past the end.
    pub fn project(&self, x: f32, z: f32) -> Option<(f32, f32)> {
        let n = self.pts.len();
        if n < 2 {
            return None;
        }
        let d2 = |i: usize| (self.pts[i].x - x).powi(2) + (self.pts[i].z - z).powi(2);
        // The nearest of each eighth point, then of those near it.
        let far = (0..n).step_by(8).min_by(|&a, &b| d2(a).total_cmp(&d2(b)))?;
        let (lo, hi) = (far.saturating_sub(8), (far + 8).min(n - 1));
        let i = (lo..=hi).min_by(|&a, &b| d2(a).total_cmp(&d2(b)))?;
        // How far the place is past the cross line of a point. The cross
        // lines turn evenly from point to point, so the distance along the
        // line has no steps, also far out on the outside of a bend.
        let past = |i: usize| {
            let p = &self.pts[i];
            (x - p.x) * p.dir[0] + (z - p.z) * p.dir[1]
        };
        let (mut i, mut a) = (i, past(i));
        for _ in 0..16 {
            if a >= 0.0 {
                if i == n - 1 {
                    break;
                }
                let b = past(i + 1);
                if b < 0.0 {
                    let t = a / (a - b);
                    let (p, q) = (&self.pts[i], &self.pts[i + 1]);
                    let mix = |a: f32, b: f32| a + (b - a) * t;
                    let (dx, dz) = (x - mix(p.x, q.x), z - mix(p.z, q.z));
                    let d = [mix(p.dir[0], q.dir[0]), mix(p.dir[1], q.dir[1])];
                    let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-3);
                    let across = (dz * d[0] - dx * d[1]) / l;
                    return Some((self.s_of(i) + t * COURSE_STEP_M, across));
                }
                (i, a) = (i + 1, b);
            } else {
                if i == 0 {
                    break;
                }
                i -= 1;
                a = past(i);
            }
        }
        let p = &self.pts[i];
        let across = (z - p.z) * p.dir[0] - (x - p.x) * p.dir[1];
        if (i == 0 && a < -COURSE_STEP_M) || (i == n - 1 && a > COURSE_STEP_M) {
            return None;
        }
        Some((self.s_of(i) + a.clamp(-1.0, 1.0), across))
    }

    /// `true` where the water runs steeper than a rapid: the sheet draws
    /// it, the river grid does not.
    pub fn steep_at(&self, sigma: f32) -> bool {
        let a = self.at(sigma - 0.75).water;
        let b = self.at(sigma + 0.75).water;
        (a - b) / 1.5 > STEEP_WATER
    }

    /// The box (x0, z0, x1, z1) of the line with a margin.
    fn bounds(&self, margin: f32) -> [f32; 4] {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in &self.pts {
            let m = p.half + p.pool + margin;
            b[0] = b[0].min(p.x - m);
            b[1] = b[1].min(p.z - m);
            b[2] = b[2].max(p.x + m);
            b[3] = b[3].max(p.z + m);
        }
        b
    }

    /// A course along a line of points (x, y, z) with widths: a stream of
    /// `joins.rs`, or a fall that has no site. The bed is `depth` under the
    /// water, and the water line follows the points.
    pub fn along(path: &[[f32; 3]], widths: &[f32], depth: f32, seed: u32) -> Self {
        let line: Vec<Raw> = path
            .iter()
            .enumerate()
            .map(|(k, p)| Raw {
                x: p[0],
                z: p[2],
                level: p[1],
                bed: p[1] - depth,
                width: widths[k.min(widths.len() - 1)],
                cell: u32::MAX,
            })
            .collect();
        let (mut line, _) = resample(&line, 0);
        smooth_line(&mut line, 2.0);
        let mut pts: Vec<CoursePoint> = line
            .iter()
            .map(|r| CoursePoint {
                x: r.x,
                z: r.z,
                bed: r.bed,
                water: r.level,
                half: r.width * 0.5,
                ..CoursePoint::default()
            })
            .collect();
        directions(&mut pts, 2);
        let foot = pts.len() - 1;
        Self {
            pts,
            lip: 0,
            foot,
            horseshoe: 0.0,
            bays: 0.0,
            seed,
        }
    }
}

/// From this width on, a fall is wide: its line is straighter, and it takes
/// in the small falls close to it.
const WIDE_M: f32 = 22.0;

/// Water that drops more than this (rise over run) is drawn by the sheet.
const STEEP_WATER: f32 = 0.45;

/// A point of the raw line, with what it carries from the river cells.
#[derive(Clone, Copy, Debug)]
struct Raw {
    x: f32,
    z: f32,
    level: f32,
    bed: f32,
    width: f32,
    cell: u32,
}

/// The same line with a point each `COURSE_STEP_M`. Gives the index of the
/// new point nearest to the old point `mark`.
fn resample(line: &[Raw], mark: usize) -> (Vec<Raw>, usize) {
    let mut run = vec![0.0f32; line.len()];
    for k in 1..line.len() {
        run[k] = run[k - 1] + (line[k].x - line[k - 1].x).hypot(line[k].z - line[k - 1].z);
    }
    let total = run[line.len() - 1];
    let n = ((total / COURSE_STEP_M).round() as usize).max(2);
    let mut k = 0;
    let out = (0..=n)
        .map(|i| {
            let d = total * i as f32 / n as f32;
            while k + 2 < line.len() && run[k + 1] < d {
                k += 1;
            }
            let (a, b) = (&line[k], &line[k + 1]);
            let t = ((d - run[k]) / (run[k + 1] - run[k]).max(1e-4)).clamp(0.0, 1.0);
            let l = |p: f32, q: f32| p + (q - p) * t;
            Raw {
                x: l(a.x, b.x),
                z: l(a.z, b.z),
                level: l(a.level, b.level),
                bed: l(a.bed, b.bed),
                width: l(a.width, b.width),
                cell: if t < 0.5 { a.cell } else { b.cell },
            }
        })
        .collect();
    let at = (run[mark] / total.max(1e-4) * n as f32).round() as usize;
    (out, at.min(n))
}

/// Smooths the places of a line over about `radius_m` (three box passes).
/// The window gets smaller at the ends, so they stay where they are.
fn smooth_line(line: &mut [Raw], radius_m: f32) {
    let r = (radius_m / COURSE_STEP_M).round() as usize;
    let n = line.len();
    for _ in 0..3 {
        // Prefix sums: a wide window costs no more than a narrow one.
        let mut px = vec![0.0f64; n + 1];
        let mut pz = vec![0.0f64; n + 1];
        for i in 0..n {
            px[i + 1] = px[i] + f64::from(line[i].x);
            pz[i + 1] = pz[i] + f64::from(line[i].z);
        }
        for (i, p) in line.iter_mut().enumerate() {
            let w = r.min(i).min(n - 1 - i);
            let (a, b) = (i - w, i + w + 1);
            let c = (b - a) as f64;
            p.x = ((px[b] - px[a]) / c) as f32;
            p.z = ((pz[b] - pz[a]) / c) as f32;
        }
    }
}

/// Sets the flow direction of each point from its neighbours `w` away.
fn directions(pts: &mut [CoursePoint], w: usize) {
    let n = pts.len();
    let dirs: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let (a, b) = (&pts[i.saturating_sub(w)], &pts[(i + w).min(n - 1)]);
            let (dx, dz) = (b.x - a.x, b.z - a.z);
            let l = (dx * dx + dz * dz).sqrt();
            if l > 1e-4 {
                [dx / l, dz / l]
            } else {
                [1.0, 0.0]
            }
        })
        .collect();
    for (p, d) in pts.iter_mut().zip(dirs) {
        p.dir = d;
    }
}

/// How hard and how layered the rock is at a place, 0 to 1 each. Slow
/// noise, so falls that are near each other are alike.
fn rock_at(x: f32, z: f32, seed: u32) -> (f32, f32) {
    let hard = gradient_noise(x / 420.0, z / 420.0, seed ^ 0x40CC).value * 0.9 + 0.5;
    let layers = gradient_noise(x / 300.0 + 9.0, z / 300.0, seed ^ 0x1A7E).value * 0.9 + 0.5;
    (hard.clamp(0.0, 1.0), layers.clamp(0.0, 1.0))
}

/// The form of a fall from its ground: the drop, the slope of the reach,
/// the width and the rock.
fn form_of(drop: f32, slope: f32, width: f32, rock: (f32, f32)) -> FallForm {
    let (hard, layers) = rock;
    if width >= 22.0 {
        // Much water keeps one edge, or two in layered rock.
        return if layers > 0.62 && drop > 18.0 {
            FallForm::Tiered
        } else {
            FallForm::Plunge
        };
    }
    if drop < 5.0 {
        return if hard > 0.4 {
            FallForm::Plunge
        } else {
            FallForm::Cascade
        };
    }
    if slope > 1.7 {
        return FallForm::Plunge;
    }
    if layers > 0.55 {
        FallForm::Tiered
    } else if hard > 0.55 {
        // Massive hard rock: gentle slopes are slides.
        if slope < 1.0 {
            FallForm::Slide
        } else {
            FallForm::Plunge
        }
    } else if hard > 0.3 {
        FallForm::Tiered
    } else {
        FallForm::Cascade
    }
}

/// The bed profile of a fall.
struct Profile {
    bed: Vec<f32>,
    /// Extra half width of the pools.
    pool: Vec<f32>,
}

struct ProfileInput<'a> {
    nat: &'a [f32],
    lip: usize,
    foot: usize,
    /// The deepest cut allowed at each point.
    cut: &'a [f32],
    width: f32,
    /// The water of the fall for each metre of its width (m²/s).
    q: f32,
    form: FallForm,
    source: bool,
    key: u32,
    seed: u32,
}

/// Drops the bed from the lip to the foot in steps. Each step leaves the
/// natural line at a brink, falls down a face, and runs flat until the
/// natural line comes down to it: so the ground is only cut, never filled.
fn make_profile(inp: &ProfileInput, p: &FallShapeParams) -> Profile {
    let n = inp.nat.len();
    let mut bed = inp.nat.to_vec();
    let mut pool = vec![0.0f32; n];
    let end = inp.nat[inp.foot];
    let r = |i: usize, salt: u32| rand(inp.key ^ (i as u32).wrapping_mul(0x9E37), inp.seed, salt);
    let steps = |m: f32| (m / COURSE_STEP_M).round().max(1.0) as usize;
    if inp.form == FallForm::Slide {
        // The rock of a slide has long, low swells: the water leaves the
        // rock a little over each.
        for (i, bed) in bed.iter_mut().enumerate().take(inp.foot).skip(inp.lip) {
            let s = (i - inp.lip) as f32 * COURSE_STEP_M;
            let edge = (s / 4.0)
                .min((inp.foot - i) as f32 * COURSE_STEP_M / 4.0)
                .min(1.0);
            let wave = gradient_noise(s / 7.0, 0.5, inp.key ^ 0x511D).value;
            *bed -= (0.5 + wave).clamp(0.0, 1.0) * 1.3 * edge;
        }
        for i in 1..=inp.foot {
            bed[i] = bed[i].min(bed[i - 1]);
        }
    }
    let face = match inp.form {
        FallForm::Cascade => p.face_slope_cascade,
        _ => p.face_slope,
    };
    let strata = p.strata_m.0 + (p.strata_m.1 - p.strata_m.0) * r(0, 80);
    let mut i = inp.lip
        + if inp.source {
            steps(3.0).min(inp.foot - inp.lip)
        } else {
            0
        };
    let mut k = 0usize;
    while i + 2 < inp.foot && inp.form != FallForm::Slide {
        let z0 = bed[i];
        let left = z0 - end;
        if left < 0.8 {
            break;
        }
        k += 1;
        // A great step: a high free fall that cut an alcove in the slope.
        let great = match inp.form {
            FallForm::Plunge => k == 1 || r(k, 84) < 0.5,
            FallForm::Tiered => r(k, 84) < p.great_step_chance,
            _ => false,
        };
        let deeper = if great && left > 12.0 {
            (p.great_cut_m * (0.55 + 0.45 * r(k, 85)) - p.cut_max_m).max(0.0)
        } else {
            0.0
        };
        let want = match inp.form {
            FallForm::Plunge => left,
            FallForm::Tiered if great => left * (0.5 + 0.5 * r(k, 86)),
            // Many low steps and a few high ones.
            FallForm::Tiered => strata * (0.25 + 1.35 * r(k, 81) * r(k, 87).max(0.3)),
            _ => 0.9 + 2.4 * r(k, 82),
        };
        let mut h = want.min(left);
        if left - h < 0.4 * h {
            h = left;
        }
        // The largest step that the cut limit allows.
        let (h, base, next) = loop {
            let run = steps((h / face).max(0.6));
            let base = (i + run).min(inp.foot);
            let z = (z0 - h).min(inp.nat[base]).max(end);
            let mut j = base;
            let mut ok = true;
            while j < inp.foot && inp.nat[j] > z + 0.02 {
                let most = inp.cut[j] + if inp.cut[j] > 2.0 { deeper } else { 0.0 };
                if inp.nat[j] - z > most {
                    ok = false;
                    break;
                }
                j += 1;
            }
            if ok || h < 0.6 {
                break (z0 - z, base, j);
            }
            h *= 0.85;
        };
        if h < 0.6 {
            // No room for a step (a side river comes in here): go on along
            // the natural bed.
            i += 2;
            bed[i] = bed[i].min(bed[i - 1]);
            continue;
        }
        let z = z0 - h;
        for (a, b) in bed.iter_mut().enumerate().take(base + 1).skip(i) {
            let t = (a - i) as f32 / (base - i).max(1) as f32;
            // The brink is worn round.
            *b = z0 - h * (0.35 * t * t + 0.65 * t);
        }
        for b in bed.iter_mut().take(next.max(base) + 1).skip(base) {
            *b = b.min(z);
        }
        dig_pool(&mut bed, &mut pool, base, next.max(base), h, inp, p);
        // The last step of a tread keeps the bed going down.
        i = next.max(base + 1);
        if i < inp.foot {
            bed[i] = bed[i].min(z);
        }
        // A chute: the water runs down the open slope for a while.
        if inp.form == FallForm::Tiered && r(k, 88) < p.chute_chance {
            for _ in 0..steps(3.0 + 11.0 * r(k, 89)) {
                if i + 1 >= inp.foot {
                    break;
                }
                i += 1;
                bed[i] = bed[i].min(bed[i - 1]);
            }
        }
    }
    Profile { bed, pool }
}

/// Digs the plunge pool of a step: where the jet lands, as deep as the
/// water can dig, and never past the end of the tread (`next`): the rock
/// there is the sill that holds the pool.
fn dig_pool(
    bed: &mut [f32],
    pool: &mut [f32],
    base: usize,
    next: usize,
    h: f32,
    inp: &ProfileInput,
    p: &FallShapeParams,
) {
    if h < 1.6 {
        return;
    }
    let depth = (1.9 * h.sqrt().sqrt() * inp.q.sqrt() * p.scour_part).clamp(0.5, p.scour_max_m);
    // The last pool can go on into the river below.
    let room = if next >= inp.foot {
        (bed.len() - 1 - base) as f32 * COURSE_STEP_M * 0.6
    } else {
        (next - base) as f32 * COURSE_STEP_M - 1.0
    };
    let long = (3.0 + 2.2 * depth + 0.18 * h + 0.1 * inp.width).min(room);
    if long < 2.5 {
        return;
    }
    let depth = depth.min(long * 0.45);
    let n = (long / COURSE_STEP_M) as usize;
    let z = bed[base];
    for a in 0..=n {
        let i = base + a;
        if i >= bed.len() {
            break;
        }
        // Deepest at a third of its length.
        let t = a as f32 / n as f32;
        let d = if t < 0.33 {
            0.35 + 0.65 * smooth(t / 0.33)
        } else {
            1.0 - smooth((t - 0.33) / 0.67)
        };
        bed[i] = bed[i].min(z - depth * d);
        let round = (1.0 - (2.0 * t - 0.8).powi(2)).max(0.0).sqrt();
        pool[i] = pool[i].max(
            round
                * (0.35 * long)
                    .min(1.0 + 0.45 * inp.width)
                    .min(p.pool_side_max_m),
        );
    }
}

/// The height of the ground at `out` metres past the edge of the stream:
/// the lowest and the highest that the site allows.
fn banks(bed: f32, water: f32, out: f32, wall: f32) -> (f32, f32) {
    if out <= 0.0 {
        return (bed, bed);
    }
    // A bank that holds the water, then a natural slope of loose rock
    // below the site and a wall of rock above it.
    let crest = water.max(bed) + 0.45;
    let bank = bed + (crest - bed) * smooth(out / 1.4);
    let low = bank - (out - 3.5).max(0.0) * 0.55;
    (low, bank + out * wall)
}

/// Gives each fall of the zone its course, shapes the ground from it and
/// gives the river its wet samples there.
pub(crate) fn build_sites(
    heights: &mut HeightMap,
    riverbed: &mut [u8],
    water: &mut Water,
    shaped: Shaped,
    seed: u32,
    p: &FallShapeParams,
    wp: &WaterParams,
) {
    if water.falls.is_empty() {
        return;
    }
    let wants = &shaped.wants;
    let mut ground = shaped.ground;
    // The width of the river itself. The stamps of a wide fall are wider.
    let (natural, (coarse, step)) = (shaped.natural, shaped.cells);
    // The width that the old stamps cut.
    let stamped = shaped.width;
    // The water of the channel at each cell, before the sites change it.
    let channel_width: Vec<f32> = water.river_cells.iter().map(|c| c.width_m).collect();
    let cell_sample: Vec<(u32, u32)> = water.river_cells.iter().map(|c| c.sample).collect();
    let coarse_at = |c: u32| {
        let s = cell_sample[c as usize];
        s.1 as usize / step * coarse + s.0 as usize / step
    };
    let stamp_width = |c: u32| stamped[coarse_at(c)];
    // `true` where an old stamp is wider than the river.
    let is_wide = |c: u32| stamp_width(c) > natural[coarse_at(c)] * 1.15 + 0.5;
    let river_width = |c: u32| {
        if is_wide(c) {
            natural[coarse_at(c)]
        } else {
            channel_width[c as usize]
        }
    };
    // The cells of each fall, with those that lie between its steps.
    let mut chains: Vec<Vec<u32>> = water
        .falls
        .iter()
        .map(|f| {
            let last = *f.cells.last().unwrap_or(&u32::MAX);
            let mut row = vec![f.cells[0]];
            while row[row.len() - 1] != last {
                let next = water.river_cells[row[row.len() - 1] as usize].next;
                if next == u32::MAX {
                    return f.cells.clone();
                }
                row.push(next);
            }
            row
        })
        .collect();
    let size = heights.size;
    let half_size = size as f32 * 0.5;
    let spacing = heights.spacing;
    let bridges = bridge(water);
    // The main cell above each cell (the widest, then the first).
    let cells_n = water.river_cells.len();
    let mut up_main = vec![u32::MAX; cells_n];
    let mut ups = vec![0u8; cells_n];
    for (i, c) in water.river_cells.iter().enumerate() {
        if c.next == u32::MAX {
            continue;
        }
        let r = c.next as usize;
        ups[r] = ups[r].saturating_add(1);
        let best = up_main[r];
        if best == u32::MAX || c.width_m > water.river_cells[best as usize].width_m {
            up_main[r] = i as u32;
        }
    }
    let mut in_chain: HashMap<u32, usize> = HashMap::new();
    for (k, ids) in chains.iter().enumerate() {
        for &c in ids {
            in_chain.entry(c).or_insert(k);
        }
    }
    // The wish of each fall: the reach that `fall_shape.rs` found starts at
    // most a few cells above or below the first step of the river.
    let cell_at: HashMap<(u32, u32), u32> = water
        .river_cells
        .iter()
        .enumerate()
        .map(|(i, c)| (c.sample, i as u32))
        .collect();
    // The bed of a reach on the natural ground. The river stamps gave it
    // one plain cliff; the site shapes its own steps from this line.
    let mut natural_bed: HashMap<u32, f32> = HashMap::new();
    for w in wants {
        let ids: Vec<u32> = w
            .reach
            .iter()
            .map_while(|s| cell_at.get(s).copied())
            .collect();
        if ids.len() < 3 {
            continue;
        }
        let bed = |c: u32| water.river_cells[c as usize].bed;
        let top = |c: u32| {
            let s = water.river_cells[c as usize].sample;
            ground[s.1 as usize * size + s.0 as usize]
        };
        let n = ids.len() - 1;
        let (lip, foot) = (ids[0], ids[n]);
        let depth = (
            (top(lip) - bed(lip)).max(0.0),
            (top(foot) - bed(foot)).max(0.0),
        );
        let mut after = bed(foot);
        for (k, &c) in ids.iter().enumerate().rev() {
            let t = k as f32 / n as f32;
            let own = top(c) - depth.0 - (depth.1 - depth.0) * t;
            after = own.clamp(after, bed(lip).max(after));
            natural_bed.insert(c, after);
        }
    }
    let mut want_of: Vec<Option<&Want>> = vec![None; chains.len()];
    for w in wants {
        let Some(&c0) = cell_at.get(&w.reach[0]) else {
            continue;
        };
        let find = |next: &dyn Fn(u32) -> u32, most: usize| {
            let mut c = c0;
            for _ in 0..most {
                if c == u32::MAX {
                    return None;
                }
                if let Some(&k) = in_chain.get(&c) {
                    return Some(k);
                }
                c = next(c);
            }
            None
        };
        let down = |c: u32| water.river_cells[c as usize].next;
        let up = |c: u32| up_main[c as usize];
        if let Some(k) = find(&down, 14).or_else(|| find(&up, 5)) {
            if want_of[k].is_none_or(|o| w.top > o.top) {
                want_of[k] = Some(w);
            }
        }
    }
    // The widest falls first: a wide fall takes in the small ones in its
    // way.
    let mut order: Vec<usize> = (0..chains.len()).collect();
    let wish = |k: usize| want_of[k].map_or(0.0, |w| w.top.max(w.bottom));
    order.sort_by(|&a, &b| wish(b).total_cmp(&wish(a)).then(a.cmp(&b)));
    let mut gone = vec![false; chains.len()];
    let mut done = vec![false; chains.len()];
    // The river cells that a site has made.
    let mut made: HashSet<u32> = HashSet::new();
    // The samples of the channels that are made: no other site changes them.
    let mut taken = vec![false; size * size];
    // The level of the water of each site on its banks.
    let mut edges: HashMap<u32, f32> = HashMap::new();
    // All wet river samples: (cell, level). The sites change them.
    let mut wet: BTreeMap<u32, (u32, f32)> = water
        .river_samples
        .iter()
        .zip(&water.river_sample_cell)
        .zip(&water.river_sample_level)
        .map(|((&s, &c), &l)| (s, (c, l)))
        .collect();

    // A fall goes on to the foot of its reach: below the plain cliff of the
    // stamps the river has no steps, but the natural ground still drops.
    for k in 0..chains.len() {
        let Some(end) = want_of[k].and_then(|w| w.reach.iter().rev().find_map(|s| cell_at.get(s)))
        else {
            continue;
        };
        if water.falls[k].joins.is_some() || gone[k] {
            continue;
        }
        let mut more: Vec<u32> = Vec::new();
        let mut eaten: Vec<usize> = Vec::new();
        let mut c = *chains[k].last().unwrap();
        for _ in 0..want_of[k].map_or(0, |w| w.reach.len()) {
            c = water.river_cells[c as usize].next;
            if c == u32::MAX {
                break;
            }
            if let Some(&o) = in_chain.get(&c).filter(|&&o| o != k && !gone[o]) {
                if chains[o][0] != c || water.falls[o].joins.is_some() {
                    // Another river falls here: the two sites join.
                    break;
                }
                // A fall in the way: all of it goes into this one.
                more.extend(&chains[o]);
                eaten.push(o);
                c = *chains[o].last().unwrap();
            } else {
                more.push(c);
            }
            if more.contains(end) {
                for m in &more {
                    in_chain.insert(*m, k);
                }
                for &o in &eaten {
                    gone[o] = true;
                }
                chains[k].append(&mut more);
                break;
            }
        }
    }

    let mut falls = std::mem::take(&mut water.falls);
    // A river that joins a fall from the side comes after that fall: it
    // runs down into the bed that is there.
    let joins_side = |k: usize| -> Option<usize> {
        let mut at = *chains[k].last()?;
        loop {
            let c = water.river_cells[at as usize].next;
            if c == u32::MAX {
                return None;
            }
            if let Some(&o) = in_chain.get(&c).filter(|&&o| o != k && !gone[o]) {
                let main = chains[o][0] == c && up_main[c as usize] == at;
                return (!main).then_some(o);
            }
            at = c;
        }
    };
    let mut sorted: Vec<usize> = Vec::new();
    let mut placed = vec![false; chains.len()];
    for k in order {
        let mut row = vec![k];
        while let Some(o) = joins_side(row[row.len() - 1]).filter(|o| !row.contains(o)) {
            row.push(o);
        }
        for o in row.into_iter().rev() {
            if !std::mem::replace(&mut placed[o], true) {
                sorted.push(o);
            }
        }
    }
    let mut turn = 0;
    let mut again = true;
    loop {
        if turn == sorted.len() {
            // A site can take in only the first cells of the next fall. The
            // rest of that fall gets its own site, joined to the first.
            if !std::mem::replace(&mut again, false) {
                break;
            }
            for o in 0..chains.len() {
                if !gone[o] || falls[o].joins.is_some() {
                    continue;
                }
                let rest: Vec<u32> = chains[o]
                    .iter()
                    .copied()
                    .skip_while(|c| made.contains(c))
                    .take_while(|c| !made.contains(c))
                    .collect();
                if rest.len() < 3 {
                    continue;
                }
                for &c in &rest {
                    in_chain.insert(c, o);
                }
                chains[o] = rest;
                (gone[o], want_of[o]) = (false, None);
                sorted.push(o);
            }
            if turn == sorted.len() {
                break;
            }
        }
        let k = sorted[turn];
        turn += 1;
        if gone[k] {
            continue;
        }
        let f = &mut falls[k];
        let ids = &chains[k];
        let want = want_of[k];
        let natural = water.river_cells[ids[0] as usize].width_m;
        let (mut top_w, mut foot_w) = want.map_or((natural, natural), |w| (w.top, w.bottom));

        // The cells above the lip and below the foot. The line stops half
        // way to the next fall.
        let run_of = |a: u32, b: u32| {
            let (a, b) = (
                &water.river_cells[a as usize],
                &water.river_cells[b as usize],
            );
            (a.sample.0 as f32 - b.sample.0 as f32).hypot(a.sample.1 as f32 - b.sample.1 as f32)
                * spacing
        };
        // A wide fall takes in the falls that are closer than `take`.
        let walk =
            |first: u32, reach: f32, take: f32, next: &dyn Fn(u32) -> u32| -> (Vec<u32>, End) {
                let mut out: Vec<u32> = Vec::new();
                let (mut at, mut run) = (first, 0.0f32);
                // How far the wide stamps still reach along the river.
                let mut pad = 0.0f32;
                // The length where the site could end.
                let mut free: Option<usize> = None;
                loop {
                    let c = next(at);
                    if c == u32::MAX || (free.is_some() && run > reach.max(MEET_M) + MEET_M) {
                        return match free {
                            Some(n) => {
                                out.truncate(n);
                                (out, End::Free)
                            }
                            None => (out, End::River),
                        };
                    }
                    if made.contains(&c) {
                        return (out, End::Side(c));
                    }
                    run += run_of(at, c);
                    pad -= run_of(at, c);
                    if let Some(&o) = in_chain.get(&c) {
                        if o != k && !gone[o] && (run > take || done[o]) {
                            // The other half is its part, if its own line comes
                            // here: not if this river joins it from the side.
                            let comes = water.river_cells[at as usize].next != c
                                || (chains[o][0] == c && up_main[c as usize] == at);
                            if !comes {
                                return (out, End::Side(c));
                            }
                            if let Some(n) = free {
                                out.truncate(n);
                                return (out, End::Free);
                            }
                            out.truncate(out.len() / 2 + 1);
                            return (out, End::Met);
                        }
                    }
                    out.push(c);
                    at = c;
                    // Also over the rest of the wide stamps.
                    if is_wide(c) || natural_bed.contains_key(&c) {
                        pad = stamp_reach(stamp_width(c));
                    }
                    // A short way on to a site that is made: they join.
                    if run >= reach && pad <= 0.0 && free.is_none() {
                        free = Some(out.len());
                    }
                }
            };
        let wide = top_w.max(foot_w);
        let up_len = (wide * p.ramp_up_widths).clamp(8.0, p.ramp_max_m);
        let down_len = (wide * p.ramp_down_widths + f.height_m * 0.3).clamp(12.0, p.ramp_max_m);
        let take = if wide >= WIDE_M { wide * 0.5 } else { 0.0 };
        let (ups_ids, start_at) = walk(ids[0], up_len, take, &|c| up_main[c as usize]);
        let from_source = start_at == End::River;
        let foot_id = *ids.last().unwrap();
        let (down_ids, end_at) = if f.joins.is_some() {
            (Vec::new(), End::Free)
        } else {
            walk(foot_id, down_len, take, &|c| {
                water.river_cells[c as usize].next
            })
        };
        for c in ups_ids.iter().chain(&down_ids) {
            if let Some(&o) = in_chain.get(c) {
                gone[o] |= o != k;
            }
        }
        let to_mouth = end_at == End::River;
        done[k] = true;
        let raw_of = |c: u32| {
            let cell = &water.river_cells[c as usize];
            let [x, z] = cell.at;
            let bed = natural_bed.get(&c).copied().unwrap_or(cell.bed);
            Raw {
                x,
                z,
                level: bed + cell.level - cell.bed,
                bed,
                width: stamp_width(c),
                cell: c,
            }
        };
        let mut line: Vec<Raw> = ups_ids.iter().rev().map(|&c| raw_of(c)).collect();
        if let End::Side(c) = start_at {
            line.insert(0, raw_of(c));
        }
        // A source that is a lake: the line starts in the lake.
        let mut lake_above = None;
        if from_source {
            let first = line.first().copied().unwrap_or(raw_of(ids[0]));
            let then = if line.len() > 1 {
                line[1]
            } else {
                raw_of(ids[1.min(ids.len() - 1)])
            };
            if let Some((more, l)) = from_lake(water, &first, &then, wide) {
                lake_above = Some(l);
                line.splice(0..0, more);
            }
        }
        let lip_raw = line.len();
        line.extend(ids.iter().map(|&c| raw_of(c)));
        let mut foot_raw = line.len() - 1;
        line.extend(down_ids.iter().map(|&c| raw_of(c)));
        if let End::Side(c) = end_at {
            line.push(raw_of(c));
        }
        // A river from the side ends where it comes to the channel of the
        // other site, on the water that is there.
        if let End::Side(main) = end_at {
            let at = |r: &Raw| {
                let (x, z) = water.nearest_sample(r.x, r.z)?;
                Some(z * size + x)
            };
            let meets = (lip_raw + 1..line.len()).find_map(|i| {
                let j = at(&line[i]).filter(|&j| taken[j])?;
                wet.get(&(j as u32)).map(|w| (i, heights.data[j], w.1))
            });
            if let Some((i, bed, level)) = meets {
                line.truncate(i + 1);
                foot_raw = foot_raw.min(i);
                let last = &mut line[i];
                (last.bed, last.level) = (bed.min(last.bed.max(bed - 0.3)), level);
                // It goes on into that channel, so its last drop has a place
                // to land.
                let from = *last;
                let to = water.river_cells[main as usize].at;
                let (dx, dz) = (to[0] - from.x, to[1] - from.z);
                let l = dx.hypot(dz);
                if l > 1.0 {
                    let on = (l + 1.5).min(5.0) / l;
                    line.push(Raw {
                        x: from.x + dx * on,
                        z: from.z + dz * on,
                        ..from
                    });
                }
            }
        }
        // The river ends in a lake: the line goes on over the lake, so the
        // pool and the foam are on it.
        if to_mouth {
            if let Some(more) = into_lake(water, &line, wide) {
                line.extend(more);
            }
        }
        let (line0, lip) = resample(&line, lip_raw);
        let foot = {
            let (_, at) = resample(&line, foot_raw);
            at.max(lip + 2).min(line0.len() - 1)
        };
        // The line is as straight as the fall is wide: a wide fall cannot
        // turn with each river cell. Where the river bends more than that,
        // the fall gets narrower.
        let mut pts_line;
        loop {
            let w = top_w.max(foot_w);
            let mut fits = false;
            pts_line = line0.clone();
            for part in [0.45f32, 0.8, 1.2] {
                pts_line = line0.clone();
                smooth_line(&mut pts_line, (part * w).clamp(3.0, 90.0));
                fits = w * 0.5 <= tightest_bend(&pts_line, lip, foot, w) * 0.85;
                if fits || w < WIDE_M {
                    break;
                }
            }
            if fits || w <= 6.0 {
                break;
            }
            top_w *= 0.88;
            foot_w *= 0.88;
        }
        // Water that comes out of the ground here: it starts as a thread.
        let source = ups_ids.is_empty() && lake_above.is_none();
        let nat: Vec<f32> = {
            let mut b: Vec<f32> = pts_line.iter().map(|r| r.bed).collect();
            for i in 1..b.len() {
                b[i] = b[i].min(b[i - 1]);
            }
            // Out of a lake: the bed is below the lake.
            if let Some(l) = lake_above {
                b.iter_mut().for_each(|b| *b = b.min(l - 0.5));
            }
            b
        };
        // The width must fit the ground at the lip: much lower ground
        // beside it would let the water run off.
        let mut dirs: Vec<CoursePoint> = pts_line
            .iter()
            .map(|r| CoursePoint {
                x: r.x,
                z: r.z,
                ..CoursePoint::default()
            })
            .collect();
        directions(&mut dirs, 4);
        let side_low = |i: usize, n: f32| {
            let d = &dirs[i];
            [-1.0f32, 1.0]
                .iter()
                .map(|s| heights.sample_world(d.x - d.dir[1] * n * s, d.z + d.dir[0] * n * s))
                .fold(f32::MAX, f32::min)
        };
        loop {
            let w = top_w;
            let low = side_low(lip, w * 0.5);
            if w <= 6.0 || low > nat[lip] - (p.fill_max_m + 0.05 * w) {
                break;
            }
            top_w *= 0.85;
            foot_w *= 0.85;
        }

        let drop = (nat[lip] - nat[foot]).max(0.1);
        let run = ((foot - lip) as f32 * COURSE_STEP_M).max(1.0);
        let lip_sample = water.river_cells[ids[0] as usize].sample;
        let key = lip_sample.0 ^ (lip_sample.1 << 12);
        let (lx, lz) = (pts_line[lip].x, pts_line[lip].z);
        let form = form_of(drop, drop / run, top_w, rock_at(lx, lz, seed));
        // The water over the lip for each metre of width: critical flow,
        // `1.7 * depth^1.5`. A wide fall is deeper at its lip.
        let lip_depth = (0.18 + 0.05 * top_w.sqrt() + 0.004 * top_w).min(1.0);
        let q = 1.7 * lip_depth * lip_depth.sqrt();
        // The deepest cut: less where another river comes in.
        let mut cut = vec![p.cut_max_m + 0.12 * top_w; nat.len()];
        for (i, r) in pts_line.iter().enumerate() {
            if ups[r.cell as usize % ups.len().max(1)] > 1 && i > lip + 4 {
                let reach = (6.0 / COURSE_STEP_M) as usize;
                for c in cut
                    .iter_mut()
                    .take((i + reach).min(nat.len()))
                    .skip(i.saturating_sub(reach))
                {
                    *c = 1.5;
                }
            }
        }
        let profile = make_profile(
            &ProfileInput {
                nat: &nat,
                lip,
                foot,
                cut: &cut,
                width: top_w,
                q,
                form,
                source,
                key,
                seed,
            },
            p,
        );
        // The water line: the depth of the river, thin over a drop, then
        // filled up to the next sill downstream.
        let bed = profile.bed;
        let m = bed.len();
        let mut level = vec![0.0f32; m];
        for i in 0..m {
            let own = (pts_line[i].level - pts_line[i].bed).max(0.2);
            let ahead = (bed[i] - bed[(i + 4).min(m - 1)]).max(0.0);
            let thin = smooth(ahead / 1.5);
            level[i] = bed[i] + own + (0.18f32.min(own) - own) * thin;
        }
        level[m - 1] = level[m - 1].max(pts_line[m - 1].level);
        for i in (0..m - 1).rev() {
            level[i] = level[i].max(level[i + 1]);
        }
        if let Some(l) = lake_above {
            // The river leaves the lake at its level.
            for v in level.iter_mut().take(lip) {
                *v = v.min(l);
            }
        }
        for i in 1..m {
            level[i] = level[i].min(level[i - 1]);
        }
        let up_ramp = (lip as f32 * COURSE_STEP_M).max(1.0);
        let down_ramp = ((m - 1 - foot) as f32 * COURSE_STEP_M).max(1.0);
        // How fast a spring gets wide: it has the width of the river at the
        // end of the course.
        let spring = {
            let own = river_width(pts_line[m - 1].cell);
            ((own - 1.4) / ((m - lip) as f32 * COURSE_STEP_M * 0.8).max(1.0)).clamp(0.08, 0.5)
        };
        let mut pts = dirs;
        for i in 0..m {
            let own = river_width(pts_line[i].cell);
            let s = (i as f32 - lip as f32) * COURSE_STEP_M;
            let w = if i < lip {
                // From the lake at full width, else a funnel.
                let t = if lake_above.is_some() {
                    0.0
                } else {
                    smooth(-s / up_ramp)
                };
                top_w + (own - top_w) * t
            } else if i <= foot {
                let t = smooth((i - lip) as f32 / (foot - lip).max(1) as f32);
                top_w + (foot_w - top_w) * t
            } else {
                let t = smooth((i - foot) as f32 * COURSE_STEP_M / down_ramp);
                foot_w + (own - foot_w) * t
            };
            let w = if source {
                // A spring: it takes in more water all the way down.
                w.min(1.4 + spring * s.max(0.0))
            } else {
                w
            };
            pts[i].bed = bed[i];
            pts[i].water = level[i];
            // The water reaches a little past the bed, onto its banks.
            pts[i].half = (w * 0.5 + 0.35).max(if source { 0.6 } else { 0.85 });
            pts[i].pool = profile.pool[i];
        }
        let r_shoe = rand(key, seed, 70);
        let shoe = if source {
            0.5 * (top_w + foot_w)
        } else {
            top_w
        } * p.lip_curve_part
            * r_shoe
            * f32::from(form != FallForm::Slide);
        let course = Course {
            pts,
            lip,
            foot,
            horseshoe: shoe.min(run * 0.6 + 4.0),
            bays: (0.035 * top_w).min(3.0),
            seed: seed ^ key,
        };
        // The ground and the water of the site.
        let wall = p.wall_slope.0 + (p.wall_slope.1 - p.wall_slope.0) * rand(key, seed, 83);
        let mine: HashSet<u32> = ups_ids
            .iter()
            .chain(ids.iter())
            .chain(down_ids.iter())
            .copied()
            .collect();
        // How far the river stamps cut to each side of the line.
        let stamp: Vec<f32> = pts_line
            .iter()
            .map(|r| {
                if is_wide(r.cell) || natural_bed.contains_key(&r.cell) {
                    stamp_reach(r.width)
                } else {
                    0.0
                }
            })
            .collect();
        shape(
            heights,
            riverbed,
            water,
            (&mut wet, &mut edges),
            (&mut ground, &mut taken),
            &Site {
                course: &course,
                stamp: &stamp,
                wall,
                cells: &pts_line.iter().map(|r| r.cell).collect::<Vec<_>>(),
                mine: &mine,
                source,
                met: (
                    matches!(start_at, End::Met | End::Side(_)) || lake_above.is_some(),
                    end_at != End::Free,
                ),
                size,
                half_size,
                spacing,
            },
        );
        made.extend(&mine);
        // The river cells follow the new bed.
        for &c in &mine {
            // The other sites start from what this one made.
            natural_bed.remove(&c);
            let [x, z] = water.river_cells[c as usize].at;
            let near = course.project(x, z).unwrap_or_else(|| {
                // Just past an end of the line.
                let (a, b) = (&course.pts[0], &course.pts[course.pts.len() - 1]);
                let (lo, hi) = course.range();
                let first = (x - a.x).hypot(z - a.z) < (x - b.x).hypot(z - b.z);
                (if first { lo } else { hi }, 0.0)
            });
            {
                let (s, n) = near;
                let q = course.at(course.sigma(s, n));
                // A river from the side comes to the new line.
                let on = course.at(s);
                let cell = &mut water.river_cells[c as usize];
                cell.at = [on.x, on.z];
                cell.level = q.water;
                cell.bed = q.bed;
                cell.width_m = 2.0 * q.half;
            }
        }
        f.form = form;
        f.unit_flow = q;
        set_path(f, course);
    }
    let mut falls: Vec<Waterfall> = falls
        .into_iter()
        .zip(&gone)
        .filter(|(_, g)| !**g)
        .map(|(f, _)| f)
        .collect();
    crate::waterfalls::choose_features(&mut falls, wp);
    water.falls = falls;
    drop_scraps(water, &mut wet, &taken);
    write_samples(water, heights, &wet, &edges);
    // A bridge without a course has no bed.
    for c in bridges {
        let next = water.river_cells[c as usize].next;
        if !(made.contains(&c) && made.contains(&next)) {
            water.river_cells[c as usize].next = u32::MAX;
        }
    }
    water.settle(heights);
    recount(water, heights);
}

/// Joins a river that ends on dry ground to the head of a river close by.
///
/// The coarse drainage of the highlands filled a hollow there with a pool,
/// and the bed of a wide fall cut the hollow away: no lake is left, and the
/// water would end at nothing. Gives the cells that have a new `next`.
fn bridge(water: &mut Water) -> Vec<u32> {
    let cells = &water.river_cells;
    let mut fed = vec![false; cells.len()];
    for c in cells.iter().filter(|c| c.next != u32::MAX) {
        fed[c.next as usize] = true;
    }
    let place = |i: usize| (cells[i].at[0], cells[i].at[1]);
    let dry = |i: usize| {
        let (x, z) = place(i);
        still_near(water, x, z, LAKE_NEAR_M).is_none()
    };
    let heads: Vec<usize> = (0..cells.len()).filter(|&i| !fed[i] && dry(i)).collect();
    let mut taken = HashSet::new();
    let mut out = Vec::new();
    for i in (0..cells.len()).filter(|&i| cells[i].next == u32::MAX && fed[i] && dry(i)) {
        let (x, z) = place(i);
        let mut best: Option<(f32, usize)> = None;
        for &h in &heads {
            let (hx, hz) = place(h);
            let d = (hx - x).hypot(hz - z);
            let level = cells[h].level;
            let below = level <= cells[i].level + 0.3 && level > cells[i].level - 12.0;
            if d > BRIDGE_M || !below || taken.contains(&h) || best.is_some_and(|b| b.0 <= d) {
                continue;
            }
            let mut end = h;
            while cells[end].next != u32::MAX {
                end = cells[end].next as usize;
            }
            if end != i {
                best = Some((d, h));
            }
        }
        if let Some((_, h)) = best {
            taken.insert(h);
            out.push((i as u32, h as u32));
        }
    }
    for &(i, h) in &out {
        water.river_cells[i as usize].next = h;
    }
    out.into_iter().map(|(i, _)| i).collect()
}

/// Gives a fall its course, and the path, the widths and the sizes that
/// other parts read (the push on the bear, the rocks, the audit).
pub(crate) fn set_path(f: &mut Waterfall, course: Course) {
    let step = 4;
    let mut path = Vec::new();
    let mut widths = Vec::new();
    let mut i = course.lip;
    loop {
        let p = &course.pts[i];
        path.push([p.x, p.water, p.z]);
        widths.push(p.half * 2.0);
        if i == course.foot {
            break;
        }
        i = (i + step).min(course.foot);
    }
    let (t, b) = (path[0], path[path.len() - 1]);
    let (dx, dz) = (b[0] - t[0], b[2] - t[2]);
    let l = (dx * dx + dz * dz).sqrt();
    f.dir = if l > 1e-3 {
        [dx / l, dz / l]
    } else {
        course.pts[course.lip].dir
    };
    f.height_m = t[1] - b[1];
    f.length_m = path
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]))
        .sum::<f32>()
        .max(1.0);
    f.width_m = widths.iter().copied().fold(0.0, f32::max);
    f.path = path;
    f.widths = widths;
    f.course = course;
}

/// The tightest bend (radius in metres) of the line near the fall.
fn tightest_bend(line: &[Raw], lip: usize, foot: usize, w: f32) -> f32 {
    let around = (0.5 * w / COURSE_STEP_M) as usize;
    let (a, b) = (
        lip.saturating_sub(around),
        (foot + around).min(line.len() - 1),
    );
    let k = 8usize;
    let mut out = f32::MAX;
    for i in (a + k)..b.saturating_sub(k) {
        let (p, q, r) = (&line[i - k], &line[i], &line[i + k]);
        let (ux, uz) = (q.x - p.x, q.z - p.z);
        let (vx, vz) = (r.x - q.x, r.z - q.z);
        let (lu, lv) = ((ux * ux + uz * uz).sqrt(), (vx * vx + vz * vz).sqrt());
        if lu < 1e-3 || lv < 1e-3 {
            continue;
        }
        let sin = ((ux * vz - uz * vx) / (lu * lv)).abs();
        if sin > 1e-4 {
            out = out.min(0.5 * (lu + lv) / sin);
        }
    }
    out
}

/// The level of a lake or pond within `reach` m of a place.
fn still_near(water: &Water, x: f32, z: f32, reach: f32) -> Option<f32> {
    let r = reach as i32;
    let mut best: Option<(i32, f32)> = None;
    for dz in -r..=r {
        for dx in -r..=r {
            let Some((sx, sz)) = water.nearest_sample(x + dx as f32, z + dz as f32) else {
                continue;
            };
            if let Some(b) = water.body_at_sample(sx, sz) {
                let d = dx * dx + dz * dz;
                if b.kind != WaterKind::River && best.is_none_or(|q| d < q.0) {
                    best = Some((d, b.level));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// The line from inside the lake that feeds a river to its first cell, and
/// the level of the lake.
fn from_lake(water: &Water, first: &Raw, then: &Raw, wide: f32) -> Option<(Vec<Raw>, f32)> {
    let still = |x: f32, z: f32| {
        let (sx, sz) = water.nearest_sample(x, z)?;
        let b = water.body_at_sample(sx, sz)?;
        (b.kind != WaterKind::River).then_some(b.level)
    };
    let level = still_near(water, first.x, first.z, LAKE_NEAR_M)?;
    // Away from the first cell, on the way that has the most lake: the
    // straight way back counts a little more.
    let (bx, bz) = (first.x - then.x, first.z - then.z);
    let bl = (bx * bx + bz * bz).sqrt().max(1e-3);
    let mut best = (0.0f32, [0.0f32; 2]);
    for k in 0..24 {
        let (s, c) = crate::detmath::sin_cos(k as f32 * std::f32::consts::TAU / 24.0);
        let turn = (c * bx + s * bz) / bl;
        if turn < -0.2 {
            continue;
        }
        let wet = (1..=LAKE_NEAR_M as i32 + 3)
            .filter(|&k| still(first.x + c * k as f32, first.z + s * k as f32).is_some())
            .count() as f32;
        let score = wet * (0.6 + 0.4 * turn);
        if wet > 0.0 && score > best.0 {
            best = (score, [c, s]);
        }
    }
    if best.0 <= 0.0 {
        return None;
    }
    let mut out = Vec::new();
    let reach = (LAKE_NEAR_M + 3.0).max(5.0 + wide * 0.5).min(60.0) as usize;
    let mut met = false;
    for k in 1..=reach {
        let (x, z) = (
            first.x + best.1[0] * k as f32,
            first.z + best.1[1] * k as f32,
        );
        let here = still(x, z).is_some();
        if met && !here {
            break;
        }
        met |= here;
        out.push(Raw {
            x,
            z,
            level,
            bed: (level - 0.4).max(first.bed),
            ..*first
        });
    }
    out.reverse();
    Some((out, level))
}

/// The line past a river mouth, over the lake that it runs into: far
/// enough for the pool of a fall at the mouth.
fn into_lake(water: &Water, line: &[Raw], wide: f32) -> Option<Vec<Raw>> {
    let n = line.len();
    let (more, l) = from_lake(water, &line[n - 1], &line[n.saturating_sub(4)], wide)?;
    Some(
        more.into_iter()
            .rev()
            .map(|r| Raw {
                bed: r.bed.min(l - 0.3),
                ..r
            })
            .collect(),
    )
}

/// A river that starts or ends this close to a lake is joined to it.
const LAKE_NEAR_M: f32 = 13.0;

/// The longest bridge from the end of a river to the head of the next one.
const BRIDGE_M: f32 = 80.0;

/// A piece of river water with fewer samples than this is a scrap.
const SCRAP_SAMPLES: usize = 50;

/// The shore of calm water is this far past the width of the course.
const SHORE_OUT_M: f32 = 0.4;

/// Two sites on one river that are closer than this join.
const MEET_M: f32 = 60.0;

/// The wet samples of all rivers: the river cell and the level of each.
type WetSamples = BTreeMap<u32, (u32, f32)>;

/// How the line of a site ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// On the river, which goes on with its own bed.
    Free,
    /// At the course of another fall.
    Met,
    /// At this cell of a site that is made before, or of a fall that
    /// this river joins from the side.
    Side(u32),
    /// Where the river starts or ends.
    River,
}

/// How far the old stamps of a river of this width cut to each side.
fn stamp_reach(width: f32) -> f32 {
    width * 0.8 + 7.0
}

struct Site<'a> {
    course: &'a Course,
    /// The half width of the old river stamps at each point of the course.
    stamp: &'a [f32],
    /// How steep the side walls of the cut are (rise over run).
    wall: f32,
    /// The river cell of each point of the course.
    cells: &'a [u32],
    /// All river cells of the course.
    mine: &'a HashSet<u32>,
    /// The river comes out of the ground at the start of the course.
    source: bool,
    /// The course starts or ends at the course of another fall or in a
    /// lake: there it does not fade out.
    met: (bool, bool),
    size: usize,
    half_size: f32,
    spacing: f32,
}

/// Where the old stamps of a wide fall lie: a flat shelf round its reach,
/// cut into the hill on one side and piled up on the other. The site puts
/// the natural ground back there (1 is all of it).
struct Pads {
    x0: usize,
    z0: usize,
    w: usize,
    part: Vec<f32>,
}

impl Pads {
    fn at(&self, x: usize, z: usize) -> f32 {
        if x < self.x0 || z < self.z0 || x >= self.x0 + self.w {
            return 0.0;
        }
        let i = (z - self.z0) * self.w + x - self.x0;
        self.part.get(i).copied().unwrap_or(0.0)
    }
}

fn pads(site: &Site) -> Pads {
    const EDGE_M: f32 = 4.0;
    let c = site.course;
    let to = |v: f32| v / site.spacing + site.half_size;
    let far = site.stamp.iter().copied().fold(0.0f32, f32::max) + EDGE_M;
    let b = c.bounds(far);
    let clamp = |v: f32| (v.max(0.0) as usize).min(site.size - 1);
    let (x0, z0) = (clamp(to(b[0])), clamp(to(b[1])));
    let (x1, z1) = (clamp(to(b[2]) + 1.0), clamp(to(b[3]) + 1.0));
    let w = x1 - x0 + 1;
    let mut part = vec![0.0f32; w * (z1 - z0 + 1)];
    // A disc for each 2 m of the line.
    for i in (0..c.pts.len()).step_by((2.0 / COURSE_STEP_M) as usize) {
        if site.stamp[i] <= 0.0 {
            continue;
        }
        let (px, pz) = (to(c.pts[i].x), to(c.pts[i].z));
        let radius = (site.stamp[i] + EDGE_M) / site.spacing;
        for z in clamp(pz - radius).max(z0)..=clamp(pz + radius + 1.0).min(z1) {
            for x in clamp(px - radius).max(x0)..=clamp(px + radius + 1.0).min(x1) {
                let d = (x as f32 - px).hypot(z as f32 - pz) * site.spacing;
                let k = 1.0 - smooth((d - site.stamp[i]) / EDGE_M);
                let at = &mut part[(z - z0) * w + x - x0];
                *at = at.max(k);
            }
        }
    }
    Pads { x0, z0, w, part }
}

/// Shapes the ground of a site and sets its wet samples.
fn shape(
    heights: &mut HeightMap,
    riverbed: &mut [u8],
    water: &mut Water,
    (wet, edges): (&mut WetSamples, &mut HashMap<u32, f32>),
    (ground, taken): (&mut [f32], &mut [bool]),
    site: &Site,
) {
    let c = site.course;
    // The walls of a deep cut reach this far out.
    let deepest = c
        .pts
        .iter()
        .map(|p| {
            let x = ((p.x / site.spacing + site.half_size).round().max(0.0) as usize)
                .min(site.size - 1);
            let z = ((p.z / site.spacing + site.half_size).round().max(0.0) as usize)
                .min(site.size - 1);
            ground[z * site.size + x] - p.bed
        })
        .fold(0.0f32, f32::max);
    let pads = pads(site);
    let pad_far = site.stamp.iter().copied().fold(0.0f32, f32::max) + 5.0;
    let reach = (6.0 + 1.6 * deepest / site.wall + 0.15 * c.pts[c.lip].half).clamp(16.0, 80.0);
    let b = c.bounds(reach.max(pad_far));
    let to = |v: f32| (v / site.spacing + site.half_size).floor() as isize;
    let clamp = |v: isize| v.clamp(0, site.size as isize - 1) as usize;
    let (x0, x1) = (clamp(to(b[0])), clamp(to(b[2]) + 1));
    let (z0, z1) = (clamp(to(b[1])), clamp(to(b[3]) + 1));
    let (start, end) = c.range();
    // A thin strip of a lake along the edge of an old stamp goes with the
    // stamp: it would be a slot in the ground.
    // The banks of the lakes and of the other rivers stay as they are.
    let w = x1 - x0 + 1;
    let mut other = vec![0.0f32; w * (z1 - z0 + 1)];
    const BANK_M: isize = 5;
    for iz in z0..=z1 {
        for ix in x0..=x1 {
            let s = (iz * site.size + ix) as u32;
            let o = water.owner[s as usize];
            let still = o != 0 && water.bodies[o as usize - 1].kind != WaterKind::River;
            // Only the shore of a lake counts, not all of it.
            let shore = still
                && near8(s, site.size)
                    .any(|j| water.owner.get(j as usize).is_some_and(|&p| p != o));
            if !shore && wet.get(&s).is_none_or(|(c, _)| site.mine.contains(c)) {
                continue;
            }
            for (dx, dz) in (-BANK_M..=BANK_M).flat_map(|a| (-BANK_M..=BANK_M).map(move |b| (a, b)))
            {
                let (x, z) = (ix as isize + dx, iz as isize + dz);
                if x < x0 as isize || z < z0 as isize || x > x1 as isize || z > z1 as isize {
                    continue;
                }
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                let v = &mut other[(z as usize - z0) * w + x as usize - x0];
                *v = v.max(1.0 - smooth((d - 2.5) / 2.5));
            }
        }
    }
    let pad_at = |x: usize, z: usize| pads.at(x, z) * (1.0 - other[(z - z0) * w + x - x0]);
    // The dry banks that the site shapes.
    let mut rims: Vec<u32> = Vec::new();
    let mut strips = Vec::new();
    for iz in z0..=z1 {
        for ix in x0..=x1 {
            let i = iz * site.size + ix;
            let o = water.owner[i] as usize;
            if o == 0 || water.bodies[o - 1].kind == WaterKind::River || pads.at(ix, iz) <= 0.0 {
                continue;
            }
            if ground[i] > water.bodies[o - 1].level + 0.3 && thin_lake(water, ix, iz, site.size) {
                strips.push(i);
            }
        }
    }
    for i in strips {
        water.owner[i] = 0;
    }
    for iz in z0..=z1 {
        for ix in x0..=x1 {
            let i = iz * site.size + ix;
            let x = (ix as f32 - site.half_size) * site.spacing;
            let z = (iz as f32 - site.half_size) * site.spacing;
            let Some((s, n)) = c.project(x, z) else {
                // The old shelf goes on past the place where two courses
                // meet.
                let first = (x - c.pts[0].x).hypot(z - c.pts[0].z);
                let e = &c.pts[c.pts.len() - 1];
                let at_start = first < (x - e.x).hypot(z - e.z);
                let met = if at_start { site.met.0 } else { site.met.1 };
                let k = pad_at(ix, iz);
                if met && k > 0.0 && !taken[i] {
                    let owner = water.owner[i];
                    let river =
                        owner == 0 || water.bodies[owner as usize - 1].kind == WaterKind::River;
                    let had = wet.get(&(i as u32)).map(|(cell, _)| *cell);
                    if river && had.is_none_or(|cell| site.mine.contains(&cell)) {
                        heights.data[i] += (ground[i] - heights.data[i]) * k;
                        riverbed[i] = (riverbed[i] as f32 * (1.0 - k)) as u8;
                        if k > 0.5 && had.is_some() {
                            wet.remove(&(i as u32));
                            water.owner[i] = 0;
                        }
                    }
                    continue;
                }
                // The round end of the old river behind a source is dry: the
                // water starts as a thread.
                let p0 = c.pts[0];
                if site.source && (x - p0.x).hypot(z - p0.z) < 12.0 {
                    let i = i as u32;
                    if wet
                        .get(&i)
                        .is_some_and(|(cell, _)| site.mine.contains(cell))
                    {
                        wet.remove(&i);
                        water.owner[i as usize] = 0;
                    }
                }
                continue;
            };
            let sigma = c.sigma(s, n);
            let q = c.at(sigma);
            let edge = q.half + q.pool;
            let out = n.abs() - edge;
            // The channel of a site that was made before this one.
            if taken[i] {
                continue;
            }
            if out > reach && pads.at(ix, iz) <= 0.0 {
                continue;
            }
            let pad = pad_at(ix, iz);
            let still = water.owner[i] != 0
                && water.bodies[water.owner[i] as usize - 1].kind != WaterKind::River;
            // The site starts and ends softly, over a longer way on its
            // sides. In the channel it does not, where two courses meet.
            let fade = 5.0 + 0.4 * out.max(0.0);
            let bed = 1.0 - smooth((out - 0.8) / 2.5);
            let begin = if site.source {
                (smooth((s - start + 1.0) / 1.5) * bed).max(smooth((s - start) / fade))
            } else {
                smooth((s - start) / fade).max(if site.met.0 { bed } else { 0.0 })
            };
            let left = smooth((end - s) / fade).max(if site.met.1 { bed } else { 0.0 });
            let ends = begin * left;
            // Where the course goes over into the river's own bed, the old
            // ground stays.
            let free =
                (if site.met.0 { 1.0 } else { begin }) * (if site.met.1 { 1.0 } else { left });
            let old = heights.data[i];
            // The hill without the old stamps. Not under a side river.
            let side = wet
                .get(&(i as u32))
                .is_some_and(|(cell, _)| !site.mine.contains(cell));
            let hill = if still || side {
                old
            } else {
                old + (ground[i] - old) * pad
            };
            // The rough rock of the walls.
            let rough = gradient_noise(x / 13.0, z / 13.0, c.seed ^ 0x20C4).value
                + 0.35 * gradient_noise(x / 5.0, z / 5.0, c.seed ^ 0x20C5).value;
            let wall = site.wall * (1.0 + 0.5 * rough);
            let (low, _) = banks(q.bed, q.water, out, wall);
            // The walls lie back from the edge of a step, so the head of a
            // cut is a round alcove, not a box.
            let b = c.at(sigma - (out - 2.0).max(0.0) * 0.7);
            let (_, high) = banks(b.bed, b.water, out, wall);
            // The wall goes over into the slope above it in a round edge.
            let round = (0.8 + 0.12 * out).min(3.0) * smooth(out / 2.0);
            let near = (round - (hill - high).abs()).max(0.0);
            let cut = hill.min(high) - near * near / (4.0 * round.max(0.01));
            let mut new = if out > reach {
                hill
            } else {
                cut.max(low.min(high))
            };
            if out <= 0.0 && q.pool > 0.0 {
                // A pool is a bowl: less deep to its sides.
                let u = (n / edge).abs();
                let rim = q.water - 0.3;
                if rim > q.bed {
                    new = new.max(q.bed + (rim - q.bed) * u * u * u * u);
                }
            }
            // In calm water, the ground crosses the level on the shore line,
            // as beside a river (`Finder::ground_range`): the shore is a
            // smooth curve and not the edges of samples.
            let falls = (c.at(sigma - 1.0).water - c.at(sigma + 1.0).water) * 0.5;
            let calm = 1.0 - smooth((falls - 0.25) / 0.6);
            if calm > 0.0 && out < 5.0 {
                let e = out - SHORE_OUT_M;
                let (lo, hi) = if e < 0.0 {
                    let bed = (0.5 * -e).min((q.water - q.bed).max(0.1) * 0.9);
                    (-(0.5 * -e + 0.35 * e * e), -bed)
                } else {
                    let back = (e - 3.0).max(0.0);
                    (
                        (0.5 * e).min(0.45) - 0.55 * back,
                        0.5 * e + 0.35 * e * e + 0.6 * back * wall,
                    )
                };
                let to = new.min(q.water + hi).max(q.water + lo);
                new += (to - new) * calm;
            }
            if still {
                // A lake keeps its water: its floor only gets deeper.
                new = new.min(old);
            }
            let carved = new;
            let from = old + (hill - old) * free;
            new = from + (new - from) * ends;
            // The shore of a lake beside the site keeps its bank.
            if !still && new < old && out > 0.0 {
                if let Some(l) = lake_beside(water, ix, iz, site.size) {
                    new = new.max(old.min(l + 0.2));
                }
            }
            heights.data[i] = new;
            if !still && !side && out > 0.8 && (new - old).abs() > 0.05 {
                rims.push(i as u32);
            }
            // The next site finds what this one carved, not the old shelf.
            if out <= reach && ((carved - hill).abs() > 0.05 || out <= 1.6) {
                ground[i] += (new - ground[i]) * ends;
            }
            taken[i] = out <= 1.6 && ends > 0.5;
            // Bare rock on the faces and the walls, gravel in the bed.
            let steep = c.steep_at(sigma);
            let moved = (new - old).abs() > 0.05;
            // The sand of the old wide stamp goes with its ground.
            let keep = riverbed[i] as f32 * (1.0 - pad * free);
            if pad > 0.0 && !still && !side {
                riverbed[i] = keep as u8;
            }
            if moved || out <= 0.0 {
                let sand = if steep || out > 1.5 { 0 } else { 255 };
                riverbed[i] = (keep + (sand as f32 - keep) * ends) as u8;
            }
            if still {
                continue;
            }
            // The water.
            let inside = out <= 1.6 && s >= start && s <= end;
            if out <= 4.0 && s >= start && s <= end {
                edges.insert(i as u32, q.water);
            }
            let had = wet.get(&(i as u32)).copied();
            if inside && q.water - new > 0.0 {
                let k = ((sigma / COURSE_STEP_M + c.lip as f32).round().max(0.0) as usize)
                    .min(site.cells.len() - 1);
                // The level goes over into that of the river at the ends.
                let level = match had {
                    Some((cell, l)) if site.mine.contains(&cell) && !site.source && l > new => {
                        l + (q.water - l) * ends
                    }
                    _ => q.water,
                };
                wet.insert(i as u32, (site.cells[k], level));
                water.owner[i] = water.river_cells[site.cells[k] as usize].body as u16 + 1;
            } else if let Some((cell, level)) = had {
                let own = site.mine.contains(&cell);
                if own
                    && (out > 0.0 || q.water <= new)
                    && (ends > 0.5 || (site.source && s < 0.5 * (start + end)))
                {
                    // The old bed of this reach is dry now.
                    wet.remove(&(i as u32));
                    water.owner[i] = 0;
                } else if new < old - 0.05 {
                    // A side river on ground that the site cut: it goes
                    // down with its bed.
                    wet.insert(i as u32, (cell, level - (old - new)));
                } else if new >= level {
                    wet.remove(&(i as u32));
                    water.owner[i] = 0;
                }
            }
        }
    }
    smooth_rims(heights, water, edges, &rims);
}

/// Takes away the scraps of the old wide beds: a few wet samples that have no
/// way through water to a river.
fn drop_scraps(water: &mut Water, wet: &mut BTreeMap<u32, (u32, f32)>, taken: &[bool]) {
    let size = water.size as i64;
    let lines: HashSet<u32> = water
        .river_cells
        .iter()
        .filter_map(|c| water.nearest_sample(c.at[0], c.at[1]))
        .map(|(x, z)| (z * water.size + x) as u32)
        .collect();
    let mut seen: HashSet<u32> = HashSet::new();
    let mut scraps: Vec<u32> = Vec::new();
    for &first in wet.keys() {
        if !seen.insert(first) {
            continue;
        }
        let mut part = vec![first];
        let mut k = 0;
        while k < part.len() {
            for d in [1, -1, size, -size] {
                let j = (part[k] as i64 + d) as u32;
                if wet.contains_key(&j) && seen.insert(j) {
                    part.push(j);
                }
            }
            k += 1;
        }
        // A small piece on the line of a river, or in the channel of a site,
        // is a part of its water.
        let real = |i: &u32| taken[*i as usize] || lines.contains(i);
        if part.len() < SCRAP_SAMPLES && !part.iter().any(real) {
            scraps.append(&mut part);
        }
    }
    for i in scraps {
        wet.remove(&i);
        water.owner[i as usize] = 0;
    }
}

/// The eight samples around a sample.
fn near8(i: u32, size: usize) -> impl Iterator<Item = u32> {
    let k = size as i64;
    [1, -1, k, -k, k + 1, k - 1, 1 - k, -k - 1]
        .into_iter()
        .filter_map(move |d| u32::try_from(i as i64 + d).ok())
}

/// Takes the saw teeth off the dry banks: a crest that crosses the grid of
/// samples at an angle is high on one sample and low on the next. The bank
/// stays over the water that it holds.
fn smooth_rims(heights: &mut HeightMap, water: &Water, edges: &HashMap<u32, f32>, rims: &[u32]) {
    let size = heights.size;
    for _ in 0..3 {
        let new: Vec<(usize, f32)> = rims
            .par_iter()
            .map(|&i| i as usize)
            .filter(|&i| {
                let (x, z) = (i % size, i / size);
                water.owner[i] == 0 && x > 0 && z > 0 && x + 1 < size && z + 1 < size
            })
            .map(|i| {
                let h = &heights.data;
                let sides = h[i - 1] + h[i + 1] + h[i - size] + h[i + size];
                let corners = h[i - size - 1] + h[i - size + 1] + h[i + size - 1] + h[i + size + 1];
                let mean = (4.0 * h[i] + 2.0 * sides + corners) / 16.0;
                // Beside water, the ground stays where the shore needs it.
                let wet = [i - 1, i + 1, i - size, i + size]
                    .iter()
                    .any(|&j| water.owner[j] != 0);
                let low = edges
                    .get(&(i as u32))
                    .map_or(f32::MIN, |l| (l + 0.4).min(h[i]));
                (i, if wet { h[i] } else { mean.max(low) })
            })
            .collect();
        for (i, h) in new {
            heights.data[i] = h;
        }
    }
}

/// A strip of still water that is at most 3 samples wide.
fn thin_lake(water: &Water, x: usize, z: usize, size: usize) -> bool {
    let own = water.owner[z * size + x];
    let ends = |dx: isize, dz: isize| {
        (1..=2).any(|k| {
            let (xx, zz) = (x as isize + dx * k, z as isize + dz * k);
            xx >= 0
                && zz >= 0
                && (xx as usize) < size
                && (zz as usize) < size
                && water.owner[zz as usize * size + xx as usize] != own
        })
    };
    [(1, 0), (0, 1), (1, 1), (1, -1)]
        .iter()
        .any(|&(dx, dz)| ends(dx, dz) && ends(-dx, -dz))
}

/// The level of a lake or pond within 3 samples.
fn lake_beside(water: &Water, x: usize, z: usize, size: usize) -> Option<f32> {
    for dz in -3isize..=3 {
        for dx in -3isize..=3 {
            let (xx, zz) = (x as isize + dx, z as isize + dz);
            if xx < 0 || zz < 0 || xx as usize >= size || zz as usize >= size {
                continue;
            }
            let o = water.owner[zz as usize * size + xx as usize];
            if o != 0 && water.bodies[o as usize - 1].kind != WaterKind::River {
                return Some(water.bodies[o as usize - 1].level);
            }
        }
    }
    None
}

/// Writes the wet samples of the rivers, their shores and the samples that
/// the sheets of the falls draw.
///
/// The river mesh (`water_mesh.rs`) draws each triangle of wet samples that
/// has no corner in `river_sample_fall`: this is the joint of the river and
/// the sheet at the lip and at the foot. It cuts the shore between a wet and
/// a dry sample with the level in `river_edge`.
fn write_samples(
    water: &mut Water,
    heights: &HeightMap,
    wet: &BTreeMap<u32, (u32, f32)>,
    edges: &HashMap<u32, f32>,
) {
    let size = water.size;
    let mut old: HashMap<u32, (u32, f32, [f32; 2], f32)> = HashMap::new();
    for (k, &s) in water.river_samples.iter().enumerate() {
        old.insert(
            s,
            (
                water.river_sample_cell[k],
                water.river_sample_level[k],
                water.river_sample_flow[k],
                water.river_sample_foam[k],
            ),
        );
    }
    let same = |s: u32, v: &(u32, f32)| {
        old.get(&s)
            .filter(|o| o.0 == v.0 && (o.1 - v.1).abs() < 1e-4)
    };
    let samples: Vec<u32> = wet.keys().copied().collect();
    let mut flow = Vec::with_capacity(samples.len());
    let mut foam = Vec::with_capacity(samples.len());
    for (&s, v) in wet {
        let c = &water.river_cells[v.0 as usize];
        let (f, w) = same(s, v).map_or((c.flow, c.foam), |o| (o.2, o.3));
        flow.push(f);
        foam.push(w);
    }
    // The steepest way from a sample to its neighbours.
    let slope = |s: u32, l: f32| {
        [1i64, -1, size as i64, -(size as i64)]
            .iter()
            .filter_map(|d| wet.get(&u32::try_from(s as i64 + d).ok()?))
            .fold(0.0f32, |a, v| a.max((v.1 - l).abs()))
            / water.spacing
    };
    let mut fall = vec![false; samples.len()];
    let half = size as f32 * 0.5;
    for f in water.falls.iter().filter(|f| f.feature.of_river()) {
        let [x0, z0, x1, z1] = f.course.bounds(3.0);
        let at = |v: f32| (v / water.spacing + half).clamp(0.0, size as f32 - 1.0) as usize;
        for z in at(z0)..=at(z1) {
            let (a, b) = ((z * size + at(x0)) as u32, (z * size + at(x1)) as u32);
            let first = samples.partition_point(|&s| s < a);
            for k in first..samples.len() {
                let s = samples[k];
                if s > b {
                    break;
                }
                let (x, z) = water.world(s % size as u32, s / size as u32);
                fall[k] = fall[k] || f.covers(x, z, slope(s, wet[&s].1));
            }
        }
    }
    // The shores: an old one stays where the site did not change the water.
    let mut edge: BTreeMap<u32, RiverEdge> = BTreeMap::new();
    let near = |i: u32| near8(i, size);
    for e in &water.river_edge {
        let i = e.sample;
        if water.owner[i as usize] == 0
            && near(i)
                .filter_map(|j| Some((j, wet.get(&j)?)))
                .all(|(j, v)| same(j, v).is_some())
        {
            let level = e.level.min(heights.data[i as usize] - 0.02);
            edge.insert(i, RiverEdge { level, ..*e });
        }
    }
    for (&s, v) in wet {
        if same(s, v).is_some() {
            continue;
        }
        for i in near(s) {
            let Some(&0) = water.owner.get(i as usize) else {
                continue;
            };
            let l = edges
                .get(&i)
                .copied()
                .unwrap_or(v.1)
                .min(heights.data[i as usize] - 0.02);
            let new = RiverEdge {
                sample: i,
                body: water.river_cells[v.0 as usize].body as u16,
                level: l,
            };
            let e = edge.entry(i).or_insert(new);
            e.level = e.level.max(l).min(heights.data[i as usize] - 0.02);
        }
    }
    water.river_edge = edge.into_values().collect();
    water.river_sample_cell = wet.values().map(|v| v.0).collect();
    water.river_sample_level = wet.values().map(|v| v.1).collect();
    water.river_samples = samples;
    water.river_sample_flow = flow;
    water.river_sample_foam = foam;
    water.river_sample_fall = fall;
    // The strips of `Waterfall::ends` are not used with a course.
    water.river_meet.clear();
}

/// Counts the samples, the box and the deepest place of each river again,
/// and lets the level of the river cells only go down.
fn recount(water: &mut Water, heights: &HeightMap) {
    loop {
        let mut same = true;
        for i in 0..water.river_cells.len() {
            let c = &water.river_cells[i];
            let (next, level) = (c.next, c.level);
            if next != u32::MAX && water.river_cells[next as usize].level > level {
                water.river_cells[next as usize].level = level;
                same = false;
            }
        }
        if same {
            break;
        }
    }
    let size = water.size as u32;
    let area = water.spacing * water.spacing;
    for b in water
        .bodies
        .iter_mut()
        .filter(|b| b.kind == WaterKind::River)
    {
        b.min = (u32::MAX, u32::MAX);
        b.max = (0, 0);
        b.wet_samples = 0;
        b.max_depth_m = 0.0;
    }
    for ((&s, &c), &l) in water
        .river_samples
        .iter()
        .zip(&water.river_sample_cell)
        .zip(&water.river_sample_level)
    {
        let body = water.river_cells[c as usize].body as usize;
        let b = &mut water.bodies[body];
        let (x, z) = (s % size, s / size);
        b.min = (b.min.0.min(x), b.min.1.min(z));
        b.max = (b.max.0.max(x), b.max.1.max(z));
        b.wet_samples += 1;
        let depth = l - heights.data[s as usize];
        if depth > b.max_depth_m {
            b.max_depth_m = depth;
            b.deepest_sample = (x, z);
        }
    }
    for b in water
        .bodies
        .iter_mut()
        .filter(|b| b.kind == WaterKind::River)
    {
        b.area_m2 = b.wet_samples as f32 * area;
        if b.wet_samples == 0 {
            b.min = (0, 0);
        }
    }
}

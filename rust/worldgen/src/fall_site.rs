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
    /// Where the middle of this sheet is on a wider curtain, in metres: the
    /// streaks of its pieces do not repeat.
    pub beside_m: f32,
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
            beside_m: 0.0,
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
    /// The width here for each metre of the width of the fall.
    wide: Vec<f32>,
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
    let mut leaps: Vec<[usize; 3]> = Vec::new();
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
        let next = slant(
            &mut bed,
            &pool,
            base..next.max(base),
            inp,
            deeper,
            p.slant_part,
        );
        leaps.push([i, base, next.max(base)]);
        // The last step of a tread keeps the bed going down.
        i = next.max(base + 1);
        if i < inp.foot {
            bed[i] = bed[i].min(z).min(bed[i - 1].max(end));
        }
        // A chute: the water runs down the open slope for a while.
        if inp.form == FallForm::Tiered && r(k, 88) < p.chute_chance {
            // A long gentle one is a sheet over the head of the bear.
            let mut gentle = 0;
            for _ in 0..steps(3.0 + 11.0 * r(k, 89)) {
                if i + 1 >= inp.foot || (p.slant_part > 0.0 && gentle > steps(5.0)) {
                    break;
                }
                if inp.nat[i] - inp.nat[i + 1] < 0.72 * COURSE_STEP_M {
                    gentle += 1;
                }
                i += 1;
                bed[i] = bed[i].min(bed[i - 1]);
            }
        }
    }
    let wide = leap_widths(&leaps, inp, p.leap_width);
    Profile { bed, pool, wide }
}

/// The width of the water along a fall, for each metre of its mean width. A
/// brink is a notch that the water wore, so it leaves it in one strong jet or
/// in a wider sheet, by the leap. Under it the water spreads over the rock, and
/// the next notch gathers it again. One width all the way down looked like a
/// ribbon on the slope.
fn leap_widths(leaps: &[[usize; 3]], inp: &ProfileInput, much: f32) -> Vec<f32> {
    let n = inp.nat.len();
    let mut wide = vec![1.0f32; n];
    // The edge of a wide curtain is one hard bed: it has no notch.
    let much = much * smooth((WIDE_M * 1.6 - inp.width) / WIDE_M);
    if much <= 0.0 {
        return wide;
    }
    let r = |k: usize, salt: u32| rand(inp.key ^ (k as u32).wrapping_mul(0x51F1), inp.seed, salt);
    let mut set = |i: usize, v: f32| {
        if i < n {
            wide[i] = 1.0 + (v - 1.0) * much;
        }
    };
    // The rock is not the same all the way down: the water spreads on the smooth
    // parts and is held together in the broken ones.
    let long = 9.0 + 0.9 * inp.width;
    for i in inp.lip..=inp.foot {
        let s = (i - inp.lip) as f32 * COURSE_STEP_M;
        let wave = gradient_noise(s / long, 2.5, inp.key ^ 0x31DE).value;
        let end = (s.min((inp.foot - i) as f32 * COURSE_STEP_M) / 6.0).min(1.0);
        set(i, 1.0 + (1.7 * wave).clamp(-0.5, 0.75) * end);
    }
    for (k, &[brink, base, next]) in leaps.iter().enumerate() {
        // A low step is too short for a notch and a fan.
        if inp.nat[brink] - inp.nat[next.max(base)] < 5.0 {
            continue;
        }
        let notch = 0.45 + 0.45 * r(k, 91);
        let fan = 1.05 + 0.75 * r(k, 92);
        for i in brink..=base {
            let t = (i - brink) as f32 / (base - brink).max(1) as f32;
            set(i, notch + (fan - notch) * t);
        }
        // Down to the next brink the water gathers again.
        for i in base..next.max(base) {
            let t = smooth((i - base) as f32 / (next - base).max(1) as f32);
            set(i, fan + (0.8 - fan) * t);
        }
    }
    // No hard corner in the banks: the mean over 2 m to each side.
    let sum: Vec<f32> = std::iter::once(0.0)
        .chain(wide.iter().scan(0.0, |a, v| {
            *a += v;
            Some(*a)
        }))
        .collect();
    let round = (2.0 / COURSE_STEP_M) as usize;
    (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(round), (i + round + 1).min(n));
            (sum[b] - sum[a]) / (b - a) as f32
        })
        .collect()
}

/// On a steep slope the water does not rest on a level tread: past the sill
/// of its pool it slides on down the rock to the next lip, so the steps of a
/// tall fall are one line of water (2026-12-27: they were white strips with
/// dry gaps between them). Gives the end of the tread.
fn slant(
    bed: &mut [f32],
    pool: &[f32],
    tread: std::ops::Range<usize>,
    inp: &ProfileInput,
    deeper: f32,
    part: f32,
) -> usize {
    let (base, next) = (tread.start, tread.end);
    // A gentler slide than this is a river that flies over the head of the bear.
    const LEAST: f32 = 0.74;
    let sill = (base..next)
        .rev()
        .find(|&i| pool[i] > 0.0)
        .map_or(base, |i| (i + 1).min(next));
    let run = (inp.foot - sill.min(inp.foot)) as f32 * COURSE_STEP_M;
    let end = inp.nat[inp.foot];
    let steep = (inp.nat[sill] - end) / run.max(1.0);
    let slope = (part * steep).max(LEAST);
    if inp.form == FallForm::Slide || part <= 0.0 || steep < LEAST + 0.2 || run < 4.0 {
        return next;
    }
    let mut j = sill;
    while j < inp.foot {
        j += 1;
        let most = inp.cut[j] + if inp.cut[j] > 2.0 { deeper } else { 0.0 };
        let y = (bed[j - 1] - slope * COURSE_STEP_M)
            .max(inp.nat[j] - most)
            .max(end)
            .min(bed[j - 1]);
        if inp.nat[j] <= y + 0.02 {
            break;
        }
        bed[j] = y;
    }
    j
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
    // The hills before the rivers.
    let hills = ground.clone();
    let first = heights.data.clone();
    shallow_arms(water, heights, riverbed, &hills);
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
    // The bed and the water where a site ends at a cell of another one.
    let mut ends_at: HashMap<u32, (f32, f32)> = HashMap::new();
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
            // The other site can go on to the first cell of this one. Then its
            // last step is done, and this line starts under it.
            let first = line.first().copied().unwrap_or(raw_of(ids[0]));
            let there = ups_ids
                .is_empty()
                .then(|| ends_at.get(&ids[0]).copied())
                .flatten();
            line.insert(0, raw_of(c));
            if let Some((bed, level)) = there {
                line[0] = Raw {
                    bed,
                    level,
                    ..first
                };
            }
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
        let source = from_source && ups_ids.is_empty() && lake_above.is_none();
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
        // A course that starts at the end of another one has no way above its
        // lip where it could get wide. It starts as wide as the river that
        // comes there. A spring starts as a thread.
        let start_w = if source {
            Some(1.4)
        } else if ups_ids.is_empty() && lake_above.is_none() {
            Some(river_width(pts_line[0].cell))
        } else {
            None
        };
        // How fast it gets wide: it has the width of the river at the end of
        // the course.
        let widen = {
            let own = river_width(pts_line[m - 1].cell);
            let from = start_w.unwrap_or(own);
            ((own - from) / ((m - lip) as f32 * COURSE_STEP_M * 0.8).max(1.0)).clamp(0.08, 0.5)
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
                let far = (i - foot) as f32 * COURSE_STEP_M;
                let t = smooth(far / down_ramp);
                // A narrow fall can end in the sea or in a wide arm of it. Its
                // own water does not reach from shore to shore there.
                let own = own.min(foot_w.max(10.0) * 2.0 + 0.12 * far);
                foot_w + (own - foot_w) * t
            };
            let w = w * profile.wide[i];
            // It takes in more water all the way down.
            let w = start_w.map_or(w, |from| w.min(from + widen * s.max(0.0)));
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
            beside_m: 0.0,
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
                through: (
                    matches!(start_at, End::Met | End::Side(_)),
                    match end_at {
                        End::Met => true,
                        End::Side(c) => up_main[c as usize] == *down_ids.last().unwrap_or(&foot_id),
                        _ => false,
                    },
                ),
                size,
                half_size,
                spacing,
            },
        );
        made.extend(&mine);
        if let End::Side(c) = end_at {
            let e = &course.pts[course.pts.len() - 1];
            ends_at.insert(c, (e.bed, e.water));
        }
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
                // The cell moves onto the line, so it has the height there. Its
                // old place beside the line can be over the edge of a step.
                // The last cell is the end of the line: the next site starts from
                // it, and the last step can be right before it.
                let last = c == *down_ids.last().unwrap_or(&foot_id)
                    && matches!(end_at, End::Free | End::Met);
                let s = if last { course.range().1 } else { near.0 };
                let q = course.at(course.sigma(s, 0.0));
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
    fill_notches(water, heights, &mut wet);
    write_samples(water, heights, &wet, &edges);
    // A bridge without a course has no bed.
    for c in bridges {
        let next = water.river_cells[c as usize].next;
        if !(made.contains(&c) && made.contains(&next)) {
            water.river_cells[c as usize].next = u32::MAX;
        }
    }
    close_dry_cuts(water, heights, riverbed, &hills, &first);
    water.settle(heights);
    join_strips(water);
    thin_walls(water, heights, &hills);
    // A bank can cut a spike off, and the other way round.
    for _ in 0..2 {
        shave(water, heights);
        seal(water, heights);
    }
    shave(water, heights);
    slope_shores(water, heights);
    trim_edges(water);
    round_shores(water, heights, &first);
    soft_banks(water, heights, &first);
    round_rims(water, heights, &first);
    even_banks(water, heights);
    soft_paint(water, riverbed);
    // The deep pool of a fall in a lake is the floor of the lake.
    for (i, bed) in riverbed.iter_mut().enumerate() {
        let o = water.owner[i] as usize;
        if o == 0 {
            continue;
        }
        let b = &water.bodies[o - 1];
        if b.kind != WaterKind::River && b.level - heights.data[i] > ARM_M + 0.05 {
            *bed = 0;
        }
    }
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
    /// The other course there is of the same river, one after the other: the
    /// banks go on too, not only the bed.
    through: (bool, bool),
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

/// The lowest ground that holds the other rivers in a box: a bank beside the
/// water, and a slope down from it.
fn river_banks(
    water: &Water,
    wet: &WetSamples,
    site: &Site,
    (x0, z0, w, d): (usize, usize, usize, usize),
) -> Vec<f32> {
    /// The bank is this far over the water and this wide, in metres.
    const OVER_M: f32 = 0.4;
    const WIDE_M: f32 = 3.0;
    /// The slope under the bank (fall over run).
    const SLOPE: f32 = 1.6;
    let own = site
        .cells
        .first()
        .map(|&c| water.river_cells[c as usize].body);
    /// A river that comes this near runs into the fall: its bed goes down
    /// with the walls.
    const MEETS_M: f32 = 9.0;
    let other = |cell: u32| {
        let body = water.river_cells[cell as usize].body;
        (!site.mine.contains(&cell) && Some(body) != own).then_some(body)
    };
    let mut meets = HashSet::new();
    for z in 0..d {
        let row = (z0 + z) * site.size + x0;
        for (&s, &(cell, _)) in wet.range(row as u32..(row + w) as u32) {
            let Some(body) = other(cell).filter(|b| !meets.contains(b)) else {
                continue;
            };
            let at = |v: usize| (v as f32 - site.half_size) * site.spacing;
            let (x, z) = (at(s as usize % site.size), at(z0 + z));
            let near = site.course.project(x, z).is_some_and(|(s, n)| {
                let q = site.course.at(site.course.sigma(s, n));
                n.abs() - q.half - q.pool < MEETS_M
            });
            if near {
                meets.insert(body);
            }
        }
    }
    let mut hold = vec![f32::MIN; w * d];
    for z in 0..d {
        let row = (z0 + z) * site.size + x0;
        for (&s, &(cell, level)) in wet.range(row as u32..(row + w) as u32) {
            if other(cell).is_some_and(|b| !meets.contains(&b)) {
                hold[z * w + s as usize - row] = level + OVER_M + WIDE_M * SLOPE;
            }
        }
    }
    // Two passes give the distance to the water in eight directions.
    let (near, far) = (
        SLOPE * site.spacing,
        SLOPE * site.spacing * std::f32::consts::SQRT_2,
    );
    for z in 0..d {
        for x in 0..w {
            let i = z * w + x;
            let mut v = hold[i];
            if x > 0 {
                v = v.max(hold[i - 1] - near);
            }
            if z > 0 {
                v = v.max(hold[i - w] - near);
                if x > 0 {
                    v = v.max(hold[i - w - 1] - far);
                }
                if x + 1 < w {
                    v = v.max(hold[i - w + 1] - far);
                }
            }
            hold[i] = v;
        }
    }
    for i in (0..w * d).rev() {
        let (x, z) = (i % w, i / w);
        let mut v = hold[i];
        if x + 1 < w {
            v = v.max(hold[i + 1] - near);
        }
        if z + 1 < d {
            v = v.max(hold[i + w] - near);
            if x > 0 {
                v = v.max(hold[i + w - 1] - far);
            }
            if x + 1 < w {
                v = v.max(hold[i + w + 1] - far);
            }
        }
        hold[i] = v;
    }
    hold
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
    // Where two courses meet, the other one has no bank to keep. A later
    // site shapes its own, and an earlier one has its channel in `taken`
    // and its walls in `ground`. With a bank there, a trench of the old
    // wide stamps stayed across the river (plain seed 14 at (-76, -602)).
    let body = |cell: u32| water.river_cells[cell as usize].body;
    let own_body = site.cells.first().map(|&c| body(c));
    let meets = |cell: u32| (site.met.0 || site.met.1) && Some(body(cell)) == own_body;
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
            if !shore
                && wet
                    .get(&s)
                    .is_none_or(|(c, _)| site.mine.contains(c) || meets(*c))
            {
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
    let hold = river_banks(water, wet, site, (x0, z0, w, z1 - z0 + 1));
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
    // Where each sample is on the course, and how rough its rock is. These
    // are the slow parts, and no sample needs another one for them.
    let places: Vec<Option<(f32, f32, f32)>> = (0..w * (z1 - z0 + 1))
        .into_par_iter()
        .map(|k| {
            let (ix, iz) = (x0 + k % w, z0 + k / w);
            let x = (ix as f32 - site.half_size) * site.spacing;
            let z = (iz as f32 - site.half_size) * site.spacing;
            let (s, n) = c.project(x, z)?;
            // The rough rock of the walls.
            let rough = if taken[iz * site.size + ix] {
                0.0
            } else {
                gradient_noise(x / 13.0, z / 13.0, c.seed ^ 0x20C4).value
                    + 0.35 * gradient_noise(x / 5.0, z / 5.0, c.seed ^ 0x20C5).value
            };
            Some((s, n, rough))
        })
        .collect();
    for iz in z0..=z1 {
        for ix in x0..=x1 {
            let i = iz * site.size + ix;
            let x = (ix as f32 - site.half_size) * site.spacing;
            let z = (iz as f32 - site.half_size) * site.spacing;
            let Some((s, n, rough)) = places[(iz - z0) * w + ix - x0] else {
                // The old shelf goes on past the place where two courses
                // meet.
                let first = (x - c.pts[0].x).hypot(z - c.pts[0].z);
                let e = &c.pts[c.pts.len() - 1];
                let at_start = first < (x - e.x).hypot(z - e.z);
                let met = if at_start { site.met.0 } else { site.met.1 };
                // Where the river goes on alone, its own banks stay.
                let far = first.min((x - e.x).hypot(z - e.z));
                let half = if at_start { c.pts[0].half } else { e.half };
                let own = if met {
                    1.0
                } else {
                    smooth((far - half - 3.0) / 6.0)
                };
                let k = pad_at(ix, iz) * own;
                if k > 0.0 && !taken[i] {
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
            // Else the ground of the old stamp stays between their banks, and
            // it can be far below the river.
            let part = |through: bool| {
                let (from, over) = if through { (16.0, 14.0) } else { (0.8, 2.5) };
                1.0 - smooth((out - from) / over)
            };
            let bed = part(site.through.0);
            let begin = if site.source {
                (smooth((s - start + 1.0) / 1.5) * bed).max(smooth((s - start) / fade))
            } else {
                smooth((s - start) / fade).max(if site.met.0 { bed } else { 0.0 })
            };
            let left = smooth((end - s) / fade).max(if site.met.1 {
                part(site.through.1)
            } else {
                0.0
            });
            let ends = begin * left;
            // Where the course goes over into the river's own bed, the old
            // ground stays.
            // Beside the river, the old stamp goes at once: it is as wide as
            // the fall, not as the river.
            let beside = smooth((out - 4.0) / 6.0);
            let free = (if site.met.0 { 1.0 } else { begin.max(beside) })
                * (if site.met.1 { 1.0 } else { left.max(beside) });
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
            // The cut does not take the bank of another river away.
            let bank = hold[(iz - z0) * w + ix - x0].min(old);
            if new < bank {
                new += (bank - new) * smooth((out - 3.0) / 5.0);
            }
            heights.data[i] = new;
            if !still && !side && out > 0.8 && (new - old).abs() > 0.05 {
                rims.push(i as u32);
            }
            // The next site finds what this one carved, not the old shelf.
            if out <= reach && ((carved - hill).abs() > 0.05 || out <= 1.6) {
                ground[i] += (new - ground[i]) * ends;
            }
            // The strip just past the end has no water of this site: the next
            // one fills it.
            taken[i] = out <= 1.6 && ends > 0.5 && s >= start && s <= end;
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
                    && (ends > 0.5
                        // The hill is back where the old wide stamp was, also
                        // beside the last metres of the course.
                        || (out > 0.0 && pad * free > 0.5)
                        || (site.source && s < 0.5 * (start + end)))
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
    let (x, z, n) = (
        (i as usize % size) as i64,
        (i as usize / size) as i64,
        size as i64,
    );
    [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ]
    .into_iter()
    .map(move |(a, b)| (x + a, z + b))
    .filter(move |&(x, z)| (0..n).contains(&x) && (0..n).contains(&z))
    .map(move |(x, z)| (z * n + x) as u32)
}

/// The side of a tile in `far_from`, in samples.
const TILE: usize = 16;

/// The lowest and the highest value in each tile.
fn tile_spans(d: &[f32], n: usize) -> Vec<(f32, f32)> {
    let tiles = n.div_ceil(TILE);
    (0..tiles * tiles)
        .into_par_iter()
        .map(|t| {
            let (x0, z0) = (t % tiles * TILE, t / tiles * TILE);
            let x1 = (x0 + TILE).min(n);
            (z0..(z0 + TILE).min(n))
                .flat_map(|z| &d[z * n + x0..z * n + x1])
                .fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)))
        })
        .collect()
}

/// All samples within `r` of one of these, in order.
fn spread(from: &[usize], r: usize, n: usize) -> Vec<usize> {
    let mut on = vec![false; n * n];
    for &i in from {
        let x = i % n;
        for z in (i / n).saturating_sub(r)..=(i / n + r).min(n - 1) {
            on[z * n + x.saturating_sub(r)..=z * n + (x + r).min(n - 1)].fill(true);
        }
    }
    (0..n * n).into_par_iter().filter(|&i| on[i]).collect()
}

/// The distance of each sample to the nearest one of a set, in metres, up to
/// about `most` (two passes over the zone, then a blur: the steps of the
/// passes would show on a steep slope).
fn far_from(set: impl Fn(usize) -> bool + Sync, n: usize, spacing: f32, most: f32) -> Vec<f32> {
    let (one, two) = (spacing, spacing * std::f32::consts::SQRT_2);
    let mut d: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|i| if set(i) { 0.0 } else { most })
        .collect();
    // A pass changes only the samples near an edge of the set. The other
    // tiles are left out: this is most of the zone.
    let spans = tile_spans(&d, n);
    let tiles = n.div_ceil(TILE);
    let reach = (most / spacing / TILE as f32).ceil() as usize;
    let edges: Vec<bool> = (0..tiles * tiles)
        .into_par_iter()
        .map(|t| spans[t].1 > 0.0 && square(t, reach, tiles).any(|k| spans[k].0 == 0.0))
        .collect();
    for z in 1..n - 1 {
        for t in (0..tiles).filter(|t| edges[z / TILE * tiles + t]) {
            for x in (t * TILE).max(1)..((t + 1) * TILE).min(n - 1) {
                let i = z * n + x;
                let near = (d[i - 1].min(d[i - n]) + one).min(d[i - n - 1].min(d[i - n + 1]) + two);
                d[i] = d[i].min(near);
            }
        }
    }
    for z in (1..n - 1).rev() {
        for t in (0..tiles).rev().filter(|t| edges[z / TILE * tiles + t]) {
            for x in ((t * TILE).max(1)..((t + 1) * TILE).min(n - 1)).rev() {
                let i = z * n + x;
                let near = (d[i + 1].min(d[i + n]) + one).min(d[i + n + 1].min(d[i + n - 1]) + two);
                d[i] = d[i].min(near);
            }
        }
    }
    // The border has no neighbours on one side: it follows the next sample.
    for k in 0..n {
        let q = k.clamp(1, n - 2);
        for (i, inner) in [
            (k, n + q),
            ((n - 1) * n + k, (n - 2) * n + q),
            (k * n, q * n + 1),
            (k * n + n - 1, q * n + n - 2),
        ] {
            d[i] = d[i].min(d[inner] + one);
        }
    }
    const R: usize = 3;
    // The blur reaches 6 samples in all: it does not change a tile that has
    // one value, with the same value in all tiles round it.
    let span = tile_spans(&d, n);
    let busy: Vec<bool> = (0..tiles * tiles)
        .into_par_iter()
        .map(|t| square(t, 1, tiles).any(|k| span[k] != (span[t].0, span[t].0)))
        .collect();
    // Two buffers that take turns: a tile that is not busy is the same in
    // both, so only the busy ones are written.
    let mut new = d.clone();
    for _ in 0..2 {
        for step in [1, n] {
            let from = &d;
            new.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
                let lane = &busy[z / TILE * tiles..][..tiles];
                for t in (0..tiles).filter(|&t| lane[t]) {
                    let cells = row.iter_mut().enumerate();
                    for (x, cell) in cells.skip(t * TILE).take(TILE) {
                        let k = if step == 1 { x } else { z };
                        let i = z * n + x;
                        if k < R || k + R >= n {
                            *cell = from[i];
                            continue;
                        }
                        let sum: f32 = (0..=2 * R).map(|q| from[i + q * step - R * step]).sum();
                        *cell = sum / (2 * R + 1) as f32;
                    }
                }
            });
            std::mem::swap(&mut d, &mut new);
        }
    }
    d
}

/// Gives the hills back where a river cut deep and no water is near: the
/// flat half disc above the lip of a wide fall, its trench, and the slot of
/// a dry channel through a hill.
fn close_dry_cuts(
    water: &mut Water,
    heights: &mut HeightMap,
    riverbed: &mut [u8],
    hills: &[f32],
    first: &[f32],
) {
    /// The walls beside the water stay for this far, and go over into the
    /// hill in the next metres.
    const KEEP_M: f32 = 9.0;
    const OVER_M: f32 = 22.0;
    /// The same two for ground that is higher than the hill was.
    const BANK: (f32, f32) = (2.5, 11.0);
    /// A bank is low up to this height, in metres.
    const LOW_M: f32 = 12.0;
    /// A cut is deep from here on. A shallow dry bed stays, but not the rim
    /// of a deep one: this far from it.
    const DEEP_M: f32 = 5.0;
    const RIM_M: f32 = 12.0;
    let (n, sp) = (water.size, water.spacing);
    // A lake that ran into a cut goes back to its own shore and floor.
    let lake = |i: usize| {
        let o = water.owner[i] as usize;
        o != 0 && water.bodies[o - 1].kind != WaterKind::River
    };
    let before = heights.data.clone();
    // The ground under a fall stays too, also where no river is.
    let fall = under_falls(water, 0.0);
    let river = |i: usize| fall[i] || (water.owner[i] != 0 && !lake(i));
    let h = &heights.data;
    let (far, rim) = rayon::join(
        || far_from(river, n, sp, KEEP_M + OVER_M + 3.0),
        || {
            far_from(
                |i| (hills[i] - h[i]).abs() > DEEP_M,
                n,
                sp,
                2.0 * RIM_M + 3.0,
            )
        },
    );
    heights
        .data
        .par_iter_mut()
        .zip(riverbed.par_iter_mut())
        .zip(hills.par_iter().zip(far.par_iter().zip(&rim)))
        .for_each(|((h, bed), (&hill, (&d, &rim)))| {
            let cut = hill - *h;
            // Ground that the river put on lower land is a bank, not a wall.
            // A high bank needs a long slope.
            let low = if cut < 0.0 {
                1.0 - smooth((-cut - LOW_M) / LOW_M)
            } else {
                0.0
            };
            let (keep, over) = (
                KEEP_M + (BANK.0 - KEEP_M) * low,
                OVER_M + (BANK.1 - OVER_M) * low,
            );
            if d <= keep || cut.abs() < 1e-3 || rim > 2.0 * RIM_M {
                return;
            }
            let k = smooth((d - keep) / over) * (1.0 - smooth(rim / RIM_M - 1.0));
            *h += cut * k;
            *bed = (f32::from(*bed) * (1.0 - k)) as u8;
        });
    // The old cut also filled some shallow water of the lakes: they flow
    // back over the ground that went down, here or where a site put the
    // natural floor back (`first` is the ground before the sites).
    const FLOOR_M: f32 = 0.5;
    let mut open: Vec<usize> = (0..n * n).filter(|&i| lake(i)).collect();
    let mut k = 0;
    while k < open.len() {
        let id = water.owner[open[k]];
        let level = water.bodies[id as usize - 1].level;
        for j in near8(open[k] as u32, n).map(|j| j as usize) {
            if j < n * n
                && water.owner[j] == 0
                && heights.data[j] < level
                && (heights.data[j] < before[j] - 0.01
                    || (heights.data[j] < first[j] - 0.01
                        && (heights.data[j] - hills[j]).abs() < FLOOR_M))
            {
                water.owner[j] = id;
                // The floor of a lake, not a riverbed.
                riverbed[j] = 0;
                open.push(j);
            }
        }
        k += 1;
    }
    let owner = &water.owner;
    water.river_edge.retain(|e| owner[e.sample as usize] == 0);
}

/// `true` for each sample under a fall (its old line and its course), or
/// `more` metres beside it.
fn under_falls(water: &Water, more: f32) -> Vec<bool> {
    let (n, sp) = (water.size, water.spacing);
    let mut fall = vec![false; n * n];
    let mut mark = |x: f32, z: f32, reach: f32| {
        let mid = n as f32 * 0.5;
        let (gx, gz, r) = (x / sp + mid, z / sp + mid, reach / sp);
        for b in (gz - r).max(0.0) as usize..=((gz + r) as usize).min(n - 1) {
            for a in (gx - r).max(0.0) as usize..=((gx + r) as usize).min(n - 1) {
                fall[b * n + a] |= (a as f32 - gx).hypot(b as f32 - gz) <= r;
            }
        }
    };
    for f in &water.falls {
        for (p, w) in f.path.iter().zip(&f.widths) {
            mark(p[0], p[2], w * 0.5 + 1.0 + more);
        }
        for c in &f.course.pts {
            mark(c.x, c.z, c.half + c.pool + more);
        }
    }
    fall
}

/// The deepest that a river digs under the level of its lake, in metres.
const ARM_M: f32 = 1.5;

/// Gives a shallow floor to the arm of a lake that lies in the cut of a
/// river: the river dug it as deep as if no lake was there.
fn shallow_arms(water: &Water, heights: &mut HeightMap, riverbed: &[u8], hills: &[f32]) {
    /// The floor goes down into the arm with this slope. A wall there shows
    /// as a square step in the colour of the water (plain seed 7 at
    /// (-292, 49), S-212).
    const SLOPE: f32 = 0.4;
    const DUG_M: f32 = 1.0;
    let n = water.size;
    let fall = under_falls(water, 0.0);
    let lake = |i: usize| {
        let o = water.owner[i] as usize;
        (o != 0 && !fall[i] && water.bodies[o - 1].kind != WaterKind::River).then(|| o - 1)
    };
    // A river that comes into a lake cut its bed only down to the level of
    // the lake. There the lake had no depth: bare ground with foam on it and
    // a wall at its end (seeded seed 404 at (328, -232)). It gets deeper
    // with the distance from the shore.
    let far = far_from(|i| water.owner[i] == 0, n, water.spacing, 8.0);
    let h = &mut heights.data;
    let mut arm: Vec<usize> = Vec::new();
    for i in 0..h.len() {
        // Also where the river dug past its bed: the floor was a straight
        // wall along the edge of the bed (plain seed 8 at (591, 66)).
        let dug = riverbed[i] > 0 || hills[i] - h[i] > DUG_M;
        if let Some(b) = lake(i).filter(|_| dug) {
            h[i] = h[i].max(hills[i].min(water.bodies[b].level - ARM_M));
            arm.push(i);
            if riverbed[i] > 0 {
                let deep = (SLOPE * (far[i] - 1.0)).clamp(0.0, ARM_M);
                h[i] = h[i].min(water.bodies[b].level - deep);
            }
        }
    }
    let mut raise = |i: usize, sides: [isize; 4]| {
        let (x, z) = (i % n, i / n);
        if x == 0 || z == 0 || x + 1 == n || z + 1 == n {
            return;
        }
        for d in sides {
            let j = (i as isize + d) as usize;
            if water.owner[j] == water.owner[i] && !fall[j] {
                let run = if d.unsigned_abs() == 1 || d.unsigned_abs() == n {
                    water.spacing
                } else {
                    water.spacing * std::f32::consts::SQRT_2
                };
                h[i] = h[i].max((h[j] - SLOPE * run).min(hills[i]));
            }
        }
    };
    let w = n as isize;
    for &i in &arm {
        raise(i, [-1, -w - 1, -w, -w + 1]);
    }
    for &i in arm.iter().rev() {
        raise(i, [1, w + 1, w, w - 1]);
    }
}

/// Gives the floor of a lake some depth in the bed of a river, also where the
/// apron of a fall goes far out into it: that was a wide shelf under a hand of
/// water (seeded 283 at (36, 189)). It gets deeper with the distance from the
/// shore.
pub(crate) fn deepen_mouths(water: &Water, heights: &mut HeightMap, riverbed: &[u8]) {
    const SLOPE: f32 = 0.35;
    const DEEP_M: f32 = 0.7;
    let far = far_from(|i| water.owner[i] == 0, water.size, water.spacing, 8.0);
    for (i, h) in heights.data.iter_mut().enumerate() {
        let o = water.owner[i] as usize;
        if o == 0 || riverbed[i] == 0 || water.bodies[o - 1].kind == WaterKind::River {
            continue;
        }
        let deep = (SLOPE * (far[i] - 1.0)).clamp(0.0, DEEP_M);
        *h = h.min(water.bodies[o - 1].level - deep);
    }
}

/// Gives the strips of a river that lie in a lake to the lake.
///
/// The end of an old bed can stay as a few wet samples between those of the
/// lake, at its level. The river mesh drew them as planks on the lake. The
/// pool where a river ends can also be lower than the lake round it: then it
/// was a hole in the lake (plain seed 50 at (-556, -268)).
fn join_strips(water: &mut Water) {
    /// The levels are the same up to this difference, in metres.
    const SAME_M: f32 = 0.06;
    /// A pool can be this far under the lake, and its river ends in at most
    /// so many cells.
    const UNDER_M: f32 = 3.0;
    const END_CELLS: usize = 24;
    let n = water.size;
    let cells = &water.river_cells;
    let ends = |cell: u32| {
        let mut c = cell;
        (0..END_CELLS).any(|_| {
            c = cells.get(c as usize).map_or(u32::MAX, |c| c.next);
            c == u32::MAX
        })
    };
    let mut at: HashMap<u32, usize> = water
        .river_samples
        .iter()
        .enumerate()
        .filter(|&(k, _)| !water.river_sample_fall[k])
        .map(|(k, &s)| (s, k))
        .collect();
    let mut gone = HashSet::new();
    let mut open = water.river_samples.clone();
    while let Some(s) = open.pop() {
        let Some(&k) = at.get(&s) else { continue };
        let level = water.river_sample_level[k];
        let end = ends(water.river_sample_cell[k]);
        let (mut river, mut still, mut lake, mut over) = (0, 0, 0, false);
        for j in near8(s, n) {
            let o = water.owner.get(j as usize).copied().unwrap_or(0);
            if o == 0 {
                continue;
            }
            let b = &water.bodies[o as usize - 1];
            if b.kind == WaterKind::River {
                river += 1;
            } else if (b.level - level).abs() < SAME_M {
                still += 1;
                lake = o;
            } else if end && b.level > level && b.level < level + UNDER_M {
                (over, lake) = (true, o);
            }
        }
        // The front of a real mouth has more of the river round it.
        if over || (still >= 3 && still > river) {
            water.owner[s as usize] = lake;
            at.remove(&s);
            gone.insert(k);
            open.extend(near8(s, n));
        }
    }
    drop_river_samples(water, &gone);
    // The shores of the strips are shores of the lake now.
    let owner = &water.owner;
    water
        .river_edge
        .retain(|e| near8(e.sample, n).any(|j| owner.get(j as usize) == Some(&(e.body + 1))));
}

/// Takes samples out of the lists of the rivers.
pub(crate) fn drop_river_samples(water: &mut Water, gone: &HashSet<usize>) {
    fn keep<T>(v: &mut Vec<T>, gone: &HashSet<usize>) {
        let mut k = 0;
        v.retain(|_| {
            k += 1;
            !gone.contains(&(k - 1))
        });
    }
    keep(&mut water.river_samples, gone);
    keep(&mut water.river_sample_cell, gone);
    keep(&mut water.river_sample_level, gone);
    keep(&mut water.river_sample_flow, gone);
    keep(&mut water.river_sample_foam, gone);
    keep(&mut water.river_sample_fall, gone);
}

/// Gives a smooth outline to the shores on ground that the sites changed.
///
/// The shore is where the ground crosses the water between two samples. A
/// bank that was raised sample by sample moves this place to and fro. Here
/// the height of the ground at the shore follows how much of the area round
/// it is wet, so the outline is a curve.
fn round_shores(water: &mut Water, heights: &mut HeightMap, first: &[f32]) {
    /// The height of the shore for a change from all dry to all wet.
    const RISE_M: f32 = 2.0;
    /// The ground stays this far from the level.
    const CLEAR_M: f32 = 0.03;
    /// Water that is steeper than this in a row of three samples is left
    /// alone, and a shore that the water goes down over.
    const SLOPE_M: f32 = 1.0;
    const STEEP_M: f32 = 0.6;
    /// A deeper place beside the water is a cliff, not a bank.
    const CLIFF_M: f32 = 4.0;
    /// The foot of a high bank goes down by this at most: more of it leaves
    /// a wall of one sample behind the shore.
    const LOWER_M: f32 = 1.5;
    /// The joint of a river and a sheet stays as it is, this far round.
    const JOINT_M: f32 = 3.0;
    let n = water.size;
    let level = water.level_field();
    let owner = &water.owner;
    let mut sheet = vec![false; n * n];
    for (&s, &f) in water.river_samples.iter().zip(&water.river_sample_fall) {
        sheet[s as usize] = f;
    }
    let to_sheet = far_from(|i| sheet[i], n, water.spacing, JOINT_M + 2.0);
    let shores: HashMap<u32, f32> = water
        .river_edge
        .iter()
        .map(|e| (e.sample, e.level))
        .collect();
    let h = &heights.data;
    let new: Vec<(usize, f32, f32)> = (0..n * n)
        .into_par_iter()
        .filter_map(|i| {
            let (x, z) = (i % n, i / n);
            if x < 2 || z < 2 || x + 2 >= n || z + 2 >= n || to_sheet[i] <= JOINT_M {
                return None;
            }
            let here = owner[i] != 0;
            let (mut other, mut changed) = (false, (h[i] - first[i]).abs() > 0.02);
            let (mut sum, mut wet, mut low, mut high) = (0.0f32, 0.0f32, f32::MAX, f32::MIN);
            for j in near8(i as u32, n).map(|j| j as usize) {
                other |= (owner[j] != 0) != here;
                changed |= (h[j] - first[j]).abs() > 0.02;
                if owner[j] != 0 {
                    sum += level[j];
                    wet += 1.0;
                    low = low.min(level[j]);
                    high = high.max(level[j]);
                }
            }
            if !other || !changed || wet == 0.0 || high - low > SLOPE_M {
                return None;
            }
            let l = if here { level[i] } else { sum / wet };
            // The water goes over an edge here, or the ground does, or the
            // bank of a higher water starts here.
            let shore = |j: u32| shores.get(&j).copied();
            let over = shore(i as u32).is_some_and(|e| e < l - STEEP_M);
            let under = near8(i as u32, n).any(|j| shore(j).is_some_and(|e| e > l + SLOPE_M));
            if under || (!here && (h[i] < l - CLIFF_M || over)) {
                return None;
            }
            let mut part = 0.0f32;
            for dz in 0..5usize {
                for dx in 0..5usize {
                    if owner[(z + dz - 2) * n + x + dx - 2] != 0 {
                        part += (3.0 - (dx as f32 - 2.0).abs()) * (3.0 - (dz as f32 - 2.0).abs());
                    }
                }
            }
            let y = l + (0.5 - part / 81.0) * RISE_M;
            Some(if here {
                (i, h[i].max(y).min(l - CLEAR_M), l)
            } else {
                (i, y.max(l + CLEAR_M).max(h[i] - LOWER_M), l)
            })
        })
        .collect();
    let mut shore: BTreeMap<u32, f32> = BTreeMap::new();
    for (i, y, l) in new {
        heights.data[i] = y;
        if owner[i] == 0 {
            shore.insert(i as u32, l);
        }
    }
    for e in &mut water.river_edge {
        if let Some(l) = shore.get(&e.sample) {
            e.level = l.min(heights.data[e.sample as usize] - 0.02);
        }
    }
}

/// Gives the paint of the riverbed a soft edge at the falls. On a steep bank
/// along a slanting river, a hard edge follows the samples: it is a row of
/// equal pale bumps.
fn soft_paint(water: &Water, riverbed: &mut [u8]) {
    const NEAR_M: f32 = 14.0;
    let n = water.size;
    let near = under_falls(water, NEAR_M);
    for _ in 0..4 {
        let from = &*riverbed;
        let new: Vec<(usize, u8)> = (n + 1..n * n - n - 1)
            .into_par_iter()
            .filter(|&i| near[i] && water.owner[i] == 0)
            .filter_map(|i| {
                let at = |k: usize| u32::from(from[k]);
                let sum = 4 * at(i)
                    + 2 * (at(i - 1) + at(i + 1) + at(i - n) + at(i + n))
                    + at(i - n - 1)
                    + at(i - n + 1)
                    + at(i + n - 1)
                    + at(i + n + 1);
                let v = (sum / 16) as u8;
                (v != from[i]).then_some((i, v))
            })
            .collect();
        for (i, v) in new {
            riverbed[i] = v;
        }
    }
}

/// Takes the walls that are one sample thick out of the ground, and the
/// slits: two cuts of rivers side by side leave them. Only where the rivers
/// and the falls changed the hills.
fn thin_walls(water: &Water, heights: &mut HeightMap, hills: &[f32]) {
    /// A wall or a slit is this much over or under its two sides, in metres.
    const MOST_M: f32 = 1.2;
    /// What stays of it, in metres.
    const LEFT_M: f32 = 0.5;
    let size = water.size;
    let level = water.level_field();
    let cut: Vec<bool> = heights
        .data
        .iter()
        .zip(hills)
        .map(|(a, b)| (a - b).abs() > 0.05)
        .collect();
    let all: Vec<usize> = (1..size - 1)
        .into_par_iter()
        .flat_map_iter(|z| (1..size - 1).map(move |x| z * size + x))
        .filter(|&i| {
            water.owner[i] == 0 && (cut[i] || near8(i as u32, size).any(|j| cut[j as usize]))
        })
        .collect();
    let sides = [1, size, size + 1, size - 1];
    for _ in 0..12 {
        let h = &heights.data;
        let new: Vec<(usize, f32)> = all
            .par_iter()
            .filter_map(|&i| {
                let low = sides
                    .iter()
                    .map(|&d| h[i - d].max(h[i + d]))
                    .fold(f32::MAX, f32::min);
                if h[i] > low + MOST_M {
                    // A bank still holds its water.
                    let hold = near8(i as u32, size)
                        .filter(|&j| water.owner[j as usize] != 0)
                        .map(|j| level[j as usize] + 0.35)
                        .fold(low + LEFT_M, f32::max);
                    return (hold < h[i] - 0.01).then_some((i, hold));
                }
                let high = sides
                    .iter()
                    .map(|&d| h[i - d].min(h[i + d]))
                    .fold(f32::MIN, f32::max);
                let dry = near8(i as u32, size).all(|j| water.owner[j as usize] == 0);
                (dry && h[i] < high - MOST_M).then_some((i, high - LEFT_M))
            })
            .collect();
        if new.is_empty() {
            break;
        }
        for (i, y) in new {
            heights.data[i] = y;
        }
    }
}

/// Gives the lake shores at the falls a short slope across the water line. A
/// wall that stands right in a lake follows the grid of the samples in steps:
/// the slope comes from the smooth outline of the lake.
fn slope_shores(water: &Water, heights: &mut HeightMap) {
    const NEAR_M: f32 = 14.0;
    /// The slope of the shore: the height for a change of the outline from
    /// all dry to all wet.
    const RISE_M: f32 = 5.0;
    /// Only at a wall: the ground at the shore is this far over the lake.
    const WALL_M: f32 = 1.0;
    let size = water.size;
    let half = size as f32 * 0.5;
    let at = |v: f32| (v / water.spacing + half).clamp(4.0, size as f32 - 5.0) as usize;
    let mut sheet = vec![false; size * size];
    for (&s, _) in water
        .river_samples
        .iter()
        .zip(&water.river_sample_fall)
        .filter(|(_, f)| **f)
    {
        for j in near8(s, size) {
            sheet[j as usize] = true;
        }
    }
    let lake = |i: usize| -> Option<f32> {
        let b = &water.bodies[(water.owner[i] as usize).checked_sub(1)?];
        (b.kind != crate::water::WaterKind::River).then_some(b.level)
    };
    let mut new: BTreeMap<usize, f32> = BTreeMap::new();
    for f in water.falls.iter().filter(|f| !f.course.pts.is_empty()) {
        let [x0, z0, x1, z1] = f.course.bounds(NEAR_M).map(at);
        for i in (z0..=z1).flat_map(|z| (x0..=x1).map(move |x| z * size + x)) {
            if sheet[i] || new.contains_key(&i) {
                continue;
            }
            // Not where a river is: its own shores are smooth.
            // `wall` starts far down and not at 0: a lake can lie below 0 m.
            let (mut wet, mut all, mut level, mut wall, mut river) =
                (0.0, 0.0, None, f32::MIN, false);
            for dz in -2i64..=2 {
                for dx in -2i64..=2 {
                    let j = (i as i64 + dz * size as i64 + dx) as usize;
                    let w = (3.0 - dx.abs() as f32) * (3.0 - dz.abs() as f32);
                    all += w;
                    if let Some(l) = lake(j) {
                        wet += w;
                        level = level.or(Some(l));
                    } else {
                        river |= water.owner[j] != 0;
                        if dx.abs().max(dz.abs()) <= 1 {
                            wall = wall.max(heights.data[j]);
                        }
                    }
                }
            }
            let Some(l) = level else { continue };
            if river || wall < l + WALL_M {
                continue;
            }
            let y = l + (0.5 - wet / all) * RISE_M;
            let g = heights.data[i];
            if lake(i).is_some() {
                new.insert(i, g.max(y).min(l - 0.03));
            } else if near8(i as u32, size).any(|j| lake(j as usize).is_some()) {
                new.insert(i, g.min(y).max(l + 0.03));
            }
        }
    }
    for (i, y) in new {
        heights.data[i] = y;
    }
}

/// The wet sample nearest to a sample, at most `r` samples away on each axis.
/// Of two that are equally far, it is the first one in the order of the grid.
fn nearest_in(owner: &[u16], i: usize, r: usize, n: usize) -> Option<usize> {
    let (x, z) = (i % n, i / n);
    let (x0, x1) = (x.saturating_sub(r), (x + r).min(n - 1));
    let mut best = usize::MAX;
    // From the row of the sample outward: near water ends the search soon.
    for dz in 0..=r {
        if dz * dz >= best {
            break;
        }
        for row in [z.checked_sub(dz), (z + dz < n).then_some(z + dz)] {
            let Some(row) = row else { continue };
            for (k, &o) in owner[row * n + x0..=row * n + x1].iter().enumerate() {
                if o != 0 {
                    best = best.min((x0 + k).abs_diff(x).pow(2) + dz * dz);
                }
            }
        }
    }
    if best == usize::MAX {
        return None;
    }
    let at = |k: usize| (k % n).abs_diff(x).pow(2) + (k / n).abs_diff(z).pow(2);
    square(i, r, n).find(|&k| owner[k] != 0 && at(k) == best)
}

/// Takes the ribs off the banks behind the shores that the sites changed.
///
/// `slope_shores` and `round_shores` bring down the first row of dry samples
/// at a high bank. The wall behind that row followed its steps: dark ribs on
/// the bank (plain seed 6 at (-158, -181)). Here the bank goes up from the
/// shore in a smooth curve until it meets the hill.
fn soft_banks(water: &Water, heights: &mut HeightMap, first: &[f32]) {
    /// The curve goes so many samples back.
    const BACK: usize = 9;
    /// Only at a wall: the next sample is this much higher than the first
    /// row, in metres.
    const WALL_M: f32 = 1.4;
    /// The bank comes down by this at most, in metres.
    const MOST_M: f32 = 6.0;
    /// Another water so near that is higher: the bank holds it.
    const DAM: usize = 7;
    let n = water.size;
    let level = water.level_field();
    let mut sheet = vec![false; n * n];
    for (&s, &f) in water.river_samples.iter().zip(&water.river_sample_fall) {
        sheet[s as usize] = f;
    }
    let wet = |i: usize| water.owner[i] != 0;
    let h = &heights.data;
    let walls: Vec<usize> = (0..n * n)
        .into_par_iter()
        .filter(|&i| {
            !wet(i)
                && (h[i] - first[i]).abs() > 0.02
                && square(i, 1, n).any(|j| wet(j) && !sheet[j])
                && square(i, 1, n)
                    .any(|j| h[j] > h[i] + WALL_M && !wet(j) && !square(j, 1, n).any(wet))
        })
        .collect();
    let banks = spread(&walls, BACK, n);
    // The nearest water of each sample: the distance in metres and the level.
    let round = spread(&banks, 1, n);
    let nearest: Vec<Option<(f32, f32)>> = round
        .par_iter()
        .map(|&i| {
            let k = nearest_in(&water.owner, i, BACK, n)?;
            let (dx, dz) = ((k % n).abs_diff(i % n), (k / n).abs_diff(i / n));
            Some(((dx as f32).hypot(dz as f32) * water.spacing, level[k]))
        })
        .collect();
    let mut place = vec![u32::MAX; n * n];
    for (k, &i) in round.iter().enumerate() {
        place[i] = k as u32;
    }
    let near = |i: usize| *nearest.get(place[i] as usize)?;
    let new: Vec<(usize, f32)> = banks
        .par_iter()
        .filter(|&&i| !wet(i))
        .filter_map(|&i| {
            // The mean of nine samples: smooth along the steps of the grid.
            let (mut d, mut l) = (0.0, 0.0);
            for j in square(i, 1, n) {
                let (run, own) = near(j)?;
                d += run / 9.0;
                l += own / 9.0;
            }
            let back = (d - water.spacing).max(0.0);
            let top = l + 0.5 + back + 0.35 * back * back;
            let over = h[i] - top;
            if over <= 0.0 {
                return None;
            }
            // It fades out, so it makes no new edge: at the end of the curve,
            // on a high cliff, and near a fall or a bank that holds water.
            let holds = |j: usize| sheet[j] || (wet(j) && level[j] > l + 0.3);
            let dam = square(i, DAM, n)
                .filter(|&j| holds(j))
                .map(|j| (j % n).abs_diff(i % n).max((j / n).abs_diff(i / n)))
                .min()
                .unwrap_or(DAM + 1);
            let end = 1.0 - (d / (BACK as f32 * water.spacing)).min(1.0).powi(2);
            let cliff = ((5.0 - over / MOST_M) / 4.0).clamp(0.0, 1.0);
            let calm = smooth((dam as f32 - 3.0) / (DAM as f32 - 2.0));
            let down = over.min(MOST_M) * cliff * end * calm;
            Some((i, h[i] - down))
        })
        .collect();
    for (i, y) in new {
        heights.data[i] = y;
    }
}

/// Makes the sharp crests round that the sites made.
///
/// A thin wall between a high pool and the ground below it had a sharp
/// crest. Where such a crest crosses the 1 m grid at an angle, it is high on
/// one sample and low on the next: the rim of the pool had teeth of more
/// than 1 m (seeded seed 38 at (220, -447)). The wall still holds its water.
fn round_rims(water: &Water, heights: &mut HeightMap, first: &[f32]) {
    /// The radius of a crest in metres.
    const RADIUS_M: f32 = 3.0;
    /// A crest comes down by this at most, in metres.
    const MOST_M: f32 = 2.5;
    /// The wall stays so high over the water that is near.
    const OVER_M: f32 = 0.7;
    const NEAR: usize = 3;
    const PASSES: usize = 24;
    let n = heights.size;
    let level = water.level_field();
    let h = &heights.data;
    let changed: Vec<usize> = (0..n * n)
        .into_par_iter()
        .filter(|&i| water.owner[i] == 0 && (h[i] - first[i]).abs() > 0.1)
        .collect();
    let rims = spread(&changed, 3, n);
    let edge = |i: usize| {
        let (x, z) = (i % n, i / n);
        x == 0 || z == 0 || x + 1 == n || z + 1 == n
    };
    let rims: Vec<(usize, f32)> = rims
        .into_par_iter()
        .filter(|&i| {
            // The first row beside the water is the shore: it stays.
            !edge(i) && square(i, 1, n).all(|j| water.owner[j] == 0)
        })
        .map(|i| {
            let hold = square(i, NEAR, n)
                .filter(|&j| water.owner[j] != 0)
                .map(|j| level[j] + OVER_M)
                .fold(h[i] - MOST_M, f32::max);
            (i, hold)
        })
        .collect();
    let limit = water.spacing * water.spacing / (4.0 * RADIUS_M);
    for _ in 0..PASSES {
        let h = &heights.data;
        let new: Vec<(usize, f32)> = rims
            .par_iter()
            .filter_map(|&(i, low)| {
                let top = 0.25 * (h[i - 1] + h[i + 1] + h[i - n] + h[i + n]) + limit;
                (h[i] > top.max(low)).then(|| (i, top.max(low)))
            })
            .collect();
        for (i, y) in new {
            heights.data[i] = y;
        }
    }
}

/// Evens out the steep banks of the lakes.
///
/// The first dry row has one height all along the water. Where the shore runs
/// across the grid, the bank behind it goes from sample to sample in steps, and
/// they showed as regular ribs up the bank (seeded 72 at (62, -576)).
fn even_banks(water: &Water, heights: &mut HeightMap) {
    /// So far from the water, in samples.
    const BACK: usize = 7;
    /// Only where four samples are so far from one plane, in metres.
    const TWIST_M: f32 = 0.3;
    /// The bank stays so high over the water that is near.
    const OVER_M: f32 = 0.7;
    const PASSES: usize = 4;
    let n = heights.size;
    let level = water.level_field();
    let h = &heights.data;
    let wet = |i: usize| water.owner[i] != 0;
    let shore: Vec<usize> = (0..n * n)
        .into_par_iter()
        .filter(|&i| {
            let (x, z) = (i % n, i / n);
            wet(i)
                && x > BACK
                && z > BACK
                && x + BACK + 1 < n
                && z + BACK + 1 < n
                && [i - 1, i + 1, i - n, i + n].into_iter().any(|j| !wet(j))
                && water.bodies[water.owner[i] as usize - 1].kind != WaterKind::River
        })
        .collect();
    let twisted: Vec<usize> = spread(&shore, BACK - 1, n)
        .into_par_iter()
        .filter(|&i| {
            !wet(i)
                && (h[i] - h[i + 1] - h[i + n] + h[i + n + 1]).abs() > TWIST_M
                && [i + 1, i + n, i + n + 1].into_iter().all(|j| !wet(j))
        })
        .collect();
    let banks: Vec<(usize, f32)> = spread(&twisted, 1, n)
        .into_par_iter()
        // The first row beside the water is the shore: it stays.
        .filter(|&i| square(i, 1, n).all(|j| !wet(j)))
        .map(|i| {
            let hold = square(i, 3, n)
                .filter(|&j| wet(j))
                .map(|j| level[j] + OVER_M)
                .fold(f32::MIN, f32::max);
            // A bank that is lower already stays as it is.
            (i, hold.min(h[i]))
        })
        .collect();
    for _ in 0..PASSES {
        let h = &heights.data;
        let new: Vec<f32> = banks
            .par_iter()
            .map(|&(i, low)| {
                let side = h[i - 1] + h[i + 1] + h[i - n] + h[i + n];
                let corner = h[i - n - 1] + h[i - n + 1] + h[i + n - 1] + h[i + n + 1];
                (h[i] * 0.25 + side * 0.125 + corner * 0.0625).max(low)
            })
            .collect();
        for (&(i, _), y) in banks.iter().zip(new) {
            heights.data[i] = y;
        }
    }
}

/// The samples of a square round a sample, `r` samples to each side.
fn square(i: usize, r: usize, size: usize) -> impl Iterator<Item = usize> {
    let (x, z) = (i % size, i / size);
    let span = move |v: usize| v.saturating_sub(r)..=(v + r).min(size - 1);
    span(z).flat_map(move |z| span(x).map(move |x| z * size + x))
}

/// Makes a dry sample wet that has the same river on two sides across from
/// each other: one missing sample is a notch in the shore.
fn fill_notches(water: &mut Water, heights: &mut HeightMap, wet: &mut BTreeMap<u32, (u32, f32)>) {
    let size = water.size as u32;
    let mut new: BTreeMap<u32, (u32, f32, f32)> = BTreeMap::new();
    for (&s, v) in wet.iter() {
        for step in [1, size] {
            let (i, t) = (s + step, s + 2 * step);
            let Some(w) = wet.get(&t) else { continue };
            if water.owner[i as usize] == 0
                && water.owner[s as usize] == water.owner[t as usize]
                && (v.1 - w.1).abs() < 0.5
            {
                let bed = 0.5 * (heights.data[s as usize] + heights.data[t as usize]);
                new.insert(i, (v.0, 0.5 * (v.1 + w.1), bed));
            }
        }
    }
    for (i, (cell, level, bed)) in new {
        let y = &mut heights.data[i as usize];
        *y = y.min(bed).min(level - 0.1);
        water.owner[i as usize] = water.river_cells[cell as usize].body as u16 + 1;
        wet.insert(i, (cell, level));
    }
}

/// `true` if a river gets from a cell to the cell of a wet sample in a few
/// steps: they are one stream, not two arms side by side.
fn flows(water: &Water, cell: u32, to: u32) -> bool {
    const STEPS: usize = 8;
    let size = water.size as u32;
    let Some(k) = water.river_sample_index((to % size) as usize, (to / size) as usize) else {
        return false;
    };
    let goal = water.river_sample_cell[k];
    let mut at = cell;
    for _ in 0..STEPS {
        if at == goal {
            return true;
        }
        match water.river_cells.get(at as usize) {
            Some(c) => at = c.next,
            None => return false,
        }
    }
    false
}

/// Takes thin spikes of ground out of the lakes at the falls: what is left
/// of an old stream bed that the lake has all round it.
fn shave(water: &mut Water, heights: &mut HeightMap) {
    const NEAR_M: f32 = 14.0;
    /// So many of the 8 samples around a spike are the lake.
    const ROUND: usize = 6;
    let size = water.size;
    let half = size as f32 * 0.5;
    let at = |v: f32| (v / water.spacing + half).clamp(1.0, size as f32 - 2.0) as usize;
    let boxes: Vec<[usize; 4]> = water
        .falls
        .iter()
        .filter(|f| !f.course.pts.is_empty())
        .map(|f| f.course.bounds(NEAR_M).map(at))
        .collect();
    for [x0, z0, x1, z1] in boxes {
        for _ in 0..4 {
            let mut new: Vec<(usize, u16, f32)> = Vec::new();
            for i in (z0..=z1).flat_map(|z| (x0..=x1).map(move |x| z * size + x)) {
                if water.owner[i] != 0 {
                    continue;
                }
                let lake = |j: &u32| {
                    let o = water.owner[*j as usize];
                    o != 0 && water.bodies[o as usize - 1].kind != crate::water::WaterKind::River
                };
                let round: Vec<u32> = near8(i as u32, size).filter(lake).collect();
                if round.len() >= ROUND {
                    let sum: f32 = round.iter().map(|&j| heights.data[j as usize]).sum();
                    let id = water.owner[round[0] as usize];
                    new.push((i, id, sum / round.len() as f32));
                }
            }
            if new.is_empty() {
                break;
            }
            for &(i, id, y) in &new {
                heights.data[i] = y;
                water.owner[i] = id;
            }
            let wet: std::collections::HashSet<u32> = new.iter().map(|n| n.0 as u32).collect();
            water.river_edge.retain(|e| !wet.contains(&e.sample));
        }
    }
}

/// A dry sample at a river has the level of the water beside it now. Its old
/// level can be metres over a new pool: the river mesh then goes up the bank
/// in a spike.
fn trim_edges(water: &mut Water) {
    /// A shore can be this far over the water beside it, in metres.
    const UP_M: f32 = 0.3;
    let level = water.level_field();
    let size = water.size;
    let fall: std::collections::HashSet<u32> = water
        .river_samples
        .iter()
        .zip(&water.river_sample_fall)
        .filter(|(_, f)| **f)
        .map(|(&s, _)| s)
        .collect();
    let owner = &water.owner;
    for e in &mut water.river_edge {
        let top = near8(e.sample, size)
            .filter(|&j| owner.get(j as usize) == Some(&(e.body + 1)) && !fall.contains(&j))
            .map(|j| level[j as usize])
            .fold(f32::MIN, f32::max);
        if top > f32::MIN {
            e.level = e.level.min(top + UP_M);
        }
    }
}

/// The last look at the banks. No water of a river stands over dry ground
/// beside it: the ground comes up. Where a river runs beside much lower
/// water that it does not fall into, the samples between them are a bank.
fn seal(water: &mut Water, heights: &mut HeightMap) {
    /// The bank is this far over the water, in metres.
    const OVER_M: f32 = 0.12;
    /// A deeper place beside the water is a cliff, not a bank.
    const MOST_M: f32 = 4.0;
    /// A bank between two waters is higher: the sheet does not go under it.
    const DAM_M: f32 = 0.35;
    /// A step of the water from one sample to the next in rapids, in metres.
    const STEEP_M: f32 = 1.0;
    /// A bank does not know a level this far under its river, in metres.
    const STALE_M: f32 = 1.0;
    /// The ground behind a thin bank is this far under the water.
    const THIN_M: f32 = 0.5;
    let size = water.size;
    let level = water.level_field();
    let sheet: std::collections::HashSet<u32> = water
        .river_samples
        .iter()
        .zip(&water.river_sample_fall)
        .filter(|(_, f)| **f)
        .flat_map(|(&s, _)| near8(s, size).chain([s]))
        .collect();
    let mut up: BTreeMap<u32, f32> = BTreeMap::new();
    let mut beside: BTreeMap<u32, f32> = BTreeMap::new();
    let mut dam: Vec<(usize, u32)> = Vec::new();
    // Each dry sample beside a river knows its level.
    let mut new: BTreeMap<u32, (u16, f32)> = BTreeMap::new();
    let mut fresh: BTreeMap<u32, f32> = BTreeMap::new();
    for (k, &s) in water.river_samples.iter().enumerate() {
        if sheet.contains(&s) {
            continue;
        }
        let (own, l) = (water.owner[s as usize], level[s as usize]);
        let mut low = false;
        // Beside steep water, the slope is the bank.
        let steep = near8(s, size).any(|j| {
            water.owner.get(j as usize) == Some(&own) && (level[j as usize] - l).abs() > STEEP_M
        });
        for j in near8(s, size).filter(|&j| (j as usize) < size * size) {
            let to = water.owner[j as usize];
            let ground = heights.data[j as usize];
            if to == 0 && !sheet.contains(&j) {
                if level[j as usize].is_nan() {
                    let e = new.entry(j).or_insert((own - 1, l));
                    if l > e.1 {
                        *e = (own - 1, l);
                    }
                }
                // The river bends down to a dry sample that knows its level.
                // A level far under the river is from before the site.
                let l = match water.dry_level(j as usize, own) {
                    Some(e) if e < l - STALE_M => {
                        let v = fresh.entry(j).or_insert(l);
                        *v = v.max(l);
                        l
                    }
                    Some(e) => e.min(l),
                    None => l,
                };
                // A thin bank over a cliff: the sheet ends inside it.
                let thin = near8(j, size).any(|n| {
                    let n = n as usize;
                    n < size * size && water.owner[n] == 0 && heights.data[n] < l - THIN_M
                });
                let over = if thin { DAM_M } else { OVER_M };
                if ground < l + over && ground > l - MOST_M {
                    if !steep {
                        let u = up.entry(j).or_insert(ground);
                        *u = u.max(l + DAM_M);
                    }
                    // But no bank is under the lowest water beside it.
                    let low = beside.entry(j).or_insert(l);
                    *low = low.min(l);
                }
            }
            low |= to != 0
                && l - level[j as usize] > crate::water_mesh::JOIN_STEP_M
                && (to != own || !flows(water, water.river_sample_cell[k], j));
        }
        if low {
            dam.push((k, s));
        }
    }
    for (j, y) in up {
        heights.data[j as usize] = y;
    }
    for (j, l) in beside {
        let h = &mut heights.data[j as usize];
        *h = h.max(l + 0.05);
    }
    for e in &mut water.river_edge {
        if let Some(&l) = fresh.get(&e.sample) {
            e.level = l.min(heights.data[e.sample as usize] - 0.02);
        }
    }
    for (sample, (body, level)) in new {
        let level = level.min(heights.data[sample as usize] - 0.02);
        water.river_edge.push(RiverEdge {
            sample,
            body,
            level,
        });
    }
    for &(k, s) in &dam {
        let l = water.river_sample_level[k];
        let y = &mut heights.data[s as usize];
        *y = y.max(l + DAM_M);
        water.river_edge.push(RiverEdge {
            sample: s,
            body: water.owner[s as usize] - 1,
            level: l,
        });
        water.owner[s as usize] = 0;
    }
    water.river_edge.sort_by_key(|e| e.sample);
    drop_river_samples(water, &dam.iter().map(|d| d.0).collect());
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

//! The falling water: one sheet for each fall, from the river above the
//! lip to the foam on the river below (S-165, made new 2026-12-21).
//!
//! **One body of water.** The sheet, the ground and the river read the same
//! [`Course`](crate::fall_site::Course). The sheet starts on the river above
//! the lip, where it is still invisible, takes over from the river mesh where the water
//! gets steep ([`Waterfall::covers`]), and ends as foam on the pool that
//! fades out. So no part has its own place, width or level.
//!
//! **The water runs.** Each column of the sheet is a stream of water that
//! runs along the course in small steps ([`run_column`]):
//! - on the rock its speed comes from the slope and the friction,
//! - where the ground drops faster than a thrown stone, the water leaves
//!   it and flies (so a hard edge gives a free jet and a slope gives a
//!   slide, with no rule for either),
//! - it lands on the next ledge or the pool, turns white, and makes foam,
//!   splash and mist there.
//!
//! The columns carry unequal amounts of water (slow noise), so the sheet
//! is uneven: strong streams reach far, thin ones cling to the rock and
//! break up first.
//!
//! **The vertex data** of the sheet:
//! - `COLOR.rgb` the deep colour (linear), `COLOR.a` 1 on the sheet and 0
//!   at its edges,
//! - `UV` the metres across, and the travel time of the water in seconds. The
//!   shader moves its pattern by time, not by distance: the water gets
//!   longer as it gets faster, as real water does (continuity),
//! - `UV2` the speed in m/s, and the metres along the course,
//! - `CUSTOM0` how white the water is, how far it broke into drops, how
//!   much it lies on other water (1: only its foam shows), and the flags
//!   (1 glows, 2 thick).
//!
//! A free jet breaks into drops after about `6 * q^0.32` metres (Horeni
//! 1956; q is the flow for each metre of width). Cards make the
//! splash and the mist: `UV` is the corner (-1 or 1) times the size in metres,
//! and `UV2` the kind (plus 10 for a glowing fall) and a seed. The size does
//! not go in the colour: a mesh keeps no colour value over 1.

use crate::heightmap::HeightMap;
use crate::noise::gradient_noise;
use crate::water::Water;
use crate::water_mesh::linear;
use crate::waterfalls::{FallFeature, Waterfall};
use std::collections::BTreeMap;

/// The kinds of effect cards (`UV2.x` of the effects surface).
pub const KIND_MIST: f32 = 2.0;
pub const KIND_SPLASH: f32 = 3.0;
/// A part of a dust devil or of a geyser: the kind plus up to 0.45 for its place
/// in the column, from the ground to the top.
pub const KIND_DEVIL: f32 = 4.0;
pub const KIND_GEYSER: f32 = 4.5;
/// `UV2.x` of a card has this added for a glowing fall.
pub const GLOW_KIND_FLAG: f32 = 10.0;
/// The flags in `CUSTOM0.w`.
pub const FLAG_GLOW: f32 = 1.0;
pub const FLAG_THICK: f32 = 2.0;

const G: f32 = 9.81;

/// One step of the water along the course, in metres.
const STEP_M: f32 = 0.125;

/// The settings of the fall meshes.
#[derive(Clone, Debug, PartialEq)]
pub struct FallParams {
    /// The size of one tile (as for the water meshes), in metres.
    pub tile_m: f32,
    /// The distance between two rows at the lip and at a landing, and the
    /// most in a long free fall and on a pool.
    pub row_m: f32,
    pub row_far_m: f32,
    /// The distance between two columns of a narrow fall. A fall has at
    /// most `max_columns`.
    pub column_m: f32,
    pub max_columns: usize,
    /// The sheet starts this far above the lip, on the river.
    pub lead_m: f32,
    /// The sheet lies this far over the rock and over the river.
    pub film_m: f32,
    pub over_river_m: f32,
    /// The most water over the bed of a stream that is no river, in metres.
    /// No body of water is there, so the bear stands on the bed: deeper
    /// water goes over its head.
    pub stream_depth_m: f32,
    /// How uneven the water is across the lip, 0 to 1.
    pub uneven: f32,
    /// The friction of the rock: the part of the speed squared that is
    /// lost on each metre.
    pub friction: f32,
    /// The foam of a landing goes this far down the pool, for each square
    /// root of a metre of drop.
    pub foam_reach: f32,
    /// The most mist cards and splash cards of one fall.
    pub mist_max: usize,
    pub splash_max: usize,
}

impl Default for FallParams {
    fn default() -> Self {
        Self {
            tile_m: 192.0,
            row_m: 0.4,
            row_far_m: 3.0,
            column_m: 0.9,
            max_columns: 72,
            lead_m: 5.0,
            film_m: 0.09,
            over_river_m: 0.035,
            stream_depth_m: 0.14,
            uneven: 0.7,
            friction: 0.10,
            foam_reach: 1.5,
            mist_max: 8,
            splash_max: 48,
        }
    }
}

impl FallParams {
    /// The rules of the falls far from the camera: long, wide pieces. Their
    /// tiles have the numbers of the near ones.
    pub fn far(&self) -> Self {
        Self {
            row_m: self.row_m * 5.0,
            row_far_m: self.row_far_m * 4.0,
            column_m: self.column_m * 3.0,
            max_columns: (self.max_columns / 3).max(5),
            ..self.clone()
        }
    }
}

/// One surface of a mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colours: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    pub uvs2: Vec<[f32; 2]>,
    /// The sheet only.
    pub custom: Vec<[f32; 4]>,
    pub indices: Vec<i32>,
}

impl Surface {
    /// A card that faces the camera: 4 vertices at one place.
    fn card(&mut self, at: [f32; 3], tint: [f32; 3], size: f32, kind: f32, seed: f32) {
        let b = self.positions.len() as i32;
        for c in [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]] {
            self.positions.push(at);
            self.normals.push([0.0, 1.0, 0.0]);
            self.colours.push([tint[0], tint[1], tint[2], 1.0]);
            self.uvs.push([c[0] * size, c[1] * size]);
            self.uvs2.push([kind, seed]);
        }
        self.indices.extend([b, b + 1, b + 2, b + 1, b + 3, b + 2]);
    }
}

/// The falls of one tile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TileFalls {
    pub tile: (i32, i32),
    pub curtain: Surface,
    pub effects: Surface,
    pub falls: usize,
    pub splash: usize,
    pub mist: usize,
    pub aabb: ([f32; 3], [f32; 3]),
    /// The box of the curtain alone.
    pub curtain_aabb: ([f32; 3], [f32; 3]),
}

impl TileFalls {
    pub fn triangles(&self) -> usize {
        (self.curtain.indices.len() + self.effects.indices.len()) / 3
    }
}

/// The state of the water at one place of a column.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drop {
    /// The height of the water, its speed and its travel time.
    pub y: f32,
    pub speed: f32,
    pub time: f32,
    /// How white it is and how far it broke up, 0 to 1.
    pub white: f32,
    pub broken: f32,
    /// How much it lies on river water, 0 to 1 (then only foam shows).
    pub lying: f32,
    /// `true` in free flight.
    pub air: bool,
    /// How far it fell in this flight.
    pub fallen: f32,
    /// The distance since the last landing, and how far it fell before it.
    pub since: f32,
    pub hit: f32,
    /// The distance since the water came to a pool.
    pub calm: f32,
}

/// A place where the water of a fall lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// The metres along and across the course.
    pub sigma: f32,
    pub n: f32,
    pub at: [f32; 3],
    /// How far the water fell.
    pub drop_m: f32,
    /// `true` if it lands in a pool.
    pub pool: bool,
}

/// The sheet of a fall before it becomes a mesh.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    /// The metres along the course of each row.
    pub rows: Vec<f32>,
    pub columns: usize,
    /// For each row, then each column.
    pub positions: Vec<[f32; 3]>,
    pub across: Vec<f32>,
    pub water: Vec<Drop>,
    pub edge: Vec<f32>,
    pub landings: Vec<Landing>,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn rand(fall: u32, index: u32, salt: u32) -> f32 {
    crate::water::rand(fall.wrapping_mul(7919) ^ index, 0xFA11, salt)
}

/// `x^0.32`, near enough and the same on all computers.
fn root3(x: f32) -> f32 {
    crate::detmath::pow(x.max(1e-4), 0.32)
}

/// What the columns of one fall share.
struct Frame<'a> {
    f: &'a Waterfall,
    water: &'a Water,
    heights: &'a HeightMap,
    p: &'a FallParams,
    /// The first metre of the sheet.
    from: f32,
    steps: usize,
    /// For each step: the distance to the nearest steep water, in metres
    /// along the course.
    steep_in: Vec<f32>,
    /// For each step in steep water: the distance to the nearest calm water.
    calm_in: Vec<f32>,
}

impl Frame<'_> {
    fn sigma(&self, k: usize) -> f32 {
        self.from + k as f32 * STEP_M
    }

    /// The ground at a place of the course; none over a sinkhole.
    fn ground(&self, x: f32, z: f32) -> f32 {
        if let Some([hx, hz, r]) = self.f.hole {
            if (x - hx).hypot(z - hz) < r {
                return f32::MIN;
            }
        }
        self.heights.sample_world(x, z)
    }

    /// The level of the river, lake or pond at a place.
    fn level(&self, x: f32, z: f32) -> Option<f32> {
        let (a, b) = self.water.nearest_sample(x, z)?;
        self.water.level_at_sample(a, b)
    }

    /// The place across of a column at a step. The sides of the falling
    /// water are uneven, but not where it leaves or meets the river.
    fn across(&self, k: usize, u: f32) -> f32 {
        let (s, c) = (self.sigma(k), &self.f.course);
        let half = c.at(s).half;
        let salt = if u < 0.0 { 0x51DE } else { 0x51DF };
        let v = gradient_noise(s / 5.5, 2.5, c.seed ^ salt).value
            + 0.6 * gradient_noise(s / 2.1, 7.5, c.seed ^ salt).value;
        let part = if self.f.feature.of_river() { 0.22 } else { 0.5 };
        let room = (part * half).min(1.8);
        let calm = smooth(self.calm_in[k] / 1.5);
        u * half + u.signum() * u * u * (v - 0.35).min(0.25) * room * calm
    }
}

/// The part of the course that the sheet draws, and where it is steep.
/// `None` for a fall with no steep water.
fn frame<'a>(
    f: &'a Waterfall,
    water: &'a Water,
    heights: &'a HeightMap,
    p: &'a FallParams,
) -> Option<Frame<'a>> {
    let c = &f.course;
    if c.pts.len() < 3 {
        return None;
    }
    let (lo, hi) = c.range();
    let stream = !f.feature.of_river();
    let all = ((hi - lo) / STEP_M) as usize;
    let steep: Vec<bool> = (0..=all)
        .map(|k| stream || c.steep_at(lo + k as f32 * STEP_M))
        .collect();
    let first = steep.iter().position(|&s| s)?;
    let last = steep.iter().rposition(|&s| s)?;
    let from = (lo + first as f32 * STEP_M - p.lead_m).max(lo);
    let apron = 3.0 + p.foam_reach * 3.0 * f.height_m.min(60.0).sqrt() + 0.1 * f.width_m;
    let to = if stream {
        hi
    } else {
        (lo + last as f32 * STEP_M + apron).min(hi)
    };
    let steps = ((to - from) / STEP_M) as usize;
    if steps < 4 {
        return None;
    }
    let is = |k: usize| {
        let i = ((from - lo) / STEP_M).round() as usize + k;
        steep.get(i).copied().unwrap_or(false)
    };
    let mut steep_in = vec![1e6f32; steps + 1];
    let mut d = 1e6f32;
    for (k, near) in steep_in.iter_mut().enumerate() {
        d = if is(k) { 0.0 } else { d + STEP_M };
        *near = d;
    }
    d = 1e6;
    for k in (0..=steps).rev() {
        d = if is(k) { 0.0 } else { d + STEP_M };
        steep_in[k] = steep_in[k].min(d);
    }
    let mut calm_in = vec![1e6f32; steps + 1];
    d = 0.0;
    for (k, near) in calm_in.iter_mut().enumerate() {
        d = if is(k) { d + STEP_M } else { 0.0 };
        *near = d;
    }
    d = 0.0;
    for k in (0..=steps).rev() {
        d = if is(k) { d + STEP_M } else { 0.0 };
        calm_in[k] = calm_in[k].min(d);
    }
    Some(Frame {
        f,
        water,
        heights,
        p,
        from,
        steps,
        steep_in,
        calm_in,
    })
}

/// Lets the water of one column run from the start of the sheet to its
/// end. `u` is the place across, -1 to 1. Gives the water at each step.
fn run_column(fr: &Frame, u: f32, landings: &mut Vec<Landing>) -> Vec<Drop> {
    let (f, p, c) = (fr.f, fr.p, &fr.f.course);
    let half0 = c.at(0.0).half;
    // The share of the water that this column carries.
    let wave = (half0 * 0.4).clamp(1.2, 9.0);
    let part = |across: f32, seed: u32| {
        gradient_noise(across / wave, 3.5, seed ^ 0xF10E).value
            + 0.5 * gradient_noise(across / wave * 2.7, 8.5, seed ^ 0xF10F).value
    };
    let share = if c.beside_m == 0.0 {
        (1.0 + p.uneven * 1.3 * part(u * half0, c.seed)).clamp(0.3, 1.9)
            * (1.0 - 0.45 * u * u * u * u)
    } else {
        // A piece of a wide curtain goes on in the piece beside it.
        (1.0 + 0.5 * p.uneven * part(u * half0 + c.beside_m, 0)).clamp(0.6, 1.5)
    };
    let q = (f.unit_flow * share).max(0.01);
    // Thick water (mud, tar) is slow and sticks together.
    // A thin film feels the rock more than deep water.
    let thin = (0.32 / q).clamp(0.5, 7.0);
    let (g, friction) = if f.thick {
        (G * 0.22, p.friction * 6.0)
    } else {
        (G, p.friction * thin)
    };
    // Critical flow at the lip.
    let v0 = crate::detmath::pow(g * q, 1.0 / 3.0).max(0.5);
    let break_m = 6.0 * root3(q) * if f.thick { 30.0 } else { 1.0 };
    // How far a thin stream breaks up at last; much water stays white.
    let most_broken = (0.30 / (q + 0.18)).clamp(0.12, 0.9);

    let river = f.feature.of_river();
    let hold = if river { 0.015 } else { 0.09 };
    // The surface that carries the water at a step, and if it is a pool.
    let surface = |k: usize| -> (f32, bool) {
        let s = fr.sigma(k);
        let at = c.at(s);
        let ([x, z], _) = c.place(s, fr.across(k, u));
        let ground = fr.ground(x, z);
        if ground == f32::MIN {
            return (f32::MIN, false);
        }
        // The water joins over small rocks: it feels the mean of the rock
        // that is a little to its sides.
        let side = 0.12 * fr.across(k, 1.0).abs();
        let beside = |d: f32| {
            let ([x, z], _) = c.place(s, fr.across(k, u) + d);
            fr.ground(x, z)
        };
        let ground = if u.abs() < 0.8 && fr.steep_in[k] <= 0.0 {
            let (a, b) = (beside(side), beside(-side));
            if (a - b).abs() < 3.0 {
                0.5 * ground + 0.25 * (a + b)
            } else {
                ground
            }
        } else {
            ground
        };
        let over = if fr.steep_in[k] > 0.0 {
            p.over_river_m
        } else {
            0.0
        };
        // A stream that comes to a river or a lake lies on its water.
        if !river {
            if let Some(l) = fr.level(x, z).filter(|l| *l > ground) {
                return (l + p.over_river_m, true);
            }
        }
        // Ground higher than the water just above it is a bank: the sheet
        // goes into it, not over it.
        let bank = if c.beside_m == 0.0 {
            0.25 + 2.2 * smooth((0.95 - u.abs()) / 0.3)
        } else {
            0.1
        };
        let rock = (ground + p.film_m).min(c.at(s - 1.2).water + bank);
        // On a steep reach the water is thin: it follows the rock that is
        // there, also where that is lower than the course.
        let level = if fr.steep_in[k] > 0.0 {
            // The water that is there: another fall can have cut this pool
            // lower.
            match fr.level(x, z) {
                Some(l) if l < at.water + 0.8 => l + over,
                _ => at.water.min(ground + 0.3),
            }
        } else {
            at.water
                .min(ground + if river { 0.3 } else { p.stream_depth_m })
        };
        (
            rock.max(level),
            level > ground + if river { 0.2 } else { 1.0 },
        )
    };

    let mut out: Vec<Drop> = Vec::with_capacity(fr.steps + 1);
    let (y0, _) = surface(0);
    let mut w = Drop {
        y: if y0 == f32::MIN {
            c.at(fr.from).water
        } else {
            y0
        },
        speed: v0,
        lying: 1.0,
        since: 1e3,
        ..Drop::default()
    };
    // The speed along the course and up.
    let (mut vx, mut vy) = (v0, 0.0f32);
    let mut start_y = w.y;
    // Negative time above the lip.
    out.push(w);
    for k in 1..=fr.steps {
        let (sy, pool) = surface(k);
        let was = w;
        let dt = STEP_M / vx.max(0.2);
        // Free flight from here.
        let fy = w.y + vy * dt - 0.5 * g * dt * dt;
        let fvy = vy - g * dt;
        let drop_here = w.y - sy;
        // Water holds on to round rock: it leaves only at a sharp edge.
        if fy > sy + if w.air { 0.0 } else { hold } {
            if !w.air {
                w.air = true;
                start_y = w.y;
            }
            w.y = fy;
            vy = fvy;
            w.fallen = start_y - w.y;
            let arc = STEP_M.hypot(was.y - w.y);
            w.white += (1.0 - w.white) * (arc / (break_m * 0.7)).min(1.0) * smooth(w.fallen / 1.5);
            w.broken = most_broken * smooth((w.fallen - 0.4 * break_m) / (2.2 * break_m));
            w.lying = 0.0;
            w.calm = 0.0;
        } else if w.air {
            // It lands.
            let fallen = (start_y - sy).max(0.0);
            w.air = false;
            w.y = sy;
            if fallen > 0.35 {
                let n = fr.across(k, u);
                let ([x, z], _) = c.place(fr.sigma(k), n);
                landings.push(Landing {
                    sigma: fr.sigma(k),
                    n,
                    at: [x, sy, z],
                    drop_m: fallen,
                    pool,
                });
                w.hit = fallen;
                w.since = 0.0;
                w.white = w.white.max(smooth(fallen / 1.5));
            }
            // It keeps its way forward, and a part of its fall turns into
            // speed down the slope.
            vx = if pool {
                1.2
            } else {
                // After a deep fall most of it goes into spray. With more
                // it shot off a ledge, high over the ground below.
                (vx * 0.7 + 0.12 * (-vy).max(0.0)).min(LANDS_MPS.max(v0))
            };
            vy = 0.0;
            w.broken *= 0.3;
            w.fallen = 0.0;
        } else {
            // On the rock or on the pool.
            w.y = sy;
            let slope = drop_here / STEP_M;
            let run = (1.0 + slope * slope).sqrt();
            if pool && slope < 0.3 {
                // Water that slides into a pool makes foam as if it fell.
                let fast = (vx * vx + vy * vy) / (2.0 * g) * 0.5;
                if fast > 0.5 && w.calm < 0.5 {
                    w.hit = fast;
                    w.since = 0.0;
                    w.white = w.white.max(smooth(fast / 1.5));
                }
                // The wide river over a curtain comes to its edge at full speed.
                let to = if c.beside_m != 0.0 && start_y <= w.y {
                    v0
                } else {
                    0.9
                };
                vx += (to - vx) * STEP_M / 1.5;
                vy = 0.0;
            } else {
                let v2 = vx * vx + vy * vy;
                let v2 =
                    (v2 + 2.0 * g * drop_here - v2 * friction * STEP_M * run).max(v0 * v0 * 0.7);
                let v = v2.sqrt();
                vx = v / run;
                vy = -v * slope / run;
            }
            w.broken *= 0.96;
            w.fallen = 0.0;
        }
        if !w.air {
            w.since += STEP_M;
            w.calm = if fr.steep_in[k] > 0.0 {
                w.calm + STEP_M
            } else {
                0.0
            };
            let steep = (was.y - w.y) / STEP_M;
            if pool || steep < 0.25 {
                // The foam thins out down the pool.
                // Between two steps of a fall it has no time for that: dark water on
                // each tread made the fall a stair of white panels.
                let ahead = (1..=(5.0 / STEP_M) as usize)
                    .any(|j| fr.steep_in.get(k + j).is_some_and(|d| *d <= 0.0));
                let more = if ahead { 3.0 } else { 1.0 };
                let reach = (0.8 + p.foam_reach * w.hit.sqrt()) * more;
                w.white *= 1.0 - (STEP_M / reach).min(1.0);
            } else {
                // Rough rock beats air into the water.
                let v = vx.hypot(vy);
                let rough = 0.05 + 0.03 * v;
                w.white += (1.0 - w.white) * (rough * STEP_M * (1.0 + steep)).min(1.0);
            }
            // On the river, away from the steep water, only foam shows.
            let near = fr.steep_in[k];
            w.lying = if river {
                smooth((near - 1.2) / 2.0)
            } else {
                0.0
            };
        }
        if f.thick {
            w.white *= 0.8;
        }
        w.speed = vx.hypot(vy);
        w.time += STEP_M.hypot(was.y - w.y) / w.speed.max(0.3);
        out.push(w);
    }
    out
}

/// Pulls the water of each column toward its neighbours: a sheet of water
/// holds together, so one column does not fly past a gap while the next one
/// lands on a ledge. Water on rock only goes up: at most `LIFT_M`, or more
/// where the water beside it still falls.
fn even_out(runs: &mut [Vec<Drop>]) {
    const LIFT_M: f32 = 0.25;
    let steps = runs[0].len();
    let n = runs.len();
    let mut line = vec![0.0f32; n];
    for k in 0..steps {
        if runs.iter().all(|r| r[k].lying > 0.5) {
            continue;
        }
        let first: Vec<f32> = runs.iter().map(|r| r[k].y).collect();
        let air: Vec<bool> = runs.iter().map(|r| r[k].air).collect();
        for _ in 0..8 {
            for (y, r) in line.iter_mut().zip(runs.iter()) {
                *y = r[k].y;
            }
            for j in 0..n {
                let (l, m) = (j.saturating_sub(1), (j + 1).min(n - 1));
                let mean = 0.5 * line[j] + 0.25 * (line[l] + line[m]);
                let w = &mut runs[j][k];
                let hangs = air[l] || air[m];
                if w.air {
                    w.y = mean;
                } else if hangs {
                    w.y = mean.max(first[j]);
                } else if w.lying < 0.5 {
                    w.y = mean.clamp(first[j], first[j] + LIFT_M);
                }
            }
        }
        for (j, r) in runs.iter_mut().enumerate() {
            // Water that hangs from its neighbours is not on the pool.
            if !air[j] && r[k].y > first[j] + 0.1 {
                r[k].lying = 0.0;
                r[k].air = true;
            }
        }
    }
    // Fast water goes over a small ledge in a round line: it only comes up.
    const ROUND_M: f32 = 0.45;
    for r in runs.iter_mut() {
        let first: Vec<f32> = r.iter().map(|w| w.y).collect();
        let mut line = first.clone();
        for _ in 0..6 {
            let was = line.clone();
            for k in 1..steps.saturating_sub(1) {
                if r[k].lying < 0.5 {
                    let mean = 0.5 * was[k] + 0.25 * (was[k - 1] + was[k + 1]);
                    line[k] = mean.clamp(first[k], first[k] + ROUND_M);
                }
            }
        }
        for (w, y) in r.iter_mut().zip(line) {
            w.y = y;
        }
        // Free water never goes up.
        for k in 1..steps {
            if r[k].air && r[k - 1].air {
                r[k].y = r[k].y.min(r[k - 1].y);
            }
        }
    }
}

/// A high fall comes down on ledges at one side and past them at the other, so
/// two columns side by side were tens of metres apart in height: torn water.
/// The lower one hangs from the higher one then, as the edge of a curtain does.
fn hold_together(runs: &mut [Vec<Drop>], across: impl Fn(usize, usize) -> f32) {
    /// The most height for each metre across.
    const MOST: f32 = 6.0;
    let n = runs.len();
    for k in 0..runs[0].len() {
        let raise = |runs: &mut [Vec<Drop>], j: usize, by: usize| {
            let far = (across(k, j) - across(k, by)).abs();
            let least = runs[by][k].y - MOST * far;
            if runs[j][k].y < least {
                runs[j][k] = Drop {
                    y: least,
                    air: true,
                    lying: 0.0,
                    ..runs[by][k]
                };
            }
        };
        for j in 1..n {
            raise(runs, j, j - 1);
        }
        for j in (0..n - 1).rev() {
            raise(runs, j, j + 1);
        }
    }
}

/// `true` if the river mesh or a lake draws the water at a place, and for
/// `reach` cells around it: the river mesh leaves out each triangle with a
/// corner in `Water::river_sample_fall`. So the two meshes always overlap a
/// little.
pub fn river_draws(water: &Water, x: f32, z: f32, reach: i32) -> bool {
    let d = water.spacing;
    let half = water.size as f32 * 0.5;
    let (gx, gz) = ((x / d + half).floor(), (z / d + half).floor());
    let (mut wet, size) = (0, water.size);
    for dz in -reach..=reach + 1 {
        for dx in -reach..=reach + 1 {
            let (wx, wz) = ((gx + dx as f32 - half) * d, (gz + dz as f32 - half) * d);
            let Some((a, b)) = water.nearest_sample(wx, wz) else {
                continue;
            };
            if let Ok(k) = water.river_samples.binary_search(&((b * size + a) as u32)) {
                if water.river_sample_fall[k] {
                    return false;
                }
            }
            if (0..=1).contains(&dx) && (0..=1).contains(&dz) {
                wet += u32::from(water.owner[b * size + a] != 0);
            }
        }
    }
    wet > 0
}

/// How far the edge of the sheet goes on past its width into the bank, for
/// each side and row, and how much the edge shows there: 1 where it meets the
/// ground. Free water has no bank. Both change slowly along the sheet, so one
/// row never sticks out alone: rows that met the ground between rows that did
/// not showed as loose white tiles beside the fall.
fn bank_reach(fr: &Frame, runs: &[Vec<Drop>], ks: &[usize]) -> [Vec<(f32, f32)>; 2] {
    const STEPS: usize = 7;
    [(-1.0f32, 0), (1.0, runs.len() - 1)].map(|(side, j)| {
        let need: Vec<Option<f32>> = ks
            .iter()
            .map(|&k| {
                let w = &runs[j][k];
                if w.air || w.lying >= 0.5 {
                    return None;
                }
                (0..=STEPS).map(|i| i as f32 * 0.3).find_map(|more| {
                    let n = fr.across(k, side) + side * more;
                    let ([x, z], _) = fr.f.course.place(fr.sigma(k), n);
                    (fr.ground(x, z) > w.y - 0.04).then_some(more + 0.15)
                })
            })
            .collect();
        let mut reach: Vec<f32> = need.iter().map(|n| n.unwrap_or(0.0)).collect();
        let far = |a: usize, b: usize| {
            let arc = (ks[b] - ks[a]) as f32 * STEP_M;
            arc.hypot(runs[j][ks[a]].y - runs[j][ks[b]].y)
        };
        let slow = |v: &mut [f32], rise: f32| {
            for r in 1..v.len() {
                v[r] = v[r].min(v[r - 1] + rise * far(r - 1, r));
            }
            for r in (1..v.len()).rev() {
                v[r - 1] = v[r - 1].min(v[r] + rise * far(r - 1, r));
            }
        };
        slow(&mut reach, 0.8);
        let mut shows: Vec<f32> = need
            .iter()
            .zip(&reach)
            .map(|(n, m)| f32::from(u8::from(n.is_some_and(|n| *m > n - 0.1))))
            .collect();
        slow(&mut shows, 0.7);
        reach.into_iter().zip(shows).collect()
    })
}

/// Makes the sheet of a fall. `None` if it has no steep water.
pub fn sheet_of(
    f: &Waterfall,
    water: &Water,
    heights: &HeightMap,
    p: &FallParams,
) -> Option<Sheet> {
    let fr = frame(f, water, heights, p)?;
    let c = &f.course;
    let half = f.widths.iter().copied().fold(f.width_m, f32::max) * 0.5;
    // Inner columns and one edge column on each side.
    let inner = ((2.0 * half / p.column_m).ceil() as usize)
        .clamp(3, 14)
        .max((2.0 * half / (p.column_m * 2.6)).ceil() as usize)
        .min(p.max_columns);
    let columns = inner + 2;
    // The edge columns are at most 0.7 m wide.
    let rim = (0.8 / half).min(0.38);
    let place_of = |j: usize| {
        if j == 0 {
            -1.0
        } else if j == columns - 1 {
            1.0
        } else {
            let t = (j as f32 - 1.0) / (inner - 1) as f32;
            (t * 2.0 - 1.0) * (1.0 - rim)
        }
    };
    let mut landings = Vec::new();
    let mut runs: Vec<Vec<Drop>> = (0..columns)
        .map(|j| {
            let mut mine = Vec::new();
            let run = run_column(&fr, place_of(j), &mut mine);
            if j > 0 && j < columns - 1 {
                landings.extend(mine);
            }
            run
        })
        .collect();

    even_out(&mut runs);
    let places: Vec<f32> = (0..columns).map(place_of).collect();
    hold_together(&mut runs, |k, j| fr.across(k, places[j]));
    // The edge columns do not show: they only end the sheet softly, so
    // they go with the column beside them.
    runs[0] = runs[1].clone();
    runs[columns - 1] = runs[columns - 2].clone();

    // The rows: close together where the water bends, leaves the rock or
    // lands, far apart in a long fall and on a pool.
    let picks: Vec<usize> = (0..5).map(|i| 1 + i * (inner - 1) / 4).collect();
    let mut cost = 0.0f32;
    let mut ks = vec![0usize];
    for k in 1..=fr.steps {
        let mut need = 0.0f32;
        for &j in &picks {
            let (a, b) = (&runs[j][k - 1], &runs[j][k]);
            let arc = STEP_M.hypot(a.y - b.y);
            let event = a.air != b.air || (!b.air && b.since < 1.0);
            let gap = if event {
                p.row_m * 0.5
            } else if b.air {
                (p.row_m + 0.14 * b.fallen).min(p.row_far_m)
            } else if b.lying > 0.5 {
                p.row_m * 3.0
            } else {
                p.row_m * 1.4
            };
            need = need.max(arc / gap);
        }
        cost += need.min(1.0);
        if cost >= 1.0 {
            cost -= 1.0;
            ks.push(k);
        }
    }
    if *ks.last().unwrap() != fr.steps {
        ks.push(fr.steps);
    }

    let mut out = Sheet {
        rows: ks.iter().map(|&k| fr.sigma(k)).collect(),
        columns,
        landings,
        ..Sheet::default()
    };
    // The travel time counts from the lip, so the pattern of a wide fall is
    // even across it at the lip.
    let lip_k = (((0.0 - fr.from) / STEP_M).round() as usize).min(fr.steps);
    let last = ks.len() - 1;
    let banks = bank_reach(&fr, &runs, &ks);
    for (r, &k) in ks.iter().enumerate() {
        let s = fr.sigma(k);
        let at = c.at(s);
        for (j, run) in runs.iter().enumerate() {
            let u = place_of(j);
            let mut w = run[k];
            w.time -= run[lip_k].time;
            // The foam spreads out over the pool.
            let spread = if w.air || w.lying <= 0.0 {
                0.0
            } else {
                at.pool * smooth(w.since.min(w.calm) / 3.5) * w.lying
            };
            let mut n = fr.across(k, u) + u * spread;
            let mut edge = f32::from(j > 0 && j < columns - 1);
            // The side of water on rock goes on into the bank.
            if edge == 0.0 {
                let (more, shows) = banks[usize::from(j > 0)][r];
                n += u.signum() * more;
                edge = shows;
            }
            let ([x, z], _) = c.place(s, n);
            if c.beside_m != 0.0 {
                // The pieces of a curtain lie over each other: a soft side
                // showed as a dark seam.
                edge = 1.0;
            }
            if r == 0 || (r == last && f.feature.of_river()) {
                edge = 0.0;
            }
            // A spring comes up between the stones: first in the middle, and
            // wider with each step.
            if matches!(f.feature, FallFeature::Spring | FallFeature::Seep) {
                edge *= smooth(((s - fr.from) / SPRING_UP_M - 0.55 * u * u).clamp(0.0, 1.0));
            }
            // Foam lies on the water that is there. Where the river mesh
            // leaves its water out, the sheet is the water.
            if !w.air && w.lying > 0.0 {
                let off = fr.level(x, z).is_none_or(|l| (l - w.y).abs() > 0.8);
                // Past the shore of a pool there is no water to be: with some
                // there, tiles in the colour of the river lay along the shore.
                let shore = fr.level(x, z).is_none() && j % (columns - 1) == 0;
                let sheet = f.feature.of_river() && !river_draws(water, x, z, 1);
                if !shore && (off || sheet) {
                    w.lying = 0.0;
                }
                if off {
                    w.y = w.y.min(heights.sample_world(x, z) + p.film_m);
                }
            }
            // The boil where a jet comes up again.
            if !w.air && w.lying > 0.0 && w.hit > 1.0 && w.since < 6.0 {
                let high = (0.05 * w.hit.sqrt() * (0.6 + f.unit_flow)).min(0.45);
                let t = (w.since - 0.8) / 1.3;
                w.y += high * w.lying / (1.0 + t * t * t * t);
            }
            out.positions.push([x, w.y, z]);
            out.across.push(n);
            out.water.push(w);
            out.edge.push(edge);
        }
        hang_together(&mut out, r * columns);
    }
    Some(out)
}

/// One column of a row on a ledge and the next one far under it: the lower one
/// hangs from the ledge, or the sheet is a wall across the current.
fn hang_together(s: &mut Sheet, row: usize) {
    const TORN: f32 = 12.0;
    let n = s.columns;
    let ahead = (1..n).map(|j| (row + j - 1, row + j));
    let back = (1..n).rev().map(|j| (row + j, row + j - 1));
    for (a, b) in ahead.chain(back) {
        if s.water[a].lying > 0.5 && s.water[b].lying > 0.5 {
            continue;
        }
        let (p, q) = (s.positions[a], s.positions[b]);
        let low = p[1] - TORN * (p[0] - q[0]).hypot(p[2] - q[2]).max(0.5);
        if q[1] < low {
            s.positions[b][1] = low;
            s.water[b].y = low;
            s.water[b].air = true;
            s.water[b].lying = 0.0;
        }
    }
}

/// How much of the sheet shows at a vertex, 0 to 1.
fn shows(w: &Drop) -> f32 {
    (1.0 - w.lying).max(w.white)
}

/// The time of the water at each point of the sheet, for the streaks. Each
/// column has its own time, and one column that waits on a ledge is behind
/// for the rest of the fall: the streaks between it and the next column then
/// lie across the sheet. So the sheet has one time: a part from the height,
/// for water that falls, and a part from the row, for water that runs flat.
/// Two points at the same height then have nearly the same time.
fn clock(s: &Sheet) -> Vec<f32> {
    /// The slowest water of the streaks, in m/s: a pool does not stop them.
    const SLOW: f32 = 1.0;
    /// The height of one step of the table, in metres.
    const BIN_M: f32 = 0.5;
    let (cols, rows) = (s.columns, s.rows.len());
    if cols == 0 || rows == 0 {
        return Vec::new();
    }
    let top = s.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    let low = s.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    let bins = ((top - low) / BIN_M) as usize + 2;
    // The seconds for a metre of height, and the metres that gave them.
    let mut down = vec![(0.0f32, 0.0f32); bins];
    let mut flat = vec![0.0f32; rows];
    for (r, flat) in flat.iter_mut().enumerate().skip(1) {
        for j in 0..cols {
            let (i, up) = (r * cols + j, (r - 1) * cols + j);
            let (p, q) = (s.positions[i], s.positions[up]);
            let v = (0.5 * (s.water[i].speed + s.water[up].speed)).max(SLOW);
            let run = (p[0] - q[0]).hypot(p[2] - q[2]);
            let fall = (q[1] - p[1]).max(0.0);
            let d = run.hypot(fall).max(1e-4);
            *flat += d / v * (run / d) * (run / d) / cols as f32;
            let (a, b) = (
                ((top - q[1]) / BIN_M) as usize,
                ((top - p[1]) / BIN_M) as usize,
            );
            for bin in &mut down[a..=b.max(a)] {
                bin.0 += fall / d / v * fall;
                bin.1 += fall;
            }
        }
    }
    // Heights that no water falls through take the step before.
    let mut last = 0.0;
    let mut rate: Vec<f32> = down
        .iter()
        .map(|&(sum, w)| {
            if w > 0.01 {
                last = sum / w;
            }
            last
        })
        .collect();
    for line in [&mut rate, &mut flat] {
        for _ in 0..6 {
            let was = line.clone();
            for k in 0..was.len() {
                let (a, b) = (k.saturating_sub(1), (k + 1).min(was.len() - 1));
                line[k] = 0.5 * was[k] + 0.25 * (was[a] + was[b]);
            }
        }
    }
    let sums = |line: &[f32], k: f32| -> Vec<f32> {
        let mut t = 0.0;
        let mut out = Vec::with_capacity(line.len() + 1);
        out.push(0.0);
        for v in line {
            t += v * k;
            out.push(t);
        }
        out
    };
    let (fell, ran) = (sums(&rate, BIN_M), sums(&flat, 1.0));
    (0..rows * cols)
        .map(|i| {
            let h = (top - s.positions[i][1]) / BIN_M;
            let k = (h as usize).min(bins - 1);
            fell[k] + (fell[k + 1] - fell[k]) * (h - k as f32) + ran[i / cols + 1]
        })
        .collect()
}

/// Adds the triangles of a sheet to a surface.
fn add_sheet(t: &mut Surface, f: &Waterfall, s: &Sheet) {
    let time = clock(s);
    let base = t.positions.len() as i32;
    let (rows, cols) = (s.rows.len(), s.columns);
    let tint = [
        linear(f.colour[0]),
        linear(f.colour[1]),
        linear(f.colour[2]),
    ];
    let flags = FLAG_GLOW * f32::from(u8::from(f.glow)) + FLAG_THICK * f32::from(u8::from(f.thick));
    let mut normals = vec![[0.0f32; 3]; rows * cols];
    for r in 0..rows {
        for j in 0..cols {
            let i = r * cols + j;
            // The normal from the neighbours in the grid.
            let at = |r: usize, j: usize| s.positions[r * cols + j];
            let (a, b) = (at(r.saturating_sub(1), j), at((r + 1).min(rows - 1), j));
            let (l, m) = (at(r, j.saturating_sub(1)), at(r, (j + 1).min(cols - 1)));
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e = [m[0] - l[0], m[1] - l[1], m[2] - l[2]];
            let mut n = [
                e[1] * d[2] - e[2] * d[1],
                e[2] * d[0] - e[0] * d[2],
                e[0] * d[1] - e[1] * d[0],
            ];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len > 1e-9 {
                // Out of the rock: up, or along the flow for a free jet.
                let flip = if n[1] < 0.0 { -1.0 } else { 1.0 };
                n = [n[0] / len * flip, n[1] / len * flip, n[2] / len * flip];
            } else {
                n = [0.0, 1.0, 0.0];
            }
            normals[i] = n;
        }
    }
    // White water has no sharp folds: the light goes softly over a ledge.
    for _ in 0..2 {
        let was = normals.clone();
        for r in 0..rows {
            for j in 0..cols {
                let mut n = [0.0f32; 3];
                for (r, j, k) in [
                    (r, j, 2.0f32),
                    (r.saturating_sub(1), j, 1.0),
                    ((r + 1).min(rows - 1), j, 1.0),
                    (r, j.saturating_sub(1), 1.0),
                    (r, (j + 1).min(cols - 1), 1.0),
                ] {
                    let m = was[r * cols + j];
                    n = [n[0] + m[0] * k, n[1] + m[1] * k, n[2] + m[2] * k];
                }
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if len > 1e-3 {
                    normals[r * cols + j] = n.map(|v| v / len);
                }
            }
        }
    }
    for r in 0..rows {
        for j in 0..cols {
            let i = r * cols + j;
            let w = &s.water[i];
            t.positions.push(s.positions[i]);
            t.normals.push(normals[i]);
            t.colours.push([tint[0], tint[1], tint[2], s.edge[i]]);
            t.uvs.push([s.across[i] + f.course.beside_m, time[i]]);
            t.uvs2.push([w.speed, s.rows[r]]);
            t.custom.push([w.white, w.broken, w.lying, flags]);
        }
    }
    for r in 1..rows {
        for j in 1..cols {
            let ids = [
                (r - 1) * cols + j - 1,
                (r - 1) * cols + j,
                r * cols + j - 1,
                r * cols + j,
            ];
            if ids.iter().all(|&i| shows(&s.water[i]) < 0.03) {
                continue;
            }
            let [a, b, c, d] = ids.map(|i| base + i as i32);
            t.indices.extend([a, b, c, b, d, c]);
        }
    }
}

/// The landings of one fall that belong together: one drop.
#[derive(Clone, Debug, PartialEq)]
pub struct Impact {
    pub drop_m: f32,
    pub pool: bool,
    /// The landing places across the fall, from side to side.
    pub at: Vec<[f32; 3]>,
    pub width_m: f32,
}

/// Groups the landings into drops, the highest first.
pub fn impacts(s: &Sheet) -> Vec<Impact> {
    let mut all = s.landings.clone();
    all.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]).then(a.n.total_cmp(&b.n)));
    let mut groups: Vec<Vec<Landing>> = Vec::new();
    for l in all {
        match groups
            .last_mut()
            .filter(|g| (l.at[1] - g[g.len() - 1].at[1]).abs() < 0.6)
        {
            Some(g) => g.push(l),
            None => groups.push(vec![l]),
        }
    }
    let mut out: Vec<Impact> = groups
        .into_iter()
        .map(|mut g| {
            g.sort_by(|a, b| a.n.total_cmp(&b.n));
            let k = g.len() as f32;
            Impact {
                drop_m: g.iter().map(|l| l.drop_m).sum::<f32>() / k,
                pool: g.iter().filter(|l| l.pool).count() * 2 >= g.len(),
                width_m: (g[g.len() - 1].n - g[0].n).max(0.8),
                at: g.iter().map(|l| l.at).collect(),
            }
        })
        .collect();
    out.sort_by(|a, b| b.drop_m.total_cmp(&a.drop_m));
    out
}

/// Water that lands on a ledge goes on with this speed at most.
const LANDS_MPS: f32 = 3.0;

/// The most half width of a mist card, in metres.
const MIST_MAX_M: f32 = 9.0;
/// A fall that drops more than this has a cloud at its foot that shows from far
/// away. It gets wider by this part of the rest of the drop.
const PLUME_FROM_M: f32 = 40.0;
const PLUME: f32 = 0.12;
const PLUME_TO_M: f32 = 130.0;

/// The room for a cloud of mist round a point: the distance to the nearest
/// rock that is higher than the point, up to `most` metres. The rock behind
/// the fall does not count: `out` is the direction away from it. A card that is
/// larger than its room goes into the rock, which cuts it in a straight line.
fn room(heights: &HeightMap, at: [f32; 3], out: [f32; 2], most: f32) -> f32 {
    const WAYS: usize = 12;
    let mut r = 1.5;
    while r < most {
        let free = (0..WAYS).all(|k| {
            let (sn, cs) = crate::detmath::sin_cos(k as f32 / WAYS as f32 * std::f32::consts::TAU);
            cs * out[0] + sn * out[1] < -0.3
                || heights.sample_world(at[0] + cs * r, at[2] + sn * r) < at[1] + r * 0.5
        });
        if !free {
            return r;
        }
        r += 1.0;
    }
    most
}

/// The water of a spring comes up over this way, in metres.
const SPRING_UP_M: f32 = 6.5;

/// Adds the splash and the mist where the water lands.
fn add_effects(t: &mut TileFalls, f: &Waterfall, s: &Sheet, heights: &HeightMap, p: &FallParams) {
    let keep = if f.glow { 0.85 } else { 0.35 };
    let tint = [0, 1, 2].map(|k| linear(f.colour[k]) * keep + 1.0 - keep);
    let glow = if f.glow { GLOW_KIND_FLAG } else { 0.0 };
    let list: Vec<Impact> = impacts(s).into_iter().filter(|i| i.drop_m > 0.8).collect();
    if list.is_empty() || f.thick || f.unit_flow < 0.1 {
        return;
    }
    // Each drop gets cards by its height and its width.
    let weigh = |i: &Impact| i.drop_m.sqrt() * (2.0 + i.width_m).sqrt();
    let total: f32 = list.iter().map(weigh).sum();
    let q = f.unit_flow.clamp(0.1, 2.0);
    // The cards of drop number `n`: the parts of a card add up from drop to
    // drop, so a fall of many small drops keeps its cards.
    let share = |n: usize, most: usize, all: f32, weigh: &dyn Fn(&Impact) -> f32| {
        let part = |l: &[Impact]| l.iter().map(weigh).sum::<f32>();
        let up_to = |n: usize| {
            (all.min(most as f32) * part(&list[..n]) / part(&list) + 0.5).floor() as usize
        };
        up_to(n + 1) - up_to(n)
    };
    // The mist stands where the most water lands, not on each step.
    let mass = |i: &Impact| i.drop_m * (1.0 + i.width_m);
    let most_mass = list.iter().map(mass).fold(0.0, f32::max);
    let heavy = |i: &Impact| {
        let m = mass(i);
        if m > most_mass * 0.5 {
            m
        } else {
            0.0
        }
    };
    let mist_all = total * (0.5 + 0.8 * q);
    let splash_all = total * (1.6 + 2.0 * q);
    let id = f.number;
    let mut nth = 0u32;
    for (n, i) in list.iter().enumerate() {
        let place = |r: f32| i.at[((r * i.at.len() as f32) as usize).min(i.at.len() - 1)];
        // The foot of a stair of falls gets the water of all its steps.
        let tall = if n + 1 == list.len() {
            i.drop_m
                .max(0.6 * list.iter().map(|i| i.drop_m).sum::<f32>())
        } else {
            i.drop_m
        };
        let size = ((1.0 + 1.9 * tall.sqrt() * (0.55 + 0.45 * q)) * (1.0 + 0.003 * i.width_m))
            .min(MIST_MAX_M + PLUME * (tall - PLUME_FROM_M).clamp(0.0, PLUME_TO_M));
        let cards = share(n, p.mist_max, mist_all, &heavy);
        for k in 0..cards {
            nth += 1;
            // Side by side across the foot, and a little before the water.
            let at = place((k as f32 + rand(id, nth, 5)) / cards as f32);
            let (dx, dz) = (at[0] - f.top()[0], at[2] - f.top()[2]);
            let place = |size: f32| {
                let out = size * 0.6 / dx.hypot(dz).max(0.1);
                [at[0] + dx * out, at[1] + size * 0.2, at[2] + dz * out]
            };
            // A thin thread of water makes a small cloud.
            let thin = (0.4 + i.width_m / 10.0).min(1.0);
            // On a ledge halfway, a round puff hung in the air.
            let thin = if n + 1 < list.len() { 0.6 * thin } else { thin };
            let size = size * thin * (0.75 + 0.5 * rand(id, nth, 6));
            // A card is wider than high, and its soft edge can go into the rock.
            // It stays a cloud in a narrow gorge too.
            let l = dx.hypot(dz).max(0.1);
            let free = room(heights, place(size), [dx / l, dz / l], size);
            let size = (free * 0.9).clamp(size * 0.55, size);
            // The seed is also the start of the life of a card. The lives of
            // the cards follow each other, so the cloud never goes away.
            let life = (rand(id, 0, 7) + nth as f32 * 0.618).fract();
            t.effects
                .card(place(size), tint, size, KIND_MIST + glow, life);
            t.mist += 1;
        }
        let size = (0.25 + 0.16 * i.drop_m.sqrt() * (0.7 + 0.3 * q)).min(1.6);
        for _ in 0..share(n, p.splash_max, splash_all, &weigh) {
            nth += 1;
            let at = place(rand(id, nth, 2));
            t.effects.card(
                [at[0], at[1] + size * 0.2, at[2]],
                tint,
                size * (0.7 + 0.6 * rand(id, nth, 3)),
                KIND_SPLASH + glow,
                rand(id, nth, 4),
            );
            t.splash += 1;
        }
    }
}

/// The most clouds of steam over one terrace, and their half width in metres.
const STEAM_MOST: usize = 12;
const STEAM_M: (f32, f32) = (2.0, 4.2);

/// Adds the steam over the pools of a hot spring (`terraces.rs`): the
/// highest pools are the hottest.
fn add_steam(t: &mut TileFalls, terrace: &crate::terraces::Terrace, water: &Water) {
    let half = water.size as f32 * 0.5;
    let mut pools: Vec<(f32, [f32; 2], u32)> = water
        .bodies
        .iter()
        .filter(|b| b.temperature >= crate::terraces::HOT)
        .map(|b| {
            let mid = |a: u32, c: u32| ((a + c) as f32 * 0.5 - half) * water.spacing;
            let at = [mid(b.min.0, b.max.0), mid(b.min.1, b.max.1)];
            (b.level, at, b.number)
        })
        .filter(|(_, at, _)| {
            (at[0] - terrace.at[0]).hypot(at[1] - terrace.at[1]) < terrace.radius_m
        })
        .collect();
    pools.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (k, (level, at, number)) in pools.iter().take(STEAM_MOST).enumerate() {
        let r = |salt: u32| rand(*number, k as u32, salt);
        let size = (STEAM_M.0 + (STEAM_M.1 - STEAM_M.0) * r(41)) * (1.0 - 0.03 * k as f32);
        let to = [at[0] + 2.0 * (r(42) - 0.5), at[1] + 2.0 * (r(43) - 0.5)];
        let life = (r(44) + k as f32 * 0.618).fract();
        let place = [to[0], level + size * 0.35, to[1]];
        t.effects.card(place, [1.0; 3], size, KIND_MIST, life);
        // The highest pool throws its water up from time to time.
        if k == 0 {
            let high = GEYSER_M.0 + (GEYSER_M.1 - GEYSER_M.0) * r(45);
            let from = [at[0], *level, at[1]];
            add_column(t, from, high, [1.0; 3], KIND_GEYSER, r(46));
        }
    }
}

/// The cards of a dust devil and of a geyser.
const COLUMN_CARDS: u32 = 12;
/// How high a geyser throws its water, in metres, from and to.
const GEYSER_M: (f32, f32) = (7.0, 15.0);

/// Adds a column of cards. The shader moves them all with one seed: `size` of a
/// card at the top gives the height of the column.
fn add_column(t: &mut TileFalls, at: [f32; 3], high: f32, tint: [f32; 3], kind: f32, seed: f32) {
    for k in 0..COLUMN_CARDS {
        let part = k as f32 / COLUMN_CARDS as f32;
        t.effects.card(at, tint, high, kind + 0.45 * part, seed);
    }
}

/// The clouds of smoke over one cone, and how far they stand over each other,
/// in metres.
const SMOKE_CARDS: u32 = 9;
const SMOKE_STEP_M: f32 = 2.6;

/// Adds the smoke over the cone of a lava flow: a column that leans, gets wider
/// and loses the light of the lava with the height.
fn add_smoke(t: &mut TileFalls, vent: [f32; 3], id: u32) {
    let (lean_z, lean_x) = crate::detmath::sin_cos(rand(id, 0, 51) * std::f32::consts::TAU);
    for k in 0..SMOKE_CARDS {
        let part = k as f32 / (SMOKE_CARDS - 1) as f32;
        let up = 0.6 + SMOKE_STEP_M * k as f32;
        let size = 1.6 + 5.2 * part;
        let lit = (1.0 - 4.0 * part).max(0.0);
        let tint = [0.20 + 0.75 * lit, 0.19 + 0.20 * lit, 0.185];
        let life = (rand(id, 0, 52) + k as f32 * 0.618).fract();
        let lean = 0.45 * up;
        let at = [
            vent[0] + lean_x * lean + rand(id, k, 53) - 0.5,
            vent[1] + up,
            vent[2] + lean_z * lean + rand(id, k, 54) - 0.5,
        ];
        t.effects.card(at, tint, size, KIND_MIST, life);
    }
}

/// Makes the meshes of all falls, one for each tile that has a fall.
pub fn build_falls(water: &Water, heights: &HeightMap, p: &FallParams) -> Vec<TileFalls> {
    let corner = water.size as f32 * 0.5 * water.spacing;
    let mut tiles: BTreeMap<(i32, i32), TileFalls> = BTreeMap::new();
    for f in &water.falls {
        let Some(s) = sheet_of(f, water, heights, p) else {
            continue;
        };
        let top = f.top();
        let tile = (
            ((top[0] + corner) / p.tile_m).floor() as i32,
            ((top[2] + corner) / p.tile_m).floor() as i32,
        );
        let t = tiles.entry(tile).or_insert_with(|| TileFalls {
            tile,
            ..TileFalls::default()
        });
        add_sheet(&mut t.curtain, f, &s);
        add_effects(t, f, &s, heights, p);
        t.falls += 1;
    }
    for terrace in &water.terraces {
        let tile = terrace.at.map(|v| ((v + corner) / p.tile_m).floor() as i32);
        let tile = (tile[0], tile[1]);
        let t = tiles.entry(tile).or_insert_with(|| TileFalls {
            tile,
            ..TileFalls::default()
        });
        add_steam(t, terrace, water);
    }
    for number in &water.hot {
        for (k, (at, size)) in crate::hot_lakes::steam(water, *number)
            .into_iter()
            .enumerate()
        {
            let tile = [at[0], at[2]].map(|v| ((v + corner) / p.tile_m).floor() as i32);
            let tile = (tile[0], tile[1]);
            let t = tiles.entry(tile).or_insert_with(|| TileFalls {
                tile,
                ..TileFalls::default()
            });
            let life = (rand(*number, 0, 63) + k as f32 * 0.618).fract();
            t.effects.card(at, [1.0; 3], size, KIND_MIST, life);
        }
    }
    for (k, vent) in water.vents.iter().enumerate() {
        let tile = [vent[0], vent[2]].map(|v| ((v + corner) / p.tile_m).floor() as i32);
        let tile = (tile[0], tile[1]);
        let t = tiles.entry(tile).or_insert_with(|| TileFalls {
            tile,
            ..TileFalls::default()
        });
        add_smoke(t, *vent, k as u32);
    }
    for (k, d) in water.devils.iter().enumerate() {
        let tile = [d[0], d[2]].map(|v| ((v + corner) / p.tile_m).floor() as i32);
        let tile = (tile[0], tile[1]);
        let t = tiles.entry(tile).or_insert_with(|| TileFalls {
            tile,
            ..TileFalls::default()
        });
        let seed = rand(k as u32, 0, 61);
        add_column(
            t,
            [d[0], d[1], d[2]],
            d[3],
            water.dust.map(linear),
            KIND_DEVIL,
            seed,
        );
    }
    let mut out: Vec<TileFalls> = tiles.into_values().collect();
    for t in &mut out {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for (s, grow) in [(&t.curtain, 0.5f32), (&t.effects, 34.0)] {
            for v in &s.positions {
                for k in 0..3 {
                    lo[k] = lo[k].min(v[k] - grow);
                    hi[k] = hi[k].max(v[k] + grow);
                }
            }
        }
        t.aabb = (lo, hi);
        t.curtain_aabb =
            t.curtain
                .positions
                .iter()
                .fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), v| {
                    (
                        [0, 1, 2].map(|k| lo[k].min(v[k] - 0.5)),
                        [0, 1, 2].map(|k| hi[k].max(v[k] + 0.5)),
                    )
                });
    }
    out
}

/// The noise of the falling water, RGBA, `size` pixels wide. It repeats at
/// its edges. R and G are two soft noises, B is a net of thin bright
/// threads, and A is a fine grain.
pub fn fall_noise(size: usize) -> Vec<u8> {
    let soft = crate::smoke::tile_noise(size, 0xFA11);
    let other = crate::smoke::tile_noise(size, 0xFA12);
    // A smaller noise, two times across the tile.
    let twice = |v: &[u8], x: usize, y: usize| v[(y * 2 % size) * size + x * 2 % size];
    let thread = crate::smoke::tile_noise(size, 0xFA13);
    let grain = crate::smoke::tile_noise(size, 0xFA14);
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let i = y * size + x;
            let t = f32::from(twice(&thread, x, y)) / 255.0;
            let ridge = (1.0 - (2.0 * t - 1.0).abs() * 3.2).max(0.0);
            let g = f32::from(grain[(y * 4 % size) * size + x * 4 % size]);
            out.extend([soft[i], other[i], (ridge * 255.0) as u8, g as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlands::{generate, HighlandsParams, Zone};

    fn zone(seed: u32) -> Zone {
        generate(seed, 2048, 1.0, &HighlandsParams::default())
    }

    #[test]
    fn the_meshes_are_valid_and_the_same_each_time() {
        for seed in [1, 12] {
            let zone = zone(seed);
            let p = FallParams::default();
            let tiles = build_falls(&zone.water, &zone.heights, &p);
            assert!(!tiles.is_empty(), "seed {seed} has falls");
            assert_eq!(tiles, build_falls(&zone.water, &zone.heights, &p));
            for t in &tiles {
                for s in [&t.curtain, &t.effects] {
                    let n = s.positions.len();
                    assert_eq!(n, s.normals.len());
                    assert_eq!(n, s.colours.len());
                    assert_eq!(n, s.uvs.len());
                    assert_eq!(n, s.uvs2.len());
                    assert!(s.custom.is_empty() || s.custom.len() == n);
                    assert_eq!(s.indices.len() % 3, 0);
                    assert!(s.indices.iter().all(|&i| (i as usize) < n));
                    for v in &s.positions {
                        assert!(v.iter().all(|c| c.is_finite()));
                        assert!(
                            (0..3).all(|k| v[k] >= t.aabb.0[k] && v[k] <= t.aabb.1[k]),
                            "a vertex is outside the box"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn each_river_fall_has_a_sheet() {
        let zone = zone(1);
        let p = FallParams::default();
        for f in &zone.water.falls {
            assert!(
                sheet_of(f, &zone.water, &zone.heights, &p).is_some(),
                "fall {} has no sheet",
                f.number
            );
        }
    }

    #[test]
    fn the_side_of_a_sheet_has_no_loose_tiles() {
        let z = zone(5);
        let p = FallParams::default();
        let mut seen = 0;
        for f in &z.water.falls {
            let Some(s) = sheet_of(f, &z.water, &z.heights, &p) else {
                continue;
            };
            let last = s.rows.len() - 1;
            for r in 2..last {
                // The inner column: the steps of the edge follow its water.
                for (j, k) in [(0, 1), (s.columns - 1, s.columns - 2)] {
                    let (a, b) = ((r - 1) * s.columns, r * s.columns);
                    let arc = (s.rows[r] - s.rows[r - 1])
                        .hypot(s.positions[a + k][1] - s.positions[b + k][1]);
                    let jump = (s.edge[a + j] - s.edge[b + j]).abs();
                    assert!(jump <= 0.7 * arc + 0.35, "{jump} in {arc} m");
                    seen += usize::from(s.edge[b + j] > 0.5);
                }
            }
        }
        assert!(seen > 50, "only {seen} rows meet the bank");
    }

    #[test]
    fn free_water_never_goes_up() {
        let zone = zone(1);
        let p = FallParams::default();
        let mut free = 0;
        for f in &zone.water.falls {
            let Some(s) = sheet_of(f, &zone.water, &zone.heights, &p) else {
                continue;
            };
            for r in 1..s.rows.len() {
                for j in 1..s.columns - 1 {
                    let (a, b) = ((r - 1) * s.columns + j, r * s.columns + j);
                    // In the same jump: not over a rock between them.
                    // Water with no fall behind it still lies on the rock.
                    let one = s.water[b].fallen >= s.water[a].fallen && s.water[b].fallen > 0.0;
                    if s.water[a].air && s.water[b].air && one {
                        free += 1;
                        assert!(
                            s.positions[b][1] <= s.positions[a][1] + 0.05,
                            "fall {} row {r} column {j}: up {} m, fallen {} and {}",
                            f.number,
                            s.positions[b][1] - s.positions[a][1],
                            s.water[a].fallen,
                            s.water[b].fallen
                        );
                    }
                }
            }
        }
        assert!(free > 100, "seed 1 has free falls");
    }

    #[test]
    fn the_effects_stay_inside_their_limits() {
        let zone = zone(1);
        let p = FallParams::default();
        let tiles = build_falls(&zone.water, &zone.heights, &p);
        let (falls, cards) = tiles.iter().fold((0, 0), |a, t| {
            (a.0 + t.falls, a.1 + t.effects.positions.len() / 4)
        });
        assert_eq!(falls, zone.water.falls.len());
        assert!(cards <= falls * (p.mist_max + p.splash_max));
        // The renderer cuts a colour value over 1. The size of a card was in
        // it once, so no mist card was wider than 2 m.
        for t in tiles {
            assert!(t.effects.colours.iter().flatten().all(|v| *v <= 1.0));
        }
    }
}

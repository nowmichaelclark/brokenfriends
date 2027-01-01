//! One great fall that is as wide as its river (2026-12-27).
//!
//! The falls of `fall_site.rs` follow one line of a river, up to about 160 m
//! wide. A cataract like Niagara is another thing: a sheet of water 300 to
//! 700 m wide goes over the edge of one hard bed, and the edge bends like a
//! horseshoe. Here the river over the fall is one wide even water, and the
//! curtain is a row of falls side by side that follow the edge.
//!
//! The land says where the edge is (`landform/great.rs`). This module runs
//! after the rivers and the lakes: it gives the ground at the edge its last
//! shape, fills the wide river and hangs the curtain.

use crate::detmath::smoothstep;
use crate::fall_site::{drop_river_samples, set_path, Course, FallForm};
use crate::heightmap::HeightMap;
use crate::landform::tools::Grid;
use crate::water::{look_values, Water, WaterBody, WaterKind};
use crate::waterfalls::{FallFeature, Waterfall, THICK_VISCOSITY};
use rayon::prelude::*;
use std::collections::HashSet;

/// One fall of the curtain is this wide, in metres.
const PIECE_M: f32 = 20.0;
/// The water over the edge, and in the river behind it, in metres.
const LIP_M: f32 = 0.55;
const DEEP_M: f32 = 2.2;
/// The cliff falls this much for each metre.
const CLIFF: f32 = 7.0;
/// How fast the water leaves the edge, in metres each second.
const SPEED: f32 = 3.4;
/// The rock behind the curtain is this far under the water at least.
const CLEAR_M: f32 = 1.5;
/// The curtain ends this far inside the shore.
const SIDE_M: f32 = 5.0;

/// Where the great fall of a land is.
#[derive(Clone, Debug)]
pub struct Plan {
    /// How far a place is past the edge, in metres: under 0 is the river over
    /// the fall.
    pub edge: Grid,
    /// How far a place is from the water of that river, in metres: under 0 is
    /// in it.
    pub shore: Grid,
    /// How far a place is outside the gorge, in metres.
    pub wall: Grid,
    /// Places along the edge from side to side with the way of the water.
    pub lip: Vec<([f32; 2], [f32; 2])>,
    /// The height of the water over the edge.
    pub level: f32,
    /// The land is this many times larger than the numbers here.
    pub big: f32,
}

impl Plan {
    fn at(&self, x: f32, z: f32) -> [f32; 3] {
        let (x, z) = (x / self.big, z / self.big);
        [&self.edge, &self.shore, &self.wall].map(|g| g.at(x, z) * self.big)
    }

    /// True if a circle has none of the wide river and of the fall in it.
    pub fn far_from(&self, at: [f32; 2], r: f32) -> bool {
        (0..=8).all(|k| {
            let (s, c) = crate::detmath::sin_cos(k as f32 * std::f32::consts::FRAC_PI_4);
            let r = if k == 8 { 0.0 } else { r };
            let [edge, shore, wall] = self.at(at[0] + r * c, at[1] + r * s);
            (edge > 0.0 || shore > 0.0) && !((0.0..220.0).contains(&edge) && wall < 0.0)
        })
    }

    /// How far a place is from the wide river, its fall and the gorge under it,
    /// in metres.
    pub fn off(&self, x: f32, z: f32) -> f32 {
        let [edge, shore, wall] = self.at(x, z);
        let gorge = (-edge).max(edge - 220.0).max(wall);
        edge.max(shore).min(gorge).max(0.0)
    }

    /// True where no other river may cut: in the wide river and at the face.
    pub fn keeps(&self, x: f32, z: f32) -> bool {
        let [edge, shore, wall] = self.at(x, z);
        (edge < 4.0 && shore < -9.0) || ((0.0..26.0).contains(&edge) && wall < 0.0)
    }
}

/// Builds the wide river and its curtain.
pub(crate) fn build(plan: &Plan, water: &mut Water, h: &mut HeightMap, seed: u32) {
    let (n, m) = (h.size, h.spacing);
    if water.owner.len() != n * n {
        water.owner = vec![0; n * n];
        water.size = n;
        water.spacing = m;
    }
    let half = n as f32 * 0.5;
    let world = |i: usize| ((i % n) as f32 - half, (i / n) as f32 - half);
    let level = plan.level * plan.big;
    // The river body that flows away under the fall, or the pool there.
    let sample = |x: f32, z: f32| {
        let c = |v: f32| ((v / m + half).round().clamp(0.0, (n - 1) as f32)) as usize;
        c(z) * n + c(x)
    };
    let field = water.level_field();
    let mut votes = std::collections::BTreeMap::new();
    for (p, d) in &plan.lip {
        for far in [20.0, 32.0, 46.0, 62.0] {
            let i = sample(p[0] * plan.big + d[0] * far, p[1] * plan.big + d[1] * far);
            let o = water.owner[i];
            if o != 0 && field[i] < level - 8.0 {
                let still = water.bodies[o as usize - 1].kind != WaterKind::River;
                *votes.entry(o).or_insert(0usize) += if still { 4 } else { 1 };
            }
        }
    }
    let Some((&(mut pool), _)) = votes.iter().max_by_key(|(o, v)| (**v, u16::MAX - **o)) else {
        return;
    };
    let foot = if water.bodies[pool as usize - 1].kind == WaterKind::River {
        // The highest level of that river near the fall.
        plan.lip
            .iter()
            .map(|(p, d)| sample(p[0] * plan.big + d[0] * 46.0, p[1] * plan.big + d[1] * 46.0))
            .filter(|i| water.owner[*i] == pool)
            .map(|i| field[i])
            .fold(f32::MIN, f32::max)
    } else {
        water.bodies[pool as usize - 1].level
    };
    let drop = level - foot;
    if !(8.0..400.0).contains(&drop) {
        return;
    }
    let out = SPEED * (2.0 * drop / 9.8).sqrt();
    // The foot of the curtain is this much further from the wall of the gorge,
    // where the face comes down to the pool.
    let clear = drop / CLIFF + 4.0;

    // The part of the edge that has a curtain: in the water, and its foot is
    // clear of the walls of the gorge, also at both sides.
    let lip: Vec<([f32; 2], [f32; 2])> = plan
        .lip
        .iter()
        .map(|(p, d)| (p.map(|v| v * plan.big), *d))
        .filter(|(p, _)| {
            let [_, shore, _] = plan.at(p[0], p[1]);
            shore < -SIDE_M
        })
        .collect();
    let mut pieces = Vec::new();
    let mut from = 0;
    while from + 1 < lip.len() {
        let mut to = from + 1;
        let dist = |a: usize, b: usize| {
            let (p, q) = (lip[a].0, lip[b].0);
            (p[0] - q[0]).hypot(p[1] - q[1])
        };
        while to + 1 < lip.len() && dist(from, to) < PIECE_M && dist(to, to + 1) < 14.0 {
            to += 1;
        }
        let (a, b) = (lip[from].0, lip[to].0);
        let wide = dist(from, to);
        from = if to + 1 < lip.len() && dist(to, to + 1) >= 14.0 {
            to + 1
        } else {
            to
        };
        if !(5.0..60.0).contains(&wide) {
            continue;
        }
        // Down across the piece of the edge, on the side of the gorge.
        let mut way = [-(b[1] - a[1]) / wide, (b[0] - a[0]) / wide];
        let d = lip[(from + to) / 2].1;
        if way[0] * d[0] + way[1] * d[1] < 0.0 {
            way = way.map(|v| -v);
        }
        // Its foot is clear of the walls of the gorge, also at both sides.
        let free = [-0.5, 0.0, 0.5].iter().all(|k| {
            [0.35, 1.0].iter().all(|t| {
                let (n, s) = (k * wide, t * (out + 12.0));
                let c = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                let [_, _, wall] = plan.at(
                    c[0] + way[0] * s - way[1] * n,
                    c[1] + way[1] * s + way[0] * n,
                );
                wall < -clear * t
            })
        });
        if free {
            pieces.push((a, b, way));
        }
    }
    if pieces.is_empty() {
        return;
    }
    // How far a place is from that part, along the edge.
    let aside = |x: f32, z: f32, edge: f32| {
        let d = pieces
            .iter()
            .map(|(a, b, _)| {
                let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
                let t = ((x - a[0]) * dx + (z - a[1]) * dz) / (dx * dx + dz * dz);
                let t = t.clamp(0.0, 1.0);
                (a[0] + dx * t - x).hypot(a[1] + dz * t - z)
            })
            .fold(f32::MAX, f32::min);
        d - edge.abs()
    };

    // The ground: a bed under the river, a bank beside it, a sheer face, and
    // deep water where the curtain comes down.
    let first = h.data.clone();
    h.data.par_iter_mut().enumerate().for_each(|(i, y)| {
        let (x, z) = world(i);
        let [edge, shore, wall] = plan.at(x * m, z * m);
        if edge < 0.0 && shore < 14.0 {
            let deep = LIP_M + (DEEP_M - LIP_M) * smoothstep(4.0, 60.0, -edge);
            if shore < 0.0 {
                let bed =
                    level - deep * smoothstep(0.0, 11.0, -shore) + 0.25 * (shore + 1.0).max(0.0);
                let bed = bed.min((*y).max(level - 5.0));
                let rim = level + 0.35;
                // Where no curtain hangs, the edge is dry rock.
                let dry = if edge > -7.0 {
                    smoothstep(-7.0, -3.5, edge) * smoothstep(0.8, 2.8, aside(x * m, z * m, edge))
                } else {
                    0.0
                };
                *y = bed + (rim - bed).max(0.0) * dry;
            } else {
                *y = y.max(level + 0.25 + (0.3 * shore).min(0.9));
            }
        } else if edge >= 0.0 && wall < 0.0 {
            let into = edge.min(-wall);
            // Further down the gorge the walls keep their loose rock.
            let to = 1.6 * out + 26.0;
            let far = smoothstep(to, to + 40.0, edge);
            if far < 1.0 {
                let face = level - LIP_M - CLIFF * into;
                let pool = foot - 0.6 - 5.0 * smoothstep(to + 14.0, to, edge);
                *y = y.min(face.max(pool) + far * drop);
            }
        }
    });

    // The edge bends a little inside each piece, but its water flies straight
    // on: rock that would stick out through the curtain goes.
    for (a, b, way) in &pieces {
        let c = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let side = (a[0] - b[0]).hypot(a[1] - b[1]) * 0.5 + 3.5;
        let far = side + 1.4 * out + 6.0;
        let cell = |v: f32| (v / m + half).floor().clamp(0.0, (n - 1) as f32) as usize;
        for gz in cell(c[1] - far)..=cell(c[1] + far) {
            for gx in cell(c[0] - far)..=cell(c[0] + far) {
                let i = gz * n + gx;
                let (x, z) = world(i);
                let d = [x * m - c[0], z * m - c[1]];
                let s = d[0] * way[0] + d[1] * way[1];
                let across = d[1] * way[0] - d[0] * way[1];
                if !(0.4..out + 3.0).contains(&s) || across.abs() > side + 0.4 * s {
                    continue;
                }
                if plan.at(x * m, z * m)[0] > 0.4 {
                    let t = s / SPEED;
                    let under = level - LIP_M - CLEAR_M - 4.9 * t * t;
                    h.data[i] = h.data[i].min(under.max(foot - 0.6));
                }
            }
        }
    }

    // The wide river, from the middle of the edge up to the border.
    let mut wet = Vec::new();
    let mut seen = vec![false; n * n];
    let mid = plan.lip[plan.lip.len() / 2];
    let start = sample(
        (mid.0[0] - 12.0 * mid.1[0]) * plan.big,
        (mid.0[1] - 12.0 * mid.1[1]) * plan.big,
    );
    let mut stack = vec![start];
    seen[start] = true;
    while let Some(i) = stack.pop() {
        let (x, z) = world(i);
        let [edge, shore, _] = plan.at(x * m, z * m);
        // A little past the edge: the curtain cuts the sheet on its line.
        let past = if edge > -0.4 && aside(x * m, z * m, edge) > 0.8 {
            -0.4
        } else {
            3.0
        };
        if edge > past || shore > 3.0 || h.data[i] >= level {
            continue;
        }
        wet.push(i);
        let (a, b) = (i % n, i / n);
        if a > 0 && b > 0 && a < n - 1 && b < n - 1 {
            for j in [i - 1, i + 1, i - n, i + n] {
                if !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
    }
    if wet.len() < 400 || water.bodies.len() + 2 >= u16::MAX as usize {
        h.data = first;
        return;
    }
    wet.sort_unstable();
    // The falls of small rivers there go, and so does their water.
    let covered = |x: f32, z: f32| {
        let [edge, shore, wall] = plan.at(x, z);
        (edge <= 2.0 && shore < 2.0) || (edge > 0.0 && edge < out + 6.0 && wall < 0.0)
    };
    // So does a river whose bed is gone, and the part of the river of the
    // gorge that came down to its level only further on.
    let hangs = |i: usize| {
        let (x, z) = world(i);
        let [edge, _, wall] = plan.at(x * m, z * m);
        (0.0..1.6 * out + 40.0).contains(&edge)
            && wall < 0.0
            && (h.data[i] < first[i] - 1.0 || (water.owner[i] == pool && field[i] > foot + 0.15))
    };
    let gone: HashSet<usize> = water
        .river_samples
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let i = **s as usize;
            let (x, z) = world(i);
            covered(x * m, z * m) || hangs(i)
        })
        .map(|(k, _)| k)
        .collect();
    let hung: HashSet<usize> = water
        .river_edge
        .iter()
        .map(|e| e.sample as usize)
        .filter(|i| hangs(*i))
        .collect();
    for k in &gone {
        water.owner[water.river_samples[*k] as usize] = 0;
    }
    drop_river_samples(water, &gone);
    water.river_edge.retain(|e| {
        let i = e.sample as usize;
        let (x, z) = world(i);
        !covered(x * m, z * m) && !hung.contains(&i)
    });
    water.falls.retain(|f| {
        let t = f.top();
        !covered(t[0], t[2])
    });
    for (k, f) in water.falls.iter_mut().enumerate() {
        f.number = k as u32;
    }

    // The colour of the water is that of the pool.
    let below = water.bodies[pool as usize - 1].clone();
    let number = water.bodies.len() as u32;
    let (mut min, mut max, mut deepest) = ((u32::MAX, u32::MAX), (0, 0), (0.0f32, (0, 0)));
    for &i in &wet {
        let (x, z) = ((i % n) as u32, (i / n) as u32);
        min = (min.0.min(x), min.1.min(z));
        max = (max.0.max(x), max.1.max(z));
        if level - h.data[i] > deepest.0 {
            deepest = (level - h.data[i], (x, z));
        }
        water.owner[i] = number as u16 + 1;
    }
    let v = look_values(below.look, start as u32, seed);
    water.bodies.push(WaterBody {
        number,
        kind: WaterKind::Lake,
        level,
        spill: level,
        spill_sample: ((start % n) as u32, (start / n) as u32),
        deepest_sample: deepest.1,
        min,
        max,
        wet_samples: wet.len() as u32,
        area_m2: wet.len() as f32 * m * m,
        max_depth_m: deepest.0,
        fill_part: 1.0,
        deep_colour: below.deep_colour,
        clarity_m: v.clarity_m,
        flow_mps: 1.2,
        ..below.clone()
    });
    // Water under the curtain, up to its shore. A river has its own level at
    // each sample, so beside one this is a pool.
    let more: Vec<usize> = (0..n * n)
        .into_par_iter()
        .filter(|&i| {
            let (x, z) = world(i);
            let [edge, _, wall] = plan.at(x * m, z * m);
            water.owner[i] == 0
                && edge > 0.0
                && edge < 1.6 * out + 30.0
                && wall < 0.0
                && h.data[i] < foot - 0.05
        })
        .collect();
    if below.kind == WaterKind::River && !more.is_empty() {
        pool = water.bodies.len() as u16 + 1;
        let first = more[0];
        let at = ((first % n) as u32, (first / n) as u32);
        water.bodies.push(WaterBody {
            number: pool as u32 - 1,
            kind: WaterKind::Lake,
            level: foot,
            spill: foot,
            spill_sample: at,
            deepest_sample: at,
            min: at,
            max: at,
            wet_samples: 0,
            area_m2: 0.0,
            max_depth_m: 0.0,
            fill_part: 1.0,
            ..below.clone()
        });
    }
    for i in more {
        water.owner[i] = pool;
        let b = &mut water.bodies[pool as usize - 1];
        let at = ((i % n) as u32, (i / n) as u32);
        b.min = (b.min.0.min(at.0), b.min.1.min(at.1));
        b.max = (b.max.0.max(at.0), b.max.1.max(at.1));
        b.wet_samples += 1;
        b.area_m2 += m * m;
        if foot - h.data[i] > b.max_depth_m {
            b.max_depth_m = foot - h.data[i];
            b.deepest_sample = at;
        }
    }

    // The curtain.
    let mut beside = 0.0f32;
    for (k, (a, b, way)) in pieces.iter().copied().enumerate() {
        let wide = (a[0] - b[0]).hypot(a[1] - b[1]);
        // The middle of the arc, not of the chord.
        let c = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let mut path = Vec::new();
        let mut put = |s: f32, y: f32| path.push([c[0] + way[0] * s, y, c[1] + way[1] * s]);
        put(-9.0, level);
        put(-1.6, level);
        put(-0.2, level - 0.08);
        let steps = 14;
        for k in 1..=steps {
            let y = drop * (k as f32 / steps as f32).powi(2);
            put(SPEED * (2.0 * y / 9.8).sqrt(), level - y.max(0.12));
        }
        // They lie over each other a little: one curtain with no gap.
        // The sheet lies on the pool for a way.
        put(out + 3.0, foot);
        put(out + 12.0, foot);
        // Where the edge bends out, the pieces fly apart: each gets wider on
        // its way down.
        let along = [(b[0] - a[0]) / wide, (b[1] - a[1]) / wide];
        let apart = |j: usize, to: f32| {
            pieces.get(j).map_or(0.0, |(_, _, d)| {
                to * ((d[0] - way[0]) * along[0] + (d[1] - way[1]) * along[1])
            })
        };
        let apart = apart(k + 1, 1.0)
            .max(apart(k.wrapping_sub(1), -1.0))
            .max(0.0);
        let widths: Vec<f32> = path
            .iter()
            .map(|p| {
                let s = (p[0] - c[0]) * way[0] + (p[2] - c[1]) * way[1];
                wide + 5.0 + 1.1 * apart * s.max(0.0)
            })
            .collect();
        let own = water.falls.len() as u32;
        let mut f = Waterfall {
            number: own,
            body: number,
            path: path.clone(),
            width_m: wide,
            widths: widths.clone(),
            joins: None,
            height_m: drop,
            length_m: out,
            dir: way,
            flow_mps: 2.0,
            thick: below.viscosity >= THICK_VISCOSITY,
            glow: below.look.glows(),
            colour: below.deep_colour,
            feature: FallFeature::Plain,
            hole: None,
            cells: Vec::new(),
            form: FallForm::Plunge,
            unit_flow: SPEED * SPEED * SPEED / 9.8,
            course: Course::default(),
        };
        let mut course = Course::along(&path, &widths, LIP_M, seed ^ own);
        let last = course.pts.len() - 1;
        let down = |y: f32| course.pts.iter().position(|p| p.water < y).unwrap_or(last);
        let (from, to) = (down(level - 0.05), down(foot + 0.12));
        course.lip = from.saturating_sub(1);
        let turn = (b[0] - a[0]) * -way[1] + (b[1] - a[1]) * way[0];
        course.beside_m = (beside + 0.5 * wide) * turn.signum();
        beside += wide;
        course.foot = to.max(from + 1).min(last);
        for p in &mut course.pts {
            p.bed = h.sample_world(p.x, p.z).min(p.water - 0.3);
        }
        set_path(&mut f, course);
        water.falls.push(f);
    }
}

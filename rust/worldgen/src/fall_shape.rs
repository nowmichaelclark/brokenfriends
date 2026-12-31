//! The width of each waterfall (2026-12-19, Mikey: "falls that can be
//! extremely wide like Niagara falls and extremely skinny like a small
//! creek ... and everywhere in between, falls that start big and get
//! small or the other way around").
//!
//! A fall can only be as wide as its channel, so the width is chosen
//! before the riverbeds are cut (`highlands.rs`). This module finds the
//! steep reaches of the wet rivers on the coarse drainage grid (the
//! places where `rivers.rs` will find fall steps) and gives each reach a
//! seeded width class and a seeded shape:
//!
//! - **Width class** (weights in `FallShapeParams::class_weights`):
//!   creek 1 to 2.5 m, stream 2.5 to 9 m, river 9 to 22 m, broad 22 to
//!   55 m and great 55 to 160 m. A great or broad class is likelier when
//!   a lake or a pond is just above the lip (a wide lake spills over a
//!   wide edge) and when much water comes down the river.
//! - **Shape**: even, widening (the foot is 1.4 to 2.4 times as wide as
//!   the lip) or narrowing (0.4 to 0.75 times).
//! - **Limits**: a width must fit the ground. Across the channel, the
//!   ground may be at most `wall_m + wall_part * width` higher than the
//!   river (a gorge wall that the bed cuts), and at most
//!   `spill_m + spill_part * width` lower (else the water runs off the
//!   side). A width that does not fit is cut by steps until it fits.
//! - **Ramps**: above a wide lip the river widens over about 1.2 widths
//!   (or until a lake), and below the foot it narrows over about 1.5
//!   widths (or until a lake), so the water comes from and goes into
//!   wide water and not into a slot.
//! - **Cliffs**: a fall's bed drops in the first part of its reach (a
//!   seeded part, `steep_part`: a wide fall drops over a cliff, a narrow
//!   one is more often a long cascade), and the rest of the reach is a
//!   flat pool and apron below the cliff. A wide channel may also fill
//!   small hollows (`fill_m`), so its lip is a straight edge, not a row
//!   of pits.
//!
//! `fall_site.rs` then gives each fall its own ground from these widths:
//! its edge, its steps and its pools (2026-12-21).
//!
//! Each zone also gets at least one great fall and one creek fall when
//! it has a reach that fits them. The same seed always gives the same
//! widths.

use crate::fall_site::Want;
use crate::heightmap::HeightMap;
use crate::water::rand;

/// The settings of the fall widths. Lengths are in metres.
#[derive(Clone, Debug, PartialEq)]
pub struct FallShapeParams {
    /// A reach of river cells at least this steep (rise divided by run)
    /// is part of a fall (as `WaterParams::fall_join_slope`).
    pub steep_slope: f32,
    /// A steep reach that drops less than this is a rapid, not a fall.
    pub min_drop_m: f32,
    /// A fall is at most this many times as wide as it is high (a creek
    /// or stream fall may be wider than that).
    pub width_per_drop: f32,
    /// A fall is at least this part of its river's natural width.
    pub narrow_part: f32,
    /// Above a wide lip, the curved-lip pass eases the ground to the lip
    /// over this distance upstream.
    pub lip_ease_m: f32,
    /// The width ranges of the classes: creek, stream, river, broad,
    /// great.
    pub class_widths: [(f32, f32); 5],
    /// The seeded weights of the classes, in the same order.
    pub class_weights: [f32; 5],
    /// The weights of the shapes: even, widening, narrowing.
    pub shape_weights: [f32; 3],
    /// A lake or pond within this many metres above the lip makes the
    /// broad and great classes this many times likelier.
    pub lake_reach_m: f32,
    pub lake_boost: f32,
    /// The ground across the channel may be this much higher than the
    /// river: `wall_m + wall_part * width`.
    pub wall_m: f32,
    pub wall_part: f32,
    /// The ground across the channel may be this much lower than the
    /// river: `spill_m + spill_part * width`.
    pub spill_m: f32,
    pub spill_part: f32,
    /// The ramp above the lip is this many widths long, at most
    /// `ramp_max_m`.
    pub ramp_up_widths: f32,
    /// The ramp below the foot is this many widths long.
    pub ramp_down_widths: f32,
    pub ramp_max_m: f32,
    /// The part of the reach in which the bed drops (the cliff), for a
    /// narrow fall and for a wide fall (broad or great): seeded from the
    /// first to the second number. 1 is a steady cascade.
    pub steep_part_narrow: (f32, f32),
    pub steep_part_wide: (f32, f32),
    /// The cliff of a wide fall is at least this steep (height over run),
    /// so the sheet falls free of the rock.
    pub steep_slope_wide: f32,
    /// How steep the faces of a fall are (height over run): so steep that
    /// the water leaves the rock, but a height map can still show them.
    /// The steps of a cascade are gentler.
    pub face_slope: f32,
    pub face_slope_cascade: f32,
    /// The height of the steps of a tiered fall: its rock layers (seeded
    /// from the first to the second number).
    pub strata_m: (f32, f32),
    /// The deepest cut of a fall into its slope, plus an eighth of its
    /// width.
    pub cut_max_m: f32,
    /// The deepest cut of a great step: a high free fall in an alcove of
    /// the slope. And the chance of one for a step of layered rock.
    pub great_cut_m: f32,
    pub great_step_chance: f32,
    /// The chance that the water runs down the open slope between two
    /// steps of layered rock.
    pub chute_chance: f32,
    /// Between two steps of a steep fall the water slides on down the rock:
    /// the slope of that rock, as a part of the slope there (0: level treads).
    pub slant_part: f32,
    /// How much each leap of a fall changes its width: the water is gathered at
    /// a brink and fans out over the rock under it. 0 keeps one width.
    pub leap_width: f32,
    /// The side walls of the cut: their slope (seeded).
    pub wall_slope: (f32, f32),
    /// The depth of a plunge pool, as a part of what the jet can dig in
    /// loose rock (Veronese), and its limit.
    pub scour_part: f32,
    pub scour_max_m: f32,
    /// A pool is at most this much wider than its fall, on each side.
    pub pool_side_max_m: f32,
    /// A channel wider than its river may raise the ground this much for
    /// each metre of extra width, up to `fill_max_m`, to fill hollows.
    pub fill_per_m: f32,
    pub fill_max_m: f32,
    /// No broad or great fall within this many metres of the border.
    pub border_m: f32,
    /// The zone's guaranteed great fall may break the wall and spill
    /// limits by this factor.
    pub guarantee_loose: f32,
    /// The horseshoe of a wide fall's lip: the sides of the cliff drop
    /// up to this part of the width later than the middle (seeded).
    pub lip_curve_part: f32,
    /// The zone's great fall is chosen for its height first: it must
    /// drop at least this much where a reach allows it.
    pub great_tall_m: f32,
    /// The zone's tall broad fall drops at least this much.
    pub tall_broad_m: f32,
}

impl Default for FallShapeParams {
    fn default() -> Self {
        Self {
            steep_slope: 0.45,
            min_drop_m: 2.5,
            width_per_drop: 12.0,
            narrow_part: 0.35,
            lip_ease_m: 60.0,
            class_widths: [
                (1.0, 2.5),
                (2.5, 9.0),
                (9.0, 22.0),
                (22.0, 55.0),
                (55.0, 160.0),
            ],
            class_weights: [2.0, 2.5, 2.0, 1.0, 0.35],
            shape_weights: [0.5, 0.25, 0.25],
            lake_reach_m: 30.0,
            lake_boost: 3.0,
            wall_m: 4.0,
            wall_part: 0.25,
            spill_m: 1.5,
            spill_part: 0.06,
            ramp_up_widths: 1.2,
            ramp_down_widths: 1.5,
            ramp_max_m: 160.0,
            steep_part_narrow: (0.5, 1.0),
            steep_part_wide: (0.3, 0.55),
            steep_slope_wide: 3.0,
            face_slope: 5.0,
            face_slope_cascade: 1.7,
            strata_m: (4.0, 15.0),
            cut_max_m: 11.0,
            great_cut_m: 34.0,
            great_step_chance: 0.3,
            chute_chance: 0.4,
            slant_part: 0.0,
            leap_width: 0.0,
            wall_slope: (1.3, 3.0),
            scour_part: 0.6,
            scour_max_m: 4.5,
            pool_side_max_m: 8.0,
            fill_per_m: 0.08,
            fill_max_m: 4.0,
            border_m: 200.0,
            guarantee_loose: 1.8,
            lip_curve_part: 0.15,
            great_tall_m: 30.0,
            tall_broad_m: 40.0,
        }
    }
}

/// The class names, for the log and the tests.
pub const CLASS_NAMES: [&str; 5] = ["creek", "stream", "river", "broad", "great"];

/// The name of the class of a fall of this width.
pub fn class_name(width_m: f32, p: &FallShapeParams) -> &'static str {
    let k = p
        .class_widths
        .iter()
        .rposition(|&(lo, _)| width_m >= lo)
        .unwrap_or(0);
    CLASS_NAMES[k]
}

/// The input: the coarse drainage grid of `highlands::generate`.
pub(crate) struct ShapeInput<'a> {
    pub csize: usize,
    pub step: usize,
    pub cell_m: f32,
    pub receiver: &'a [u32],
    pub order: &'a [u32],
    /// The routing surface of each coarse cell (the river level before
    /// the beds are cut, near enough).
    pub surface: &'a [f32],
    /// The natural width of each coarse cell (0: no riverbed).
    pub natural: &'a [f32],
    /// `true` for a cell with wet river water (enough area).
    pub wet: &'a [bool],
    /// `true` for a cell of a lake or pond.
    pub still: &'a [bool],
    /// The ground of the full grid before the beds are cut.
    pub heights: &'a HeightMap,
}

/// The output: the width of each coarse cell, how far its bed stamp may
/// raise the ground, and the reaches with the part of each in which the
/// bed drops (`highlands.rs` shapes the bed with it).
pub(crate) struct Shaped {
    pub width: Vec<f32>,
    pub fill: Vec<f32>,
    pub reaches: Vec<(Vec<u32>, f32)>,
    /// The width that each fall wants: its site makes it (`fall_site.rs`).
    pub wants: Vec<Want>,
    /// The ground before the riverbeds: a site takes the old bed of its
    /// fall out again before it shapes its own.
    pub ground: Vec<f32>,
    /// The natural width of the river at each coarse cell, the cells in a
    /// row and the samples between two cells.
    pub natural: Vec<f32>,
    pub cells: (usize, usize),
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Picks an index from seeded weights.
fn pick(weights: &[f32], r: f32) -> usize {
    let total: f32 = weights.iter().sum();
    let mut left = r * total;
    for (k, &w) in weights.iter().enumerate() {
        if left < w {
            return k;
        }
        left -= w;
    }
    weights.len() - 1
}

pub(crate) fn shape_falls(inp: &ShapeInput, seed: u32, p: &FallShapeParams) -> Shaped {
    let cs = inp.csize;
    let n = cs * cs;
    let mut width: Vec<f32> = inp.natural.to_vec();
    let mut reaches_out: Vec<(Vec<u32>, f32)> = Vec::new();
    let mut wants: Vec<Want> = Vec::new();
    let rec = |i: usize| inp.receiver[i] as usize;
    let dist = |a: usize, b: usize| {
        if a % cs != b % cs && a / cs != b / cs {
            inp.cell_m * std::f32::consts::SQRT_2
        } else {
            inp.cell_m
        }
    };
    let river = |i: usize| inp.wet[i] && inp.natural[i] > 0.0;
    // The main upstream cell of each cell: the wet one with the largest
    // natural width (most water), then the lowest index.
    let mut up_main = vec![u32::MAX; n];
    for i in (0..n).filter(|&i| river(i)) {
        let r = rec(i);
        if r == i || !river(r) {
            continue;
        }
        let best = up_main[r];
        if best == u32::MAX
            || inp.natural[i] > inp.natural[best as usize]
            || (inp.natural[i] == inp.natural[best as usize] && (i as u32) < best)
        {
            up_main[r] = i as u32;
        }
    }
    let steep = |i: usize| {
        let r = rec(i);
        r != i && river(r) && (inp.surface[i] - inp.surface[r]) / dist(i, r) >= p.steep_slope
    };
    // The steep reaches: start at a steep cell whose upstream cells are
    // not steep. Go from the highest cell down.
    let mut in_reach = vec![false; n];
    let mut reaches: Vec<Vec<u32>> = Vec::new();
    for &i in inp.order {
        let i = i as usize;
        if !river(i) || !steep(i) || in_reach[i] {
            continue;
        }
        let mut cells = vec![i as u32];
        in_reach[i] = true;
        let mut at = rec(i);
        while steep(at) && !in_reach[at] && cells.len() < 200 {
            cells.push(at as u32);
            in_reach[at] = true;
            at = rec(at);
        }
        // The foot: the cell below the last steep step.
        if river(at) {
            cells.push(at as u32);
        }
        let drop = inp.surface[cells[0] as usize] - inp.surface[*cells.last().unwrap() as usize];
        if drop >= p.min_drop_m && cells.len() >= 2 {
            reaches.push(cells);
        }
    }

    // The world position of a coarse cell, and the ground across the
    // channel there.
    let size = inp.heights.size;
    let spacing = inp.heights.spacing;
    let half = size as f32 * 0.5;
    let world = |c: usize| {
        let x = ((c % cs) * inp.step).min(size - 1) as f32;
        let z = ((c / cs) * inp.step).min(size - 1) as f32;
        ((x - half) * spacing, (z - half) * spacing)
    };
    // The direction of the flow at a cell (unit, world).
    let flow_dir = |c: usize| {
        let r = rec(c);
        let (a, b) = (world(c), world(r));
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dz * dz).sqrt();
        if l > 1e-3 {
            (dx / l, dz / l)
        } else {
            (1.0, 0.0)
        }
    };
    // `true` if a channel of width `w` fits the ground at cell `c`.
    // `loose` takes the limits `guarantee_loose` times higher: the
    // zone's one great fall may cut a deeper gorge.
    let fits_with = |c: usize, w: f32, loose: f32| {
        let (x, z) = world(c);
        let (fx, fz) = flow_dir(c);
        let (sx, sz) = (-fz, fx);
        let level = inp.surface[c];
        let high = (p.wall_m + p.wall_part * w) * loose;
        let low = (p.spill_m + p.spill_part * w) * loose;
        let half_w = w * 0.5;
        for k in 1..=4 {
            let o = half_w * k as f32 / 4.0;
            for sign in [-1.0f32, 1.0] {
                let g = inp
                    .heights
                    .sample_world(x + sx * o * sign, z + sz * o * sign);
                if g > level + high || g < level - low {
                    return false;
                }
            }
        }
        true
    };
    let fits = |c: usize, w: f32| fits_with(c, w, 1.0);
    // A lake or pond near the lip: look up the main stem.
    let lake_above = |c: usize| {
        let mut at = c;
        let mut run = 0.0;
        loop {
            // Any upstream neighbour cell that is still water.
            let (cx, cz) = ((at % cs) as isize, (at / cs) as isize);
            for dz in -1..=1isize {
                for dx in -1..=1isize {
                    let (nx, nz) = (cx + dx, cz + dz);
                    if nx < 0 || nz < 0 || nx >= cs as isize || nz >= cs as isize {
                        continue;
                    }
                    let k = nz as usize * cs + nx as usize;
                    if inp.still[k] && rec(k) == at {
                        return true;
                    }
                }
            }
            let u = up_main[at];
            if u == u32::MAX || run > p.lake_reach_m {
                return false;
            }
            run += dist(u as usize, at);
            at = u as usize;
        }
    };

    struct Plan {
        cells: Vec<u32>,
        class: usize,
        top: f32,
        bottom: f32,
        drop: f32,
        /// The largest width class that fits (for the zone guarantee).
        fit_great: f32,
        /// The largest broad width that fits, with the loose limits.
        fit_broad: f32,
    }
    // The largest width with this lip-to-foot ratio that fits every cell
    // of the reach, from `want` down by steps.
    let best_fit_with = |cells: &[u32], want: f32, ratio: f32, loose: f32| -> f32 {
        let mut w = want;
        let floor = p.class_widths[0].0;
        loop {
            let ok = cells.iter().enumerate().all(|(k, &c)| {
                let t = k as f32 / (cells.len() - 1).max(1) as f32;
                let here = w * (1.0 + (ratio - 1.0) * smooth(t));
                fits_with(c as usize, here.max(floor), loose)
            });
            if ok || w <= floor {
                return w.max(floor);
            }
            w *= 0.8;
        }
    };
    let best_fit = |cells: &[u32], want: f32, ratio: f32| best_fit_with(cells, want, ratio, 1.0);
    let mut plans: Vec<Plan> = Vec::new();
    for cells in reaches {
        let lip = cells[0] as usize;
        let key = lip as u32;
        // The drop that shows: to the first lake or pond cell of the
        // reach, as its water covers the rest (2026-12-20: seed 42's
        // great fall dropped 48 m into a lake that left 4 m of it).
        let foot = cells
            .iter()
            .find(|&&c| inp.still[c as usize])
            .unwrap_or(cells.last().unwrap());
        let drop = inp.surface[lip] - inp.surface[*foot as usize];
        let natural = inp.natural[lip];
        let lake = lake_above(lip);
        let mut weights = p.class_weights;
        // No wide fall near the border of the zone: its river and its
        // pool would run off the map.
        let (lx, lz) = world(lip);
        let edge = size as f32 * 0.5 * spacing - lx.abs().max(lz.abs());
        if edge < p.border_m {
            weights[3] = 0.0;
            weights[4] = 0.0;
        }
        for (k, w) in weights.iter_mut().enumerate() {
            let (lo, _) = p.class_widths[k];
            // Much wider than the river: less likely, unless a lake
            // feeds it.
            if lo > natural * 3.0 {
                *w *= if lake { p.lake_boost } else { 0.5 };
            }
            if k >= 3 && lake {
                *w *= p.lake_boost;
            }
        }
        let class = pick(&weights, rand(key, seed, 60));
        let (lo, hi) = p.class_widths[class];
        // A fall is at most `width_per_drop` times as wide as it is high
        // (2026-12-20: a 147 m wide fall 4 m high read as a pier, and a
        // row of them as a fence along a lake shore).
        let cap = (drop * p.width_per_drop).max(p.class_widths[1].1);
        // And never much narrower than its river: a 2 m creek fall on a
        // 6 m river met the river below it as a box (2026-12-20).
        let want = (lo + (hi - lo) * rand(key, seed, 61))
            .min(cap)
            .max(natural * p.narrow_part);
        let shape = pick(&p.shape_weights, rand(key, seed, 62));
        let ratio = match shape {
            1 => 1.4 + 1.0 * rand(key, seed, 63),
            2 => 0.4 + 0.35 * rand(key, seed, 63),
            _ => 1.0,
        };
        let top = best_fit(&cells, want, ratio);
        let fit_great = if edge < p.border_m {
            0.0
        } else {
            best_fit_with(&cells, p.class_widths[4].1, 1.0, p.guarantee_loose).min(cap)
        };
        if std::env::var("BF_FALL_DEBUG").is_ok() {
            let (x, z) = world(lip);
            eprintln!("reach at ({x:.0},{z:.0}) cells {} drop {drop:.1} nat {natural:.1} lake {lake} class {class} want {want:.1} top {top:.1} fit_great {fit_great:.1}", cells.len());
        }
        let fit_broad = if edge < p.border_m {
            0.0
        } else {
            best_fit_with(&cells, p.class_widths[3].1, 1.0, p.guarantee_loose).min(cap)
        };
        plans.push(Plan {
            class,
            top,
            bottom: (top * ratio).max(p.class_widths[0].0),
            drop,
            cells,
            fit_great,
            fit_broad,
        });
    }
    // The zone has a great fall and a creek fall if a reach fits them.
    // The great fall is a tall one where a reach allows it (2026-12-20,
    // Mikey: "we need tall wide falls too"), even if a low great fall is
    // there already.
    let tall_great = |pl: &Plan| pl.top >= p.class_widths[4].0 && pl.drop >= p.great_tall_m;
    if !plans.iter().any(tall_great) {
        let fits_great = |pl: &&Plan| pl.fit_great >= p.class_widths[4].0;
        let tall = plans
            .iter()
            .filter(fits_great)
            .any(|pl| pl.drop >= p.great_tall_m);
        let any_great = plans.iter().any(|pl| pl.top >= p.class_widths[4].0);
        let best = plans
            .iter()
            .enumerate()
            .filter(|(_, pl)| {
                pl.fit_great >= p.class_widths[4].0
                    && if tall {
                        pl.drop >= p.great_tall_m
                    } else {
                        !any_great && pl.drop >= 4.0
                    }
            })
            .max_by(|(_, a), (_, b)| {
                (a.fit_great * a.drop)
                    .total_cmp(&(b.fit_great * b.drop))
                    .then(b.cells[0].cmp(&a.cells[0]))
            })
            .map(|(i, _)| i);
        if let Some(i) = best {
            let pl = &mut plans[i];
            let r = rand(pl.cells[0], seed, 64);
            let want = p.class_widths[4].0 + (pl.fit_great - p.class_widths[4].0) * (0.5 + 0.5 * r);
            pl.class = 4;
            pl.top = best_fit_with(&pl.cells, want, 1.0, p.guarantee_loose);
            pl.bottom = pl.top;
        }
    }
    // And a tall broad fall: 40 m high or more and 30 m wide or more,
    // where a reach fits one.
    let broad = p.class_widths[3].0;
    if !plans
        .iter()
        .any(|pl| pl.top >= broad && pl.drop >= p.tall_broad_m)
    {
        let best = plans
            .iter()
            .enumerate()
            .filter(|(_, pl)| pl.drop >= p.tall_broad_m && pl.fit_broad >= 30.0)
            .max_by(|(_, a), (_, b)| {
                (a.fit_broad * a.drop)
                    .total_cmp(&(b.fit_broad * b.drop))
                    .then(b.cells[0].cmp(&a.cells[0]))
            })
            .map(|(i, _)| i);
        if let Some(i) = best {
            let pl = &mut plans[i];
            pl.class = 3;
            pl.top = pl.fit_broad.min(p.class_widths[3].1);
            pl.bottom = pl.top;
        }
    }
    if plans.len() >= 3 && !plans.iter().any(|pl| pl.top <= p.class_widths[0].1) {
        // The reach with the least water of those that drop 6 m or more.
        if let Some(pl) = plans
            .iter_mut()
            .filter(|pl| pl.class != 4 && pl.drop >= 6.0)
            .min_by(|a, b| {
                inp.natural[a.cells[0] as usize]
                    .total_cmp(&inp.natural[b.cells[0] as usize])
                    .then(a.cells[0].cmp(&b.cells[0]))
            })
        {
            pl.class = 0;
            pl.top = (p.class_widths[0].0 + (p.class_widths[0].1 - p.class_widths[0].0) * 0.5)
                .max(inp.natural[pl.cells[0] as usize] * p.narrow_part);
            pl.bottom = pl.top;
        }
    }

    // Write the widths: the reach, then the ramps above and below. A
    // cell keeps the largest width that a fall gives it, so a ramp never
    // narrows another fall; a narrow fall narrows its own reach.
    let mut set = vec![false; n];
    // Narrow falls first, so a wide fall that shares a cell wins.
    plans.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.cells[0].cmp(&b.cells[0])));
    for pl in &plans {
        let m = pl.cells.len();
        for (k, &c) in pl.cells.iter().enumerate() {
            let t = k as f32 / (m - 1).max(1) as f32;
            let w = pl.top + (pl.bottom - pl.top) * smooth(t);
            let c = c as usize;
            width[c] = if set[c] { width[c].max(w) } else { w };
            set[c] = true;
        }
        // The ramp above the lip.
        let lip = pl.cells[0] as usize;
        let ramp = (pl.top * p.ramp_up_widths).min(p.ramp_max_m);
        if pl.top > inp.natural[lip] {
            let mut at = up_main[lip];
            let mut run = 0.0;
            while at != u32::MAX && run < ramp {
                let c = at as usize;
                run += dist(c, rec(c));
                let w0 = inp.natural[c];
                let mut w = w0 + (pl.top - w0) * (1.0 - smooth(run / ramp));
                while w > w0 && !fits(c, w) {
                    w = (w * 0.8).max(w0);
                }
                if w > width[c] {
                    width[c] = w;
                }
                at = up_main[c];
            }
        }
        // The ramp below the foot.
        let foot = *pl.cells.last().unwrap() as usize;
        let ramp = (pl.bottom * p.ramp_down_widths).min(p.ramp_max_m);
        let mut at = rec(foot);
        let mut run = dist(foot, at);
        while river(at) && at != rec(at) && run < ramp && !set[at] {
            let w0 = inp.natural[at];
            let mut w = w0 + (pl.bottom - w0) * (1.0 - smooth(run / ramp));
            while w > w0 && !fits(at, w) {
                w = (w * 0.8).max(w0);
            }
            if w > width[at] {
                width[at] = w;
            }
            let next = rec(at);
            run += dist(at, next);
            at = next;
        }
        // The cliff: the part of the reach in which the bed drops.
        let key = pl.cells[0];
        let (lo, hi) = if pl.top >= p.class_widths[3].0 {
            p.steep_part_wide
        } else {
            p.steep_part_narrow
        };
        let part = lo + (hi - lo) * rand(key, seed, 65);
        let sample = |c: u32| {
            let c = c as usize;
            (
                ((c % cs) * inp.step).min(size - 1) as u32,
                ((c / cs) * inp.step).min(size - 1) as u32,
            )
        };
        wants.push(Want {
            top: pl.top,
            bottom: pl.bottom,
            reach: pl.cells.iter().map(|&c| sample(c)).collect(),
        });
        reaches_out.push((pl.cells.clone(), part));
    }
    reaches_out.sort_by_key(|r| r.0[0]);
    let fill: Vec<f32> = (0..n)
        .map(|i| ((width[i] - inp.natural[i]) * p.fill_per_m).clamp(0.0, p.fill_max_m))
        .collect();
    Shaped {
        width,
        fill,
        reaches: reaches_out,
        wants,
        ground: inp.heights.data.clone(),
        natural: inp.natural.to_vec(),
        cells: (cs, inp.step),
    }
}

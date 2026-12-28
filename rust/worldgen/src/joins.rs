//! The world joins (2026-12-20, Mikey: "let's start bringing lakes,
//! ponds, rivers, waterfalls, caves, caverns, mountains, hills, etc all
//! together now").
//!
//! The rivers, the lakes and the falls come from the drainage of the
//! hills (`highlands.rs`). The caves come after them and read them
//! (`caves/build.rs`): a hillside mouth prefers a place with a river
//! below it, and a sinkhole a place with a river above it. This module
//! then joins the cave water to the rivers:
//! - a **spring stream** runs from the floor of a hillside mouth down
//!   the slope into the nearest river below it, so the river comes out
//!   of the cave;
//! - a **sink stream** leaves a river above a sinkhole (or a drop hole),
//!   runs down to the rim and pours into the shaft.
//!
//! A stream is a [`Waterfall`] with the feature `Spring` or `Sink`. The
//! game draws it with the fall sheet, which lies on the ground and falls
//! free where the ground drops away. Each choice has a chance or a limit
//! in [`CaveParams`]. The same zone and caves always give the same
//! streams.

use crate::caves::{CaveParams, Caves, HookKind, WaterHook};
use crate::detmath::sin_cos;
use crate::fall_site::{Course, FallForm};
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::noise::{gradient_noise, hash01};
use crate::rivers::RiverCell;
use crate::water::{Water, WaterKind};
use crate::waterfalls::{FallFeature, Waterfall, THICK_VISCOSITY};

/// The length of one step of a stream path, in metres.
const STEP_M: f32 = 3.0;

/// The ground on a sink path may be this much higher than the water.
/// The joins cut a channel there (`cut_channel`): the sink leaves its
/// river through a notch in the bank.
const SINK_RISE_MAX_M: f32 = 4.0;

/// Near the rim of a sink hole the ground may be this much higher than
/// the water (no channel is cut there).
const RIM_RISE_MAX_M: f32 = 0.4;

/// The ground on a spring path may be this much higher than the water: a
/// bump on the slope, which the channel cuts.
const SPRING_RISE_MAX_M: f32 = 1.6;

/// A channel is this deep under the water of its stream. The joins cut
/// it along the whole stream, so the water lies in a bed with banks.
const CUT_DEPTH_M: f32 = 0.6;

/// The soft bank of a channel, past the half width of the stream.
const CUT_BANK_M: f32 = 4.0;

/// A bank is cut less where the ground is steeper than this slope (rise
/// over run)...
const BANK_SOFT_SLOPE: f32 = 0.4;

/// ... by `1 / (1 + BANK_SOFT * (slope - BANK_SOFT_SLOPE))`.
const BANK_SOFT: f32 = 3.0;

/// A channel cuts at most this deep into the ground.
const CUT_MAX_M: f32 = 2.0;

/// The sand of a stream bed reaches this far past the edge of the water,
/// in metres.
const BED_EDGE_M: f32 = 1.5;

/// The sand of a stream bed only lies where the ground ends at most this
/// far over the water.
const BED_RISE_M: f32 = 0.4;

/// No channel is cut this near a mouth (past its radius): the cave rim
/// meets the ground there.
const CUT_CLEAR_M: f32 = 4.0;

/// The floor of a channel keeps this much rock over a cave. A stream
/// whose channel would come nearer is not made.
const CUT_ROOF_M: f32 = 4.0;

/// The ground near `clear` (x, z, radius) is not cut.
fn in_clear(x: f32, z: f32, clear: [f32; 3]) -> bool {
    let keep = clear[2] + CUT_CLEAR_M;
    (x - clear[0]).powi(2) + (z - clear[1]).powi(2) < keep * keep
}

/// `true` if the channel of a stream keeps `CUT_ROOF_M` of rock over the
/// caves at each point of its path where the ground is cut.
fn roof_holds(caves: &Caves, h: &HeightMap, path: &[[f32; 3]], clear: [f32; 3]) -> bool {
    path.iter().all(|q| {
        let floor = q[1] - CUT_DEPTH_M;
        in_clear(q[0], q[2], clear)
            || h.sample_world(q[0], q[2]) <= floor
            || caves.cave_value([q[0], floor, q[2]]) >= CUT_ROOF_M
    })
}

/// The pulls toward the target that a stream walk tries, in order.
const PULLS: [f32; 3] = [0.35, 0.65, 0.9];

/// A stream path may be this many times longer than the straight line.
const DETOUR_MAX: f32 = 2.2;

/// A river cell with more foam than this is in a rapid or a fall: no
/// stream starts or ends there.
const FOAM_MAX: f32 = 0.5;

/// What the joins made in a zone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JoinReport {
    /// The spring streams (cave mouth to water).
    pub springs: u32,
    /// The sink streams (river to sinkhole).
    pub sinks: u32,
    /// The hillside mouths with a river below them in reach.
    pub spring_places: u32,
    /// The sinkholes with a river above them in reach.
    pub sink_places: u32,
    /// The seeps and the high springs (streams from open ground).
    pub seeps: u32,
    /// The streams that end in another stream.
    pub tributaries: u32,
    /// The deepest channel cut for a stream, in metres.
    pub deepest_cut_m: f32,
    /// How wet the world is (0 to 1, [`WorldWater`]).
    pub wetness: f32,
}

/// The nearest river cell to (x, z) in `reach` m for which `ok` holds.
/// `ok` gets the cell and its offset from (x, z). Gives the distance and
/// the index in `Water::river_cells`.
pub(crate) fn river_near(
    water: &Water,
    x: f32,
    z: f32,
    reach: f32,
    ok: impl Fn(&RiverCell, f32, f32) -> bool,
) -> Option<(f32, usize)> {
    let mut best: Option<(f32, usize)> = None;
    for (i, c) in water.river_cells.iter().enumerate() {
        let [cx, cz] = c.at;
        let (dx, dz) = (cx - x, cz - z);
        if dx.abs() > reach || dz.abs() > reach {
            continue;
        }
        let d = (dx * dx + dz * dz).sqrt();
        if d <= reach && best.is_none_or(|b| d < b.0) && ok(c, dx, dz) {
            best = Some((d, i));
        }
    }
    best
}

/// `true` if a river cell is calm water of a river (not a rapid or a
/// fall), so a stream can join it.
fn calm(water: &Water, c: &RiverCell) -> bool {
    // The thin start and end of a river have no wet sample.
    c.foam <= FOAM_MAX
        && water
            .body_at(c.at[0], c.at[1])
            .is_some_and(|b| b.kind == WaterKind::River)
}

/// The downhill direction at a point (unit), or (0, 0) on flat ground.
fn downhill(h: &HeightMap, x: f32, z: f32) -> [f32; 2] {
    let d = 2.0 * h.spacing;
    let gx = (h.sample_world(x + d, z) - h.sample_world(x - d, z)) / (2.0 * d);
    let gz = (h.sample_world(x, z + d) - h.sample_world(x, z - d)) / (2.0 * d);
    let s = (gx * gx + gz * gz).sqrt();
    if s > 1e-5 {
        [-gx / s, -gz / s]
    } else {
        [0.0, 0.0]
    }
}

/// Walks from `from` toward `to` (x, z), partly down the slope, until it
/// is `stop_m` from `to`. The level of each point is the ground there,
/// but never higher than the point before it, so the water never runs
/// up. Gives `None` if the walk gets too long, or if the ground rises
/// more than `rise_max` over the water on the way (a bank or a bump
/// buries the stream: a sink sheet that crossed a bank stood up out of
/// the ground, 2026-12-20). The first `free_m` are not tested. Near
/// `rim` (x, z, radius: a sink hole) no channel is cut, so there the
/// ground may rise only `RIM_RISE_MAX_M`: the water must reach the rim.
#[allow(clippy::too_many_arguments)]
fn descend(
    h: &HeightMap,
    from: [f32; 3],
    to: [f32; 2],
    stop_m: f32,
    rise_max: f32,
    free_m: f32,
    rim: Option<[f32; 3]>,
    accept: &dyn Fn(&[[f32; 3]]) -> bool,
) -> Option<Vec<[f32; 3]>> {
    // The most downhill walk that arrives and that `accept` takes: it
    // follows the gullies. A stronger pull to the target goes straighter.
    PULLS.iter().find_map(|&pull| {
        walk(h, from, to, stop_m, rise_max, free_m, rim, pull).filter(|path| accept(path))
    })
}

/// One walk of [`descend`] with a fixed `pull` toward the target.
#[allow(clippy::too_many_arguments)]
fn walk(
    h: &HeightMap,
    from: [f32; 3],
    to: [f32; 2],
    stop_m: f32,
    rise_max: f32,
    free_m: f32,
    rim: Option<[f32; 3]>,
    pull: f32,
) -> Option<Vec<[f32; 3]>> {
    let straight = ((to[0] - from[0]).powi(2) + (to[1] - from[2]).powi(2)).sqrt();
    let max_len = (straight * DETOUR_MAX).max(STEP_M * 2.0);
    let mut pts = vec![from];
    let (mut x, mut z, mut y) = (from[0], from[2], from[1]);
    let mut len = 0.0;
    loop {
        let (tx, tz) = (to[0] - x, to[1] - z);
        let d = (tx * tx + tz * tz).sqrt();
        if d <= stop_m {
            return Some(pts);
        }
        if len > max_len {
            return None;
        }
        let toward = [tx / d, tz / d];
        let down = downhill(h, x, z);
        // `pull` toward the target, the rest down the slope.
        let (mut vx, mut vz) = (
            toward[0] * pull + down[0] * (1.0 - pull),
            toward[1] * pull + down[1] * (1.0 - pull),
        );
        let vl = (vx * vx + vz * vz).sqrt();
        if vl < 1e-3 || (vx * toward[0] + vz * toward[1]) / vl < 0.2 {
            (vx, vz) = (toward[0], toward[1]);
        } else {
            (vx, vz) = (vx / vl, vz / vl);
        }
        let step = STEP_M.min(d - stop_m).max(0.5);
        x += vx * step;
        z += vz * step;
        len += step;
        let g = h.sample_world(x, z);
        // In the first `free_m` the stream is still in the hole of the
        // mouth: the height map there is the hill over the tunnel.
        let limit = match rim {
            Some(c) if in_clear(x, z, c) => RIM_RISE_MAX_M,
            _ => rise_max,
        };
        if len > free_m && g > y + limit {
            return None;
        }
        y = y.min(g);
        pts.push([x, y, z]);
    }
}

/// The horizontal length of a path.
fn path_length(path: &[[f32; 3]]) -> f32 {
    path.windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]))
        .sum()
}

/// Makes a stream from a path. `body` is the river that it joins, for
/// the look of the water.
fn stream(
    water: &Water,
    path: Vec<[f32; 3]>,
    width: f32,
    body: u32,
    feature: FallFeature,
    hole: Option<[f32; 3]>,
) -> Option<Waterfall> {
    if path.len() < 2 {
        return None;
    }
    let top = path[0];
    let bottom = path[path.len() - 1];
    let height = top[1] - bottom[1];
    if height < 0.5 {
        return None;
    }
    let (dx, dz) = (bottom[0] - top[0], bottom[2] - top[2]);
    let dl = (dx * dx + dz * dz).sqrt().max(1e-3);
    let b = &water.bodies[body as usize];
    // The stream is a little narrower where it leaves the cave and gets
    // its full width as it spreads down the slope.
    let n = path.len();
    let widths = (0..n)
        .map(|k| width * (0.75 + 0.25 * k as f32 / (n - 1) as f32))
        .collect();
    Some(Waterfall {
        number: water.falls.len() as u32,
        body,
        length_m: path_length(&path).max(1.0),
        path,
        width_m: width,
        widths,
        joins: None,
        height_m: height,
        dir: [dx / dl, dz / dl],
        flow_mps: b.flow_mps.max(0.8),
        thick: b.viscosity >= THICK_VISCOSITY,
        glow: b.look.glows(),
        colour: b.deep_colour,
        feature,
        hole,
        cells: Vec::new(),
        form: FallForm::Cascade,
        unit_flow: 0.05,
        course: Course::default(),
    })
}

/// The width of a stream at a cave opening of width `opening`.
fn stream_width(opening: f32, p: &CaveParams) -> f32 {
    (opening * p.spring_width_part).clamp(
        p.stream_width_min_m,
        p.stream_width_max_m.max(p.stream_width_min_m),
    )
}

/// The length of one step of a spring walk, in metres.
const FLOW_STEP_M: f32 = 2.0;

/// The directions that a spring walk looks at for the lowest ground.
const FLOW_DIRS: usize = 16;

/// How much a spring walk keeps its heading: the cost of a turn, in
/// metres of ground height for a full reversal. Small, so the water
/// still takes the gully.
const FLOW_INERTIA_M: f32 = 0.35;

/// How far a spring walk meanders: the most that its preferred heading
/// turns, in radians, on a seeded wave along its length.
const MEANDER_RAD: f32 = 0.6;

/// A stream step whose ground drops more than this (in one step of
/// `FLOW_STEP_M`) is a cliff, and the stream is not made.
const CLIFF_STEP_M: f32 = 4.0;

/// A stream that comes back near a point more than this many steps
/// behind it loops, and is not made.
const LOOP_STEPS: usize = 6;

/// A stream that drops less than `FLAT_DROP_M` over `FLAT_STEPS` steps
/// wanders on flat ground, and is not made.
const FLAT_STEPS: usize = 15;
const FLAT_DROP_M: f32 = 0.3;

/// The wavelength of the meander along a spring, in metres.
const MEANDER_WAVE_M: f32 = 40.0;

/// Walks water down from `from` the way rain would go: at each step to
/// the lowest ground a step away, with a little inertia and a seeded
/// meander, so it follows the gullies and bends. The first `free_m` go
/// straight out along `out` (out of the mouth). The ground may rise up to
/// `rise_max` over the water (the channel cuts it). Gives the path and
/// the body of the first water that it reaches, or `None` if it gets
/// stuck or is longer than `max_len`.
#[allow(clippy::too_many_arguments)]
fn flow_walk(
    h: &HeightMap,
    water: &Water,
    from: [f32; 3],
    out: [f32; 2],
    free_m: f32,
    rise_max: f32,
    max_len: f32,
    seed: u32,
) -> Option<(Vec<[f32; 3]>, u32)> {
    let mut pts = vec![from];
    let (mut x, mut z, mut y) = (from[0], from[2], from[1]);
    let mut heading = out;
    let mut len = 0.0f32;
    while len < max_len {
        let dir = if len < free_m {
            out
        } else {
            // The preferred heading turns on a seeded wave (the meander).
            let wave = gradient_noise(len / MEANDER_WAVE_M, 0.5, seed).value;
            let (sn, cs) = sin_cos(wave * MEANDER_RAD);
            let pref = [
                heading[0] * cs - heading[1] * sn,
                heading[0] * sn + heading[1] * cs,
            ];
            let mut best: Option<(f32, [f32; 2], f32)> = None;
            for k in 0..FLOW_DIRS {
                let (sk, ck) = sin_cos(k as f32 * std::f32::consts::TAU / FLOW_DIRS as f32);
                let d = [ck, sk];
                // Never back up the way it came.
                if d[0] * heading[0] + d[1] * heading[1] < -0.2 {
                    continue;
                }
                let g = h.sample_world(x + d[0] * FLOW_STEP_M, z + d[1] * FLOW_STEP_M);
                let turn = 1.0 - (d[0] * pref[0] + d[1] * pref[1]);
                // On a steep slope the turn costs more, so the water still
                // bends there and does not run down the fall line as a
                // straight ribbon.
                let drop = (y - g).max(0.0);
                let cost = g + (FLOW_INERTIA_M + 0.45 * drop) * 0.5 * turn;
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, d, g));
                }
            }
            let (_, d, g) = best?;
            if len > free_m && g > y + rise_max {
                return None;
            }
            d
        };
        heading = dir;
        x += dir[0] * FLOW_STEP_M;
        z += dir[1] * FLOW_STEP_M;
        len += FLOW_STEP_M;
        let g = h.sample_world(x, z);
        if len > free_m && g > y + rise_max {
            return None;
        }
        // A stream does not go over a cliff (that is a fall: its sheet
        // tore on the ribbed rock, seed 3).
        if len > free_m && y - g > CLIFF_STEP_M {
            return None;
        }
        // Nor does it wander on flat ground: it loops back to where it
        // was, or it barely drops over a long run (right angles round a
        // flat, seed 3).
        let back = pts.len().saturating_sub(LOOP_STEPS);
        if pts[..back]
            .iter()
            .any(|q| (q[0] - x).hypot(q[2] - z) < FLOW_STEP_M * 1.5)
        {
            return None;
        }
        if pts.len() > FLAT_STEPS && pts[pts.len() - FLAT_STEPS][1] - y.min(g) < FLAT_DROP_M {
            return None;
        }
        if let Some(w) = water.at(h, x, z) {
            if len > free_m && w.level <= y + 0.5 {
                pts.push([x, y.min(w.level), z]);
                return Some((pts, w.body.number));
            }
        }
        y = y.min(g);
        pts.push([x, y, z]);
    }
    None
}

/// A spring stream from a hillside mouth: the water walks down the way
/// rain would go until it meets a lake, a pond or a river.
fn spring(
    water: &Water,
    h: &HeightMap,
    caves: &Caves,
    hook: &WaterHook,
    p: &CaveParams,
    seed: u32,
) -> Option<Waterfall> {
    let lip = hook.top;
    let free = hook.width_m * 0.5 + 4.0;
    let (path, body) = flow_walk(
        h,
        water,
        lip,
        hook.dir,
        free,
        SPRING_RISE_MAX_M,
        p.spring_reach_m,
        seed,
    )?;
    if path.len() < 4 || !roof_holds(caves, h, &path, clear_of(hook)) {
        return None;
    }
    // The meeting water must be lower than the lip.
    let end = path[path.len() - 1];
    if end[1] > lip[1] - 1.0 {
        return None;
    }
    let mut f = stream(
        water,
        path,
        p.stream_width_max_m,
        body,
        FallFeature::Spring,
        None,
    )?;
    shape_widths(
        &mut f,
        p.stream_width_min_m,
        stream_width(hook.width_m, p),
        p,
    );
    Some(f)
}

/// Sets the widths of a stream: `start` at its source, then wider by
/// `spring_widen_per_m` each metre (it gathers water) up to `most`, and a
/// fan of `spring_fan_part` over its last `spring_fan_m` where it meets
/// the water below.
fn shape_widths(f: &mut Waterfall, start: f32, most: f32, p: &CaveParams) {
    let n = f.path.len();
    let grown = (start + f.length_m * p.spring_widen_per_m).min(most.max(start));
    let mut run = 0.0f32;
    let mut widths = Vec::with_capacity(n);
    for k in 0..n {
        if k > 0 {
            let (a, b) = (f.path[k - 1], f.path[k]);
            run += (b[0] - a[0]).hypot(b[2] - a[2]);
        }
        let t = (run / f.length_m.max(1.0)).clamp(0.0, 1.0);
        // Most of the growth comes early, as the first gullies join.
        let t = 1.0 - (1.0 - t) * (1.0 - t);
        let mut w = start + (grown - start) * t;
        let to_end = f.length_m - run;
        if to_end < p.spring_fan_m {
            w *= 1.0 + (p.spring_fan_part - 1.0) * (1.0 - to_end / p.spring_fan_m.max(0.1));
        }
        widths.push(w);
    }
    f.width_m = widths.iter().copied().fold(0.0, f32::max);
    f.widths = widths;
}

/// How much water a world has outside its rivers (world joins v3,
/// 2026-12-20, Mikey: "simple, mundane, wild, extraordinary and
/// everything in between"). Seeded from the zone, so worlds differ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldWater {
    /// 0 (dry) to 1 (wet): it scales the counts below.
    pub wetness: f32,
    /// The chance that a hillside mouth with water below it gets a spring.
    pub mouth_chance: f32,
    /// The most seeps and high springs (water that starts on open ground).
    pub seeps: usize,
    /// The most streams in the zone, of all kinds.
    pub streams: usize,
}

impl WorldWater {
    /// The water of the zone with `seed`.
    pub fn of(seed: u32, p: &CaveParams) -> Self {
        // Even across 0 to 1: a dry world is as likely as a wet one.
        let wetness = hash01(seed as i32, 0x57, 0x3A7E_5EED);
        let lerp = |lo: f32, hi: f32| lo + (hi - lo) * wetness;
        let mouth = hash01(seed as i32, 0x58, 0x3A7E_5EED);
        Self {
            wetness,
            mouth_chance: p.mouth_spring_chance_min
                + (p.mouth_spring_chance_max - p.mouth_spring_chance_min) * mouth,
            seeps: lerp(0.0, p.seeps_max as f32 + 0.99) as usize,
            streams: lerp(p.streams_min as f32, p.streams_max as f32 + 0.99) as usize,
        }
    }
}

/// The places on open ground where water can start (seeps on hillsides
/// and springs on high ground), best first. A place is in a hollow (the
/// ground around it is higher, so water gathers there), on a slope, far
/// from water and from the cave mouths. Its score adds how hollow and how
/// high it is, with a seeded share, so the choice makes no pattern.
fn seep_places(zone: &Zone, caves: &Caves, p: &CaveParams) -> Vec<[f32; 3]> {
    let h = &zone.heights;
    let step = p.seep_grid_m.max(4.0);
    let safe = caves.safe_radius_m;
    let n = (safe / step).floor() as i32;
    let (lo, hi) = h.min_max();
    let mut out: Vec<(f32, [f32; 3])> = Vec::new();
    for iz in -n..=n {
        for ix in -n..=n {
            let jx = (hash01(ix, iz, zone.seed ^ 0x5EE9_0001) - 0.5) * step;
            let jz = (hash01(ix, iz, zone.seed ^ 0x5EE9_0002) - 0.5) * step;
            let (x, z) = (ix as f32 * step + jx, iz as f32 * step + jz);
            if x * x + z * z > safe * safe {
                continue;
            }
            let g = h.sample_world(x, z);
            if downhill(h, x, z) == [0.0, 0.0] {
                continue;
            }
            let d = 2.0 * h.spacing;
            let gx = (h.sample_world(x + d, z) - h.sample_world(x - d, z)) / (2.0 * d);
            let gz = (h.sample_world(x, z + d) - h.sample_world(x, z - d)) / (2.0 * d);
            let slope = (gx * gx + gz * gz).sqrt();
            if !(0.12..=1.0).contains(&slope) {
                continue;
            }
            // The hollow: the mean of a ring of 12 m over the place.
            let mut ring = 0.0;
            for k in 0..12 {
                let (sn, cs) = sin_cos(k as f32 * std::f32::consts::TAU / 12.0);
                ring += h.sample_world(x + cs * 12.0, z + sn * 12.0);
            }
            let hollow = ring / 12.0 - g;
            if hollow < p.seep_hollow_min_m {
                continue;
            }
            if zone.water.at(h, x, z).is_some()
                || river_near(&zone.water, x, z, 40.0, |_, _, _| true).is_some()
            {
                continue;
            }
            if caves
                .systems
                .iter()
                .flat_map(|s| &s.mouths)
                .any(|m| (m.pos[0] - x).hypot(m.pos[2] - z) < m.radius_m + 40.0)
            {
                continue;
            }
            let high = (g - lo) / (hi - lo).max(1.0);
            let score = hollow.min(6.0) / 6.0
                + high * p.seep_high_weight
                + hash01(ix, iz, zone.seed ^ 0x5EE9_0003) * 0.6;
            out.push((score, [x, g, z]));
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|(_, q)| q).collect()
}

/// A seep or a high spring: water that starts on open ground and walks
/// the way rain goes to the first water below.
fn seep(
    water: &Water,
    h: &HeightMap,
    caves: &Caves,
    at: [f32; 3],
    p: &CaveParams,
    seed: u32,
) -> Option<Waterfall> {
    let out = downhill(h, at[0], at[2]);
    let (path, body) = flow_walk(
        h,
        water,
        at,
        out,
        0.0,
        SPRING_RISE_MAX_M,
        p.spring_reach_m * 1.5,
        seed,
    )?;
    if path.len() < 8 || !roof_holds(caves, h, &path, [at[0], at[2], 0.0]) {
        return None;
    }
    let mut f = stream(
        water,
        path,
        p.stream_width_max_m,
        body,
        FallFeature::Seep,
        None,
    )?;
    if f.height_m < 6.0 {
        return None;
    }
    shape_widths(&mut f, p.seep_width_start_m, p.stream_width_max_m, p);
    Some(f)
}

/// Ends `f` where it meets one of `taken` (a tributary): its path stops
/// at the first point within the two half widths, and `joins` names the
/// stream that it runs into. Gives `false` if it meets one too soon to be
/// a stream of its own.
fn end_at_meeting(f: &mut Waterfall, taken: &[Waterfall]) -> bool {
    for k in 3..f.path.len() {
        let q = f.path[k];
        let w = f.widths[k] * 0.5;
        for t in taken {
            let near = t
                .path
                .iter()
                .zip(&t.widths)
                .any(|(r, tw)| (r[0] - q[0]).hypot(r[2] - q[2]) < w + tw * 0.5 + 1.0);
            if near {
                if k < 6 {
                    return false;
                }
                f.path.truncate(k + 1);
                f.widths.truncate(k + 1);
                f.joins = Some(t.number);
                f.height_m = f.path[0][1] - f.path[k][1];
                f.length_m = path_length(&f.path).max(1.0);
                f.width_m = f.widths.iter().copied().fold(0.0, f32::max);
                return f.height_m > 0.5;
            }
        }
    }
    true
}

/// A sink stream from the nearest calm river cell above a sinkhole down
/// to its rim and into the shaft.
fn sink(
    water: &Water,
    h: &HeightMap,
    caves: &Caves,
    hook: &WaterHook,
    p: &CaveParams,
) -> Option<Waterfall> {
    let rim = hook.top;
    let radius = hook.width_m * 0.5;
    let (_, ci) = river_near(water, rim[0], rim[2], p.sink_reach_m, |c, _, _| {
        calm(water, c) && c.level > rim[1] + 1.0
    })?;
    let c = water.river_cells[ci];
    let [cx, cz] = c.at;
    // The stream leaves the river at its bank on the side of the hole.
    let (vx, vz) = (rim[0] - cx, rim[2] - cz);
    let vl = (vx * vx + vz * vz).sqrt().max(1e-3);
    let off = (c.width_m * 0.5).min(vl * 0.5);
    let start = [cx + vx / vl * off, c.level, cz + vz / vl * off];
    let roof = |q: &[[f32; 3]]| roof_holds(caves, h, q, clear_of(hook));
    let path = descend(
        h,
        start,
        [rim[0], rim[2]],
        radius,
        SINK_RISE_MAX_M,
        0.0,
        Some(clear_of(hook)),
        &roof,
    )?;
    let mut path = path;
    let last = *path.last().unwrap();
    // Down into the shaft: the middle of the hole, under the rim.
    let plunge = p.sink_plunge_m.min(hook.drop_m());
    path.push([rim[0], last[1].min(rim[1]) - plunge, rim[2]]);
    let width = stream_width(hook.width_m, p)
        .min(radius * 1.6)
        .min(c.width_m.max(p.stream_width_min_m));
    stream(
        water,
        path,
        width,
        c.body,
        FallFeature::Sink,
        Some([rim[0], rim[2], radius]),
    )
}

/// Cuts a channel for a stream into the ground. Along the path the
/// ground is at most `CUT_DEPTH_M` under the water, with a soft bank. It
/// only lowers the ground, and it leaves the ground near `clear` (x, z,
/// radius: the mouth) as it is. Gives the deepest cut in metres.
fn cut_channel(
    h: &mut HeightMap,
    bed: &mut [u8],
    path: &[[f32; 3]],
    widths: &[f32],
    clear: [f32; 3],
) -> f32 {
    let widest = widths.iter().copied().fold(0.0, f32::max);
    let sp = h.spacing;
    let half = h.size as f32 * 0.5;
    let n = h.size as isize;
    let mut deepest = 0.0f32;
    for (j, w) in path.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let inner = widths.get(j).copied().unwrap_or(widest) * 0.5;
        let outer = inner + CUT_BANK_M;
        let (sx, sz) = (b[0] - a[0], b[2] - a[2]);
        let len2 = sx * sx + sz * sz;
        let to_i = |v: f32| (v / sp + half).floor() as isize;
        let (x0, x1) = (
            to_i(a[0].min(b[0]) - outer) - 1,
            to_i(a[0].max(b[0]) + outer) + 1,
        );
        let (z0, z1) = (
            to_i(a[2].min(b[2]) - outer) - 1,
            to_i(a[2].max(b[2]) + outer) + 1,
        );
        for iz in z0.max(0)..=z1.min(n - 1) {
            for ix in x0.max(0)..=x1.min(n - 1) {
                let (px, pz) = ((ix as f32 - half) * sp, (iz as f32 - half) * sp);
                if in_clear(px, pz, clear) {
                    continue;
                }
                let t = if len2 > 1e-6 {
                    (((px - a[0]) * sx + (pz - a[2]) * sz) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (qx, qz) = (a[0] + sx * t, a[2] + sz * t);
                let d = ((px - qx).powi(2) + (pz - qz).powi(2)).sqrt();
                if d >= outer {
                    continue;
                }
                let k = iz as usize * h.size + ix as usize;
                let level = a[1] + (b[1] - a[1]) * t;
                let target = level - CUT_DEPTH_M;
                let g = h.data[k];
                // The bed: sand and pebbles under the water and a little
                // past its edge, fading out, so the stream has a bed that
                // shows. Only where the ground ends near the water: a
                // steep bank keeps its own ground (sand ripples on a
                // steep face showed as sawtooth patches, seed 7).
                let mark_bed = |bed: &mut [u8], ground: f32| {
                    let edge = ((d - inner) / BED_EDGE_M).clamp(0.0, 1.0);
                    if ground <= level + BED_RISE_M {
                        let mark = (255.0 * (1.0 - edge * edge)) as u8;
                        if mark > bed[k] {
                            bed[k] = mark;
                        }
                    }
                };
                if g <= target {
                    mark_bed(bed, g);
                    continue;
                }
                let u = ((d - inner) / (outer - inner)).clamp(0.0, 1.0);
                let f = 1.0 - u * u * (3.0 - 2.0 * u);
                // A channel never cuts more than `CUT_MAX_M`: the walls of a
                // steep gully stay as its banks.
                // On a steep side the bank is cut less: a deep cut there
                // made a steeper face that took the rock look in sawtooth
                // patches (seed 7). The gully is a channel already.
                let soft = if d > inner {
                    let (xl, xr) = ((ix - 1).max(0), (ix + 1).min(n - 1));
                    let (zl, zr) = ((iz - 1).max(0), (iz + 1).min(n - 1));
                    let at = |x: isize, z: isize| h.data[z as usize * h.size + x as usize];
                    let gx = (at(xr, iz) - at(xl, iz)) / ((xr - xl).max(1) as f32 * sp);
                    let gz = (at(ix, zr) - at(ix, zl)) / ((zr - zl).max(1) as f32 * sp);
                    let slope = (gx * gx + gz * gz).sqrt();
                    1.0 / (1.0 + BANK_SOFT * (slope - BANK_SOFT_SLOPE).max(0.0))
                } else {
                    1.0
                };
                let new = g - ((g - target).min(CUT_MAX_M) * f * soft);
                deepest = deepest.max(g - new);
                h.data[k] = new;
                mark_bed(bed, new);
            }
        }
    }
    deepest
}

/// The place near the mouth of a hook where no channel is cut.
fn clear_of(hook: &WaterHook) -> [f32; 3] {
    match hook.kind {
        HookKind::Sink => [hook.top[0], hook.top[2], hook.width_m * 0.5],
        _ => [hook.top[0], hook.top[2], hook.width_m * 0.5 + 2.0],
    }
}

/// Joins the water that starts away from the rivers to the rest: the
/// springs from some hillside cave mouths, the seeps in hillside hollows
/// and the springs on high ground. Each world draws how wet it is
/// ([`WorldWater`]), so some have a few streams and others many, and in
/// most worlds most cave mouths stay dry. A stream walks the way rain
/// goes to the first lake, pond, river or stream below, and cuts its bed
/// and banks into the ground. Call it once, after [`Caves::generate`]
/// and before the ground goes to the game.
pub fn join_cave_water(zone: &mut Zone, caves: &Caves, p: &CaveParams) -> JoinReport {
    if zone.geology.is_some() {
        crate::brows::raise(zone, caves);
    }
    let world = WorldWater::of(zone.seed, p);
    let mut report = JoinReport {
        wetness: world.wetness,
        ..JoinReport::default()
    };
    // The streams found, each with the place near its start where no
    // channel is cut.
    let mut found: Vec<(Waterfall, [f32; 3])> = Vec::new();
    for (k, hook) in caves.hooks.iter().enumerate() {
        let roll = hash01(k as i32, hook.system as i32, zone.seed ^ 0x501E_D0A7);
        let f = match hook.kind {
            HookKind::Spring => {
                let f = spring(
                    &zone.water,
                    &zone.heights,
                    caves,
                    hook,
                    p,
                    zone.seed ^ (k as u32).wrapping_mul(0x9E37_79B9),
                );
                report.spring_places += f.is_some() as u32;
                f.filter(|_| roll < world.mouth_chance)
            }
            HookKind::Sink => {
                let f = sink(&zone.water, &zone.heights, caves, hook, p);
                report.sink_places += f.is_some() as u32;
                f.filter(|_| roll < p.sink_chance)
            }
            HookKind::Ledge | HookKind::WallOutlet => None,
        };
        if let Some(f) = f {
            found.push((f, clear_of(hook)));
        }
    }
    // The water that starts on open ground, best places first, apart from
    // the other sources.
    let far = |found: &[(Waterfall, [f32; 3])], at: [f32; 3]| {
        found
            .iter()
            .all(|(f, _)| (f.path[0][0] - at[0]).hypot(f.path[0][2] - at[2]) >= p.source_spacing_m)
    };
    let mut seeps = 0;
    for (i, at) in seep_places(zone, caves, p).into_iter().enumerate() {
        if seeps >= world.seeps || found.len() >= world.streams {
            break;
        }
        if !far(&found, at) {
            continue;
        }
        let seed = zone.seed ^ (i as u32).wrapping_mul(0x85EB_CA6B) ^ 0x5EE9;
        if let Some(f) = seep(&zone.water, &zone.heights, caves, at, p, seed) {
            found.push((f, [at[0], at[2], 0.0]));
            seeps += 1;
        }
    }
    found.truncate(world.streams);
    // A stream that meets one made before it ends there (a tributary).
    let base = zone.water.falls.len() as u32;
    let mut made: Vec<Waterfall> = Vec::new();
    let mut clears = Vec::new();
    for (mut f, clear) in found {
        f.number = base + made.len() as u32;
        if !end_at_meeting(&mut f, &made) {
            continue;
        }
        made.push(f);
        clears.push(clear);
    }
    for (f, clear) in made.iter().zip(&clears) {
        // Where the ground is higher than the water along the path, before
        // the cut (for the probe).
        if std::env::var("BF_JOIN_PATHS").is_ok() {
            let worst = f
                .path
                .iter()
                .map(|q| (zone.heights.sample_world(q[0], q[2]) - q[1], *q))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            println!("RISE {} top {:?}: {:?}", f.feature.name(), f.top(), worst);
        }
        let cut = cut_channel(
            &mut zone.heights,
            &mut zone.riverbed,
            &f.path,
            &f.widths,
            *clear,
        );
        report.deepest_cut_m = report.deepest_cut_m.max(cut);
    }
    for f in made {
        match f.feature {
            FallFeature::Spring => report.springs += 1,
            FallFeature::Seep => report.seeps += 1,
            _ => report.sinks += 1,
        }
        report.tributaries += f.joins.is_some() as u32;
        // The line that the sheet follows.
        let mut f = f;
        f.course = Course::along(&f.path, &f.widths, CUT_DEPTH_M, zone.seed ^ f.number);
        zone.water.falls.push(f);
    }
    if let Some(look) = p.forms.terraces {
        crate::terraces::build(zone, caves, look);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caves::CaveParams;
    use crate::highlands::{generate, HighlandsParams};
    use crate::smoke::SmokeParams;

    #[test]
    fn streams_run_down_and_join_their_river() {
        let mut total = JoinReport::default();
        for seed in [1u32, 7, 42] {
            let mut zone = generate(seed, 1024, 2.0, &HighlandsParams::default());
            let p = CaveParams::default();
            let caves = Caves::generate(&zone, &SmokeParams::default(), &p);
            let before = zone.water.falls.len();
            let r = join_cave_water(&mut zone, &caves, &p);
            let again = {
                let mut z2 = generate(seed, 1024, 2.0, &HighlandsParams::default());
                let r2 = join_cave_water(&mut z2, &caves, &p);
                assert_eq!(z2.water.falls, zone.water.falls, "seed {seed}");
                r2
            };
            assert_eq!(r, again);
            assert_eq!(
                zone.water.falls.len() - before,
                (r.springs + r.sinks + r.seeps) as usize
            );
            for f in &zone.water.falls[before..] {
                assert!(!f.feature.of_river());
                // The water never runs up.
                for w in f.path.windows(2) {
                    assert!(w[1][1] <= w[0][1] + 1e-4, "seed {seed}: {f:?}");
                }
                let thinnest = p.stream_width_min_m.min(p.seep_width_start_m);
                assert!(f.widths.iter().all(|&w| w >= thinnest - 1e-3));
                // It starts thin and gets wider.
                assert!(f.widths[0] <= f.width_m * 0.75 + 1e-3, "seed {seed}: {f:?}");
                assert!(f.width_m <= p.stream_width_max_m * p.spring_fan_part + 1e-3);
                assert_eq!(f.hole.is_some(), f.feature == FallFeature::Sink);
                // It ends in the body that it joins, or in a stream made
                // before it.
                let end = f.bottom();
                match f.joins {
                    Some(j) => assert!(j < f.number && j as usize >= before),
                    None => assert!(
                        // The shore is between two samples: `at` knows it.
                        zone.water.at(&zone.heights, end[0], end[2]).is_some()
                            || zone.water.body_at(end[0], end[2]).is_some(),
                        "seed {seed}: {f:?}"
                    ),
                }
            }
            total.springs += r.springs;
            total.seeps += r.seeps;
            total.tributaries += r.tributaries;
            total.sinks += r.sinks;
            total.spring_places += r.spring_places;
            total.sink_places += r.sink_places;
            total.deepest_cut_m = total.deepest_cut_m.max(r.deepest_cut_m);
        }
        println!("joins: {total:?}");
        assert!(total.springs + total.seeps >= 3, "{total:?}");
        assert!(total.seeps >= 1, "{total:?}");
    }
}

#[cfg(test)]
mod world_water {
    use super::*;

    #[test]
    fn worlds_differ_in_how_wet_they_are() {
        let p = CaveParams::default();
        let all: Vec<WorldWater> = (0..200).map(|s| WorldWater::of(s, &p)).collect();
        assert_eq!(WorldWater::of(7, &p), WorldWater::of(7, &p));
        let dry = all.iter().filter(|w| w.wetness < 0.25).count();
        let wet = all.iter().filter(|w| w.wetness > 0.75).count();
        assert!(dry >= 10 && wet >= 10, "dry {dry} wet {wet}");
        for w in &all {
            assert!(
                (p.mouth_spring_chance_min..=p.mouth_spring_chance_max).contains(&w.mouth_chance)
            );
            assert!(w.seeps <= p.seeps_max as usize);
            assert!((p.streams_min as usize..=p.streams_max as usize).contains(&w.streams));
        }
    }
}

#[cfg(test)]
mod probe {
    use super::*;
    use crate::highlands::{generate, HighlandsParams};
    use crate::smoke::SmokeParams;

    /// Prints the joins of the picture seeds at full size (slow).
    #[test]
    #[ignore]
    fn print_joins() {
        for seed in [1u32, 3, 7, 12, 42, 99] {
            let mut zone = generate(seed, 2048, 1.0, &HighlandsParams::default());
            let p = CaveParams::default();
            let caves = Caves::generate(&zone, &SmokeParams::default(), &p);
            let before = zone.water.falls.len();
            let r = join_cave_water(&mut zone, &caves, &p);
            println!("seed {seed}: {r:?}");
            // The river heads (no cell flows into them) nearest the centre.
            let w = &zone.water;
            let mut fed = vec![false; w.river_cells.len()];
            for c in &w.river_cells {
                if c.next != u32::MAX {
                    fed[c.next as usize] = true;
                }
            }
            let mut heads: Vec<(f32, usize)> = (0..w.river_cells.len())
                .filter(|&i| {
                    !fed[i] && w.bodies[w.river_cells[i].body as usize].kind == WaterKind::River
                })
                .map(|i| {
                    let [x, _, z] = w.river_cell_world(&w.river_cells[i]);
                    ((x * x + z * z).sqrt(), i)
                })
                .collect();
            heads.sort_by(|a, b| a.0.total_cmp(&b.0));
            for &(_, i) in heads.iter().take(3) {
                let c = &w.river_cells[i];
                let [x, y, z] = w.river_cell_world(c);
                println!(
                    "  head {x:.0},{y:.0},{z:.0} flow {:.2},{:.2} w {:.1}",
                    c.flow[0], c.flow[1], c.width_m
                );
            }
            // Camera views for the look tour (`--at seed,x,z,yaw,pitch,h`):
            // the eye `h` m over the ground at (x, z), looking at `target`.
            let view = |name: String, eye: [f32; 2], h: f32, target: [f32; 3]| {
                let ey = zone.heights.sample_world(eye[0], eye[1]) + h;
                let (dx, dz) = (target[0] - eye[0], target[2] - eye[1]);
                let yaw = (-dx).atan2(-dz).to_degrees();
                let pitch = (target[1] - ey)
                    .atan2((dx * dx + dz * dz).sqrt())
                    .to_degrees();
                println!(
                    "VIEW {name} {seed},{:.0},{:.0},{yaw:.0},{pitch:.0},{h:.0}",
                    eye[0], eye[1]
                );
            };
            for (k, f) in zone.water.falls[before..].iter().enumerate() {
                let (t, b) = (f.top(), f.bottom());
                let side = [-f.dir[1], f.dir[0]];
                let name = format!("{}{}", f.feature.name(), k);
                match f.feature {
                    FallFeature::Spring => {
                        // On the stream below the mouth, looking up at it.
                        let (q, _) = f.at_distance((f.length_m * 0.6).min(24.0));
                        let e = [q[0] + side[0] * 4.0, q[2] + side[1] * 4.0];
                        view(format!("{name}-mouth"), e, 3.0, [t[0], t[1] + 2.0, t[2]]);
                        // Below, past the river: the whole stream.
                        let e = [
                            b[0] + f.dir[0] * 30.0 + side[0] * 15.0,
                            b[2] + f.dir[1] * 30.0 + side[1] * 15.0,
                        ];
                        let m = f.at_distance(f.length_m * 0.45).0;
                        view(format!("{name}-below"), e, 4.0, m);
                    }
                    FallFeature::Seep => {
                        // Beside the start, looking down the stream: thin
                        // at first, wider below.
                        let (q, _) = f.at_distance(f.length_m.min(16.0) * 0.5);
                        let e = [q[0] + side[0] * 6.0, q[2] + side[1] * 6.0];
                        let m = f.at_distance(f.length_m * 0.4).0;
                        view(format!("{name}-start"), e, 3.0, m);
                        // From the side, half way down.
                        let m = f.at_distance(f.length_m * 0.5).0;
                        let e = [m[0] + side[0] * 20.0, m[2] + side[1] * 20.0];
                        view(format!("{name}-side"), e, 6.0, [m[0], m[1] - 1.0, m[2]]);
                    }
                    _ => {
                        let m = f.at_distance(f.length_m * 0.5).0;
                        let e = [m[0] + side[0] * 22.0, m[2] + side[1] * 22.0];
                        view(format!("{name}-side"), e, 6.0, [m[0], m[1] - 2.0, m[2]]);
                        let hole = f.hole.unwrap();
                        let e = [
                            hole[0] - f.dir[0] * (f.length_m + 12.0),
                            hole[1] - f.dir[1] * (f.length_m + 12.0),
                        ];
                        view(
                            format!("{name}-along"),
                            e,
                            5.0,
                            [hole[0], b[1] + 8.0, hole[1]],
                        );
                    }
                }
            }
            if std::env::var("BF_JOIN_PATHS").is_ok() {
                for f in &zone.water.falls[before..] {
                    println!(
                        "PATH {} {}",
                        f.feature.name(),
                        f.path
                            .iter()
                            .map(|q| format!(
                                "({:.0},{:.1},{:.0} g{:.1})",
                                q[0],
                                q[1],
                                q[2],
                                zone.heights.sample_world(q[0], q[2])
                            ))
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                }
            }
            for f in &zone.water.falls[before..] {
                let (t, b) = (f.top(), f.bottom());
                println!(
                    "  {} top {:.0},{:.0},{:.0} bottom {:.0},{:.0},{:.0} drop {:.1} len {:.0} w {:.1} dir {:.2},{:.2}",
                    f.feature.name(), t[0], t[1], t[2], b[0], b[1], b[2], f.height_m, f.length_m, f.width_m, f.dir[0], f.dir[1]
                );
            }
        }
    }
}

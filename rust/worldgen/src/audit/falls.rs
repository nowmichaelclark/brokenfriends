//! The waterfall rules (2026-12-21): the sheet of each fall against the
//! ground and the river water. The audit makes the sheets with the game's
//! code (`waterfall_mesh.rs`), and with the streams of the caves and the
//! hills (`joins.rs`), which `game_zone` does not make.
//!
//! The faults that they find were in the game before: foam discs that hung
//! in the air past the rock, foam on dry sand, a river that ended before
//! its fall started, and streams that started as a wide cut end in the
//! middle of a slope.

use super::{Acc, Finding, Place};
use crate::fingerprint::GameZone;
use crate::water::{Water, WaterKind};
use crate::waterfall_mesh::{river_draws, sheet_of, FallParams, Sheet};
use crate::waterfalls::Waterfall;
use std::collections::HashSet;

/// The level of the water that the river mesh or a lake shows at a place.
fn level_at(water: &Water, x: f32, z: f32) -> Option<f32> {
    let (a, b) = water.nearest_sample(x, z)?;
    water.level_at_sample(a, b)
}

/// The level of the nearest water, looked for in rings of samples up to
/// `most` metres, and its distance.
fn water_near(water: &Water, x: f32, z: f32, most: i32) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    for dz in -most..=most {
        for dx in -most..=most {
            let d = ((dx * dx + dz * dz) as f32).sqrt();
            if d > most as f32 || best.is_some_and(|b| b.0 <= d) {
                continue;
            }
            if let Some(l) = level_at(water, x + dx as f32, z + dz as f32) {
                best = Some((d, l));
            }
        }
    }
    best
}

/// How far a height is from the water at a place, in metres. A fall can end
/// on the face of another one: the water there is steep, and the levels of
/// two samples beside each other are metres apart. All heights between the
/// levels of the nearest samples are on its water.
fn off_water(water: &Water, [x, y, z]: [f32; 3]) -> f32 {
    /// The samples this near count, over the distance of the nearest.
    const ROUND_M: f32 = 1.5;
    let Some((near, _)) = water_near(water, x, z, 12) else {
        return 0.0;
    };
    let most = near + ROUND_M;
    let n = most.ceil() as i32;
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for (dx, dz) in (-n..=n).flat_map(|a| (-n..=n).map(move |b| (a as f32, b as f32))) {
        if dx.hypot(dz) <= most {
            if let Some(l) = level_at(water, x + dx, z + dz) {
                (low, high) = (low.min(l), high.max(l));
            }
        }
    }
    (y - high).max(low - y).max(0.0)
}

fn place(f: &Waterfall, x: f32, z: f32, y: f32) -> Place {
    Place {
        x,
        z,
        note: format!(
            "fall {} ({}, {}, {:.0} m high, {:.0} m wide), y {y:.1}",
            f.number,
            f.feature.name(),
            f.form.name(),
            f.height_m,
            f.width_m
        ),
    }
}

/// Neighbour samples of the ground (1 m apart) with a great step between
/// them: a slab of ground that stands on its edge.
fn sheer(zone: &crate::highlands::Zone) -> Acc {
    let mut acc = Acc::new("ground_sheer");
    let (h, size) = (&zone.heights, zone.heights.size);
    let half = (size - 1) as f32 * 0.5;
    for i in 0..size * size {
        let (gx, gz) = (i % size, i / size);
        let mut step = 0.0f32;
        if gx + 1 < size {
            step = (h.data[i] - h.data[i + 1]).abs();
        }
        if gz + 1 < size {
            step = step.max((h.data[i] - h.data[i + size]).abs());
        }
        acc.see(step, || {
            let (x, z) = (
                (gx as f32 - half) * h.spacing,
                (gz as f32 - half) * h.spacing,
            );
            let near = zone
                .water
                .falls
                .iter()
                .flat_map(|f| f.course.pts.iter().map(move |p| (f.number, p)))
                .map(|(k, p)| ((p.x - x).hypot(p.z - z), k))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            Place {
                x,
                z,
                note: near.map_or(String::from("no fall"), |(d, k)| {
                    format!("ground {:.1} m, {d:.0} m from fall {k}", h.data[i])
                }),
            }
        });
    }
    acc
}

/// Ground that stands over both of its neighbours across from each other: a
/// wall one sample thick, or a spike.
fn spike(zone: &crate::highlands::Zone) -> Acc {
    let mut acc = Acc::new("ground_spike");
    let (h, size) = (&zone.heights, zone.heights.size);
    let half = size as f32 * 0.5;
    for z in 1..size - 1 {
        for x in 1..size - 1 {
            let i = z * size + x;
            let over = [1, size, size + 1, size - 1]
                .map(|d| h.data[i] - h.data[i - d].max(h.data[i + d]))
                .into_iter()
                .fold(f32::MIN, f32::max);
            acc.see(over, || Place {
                x: (x as f32 - half) * h.spacing,
                z: (z as f32 - half) * h.spacing,
                note: format!("ground {:.1} m", h.data[i]),
            });
        }
    }
    acc
}

struct Rules {
    float: Acc,
    dry_foam: Acc,
    gap: Acc,
    unfed: Acc,
    no_end: Acc,
    torn: Acc,
    buried: Acc,
    hole: Acc,
    over_head: Acc,
}

/// The bear is 0.40 m tall. Water higher than this over the ground goes
/// over its head.
const HEAD_M: f32 = 0.35;

/// The longest way, in metres, on which the sheet runs down a gentle slope
/// over the head of the bear, with no body of water under it. A real leap
/// over a ledge is short.
fn over_head(r: &mut Rules, zone: &crate::highlands::Zone, f: &Waterfall, s: &Sheet) {
    let cols = s.columns;
    for j in [cols / 4, cols / 2, 3 * cols / 4] {
        let (mut run, mut best, mut at) = (0.0f32, 0.0f32, s.positions[j]);
        for row in 1..s.rows.len() {
            let (a, b) = (
                s.positions[(row - 1) * cols + j],
                s.positions[row * cols + j],
            );
            let along = (b[0] - a[0]).hypot(b[2] - a[2]);
            let on_water = level_at(&zone.water, b[0], b[2]).is_some_and(|l| b[1] - l < 0.25);
            let over = b[1] - zone.heights.sample_world(b[0], b[2]) > HEAD_M;
            if over && !on_water && a[1] - b[1] < along * 0.7 {
                run += along;
                if run > best {
                    (best, at) = (run, b);
                }
            } else {
                run = 0.0;
            }
        }
        r.over_head.see(best, || place(f, at[0], at[2], at[1]));
    }
}

fn check(r: &mut Rules, g: &GameZone, zone: &crate::highlands::Zone, f: &Waterfall, s: &Sheet) {
    let (water, h) = (&zone.water, &zone.heights);
    let cols = s.columns;
    let rows = s.rows.len();
    let river = f.feature.of_river();
    for row in 0..rows {
        for j in 1..cols - 1 {
            let i = row * cols + j;
            let [x, y, z] = s.positions[i];
            let w = &s.water[i];
            let shows = (1.0 - w.lying).max(w.white) > 0.1;
            if w.air || !shows {
                continue;
            }
            let ground = h.sample_world(x, z);
            let level = level_at(water, x, z);
            if j > cols / 4 && j < cols - 1 - cols / 4 {
                // A spring starts on the floor of a cave mouth: the ground map
                // is over it, but it is in the air of the cave.
                let deep = ground - y;
                let in_cave = deep > 0.2 && g.caves.air_value(h, [x, y + 0.3, z]) > 0.0;
                r.buried
                    .see(if in_cave { 0.0 } else { deep }, || place(f, x, z, y));
            }
            // A buried vertex does not show.
            if ground > y + 0.05 {
                continue;
            }
            let base = level.map_or(ground, |l| l.max(ground));
            r.float.see(y - base, || place(f, x, z, y));
            if river && w.lying > 0.6 && w.white > 0.15 {
                let far = water_near(water, x, z, 6).map_or(6.0, |b| b.0);
                r.dry_foam.see(far, || place(f, x, z, y));
            }
        }
    }
    // Torn: two columns beside each other at very different heights.
    for row in 0..rows {
        for j in 2..cols - 1 {
            let i = row * cols + j;
            let (a, b) = (s.positions[i - 1], s.positions[i]);
            if s.water[i].lying > 0.5 && s.water[i - 1].lying > 0.5 {
                continue;
            }
            let side = (a[0] - b[0]).hypot(a[2] - b[2]).max(0.5);
            r.torn
                .see((a[1] - b[1]).abs() / side, || place(f, b[0], b[2], b[1]));
        }
    }
    let mid = cols / 2;
    let (first, last) = (s.positions[mid], s.positions[(rows - 1) * cols + mid]);
    if river && f.course.at(0.0).half * 2.0 > 1.6 {
        // The river above: the sheet starts on its water.
        let d = water_near(water, first[0], first[2], 12).map_or(12.0, |w| w.0);
        r.unfed.see(d, || place(f, first[0], first[2], first[1]));
        r.gap.see(off_water(water, first), || {
            place(f, first[0], first[2], first[1])
        });
    } else {
        // A stream may start on dry ground, but then as a thin thread.
        let near =
            water_near(water, first[0], first[2], 4).is_some() || f.feature.name() == "spring";
        let width = 2.0 * f.course.at(0.0).half;
        r.unfed
            .see(if near { 0.0 } else { (width - 1.6).max(0.0) }, || {
                place(f, first[0], first[2], first[1])
            });
    }
    // The foot: water, or another fall, or the shaft of a sink.
    if f.hole.is_none() && f.joins.is_none() {
        let d = water_near(water, last[0], last[2], 12).map_or(12.0, |w| w.0);
        r.no_end.see(d, || place(f, last[0], last[2], last[1]));
        r.gap.see(off_water(water, last), || {
            place(f, last[0], last[2], last[1])
        });
    }
}

/// The places on the course of a river fall that no mesh draws, in cells of
/// half a metre: the value is the size of the hole round the place.
fn check_holes(r: &mut Rules, water: &Water, f: &Waterfall, s: &Sheet) {
    const CELL: f32 = 0.5;
    if !f.feature.of_river() {
        return;
    }
    let cols = s.columns;
    let key = |x: f32, z: f32| ((x / CELL).floor() as i32, (z / CELL).floor() as i32);
    let mut drawn: HashSet<(i32, i32)> = HashSet::new();
    for row in 1..s.rows.len() {
        for j in 1..cols {
            let ids = [
                (row - 1) * cols + j - 1,
                (row - 1) * cols + j,
                row * cols + j - 1,
                row * cols + j,
            ];
            let p = ids.map(|i| s.positions[i]);
            let a = ids.map(|i| {
                let w = &s.water[i];
                (1.0 - w.lying).max(w.white) * s.edge[i]
            });
            let far = |i: usize, j: usize| (p[i][0] - p[j][0]).hypot(p[i][2] - p[j][2]);
            let k = (far(0, 1).max(far(2, 3)).max(far(0, 2)).max(far(1, 3)) / 0.2).ceil() as i32;
            for iu in 0..=k {
                for iv in 0..=k {
                    let (u, v) = (iu as f32 / k as f32, iv as f32 / k as f32);
                    let w = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
                    let sum = |g: &dyn Fn(usize) -> f32| (0..4).map(|i| w[i] * g(i)).sum::<f32>();
                    if sum(&|i| a[i]) > 0.3 {
                        drawn.insert(key(sum(&|i| p[i][0]), sum(&|i| p[i][2])));
                    }
                }
            }
        }
    }
    let c = &f.course;
    let (first, end) = c.range();
    let mut seen = HashSet::new();
    let mut at = first;
    while at <= end {
        let q = c.at(at);
        let mut n = -0.7 * q.half;
        while n <= 0.7 * q.half {
            let ([x, z], _) = c.place(at, n);
            if seen.insert(key(x, z)) {
                let open = !drawn.contains(&key(x, z)) && !river_draws(water, x, z, 0);
                r.hole
                    .see(f32::from(u8::from(open)), || place(f, x, z, q.water));
            }
            n += CELL;
        }
        at += CELL;
    }
}

pub(super) fn run(
    g: &GameZone,
    facts: &mut Vec<(&'static str, String)>,
) -> Vec<(&'static str, Finding)> {
    // The zone has its cave streams (`fingerprint::game_zone`). A second
    // call of `join_cave_water` here added streams that the game has not.
    let zone = &g.zone;
    let p = FallParams::default();
    let mut r = Rules {
        float: Acc::new("fall_float"),
        dry_foam: Acc::new("fall_dry_foam"),
        gap: Acc::new("fall_gap"),
        unfed: Acc::new("fall_unfed"),
        no_end: Acc::new("fall_no_end"),
        torn: Acc::new("fall_torn"),
        buried: Acc::new("fall_buried"),
        hole: Acc::new("fall_hole"),
        over_head: Acc::new("fall_over_head"),
    };
    let water = &zone.water;
    let sheer = sheer(zone);
    let spike = spike(zone);
    let mut drawn = 0;
    for f in &water.falls {
        if let Some(s) = sheet_of(f, water, &zone.heights, &p) {
            drawn += 1;
            check(&mut r, g, zone, f, &s);
            check_holes(&mut r, water, f, &s);
            over_head(&mut r, zone, f, &s);
        }
    }
    let rivers = water
        .bodies
        .iter()
        .filter(|b| b.kind == WaterKind::River)
        .count();
    facts.push((
        "falls",
        format!("{} ({drawn} drawn) on {rivers} rivers", water.falls.len()),
    ));
    [
        r.float,
        r.dry_foam,
        r.gap,
        r.unfed,
        r.no_end,
        r.torn,
        r.buried,
        r.hole,
        r.over_head,
        sheer,
        spike,
    ]
    .into_iter()
    .map(Acc::finish)
    .collect()
}

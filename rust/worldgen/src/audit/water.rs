//! The water rules: the edge of the water mesh against the true shore, the
//! water over a low bank, and the quads that hang in the air.
//!
//! The audit builds the meshes with the game's code (`water_mesh`) and
//! draws the triangles onto the samples of the heightmap, as the shader
//! sees them: the depth is interpolated between the vertices, and the water
//! is shown where this depth is more than `PARAMS.visible_depth_m` and the
//! surface is more than this above the real ground (the terrain hides the
//! rest). This is the set D ("drawn").
//!
//! The ideal is the set I: the samples of `Water::owner` (the data says
//! wet) where the level of the body or river cell is more than
//! `visible_depth_m` above the ground. A shader that read the depth at each
//! sample, not at the vertices, would draw exactly I. The audit measures how
//! far D is from I. The strip of the shore where the true depth is less than
//! `visible_depth_m` is the same in D and I, so it is not a fault.

use super::{Acc, Finding, Place, PARAMS};
use crate::fingerprint::GameZone;
use crate::obstacles::Kind;
use crate::water::WaterKind;
use crate::water_mesh::{build_meshes, cover_lines, srgb, MeshParams, TileMesh};
use rayon::prelude::*;
use std::collections::HashSet;

/// Gives the distance in samples from each sample to the nearest sample
/// where `src` is true (exact, Felzenszwalb). A map with no true sample
/// gives a large number everywhere.
fn distance_map(src: &[bool], size: usize) -> Vec<f32> {
    const INF: f32 = 1e12;
    let mut f: Vec<f32> = src.iter().map(|&s| if s { 0.0 } else { INF }).collect();
    // Columns, then rows.
    let mut cols: Vec<Vec<f32>> = (0..size)
        .into_par_iter()
        .map(|x| {
            let col: Vec<f32> = (0..size).map(|z| f[z * size + x]).collect();
            dt1d(&col)
        })
        .collect();
    for (x, col) in cols.iter_mut().enumerate() {
        for (z, v) in col.iter().enumerate() {
            f[z * size + x] = *v;
        }
    }
    f.par_chunks_mut(size).for_each(|row| {
        let out = dt1d(row);
        row.copy_from_slice(&out);
    });
    f.par_iter_mut().for_each(|v| *v = v.sqrt());
    f
}

/// The squared distance transform of one line.
fn dt1d(f: &[f32]) -> Vec<f32> {
    let n = f.len();
    let mut d = vec![0.0f32; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f32; n + 1];
    let mut k = 0usize;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        let mut s;
        loop {
            let p = v[k];
            s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * (q as f32 - p as f32));
            if s <= z[k] && k > 0 {
                k -= 1;
            } else {
                break;
            }
        }
        if s <= z[k] {
            // Only at k == 0: the new point replaces the first one.
            v[0] = q;
            z[1] = f32::INFINITY;
        } else {
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
        }
    }
    k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        *out = (q as f32 - p as f32).powi(2) + f[p];
    }
    d
}

/// What the triangles of the meshes show at each sample.
struct Shown {
    /// The level of the water that is shown (`NEG_INFINITY`: none).
    level: Vec<f32>,
}

/// Draws the triangles of the tiles onto the samples.
fn draw(tiles: &[TileMesh], size: usize, spacing: f32, ground: &[f32]) -> Shown {
    let half = size as f32 * 0.5;
    let mut level = vec![f32::NEG_INFINITY; size * size];
    for t in tiles {
        for tri in t
            .indices
            .chunks_exact(3)
            .chain(t.deep_indices.chunks_exact(3))
        {
            let v = [tri[0], tri[1], tri[2]].map(|i| t.positions[i as usize]);
            let depth = [tri[0], tri[1], tri[2]].map(|i| t.uvs[i as usize][0]);
            let p = v.map(|q| [q[0] / spacing + half, q[2] / spacing + half]);
            let min = |k: usize| p.iter().map(|q| q[k]).fold(f32::MAX, f32::min);
            let max = |k: usize| p.iter().map(|q| q[k]).fold(f32::MIN, f32::max);
            let (x0, x1) = (
                min(0).ceil().max(0.0) as usize,
                (max(0).floor() as usize).min(size - 1),
            );
            let (z0, z1) = (
                min(1).ceil().max(0.0) as usize,
                (max(1).floor() as usize).min(size - 1),
            );
            let den = (p[1][1] - p[2][1]) * (p[0][0] - p[2][0])
                + (p[2][0] - p[1][0]) * (p[0][1] - p[2][1]);
            if den.abs() < 1e-9 {
                continue;
            }
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let (fx, fz) = (x as f32, z as f32);
                    let a = ((p[1][1] - p[2][1]) * (fx - p[2][0])
                        + (p[2][0] - p[1][0]) * (fz - p[2][1]))
                        / den;
                    let b = ((p[2][1] - p[0][1]) * (fx - p[2][0])
                        + (p[0][0] - p[2][0]) * (fz - p[2][1]))
                        / den;
                    let c = 1.0 - a - b;
                    if a < -1e-4 || b < -1e-4 || c < -1e-4 {
                        continue;
                    }
                    let d = a * depth[0] + b * depth[1] + c * depth[2];
                    if d <= PARAMS.visible_depth_m {
                        continue;
                    }
                    let l = a * v[0][1] + b * v[1][1] + c * v[2][1];
                    let i = z * size + x;
                    if l - ground[i] > PARAMS.visible_depth_m && l > level[i] {
                        level[i] = l;
                    }
                }
            }
        }
    }
    Shown { level }
}

/// `river_on_wall` looks at the ground this far from the river, in metres.
const WALL_M: f32 = 12.0;

/// Gives each wall in the floor of a lake that goes straight along the grid:
/// its length and its middle. A wall is one step alone: a steep slope has more
/// of them side by side. Rock never does that; a pass that changes the ground
/// in a box does (seeded seed 14 at (-248, 530): 65 m long, 20 m high).
fn floor_walls(g: &GameZone, mut see: impl FnMut(f32, f32, f32)) {
    const STEP_M: f32 = 3.0;
    let (water, h) = (&g.zone.water, &g.zone.heights);
    let (n, half) = (h.size, h.size as f32 * 0.5);
    let step = |i: usize, j: usize| (h.data[i] - h.data[j]).abs();
    let wall = |i: usize, d: usize| {
        let (o, j) = (water.owner[i], i + d);
        o != 0
            && o == water.owner[j]
            && water.bodies[o as usize - 1].kind != WaterKind::River
            && i >= d
            && j + d < n * n
            && step(i, j) - step(i - d, i).max(step(j, j + d)) >= STEP_M
    };
    for (across, along) in [(1, n), (n, 1)] {
        for line in 0..n - 1 {
            let mut run = 0;
            for k in 0..n {
                let i = line * across + k * along;
                if wall(i, across) {
                    run += 1;
                    continue;
                }
                if run > 0 {
                    let mid = (line * across + (k - 1 - run / 2) * along) as f32;
                    let (x, z) = (mid % n as f32, (mid / n as f32).floor());
                    see(
                        run as f32 * h.spacing,
                        (x - half) * h.spacing,
                        (z - half) * h.spacing,
                    );
                }
                run = 0;
            }
        }
    }
}

/// Gives the twist of each square of four dry samples beside a lake: how far
/// the four are from one plane. A slope has none. A wall that follows the
/// steps of the grid has one at each step: a rib in the light.
fn bank_ribs(g: &GameZone, mut see: impl FnMut(f32, f32, f32)) {
    const NEAR: usize = 4;
    let (water, h) = (&g.zone.water, &g.zone.heights);
    let (n, half) = (h.size, h.size as f32 * 0.5);
    let mut near = vec![false; n * n];
    for (i, &o) in water.owner.iter().enumerate() {
        let (x, z) = (i % n, i / n);
        let lake = o != 0 && water.bodies[o as usize - 1].kind != WaterKind::River;
        // Only the samples of the shore reach dry ground.
        if !lake || x < NEAR || z < NEAR || x + NEAR >= n || z + NEAR >= n {
            continue;
        }
        if [i - 1, i + 1, i - n, i + n]
            .iter()
            .all(|&j| water.owner[j] != 0)
        {
            continue;
        }
        for zz in z - NEAR..=z + NEAR {
            near[zz * n + x - NEAR..=zz * n + x + NEAR].fill(true);
        }
    }
    for i in (0..n * (n - 1)).filter(|i| i % n + 1 < n) {
        let four = [i, i + 1, i + n, i + n + 1];
        if four.iter().any(|&j| !near[j] || water.owner[j] != 0) {
            continue;
        }
        let [a, b, c, d] = four.map(|j| h.data[j]);
        let (x, z) = ((i % n) as f32 + 0.5, (i / n) as f32 + 0.5);
        see(
            (a - b - c + d).abs(),
            (x - half) * h.spacing,
            (z - half) * h.spacing,
        );
    }
}

/// Gives how much each sample of a lake is less deep than 0.3 m where a
/// river comes in, 3 m or more from dry ground: there the lake looks like
/// bare ground.
fn dry_mouths(g: &GameZone, mut see: impl FnMut(f32, f32, f32)) {
    const FAR: usize = 3;
    let (water, h) = (&g.zone.water, &g.zone.heights);
    let (n, half) = (h.size, h.size as f32 * 0.5);
    for i in FAR * n..(n - FAR) * n {
        let (x, z) = (i % n, i / n);
        let o = water.owner[i] as usize;
        if o == 0 || g.zone.riverbed[i] == 0 || x < FAR || x + FAR >= n {
            continue;
        }
        let b = &water.bodies[o - 1];
        let depth = b.level - h.data[i];
        if b.kind == WaterKind::River || depth > 0.3 {
            continue;
        }
        let dry = |zz: usize| water.owner[zz * n + x - FAR..=zz * n + x + FAR].contains(&0);
        if !(z - FAR..=z + FAR).any(dry) {
            see(
                0.3 - depth,
                (x as f32 - half) * h.spacing,
                (z as f32 - half) * h.spacing,
            );
        }
    }
}

/// Gives how much each dry sample near water is over the mean of its four
/// neighbours: a sharp crest. Where it crosses the grid at an angle, it has
/// teeth.
fn rim_crests(g: &GameZone, mut see: impl FnMut(f32, f32, f32)) {
    const NEAR: usize = 5;
    let (water, h) = (&g.zone.water, &g.zone.heights);
    let (n, half) = (h.size, h.size as f32 * 0.5);
    let y = &h.data;
    for i in n..n * (n - 1) {
        let (x, z) = (i % n, i / n);
        if water.owner[i] != 0 || x < NEAR || z < NEAR || x + NEAR >= n || z + NEAR >= n {
            continue;
        }
        let over = y[i] - 0.25 * (y[i - 1] + y[i + 1] + y[i - n] + y[i + n]);
        let wet = |j: usize| water.owner[j] != 0;
        // The first row is the shore, with rules of its own.
        if over < 0.3 || [i - 1, i + 1, i - n, i + n].into_iter().any(wet) {
            continue;
        }
        if (z - NEAR..=z + NEAR).any(|zz| (zz * n + x - NEAR..=zz * n + x + NEAR).any(wet)) {
            see(
                over,
                (x as f32 - half) * h.spacing,
                (z as f32 - half) * h.spacing,
            );
        }
    }
}

pub(super) fn run(
    g: &GameZone,
    facts: &mut Vec<(&'static str, String)>,
) -> Vec<(&'static str, Finding)> {
    let water = &g.zone.water;
    let heights = &g.zone.heights;
    let mut short = Acc::new("water_edge_short");
    let mut short_river = Acc::new("water_edge_short_river");
    let mut hole = Acc::new("river_hole");
    let mut over = Acc::new("water_edge_over");
    let mut bank = Acc::new("water_over_bank");
    let mut hangs = Acc::new("water_hangs");
    let mut air = Acc::new("water_end_in_air");
    let mut steps = Acc::new("water_end_steps");
    let mut jag = Acc::new("water_shore_jag");
    let mut step = Acc::new("water_step");
    let mut blend = Acc::new("water_colour_edge");
    let mut floor = Acc::new("lake_floor_wall");
    let mut ribs = Acc::new("bank_ribs");
    let mut rims = Acc::new("rim_crest");
    let mut mouths = Acc::new("lake_mouth_dry");
    let mut query = Acc::new("water_query");
    let mut wall = Acc::new("river_on_wall");
    if water.owner.is_empty() {
        facts.push(("water", "none".into()));
        return vec![
            short.finish(),
            short_river.finish(),
            hole.finish(),
            over.finish(),
            bank.finish(),
            hangs.finish(),
            air.finish(),
            steps.finish(),
            jag.finish(),
            step.finish(),
            blend.finish(),
            floor.finish(),
            ribs.finish(),
            rims.finish(),
            mouths.finish(),
            query.finish(),
            wall.finish(),
        ];
    }
    let size = heights.size;
    let spacing = heights.spacing;
    let half = size as f32 * 0.5;
    let world = |i: usize| ((i % size) as f32 - half) * spacing;
    let world_z = |i: usize| ((i / size) as f32 - half) * spacing;
    let tiles = build_meshes(water, heights, &MeshParams::default());
    let triangles: usize = tiles.iter().map(TileMesh::triangles).sum();
    for t in &tiles {
        for tri in t
            .indices
            .chunks_exact(3)
            .chain(t.deep_indices.chunks_exact(3))
        {
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let (a, b) = (tri[a] as usize, tri[b] as usize);
                let (p, q) = (t.positions[a], t.positions[b]);
                let run = (p[0] - q[0]).hypot(p[2] - q[2]).max(1.0);
                let (c, d) = (t.colours[a], t.colours[b]);
                let part = |k: usize| (srgb(c[k]) - srgb(d[k])).abs() / run;
                blend.see(part(0).max(part(1)).max(part(2)), || Place {
                    x: p[0],
                    z: p[2],
                    note: format!("two waters at y {:.1}", p[1]),
                });
            }
        }
    }
    floor_walls(g, |run, x, z| {
        floor.see(run, || Place {
            x,
            z,
            note: "straight along the grid".into(),
        });
    });
    bank_ribs(g, |twist, x, z| {
        ribs.see(twist, || Place {
            x,
            z,
            note: "beside a lake or a pond".into(),
        });
    });
    dry_mouths(g, |short, x, z| {
        mouths.see(short, || Place {
            x,
            z,
            note: "in the bed of a river".into(),
        });
    });
    rim_crests(g, |over, x, z| {
        rims.see(over, || Place {
            x,
            z,
            note: "beside water".into(),
        });
    });
    let rivers = water
        .bodies
        .iter()
        .filter(|b| b.kind == WaterKind::River)
        .count();
    facts.push((
        "water",
        format!(
            "{} bodies ({} rivers), {} tiles, {} triangles",
            water.bodies.len(),
            rivers,
            tiles.len(),
            triangles
        ),
    ));

    let ground = &heights.data;
    let shown = draw(&tiles, size, spacing, ground);
    // The true level at each wet sample.
    let mut true_level = vec![f32::NEG_INFINITY; size * size];
    for (i, &o) in water.owner.iter().enumerate() {
        if o != 0 && water.bodies[o as usize - 1].kind != WaterKind::River {
            true_level[i] = water.bodies[o as usize - 1].level;
        }
    }
    for (&s, &l) in water.river_samples.iter().zip(&water.river_sample_level) {
        true_level[s as usize] = l;
    }
    let wet: Vec<bool> = (0..size * size)
        .map(|i| true_level[i] - ground[i] > PARAMS.visible_depth_m)
        .collect();
    let visible: Vec<bool> = shown.level.iter().map(|&l| l.is_finite()).collect();
    let note = |i: usize| {
        let name = match water.owner[i] {
            0 => "dry".to_string(),
            id => {
                let b = &water.bodies[id as usize - 1];
                format!("{} #{}", b.kind.name(), b.number)
            }
        };
        format!("{name}, ground {:.2} m", ground[i])
    };

    // The waterfall meshes draw the river where the water mesh has no quad:
    // the samples near a fall path are not checked for a short edge.
    let mut near_fall = vec![false; size * size];
    for f in &water.falls {
        let reach = f.width_m * 0.5 + 3.0;
        for pair in f.path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = ((b[0] - a[0]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
            let n = (len / spacing).ceil().max(1.0) as usize;
            for s in 0..=n {
                let t = s as f32 / n as f32;
                let (x, z) = (a[0] + (b[0] - a[0]) * t, a[2] + (b[2] - a[2]) * t);
                let r = (reach / spacing).ceil() as isize;
                let (cx, cz) = (
                    (x / spacing + half).round() as isize,
                    (z / spacing + half).round() as isize,
                );
                for dz in -r..=r {
                    for dx in -r..=r {
                        let (px, pz) = (cx + dx, cz + dz);
                        if px >= 0 && pz >= 0 && (px as usize) < size && (pz as usize) < size {
                            near_fall[pz as usize * size + px as usize] = true;
                        }
                    }
                }
            }
        }
    }

    // The sheet also draws the steep water above and below the path of a
    // fall. The rule `fall_hole` checks that no hole is left there.
    for f in &water.falls {
        for p in &f.course.pts {
            let r = ((p.half + p.pool + 3.0) / spacing).ceil() as isize;
            let (cx, cz) = (
                (p.x / spacing + half).round() as isize,
                (p.z / spacing + half).round() as isize,
            );
            for (dx, dz) in (-r..=r).flat_map(|a| (-r..=r).map(move |b| (a, b))) {
                let (px, pz) = (cx + dx, cz + dz);
                if px < 0 || pz < 0 || px as usize >= size || pz as usize >= size {
                    continue;
                }
                let i = pz as usize * size + px as usize;
                near_fall[i] = near_fall[i] || f.covers(world(i), world_z(i), 1.0);
            }
        }
    }

    // The obstacle pits are dug after the water is made. The water rules look
    // away from them (`obstacle_in_water` counts them).
    let mut pit = vec![false; size * size];
    for o in &g.obstacles {
        if let Kind::AshCrust { radius, .. } | Kind::SinkingSand { radius, .. } = o.kind {
            let reach = radius + PARAMS.pit_margin_m;
            let r = (reach / spacing).ceil() as isize;
            let (cx, cz) = (
                (o.pos[0] / spacing + half).round() as isize,
                (o.pos[2] / spacing + half).round() as isize,
            );
            for dz in -r..=r {
                for dx in -r..=r {
                    let (px, pz) = (cx + dx, cz + dz);
                    if (dx * dx + dz * dz) as f32 * spacing * spacing <= reach * reach
                        && px >= 0
                        && pz >= 0
                        && (px as usize) < size
                        && (pz as usize) < size
                    {
                        pit[pz as usize * size + px as usize] = true;
                    }
                }
            }
        }
        // The trench of the stepping stones is dug after the water too.
        if let Kind::SteppingStones {
            half_length,
            half_width,
            ..
        } = o.kind
        {
            let m = PARAMS.pit_margin_m;
            let r = ((half_length + half_width + m) / spacing).ceil() as isize;
            let (cx, cz) = (
                (o.pos[0] / spacing + half).round() as isize,
                (o.pos[2] / spacing + half).round() as isize,
            );
            for dz in -r..=r {
                for dx in -r..=r {
                    let (px, pz) = (cx + dx, cz + dz);
                    if px < 0 || pz < 0 || px as usize >= size || pz as usize >= size {
                        continue;
                    }
                    let (rx, rz) = (dx as f32 * spacing, dz as f32 * spacing);
                    let across = (rx * o.dir[0] + rz * o.dir[1]).abs();
                    let along = (-rx * o.dir[1] + rz * o.dir[0]).abs();
                    if across <= half_width + m && along <= half_length + m {
                        pit[pz as usize * size + px as usize] = true;
                    }
                }
            }
        }
    }

    let to_visible = distance_map(&visible, size);
    let to_wet = distance_map(&wet, size);
    let max_d = PARAMS.max_distance_m / spacing;

    for z in 1..size - 1 {
        for x in 1..size - 1 {
            let i = z * size + x;
            if wet[i] && !near_fall[i] && !pit[i] {
                let edge = !wet[i - 1] || !wet[i + 1] || !wet[i - size] || !wet[i + size];
                if edge {
                    let d = to_visible[i].min(max_d) * spacing;
                    let river = water.bodies[water.owner[i] as usize - 1].kind == WaterKind::River;
                    let acc = if river { &mut short_river } else { &mut short };
                    acc.see(d, || Place {
                        x: world(i),
                        z: world_z(i),
                        note: note(i),
                    });
                } else if !visible[i]
                    && water.bodies[water.owner[i] as usize - 1].kind == WaterKind::River
                {
                    // A hole inside a river: the edge rule above does not
                    // see it (Mikey, 2026-11-29: the water floated with
                    // nothing under it).
                    let d = to_visible[i].min(max_d) * spacing;
                    hole.see(d, || Place {
                        x: world(i),
                        z: world_z(i),
                        note: note(i),
                    });
                }
            }
            if visible[i] && !wet[i] && !pit[i] {
                let depth = shown.level[i] - ground[i];
                let d = to_wet[i].min(max_d) * spacing;
                over.see(d, || Place {
                    x: world(i),
                    z: world_z(i),
                    note: format!(
                        "water {depth:.2} m deep over ground that the data calls dry, ground {:.2} m",
                        ground[i]
                    ),
                });
                bank.see(depth, || Place {
                    x: world(i),
                    z: world_z(i),
                    note: format!("{d:.1} m from the wet samples, ground {:.2} m", ground[i]),
                });
            }
        }
    }

    // A vertex whose water is deeper than the deepest place of its body.
    // The basin finds the deepest place on the drainage grid (each second
    // sample), so the lowest ground next to that sample can be a little
    // lower. The deepest place is the lowest ground within 2 samples of
    // it. Water over ground lower than that is still a fault: the water
    // reaches past its basin.
    let deepest: Vec<f32> = water
        .bodies
        .iter()
        .map(|b| {
            if b.kind == WaterKind::River {
                return b.max_depth_m;
            }
            let (x, z) = (b.deepest_sample.0 as isize, b.deepest_sample.1 as isize);
            let mut d = b.max_depth_m;
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let (px, pz) = (x + dx, z + dz);
                    if px < 0 || pz < 0 || px as usize >= size || pz as usize >= size {
                        continue;
                    }
                    let i = pz as usize * size + px as usize;
                    if !pit[i] && water.owner[i] as usize == b.number as usize + 1 {
                        d = d.max(b.level - ground[i]);
                    }
                }
            }
            d
        })
        .collect();
    for t in &tiles {
        for (p, uv) in t.positions.iter().zip(&t.uvs) {
            let (sx, sz) = (
                ((p[0] / spacing + half).round() as usize).min(size - 1),
                ((p[2] / spacing + half).round() as usize).min(size - 1),
            );
            let i = sz * size + sx;
            let id = water.owner[i];
            if id == 0 || pit[i] {
                continue;
            }
            let body = &water.bodies[id as usize - 1];
            let deep = deepest[id as usize - 1];
            hangs.see(uv[0] - deep, || Place {
                x: p[0],
                z: p[2],
                note: format!(
                    "{} #{}: depth {:.2} m, deepest {deep:.2} m",
                    body.kind.name(),
                    body.number,
                    uv[0],
                ),
            });
        }
    }
    // The drawn surface itself: its outer edge, its joints and its level.
    let sample_at = |x: f32, z: f32| -> usize {
        let f = |v: f32| ((v / spacing + half).round().max(0.0) as usize).min(size - 1);
        f(z) * size + f(x)
    };
    // The vertices of two tiles are not shared: a side has the bits of its
    // two places as its key.
    type Side = ([u32; 2], [u32; 2]);
    let mut sides: std::collections::HashMap<Side, (u32, [[f32; 3]; 2])> =
        std::collections::HashMap::new();
    let mut shore: Vec<[[f32; 3]; 2]> = Vec::new();
    let border = (half - 2.0) * spacing;
    for t in &tiles {
        for tri in t
            .indices
            .chunks_exact(3)
            .chain(t.deep_indices.chunks_exact(3))
        {
            let v = [tri[0], tri[1], tri[2]].map(|i| t.positions[i as usize]);
            let uv = [tri[0], tri[1], tri[2]].map(|i| t.uvs[i as usize]);
            let own = [tri[0], tri[1], tri[2]].map(|i| t.flows[i as usize]);
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                let bits = |p: [f32; 3]| [p[0].to_bits(), p[2].to_bits()];
                let (ka, kb) = (bits(a), bits(b));
                let key = if ka < kb { (ka, kb) } else { (kb, ka) };
                sides.entry(key).or_insert((0, [a, b])).0 += 1;
                // The joint of a river with other water.
                let (ia, ib) = (sample_at(a[0], a[2]), sample_at(b[0], b[2]));
                let (oa, ob) = (water.owner[ia], water.owner[ib]);
                if oa != 0 && ob != 0 && oa != ob && own[0][1] < 500.0 && !near_fall[ia] {
                    let run = (b[0] - a[0]).hypot(b[2] - a[2]);
                    step.see((a[1] - b[1]).abs() - 0.5 * run, || Place {
                        x: a[0],
                        z: a[2],
                        note: note(ia),
                    });
                }
            }
            // The shore on this triangle: the line where the sheet goes into
            // the ground (what the player sees).
            let mut cut: Vec<[f32; 3]> = Vec::new();
            for k in 0..3 {
                let (p, q) = (k, (k + 1) % 3);
                // From the same end in both triangles of a side, so that the
                // two give the same place.
                let (p, q) = if v[p][0] < v[q][0] || (v[p][0] == v[q][0] && v[p][2] < v[q][2]) {
                    (p, q)
                } else {
                    (q, p)
                };
                let at = |s: f32| [0, 1, 2].map(|c| v[p][c] + (v[q][c] - v[p][c]) * s);
                let over = |s: f32| {
                    let m = at(s);
                    m[1] - heights.sample_world(m[0], m[2]) > 0.0
                };
                let first = over(0.0);
                if first != over(1.0) {
                    let (mut lo, mut hi) = (0.0f32, 1.0f32);
                    for _ in 0..12 {
                        let mid = (lo + hi) * 0.5;
                        if over(mid) == first {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    cut.push(at((lo + hi) * 0.5));
                }
            }
            if let [a, b] = cut[..] {
                let i = sample_at((a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5);
                if a != b && !near_fall[i] && !pit[i] && a[0].abs() < border && a[2].abs() < border
                {
                    shore.push([a, b]);
                }
            }
            let mid = |f: &dyn Fn(usize) -> f32| (f(0) + f(1) + f(2)) / 3.0;
            let (x, y, z) = (mid(&|k| v[k][0]), mid(&|k| v[k][1]), mid(&|k| v[k][2]));
            let i = sample_at(x, z);
            // A cut can leave a triangle with two equal corners: nobody can
            // see it, and its level says nothing about the sheet.
            let area = 0.5
                * ((v[1][0] - v[0][0]) * (v[2][2] - v[0][2])
                    - (v[1][2] - v[0][2]) * (v[2][0] - v[0][0]))
                    .abs();
            if area > 1e-3
                && mid(&|k| uv[k][0]) > 0.05
                && !pit[i]
                && y - heights.sample_world(x, z) > 0.05
            {
                let d = water
                    .at(heights, x, z)
                    .map_or(PARAMS.max_distance_m, |h| (h.level - y).abs());
                query.see(d, || Place {
                    x,
                    z,
                    note: note(i),
                });
            }
        }
    }
    // The river mesh leaves out each triangle with a corner that the sheet of
    // a fall draws: the joint is one side of a cell from there.
    let mut sheet = vec![false; size * size];
    for (&s, &f) in water.river_samples.iter().zip(&water.river_sample_fall) {
        sheet[s as usize] = f;
    }
    let to_sheet = distance_map(&sheet, size);
    let lines = cover_lines(water, &MeshParams::default());
    for (n, [a, b]) in sides.into_values() {
        if n != 1 {
            continue;
        }
        let m = [0, 1, 2].map(|k| (a[k] + b[k]) * 0.5);
        let i = sample_at(m[0], m[2]);
        if pit[i] || m[0].abs() > border || m[2].abs() > border {
            continue;
        }
        let up = [a, b, m]
            .iter()
            .map(|p| p[1] - heights.cell_low_world(p[0], p[2]))
            .fold(f32::MIN, f32::max)
            .min(m[1] - heights.sample_world(m[0], m[2]) + 0.05);
        if near_fall[i] || to_sheet[i] * spacing <= JOINT_M {
            // Under the ground nobody sees the edge.
            let off = if up > 0.12 {
                lines
                    .iter()
                    .map(|l| line_distance([m[0], m[2]], l))
                    .fold(PARAMS.max_distance_m, f32::min)
                    .min((to_sheet[i].min(max_d) * spacing - JOINT_M).max(0.0))
            } else {
                0.0
            };
            steps.see(off, || Place {
                x: m[0],
                z: m[2],
                note: note(i),
            });
            continue;
        }
        air.see(up, || Place {
            x: m[0],
            z: m[2],
            note: note(i),
        });
    }
    // The ground runs down to a river from one side at least.
    let in_fall: HashSet<u32> = water.falls.iter().flat_map(|f| f.cells.clone()).collect();
    for (k, c) in water.river_cells.iter().enumerate() {
        let Some(to) = water.river_cells.get(c.next as usize) else {
            continue;
        };
        let (dx, dz) = (to.at[0] - c.at[0], to.at[1] - c.at[1]);
        let l = dx.hypot(dz);
        if l < 0.1 || in_fall.contains(&(k as u32)) {
            continue;
        }
        let out = (c.width_m * 0.5 + WALL_M) / l;
        let side = |s: f32| heights.sample_world(c.at[0] - dz * out * s, c.at[1] + dx * out * s);
        let over = (c.level - side(1.0).max(side(-1.0))).max(0.0);
        wall.see(over, || Place {
            x: c.at[0],
            z: c.at[1],
            note: note(sample_at(c.at[0], c.at[1])),
        });
    }
    for (value, at) in jags(&shore) {
        jag.see(value, || Place {
            x: at[0],
            z: at[1],
            note: note(sample_at(at[0], at[1])),
        });
    }
    vec![
        short.finish(),
        short_river.finish(),
        hole.finish(),
        over.finish(),
        bank.finish(),
        hangs.finish(),
        air.finish(),
        steps.finish(),
        jag.finish(),
        step.finish(),
        blend.finish(),
        floor.finish(),
        ribs.finish(),
        rims.finish(),
        mouths.finish(),
        query.finish(),
        wall.finish(),
    ]
}

/// The distance from a point to a segment on the ground plan.
fn line_distance(q: [f32; 2], l: &[[f32; 2]; 2]) -> f32 {
    let (dx, dz) = (l[1][0] - l[0][0], l[1][1] - l[0][1]);
    let (px, pz) = (q[0] - l[0][0], q[1] - l[0][1]);
    let t = ((px * dx + pz * dz) / (dx * dx + dz * dz).max(1e-9)).clamp(0.0, 1.0);
    (px - dx * t).hypot(pz - dz * t)
}

/// The side of the river mesh at the sheet of a fall is this far from the
/// samples of the sheet, in metres (the diagonal of a cell).
const JOINT_M: f32 = 1.42;

/// The window of the jag rule, in metres.
const JAG_WINDOW_M: f32 = 6.0;
/// A tooth lower than this does not count, in metres: the line is made
/// simpler by this much first (Douglas and Peucker).
const JAG_TOOTH_M: f32 = 0.18;

/// Measures the saw teeth of the shore lines. The sides are joined to lines
/// and cleaned of detail under `JAG_TOOTH_M`. In each window the turns to
/// the left and to the right are added up: the smaller sum, times 2, in half
/// turns, is the part that cancels. A line that goes round a bay turns one
/// way only.
fn jags(sides: &[[[f32; 3]; 2]]) -> Vec<(f32, [f32; 2])> {
    use std::collections::HashMap;
    let key = |p: [f32; 3]| [p[0].to_bits(), p[2].to_bits()];
    let mut at: HashMap<[u32; 2], Vec<usize>> = HashMap::new();
    let mut order: Vec<usize> = (0..sides.len()).collect();
    order.sort_by_key(|&i| (key(sides[i][0]), key(sides[i][1])));
    for &i in &order {
        for p in sides[i] {
            at.entry(key(p)).or_default().push(i);
        }
    }
    let mut used = vec![false; sides.len()];
    let mut out = Vec::new();
    for &start in &order {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut line = std::collections::VecDeque::from([sides[start][0], sides[start][1]]);
        for front in [false, true] {
            loop {
                let end = if front { line[0] } else { line[line.len() - 1] };
                let Some(&i) = at[&key(end)].iter().find(|&&i| !used[i]) else {
                    break;
                };
                used[i] = true;
                let next = if key(sides[i][0]) == key(end) {
                    sides[i][1]
                } else {
                    sides[i][0]
                };
                if front {
                    line.push_front(next);
                } else {
                    line.push_back(next);
                }
            }
        }
        let line: Vec<[f32; 2]> = line.iter().map(|p| [p[0], p[2]]).collect();
        let line = simpler(&line, JAG_TOOTH_M);
        if line.len() < 4 {
            continue;
        }
        let mut turns: Vec<(f32, f32, [f32; 2])> = Vec::new();
        let mut run = 0.0f32;
        for w in line.windows(3) {
            let (a, b) = (
                [w[1][0] - w[0][0], w[1][1] - w[0][1]],
                [w[2][0] - w[1][0], w[2][1] - w[1][1]],
            );
            run += a[0].hypot(a[1]);
            let turn = (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]);
            turns.push((run, turn, w[1]));
        }
        let mut lo = 0;
        for hi in 0..turns.len() {
            while turns[hi].0 - turns[lo].0 > JAG_WINDOW_M {
                lo += 1;
            }
            let (left, right) = turns[lo..=hi].iter().fold((0.0f32, 0.0f32), |s, t| {
                (s.0 + t.1.max(0.0), s.1 - t.1.min(0.0))
            });
            out.push((left.min(right) * 2.0 / std::f32::consts::PI, turns[hi].2));
        }
    }
    out
}

/// Makes a line simpler: points nearer to it than `most` go (Douglas and
/// Peucker).
fn simpler(line: &[[f32; 2]], most: f32) -> Vec<[f32; 2]> {
    let mut keep = vec![false; line.len()];
    let last = line.len() - 1;
    keep[0] = true;
    keep[last] = true;
    let mut stack = vec![(0, last)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (p, q) = (line[a], line[b]);
        let (dx, dz) = (q[0] - p[0], q[1] - p[1]);
        let len2 = dx * dx + dz * dz;
        let far = |r: [f32; 2]| {
            let t = if len2 > 1e-9 {
                (((r[0] - p[0]) * dx + (r[1] - p[1]) * dz) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (r[0] - p[0] - dx * t).hypot(r[1] - p[1] - dz * t)
        };
        let (mut best, mut d) = (a, most);
        for (k, &r) in line.iter().enumerate().take(b).skip(a + 1) {
            if far(r) > d {
                d = far(r);
                best = k;
            }
        }
        if best != a {
            keep[best] = true;
            stack.push((a, best));
            stack.push((best, b));
        }
    }
    line.iter()
        .zip(&keep)
        .filter(|(_, &k)| k)
        .map(|(p, _)| *p)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saw_tooth_shore_is_found_and_a_bay_is_not() {
        let line = |f: &dyn Fn(f32) -> [f32; 2]| -> f32 {
            let p: Vec<[f32; 3]> = (0..60)
                .map(|k| {
                    let q = f(k as f32);
                    [q[0], 0.0, q[1]]
                })
                .collect();
            let s: Vec<[[f32; 3]; 2]> = p.windows(2).map(|w| [w[0], w[1]]).collect();
            jags(&s).iter().map(|j| j.0).fold(0.0, f32::max)
        };
        let tooth = line(&|k| [k * 0.7, if k as i32 % 2 == 0 { 0.0 } else { 0.7 }]);
        assert!(tooth > 2.0, "saw tooth {tooth}");
        let stairs = line(&|k| [(k / 2.0).floor(), ((k + 1.0) / 2.0).floor()]);
        assert!(stairs > 2.0, "stairs {stairs}");
        let bay = line(&|k| [8.0 * (k * 0.05).cos(), 8.0 * (k * 0.05).sin()]);
        assert!(bay < 0.1, "bay {bay}");
        let wave = line(&|k| [k * 0.7, 1.0 * (k * 0.35).sin()]);
        assert!(wave < 1.0, "wave {wave}");
    }

    #[test]
    fn distance_map_is_exact() {
        let size = 16;
        let mut src = vec![false; size * size];
        src[5 * size + 5] = true;
        let d = distance_map(&src, size);
        assert!((d[5 * size + 5]).abs() < 1e-6);
        assert!((d[5 * size + 9] - 4.0).abs() < 1e-4);
        assert!((d[8 * size + 9] - 5.0).abs() < 1e-4);
        let none = distance_map(&vec![false; size * size], size);
        assert!(none[0] > 1e5);
    }
}

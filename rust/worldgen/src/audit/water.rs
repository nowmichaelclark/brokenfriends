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
use crate::water_mesh::{build_meshes, MeshParams, TileMesh};
use rayon::prelude::*;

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
    if water.owner.is_empty() {
        facts.push(("water", "none".into()));
        return vec![
            short.finish(),
            short_river.finish(),
            hole.finish(),
            over.finish(),
            bank.finish(),
            hangs.finish(),
        ];
    }
    let size = heights.size;
    let spacing = heights.spacing;
    let half = size as f32 * 0.5;
    let world = |i: usize| ((i % size) as f32 - half) * spacing;
    let world_z = |i: usize| ((i / size) as f32 - half) * spacing;
    let tiles = build_meshes(water, heights, &MeshParams::default());
    let triangles: usize = tiles.iter().map(TileMesh::triangles).sum();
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
    vec![
        short.finish(),
        short_river.finish(),
        hole.finish(),
        over.finish(),
        bank.finish(),
        hangs.finish(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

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

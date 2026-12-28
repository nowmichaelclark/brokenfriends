//! The rock form rules: forms that float, have holes, stand in water or
//! reach into the room of a cave mouth or the start point, and the
//! triangle budget.

use super::{Acc, Finding, Place};
use crate::fingerprint::GameZone;
use crate::rocks::mesh::{far_mesh, near_mesh, Ground};
use crate::rocks::sdf::{cross, dot, length, scale, sub, V3};
use crate::rocks::Rocks;
use rayon::prelude::*;
use std::collections::HashMap;

pub(super) fn run(
    g: &GameZone,
    rocks: &Rocks,
    facts: &mut Vec<(&'static str, String)>,
) -> Vec<(&'static str, Finding)> {
    let zone = &g.zone;
    let h = &zone.heights;
    facts.push(("rocks", rocks.style.summary()));
    let colours = zone.ground_colours_in(&g.recipe.looks.ground);
    let ground = Ground {
        heights: h,
        colours: &colours,
    };
    let meshes: Vec<_> = rocks
        .forms
        .par_iter()
        .map(|f| {
            let (look, palette) = (&rocks.style.look, &rocks.style.palette);
            let near = near_mesh(f, look, palette, &ground);
            let far = far_mesh(f, look, palette, &ground, &near);
            (near, far)
        })
        .collect();
    let mut float = Acc::new("rock_float");
    let mut open = Acc::new("rock_open_edges");
    let mut wet = Acc::new("rock_wet");
    let mut keep = Acc::new("rock_keep_out");
    let mut tris = Acc::new("rock_triangles");
    let mut gap = Acc::new("rock_foot_gap");
    let mut lost = Acc::new("rock_lost_part");
    let mut step = Acc::new("rock_far_step");
    let mut seam = Acc::new("rock_seam");
    let mut turn = Acc::new("rock_foot_light");
    let mut buried = Acc::new("rock_buried");
    let mut total = 0usize;
    let (sx, sz) = zone.start_point();
    for (f, (m, far)) in rocks.forms.iter().zip(&meshes) {
        let at = |note: String| Place {
            x: f.origin[0],
            z: f.origin[2],
            note: format!("{} {}: {note}", f.kind.name(), f.number),
        };
        total += m.triangles();
        for part in m.parts() {
            let low = part
                .iter()
                .map(|&i| {
                    let p = m.positions[i as usize];
                    p[1] - h.sample_world(p[0], p[2])
                })
                .fold(f32::INFINITY, f32::min);
            float.see(low, || at(format!("{} vertices", part.len())));
        }
        let edges = m.open_edges();
        open.see(edges as f32, || at(format!("{} triangles", m.triangles())));
        let wet_feet = m
            .positions
            .iter()
            .filter(|p| {
                let g = h.sample_world(p[0], p[2]);
                p[1] > g - 0.2 && p[1] < g + 1.0 && zone.water.body_at(p[0], p[2]).is_some()
            })
            .count();
        // The towers of a lake stand in it.
        if f.kind != crate::rocks::Kind::Towers {
            wet.see(wet_feet as f32, || at("wet foot".into()));
        }
        for (k, foot) in f.feet.iter().enumerate() {
            let w = f.to_world([foot[0], 0.0, foot[1]]);
            let p = [w[0], h.sample_world(w[0], w[2]) - 0.3, w[2]];
            let d = f.shape(&rocks.style.look, p, f.voxel_m);
            gap.see(d.max(0.0), || at(format!("foot {k}")));
        }
        lost.see(m.loose_biggest_m, || {
            at(format!("{} parts dropped", m.loose_parts))
        });
        // Both ways: a part can go away in the far mesh, or come.
        let above = |p: V3| p[1] - h.sample_world(p[0], p[2]);
        let gone = most_away(&m.positions, above, &far.positions, &far.indices);
        let new = most_away(&far.positions, above, &m.positions, &m.indices);
        let (move_m, p) = if gone.0 > new.0 { gone } else { new };
        step.see(move_m, || {
            at(format!(
                "far voxel {:.2} m, {} {:.1} m over the ground, local {:.1?}",
                far.voxel_m,
                if gone.0 > new.0 { "gone" } else { "new" },
                above(p),
                f.to_local(p)
            ))
        });
        let line = m
            .positions
            .iter()
            .zip(&m.colours)
            .filter(|(p, _)| (p[1] - h.sample_world(p[0], p[2])).abs() < 0.05)
            .map(|(_, c)| c[3])
            .fold(0.0, f32::max);
        // The angle between a face and its drawn normal near the ground, as
        // the part of the faces with more than 45 degrees.
        let (mut faces, mut bad) = (0u32, 0u32);
        for t in m.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| t[k] as usize);
            let q = [a, b, c].map(|i| m.positions[i]);
            let up = q.map(above);
            if up.iter().any(|u| *u < -0.3) && up.iter().all(|u| *u < 0.0) || up[0] > 1.0 {
                continue;
            }
            let n = cross(sub(q[2], q[0]), sub(q[1], q[0]));
            let l = length(n);
            if l < 1e-6 {
                continue;
            }
            faces += 1;
            let worst = [a, b, c]
                .iter()
                .map(|&i| dot(m.normals[i], n) / l)
                .fold(1.0, f32::min);
            bad += u32::from(worst < 0.707);
        }
        turn.see(100.0 * bad as f32 / faces.max(1) as f32, || {
            at(format!("{bad} of {faces} faces at the foot"))
        });
        seam.see(line, || at("on the ground line".into()));
        let near_top = m.positions.iter().map(|p| above(*p)).fold(0.0, f32::max);
        buried.see((0.75 - near_top).max(0.0), || {
            at(format!("{near_top:.2} m over the ground"))
        });
        // The room of the start point and of each mouth.
        let mut overlap = 0.0f32;
        let mut what = String::from("none");
        let d = ((f.origin[0] - sx).powi(2) + (f.origin[2] - sz).powi(2)).sqrt();
        let o = 40.0 - (d - f.reach_m);
        if o > overlap {
            overlap = o;
            what = "start".into();
        }
        for mo in g.caves.mouths() {
            let d = ((f.origin[0] - mo.pos[0]).powi(2) + (f.origin[2] - mo.pos[2]).powi(2)).sqrt();
            let o = mo.exempt_radius_m + mo.radius_m + 8.0 - (d - f.reach_m);
            if o > overlap {
                overlap = o;
                what = format!("mouth at ({:.0}, {:.0})", mo.pos[0], mo.pos[2]);
            }
        }
        keep.see(overlap, || at(what.clone()));
    }
    let (fx, fz) = (sx, sz);
    tris.see(total as f32 / 1000.0, || Place {
        x: fx,
        z: fz,
        note: format!("{} forms", rocks.forms.len()),
    });
    facts.push((
        "rock forms",
        format!("{} forms, {} near triangles", rocks.forms.len(), total),
    ));
    vec![
        float.finish(),
        open.finish(),
        wet.finish(),
        keep.finish(),
        tris.finish(),
        gap.finish(),
        lost.finish(),
        step.finish(),
        seam.finish(),
        turn.finish(),
        buried.finish(),
    ]
}

/// The distance from a point to a triangle.
fn to_triangle(p: V3, [a, b, c]: [V3; 3]) -> f32 {
    let edge = |a: V3, b: V3| {
        let (ab, ap) = (sub(b, a), sub(p, a));
        let t = (dot(ap, ab) / dot(ab, ab).max(1e-9)).clamp(0.0, 1.0);
        length(sub(ap, scale(ab, t)))
    };
    let n = cross(sub(b, a), sub(c, a));
    let inside = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(a, b)| dot(cross(sub(b, a), sub(p, a)), n) >= 0.0);
    if inside && dot(n, n) > 1e-12 {
        return dot(sub(p, a), n).abs() / length(n);
    }
    edge(a, b).min(edge(b, c)).min(edge(c, a))
}

/// The most that a vertex of one mesh (only those more than 0.5 m over the ground) is
/// away from the surface of another mesh, and its place. The ground is a
/// surface too: a stone of 0.5 m that goes away changes the picture by
/// 0.5 m (`above` gives the height over the ground).
fn most_away(from: &[V3], above: impl Fn(V3) -> f32, to: &[V3], indices: &[u32]) -> (f32, V3) {
    const CELL_M: f32 = 3.0;
    let cell = |v: f32| (v / CELL_M).floor() as i32;
    let tris: Vec<[V3; 3]> = indices
        .chunks_exact(3)
        .map(|t| [0, 1, 2].map(|k| to[t[k] as usize]))
        .collect();
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        let lo = [0, 2].map(|k| cell(t[0][k].min(t[1][k]).min(t[2][k])));
        let hi = [0, 2].map(|k| cell(t[0][k].max(t[1][k]).max(t[2][k])));
        for x in lo[0]..=hi[0] {
            for z in lo[1]..=hi[1] {
                grid.entry((x, z)).or_default().push(i);
            }
        }
    }
    let mut most = (0.0f32, [0.0; 3]);
    for &p in from.iter().filter(|p| above(**p) > 0.5) {
        let (cx, cz) = (cell(p[0]), cell(p[2]));
        let mut best = f32::INFINITY;
        for x in cx - 1..=cx + 1 {
            for z in cz - 1..=cz + 1 {
                for &i in grid.get(&(x, z)).into_iter().flatten() {
                    best = best.min(to_triangle(p, tris[i]));
                }
            }
        }
        if best > CELL_M {
            // The cells round the point do not hold the nearest one.
            best = tris
                .iter()
                .map(|t| to_triangle(p, *t))
                .fold(f32::INFINITY, f32::min);
        }
        let best = best.min(above(p));
        if best > most.0 {
            most = (best, p);
        }
    }
    most
}

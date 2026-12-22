//! The rock form rules: forms that float, have holes, stand in water or
//! reach into the room of a cave mouth or the start point, and the
//! triangle budget.

use super::{Acc, Finding, Place};
use crate::fingerprint::GameZone;
use crate::heightmap::HeightMap;
use crate::rocks::mesh::{far_mesh, near_mesh, Ground, RockMesh};
use crate::rocks::Rocks;
use rayon::prelude::*;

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
            (
                near_mesh(f, look, palette, &ground),
                far_mesh(f, look, palette, &ground),
            )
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
        wet.see(wet_feet as f32, || at("wet foot".into()));
        for (k, foot) in f.feet.iter().enumerate() {
            let w = f.to_world([foot[0], 0.0, foot[1]]);
            let p = [w[0], h.sample_world(w[0], w[2]) - 0.3, w[2]];
            let d = f.shape(&rocks.style.look, p, f.voxel_m);
            gap.see(d.max(0.0), || at(format!("foot {k}")));
        }
        lost.see(m.loose_biggest_m, || {
            at(format!("{} parts dropped", m.loose_parts))
        });
        let (near_box, near_top) = over_ground(m, h);
        let (far_box, _) = over_ground(far, h);
        let move_m = near_box
            .iter()
            .zip(&far_box)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        step.see(move_m, || at(format!("far voxel {:.2} m", far.voxel_m)));
        let line = m
            .positions
            .iter()
            .zip(&m.colours)
            .filter(|(p, _)| (p[1] - h.sample_world(p[0], p[2])).abs() < 0.05)
            .map(|(_, c)| c[3])
            .fold(0.0, f32::max);
        seam.see(line, || at("on the ground line".into()));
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
        buried.finish(),
    ]
}

/// The box of the vertices more than 0.5 m over the ground (low X, Z, high
/// X, Y, Z), and the most height over the ground.
fn over_ground(m: &RockMesh, h: &HeightMap) -> ([f32; 5], f32) {
    let mut b = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut most = 0.0f32;
    for p in &m.positions {
        let above = p[1] - h.sample_world(p[0], p[2]);
        most = most.max(above);
        if above > 0.5 {
            b = [
                b[0].min(p[0]),
                b[1].min(p[2]),
                b[2].max(p[0]),
                b[3].max(p[1]),
                b[4].max(p[2]),
            ];
        }
    }
    if most <= 0.5 {
        b = [0.0; 5];
    }
    (b, most)
}

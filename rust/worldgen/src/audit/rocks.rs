//! The rock form rules: forms that float, have holes, stand in water or
//! reach into the room of a cave mouth or the start point, and the
//! triangle budget.

use super::{Acc, Finding, Place};
use crate::fingerprint::GameZone;
use crate::rocks::mesh::mesh_form;
use crate::rocks::place;
use rayon::prelude::*;

pub(super) fn run(
    g: &GameZone,
    facts: &mut Vec<(&'static str, String)>,
) -> Vec<(&'static str, Finding)> {
    let zone = &g.zone;
    let h = &zone.heights;
    let rocks = place(zone, Some(&g.caves), &g.obstacles, &g.recipe);
    facts.push(("rocks", rocks.style.summary()));
    let meshes: Vec<_> = rocks
        .forms
        .par_iter()
        .map(|f| mesh_form(f, &rocks.style.look, &rocks.style.palette, h, f.voxel_m))
        .collect();
    let mut float = Acc::new("rock_float");
    let mut open = Acc::new("rock_open_edges");
    let mut wet = Acc::new("rock_wet");
    let mut keep = Acc::new("rock_keep_out");
    let mut tris = Acc::new("rock_triangles");
    let mut total = 0usize;
    let (sx, sz) = zone.start_point();
    for (f, m) in rocks.forms.iter().zip(&meshes) {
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
    ]
}

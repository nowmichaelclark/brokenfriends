//! The start point rules.

use super::{Acc, Finding, Place};
use crate::cave_mesh::RimMap;
use crate::fingerprint::{GameZone, HOLE_BAND_CELLS, RIM_RING_CELLS};
use crate::obstacles::ObstacleParams;

pub(super) fn run(
    g: &GameZone,
    facts: &mut Vec<(&'static str, String)>,
) -> Vec<(&'static str, Finding)> {
    let zone = &g.zone;
    let h = &zone.heights;
    let (sx, sz) = zone.start_point();
    facts.push((
        "start",
        format!("({sx:.0}, {sz:.0}) at {:.1} m", h.sample_world(sx, sz)),
    ));
    let place = |note: String| Place { x: sx, z: sz, note };

    let mut slope = Acc::new("start_slope");
    let (a, b, c, d) = (
        h.sample_world(sx - 2.0, sz),
        h.sample_world(sx + 2.0, sz),
        h.sample_world(sx, sz - 2.0),
        h.sample_world(sx, sz + 2.0),
    );
    let s = ((b - a).abs() / 4.0).max((d - c).abs() / 4.0);
    slope.see(s, || place(format!("heights {a:.2} {b:.2} {c:.2} {d:.2}")));

    let mut wet = Acc::new("start_wet");
    let mut depth = 0.0f32;
    for dz in [-3.0, -1.5, 0.0, 1.5, 3.0] {
        for dx in [-3.0, -1.5, 0.0, 1.5, 3.0] {
            if let Some(w) = zone.water.at(h, sx + dx, sz + dz) {
                depth = depth.max(w.depth);
            }
        }
    }
    wet.see(depth, || place("water at the start".into()));

    let mut hole = Acc::new("start_in_cave_hole");
    let mask = g.caves.hole_mask(h, HOLE_BAND_CELLS as usize);
    let rim = RimMap::new(&mask, h.size, h.spacing, RIM_RING_CELLS as u8);
    let mut near = 0.0f32;
    for dz in [-4.0, -2.0, 0.0, 2.0, 4.0] {
        for dx in [-4.0, -2.0, 0.0, 2.0, 4.0] {
            if rim.at(sx + dx, sz + dz) == 0 {
                near = 1.0;
            }
        }
    }
    hole.see(near, || place("cave hole or band at the start".into()));

    let mut gap = Acc::new("start_obstacle_gap");
    let clear = ObstacleParams::default().clear_start_m;
    let nearest = g
        .obstacles
        .iter()
        .map(|o| {
            (
                ((o.pos[0] - sx).powi(2) + (o.pos[2] - sz).powi(2)).sqrt(),
                o,
            )
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((d, o)) = nearest {
        gap.see(clear - d, || {
            place(format!("{} #{} at {d:.1} m", o.kind.name(), o.id))
        });
    }
    vec![slope.finish(), wet.finish(), hole.finish(), gap.finish()]
}

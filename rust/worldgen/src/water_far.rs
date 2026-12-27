//! The water far from the camera: the same water on every second sample
//! (2026-12-27).
//!
//! A land of canals has hundreds of thousands of water triangles, most of
//! them along the shores. Far away a shore with steps of 2 m looks the same,
//! and it has about a quarter of the triangles. The mesh code does not know:
//! it gets a smaller world.

use crate::heightmap::HeightMap;
use crate::water::Water;
use crate::water_mesh::MeshParams;

/// The water and the ground on every second sample, at the same places.
pub fn half(water: &Water, heights: &HeightMap) -> (Water, HeightMap) {
    let n = water.size;
    let m = n / 2;
    let small = |s: u32| -> Option<u32> {
        let (x, z) = (s as usize % n, s as usize / n);
        (x % 2 == 0 && z % 2 == 0 && x / 2 < m && z / 2 < m).then_some((z / 2 * m + x / 2) as u32)
    };
    let pick = |i: usize| 2 * (i / m) * n + 2 * (i % m);
    let mut ground = HeightMap::new(m, heights.spacing * 2.0);
    for (i, h) in ground.data.iter_mut().enumerate() {
        *h = heights.data[pick(i)];
    }
    let mut out = water.clone();
    out.size = m;
    out.spacing = water.spacing * 2.0;
    if !water.owner.is_empty() {
        out.owner = (0..m * m).map(|i| water.owner[pick(i)]).collect();
    }
    let kept: Vec<(usize, u32)> = water
        .river_samples
        .iter()
        .enumerate()
        .filter_map(|(k, &s)| small(s).map(|t| (k, t)))
        .collect();
    out.river_samples = kept.iter().map(|k| k.1).collect();
    out.river_sample_cell = kept.iter().map(|k| water.river_sample_cell[k.0]).collect();
    out.river_sample_level = kept.iter().map(|k| water.river_sample_level[k.0]).collect();
    out.river_sample_flow = kept.iter().map(|k| water.river_sample_flow[k.0]).collect();
    out.river_sample_foam = kept.iter().map(|k| water.river_sample_foam[k.0]).collect();
    out.river_sample_fall = kept.iter().map(|k| water.river_sample_fall[k.0]).collect();
    out.river_meet = water.river_meet.iter().filter_map(|&s| small(s)).collect();
    out.river_edge = water
        .river_edge
        .iter()
        .filter_map(|e| {
            let mut e = *e;
            e.sample = small(e.sample)?;
            Some(e)
        })
        .collect();
    (out, ground)
}

/// The rules of the far mesh: larger errors do not show there.
pub fn params(near: &MeshParams) -> MeshParams {
    MeshParams {
        depth_error_m: near.depth_error_m.max(0.1),
        depth_error_part: near.depth_error_part.max(0.25),
        level_error_m: near.level_error_m.max(0.08),
        ..near.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::game_zone;
    use crate::water_mesh::build_meshes;

    #[test]
    fn the_far_water_is_the_same_water_with_few_triangles() {
        let zone = game_zone(7).zone;
        let (w, h) = half(&zone.water, &zone.heights);
        assert_eq!(w.owner.len(), h.data.len());
        // The places are the same.
        for (x, z) in [(100usize, 60usize), (511, 300)] {
            let at = |v: usize, n: usize, s: f32| (v as f32 - n as f32 * 0.5) * s;
            let i = z * w.size + x;
            let j = 2 * z * zone.water.size + 2 * x;
            assert_eq!(h.data[i], zone.heights.data[j]);
            assert_eq!(w.owner[i], zone.water.owner[j]);
            let far = at(x, w.size, w.spacing);
            assert!((far - at(2 * x, zone.water.size, zone.water.spacing)).abs() < 1e-3);
        }
        let near = MeshParams::default();
        let count = |w: &Water, h: &HeightMap, p: &MeshParams| -> usize {
            build_meshes(w, h, p).iter().map(|t| t.triangles()).sum()
        };
        let all = count(&zone.water, &zone.heights, &near);
        let few = count(&w, &h, &params(&near));
        assert!(few > 0 && few * 5 < all * 2, "{few} of {all}");
    }
}

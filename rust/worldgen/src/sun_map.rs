//! The big shadows of the hills: a map of how much of the sun each part of
//! the ground sees.
//!
//! The sun of a zone does not move, so these shadows are made once with the
//! zone. The ground shader reads the map at any distance. The shadow map of
//! the renderer reaches only 100 m, and its edge on a hill had teeth.

use crate::heightmap::HeightMap;
use rayon::prelude::*;

/// The map has one cell for `CELL` x `CELL` ground samples.
pub const CELL: usize = 2;

/// The ground is dark where the sun has to be 1 degree higher to
/// show, and in the full sun where it can be `SUN_LOW_DEG` lower: a long
/// shadow gets a soft edge, as from a wide sun behind smog. The dark part
/// also covers the teeth at the edge of the shadow of the renderer.
const SUN_HIGH_DEG: f32 = 1.0;
const SUN_LOW_DEG: f32 = 4.5;

/// The direction to the sun in the ground plane (x, z), from the azimuth of
/// `BfAtmosphere` in degrees.
fn to_sun(azimuth_deg: f32) -> (f32, f32) {
    let a = f64::from(azimuth_deg).to_radians() as f32;
    let (sin, cos) = crate::detmath::sin_cos(a);
    (sin, cos)
}

/// The height of the top of the shadow over each cell, for a sun at the
/// slope `rise` (height by way). The shadow of the cell itself does not
/// count.
fn shadow_top(low: &[f32], n: usize, cell_m: f32, sun: (f32, f32), rise: f32) -> Vec<f32> {
    // Go line by line away from the sun, along the axis where it is nearer.
    let along_x = sun.0.abs() > sun.1.abs();
    let (main, side) = if along_x { sun } else { (sun.1, sun.0) };
    let at = |line: usize, i: usize| {
        if along_x {
            low[i * n + line]
        } else {
            low[line * n + i]
        }
    };
    // One line back to the sun is this many cells to the side.
    let shift = side / main.abs();
    let drop = rise * cell_m * (1.0 + shift * shift).sqrt();
    let mut lines: Vec<Vec<f32>> = vec![vec![f32::MIN; n]; n];
    let order: Vec<usize> = if main > 0.0 {
        (0..n).rev().collect()
    } else {
        (0..n).collect()
    };
    for pair in order.windows(2) {
        let (back, line) = (pair[0], pair[1]);
        let last: Vec<f32> = lines[back]
            .iter()
            .enumerate()
            .map(|(i, s)| s.max(at(back, i)))
            .collect();
        lines[line].par_iter_mut().enumerate().for_each(|(i, top)| {
            let f = i as f32 + shift;
            if f < 0.0 || f > (n - 1) as f32 {
                return;
            }
            let a = (f as usize).min(n - 2);
            let t = f - a as f32;
            *top = last[a] * (1.0 - t) + last[a + 1] * t - drop;
        });
    }
    if along_x {
        (0..n * n).map(|c| lines[c % n][c / n]).collect()
    } else {
        lines.concat()
    }
}

/// How much of the sun each cell sees (0: in the shadow of a hill, 255: in
/// the sun), and the cells on one side of the map.
pub fn sun_map(heights: &HeightMap, azimuth_deg: f32, elevation_deg: f32) -> (Vec<u8>, usize) {
    let size = heights.size;
    let n = size / CELL;
    let cell_m = CELL as f32 * heights.spacing;
    let ground: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|c| {
            let (x, z) = (c % n * CELL, c / n * CELL);
            let sum: f32 = (0..CELL * CELL)
                .map(|k| heights.data[(z + k / CELL) * size + x + k % CELL])
                .sum();
            sum / (CELL * CELL) as f32
        })
        .collect();
    let sun = to_sun(azimuth_deg);
    let rise = |deg: f32| {
        let a = f64::from(deg.clamp(3.0, 87.0)).to_radians() as f32;
        let (sin, cos) = crate::detmath::sin_cos(a);
        sin / cos
    };
    let (light, dark) = rayon::join(
        || shadow_top(&ground, n, cell_m, sun, rise(elevation_deg - SUN_LOW_DEG)),
        || shadow_top(&ground, n, cell_m, sun, rise(elevation_deg - SUN_HIGH_DEG)),
    );
    let map = (0..n * n)
        .into_par_iter()
        .map(|c| {
            let lit = (ground[c] - dark[c]) / (light[c] - dark[c]).max(0.2);
            (lit.clamp(0.0, 1.0) * 255.0) as u8
        })
        .collect();
    (map, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flat ground with a wall of 20 m at one x.
    fn wall() -> HeightMap {
        let size = 128;
        let data = (0..size * size)
            .map(|i| {
                if (60..64).contains(&(i % size)) {
                    20.0
                } else {
                    0.0
                }
            })
            .collect();
        HeightMap {
            size,
            spacing: 1.0,
            data,
        }
    }

    #[test]
    fn a_wall_throws_a_shadow_away_from_the_sun() {
        // The sun is at +x, 45 degrees high.
        let (map, n) = sun_map(&wall(), 90.0, 45.0);
        let at = |x: usize| map[n / 2 * n + x / CELL];
        assert_eq!(at(50), 0, "10 m behind the wall");
        assert_eq!(at(20), 255, "40 m behind the wall");
        assert_eq!(at(90), 255, "before the wall");
        // The other way round.
        let (map, n) = sun_map(&wall(), 270.0, 45.0);
        let at = |x: usize| map[n / 2 * n + x / CELL];
        assert_eq!((at(50), at(74)), (255, 0));
    }

    #[test]
    fn flat_ground_is_in_the_sun() {
        let mut flat = wall();
        flat.data.fill(3.0);
        for azimuth in [0.0, 77.0, 215.0] {
            let (map, _) = sun_map(&flat, azimuth, 38.0);
            assert!(map.iter().all(|&v| v == 255), "azimuth {azimuth}");
        }
    }
}

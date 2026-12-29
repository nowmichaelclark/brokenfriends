//! The colour map of the ground, as the light terrain shader reads it: the
//! colours of the zone with the patches of the dust in them, and the edge of
//! the cave mouths as alpha.
//!
//! The shader made the patches itself, with one more read of the ground tile
//! for each pixel: 6% of a frame at 1080p on the software renderer
//! (2026-12-28). The patches are 2 m and larger, so the map can hold them.

use rayon::prelude::*;

/// The tile again, turned and this many times larger, gives the patches.
const LARGER: f32 = 1.0 / 0.11;
/// The patches: how fast they go from dark to light, and how strong they are.
const SHARP: f32 = 9.0;
const GAIN: f32 = 0.17;
/// The mean of the tile in linear light. The patches go to both sides of it: with a
/// higher middle, nearly all of the ground had the same dark side of a patch.
const TILE_MEAN: f32 = 0.7228;

fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// The tile (`side` pixels on a side, one byte each) in blocks of `by` pixels.
fn smaller(tile: &[u8], side: usize, by: usize) -> (Vec<f32>, usize) {
    let n = side / by;
    let mean = |i: usize| {
        let (x, y) = (i % n * by, i / n * by);
        let sum: u32 = (0..by * by)
            .map(|k| u32::from(tile[(y + k / by) * side + x + k % by]))
            .sum();
        sum as f32 / (by * by) as f32 / 255.0
    };
    ((0..n * n).map(mean).collect(), n)
}

/// A smooth read of a map that repeats, at a place from 0 to 1.
fn read((map, n): &(Vec<f32>, usize), u: f32, v: f32) -> f32 {
    let (x, y) = (u * *n as f32 - 0.5, v * *n as f32 - 0.5);
    let (i, j) = (x.floor(), y.floor());
    let (s, t) = (x - i, y - j);
    let at = |a: i32, b: i32| {
        let n = *n as i32;
        map[((j as i32 + b).rem_euclid(n) * n + (i as i32 + a).rem_euclid(n)) as usize]
    };
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * s;
    let low = at(0, 1) + (at(1, 1) - at(0, 1)) * s;
    top + (low - top) * t
}

/// The RGBA bytes of the map. `tile` has `side` pixels on a side and is
/// `tile_m` metres wide. `alpha` gives the edge value of a sample.
pub fn zone_colours(
    colours: &[[u8; 3]],
    size: usize,
    spacing: f32,
    tile: (&[u8], usize, f32),
    alpha: impl Fn(usize) -> u8 + Sync,
) -> Vec<u8> {
    let (tile, side, tile_m) = tile;
    let (fine, coarse) = (smaller(tile, side, 4), smaller(tile, side, 8));
    let linear: Vec<f32> = (0..256).map(|v| to_linear(v as f32 / 255.0)).collect();
    const STEPS: usize = 4096;
    let bytes: Vec<u8> = (0..=STEPS)
        .map(|v| (to_srgb(v as f32 / STEPS as f32) * 255.0).round() as u8)
        .collect();
    let half = size as f32 * spacing * 0.5;
    let mut out = vec![0u8; colours.len() * 4];
    out.par_chunks_mut(size * 4)
        .enumerate()
        .for_each(|(j, row)| {
            let z = j as f32 * spacing - half;
            for (i, dst) in row.chunks_exact_mut(4).enumerate() {
                let x = i as f32 * spacing - half;
                let (u, v) = (0.83 * x - 0.56 * z, 0.56 * x + 0.83 * z);
                let (u, v) = (u / (tile_m * LARGER), v / (tile_m * LARGER));
                let tone = to_linear((read(&fine, u, v) + read(&coarse, u, v)) * 0.5);
                let patch = (((tone / TILE_MEAN - 1.0) * SHARP).clamp(-1.0, 1.0) - 1.0) * GAIN;
                let k = j * size + i;
                for (c, warm) in [0.55, 0.8, 1.05].into_iter().enumerate() {
                    let lit = linear[usize::from(colours[k][c])] * (1.0 + patch * warm);
                    dst[c] = bytes[((lit * STEPS as f32) as usize).min(STEPS)];
                }
                dst[3] = alpha(k);
            }
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_tile_changes_all_colours_alike_and_keeps_alpha() {
        let tile = vec![221u8; 64 * 64];
        let out = zone_colours(&[[120, 100, 80]; 256], 16, 1.0, (&tile, 64, 9.0), |k| {
            k as u8
        });
        assert!(out.chunks_exact(4).all(|p| p[..3] == out[..3]));
        // The patches only take light away, so the ground gets darker, and
        // more so in blue: the dust is warm.
        let part = |c: usize, from: u8| f32::from(out[c]) / f32::from(from);
        assert!(part(0, 120) > part(2, 80) && part(0, 120) < 1.0);
        assert_eq!(out[4 * 200 + 3], 200);
    }
}

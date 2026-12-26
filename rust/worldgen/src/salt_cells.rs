//! The honeycomb of a salt flat (`plan/mineral-worlds.md`).
//!
//! Salt water stands just under the crust of a salt flat. It dries at the
//! top, gets heavy and sinks in rolls. The rolls lie side by side as cells of
//! 1 to 2 m, and the salt that dries over their edges grows ridges there.
//!
//! Frozen ground that gets cold and warm in turns cracks into the same kind of
//! net, but its lines are furrows, and its cells are some metres wide (Mars).
//!
//! This module makes the picture of the ridges as one tile. The ground shader
//! lays it on the white, flat ground: salt, or the frost of the sulphur worlds.

use crate::noise::hash01;

/// The side of the tile in metres and in pixels.
pub const TILE_M: f32 = 16.0;
pub const TILE_PX: usize = 256;
/// The cells along the tile, and the rows of them. The rows are even, so the
/// tile fits to itself.
const CELLS: [i32; 2] = [10, 12];
/// How far a ridge goes from the edge of a cell, in metres.
const RIDGE_M: f32 = 0.14;
/// The height of the ridges, for the light on them.
const HIGH_M: f32 = 0.07;

/// The cells of a world, by the name of its ground colours: how strong they
/// show (0: none, under 0: furrows in place of ridges), and the side of the
/// tile on the ground in metres.
pub fn cells_of(ground_name: &str) -> (f32, f32) {
    match ground_name {
        "salt pan" => (1.0, TILE_M),
        "teal salt" => (0.8, TILE_M),
        "sulphur" => (-0.7, 2.5 * TILE_M),
        _ => (0.0, TILE_M),
    }
}

/// The height of the crust at a place of the tile, 0 (in a cell) to 1 (on a
/// ridge).
fn crust(x: f32, z: f32) -> f32 {
    // Slow waves that fit in the tile: the ridges are no straight lines, and
    // they are broad here and nearly gone there.
    let wave = |a: f32, b: f32, at: f32| {
        crate::detmath::sin_cos(std::f32::consts::TAU * (a * x + b * z) / TILE_M + at).0
    };
    let wide = 0.95 + 0.3 * wave(3.0, 5.0, 0.4) + 0.3 * wave(-7.0, 4.0, 1.9);
    let (dx, dz) = (
        0.07 * wave(5.0, 17.0, 0.0) + 0.05 * wave(-23.0, 11.0, 2.0),
        0.07 * wave(19.0, -6.0, 1.0) + 0.05 * wave(9.0, 25.0, 3.0),
    );
    let (x, z) = (x + dx, z + dz);
    let step = [TILE_M / CELLS[0] as f32, TILE_M / CELLS[1] as f32];
    let row = (z / step[1]).floor() as i32;
    // The two nearest cells.
    let mut near = [f32::MAX; 2];
    for r in row - 2..=row + 2 {
        let shift = 0.5 * r.rem_euclid(2) as f32;
        let col = (x / step[0] - shift).floor() as i32;
        for c in col - 1..=col + 2 {
            let (a, b) = (c.rem_euclid(CELLS[0]), r.rem_euclid(CELLS[1]));
            let at = |salt: u32| 0.42 * (hash01(a, b, salt) - 0.5);
            let dx = (c as f32 + shift + 0.5 + at(0x5A17)) * step[0] - x;
            let dz = (r as f32 + 0.5 + at(0x5A18)) * step[1] - z;
            let d = dx.hypot(dz);
            if d < near[0] {
                near = [d, near[0]];
            } else if d < near[1] {
                near[1] = d;
            }
        }
    }
    let edge = 0.5 * (near[1] - near[0]);
    let t = (1.0 - edge / (RIDGE_M * wide)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t) * wide.min(1.0)
}

/// The tile as RGBA bytes: red is the tone (the mean is 128, and the far
/// ground keeps its colour), green and blue are the slope along x and z (128
/// is flat, 255 is a slope of 1), alpha is full.
pub fn tile() -> Vec<u8> {
    let n = TILE_PX;
    let px = TILE_M / n as f32;
    let high: Vec<f32> = (0..n * n)
        .map(|i| crust((i % n) as f32 * px, (i / n) as f32 * px))
        .collect();
    let mean = high.iter().sum::<f32>() / high.len() as f32;
    (0..n * n)
        .flat_map(|i| {
            let (x, z) = (i % n, i / n);
            let at = |x: usize, z: usize| high[(z % n) * n + x % n] * HIGH_M;
            let slope = |a: f32, b: f32| {
                let s = (b - a) / (2.0 * px);
                (128.0 + 127.0 * s.clamp(-1.0, 1.0)).round() as u8
            };
            // The ridges are clean new salt, and dust lies in the cells.
            let tone = 128.0 + 110.0 * (high[i] - mean);
            [
                tone.round().clamp(0.0, 255.0) as u8,
                slope(at(x + n - 1, z), at(x + 1, z)),
                slope(at(x, z + n - 1), at(x, z + 1)),
                255,
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tile_fits_to_itself() {
        for i in 0..64 {
            let v = i as f32 * 0.25;
            assert!((crust(0.0, v) - crust(TILE_M, v)).abs() < 1e-3);
            assert!((crust(v, 0.0) - crust(v, TILE_M)).abs() < 1e-3);
        }
    }

    #[test]
    fn the_far_ground_keeps_its_colour() {
        let t = tile();
        for c in 0..3 {
            let sum: u64 = t.iter().skip(c).step_by(4).map(|&v| u64::from(v)).sum();
            let mean = sum as f32 / (TILE_PX * TILE_PX) as f32;
            assert!((mean - 128.0).abs() < 1.5, "{mean} in {c}");
        }
    }

    #[test]
    fn only_mineral_worlds_have_cells() {
        for p in crate::looks::PALETTES {
            assert!(cells_of(p.name).0 == 0.0 || p.ground.seam_part > 0.0);
        }
    }
}

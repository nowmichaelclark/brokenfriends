//! The sky-leak detector of the Look tour (wave "nature", mouths).
//!
//! `--bf-look-leak` draws the views with a flat magenta sky, no fog, no
//! smoke wall and no dust. A magenta pixel whose ray goes through rock
//! (`Caves::air_value` below `-DEEP_M`) shows sky where the ground must
//! be: a leak. A magenta pixel whose ray stays in the air is real sky.
//! This module has no Godot code, so it has unit tests.

use bf_worldgen::caves::Caves;
use bf_worldgen::HeightMap;

/// A ray must go this far into the rock to count, in metres. The coarse
/// rings of the terrain are a little lower than the true ground on a crest.
pub const DEEP_M: f32 = 1.5;
/// The rays stop at this distance, in metres.
pub const REACH_M: f32 = 700.0;
/// How deep the far terrain can cut a crest, as a part of its distance.
pub const COARSE_PART: f32 = 0.02;

/// The camera of a picture.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub pos: [f32; 3],
    /// The unit vectors to the right, up and forward.
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    /// The tangent of half of the vertical field of view.
    pub tan_half: f32,
}

impl Eye {
    /// The direction (length 1) through the pixel (x, y).
    pub fn ray(&self, x: usize, y: usize, size: (usize, usize)) -> [f32; 3] {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let u = ((x as f32 + 0.5) / w * 2.0 - 1.0) * self.tan_half * w / h;
        let v = (1.0 - (y as f32 + 0.5) / h * 2.0) * self.tan_half;
        let d = [0, 1, 2].map(|k| self.forward[k] + self.right[k] * u + self.up[k] * v);
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        d.map(|c| c / l)
    }
}

/// What the detector found in one picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Leaks {
    /// The leaking pixels of the picture (counted on a grid, times the
    /// pixels of one grid cell).
    pub pixels: usize,
    /// The first pixels that leak (x, y), for the marks in the picture.
    pub at: Vec<(usize, usize)>,
}

/// True for the flat magenta of the background.
pub fn is_magenta(r: u8, g: u8, b: u8) -> bool {
    r > 170 && b > 170 && g < 70
}

/// The distance to the place where a ray is `DEEP_M` or more in rock, or
/// `None` if it stays in the air.
/// `top` is the highest ground.
pub fn deep_at(
    ground: &HeightMap,
    top: f32,
    caves: Option<&Caves>,
    from: [f32; 3],
    d: [f32; 3],
) -> Option<f32> {
    let half = ground.world_size() * 0.5 - 2.0;
    let mut t = 0.0;
    while t < REACH_M {
        let p = [0, 1, 2].map(|k| from[k] + d[k] * t);
        if (p[1] > top && d[1] >= 0.0) || p[0].abs() > half || p[2].abs() > half {
            return None;
        }
        let above = p[1] - ground.sample_world(p[0], p[2]);
        // The far terrain is made of coarse triangles, which cut the top of
        // a crest. So far away a leak must be deeper in the rock.
        let deep = DEEP_M.max(t * COARSE_PART);
        if above < -deep {
            let air = caves.map_or(above, |c| c.air_value(ground, p));
            if air < -deep {
                return Some(t);
            }
        }
        t += (above * 0.3).clamp(0.5, 20.0);
    }
    None
}

/// Finds the leaks of an RGB picture. It tests one pixel in `step` x
/// `step`.
pub fn find(
    rgb: &[u8],
    size: (usize, usize),
    eye: &Eye,
    ground: &HeightMap,
    caves: Option<&Caves>,
    step: usize,
) -> Leaks {
    let step = step.max(1);
    let top = ground.min_max().1;
    let mut out = Leaks::default();
    for y in (0..size.1).step_by(step) {
        for x in (0..size.0).step_by(step) {
            let i = (y * size.0 + x) * 3;
            let Some(px) = rgb.get(i..i + 3) else {
                continue;
            };
            if !is_magenta(px[0], px[1], px[2]) {
                continue;
            }
            if deep_at(ground, top, caves, eye.pos, eye.ray(x, y, size)).is_some() {
                out.pixels += step * step;
                out.at.push((x, y));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> HeightMap {
        HeightMap {
            size: 256,
            spacing: 1.0,
            data: vec![10.0; 256 * 256],
        }
    }

    fn eye() -> Eye {
        Eye {
            pos: [0.0, 12.0, 0.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, -1.0],
            tan_half: 0.75,
        }
    }

    #[test]
    fn a_magenta_pixel_in_the_ground_is_a_leak_and_one_in_the_sky_is_not() {
        let g = flat();
        let size = (8, 8);
        let rgb: Vec<u8> = (0..64).flat_map(|_| [255u8, 0, 255]).collect();
        let l = find(&rgb, size, &eye(), &g, None, 1);
        // The lower half of the picture looks at the ground.
        assert_eq!(l.pixels, 32);
        assert!(l.at.iter().all(|&(_, y)| y >= 4));
        let ground: Vec<u8> = (0..64).flat_map(|_| [90u8, 70, 50]).collect();
        assert_eq!(find(&ground, size, &eye(), &g, None, 1).pixels, 0);
    }
}

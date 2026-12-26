//! Fields of stone towers (`plan/mineral-worlds.md`): a tower karst, as in Guilin
//! and Ha Long Bay.
//!
//! Rain takes limestone away along its cracks, and quickest at the wet foot of a
//! hill. In a warm wet land the hills between the cracks stay as towers, with
//! steep walls and round tops, on a plain. Where the plain is under water they
//! are islands.
//!
//! The towers go into the ground after the erosion and before the water, so the
//! rivers go round them and the lakes come up to their walls.

use crate::heightmap::HeightMap;
use crate::noise::{gradient_noise, hash01};

/// The settings of the towers.
#[derive(Clone, Debug, PartialEq)]
pub struct KarstParams {
    /// The number of fields in a zone. 0: none.
    pub fields: usize,
    /// The radius of a field in metres, from and to.
    pub field_m: (f32, f32),
    /// The height of a tower in metres, from and to.
    pub high_m: (f32, f32),
}

impl Default for KarstParams {
    fn default() -> Self {
        Self {
            fields: 0,
            field_m: (210.0, 340.0),
            high_m: (22.0, 92.0),
        }
    }
}

/// One tower.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tower {
    pub at: [f32; 2],
    /// The radius at the foot of its walls.
    pub radius_m: f32,
    pub high_m: f32,
    seed: u32,
}

/// The walls rise this many metres for each metre in.
const STEEP: f32 = 3.4;
/// Each cell of this size can have one tower.
const CELL_M: f32 = 66.0;
/// The part of the cells of a field that have one.
const FULL: f32 = 0.74;
/// Broken rock lies round the foot to this many radii.
const SKIRT: f32 = 1.45;
/// Free ground round the middle of the zone, where the bear starts.
const START_M: f32 = 95.0;
/// The part of the half width of the zone where a field can have its middle.
const OUTER: f32 = 0.6;
const TRIES: i32 = 70;

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The part of the worlds with this ground that has towers: rock that rain takes
/// away.
fn chance_of(ground_name: &str) -> f32 {
    match ground_name {
        "chalk" | "green moss" | "dry grass" => 0.55,
        "rainbow strata" | "teal salt" | "olivine" => 0.4,
        _ => 0.12,
    }
}

/// Gives a seeded world its fields of towers. A world with dunes has none.
pub fn with_ground(
    all: &mut crate::highlands::HighlandsParams,
    ground_name: &str,
    draw: &crate::recipe::Draw,
) {
    if all.dunes.height_m > 0.0 || draw.unit("karst.k408") >= chance_of(ground_name) {
        return;
    }
    all.karst.fields = 1 + usize::from(draw.unit("karst.two") < 0.4);
}

impl Tower {
    /// How high the tower is over the ground at a place.
    fn over(&self, x: f32, z: f32) -> f32 {
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let far = dx.hypot(dz);
        let r = self.radius_m;
        if far > r * SKIRT * 1.25 {
            return 0.0;
        }
        // Rain cuts flutes into the walls.
        let (ux, uz) = (dx / far.max(1.0), dz / far.max(1.0));
        let around =
            |f: f32, salt: u32| gradient_noise(ux * f + 5.7, uz * f - 2.9, self.seed ^ salt).value;
        let own = r * (1.0 + 0.24 * around(1.4, 1) + 0.09 * around(4.3, 2));
        let m = own - far;
        // The bumps do not grow with the height of the wall, so it does not get
        // steeper near the top.
        let rough = 0.3 * gradient_noise(x / 9.0, z / 9.0, self.seed ^ 3).value;
        let wall = STEEP * (m + m.min(8.0) * rough);
        let p = (far / own).min(1.0);
        let top = self.high_m * (1.0 - 0.34 * p * p);
        // The wall goes over into the top in a round edge.
        let k = 0.16 * self.high_m;
        let near = (1.0 - (wall - top).abs() / k).max(0.0);
        let tower = wall.min(top) - 0.25 * k * near * near;
        // The broken rock at the foot.
        let s = 1.0 - smooth(0.85, SKIRT, far / own);
        tower.max(0.0).max(0.11 * self.high_m * s * s)
    }
}

/// The towers of a zone. The fields stand on even ground, and low ground before
/// high ground.
pub fn towers(base: &HeightMap, seed: u32, p: &KarstParams) -> Vec<Tower> {
    let seed = seed ^ 0x3A57_70B1;
    let half = base.world_size() * 0.5;
    let mut fields: Vec<([f32; 2], f32)> = Vec::new();
    let mut out = Vec::new();
    if p.fields == 0 {
        return out;
    }
    let (lo, hi) = base.min_max();
    for f in 0..p.fields as i32 {
        let r = p.field_m.0 + (p.field_m.1 - p.field_m.0) * hash01(f, 1, seed);
        let r = r.min(half * 0.34);
        let score = |at: [f32; 2]| {
            // How uneven the field is, and how high it lies.
            let heights: Vec<f32> = (0..49)
                .map(|i| [(i % 7) as f32 / 3.0 - 1.0, (i / 7) as f32 / 3.0 - 1.0])
                .filter(|q| q[0] * q[0] + q[1] * q[1] <= 1.0)
                .map(|q| base.sample_world(at[0] + q[0] * r, at[1] + q[1] * r))
                .collect();
            let n = heights.len() as f32;
            let mean = heights.iter().sum::<f32>() / n;
            let rough = heights.iter().map(|h| (h - mean).abs()).sum::<f32>() / n;
            rough / r + 0.22 * (mean - lo) / (hi - lo).max(1.0)
        };
        let best = (0..TRIES)
            .map(|t| {
                let u = |salt: i32| (2.0 * hash01(t, 10 * f + salt, seed) - 1.0) * half * OUTER;
                [u(2), u(3)]
            })
            .filter(|at| {
                let clear =
                    |g: &([f32; 2], f32)| (at[0] - g.0[0]).hypot(at[1] - g.0[1]) > r + g.1 + 40.0;
                fields.iter().all(clear)
            })
            .map(|at| (score(at), at))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, at)) = best else {
            continue;
        };
        fields.push((at, r));
        let cells = (r / CELL_M).ceil() as i32;
        for i in -cells..=cells {
            for j in -cells..=cells {
                let own = seed ^ (f as u32 + 1).wrapping_mul(0x9E37_79B9);
                let u = |salt: u32| hash01(i, j, own ^ salt.wrapping_mul(0x85EB_CA6B));
                let x = at[0] + (i as f32 + 0.9 * (u(1) - 0.5)) * CELL_M;
                let z = at[1] + (j as f32 + 0.9 * (u(2) - 0.5)) * CELL_M;
                let part = (x - at[0]).hypot(z - at[1]) / r;
                if part > 1.0 || u(3) > FULL || x.hypot(z) < START_M {
                    continue;
                }
                // The highest ones stand in the middle of a field.
                let tall = (1.0 - 0.6 * part * part) * (0.25 + 0.75 * u(4));
                let high_m = p.high_m.0 + (p.high_m.1 - p.high_m.0) * tall;
                out.push(Tower {
                    at: [x, z],
                    radius_m: 7.0 + high_m * (0.32 + 0.12 * u(5)),
                    high_m,
                    seed: own ^ (i * 71 + j * 1013) as u32,
                });
            }
        }
    }
    out
}

/// Puts the towers on the ground. Where two meet, the higher one counts, so they
/// grow into one hill with two tops.
pub fn stamp(h: &mut HeightMap, towers: &[Tower]) {
    use rayon::prelude::*;
    if towers.is_empty() {
        return;
    }
    let (n, spacing) = (h.size, h.spacing);
    let half = n as f32 * 0.5;
    h.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        let wz = (z as f32 - half) * spacing;
        let here: Vec<&Tower> = towers
            .iter()
            .filter(|t| (wz - t.at[1]).abs() < t.radius_m * SKIRT * 1.25)
            .collect();
        if here.is_empty() {
            return;
        }
        for (x, y) in row.iter_mut().enumerate() {
            let wx = (x as f32 - half) * spacing;
            let over = here.iter().map(|t| t.over(wx, wz)).fold(0.0, f32::max);
            *y += over;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_has_steep_towers_and_a_free_start() {
        let mut h = HeightMap::new(1024, 1.0);
        let p = KarstParams {
            fields: 1,
            ..KarstParams::default()
        };
        let list = towers(&h, 5, &p);
        assert!((10..80).contains(&list.len()), "{}", list.len());
        stamp(&mut h, &list);
        for t in &list {
            let top = h.sample_world(t.at[0], t.at[1]);
            assert!(top > 0.8 * t.high_m, "{top} of {}", t.high_m);
        }
        let start = (0..60).map(|i| h.sample_world((i - 30) as f32, 0.0));
        assert!(start.fold(0.0, f32::max) < 1.0);
        let steep = (1..h.data.len())
            .map(|i| (h.data[i] - h.data[i - 1]).abs())
            .fold(0.0, f32::max);
        assert!((2.5..9.0).contains(&steep), "{steep}");
    }

    #[test]
    fn a_plain_world_has_no_towers() {
        let h = HeightMap::new(256, 1.0);
        assert!(towers(&h, 7, &KarstParams::default()).is_empty());
    }
}

//! Where to stand for a picture of a zone (2026-12-27).
//!
//! The finder (`examples/find_place.rs`) names a seed for a place. To compare
//! it with a photo, somebody has to stand where the photo would be made: on
//! ground that the bear can stand on, with a wide view that has a near, a
//! middle and a far part, a skyline that goes up and down, and some water. No
//! rendering: rays over the height map.

use crate::detmath::sin_cos;
use crate::highlands::Zone;
use crate::noise::hash01;
use rayon::prelude::*;

/// The bear can go this far from the middle, in metres.
const ROOM_M: f32 = 520.0;
/// The step between two spots, and the eye over the ground.
const STEP_M: f32 = 26.0;
const EYE_M: f32 = 2.0;
/// Half the width of the picture, in degrees, and the rays in it.
const HALF_DEG: f32 = 36.0;
const RAYS: i32 = 17;
/// The farthest place that the air shows.
const FAR_M: f32 = 1100.0;

/// A place to stand and a direction to look in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vista {
    pub x: f32,
    pub z: f32,
    /// As the camera of the game has it: 0 looks to -Z, 90 to -X.
    pub yaw: f32,
    pub pitch: f32,
    pub score: f32,
}

/// What one ray sees: the highest line of the land, the parts of the ground at
/// each distance that show, and the water.
struct Seen {
    top: f32,
    top_m: f32,
    bands: [bool; 5],
    water: f32,
    steep: f32,
    /// How far under the eye the lowest ground is that shows, in metres.
    deep: f32,
}

fn look(zone: &Zone, eye: [f32; 3], dir: [f32; 2]) -> Seen {
    let h = &zone.heights;
    let edge = h.world_size() * 0.5 - 8.0;
    let mut out = Seen {
        top: -9.0,
        top_m: 0.0,
        bands: [false; 5],
        water: 0.0,
        steep: 0.0,
        deep: 0.0,
    };
    let (mut d, mut shown) = (4.0f32, 0.0f32);
    while d < FAR_M {
        let (x, z) = (eye[0] + dir[0] * d, eye[2] + dir[1] * d);
        if x.abs().max(z.abs()) > edge {
            break;
        }
        let at = zone.water.body_at(x, z);
        let ground = h.sample_world(x, z);
        let y = at.map_or(ground, |b| {
            zone.water
                .at(h, x, z)
                .map_or(b.level.max(ground), |w| w.level.max(ground))
        });
        let up = (y - eye[1]) / d;
        if up > out.top {
            // The part of the picture that this piece fills.
            let part = if out.top < -8.0 { 0.0 } else { up - out.top };
            shown += part;
            if at.is_some() {
                out.water += part;
            } else if part > 0.35 * (0.035 * d + 2.0) / d {
                out.steep += part;
            }
            let band = [18.0, 70.0, 220.0, 520.0]
                .iter()
                .filter(|m| d > **m)
                .count();
            out.bands[band] |= part > 0.004;
            out.deep = out.deep.max(eye[1] - y);
            (out.top, out.top_m) = (up, d);
        }
        d += 2.0 + 0.035 * d;
    }
    let k = 1.0 / shown.max(0.05);
    out.water *= k;
    out.steep *= k;
    out
}

/// The falls that an eye can see: the direction to each, and how much of the
/// picture it fills.
fn falls_seen(zone: &Zone, eye: [f32; 3]) -> Vec<([f32; 2], f32)> {
    let h = &zone.heights;
    let seen = |p: [f32; 3], far: f32| {
        let n = (far / 9.0) as i32;
        (1..n - 1).all(|k| {
            let t = k as f32 / n as f32;
            let q = [0, 1, 2].map(|i| eye[i] + (p[i] - eye[i]) * t);
            h.sample_world(q[0], q[2]) < q[1]
        })
    };
    zone.water
        .falls
        .iter()
        .filter_map(|f| {
            let (top, foot) = (f.top(), f.bottom());
            // A little out from the wall.
            let mid = [0, 1, 2].map(|i| {
                if i == 1 {
                    0.7 * top[1] + 0.3 * foot[1]
                } else {
                    foot[i]
                }
            });
            let to = [mid[0] - eye[0], mid[2] - eye[2]];
            let far = to[0].hypot(to[1]);
            if !(40.0..750.0).contains(&far) || !seen(mid, far) {
                return None;
            }
            let part = (f.height_m / far).min(0.6) * (f.width_m / far).min(0.6);
            Some(([to[0] / far, to[1] / far], part))
        })
        .collect()
}

/// The best places to stand, the best one first, far from each other. `wet`
/// is how much of the picture the water should fill.
pub fn best(zone: &Zone, wet: f32, count: usize) -> Vec<Vista> {
    let n = (ROOM_M / STEP_M) as i32;
    let seed = zone.seed;
    let mut all: Vec<Vista> = (-n..=n)
        .into_par_iter()
        .flat_map_iter(|j| (-n..=n).map(move |i| (i, j)))
        .filter_map(|(i, j)| {
            let r = |s: i32| (hash01(i, j * 7 + s, seed ^ 0x715A) - 0.5) * STEP_M;
            let (x, z) = (i as f32 * STEP_M + r(0), j as f32 * STEP_M + r(1));
            if x.hypot(z) > ROOM_M || zone.water.body_at(x, z).is_some() {
                return None;
            }
            let h = &zone.heights;
            let y = h.sample_world(x, z);
            let slope = [(6.0, 0.0), (-6.0, 0.0), (0.0, 6.0), (0.0, -6.0)]
                .iter()
                .map(|(a, b)| (h.sample_world(x + a, z + b) - y).abs() / 6.0)
                .fold(0.0f32, f32::max);
            if slope > 0.4 {
                return None;
            }
            let eye = [x, y + EYE_M, z];
            let falls = falls_seen(zone, eye);
            (0..16)
                .map(|k| {
                    let yaw = k as f32 * 22.5;
                    let seen: Vec<Seen> = (0..RAYS)
                        .map(|m| {
                            let t = m as f32 / (RAYS - 1) as f32 * 2.0 - 1.0;
                            let (s, c) = sin_cos((yaw - t * HALF_DEG).to_radians());
                            look(zone, eye, [-s, -c])
                        })
                        .collect();
                    let mean =
                        |f: &dyn Fn(&Seen) -> f32| seen.iter().map(f).sum::<f32>() / RAYS as f32;
                    let top = mean(&|s| s.top);
                    // The skyline goes up and down (a slope that only leans to
                    // one side does not count), and it is far away.
                    let place = |m: usize| m as f32 / (RAYS - 1) as f32 * 2.0 - 1.0;
                    let lean = seen
                        .iter()
                        .enumerate()
                        .map(|(m, s)| place(m) * s.top)
                        .sum::<f32>()
                        / (0..seen.len()).map(|m| place(m) * place(m)).sum::<f32>();
                    let vary = seen
                        .iter()
                        .enumerate()
                        .map(|(m, s)| (s.top - top - lean * place(m)).abs())
                        .sum::<f32>()
                        / RAYS as f32;
                    let far = mean(&|s| (s.top_m / 700.0).min(1.0));
                    let depth = mean(&|s| s.bands.iter().filter(|b| **b).count() as f32 / 5.0);
                    let water = mean(&|s| s.water);
                    let steep = mean(&|s| s.steep);
                    // The land fills the lower half of the picture from side to
                    // side, and no wall in front of the eye.
                    let high = mean(&|s| 1.0 - ((s.top - 0.24) / 0.24).abs().min(1.0));
                    let (s, c) = sin_cos(yaw.to_radians());
                    let fall: f32 = falls
                        .iter()
                        .filter(|f| -f.0[0] * s - f.0[1] * c > 0.88)
                        .map(|f| f.1)
                        .sum();
                    // From a rim or a bench the whole place shows.
                    let deep = mean(&|s| (s.deep / 160.0).min(1.0));
                    let score = 0.8 * deep
                        + 1.6 * high
                        + 6.0 * vary.min(0.12)
                        + 1.4 * far
                        + 0.9 * depth
                        + 0.6 * steep
                        + 1.1 * (fall / 0.05).min(1.0)
                        - 1.4 * (water - wet).abs();
                    let pitch = (top * 0.35 - 0.12 * deep)
                        .atan()
                        .to_degrees()
                        .clamp(-10.0, 14.0);
                    Vista {
                        x,
                        z,
                        yaw,
                        pitch,
                        score,
                    }
                })
                .max_by(|a, b| a.score.total_cmp(&b.score))
        })
        .collect();
    all.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut out: Vec<Vista> = Vec::new();
    for v in all {
        if out.len() == count {
            break;
        }
        if out.iter().all(|o| (o.x - v.x).hypot(o.z - v.z) > 170.0) {
            out.push(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::{Base, ZoneRecipe};

    #[test]
    fn a_vista_is_on_dry_ground_in_the_play_area() {
        let r = ZoneRecipe::seeded(1, 0, 0, &Base::default());
        let z = crate::highlands::generate(r.zone_seed(), 512, 4.0, &r.highlands);
        let all = best(&z, 0.1, 3);
        assert!(!all.is_empty());
        for v in &all {
            assert!(v.x.hypot(v.z) <= ROOM_M && z.water.body_at(v.x, v.z).is_none());
        }
        assert_eq!(all, best(&z, 0.1, 3));
    }
}

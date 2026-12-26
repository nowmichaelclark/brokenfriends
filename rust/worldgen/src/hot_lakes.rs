//! Hot lakes with rings of colour (`plan/mineral-worlds.md`).
//!
//! Hot water comes up in the middle of a round lake and cools on its way out.
//! Small living things that love heat live in it, each kind at its own
//! temperature, so they stand in rings: the middle is too hot for them and
//! clear blue, then comes green, yellow at the shore, orange, and brown where
//! the wet ground is nearly cold. A real one is the Grand Prismatic Spring.
//! They come only in worlds with living plants.

use crate::detmath::{sin_cos, smoothstep};
use crate::heightmap::HeightMap;
use crate::looks::Rgb;
use crate::mineral_water::shore_steps;
use crate::noise::gradient_noise;
use crate::water::{look_values, Look, Water, WaterBody, WaterKind};

/// The part of the worlds that can have hot lakes which have them.
const CHANCE: f32 = 0.7;
/// The smallest and the largest hot lake, in square metres.
const AREA_M2: (f32, f32) = (90.0, 9000.0);
/// A hot lake fills at least this part of the box around it.
const ROUND: f32 = 0.45;
/// At least this part of its shore is flat, or the rings do not show.
const FLAT: f32 = 0.35;
/// The rings go this far out from the water and this far up, in metres.
const RING_M: u32 = 36;
const RING_END_M: (f32, f32) = (15.0, 25.0);
const RING_UP_M: f32 = 1.7;
/// The hot water runs this far down a slope, in metres.
const RING_DOWN_M: f32 = 5.0;
/// And this far in under the water.
const UNDER_M: u32 = 9;
/// A hot lake is this near the middle of the world, as a part of its half
/// width: the smoke hides what is further out.
const INSIDE: f32 = 0.78;
/// The colour of the water in the middle.
const BLUE: [u8; 3] = [2, 84, 176];

/// How many hot lakes a world can have.
pub(crate) fn of_world(draw: &crate::recipe::Draw, alive: bool) -> u32 {
    if !alive || draw.unit("hot_lakes") >= CHANCE {
        return 0;
    }
    1 + (draw.unit("hot_lakes.most") * 3.0) as u32
}

/// The part of the shore of a lake where wide rings fit.
fn flat_part(b: &WaterBody, water: &Water, h: &HeightMap) -> f32 {
    let steps = shore_steps(water, h, b, (-RING_DOWN_M, RING_UP_M), 10);
    let (mut near, mut far) = (0, 0);
    for w in steps.values() {
        near += u32::from(w.steps <= 2);
        far += u32::from(w.steps >= 9);
    }
    // Two steps next to the water, two steps at the end: all of a flat shore
    // gives 1 or a little more.
    far as f32 / near.max(1) as f32
}

/// Picks the hot lakes and gives them their water.
pub(crate) fn heat(water: &mut Water, h: &HeightMap, most: u32, seed: u32) {
    if most == 0 || water.owner.len() != water.size * water.size {
        return;
    }
    let mut found: Vec<(f32, usize)> = water
        .bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            let side = |a: u32, c: u32| (c - a + 1) as f32 * water.spacing;
            let (w, l) = (side(b.min.0, b.max.0), side(b.min.1, b.max.1));
            let half = water.size as f32;
            let mid = [b.min.0 + b.max.0, b.min.1 + b.max.1].map(|v| v as f32 - half);
            b.kind != WaterKind::River
                && mid[0].hypot(mid[1]) < INSIDE * half
                && !b.look.glows()
                && (AREA_M2.0..AREA_M2.1).contains(&b.area_m2)
                && b.area_m2 > ROUND * w * l
                && w.max(l) < 2.0 * w.min(l)
                && b.max_depth_m > 0.8
        })
        .map(|(i, b)| (flat_part(b, water, h), i))
        .filter(|(flat, _)| *flat >= FLAT)
        .collect();
    // The flattest first. The number of the body parts two that are the same.
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, i) in found.into_iter().take(most as usize) {
        let b = &mut water.bodies[i];
        b.look = Look::Solution(BLUE);
        let v = look_values(b.look, b.number, seed);
        b.deep_colour = v.deep_colour;
        b.clarity_m = v.clarity_m;
        b.density = v.density;
        b.viscosity = b.look.viscosity();
        b.temperature = 1.0;
        water.hot.push(b.number);
    }
}

/// The colours from the deep water out: how far from the shore, in metres,
/// and how strong the colour is there.
const RINGS: [(f32, Rgb, f32); 7] = [
    (-9.0, [0.30, 0.52, 0.42], 0.0),
    (-5.0, [0.36, 0.58, 0.26], 0.85),
    (-1.5, [0.78, 0.72, 0.18], 0.95),
    (2.0, [0.93, 0.62, 0.12], 0.95),
    (7.0, [0.82, 0.36, 0.09], 0.92),
    (13.0, [0.50, 0.22, 0.10], 0.75),
    (22.0, [0.33, 0.20, 0.14], 0.0),
];

/// The colour of the rings `m` metres from the shore, and its strength.
fn ring(m: f32) -> (Rgb, f32) {
    let k = RINGS.iter().position(|r| m < r.0).unwrap_or(RINGS.len());
    if k == 0 || k == RINGS.len() {
        return (RINGS[k.min(RINGS.len() - 1)].1, 0.0);
    }
    let (a, b) = (&RINGS[k - 1], &RINGS[k]);
    let t = smoothstep(a.0, b.0, m);
    let mix = |x: f32, y: f32| x + (y - x) * t;
    let c = [0, 1, 2].map(|i| mix(a.1[i], b.1[i]));
    (c, mix(a.2, b.2))
}

/// Paints the rings of the hot lakes. The water runs off in streams, so the
/// outer rings reach out in fingers.
pub(crate) fn paint(water: &Water, h: &HeightMap, seed: u32, out: &mut [[u8; 3]]) {
    let size = water.size;
    for number in &water.hot {
        let Some(b) = water.bodies.get(*number as usize) else {
            continue;
        };
        let mid = [b.min.0 + b.max.0, b.min.1 + b.max.1].map(|v| v as f32 * 0.5);
        let wide = ((b.max.0 - b.min.0) + (b.max.1 - b.min.1)) as f32 * 0.25;
        let shore = shore_steps(water, h, b, (-RING_DOWN_M, RING_UP_M), RING_M);
        let under = under_steps(water, b, UNDER_M);
        let all = shore
            .iter()
            .map(|(i, w)| {
                let d = |a: usize, b: usize| a as f32 - b as f32;
                let (dx, dz) = (d(i % size, w.from % size), d(i / size, w.from / size));
                (*i, dx.hypot(dz) - 0.5, w.high)
            })
            .chain(under.iter().map(|(i, s)| (*i, 0.5 - *s as f32, 0.0)));
        for (i, m, high) in all {
            let (x, z) = ((i % size) as f32, (i / size) as f32);
            let (dx, dz) = (x - mid[0], z - mid[1]);
            let r = dx.hypot(dz).max(1.0);
            // The same place of the noise along a line out of the middle.
            let (ax, az) = (dx / r * wide, dz / r * wide);
            let finger = gradient_noise(ax / 3.2, az / 3.2, seed ^ 0x4807 ^ *number).value;
            let broad = gradient_noise(ax / 11.0, az / 11.0, seed ^ 0x4808 ^ *number).value;
            let rough = gradient_noise(x / 3.0, z / 3.0, seed ^ 0x4809).value;
            let fine = gradient_noise(ax / 1.1, az / 1.1, seed ^ 0x480A ^ *number).value;
            let reach = 1.0 + 0.7 * broad + 0.6 * finger + 0.45 * fine;
            let far = if m > 0.0 { m / reach.max(0.35) } else { m };
            let (c, k) = ring(far + 0.9 * rough);
            let down = b.level - h.data[i];
            let k = k
                * (1.0 - smoothstep(0.7 * RING_UP_M, RING_UP_M, high))
                * (1.0
                    - smoothstep(
                        0.5 * RING_DOWN_M,
                        RING_DOWN_M,
                        if m > 0.0 { down } else { 0.0 },
                    ))
                * (1.0 - smoothstep(RING_END_M.0, RING_END_M.1, m));
            // Dark strands of the living mats.
            let shade = 1.0 + 0.18 * rough + 0.25 * fine;
            for (v, c) in out[i].iter_mut().zip(c) {
                let was = *v as f32;
                *v = (was + ((c * shade * 255.0).min(255.0) - was) * k).round() as u8;
            }
        }
    }
}

/// The samples of a body near its shore, and how many steps each is from it.
fn under_steps(water: &Water, b: &WaterBody, reach: u32) -> Vec<(usize, u32)> {
    let size = water.size;
    let id = b.number as u16 + 1;
    let (w, l) = (
        (b.max.0 - b.min.0 + 1) as usize,
        (b.max.1 - b.min.1 + 1) as usize,
    );
    let at = |x: usize, z: usize| (z + b.min.1 as usize) * size + x + b.min.0 as usize;
    let far = reach + 1;
    let mut d = vec![far; w * l];
    for z in 0..l {
        for x in 0..w {
            if water.owner[at(x, z)] != id {
                d[z * w + x] = 0;
            }
        }
    }
    // Out of the box all is dry. Each round takes the steps one further in.
    for _ in 0..reach {
        let was = d.clone();
        let get = |x: i64, z: i64| {
            if x < 0 || z < 0 || x >= w as i64 || z >= l as i64 {
                0
            } else {
                was[z as usize * w + x as usize]
            }
        };
        for z in 0..l as i64 {
            for x in 0..w as i64 {
                let near = get(x - 1, z)
                    .min(get(x + 1, z))
                    .min(get(x, z - 1))
                    .min(get(x, z + 1));
                let v = &mut d[z as usize * w + x as usize];
                *v = (*v).min(near + 1);
            }
        }
    }
    (0..w * l)
        .filter(|k| (1..far).contains(&d[*k]))
        .map(|k| (at(k % w, k / w), d[k]))
        .collect()
}

/// The clouds of steam over one hot lake: where, and their half width.
pub(crate) fn steam(water: &Water, number: u32) -> Vec<([f32; 3], f32)> {
    let Some(b) = water.bodies.get(number as usize) else {
        return Vec::new();
    };
    let half = water.size as f32 * 0.5;
    let count = ((b.area_m2 / 130.0) as u32).clamp(3, 10);
    let (cx, cz) = (
        (b.min.0 + b.max.0) as f32 * 0.5,
        (b.min.1 + b.max.1) as f32 * 0.5,
    );
    let (rx, rz) = (
        (b.max.0 - b.min.0) as f32 * 0.5,
        (b.max.1 - b.min.1) as f32 * 0.5,
    );
    (0..count)
        .filter_map(|k| {
            let r = |salt: u32| crate::water::rand(number, k, salt);
            let (sn, cs) = sin_cos(k as f32 * 2.4 + r(61));
            let far = ((k as f32 + 0.5) / count as f32).sqrt() * 0.8;
            let (x, z) = (cx + cs * far * rx, cz + sn * far * rz);
            let i = z.round() as usize * water.size + x.round() as usize;
            (water.owner.get(i) == Some(&(b.number as u16 + 1))).then(|| {
                let size = 1.8 + 2.4 * r(62);
                let at = |v: f32| (v - half) * water.spacing;
                ([at(x), b.level + 0.4 * size, at(z)], size)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rings_go_from_green_to_brown_and_end() {
        assert_eq!(ring(-20.0).1, 0.0);
        assert_eq!(ring(30.0).1, 0.0);
        let (green, yellow, orange) = (ring(-5.0).0, ring(-1.5).0, ring(7.0).0);
        assert!(green[1] > green[0] && yellow[0] > 0.7 && yellow[1] > 0.6);
        assert!(orange[0] > 2.0 * orange[1] && orange[1] > 2.0 * orange[2]);
    }

    #[test]
    fn a_round_lake_on_flat_ground_is_hot() {
        let (mut water, mut h) = crate::water_mesh::tests::pond();
        let b = &mut water.bodies[0];
        b.look = Look::ClearSpring;
        for v in &mut h.data {
            *v = v.min(b.level + 0.3);
        }
        heat(&mut water, &h, 2, 7);
        assert_eq!(water.hot, vec![water.bodies[0].number]);
        assert!(water.bodies[0].temperature > 0.9);
        let mut out = vec![[128u8; 3]; h.data.len()];
        paint(&water, &h, 7, &mut out);
        let warm = out.iter().filter(|c| c[0] > 150 && c[2] < 90).count();
        assert!(warm > 40, "{warm} samples are yellow or orange");
        assert!(!steam(&water, water.hot[0]).is_empty());
    }
}

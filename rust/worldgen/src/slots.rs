//! Slot canyons (`plan/mineral-worlds.md`): deep, narrow ways through a hill.
//!
//! A flood runs over soft layered rock and finds a crack. Each flood has sand
//! in it, and the sand saws the crack down, so the way gets deep long before it
//! gets wide. The water swirls, so the walls wave and the way winds, and it has
//! round rooms where the water turned. Most of the year a slot is dry.
//!
//! Ours go through a ridge from one side to the other, so the bear can walk in
//! at one end and out at the other. They come after the water, the caves, the
//! ledges and the dunes, and they keep away from all of them.

use crate::caves::Caves;
use crate::crags::{far_and_dry, CragParams, CELL};
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::noise::{gradient_noise, hash01};

/// The settings of the slot canyons.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlotParams {
    /// The most slots of a zone. 0: none.
    pub most: u32,
    /// Half of the width of the floor in metres.
    pub half_width_m: f32,
}

/// One slot: its way in steps of `STEP_M` (x, floor height, z).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slot {
    pub path: Vec<[f32; 3]>,
    /// Half of the width of the floor at each step.
    pub half_m: Vec<f32>,
    /// How deep it is at its deepest place, in metres.
    pub deep_m: f32,
}

const STEP_M: f32 = 2.0;
/// The length from side to side, and the depth, in metres.
const LONG_M: (f32, f32) = (56.0, 190.0);
const DEEP_M: (f32, f32) = (11.0, 30.0);
/// The slots are this far apart.
const APART_M: f32 = 170.0;
const TRIES: i32 = 2600;
/// The steepest floor from one end to the other (rise over run).
const FLOOR_SLOPE: f32 = 0.10;
/// The walls go up this many metres for each metre out.
const STEEP: f32 = 4.0;
/// How far the way swings to its sides, in metres.
const SWING_M: f32 = 13.0;
/// How far a wall reaches from the middle, in metres.
const REACH_M: f32 = 22.0;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The part of the worlds with this ground that has slots: soft rock that lies
/// in layers.
fn chance_of(ground_name: &str) -> f32 {
    match ground_name {
        "red canyon" => 0.9,
        "rainbow strata" => 0.7,
        "ochre desert" => 0.45,
        "chalk" => 0.35,
        "salt pan" => 0.35,
        _ => 0.0,
    }
}

/// Gives a seeded world the slots of its ground. A world with lava has none: a
/// flow would run into them.
pub fn with_ground(
    all: &mut crate::highlands::HighlandsParams,
    ground_name: &str,
    draw: &crate::recipe::Draw,
) {
    if all.lava.flows > 0 || draw.unit("slots.s75") >= chance_of(ground_name) {
        return;
    }
    all.slots = SlotParams {
        most: 1 + (2.6 * draw.unit("slots.most")) as u32,
        half_width_m: 1.5 + 0.9 * draw.unit("slots.width"),
    };
}

/// A straight way through a ridge, before it winds.
struct Way {
    from: [f32; 2],
    dir: [f32; 2],
    long_m: f32,
    /// The floor at the two ends.
    ends: [f32; 2],
    deep_m: f32,
}

/// The way through the ridge under a place, if there is one.
fn through(h: &HeightMap, mid: [f32; 2], dir: [f32; 2], deep: f32) -> Option<Way> {
    let at = |s: f32| h.sample_world(mid[0] + dir[0] * s, mid[1] + dir[1] * s);
    let top = at(0.0);
    let floor = top - deep;
    // Out to each side, to where the ground is as low as the floor.
    let mut ends = [0.0f32; 2];
    for (end, sign) in ends.iter_mut().zip([-1.0f32, 1.0]) {
        let steps = (LONG_M.1 / 4.0) as i32;
        let k = (1..=steps).find(|k| at(sign * *k as f32 * 4.0) < floor)?;
        *end = sign * k as f32 * 4.0;
    }
    let long_m = ends[1] - ends[0];
    if !(LONG_M.0..LONG_M.1).contains(&long_m) {
        return None;
    }
    // The top of the ridge is somewhere between.
    let most = (0..=(long_m / 6.0) as i32)
        .map(|k| at(ends[0] + k as f32 * 6.0) - floor)
        .fold(deep, f32::max);
    if most > DEEP_M.1 {
        return None;
    }
    let floors = ends.map(at);
    if (floors[0] - floors[1]).abs() > long_m * FLOOR_SLOPE {
        return None;
    }
    Some(Way {
        from: [mid[0] + dir[0] * ends[0], mid[1] + dir[1] * ends[0]],
        dir,
        long_m,
        ends: floors,
        deep_m: most,
    })
}

/// Makes the way wind, and gives it its rooms.
fn wind(h: &HeightMap, way: &Way, half_m: f32, seed: u32) -> Slot {
    let n = (way.long_m / STEP_M) as usize;
    let mut slot = Slot::default();
    // The rooms: a round one near the middle, and maybe a second one.
    let rooms = [
        (
            0.38 + 0.24 * hash01(1, 2, seed),
            5.5 + 3.0 * hash01(1, 3, seed),
        ),
        (0.16 + 0.6 * hash01(2, 2, seed), 6.0 * hash01(2, 3, seed)),
    ];
    for i in 0..=n {
        let s = i as f32 * STEP_M;
        let t = s / way.long_m;
        let calm = smooth(0.0, 0.2, t) * smooth(1.0, 0.8, t);
        let swing = SWING_M
            * calm
            * (1.3 * gradient_noise(s / 38.0, 0.5, seed).value
                + 0.5 * gradient_noise(s / 15.0, 7.5, seed ^ 1).value);
        let x = way.from[0] + way.dir[0] * s - way.dir[1] * swing;
        let z = way.from[1] + way.dir[1] * s + way.dir[0] * swing;
        let floor = way.ends[0]
            + (way.ends[1] - way.ends[0]) * t
            + 0.5 * calm * gradient_noise(s / 17.0, 3.5, seed ^ 2).value;
        let mut wide = half_m * (1.0 + 0.7 * gradient_noise(s / 13.0, 1.5, seed ^ 3).value);
        for (at, r) in rooms {
            let d = s - at * way.long_m;
            if d.abs() < r {
                wide = wide.max((r * r - d * d).sqrt());
            }
        }
        // The two mouths open like a funnel.
        wide += 2.5 * (1.0 - smooth(0.0, 0.12, t.min(1.0 - t)));
        slot.path.push([x, floor, z]);
        slot.half_m.push(wide.max(1.2));
        slot.deep_m = slot.deep_m.max(h.sample_world(x, z) - floor);
    }
    slot
}

impl Slot {
    /// True if a place is on the floor, or this near to it, in metres.
    pub fn floor_near(&self, x: f32, z: f32, near_m: f32) -> bool {
        let steps = self.path.iter().zip(&self.half_m);
        steps.into_iter().any(|(q, half)| {
            let (dx, dz) = (q[0] - x, q[2] - z);
            dx * dx + dz * dz < (half + near_m) * (half + near_m)
        })
    }

    /// The nearest place of the way: how far it is, the half width and the
    /// height of the floor there, and how far down the way it is.
    fn nearest(&self, x: f32, z: f32) -> (f32, f32, f32, f32) {
        let mut best = (f32::MAX, 0.0, 0.0, 0.0);
        for (i, w) in self.path.windows(2).enumerate() {
            let (ax, az) = (w[1][0] - w[0][0], w[1][2] - w[0][2]);
            let long = (ax * ax + az * az).max(1e-6);
            let t = (((x - w[0][0]) * ax + (z - w[0][2]) * az) / long).clamp(0.0, 1.0);
            let d = (x - w[0][0] - ax * t).hypot(z - w[0][2] - az * t);
            let half = self.half_m[i] + (self.half_m[i + 1] - self.half_m[i]) * t;
            // A room that is wider than the way near it wins.
            if d - half < best.0 - best.1 {
                let floor = w[0][1] + (w[1][1] - w[0][1]) * t;
                best = (d, half, floor, (i as f32 + t) * STEP_M);
            }
        }
        best
    }

    /// The height of the cut at a place.
    fn height(&self, x: f32, z: f32, seed: u32) -> f32 {
        let (d, half, floor, _) = self.nearest(x, z);
        let n = |scale: f32, salt: u32| gradient_noise(x / scale, z / scale, seed ^ salt).value;
        // The water made waves in the wall.
        let out = d - half + 1.1 * n(6.0, 11);
        if out <= 0.0 {
            // Sand on the floor, a little higher at the sides.
            return floor + 0.25 * smooth(-1.4, 0.0, out) + 0.12 * n(3.0, 13);
        }
        let up = out * STEEP * (1.0 + 0.5 * n(11.0, 14));
        // A shelf in the wall here and there.
        let shelf = 1.1 * smooth(0.1, 0.4, n(19.0, 15)) * smooth(4.0, 6.0, up);
        floor + 0.25 + (up - shelf * STEEP).max(up * 0.5)
    }
}

/// The tile of the layers in a wall: its height in metres and in pixels.
pub const LAYERS_M: f32 = 14.0;
pub const LAYERS_PX: usize = 512;

/// The layers in the walls of the slots, from low to high: RGB, where 128 keeps
/// the colour of the rock. Sand that the wind laid down makes a thick bed with
/// thin bands in it, and then the next bed cuts it off.
pub fn wall_layers(seed: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(LAYERS_PX * 3);
    // The beds: each has its height, its tone and the height of its bands.
    let mut beds: Vec<(f32, f32, f32)> = Vec::new();
    let mut top = 0.0;
    let mut i = 0;
    while top < 1.0 {
        let r = |salt: i32| hash01(i, salt, seed ^ 0x51A7);
        top += (0.35 + 2.1 * r(1) * r(1)) / LAYERS_M;
        beds.push((top.min(1.0), 2.0 * r(2) - 1.0, 5.0 + 9.0 * r(3)));
        i += 1;
    }
    for k in 0..LAYERS_PX {
        let t = (k as f32 + 0.5) / LAYERS_PX as f32;
        let j = beds.iter().position(|b| t <= b.0).unwrap_or(beds.len() - 1);
        let (_, tone, bands) = beds[j];
        // The thin bands: soft from below, and sharp at the top.
        let part = (t * LAYERS_M * bands * 0.5 + tone).rem_euclid(1.0);
        let fine = 0.10 * (part * part - 0.33) * (1.0 + tone);
        // The edge of a bed is a dark line.
        let from = if j == 0 { 0.0 } else { beds[j - 1].0 };
        let line = -0.16 * (1.0 - smooth(0.0, 0.10, (t - from) * LAYERS_M));
        let v = 1.0 + 0.17 * tone + fine + line;
        // The light beds are yellow, and the dark ones are red with iron.
        for warm in [0.02, -0.01, -0.07] {
            let c = v + if tone < 0.0 { warm * -tone * 1.6 } else { 0.0 };
            out.push((c * 128.0).clamp(0.0, 255.0) as u8);
        }
    }
    out
}

/// Cuts the slots into the ground. Call it once, after the dunes.
pub fn cut_slots(zone: &mut Zone, caves: Option<&Caves>, p: &SlotParams) {
    if p.most == 0 {
        return;
    }
    let (size, spacing, seed) = (zone.heights.size, zone.heights.spacing, zone.seed ^ 0x5107);
    let half_m = size as f32 * spacing * 0.5;
    let far = CragParams {
        water_gap_m: 6.0,
        start_gap_m: 24.0,
        mouth_gap_m: 14.0,
        roof_m: DEEP_M.1 + 3.0,
        fade_m: 10.0,
        ..CragParams::default()
    };
    let map = far_and_dry(zone, caves, &far);
    let n = size.div_ceil(CELL);
    let room = |x: f32, z: f32| {
        let i = |w: f32| ((w + half_m) / (CELL as f32 * spacing)).floor();
        let (cx, cz) = (i(x), i(z));
        if cx < 0.0 || cz < 0.0 || cx >= n as f32 || cz >= n as f32 {
            return 0.0;
        }
        map[cz as usize * n + cx as usize] * (1.0 - zone.dune_at(x, z))
    };
    let mut found: Vec<(f32, Way)> = Vec::new();
    for i in 0..TRIES {
        let reach = half_m * 0.6;
        let mid = [1, 2].map(|k| (hash01(i, k, seed) * 2.0 - 1.0) * reach);
        if room(mid[0], mid[1]) < 0.9 {
            continue;
        }
        let deep = DEEP_M.0 + (DEEP_M.1 - DEEP_M.0) * hash01(i, 3, seed);
        for k in 0..8 {
            let (s, c) = crate::detmath::sin_cos(k as f32 * std::f32::consts::FRAC_PI_8);
            let Some(way) = through(&zone.heights, mid, [c, s], deep) else {
                continue;
            };
            let free = (0..=(way.long_m / 6.0) as i32).all(|q| {
                let s = q as f32 * 6.0;
                room(way.from[0] + way.dir[0] * s, way.from[1] + way.dir[1] * s) > 0.6
            });
            if free {
                let near = 1.0 - 0.35 * (mid[0].hypot(mid[1]) / reach).min(1.0);
                let long = smooth(40.0, 130.0, way.long_m);
                found.push((way.deep_m * (0.4 + long) * near, way));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut slots: Vec<Slot> = Vec::new();
    for (_, way) in found {
        let mid = [0, 1].map(|k| way.from[k] + way.dir[k] * way.long_m * 0.5);
        let apart = |s: &Slot| {
            let m = s.path[s.path.len() / 2];
            (m[0] - mid[0]).hypot(m[2] - mid[1]) > APART_M
        };
        if slots.len() >= p.most as usize || !slots.iter().all(apart) {
            continue;
        }
        let own = seed ^ (slots.len() as u32 + 1).wrapping_mul(0x9E37_79B9);
        let slot = wind(&zone.heights, &way, p.half_width_m, own);
        // The cut takes ground away and adds none: a way that comes out over a
        // hollow would have a step in it.
        let whole = slot
            .path
            .iter()
            .all(|q| zone.heights.sample_world(q[0], q[2]) > q[1] - 0.5 && room(q[0], q[2]) > 0.3);
        if whole && slot.deep_m < DEEP_M.1 + 8.0 {
            slots.push(slot);
        }
    }
    for (k, slot) in slots.iter().enumerate() {
        let own = seed ^ (k as u32 + 1).wrapping_mul(0x9E37_79B9);
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for q in &slot.path {
            for (a, v) in [q[0], q[2]].into_iter().enumerate() {
                lo[a] = lo[a].min(v - REACH_M);
                hi[a] = hi[a].max(v + REACH_M);
            }
        }
        let to_i = |w: f32| (((w + half_m) / spacing).max(0.0) as usize).min(size - 1);
        for iz in to_i(lo[1])..=to_i(hi[1]) {
            for ix in to_i(lo[0])..=to_i(hi[0]) {
                let (x, z) = (ix as f32 * spacing - half_m, iz as f32 * spacing - half_m);
                if slot
                    .path
                    .iter()
                    .step_by(5)
                    .all(|q| (q[0] - x).hypot(q[2] - z) > REACH_M)
                {
                    continue;
                }
                let was = &mut zone.heights.data[iz * size + ix];
                let cut = slot.height(x, z, own);
                // The rim is round: a soft minimum.
                let k = 2.6;
                let t = (0.5 + 0.5 * (cut - *was) / k).clamp(0.0, 1.0);
                *was = (cut + (*was - cut) * t - k * t * (1.0 - t)).min(*was);
            }
        }
    }
    zone.slots = slots;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlands::{generate, HighlandsParams};

    #[test]
    fn a_bear_can_walk_through_a_slot() {
        let p = SlotParams {
            most: 3,
            half_width_m: 1.8,
        };
        let mut found = 0;
        for seed in [3, 7, 21] {
            let mut zone = generate(seed, 2048, 1.0, &HighlandsParams::default());
            let before = zone.heights.clone();
            cut_slots(&mut zone, None, &p);
            for s in &zone.slots {
                found += 1;
                assert!(s.deep_m > 9.0, "{}", s.deep_m);
                // The floor is a way with no step.
                let at = |q: &[f32; 3]| zone.heights.sample_world(q[0], q[2]);
                for w in s.path.windows(2) {
                    let slope = (at(&w[1]) - at(&w[0])).abs() / STEP_M;
                    assert!(slope < 0.7, "seed {seed}: {slope}");
                }
                // It is deep and narrow in the middle half.
                let n = s.path.len();
                let mean = s.path[n / 4..n * 3 / 4]
                    .iter()
                    .map(|q| before.sample_world(q[0], q[2]) - at(q))
                    .sum::<f32>()
                    / (n * 3 / 4 - n / 4) as f32;
                assert!(mean > 6.0, "seed {seed}: {mean}");
            }
            // It only cuts.
            assert!(zone
                .heights
                .data
                .iter()
                .zip(&before.data)
                .all(|(a, b)| a <= b));
        }
        assert!(found >= 3, "{found}");
    }
}

//! Rifts: deep cracks that opened in the ground (2026-12-28).
//!
//! Where a crust is pulled apart, the rock breaks along its joints and the two
//! sides move away from each other: the ground of Iceland and the Needles of
//! Utah are full of such cracks. A bear can jump into one, walk along its floor
//! between two walls, climb over the blocks that got stuck in it, get up a ledge
//! at half height, pass under a bridge of rock and leave by the ramp at its end.
//!
//! A family has one to three strands side by side, each a little farther along.
//! A strand is a cut in the heights. Its bridges are ground that stays, with a
//! way under it that the caves dig (`geology::Carve`). A rift stays off all
//! water, so no lake runs out.

use crate::detmath::smoothstep;
use crate::geology::{Carve, CarveKind, Crust, Geology, Rock};
use crate::heightmap::HeightMap;
use crate::noise::{fbm, gradient_noise, hash01};
use crate::water::Water;
use rayon::prelude::*;

/// A rift stays this far from water, in metres.
const DRY_M: f32 = 22.0;
/// It stays this far from the border of the zone, in metres.
const BORDER_M: f32 = 150.0;
/// The depth of a rift, in metres.
const DEEP_M: (f32, f32) = (9.0, 34.0);
/// The width of a wall, from the floor to the first ledge and from there to the
/// top, in metres.
const WALL_M: f32 = 2.0;
/// The least rock over a way under a bridge, in metres.
const ROOF_M: f32 = 3.6;

/// One crack.
struct Strand {
    at: [f32; 2],
    /// Along it, and across it.
    way: [f32; 2],
    half_m: f32,
    wide_m: f32,
    deep_m: f32,
    /// The middle of each bridge along the crack, and half its length.
    bridges: Vec<(f32, f32)>,
    /// The height of the ground along the middle line, a value each `STEP_M`.
    top: Vec<f32>,
    /// True if the far end is a wall, and not a stair.
    closed: bool,
    seed: u32,
}

/// The step of the middle line, in metres.
const STEP_M: f32 = 4.0;

impl Strand {
    /// How far the middle line is to the side at `s` metres along.
    fn bend(&self, s: f32) -> f32 {
        fbm(s / 70.0, 0.5, self.seed ^ 1, 3, 2.0, 0.5).value * 0.14 * self.half_m.min(90.0)
    }

    fn place(&self, s: f32) -> [f32; 2] {
        let t = self.bend(s);
        [
            self.at[0] + self.way[0] * s - self.way[1] * t,
            self.at[1] + self.way[1] * s + self.way[0] * t,
        ]
    }

    /// Half the width of the floor. Both ends get narrow.
    fn half_wide(&self, s: f32) -> f32 {
        let n = gradient_noise(s / 19.0, 3.5, self.seed ^ 2).value;
        let end = smoothstep(self.half_m, 0.62 * self.half_m, s.abs());
        (0.5 * self.wide_m * (0.85 + 0.7 * n) * (0.3 + 0.7 * end)).max(1.1)
    }

    /// The height of the floor: a ramp in at one end, and a stair or a wall at
    /// the other one.
    fn floor(&self, s: f32) -> f32 {
        let k = ((s + self.half_m) / STEP_M).clamp(0.0, self.top.len() as f32 - 1.001);
        let i = k as usize;
        let top = self.top[i] + (self.top[i + 1] - self.top[i]) * (k - i as f32);
        let into = s + self.half_m;
        let ramp = into * 0.5;
        let left = self.half_m - s;
        let stair = if self.closed {
            f32::MAX
        } else {
            // Steps of 1.6 m that a bear climbs.
            let k = left * 0.62 / 1.6;
            (k.floor() + smoothstep(0.55, 0.95, k - k.floor())) * 1.6
        };
        let deep = self.deep_m
            * (0.8
                + 0.5
                    * gradient_noise(s / 47.0, 9.5, self.seed ^ 3)
                        .value
                        .clamp(-0.5, 0.5));
        top - ramp.min(stair).min(deep).max(0.0)
    }

    /// Blocks that got stuck and broke on the floor, in metres over it.
    fn rubble(&self, s: f32, x: f32, z: f32) -> f32 {
        let pile = gradient_noise(s / 15.0, 6.5, self.seed ^ 4).value;
        let pile = smoothstep(0.16, 0.42, pile) * (0.08 * self.deep_m).clamp(1.2, 3.2);
        let cell = hash01(
            (x / 2.3).floor() as i32,
            (z / 1.9).floor() as i32,
            self.seed ^ 5,
        );
        pile * (0.45 + 0.75 * cell) + 0.25 * cell * smoothstep(-0.1, 0.2, pile)
    }
}

/// Opens the rifts of a land. Gives the ways under their bridges.
pub fn open(map: &mut HeightMap, water: &Water, geo: &Geology) -> Vec<Carve> {
    let seed = geo.seed ^ 0x21F7;
    let u = |t: i32, s: i32| hash01(t, s, seed);
    // Soft rock closes a crack again.
    let holds = match geo.rock {
        Rock::Mudstone | Rock::Salt => 0.35,
        Rock::Gypsum => 0.7,
        _ => 1.0,
    };
    let (part, most) = match geo.crust {
        Crust::Pulled => (1.0, 5),
        Crust::Volcanic => (0.85, 4),
        Crust::Rising => (0.75, 3),
        Crust::Quiet | Crust::Pressed => (0.65, 3),
    };
    if u(0, 1) > part * holds {
        return Vec::new();
    }
    let families = 1 + (u(0, 2) * most as f32) as usize;
    let (n, m) = (map.size, map.spacing);
    let half = map.world_size() * 0.5;
    let wet = super::cliffs::to_water(water, n, m, DRY_M + 2.0);
    let dry = |x: f32, z: f32| {
        let at = |v: f32| ((v / m) + n as f32 / 2.0).round();
        let (i, k) = (at(x), at(z));
        let inside = x.abs().max(z.abs()) < half - BORDER_M;
        inside && wet[k as usize * n + i as usize] > DRY_M
    };
    let mut strands: Vec<Strand> = Vec::new();
    let mut made = 0;
    for t in 1..260 {
        if made >= families {
            break;
        }
        let span = 2.0 * (half - BORDER_M);
        let mid = [(u(t, 1) - 0.5) * span, (u(t, 2) - 0.5) * span];
        if !dry(mid[0], mid[1]) {
            continue;
        }
        let joint = geo.joints[usize::from(u(t, 3) < 0.3)];
        let (s, c) = crate::detmath::sin_cos(0.35 * (u(t, 4) - 0.5));
        let mut way = [joint[0] * c - joint[1] * s, joint[0] * s + joint[1] * c];
        // The terrain cuts each of its cells the same way. A steep wall across
        // that cut gets the teeth of a saw, so a crack runs along it.
        if way[0] * way[1] < -0.12 {
            way[1] = -way[1];
        }
        // A few are giants, and the most are not.
        let big = u(t, 5) * u(t, 5);
        let long = 34.0 + 150.0 * big;
        let deep = DEEP_M.0 + (DEEP_M.1 - DEEP_M.0) * (0.25 * u(t, 6) + 0.75 * big);
        let count = 1 + (u(t, 7) * 3.0) as i32;
        let gap = (18.0 + 22.0 * u(t, 8)).max(0.9 * deep);
        let before = strands.len();
        for k in 0..count {
            let v = |s: i32| u(t, 20 + 10 * k + s);
            let side = (k as f32 - 0.5 * (count - 1) as f32) * gap;
            let on = (v(1) - 0.5) * 1.1 * long;
            let at = [
                mid[0] - way[1] * side + way[0] * on,
                mid[1] + way[0] * side + way[1] * on,
            ];
            let mut strand = Strand {
                at,
                way: if v(2) < 0.5 { way } else { way.map(|c| -c) },
                half_m: long * (0.7 + 0.4 * v(3)),
                wide_m: 3.4 + 0.2 * deep * (0.5 + v(4)),
                deep_m: deep * (0.75 + 0.4 * v(5)),
                bridges: Vec::new(),
                top: Vec::new(),
                closed: v(6) < 0.35,
                seed: seed ^ ((t * 31 + k) as u32).wrapping_mul(0x9E37_79B9),
            };
            if !strand.settle(map, &dry) {
                continue;
            }
            // Two cracks that meet are one: the later one has to go.
            let apart = |o: &Strand| {
                (0..=8).all(|i| {
                    let p = strand.place(strand.half_m * (i as f32 / 4.0 - 1.0));
                    (0..=8).all(|j| {
                        let q = o.place(o.half_m * (j as f32 / 4.0 - 1.0));
                        (p[0] - q[0]).hypot(p[1] - q[1]) > 13.0
                    })
                })
            };
            if strands.iter().all(apart) {
                strand.bridge(v(7), v(8));
                strands.push(strand);
            }
        }
        made += usize::from(strands.len() > before);
    }
    for s in &strands {
        s.cut(map);
    }
    strands.iter().flat_map(|s| s.ways()).collect()
}

impl Strand {
    /// Reads the ground along the crack. Gives false if it cannot open there.
    fn settle(&mut self, map: &HeightMap, dry: &impl Fn(f32, f32) -> bool) -> bool {
        let count = (2.0 * self.half_m / STEP_M).ceil() as usize + 2;
        let mut raw = Vec::with_capacity(count);
        for i in 0..count {
            let p = self.place(i as f32 * STEP_M - self.half_m);
            if !dry(p[0], p[1]) {
                return false;
            }
            // The lower side: the floor is under both.
            let side = 0.5 * self.wide_m + 3.0;
            let h = |t: f32| map.sample_world(p[0] - self.way[1] * t, p[1] + self.way[0] * t);
            let (a, b, c) = (h(-side), h(0.0), h(side));
            // Not down a cliff, and not along one.
            if (a - c).abs() > 0.8 * side + 3.0 {
                return false;
            }
            raw.push(a.min(b).min(c));
        }
        let steep = raw.windows(2).any(|w| (w[0] - w[1]).abs() > 0.55 * STEP_M);
        let mean = |i: usize| {
            let part = &raw[i.saturating_sub(5)..(i + 6).min(raw.len())];
            part.iter().sum::<f32>() / part.len() as f32
        };
        self.top = (0..raw.len()).map(mean).collect();
        !steep
    }

    /// Finds the places of the bridges, where the crack is deep and narrow.
    fn bridge(&mut self, a: f32, b: f32) {
        if a > 0.85 {
            return;
        }
        let most = 1 + (self.half_m * (0.4 + b) / 45.0) as usize;
        let half = 2.6 + 3.0 * b;
        let mut from = (-0.55 + 0.4 * a) * self.half_m;
        while from < 0.72 * self.half_m && self.bridges.len() < most {
            if self.half_wide(from) < 6.0 && self.way_under(from, half).is_some() {
                self.bridges.push((from, half));
                from += 24.0 + 40.0 * b;
            } else {
                from += STEP_M;
            }
        }
    }

    /// Half the width and the height of the gap under a bridge at `s`: as wide as
    /// the crack, and up to the rock of the bridge.
    fn way_under(&self, s: f32, half: f32) -> Option<(f32, f32)> {
        let deep = |q: f32| {
            let k = ((q + self.half_m) / STEP_M) as usize;
            Some(self.top.get(k)?.min(*self.top.get(k + 1)?) - self.floor(q))
        };
        // The roof holds from one side of the bridge to the other.
        let least = deep(s)?.min(deep(s - half)?).min(deep(s + half)?);
        let r = self.half_wide(s).clamp(1.7, 7.0) * 0.86;
        let tall = least - ROOF_M - 0.05;
        (tall > 4.4 && tall > 1.2 * r).then_some((r, tall))
    }

    fn ways(&self) -> Vec<Carve> {
        let mut out = Vec::new();
        for &(s, half) in &self.bridges {
            let Some((_, tall)) = self.way_under(s, half) else {
                continue;
            };
            let long = half + 6.0;
            let at = |i: i32| s + long * (i as f32 / 3.0 - 1.0);
            let radii: Vec<f32> = (0..=6)
                .map(|i| self.half_wide(at(i)).clamp(1.7, 7.0) * 0.86)
                .collect();
            let path: Vec<[f32; 3]> = (0..=6)
                .map(|i| {
                    let q = at(i);
                    let p = self.place(q);
                    [p[0], self.floor(q) + radii[i as usize] + 0.05, p[1]]
                })
                .collect();
            out.push(Carve {
                kind: CarveKind::Bridge,
                radii,
                path,
                tall_m: Some(tall),
            });
        }
        out
    }

    /// Cuts it into the ground.
    fn cut(&self, map: &mut HeightMap) {
        let (n, m) = (map.size, map.spacing);
        let mid = n as f32 / 2.0;
        let reach = self.half_m + 20.0;
        let at = |v: f32| ((v / m) + mid).clamp(0.0, n as f32 - 1.0) as usize;
        let (z0, z1) = (at(self.at[1] - reach), at(self.at[1] + reach));
        let (x0, x1) = (at(self.at[0] - reach), at(self.at[0] + reach));
        map.data
            .par_chunks_mut(n)
            .enumerate()
            .skip(z0)
            .take(z1 + 1 - z0)
            .for_each(|(z, row)| {
                let wz = (z as f32 - mid) * m;
                for (x, h) in row.iter_mut().enumerate().take(x1 + 1).skip(x0) {
                    let wx = (x as f32 - mid) * m;
                    let (dx, dz) = (wx - self.at[0], wz - self.at[1]);
                    let s = dx * self.way[0] + dz * self.way[1];
                    if s.abs() > self.half_m {
                        continue;
                    }
                    let t = dz * self.way[0] - dx * self.way[1] - self.bend(s);
                    if t.abs() > 0.8 * self.wide_m + 11.0 {
                        continue;
                    }
                    *h = h.min(self.height(s, t, wx, wz, *h));
                }
            });
    }

    /// The height at a place: `s` along the crack, `t` across it, under the
    /// ground at `ground`.
    fn height(&self, s: f32, t: f32, wx: f32, wz: f32, ground: f32) -> f32 {
        // The rock breaks in blocks: the wall steps in and out.
        // (Over 1.5 m: a jump from one sample to the next is a saw.)
        let key = (s / 6.3).floor() as i32;
        let side = i32::from(t > 0.0);
        let step = |k: i32| 1.4 * (hash01(k, side, self.seed ^ 6) - 0.5);
        let into = s / 6.3 - key as f32;
        let rough = step(key) + (step(key + 1) - step(key)) * smoothstep(0.76, 1.0, into);
        let e = t.abs() - self.half_wide(s) - rough;
        let floor = self.floor(s);
        let deep = ground - floor;
        if deep <= 0.0 {
            return ground;
        }
        let by_bridge = |far: f32, soft: f32| {
            let near = |(at, half): &(f32, f32)| {
                1.0 - smoothstep(half + far, half + far + soft, (s - at).abs())
            };
            self.bridges.iter().map(near).fold(0.0, f32::max)
        };
        let bridge = by_bridge(0.0, 2.0);
        // A ledge at half height, on one side and then on the other one.
        let ledge = gradient_noise(s / 31.0, 1.5 + 5.0 * side as f32, self.seed ^ 7).value;
        let ledge_wide = 3.2 * smoothstep(-0.05, 0.3, ledge) * smoothstep(5.0, 9.0, deep);
        let part =
            0.5 + 0.3 * gradient_noise(s / 26.0, 7.5 + 4.0 * side as f32, self.seed ^ 8).value;
        // The floor is clean where the way goes under a bridge.
        let low = floor + self.rubble(s, wx, wz).min(0.4 * deep) * (1.0 - by_bridge(5.0, 3.0));
        let wall = part * deep * smoothstep(0.0, WALL_M, e)
            + (1.0 - part) * deep * smoothstep(WALL_M + ledge_wide, 2.0 * WALL_M + ledge_wide, e);
        let y = low.max(floor + wall);
        y + (ground - y) * bridge
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rift_has_a_way_in_and_rock_over_its_bridges() {
        let base = crate::recipe::Base::default();
        let zone = crate::recipe::ZoneRecipe::seeded(7, 0, 0, &base);
        let mut geo = zone.highlands.geology.expect("a seeded world has rock");
        geo.crust = Crust::Pulled;
        geo.rock = Rock::Basalt;
        let (mut rifts, mut bridges) = (0, 0);
        for seed in 0..12 {
            geo.seed = seed * 7919;
            let mut map = HeightMap::from_fn(1024, 1.0, |_, _| 50.0);
            let ways = open(&mut map, &Water::default(), &geo);
            let low = map.data.iter().fold(f32::MAX, |a, b| a.min(*b));
            assert!((50.0 - 1.5 * DEEP_M.1..=50.0).contains(&low), "{low}");
            assert!(map.data.iter().all(|h| *h <= 50.0), "a rift only cuts");
            rifts += usize::from(low < 45.0);
            for w in &ways {
                let mid = w.path[w.path.len() / 2];
                let over = map.sample_world(mid[0], mid[2])
                    - (mid[1] - w.radii[3] + w.tall_m.unwrap_or(0.0));
                assert!(over > 2.0, "{over} m of rock over a way");
                bridges += 1;
            }
        }
        assert!(rifts >= 10, "{rifts} of 12 worlds have a rift");
        assert!(bridges >= 4, "{bridges} bridges");
    }
}

//! Rivers that go on to the water below them.
//!
//! The drainage step sends a river over the plane of a filled basin, and its
//! bed ends at the shore of that basin. The lake in it can stand lower (the
//! bed of the river that leaves it cuts its rim), or hold only a part of the
//! basin. Then the river stopped dead on dry ground. Here each such river gets
//! a bed over the floor of the basin, to the lake or to the next river.

use crate::heightmap::HeightMap;
use crate::noise::gradient_noise;
use crate::water::Water;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// A river looks at most this far for water, in cells.
const FAR_CELLS: i32 = 190;
/// It runs over ground that is at most this much higher than its mouth.
const RISE_M: f32 = 3.0;
/// Rivers with fewer cells than this stay as they are.
const LEAST_CELLS: usize = 8;
/// So near the border of the zone a river leaves the zone, in cells.
const BORDER_CELLS: usize = 3;
/// The water below is at most this much higher than the bed at the mouth.
const LEVEL_M: f32 = 0.8;
/// A river ends in a lake that is so few cells on: `rivers.rs` joins the two.
const NEAR_CELLS: usize = 8;

/// The rivers on the grid of the drainage step, as `rivers.rs` reads them.
pub struct Beds {
    pub receiver: Vec<u32>,
    /// All cells: each wet cell comes before its receiver.
    pub order: Vec<u32>,
    pub area: Vec<f32>,
    pub width: Vec<f32>,
    pub natural: Vec<f32>,
    pub bed: Vec<f32>,
}

/// The sizes that the beds need.
#[derive(Clone, Copy)]
pub struct Sizes {
    pub cells: usize,
    /// Each cell is this many samples.
    pub step: usize,
    /// A river has water from this area on, in cells.
    pub wet: f32,
    /// The depth of a bed, as a part of its width, and its limits in metres.
    pub depth_ratio: f32,
    pub depth_m: (f32, f32),
    pub seed: u32,
}

impl Beds {
    /// Gives each river that ends on dry ground a way to the water below it.
    /// Returns the number of them.
    pub fn run_on(&mut self, water: &Water, heights: &HeightMap, s: Sizes) -> usize {
        let cs = s.cells;
        let last = heights.size - 1;
        let sample = |c: usize| {
            let at = |v: usize| (v * s.step).min(last);
            at(c / cs) * heights.size + at(c % cs)
        };
        let still = |c: usize| match water.owner.get(sample(c)) {
            Some(&o) if o != 0 => Some(water.bodies[o as usize - 1].level),
            _ => None,
        };
        let mut wet: Vec<bool> = (0..cs * cs)
            .map(|c| self.width[c] > 0.0 && self.area[c] >= s.wet && still(c).is_none())
            .collect();
        let mut upstream = vec![0u32; cs * cs];
        let mut mouths = Vec::new();
        for &c in &self.order {
            let (c, r) = (c as usize, self.receiver[c as usize] as usize);
            if !wet[c] {
                continue;
            }
            if r != c && wet[r] {
                upstream[r] += upstream[c] + 1;
            } else if upstream[c] as usize >= LEAST_CELLS {
                mouths.push(c);
            }
        }
        mouths.retain(|&m| {
            let (x, z) = (m % cs, m / cs);
            let inside = |v: usize| v >= BORDER_CELLS && v + BORDER_CELLS < cs;
            let mut c = m;
            let joined = (0..NEAR_CELLS).any(|_| {
                c = self.receiver[c] as usize;
                still(c).is_some()
            });
            inside(x) && inside(z) && !joined
        });
        let mut found = 0;
        for m in mouths {
            // The way of another river can take this one with it.
            let r = self.receiver[m] as usize;
            if r != m && wet[r] {
                continue;
            }
            let ground = |c: usize| heights.data[sample(c)];
            let Some(way) = self.way(m, &wet, &still, &ground, s) else {
                continue;
            };
            let deep = (self.natural[m] * s.depth_ratio).clamp(s.depth_m.0, s.depth_m.1);
            let (wide, area) = (self.natural[m], self.area[m]);
            let mut bed = self.bed[m];
            for k in 1..way.len() {
                self.receiver[way[k - 1]] = way[k] as u32;
                if k + 1 == way.len() {
                    break;
                }
                let c = way[k];
                bed = (bed - 1e-3).min(ground(c) - deep);
                self.bed[c] = bed;
                self.width[c] = wide;
                self.natural[c] = wide;
                self.area[c] = self.area[c].max(area);
                wet[c] = true;
            }
            found += 1;
        }
        if found > 0 {
            self.sort(&wet);
        }
        found
    }

    /// The cells from a mouth to the first water below it (that cell is the
    /// last one): a short way over low ground, with some bends.
    fn way(
        &self,
        m: usize,
        wet: &[bool],
        still: &impl Fn(usize) -> Option<f32>,
        ground: &impl Fn(usize) -> f32,
        s: Sizes,
    ) -> Option<Vec<usize>> {
        let cs = s.cells as i32;
        let place = |c: usize| (c as i32 % cs, c as i32 / cs);
        let (mx, mz) = place(m);
        let top = ground(m);
        // The water of a river must not come back to it. A river that ends beside the
        // way runs into the way.
        let comes_back = |way: &[usize]| {
            let on: HashSet<usize> = way.iter().copied().collect();
            let mut at = way[way.len() - 1];
            loop {
                let r = self.receiver[at] as usize;
                if on.contains(&r) && r != at {
                    return true;
                }
                if r == at || !wet[r] {
                    return false;
                }
                at = r;
            }
        };
        let mut best: HashMap<usize, (f32, usize)> = HashMap::from([(m, (0.0, m))]);
        let mut done: HashSet<usize> = HashSet::new();
        let mut queue = BinaryHeap::from([(Reverse(0u32), m)]);
        while let Some((_, c)) = queue.pop() {
            if !done.insert(c) {
                continue;
            }
            let cost = best[&c].0;
            if c != m {
                let here = match still(c) {
                    Some(level) => level < self.bed[m] + LEVEL_M,
                    None => wet[c] && self.bed[c] < self.bed[m] + 0.1,
                };
                if here {
                    let mut way = vec![c];
                    let mut at = c;
                    while at != m {
                        at = best[&at].1;
                        way.push(at);
                    }
                    way.reverse();
                    if still(c).is_some() || !comes_back(&way) {
                        return Some(way);
                    }
                }
                if wet[c] || still(c).is_some() {
                    continue;
                }
            }
            let (x, z) = place(c);
            for (dx, dz) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                let (nx, nz) = (x + dx, z + dz);
                let out = nx < 1 || nz < 1 || nx >= cs - 1 || nz >= cs - 1;
                if (dx, dz) == (0, 0)
                    || out
                    || (nx - mx).abs() > FAR_CELLS
                    || (nz - mz).abs() > FAR_CELLS
                {
                    continue;
                }
                let n = (nz * cs + nx) as usize;
                let rise = ground(n) - top;
                if rise > RISE_M || done.contains(&n) {
                    continue;
                }
                let hard =
                    gradient_noise(nx as f32 / 17.0, nz as f32 / 17.0, s.seed ^ 0xE4D5).value;
                let high = 1.0 + 2.5 * (rise + 0.6).max(0.0) + 2.4 * (hard + 0.35).max(0.0);
                let new = cost + ((dx * dx + dz * dz) as f32).sqrt() * high;
                if best.get(&n).is_none_or(|b| new < b.0) {
                    best.insert(n, (new, c));
                    queue.push((Reverse((new * 256.0) as u32), n));
                }
            }
        }
        None
    }

    /// Puts each wet cell before its receiver again.
    fn sort(&mut self, wet: &[bool]) {
        let mut donors: HashMap<u32, Vec<u32>> = HashMap::new();
        for &c in &self.order {
            let r = self.receiver[c as usize];
            if r != c && wet[c as usize] && wet[r as usize] {
                donors.entry(r).or_default().push(c);
            }
        }
        let mut done = vec![false; self.order.len()];
        let mut order = Vec::with_capacity(self.order.len());
        let mut stack = Vec::new();
        for &c in &self.order {
            stack.push((c, false));
            while let Some((c, ready)) = stack.pop() {
                if done[c as usize] {
                    continue;
                }
                if ready {
                    done[c as usize] = true;
                    order.push(c);
                    continue;
                }
                stack.push((c, true));
                for d in donors.get(&c).into_iter().flatten() {
                    if !done[*d as usize] {
                        stack.push((*d, false));
                    }
                }
            }
        }
        self.order = order;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::water::{Look, WaterBody, WaterKind};

    const N: usize = 64;

    /// Flat ground with a river that stops at (20, 32), and a lake from x = 44 on.
    fn land(rise: f32) -> (Beds, Water, HeightMap) {
        let heights = HeightMap::from_fn(N, 2.0, |x, _| match x {
            0..=20 => 12.0 - x as f32 * 0.1,
            21..=43 => 10.0 + rise,
            _ => 6.0,
        });
        let at = |x: usize, z: usize| z * N + x;
        let body = WaterBody {
            number: 0,
            kind: WaterKind::Lake,
            level: 9.0,
            spill: 10.0,
            spill_sample: (0, 0),
            deepest_sample: (50, 32),
            min: (44, 0),
            max: (63, 63),
            wet_samples: 20 * N as u32,
            area_m2: 80.0 * N as f32,
            max_depth_m: 3.0,
            fill_part: 0.8,
            look: Look::ClearSpring,
            deep_colour: [0.1, 0.4, 0.4],
            clarity_m: 4.0,
            viscosity: 0.0,
            density: 1.0,
            temperature: 0.1,
            flow_mps: 0.0,
        };
        let mut water = Water {
            size: N,
            spacing: 2.0,
            bodies: vec![body],
            ..Default::default()
        };
        water.owner = (0..N * N).map(|i| (i % N >= 44) as u16).collect();
        let mut beds = Beds {
            receiver: (0..(N * N) as u32).collect(),
            order: (0..(N * N) as u32).collect(),
            area: vec![1.0; N * N],
            width: vec![0.0; N * N],
            natural: vec![0.0; N * N],
            bed: heights.data.clone(),
        };
        for x in 4..=20 {
            let c = at(x, 32);
            (beds.width[c], beds.natural[c]) = (4.0, 4.0);
            beds.area[c] = 500.0;
            if x < 20 {
                beds.receiver[c] = at(x + 1, 32) as u32;
            }
        }
        (beds, water, heights)
    }

    const SIZES: Sizes = Sizes {
        cells: N,
        step: 1,
        wet: 100.0,
        depth_ratio: 0.2,
        depth_m: (0.5, 3.0),
        seed: 7,
    };

    #[test]
    fn a_river_goes_on_to_the_lake_below_it() {
        let (mut beds, water, heights) = land(0.5);
        assert_eq!(beds.run_on(&water, &heights, SIZES), 1);
        let mut place = vec![0; N * N];
        for (k, &c) in beds.order.iter().enumerate() {
            place[c as usize] = k;
        }
        assert_eq!(beds.order.len(), N * N);
        let mut c = 32 * N + 4;
        while water.owner[c] == 0 {
            let r = beds.receiver[c] as usize;
            assert!(r != c, "it stops at {c}");
            assert!(place[c] < place[r] || water.owner[r] != 0);
            assert!(beds.bed[r] <= beds.bed[c] || water.owner[r] != 0);
            assert!(beds.width[c] > 0.0);
            c = r;
        }
    }

    /// A second river runs the other way, and it ends where the way of the first one
    /// goes: the water must not run in a ring.
    #[test]
    fn two_rivers_never_run_in_a_ring() {
        let (mut beds, mut water, heights) = land(0.5);
        // No lake: each river looks for the other one.
        water.owner = vec![0; N * N];
        for x in 22..=40 {
            let c = 34 * N + x;
            (beds.width[c], beds.natural[c]) = (4.0, 4.0);
            beds.area[c] = 500.0;
            beds.bed[c] = 9.5;
            beds.receiver[c] = (c - 1) as u32;
        }
        beds.run_on(&water, &heights, SIZES);
        for start in [32 * N + 4, 34 * N + 40] {
            let (mut c, mut count) = (start, 0);
            while beds.receiver[c] as usize != c {
                c = beds.receiver[c] as usize;
                count += 1;
                assert!(count < N * N, "a ring at {c}");
            }
        }
    }

    #[test]
    fn a_river_does_not_go_over_a_hill() {
        let (mut beds, water, heights) = land(RISE_M + 1.0);
        let before = beds.receiver.clone();
        assert_eq!(beds.run_on(&water, &heights, SIZES), 0);
        assert_eq!(beds.receiver, before);
    }
}

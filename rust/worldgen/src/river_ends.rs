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
        // No way through the river itself.
        let goes_to_me = |c: usize| {
            let mut at = c;
            loop {
                let r = self.receiver[at] as usize;
                if at == m {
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
                    None => wet[c] && self.bed[c] < self.bed[m] + 0.1 && !goes_to_me(c),
                };
                if here {
                    let mut way = vec![c];
                    let mut at = c;
                    while at != m {
                        at = best[&at].1;
                        way.push(at);
                    }
                    way.reverse();
                    return (way.len() > 1).then_some(way);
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

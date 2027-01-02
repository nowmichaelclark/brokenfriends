//! Mends the shores that later work cut (2026-12-27).
//!
//! The lakes get their level from the first ground. After that, the beds of
//! the rivers, the falls and the roads cut the ground. A cut beside a lake can
//! take its rim away: the water then ends in the air. Each such shore gets a
//! low rim of rock again. A small lake that lost its whole bed goes dry.

use crate::heightmap::HeightMap;
use crate::water::{RiverEdge, Water, WaterKind};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// The rim stands this much over the water, in metres.
const OVER_M: f32 = 0.15;
/// Water this much lower than the lake is another water, in metres.
const SAME_M: f32 = 0.7;
/// The water over the lip of an outlet, in metres.
const LIP_M: f32 = 0.7;
/// Two rivers side by side are two waters from this difference, in metres.
const RIVERS_M: f32 = 0.3;
/// The ground behind the lip of a fall is never this much lower, in metres.
const UNDERCUT_M: f32 = 5.0;
/// The horn of rock of a lost fall is at most this far from its lip.
const HORN_M: f32 = 16.0;
/// The rock under the water behind a lip goes this far back, in metres.
const SILL_M: f32 = 26.0;
/// Ground this far under a shore is a cliff that no rim closes, in metres.
const CLIFF_M: f32 = 9.0;
/// A lake with fewer wet samples than this can go dry.
const SMALL: usize = 12_000;

/// Closes the cut shores of the lakes and the ponds.
pub(crate) fn mend(water: &mut Water, heights: &mut HeightMap) {
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    let level = water.level_field();
    let half = n as f32 * 0.5;
    // The box of a body can be too small: a fall gives samples to a lake.
    let mut all = vec![Vec::new(); water.bodies.len()];
    for z in 1..n - 1 {
        for i in z * n + 1..(z + 1) * n - 1 {
            let o = water.owner[i] as usize;
            if o != 0 && water.bodies[o - 1].kind != WaterKind::River {
                all[o - 1].push(i);
            }
        }
    }
    let mut edges = Vec::new();
    for (b, wet) in all.iter().enumerate() {
        let body = &water.bodies[b];
        let id = b as u16 + 1;
        let top = body.level;
        let spill = body.spill_sample.1 as usize * n + body.spill_sample.0 as usize;
        let (mut rim, mut lost) = (Vec::new(), 0);
        // Where a river leaves the lake, the bed is a low lip.
        let mut lip = Vec::new();
        for &i in wet {
            let (x, z) = (i % n, i / n);
            let mut open = 0.0f32;
            for j in around(i, n) {
                if water.owner[j] == id {
                    continue;
                }
                // Another water at this height, or the ground.
                let there = if water.owner[j] == 0 {
                    heights.data[j]
                } else if level[j] > top - SAME_M {
                    if level[j] < top - 0.1 {
                        lip.push(i);
                    }
                    top
                } else {
                    level[j].max(heights.data[j])
                };
                open = open.max(top - there);
            }
            if open > 0.05 && i != spill {
                let at = |v: usize| (v as f32 - half) * water.spacing;
                if !water.falls.iter().any(|f| f.covers(at(x), at(z), 1.0)) {
                    rim.push(i);
                    lost += usize::from(open > CLIFF_M);
                }
            }
        }
        if lost > 6 && wet.len() < SMALL {
            for &i in wet {
                water.owner[i] = 0;
            }
            continue;
        }
        for i in lip {
            heights.data[i] = heights.data[i].max(top - LIP_M);
        }
        for &i in &rim {
            let low = around(i, n)
                .into_iter()
                .filter(|&j| {
                    let o = water.owner[j] as usize;
                    o != 0 && water.bodies[o - 1].kind == WaterKind::River
                })
                .min_by(|a, b| level[*a].total_cmp(&level[*b]));
            if let Some(j) = low {
                edges.push((i, water.owner[j] - 1, level[j]));
            }
            water.owner[i] = 0;
            heights.data[i] = heights.data[i].max(top + OVER_M);
        }
        // The rim has a foot under the water.
        for &i in &rim {
            for j in around(i, n) {
                if water.owner[j] == id {
                    heights.data[j] = heights.data[j].max(top - 1.0);
                }
            }
        }
    }
    add_edges(water, &edges);
    two_shores(water, heights);
}

/// Two rivers that run side by side at two heights get a low bank between
/// them: the higher one gives up its last row of samples.
pub(crate) fn part_rivers(water: &mut Water, heights: &mut HeightMap) {
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    let level = water.level_field();
    let half = n as f32 * 0.5;
    let river = |o: u16| o != 0 && water.bodies[o as usize - 1].kind == WaterKind::River;
    let near_fall = |i: usize| {
        let at = |v: usize| (v as f32 - half) * water.spacing;
        let (x, z) = (at(i % n), at(i / n));
        water.falls.iter().any(|f| f.covers(x, z, 1.0))
    };
    // The outer row of the bank is the shore of the lower river, the inner
    // row the shore of the higher one: a dry sample has the level of one.
    let mut outer = std::collections::BTreeMap::new();
    for (k, &s) in water.river_samples.iter().enumerate() {
        let i = s as usize;
        let (x, z) = (i % n, i / n);
        if x == 0 || z == 0 || x + 1 >= n || z + 1 >= n || water.river_sample_fall[k] {
            continue;
        }
        let o = water.owner[i];
        // (The four at the sides come first in the list.)
        let low = around(i, n).into_iter().find(|&j| {
            water.owner[j] != o && river(water.owner[j]) && level[i] - level[j] > RIVERS_M
        });
        if let Some(j) = low.filter(|_| !near_fall(i)) {
            outer.insert(i, (k, water.owner[j] - 1, level[j], level[i]));
        }
    }
    if outer.is_empty() {
        return;
    }
    let mut gone: std::collections::HashSet<usize> = outer.values().map(|v| v.0).collect();
    let mut banks = Vec::new();
    for (k, &s) in water.river_samples.iter().enumerate() {
        let i = s as usize;
        let (x, z) = (i % n, i / n);
        if x == 0 || z == 0 || x + 1 >= n || z + 1 >= n || gone.contains(&k) {
            continue;
        }
        let o = water.owner[i];
        let beside = around(i, n)
            .iter()
            .any(|j| outer.contains_key(j) && water.owner[*j] == o);
        if beside && !near_fall(i) {
            banks.push((i, k, o - 1, level[i]));
        }
    }
    gone.extend(banks.iter().map(|b| b.1));
    let edges = outer
        .iter()
        .map(|(&i, v)| (i, v.1, v.2))
        .chain(banks.iter().map(|b| (b.0, b.2, b.3)));
    let edges: Vec<_> = edges.collect();
    crate::fall_site::drop_river_samples(water, &gone);
    for (i, y) in outer
        .iter()
        .map(|(&i, v)| (i, v.3))
        .chain(banks.iter().map(|b| (b.0, b.3)))
    {
        water.owner[i] = 0;
        heights.data[i] = heights.data[i].max(y + OVER_M);
    }
    add_edges(water, &edges);
}

/// Adds dry samples with the level of the river beside them.
fn add_edges(water: &mut Water, edges: &[(usize, u16, f32)]) {
    let new = |&(i, body, level): &(usize, u16, f32)| RiverEdge {
        sample: i as u32,
        body,
        level,
    };
    let mut all: Vec<RiverEdge> = edges.iter().map(new).collect();
    // The new one wins over an old one at the same sample.
    all.append(&mut water.river_edge);
    all.sort_by_key(|e| e.sample);
    all.dedup_by_key(|e| e.sample);
    water.river_edge = all;
}

/// A dry sample between a river and a lake can have the level of one of them
/// only. Where the two differ, the lake gives up one row more, so each water
/// has a shore of its own.
fn two_shores(water: &mut Water, heights: &mut HeightMap) {
    let n = water.size;
    let half = n as f32 * 0.5;
    let mut rim = std::collections::BTreeMap::new();
    for e in &water.river_edge {
        let i = e.sample as usize;
        let (x, z) = (i % n, i / n);
        if x < 2 || z < 2 || x + 2 >= n || z + 2 >= n {
            continue;
        }
        for j in around(i, n) {
            let Some(b) = (water.owner[j] as usize)
                .checked_sub(1)
                .map(|b| &water.bodies[b])
            else {
                continue;
            };
            let spill = b.spill_sample.1 as usize * n + b.spill_sample.0 as usize;
            if b.kind != WaterKind::River && (b.level - e.level).abs() > RIVERS_M && j != spill {
                let at = |v: usize| (v as f32 - half) * water.spacing;
                let (x, z) = (at(j % n), at(j / n));
                if !water.falls.iter().any(|f| f.covers(x, z, 1.0)) {
                    let y = rim.entry(j).or_insert(b.level);
                    // It stands over the higher of the two waters.
                    *y = y.max(e.level.min(b.level + 8.0));
                }
            }
        }
    }
    for (i, top) in rim {
        water.owner[i] = 0;
        heights.data[i] = heights.data[i].max(top + OVER_M);
    }
}

fn around(i: usize, n: usize) -> [usize; 8] {
    [
        i - 1,
        i + 1,
        i - n,
        i + n,
        i - n - 1,
        i - n + 1,
        i + n - 1,
        i + n + 1,
    ]
}

/// Settles a river that hangs over a hole: the pool of a fall was dug under an
/// older piece of it, 4 to 30 m deep. If the hole is closed, the water fills it
/// and there is a pool. If not, this piece of the river is gone.
pub(crate) fn settle_hanging(water: &mut Water, heights: &mut HeightMap) {
    /// The ground beside the water is this far under it, in metres.
    const HANG_M: f32 = 0.6;
    /// The most samples of a new pool.
    const MOST: usize = 1600;
    /// Water with fewer samples than this, and no other water beside it, is gone.
    const PUDDLE: usize = 12;
    /// A river with no fall goes down this much from sample to sample.
    const STEP_M: f32 = 2.4;
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    let level = water.level_field();
    let place: std::collections::HashMap<usize, usize> = water
        .river_samples
        .iter()
        .enumerate()
        .map(|(k, s)| (*s as usize, k))
        .collect();
    let deep = |k: usize| {
        let wide = water.river_cells[water.river_sample_cell[k] as usize].width_m;
        let i = water.river_samples[k] as usize;
        let at = |v: usize| (v as f32 - n as f32 * 0.5) * water.spacing;
        let (x, z) = (at(i % n), at(i / n));
        water.river_sample_level[k] - heights.data[i] > 1.6 + 0.12 * wide
            // Beside a fall that is gone, the mark of it can still be there.
            && !(water.river_sample_fall[k] && water.falls.iter().any(|f| f.covers(x, z, 2.0)))
    };
    let mut seen = std::collections::HashSet::new();
    let mut gone = std::collections::HashSet::new();
    // The new water: its sample, and the sample of the river that it is from.
    let mut pools: BTreeMap<usize, usize> = BTreeMap::new();
    for start in 0..water.river_samples.len() {
        if seen.contains(&start) || !deep(start) {
            continue;
        }
        let top = water.river_sample_level[start];
        let body = water.owner[water.river_samples[start] as usize];
        let (mut old, mut new) = (Vec::new(), BTreeMap::new());
        let (mut open, mut hangs) = (false, false);
        let mut next = vec![(water.river_samples[start] as usize, start)];
        while let Some((i, from)) = next.pop() {
            let (x, z) = (i % n, i / n);
            if x == 0 || z == 0 || x + 1 == n || z + 1 == n || new.len() > MOST {
                open = true;
                break;
            }
            for j in [i - 1, i + 1, i - n, i + n] {
                if let Some(&k) = place.get(&j) {
                    let l = water.river_sample_level[k];
                    if (l - top).abs() < RIVERS_M {
                        if deep(k) && seen.insert(k) {
                            old.push(k);
                            next.push((j, k));
                        }
                    } else {
                        open |= l < top;
                    }
                } else if water.owner[j] != 0 {
                    open |= level[j] < top - RIVERS_M;
                } else if heights.data[j] < top - 0.02 && !new.contains_key(&j) {
                    hangs |= heights.data[j] < top - HANG_M;
                    new.insert(j, from);
                    next.push((j, from));
                }
            }
        }
        if !hangs {
            continue;
        }
        if open {
            gone.insert(start);
            gone.extend(old);
        } else {
            debug_assert!(body != 0);
            pools.extend(new);
        }
    }
    // Where a fall is gone, its water stays as steps on the slope. The mesh of a
    // river draws none there.
    let at = |v: usize| (v as f32 - n as f32 * 0.5) * water.spacing;
    let covered = |i: usize| {
        let (x, z) = (at(i % n), at(i / n));
        water.falls.iter().any(|f| f.covers(x, z, 2.0))
    };
    let mut sills = Vec::new();
    for (k, &s) in water.river_samples.iter().enumerate() {
        let i = s as usize;
        let own = water.river_sample_level[k];
        let step = near4(i, n).any(|j| {
            water.owner[j] == water.owner[i]
                && place
                    .get(&j)
                    .is_some_and(|q| (water.river_sample_level[*q] - own).abs() > STEP_M)
        });
        if step && !covered(i) {
            gone.insert(k);
            // In a deep bed the water above the step then stood against air: a
            // sill of rock holds it back.
            if own - heights.data[i] > 1.2 {
                sills.push((i, own + 0.25));
            }
        }
    }
    for (i, top) in sills {
        heights.data[i] = top;
    }
    if gone.is_empty() && pools.is_empty() {
        return;
    }
    for k in &gone {
        water.owner[water.river_samples[*k] as usize] = 0;
    }
    // A puddle that is left between two cuts.
    let near = gone.iter().flat_map(|k| {
        let i = water.river_samples[*k] as usize;
        (-3..=3).flat_map(move |b: isize| {
            (-3..=3).map(move |a: isize| (i as isize + b * n as isize + a) as usize)
        })
    });
    let near: std::collections::BTreeSet<usize> = near.filter(|i| place.contains_key(i)).collect();
    for i in near {
        let (mut seen, mut next) = (vec![i], vec![i]);
        while let (Some(i), true) = (next.pop(), seen.len() < PUDDLE) {
            for j in near4(i, n) {
                if (water.owner[j] != 0 || pools.contains_key(&j)) && !seen.contains(&j) {
                    seen.push(j);
                    next.push(j);
                }
            }
        }
        if water.owner[i] != 0 && seen.len() < PUDDLE {
            for j in seen {
                water.owner[j] = 0;
                gone.extend(place.get(&j));
            }
        }
    }
    let mut edges = Vec::new();
    for (&i, &k) in &pools {
        water.owner[i] = water.owner[water.river_samples[k] as usize];
        for j in around(i, n) {
            if water.owner[j] == 0 && !pools.contains_key(&j) {
                edges.push((j, water.owner[i] - 1, water.river_sample_level[k]));
            }
        }
    }
    for (&i, &k) in &pools {
        water.river_samples.push(i as u32);
        water.river_sample_cell.push(water.river_sample_cell[k]);
        water.river_sample_level.push(water.river_sample_level[k]);
        water.river_sample_flow.push([0.0; 2]);
        water.river_sample_foam.push(0.0);
        water.river_sample_fall.push(false);
    }
    crate::fall_site::drop_river_samples(water, &gone);
    sort_river(water);
    add_edges(water, &edges);
    drop_edges(water);
    // A dam between two reaches of a river: its samples had the level of the
    // upper one, so the lower water went up the face of the dam.
    let level = water.level_field();
    let owner = &water.owner;
    for e in &mut water.river_edge {
        let i = e.sample as usize;
        if !(1..n - 1).contains(&(i % n)) || !(1..n - 1).contains(&(i / n)) {
            continue;
        }
        let low = around(i, n)
            .iter()
            .filter(|&&j| owner[j] == e.body + 1)
            .fold(f32::MAX, |l, &j| l.min(level[j]));
        if low < e.level - STEP_M && heights.data[i] > e.level {
            e.level = low;
        }
    }
}

/// Takes away the arms of a river that are one sample wide and go nowhere: the
/// end of an old bed beside a lake. On a diagonal such an arm is a saw. The
/// ground closes over it.
pub(crate) fn drop_thin_arms(water: &mut Water, heights: &mut HeightMap) {
    /// A shorter arm is the corner of a bank.
    const LEAST: usize = 4;
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    let wet = |i: usize| water.owner[i] != 0;
    let thin = |i: usize| {
        let (x, z) = (i % n, i / n);
        x > 1
            && z > 1
            && x + 2 < n
            && z + 2 < n
            && ![0, 1, n, n + 1].iter().any(|o| {
                let c = i - o;
                wet(c) && wet(c + 1) && wet(c + n) && wet(c + n + 1)
            })
    };
    let arms: BTreeMap<usize, usize> = water
        .river_samples
        .iter()
        .enumerate()
        .filter(|(k, s)| !water.river_sample_fall[*k] && thin(**s as usize))
        .map(|(k, s)| (*s as usize, k))
        .collect();
    let mut seen = std::collections::HashSet::new();
    let mut gone = std::collections::HashSet::new();
    let mut raise = Vec::new();
    for &start in arms.keys() {
        if !seen.insert(start) {
            continue;
        }
        let (mut all, mut next) = (vec![start], vec![start]);
        // Where the arm meets the rest of the water.
        let mut ends = std::collections::HashSet::new();
        while let Some(i) = next.pop() {
            for j in around(i, n) {
                if arms.contains_key(&j) {
                    if seen.insert(j) {
                        all.push(j);
                        next.push(j);
                    }
                } else if water.owner[j] == water.owner[i] {
                    ends.insert(j);
                }
            }
        }
        // One place is some samples side by side.
        let one = ends.iter().all(|a| {
            ends.iter()
                .all(|b| (a % n).abs_diff(b % n) <= 3 && (a / n).abs_diff(b / n) <= 3)
        });
        if all.len() < LEAST || !one {
            continue;
        }
        for i in all {
            gone.insert(arms[&i]);
            let dry = around(i, n)
                .into_iter()
                .filter(|j| !wet(*j))
                .map(|j| heights.data[j])
                .fold(f32::MIN, f32::max);
            raise.push((i, dry));
        }
    }
    if gone.is_empty() {
        return;
    }
    for (i, h) in raise {
        water.owner[i] = 0;
        heights.data[i] = heights.data[i].max(h);
    }
    crate::fall_site::drop_river_samples(water, &gone);
    drop_edges(water);
}

/// Takes away the marks of dry samples that no river is beside now.
fn drop_edges(water: &mut Water) {
    let n = water.size;
    let owner = &water.owner;
    water.river_edge.retain(|e| {
        let i = e.sample as usize;
        let inside = (1..n - 1).contains(&(i % n)) && (1..n - 1).contains(&(i / n));
        !inside || (owner[i] == 0 && around(i, n).iter().any(|&j| owner[j] == e.body + 1))
    });
}

/// The samples beside one, without those over the border of the zone.
fn near4(i: usize, n: usize) -> impl Iterator<Item = usize> {
    let (x, z) = (i % n, i / n);
    [
        (x > 0).then(|| i - 1),
        (x + 1 < n).then(|| i + 1),
        (z > 0).then(|| i - n),
        (z + 1 < n).then(|| i + n),
    ]
    .into_iter()
    .flatten()
}

/// Puts the samples of the rivers in their order again.
fn sort_river(water: &mut Water) {
    let mut by: Vec<usize> = (0..water.river_samples.len()).collect();
    by.sort_by_key(|k| water.river_samples[*k]);
    fn put<T: Copy>(v: &mut Vec<T>, by: &[usize]) {
        *v = by.iter().map(|k| v[*k]).collect();
    }
    put(&mut water.river_samples, &by);
    put(&mut water.river_sample_cell, &by);
    put(&mut water.river_sample_level, &by);
    put(&mut water.river_sample_flow, &by);
    put(&mut water.river_sample_foam, &by);
    put(&mut water.river_sample_fall, &by);
}

/// Fills the pits in the beds of the rivers. Where a river lost a fall, or two
/// cuts met, some samples of its bed can be 3 to 30 m deep in a brook that is
/// half a metre deep: a wall of water beside them. The pools under the falls
/// stay.
pub(crate) fn fill_pits(water: &Water, heights: &mut HeightMap) {
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    let half = n as f32 * 0.5;
    let feet: Vec<([f32; 3], f32)> = water
        .falls
        .iter()
        .map(|f| (f.bottom(), 0.5 * f.width_m + f.course.at(1e9).pool + 7.0))
        .collect();
    for (k, &s) in water.river_samples.iter().enumerate() {
        let i = s as usize;
        let level = water.river_sample_level[k];
        let deep = level - heights.data[i];
        let wide = water.river_cells[water.river_sample_cell[k] as usize].width_m;
        let most = 1.6 + 0.12 * wide;
        if deep <= most || water.river_sample_fall[k] {
            continue;
        }
        let at = |v: usize| (v as f32 - half) * water.spacing;
        let (x, z) = (at(i % n), at(i / n));
        let pool = feet
            .iter()
            .any(|(p, r)| (p[0] - x).hypot(p[2] - z) < *r && (p[1] - level).abs() < 1.5);
        if !pool || deep > most + 6.0 {
            heights.data[i] = level - 0.6 * most;
        }
    }
}

/// Raises the floor of the lake behind the lip of a fall to a slope of rock.
fn sill(water: &Water, heights: &mut HeightMap, top: [f32; 3]) {
    let n = water.size;
    let half = n as f32 * 0.5;
    let reach = SILL_M / water.spacing;
    let at = |v: f32| v / water.spacing + half;
    let (cx, cz) = (at(top[0]), at(top[2]));
    let range = |c: f32| (c - reach).max(0.0) as usize..=((c + reach) as usize).min(n - 1);
    for z in range(cz) {
        for x in range(cx) {
            let i = z * n + x;
            let o = water.owner[i] as usize;
            if o == 0 || water.bodies[o - 1].kind == WaterKind::River {
                continue;
            }
            let far = (x as f32 - cx).hypot(z as f32 - cz) * water.spacing;
            if far < SILL_M {
                let floor = top[1] - 1.2 - 0.75 * far;
                heights.data[i] = heights.data[i].max(floor.min(water.bodies[o - 1].level - 0.6));
            }
        }
    }
}

/// Takes falls out of the water, with all the river samples of their cells and
/// of some more `cells`. Gives the falls, and the samples that are dry now:
/// `drop_river_samples` has to forget them.
fn take_out(
    water: &mut Water,
    out: &[bool],
    more: &std::collections::HashSet<u32>,
) -> (
    Vec<crate::waterfalls::Waterfall>,
    std::collections::HashSet<usize>,
) {
    let new = |old: u32| -> Option<u32> {
        let k = old as usize;
        (!out[k]).then(|| out[..k].iter().filter(|o| !**o).count() as u32)
    };
    let (mut gone, mut kept) = (Vec::new(), Vec::new());
    for (k, mut f) in std::mem::take(&mut water.falls).into_iter().enumerate() {
        if out[k] {
            gone.push(f);
        } else {
            f.joins = f.joins.and_then(new);
            kept.push(f);
        }
    }
    water.falls = kept;
    let cells: std::collections::HashSet<u32> = gone
        .iter()
        .flat_map(|f| f.cells.iter().copied())
        .chain(more.iter().copied())
        .collect();
    let mut samples = std::collections::HashSet::new();
    for (k, c) in water.river_sample_cell.iter().enumerate() {
        if cells.contains(c) {
            samples.insert(k);
            water.owner[water.river_samples[k] as usize] = 0;
        }
    }
    (gone, samples)
}

/// Fills the small arms of a lake that reach in beside a river high over it: only
/// a thin rib of rock stood between the two waters, with a wall on each side. A
/// natural bank takes their place.
pub(crate) fn bank_up_lakes(water: &mut Water, heights: &mut HeightMap) {
    /// The river is this much higher than the lake, in metres.
    const OVER_LAKE_M: f32 = 8.0;
    /// The bank starts this far out from the river, and ends this far out.
    const LEVEL_M: f32 = 3.0;
    const REACH_M: f32 = 15.0;
    /// The slope of the bank.
    const SLOPE: f32 = 1.15;
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    let half = n as f32 * 0.5;
    let lake = |i: usize| -> Option<f32> {
        let b = &water.bodies[(water.owner[i] as usize).checked_sub(1)?];
        (b.kind != WaterKind::River).then_some(b.level)
    };
    let r = (REACH_M / water.spacing) as isize;
    let on = |v: isize| (1..n as isize - 1).contains(&v);
    // Below the brink of a fall, and round its foot, the water is open.
    let falls = |x: f32, z: f32, low: f32| {
        water.falls.iter().any(|f| {
            let t = f.top();
            let near = f.width_m + f.length_m + 2.0 * REACH_M;
            if (x - t[0]).abs() > near || (z - t[2]).abs() > near {
                return false;
            }
            let foot = f.bottom();
            if (x - foot[0]).hypot(z - foot[2]) < 0.5 * f.width_m + 0.3 * REACH_M {
                return true;
            }
            let c = &f.course;
            !c.pts.is_empty()
                && c.project(x, z).is_some_and(|(s, a)| {
                    let p = c.at(c.sigma(s, a));
                    p.water < low + OVER_LAKE_M && a.abs() < p.half + p.pool + REACH_M
                })
        })
    };
    let mut bank: std::collections::BTreeMap<usize, f32> = BTreeMap::new();
    for (&s, &l) in water.river_samples.iter().zip(&water.river_sample_level) {
        let (x, z) = ((s as usize % n) as isize, (s as usize / n) as isize);
        let low = |dx: isize, dz: isize| {
            let (x, z) = (x + dx, z + dz);
            (on(x) && on(z))
                .then(|| lake(z as usize * n + x as usize))
                .flatten()
                .is_some_and(|b| b < l - OVER_LAKE_M)
        };
        let a = r * 7 / 10;
        let all = [
            (r, 0),
            (-r, 0),
            (0, r),
            (0, -r),
            (a, a),
            (a, -a),
            (-a, a),
            (-a, -a),
        ];
        if !all.iter().any(|&(x, z)| low(x, z) || low(x / 2, z / 2)) {
            continue;
        }
        for dz in -r..=r {
            for dx in -r..=r {
                let far = ((dx * dx + dz * dz) as f32).sqrt() * water.spacing;
                if far > REACH_M || !on(x + dx) || !on(z + dz) {
                    continue;
                }
                let top = l - 0.2 - SLOPE * (far - LEVEL_M).max(0.0);
                let e = bank.entry((z + dz) as usize * n + (x + dx) as usize);
                let e = e.or_insert(top);
                *e = e.max(top);
            }
        }
    }
    let at = |i: usize| [i % n, i / n].map(|v| (v as f32 - half) * water.spacing);
    let put: Vec<(usize, f32)> = bank
        .into_iter()
        .filter(|&(i, top)| {
            let [x, z] = at(i);
            match lake(i) {
                Some(l) => top > l && !falls(x, z, l),
                None => water.owner[i] == 0 && top > heights.data[i],
            }
        })
        .collect();
    // Dry ground gets the bank only beside a filled arm.
    let arm: std::collections::BTreeSet<usize> = put
        .iter()
        .map(|p| p.0)
        .filter(|i| water.owner[*i] != 0)
        .collect();
    // How far each place of an arm is from the water that stays: the bank goes
    // down to it, or it ended as a straight wall.
    let steps = (1.5 * REACH_M / water.spacing) as u32;
    let mut out: BTreeMap<usize, u32> = BTreeMap::new();
    let mut edge: Vec<usize> = arm
        .iter()
        .copied()
        .filter(|&i| {
            around(i, n)
                .iter()
                .any(|j| !arm.contains(j) && lake(*j).is_some())
        })
        .collect();
    for k in 1..steps {
        for &i in &edge {
            out.entry(i).or_insert(k);
        }
        let next: std::collections::BTreeSet<usize> = edge
            .iter()
            .flat_map(|&i| around(i, n))
            .filter(|j| arm.contains(j) && !out.contains_key(j))
            .collect();
        edge = next.into_iter().collect();
    }
    let banks: Vec<(usize, f32, Option<f32>)> = put
        .into_iter()
        .filter_map(|(i, top)| {
            if let Some(l) = lake(i) {
                let far = out.get(&i).copied().unwrap_or(steps) as f32 * water.spacing;
                return Some((i, top.min(l - 1.5 + 1.5 * far), Some(l)));
            }
            let m = 4isize;
            let beside = (-m..=m).any(|dz| {
                (-m..=m).any(|dx| arm.contains(&((i as isize + dz * n as isize + dx) as usize)))
            });
            beside.then_some((i, top, None))
        })
        .collect();
    for (i, top, level) in banks {
        heights.data[i] = heights.data[i].max(top);
        if level.is_some_and(|l| heights.data[i] > l) {
            water.owner[i] = 0;
        }
    }
}

/// Takes away the head of a small stream that runs on a wall: the beds and the
/// pools beside it were dug deeper than its own, and it stood over both sides.
/// The stream starts below that place.
pub(crate) fn drop_streams_on_walls(water: &mut Water, heights: &mut HeightMap) {
    /// The ground is looked at this far past the shores, in metres.
    const SIDE_M: f32 = 12.0;
    /// The stream goes if it stands this much over both sides.
    const MOST_M: f32 = 5.0;
    /// Only a stream as narrow as this, in metres, with so many cells at most.
    const NARROW_M: f32 = 7.0;
    const CELLS: usize = 140;
    if water.river_cells.is_empty() {
        return;
    }
    let cells = &water.river_cells;
    let mut in_fall = vec![u32::MAX; cells.len()];
    for (k, f) in water.falls.iter().enumerate() {
        for c in &f.cells {
            in_fall[*c as usize] = k as u32;
        }
    }
    let mut up: Vec<Vec<u32>> = vec![Vec::new(); cells.len()];
    for (k, c) in cells.iter().enumerate() {
        if let Some(u) = up.get_mut(c.next as usize) {
            u.push(k as u32);
        }
    }
    let on_wall = |k: usize| {
        let c = &cells[k];
        let to = cells.get(c.next as usize)?;
        let (dx, dz) = (to.at[0] - c.at[0], to.at[1] - c.at[1]);
        let l = dx.hypot(dz);
        if l < 0.1 || in_fall[k] != u32::MAX || c.width_m > NARROW_M {
            return None;
        }
        let out = (c.width_m * 0.5 + SIDE_M) / l;
        let side = |s: f32| heights.sample_world(c.at[0] - dz * out * s, c.at[1] + dx * out * s);
        (c.level - side(1.0).max(side(-1.0)) > MOST_M).then_some(k as u32)
    };
    let mut gone = std::collections::HashSet::new();
    for from in (0..cells.len()).filter_map(on_wall) {
        let mut all = vec![from];
        let mut i = 0;
        while i < all.len() && all.len() <= CELLS {
            all.extend(&up[all[i] as usize]);
            i += 1;
        }
        if all.len() <= CELLS {
            gone.extend(all);
        }
    }
    if gone.is_empty() {
        return;
    }
    // A fall goes with its first cells. The river under it then has no water
    // from there: it goes down to the next place where another stream comes in.
    let mut out = vec![false; water.falls.len()];
    let mut next: Vec<u32> = gone.iter().copied().collect();
    while let Some(k) = next.pop() {
        let f = in_fall[k as usize];
        if f != u32::MAX && !out[f as usize] {
            out[f as usize] = true;
            for c in &water.falls[f as usize].cells {
                if gone.insert(*c) {
                    next.push(*c);
                }
            }
        }
    }
    let (_, samples) = take_out(water, &out, &gone);
    // The dry bed has no wall at its sides any more. Each step looks at the
    // ground that the step before it changed, so the order has to be the same
    // each time.
    let mut in_order: Vec<usize> = samples.iter().copied().collect();
    in_order.sort_unstable();
    for k in &in_order {
        let i = water.river_samples[*k] as usize;
        let low = around(i, water.size)
            .into_iter()
            .map(|j| heights.data[j])
            .fold(f32::MAX, f32::min);
        heights.data[i] = heights.data[i].min(low + 1.5);
    }
    for k in &gone {
        water.river_cells[*k as usize].next = u32::MAX;
    }
    crate::fall_site::drop_river_samples(water, &samples);
}

/// Takes away the falls that lost the river over their lip: the pool of
/// another fall was dug behind them. The water stood there as a torn sheet on
/// a horn of rock (seeded 42 at (-206, -96)).
pub(crate) fn drop_undercut_falls(water: &mut Water, heights: &mut HeightMap) {
    let undercut = |f: &crate::waterfalls::Waterfall| {
        let (top, foot) = (f.top(), f.bottom());
        let deep = UNDERCUT_M.max(0.25 * (top[1] - foot[1]));
        let side = [-f.dir[1], f.dir[0]];
        // The whole lip has a hole behind it.
        [3.0, 4.5, 6.0].iter().any(|back| {
            [-1.0, 0.0, 1.0].iter().all(|a| {
                let x = top[0] - f.dir[0] * back + side[0] * a;
                let z = top[2] - f.dir[1] * back + side[1] * a;
                heights.sample_world(x, z) < top[1] - deep
            })
        })
    };
    let mut out: Vec<bool> = water.falls.iter().map(undercut).collect();
    for (f, out) in water.falls.iter().zip(&mut out).filter(|(_, o)| **o) {
        // A deep lake can stand behind the lip: then the water is there, and
        // only the wall of rock under the lip is too thin.
        let top = f.top();
        *out = ![3.0, 4.5, 6.0].iter().all(|back| {
            let (x, z) = (top[0] - f.dir[0] * back, top[2] - f.dir[1] * back);
            water
                .at(heights, x, z)
                .is_some_and(|w| w.level > top[1] - SAME_M)
        });
        if !*out {
            sill(water, heights, top);
        }
    }
    if !out.contains(&true) {
        return;
    }
    let (gone, samples) = take_out(water, &out, &std::collections::HashSet::new());
    // The horn of rock under the old lip goes too: a slope up from the hole
    // that was dug behind it.
    let n = water.size;
    let half = n as f32 * 0.5;
    for f in &gone {
        let top = f.top();
        let hole = [3.0f32, 4.5, 6.0]
            .map(|b| [top[0] - f.dir[0] * b, top[2] - f.dir[1] * b])
            .into_iter()
            .min_by(|a, b| {
                let h = |p: &[f32; 2]| heights.sample_world(p[0], p[1]);
                h(a).total_cmp(&h(b))
            })
            .unwrap_or([top[0], top[2]]);
        let floor = heights.sample_world(hole[0], hole[1]);
        for k in &samples {
            let i = water.river_samples[*k] as usize;
            let at = [i % n, i / n].map(|v| (v as f32 - half) * water.spacing);
            let d = (at[0] - hole[0]).hypot(at[1] - hole[1]);
            if d < HORN_M {
                heights.data[i] = heights.data[i].min(floor + 1.3 * d);
            }
        }
    }
    crate::fall_site::drop_river_samples(water, &samples);
}

/// Puts a shoulder of rock beside a river at the edge of a drop, where the
/// ground fell away on both sides of it. The higher side gets it.
pub(crate) fn shoulder_rivers(water: &Water, heights: &mut HeightMap) {
    /// The ground is looked at this far past the shores, in metres.
    const SIDE_M: f32 = 12.0;
    /// Less than this over both sides is a river on a bank.
    const MOST_M: f32 = 5.0;
    const SLOPE: f32 = 0.5;
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    let half = n as f32 * 0.5;
    let in_fall: std::collections::HashSet<u32> = water
        .falls
        .iter()
        .flat_map(|f| f.cells.iter().copied())
        .collect();
    for (k, c) in water.river_cells.iter().enumerate() {
        let Some(to) = water.river_cells.get(c.next as usize) else {
            continue;
        };
        let (dx, dz) = (to.at[0] - c.at[0], to.at[1] - c.at[1]);
        let l = dx.hypot(dz);
        if l < 0.1 || in_fall.contains(&(k as u32)) {
            continue;
        }
        let edge = c.width_m * 0.5;
        let out = [-dz / l, dx / l];
        let at = |m: f32| [c.at[0] + out[0] * m, c.at[1] + out[1] * m];
        let ground = |m: f32| heights.sample_world(at(m)[0], at(m)[1]);
        let (a, b) = (ground(edge + SIDE_M), ground(-edge - SIDE_M));
        if c.level - a.max(b) < MOST_M {
            continue;
        }
        let side = if a >= b { 1.0 } else { -1.0 };
        let reach = edge + SIDE_M + 6.0;
        let [cx, cz] = c.at.map(|v| v / water.spacing + half);
        let r = reach / water.spacing;
        let on = |v: f32| (v.max(1.0) as usize).min(n - 2);
        for z in on(cz - r)..=on(cz + r) {
            for x in on(cx - r)..=on(cx + r) {
                let i = z * n + x;
                let (px, pz) = (
                    (x as f32 - cx) * water.spacing,
                    (z as f32 - cz) * water.spacing,
                );
                let across = (px * out[0] + pz * out[1]) * side;
                let along = (px * out[1] - pz * out[0]).abs();
                if water.owner[i] != 0 || across < edge - 1.0 {
                    continue;
                }
                let top = c.level + 0.3 - SLOPE * (across - edge - 2.0).max(0.0) - 1.2 * along;
                heights.data[i] = heights.data[i].max(top);
            }
        }
    }
}

/// Takes the twist out of the squares of a cliff beside a lake. A wall that
/// follows the steps of the grid had a rib in the light at each step.
pub(crate) fn ease_ribs(water: &Water, heights: &mut HeightMap) {
    /// So far from a lake, in samples.
    const NEAR: usize = 4;
    /// A square keeps this much of its twist, in metres.
    const KEEP_M: f32 = 1.2;
    const ROUNDS: usize = 5;
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    let lake = |i: usize| {
        let o = water.owner[i] as usize;
        (o != 0 && water.bodies[o - 1].kind != WaterKind::River).then(|| water.bodies[o - 1].level)
    };
    // The level that the ground near a shore stays over.
    let mut floor: BTreeMap<usize, f32> = BTreeMap::new();
    for z in NEAR..n - NEAR {
        for i in z * n + NEAR..(z + 1) * n - NEAR {
            let Some(level) = lake(i) else {
                continue;
            };
            if [i - 1, i + 1, i - n, i + n]
                .iter()
                .all(|&j| water.owner[j] != 0)
            {
                continue;
            }
            for row in 0..=2 * NEAR {
                let first = i + row * n - NEAR * n - NEAR;
                for j in first..=first + 2 * NEAR {
                    if water.owner[j] == 0 {
                        let f = floor.entry(j).or_insert(level);
                        *f = f.max(level);
                    }
                }
            }
        }
    }
    for _ in 0..ROUNDS {
        for &i in floor.keys() {
            let four = [i, i + 1, i + n, i + n + 1];
            if four[1..].iter().any(|j| !floor.contains_key(j)) {
                continue;
            }
            let [a, b, c, d] = four.map(|j| heights.data[j]);
            let twist = a - b - c + d;
            let over = (twist.abs() - KEEP_M).max(0.0) * twist.signum() * 0.25;
            if over == 0.0 {
                continue;
            }
            for (j, by) in four.into_iter().zip([-over, over, over, -over]) {
                let low = (floor[&j] + 0.1).min(heights.data[j]);
                heights.data[j] = (heights.data[j] + by).max(low);
            }
        }
    }
}

/// Cuts a notch for a thin fall that runs beside a wall: its bed is less than
/// two samples wide, and the ground between the samples stood over it.
pub(crate) fn free_buried_falls(water: &Water, heights: &mut HeightMap) {
    /// Ground this much over the water hides it, in metres.
    const OVER_M: f32 = 1.0;
    /// Only a fall with a bed as narrow as this, in metres from the middle.
    const NARROW_M: f32 = 1.6;
    /// The floor of the notch, in metres from the middle.
    const FLOOR_M: f32 = 1.1;
    /// How far the notch reaches, and the rise of its sides.
    const REACH_M: f32 = 3.0;
    const RISE: f32 = 7.0;
    let n = heights.size;
    let half = n as f32 * 0.5;
    for f in water.falls.iter().filter(|f| f.hole.is_none()) {
        for p in f.course.pts.iter().filter(|p| p.half < NARROW_M) {
            if heights.sample_world(p.x, p.z) < p.water + OVER_M {
                continue;
            }
            let [cx, cz] = [p.x, p.z].map(|v| v / heights.spacing + half);
            let r = REACH_M / heights.spacing;
            let on = |v: f32| (v.max(0.0) as usize).min(n - 1);
            for z in on(cz - r)..=on(cz + r + 1.0) {
                for x in on(cx - r)..=on(cx + r + 1.0) {
                    let d = (x as f32 - cx).hypot(z as f32 - cz) * heights.spacing;
                    if d <= REACH_M {
                        let top = p.bed.min(p.water - 0.1) + RISE * (d - FLOOR_M).max(0.0);
                        let i = z * n + x;
                        heights.data[i] = heights.data[i].min(top);
                    }
                }
            }
        }
    }
}

/// Takes away walls of rock that are one sample thick, and spikes: no rock
/// stands like that, and a bear cannot stand on it. Rock beside water stays
/// over the water.
pub(crate) fn shave_fins(water: &Water, heights: &mut HeightMap) {
    /// A sample stands at most this much over two neighbours across from each
    /// other, in metres.
    const MOST_M: f32 = 2.2;
    let n = heights.size;
    let level = water.level_field();
    // What the rock has to hold back, for each dry sample beside water.
    let hold = |i: usize| {
        around(i, n)
            .into_iter()
            .filter(|&j| level.get(j).is_some_and(|l| !l.is_nan()) && water.owner[j] != 0)
            .map(|j| level[j] + OVER_M)
            .fold(f32::MIN, f32::max)
    };
    for _ in 0..4 {
        let old = heights.data.clone();
        let lower: Vec<(usize, f32)> = (1..n - 1)
            .into_par_iter()
            .flat_map_iter(|z| (1..n - 1).map(move |x| z * n + x))
            .filter_map(|i| {
                let h = old[i];
                let most = [1, n, n + 1, n - 1]
                    .map(|o| old[i - o].max(old[i + o]))
                    .into_iter()
                    .fold(f32::MAX, f32::min)
                    + MOST_M;
                if h <= most || water.owner.get(i).is_some_and(|&o| o != 0) {
                    return None;
                }
                let y = most.max(hold(i));
                (y < h).then_some((i, y))
            })
            .collect();
        if lower.is_empty() {
            break;
        }
        for (i, y) in lower {
            heights.data[i] = y;
        }
    }
}

/// Where a wall of rock came to stand in the sheet of a fall, the fall gets
/// narrow there: a dam beside it has to stay, and the water goes past it.
pub(crate) fn narrow_falls(water: &mut Water, heights: &HeightMap) {
    /// Rock this much over the water line stands in the sheet, in metres.
    const OVER_M: f32 = 5.0;
    /// No fall gets less than this part of its width.
    const LEAST: f32 = 0.35;
    /// The lip and the foot fit the river there: these points stay.
    const ENDS: usize = 3;
    for f in &mut water.falls {
        let c = &f.course;
        if c.pts.is_empty() || c.foot <= c.lip + 2 * ENDS {
            continue;
        }
        let range = c.lip + ENDS..c.foot + 1 - ENDS;
        let free: Vec<f32> = c.pts[range.clone()]
            .iter()
            .enumerate()
            .map(|(k, p)| {
                // The edge of a wide fall is a bow: its sides drop later than
                // the middle. A straight line across met the rock behind them.
                let sigma = c.s_of(range.start + k);
                let side = |s: f32| {
                    let mut o = LEAST * p.half;
                    while o < 0.85 * p.half {
                        let ([x, z], _) = c.place(sigma, s * o);
                        if heights.sample_world(x, z) > p.water + OVER_M {
                            return o;
                        }
                        o += 0.5;
                    }
                    p.half
                };
                side(1.0).min(side(-1.0))
            })
            .collect();
        let mut course = c.clone();
        let mut any = false;
        for (k, i) in range.enumerate() {
            // The sheet draws in before the rock, not at it.
            let near = (0..free.len())
                .filter(|j| j.abs_diff(k) < 24)
                .map(|j| free[j] + 0.12 * j.abs_diff(k).saturating_sub(4) as f32)
                .fold(f32::MAX, f32::min);
            if near < course.pts[i].half {
                course.pts[i].half = near;
                any = true;
            }
        }
        if any {
            crate::fall_site::set_path(f, course);
        }
    }
}

/// Gives each thin rim a second row. A shore of one sample in front of a drop
/// is a blade of rock, and the edge of the water hangs over the drop.
pub(crate) fn thicken(water: &Water, heights: &mut HeightMap) {
    /// The rim gets a second row from this drop behind it, in metres.
    const DROP_M: f32 = 0.6;
    let n = heights.size;
    if water.owner.len() != n * n {
        return;
    }
    let level = water.level_field();
    let half = n as f32 * 0.5;
    let old = &heights.data;
    let free = |i: usize, by: f32| {
        let at = |v: usize| (v as f32 - half) * water.spacing;
        let (x, z) = (at(i % n), at(i / n));
        !water.falls.iter().any(|f| f.covers(x, z, by))
    };
    let raise: Vec<(usize, f32)> = (2..n - 2)
        .into_par_iter()
        .flat_map_iter(|z| (2..n - 2).map(move |x| z * n + x))
        .filter(|&j| water.owner[j] == 0)
        .flat_map_iter(|j| {
            let wet = around(j, n)
                .into_iter()
                .filter(|&i| water.owner[i] != 0)
                .map(|i| level[i])
                .fold(f32::MIN, f32::max);
            let shore = wet > f32::MIN;
            let rim = shore && old[j] >= wet - DROP_M;
            let low = move |k: &usize| rim && water.owner[*k] == 0 && old[*k] < wet - DROP_M;
            around(j, n)
                .into_iter()
                .filter(low)
                .map(move |k| (k, wet + 0.02))
        })
        .filter(|&(k, _)| free(k, 1.5))
        .collect();
    for (k, y) in raise {
        heights.data[k] = heights.data[k].max(y);
    }
    // The first row itself is not under the river that it holds.
    for e in &water.river_edge {
        let (i, y) = (e.sample as usize, e.level);
        if water.owner[i] == 0 && (y - DROP_M..y).contains(&heights.data[i]) {
            heights.data[i] = y + 0.02;
        }
    }
}

/// Lowers the bumps of the bed that come up through the water of a river: they
/// were holes in it. A river that runs down a steep slope gets a deeper bed:
/// the mesh of a thin sheet of water lies partly under the slope.
pub(crate) fn sink_bumps(water: &Water, heights: &mut HeightMap) {
    /// The water goes down this much for each metre at a steep place.
    const STEEP_M: f32 = 0.45;
    let n = heights.size;
    if water.owner.len() != n * n {
        return;
    }
    let level = water.level_field();
    let river = |i: usize| {
        let o = water.owner[i] as usize;
        o != 0 && water.bodies[o - 1].kind == WaterKind::River
    };
    let half = n as f32 * 0.5;
    for z in 1..n - 1 {
        for i in z * n + 1..(z + 1) * n - 1 {
            if !river(i) {
                continue;
            }
            let round = [i - 1, i + 1, i - n, i + n];
            let inner = round.iter().all(|j| river(*j));
            let steep = round
                .iter()
                .filter(|j| water.owner[**j] == water.owner[i])
                .map(|j| (level[*j] - level[i]).abs())
                .fold(0.0, f32::max);
            let deep = if steep > STEEP_M * water.spacing {
                0.5
            } else if inner && heights.data[i] > level[i] - 0.05 {
                0.25
            } else {
                continue;
            };
            let at = |v: usize| (v as f32 - half) * water.spacing;
            let (x, z) = (at(i % n), at(i / n));
            if !water.falls.iter().any(|f| f.covers(x, z, 2.0)) {
                heights.data[i] = heights.data[i].min(level[i] - deep);
            }
        }
    }
}

/// The cells of a river that has no water there any more lead nowhere.
pub(crate) fn forget_dry_cells(water: &mut Water) {
    let n = water.size;
    let half = n as f32 * 0.5;
    let mut in_fall = vec![false; water.river_cells.len()];
    for c in water.falls.iter().flat_map(|f| &f.cells) {
        in_fall[*c as usize] = true;
    }
    for (c, _) in water
        .river_cells
        .iter_mut()
        .zip(in_fall)
        .filter(|(_, f)| !f)
    {
        let r = (c.width_m * 0.5 / water.spacing) as isize + 1;
        let [x, z] = c.at.map(|v| (v / water.spacing + half).round() as isize);
        let on = |v: isize| (0..n as isize).contains(&v);
        let wet = (z - r..=z + r)
            .flat_map(|z| (x - r..=x + r).map(move |x| (x, z)))
            .any(|(x, z)| on(x) && on(z) && water.owner[z as usize * n + x as usize] != 0);
        if !wet {
            c.next = u32::MAX;
        }
    }
}

/// Two falls that follow each other down one cliff, with no level water between
/// them, are one fall. The sheet of the upper one flew out and ended in the air,
/// over the start of the lower one. On a ledge the two stay two.
pub(crate) fn join_split_falls(water: &mut Water) {
    const SAME_M: f32 = 1.2;
    /// The water goes down by this for each metre on both sides of the joint.
    const STEEP: f32 = 1.5;
    const NEAR_M: f32 = 4.0;
    // The lower one goes on down at once. A little later it can reach its ledge.
    const LOW: (f32, f32) = (1.0, 1.4);
    // How steep a course is over its first `near` metres, from the end that comes
    // first.
    fn steep<'a>(pts: impl Iterator<Item = &'a crate::fall_site::CoursePoint>, near: f32) -> f32 {
        let mut first: Option<&crate::fall_site::CoursePoint> = None;
        let mut out = 0.0;
        for p in pts {
            let s = *first.get_or_insert(p);
            let run = (p.x - s.x).hypot(p.z - s.z);
            out = (p.bed - s.bed).abs() / run.max(0.1);
            if run > near {
                break;
            }
        }
        out
    }
    let falls = &mut water.falls;
    let mut a = 0;
    while a < falls.len() {
        let after = falls[a].course.pts.last().copied().filter(|_| {
            let f = &falls[a];
            let sheer = steep(f.course.pts.iter().rev(), NEAR_M) > STEEP;
            sheer && f.joins.is_none() && f.hole.is_none() && f.feature.of_river()
        });
        let next = after.and_then(|e| {
            falls.iter().enumerate().position(|(i, f)| {
                let s = f.course.pts.first();
                i != a
                    && f.hole.is_none()
                    && steep(f.course.pts.iter(), LOW.1) > LOW.0
                    && s.is_some_and(|s| {
                        (s.x - e.x).hypot(s.z - e.z) < SAME_M && (s.bed - e.bed).abs() < SAME_M
                    })
            })
        });
        let Some(b) = next else {
            a += 1;
            continue;
        };
        let low = falls.remove(b);
        for f in falls.iter_mut() {
            f.joins = f.joins.map(|j| match j as usize {
                j if j == b => a as u32,
                j => j as u32,
            });
        }
        // The numbers after the one that went away are one lower.
        let less = |j: u32| if j as usize > b { j - 1 } else { j };
        for f in falls.iter_mut() {
            f.joins = f.joins.map(less);
        }
        let a_now = less(a as u32) as usize;
        for (i, f) in falls.iter_mut().enumerate() {
            f.number = i as u32;
        }
        let f = &mut falls[a_now];
        let steps = f.course.pts.len() - 1;
        f.course.pts.extend(low.course.pts.iter().skip(1));
        f.course.foot = steps + low.course.foot;
        f.path.extend(low.path.iter().skip(1));
        f.widths.extend(low.widths.iter().skip(1));
        f.cells.extend(low.cells.iter().copied());
        f.width_m = f.width_m.max(low.width_m);
        f.height_m += low.height_m;
        f.length_m += low.length_m;
        f.joins = low.joins.map(less).filter(|j| *j as usize != a_now);
        // (The same fall once more: a third part can follow.)
        a = a_now;
    }
}

/// A fall that went away leaves its samples: the mesh of the river has holes
/// there, because the sheet of the fall was to draw them. A sample at the side
/// of a fall that its sheet does not reach leaves one too.
pub(crate) fn clear_lost_falls(water: &mut Water) {
    let n = water.size;
    let half = n as f32 * 0.5;
    let Water {
        river_samples,
        river_sample_fall,
        falls,
        spacing,
        ..
    } = water;
    for (s, f) in river_samples.iter().zip(river_sample_fall.iter_mut()) {
        let at = |v: usize| (v as f32 - half) * *spacing;
        let (x, z) = (at(*s as usize % n), at(*s as usize / n));
        *f = *f && falls.iter().any(|w| w.covers(x, z, 1.0));
    }
}

/// Two lakes with the same level and only a bar of ground between them are one
/// water: the small one gets the look of the large one. Else two strong
/// colours met in one row of the mesh.
pub(crate) fn share_looks(water: &mut Water) {
    let n = water.size;
    if water.owner.len() != n * n {
        return;
    }
    // A small pond has the water of the river that runs into it.
    const MEET_M: f32 = 1.5;
    const SMALL: u32 = 1500;
    let mut meet = std::collections::BTreeSet::new();
    let mut pairs = std::collections::BTreeSet::new();
    // All the places up to three samples off, each pair one time.
    const OFF: usize = 3;
    let near: Vec<(usize, isize)> = (0..=OFF)
        .flat_map(|a| (-(OFF as isize)..=OFF as isize).map(move |b| (a, b)))
        .filter(|(a, b)| *a > 0 || *b > 0)
        .collect();
    for z in 0..n - OFF {
        for i in z * n + OFF..(z + 1) * n - OFF {
            let a = water.owner[i];
            if a == 0 {
                continue;
            }
            for j in near
                .iter()
                .map(|(a, b)| (i + a * n).wrapping_add_signed(*b))
            {
                let b = water.owner[j];
                if b != 0 && b != a {
                    pairs.insert((a.min(b), a.max(b)));
                    let level = |i: usize| water.level_at_sample(i % n, i / n);
                    if let (Some(p), Some(q)) = (level(i), level(j)) {
                        if (p - q).abs() < MEET_M {
                            meet.insert((a.min(b), a.max(b)));
                        }
                    }
                }
            }
        }
    }
    // The waters that are one water. A chain of ponds has one look: that of the
    // largest in it. Pair by pair, the look of a pond depended on the order.
    let mut group: Vec<usize> = (0..water.bodies.len()).collect();
    let root = |group: &[usize], mut k: usize| {
        while group[k] != k {
            k = group[k];
        }
        k
    };
    for pair in pairs {
        let (a, b) = (pair.0 as usize - 1, pair.1 as usize - 1);
        let lake = |k: usize| water.bodies[k].kind != WaterKind::River;
        let step = water.bodies[a].level - water.bodies[b].level;
        let same = lake(a) && lake(b) && step.abs() <= SAME_M;
        let glows = water.bodies[a].look.glows() || water.bodies[b].look.glows();
        let small = water.bodies[a].wet_samples.min(water.bodies[b].wet_samples) < SMALL;
        if !same && (glows || !small || !meet.contains(&pair)) {
            continue;
        }
        let (a, b) = (root(&group, a), root(&group, b));
        let (to, from) = if water.bodies[a].wet_samples < water.bodies[b].wet_samples {
            (a, b)
        } else {
            (b, a)
        };
        group[to] = from;
    }
    for k in 0..group.len() {
        let from = root(&group, k);
        if from == k {
            continue;
        }
        let of = water.bodies[from].clone();
        let to = &mut water.bodies[k];
        to.look = of.look;
        to.deep_colour = of.deep_colour;
        to.clarity_m = of.clarity_m;
        to.viscosity = of.viscosity;
        to.density = of.density;
        to.temperature = of.temperature;
    }
}

/// Takes the teeth off the sharp crests beside water. A crest that crosses the
/// grid at an angle is a row of spikes.
pub(crate) fn round_crests(water: &Water, heights: &mut HeightMap) {
    /// A sample is at most this much over the mean of the four round it.
    const OVER_MEAN_M: f32 = 0.7;
    /// A square of four samples is off its plane by this much at most.
    const TWIST_M: f32 = 1.2;
    /// The line of a shore lies between its first dry row and the water. That
    /// row goes up by this much at most, or the line gets teeth.
    const SHORE_M: f32 = 1.5;
    const NEAR: usize = 6;
    let n = heights.size;
    if water.owner.len() != n * n {
        return;
    }
    let level = water.level_field();
    // The crests near water, each with the lowest that it may be: over all the
    // water within two samples, so no rim opens.
    let all: Vec<(usize, f32, bool)> = (NEAR..n - NEAR)
        .into_par_iter()
        .flat_map_iter(|z| (z * n + NEAR..(z + 1) * n - NEAR).collect::<Vec<_>>())
        .filter_map(|i| {
            let wet = |j: usize| water.owner[j] != 0;
            if wet(i) {
                return None;
            }
            let shore = [i - 1, i + 1, i - n, i + n].into_iter().any(wet);
            let round = |r: usize| {
                (0..=2 * r).flat_map(move |a| {
                    let from = i - r * n - r + a * n;
                    from..=from + 2 * r
                })
            };
            if !round(NEAR).any(wet) {
                return None;
            }
            let high = round(2).filter(|j| wet(*j)).map(|j| level[j]);
            Some((i, high.fold(f32::MIN, f32::max) + 2.0 * OVER_M, shore))
        })
        .collect();
    // A wall that follows the steps of the grid has a rib at each step: the
    // squares of four samples there are twisted.
    let wet = |j: usize| water.owner[j] != 0;
    let old = heights.data.clone();
    for _ in 0..6 {
        let y = &heights.data;
        let even: Vec<(usize, f32)> = all
            .par_iter()
            .filter_map(|&(i, least, shore)| {
                let twist = |a: usize| {
                    if [a, a + 1, a + n, a + n + 1].into_iter().any(wet) {
                        return 0.0;
                    }
                    (y[a] - y[a + 1] - y[a + n] + y[a + n + 1]).abs()
                };
                let most = [i, i - 1, i - n, i - n - 1].map(twist);
                if most.into_iter().fold(0.0, f32::max) < TWIST_M {
                    return None;
                }
                // The bed under the water does not count.
                let v = |j: usize| if wet(j) { y[i] } else { y[j] };
                let side = v(i - 1) + v(i + 1) + v(i - n) + v(i + n);
                let corner = v(i - n - 1) + v(i - n + 1) + v(i + n - 1) + v(i + n + 1);
                let to = 0.25 * y[i] + 0.125 * side + 0.0625 * corner;
                let to = to.max(least.min(y[i]));
                Some((i, if shore { to.min(old[i] + SHORE_M) } else { to }))
            })
            .collect();
        for (i, to) in even {
            heights.data[i] = to;
        }
    }
    for _ in 0..6 {
        let y = &heights.data;
        // The first row is the shore, with rules of its own.
        let lower: Vec<(usize, f32)> = all
            .par_iter()
            .filter(|c| !c.2)
            .filter_map(|&(i, least, _)| {
                let mean = 0.25 * (y[i - 1] + y[i + 1] + y[i - n] + y[i + n]);
                let to = (mean + OVER_MEAN_M).max(least);
                (y[i] > to + 0.02).then_some((i, to))
            })
            .collect();
        if lower.is_empty() {
            break;
        }
        for (i, to) in lower {
            heights.data[i] = to;
        }
    }
}

/// Makes each slab of ground a cliff: between two samples there is at most
/// `MOST_M`. That is still a slope of 86 degrees, but the wall has rows of
/// triangles in it, and not one long smeared row.
pub(crate) fn ease_slabs(water: &Water, heights: &mut HeightMap) {
    const MOST_M: f32 = 13.5;
    let n = heights.size;
    if water.owner.len() != n * n {
        return;
    }
    let half = n as f32 * 0.5;
    let fixed = |i: usize| {
        let at = |v: usize| (v as f32 - half) * water.spacing;
        let (x, z) = (at(i % n), at(i / n));
        water.owner[i] != 0 || water.falls.iter().any(|f| f.covers(x, z, 5.0))
    };
    let pairs = |h: &[f32], i: usize| {
        let mut out = [None; 2];
        for (o, d) in out.iter_mut().zip([1, n]) {
            let there = i + d < n * n && (d == n || i % n + 1 < n);
            if there && (h[i] - h[i + d]).abs() > MOST_M {
                *o = Some((i, i + d));
            }
        }
        out.into_iter().flatten()
    };
    let mut work: Vec<usize> = {
        let h = &heights.data;
        (0..n * n)
            .into_par_iter()
            .filter(|&i| pairs(h, i).next().is_some())
            .collect()
    };
    for _ in 0..60 {
        let mut next = std::collections::BTreeSet::new();
        for &i in &work {
            let found: Vec<_> = pairs(&heights.data, i).collect();
            for (a, b) in found {
                let step = heights.data[b] - heights.data[a];
                let more = step - step.signum() * MOST_M;
                // Water, and what a fall made, stay as they are.
                let (pa, pb) = match (fixed(a), fixed(b)) {
                    (false, false) => (0.5, 0.5),
                    (false, true) => (1.0, 0.0),
                    (true, false) => (0.0, 1.0),
                    (true, true) => continue,
                };
                heights.data[a] += more * pa;
                heights.data[b] -= more * pb;
                for k in [a, b] {
                    let (x, z) = (k % n, k / n);
                    next.insert(k);
                    if x > 0 {
                        next.insert(k - 1);
                    }
                    if z > 0 {
                        next.insert(k - n);
                    }
                }
            }
        }
        if next.is_empty() {
            break;
        }
        work = next.into_iter().collect();
    }
}

/// Lets a river run down to the still water that it ends in. Where it stood
/// up to a metre over it, the sheet had a step there of one sample.
pub(crate) fn ease_mouths(water: &mut Water) {
    /// A higher river ends in a fall.
    const STEP_M: f32 = 0.9;
    /// The fall of the water for each sample.
    const FALL_M: f32 = 0.16;
    let n = water.size;
    if water.owner.len() != n * n {
        return;
    }
    let around = |i: usize| {
        let (x, z) = (i % n, i / n);
        let all = [
            (x > 0, i.wrapping_sub(1)),
            (z > 0, i.wrapping_sub(n)),
            (x + 1 < n, i + 1),
            (z + 1 < n, i + n),
        ];
        all.into_iter().filter(|c| c.0).map(|c| c.1)
    };
    let level: std::collections::BTreeMap<usize, f32> = water
        .river_samples
        .iter()
        .zip(&water.river_sample_level)
        .zip(&water.river_sample_fall)
        .filter(|(_, &fall)| !fall)
        .map(|((&s, &l), _)| (s as usize, l))
        .collect();
    // The most that the water may stand at a sample, from the mouths out.
    let mut most = std::collections::BTreeMap::new();
    let mut front: Vec<(usize, f32)> = Vec::new();
    for (&i, &l) in &level {
        let still = around(i).filter_map(|j| {
            let b = water
                .bodies
                .get((water.owner[j] as usize).checked_sub(1)?)?;
            (b.kind != WaterKind::River && b.level < l && l - b.level < STEP_M).then_some(b.level)
        });
        if let Some(low) = still.min_by(f32::total_cmp) {
            most.insert(i, low + 0.02);
            front.push((i, low + 0.02));
        }
    }
    while !front.is_empty() {
        let mut next = Vec::new();
        for (i, l) in front {
            for j in around(i) {
                let up = l + FALL_M;
                if level.get(&j).is_some_and(|&own| own > up)
                    && most.get(&j).is_none_or(|&m| m > up)
                {
                    most.insert(j, up);
                    next.push((j, up));
                }
            }
        }
        front = next;
    }
    if most.is_empty() {
        return;
    }
    for (s, l) in water
        .river_samples
        .iter()
        .zip(water.river_sample_level.iter_mut())
    {
        if let Some(&m) = most.get(&(*s as usize)) {
            *l = l.min(m);
        }
    }
    for e in &mut water.river_edge {
        let near = around(e.sample as usize).filter_map(|j| most.get(&j));
        if let Some(&m) = near.min_by(|a, b| a.total_cmp(b)) {
            e.level = e.level.min(m);
        }
    }
}

/// Makes a ramp of each sheer step in the floor of a lake: the edge of a pass
/// that changed the ground in a box stayed there as a straight wall.
pub(crate) fn ease_floors(water: &Water, heights: &mut HeightMap) {
    /// A step of this height between two samples is a wall, in metres.
    const STEP_M: f32 = 2.4;
    let n = heights.size;
    if water.owner.len() != n * n {
        return;
    }
    let lake = |o: u16| o != 0 && water.bodies[o as usize - 1].kind != WaterKind::River;
    // The ground right beside the shore draws the shore line, so it stays:
    // where it went down, the line got the steps of the grid.
    let shore = |i: usize| {
        let o = water.owner[i];
        [2, 2 * n, n + 1, n - 1]
            .iter()
            .any(|&d| i < d || i + d >= n * n || water.owner[i - d] != o || water.owner[i + d] != o)
    };
    for _ in 0..6 {
        let old = heights.data.clone();
        let mut moved = false;
        for d in [1, n] {
            for i in 0..n * n - d {
                let o = water.owner[i];
                if !lake(o) || water.owner[i + d] != o || (d == 1 && i % n == n - 1) {
                    continue;
                }
                let step = old[i + d] - old[i];
                if step.abs() > STEP_M {
                    // The deeper one comes up, and the other goes down.
                    let (low, high) = if step > 0.0 { (i, i + d) } else { (i + d, i) };
                    heights.data[low] += 0.22 * step.abs();
                    if !shore(high) {
                        heights.data[high] -= 0.22 * step.abs();
                    }
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
}

//! Rivers with water (S-162, `plan/demo-2.md`, "Water bodies").
//!
//! The drainage step cuts a riverbed where much rain comes together. It
//! uses a second, wet flow: a full lake passes its water on at its spill
//! cell, and a closed lake keeps its water. This module fills each bed
//! whose wet area is more than `wet_min_area_m2` with water.
//!
//! - A river system is a tree of wet riverbed cells. It ends at its
//!   mouth: a lake, the border of the zone, or the end of the wet bed.
//! - The surface of a cell is its bed height plus a seeded part (0.4 to
//!   0.8) of its bed depth. It never rises downstream. It starts at the
//!   level of the lake that feeds it and comes down to the lake at its mouth.
//! - `channel.rs` makes a smooth line and a smooth shore of the cells, and
//!   shapes the ground to them: the banks hold the water by construction.
//! - A drop of more than 0.5 m from one cell to the next is a rapid. A
//!   drop of more than 2.5 m, or steeper than 45 degrees, is a waterfall
//!   (S-165 draws the falls).
//! - Each cell has a flow vector and a foam value for the water shader.
//!
//! The same seed always gives the same rivers.

use crate::channel::{ChannelParams, Channels, Node, Pool};
use crate::heightmap::HeightMap;
use crate::noise::gradient_noise;
use crate::water::{
    look_from_weights, look_values, rand, Water, WaterBody, WaterKind, WaterParams,
};
use rayon::prelude::*;

/// The weights of the looks of a river, in the order of
/// `crate::water::LOOKS`: clear, silty, milky, rust, algae, mud, tar,
/// glow. Most rivers are silty brown (assumed, `demo-2.md`, "Look kinds").
/// About one river in eleven glows, so most zones have a glowing fall.
pub(crate) const RIVER_LOOK_WEIGHTS: [f32; 8] = [1.5, 3.0, 0.8, 1.5, 0.5, 0.3, 0.0, 0.8];

/// One coarse cell of a river with water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiverCell {
    /// The index of the river body in `Water::bodies`.
    pub body: u32,
    /// The sample at the centre of the cell (x, z).
    pub sample: (u32, u32),
    /// The world position (x, z) of the river line at the cell. The cells
    /// are on a grid with 8 directions; the line is smooth.
    pub at: [f32; 2],
    /// The height of the water surface in metres.
    pub level: f32,
    /// The height of the riverbed in metres.
    pub bed: f32,
    /// The flow of the water in metres each second (x, z).
    pub flow: [f32; 2],
    /// The foam from 0 to 1: rapids, falls and fast water.
    pub foam: f32,
    /// The index of the next cell downstream in `Water::river_cells`, or
    /// `u32::MAX` at the mouth.
    pub next: u32,
    /// The width of the water at the cell (of the curtain in a fall), in
    /// metres.
    pub width_m: f32,
}

/// A rapid or a waterfall: a large drop from one river cell to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiverStep {
    /// The index of the river body in `Water::bodies`.
    pub body: u32,
    /// The upper cell (an index in `Water::river_cells`).
    pub from: u32,
    /// The lower cell.
    pub to: u32,
    /// The drop of the water surface in metres.
    pub drop_m: f32,
    /// `true` for a waterfall, `false` for a rapid.
    pub fall: bool,
}

/// A dry sample beside a river: the level that the water would have there.
/// The shore is between it and the wet sample next to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiverEdge {
    /// The sample (`z * size + x`).
    pub sample: u32,
    /// The index of the river body in `Water::bodies`.
    pub body: u16,
    pub level: f32,
}

/// The data of the drainage step that the rivers need. All lists are on
/// the coarse grid of the drainage step, except `stamp_cell`.
pub struct RiverInput<'a> {
    /// The number of coarse cells on each side.
    pub coarse_size: usize,
    /// Each coarse cell is this many samples.
    pub step: usize,
    /// For each cell, the cell that its water goes to (the wet flow).
    pub receiver: &'a [u32],
    /// All cells, from the highest to the lowest (the wet flow).
    pub order: &'a [u32],
    /// For each cell, the number of cells that drain through it (the wet
    /// flow).
    pub area_cells: &'a [f32],
    /// The width of the riverbed of each cell in metres (0: no bed). A
    /// waterfall can make it wider or narrower than the river
    /// (`fall_shape.rs`).
    pub width: &'a [f32],
    /// The width of the river itself, from its water: it gives the
    /// depth of the bed.
    pub natural_width: &'a [f32],
    /// The height of the riverbed of each cell.
    pub bed: &'a [f32],
    /// The depth of a riverbed, as a part of its width.
    pub depth_ratio: f32,
    pub max_depth_m: f32,
    pub max_bank_m: f32,
    /// For each sample of the full grid: the coarse cell whose riverbed
    /// shapes the ground there, or `u32::MAX`.
    pub stamp_cell: &'a [u32],
}

const H: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// 16 directions, from a fixed table (no `sin` and `cos`).
const DIRS: [(f32, f32); 16] = [
    (1.0, 0.0),
    (0.9239, 0.3827),
    (H, H),
    (0.3827, 0.9239),
    (0.0, 1.0),
    (-0.3827, 0.9239),
    (-H, H),
    (-0.9239, 0.3827),
    (-1.0, 0.0),
    (-0.9239, -0.3827),
    (-H, -H),
    (-0.3827, -0.9239),
    (0.0, -1.0),
    (0.3827, -0.9239),
    (H, -H),
    (0.9239, -0.3827),
];

/// Adds the rivers to the water of a zone. Call it after the lakes and
/// ponds are made (`crate::water::make_water`), on the final heights.
pub fn add_rivers(
    water: &mut Water,
    heights: &mut HeightMap,
    inp: &RiverInput,
    seed: u32,
    p: &WaterParams,
) {
    let cs = inp.coarse_size;
    let n = cs * cs;
    let size = heights.size;
    let spacing = heights.spacing;
    let cell_m = spacing * inp.step as f32;
    let cell_area = cell_m * cell_m;
    if water.owner.is_empty() {
        water.owner = vec![0; size * size];
    }
    let sample_of = |c: usize| {
        (
            ((c % cs) * inp.step).min(size - 1),
            ((c / cs) * inp.step).min(size - 1),
        )
    };
    let sample_index = |c: usize| {
        let (x, z) = sample_of(c);
        z * size + x
    };
    let still = |c: usize| water.owner[sample_index(c)];
    let dist = |a: usize, b: usize| {
        if a % cs != b % cs && a / cs != b / cs {
            cell_m * std::f32::consts::SQRT_2
        } else {
            cell_m
        }
    };
    let receiver = |i: usize| inp.receiver[i] as usize;

    // The wet cells: a riverbed with enough wet area, not under a lake.
    let wet: Vec<bool> = (0..n)
        .map(|c| {
            inp.width[c] > 0.0
                && inp.area_cells[c] * cell_area >= p.wet_min_area_m2
                && still(c) == 0
        })
        .collect();

    // The systems. Go from the lowest cell to the highest cell: the
    // receiver of a cell has its system first.
    let mut sys = vec![u32::MAX; n];
    let mut mouths: Vec<usize> = Vec::new();
    for &i in inp.order.iter().rev() {
        let i = i as usize;
        if !wet[i] {
            continue;
        }
        let r = receiver(i);
        if r != i && wet[r] {
            sys[i] = sys[r];
        } else {
            sys[i] = mouths.len() as u32;
            mouths.push(i);
        }
    }
    if mouths.is_empty() {
        return;
    }
    let part: Vec<f32> = mouths
        .iter()
        .map(|&m| {
            p.river_part_min
                + (p.river_part_max - p.river_part_min) * rand(sample_index(m) as u32, seed, 20)
        })
        .collect();

    // The coarse cells that drain into each wet cell from outside the wet
    // bed: a river starts at a full lake where one of them leads up to it.
    let mut donor = vec![u32::MAX; n];
    for i in (0..n).filter(|&i| !wet[i]) {
        let r = receiver(i);
        if r != i {
            let d = donor[r];
            if d == u32::MAX || inp.area_cells[i] > inp.area_cells[d as usize] {
                donor[r] = i as u32;
            }
        }
    }
    let mut fed = vec![false; n];
    // The upstream cell with the most water: the main arm at a fork.
    let mut main_up = vec![u32::MAX; n];
    for i in (0..n).filter(|&i| wet[i]) {
        let r = receiver(i);
        if r != i && wet[r] {
            fed[r] = true;
            let m = main_up[r];
            if m == u32::MAX || inp.area_cells[i] > inp.area_cells[m as usize] {
                main_up[r] = i as u32;
            }
        }
    }
    let ch = &p.channel;

    // The bed of a wide fall can cover the narrow bed just below it: the
    // ground there is higher than the bed of its cells. The river runs over
    // that ground, not under it.
    let mut bed: Vec<f32> = inp.bed.to_vec();
    for &i in inp.order {
        let i = i as usize;
        let r = receiver(i);
        if wet[i] && r != i && wet[r] {
            let (x, z) = sample_of(r);
            let ground = heights.data[z * size + x];
            if ground > bed[r] + UNDER_GROUND_M {
                bed[r] = bed[r].max(ground.min(bed[i]));
            }
        }
    }

    // The levels: the bed plus the seeded part of its depth, but not over
    // the lowest ground just beside the bed, to the left and the right.
    let depth: Vec<f32> = (0..n)
        .map(|i| {
            if !wet[i] {
                return 0.0;
            }
            (part[sys[i] as usize] * inp.natural_width[i] * inp.depth_ratio)
                .min(part[sys[i] as usize].max(1e-3) * inp.max_depth_m)
                .clamp(ch.depth_min_m, ch.depth_max_m)
        })
        .collect();
    let mut level: Vec<f32> = (0..n).map(|i| bed[i] + depth[i]).collect();
    for i in (0..n).filter(|&i| wet[i]) {
        let r = receiver(i);
        if r == i {
            continue;
        }
        let (sx, sz) = sample_of(i);
        let (fx, fz) = (
            (r % cs) as f32 - (i % cs) as f32,
            (r / cs) as f32 - (i / cs) as f32,
        );
        let flen = (fx * fx + fz * fz).sqrt();
        let w = inp.width[i];
        // The bed stamp reaches this far (`highlands.rs`, `band`).
        let w0 = inp.natural_width[i];
        let band = (w * 0.9)
            .min(w0 * 0.9 + 6.0 + 0.3 * (w - w0).max(0.0))
            .min(inp.max_bank_m);
        let ring = (w * 0.5 + band + 3.0 * spacing) / spacing;
        let mut bank = f32::INFINITY;
        for (dx, dz) in DIRS {
            // Only the sides: the ground up and down the river is not a bank.
            if (dx * fx + dz * fz).abs() > 0.4 * flen {
                continue;
            }
            let x = (sx as f32 + dx * ring).round();
            let z = (sz as f32 + dz * ring).round();
            if x < 0.0 || z < 0.0 || x as usize >= size || z as usize >= size {
                continue;
            }
            let s = z as usize * size + x as usize;
            if inp.stamp_cell[s] == u32::MAX {
                bank = bank.min(heights.data[s]);
            }
        }
        if bank.is_finite() {
            level[i] = level[i]
                .min(bank - p.bank_margin_m)
                .max(bed[i] + 0.3 * depth[i]);
        }
    }

    // A river that leaves a full lake starts at the lake level: the cells
    // from its first cell up to the lake (a few at most).
    let mut inlet: Vec<(usize, Vec<usize>, f32)> = Vec::new();
    for i in (0..n).filter(|&i| wet[i] && !fed[i]) {
        let mut path = Vec::new();
        let mut c = donor[i];
        while c != u32::MAX && path.len() < INLET_CELLS {
            path.push(c as usize);
            let id = still(c as usize);
            if id != 0 {
                let lake = water.bodies[id as usize - 1].level;
                // Only a lake that stands at the river, not one far below
                // or above it.
                if lake <= level[i] + INLET_DROP_M {
                    // Down from the lake with a slope, not in a step.
                    let (mut at, mut run) = (i, 0.0f32);
                    loop {
                        let l = lake - ch.mouth_slope * 0.6 * run;
                        if level[at] >= l && at != i {
                            break;
                        }
                        // The ground goes away under it: a fall starts here.
                        // The level of the lake must not go on over a cliff,
                        // or the river runs on a wall.
                        if l > level[at] + INLET_DROP_M {
                            break;
                        }
                        level[at] = if at == i { lake } else { l };
                        let r = receiver(at);
                        if r == at || !wet[r] {
                            break;
                        }
                        run += dist(at, r);
                        at = r;
                    }
                    inlet.push((i, path, lake));
                }
                break;
            }
            c = donor[c as usize];
        }
    }

    // The surface never rises downstream.
    let run_down = |level: &mut Vec<f32>| {
        for &i in inp.order {
            let i = i as usize;
            let r = receiver(i);
            if wet[i] && r != i && wet[r] {
                level[r] = level[r].min(level[i]);
            }
        }
    };
    run_down(&mut level);
    // The noise of the bed makes small steps in the surface. Smooth it
    // along the river, but not over a steep link: that is a fall.
    let steep = |a: f32, b: f32, d: f32| (a - b) / d >= p.fall_join_slope;
    for _ in 0..LEVEL_PASSES {
        let old = level.clone();
        for i in (0..n).filter(|&i| wet[i]) {
            let r = receiver(i);
            let u = main_up[i];
            if r == i || !wet[r] || u == u32::MAX {
                continue;
            }
            let u = u as usize;
            if steep(old[i], old[r], dist(i, r)) || steep(old[u], old[i], dist(u, i)) {
                continue;
            }
            level[i] = 0.5 * old[i] + 0.25 * (old[r] + old[u]);
        }
    }
    run_down(&mut level);
    if ch.stairs > 0.0 {
        // The upstream cell first: each stream goes down from its start.
        let chosen = |i: usize| {
            let (x, z) = sample_of(i);
            let v = gradient_noise(x as f32 / 130.0, z as f32 / 130.0, seed ^ 0x57A1).value;
            0.5 + 0.8 * v < ch.stairs
        };
        let old = level.clone();
        let mut done = vec![false; n];
        // The slope down to the next cliff. (The ground is steep here, but it is no
        // cliff itself.)
        let steep_reach = |i: usize| {
            let (mut c, mut run) = (i, 0.0f32);
            while run < STAIR_LOOK_M {
                let r = receiver(c);
                if r == c || !wet[r] || (old[c] - old[r]) / dist(c, r) > STAIR_SLOPE.1 {
                    break;
                }
                run += dist(c, r);
                c = r;
            }
            let slope = (old[i] - old[c]) / run.max(1.0);
            (run > 3.0 && slope > STAIR_SLOPE.0).then_some(slope)
        };
        for &i in inp.order {
            let mut at = i as usize;
            while wet[at] && !done[at] && chosen(at) {
                let Some(slope) = steep_reach(at) else {
                    break;
                };
                let high = 2.9 + 2.6 * rand(sample_index(at) as u32, seed, 29);
                let long = (high / slope).max(STAIR_POOL_M);
                // The pool stands at the level of its lower end: it is cut into the slope.
                let (mut pool, mut run) = (vec![at], 0.0f32);
                while run < long {
                    let a = pool[pool.len() - 1];
                    let r = receiver(a);
                    if r == a
                        || !wet[r]
                        || done[r]
                        || (old[a] - old[r]) / dist(a, r) > STAIR_SLOPE.1
                    {
                        break;
                    }
                    run += dist(a, r);
                    pool.push(r);
                }
                let end = pool[pool.len() - 1];
                for &c in &pool {
                    level[c] = old[end];
                    bed[c] = bed[c].min(old[end] - depth[c]);
                    done[c] = true;
                }
                let r = receiver(end);
                if r == end {
                    break;
                }
                at = r;
            }
        }
        run_down(&mut level);
    }

    // The end of each river: the water that it runs into.
    let mut outlet: Vec<Option<(usize, f32)>> = vec![None; mouths.len()];
    let mut to_border = vec![false; mouths.len()];
    for (k, &m) in mouths.iter().enumerate() {
        let mut c = m;
        for _ in 0..INLET_CELLS {
            let r = receiver(c);
            if r == c {
                let (x, z) = sample_of(c);
                let edge = inp.step * 2;
                to_border[k] = x < edge || z < edge || x + edge >= size || z + edge >= size;
                break;
            }
            c = r;
            let id = still(c);
            if id != 0 {
                outlet[k] = Some((c, water.bodies[id as usize - 1].level));
                break;
            }
        }
    }
    // The surface comes down to that water, and it comes level to the lip of
    // a fall. Both give a cap that rises up the river. Go from the lowest
    // cell to the highest: the receiver of a cell has its cap first.
    // (level at the start of the cap, distance from there, slope)
    let mut cap = vec![(f32::INFINITY, 0.0f32, false); n];
    let cap_at = |(base, d, lip): (f32, f32, bool)| {
        if lip {
            base + 0.03 * d + 0.5 * (d - ch.lip_flat_m).max(0.0)
        } else {
            base + ch.mouth_slope * d
        }
    };
    for &i in inp.order.iter().rev() {
        let i = i as usize;
        if !wet[i] {
            continue;
        }
        let r = receiver(i);
        let d = dist(i, r);
        let below = if r != i && wet[r] {
            let mut c = cap[r];
            c.1 += d;
            c
        } else {
            match outlet[sys[i] as usize] {
                Some((c, lake)) => {
                    let ((ax, az), (bx, bz)) = (sample_of(i), sample_of(c));
                    let run = (ax as f32 - bx as f32).hypot(az as f32 - bz as f32) * spacing;
                    level[i] = level[i].max(lake);
                    (lake, run, false)
                }
                None => (f32::INFINITY, 0.0, false),
            }
        };
        let limit = cap_at(below);
        // A cliff over the cap is a fall: it keeps its height.
        if r != i && wet[r] && steep(level[i], level[r], d) {
            cap[i] = (level[i], 0.0, true);
            continue;
        }
        if level[i] - limit > p.fall_drop_m {
            cap[i] = (level[i], 0.0, true);
        } else {
            level[i] = level[i].min(limit);
            // The lower of the two caps goes on up the river.
            cap[i] = below;
        }
    }
    run_down(&mut level);
    // The water at the foot of a fall is a level pool: the curtain comes
    // down to it.
    for i in (0..n).filter(|&i| wet[i]) {
        let r = receiver(i);
        if r == i || !wet[r] || !steep(level[i], level[r], dist(i, r)) {
            continue;
        }
        let mut pool = vec![r];
        let mut run = 0.0;
        while run < FOOT_LEVEL_M {
            let a = pool[pool.len() - 1];
            let b = receiver(a);
            if b == a || !wet[b] || steep(level[a], level[b], dist(a, b)) {
                break;
            }
            run += dist(a, b);
            pool.push(b);
        }
        let low = level[pool[pool.len() - 1]];
        if level[r] - low < 1.5 {
            for c in pool {
                level[c] = low;
            }
        }
    }
    run_down(&mut level);

    // The nodes of the river lines: one for each wet cell, then the ends in
    // the lakes. The first `cells` nodes are in the order of the cells.
    let mut node_of = vec![u32::MAX; n];
    let mut cell_of: Vec<usize> = Vec::new();
    for i in (0..n).filter(|&i| wet[i]) {
        node_of[i] = cell_of.len() as u32;
        cell_of.push(i);
    }
    let place = |c: usize| {
        let (x, z) = sample_of(c);
        [x as f32, z as f32]
    };
    let mut nodes: Vec<Node> = cell_of
        .iter()
        .map(|&i| {
            let r = receiver(i);
            Node {
                at: place(i),
                level: level[i],
                // Beside a wide fall, the bed is much wider than the river:
                // the pools of the fall are the water there.
                half_m: (inp.width[i].min(inp.natural_width[i] * ch.wide_part)
                    * 0.5
                    * ch.width_part)
                    .max(ch.half_min_m),
                wobble: 1.0,
                depth_m: depth[i],
                next: if r != i { node_of[r] } else { u32::MAX },
                system: sys[i],
                fall: false,
                curtain_m: 0.0,
                lip: u32::MAX,
                foot: u32::MAX,
                flow: [0.0; 2],
                foam: 0.0,
            }
        })
        .collect();
    // The ends in the lakes have fixed places.
    let mut fixed = vec![false; nodes.len()];
    for (k, &m) in mouths.iter().enumerate() {
        if let Some((c, lake)) = outlet[k] {
            let mut end = nodes[node_of[m] as usize];
            nodes[node_of[m] as usize].next = nodes.len() as u32;
            end.at = place(c);
            end.level = lake;
            end.next = u32::MAX;
            end.wobble = 0.0;
            nodes.push(end);
            fixed.push(true);
        }
    }
    for (i, path, lake) in &inlet {
        let mut next = node_of[*i];
        for &c in path {
            let mut nd = nodes[node_of[*i] as usize];
            nd.at = place(c);
            nd.level = nd.level.max(*lake);
            nd.next = next;
            nd.wobble = 0.0;
            next = nodes.len() as u32;
            nodes.push(nd);
            fixed.push(true);
        }
    }
    // Smooth the lines: the cells go in 8 directions, a river does not.
    let mut before = vec![u32::MAX; nodes.len()];
    for (i, nd) in nodes.iter().enumerate() {
        let Some(slot) = before.get_mut(nd.next as usize) else {
            continue;
        };
        let more = |a: usize, b: usize| {
            let area = |k: usize| cell_of.get(k).map_or(f32::MAX, |&c| inp.area_cells[c]);
            area(a) > area(b)
        };
        if *slot == u32::MAX || more(i, *slot as usize) {
            *slot = i as u32;
        }
    }
    let start: Vec<[f32; 2]> = nodes.iter().map(|nd| nd.at).collect();
    for _ in 0..ch.smooth_passes {
        let old: Vec<([f32; 2], f32)> = nodes.iter().map(|nd| (nd.at, nd.half_m)).collect();
        for i in 0..nodes.len() {
            let (u, d) = (before[i] as usize, nodes[i].next as usize);
            if fixed[i] || u >= old.len() || d >= old.len() {
                continue;
            }
            for k in 0..2 {
                nodes[i].at[k] = 0.5 * old[i].0[k] + 0.25 * (old[u].0[k] + old[d].0[k]);
            }
            nodes[i].half_m = 0.5 * old[i].1 + 0.25 * (old[u].1 + old[d].1);
            // Not far from the cut bed.
            let (mx, mz) = (nodes[i].at[0] - start[i][0], nodes[i].at[1] - start[i][1]);
            let far = (mx * mx + mz * mz).sqrt() * spacing;
            let most = ch.smooth_move_part * 2.0 * old[i].1;
            if far > most {
                nodes[i].at = [start[i][0] + mx * most / far, start[i][1] + mz * most / far];
            }
        }
    }

    // The flow: along the line, with a speed from the slope of the surface.
    // Each node averages its velocity with the nodes before and after it.
    let velocity: Vec<[f32; 2]> = nodes
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let (a, b) = match nodes.get(a.next as usize) {
                Some(b) => (a, b),
                None => match nodes.get(before[i] as usize) {
                    Some(u) => (u, a),
                    None => return [0.0; 2],
                },
            };
            let (dx, dz) = (b.at[0] - a.at[0], b.at[1] - a.at[1]);
            let len = (dx * dx + dz * dz).sqrt().max(1e-3);
            let slope = ((a.level - b.level) / (len * spacing)).max(0.0);
            let speed = (p.flow_min_mps + p.flow_slope_k * slope.sqrt())
                .clamp(p.flow_min_mps, p.flow_max_mps);
            [dx / len * speed, dz / len * speed]
        })
        .collect();
    for i in 0..nodes.len() {
        let (mut v, mut w) = (velocity[i], 1.0);
        for k in [before[i] as usize, nodes[i].next as usize] {
            if let Some(o) = velocity.get(k) {
                v = [v[0] + o[0], v[1] + o[1]];
                w += 1.0;
            }
        }
        nodes[i].flow = [v[0] / w, v[1] / w];
        let speed = (nodes[i].flow[0].powi(2) + nodes[i].flow[1].powi(2)).sqrt();
        nodes[i].foam = ((speed - 2.5) * 0.2).clamp(0.0, 0.3);
    }

    // Rapids and falls. Both cells of a large drop get foam: a rapid of
    // 0.5 m gets 0.2, one of 2.5 m gets 0.7, a fall gets 1.
    let mut steps: Vec<(usize, usize, f32, bool)> = Vec::new();
    for i in (0..n).filter(|&i| wet[i]) {
        let r = receiver(i);
        if r == i || !wet[r] {
            continue;
        }
        let drop = level[i] - level[r];
        if drop > p.rapid_drop_m {
            let fall = drop > p.fall_drop_m || drop / dist(i, r) > p.fall_slope;
            let f = if fall {
                1.0
            } else {
                (0.2 + (drop - p.rapid_drop_m) * 0.25).clamp(0.2, 0.7)
            };
            for k in [node_of[i], node_of[r]] {
                nodes[k as usize].foam = nodes[k as usize].foam.max(f);
            }
            steps.push((i, r, drop, fall));
        }
    }

    // Keep the systems that are large enough. They get their numbers in
    // the order of their mouths.
    let systems = mouths.len();
    let mut cells_of = vec![0u32; systems];
    let mut area_of = vec![0.0f32; systems];
    for i in (0..n).filter(|&i| wet[i]) {
        cells_of[sys[i] as usize] += 1;
        area_of[sys[i] as usize] += inp.width[i] * cell_m;
    }
    let mut kept: Vec<usize> = (0..systems)
        .filter(|&k| cells_of[k] >= p.river_min_cells && area_of[k] >= p.min_area_m2)
        .collect();
    kept.sort_by_key(|&k| sample_index(mouths[k]));
    let room = (u16::MAX as usize - 1).saturating_sub(water.bodies.len());
    kept.truncate(room);
    let first = water.bodies.len();
    let mut body_of = vec![u32::MAX; systems];
    for (b, &k) in kept.iter().enumerate() {
        body_of[k] = (first + b) as u32;
    }

    // The river cells, in the order of their cell indexes.
    let half = size as f32 * 0.5;
    let mut compact = vec![u32::MAX; n];
    let mut cells: Vec<RiverCell> = Vec::new();
    for i in (0..n).filter(|&i| wet[i] && body_of[sys[i] as usize] != u32::MAX) {
        compact[i] = cells.len() as u32;
        let (x, z) = sample_of(i);
        let nd = &nodes[node_of[i] as usize];
        cells.push(RiverCell {
            body: body_of[sys[i] as usize],
            sample: (x as u32, z as u32),
            at: [(nd.at[0] - half) * spacing, (nd.at[1] - half) * spacing],
            level: level[i],
            bed: bed[i].min(level[i] - 0.5 * depth[i]),
            flow: nd.flow,
            foam: nd.foam,
            next: u32::MAX,
            width_m: inp.width[i],
        });
    }
    for i in (0..n).filter(|&i| compact[i] != u32::MAX) {
        let r = receiver(i);
        if r != i && compact[r] != u32::MAX {
            cells[compact[i] as usize].next = compact[r];
        }
    }

    // The bodies. Their boxes and depths come with the samples.
    for (b, &k) in kept.iter().enumerate() {
        let number = (first + b) as u32;
        let mouth = mouths[k];
        let key = sample_index(mouth) as u32;
        let look = look_from_weights(&RIVER_LOOK_WEIGHTS, key, seed);
        let look = crate::water::clear_up(look, p.clear_part, key, seed);
        let v = look_values(look, key, seed);
        let (mx, mz) = sample_of(mouth);
        let mine = cells.iter().filter(|c| c.body == number);
        let (mut top, mut speed, mut m) = (f32::MIN, 0.0f32, 0u32);
        for c in mine {
            top = top.max(c.level);
            speed += (c.flow[0] * c.flow[0] + c.flow[1] * c.flow[1]).sqrt();
            m += 1;
        }
        water.bodies.push(WaterBody {
            number,
            kind: WaterKind::River,
            level: level[mouth],
            spill: top,
            spill_sample: (mx as u32, mz as u32),
            deepest_sample: (mx as u32, mz as u32),
            min: (u32::MAX, u32::MAX),
            max: (0, 0),
            wet_samples: 0,
            area_m2: 0.0,
            max_depth_m: 0.0,
            fill_part: part[k],
            look,
            deep_colour: v.deep_colour,
            clarity_m: v.clarity_m,
            viscosity: look.viscosity(),
            density: v.density,
            temperature: v.temperature,
            flow_mps: speed / m.max(1) as f32,
        });
    }
    water.river_steps = steps
        .into_iter()
        .filter(|&(i, r, _, _)| compact[i] != u32::MAX && compact[r] != u32::MAX)
        .map(|(i, r, drop_m, fall)| RiverStep {
            body: cells[compact[i] as usize].body,
            from: compact[i],
            to: compact[r],
            drop_m,
            fall,
        })
        .collect();
    // A river can end on a cliff over a lake. It gets one more cell on the
    // lake and a fall down to it: without them it stopped in the air (seed
    // 29, 270 m over the lake, 2026-12-22).
    for i in (0..n).filter(|&i| compact[i] != u32::MAX) {
        let from = compact[i] as usize;
        let k = nodes[node_of[i] as usize].next as usize;
        if cells[from].next != u32::MAX || k >= nodes.len() {
            continue;
        }
        let [x, z] = nodes[k]
            .at
            .map(|v| (v.round().max(0.0) as usize).min(size - 1));
        let id = water.owner[z * size + x];
        if id == 0 || id as usize > first {
            continue;
        }
        let still = water.bodies[id as usize - 1].level;
        let drop = cells[from].level - still;
        if drop <= p.fall_drop_m {
            continue;
        }
        let to = cells.len() as u32;
        let nd = &nodes[k];
        let cell = RiverCell {
            sample: (x as u32, z as u32),
            at: [(nd.at[0] - half) * spacing, (nd.at[1] - half) * spacing],
            level: still,
            bed: heights.data[z * size + x].min(still),
            foam: 1.0,
            next: u32::MAX,
            ..cells[from]
        };
        cells.push(cell);
        cells[from].next = to;
        cells[from].foam = 1.0;
        nodes[k].level = still;
        water.river_steps.push(RiverStep {
            body: cells[from].body,
            from: from as u32,
            to,
            drop_m: drop,
            fall: true,
        });
    }
    water.river_cells = cells;
    water.falls = crate::waterfalls::make_falls(water, &water.river_cells, &water.river_steps, p);

    // The links that a curtain draws, and the width at them: the lip and
    // the foot of a fall are as wide as its curtain, with no wobble.
    for f in water.falls.iter().filter(|f| f.feature.of_river()) {
        for i in 0..nodes.len() {
            let Some(b) = nodes.get(nodes[i].next as usize).copied() else {
                continue;
            };
            let a = nodes[i];
            if body_of[a.system as usize] != f.body {
                continue;
            }
            let mid = [
                ((a.at[0] + b.at[0]) * 0.5 - half) * spacing,
                ((a.at[1] + b.at[1]) * 0.5 - half) * spacing,
            ];
            if on_path(&f.path, mid) {
                nodes[i].fall = true;
                for k in [i, a.next as usize] {
                    // A node on a lake takes the width of the one before it.
                    let Some(&c) = cell_of.get(k).or_else(|| cell_of.get(i)) else {
                        continue;
                    };
                    nodes[k].curtain_m = inp.width[c] * 0.5;
                    nodes[k].half_m = nodes[k].half_m.min(inp.width[c] * 0.5);
                    nodes[k].wobble = 0.0;
                    fixed[k] = true;
                }
            }
        }
    }
    // Not wider than its valley.
    let keep: Vec<f32> = (0..nodes.len())
        .map(|i| match cell_of.get(i) {
            Some(&c) if !fixed[i] => {
                (inp.natural_width[c].min(inp.width[c]) * 0.5).max(ch.half_min_m)
            }
            _ => f32::INFINITY,
        })
        .collect();
    let mut channels = Channels {
        nodes,
        pools: Vec::new(),
        spacing,
        seed,
    };
    channels.trim(heights, &keep);
    let mut nodes = channels.nodes;
    // From the lip and the foot, the width eases to the width of the river.
    for _ in 0..WIDTH_PASSES {
        let old: Vec<(f32, f32)> = nodes.iter().map(|nd| (nd.half_m, nd.wobble)).collect();
        for i in 0..nodes.len() {
            let (u, d) = (before[i] as usize, nodes[i].next as usize);
            if fixed[i] || u >= old.len() || d >= old.len() {
                continue;
            }
            nodes[i].half_m = 0.5 * old[i].0 + 0.25 * (old[u].0 + old[d].0);
            nodes[i].wobble = 0.5 * old[i].1 + 0.25 * (old[u].1 + old[d].1);
        }
    }
    let mut pools = funnel(&mut nodes, &before, spacing, ch);
    for q in &mut pools {
        // The river ends on the line where the curtain starts, not on one
        // of its own: at a fall 60 m wide, a small angle between the two
        // lines is a gap of metres at the sides.
        let near = |e: &([f32; 3], [f32; 2], f32)| {
            let (x, z) = (e.0[0] / spacing + half, e.0[2] / spacing + half);
            (x - q.at[0]).hypot(z - q.at[1]) * spacing
        };
        let end = water
            .falls
            .iter()
            .filter(|f| f.feature.of_river() && f.body == body_of[q.system as usize])
            .map(|f| f.ends()[usize::from(q.foot)])
            .filter(|e| e.1[0] * q.away[0] + e.1[1] * q.away[1] > 0.2)
            .min_by(|a, b| near(a).total_cmp(&near(b)))
            .filter(|e| near(e) < 8.0);
        if let Some((at, away, _)) = end {
            let out = CURTAIN_LINE_M - ch.meet_m;
            q.at = [
                (at[0] + away[0] * out) / spacing + half,
                (at[2] + away[1] * out) / spacing + half,
            ];
            q.away = away;
        }
    }
    // A river with no lake above it starts at a point (a spring), and one
    // that ends on dry ground gets thin and goes into the sand.
    let link_m = |a: &Node, b: &Node| (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]) * spacing;
    for i in 0..cell_of.len() {
        if before[i] != u32::MAX {
            continue;
        }
        // The distance to the first fall limits the length.
        let (mut line, mut at, mut run) = (vec![(i, 0.0f32)], i, 0.0f32);
        while run < ch.spring_length_m && !nodes[at].fall {
            let next = nodes[at].next as usize;
            // Not past a fork: the other arm is already full.
            if next >= nodes.len() || before[next] as usize != at {
                break;
            }
            run += link_m(&nodes[at], &nodes[next]);
            at = next;
            line.push((at, run));
        }
        if run < 3.0 {
            continue;
        }
        // Ground water comes out at the foot of a slope, in a pool that it dug
        // itself. The river leaves it over a narrow place.
        let pool = run > 9.0 && rand(cell_of[i] as u32, seed, 23) < ch.spring_pools;
        for (k, d) in line {
            let t = d / run;
            if pool {
                let wide = 1.5 + 1.7 * rand(cell_of[i] as u32, seed, 24);
                let round = wide * (1.0 - ease((d / (4.0 * wide)).min(1.0)));
                nodes[k].half_m *= round.max(0.45 + 0.55 * ease(t));
                nodes[k].depth_m *= 1.0 + 0.8 * (1.0 - ease(t));
            } else {
                nodes[k].half_m *= ease(t);
            }
        }
    }
    for (k, &m) in mouths.iter().enumerate() {
        if outlet[k].is_some() || to_border[k] {
            continue;
        }
        let (mut at, mut run) = (node_of[m] as usize, 0.0f32);
        let mut line = vec![(at, 0.0f32)];
        while run < ch.fade_length_m && before[at] != u32::MAX && !nodes[before[at] as usize].fall {
            let up = before[at] as usize;
            run += link_m(&nodes[at], &nodes[up]);
            at = up;
            line.push((at, run));
        }
        if run < 3.0 {
            continue;
        }
        for (k, d) in line {
            nodes[k].half_m *= ease(d / run);
        }
    }
    // The systems that are too small have no water.
    for nd in nodes.iter_mut() {
        if body_of[nd.system as usize] == u32::MAX {
            nd.half_m = -1.0;
        }
    }

    let channels = Channels {
        nodes,
        pools,
        spacing,
        seed,
    };
    // The nearest cell of each node: the nodes in a lake have none.
    let mut near_cell = vec![u32::MAX; channels.nodes.len()];
    for (k, slot) in near_cell.iter_mut().enumerate() {
        for down in [true, false] {
            let mut at = k;
            for _ in 0..=INLET_CELLS {
                if let Some(&c) = cell_of.get(at) {
                    *slot = compact[c];
                    break;
                }
                at = if down {
                    channels.nodes[at].next
                } else {
                    before[at]
                } as usize;
                if at >= channels.nodes.len() {
                    break;
                }
            }
            if *slot != u32::MAX {
                break;
            }
        }
    }
    // The width of the water. The cells of a fall keep that of the curtain.
    for (nd, &c) in channels.nodes.iter().zip(&cell_of) {
        if let Some(cell) = water.river_cells.get_mut(compact[c] as usize) {
            if nd.curtain_m == 0.0 {
                cell.width_m = 2.0 * nd.half_m.max(0.0);
            }
        }
    }
    let system_body = |s: u32| body_of[s as usize];
    let samples = channels.conform(ch, heights, &water.owner, &|id| {
        water.bodies[id as usize - 1].level
    });

    // The samples: the owner, the box and the deepest place of each body.
    water.river_samples.reserve(samples.len());
    for s in samples {
        let body = system_body(s.system) as usize;
        let cell = near_cell[s.node as usize];
        if body >= water.bodies.len() {
            continue;
        }
        if !s.wet {
            water.river_edge.push(RiverEdge {
                sample: s.sample,
                body: body as u16,
                level: s.level,
            });
            continue;
        }
        let i = s.sample as usize;
        water.owner[i] = body as u16 + 1;
        let b = &mut water.bodies[body];
        let (x, z) = (s.sample % size as u32, s.sample / size as u32);
        b.min = (b.min.0.min(x), b.min.1.min(z));
        b.max = (b.max.0.max(x), b.max.1.max(z));
        b.wet_samples += 1;
        let d = s.level - heights.data[i];
        if d > b.max_depth_m {
            b.max_depth_m = d;
            b.deepest_sample = (x, z);
        }
        water.river_samples.push(s.sample);
        water.river_sample_cell.push(cell);
        water.river_sample_level.push(s.level);
        water.river_sample_flow.push(s.flow);
        water.river_sample_foam.push(s.foam);
        water.river_sample_fall.push(s.fall);
        if s.meet {
            water.river_meet.push(s.sample);
        }
    }
    for b in water.bodies[first..].iter_mut() {
        b.area_m2 = b.wet_samples as f32 * spacing * spacing;
        if b.wet_samples == 0 {
            b.min = b.spill_sample;
            b.max = b.spill_sample;
        }
    }
    relax_shores(water, heights);
    water.settle(heights);
}

/// Makes the shores of the lakes and ponds smooth.
///
/// The wet samples make a mask of zeros and ones. The mask is blurred, and
/// the shore is the line where it is one half: a smooth curve, with no pits
/// and no islands of a metre or two. Then the ground next to that line is
/// kept between two slopes that meet on it, as beside a river
/// (`Finder::ground_range`): a cliff gets a narrow bench at its foot, and a
/// thin or flat rim gets a small bank. (On a flat rim, the shore followed the
/// steps of the grid.)
fn relax_shores(water: &Water, heights: &mut HeightMap) {
    let size = heights.size;
    let sp = heights.spacing;
    let owner = &water.owner;
    let still = |i: usize| -> Option<f32> {
        let id = owner[i];
        let b = water.bodies.get((id as usize).checked_sub(1)?)?;
        (b.kind != WaterKind::River).then_some(b.level)
    };
    // The samples near a shore, and the level there. NaN: not near one, or
    // near two waters.
    let reach = SHORE_SAMPLES;
    let mut near = vec![f32::NAN; size * size];
    let mut skip = vec![false; size * size];
    for z in 1..size - 1 {
        for x in 1..size - 1 {
            let i = z * size + x;
            if owner[i] == 0 {
                continue;
            }
            let around = |r: usize| {
                (z.saturating_sub(r)..=(z + r).min(size - 1)).flat_map(move |zz| {
                    (x.saturating_sub(r)..=(x + r).min(size - 1)).map(move |xx| zz * size + xx)
                })
            };
            let Some(l) = still(i) else {
                continue;
            };
            if [i - 1, i + 1, i - size, i + size]
                .iter()
                .all(|&j| owner[j] != 0)
            {
                continue;
            }
            for j in around(reach) {
                if near[j].is_nan() {
                    near[j] = l;
                } else if (near[j] - l).abs() > 0.02 {
                    skip[j] = true;
                }
            }
        }
    }
    // The channel of a river has its own shape. At its mouth, where it stands
    // at the level of the lake, the two have one shore.
    for (&s, &l) in water.river_samples.iter().zip(&water.river_sample_level) {
        let i = s as usize;
        if (near[i] - l).abs() < MOUTH_LEVEL_M {
            continue;
        }
        let (x, z) = (i % size, i / size);
        for zz in z.saturating_sub(2)..=(z + 2).min(size - 1) {
            for xx in x.saturating_sub(2)..=(x + 2).min(size - 1) {
                skip[zz * size + xx] = true;
            }
        }
    }
    let todo: Vec<usize> = (0..size * size)
        .filter(|&i| !near[i].is_nan() && !skip[i])
        .collect();
    // One blur with a wide kernel: the two passes of [1 4 6 4 1] in each
    // direction.
    const K: [f32; 9] = [1.0, 8.0, 28.0, 56.0, 70.0, 56.0, 28.0, 8.0, 1.0];
    let half = K.len() as isize / 2;
    let new: Vec<f32> = todo
        .par_iter()
        .map(|&i| {
            let (x, z) = ((i % size) as isize, (i / size) as isize);
            let (mut sum, mut w) = (0.0f32, 0.0f32);
            for (kz, dz) in K.iter().zip(-half..) {
                for (kx, dx) in K.iter().zip(-half..) {
                    let (xx, zz) = (x + dx, z + dz);
                    if xx < 0 || zz < 0 || xx >= size as isize || zz >= size as isize {
                        continue;
                    }
                    let k = kx * kz;
                    w += k;
                    if owner[zz as usize * size + xx as usize] != 0 {
                        sum += k;
                    }
                }
            }
            let m = (sum / w).clamp(1e-4, 1.0 - 1e-4);
            // The distance to the shore: a blurred straight edge is the
            // normal distribution, and this is near to its inverse. The
            // kernel has a width (sigma) of the square root of 2.
            let e = -std::f32::consts::SQRT_2 * (m / (1.0 - m)).ln() / 1.7 * sp;
            let (g, l) = (heights.data[i], near[i]);
            let a = e.abs();
            // Up from the shore: not under `lo`, not over `hi`.
            let (lo, hi) = if e > 0.0 {
                (
                    (SHORE_SLOPE * a).min(0.4) - 1.4 * (a - 1.6).max(0.0),
                    0.5 * a + 0.35 * a * a * a,
                )
            } else {
                (
                    -(0.6 * a + 0.45 * a * a * a),
                    -0.5 * (1.0 - (-SHORE_SLOPE * a / 0.5).exp()),
                )
            };
            // The limits fade out at the end of the reach.
            let t = ((a - 2.2) / 1.0).clamp(0.0, 1.0);
            let kept = (g - l).clamp(lo, hi) + l;
            kept + (g - kept) * t * t * (3.0 - 2.0 * t)
        })
        .collect();
    for (&i, h) in todo.iter().zip(new) {
        heights.data[i] = h;
    }
}

/// The water of a river is part of a lake if its level is this near to the
/// level of the lake, in metres.
const MOUTH_LEVEL_M: f32 = 0.15;
/// `relax_shores` changes ground this near to a shore, in samples.
const SHORE_SAMPLES: usize = 4;
/// The ground rises at least this much for each metre at the shore of a lake
/// (a flat shore has no clear line).
const SHORE_SLOPE: f32 = 0.4;

/// The cells between a river and the lake that feeds it, or that it runs
/// into, at most.
const INLET_CELLS: usize = 8;
/// The ground is this much over the bed of its cell where another bed covers
/// it, in metres.
const UNDER_GROUND_M: f32 = 2.0;
/// The water is level this far from the foot of a fall, in metres.
const FOOT_LEVEL_M: f32 = 8.0;
/// A lake feeds a river that starts this far under it at most, in metres.
const INLET_DROP_M: f32 = 3.0;
/// The passes that smooth the surface along a river.
const LEVEL_PASSES: usize = 6;
/// The passes that ease the width of a river beside a fall.
const WIDTH_PASSES: usize = 12;

/// Rises from 0 to 1 with no kink at 1. It starts steep: the end of a
/// river is round, not a needle.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    (1.0 - (1.0 - t) * (1.0 - t)).sqrt()
}

/// Makes a river narrow toward the lip of each fall and wide again from its
/// foot, and gives the pools along the lips and the feet. Each node near a
/// fall learns the two pools that bound its water.
fn funnel(nodes: &mut [Node], before: &[u32], spacing: f32, ch: &ChannelParams) -> Vec<Pool> {
    let n = nodes.len();
    let slope = ch.funnel_slope;
    let mut pools: Vec<Pool> = Vec::new();
    // The lip and the foot of each link of a fall: (node, foot, pool).
    let mut ends: Vec<(usize, bool, u32)> = Vec::new();
    // The nodes from the curtain away: (node, distance).
    let walk = |nodes: &[Node], from: usize, down: bool| -> Vec<(usize, f32)> {
        let (mut at, mut d) = (from, 0.0f32);
        let mut out = vec![(from, 0.0)];
        while d < FALL_REACH_M {
            let next = if down { nodes[at].next } else { before[at] } as usize;
            // The river ends, or the next fall starts.
            if next >= n || (down && nodes[at].fall) || (!down && nodes[next].fall) {
                break;
            }
            d += (nodes[at].at[0] - nodes[next].at[0]).hypot(nodes[at].at[1] - nodes[next].at[1])
                * spacing;
            at = next;
            out.push((at, d));
        }
        out
    };
    let is_foot: Vec<bool> = {
        let mut v = vec![false; n];
        for nd in nodes.iter().filter(|nd| nd.fall) {
            if let Some(f) = v.get_mut(nd.next as usize) {
                *f = true;
            }
        }
        v
    };
    for i in 0..n {
        // A lip: a fall starts here. A foot: a fall ends here.
        for down in [false, true] {
            if (down && (!is_foot[i] || nodes[i].fall)) || (!down && (is_foot[i] || !nodes[i].fall))
            {
                continue;
            }
            let other = if down { before[i] } else { nodes[i].next } as usize;
            let Some(o) = nodes.get(other) else { continue };
            let (dx, dz) = (nodes[i].at[0] - o.at[0], nodes[i].at[1] - o.at[1]);
            let len = dx.hypot(dz).max(1e-3);
            let away = [dx / len, dz / len];
            let id = pools.len() as u32;
            let mut at = i;
            loop {
                if nodes[at].fall && (!down || at != i) {
                    ends.push((at, down, id));
                }
                let next = if down { before[at] } else { nodes[at].next } as usize;
                if next >= n
                    || !(if down {
                        nodes[next].fall
                    } else {
                        nodes[at].fall
                    })
                {
                    break;
                }
                at = next;
            }
            let line = walk(nodes, i, down);
            let half = nodes[i].curtain_m.max(0.5);
            // At a foot this is only the round start of the river: the
            // plunge pool is part of the fall (`fall_site.rs`).
            let want = (ch.pool_width_part * 2.0 * half).clamp(3.0, FALL_REACH_M);
            // Not where the river is already far lower or higher, and not
            // past the end of the river.
            let len_m = line
                .iter()
                .take_while(|&&(k, _)| (nodes[k].level - nodes[i].level).abs() < POOL_LEVEL_M)
                .last()
                .map_or(0.0, |l| l.1)
                .clamp(2.0, want);
            let levels = (0..=(len_m + ch.bank_reach_m) as usize)
                .map(|m| {
                    let m = m as f32;
                    let k = line.partition_point(|l| l.1 <= m).max(1) - 1;
                    let (a, da) = line[k];
                    let (b, db) = line[(k + 1).min(line.len() - 1)];
                    let t = if db > da { (m - da) / (db - da) } else { 0.0 };
                    nodes[a].level + (nodes[b].level - nodes[a].level) * t.clamp(0.0, 1.0)
                })
                .collect();
            for &(k, d) in &line {
                let most = half + slope * (d - FALL_EVEN_M).max(0.0);
                nodes[k].half_m = nodes[k].half_m.min(most);
                if d < 2.0 * nodes[k].half_m + 4.0 {
                    if down {
                        nodes[k].foot = id;
                    } else {
                        nodes[k].lip = id;
                    }
                }
            }
            pools.push(Pool {
                at: nodes[i].at,
                away,
                half_m: half,
                len_m,
                depth_m: nodes[i].depth_m,
                levels,
                flow: nodes[i].flow,
                foam: nodes[i].foam,
                system: nodes[i].system,
                node: i as u32,
                foot: down,
            });
        }
    }
    for (k, foot, id) in ends {
        if foot {
            nodes[k].foot = id;
        } else {
            nodes[k].lip = id;
        }
    }
    pools
}

/// A fall shapes its river up to this far away, in metres.
const FALL_REACH_M: f32 = 60.0;
/// The level changes by less than this along a pool, in metres.
const POOL_LEVEL_M: f32 = 0.6;
/// Beside a fall, a river is as wide as the curtain for this long, in
/// metres.
const FALL_EVEN_M: f32 = 2.0;

/// `true` if a point is on a path (the horizontal distance), between its
/// two ends.
fn on_path(path: &[[f32; 3]], p: [f32; 2]) -> bool {
    path.windows(2).any(|w| {
        let (dx, dz) = (w[1][0] - w[0][0], w[1][2] - w[0][2]);
        let len2 = dx * dx + dz * dz;
        if len2 < 1e-6 {
            return false;
        }
        let t = ((p[0] - w[0][0]) * dx + (p[1] - w[0][2]) * dz) / len2;
        if !(-0.05..=1.05).contains(&t) {
            return false;
        }
        let (qx, qz) = (w[0][0] + dx * t - p[0], w[0][2] + dz * t - p[1]);
        qx * qx + qz * qz < 1.5 * 1.5
    })
}

/// A stream with a slope between these goes down in steps.
const STAIR_SLOPE: (f32, f32) = (0.24, 1.3);
/// The slope is that of so many metres down the stream.
const STAIR_LOOK_M: f32 = 14.0;
/// A pool on the steps is at least this long.
const STAIR_POOL_M: f32 = 8.0;
/// The Water view test prefers a rapid with a drop up to this, in metres.
const MODERATE_RAPID_M: f32 = 1.2;

/// A fixed camera view of a river for the Water view test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiverView {
    /// The place of the camera in world space.
    pub eye: [f32; 3],
    /// The point that the camera looks at.
    pub target: [f32; 3],
    /// The index of the river body in `Water::bodies`.
    pub body: u32,
    /// The drop of the rapid in the view in metres (0: no rapid).
    pub drop_m: f32,
}

impl Water {
    /// Gives the world position of a river cell, at its level.
    pub fn river_cell_world(&self, cell: &RiverCell) -> [f32; 3] {
        [cell.at[0], cell.level, cell.at[1]]
    }

    /// Gives a view of a river for the Water view test: the camera is
    /// `eye_height_m` above the water, about 14 m below a rapid nearer to
    /// the centre than `radius_m`, and looks up the river at the rapid.
    /// The rapid is on the largest river that has one; a rapid of 1.2 m
    /// or less comes first. If no rapid is near, the view looks up the largest
    /// river at its deepest cell.
    pub fn river_view(&self, radius_m: f32, eye_height_m: f32) -> Option<RiverView> {
        let near = |c: &RiverCell| {
            let [x, _, z] = self.river_cell_world(c);
            x * x + z * z < radius_m * radius_m
        };
        // A moderate rapid shows a river; a large one is nearly a fall.
        let rapids = |max_drop: f32| {
            self.river_steps.iter().filter(move |s| {
                !s.fall && s.drop_m <= max_drop && near(&self.river_cells[s.from as usize])
            })
        };
        let pool = if rapids(MODERATE_RAPID_M).next().is_some() {
            MODERATE_RAPID_M
        } else {
            f32::MAX
        };
        let rapid = rapids(pool).max_by(|a, b| {
            let area = |s: &RiverStep| self.bodies[s.body as usize].area_m2;
            area(a)
                .total_cmp(&area(b))
                .then(a.drop_m.total_cmp(&b.drop_m))
                .then(b.from.cmp(&a.from))
        });
        let (top, drop_m) = match rapid {
            Some(s) => (s.from, s.drop_m),
            None => {
                let body = self
                    .bodies
                    .iter()
                    .filter(|b| b.kind == WaterKind::River)
                    .filter(|b| {
                        self.river_cells
                            .iter()
                            .any(|c| c.body == b.number && near(c))
                    })
                    .max_by(|a, b| a.area_m2.total_cmp(&b.area_m2))?;
                let i = self
                    .river_cells
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.body == body.number && near(c) && c.next != u32::MAX)
                    .max_by(|(_, a), (_, b)| (a.level - a.bed).total_cmp(&(b.level - b.bed)))?
                    .0;
                (i as u32, 0.0)
            }
        };
        let target = self.river_cell_world(&self.river_cells[top as usize]);
        // Go downstream about 14 m for the camera.
        let mut at = top;
        let mut walked = 0.0;
        while walked < 14.0 {
            let next = self.river_cells[at as usize].next;
            if next == u32::MAX {
                break;
            }
            let (a, b) = (
                self.river_cell_world(&self.river_cells[at as usize]),
                self.river_cell_world(&self.river_cells[next as usize]),
            );
            let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
            walked += (dx * dx + dz * dz).sqrt();
            at = next;
        }
        let mut eye = self.river_cell_world(&self.river_cells[at as usize]);
        if walked < 4.0 {
            // The mouth is near: look from the other side, along the flow.
            let f = self.river_cells[top as usize].flow;
            let len = (f[0] * f[0] + f[1] * f[1]).sqrt().max(1e-3);
            eye = [
                target[0] + f[0] / len * 12.0,
                target[1],
                target[2] + f[1] / len * 12.0,
            ];
        }
        // The camera is above the water at both ends of the view.
        eye[1] = eye[1].max(target[1]) + eye_height_m;
        Some(RiverView {
            eye,
            target,
            body: self.river_cells[top as usize].body,
            drop_m,
        })
    }

    /// Makes the ground damp along the river banks. It darkens the dry
    /// samples near the edge of the water that are less than
    /// `damp_height_m` above the level of the water next to them.
    pub(crate) fn damp_river_shores(
        &self,
        heights: &HeightMap,
        colours: &mut [[u8; 3]],
        reach: usize,
    ) {
        let damp = self.damp_height_m;
        if self.river_samples.is_empty() || damp <= 0.0 {
            return;
        }
        let size = self.size;
        let r = reach as isize;
        // For each damp sample: the darkest factor. The order of the
        // samples does not change the result.
        let mut dark: std::collections::HashMap<usize, f32> = std::collections::HashMap::new();
        for (&s, &c) in self.river_samples.iter().zip(&self.river_sample_cell) {
            let s = s as usize;
            let (x, z) = ((s % size) as isize, (s / size) as isize);
            let edge = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                let (xx, zz) = (x + dx, z + dz);
                xx >= 0
                    && zz >= 0
                    && (xx as usize) < size
                    && (zz as usize) < size
                    && self.owner[zz as usize * size + xx as usize] == 0
            });
            if !edge {
                continue;
            }
            let level = self.river_cells[c as usize].level;
            for dz in -r..=r {
                for dx in -r..=r {
                    let (xx, zz) = (x + dx, z + dz);
                    if xx < 0 || zz < 0 || xx as usize >= size || zz as usize >= size {
                        continue;
                    }
                    let i = zz as usize * size + xx as usize;
                    if self.owner[i] != 0 {
                        continue;
                    }
                    let above = heights.data[i] - level;
                    if !(0.0..damp).contains(&above) {
                        continue;
                    }
                    let t = above / damp;
                    let f = 0.62 + 0.38 * t * t;
                    let e = dark.entry(i).or_insert(1.0);
                    *e = e.min(f);
                }
            }
        }
        for (i, f) in dark {
            for c in colours[i].iter_mut() {
                *c = (*c as f32 * f).round() as u8;
            }
        }
    }
}

/// A curtain starts this far before its lip and ends this far past its foot,
/// in metres (`MeshParams::curtain_upstream_m` has the same default).
pub(crate) const CURTAIN_LINE_M: f32 = 1.4;

/// The river ends on the line of a curtain up to this far beside it.
pub(crate) const END_SIDE_M: f32 = 1.0;

#[cfg(test)]
mod tests {
    use crate::highlands::{generate, HighlandsParams};
    use crate::water::WaterKind;

    #[test]
    fn rivers_follow_the_rules() {
        let p = HighlandsParams::default();
        let zone = generate(7, 1024, 2.0, &p);
        let w = &zone.water;
        assert!(!w.river_cells.is_empty(), "seed 7 has no wet river");
        for c in &w.river_cells {
            assert_eq!(w.bodies[c.body as usize].kind, WaterKind::River);
            // The surface never rises downstream.
            if c.next != u32::MAX {
                let n = &w.river_cells[c.next as usize];
                assert!(n.level <= c.level, "{} rises to {}", c.level, n.level);
                assert_eq!(n.body, c.body);
            }
            assert!((0.0..=1.0).contains(&c.foam));
            let speed = (c.flow[0] * c.flow[0] + c.flow[1] * c.flow[1]).sqrt();
            assert!(speed <= p.water.flow_max_mps + 1e-3);
        }
        // Each wet river sample is below its level and has its body. Its
        // level is never above the highest level of the cells around it.
        let top = w
            .river_cells
            .iter()
            .map(|c| c.level)
            .fold(f32::MIN, f32::max);
        for ((&s, &c), &l) in w
            .river_samples
            .iter()
            .zip(&w.river_sample_cell)
            .zip(&w.river_sample_level)
        {
            let cell = &w.river_cells[c as usize];
            assert!(zone.heights.data[s as usize] < l);
            assert!(
                l <= top + 1e-3,
                "level {l} over the top cell {top}, sample {s}"
            );
            assert_eq!(w.owner[s as usize] as u32, cell.body + 1);
        }
        for s in &w.river_steps {
            assert!(s.drop_m > p.water.rapid_drop_m);
        }
        // The same seed gives the same rivers.
        let again = generate(7, 1024, 2.0, &p);
        assert_eq!(again.water.checksum(), w.checksum());
    }

    #[test]
    fn the_river_level_is_found_at_a_wet_sample() {
        let zone = generate(7, 1024, 2.0, &HighlandsParams::default());
        let w = &zone.water;
        let s = w.river_samples[w.river_samples.len() / 2] as usize;
        let (x, z) = (s % w.size, s / w.size);
        let cell = w.river_cell_at_sample(x, z).unwrap();
        let level = w.river_sample_level[w.river_samples.len() / 2];
        assert_eq!(w.level_at_sample(x, z), Some(level));
        let (wx, wz) = w.world(x as u32, z as u32);
        let here = w.at(&zone.heights, wx, wz).unwrap();
        assert_eq!(here.body.kind, WaterKind::River);
        assert_eq!(here.level, level);
        // The flow is that of the sample: slower beside the bank than in the
        // middle, and the same way as the cell.
        let flow = w.river_sample_flow[w.river_samples.len() / 2];
        assert_eq!(here.flow, flow);
        assert!(flow[0] * cell.flow[0] + flow[1] * cell.flow[1] > 0.0);
        let v = w.river_view(4000.0, 3.0).unwrap();
        assert!(v.eye[1] > v.target[1]);
    }
}

#[cfg(test)]
mod sweep {
    use crate::highlands::{generate, HighlandsParams};

    /// Prints the river cells for some wet areas (run with `--ignored
    /// --nocapture`).
    #[test]
    #[ignore]
    fn print_rivers_for_wet_areas() {
        for seed in [1, 7, 42] {
            for area in [30_000.0, 50_000.0, 150_000.0] {
                let mut p = HighlandsParams::default();
                p.water.wet_min_area_m2 = area;
                let zone = generate(seed, 2048, 1.0, &p);
                let w = &zone.water;
                let near = w
                    .river_cells
                    .iter()
                    .filter(|c| {
                        let [x, _, z] = w.river_cell_world(c);
                        x * x + z * z < 580.0 * 580.0
                    })
                    .count();
                let rapids = w.river_steps.iter().filter(|s| !s.fall).count();
                let falls = w.river_steps.len() - rapids;
                let bodies = w
                    .bodies
                    .iter()
                    .filter(|b| b.kind == crate::water::WaterKind::River)
                    .count();
                // How many steps have the same drop in the bed?
                let bed_steps = w
                    .river_steps
                    .iter()
                    .filter(|s| {
                        let (a, b) = (
                            &w.river_cells[s.from as usize],
                            &w.river_cells[s.to as usize],
                        );
                        a.bed - b.bed > 0.5 * s.drop_m
                    })
                    .count();
                let mut depths: Vec<f32> = w.river_cells.iter().map(|c| c.level - c.bed).collect();
                depths.sort_by(f32::total_cmp);
                let q = |f: f32| {
                    depths
                        .get((depths.len() as f32 * f) as usize)
                        .copied()
                        .unwrap_or(0.0)
                };
                println!(
                    "  steps with a bed drop: {bed_steps}; depth over bed q10 {:.2} q50 {:.2} q90 {:.2}",
                    q(0.1),
                    q(0.5),
                    q(0.9)
                );
                println!(
                    "seed {seed} wet {area}: {bodies} rivers, {} cells ({near} near), {} samples, {rapids} rapids, {falls} falls",
                    w.river_cells.len(),
                    w.river_samples.len()
                );
            }
        }
    }
}

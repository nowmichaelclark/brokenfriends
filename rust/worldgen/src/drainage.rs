//! Where the water went: basins, flow and dry riverbeds.
//!
//! The world has no water now. But water made its shape. This module
//! finds the paths that rain takes down the terrain. Paths that collect
//! much rain become dry riverbeds.

use crate::noise::fbm;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The 8 neighbours of a cell, and the distance to each one in cells.
const NEIGHBOURS: [(isize, isize, f32); 8] = [
    (1, 0, 1.0),
    (-1, 0, 1.0),
    (0, 1, 1.0),
    (0, -1, 1.0),
    (1, 1, std::f32::consts::SQRT_2),
    (-1, 1, std::f32::consts::SQRT_2),
    (1, -1, std::f32::consts::SQRT_2),
    (-1, -1, std::f32::consts::SQRT_2),
];

/// The flow of rain across a square grid of heights.
#[derive(Clone, Debug)]
pub struct Flow {
    /// For each cell, the index of the cell that its water goes to.
    /// A cell with no lower neighbour is a sink: it has its own index.
    pub receiver: Vec<u32>,
    /// For each cell, the number of cells that drain through it.
    pub area: Vec<f32>,
    /// All cell indexes, from the highest cell to the lowest cell.
    pub order: Vec<u32>,
}

/// Changes a height into a key that sorts in the same order.
#[inline]
fn sort_key(h: f32) -> i32 {
    let bits = h.to_bits() as i32;
    bits ^ (((bits >> 31) as u32) >> 1) as i32
}

/// Fills each closed basin to its rim and gives the new heights.
///
/// The border cells are the outlets. If `outlets` is given, each cell
/// that is `true` there is an outlet also. This is the priority-flood
/// method by Barnes. `epsilon` is a small rise for each cell in a filled
/// basin, thus water can flow across the basin to its outlet.
pub fn fill_basins(
    heights: &[f32],
    size: usize,
    epsilon: f32,
    outlets: Option<&[bool]>,
) -> Vec<f32> {
    fill_with(heights, size, |_| epsilon, outlets)
}

/// As `fill_basins`, with its own small rise for each cell. The water takes
/// the way with the least rise, so an uneven rise makes a river that bends.
pub(crate) fn fill_with(
    heights: &[f32],
    size: usize,
    rise: impl Fn(usize) -> f32,
    outlets: Option<&[bool]>,
) -> Vec<f32> {
    let n = size * size;
    assert_eq!(heights.len(), n);
    let mut filled = heights.to_vec();
    let mut closed = vec![false; n];
    let mut open: BinaryHeap<Reverse<(i32, u32)>> = BinaryHeap::with_capacity(size * 8);

    for i in 0..size {
        for idx in [i, (size - 1) * size + i, i * size, i * size + size - 1] {
            if !closed[idx] {
                closed[idx] = true;
                open.push(Reverse((sort_key(filled[idx]), idx as u32)));
            }
        }
    }

    if let Some(outlets) = outlets {
        for (idx, _) in outlets.iter().enumerate().filter(|(_, &o)| o) {
            if !closed[idx] {
                closed[idx] = true;
                open.push(Reverse((sort_key(filled[idx]), idx as u32)));
            }
        }
    }

    let s = size as isize;
    while let Some(Reverse((_, idx))) = open.pop() {
        let (x, z) = (
            (idx as usize % size) as isize,
            (idx as usize / size) as isize,
        );
        let level = filled[idx as usize];
        for (dx, dz, _) in NEIGHBOURS {
            let (nx, nz) = (x + dx, z + dz);
            if nx < 0 || nz < 0 || nx >= s || nz >= s {
                continue;
            }
            let ni = (nz * s + nx) as usize;
            if closed[ni] {
                continue;
            }
            closed[ni] = true;
            let least = level + rise(ni);
            if filled[ni] < least {
                filled[ni] = least;
            }
            open.push(Reverse((sort_key(filled[ni]), ni as u32)));
        }
    }
    filled
}

/// Calculates where the rain goes on a surface.
///
/// Each cell gives its water to the neighbour with the steepest drop.
/// A cell with no lower neighbour keeps its water (a sink). Border
/// cells are sinks also.
pub fn flow(surface: &[f32], size: usize) -> Flow {
    let n = size * size;
    assert_eq!(surface.len(), n);
    let s = size as isize;
    let mut receiver: Vec<u32> = (0..n as u32).collect();
    for z in 1..s - 1 {
        for x in 1..s - 1 {
            let i = (z * s + x) as usize;
            let mut best = 0.0;
            for (dx, dz, dist) in NEIGHBOURS {
                let ni = ((z + dz) * s + x + dx) as usize;
                let drop = (surface[i] - surface[ni]) / dist;
                if drop > best {
                    best = drop;
                    receiver[i] = ni as u32;
                }
            }
        }
    }

    // Go from the highest cell to the lowest cell, and give the water of
    // each cell to its receiver.
    let mut order: Vec<u32> = (0..n as u32).collect();
    order.sort_unstable_by_key(|&i| (Reverse(sort_key(surface[i as usize])), i));
    let mut area = vec![1.0f32; n];
    for &idx in &order {
        let r = receiver[idx as usize];
        if r != idx {
            area[r as usize] += area[idx as usize];
        }
    }
    Flow {
        receiver,
        area,
        order,
    }
}

/// Two rivers with less ground than this between them join, in cells.
const BESIDE_CELLS: f32 = 4.5;
/// A river looks at most this far for a larger one beside it, in cells.
const BESIDE_MOST: isize = 14;

impl Flow {
    /// Turns the water of one cell to another cell.
    fn turn(&mut self, cell: usize, to: usize) {
        let water = self.area[cell];
        for (first, sign) in [(self.receiver[cell], -1.0), (to as u32, 1.0)] {
            let mut at = first as usize;
            while at != cell {
                self.area[at] += sign * water;
                let next = self.receiver[at] as usize;
                if next == at {
                    break;
                }
                at = next;
            }
        }
        self.receiver[cell] = to as u32;
    }

    /// Makes a river that runs close beside a larger one go into it. On an
    /// even slope the rain makes rivers side by side with only a thin wall of
    /// ground between them. A real wall like that breaks at the first flood.
    ///
    /// `least` is the area of the smallest river, `wide` is the width of a
    /// river in cells for its area, and `on` tells which cells take part.
    pub fn join_beside(
        &mut self,
        surface: &[f32],
        size: usize,
        least: f32,
        wide: impl Fn(f32) -> f32,
        on: impl Fn(usize) -> bool,
    ) {
        let s = size as isize;
        let place = |i: usize| ((i % size) as isize, (i / size) as isize);
        let (mut own, mut other): (Vec<usize>, Vec<usize>) = Default::default();
        for k in 0..self.order.len() {
            let i = self.order[k] as usize;
            let mine = self.area[i];
            if mine < least || self.receiver[i] as usize == i || !on(i) {
                continue;
            }
            own.clear();
            let mut at = i;
            for _ in 0..3 * BESIDE_MOST {
                own.push(at);
                at = self.receiver[at] as usize;
            }
            let (x, z) = place(i);
            let half = 0.5 * wide(mine);
            let mut best: Option<(isize, usize)> = None;
            for dz in -BESIDE_MOST..=BESIDE_MOST {
                for dx in -BESIDE_MOST..=BESIDE_MOST {
                    let (nx, nz) = (x + dx, z + dz);
                    if nx < 1 || nz < 1 || nx >= s - 1 || nz >= s - 1 {
                        continue;
                    }
                    let j = (nz * s + nx) as usize;
                    if self.area[j] < mine || surface[j] >= surface[i] {
                        continue;
                    }
                    let far = dx * dx + dz * dz;
                    let most = half + 0.5 * wide(self.area[j]) + BESIDE_CELLS;
                    if far as f32 <= most * most
                        && best.is_none_or(|b| (far, j) < b)
                        && !own.contains(&j)
                        && on(j)
                    {
                        best = Some((far, j));
                    }
                }
            }
            let Some((_, goal)) = best else {
                continue;
            };
            // Do they meet soon on their own?
            let mut at = goal;
            let soon = (0..BESIDE_MOST).any(|_| {
                at = self.receiver[at] as usize;
                own.contains(&at)
            });
            if soon {
                continue;
            }
            // The way to the other river goes down all the time. It can come to
            // it farther down.
            other.clear();
            let mut at = goal;
            for _ in 0..3 * BESIDE_MOST {
                other.push(at);
                at = self.receiver[at] as usize;
            }
            let mut way = vec![i];
            let mut there = false;
            while !there && way.len() < 3 * BESIDE_MOST as usize {
                let from = way[way.len() - 1];
                let (x, z) = place(from);
                let next = NEIGHBOURS
                    .iter()
                    .map(|(dx, dz, _)| (x + dx, z + dz))
                    .filter(|(nx, nz)| *nx >= 0 && *nz >= 0 && *nx < s && *nz < s)
                    .map(|(nx, nz)| {
                        let far = other.iter().map(|o| {
                            let (gx, gz) = place(*o);
                            (nx - gx) * (nx - gx) + (nz - gz) * (nz - gz)
                        });
                        (far.min().unwrap_or(0), (nz * s + nx) as usize)
                    })
                    .filter(|(_, j)| surface[*j] < surface[from] && !own.contains(j) && on(*j))
                    .min();
                let Some((far, j)) = next else {
                    break;
                };
                way.push(j);
                there = far == 0;
            }
            if !there {
                continue;
            }
            for w in way.windows(2) {
                if self.receiver[w[0]] as usize != w[1] {
                    self.turn(w[0], w[1]);
                }
            }
        }
    }
}

/// The basins that `partial_fill_basins` records are at least this deep.
const RECORD_MIN_DEPTH: f32 = 0.2;
/// A hollow that the land asks for is at least this deep, in metres.
const KEEP_MIN_DEPTH: f32 = 1.2;
/// The size of the hard places that a river on flat ground goes round, in cells.
const BEND_CELLS: f32 = 38.0;
/// And only so much of it is filled up with soil, in metres.
const KEEP_FILL_M: f32 = 0.6;

/// One closed basin that the partial fill found (S-160). Water bodies
/// (`crate::water`) come from these records.
#[derive(Clone, Debug, PartialEq)]
pub struct Basin {
    /// The cells of the basin (indexes on the grid), from low to high index.
    pub cells: Vec<u32>,
    /// The lowest height in the basin after the fill: the dry lake bed of
    /// a deep basin, or the lowest ground of a shallow basin.
    pub floor: f32,
    /// The cell with the lowest ground before the fill.
    pub floor_cell: u32,
    /// The height where water leaves the basin.
    pub spill: f32,
    /// The cell next to the basin where water leaves it.
    pub spill_cell: u32,
    /// The largest depth below the spill height, before the fill.
    pub depth: f32,
    /// The basin was deeper than `shallow`. It kept its shape and got a
    /// flat dry lake bed.
    pub deep: bool,
    /// The pass that found the basin. Pass 0 finds the basins of the
    /// ground itself. Later passes find basins on the slopes of deep
    /// basins.
    pub pass: u32,
}

/// The result of `partial_fill_basins`.
#[derive(Clone, Debug, Default)]
pub struct PartialFill {
    /// The depth of the fill for each cell.
    pub fill: Vec<f32>,
    /// `true` on dry lake beds.
    pub lake: Vec<bool>,
    /// The closed basins that are 0.2 m deep or more, in the order that
    /// the passes found them.
    pub basins: Vec<Basin>,
}

/// Fills closed basins in part, and gives the depth of the fill for
/// each cell.
///
/// A basin that is less deep than `shallow` is filled to its rim. A
/// deeper basin keeps its shape: only the lowest part (`floor_part`,
/// from 0 to 1, of its depth) is filled. This flat floor is a dry lake
/// bed. The function also gives a mask that is `true` on lake beds.
pub fn partial_fill(
    heights: &[f32],
    size: usize,
    epsilon: f32,
    shallow: f32,
    floor_part: f32,
) -> (Vec<f32>, Vec<bool>) {
    let r = partial_fill_basins(heights, size, epsilon, shallow, floor_part, None, None);
    (r.fill, r.lake)
}

/// Does the same as `partial_fill`, and also gives a record for each
/// basin: its cells, floor, spill height and spill cell.
pub fn partial_fill_basins(
    heights: &[f32],
    size: usize,
    epsilon: f32,
    shallow: f32,
    floor_part: f32,
    keep: Option<&[bool]>,
    bends: Option<u32>,
) -> PartialFill {
    let n = size * size;
    let mut surface = heights.to_vec();
    let mut lake = vec![false; n];
    let mut label = vec![u32::MAX; n];
    let mut stack: Vec<u32> = Vec::new();
    let mut basins: Vec<Basin> = Vec::new();
    // On the flat ground of a filled basin the rivers ran in straight lines
    // along the grid. With `bends` (a seed), the ground there has soft and
    // hard places, and the river goes round the hard ones.
    let uneven: Option<Vec<f32>> = bends.map(|seed| {
        let one = |i: usize| {
            let (x, z) = ((i % size) as f32, (i / size) as f32);
            let v = fbm(x / BEND_CELLS, z / BEND_CELLS, seed, 2, 2.0, 0.5).value;
            0.12 + 34.0 * v * v
        };
        (0..n).map(one).collect()
    });
    // A basin can have smaller basins inside it. Each pass finds the
    // basins that the pass before left open. The lake beds of the passes
    // before are outlets, thus a pass does not fill them again.
    for pass in 0..3u32 {
        let filled = match &uneven {
            Some(part) => fill_with(&surface, size, |i| epsilon * part[i], Some(&lake)),
            None => fill_basins(&surface, size, epsilon, Some(&lake)),
        };
        label.fill(u32::MAX);
        let mut depths: Vec<f32> = Vec::new();
        let mut kept: Vec<bool> = Vec::new();
        let mut cells_of: Vec<Vec<u32>> = Vec::new();
        for start in 0..n {
            if label[start] != u32::MAX || filled[start] - surface[start] <= 0.02 {
                continue;
            }
            // Find all cells of this basin, and its largest depth.
            let id = depths.len() as u32;
            let mut deepest = 0.0f32;
            let mut at = start;
            let mut cells = Vec::new();
            label[start] = id;
            stack.push(start as u32);
            while let Some(i) = stack.pop() {
                cells.push(i);
                let i = i as usize;
                if filled[i] - surface[i] > deepest {
                    deepest = filled[i] - surface[i];
                    at = i;
                }
                let (x, z) = (i % size, i / size);
                let mut visit = |ni: usize| {
                    if label[ni] == u32::MAX && filled[ni] - surface[ni] > 0.02 {
                        label[ni] = id;
                        stack.push(ni as u32);
                    }
                };
                if x > 0 {
                    visit(i - 1);
                }
                if x + 1 < size {
                    visit(i + 1);
                }
                if z > 0 {
                    visit(i - size);
                }
                if z + 1 < size {
                    visit(i + size);
                }
            }
            depths.push(deepest);
            kept.push(deepest >= KEEP_MIN_DEPTH && keep.is_some_and(|k| k[at]));
            cells_of.push(cells);
        }
        if depths.is_empty() {
            break;
        }
        let before = surface.clone();
        for i in 0..n {
            if label[i] == u32::MAX {
                // A tiny fill: keep it, it helps the flow.
                surface[i] = filled[i];
                continue;
            }
            let id = label[i] as usize;
            let deepest = depths[id];
            if deepest < shallow && !kept[id] {
                surface[i] = filled[i];
            } else {
                // A hollow that the land asks for keeps its shape.
                let part = if kept[id] {
                    floor_part.min(KEEP_FILL_M / deepest)
                } else {
                    floor_part
                };
                let level = filled[i] - deepest * (1.0 - part);
                if level > surface[i] {
                    surface[i] = level;
                    lake[i] = true;
                }
            }
        }
        for (id, mut cells) in cells_of.into_iter().enumerate() {
            let depth = depths[id];
            if depth < RECORD_MIN_DEPTH {
                continue;
            }
            cells.sort_unstable();
            basins.push(basin_record(
                cells,
                id as u32,
                &label,
                &before,
                &surface,
                &filled,
                size,
                depth,
                depth >= shallow || kept[id],
                pass,
            ));
        }
    }
    let fill = surface.iter().zip(heights).map(|(s, h)| s - h).collect();
    PartialFill { fill, lake, basins }
}

/// Makes the record of one basin. `before` is the surface before the
/// pass, `after` the surface after it, and `filled` the full fill.
#[allow(clippy::too_many_arguments)]
fn basin_record(
    cells: Vec<u32>,
    id: u32,
    label: &[u32],
    before: &[f32],
    after: &[f32],
    filled: &[f32],
    size: usize,
    depth: f32,
    deep: bool,
    pass: u32,
) -> Basin {
    let s = size as isize;
    let mut floor = f32::MAX;
    let mut floor_cell = cells[0];
    let mut lowest = f32::MAX;
    let mut spill_cell = u32::MAX;
    let mut spill = f32::MAX;
    for &c in &cells {
        let i = c as usize;
        floor = floor.min(after[i]);
        if before[i] < lowest {
            lowest = before[i];
            floor_cell = c;
        }
        // The spill cell is the lowest neighbour outside the basin. The
        // order of the cells is fixed, thus a tie gives the same cell.
        let (x, z) = ((i % size) as isize, (i / size) as isize);
        for (dx, dz, _) in NEIGHBOURS {
            let (nx, nz) = (x + dx, z + dz);
            if nx < 0 || nz < 0 || nx >= s || nz >= s {
                continue;
            }
            let ni = (nz * s + nx) as usize;
            if label[ni] == id {
                continue;
            }
            let h = filled[ni];
            if h < spill || (h == spill && (ni as u32) < spill_cell) {
                spill = h;
                spill_cell = ni as u32;
            }
        }
    }
    if spill_cell == u32::MAX {
        // A basin that fills the full grid has no outlet. This cannot
        // occur, because the border cells are outlets.
        spill_cell = floor_cell;
        spill = filled[floor_cell as usize];
    }
    Basin {
        cells,
        floor,
        floor_cell,
        spill,
        spill_cell,
        depth,
        deep,
        pass,
    }
}

#[cfg(test)]
mod tests {
    /// Two rivers side by side on an even slope become one, and no water is lost.
    #[test]
    fn rivers_side_by_side_join() {
        let n = 80;
        // An even slope to +Z with two ditches 6 cells apart.
        let surface: Vec<f32> = (0..n * n)
            .map(|i| {
                let (x, z) = ((i % n) as f32, (i / n) as f32);
                let ditch = (x - 36.0).abs().min((x - 42.0).abs()).min(3.0);
                100.0 - 0.05 * z + 0.024 * ditch + 0.0001 * (x - 36.0).abs()
            })
            .collect();
        let mut f = super::flow(&surface, n);
        let row = 70 * n;
        let before = (f.area[row + 36], f.area[row + 42]);
        assert!(before.0 > 100.0 && before.1 > 100.0, "{before:?}");
        f.join_beside(&surface, n, 60.0, |_| 2.0, |_| true);
        let after = (f.area[row + 36], f.area[row + 42]);
        assert!(after.0.min(after.1) < 60.0, "{after:?}");
        assert!(after.0 + after.1 > before.0 + before.1 - 60.0, "{after:?}");
        for (i, r) in f.receiver.iter().enumerate() {
            assert!(*r as usize == i || surface[*r as usize] < surface[i]);
        }
    }

    use super::*;

    fn grid(size: usize, f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
        (0..size * size)
            .map(|i| f((i % size) as f32, (i / size) as f32))
            .collect()
    }

    #[test]
    fn a_pit_is_filled_to_its_rim() {
        // A cone with a deep pit in the centre.
        let size = 33;
        let h = grid(size, |x, z| {
            let d = ((x - 16.0).powi(2) + (z - 16.0).powi(2)).sqrt();
            if d < 3.0 {
                -50.0
            } else {
                40.0 - d
            }
        });
        let filled = fill_basins(&h, size, 1e-3, None);
        let d = flow(&filled, size);
        let centre = 16 * size + 16;
        // The lowest cell of the rim is at a distance of 4.24 cells.
        assert!(filled[centre] > 35.7, "pit level {}", filled[centre]);
        // Each cell that is not on the border has a lower receiver.
        for z in 1..size - 1 {
            for x in 1..size - 1 {
                let i = z * size + x;
                let r = d.receiver[i] as usize;
                assert!(r != i && filled[r] < filled[i]);
            }
        }
    }

    #[test]
    fn a_valley_collects_the_water() {
        // A V-shaped valley that goes down to the side z = 0.
        let size = 64;
        let h = grid(size, |x, z| (x - 32.0).abs() * 2.0 + z * 0.5);
        let d = flow(&h, size);
        let outlet = size + 32;
        assert!(d.area[outlet] > 1500.0, "area {}", d.area[outlet]);
        let total: f32 = (0..size * size)
            .filter(|&i| d.receiver[i] as usize == i)
            .map(|i| d.area[i])
            .sum();
        assert_eq!(total, (size * size) as f32, "no water is lost");
    }

    #[test]
    fn a_deep_basin_gets_a_flat_floor_only() {
        // A bowl of 30 m depth, and a small hole on its outer slope.
        let size = 65;
        let h = grid(size, |x, z| {
            let d = ((x - 32.0).powi(2) + (z - 32.0).powi(2)).sqrt();
            let bowl = if d < 20.0 { 20.0 + d * 1.5 } else { 70.0 - d };
            let hole = if (x - 55.0).abs() < 2.0 && (z - 32.0).abs() < 2.0 {
                4.0
            } else {
                0.0
            };
            bowl - hole
        });
        let (fill, lake) = partial_fill(&h, size, 1e-3, 5.0, 0.25);
        let centre = 32 * size + 32;
        assert!(lake[centre]);
        assert!((fill[centre] - 7.5).abs() < 0.5, "fill {}", fill[centre]);
        // The slope of the bowl is not filled.
        assert_eq!(fill[32 * size + 47], 0.0);
        // The small hole is filled to its rim, and it is not a lake.
        let hole = 32 * size + 55;
        assert!(fill[hole] > 1.5 && !lake[hole], "fill {}", fill[hole]);
    }

    #[test]
    fn basins_have_records() {
        // The bowl of the test before, and a shallow hole on its rim.
        let size = 65;
        let h = grid(size, |x, z| {
            let d = ((x - 32.0).powi(2) + (z - 32.0).powi(2)).sqrt();
            let bowl = if d < 20.0 { 20.0 + d * 1.5 } else { 70.0 - d };
            let hole = if (x - 55.0).abs() < 2.0 && (z - 32.0).abs() < 2.0 {
                4.0
            } else {
                0.0
            };
            bowl - hole
        });
        let r = partial_fill_basins(&h, size, 1e-3, 5.0, 0.25, None, None);
        let deep: Vec<&Basin> = r.basins.iter().filter(|b| b.deep).collect();
        assert_eq!(deep.len(), 1);
        let bowl = deep[0];
        let centre = (32 * size + 32) as u32;
        assert_eq!(bowl.floor_cell, centre);
        // The rim is at a distance of 20 cells: 70 - 20 = 50 m.
        assert!((bowl.spill - 50.0).abs() < 1.0, "spill {}", bowl.spill);
        // The floor is the dry lake bed: 20 m + 25% of 30 m.
        assert!((bowl.floor - 27.5).abs() < 0.5, "floor {}", bowl.floor);
        assert!(bowl.cells.contains(&centre));
        assert!(!bowl.cells.contains(&bowl.spill_cell));
        assert!((bowl.depth - (bowl.spill - 20.0)).abs() < 0.1);
        // The small hole is a shallow basin of pass 0.
        let hole = (32 * size + 55) as u32;
        let shallow = r.basins.iter().find(|b| b.cells.contains(&hole)).unwrap();
        assert!(!shallow.deep && shallow.pass == 0);
        assert!(shallow.depth > 1.0 && shallow.depth < 4.5);
        // The same input gives the same records.
        let again = partial_fill_basins(&h, size, 1e-3, 5.0, 0.25, None, None);
        assert_eq!(again.basins, r.basins);
    }
}

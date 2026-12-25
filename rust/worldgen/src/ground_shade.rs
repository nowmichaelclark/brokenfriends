//! A simple copy of the ground that only throws shadows.
//!
//! The shadow map of the renderer drew the whole ground a second time: about
//! half of the time of a view from outside (software GPU, 2026-12-25). The
//! big shadows on the ground and on the rocks come from `sun_map.rs`. So the
//! shadow map needs the ground only for the bear, the plants, the obstacles
//! and the caves, and a copy with cells of 4 m is good enough.
//!
//! The copy lies a little under the real ground, also between its samples. So
//! it never throws a shadow on the slope that it copies. At a cave mouth the
//! cells are 1 m wide, and the opening is open.

use crate::heightmap::HeightMap;
use rayon::prelude::*;

/// The size of a cell, in samples.
const CELL: usize = 4;
/// The size of a piece, in samples. The renderer leaves out the pieces that
/// throw no shadow into the view.
const PIECE: usize = 128;
/// The copy is at least this far under the ground, in metres.
const UNDER_M: f32 = 0.2;
/// The ground is cut where the edge value is under this
/// (`terrain_light.gdshader`).
const CUT: u8 = 128;

/// One piece of the copy (world space).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShadePiece {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<i32>,
}

/// Makes the copy. `edge` has the edge value of the cave mouths for each
/// sample.
pub fn ground_shade(heights: &HeightMap, edge: Option<&[u8]>) -> Vec<ShadePiece> {
    let n = heights.size;
    // The last sample of a line has no cell after it.
    let last = n - 1;
    let pieces = last.div_ceil(PIECE);
    let at = |x: usize, z: usize| heights.data[z.min(last) * n + x.min(last)];
    let cut = |x: usize, z: usize| edge.is_some_and(|e| e[z.min(last) * n + x.min(last)] < CUT);
    let low = lowered(heights);
    let nodes = last.div_ceil(CELL) + 1;
    let half = n as f32 * 0.5;
    let world = |x: usize, y: f32, z: usize| {
        [
            (x.min(last) as f32 - half) * heights.spacing,
            y,
            (z.min(last) as f32 - half) * heights.spacing,
        ]
    };
    (0..pieces * pieces)
        .into_par_iter()
        .map(|p| {
            let (px, pz) = (p % pieces * PIECE, p / pieces * PIECE);
            let mut out = ShadePiece::default();
            let side = PIECE / CELL;
            for j in 0..=side {
                for i in 0..=side {
                    let (x, z) = (px + i * CELL, pz + j * CELL);
                    let (a, b) = ((x / CELL).min(nodes - 1), (z / CELL).min(nodes - 1));
                    out.positions.push(world(x, low[b * nodes + a], z));
                }
            }
            for j in 0..side {
                for i in 0..side {
                    let (x, z) = (px + i * CELL, pz + j * CELL);
                    if x >= last || z >= last {
                        continue;
                    }
                    let open = (0..=CELL).any(|b| (0..=CELL).any(|a| cut(x + a, z + b)));
                    if !open {
                        let k = (j * (side + 1) + i) as i32;
                        let down = k + side as i32 + 1;
                        out.indices.extend([k, k + 1, down, k + 1, down + 1, down]);
                        continue;
                    }
                    // The fine cells round an opening.
                    for (a, b) in (0..CELL * CELL).map(|q| (x + q % CELL, z + q / CELL)) {
                        let c = [(a, b), (a + 1, b), (a, b + 1), (a + 1, b + 1)];
                        if c.iter().any(|&(x, z)| cut(x, z)) {
                            continue;
                        }
                        let k = out.positions.len() as i32;
                        out.positions
                            .extend(c.iter().map(|&(x, z)| world(x, at(x, z) - UNDER_M, z)));
                        out.indices.extend([k, k + 1, k + 2, k + 1, k + 3, k + 2]);
                    }
                }
            }
            out
        })
        .collect()
}

/// The height of each corner of the cells: the ground there, less the most
/// that the flat cells round it are over the ground.
fn lowered(heights: &HeightMap) -> Vec<f32> {
    let (n, last) = (heights.size, heights.size - 1);
    let nodes = last.div_ceil(CELL) + 1;
    let at = |x: usize, z: usize| heights.data[z.min(last) * n + x.min(last)];
    let over: Vec<f32> = (0..(nodes - 1) * (nodes - 1))
        .into_par_iter()
        .map(|c| {
            let (x, z) = (c % (nodes - 1) * CELL, c / (nodes - 1) * CELL);
            let corner = [
                at(x, z),
                at(x + CELL, z),
                at(x, z + CELL),
                at(x + CELL, z + CELL),
            ];
            let mut most = 0.0f32;
            for b in 0..=CELL {
                for a in 0..=CELL {
                    let (u, v) = (a as f32 / CELL as f32, b as f32 / CELL as f32);
                    // The two triangles of the cell.
                    let y = if u + v <= 1.0 {
                        corner[0] + (corner[1] - corner[0]) * u + (corner[2] - corner[0]) * v
                    } else {
                        corner[3]
                            + (corner[2] - corner[3]) * (1.0 - u)
                            + (corner[1] - corner[3]) * (1.0 - v)
                    };
                    most = most.max(y - at(x + a, z + b));
                }
            }
            most
        })
        .collect();
    (0..nodes * nodes)
        .into_par_iter()
        .map(|k| {
            let (i, j) = (k % nodes, k / nodes);
            let mut most = 0.0f32;
            for b in j.saturating_sub(1)..=j.min(nodes - 2) {
                for a in i.saturating_sub(1)..=i.min(nodes - 2) {
                    most = most.max(over[b * (nodes - 1) + a]);
                }
            }
            at(i * CELL, j * CELL) - most - UNDER_M
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hills() -> HeightMap {
        let n = 257usize;
        let data = (0..n * n)
            .map(|i| {
                let (x, z) = ((i % n) as f32, (i / n) as f32);
                crate::noise::gradient_noise(x / 23.0, z / 23.0, 5).value * 18.0
                    + if x > 130.0 { 9.0 } else { 0.0 }
            })
            .collect();
        HeightMap {
            size: n,
            spacing: 1.0,
            data,
        }
    }

    #[test]
    fn the_copy_is_under_the_ground_and_near_it() {
        let h = hills();
        let pieces = ground_shade(&h, None);
        assert_eq!(pieces.len(), 4);
        let (mut most, mut sum, mut count) = (0.0f32, 0.0f32, 0);
        for p in &pieces {
            for t in p.indices.chunks_exact(3) {
                let v = [0, 1, 2].map(|k| p.positions[t[k] as usize]);
                for (a, b) in [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5), (0.25, 0.25), (0.5, 0.5)] {
                    let q: [f32; 3] = std::array::from_fn(|k| {
                        v[0][k] + (v[1][k] - v[0][k]) * a + (v[2][k] - v[0][k]) * b
                    });
                    let under = h.sample_world(q[0], q[2]) - q[1];
                    assert!(under > 0.0, "over the ground at {q:?} by {}", -under);
                    most = most.max(under);
                    sum += under;
                    count += 1;
                }
            }
        }
        assert!(
            sum / (count as f32) < 1.0 && most < 14.0,
            "{most} {sum} {count}"
        );
    }

    #[test]
    fn an_opening_stays_open() {
        let h = hills();
        let n = h.size;
        let mut edge = vec![255u8; n * n];
        for z in 40..50 {
            for x in 60..75 {
                edge[z * n + x] = 0;
            }
        }
        let half = n as f32 * 0.5;
        let pieces = ground_shade(&h, Some(&edge));
        let mut near = 0;
        for p in &pieces {
            for t in p.indices.chunks_exact(3) {
                let c = [0, 2].map(|k| {
                    t.iter().map(|i| p.positions[*i as usize][k]).sum::<f32>() / 3.0 + half
                });
                let inside = (60.0..74.0).contains(&c[0]) && (40.0..49.0).contains(&c[1]);
                assert!(!inside, "a triangle in the opening at {c:?}");
                near += u32::from((57.0..60.0).contains(&c[0]) && (40.0..49.0).contains(&c[1]));
            }
        }
        assert!(near >= 18, "no cover beside the opening: {near}");
    }
}

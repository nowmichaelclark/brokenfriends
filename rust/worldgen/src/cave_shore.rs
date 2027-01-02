//! The surface of a pool or a stream in a cave, cut by the rock itself.
//!
//! The water mesh was made of whole cells of 1 m, so its edge was a saw
//! or a straight line. Here the edge is a contour of the cave field: at
//! each point of a fine grid the field gives the distance to the rock at
//! the height of the water, and marching squares cut the surface where
//! that distance is `INTO_ROCK_M` inside the rock. The rock mesh then
//! hides the last strip, so the water meets the wall and the bank with no
//! gap. Each vertex knows the distance to the rock, so the shader fades
//! the shore, and the depth, so the colour gets darker with it.
//!
//! Where the water would stand in open air (the edge of a drop beside a
//! stream, the end of a stream on a flat floor) the surface sinks and
//! fades out in one cell. The audit rule `cave_water_edge` finds a
//! surface that stops in the air and still shows.

use crate::cave_water::{CaveBody, CaveWaterKind, WaterCell};
use crate::caves::Caves;
use crate::heightmap::HeightMap;
use std::collections::HashMap;

/// The surface goes this far into the rock. The rock mesh is made of
/// voxels of 1 m, so it can be this far from the field.
const INTO_ROCK_M: f32 = 0.35;
/// A grid point takes its level from the wet cells within this many cells.
const REACH_CELLS: f32 = 2.2;
/// The grid has this many squares for each side of a water cell. With 1, a
/// sharp bend of the shore was up to 0.4 m off the rock.
const SUB: i32 = 2;
/// The rough floors of a planet need smaller squares: their shore has corners.
const SUB_ROUGH: i32 = 4;
/// The shore distance is not measured past this.
const SHORE_MAX_M: f32 = 5.0;
/// Farther than this from the rock, a still surface has one large square
/// for each `BLOCK_CELLS`² cells. The surface is flat, so the points of
/// the small squares beside it make no gap.
const OPEN_WATER_M: f32 = 0.9;
const BLOCK_CELLS: i32 = 2;
/// The same on a planet, whose lakes are large: the side of a large square,
/// in water cells, and the distance from the rock where it starts.
const BLOCKS_ROUGH: [(f32, f32); 4] = [
    (4.0, 2.0),
    (2.0, OPEN_WATER_M),
    (1.0, OPEN_WATER_M),
    (0.5, OPEN_WATER_M),
];
/// The shore distance at a point in open air with no water under it.
const OPEN_EDGE_M: f32 = -0.3;
/// Where the water ends in open air, it fades: this part of the air around
/// is wet where it starts to show, and where it has its full look. A pool
/// goes a little under the stream that leaves it, so no dry strip shows.
const OPEN_WET_STREAM: (f32, f32) = (0.1, 0.5);
/// The level of a river ends at its lip: the sheet of its fall starts before it.
/// (At both sides of the fall, a thin wing of water stood in the air.)
const OPEN_WET_RIVER: (f32, f32) = (0.46, 0.7);
const OPEN_WET_POOL: (f32, f32) = (0.04, 0.4);
/// The place around, in water cells.
const OPEN_REACH: i32 = 2;
/// The kind of a grid point: past the grid, in rock, or in air with no water
/// or with water.
const PAST: u8 = 0;
const ROCK: u8 = 1;
const DRY: u8 = 2;
const WET: u8 = 3;
/// The shore distance for each part of wet air past the start, in metres.
const OPEN_SCALE_M: f32 = 5.0;

/// One vertex of the surface.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceVertex {
    pub pos: [f32; 3],
    /// The distance to the nearest rock (positive in the water, negative
    /// in the rock or past an open edge). The water shows above 0.
    pub shore_m: f32,
    /// The water depth (0 or more).
    pub depth_m: f32,
    pub flow: [f32; 2],
    pub foam: f32,
    pub sky: f32,
    /// The point is in open cave air (not in rock).
    pub in_air: bool,
    /// The place is this much past an open end of the water (1: far from
    /// each end, or at a real shore; 0: the end). The opacity goes with it.
    pub full: f32,
}

impl SurfaceVertex {
    fn mix(a: &Self, b: &Self, t: f32) -> Self {
        let l = |x: f32, y: f32| x + (y - x) * t;
        Self {
            pos: [0, 1, 2].map(|k| l(a.pos[k], b.pos[k])),
            shore_m: l(a.shore_m, b.shore_m),
            depth_m: l(a.depth_m, b.depth_m),
            flow: [l(a.flow[0], b.flow[0]), l(a.flow[1], b.flow[1])],
            foam: l(a.foam, b.foam),
            sky: l(a.sky, b.sky),
            in_air: false,
            full: l(a.full, b.full),
        }
    }
}

/// The surface of one body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub vertices: Vec<SurfaceVertex>,
    pub indices: Vec<u32>,
}

/// A vertex of the output: a grid point, or the place on the grid edge
/// from this point toward +x (1) or +z (2) where the contour in the rock
/// crosses, or toward +x (3) or +z (4) where the water line crosses.
type Key = (i32, i32, u8);

/// Makes the surface of a body. `cell` is the side of a water cell.
pub fn surface(body: &CaveBody, caves: &Caves, ground: &HeightMap, cell: f32) -> Surface {
    let cells: HashMap<(i32, i32), WaterCell> = body.cells.iter().copied().collect();
    let sub = if caves.grain.is_some() {
        SUB_ROUGH
    } else {
        SUB
    };
    let step = cell / sub as f32;
    // The grid points near the wet cells, in a fixed order.
    let ring = (REACH_CELLS * sub as f32).ceil() as i32;
    let mut points: Vec<(i32, i32)> = Vec::new();
    for (c, w) in &body.cells {
        if !w.wet {
            continue;
        }
        for dz in -ring..=ring {
            for dx in -ring..=ring {
                points.push((c.0 * sub + dx, c.1 * sub + dz));
            }
        }
    }
    points.sort_unstable();
    points.dedup();
    // The wet cells around each point, and the field there.
    let mut nodes: HashMap<(i32, i32), (SurfaceVertex, f32)> = HashMap::new();
    for &q in &points {
        if let Some(n) = node(q, sub, step, body, &cells, caves, ground) {
            nodes.insert(q, n);
        }
    }
    // A point at the end of the grid in open air has no water past it: the
    // surface fades there, or it ends as a plate.
    let ends: Vec<(i32, i32)> = nodes
        .iter()
        .filter(|(q, n)| {
            n.0.in_air
                && (-1..=1).any(|dz| (-1..=1).any(|dx| !nodes.contains_key(&(q.0 + dx, q.1 + dz))))
        })
        .map(|(q, _)| *q)
        .collect();
    for q in ends {
        if let Some(n) = nodes.get_mut(&q).filter(|n| n.0.shore_m > OPEN_EDGE_M) {
            n.0.shore_m = OPEN_EDGE_M;
            n.0.pos[1] -= 0.25;
        }
    }
    if body.gour.is_none() {
        let wet = if body.kind == CaveWaterKind::Pool {
            OPEN_WET_POOL
        } else if body.note == crate::cave_water::RIVER {
            OPEN_WET_RIVER
        } else {
            OPEN_WET_STREAM
        };
        fade_open_ends(&mut nodes, &cells, sub, wet);
    }
    let mut out = Surface::default();
    let mut ids: HashMap<Key, u32> = HashMap::new();
    let blocks: Vec<(i32, f32)> = if caves.grain.is_some() {
        let side = |c: f32| (c * sub as f32) as i32;
        BLOCKS_ROUGH.map(|(c, far)| (side(c), far)).to_vec()
    } else {
        vec![(BLOCK_CELLS * sub, OPEN_WATER_M)]
    };
    let mut large: HashMap<(i32, i32, i32), bool> = HashMap::new();
    for &q in &points {
        if body.kind == CaveWaterKind::Pool {
            // The largest square here that is all in the open.
            let found = blocks.iter().find_map(|&(block, far)| {
                let b = (q.0.div_euclid(block), q.1.div_euclid(block));
                let first = (b.0 * block, b.1 * block);
                let open = *large.entry((block, b.0, b.1)).or_insert_with(|| {
                    (0..=block).all(|dz| {
                        (0..=block).all(|dx| {
                            nodes
                                .get(&(first.0 + dx, first.1 + dz))
                                .is_some_and(|n| n.0.shore_m > far)
                        })
                    })
                });
                open.then_some((block, first))
            });
            if let Some((block, first)) = found {
                if q == first {
                    let at = [(0, 0), (block, 0), (block, block), (0, block)];
                    let v = at.map(|(dx, dz)| {
                        let c = (q.0 + dx, q.1 + dz);
                        *ids.entry((c.0, c.1, 0)).or_insert_with(|| {
                            out.vertices.push(nodes[&c].0);
                            out.vertices.len() as u32 - 1
                        })
                    });
                    out.indices
                        .extend_from_slice(&[v[0], v[2], v[1], v[0], v[3], v[2]]);
                }
                continue;
            }
        }
        let corner = [q, (q.0 + 1, q.1), (q.0 + 1, q.1 + 1), (q.0, q.1 + 1)];
        let Some(n) = corner
            .iter()
            .map(|c| nodes.get(c))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        if n.iter().all(|v| v.1 >= INTO_ROCK_M) {
            continue;
        }
        // The square, cut by the contour in the rock, with a vertex where
        // the water line crosses its sides.
        let mut poly: Vec<u32> = Vec::with_capacity(8);
        let mut line: Vec<usize> = Vec::with_capacity(4);
        for k in 0..4 {
            let m = (k + 1) % 4;
            if n[k].1 < INTO_ROCK_M {
                let id = *ids.entry((corner[k].0, corner[k].1, 0)).or_insert_with(|| {
                    out.vertices.push(n[k].0);
                    out.vertices.len() as u32 - 1
                });
                poly.push(id);
            }
            // The two squares at an edge read it in opposite order: the key
            // and the mix go from the lower corner.
            let turned = corner[k] > corner[m];
            let (lo, hi, a, b) = if turned {
                (corner[m], corner[k], n[m], n[k])
            } else {
                (corner[k], corner[m], n[k], n[m])
            };
            let side = if hi.0 != lo.0 { 1 } else { 2 };
            let mut cuts = edge_cuts(a, b, body, caves, ground);
            if turned {
                cuts.reverse();
            }
            for (t, water_line) in cuts.into_iter().flatten() {
                let key = (lo.0, lo.1, if water_line { side + 2 } else { side });
                let id = *ids.entry(key).or_insert_with(|| {
                    let mut v = SurfaceVertex::mix(&a.0, &b.0, t);
                    v.shore_m = if water_line { 0.0 } else { -INTO_ROCK_M };
                    // The fade at an open end is not a shore.
                    v.in_air = a.0.in_air && b.0.in_air;
                    out.vertices.push(v);
                    out.vertices.len() as u32 - 1
                });
                if water_line {
                    line.push(poly.len());
                }
                poly.push(id);
            }
        }
        let mut fan = |p: &[u32]| {
            for k in 1..p.len().saturating_sub(1) {
                out.indices.extend_from_slice(&[p[0], p[k + 1], p[k]]);
            }
        };
        if let [i, j] = line[..] {
            // The water on one side of the line, the band in the rock on
            // the other. All points are on the sides of the square, so both
            // parts are convex.
            let rest: Vec<u32> = poly[j..].iter().chain(&poly[..=i]).copied().collect();
            let ends = [poly[i], poly[j]].map(|k| out.vertices[k as usize]);
            if let Some(v) = bend(&ends, caves, step).filter(|_| caves.grain.is_some()) {
                // The rock has a corner in this square: the line bends there.
                let m = out.vertices.len() as u32;
                out.vertices.push(v);
                for p in [&poly[i..=j], &rest[..]] {
                    for w in p.windows(2) {
                        out.indices.extend_from_slice(&[m, w[1], w[0]]);
                    }
                }
            } else {
                fan(&poly[i..=j]);
                fan(&rest);
            }
        } else if line.len() == 4 && caves.grain.is_some() {
            // Rock at two corners that are not neighbours: the middle tells if
            // the water goes through between them.
            let mut v = SurfaceVertex::mix(
                &SurfaceVertex::mix(&n[0].0, &n[2].0, 0.5),
                &SurfaceVertex::mix(&n[1].0, &n[3].0, 0.5),
                0.5,
            );
            // Not farther from the shore than the corners say: at an open end
            // they fade out.
            let most = n.iter().map(|c| c.0.shore_m).fold(f32::MIN, f32::max);
            v.shore_m = (-caves.cave_value(v.pos)).min(most);
            // Outside the wet cells there is no water for the bear: a thin film
            // only. (The line itself is in the points of the edges.)
            let own = [v.pos[0], v.pos[2]].map(|p| (p / cell).round() as i32);
            if !cells.get(&(own[0], own[1])).is_some_and(|w| w.wet) {
                v.shore_m = v.shore_m.min(FILM_M);
            }
            v.in_air = v.shore_m > 0.0;
            let m = out.vertices.len() as u32;
            out.vertices.push(v);
            for k in 0..poly.len() {
                let next = poly[(k + 1) % poly.len()];
                out.indices.extend_from_slice(&[m, next, poly[k]]);
            }
        } else {
            fan(&poly);
        }
    }
    out
}

/// The true place of the middle of a piece of the water line, if the straight
/// piece is far off it.
fn bend(ends: &[SurfaceVertex; 2], caves: &Caves, step: f32) -> Option<SurfaceVertex> {
    /// A straight piece this near to the rock is good, in metres.
    const NEAR_M: f32 = 0.1;
    let [a, b] = ends;
    let mut v = SurfaceVertex::mix(a, b, 0.5);
    v.shore_m = 0.0;
    let d = [b.pos[0] - a.pos[0], b.pos[2] - a.pos[2]];
    let l = d[0].hypot(d[1]);
    let first = caves.cave_value(v.pos);
    if first.abs() < NEAR_M || l < 1e-3 || a.in_air || b.in_air {
        return None;
    }
    let across = [-d[1] / l, d[0] / l];
    let at = |t: f32| [v.pos[0] + across[0] * t, v.pos[1], v.pos[2] + across[1] * t];
    // It stays in the square: from its middle, half a side and no more.
    let mid = [v.pos[0], v.pos[2]].map(|p| (p / step).floor() * step + 0.5 * step);
    let room = |k: usize, w: f32| {
        let p = [v.pos[0], v.pos[2]][k];
        let left = 0.48 * step - (p - mid[k]) * w.signum();
        left.max(0.0) / w.abs().max(1e-3)
    };
    let most = [1.0f32, -1.0].map(|t| t * room(0, across[0] * t).min(room(1, across[1] * t)));
    let Some(end) = most
        .into_iter()
        .find(|t| (caves.cave_value(at(*t)) < 0.0) != (first < 0.0))
    else {
        // No rock in the square and the point is in the air: the water has an
        // open end beside the rock here, and not a shore.
        v.in_air = first < 0.0;
        if v.in_air {
            return Some(v);
        }
        // The air is past the side of the square: the line goes as far that way
        // as it can.
        let off = most.map(|t| caves.cave_value(at(t)));
        let k = usize::from(off[1] < off[0]);
        v.pos = at(most[k]);
        return (off[k] < first).then_some(v);
    };
    let (mut near, mut far) = (0.0, end);
    for _ in 0..6 {
        let t = 0.5 * (near + far);
        if (caves.cave_value(at(t)) < 0.0) == (first < 0.0) {
            near = t;
        } else {
            far = t;
        }
    }
    v.pos = at(0.5 * (near + far));
    Some(v)
}

/// Fades the water where it ends in open air (it meets another water, or a
/// floor with no bank). The end goes by the part of the air around that is
/// wet, not by single cells: it was a stair with steps of 1 m.
fn fade_open_ends(
    nodes: &mut HashMap<(i32, i32), (SurfaceVertex, f32)>,
    cells: &HashMap<(i32, i32), WaterCell>,
    sub: i32,
    (start, full): (f32, f32),
) {
    let wet = |q: (i32, i32)| {
        let c = |v: i32| (v as f32 / sub as f32).round() as i32;
        cells.get(&(c(q.0), c(q.1))).is_some_and(|w| w.wet)
    };
    // The kind of each point, in a flat grid with a rim of `OPEN_REACH`.
    let r = OPEN_REACH * sub;
    let (mut lo, mut hi) = ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
    for q in nodes.keys() {
        lo = (lo.0.min(q.0 - 2 * r), lo.1.min(q.1 - 2 * r));
        hi = (hi.0.max(q.0 + 2 * r), hi.1.max(q.1 + 2 * r));
    }
    if nodes.is_empty() {
        return;
    }
    let wide = (hi.0 - lo.0 + 1) as usize;
    let at = |q: (i32, i32)| (q.1 - lo.1) as usize * wide + (q.0 - lo.0) as usize;
    let mut kinds = vec![PAST; wide * (hi.1 - lo.1 + 1) as usize];
    for (q, n) in nodes.iter() {
        kinds[at(*q)] = match (n.0.in_air, wet(*q)) {
            (false, _) => ROCK,
            (true, true) => WET,
            (true, false) => DRY,
        };
    }
    let around: Vec<(isize, f32)> = (-r..=r)
        .flat_map(|dz| (-r..=r).map(move |dx| (dx, dz)))
        .filter_map(|(dx, dz)| {
            let k = 1.0 - (dx * dx + dz * dz) as f32 / ((r + 1) * (r + 1)) as f32;
            (k > 0.0).then_some((dz as isize * wide as isize + dx as isize, k * k))
        })
        .collect();
    let all: f32 = around.iter().map(|a| a.1).sum();
    let mut ends: Vec<((i32, i32), f32)> = Vec::new();
    for q in nodes.keys() {
        let here = at(*q);
        if kinds[here] == ROCK {
            continue;
        }
        let (mut dry, mut rock) = (0.0f32, 0.0f32);
        for (step, k) in &around {
            // Past the grid is dry air.
            match kinds[(here as isize + step) as usize] {
                ROCK => rock += k,
                WET => {}
                _ => dry += k,
            }
        }
        if dry > 0.0 {
            ends.push((*q, 1.0 - dry / (all - rock).max(1e-6)));
        }
    }
    for (q, part) in ends {
        if let Some((v, _)) = nodes.get_mut(&q) {
            let end = (part - start) * OPEN_SCALE_M;
            v.shore_m = v.shore_m.min(end.max(OPEN_EDGE_M));
            let t = ((part - start) / (full - start)).clamp(0.0, 1.0);
            v.full = t * t * (3.0 - 2.0 * t);
        }
    }
}

/// The water that can show outside the wet cells, in metres from its shore.
const FILM_M: f32 = 0.2;

/// The cave value for the water of a body (negative where water can be).
fn water_field(body: &CaveBody, caves: &Caves, ground: &HeightMap, p: [f32; 3]) -> f32 {
    let s = if p[1] >= ground.sample_world(p[0], p[2]) {
        1.0
    } else {
        caves.cave_value(p)
    };
    // On rimstone the water stops at the crest of its own dam: the next
    // pool is lower, and the air over it is no water.
    body.gour
        .as_ref()
        .map_or(s, |(g, i)| s.max(-g.shore(*i, p[0], p[2])))
}

/// The places (0 to 1) on a grid edge from `a` to `b` where the water line
/// (`true`) and the contour in the rock (`false`) cross it, in order. The
/// water line comes from the field, not from a straight mix of the two
/// ends: on squares of 1 m the mix gave the shore scallops.
fn edge_cuts(
    a: &(SurfaceVertex, f32),
    b: &(SurfaceVertex, f32),
    body: &CaveBody,
    caves: &Caves,
    ground: &HeightMap,
) -> [Option<(f32, bool)>; 2] {
    let straight = |a: f32, b: f32, v: f32| ((v - a) / (b - a)).clamp(0.0, 1.0);
    let cut = (a.1 < INTO_ROCK_M) != (b.1 < INTO_ROCK_M);
    if (a.0.shore_m > 0.0) == (b.0.shore_m > 0.0) {
        let t = cut.then(|| (straight(a.1, b.1, INTO_ROCK_M), false));
        return [t, None];
    }
    if (a.1 < 0.0) == (b.1 < 0.0) {
        // Both ends are in air: one is at an open end, where the water fades.
        return [Some((straight(a.0.shore_m, b.0.shore_m, 0.0), true)), None];
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..5 {
        let t = (lo + hi) * 0.5;
        let p = [0, 1, 2].map(|k| a.0.pos[k] + (b.0.pos[k] - a.0.pos[k]) * t);
        if (water_field(body, caves, ground, p) < 0.0) == (a.1 < 0.0) {
            lo = t;
        } else {
            hi = t;
        }
    }
    let line = ((lo + hi) * 0.5).clamp(0.02, 0.98);
    let rock = cut.then(|| {
        if a.1 < 0.0 {
            line + (1.0 - line) * INTO_ROCK_M / b.1
        } else {
            line * (1.0 - INTO_ROCK_M / a.1)
        }
    });
    match rock {
        Some(t) if a.1 < 0.0 => [Some((line, true)), Some((t, false))],
        Some(t) => [Some((t, false)), Some((line, true))],
        None => [Some((line, true)), None],
    }
}

/// One grid point: the vertex there and the cave value at the height of
/// the water (negative in air). `None` if no wet cell is near.
fn node(
    q: (i32, i32),
    sub: i32,
    step: f32,
    body: &CaveBody,
    cells: &HashMap<(i32, i32), WaterCell>,
    caves: &Caves,
    ground: &HeightMap,
) -> Option<(SurfaceVertex, f32)> {
    let (fx, fz) = (q.0 as f32 / sub as f32, q.1 as f32 / sub as f32);
    let (cx, cz) = (fx.round() as i32, fz.round() as i32);
    let r = REACH_CELLS.ceil() as i32;
    let mut sum = [0.0f32; 7];
    let mut depth = [0.0f32; 2];
    for dz in -r..=r {
        for dx in -r..=r {
            let c = (cx + dx, cz + dz);
            let Some(w) = cells.get(&c) else { continue };
            let d = (c.0 as f32 - fx).hypot(c.1 as f32 - fz);
            // A wide kernel for the level, a narrow one for the depth.
            let k = (1.0 - d / REACH_CELLS).max(0.0);
            if w.wet && k > 0.0 {
                let k = k * k;
                sum[0] += k;
                sum[1] += k * w.level;
                sum[2] += k * w.flow[0];
                sum[3] += k * w.flow[1];
                sum[4] += k * w.foam;
                sum[5] += k * w.sky;
            }
            let k = (1.0 - d / 1.45).max(0.0);
            if k > 0.0 && w.floor.is_finite() {
                depth[0] += k;
                depth[1] += k * (w.level - w.floor).max(0.0);
            }
        }
    }
    if sum[0] <= 1e-6 {
        return None;
    }
    let level = if body.kind == CaveWaterKind::Pool {
        body.level
    } else {
        sum[1] / sum[0]
    };
    let (x, z) = (q.0 as f32 * step, q.1 as f32 * step);
    let mut v = SurfaceVertex {
        pos: [x, level, z],
        shore_m: 0.0,
        depth_m: if depth[0] > 0.0 {
            depth[1] / depth[0]
        } else {
            0.0
        },
        flow: [sum[2] / sum[0], sum[3] / sum[0]],
        foam: sum[4] / sum[0],
        sky: sum[5] / sum[0],
        in_air: false,
        full: 1.0,
    };
    let s = water_field(body, caves, ground, [x, level, z]);
    v.shore_m = (-s).clamp(-SHORE_MAX_M, SHORE_MAX_M);
    v.in_air = s < 0.0;
    // Air here, and the floor falls away, or no water is near: the
    // surface sinks and fades. A bank beside the water stays.
    let near_wet =
        (-1..=1).any(|dz| (-1..=1).any(|dx| cells.get(&(cx + dx, cz + dz)).is_some_and(|w| w.wet)));
    let drop = cells
        .get(&(cx, cz))
        .is_some_and(|w| !w.wet && w.floor < level - 0.4);
    if body.gour.is_none() && s < 0.0 && (drop || !near_wet) {
        v.shore_m = OPEN_EDGE_M;
        v.pos[1] -= 0.25;
    }
    Some((v, s))
}

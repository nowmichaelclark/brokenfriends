//! The broken rock on the floor of a cave (2026-12-29).
//!
//! The voxels of a cave are 1 m wide, so its floor was as smooth as dough at the
//! size of the bear. Real floors are covered with breakdown: the roof and the walls
//! fall in pieces, and the pieces have the form of the rock. Beds fall as slabs,
//! granite as blocks, and basalt as short columns. So the stones lie in fields,
//! thicker at the foot of a wall, and a way of clean floor runs between them.
//!
//! Each stone is a few exact faces in the mesh of its chunk, as a crystal is. So it
//! has the light of its place, and the bear can stand on it and climb it.

use crate::cave_mesh::{ChunkInput, ChunkMesh, ALL_ROCK_M};
use crate::caves::grain::{Grain, GrainWorld};
use crate::caves::CaveKind;
use crate::detmath::{sin_cos, smoothstep};
use crate::noise::{gradient_noise, hash01, hash2};

type V = [f32; 3];

/// The half size of a stone, from the smallest to the largest, in metres.
const SIZE_M: (f32, f32) = (0.24, 1.2);
/// How much larger the blocks are where a roof fell in, in metres.
const HEAP_M: f32 = 1.5;
/// The most stones for each square metre, in the middle of a field.
const MOST: f32 = 0.3;
/// The most stones in one chunk.
const CHUNK_MOST: usize = 34;

/// The form of the pieces of a rock: the height for each width, how much longer one
/// side is, and how many corners seen from above.
fn piece(grain: Grain) -> (f32, f32, usize) {
    match grain {
        Grain::Beds | Grain::Slabs => (0.36, 1.35, 4),
        Grain::Blocks => (0.78, 1.15, 4),
        Grain::Columns => (0.62, 1.0, 6),
        Grain::Flutes => (0.6, 1.5, 5),
        _ => (0.62, 1.2, 5),
    }
}

/// Adds the stones that lie on the floor of the chunk.
pub(crate) fn add(input: &ChunkInput, out: &mut ChunkMesh) {
    let Some(world) = input.caves.grain.as_ref() else {
        return;
    };
    let seed = input.caves.seed ^ 0xB10C;
    let walls = out.indices.len();
    let mut count = 0;
    for t in (0..walls).step_by(3) {
        let ids = [0, 1, 2].map(|k| out.indices[t + k] as usize);
        let p = ids.map(|i| out.positions[i]);
        let mid: V = [0, 1, 2].map(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0);
        let e1 = [0, 1, 2].map(|k| p[1][k] - p[0][k]);
        let e2 = [0, 1, 2].map(|k| p[2][k] - p[0][k]);
        // Clockwise seen from the air: this is the way out of the rock.
        let n = [
            e2[1] * e1[2] - e2[2] * e1[1],
            e2[2] * e1[0] - e2[0] * e1[2],
            e2[0] * e1[1] - e2[1] * e1[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let area = 0.5 * l;
        // The ground at a mouth has a few pieces that broke off its edge.
        let deep = ids
            .iter()
            .map(|&i| out.grounds[i][3])
            .fold(f32::MAX, f32::min);
        let edge = deep < 0.9;
        if area < 0.02 || n[1] < 0.8 * l {
            continue;
        }
        let at = |k: u32| {
            let (x, z) = (
                (mid[0] * 16.0).round() as i32,
                (mid[2] * 16.0).round() as i32,
            );
            hash01(x, z, hash2((mid[1] * 4.0).round() as i32, k as i32, seed))
        };
        // Fields of stones with clean floor between them.
        let own = seed ^ (mid[1] / 9.0).floor() as i32 as u32;
        let field = gradient_noise(mid[0] / 12.0, mid[2] / 12.0, own).value;
        let most = 0.05 + 0.95 * smoothstep(0.02, 0.38, field);
        if at(1) > MOST * area * (most + 0.35) {
            continue;
        }
        let up = |m: f32| -input.caves.wall_value([mid[0], mid[1] + m, mid[2]]);
        // The rock beside: at the foot of a wall lies more.
        let free = up(1.0);
        let foot = 1.0 - smoothstep(0.9, 2.6, free);
        let share = if edge { 0.3 } else { most.max(0.55 * foot) };
        if at(1) > MOST * area * share {
            continue;
        }
        let u = at(2);
        // In a high hall the roof came down in places: a hill of blocks that are
        // as large as a car, for the bear to climb.
        let heap = gradient_noise(mid[0] / 23.0, mid[2] / 23.0, own ^ 0x4EA9).value;
        let heap = smoothstep(0.1, 0.34, heap) * smoothstep(2.6, 5.0, up(5.0));
        let largest = if edge { 0.6 } else { SIZE_M.1 + HEAP_M * heap };
        let size = SIZE_M.0 + (largest - SIZE_M.0) * u * u;
        // It does not block a way, and does not stand in a wall.
        if up(size.max(0.3)) < 0.8 * size || (size > 0.45 && free < size + 0.75) {
            continue;
        }
        if input.caves.kind_at(mid) == Some(CaveKind::LavaTube) && size > 0.5 {
            continue;
        }
        let rock = world.geology.rock_at(mid[0], mid[2]);
        let form = piece(GrainWorld::of(rock));
        let normal = n.map(|v| v / l);
        stone(out, ids[0], mid, normal, size, form, &at);
        count += 1;
        // A large piece broke as it hit the floor: its chips lie round it.
        let chips = if size > 0.4 { (at(90) * 3.6) as u32 } else { 0 };
        for k in 0..chips {
            let r = |q: u32| at(q + 100 + 200 * k);
            let (s, c) = sin_cos(r(90) * std::f32::consts::TAU);
            let far = size * (1.3 + 1.1 * r(91));
            let (x, z) = (c * far, s * far);
            // On the plane of this floor: a chip is near, so it is true enough.
            let y = -(x * normal[0] + z * normal[2]) / normal[1];
            let p = [mid[0] + x, mid[1] + y, mid[2] + z];
            let here = -input.caves.wall_value(p);
            let small = size * (0.16 + 0.24 * r(92));
            if here.abs() < 0.5 * small + 0.05 {
                stone(out, ids[0], p, normal, small, form, &r);
            }
        }
        if count >= CHUNK_MOST {
            break;
        }
    }
}

/// Adds the faces of one stone. It has the colour and the light of the vertex
/// `like` of the floor under it.
fn stone(
    out: &mut ChunkMesh,
    like: usize,
    at: V,
    floor: V,
    size: f32,
    (flat, long, corners): (f32, f32, usize),
    r: &impl Fn(u32) -> f32,
) {
    let (sn, cs) = sin_cos(r(3) * std::f32::consts::TAU);
    let high = size * flat * (0.75 + 0.5 * r(4));
    // It lies on the floor, a little turned over.
    let lean = [
        -floor[0] / floor[1] + 0.5 * (r(5) - 0.5),
        -floor[2] / floor[1] + 0.5 * (r(6) - 0.5),
    ];
    let place = |x: f32, y: f32, z: f32| -> V {
        let (px, pz) = (x * long * cs - z * sn, x * long * sn + z * cs);
        // Its lowest part is in the floor.
        let y = y * high + px * lean[0] + pz * lean[1] + 0.45 * high;
        [at[0] + px, at[1] + y, at[2] + pz]
    };
    let ring = |k: usize, top: bool| -> V {
        let q = 10 + k as u32 * 3 + 40 * u32::from(top);
        let turn = (k as f32 + 0.5 + 0.5 * (r(q) - 0.5)) / corners as f32;
        let (s, c) = sin_cos(turn * std::f32::consts::TAU);
        // A corner at 45 degrees stands farther out: four of them make a block.
        let far = size * if corners == 4 { 1.25 } else { 1.05 };
        let far = far * (0.8 + 0.3 * r(q + 1)) * if top { 0.86 } else { 1.0 };
        let y = if top { 0.82 + 0.28 * r(q + 2) } else { -1.0 };
        place(c * far, y, s * far)
    };
    let low: Vec<V> = (0..corners).map(|k| ring(k, false)).collect();
    let top: Vec<V> = (0..corners).map(|k| ring(k, true)).collect();
    let (colour, ground, uv, baked) = (
        out.colours[like],
        out.grounds[like],
        out.uvs[like],
        out.baked[like],
    );
    // Dust lies on the floor and less on a stone, so a stone is darker.
    // (Much darker, they were black boxes.)
    let tone = 0.78 + 0.26 * r(7);
    let mut face = |t: [V; 3]| {
        let a = [0, 1, 2].map(|k| t[1][k] - t[0][k]);
        let b = [0, 1, 2].map(|k| t[2][k] - t[0][k]);
        let n = [
            b[1] * a[2] - b[2] * a[1],
            b[2] * a[0] - b[0] * a[2],
            b[0] * a[1] - b[1] * a[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
        let n = n.map(|v| v / l);
        for p in t {
            // Dark where it meets the floor, as in a corner.
            let up = ((p[1] - at[1]) / (0.7 * high).max(0.05)).clamp(0.0, 1.0);
            // The top has the most light of the hall.
            let k = tone * (0.68 + 0.32 * up) * (0.84 + 0.26 * n[1].max(0.0));
            out.indices.push(out.positions.len() as u32);
            out.positions.push(p);
            out.normals.push(n);
            out.colours
                .push([colour[0] * k, colour[1] * k, colour[2] * k, colour[3]]);
            out.grounds
                .push([ground[0], ground[1], ground[2], ALL_ROCK_M]);
            out.uvs.push([0.0, uv[1]]);
            out.baked.push(baked);
        }
    };
    for k in 0..corners {
        let j = (k + 1) % corners;
        face([low[k], top[j], top[k]]);
        face([low[k], low[j], top[j]]);
    }
    for k in 1..corners - 1 {
        face([top[0], top[k], top[k + 1]]);
    }
    for k in 1..corners - 1 {
        face([low[0], low[k + 1], low[k]]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stone_is_closed_and_its_faces_look_out() {
        for grain in [Grain::Beds, Grain::Blocks, Grain::Columns, Grain::Knobs] {
            for seed in 0..40 {
                let mut out = ChunkMesh {
                    colours: vec![[0.5; 4]],
                    grounds: vec![[0.5; 4]],
                    uvs: vec![[0.0; 2]],
                    baked: vec![[0.0; 4]],
                    ..ChunkMesh::default()
                };
                let r = |k: u32| hash01(k as i32, 7, seed);
                stone(
                    &mut out,
                    0,
                    [0.0; 3],
                    [0.0, 1.0, 0.0],
                    0.8,
                    piece(grain),
                    &r,
                );
                let n = out.positions.len() as f32;
                let mid = [0, 1, 2].map(|k| out.positions.iter().map(|p| p[k]).sum::<f32>() / n);
                for (p, n) in out.positions.iter().zip(&out.normals) {
                    let d: f32 = (0..3).map(|k| (p[k] - mid[k]) * n[k]).sum();
                    assert!(d > 0.0, "{grain:?} {seed}: a face looks in, {d}");
                }
                // Each edge belongs to two faces.
                let mut edges = std::collections::HashMap::new();
                for t in out.positions.chunks_exact(3) {
                    for k in 0..3 {
                        let e = [t[k], t[(k + 1) % 3]].map(|p| p.map(f32::to_bits));
                        *edges.entry(e).or_insert(0) += 1;
                        *edges.entry([e[1], e[0]]).or_insert(0) -= 1;
                    }
                }
                assert!(edges.values().all(|v| *v == 0), "{grain:?}: a hole");
            }
        }
    }
}

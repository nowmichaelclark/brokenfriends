//! The cave rules: the meshes of all chunks that the game builds
//! (`CaveWorld::wall_chunks` and `rim_chunks`) are joined, and each
//! triangle edge is counted. A closed surface has two triangles at each
//! edge. An edge with one triangle is an open edge: it is a hole, or a seam
//! that does not fit, unless it is at the rim of a mouth, where the
//! ground part of the mesh is cut on purpose.

use super::{Acc, Finding, Place, PARAMS};
use crate::cave_mesh::{
    build_chunk, CaveMeshParams, CaveWorld, ChunkInput, ChunkKey, CHUNK_M, FAR,
};
use crate::fingerprint::GameZone;
use rayon::prelude::*;
use std::collections::HashMap;

/// A vertex at 1 mm.
type Q = [i32; 3];

fn quantise(p: [f32; 3]) -> Q {
    p.map(|v| (v * 1000.0).round() as i32)
}

/// What one chunk gives to the audit.
struct ChunkData {
    edges: Vec<(Q, Q)>,
    /// The vertices near the rim (x, z).
    rim_vertices: Vec<[f32; 2]>,
    /// The ground vertices of the rim ring: (x, z, height of the vertex
    /// above the terrain, in metres).
    ring_steps: Vec<[f32; 3]>,
}

pub(super) fn run(
    g: &GameZone,
    facts: &mut Vec<(&'static str, String)>,
) -> Vec<(&'static str, Finding)> {
    let mut open = Acc::new("cave_open_edge");
    let mut double = Acc::new("cave_double_face");
    let mut gap = Acc::new("cave_rim_gap");
    let mut step = Acc::new("cave_rim_step");
    if g.caves.systems.is_empty() {
        facts.push(("caves", "none".into()));
        return vec![
            open.finish(),
            double.finish(),
            gap.finish(),
            step.finish(),
            Acc::new("mouth_outline_jag").finish(),
            Acc::new("mouth_ring_gap").finish(),
        ];
    }
    let ground = g.zone.heights.clone();
    let colours = g.zone.ground_colours();
    let world = CaveWorld::new(g.caves.clone(), ground, colours);
    let params = CaveMeshParams::default();
    let input = ChunkInput {
        caves: &world.caves,
        ground: &world.ground,
        colours: &world.colours,
        rim: &world.rim,
        edge: &world.edge,
        params: &params,
    };
    let mut keys: Vec<ChunkKey> = world
        .wall_chunks
        .iter()
        .chain(&world.rim_chunks)
        .copied()
        .collect();
    keys.sort_unstable();
    keys.dedup();
    let ring = world.rim.ring();
    let data: Vec<ChunkData> = keys
        .par_iter()
        .map(|&key| {
            let m = build_chunk(&input, key);
            let mut edges = Vec::with_capacity(m.indices.len());
            for t in m.indices.chunks_exact(3) {
                let q = [t[0], t[1], t[2]].map(|i| quantise(m.positions[i as usize]));
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    edges.push(if q[a] <= q[b] {
                        (q[a], q[b])
                    } else {
                        (q[b], q[a])
                    });
                }
            }
            let rim_vertices = m
                .positions
                .iter()
                .filter(|p| world.rim.at(p[0], p[2]) <= ring + 1)
                .map(|p| [p[0], p[2]])
                .collect();
            // The ring lies under the terrain edge. A vertex above the
            // terrain shows as a step or a pale patch (S-186).
            let ring_steps = m
                .positions
                .iter()
                .filter(|p| {
                    let d = world.rim.at(p[0], p[2]);
                    (1..=ring).contains(&d) && p[1] > world.ground.sample_world(p[0], p[2]) - 1.0
                })
                .map(|p| [p[0], p[2], p[1] - world.ground.sample_world(p[0], p[2])])
                .collect();
            ChunkData {
                edges,
                rim_vertices,
                ring_steps,
            }
        })
        .collect();

    let mut count: HashMap<(Q, Q), u32> = HashMap::new();
    let mut triangles = 0usize;
    for d in &data {
        triangles += d.edges.len() / 3;
        for &e in &d.edges {
            *count.entry(e).or_insert(0) += 1;
        }
    }
    facts.push((
        "caves",
        format!(
            "{} chunks ({} wall, {} rim), {} triangles",
            keys.len(),
            world.wall_chunks.len(),
            world.rim_chunks.len(),
            triangles
        ),
    ));
    let spacing = world.ground.spacing;
    let (mut open_far, mut open_border) = (0u32, 0u32);
    let mut sorted: Vec<_> = count.iter().collect();
    sorted.sort_unstable();
    for (&(a, b), &n) in sorted {
        let mid = [
            (a[0] + b[0]) as f32 * 0.0005,
            (a[1] + b[1]) as f32 * 0.0005,
            (a[2] + b[2]) as f32 * 0.0005,
        ];
        if n == 1 {
            let d = world.rim.at(mid[0], mid[2]);
            let on_border = [mid[0], mid[1], mid[2]].iter().any(|v| {
                let r = v.rem_euclid(CHUNK_M);
                !(1.5..=CHUNK_M - 1.5).contains(&r)
            });
            // At a mouth the ground part of the mesh ends under the terrain:
            // past the line that cuts it, and past the cells that have no
            // collision there (1.5 m).
            let value = if d == FAR {
                PARAMS.max_distance_m
            } else {
                (1.5 - world.edge.at(mid[0], mid[2])).max(0.0)
            };
            if value > 0.5 {
                open_far += 1;
                open_border += u32::from(on_border);
            }
            open.see(value, || Place {
                x: mid[0],
                z: mid[2],
                note: format!(
                    "open edge at y {:.1}, {d} samples from the hole{}",
                    mid[1],
                    if on_border { ", at a chunk border" } else { "" }
                ),
            });
        } else if n > 2 {
            double.see((n - 2) as f32, || Place {
                x: mid[0],
                z: mid[2],
                note: format!("{n} triangles share an edge at y {:.1}", mid[1]),
            });
        }
    }

    facts.push((
        "open edges away from a rim (at a chunk border)",
        format!("{open_far} ({open_border})"),
    ));

    // Each hole sample of a mouth needs a mesh vertex near it.
    let mut cells: HashMap<(i32, i32), Vec<[f32; 2]>> = HashMap::new();
    for d in &data {
        for v in &d.rim_vertices {
            cells
                .entry((v[0].floor() as i32, v[1].floor() as i32))
                .or_default()
                .push(*v);
        }
    }
    let size = world.ground.size;
    let half = size as f32 * 0.5;
    let mut holes = 0u32;
    for (i, &m) in world.mask.iter().enumerate() {
        if m == 0 {
            continue;
        }
        holes += 1;
        let x = ((i % size) as f32 - half) * spacing;
        let z = ((i / size) as f32 - half) * spacing;
        let (cx, cz) = (x.floor() as i32, z.floor() as i32);
        let mut best = PARAMS.max_distance_m;
        for dz in -4..=4 {
            for dx in -4..=4 {
                if let Some(list) = cells.get(&(cx + dx, cz + dz)) {
                    for v in list {
                        best = best.min(((v[0] - x).powi(2) + (v[1] - z).powi(2)).sqrt());
                    }
                }
            }
        }
        gap.see(best, || Place {
            x,
            z,
            note: "hole sample with no cave mesh near it".into(),
        });
    }
    facts.push(("hole samples", holes.to_string()));
    for d in &data {
        for v in &d.ring_steps {
            step.see(v[2], || Place {
                x: v[0],
                z: v[1],
                note: format!("a ring vertex {:.3} m above the terrain", v[2]),
            });
        }
    }
    let mut found = vec![open.finish(), double.finish(), gap.finish(), step.finish()];
    found.extend(super::mouths::run(&world));
    found
}

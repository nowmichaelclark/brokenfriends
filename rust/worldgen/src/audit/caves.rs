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

/// The edges of a list of triangles, each from its low to its high end.
fn edges_of(indices: &[u32], at: impl Fn(u32) -> Q) -> Vec<(Q, Q)> {
    let mut edges = Vec::with_capacity(indices.len());
    for t in indices.chunks_exact(3) {
        let q = [t[0], t[1], t[2]].map(&at);
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            edges.push((q[a].min(q[b]), q[a].max(q[b])));
        }
    }
    edges
}

/// The edges that only one triangle has, sorted.
fn open_edges(edges: impl Iterator<Item = (Q, Q)>) -> Vec<(Q, Q)> {
    let mut all: Vec<(Q, Q)> = edges.collect();
    all.sort_unstable();
    all.chunk_by(|a, b| a == b)
        .filter(|g| g.len() == 1)
        .map(|g| g[0])
        .collect()
}

fn middle(e: (Q, Q)) -> [f32; 3] {
    [0, 1, 2].map(|k| (e.0[k] + e.1[k]) as f32 * 0.0005)
}

/// The sheet of rimstone and the feet of crystals end inside the rock. An
/// end in the air shows as a hole beside them.
fn form_edges(world: &CaveWorld, data: &[ChunkData]) -> (&'static str, Finding) {
    let mut acc = Acc::new("cave_form_edge");
    for e in open_edges(data.iter().flat_map(|d| d.form_edges.iter().copied())) {
        let p = middle(e);
        acc.see(-world.caves.wall_value(p), || Place {
            x: p[0],
            z: p[2],
            note: format!("rimstone or crystal ends in the air at y {:.1}", p[1]),
        });
    }
    acc.finish()
}

/// The surfaces of the cave water: they end in the rock (or fade out), and
/// where one shows, the bear can swim or wade. The line where the water
/// starts to show is on the rock.
fn water(world: &CaveWorld) -> [(&'static str, Finding); 3] {
    let mut edge = Acc::new("cave_water_edge");
    let mut ghost = Acc::new("cave_water_ghost");
    let mut line = Acc::new("cave_shore_line");
    let surfaces = world.water.surfaces(&world.caves, &world.ground);
    for (body, s) in world.water.bodies.iter().zip(&surfaces) {
        let place = |p: [f32; 3], what: &str| Place {
            x: p[0],
            z: p[2],
            note: format!("{what} of {} at y {:.1}", body.note, p[1]),
        };
        let at = |i: u32| &s.vertices[i as usize];
        let all = edges_of(&s.indices, |i| quantise(at(i).pos));
        let shore: HashMap<Q, f32> = s
            .vertices
            .iter()
            .map(|v| (quantise(v.pos), v.shore_m))
            .collect();
        for e in open_edges(all.into_iter()) {
            let p = middle(e);
            let shows = shore[&e.0].min(shore[&e.1]);
            // A step to each side: one is the water, one is past its end.
            let l = ((e.1[0] - e.0[0]) as f32).hypot((e.1[2] - e.0[2]) as f32);
            let n = [(e.1[2] - e.0[2]) as f32 / l, (e.0[0] - e.1[0]) as f32 / l];
            let bare = [0.8f32, -0.8].iter().any(|k| {
                let q = [p[0] + n[0] * k, p[1], p[2] + n[1] * k];
                world.caves.cave_value(q) < -0.1
                    && world.water.at(q[0], q[1] - 0.05, q[2], 0.3).is_none()
            });
            // The water of a way under the rock goes on as the lake out there.
            let lake = crate::cave_water::is_under_rock(body)
                && [-3.0f32, 0.0, 3.0].iter().any(|k| {
                    let q = [p[0] + n[0] * k, p[2] + n[1] * k];
                    world.ground.sample_world(q[0], q[1]) < body.level + 1.5
                });
            edge.see(if bare && !lake { shows } else { 0.0 }, || {
                place(p, "the open end of the water")
            });
        }
        // On rimstone the crest of a dam is the shore, not the rock.
        let on_rock = body.gour.is_none();
        for t in s.indices.chunks_exact(3).filter(|_| on_rock) {
            let v = [at(t[0]), at(t[1]), at(t[2])];
            if v.iter().any(|v| v.in_air && v.shore_m <= 0.0) {
                continue;
            }
            let ends: Vec<[f32; 3]> = (0..3)
                .map(|k| (v[k], v[(k + 1) % 3]))
                .filter(|(a, b)| (a.shore_m > 0.0) != (b.shore_m > 0.0))
                .map(|(a, b)| {
                    let t = a.shore_m / (a.shore_m - b.shore_m);
                    [0, 1, 2].map(|k| a.pos[k] + (b.pos[k] - a.pos[k]) * t)
                })
                .collect();
            if let [a, b] = ends[..] {
                let p = [0, 1, 2].map(|k| (a[k] + b[k]) * 0.5);
                // At a mouth the water ends where the ground is lower.
                if p[1] < world.ground.sample_world(p[0], p[2]) - 0.3 {
                    line.see(world.caves.cave_value(p).abs(), || {
                        place(p, "the shore line")
                    });
                }
            }
        }
        for v in s.vertices.iter().filter(|v| v.in_air && v.shore_m > 0.0) {
            let here = world
                .water
                .at(v.pos[0], v.pos[1] - 0.05, v.pos[2], 0.3)
                .is_some();
            // Under a low roof there is no place for the bear.
            let up = [v.pos[0], v.pos[1] + 0.8, v.pos[2]];
            let low = here || world.caves.cave_value(up) >= 0.0;
            ghost.see(if low { 0.0 } else { v.shore_m }, || {
                place(v.pos, "water that is not there for the bear, part")
            });
        }
    }
    [edge.finish(), ghost.finish(), line.finish()]
}

/// What one chunk gives to the audit.
struct ChunkData {
    edges: Vec<(Q, Q)>,
    /// The edges of the exact faces of crystals and rimstone.
    form_edges: Vec<(Q, Q)>,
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
            Acc::new("cave_form_edge").finish(),
            Acc::new("cave_water_edge").finish(),
            Acc::new("cave_water_ghost").finish(),
            Acc::new("cave_shore_line").finish(),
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
        water: Some(&world.water),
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
            let (walls, forms) = m.indices.split_at(m.wall_indices);
            let edges = edges_of(walls, |i| quantise(m.positions[i as usize]));
            let form_edges = edges_of(forms, |i| quantise(m.positions[i as usize]));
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
                form_edges,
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
    found.push(form_edges(&world, &data));
    found.extend(water(&world));
    found
}

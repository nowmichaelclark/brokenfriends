//! The meshes of the cave chunks (S-164). This module has no Godot code,
//! so it has unit tests. `bf-game`'s `caves.rs` gives the meshes to
//! Godot.
//!
//! A chunk is a cube of 32 m with 1 m voxels. Its field is the air value
//! of `bf_worldgen::caves` (positive in air, negative in rock) on 34³
//! samples: the chunk and one sample of padding on each side. Surface
//! Nets (`fast-surface-nets`) makes the mesh. The chunks fit together
//! with no gaps and no double faces (a test checks this).
//!
//! The air value also holds the ground surface. Terrain3D draws the
//! ground, so a chunk keeps the ground part of its mesh only at the cave
//! mouths: in the hole cells, in the band around them and in a ring of
//! `ring` cells more. The ring goes under the terrain edge, so no crack
//! shows. The vertices in the ring sink a few centimetres, so the
//! terrain hides them.

use crate::cave_light::{crystal_look, BAKED_LIGHT_MAX};
use crate::caves::{Caves, Fill, Mat};
use crate::HeightMap;
use fast_surface_nets::ndshape::{RuntimeShape, Shape as _};
use fast_surface_nets::{surface_nets, SurfaceNetsBuffer};

/// The side of one chunk in metres.
pub const CHUNK_M: f32 = 32.0;
/// The side of one voxel in metres.
pub const VOXEL_M: f32 = 1.0;
/// The samples on each side of a chunk: 32 voxels and the padding.
pub const SAMPLES: u32 = 34;

/// The place of a chunk: its corner is `key * CHUNK_M`.
pub type ChunkKey = [i32; 3];

/// Gives the chunk that holds a point.
pub fn chunk_of(p: [f32; 3]) -> ChunkKey {
    p.map(|v| (v / CHUNK_M).floor() as i32)
}

/// Gives the distance from a point to the box of a chunk, in metres
/// (0 inside the box).
pub fn chunk_distance(key: ChunkKey, p: [f32; 3]) -> f32 {
    let mut d2 = 0.0;
    for a in 0..3 {
        let lo = key[a] as f32 * CHUNK_M;
        let hi = lo + CHUNK_M;
        let d = (lo - p[a]).max(p[a] - hi).max(0.0);
        d2 += d * d;
    }
    d2.sqrt()
}

/// The settings of the cave meshes.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveMeshParams {
    /// A vertex that is less than this below the ground, with a normal
    /// that points up, is a part of the ground surface, in metres.
    pub ground_eps_m: f32,
    /// The vertices of the ring under the terrain edge go down this far,
    /// in metres.
    pub rim_sink_m: f32,
    /// The colour of the cave rock (linear light).
    pub rock_colour: [f32; 3],
    /// The colour changes from the ground colour to the rock colour in
    /// this depth below the ground, in metres.
    pub colour_depth_m: f32,
    /// The sky visibility is read this far from the wall, along the
    /// normal, in metres (a point on the wall itself is in the rock).
    pub sky_probe_m: f32,
    /// The size of the cells that can hold a glowing mineral, in metres.
    pub mineral_cell_m: f32,
    /// The share of the cells that hold a mineral (0 to 1).
    pub mineral_chance: f32,
    /// The radius of the glow of one mineral, in metres.
    pub mineral_radius_m: f32,
    /// Minerals grow only where the sky visibility is below this value.
    pub mineral_sky_max: f32,
    /// The minerals grow in patches: a cell of this size (in metres) is
    /// a glowing patch or not.
    pub mineral_patch_m: f32,
    /// The share of the patch cells that glow (0 to 1). Outside them,
    /// minerals are rare.
    pub mineral_patch_chance: f32,
    /// How dark a crack or a corner of the rock gets (0: no shading, 1:
    /// black): the light that the rock around a vertex hides.
    pub crevice_dark: f32,
    /// The colours of the rock layers (linear light). Each layer of rock
    /// takes one of them, with the same seeded choice for the same layer.
    pub layer_colours: [[f32; 3]; 4],
}

impl Default for CaveMeshParams {
    fn default() -> Self {
        Self {
            ground_eps_m: 0.6,
            rim_sink_m: 0.08,
            rock_colour: [0.16, 0.085, 0.05],
            colour_depth_m: 4.0,
            sky_probe_m: 0.5,
            mineral_cell_m: 4.0,
            mineral_chance: 0.05,
            mineral_radius_m: 2.0,
            mineral_sky_max: 0.5,
            mineral_patch_m: 48.0,
            mineral_patch_chance: 0.3,
            crevice_dark: 0.6,
            layer_colours: [
                [0.16, 0.085, 0.05],
                [0.14, 0.1, 0.075],
                [0.19, 0.11, 0.065],
                [0.12, 0.07, 0.048],
            ],
        }
    }
}

/// The distance of each heightmap sample from the holes of the cave
/// mouths, in samples: 0 in a hole or its band, 1 to `ring` in the ring
/// around them, 255 farther away.
#[derive(Clone, Debug, PartialEq)]
pub struct RimMap {
    size: usize,
    spacing: f32,
    ring: u8,
    dist: Vec<u8>,
    /// The samples with a distance of `ring` or less (x, z).
    cells: Vec<(u32, u32)>,
}

/// "Far from a mouth" in a [`RimMap`].
pub const FAR: u8 = 255;

impl RimMap {
    /// Makes the map from the hole mask (`Caves::hole_mask`: 1 or 2 in
    /// the band and the holes) of a heightmap with `size` samples on each
    /// side.
    pub fn new(mask: &[u8], size: usize, spacing: f32, ring: u8) -> Self {
        let mut dist = vec![FAR; size * size];
        let mut cells = Vec::new();
        let r = ring as isize;
        for (i, &m) in mask.iter().enumerate() {
            if m == 0 {
                continue;
            }
            let (x, z) = ((i % size) as isize, (i / size) as isize);
            for dz in -r..=r {
                for dx in -r..=r {
                    let (nx, nz) = (x + dx, z + dz);
                    if nx < 0 || nz < 0 || nx >= size as isize || nz >= size as isize {
                        continue;
                    }
                    let d = dx.unsigned_abs().max(dz.unsigned_abs()) as u8;
                    let j = nz as usize * size + nx as usize;
                    if dist[j] == FAR {
                        cells.push((nx as u32, nz as u32));
                    }
                    dist[j] = dist[j].min(d);
                }
            }
        }
        cells.sort_unstable_by_key(|&(x, z)| (z, x));
        Self {
            size,
            spacing,
            ring,
            dist,
            cells,
        }
    }

    /// Gives the distance at the sample nearest to a world position.
    pub fn at(&self, x: f32, z: f32) -> u8 {
        if self.size == 0 {
            return FAR;
        }
        let half = self.size as f32 * 0.5;
        let ix = (x / self.spacing + half).round();
        let iz = (z / self.spacing + half).round();
        if ix < 0.0 || iz < 0.0 || ix >= self.size as f32 || iz >= self.size as f32 {
            return FAR;
        }
        self.dist[iz as usize * self.size + ix as usize]
    }

    /// The width of the ring under the terrain edge, in samples.
    pub fn ring(&self) -> u8 {
        self.ring
    }

    /// Gives the world position (x, z) of each sample in a hole, its
    /// band or the ring.
    pub fn cells(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        let half = self.size as f32 * 0.5;
        self.cells.iter().map(move |&(x, z)| {
            (
                (x as f32 - half) * self.spacing,
                (z as f32 - half) * self.spacing,
            )
        })
    }
}

/// The geometry of one chunk, ready for Godot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChunkMesh {
    pub key: ChunkKey,
    /// The world positions.
    pub positions: Vec<[f32; 3]>,
    /// The normals, length 1, pointing into the air.
    pub normals: Vec<[f32; 3]>,
    /// The vertex colours (linear light). The alpha is the sky
    /// visibility (0 to 1).
    pub colours: Vec<[f32; 4]>,
    /// The first UV is the glow of a mineral (0 to 1) and its hue (0 to
    /// 1). The shader does not use it for a texture.
    pub uvs: Vec<[f32; 2]>,
    /// The light that glowing water and crystals put on the rock (linear,
    /// divided by [`BAKED_LIGHT_MAX`]), and how much of the colour is the
    /// own colour of the form (1) and not of the rock family (0).
    pub baked: Vec<[f32; 4]>,
    /// Three indices for each triangle, clockwise seen from the air
    /// (the front face in Godot).
    pub indices: Vec<u32>,
    /// The ground part of the mesh is at a mouth (the chunk is a rim
    /// chunk).
    pub has_rim: bool,
}

impl ChunkMesh {
    /// The number of triangles.
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// Gives the triangles as a flat list of corners, for a collision
    /// shape (`ConcavePolygonShape3D::set_faces`).
    pub fn faces(&self) -> Vec<[f32; 3]> {
        self.indices
            .iter()
            .map(|&i| self.positions[i as usize])
            .collect()
    }
}

/// A raw Surface Nets mesh in world space, before the ground rules.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Clockwise seen from the air.
    pub indices: Vec<u32>,
}

/// Runs Surface Nets on the field of one chunk (34³ samples, x changes
/// fastest). `origin` is the world position of the first sample. Rock
/// (negative) is inside, so the normals point into the air.
pub fn surface(field: &[f32], origin: [f32; 3]) -> RawMesh {
    surface_step(field, origin, VOXEL_M)
}

/// The corners of a cell (x, y, z), in the order of Surface Nets.
const CORNERS: [[usize; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, 1],
];

/// The 12 edges of a cell, as pairs of corners.
const EDGES: [[usize; 2]; 12] = [
    [0, 1],
    [0, 2],
    [0, 4],
    [1, 3],
    [1, 5],
    [2, 3],
    [2, 6],
    [3, 7],
    [4, 5],
    [4, 6],
    [5, 7],
    [6, 7],
];

/// The mean of the points where the field crosses zero on the edges of
/// the cell with its first corner at `cell`, in the cell (0 to 1). It
/// reads only the 8 corner values, so two chunks get the same bits.
fn crossing_centroid(field: &[f32], n: usize, cell: [u32; 3]) -> [f32; 3] {
    let at = |c: [usize; 3]| {
        let [x, y, z] = [0, 1, 2].map(|k| cell[k] as usize + c[k]);
        field[x + n * (y + n * z)]
    };
    let d = CORNERS.map(at);
    let mut sum = [0.0f32; 3];
    let mut count = 0.0f32;
    for [a, b] in EDGES {
        if (d[a] < 0.0) != (d[b] < 0.0) {
            let t = d[a] / (d[a] - d[b]);
            for k in 0..3 {
                sum[k] += (1.0 - t) * CORNERS[a][k] as f32 + t * CORNERS[b][k] as f32;
            }
            count += 1.0;
        }
    }
    if count == 0.0 {
        return [0.5; 3];
    }
    sum.map(|v| v / count)
}

/// The same as [`surface`], with samples `step` m apart.
pub fn surface_step(field: &[f32], origin: [f32; 3], step: f32) -> RawMesh {
    let mut out = RawMesh::default();
    let (lo, hi) = field
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &v| {
            (a.min(v), b.max(v))
        });
    // No sign change: no surface (most chunks under a big chamber).
    if !(lo < 0.0 && hi >= 0.0) {
        return out;
    }
    let shape = RuntimeShape::<u32, 3>::new([SAMPLES; 3]);
    debug_assert_eq!(shape.usize(), field.len());
    // A sample that is on the surface, or a hair from it, makes Surface
    // Nets put more than two faces on one edge. Move it 1 cm off; the two
    // chunks at a seam do the same, so they still agree.
    const NUDGE: f32 = 0.01;
    let nudged: Vec<f32>;
    let field = if field.iter().any(|v| v.abs() < NUDGE) {
        nudged = field
            .iter()
            .map(|&v| {
                if v.abs() >= NUDGE {
                    v
                } else if v < 0.0 {
                    -NUDGE
                } else {
                    NUDGE
                }
            })
            .collect();
        &nudged[..]
    } else {
        field
    };
    let mut buffer = SurfaceNetsBuffer::default();
    surface_nets(field, &shape, [0; 3], [SAMPLES - 1; 3], &mut buffer);
    // Two chunks at a seam give a seam vertex from different sample
    // numbers (32.37 in one, 0.37 in the other), so a position from
    // Surface Nets differs in the last bits. Each position is made again
    // here from the global number of its cell and the centroid of the
    // edge crossings in it (the same sums as Surface Nets), so both
    // chunks give the same bits and the edges meet.
    let base = origin.map(|o| (o / step).round());
    let n = SAMPLES as usize;
    out.positions = buffer
        .surface_points
        .iter()
        .map(|cell| {
            let c = crossing_centroid(field, n, *cell);
            [0, 1, 2].map(|k| (base[k] + cell[k] as f32 + c[k]) * step)
        })
        .collect();
    out.normals = buffer
        .normals
        .iter()
        .map(|n| {
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if l > 1e-9 {
                [n[0] / l, n[1] / l, n[2] / l]
            } else {
                [0.0, 1.0, 0.0]
            }
        })
        .collect();
    // Surface Nets gives counter-clockwise triangles. Godot wants
    // clockwise front faces, so swap two corners of each triangle.
    out.indices.reserve(buffer.indices.len());
    for tri in buffer.indices.chunks_exact(3) {
        // A triangle folded to a line or a point goes.
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| out.positions[i as usize]);
        if a == b || b == c || c == a {
            continue;
        }
        out.indices.extend([tri[0], tri[2], tri[1]]);
    }
    out
}

/// Gives the world position of the first sample of a chunk.
pub fn chunk_origin(key: ChunkKey) -> [f32; 3] {
    key.map(|k| k as f32 * CHUNK_M - VOXEL_M)
}

/// Changes an sRGB colour part (0 to 1) to linear light.
fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The data that a chunk build reads.
pub struct ChunkInput<'a> {
    pub caves: &'a Caves,
    pub ground: &'a HeightMap,
    /// The colour map of the ground (sRGB), one colour for each sample.
    pub colours: &'a [[u8; 3]],
    pub rim: &'a RimMap,
    pub params: &'a CaveMeshParams,
    /// The water of the caves: the rock near it is damp, and glowing
    /// water lights it.
    pub water: Option<&'a crate::cave_water::CaveWater>,
}

/// Makes the mesh of one chunk. It runs on a worker thread.
pub fn build_chunk(input: &ChunkInput, key: ChunkKey) -> ChunkMesh {
    let origin = chunk_origin(key);
    let mut big = Vec::new();
    let n = SAMPLES as usize;
    // One more sample on each side, so the saddle test of each sample
    // sees all its neighbours, in this chunk and in the next one.
    let m = n + 2;
    let start = origin.map(|o| o - VOXEL_M);
    input
        .caves
        .fill_air(input.ground, start, VOXEL_M, [m, m, m], &mut big);
    let field = split_saddles(&big, m);
    let raw = surface(&field, origin);
    let mut out = apply_ground_rules(input, key, &raw);
    add_crystals(input, key, &mut out);
    add_gours(input, key, &mut out);
    out
}

/// The side of one square of the rimstone mesh. A dam is about half a
/// metre thick, too thin for the voxels.
const GOUR_CELL_M: f32 = 0.45;

/// Adds the squares of the rimstone terraces whose middle is in the chunk.
/// The sheet goes on a little into the rock around it.
fn add_gours(input: &ChunkInput, key: ChunkKey, out: &mut ChunkMesh) {
    let lo = chunk_origin(key);
    for g in input.caves.systems.iter().flat_map(|s| &s.extra.gours) {
        let far = 1.35 * g.reach_m;
        let apart = [0, 2]
            .iter()
            .any(|&a| lo[a] > g.at[a] + far || lo[a] + CHUNK_M < g.at[a] - far)
            || lo[1] > g.at[1] + g.height_m + 2.0 * g.step_m
            || lo[1] + CHUNK_M < g.at[1] - 2.0 * g.step_m;
        if apart {
            continue;
        }
        let c = GOUR_CELL_M;
        let first = [0, 2].map(|a| ((lo[a] / c).floor() as i32) - 1);
        // One cell before the chunk to one cell past it. (The origin of a
        // chunk is one voxel before its first point.)
        let n = ((CHUNK_M + 2.0 * VOXEL_M) / c).ceil() as i32 + 2;
        let at = |i: i32, j: i32| ((first[0] + i) as f32 * c, (first[1] + j) as f32 * c);
        // The heights, one point more on each side for the normals.
        let w = (n + 3) as usize;
        let mut ys = vec![None; w * w];
        for j in -1..=n + 1 {
            for i in -1..=n + 1 {
                let (x, z) = at(i, j);
                ys[(j + 1) as usize * w + (i + 1) as usize] = g.sheet(x, z);
            }
        }
        let y = |i: i32, j: i32| ys[(j + 1) as usize * w + (i + 1) as usize];
        // The place against the walls of the room: under 0 in the air.
        let mut open = vec![f32::INFINITY; w * w];
        for j in 0..=n {
            for i in 0..=n {
                if let Some(h) = y(i, j) {
                    let (x, z) = at(i, j);
                    open[j as usize * w + i as usize] = input.caves.wall_value([x, h, z]);
                }
            }
        }
        let mut ids = vec![u32::MAX; w * w];
        for j in 0..n {
            for i in 0..n {
                let quad = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                let Some(h) = quad.iter().map(|q| y(q.0, q.1)).sum::<Option<f32>>() else {
                    continue;
                };
                if quad
                    .iter()
                    .all(|q| open[q.1 as usize * w + q.0 as usize] > 0.5)
                {
                    continue;
                }
                let (x, z) = at(i, j);
                if chunk_of([x + 0.5 * c, h * 0.25, z + 0.5 * c]) != key {
                    continue;
                }
                let id = quad.map(|(a, b)| {
                    let slot = b as usize * w + a as usize;
                    if ids[slot] == u32::MAX {
                        ids[slot] = out.positions.len() as u32;
                        gour_vertex(input, g, at(a, b), y(a, b).unwrap_or(h * 0.25), out, |d| {
                            y(a + d[0], b + d[1])
                        });
                    }
                    ids[slot]
                });
                // The diagonal along the crest, so a dam has no notches.
                let (h0, h1, h2, h3) = (
                    y(i, j).unwrap_or(0.0),
                    y(i + 1, j).unwrap_or(0.0),
                    y(i + 1, j + 1).unwrap_or(0.0),
                    y(i, j + 1).unwrap_or(0.0),
                );
                let t = if (h0 - h2).abs() < (h1 - h3).abs() {
                    [0, 1, 2, 0, 2, 3]
                } else {
                    [0, 1, 3, 1, 2, 3]
                };
                out.indices.extend(t.map(|k| id[k]));
            }
        }
    }
}

/// One vertex of the rimstone mesh: the crest is pale, the pool floor is
/// darker, and the outer face has the colour of the water that ran down.
fn gour_vertex(
    input: &ChunkInput,
    g: &crate::caves::forms::Gours,
    at: (f32, f32),
    h: f32,
    out: &mut ChunkMesh,
    y: impl Fn([i32; 2]) -> Option<f32>,
) {
    let pos = [at.0, h, at.1];
    let slope = |a: [i32; 2], b: [i32; 2]| {
        let (ya, yb) = (y(a).unwrap_or(h), y(b).unwrap_or(h));
        (yb - ya) / (2.0 * GOUR_CELL_M)
    };
    let (dx, dz) = (slope([-1, 0], [1, 0]), slope([0, -1], [0, 1]));
    let l = (dx * dx + 1.0 + dz * dz).sqrt();
    let nrm = [-dx / l, 1.0 / l, -dz / l];
    let (_, f) = g.step_at(at.0, at.1);
    let crest = 1.0 - ((f - 0.15).abs() / 0.13).clamp(0.0, 1.0);
    let face = (1.0 - f / 0.13).clamp(0.0, 1.0);
    let base = form_colour(input.caves, Mat::Travertine, pos).unwrap_or([0.40, 0.31, 0.21]);
    let pale = [0.62, 0.55, 0.44];
    let mut c = [0, 1, 2].map(|k| {
        let v = base[k] + (pale[k] - base[k]) * crest * 0.75;
        v * (1.0 - 0.3 * face) * if f > 0.25 { 0.72 } else { 1.0 }
    });
    if let Some(w) = input.water {
        // Under the water, and on the wet dam.
        let damp = w.damp([pos[0], pos[1] + 0.25, pos[2]]);
        c = c.map(|v| v * (1.0 - 0.25 * damp));
    }
    let q = [pos[0], pos[1] + 0.6, pos[2]];
    let sky = input.caves.sky_visibility(input.ground, q);
    out.positions.push(pos);
    out.normals.push(nrm);
    out.colours.push([c[0], c[1], c[2], sky]);
    out.uvs.push([0.0, 0.0]);
    out.baked.push(baked(input, pos, nrm, 1.0));
}

/// Adds the exact faces of the crystals whose middle is in the chunk.
fn add_crystals(input: &ChunkInput, key: ChunkKey, out: &mut ChunkMesh) {
    for sys in &input.caves.systems {
        for c in &sys.extra.crystals {
            let mid = c.middle();
            if chunk_of(mid) != key {
                continue;
            }
            let (colour, glow) = crystal_look(input.caves, sys.index, c);
            let sky = input.caves.sky_visibility(input.ground, mid);
            for (tri, n) in c.faces() {
                for p in tri {
                    // The light is in the crystal: more toward the point.
                    let v = [p[0] - c.foot[0], p[1] - c.foot[1], p[2] - c.foot[2]];
                    let along = (v[0] * c.dir[0] + v[1] * c.dir[1] + v[2] * c.dir[2]) / c.len_m;
                    let k = 0.25 + 0.75 * along.clamp(0.0, 1.0);
                    let near = baked(input, p, n, 1.0);
                    let own = glow * k * k * 0.32 / BAKED_LIGHT_MAX;
                    out.indices.push(out.positions.len() as u32);
                    out.positions.push(p);
                    out.normals.push(n);
                    let c2 = colour.map(|v| v * (0.45 + 0.55 * k));
                    out.colours.push([c2[0], c2[1], c2[2], sky]);
                    // A hue over 1 tells the shader that this is a crystal.
                    out.uvs.push([0.0, 2.0]);
                    out.baked.push([
                        near[0] * 0.35 + own * colour[0],
                        near[1] * 0.35 + own * colour[1],
                        near[2] * 0.35 + own * colour[2],
                        1.0,
                    ]);
                }
            }
        }
    }
}

/// The light of the lamps on a vertex, ready for `ChunkMesh::baked`.
fn baked(input: &ChunkInput, pos: [f32; 3], nrm: [f32; 3], own: f32) -> [f32; 4] {
    let l = input.water.map_or([0.0; 3], |w| w.lamps.at(pos, nrm));
    [
        l[0] / BAKED_LIGHT_MAX,
        l[1] / BAKED_LIGHT_MAX,
        l[2] / BAKED_LIGHT_MAX,
        own,
    ]
}

/// The colour (linear) of a special form at a point, or `None` for the
/// rock of the walls.
fn own_colour(caves: &Caves, pos: [f32; 3]) -> Option<[f32; 3]> {
    form_colour(caves, caves.material(pos), pos)
}

fn form_colour(caves: &Caves, mat: Mat, pos: [f32; 3]) -> Option<[f32; 3]> {
    if mat == Mat::Wall {
        return None;
    }
    let (_, frac, ridge) = caves.rock_layer(pos);
    let slow = crate::noise::gradient_noise(pos[0] / 5.3, pos[2] / 5.3 + pos[1] / 7.0, caves.seed);
    let t = (0.5 + 0.6 * slow.value + 0.25 * (frac - 0.5)).clamp(0.0, 1.0);
    let (a, b) = match mat {
        Mat::Travertine => ([0.46, 0.38, 0.27], [0.42, 0.24, 0.11]),
        Mat::Bone => ([0.30, 0.27, 0.22], [0.21, 0.17, 0.13]),
        _ => ([0.27, 0.22, 0.165], [0.19, 0.13, 0.085]),
    };
    Some([0, 1, 2].map(|k| (a[k] + (b[k] - a[k]) * t) * (0.9 + 0.1 * ridge)))
}

/// Takes a field of `m`³ samples and gives the inner `(m - 2)`³ samples
/// with the saddles split. A voxel face whose corners change sign around
/// it (air, rock, air, rock) makes Surface Nets put four triangles on one
/// edge: two sheets that touch (the audit rule `cave_double_face`). The
/// corner of such a face that is nearest to the surface (the smallest
/// value) changes its sign, so the face has one crossing pair less. The
/// test reads only the first values, so two chunks at a seam agree.
pub fn split_saddles(big: &[f32], m: usize) -> Vec<f32> {
    let n = m - 2;
    let at = |x: usize, y: usize, z: usize| big[x + m * (y + m * z)];
    let mut flip = vec![false; m * m * m];
    let mut mark = |corners: [[usize; 3]; 4]| {
        let v = corners.map(|[x, y, z]| at(x, y, z));
        let s = v.map(|a| a >= 0.0);
        // Corners in order around the face: 0, 1, 2, 3.
        if s[0] == s[2] && s[1] == s[3] && s[0] != s[1] {
            let mut k = 0;
            for j in 1..4 {
                if v[j].abs() < v[k].abs() {
                    k = j;
                }
            }
            let [x, y, z] = corners[k];
            flip[x + m * (y + m * z)] = true;
        }
    };
    // Every face of the big field: the flips of the inner samples then
    // depend on their own neighbours only.
    for z in 0..m {
        for y in 0..m {
            for x in 0..m {
                if x + 1 < m && y + 1 < m {
                    mark([[x, y, z], [x + 1, y, z], [x + 1, y + 1, z], [x, y + 1, z]]);
                }
                if x + 1 < m && z + 1 < m {
                    mark([[x, y, z], [x + 1, y, z], [x + 1, y, z + 1], [x, y, z + 1]]);
                }
                if y + 1 < m && z + 1 < m {
                    mark([[x, y, z], [x, y + 1, z], [x, y + 1, z + 1], [x, y, z + 1]]);
                }
            }
        }
    }
    let mut out = Vec::with_capacity(n * n * n);
    for z in 1..=n {
        for y in 1..=n {
            for x in 1..=n {
                let v = at(x, y, z);
                out.push(if flip[x + m * (y + m * z)] { -v } else { v });
            }
        }
    }
    out
}

/// The side of a far chunk (the far walls of a big chamber), in metres.
pub const FAR_CHUNK_M: f32 = 128.0;
/// The distance between two samples of a far chunk, in metres.
pub const FAR_VOXEL_M: f32 = FAR_CHUNK_M / (SAMPLES - 2) as f32;

/// Gives the far chunks that hold the walls of the chambers that are at
/// least `min_width_m` wide. The game shows them past the reach of the
/// normal chunks, so a big chamber looks big. With `min_width_m` 0 or less,
/// it gives the far chunks of all cave walls: a small room and its lobes
/// can also have a view past the normal chunks. The list is sorted.
pub fn far_chunks(caves: &Caves, min_width_m: f32) -> Vec<ChunkKey> {
    if min_width_m <= 0.0 {
        return caves.wall_blocks(FAR_CHUNK_M);
    }
    let mut keys = std::collections::BTreeSet::new();
    let to_key = |v: f32| (v / FAR_CHUNK_M).floor() as i32;
    for sys in &caves.systems {
        for i in sys.chambers() {
            let n = &sys.nodes[i];
            if n.radius_m * 2.0 < min_width_m {
                continue;
            }
            let r = n.radius_m + 12.0;
            let lo = [n.pos[0] - r, n.floor_y - 12.0, n.pos[2] - r];
            let hi = [
                n.pos[0] + r,
                n.pos[1] + n.half_height_m + 12.0,
                n.pos[2] + r,
            ];
            for z in to_key(lo[2])..=to_key(hi[2]) {
                for y in to_key(lo[1])..=to_key(hi[1]) {
                    for x in to_key(lo[0])..=to_key(hi[0]) {
                        keys.insert([x, y, z]);
                    }
                }
            }
        }
    }
    keys.into_iter().collect()
}

/// Gives the centre of a far chunk.
pub fn far_chunk_centre(key: ChunkKey) -> [f32; 3] {
    key.map(|k| (k as f32 + 0.5) * FAR_CHUNK_M)
}

/// Makes the coarse mesh of a far chunk. The walls move `push_m` back
/// into the rock, so a near chunk (1 m voxels) always hides them where
/// both exist. Only the cave walls stay: no ground surface and no rock
/// forms.
pub fn build_far_chunk(input: &ChunkInput, key: ChunkKey, push_m: f32) -> ChunkMesh {
    let origin = key.map(|k| k as f32 * FAR_CHUNK_M - FAR_VOXEL_M);
    let mut field = Vec::new();
    let n = SAMPLES as usize;
    input.caves.fill_air_with(
        input.ground,
        origin,
        FAR_VOXEL_M,
        [n, n, n],
        Fill::Far,
        &mut field,
    );
    let raw = surface_step(&field, origin, FAR_VOXEL_M);
    let p = input.params;
    let g = input.ground;
    let mut out = ChunkMesh {
        key,
        ..ChunkMesh::default()
    };
    let mut remap = vec![u32::MAX; raw.positions.len()];
    for (i, (&pos, &nrm)) in raw.positions.iter().zip(&raw.normals).enumerate() {
        let h = g.sample_world(pos[0], pos[2]);
        if pos[1] > h - 2.0 * FAR_VOXEL_M {
            continue;
        }
        // On a cliff the ground surface is far under the height of its
        // column. It is in the rock of the cave field: it goes, or the
        // sunlit cliff shows inside a cave as a pale sheet.
        if input.caves.cave_value(pos) > FAR_VOXEL_M {
            continue;
        }
        // A coarse vertex can be up to a voxel off the true wall, so the
        // sky is read one to three voxels out (the most); a point in the
        // rock would read 0 and show as a dark fleck.
        let sky = [1.0_f32, 2.0, 3.0]
            .iter()
            .map(|k| {
                let d = FAR_VOXEL_M * k;
                let q = [
                    pos[0] + nrm[0] * d,
                    pos[1] + nrm[1] * d,
                    pos[2] + nrm[2] * d,
                ];
                // A point over the ground is outside the hill, past the
                // rock: it says nothing about the light in the cave.
                if q[1] >= g.sample_world(q[0], q[2]) {
                    return 0.0;
                }
                input.caves.sky_visibility(g, q)
            })
            .fold(0.0, f32::max);
        let back = [
            pos[0] - nrm[0] * push_m,
            pos[1] - nrm[1] * push_m,
            pos[2] - nrm[2] * push_m,
        ];
        let c = rock_look(input.caves, pos, nrm, p);
        remap[i] = out.positions.len() as u32;
        out.positions.push(back);
        out.normals.push(nrm);
        out.colours.push([c[0], c[1], c[2], sky]);
        // No minerals: at 4 m a glow would be a large flat patch.
        out.uvs.push([0.0, 0.0]);
        let own = f32::from(own_colour(input.caves, pos).is_some());
        out.baked.push(baked(input, pos, nrm, own));
    }
    for tri in raw.indices.chunks_exact(3) {
        let t = [
            remap[tri[0] as usize],
            remap[tri[1] as usize],
            remap[tri[2] as usize],
        ];
        if t.iter().all(|&i| i != u32::MAX) {
            out.indices.extend(t);
        }
    }
    out
}

/// Gives the rock colour of a cave vertex: the colour of its rock layer,
/// a little darker in the folds of the rough rock, and darker in a crack
/// or a corner, where the rock around hides the light.
pub fn rock_look(caves: &Caves, pos: [f32; 3], nrm: [f32; 3], p: &CaveMeshParams) -> [f32; 3] {
    let (layer, frac, ridge) = caves.rock_layer(pos);
    let colour_of = |l: i32| {
        let pick = (cell_hash([l, 0, 0], 11 ^ caves.seed) * 4.0) as usize;
        if pick == 0 {
            p.rock_colour
        } else {
            p.layer_colours[pick.min(3)]
        }
    };
    // The colours of two layers blend at their border. A floor keeps
    // mostly the main rock colour, so it does not get flat patches where
    // its bumps cross the layers.
    let edge = ((frac - 0.85) / 0.15).clamp(0.0, 1.0);
    let (a, b) = (colour_of(layer), colour_of(layer + 1));
    let wall = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * edge);
    let flat = ((nrm[1] - 0.5) / 0.35).clamp(0.0, 1.0);
    let base = own_colour(caves, pos)
        .unwrap_or([0, 1, 2].map(|k| wall[k] + (p.rock_colour[k] - wall[k]) * flat * 0.8));
    let fold = 0.88 + 0.12 * ridge;
    // The open air along the normal at 1.5 m and 4 m (1: all open).
    let open = [1.5_f32, 4.0]
        .iter()
        .map(|&d| {
            let q = [
                pos[0] + nrm[0] * d,
                pos[1] + nrm[1] * d,
                pos[2] + nrm[2] * d,
            ];
            (-caves.cave_value(q) / d).clamp(0.0, 1.0)
        })
        .sum::<f32>()
        * 0.5;
    let shade = 1.0 - p.crevice_dark.clamp(0.0, 1.0) * (1.0 - open);
    base.map(|v| v * fold * shade)
}

/// Gives a number from 0 to 1 for a cell of the mineral grid. `salt`
/// gives each use of the same cell its own number.
fn cell_hash(cell: [i32; 3], salt: u32) -> f32 {
    let mut h = salt.wrapping_mul(0x9E37_79B1);
    for c in cell {
        h ^= (c as u32).wrapping_add(0x7F4A_7C15);
        h = h.wrapping_mul(0x85EB_CA6B);
        h ^= h >> 15;
    }
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 13;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Gives the glow and the hue of the glowing minerals at a point. A
/// seeded cell grid holds the minerals: the same cave always gets the
/// same minerals. They grow only where the sky does not shine.
pub fn mineral(pos: [f32; 3], sky: f32, p: &CaveMeshParams) -> [f32; 2] {
    if sky >= p.mineral_sky_max || p.mineral_chance <= 0.0 {
        return [0.0, 0.0];
    }
    // In a glowing patch the minerals are dense; elsewhere they are rare.
    let patch = p.mineral_patch_m.max(1.0);
    let pc = [0, 1, 2].map(|a| (pos[a] / patch).floor() as i32);
    let chance = if cell_hash(pc, 7) < p.mineral_patch_chance {
        (p.mineral_chance * 3.0).min(1.0)
    } else {
        p.mineral_chance * 0.1
    };
    let p = &CaveMeshParams {
        mineral_chance: chance,
        ..p.clone()
    };
    let cell = p.mineral_cell_m.max(0.5);
    let base = [0, 1, 2].map(|a| (pos[a] / cell).floor() as i32);
    let mut best = [0.0, 0.0];
    // A mineral can sit in a neighbour cell and still reach this point.
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let c = [base[0] + dx, base[1] + dy, base[2] + dz];
                if cell_hash(c, 1) >= p.mineral_chance {
                    continue;
                }
                let at = [
                    (c[0] as f32 + cell_hash(c, 2)) * cell,
                    (c[1] as f32 + cell_hash(c, 3)) * cell,
                    (c[2] as f32 + cell_hash(c, 4)) * cell,
                ];
                let d = ((pos[0] - at[0]).powi(2)
                    + (pos[1] - at[1]).powi(2)
                    + (pos[2] - at[2]).powi(2))
                .sqrt();
                let t = (1.0 - d / p.mineral_radius_m.max(0.1)).clamp(0.0, 1.0);
                let glow = t * t * (3.0 - 2.0 * t) * (1.0 - sky / p.mineral_sky_max);
                if glow > best[0] {
                    best = [glow, cell_hash(c, 5)];
                }
            }
        }
    }
    best
}

/// Keeps the ground part of a raw mesh only near the mouths, sinks the
/// ring and gives the colours.
pub fn apply_ground_rules(input: &ChunkInput, key: ChunkKey, raw: &RawMesh) -> ChunkMesh {
    let p = input.params;
    let g = input.ground;
    let size = g.size;
    let half = size as f32 * 0.5;
    let colour_at = |x: f32, z: f32| -> [f32; 3] {
        if input.colours.len() != size * size {
            return p.rock_colour;
        }
        let ix = ((x / g.spacing + half).round() as isize).clamp(0, size as isize - 1) as usize;
        let iz = ((z / g.spacing + half).round() as isize).clamp(0, size as isize - 1) as usize;
        let c = input.colours[iz * size + ix];
        [
            linear(c[0] as f32 / 255.0),
            linear(c[1] as f32 / 255.0),
            linear(c[2] as f32 / 255.0),
        ]
    };
    let ring = input.rim.ring();
    let mut out = ChunkMesh {
        key,
        ..ChunkMesh::default()
    };
    // The new index of each raw vertex, or `u32::MAX` if it is left out.
    let mut remap = vec![u32::MAX; raw.positions.len()];
    for (i, (&pos, &nrm)) in raw.positions.iter().zip(&raw.normals).enumerate() {
        let h = g.sample_world(pos[0], pos[2]);
        let near_ground = pos[1] > h - p.ground_eps_m;
        let on_ground = near_ground && nrm[1] > 0.2;
        let d = input.rim.at(pos[0], pos[2]);
        // Away from the rims, all of the ground surface goes, also where
        // the ground is steep: the terrain draws it. (Before the cave
        // rework, the steep parts stayed and made open edges in the
        // chunks around a shaft.)
        if near_ground && d > ring {
            continue;
        }
        // On a steep slope (a waterfall cliff) a vertex of the ground
        // surface can be metres under the height of its column, so the
        // test above misses it. A vertex in the rock of the cave field is
        // ground surface, not cave wall: it goes too.
        if d > ring && input.caves.wall_value(pos) > p.ground_eps_m {
            continue;
        }
        let mut pos = pos;
        if on_ground {
            out.has_rim = true;
            // The terrain edge is at the first ring: a small sink there
            // keeps the step small; the full sink is under the terrain.
            // A vertex that Surface Nets put above the terrain goes under
            // it too (S-186): the audit rule `cave_rim_step`.
            if d == 1 {
                let sink = p.rim_sink_m * 0.125;
                pos[1] = (pos[1] - sink).min(h - sink);
            } else if d >= 2 {
                pos[1] = (pos[1] - p.rim_sink_m).min(h - p.rim_sink_m);
            }
        } else if near_ground && (1..=ring).contains(&d) {
            // A steep vertex of the ring (the lip of a wide pit or of a
            // shaft on a slope) also stays under the terrain edge.
            let sink = if d == 1 {
                p.rim_sink_m * 0.125
            } else {
                p.rim_sink_m
            };
            pos[1] = pos[1].min(h - sink);
        }
        let sky = if on_ground {
            1.0
        } else {
            let q = [
                pos[0] + nrm[0] * p.sky_probe_m,
                pos[1] + nrm[1] * p.sky_probe_m,
                pos[2] + nrm[2] * p.sky_probe_m,
            ];
            input.caves.sky_visibility(g, q)
        };
        let mut t = ((h - pos[1]) / p.colour_depth_m.max(0.01)).clamp(0.0, 1.0);
        // A flat floor under the open sky (the cut in front of a mouth)
        // has some dust of the ground on it over the rock.
        if !on_ground {
            let flat = ((nrm[1] - 0.6) / 0.25).clamp(0.0, 1.0);
            let open = ((sky - 0.75) / 0.2).clamp(0.0, 1.0);
            t *= 1.0 - 0.55 * flat * open;
        }
        let top = colour_at(pos[0], pos[2]);
        let rock = if on_ground {
            p.rock_colour
        } else {
            rock_look(input.caves, pos, nrm, p)
        };
        let mut c = [0, 1, 2].map(|k| top[k] + (rock[k] - top[k]) * t);
        // The rock at the water is damp: darker, up to half a metre over it.
        if let Some(w) = input.water.filter(|_| !on_ground) {
            let damp = w.damp(pos);
            c = c.map(|v| v * (1.0 - 0.5 * damp));
        }
        remap[i] = out.positions.len() as u32;
        out.positions.push(pos);
        out.normals.push(nrm);
        out.colours.push([c[0], c[1], c[2], sky]);
        // Minerals grow on walls and roofs, not on the floor.
        let own = if on_ground {
            None
        } else {
            own_colour(input.caves, pos)
        };
        out.uvs.push(if nrm[1] > 0.6 || own.is_some() {
            [0.0, 0.0]
        } else {
            mineral(pos, sky, p)
        });
        out.baked
            .push(baked(input, pos, nrm, f32::from(own.is_some())));
    }
    out.indices.reserve(raw.indices.len());
    for tri in raw.indices.chunks_exact(3) {
        let t = [
            remap[tri[0] as usize],
            remap[tri[1] as usize],
            remap[tri[2] as usize],
        ];
        if t.iter().all(|&i| i != u32::MAX) {
            out.indices.extend(t);
        }
    }
    // Vertices of dropped triangles stay; they cost little and keep the
    // code simple.
    out
}

/// All cave data of one zone that the game needs. The terrain makes it
/// on its worker thread, after the obstacles.
pub struct CaveWorld {
    pub caves: Caves,
    /// A copy of the final ground heights, for the worker threads.
    pub ground: HeightMap,
    /// The colour map of the ground (sRGB).
    pub colours: Vec<[u8; 3]>,
    /// The hole mask (`Caves::hole_mask`): 2 in a hole, 1 in its band.
    pub mask: Vec<u8>,
    pub rim: RimMap,
    /// The chunks that can have a cave wall, sorted.
    pub wall_chunks: Vec<ChunkKey>,
    /// The chunks that hold the ground at a mouth, sorted. The game
    /// always meshes these, so a hole never shows the sky.
    pub rim_chunks: Vec<ChunkKey>,
    /// The water in the caves (`cave_water.rs`).
    pub water: crate::cave_water::CaveWater,
}

impl CaveWorld {
    /// Makes the data. `ring` is the width of the ring under the terrain
    /// edge, in samples.
    pub fn new(
        caves: Caves,
        ground: HeightMap,
        colours: Vec<[u8; 3]>,
        band_cells: usize,
        ring: u8,
    ) -> Self {
        let mask = caves.hole_mask(&ground, band_cells);
        let rim = RimMap::new(&mask, ground.size, ground.spacing, ring);
        let wall_chunks = caves.wall_blocks(CHUNK_M);
        let mut rim_chunks: Vec<ChunkKey> = Vec::new();
        for (x, z) in rim.cells() {
            let h = ground.sample_world(x, z);
            for dy in [-1.0, 0.0, 1.0] {
                rim_chunks.push(chunk_of([x, h + dy, z]));
            }
        }
        rim_chunks.sort_unstable();
        rim_chunks.dedup();
        let water = crate::cave_water::CaveWater::generate(
            &caves,
            &ground,
            &crate::cave_water::CaveWaterParams::default(),
        );
        Self {
            caves,
            ground,
            colours,
            mask,
            rim,
            wall_chunks,
            rim_chunks,
            water,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The field of a ball of rock (negative inside) at `c` with radius `r`.
    fn ball_field(origin: [f32; 3], c: [f32; 3], r: f32) -> Vec<f32> {
        let n = SAMPLES as usize;
        let mut f = Vec::with_capacity(n * n * n);
        for iz in 0..n {
            for iy in 0..n {
                for ix in 0..n {
                    let p = [
                        origin[0] + ix as f32 * VOXEL_M,
                        origin[1] + iy as f32 * VOXEL_M,
                        origin[2] + iz as f32 * VOXEL_M,
                    ];
                    let d = ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2))
                        .sqrt();
                    f.push(d - r);
                }
            }
        }
        f
    }

    #[test]
    fn chunks_fit_together_with_no_gaps() {
        // A ball across the corner of 8 chunks: the welded mesh of the 8
        // chunks is closed. Each edge has exactly two triangles.
        let c = [CHUNK_M, CHUNK_M, CHUNK_M];
        let mut weld: HashMap<[i64; 3], usize> = HashMap::new();
        let mut tris: Vec<[usize; 3]> = Vec::new();
        for k in 0..8 {
            let key = [k & 1, (k >> 1) & 1, (k >> 2) & 1];
            let origin = chunk_origin(key);
            let raw = surface(&ball_field(origin, c, 11.3), origin);
            assert!(!raw.indices.is_empty());
            let ids: Vec<usize> = raw
                .positions
                .iter()
                .map(|p| {
                    let q = p.map(|v| (v * 1000.0).round() as i64);
                    let next = weld.len();
                    *weld.entry(q).or_insert(next)
                })
                .collect();
            for t in raw.indices.chunks_exact(3) {
                tris.push([ids[t[0] as usize], ids[t[1] as usize], ids[t[2] as usize]]);
            }
        }
        let mut edges: HashMap<(usize, usize), i32> = HashMap::new();
        for t in &tris {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                // A directed edge: a closed mesh with one winding has
                // each edge once in each direction.
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        for (&(a, b), &n) in &edges {
            assert_eq!(n, 1, "the edge {a}-{b} is in {n} triangles");
            assert_eq!(edges.get(&(b, a)), Some(&1), "the edge {a}-{b} has no twin");
        }
    }

    #[test]
    fn triangles_face_the_air() {
        // Clockwise seen from outside of the ball of rock: the face normal
        // from the winding (b - a) x (c - a) points into the rock in a
        // right-handed system, the opposite of the vertex normals.
        let origin = chunk_origin([0, 0, 0]);
        let c = [16.0, 16.0, 16.0];
        let raw = surface(&ball_field(origin, c, 9.0), origin);
        let mut agree = 0;
        for t in raw.indices.chunks_exact(3) {
            let [a, b, d] = [t[0], t[1], t[2]].map(|i| raw.positions[i as usize]);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let out = [a[0] - c[0], a[1] - c[1], a[2] - c[2]];
            if n[0] * out[0] + n[1] * out[1] + n[2] * out[2] < 0.0 {
                agree += 1;
            }
            // The vertex normal points out of the rock.
            let vn = raw.normals[t[0] as usize];
            assert!(vn[0] * out[0] + vn[1] * out[1] + vn[2] * out[2] > 0.0);
        }
        assert_eq!(agree, raw.indices.len() / 3);
    }

    #[test]
    fn empty_field_gives_no_mesh() {
        let n = (SAMPLES * SAMPLES * SAMPLES) as usize;
        assert!(surface(&vec![1.0; n], [0.0; 3]).indices.is_empty());
        assert!(surface(&vec![-1.0; n], [0.0; 3]).indices.is_empty());
    }

    #[test]
    fn rim_map_rings() {
        let size = 16;
        let mut mask = vec![0u8; size * size];
        mask[8 * size + 8] = 2;
        let rim = RimMap::new(&mask, size, 1.0, 2);
        // Sample (8, 8) is at world (0, 0).
        assert_eq!(rim.at(0.0, 0.0), 0);
        assert_eq!(rim.at(1.0, 0.0), 1);
        assert_eq!(rim.at(-2.0, 2.0), 2);
        assert_eq!(rim.at(3.0, 0.0), FAR);
        assert_eq!(rim.cells().count(), 25);
    }

    #[test]
    fn chunk_keys_and_distances() {
        assert_eq!(chunk_of([0.5, -0.5, 33.0]), [0, -1, 1]);
        assert_eq!(chunk_distance([0, 0, 0], [16.0, 16.0, 16.0]), 0.0);
        assert!((chunk_distance([0, 0, 0], [35.0, 16.0, 16.0]) - 3.0).abs() < 1e-5);
        assert_eq!(chunk_origin([1, 0, -1]), [31.0, -1.0, -33.0]);
    }
}

#[cfg(test)]
mod zone_tests {
    use super::*;
    use crate::caves::{CaveParams, Caves, MouthKind};
    use crate::highlands::{generate, HighlandsParams};
    use crate::smoke::SmokeParams;

    #[test]
    fn minerals_are_seeded_and_stay_in_the_dark() {
        let p = CaveMeshParams {
            mineral_chance: 1.0,
            mineral_patch_chance: 1.0,
            ..CaveMeshParams::default()
        };
        let a = mineral([3.0, -20.0, 7.0], 0.0, &p);
        assert_eq!(a, mineral([3.0, -20.0, 7.0], 0.0, &p));
        assert!(a[0] >= 0.0 && a[0] <= 1.0 && a[1] >= 0.0 && a[1] <= 1.0);
        // No glow where the sky shines.
        assert_eq!(mineral([3.0, -20.0, 7.0], 0.9, &p), [0.0, 0.0]);
        // With a share of 1 some point near by glows.
        let any = (0..40).any(|i| mineral([i as f32 * 0.7, -20.0, 7.0], 0.0, &p)[0] > 0.2);
        assert!(any);
        // With a share of 0 no point glows.
        let off = CaveMeshParams {
            mineral_chance: 0.0,
            ..p
        };
        assert_eq!(mineral([3.0, -20.0, 7.0], 0.0, &off), [0.0, 0.0]);
    }

    #[test]
    fn mouth_chunks_fill_the_hole_and_drop_the_far_ground() {
        let zone = generate(7, 512, 4.0, &HighlandsParams::default());
        let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
        let g = &zone.heights;
        let mask = caves.hole_mask(g, 2);
        let rim = RimMap::new(&mask, g.size, g.spacing, 2);
        let colours = zone.ground_colours();
        let params = CaveMeshParams::default();
        let input = ChunkInput {
            caves: &caves,
            ground: g,
            colours: &colours,
            rim: &rim,
            params: &params,
            water: None,
        };
        let mouth = caves
            .mouths()
            .find(|m| m.kind == MouthKind::Hillside)
            .unwrap();
        // The chunks around the mouth.
        let c = chunk_of(mouth.pos);
        let mut meshes = Vec::new();
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    meshes.push(build_chunk(&input, [c[0] + dx, c[1] + dy, c[2] + dz]));
                }
            }
        }
        assert!(meshes.iter().any(|m| m.has_rim), "no rim at the mouth");
        let tris: usize = meshes.iter().map(ChunkMesh::triangles).sum();
        assert!(tris > 100, "only {tris} triangles at the mouth");
        // Each kept vertex on the ground is near a mouth.
        for m in &meshes {
            for (p, n) in m.positions.iter().zip(&m.normals) {
                let h = g.sample_world(p[0], p[2]);
                if p[1] > h - params.ground_eps_m + params.rim_sink_m && n[1] > 0.2 {
                    assert!(rim.at(p[0], p[2]) <= rim.ring(), "ground at {p:?}");
                }
            }
        }
        // Each hole sample near the mouth has a mesh vertex near it.
        let half = g.size as f32 * 0.5;
        let mut holes = 0;
        for (i, &v) in mask.iter().enumerate() {
            if v != 2 {
                continue;
            }
            let x = ((i % g.size) as f32 - half) * g.spacing;
            let z = ((i / g.size) as f32 - half) * g.spacing;
            if (x - mouth.pos[0]).abs() > 30.0 || (z - mouth.pos[2]).abs() > 30.0 {
                continue;
            }
            holes += 1;
            let near = meshes
                .iter()
                .flat_map(|m| m.positions.iter())
                .any(|p| (p[0] - x).abs() <= g.spacing && (p[2] - z).abs() <= g.spacing);
            assert!(near, "no mesh at the hole sample ({x}, {z})");
        }
        assert!(holes > 0);
    }
}

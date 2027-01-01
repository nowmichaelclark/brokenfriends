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
//! mouths. One shared line (`crate::caves::mouths`, the edge value) cuts
//! the terrain there. The mesh follows the ground from the cave to the
//! line, with the normal and the colour of the terrain. Past the line it
//! goes on under the terrain and bends down (the skirt), so no crack and no
//! sky shows, also where a coarse ring of the terrain is off the ground.

use crate::cave_light::{crystal_look, BAKED_LIGHT_MAX};
use crate::caves::forms::Crystal;
use crate::caves::mouths::{along, porch_m, way_in, EdgeMap, CUT_M};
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
    /// The mesh lies this far under the ground at the line where the
    /// terrain is cut, in metres.
    pub rim_sink_m: f32,
    /// The skirt past the line goes down this far under the terrain.
    pub skirt_m: f32,
    /// How much the rock in the open light at a mouth takes the ground
    /// colour of its world (0 to 1).
    pub world_colour_part: f32,
    /// The colour of the cave rock (linear light).
    pub rock_colour: [f32; 3],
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
            rim_sink_m: 0.02,
            skirt_m: 2.0,
            world_colour_part: 0.85,
            rock_colour: [0.16, 0.085, 0.05],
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

/// The width of the ring of a [`RimMap`] around the cut samples, in samples:
/// the skirt of the cave mesh under the terrain ends inside it.
pub const RIM_RING: u8 = 5;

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
    /// The rock colours of the vertices (linear light). The alpha is the
    /// sky visibility (0 to 1).
    pub colours: Vec<[f32; 4]>,
    /// The colour of the ground above each vertex (linear light) and the
    /// depth of the vertex under the ground in metres. The shader mixes the
    /// ground colour and the rock colour for each pixel, so the edge of the
    /// ground follows the height and not the triangles.
    pub grounds: Vec<[f32; 4]>,
    /// The first UV is the glow of a mineral (0 to 1) and its hue (0 to
    /// 1). The shader does not use it for a texture.
    pub uvs: Vec<[f32; 2]>,
    /// The light that glowing water and crystals put on the rock (linear,
    /// divided by [`BAKED_LIGHT_MAX`]), and how much of the colour is the
    /// own colour of the form (1) and not of the rock family (0).
    pub baked: Vec<[f32; 4]>,
    /// The indices up to here are the walls (Surface Nets). The rest are
    /// the exact faces of broken rock, crystals and rimstone.
    pub wall_indices: usize,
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

/// The floor over a point that seems to be in the rock of a cave, as the wall
/// mesh has it. The mesh has a corner for each metre: it cuts a sharp ledge up
/// to 0.3 m under the true floor, and it has no shelf that is thinner than a
/// metre. The bear stands on the mesh. Gives the height of the point itself if
/// the mesh has air there.
pub fn mesh_floor(caves: &Caves, ground: &HeightMap, p: [f32; 3]) -> f32 {
    const N: usize = 7;
    let base = p.map(|v| (v / VOXEL_M).floor() - 2.0);
    let start = base.map(|v| v * VOXEL_M);
    let mut field = Vec::new();
    caves.fill_air(ground, start, VOXEL_M, [N; 3], &mut field);
    let value = |c: [usize; 3]| field[c[0] + N * (c[1] + N * c[2])];
    let corner = |c: [usize; 3]| {
        let k = crossing_centroid(&field, N, c.map(|v| v as u32));
        [0, 1, 2].map(|a| (base[a] + c[a] as f32 + k[a]) * VOXEL_M)
    };
    let long = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>();
    // The first face over the point: its height, and true if it is a floor.
    let mut first: Option<(f32, bool)> = None;
    for axis in 0..3 {
        let (s, t) = ((axis + 1) % 3, (axis + 2) % 3);
        for i in 0..N * N * N {
            let c = [i % N, i / N % N, i / (N * N)];
            if c[axis] + 1 >= N || c[s] == 0 || c[t] == 0 || c[s] + 1 >= N || c[t] + 1 >= N {
                continue;
            }
            let mut next = c;
            next[axis] += 1;
            let air_on = value(next) >= 0.0;
            if (value(c) >= 0.0) == air_on {
                continue;
            }
            // The four cells around the edge give one face of the mesh, cut
            // along its shorter way.
            let q = [(1, 1), (0, 1), (0, 0), (1, 0)].map(|(a, b)| {
                let mut k = c;
                k[s] -= a;
                k[t] -= b;
                corner(k)
            });
            let cut = if long(q[0], q[2]) < long(q[1], q[3]) {
                [[0, 1, 2], [0, 2, 3]]
            } else {
                [[0, 1, 3], [1, 2, 3]]
            };
            for tri in cut {
                let [a, b, c] = tri.map(|k: usize| q[k]);
                let area = (b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0]);
                if area.abs() < 1e-9 {
                    continue;
                }
                let u = ((p[0] - a[0]) * (c[2] - a[2]) - (p[2] - a[2]) * (c[0] - a[0])) / area;
                let v = ((b[0] - a[0]) * (p[2] - a[2]) - (b[2] - a[2]) * (p[0] - a[0])) / area;
                let y = a[1] + u * (b[1] - a[1]) + v * (c[1] - a[1]);
                if u < -1e-4 || v < -1e-4 || u + v > 1.0001 || y < p[1] {
                    continue;
                }
                if first.is_none_or(|f| y < f.0) {
                    first = Some((y, (area < 0.0) == air_on));
                }
            }
        }
    }
    match first {
        Some((y, true)) => y,
        _ => p[1],
    }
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
    pub edge: &'a EdgeMap,
    pub params: &'a CaveMeshParams,
    /// The water of the caves: the rock near it is damp, and glowing
    /// water lights it.
    pub water: Option<&'a crate::cave_water::CaveWater>,
}

impl ChunkInput<'_> {
    /// `true` if a planet made the caves, and not the recipe of a plain zone.
    fn made_by_a_planet(&self) -> bool {
        let halls = crate::caves::CaveKind::Halls;
        self.caves.systems.iter().any(|s| s.kind != halls)
    }
}

/// The skirt starts to bend down at this edge value: the cells of the
/// terrain that have no collision (a corner is cut) end before it.
const SKIRT_FROM_M: f32 = 1.6;
/// The skirt ends at this edge value.
const SKIRT_TO_M: f32 = 3.6;

/// How far the ground part of the mesh lies under the ground at an edge
/// value, in metres.
pub fn skirt_depth(edge: f32, p: &CaveMeshParams) -> f32 {
    let t = ((edge - SKIRT_FROM_M) / (SKIRT_TO_M - SKIRT_FROM_M)).clamp(0.0, 1.0);
    p.rim_sink_m + p.skirt_m * t * t
}

/// Where the ground bends, the triangles of the rim and those of the terrain
/// cut each other by a few centimetres, and the rim showed as pale patches. It
/// lies deeper there, in metres: nothing at the cut and on flat ground.
fn bend_sink(g: &HeightMap, pos: [f32; 3], edge: f32) -> f32 {
    let (x, z) = (pos[0], pos[2]);
    let h = 2.0 * g.sample_world(x, z);
    let e = g.spacing;
    let dx = (g.sample_world(x + e, z) + g.sample_world(x - e, z) - h).abs();
    let dz = (g.sample_world(x, z + e) + g.sample_world(x, z - e) - h).abs();
    // Past the first metre the terrain is there for sure. On a cliff the two cut
    // each other by more, and scraps of the rim lay on it.
    let far = smoothstep(1.0, 2.2, edge);
    let cap = 0.35 + 0.9 * far;
    ((0.5 + 0.4 * far) * dx.max(dz)).min(cap) * smoothstep(0.1, 1.0, edge)
}

fn smoothstep(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The normal of the terrain mesh at a place: the normals of the four
/// samples around it (`terrain_light.gdshader`), mixed.
fn terrain_normal(g: &HeightMap, x: f32, z: f32) -> [f32; 3] {
    let half = g.size as f32 * 0.5;
    let (fx, fz) = (x / g.spacing + half, z / g.spacing + half);
    let (ix, iz) = (fx.floor(), fz.floor());
    let (tx, tz) = (fx - ix, fz - iz);
    let mut n = [0.0f32; 3];
    for (dx, dz, w) in [
        (0, 0, (1.0 - tx) * (1.0 - tz)),
        (1, 0, tx * (1.0 - tz)),
        (0, 1, (1.0 - tx) * tz),
        (1, 1, tx * tz),
    ] {
        let (cx, cz) = (ix as isize + dx, iz as isize + dz);
        let h = g.get(cx, cz);
        let v = unit([h - g.get(cx + 1, cz), g.spacing, h - g.get(cx, cz + 1)]);
        for k in 0..3 {
            n[k] += v[k] * w;
        }
    }
    unit(n)
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    v.map(|c| c / l)
}

/// The rock over a cave is at least this thick in the mesh, in metres, from a
/// few metres beside a mouth. A cave that ended less than a voxel behind a
/// cliff had a hole there, and the back of the cliff shows nothing.
const MESH_CRUST_M: f32 = 1.8;

/// Fills the air that comes nearer to the ground than [`MESH_CRUST_M`] away
/// from the mouths.
fn keep_the_crust(input: &ChunkInput, start: [f32; 3], m: usize, field: &mut [f32]) {
    /// No ground is steeper than this for the crust.
    const STEEP: f32 = 8.0;
    /// So many samples past the ring of a mouth the crust has all of it.
    const EASE: f32 = 4.0;
    if !input.made_by_a_planet() {
        return;
    }
    // Two samples more on each side, for the ground beside a column.
    let w = m + 4;
    let g = input.ground;
    let at = |i: usize, axis: usize| start[axis] + (i as f32 - 2.0) * VOXEL_M;
    let high: Vec<f32> = (0..w * w)
        .map(|i| g.sample_world(at(i % w, 0), at(i / w, 2)))
        .collect();
    let beside: Vec<(isize, f32)> = (-2..=2isize)
        .flat_map(|z| (-2..=2isize).map(move |x| (x, z)))
        .filter(|&(x, z)| (x, z) != (0, 0))
        .map(|(x, z)| {
            let far = ((x * x + z * z) as f32).sqrt() * VOXEL_M;
            (z * w as isize + x, far)
        })
        .collect();
    let top = start[1] + (m - 1) as f32 * VOXEL_M;
    for z in 0..m {
        for x in 0..m {
            let k = (z + 2) * w + x + 2;
            if high[k] - top > MESH_CRUST_M * STEEP || high[k] < start[1] {
                continue;
            }
            let d = input.rim.at(at(x + 2, 0), at(z + 2, 2));
            if d <= input.rim.ring() {
                continue;
            }
            let part = (f32::from(d - input.rim.ring()) / EASE).min(1.0);
            let crust = MESH_CRUST_M * part;
            let a = (high[k + 1] - high[k - 1]) * 0.5 / VOXEL_M;
            let b = (high[k + w] - high[k - w]) * 0.5 / VOXEL_M;
            let lean = (1.0 + a * a + b * b).sqrt().min(STEEP);
            for y in 0..m {
                let y_m = start[1] + y as f32 * VOXEL_M;
                let deep = high[k] - y_m;
                if deep <= 0.0 {
                    break;
                }
                let v = &mut field[x + m * (y + m * z)];
                if *v <= -crust {
                    continue;
                }
                // The way to the face of a cliff beside this column.
                let out = beside.iter().fold(deep / lean, |out, &(o, far)| {
                    let h = high[(k as isize + o) as usize];
                    if h < y_m {
                        out.min(far * deep / (high[k] - h))
                    } else {
                        out
                    }
                });
                *v = v.min(out - crust);
            }
        }
    }
}

/// Makes the mesh of one chunk. It runs on a worker thread.
pub fn build_chunk(input: &ChunkInput, key: ChunkKey) -> ChunkMesh {
    let origin = chunk_origin(key);
    let mut big = Vec::new();
    let n = SAMPLES as usize;
    // More samples on each side, so the saddle test of each sample sees
    // all its neighbours, in this chunk and in the next one.
    let m = n + 2 * SADDLE_RINGS;
    let start = origin.map(|o| o - SADDLE_RINGS as f32 * VOXEL_M);
    input
        .caves
        .fill_air(input.ground, start, VOXEL_M, [m, m, m], &mut big);
    keep_the_crust(input, start, m, &mut big);
    let field = split_saddles(&big, m);
    let raw = surface(&field, origin);
    let mut out = apply_ground_rules(input, key, &raw);
    out.wall_indices = out.indices.len();
    join_skins(&mut out);
    crate::cave_stones::add(input, &mut out);
    shade_behind_crystals(input, key, &mut out);
    add_crystals(input, key, &mut out);
    add_gours(input, key, &mut out);
    out
}

/// The side of one square of the rimstone mesh. A dam is about half a
/// metre thick, too thin for the voxels.
pub(crate) const GOUR_CELL_M: f32 = 0.45;

/// Adds the squares of the rimstone terraces whose middle is in the chunk.
/// The sheet goes on a little into the rock around it.
fn add_gours(input: &ChunkInput, key: ChunkKey, out: &mut ChunkMesh) {
    let lo = chunk_origin(key);
    for g in input.caves.systems.iter().flat_map(|s| &s.extra.gours) {
        let far = g.far_m();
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
    out.grounds.push([c[0], c[1], c[2], ALL_ROCK_M]);
    out.uvs.push([0.0, 0.0]);
    out.baked.push(baked(input, pos, nrm, 1.0));
}

/// The most light a crystal takes from the lamps around, stored as
/// `ChunkMesh::baked`.
const CRYSTAL_LIT_MAX: f32 = 0.12;

/// How far from its foot a crystal leaves the rock, in metres.
fn leaves_rock(caves: &Caves, c: &Crystal) -> f32 {
    (0..60)
        .map(|k| k as f32 * 0.25)
        .find(|t| caves.wall_value([0, 1, 2].map(|i| c.foot[i] + c.dir[i] * t)) <= 0.0)
        .unwrap_or(0.0)
        .min(c.len_m * 0.8)
}

/// Makes the rock dark round the place where a crystal leaves it, and the
/// crystal is dark there too, as in the corner of a room. Without this, a
/// group on a far wall that points at the eye seemed to hang in the air.
fn shade_behind_crystals(input: &ChunkInput, key: ChunkKey, out: &mut ChunkMesh) {
    let lo = chunk_origin(key);
    // The darkest one counts: a group of crystals was a black hole.
    let mut dark = vec![1.0f32; out.positions.len()];
    for c in input.caves.systems.iter().flat_map(|s| &s.extra.crystals) {
        let reach = 2.2 * c.radius_m + 1.2;
        let far = reach + c.len_m;
        if (0..3).any(|a| c.foot[a] + far < lo[a] || c.foot[a] - far > lo[a] + CHUNK_M + VOXEL_M) {
            continue;
        }
        let t = leaves_rock(input.caves, c);
        let at = [0, 1, 2].map(|i| c.foot[i] + c.dir[i] * t);
        for (k, p) in out.positions.iter().enumerate() {
            let d =
                ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2) + (p[2] - at[2]).powi(2)).sqrt();
            if d < reach {
                dark[k] = dark[k].min(1.0 - 0.6 * smoothstep(reach, 0.8 * c.radius_m, d));
            }
        }
    }
    for (k, f) in dark.into_iter().enumerate().filter(|(_, f)| *f < 1.0) {
        for v in out.colours[k][..3].iter_mut().chain(&mut out.baked[k][..3]) {
            *v *= f;
        }
    }
}

/// How light a crystal is where it leaves the rock (its point is 1).
const CRYSTAL_ROOT: f32 = 0.22;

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
            let out_m = leaves_rock(input.caves, c);
            for (tri, n) in c.faces() {
                for p in tri {
                    // The light is in the crystal: more toward the point.
                    let v = [p[0] - c.foot[0], p[1] - c.foot[1], p[2] - c.foot[2]];
                    let along = v[0] * c.dir[0] + v[1] * c.dir[1] + v[2] * c.dir[2];
                    let k = CRYSTAL_ROOT
                        + (1.0 - CRYSTAL_ROOT) * (along - out_m) / (c.len_m * 0.9 - out_m);
                    let k = k.clamp(0.0, 1.0);
                    // The light of the crystals around, with a soft limit:
                    // without it a group of big crystals was a white patch.
                    let near = baked(input, p, n, 1.0);
                    let near = [0, 1, 2].map(|i| near[i] * 0.35 * colour[i].max(0.3));
                    let top = near[0].max(near[1]).max(near[2]);
                    let near = near.map(|v| v / (1.0 + top / CRYSTAL_LIT_MAX));
                    let own = glow * k * k * 0.32 / BAKED_LIGHT_MAX;
                    out.indices.push(out.positions.len() as u32);
                    out.positions.push(p);
                    out.normals.push(n);
                    let c2 = colour.map(|v| v * (0.1 + 0.9 * k));
                    out.colours.push([c2[0], c2[1], c2[2], sky]);
                    out.grounds.push([c2[0], c2[1], c2[2], ALL_ROCK_M]);
                    // A hue over 1 tells the shader that this is a crystal.
                    out.uvs.push([0.0, 2.0]);
                    out.baked.push([
                        near[0] + own * colour[0],
                        near[1] + own * colour[1],
                        near[2] + own * colour[2],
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

/// The rings of samples around a chunk that the saddle test reads. Each
/// pass needs one more.
pub const SADDLE_RINGS: usize = 3;
/// The most passes of the saddle test after those, inside the chunk only.
const OWN_PASSES: usize = 5;

/// Takes a field of `m`³ samples and gives the inner samples, without the
/// `SADDLE_RINGS` on each side, with the saddles split. A voxel face whose
/// corners change sign around it (air, rock, air, rock) makes Surface Nets
/// put four triangles on one edge: two sheets that touch (the audit rule
/// `cave_double_face`).
///
/// The air corner that is nearest to the surface becomes rock, so no wall
/// opens. A change can make a new saddle beside it, so the next pass looks
/// again. (Before, one pass changed any corner: that left up to 13 for each
/// zone.) A sample depends on its near neighbours only, so two chunks agree.
pub fn split_saddles(big: &[f32], m: usize) -> Vec<f32> {
    let mut v = big.to_vec();
    let at = |x: usize, y: usize, z: usize| x + m * (y + m * z);
    // The three directions of a face: the steps to its corners, in order.
    let (dx, dy, dz) = (1, m, m * m);
    let faces = [
        [0, dx, dx + dy, dy],
        [0, dx, dx + dz, dz],
        [0, dy, dy + dz, dz],
    ];
    // The samples that no other chunk has: a chain of saddles can go on
    // there after the passes that all chunks share.
    let own = SADDLE_RINGS + 2..(m - SADDLE_RINGS).saturating_sub(2);
    for pass in 0..SADDLE_RINGS + OWN_PASSES {
        let mut flip: Vec<usize> = Vec::new();
        for z in 0..m {
            for y in 0..m {
                for x in 0..m {
                    let i = at(x, y, z);
                    let fits = [
                        x + 1 < m && y + 1 < m,
                        x + 1 < m && z + 1 < m,
                        y + 1 < m && z + 1 < m,
                    ];
                    for (f, _) in faces.iter().zip(fits).filter(|q| q.1) {
                        let c = f.map(|d| v[i + d]);
                        let s = c.map(|a| a >= 0.0);
                        if s[0] != s[2] || s[1] != s[3] || s[0] == s[1] {
                            continue;
                        }
                        let k = (0..4)
                            .filter(|&k| s[k])
                            .min_by(|&a, &b| c[a].abs().total_cmp(&c[b].abs()))
                            .unwrap_or(0);
                        flip.push(i + f[k]);
                    }
                }
            }
        }
        if pass >= SADDLE_RINGS {
            flip.retain(|i| {
                [i % m, i / m % m, i / m / m]
                    .iter()
                    .all(|q| own.contains(q))
            });
        }
        flip.sort_unstable();
        flip.dedup();
        if flip.is_empty() {
            break;
        }
        for i in flip {
            // An exact 0 counts as air: its rock value is just under 0.
            v[i] = if v[i] == 0.0 { -1e-6 } else { -v[i] };
        }
    }
    let r = SADDLE_RINGS;
    let n = m - 2 * r;
    let mut out = Vec::with_capacity(n * n * n);
    for z in r..r + n {
        for y in r..r + n {
            out.extend_from_slice(&v[at(r, y, z)..at(r + n, y, z)]);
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

/// The rock at the edge of a mouth shows as if it were this deep, in
/// metres (`ChunkMesh::grounds`).
const BARE_LIP_M: f32 = 2.0;
/// The light of a lip goes over into the light of the wall down to this depth
/// under the ground, in metres.
const ROUND_LIP_M: f32 = 2.6;
/// How far beside a rim vertex the open air of a lip is looked for, in metres.
const LIP_LOOK_M: f32 = 2.2;

/// At this depth under the ground (in metres) and deeper, a vertex has only
/// the rock colour. The largest depth in [`ChunkMesh::grounds`].
pub const ALL_ROCK_M: f32 = 4.0;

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
        // sunlit cliff shows inside a cave as a pale sheet. The far walls
        // have no rock forms: with them in the test, the floor under each
        // wide form was a hole that showed the sky.
        if input.caves.far_value(pos) > FAR_VOXEL_M {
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
        let c = rock_look(input.caves, input.ground, pos, nrm, p);
        remap[i] = out.positions.len() as u32;
        out.positions.push(back);
        out.normals.push(nrm);
        out.colours.push([c[0], c[1], c[2], sky]);
        out.grounds.push([c[0], c[1], c[2], ALL_ROCK_M]);
        // No minerals: at 4 m a glow would be a large flat patch.
        out.uvs.push(with_skin(input.caves, pos, [0.0, 0.0]));
        let own = rock_side(input.caves, pos, own_colour(input.caves, pos).is_some());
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

/// What the shader has to know of the rock of a vertex: 1 for a form with its
/// own colour, 0.4 for the other rock of a planet.
fn rock_side(caves: &Caves, pos: [f32; 3], own: bool) -> f32 {
    let other = |w: &crate::caves::grain::GrainWorld| w.geology.contact_m(pos[0], pos[2]) > 0.0;
    if own {
        1.0
    } else if caves.grain.as_ref().is_some_and(other) {
        0.4
    } else {
        0.0
    }
}

/// A few corners with another skin than all those round them (where a second cave
/// comes just as near) were a tile of another colour on the floor. They get the
/// skin that most of their neighbours have.
fn join_skins(out: &mut ChunkMesh) {
    let first = out.uvs.first().map_or(0.0, |u| u[1]);
    if out.uvs.iter().all(|u| u[1] == first) {
        return;
    }
    for _ in 0..4 {
        // For each corner: a skin, and how many more corners have it than not.
        // The count of Boyer and Moore: a true majority always stays.
        let mut most: Vec<(f32, i32)> = vec![(0.0, 0); out.uvs.len()];
        for t in out.indices.chunks_exact(3) {
            for k in 0..3 {
                let (a, skin) = (t[k] as usize, out.uvs[t[(k + 1) % 3] as usize][1]);
                let m = &mut most[a];
                if m.1 == 0 {
                    *m = (skin, 1);
                } else if m.0 == skin {
                    m.1 += 1;
                } else {
                    m.1 -= 1;
                }
            }
        }
        for (uv, (skin, n)) in out.uvs.iter_mut().zip(most) {
            if n >= 2 {
                uv[1] = skin;
            }
        }
    }
}

/// Puts the skin of the wall beside the hue of a mineral: under 0, the whole
/// part is -1 less the skin, and the rest is 0.4 for the second hue. Only on a
/// planet: the plain caves have one skin.
fn with_skin(caves: &Caves, pos: [f32; 3], [glow, hue]: [f32; 2]) -> [f32; 2] {
    if caves.grain.is_none() {
        return [glow, hue];
    }
    let skin = caves.kind_at(pos).map_or(0, |k| k.skin());
    let second = if hue >= 0.5 { 0.4 } else { 0.1 };
    [glow, -(1.0 + skin as f32 + second)]
}

/// Gives the rock colour of a cave vertex: the colour of its rock layer,
/// a little darker in the folds of the rough rock, and darker in a crack
/// or a corner, where the rock around hides the light.
pub fn rock_look(
    caves: &Caves,
    ground: &HeightMap,
    pos: [f32; 3],
    nrm: [f32; 3],
    p: &CaveMeshParams,
) -> [f32; 3] {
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
    // On a planet the shader draws the beds: only the shade comes from here.
    let (wall, ridge) = match caves.grain {
        Some(_) => (p.rock_colour, 0.6),
        None => (wall, ridge),
    };
    let base = own_colour(caves, pos)
        .unwrap_or([0, 1, 2].map(|k| wall[k] + (p.rock_colour[k] - wall[k]) * flat * 0.8));
    let fold = 0.88 + 0.12 * ridge;
    // The open air along the normal at 1.5 m and 4 m (1: all open). The
    // open air over the ground counts too: without it the lip of a mouth
    // was dark, with teeth (S-253).
    let open = [1.5_f32, 4.0]
        .iter()
        .map(|&d| {
            let q = [
                pos[0] + nrm[0] * d,
                pos[1] + nrm[1] * d,
                pos[2] + nrm[2] * d,
            ];
            (caves.air_value(ground, q) / d).clamp(0.0, 1.0)
        })
        .sum::<f32>()
        * 0.5;
    // Between the ledges of a planet one vertex in a notch made a black blot.
    let open = match caves.grain {
        Some(_) => 0.42 + 0.58 * open,
        None => open,
    };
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

/// The surface of the ground is never farther than this under the lowest
/// ground beside it, in metres.
const GROUND_REACH_M: f32 = 2.0;

/// Tells if a corner of the voxel at `pos` is in cave air. The step of a hard
/// rock can put a vertex on the face between two voxels: then both count.
fn cell_has_cave(caves: &Caves, pos: [f32; 3]) -> bool {
    let near = if caves.grain.is_some() { 0.02 } else { 0.0 };
    let from = pos.map(|v| (v / VOXEL_M - near).floor() as i32);
    let to = pos.map(|v| (v / VOXEL_M + near).floor() as i32 + 1);
    let air =
        |x: i32, y: i32, z: i32| caves.wall_value([x, y, z].map(|v| v as f32 * VOXEL_M)) < 0.0;
    (from[2]..=to[2]).any(|z| (from[1]..=to[1]).any(|y| (from[0]..=to[0]).any(|x| air(x, y, z))))
}

/// Keeps the ground part of a raw mesh only near the mouths, joins it to
/// the terrain and gives the colours.
pub fn apply_ground_rules(input: &ChunkInput, key: ChunkKey, raw: &RawMesh) -> ChunkMesh {
    let p = input.params;
    let g = input.ground;
    let size = g.size;
    let half = size as f32 * 0.5;
    // The colour map, mixed as the texture filter of the terrain does.
    let colour_at = |x: f32, z: f32| -> [f32; 3] {
        if input.colours.len() != size * size {
            return p.rock_colour;
        }
        let top = size as f32 - 1.001;
        let fx = (x / g.spacing + half).clamp(0.0, top);
        let fz = (z / g.spacing + half).clamp(0.0, top);
        let (ix, iz) = (fx as usize, fz as usize);
        let (tx, tz) = (fx - ix as f32, fz - iz as f32);
        let get =
            |x: usize, z: usize| input.colours[z * size + x].map(|c| linear(c as f32 / 255.0));
        let c = [
            get(ix, iz),
            get(ix + 1, iz),
            get(ix, iz + 1),
            get(ix + 1, iz + 1),
        ];
        let w = [
            (1.0 - tx) * (1.0 - tz),
            tx * (1.0 - tz),
            (1.0 - tx) * tz,
            tx * tz,
        ];
        [0, 1, 2].map(|k| (0..4).map(|i| c[i][k] * w[i]).sum())
    };
    let ring = input.rim.ring();
    let mut out = ChunkMesh {
        key,
        ..ChunkMesh::default()
    };
    let planet = input.made_by_a_planet();
    // The new index of each raw vertex, or `u32::MAX` if it is left out.
    let mut remap = vec![u32::MAX; raw.positions.len()];
    for (i, (&pos, &nrm)) in raw.positions.iter().zip(&raw.normals).enumerate() {
        let h = g.sample_world(pos[0], pos[2]);
        let near_ground = pos[1] > h - p.ground_eps_m;
        let d = input.rim.at(pos[0], pos[2]);
        // Away from the rims, all of the ground surface goes, also where
        // the ground is steep: the terrain draws it. (Before the cave
        // rework, the steep parts stayed and made open edges in the
        // chunks around a shaft.)
        if near_ground && d > ring {
            continue;
        }
        // The distance to the cave air. A vertex in the rock of the cave
        // field is ground surface, not cave wall, however steep the
        // ground is. But a vertex of a thin cave wall can also lie a little
        // in the rock. So the vertex goes only if its cell has no cave air
        // at all: without this test, thin walls deep in the rock got
        // pinholes (the audit rule `cave_open_edge`).
        // Deep under the ground there is no ground surface at all.
        let rock = input.caves.wall_value(pos);
        let deep = pos[1] < h - GROUND_REACH_M && {
            // On a cliff the surface is near the lowest ground beside it.
            let e = 1.5;
            let low = [[e, 0.0], [-e, 0.0], [0.0, e], [0.0, -e]]
                .iter()
                .map(|o| g.sample_world(pos[0] + o[0], pos[2] + o[1]))
                .fold(h, f32::min);
            pos[1] < low - GROUND_REACH_M
        };
        if d > ring && !deep && rock > p.ground_eps_m && !cell_has_cave(input.caves, pos) {
            continue;
        }
        // The part of the ground in this vertex: 0 on the lip and the
        // walls, 1 from about a metre into the rock.
        // Not the wall of a cave deep under a mouth: a corner of a hard rock
        // can have a high value there too, and it was pulled up to the ground.
        let flat = if d > ring || deep {
            0.0
        } else {
            smoothstep(0.35, CUT_M * 0.85, rock)
        };
        let on_ground = flat > 0.5;
        let edge = input.edge.at(pos[0], pos[2]);
        if on_ground && edge >= SKIRT_TO_M {
            continue;
        }
        let at = pos;
        let (mut pos, mut nrm) = (pos, nrm);
        if flat > 0.0 {
            out.has_rim = true;
            let deep = skirt_depth(edge, p) + if planet { bend_sink(g, pos, edge) } else { 0.0 };
            pos[1] += (h - deep - pos[1]) * flat;
            let n = terrain_normal(g, pos[0], pos[2]);
            nrm = unit([0, 1, 2].map(|k| nrm[k] + (n[k] - nrm[k]) * flat));
        }
        // Beside a mouth no corner stands over the terrain, which draws the
        // ground there: it showed as a step.
        if planet && !deep && d >= 1 && d <= ring {
            // Right on the ground it showed as a dark scrap.
            let under = 0.3 * smoothstep(1.0, 2.2, input.edge.at(pos[0], pos[2]));
            pos[1] = pos[1].min(g.sample_world(pos[0], pos[2]) - under);
        }
        let sky = if on_ground {
            1.0
        } else {
            // A probe can end in the rock on the other side of a crack and
            // read 0 (a dark fleck), so near the ground it is the best of
            // three.
            let probes: &[f32] = if h - pos[1] < 12.0 {
                &[1.0, 2.0, 3.0]
            } else {
                &[1.0]
            };
            let s = probes
                .iter()
                .map(|k| {
                    let d = p.sky_probe_m * k;
                    input
                        .caves
                        .sky_visibility(g, [0, 1, 2].map(|i| pos[i] + nrm[i] * d))
                })
                .fold(0.0, f32::max);
            // In a sharp corner the normal points into the rock, and the vertex
            // was a black blot on a lit wall: look for the air on each side.
            let s = if planet && s == 0.0 {
                (0..6)
                    .map(|i| {
                        let mut q = pos;
                        q[i / 2] += if i % 2 == 0 { 1.0 } else { -1.0 };
                        if q[1] < g.sample_world(q[0], q[2]) {
                            input.caves.sky_visibility(g, q)
                        } else {
                            0.0
                        }
                    })
                    .fold(0.0, f32::max)
            } else {
                s
            };
            s + (1.0 - s) * flat
        };
        // The light goes over a lip as over a worn round edge. With the true
        // normals it changed from full sun to shade in one triangle, and the
        // triangles showed as a row of teeth.
        let round = 1.0 - smoothstep(0.0, ROUND_LIP_M, h - pos[1]);
        let round_nrm = if d <= ring && round > 0.0 {
            let n = terrain_normal(g, pos[0], pos[2]);
            unit([0, 1, 2].map(|k| nrm[k] + (n[k] - nrm[k]) * 0.8 * round))
        } else {
            nrm
        };
        let sky = if d <= ring {
            sky + (1.0 - sky) * round
        } else {
            sky
        };
        let mut top = colour_at(pos[0], pos[2]);
        // The map has one colour for each metre of the plan, so on a wall its
        // patches ran down in upright stripes. A wall takes the mean round it.
        let steep = (1.0 - smoothstep(0.35, 0.75, nrm[1])) * smoothstep(0.4, 2.0, h - pos[1]);
        if steep > 0.0 && input.caves.grain.is_some() {
            const STEPS: [f32; 3] = [-3.5, 0.0, 3.5];
            let mut mean = [0.0; 3];
            for (dx, dz) in STEPS.iter().flat_map(|x| STEPS.map(|z| (*x, z))) {
                let c = colour_at(pos[0] + dx, pos[2] + dz);
                mean = [0, 1, 2].map(|k| mean[k] + c[k] / 9.0);
            }
            top = [0, 1, 2].map(|k| top[k] + (mean[k] - top[k]) * steep);
        }
        let c = if on_ground {
            p.rock_colour
        } else {
            rock_look(input.caves, input.ground, pos, nrm, p)
        };
        // Rock in the open light has the colour of its world: the ground
        // colour above it, a little darker, with the tone of the rock.
        // Deep in the cave the rock has its own colours.
        let t = smoothstep(0.1, 0.8, sky) * p.world_colour_part.clamp(0.0, 1.0);
        let grey = |c: [f32; 3]| 0.3 * c[0] + 0.55 * c[1] + 0.15 * c[2];
        let tone = 0.8 * (grey(c) / grey(p.rock_colour).max(1e-3)).clamp(0.7, 1.3);
        let mut c = [0, 1, 2].map(|k| c[k] + (top[k] * tone - c[k]) * t);
        // The rock at the water is damp: darker, up to half a metre over it.
        if let Some(w) = input.water.filter(|_| !on_ground) {
            let damp = w.damp(pos);
            c = c.map(|v| v * (1.0 - 0.5 * damp));
        }
        remap[i] = out.positions.len() as u32;
        out.positions.push(pos);
        out.normals.push(round_nrm);
        out.colours.push([c[0], c[1], c[2], sky]);
        // The lip is bare rock: the wear at the edge takes the soil away.
        // So the crease of the lip lies in one colour, and the line of the
        // soil is out on the even ground, where the mesh is smooth.
        let bare = if d > ring {
            0.0
        } else {
            let near = (1.0 - rock.max(0.0) / 1.2).max(0.0);
            // A lip has open air close beside it and lower down. A floor
            // that runs out level into the ground has none: it keeps the
            // ground colour, or its meeting line shows.
            let lip = if near > 0.0 {
                let c = |q: [f32; 3]| input.caves.cave_value(q);
                let to_air = unit([0, 1, 2].map(|k| {
                    let (mut a, mut b) = (at, at);
                    a[k] -= 0.5;
                    b[k] += 0.5;
                    c(a) - c(b)
                }));
                let beside = [
                    at[0] + to_air[0] * LIP_LOOK_M,
                    at[1] - 1.2,
                    at[2] + to_air[2] * LIP_LOOK_M,
                ];
                smoothstep(-0.2, 0.6, -c(beside))
            } else {
                0.0
            };
            BARE_LIP_M * near * lip
        };
        let depth = ((h - pos[1]) * (1.0 - flat))
            .max(bare)
            .clamp(0.0, ALL_ROCK_M);
        out.grounds.push([top[0], top[1], top[2], depth]);
        // Minerals grow on walls and roofs, not on the floor.
        let own = if on_ground {
            None
        } else {
            own_colour(input.caves, pos)
        };
        let glow = if nrm[1] > 0.6 || own.is_some() {
            [0.0, 0.0]
        } else {
            mineral(pos, sky, p)
        };
        out.uvs.push(with_skin(input.caves, pos, glow));
        out.baked.push(baked(
            input,
            pos,
            nrm,
            rock_side(input.caves, pos, own.is_some()),
        ));
    }
    out.indices.reserve(raw.indices.len());
    for tri in raw.indices.chunks_exact(3) {
        let t = [
            remap[tri[0] as usize],
            remap[tri[1] as usize],
            remap[tri[2] as usize],
        ];
        if t.contains(&u32::MAX) {
            continue;
        }
        // The step of a hard rock can put two corners on one place, on the
        // side of a voxel: that triangle has no area, and nobody sees it.
        let q = t.map(|i| out.positions[i as usize].map(|v| (v * 1000.0).round() as i32));
        if planet && (q[0] == q[1] || q[1] == q[2] || q[2] == q[0]) {
            continue;
        }
        out.indices.extend(t);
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
    /// The edge value of the ground at the mouths: the line that cuts it.
    pub edge: EdgeMap,
    /// The hole mask of the terrain: 1 for each sample that is cut.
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
    /// Makes the data.
    pub fn new(caves: Caves, ground: HeightMap, colours: Vec<[u8; 3]>) -> Self {
        let edge = EdgeMap::new(&caves, &ground);
        let mask = edge.mask();
        let rim = RimMap::new(&mask, ground.size, ground.spacing, RIM_RING);
        let wall_chunks = caves.wall_blocks(CHUNK_M);
        let mut rim_chunks: Vec<ChunkKey> = Vec::new();
        for (x, z) in rim.cells() {
            // The ground of the cells around the sample, and the skirt.
            let s = ground.spacing;
            let near = [(0.0, 0.0), (s, 0.0), (-s, 0.0), (0.0, s), (0.0, -s)]
                .map(|(dx, dz)| ground.sample_world(x + dx, z + dz));
            let lo = near.iter().copied().fold(f32::INFINITY, f32::min) - 3.0;
            let hi = near.iter().copied().fold(f32::NEG_INFINITY, f32::max) + 1.0;
            for ky in chunk_of([x, lo, z])[1]..=chunk_of([x, hi, z])[1] {
                let k = chunk_of([x, lo, z]);
                rim_chunks.push([k[0], ky, k[2]]);
            }
        }
        // The first part of the way in: an eye far away sees it too.
        for sys in &caves.systems {
            for m in &sys.mouths {
                let way = way_in(sys, m);
                let mut s = 0.0;
                while s <= porch_m(m.radius_m) + 2.0 {
                    let Some((c, _, r)) = along(&way, s) else {
                        break;
                    };
                    let (lo, hi) = (
                        chunk_of(c.map(|v| v - r - 2.0)),
                        chunk_of(c.map(|v| v + r + 2.0)),
                    );
                    for z in lo[2]..=hi[2] {
                        for y in lo[1]..=hi[1] {
                            for x in lo[0]..=hi[0] {
                                if wall_chunks.binary_search(&[x, y, z]).is_ok() {
                                    rim_chunks.push([x, y, z]);
                                }
                            }
                        }
                    }
                    s += 4.0;
                }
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
            edge,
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

    /// Random fields have many saddles. The split leaves few, and it never
    /// opens a wall: no rock sample becomes air.
    #[test]
    fn split_saddles_only_adds_rock() {
        let (n, m) = (12, 12 + 2 * SADDLE_RINGS);
        let big: Vec<f32> = (0..m * m * m)
            .map(|i| crate::noise::hash01(i as i32, 5, 9) - 0.5)
            .collect();
        let small = split_saddles(&big, m);
        assert_eq!(small.len(), n * n * n);
        let mut changed = 0;
        for (i, v) in small.iter().enumerate() {
            let at = [i % n, i / n % n, i / n / n].map(|q| q + SADDLE_RINGS);
            let old = big[at[0] + m * (at[1] + m * at[2])];
            if (old < 0.0) != (*v < 0.0) {
                changed += 1;
                assert!(old >= 0.0, "a rock sample became air");
            }
        }
        assert!(changed > 0);
    }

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
    fn the_far_walls_have_no_hole() {
        // An edge with one triangle is the edge of a hole. The mesh may end
        // only at the sides of its chunk and near the ground.
        let mut edges_seen = 0;
        for seed in [1, 404] {
            let zone = generate(seed, 512, 4.0, &HighlandsParams::default());
            let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
            let g = &zone.heights;
            let edge = EdgeMap::new(&caves, g);
            let rim = RimMap::new(&edge.mask(), g.size, g.spacing, RIM_RING);
            let params = CaveMeshParams::default();
            let input = ChunkInput {
                caves: &caves,
                ground: g,
                colours: &[],
                rim: &rim,
                edge: &edge,
                params: &params,
                water: None,
            };
            for key in far_chunks(&caves, 120.0) {
                let m = build_far_chunk(&input, key, 0.0);
                let mut edges = std::collections::HashMap::new();
                for t in m.indices.chunks_exact(3) {
                    for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                        *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                    }
                }
                edges_seen += edges.len();
                for (&(a, b), &n) in &edges {
                    if n != 1 {
                        continue;
                    }
                    let inside = [a, b].iter().all(|&i| {
                        let p = m.positions[i as usize];
                        let mid = far_chunk_centre(key);
                        (0..3).all(|k| (p[k] - mid[k]).abs() < FAR_CHUNK_M * 0.5 - FAR_VOXEL_M)
                            && p[1] < g.sample_world(p[0], p[2]) - 6.0 * FAR_VOXEL_M
                    });
                    let p = m.positions[a as usize];
                    assert!(!inside, "seed {seed}: a hole in the far wall at {p:?}");
                }
            }
        }
        assert!(edges_seen > 1000, "only {edges_seen} edges");
    }

    #[test]
    fn mouth_chunks_fill_the_hole_and_drop_the_far_ground() {
        let zone = generate(7, 512, 4.0, &HighlandsParams::default());
        let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
        let g = &zone.heights;
        let mask = caves.hole_mask(g, 2);
        let edge = EdgeMap::new(&caves, g);
        let rim = RimMap::new(&edge.mask(), g.size, g.spacing, RIM_RING);
        let colours = zone.ground_colours();
        let params = CaveMeshParams::default();
        let input = ChunkInput {
            caves: &caves,
            ground: g,
            colours: &colours,
            rim: &rim,
            edge: &edge,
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

    /// `mesh_floor` finds the floor of the mesh over a point in the rock, and
    /// knows a point in the air.
    #[test]
    fn mesh_floor_is_the_floor_of_the_mesh() {
        let zone = generate(1, 512, 4.0, &HighlandsParams::default());
        let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
        let g = &zone.heights;
        let edge = EdgeMap::new(&caves, g);
        let rim = RimMap::new(&edge.mask(), g.size, g.spacing, RIM_RING);
        let params = CaveMeshParams::default();
        let input = ChunkInput {
            caves: &caves,
            ground: g,
            colours: &[],
            rim: &rim,
            edge: &edge,
            params: &params,
            water: None,
        };
        let (mut same, mut all) = (0, 0);
        for sys in caves.systems.iter().take(3) {
            for c in sys.chambers().take(4) {
                let room = sys.nodes[c];
                let middle = [room.pos[0], room.floor_y + 1.5, room.pos[2]];
                let key = middle.map(|v| (v / CHUNK_M).floor() as i32);
                let mesh = build_chunk(&input, key);
                for i in 0..100 {
                    let x = key[0] as f32 * CHUNK_M + 1.5 + (i % 10) as f32 * 2.9;
                    let z = key[2] as f32 * CHUNK_M + 1.5 + (i / 10) as f32 * 2.9;
                    // The heights of the walls over and under the place.
                    let mut walls: Vec<f32> = mesh.indices[..mesh.wall_indices]
                        .chunks_exact(3)
                        .filter_map(|t| {
                            let [a, b, c] = [0, 1, 2].map(|k| mesh.positions[t[k] as usize]);
                            let area =
                                (b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0]);
                            let u =
                                ((x - a[0]) * (c[2] - a[2]) - (z - a[2]) * (c[0] - a[0])) / area;
                            let v =
                                ((b[0] - a[0]) * (z - a[2]) - (b[2] - a[2]) * (x - a[0])) / area;
                            (u >= 0.0 && v >= 0.0 && u + v <= 1.0)
                                .then(|| a[1] + u * (b[1] - a[1]) + v * (c[1] - a[1]))
                        })
                        .collect();
                    walls.sort_by(f32::total_cmp);
                    let low = key[1] as f32 * CHUNK_M + 3.0;
                    for y in walls {
                        // One wall alone, well in the block and under the ground.
                        if y < low || y > low + 26.0 || y > g.sample_world(x, z) - 6.0 {
                            continue;
                        }
                        let up = caves.air_value(g, [x, y + 0.8, z]);
                        let down = caves.air_value(g, [x, y - 0.8, z]);
                        if up > 0.4 && down < -0.4 {
                            all += 1;
                            let under = mesh_floor(&caves, g, [x, y - 0.4, z]);
                            let over = mesh_floor(&caves, g, [x, y + 0.1, z]);
                            assert!((over - y - 0.1).abs() < 0.01, "{over} over {y}");
                            same += usize::from((under - y).abs() < 0.02);
                        }
                    }
                }
            }
        }
        assert!(all > 100 && same * 20 > all * 19, "{same} of {all}");
    }
}

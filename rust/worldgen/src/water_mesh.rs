//! The meshes of the water (S-160, rivers S-162). This module has no
//! Godot code, so it has unit tests. `bf-game`'s `water.rs` gives the
//! meshes to Godot.
//!
//! A river is a grid of 1 m quads over its wet samples. Each vertex has
//! the level of its sample, and the flow vector and the foam of the river
//! cells at that place, so the surface slopes down the river. A steep
//! quad is a cascade with foam; only a fall curtain replaces it (S-248).
//!
//! Each body is a flat grid of quads at its level. A quad is in the mesh
//! if one of its samples is wet. The quads at the shore reach a little
//! over the dry ground; the terrain hides that part, and the shader
//! fades the water where the depth goes to zero. The depth (level minus
//! ground) and the look of the body are in the vertex data, so the
//! shader needs no depth texture.
//!
//! The quads go into square tiles of the zone. Each tile is one mesh
//! and one draw call, so the water never needs more draw calls than
//! there are tiles (4 for a zone of 2 km with tiles of 1024 m; each tile has a second draw call for its opaque quads).

use crate::water::{Water, WaterBody, WaterKind};
use crate::HeightMap;
use std::collections::HashMap;

/// `UV.y` (the foam) of a vertex has this added when its body glows
/// (`Look::Glow`): the shader takes it off and adds the glow.
pub const GLOW_FLAG: f32 = 10.0;

/// `UV2.y` of a vertex of a lake or a pond (still water, no flow) is this
/// plus its distance to the shore in metres (negative on dry ground), so
/// the shader can draw the wash at the shore across the ground. The
/// shader takes it off. A river vertex has its flow in `UV2`.
pub const STILL_FLAG: f32 = 1000.0;

/// The settings of the water meshes.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshParams {
    /// The size of one quad of a small body, in metres.
    pub cell_m: f32,
    /// The size of one quad of a large body, in metres.
    pub large_cell_m: f32,
    /// A body with more area than this uses `large_cell_m`, in square
    /// metres.
    pub large_area_m2: f32,
    /// A large quad near the shore is cut into four quads: when a corner
    /// is dry or less deep than this, in metres.
    pub shore_detail_m: f32,
    /// A small shore quad is cut once more when a sample inside it is
    /// deeper than this but none of its corners is: the corners missed a
    /// thin film of water (the audit's `visible_depth_m`), in metres.
    pub film_m: f32,
    /// The size of one tile (one mesh, one draw call), in metres.
    pub tile_m: f32,
    /// The size of one quad of a river, in metres. Rivers are shallow, so
    /// their quads follow the 1 m detail of the ground.
    pub river_cell_m: f32,
    /// A river quad whose corners differ by more than this in height is
    /// left out where the curtain of a fall covers it, in metres (S-165
    /// draws the fall). 1 m on a quad of 1 m is 45 degrees, the slope of a
    /// fall in `WaterParams`. Elsewhere a steep quad is a cascade (S-248).
    pub max_quad_drop_m: f32,
    /// The curtain of a fall reaches this far upstream of its lip, in
    /// metres (`FallParams::lip_overlap_m` of the game).
    pub curtain_upstream_m: f32,
    /// A river surface steeper than this (rise over run) starts to get
    /// foam; at twice this, it has full foam (a cascade).
    pub cascade_slope: f32,
    /// A river vertex averages the wet samples up to this many samples
    /// away (2: a square of 5 x 5 samples).
    pub river_smooth_samples: usize,
    /// The clarity in the vertex alpha is clarity / this value.
    pub clarity_scale: f32,
    /// A quad is opaque (no blending, one cut of the GPU budget) when
    /// all its corners are deeper than this many clarities. At 2, the
    /// water hides 86% of the ground. 0 turns the opaque quads off.
    pub opaque_clarities: f32,
    /// The pool under a fall gets foam along the foot, out to this reach
    /// downstream at least, in metres, strongest at the foot.
    pub landing_min_m: f32,
    /// A tall fall throws its foam farther: this many metres of reach for
    /// each metre of drop.
    pub landing_per_height: f32,
    /// The longest reach of the foam of a landing, in metres.
    pub landing_max_m: f32,
    /// A fall this high or more gives full foam at its foot; a lower fall
    /// less (a weir of 3 m about half), in metres.
    pub landing_full_height_m: f32,
    /// The water of a river mixes into a lake of another look this far
    /// from the mouth: this many river widths, and at least `plume_min_m`.
    pub plume_widths: f32,
    /// The least reach of the colour of a river in a lake, in metres.
    pub plume_min_m: f32,
    /// A lake or pond fades out over this distance from its edge, across
    /// the ground, in metres (the shader's `edge_fade_m`). Its quads that
    /// near the edge are never opaque.
    pub edge_fade_m: f32,
}

impl Default for MeshParams {
    fn default() -> Self {
        Self {
            cell_m: 2.0,
            large_cell_m: 4.0,
            large_area_m2: 20_000.0,
            shore_detail_m: 1.5,
            film_m: 0.075,
            tile_m: 1024.0,
            river_cell_m: 1.0,
            max_quad_drop_m: 1.0,
            curtain_upstream_m: 1.5,
            cascade_slope: 0.35,
            river_smooth_samples: 2,
            clarity_scale: 8.0,
            opaque_clarities: 2.0,
            landing_min_m: 3.0,
            landing_per_height: 0.25,
            landing_max_m: 22.0,
            landing_full_height_m: 20.0,
            plume_widths: 3.0,
            plume_min_m: 14.0,
            edge_fade_m: 2.0,
        }
    }
}

/// The vertex data of one tile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TileMesh {
    /// The tile (x, z), from the corner of the zone.
    pub tile: (i32, i32),
    pub positions: Vec<[f32; 3]>,
    /// The linear deep colour and the clarity / `clarity_scale`.
    pub colours: Vec<[f32; 4]>,
    /// The depth at the vertex (level minus ground) and the foam.
    pub uvs: Vec<[f32; 2]>,
    /// The flow vector in m/s (x, z). Still water has none.
    pub flows: Vec<[f32; 2]>,
    pub indices: Vec<i32>,
    /// The triangles of the opaque deep quads. They use the same
    /// vertices as `indices` and draw without blending.
    pub deep_indices: Vec<i32>,
    /// The box around the vertices: the lowest and the highest corner.
    pub aabb: ([f32; 3], [f32; 3]),
}

impl TileMesh {
    /// The number of triangles.
    pub fn triangles(&self) -> usize {
        (self.indices.len() + self.deep_indices.len()) / 3
    }
}

/// Changes an sRGB colour part (0 to 1) to linear light.
fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Changes a linear colour part (0 to 1) back to sRGB.
fn srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Makes the meshes of all bodies, one for each tile that has water.
pub fn build_meshes(water: &Water, heights: &HeightMap, p: &MeshParams) -> Vec<TileMesh> {
    let mut tiles: HashMap<(i32, i32), TileMesh> = HashMap::new();
    for (index, body) in water.bodies.iter().enumerate() {
        if body.kind == WaterKind::River {
            add_river(&mut tiles, water, heights, p, index);
        } else {
            add_body(&mut tiles, water, heights, p, index, body);
        }
    }
    let mut out: Vec<TileMesh> = tiles.into_values().collect();
    out.sort_by_key(|t| t.tile);
    for t in &mut out {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for v in &t.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        t.aabb = (lo, hi);
    }
    out
}

/// The foot of a fall: a line across the pool (from `a` to `b`), the
/// reach of its foam downstream in metres and how strong it is.
struct Landing {
    a: [f32; 2],
    b: [f32; 2],
    /// The water level at the foot. Only water near this level (the pool)
    /// gets the foam, not a cascade beside the fall.
    level: f32,
    reach_m: f32,
    strength: f32,
}

/// Gives the landing of each fall: a line as wide as the foot, a little
/// down the pool. A tall fall throws its foam farther and whiter; a low
/// weir gives a narrow band of foam along its foot.
fn landings(water: &Water, p: &MeshParams) -> Vec<Landing> {
    water
        .falls
        .iter()
        .map(|f| {
            let foot = f.bottom();
            let w = f.widths.last().copied().unwrap_or(f.width_m);
            let reach = (p.landing_min_m + f.height_m * p.landing_per_height).min(p.landing_max_m);
            let (dx, dz) = (f.dir[0], f.dir[1]);
            let (sx, sz) = (-dz, dx);
            let c = [foot[0] + dx * reach * 0.25, foot[2] + dz * reach * 0.25];
            let h = (w * 0.5 - reach * 0.3).max(0.0);
            Landing {
                level: foot[1],
                a: [c[0] - sx * h, c[1] - sz * h],
                b: [c[0] + sx * h, c[1] + sz * h],
                reach_m: reach,
                strength: (0.45 + f.height_m / p.landing_full_height_m).min(1.0),
            }
        })
        .collect()
}

/// The foam of the landings at (x, y, z), 0 to 1: full at the foot line,
/// none at the reach, with a soft edge. Water more than
/// `LANDING_LEVEL_M` above or below the foot gets none (2026-12-20: a
/// steep cascade beside a fall turned into a white slab).
fn landing_foam(landings: &[Landing], x: f32, y: f32, z: f32) -> f32 {
    landings.iter().fold(0.0f32, |acc, l| {
        if (y - l.level).abs() > LANDING_LEVEL_M {
            return acc;
        }
        let (ex, ez) = (l.b[0] - l.a[0], l.b[1] - l.a[1]);
        let len2 = ex * ex + ez * ez;
        let t = if len2 > 1e-6 {
            (((x - l.a[0]) * ex + (z - l.a[1]) * ez) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (px, pz) = (l.a[0] + ex * t, l.a[1] + ez * t);
        let d = ((x - px).powi(2) + (z - pz).powi(2)).sqrt();
        let k = (1.0 - d / l.reach_m).clamp(0.0, 1.0);
        acc.max(k * k * (3.0 - 2.0 * k) * l.strength)
    })
}

/// Only water within this height of the foot of a fall gets its landing
/// foam, in metres.
const LANDING_LEVEL_M: f32 = 1.5;

/// The mouth of a river in a lake of another look: where (x, z), its
/// reach in metres, and the colour and clarity of the river water (as in
/// the vertex data).
struct Plume {
    at: [f32; 2],
    reach_m: f32,
    colour: [f32; 4],
}

/// Gives the plume of each river that ends in `body` and has another
/// look. The mouth is the river cell nearest to the mouth sample.
fn plumes(water: &Water, p: &MeshParams, body: usize) -> Vec<Plume> {
    let size = water.size;
    let half = size as f32 * 0.5;
    let world = |s: u32| (s as f32 - half) * water.spacing;
    let me = &water.bodies[body];
    let id = body as u16 + 1;
    let reach = 8u32;
    water
        .bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind == WaterKind::River && b.look != me.look)
        .filter_map(|(r, b)| {
            let (mx, mz) = b.spill_sample;
            let touches = (mz.saturating_sub(reach)..=(mz + reach).min(size as u32 - 1)).any(|z| {
                (mx.saturating_sub(reach)..=(mx + reach).min(size as u32 - 1))
                    .any(|x| water.owner[z as usize * size + x as usize] == id)
            });
            if !touches {
                return None;
            }
            let width = water
                .river_cells
                .iter()
                .filter(|c| c.body as usize == r)
                .min_by_key(|c| {
                    (c.sample.0 as i64 - mx as i64).pow(2) + (c.sample.1 as i64 - mz as i64).pow(2)
                })
                .map_or(2.0, |c| c.width_m.max(1.0));
            Some(Plume {
                at: [world(mx), world(mz)],
                reach_m: (width * p.plume_widths).max(p.plume_min_m),
                colour: body_colour(b, p),
            })
        })
        .collect()
}

/// The deep colour (linear) and the clarity / `clarity_scale` of a body.
fn body_colour(body: &WaterBody, p: &MeshParams) -> [f32; 4] {
    [
        linear(body.deep_colour[0]),
        linear(body.deep_colour[1]),
        linear(body.deep_colour[2]),
        (body.clarity_m / p.clarity_scale.max(0.01)).clamp(0.0, 1.0),
    ]
}

/// A lake vertex deeper than this reads a smoothed depth, in metres.
const SMOOTH_DEPTH_FROM_M: f32 = 0.4;

/// At the mouth, the river colour is this part of the mix.
const PLUME_MOUTH_PART: f32 = 0.25;

/// The colour of a lake vertex at (x, z): the colour of the lake, with
/// the water of each plume mixed in near its mouth.
fn plume_colour(plumes: &[Plume], base: [f32; 4], x: f32, z: f32) -> [f32; 4] {
    let mut c = base;
    for pl in plumes {
        let d = ((x - pl.at[0]).powi(2) + (z - pl.at[1]).powi(2)).sqrt();
        let t = (1.0 - d / pl.reach_m).clamp(0.0, 1.0);
        let w = t * t * (3.0 - 2.0 * t) * PLUME_MOUTH_PART;
        // Only the colour: the clarity stays the lake's, so the opaque
        // quads (from the lake's clarity) and the shader agree. A plume
        // clarity let blotches of sand show through (seed 7). The mix is
        // in sRGB, so a strong colour (rust) does not take over the lake.
        for (ck, pk) in c.iter_mut().zip(pl.colour).take(3) {
            let (a, b) = (srgb(*ck), srgb(pk));
            *ck = linear(a + (b - a) * w);
        }
    }
    c
}

/// The signed distance to the shore of one body, on its samples and a
/// margin around them, in metres: positive on wet samples (to the nearest
/// dry sample), negative on dry ones (to the nearest wet sample).
struct ShoreDistance {
    x0: usize,
    z0: usize,
    w: usize,
    h: usize,
    metres: Vec<f32>,
}

impl ShoreDistance {
    fn at(&self, x: usize, z: usize) -> f32 {
        if x < self.x0 || z < self.z0 || x >= self.x0 + self.w || z >= self.z0 + self.h {
            return -SHORE_FAR_M;
        }
        self.metres[(z - self.z0) * self.w + (x - self.x0)]
    }
}

/// The distance to the shore is cut at this, in metres.
const SHORE_FAR_M: f32 = 50.0;

/// Makes the distance to the shore of a body with a chamfer transform
/// (two passes, steps of 1 and 1.4 samples).
fn shore_distance(water: &Water, body: &WaterBody, id: u16) -> ShoreDistance {
    let size = water.size;
    let margin = 4;
    let x0 = (body.min.0 as usize).saturating_sub(margin);
    let z0 = (body.min.1 as usize).saturating_sub(margin);
    let x1 = (body.max.0 as usize + margin).min(size - 1);
    let z1 = (body.max.1 as usize + margin).min(size - 1);
    let (w, h) = (x1 - x0 + 1, z1 - z0 + 1);
    let wet: Vec<bool> = (0..w * h)
        .map(|i| water.owner[(z0 + i / w) * size + x0 + i % w] == id)
        .collect();
    let far = SHORE_FAR_M / water.spacing;
    // The distance (in samples) from each sample to the nearest sample of
    // the other kind.
    let mut d: Vec<f32> = vec![far; w * h];
    for z in 0..h {
        for x in 0..w {
            let i = z * w + x;
            let edge = [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dx, dz)| {
                    let (xx, zz) = (x as isize + dx, z as isize + dz);
                    xx >= 0
                        && zz >= 0
                        && (xx as usize) < w
                        && (zz as usize) < h
                        && wet[zz as usize * w + xx as usize] != wet[i]
                });
            if edge {
                d[i] = 0.5;
            }
        }
    }
    let steps = [
        (1isize, 0isize, 1.0f32),
        (0, 1, 1.0),
        (1, 1, 1.414),
        (-1, 1, 1.414),
    ];
    for pass in 0..2 {
        let zs: Vec<usize> = if pass == 0 {
            (0..h).collect()
        } else {
            (0..h).rev().collect()
        };
        let xs: Vec<usize> = if pass == 0 {
            (0..w).collect()
        } else {
            (0..w).rev().collect()
        };
        let sign = if pass == 0 { -1isize } else { 1 };
        for &z in &zs {
            for &x in &xs {
                let i = z * w + x;
                for &(dx, dz, cost) in &steps {
                    let (xx, zz) = (x as isize + dx * sign, z as isize + dz * sign);
                    if xx < 0 || zz < 0 || xx as usize >= w || zz as usize >= h {
                        continue;
                    }
                    let j = zz as usize * w + xx as usize;
                    if wet[j] == wet[i] && d[j] + cost < d[i] {
                        d[i] = d[j] + cost;
                    }
                }
            }
        }
    }
    let metres = d
        .iter()
        .zip(&wet)
        .map(|(&v, &is_wet)| {
            let m = (v * water.spacing).min(SHORE_FAR_M);
            if is_wet {
                m
            } else {
                -m
            }
        })
        .collect();
    ShoreDistance {
        x0,
        z0,
        w,
        h,
        metres,
    }
}

fn add_body(
    tiles: &mut HashMap<(i32, i32), TileMesh>,
    water: &Water,
    heights: &HeightMap,
    p: &MeshParams,
    index: usize,
    body: &WaterBody,
) {
    let size = water.size;
    let spacing = water.spacing;
    let cell = if body.area_m2 >= p.large_area_m2 {
        p.large_cell_m
    } else {
        p.cell_m
    };
    let k = ((cell / spacing).round() as usize).max(1);
    let id = index as u16 + 1;
    let wet = |x: usize, z: usize| x < size && z < size && water.owner[z * size + x] == id;

    // The lattice of the quads, aligned to multiples of `k` samples.
    let (x0, z0) = (
        (body.min.0 as usize).saturating_sub(1) / k * k,
        (body.min.1 as usize).saturating_sub(1) / k * k,
    );
    let (x1, z1) = (
        (body.max.0 as usize + 1).min(size - 1),
        (body.max.1 as usize + 1).min(size - 1),
    );
    let glow = if body.look.glows() { GLOW_FLAG } else { 0.0 };
    let colour = body_colour(body, p);
    let landing = landings(water, p);
    let plume = plumes(water, p, index);
    let half = size as f32 * 0.5;
    let world = |s: usize| (s as f32 - half) * spacing;
    let shore = shore_distance(water, body, id);
    let ground_depth = |x: usize, z: usize| body.level - heights.get(x as isize, z as isize);
    // The large quads at the shore that become four smaller quads.
    let split_at = |x: usize, z: usize| {
        let (xe, ze) = ((x + k).min(size - 1), (z + k).min(size - 1));
        k >= 2
            && [(x, z), (xe, z), (x, ze), (xe, ze)]
                .iter()
                .any(|&(cx, cz)| ground_depth(cx, cz) < p.shore_detail_m)
    };
    // A small quad has a corner in the middle of an edge of its large
    // quad. Where the large quad on the other side of that edge is not
    // split, it draws the edge from its two corners only. So that corner
    // gets the mean depth of the two ends of the edge: else the depth
    // (and the opacity) jumps along the edge, which drew a stepped,
    // straight-edged border between deep and shallow water (seed 7,
    // 2026-12-20).
    let mut edge_depth: HashMap<(usize, usize), f32> = HashMap::new();
    if k >= 2 {
        let h = k / 2;
        let mut z = z0;
        while z <= z1 {
            let mut x = x0;
            while x <= x1 {
                if split_at(x, z) {
                    let (xe, ze) = ((x + k).min(size - 1), (z + k).min(size - 1));
                    let (xi, zi, ki) = (x as isize, z as isize, k as isize);
                    // (the middle corner, one end, the other end, the
                    // large quad across the edge)
                    let edges = [
                        ((x + h, z), (x, z), (xe, z), (xi, zi - ki)),
                        ((x + h, ze), (x, ze), (xe, ze), (xi, zi + ki)),
                        ((x, z + h), (x, z), (x, ze), (xi - ki, zi)),
                        ((xe, z + h), (xe, z), (xe, ze), (xi + ki, zi)),
                    ];
                    for (mid, a, b, (nx, nz)) in edges {
                        let other_split = nx >= 0
                            && nz >= 0
                            && (nx as usize) < size
                            && (nz as usize) < size
                            && split_at(nx as usize, nz as usize);
                        // Only where both ends are under water: at a dry
                        // end the mean would hide water the data has (the
                        // world audit's short water edge, seed 7).
                        let (da, db) = (ground_depth(a.0, a.1), ground_depth(b.0, b.1));
                        if !other_split && da > 0.0 && db > 0.0 {
                            edge_depth.insert(mid, 0.5 * (da + db));
                        }
                    }
                }
                x += k;
            }
            z += k;
        }
    }
    // One vertex for each lattice corner and tile.
    let mut vertex_of: HashMap<((i32, i32), usize, usize), i32> = HashMap::new();

    // Adds one quad if it has a wet sample. Gives true if it did.
    let mut quad = |x: usize, z: usize, step: usize| {
        let (xe, ze) = ((x + step).min(size - 1), (z + step).min(size - 1));
        if xe == x || ze == z || !(z..=ze).any(|zz| (x..=xe).any(|xx| wet(xx, zz))) {
            return;
        }
        let tile = tile_of(water, p, world((x + xe) / 2), world((z + ze) / 2));
        let mesh = tiles.entry(tile).or_insert_with(|| TileMesh {
            tile,
            ..TileMesh::default()
        });
        let mut corner = |cx: usize, cz: usize| -> i32 {
            *vertex_of.entry((tile, cx, cz)).or_insert_with(|| {
                let ground = heights.get(cx as isize, cz as isize);
                let (wx, wz) = (world(cx), world(cz));
                mesh.positions.push([wx, body.level, wz]);
                mesh.colours.push(plume_colour(&plume, colour, wx, wz));
                let raw = edge_depth
                    .get(&(cx, cz))
                    .copied()
                    .unwrap_or(body.level - ground);
                // Away from the shore, the depth is the mean of the wet
                // samples in the 5 x 5 square around the vertex: the opacity and the colour
                // follow a smooth bed, not the steps of a terraced bed
                // (a stepped border of solid and clear water, seed 7). At
                // the shore the depth stays as it is, so the fade there is
                // unchanged.
                let d = if raw > SMOOTH_DEPTH_FROM_M {
                    // Only the wet samples of this body: a dry bank in the
                    // square would make the water near a steep shore look
                    // shallow (seed 1 lost its green there).
                    let (mut sum, mut n) = (0.0, 0.0f32);
                    for dz in -2isize..=2 {
                        for dx in -2isize..=2 {
                            let (sx, sz) = (cx as isize + dx, cz as isize + dz);
                            if sx >= 0 && sz >= 0 && wet(sx as usize, sz as usize) {
                                sum += heights.get(sx, sz);
                                n += 1.0;
                            }
                        }
                    }
                    // With a dry sample in the square the vertex is near
                    // the shore: the raw depth keeps the water edge where
                    // the data has it (the world audit's short water edge,
                    // seed 7).
                    if n >= 25.0 {
                        (body.level - sum / n).max(SMOOTH_DEPTH_FROM_M)
                    } else {
                        raw
                    }
                } else {
                    raw
                };
                mesh.uvs
                    .push([d, landing_foam(&landing, wx, body.level, wz) + glow]);
                mesh.flows.push([0.0, STILL_FLAG + shore.at(cx, cz)]);
                mesh.positions.len() as i32 - 1
            })
        };
        let a = corner(x, z);
        let b = corner(xe, z);
        let c = corner(x, ze);
        let d = corner(xe, ze);
        // Clockwise when seen from above: Godot draws clockwise
        // triangles as front faces.
        let deep_from = body.clarity_m * p.opaque_clarities;
        // A quad near the edge of the body stays blended, so the shader can
        // fade it out across the ground: where a lake meets a river, the
        // water is deep at the edge, and an opaque quad drew a stepped
        // edge (seed 7, 2026-12-20).
        let deep = p.opaque_clarities > 0.0
            && [a, b, c, d].iter().all(|&i| {
                mesh.uvs[i as usize][0] > deep_from
                    && mesh.flows[i as usize][1] - STILL_FLAG > p.edge_fade_m
            });
        let list = if deep {
            &mut mesh.deep_indices
        } else {
            &mut mesh.indices
        };
        list.extend([a, b, c, b, d, c]);
    };
    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            // A large quad at the shore becomes four smaller quads, so
            // the fade at the shore follows the ground better. The small
            // corners are on the edges of the large quads: the surface
            // is flat, so this leaves no gaps.
            if split_at(x, z) {
                let h = k / 2;
                for (dx, dz) in [(0, 0), (h, 0), (0, h), (h, h)] {
                    let (sx, sz) = (x + dx, z + dz);
                    // A thin film between the corners (a mudflat of a few
                    // cm, seed 40 lake #8): the corners are shallower than
                    // the film, so it never showed. Quads of 1 sample put a
                    // corner on each sample.
                    let (sxe, sze) = ((sx + h).min(size - 1), (sz + h).min(size - 1));
                    let corners_thin = [(sx, sz), (sxe, sz), (sx, sze), (sxe, sze)]
                        .iter()
                        .all(|&(cx, cz)| ground_depth(cx, cz) <= p.film_m);
                    let hides_film = h >= 2
                        && corners_thin
                        && (sz..=sze).any(|zz| {
                            (sx..=sxe).any(|xx| wet(xx, zz) && ground_depth(xx, zz) > p.film_m)
                        });
                    if hides_film {
                        for zz in sz..sz + h {
                            for xx in sx..sx + h {
                                quad(xx, zz, 1);
                            }
                        }
                    } else {
                        quad(sx, sz, h);
                    }
                }
            } else {
                quad(x, z, k);
            }
            x += k;
        }
        z += k;
    }
}

/// Gives the tile (x, z) of a world position.
fn tile_of(water: &Water, p: &MeshParams, wx: f32, wz: f32) -> (i32, i32) {
    let corner = water.size as f32 * 0.5 * water.spacing;
    (
        ((wx + corner) / p.tile_m).floor() as i32,
        ((wz + corner) / p.tile_m).floor() as i32,
    )
}

/// The values of a river vertex: the level, the flow and the foam.
#[derive(Clone, Copy)]
struct RiverVertex {
    level: f32,
    flow: [f32; 2],
    foam: f32,
}

/// Gives true if the curtain of a fall of this body covers the point
/// (x, z) in world space: it is within the half width of the fall plus
/// `margin_m` of the path, or of the part of the path that reaches
/// `upstream_m` above the lip. Past the foot, the curtain covers only
/// `upstream_m` more (it goes that far into the pool): a round end of
/// half the width left a hole in the river below a fall (2026-12-19).
fn under_curtain(
    water: &Water,
    body: usize,
    x: f32,
    z: f32,
    upstream_m: f32,
    margin_m: f32,
) -> bool {
    water
        .falls
        .iter()
        // A stream at a cave (`joins.rs`) only touches its river at the
        // bank: the river water stays.
        .filter(|f| f.body as usize == body && f.feature.of_river())
        .any(|f| {
            // The half width at each point, as the curtain draws it.
            let reach_at = |k: usize| {
                let k = k.saturating_sub(1).min(f.widths.len() - 1);
                f.widths[k] * 0.5 + margin_m
            };
            let top = f.top();
            // Above the lip (more than `upstream_m` up the river) the
            // curtain covers nothing. The round joints of a wide fall's
            // path reached half its width up the river and cut a hole of
            // 60 m in it (seed 3 river #69, playtest 2026-12-20).
            let along = (x - top[0]) * f.dir[0] + (z - top[2]) * f.dir[1];
            if along < -(upstream_m + margin_m) {
                return false;
            }
            let up = [
                top[0] - f.dir[0] * upstream_m,
                top[1],
                top[2] - f.dir[1] * upstream_m,
            ];
            let n = f.path.len();
            let last = f.path[n - 1];
            let before = f.path[n - 2];
            let (lx, lz) = (last[0] - before[0], last[2] - before[2]);
            let ll = (lx * lx + lz * lz).sqrt().max(1e-4);
            let down = [
                last[0] + lx / ll * upstream_m,
                last[1],
                last[2] + lz / ll * upstream_m,
            ];
            // The segments from the start above the lip to the end in the
            // pool, with a flat end at both.
            let points: Vec<[f32; 3]> = std::iter::once(up)
                .chain(f.path.iter().copied())
                .chain(std::iter::once(down))
                .collect();
            let segments = points.len() - 1;
            points.windows(2).enumerate().any(|(k, w)| {
                let (a, b) = (w[0], w[1]);
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let len2 = dx * dx + dz * dz;
                let raw = if len2 > 1e-6 {
                    ((x - a[0]) * dx + (z - a[2]) * dz) / len2
                } else {
                    0.0
                };
                if (k == 0 && raw < 0.0) || (k == segments - 1 && raw > 1.0) {
                    return false;
                }
                let t = raw.clamp(0.0, 1.0);
                let (px, pz) = (a[0] + dx * t, a[2] + dz * t);
                let reach = reach_at(k) + (reach_at(k + 1) - reach_at(k)) * t;
                (x - px).powi(2) + (z - pz).powi(2) <= reach * reach
            })
        })
}

/// Adds the quads of one river. A quad is in the mesh if one of its
/// samples is wet.
///
/// A vertex on a wet sample has the level of that sample
/// (`Water::river_sample_level`, S-248): the surface goes down the river
/// with no steps and is no higher than the water there. A vertex on a dry
/// sample at the shore averages the levels of the wet samples near it
/// (`river_smooth_samples`), but it is never above its own ground, so
/// the water never lies over a dry bank. The flow and the foam are
/// averages of the cells near the vertex. A steep vertex (a cascade) gets
/// more foam.
///
/// A quad that drops more than `max_quad_drop_m` is left out only where
/// the curtain of a fall covers it. Every other steep quad is drawn as a
/// cascade, so a steep river has no holes.
fn add_river(
    tiles: &mut HashMap<(i32, i32), TileMesh>,
    water: &Water,
    heights: &HeightMap,
    p: &MeshParams,
    index: usize,
) {
    let size = water.size;
    let spacing = water.spacing;
    let body = &water.bodies[index];
    let k = ((p.river_cell_m / spacing).round() as usize).max(1);
    let r = p.river_smooth_samples;
    let glow = if body.look.glows() { GLOW_FLAG } else { 0.0 };
    let colour = body_colour(body, p);
    let landing = landings(water, p);
    let half = size as f32 * 0.5;
    let world = |s: usize| (s as f32 - half) * spacing;

    // A dense grid of the river samples in the box of the river, with a
    // margin: fast look-ups for the averages.
    let margin = k + r + 1;
    let gx0 = (body.min.0 as usize).saturating_sub(margin);
    let gz0 = (body.min.1 as usize).saturating_sub(margin);
    let gx1 = (body.max.0 as usize + margin).min(size - 1);
    let gz1 = (body.max.1 as usize + margin).min(size - 1);
    let gw = gx1 - gx0 + 1;
    // The cell and the level of each wet sample.
    let mut grid = vec![(u32::MAX, 0.0f32); gw * (gz1 - gz0 + 1)];
    let mut quads: Vec<(usize, usize)> = Vec::new();
    for ((&s, &c), &l) in water
        .river_samples
        .iter()
        .zip(&water.river_sample_cell)
        .zip(&water.river_sample_level)
    {
        if water.river_cells[c as usize].body as usize != index {
            continue;
        }
        let (x, z) = (s as usize % size, s as usize / size);
        grid[(z - gz0) * gw + (x - gx0)] = (c, l);
        // The quads that have this sample as a corner.
        let (qx, qz) = (x / k * k, z / k * k);
        for (ax, az) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (ox, oz) = (qx as isize - ax * k as isize, qz as isize - az * k as isize);
            if (ax == 1 && x % k != 0) || (az == 1 && z % k != 0) || ox < 0 || oz < 0 {
                continue;
            }
            quads.push((ox as usize, oz as usize));
        }
    }
    quads.sort_unstable_by_key(|&(x, z)| (z, x));
    quads.dedup();
    let wet_at = |x: usize, z: usize| -> Option<(&crate::water::RiverCell, f32)> {
        if x < gx0 || z < gz0 || x > gx1 || z > gz1 {
            return None;
        }
        match grid[(z - gz0) * gw + (x - gx0)] {
            (u32::MAX, _) => None,
            (c, l) => water.river_cells.get(c as usize).map(|cell| (cell, l)),
        }
    };
    // The values of a vertex.
    let vertex = |cx: usize, cz: usize| -> Option<RiverVertex> {
        let mut sum = RiverVertex {
            level: 0.0,
            flow: [0.0; 2],
            foam: 0.0,
        };
        let mut n = 0.0f32;
        for z in cz.saturating_sub(r)..=(cz + r).min(size - 1) {
            for x in cx.saturating_sub(r)..=(cx + r).min(size - 1) {
                if let Some((c, l)) = wet_at(x, z) {
                    sum.level += l;
                    sum.flow[0] += c.flow[0];
                    sum.flow[1] += c.flow[1];
                    sum.foam = sum.foam.max(c.foam);
                    n += 1.0;
                }
            }
        }
        if n == 0.0 {
            return None;
        }
        let ground = heights.get(cx as isize, cz as isize);
        let level = match wet_at(cx, cz) {
            Some((_, l)) => l,
            None => (sum.level / n).min(ground),
        };
        // The slope of the surface at the vertex: the largest drop to a
        // wet sample beside it, for each metre. A cascade gets foam.
        let here = wet_at(cx, cz).map_or(level, |(_, l)| l);
        let mut slope = 0.0f32;
        for (dx, dz) in [
            (-1isize, -1isize),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            let (x, z) = (cx as isize + dx, cz as isize + dz);
            if x < 0 || z < 0 {
                continue;
            }
            if let Some((_, l)) = wet_at(x as usize, z as usize) {
                let run = if dx != 0 && dz != 0 {
                    std::f32::consts::SQRT_2
                } else {
                    1.0
                } * spacing;
                slope = slope.max((l - here).abs() / run);
            }
        }
        let cascade = ((slope - p.cascade_slope) / p.cascade_slope.max(0.01)).clamp(0.0, 1.0);
        Some(RiverVertex {
            level,
            flow: [sum.flow[0] / n, sum.flow[1] / n],
            foam: sum.foam.max(cascade),
        })
    };

    let mut vertex_of: HashMap<((i32, i32), usize, usize), i32> = HashMap::new();
    for (x, z) in quads {
        let (xe, ze) = ((x + k).min(size - 1), (z + k).min(size - 1));
        if xe == x || ze == z {
            continue;
        }
        let corners = [(x, z), (xe, z), (x, ze), (xe, ze)];
        let values: Vec<RiverVertex> = corners
            .iter()
            .filter_map(|&(cx, cz)| vertex(cx, cz))
            .collect();
        if values.len() < 4 {
            continue;
        }
        // A quad under the curtain of a fall: the fall draws the water
        // there. (A flat quad over the sheet showed as a dark or white
        // slab on it, 2026-12-19.)
        let lo = values.iter().map(|v| v.level).fold(f32::MAX, f32::min);
        let hi = values.iter().map(|v| v.level).fold(f32::MIN, f32::max);
        let steep = hi - lo > p.max_quad_drop_m;
        let (mx, mz) = ((world(x) + world(xe)) * 0.5, (world(z) + world(ze)) * 0.5);
        if under_curtain(water, index, mx, mz, p.curtain_upstream_m, 0.5) {
            continue;
        }
        let tile = tile_of(water, p, world((x + xe) / 2), world((z + ze) / 2));
        let mesh = tiles.entry(tile).or_insert_with(|| TileMesh {
            tile,
            ..TileMesh::default()
        });
        let mut ids = [0i32; 4];
        for (j, (&(cx, cz), v)) in corners.iter().zip(&values).enumerate() {
            ids[j] = *vertex_of.entry((tile, cx, cz)).or_insert_with(|| {
                let ground = heights.get(cx as isize, cz as isize);
                mesh.positions.push([world(cx), v.level, world(cz)]);
                mesh.colours.push(colour);
                let land = landing_foam(&landing, world(cx), v.level, world(cz));
                mesh.uvs.push([v.level - ground, v.foam.max(land) + glow]);
                mesh.flows.push(v.flow);
                mesh.positions.len() as i32 - 1
            });
        }
        let [a, b, c, d] = ids;
        // A steep quad is white water: it is never in the opaque list.
        let deep_from = body.clarity_m * p.opaque_clarities;
        let deep = !steep
            && p.opaque_clarities > 0.0
            && ids.iter().all(|&i| mesh.uvs[i as usize][0] > deep_from);
        let list = if deep {
            &mut mesh.deep_indices
        } else {
            &mut mesh.indices
        };
        list.extend([a, b, c, b, d, c]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::water::{Look, WaterKind};

    /// A flat zone of 64 samples at 0 m with a round pond of radius 10 m
    /// at level 1 m.
    fn pond() -> (Water, HeightMap) {
        let size = 64;
        let heights = HeightMap::from_fn(size, 1.0, |x, z| {
            let d = ((x as f32 - 32.0).powi(2) + (z as f32 - 32.0).powi(2)).sqrt();
            if d < 10.0 {
                0.0
            } else {
                2.0
            }
        });
        let mut owner = vec![0u16; size * size];
        let (mut min, mut max) = ((u32::MAX, u32::MAX), (0, 0));
        let mut n = 0;
        for z in 0..size {
            for x in 0..size {
                if heights.data[z * size + x] < 1.0 {
                    owner[z * size + x] = 1;
                    min = (min.0.min(x as u32), min.1.min(z as u32));
                    max = (max.0.max(x as u32), max.1.max(z as u32));
                    n += 1;
                }
            }
        }
        let body = WaterBody {
            number: 0,
            kind: WaterKind::Pond,
            level: 1.0,
            spill: 2.0,
            spill_sample: (0, 0),
            deepest_sample: (32, 32),
            min,
            max,
            wet_samples: n,
            area_m2: n as f32,
            max_depth_m: 1.0,
            fill_part: 0.5,
            look: Look::ClearSpring,
            deep_colour: [0.1, 0.4, 0.4],
            clarity_m: 4.0,
            viscosity: 0.0,
            density: 1.0,
            temperature: 0.1,
            flow_mps: 0.0,
        };
        let water = Water {
            size,
            spacing: 1.0,
            bodies: vec![body],
            owner,
            damp_height_m: 0.6,
            ..Water::default()
        };
        (water, heights)
    }

    #[test]
    fn a_pond_is_one_flat_mesh_that_covers_its_water() {
        let (water, heights) = pond();
        let meshes = build_meshes(&water, &heights, &MeshParams::default());
        assert_eq!(meshes.len(), 1);
        let m = &meshes[0];
        assert!(m.positions.iter().all(|p| p[1] == 1.0));
        assert_eq!(m.positions.len(), m.colours.len());
        assert_eq!(m.positions.len(), m.uvs.len());
        assert_eq!(m.positions.len(), m.flows.len());
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
        // A circle of 10 m has about 314 m2.
        let area: f32 = m
            .indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [0, 1, 2].map(|i| m.positions[t[i] as usize]);
                ((b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0])).abs() * 0.5
            })
            .sum();
        assert!(area > 314.0 && area < 600.0, "area {area}");
        // The centre has the full depth, the shore vertices are dry.
        assert!(m.uvs.iter().any(|uv| (uv[0] - 1.0).abs() < 1e-6));
        assert!(m.uvs.iter().any(|uv| uv[0] < 0.0));
        // The clarity is in the alpha.
        assert!((m.colours[0][3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn deep_quads_go_to_the_opaque_list() {
        let (water, heights) = pond();
        let off = MeshParams {
            opaque_clarities: 0.0,
            ..MeshParams::default()
        };
        let none = &build_meshes(&water, &heights, &off)[0];
        assert!(none.deep_indices.is_empty());
        // The pond is 1 m deep and the clarity is 4 m: 0.2 clarities
        // are already opaque, so the centre is deep.
        let p = MeshParams {
            opaque_clarities: 0.2,
            ..MeshParams::default()
        };
        let m = &build_meshes(&water, &heights, &p)[0];
        assert!(!m.deep_indices.is_empty());
        assert!(!m.indices.is_empty());
        assert_eq!(m.triangles(), none.triangles());
        assert!(m.deep_indices.len().is_multiple_of(6));
    }

    #[test]
    fn triangles_face_up() {
        let (water, heights) = pond();
        let m = &build_meshes(&water, &heights, &MeshParams::default())[0];
        for t in m.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| m.positions[t[i] as usize]);
            let u = [b[0] - a[0], b[2] - a[2]];
            let v = [c[0] - a[0], c[2] - a[2]];
            // Godot draws a face that is clockwise on the screen as the
            // front. Seen from above, x goes to the right and z goes down
            // the screen. Thus a clockwise triangle has a positive cross
            // product in (x, z).
            let cross = u[0] * v[1] - u[1] * v[0];
            assert!(cross > 0.0, "cross {cross}");
        }
    }

    #[test]
    fn small_tiles_split_the_mesh() {
        let (water, heights) = pond();
        let p = MeshParams {
            tile_m: 16.0,
            ..MeshParams::default()
        };
        let meshes = build_meshes(&water, &heights, &p);
        // The pond is at the corner of four tiles of 16 m.
        assert!(meshes.len() >= 4, "tiles {}", meshes.len());
        let all: usize = meshes.iter().map(TileMesh::triangles).sum();
        let one = build_meshes(&water, &heights, &MeshParams::default())[0].triangles();
        assert_eq!(all, one);
    }

    #[test]
    fn a_river_mesh_slopes_and_flows() {
        use crate::highlands::{generate, HighlandsParams};
        let zone = generate(7, 1024, 2.0, &HighlandsParams::default());
        let w = &zone.water;
        let p = MeshParams {
            river_cell_m: 2.0,
            ..MeshParams::default()
        };
        let meshes = build_meshes(w, &zone.heights, &p);
        let flowing = meshes
            .iter()
            .flat_map(|m| &m.flows)
            .filter(|f| f[1] < STILL_FLAG * 0.5 && (f[0] != 0.0 || f[1] != 0.0))
            .count();
        assert!(flowing > 100, "flowing vertices {flowing}");
        // Each river vertex is within the levels of the river samples. A
        // dry vertex at the shore lies on its ground, which can be lower.
        let lo = w.river_sample_level.iter().fold(f32::MAX, |a, &b| a.min(b));
        let hi = w
            .river_cells
            .iter()
            .map(|c| c.level)
            .fold(f32::MIN, f32::max);
        for m in &meshes {
            for ((v, f), uv) in m.positions.iter().zip(&m.flows).zip(&m.uvs) {
                if f[1] < STILL_FLAG * 0.5 && (f[0] != 0.0 || f[1] != 0.0) {
                    assert!((v[1] >= lo || uv[0] <= 0.0) && v[1] <= hi);
                }
            }
            assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
            // The foam, with the flag of a glowing river taken off.
            assert!(m.uvs.iter().all(|uv| {
                let foam = if uv[1] >= 5.0 {
                    uv[1] - GLOW_FLAG
                } else {
                    uv[1]
                };
                (0.0..=1.0).contains(&foam)
            }));
        }
    }

    /// A straight river down a steep slope (1.5 m for each metre, steeper
    /// than a quad may drop) on a zone of 32 samples: x from 4 to 27, z
    /// from 12 to 19. The water is 0.3 m deep. It has no falls.
    fn steep_river() -> (Water, HeightMap) {
        use crate::rivers::RiverCell;
        let size = 32;
        let level = |x: usize| 60.0 - 1.5 * x as f32;
        let heights = HeightMap::from_fn(size, 1.0, |x, z| {
            let x = x.min(size - 1);
            let bank = if (12..=19).contains(&z) { 0.0 } else { 3.0 };
            level(x) - 0.3 + bank
        });
        let mut pond = pond().0.bodies[0].clone();
        pond.kind = WaterKind::River;
        pond.min = (4, 12);
        pond.max = (27, 19);
        let mut water = Water {
            size,
            spacing: 1.0,
            bodies: vec![pond],
            owner: vec![0; size * size],
            ..Water::default()
        };
        for x in 4..=27usize {
            water.river_cells.push(RiverCell {
                body: 0,
                sample: (x as u32, 16),
                level: level(x),
                bed: level(x) - 0.3,
                flow: [2.0, 0.0],
                foam: 0.0,
                next: u32::MAX,
                width_m: 8.0,
            });
        }
        for z in 12..=19usize {
            for x in 4..=27usize {
                water.owner[z * size + x] = 1;
            }
        }
        for s in 0..size * size {
            let x = s % size;
            if water.owner[s] == 1 {
                water.river_samples.push(s as u32);
                water.river_sample_cell.push((x - 4) as u32);
                water.river_sample_level.push(level(x));
            }
        }
        (water, heights)
    }

    /// The (x, z) of the centre of each river quad that the mesh draws.
    fn drawn_quads(meshes: &[TileMesh]) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        for m in meshes {
            for q in m.indices.chunks(6).chain(m.deep_indices.chunks(6)) {
                let c = |k: usize| m.positions[q[k] as usize];
                let (x, z) = ((c(0)[0] + c(4)[0]) * 0.5, (c(0)[2] + c(4)[2]) * 0.5);
                out.push((x.floor() as i32, z.floor() as i32));
            }
        }
        out.sort_unstable();
        out
    }

    #[test]
    fn a_steep_river_with_no_fall_has_no_holes() {
        // S-248: the mesh left out each quad that dropped more than 1 m,
        // but no fall drew it, so a steep river had holes.
        let (water, heights) = steep_river();
        let meshes = build_meshes(&water, &heights, &MeshParams::default());
        let quads = drawn_quads(&meshes);
        // Each quad between two wet samples is drawn: 23 x 7.
        let inner = quads
            .iter()
            .filter(|&&(x, z)| (-12..=10).contains(&x) && (-4..=2).contains(&z))
            .count();
        assert_eq!(inner, 23 * 7);
        // A steep quad is a cascade: it has full foam and is never opaque.
        assert!(meshes.iter().all(|m| m.deep_indices.is_empty()));
        let foamy = meshes
            .iter()
            .flat_map(|m| &m.uvs)
            .filter(|uv| uv[1] >= 1.0)
            .count();
        assert!(foamy > 100, "foamy vertices {foamy}");
        // A dry vertex at the shore is never above its ground.
        for m in &meshes {
            for (p, uv) in m.positions.iter().zip(&m.uvs) {
                let (x, z) = (p[0] as isize + 16, p[2] as isize + 16);
                if !(12..=19).contains(&z) || !(4..=27).contains(&x) {
                    assert!(uv[0] <= 1e-4, "a dry vertex is {} m under water", uv[0]);
                }
            }
        }
    }

    #[test]
    fn a_fall_cuts_only_the_quads_under_its_curtain() {
        use crate::waterfalls::{FallFeature, Waterfall};
        let (mut water, heights) = steep_river();
        // A fall of 4 m width on the centre line, from x = 0 to x = 4 (world).
        water.falls.push(Waterfall {
            number: 0,
            body: 0,
            path: vec![[0.0, 36.0, 0.0], [4.0, 30.0, 0.0]],
            width_m: 4.0,
            widths: vec![4.0, 4.0],
            joins: None,
            height_m: 6.0,
            length_m: 4.0,
            dir: [1.0, 0.0],
            flow_mps: 2.0,
            thick: false,
            glow: false,
            colour: [0.3, 0.3, 0.3],
            feature: FallFeature::Plain,
            hole: None,
        });
        let all = drawn_quads(&build_meshes(&water, &heights, &MeshParams::default()));
        assert!(all.len() < 23 * 7 + 40);
        // The quads under the curtain (1.5 m above the lip to 1.5 m past
        // the foot, 2.5 m to each side) are gone, the others are drawn.
        for x in -12..=10 {
            for z in -4..=2 {
                let (cx, cz) = (x as f32 + 0.5, z as f32 + 0.5);
                // A box from 1.5 m above the lip to 1.5 m past the foot
                // (flat ends), the half width plus 0.5 m to each side.
                let covered = (-1.5..=5.5).contains(&cx) && cz.abs() <= 2.5;
                assert_eq!(
                    all.binary_search(&(x, z)).is_ok(),
                    !covered,
                    "quad ({x}, {z})"
                );
            }
        }
    }

    #[test]
    fn large_quads_are_cut_at_the_shore() {
        let (water, heights) = pond();
        let coarse = MeshParams {
            cell_m: 4.0,
            shore_detail_m: 0.0,
            ..MeshParams::default()
        };
        let fine = MeshParams {
            cell_m: 4.0,
            shore_detail_m: 1.5,
            ..MeshParams::default()
        };
        let a = &build_meshes(&water, &heights, &coarse)[0];
        let b = &build_meshes(&water, &heights, &fine)[0];
        // The pond is 1 m deep: all quads are at the shore and are cut.
        assert!(b.triangles() > a.triangles());
        let area = |m: &TileMesh| m.triangles();
        // Cut quads cover less dry ground: less than 4 times the count.
        assert!(area(b) < area(a) * 4);
        assert!(b.indices.iter().all(|&i| (i as usize) < b.positions.len()));
    }
}

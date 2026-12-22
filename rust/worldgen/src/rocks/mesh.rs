//! The meshes of the rock forms.
//!
//! Each form gets its own grid: the box of the form, from the skirt under
//! the lowest ground to over its top. Surface Nets meshes the field of
//! the form (`Form::field`). The field is air on all sides of the box
//! and under the skirt, so the mesh is closed: it has no open edges.
//!
//! A form gets two meshes: the near mesh (voxel `Form::voxel_m`) for the
//! picture and the collision, and the far mesh (a voxel `FAR_VOXEL`
//! times bigger) for far views.
//!
//! Each part of a mesh (a group of joined triangles) must reach under
//! the ground. A part that does not (a loose bit of noise in the air) is
//! removed, so no rock floats.

use super::sdf::{dot, Look};
use super::{Form, Palette, SKIRT_M};
use crate::heightmap::HeightMap;
use fast_surface_nets::ndshape::RuntimeShape;
use fast_surface_nets::{surface_nets, SurfaceNetsBuffer};

/// The far mesh has voxels this many times bigger.
pub const FAR_VOXEL: f32 = 3.0;
/// The most samples in one grid. A bigger form gets bigger voxels.
const MAX_SAMPLES: usize = 3_000_000;
/// A part of a mesh is on the ground if one of its vertices is this far
/// under the ground.
pub const GROUNDED_M: f32 = 0.3;

/// A mesh of one form, in world space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RockMesh {
    pub positions: Vec<[f32; 3]>,
    /// The normals, length 1, pointing into the air.
    pub normals: Vec<[f32; 3]>,
    /// The vertex colours (sRGB, alpha 1).
    pub colours: Vec<[f32; 4]>,
    /// Three indices for each triangle, clockwise seen from the air
    /// (the front face in Godot).
    pub indices: Vec<u32>,
    /// The parts that were removed because they did not reach the
    /// ground.
    pub loose_parts: u32,
    /// The samples on the side of the box that were rock (should be 0).
    pub box_touches: u32,
    /// The voxel that made the mesh.
    pub voxel_m: f32,
}

impl RockMesh {
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// The triangles as a flat list of corners, for a collision shape.
    pub fn faces(&self) -> Vec<[f32; 3]> {
        self.indices
            .iter()
            .map(|&i| self.positions[i as usize])
            .collect()
    }

    /// The box of the mesh: (low corner, high corner).
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// The edges that belong to one triangle only (a hole in the mesh).
    pub fn open_edges(&self) -> usize {
        let mut edges: std::collections::HashMap<(u32, u32), i32> =
            std::collections::HashMap::new();
        for t in self.indices.chunks_exact(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let key = (a.min(b), a.max(b));
                *edges.entry(key).or_insert(0) += 1;
            }
        }
        edges.values().filter(|c| **c == 1).count()
    }

    /// The parts of the mesh (groups of joined triangles), as lists of
    /// vertex indices.
    pub fn parts(&self) -> Vec<Vec<u32>> {
        let n = self.positions.len();
        let mut parent: Vec<u32> = (0..n as u32).collect();
        fn find(p: &mut [u32], mut i: u32) -> u32 {
            while p[i as usize] != i {
                p[i as usize] = p[p[i as usize] as usize];
                i = p[i as usize];
            }
            i
        }
        for t in self.indices.chunks_exact(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2])] {
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                if ra != rb {
                    parent[ra.max(rb) as usize] = ra.min(rb);
                }
            }
        }
        let mut used = vec![false; n];
        for &i in &self.indices {
            used[i as usize] = true;
        }
        let mut groups: std::collections::BTreeMap<u32, Vec<u32>> = Default::default();
        for i in 0..n as u32 {
            if used[i as usize] {
                let r = find(&mut parent, i);
                groups.entry(r).or_default().push(i);
            }
        }
        groups.into_values().collect()
    }
}

/// Makes the mesh of a form with a voxel of `voxel_m`.
pub fn mesh_form(
    form: &Form,
    look: &Look,
    palette: &Palette,
    ground: &HeightMap,
    voxel_m: f32,
) -> RockMesh {
    mesh_field(
        form,
        look,
        palette,
        ground,
        voxel_m,
        SKIRT_M,
        |w, g| form.field(look, w, g),
        |p| ground.sample_world(p[0], p[2]) - p[1],
    )
}

/// The same for any field of a form: `field` gives the value at a point
/// over the ground height there, `depth` how deep a point is in the ground
/// (for the test that a part is not loose), and the mesh goes `skirt_m`
/// under the lowest ground.
#[allow(clippy::too_many_arguments)]
pub fn mesh_field(
    form: &Form,
    look: &Look,
    palette: &Palette,
    ground: &HeightMap,
    voxel_m: f32,
    skirt_m: f32,
    field_at: impl Fn([f32; 3], f32) -> f32,
    depth: impl Fn([f32; 3]) -> f32,
) -> RockMesh {
    let (lo, hi) = form.bounds(look);
    let mut v = voxel_m;
    let (nx, nz, x0, z0) = loop {
        let nx = ((hi[0] - lo[0]) / v).ceil() as usize + 3;
        let nz = ((hi[2] - lo[2]) / v).ceil() as usize + 3;
        // The height is not known yet; guess it from the box.
        let ny = ((hi[1] - lo[1]) / v).ceil() as usize + 3;
        if nx * ny * nz <= MAX_SAMPLES {
            break (nx, nz, lo[0] - v, lo[2] - v);
        }
        v *= 1.25;
    };
    // The ground under each column of the grid.
    let mut col = vec![0.0f32; nx * nz];
    let (mut gmin, mut gmax) = (f32::INFINITY, f32::NEG_INFINITY);
    for iz in 0..nz {
        for ix in 0..nx {
            let g = ground.sample_world(x0 + ix as f32 * v, z0 + iz as f32 * v);
            col[iz * nx + ix] = g;
            gmin = gmin.min(g);
            gmax = gmax.max(g);
        }
    }
    let y0 = gmin - skirt_m - 2.0 * v;
    let ytop = hi[1].max(gmax + 1.0) + 2.0 * v;
    let ny = ((ytop - y0) / v).ceil() as usize + 1;
    let mut field = vec![0.0f32; nx * ny * nz];
    let mut box_touches = 0;
    for iz in 0..nz {
        for iy in 0..ny {
            for ix in 0..nx {
                let w = [x0 + ix as f32 * v, y0 + iy as f32 * v, z0 + iz as f32 * v];
                let mut f = field_at(w, col[iz * nx + ix]);
                let side =
                    ix == 0 || iy == 0 || iz == 0 || ix + 1 == nx || iy + 1 == ny || iz + 1 == nz;
                if side && f < 0.0 {
                    box_touches += 1;
                    f = 0.05;
                }
                // Surface Nets puts more than two faces on an edge when a
                // sample is on the surface. Move it off a hair.
                if f.abs() < 1e-3 {
                    f = if f < 0.0 { -1e-3 } else { 1e-3 };
                }
                field[(iz * ny + iy) * nx + ix] = f;
            }
        }
    }
    let shape = RuntimeShape::<u32, 3>::new([nx as u32, ny as u32, nz as u32]);
    let mut buffer = SurfaceNetsBuffer::default();
    surface_nets(
        &field,
        &shape,
        [0; 3],
        [nx as u32 - 1, ny as u32 - 1, nz as u32 - 1],
        &mut buffer,
    );
    let mut raw = RockMesh {
        positions: buffer
            .positions
            .iter()
            .map(|p| [x0 + p[0] * v, y0 + p[1] * v, z0 + p[2] * v])
            .collect(),
        normals: buffer
            .normals
            .iter()
            .map(|n| super::sdf::normalize(*n))
            .collect(),
        ..RockMesh::default()
    };
    // Surface Nets gives counter-clockwise triangles; Godot wants
    // clockwise front faces.
    for t in buffer.indices.chunks_exact(3) {
        raw.indices.extend([t[0], t[2], t[1]]);
    }
    // Keep only the parts that reach under the ground.
    let parts = raw.parts();
    let mut keep = vec![false; raw.positions.len()];
    let mut loose = 0;
    for part in &parts {
        let grounded = part
            .iter()
            .any(|&i| depth(raw.positions[i as usize]) > GROUNDED_M);
        if grounded {
            for &i in part {
                keep[i as usize] = true;
            }
        } else {
            loose += 1;
        }
    }
    let mut remap = vec![u32::MAX; raw.positions.len()];
    let mut out = RockMesh {
        loose_parts: loose,
        box_touches,
        voxel_m: v,
        ..RockMesh::default()
    };
    for (i, k) in keep.iter().enumerate() {
        if *k {
            remap[i] = out.positions.len() as u32;
            out.positions.push(raw.positions[i]);
            out.normals.push(raw.normals[i]);
        }
    }
    for t in raw.indices.chunks_exact(3) {
        if keep[t[0] as usize] {
            out.indices.extend([
                remap[t[0] as usize],
                remap[t[1] as usize],
                remap[t[2] as usize],
            ]);
        }
    }
    out.colours = out
        .positions
        .iter()
        .zip(&out.normals)
        .map(|(p, n)| colour(form, look, palette, ground, *p, *n))
        .collect();
    out
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// The colour of a vertex: the layer colour, darker in the joints, dust
/// on the tops, a little darker where it meets the ground.
fn colour(
    form: &Form,
    look: &Look,
    palette: &Palette,
    ground: &HeightMap,
    p: [f32; 3],
    n: [f32; 3],
) -> [f32; 4] {
    let soft = if look.strata_m > 0.0 {
        look.strata(p) / look.strata_m
    } else {
        // No layers: slow bands of colour.
        let b = crate::caves::noise3::noise3(p[0] / 25.0, p[1] / 6.0, p[2] / 25.0, look.seed);
        0.5 + 0.5 * b
    };
    let mut c = mix(palette.hard, palette.soft, soft.clamp(0.0, 1.0));
    let tone = crate::caves::noise3::noise3(p[0] / 3.0, p[1] / 3.0, p[2] / 3.0, form.seed ^ 0x7);
    let shade = 1.0 + 0.09 * tone;
    if look.joint_m > 0.0 {
        let j = look.joints(p) / look.joint_m;
        c = c.map(|v| v * (1.0 - 0.35 * j));
    }
    let up = dot(n, [0.0, 1.0, 0.0]);
    // Dark streaks down the walls (desert varnish).
    let wall = 1.0 - (up.abs() / 0.6).clamp(0.0, 1.0);
    let streak =
        crate::caves::noise3::noise3(p[0] / 1.7, p[1] / 14.0, p[2] / 1.7, look.seed ^ 0x5A);
    let varnish = 1.0 - wall * (streak * 0.5 + 0.5).clamp(0.0, 1.0) * 0.35;
    c = c.map(|v| v * varnish);
    let dust = ((up - 0.55) / 0.35).clamp(0.0, 1.0) * 0.65;
    c = mix(c, palette.dust, dust);
    let above = p[1] - ground.sample_world(p[0], p[2]);
    let foot = 0.82 + 0.18 * (above / 1.2).clamp(0.0, 1.0);
    [
        (c[0] * shade * foot).clamp(0.0, 1.0),
        (c[1] * shade * foot).clamp(0.0, 1.0),
        (c[2] * shade * foot).clamp(0.0, 1.0),
        1.0,
    ]
}

//! The meshes of the rock forms.
//!
//! Each form gets its own grid: the box of the form, from the skirt under
//! the lowest ground to over its top. Surface Nets meshes the field of
//! the form (`Form::field`). The field is air on all sides of the box
//! and under the skirt, so the mesh is closed: it has no open edges.
//! Basalt columns are prisms and come from `columns.rs`.
//!
//! **No voxel steps.** After Surface Nets, each vertex moves along the
//! slope of the field onto the true surface (two Newton steps, at most
//! 0.6 of a voxel), and its normal is the slope there. So the near and
//! the far mesh lie on the same surface.
//!
//! **No seam.** Each vertex has a cover colour, the colour of the ground
//! map at its place, and a part of rock (alpha). At the ground line the
//! part of rock is 0 and the normal is the normal of the ground.
//!
//! A form gets two meshes: the near mesh (voxel `Form::voxel_m`) for the
//! picture and the collision, and the far mesh (`Form::far_voxel_m`).
//!
//! Each part of a mesh (a group of joined triangles) must reach under
//! the ground. A part that does not (a loose bit of noise in the air) is
//! removed, so no rock floats.

use super::sdf::{add, cross, dot, normalize, scale, smoothstep, sub, Look, V3};
use super::strata::TABLE_N;
use super::{Form, Kind, Own, Palette, Under, SKIRT_M};
use crate::caves::noise3::noise3;
use crate::heightmap::HeightMap;
use fast_surface_nets::ndshape::RuntimeShape;
use fast_surface_nets::{surface_nets, SurfaceNetsBuffer};

/// The far mesh has voxels this many times bigger (less for thin forms).
pub const FAR_VOXEL: f32 = 3.0;
/// The most samples in one grid. A bigger form gets bigger voxels.
const MAX_SAMPLES: usize = 3_000_000;
/// A part of a mesh is on the ground if one of its vertices is this far
/// under the ground.
pub const GROUNDED_M: f32 = 0.3;

/// The ground under the forms: the heights and the colour map.
#[derive(Clone, Copy)]
pub struct Ground<'a> {
    pub heights: &'a HeightMap,
    /// The colours of `Zone::ground_colours_in`, or empty (then the cover
    /// is the dust of the palette).
    pub colours: &'a [[u8; 3]],
}

impl Ground<'_> {
    #[inline]
    pub fn height(&self, x: f32, z: f32) -> f32 {
        self.heights.sample_world(x, z)
    }

    /// The normal of the ground as the terrain shader makes it.
    pub fn normal(&self, x: f32, z: f32) -> V3 {
        let e = self.heights.spacing;
        let h = self.height(x, z);
        normalize([h - self.height(x + e, z), e, h - self.height(x, z + e)])
    }

    /// The height and the steepness of the ground at a place.
    pub fn under(&self, x: f32, z: f32) -> Under {
        let e = 1.0;
        let gx = (self.height(x + e, z) - self.height(x - e, z)) * 0.5;
        let gz = (self.height(x, z + e) - self.height(x, z - e)) * 0.5;
        Under {
            y: self.height(x, z),
            up: 1.0 / (1.0 + gx * gx + gz * gz).sqrt(),
        }
    }

    /// The colour of the ground map (sRGB, 0 to 1) between its samples.
    pub fn colour(&self, x: f32, z: f32) -> Option<[f32; 3]> {
        let h = self.heights;
        if self.colours.len() != h.size * h.size {
            return None;
        }
        let half = h.size as f32 * 0.5;
        let max = (h.size - 1) as f32;
        let fx = (x / h.spacing + half).clamp(0.0, max);
        let fz = (z / h.spacing + half).clamp(0.0, max);
        let (ix, iz) = (fx as usize, fz as usize);
        let (jx, jz) = ((ix + 1).min(h.size - 1), (iz + 1).min(h.size - 1));
        let (tx, tz) = (fx - ix as f32, fz - iz as f32);
        let at = |x: usize, z: usize| self.colours[z * h.size + x];
        let (a, b, c, d) = (at(ix, iz), at(jx, iz), at(ix, jz), at(jx, jz));
        let mut out = [0.0; 3];
        for k in 0..3 {
            let top = f32::from(a[k]) + (f32::from(b[k]) - f32::from(a[k])) * tx;
            let low = f32::from(c[k]) + (f32::from(d[k]) - f32::from(c[k])) * tx;
            out[k] = (top + (low - top) * tz) / 255.0;
        }
        Some(out)
    }
}

/// A mesh of one form, in world space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RockMesh {
    pub positions: Vec<V3>,
    /// The normals, length 1, pointing into the air.
    pub normals: Vec<V3>,
    /// The cover colour (sRGB: the ground or the dust) and the part of
    /// rock (0: all cover, 1: all rock).
    pub colours: Vec<[f32; 4]>,
    /// The place in the table of the layers (1 is one period), and the
    /// shade of the rock (0.5 is middle).
    pub uvs: Vec<[f32; 2]>,
    /// Three indices for each triangle, clockwise seen from the air
    /// (the front face in Godot).
    pub indices: Vec<u32>,
    /// The parts that were removed because they did not reach the
    /// ground, and the size of the biggest one in metres (the
    /// side of a cube with the volume of its box).
    pub loose_parts: u32,
    pub loose_biggest_m: f32,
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
    pub fn faces(&self) -> Vec<V3> {
        self.indices
            .iter()
            .map(|&i| self.positions[i as usize])
            .collect()
    }

    /// The box of the mesh: (low corner, high corner).
    pub fn bounds(&self) -> (V3, V3) {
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

    /// The colour of the rock at a vertex, for a map or a preview: the
    /// same mix as `rock.gdshader`, without the light.
    pub fn flat_colour(&self, i: usize, look: &Look, palette: &Palette) -> [f32; 3] {
        let [r, g, b, a] = self.colours[i];
        let rock = palette.layer(&look.strata, self.uvs[i][0]);
        let shade = self.uvs[i][1] * 2.0;
        [
            r + (rock[0] * shade - r) * a,
            g + (rock[1] * shade - g) * a,
            b + (rock[2] * shade - b) * a,
        ]
    }

    /// The first vertex at each place: vertices with the same position
    /// (the sharp edges of a prism) count as one.
    fn welded(&self) -> Vec<u32> {
        let mut first = std::collections::HashMap::new();
        self.positions
            .iter()
            .enumerate()
            .map(|(i, p)| *first.entry(p.map(f32::to_bits)).or_insert(i as u32))
            .collect()
    }

    /// The edges that belong to one triangle only (a hole in the mesh).
    pub fn open_edges(&self) -> usize {
        let w = self.welded();
        let mut edges: std::collections::HashMap<(u32, u32), i32> =
            std::collections::HashMap::new();
        for t in self.indices.chunks_exact(3) {
            let t = [w[t[0] as usize], w[t[1] as usize], w[t[2] as usize]];
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let key = (a.min(b), a.max(b));
                *edges.entry(key).or_insert(0) += 1;
            }
        }
        edges.values().filter(|c| **c == 1).count()
    }

    /// Keeps only the connected parts that `keep` takes, by their box.
    pub fn keep_parts(&mut self, keep: impl Fn(V3, V3) -> bool) {
        let mut on = vec![true; self.positions.len()];
        for part in self.parts() {
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for &i in &part {
                for k in 0..3 {
                    lo[k] = lo[k].min(self.positions[i as usize][k]);
                    hi[k] = hi[k].max(self.positions[i as usize][k]);
                }
            }
            if !keep(lo, hi) {
                part.iter().for_each(|&i| on[i as usize] = false);
            }
        }
        let old = std::mem::take(&mut self.indices);
        self.indices = old
            .chunks_exact(3)
            .filter(|t| on[t[0] as usize])
            .flatten()
            .copied()
            .collect();
    }

    /// The parts of the mesh (groups of joined triangles), as lists of
    /// vertex indices.
    pub fn parts(&self) -> Vec<Vec<u32>> {
        let n = self.positions.len();
        let mut parent: Vec<u32> = self.welded();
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

/// Makes the vertex colours of a form.
pub struct Paint<'a> {
    form: &'a Form,
    look: &'a Look,
    palette: &'a Palette,
    ground: &'a Ground<'a>,
    voxel_m: f32,
    /// The place in the table of the layers for a form with no layers.
    one: f32,
}

impl<'a> Paint<'a> {
    pub fn new(
        form: &'a Form,
        look: &'a Look,
        palette: &'a Palette,
        ground: &'a Ground<'a>,
        voxel_m: f32,
    ) -> Self {
        // A form that a mineral built has the colour of the palest layer.
        let one = if matches!(form.kind, Kind::Chimneys | Kind::Blades | Kind::Towers) {
            let light = |i: &usize| palette.layer_at(&look.strata, *i).iter().sum::<f32>();
            let i = (0..TABLE_N)
                .max_by(|a, b| light(a).total_cmp(&light(b)))
                .unwrap_or(0);
            (i as f32 + 0.5) / TABLE_N as f32
        } else {
            (form.seed % 97) as f32 / 97.0
        };
        Self {
            form,
            look,
            palette,
            ground,
            voxel_m,
            one,
        }
    }

    /// The cover colour at a place: the ground low down, the dust of the
    /// flat ground higher up.
    fn cover(&self, p: V3, above: f32) -> [f32; 3] {
        let dust = self.palette.dust;
        match self.ground.colour(p[0], p[2]) {
            Some(g) => {
                let t = smoothstep(0.6, 3.0, above);
                [
                    g[0] + (dust[0] - g[0]) * t,
                    g[1] + (dust[1] - g[1]) * t,
                    g[2] + (dust[2] - g[2]) * t,
                ]
            }
            None => dust,
        }
    }

    /// The colour, the UV and the normal of a vertex of a voxel mesh,
    /// `above` metres out of the ground.
    fn vertex(&self, p: V3, n: V3, above: f32) -> ([f32; 4], [f32; 2], V3) {
        let (look, form) = (self.look, self.form);
        let v = self.voxel_m;
        // How far the vertex is from the form itself: more than zero on
        // the fillet, where the ground goes up to the rock.
        let off = form.shape(look, p, v).max(0.0);
        let patch = noise3(p[0] / 2.3, p[1] / 2.3, p[2] / 2.3, form.seed ^ 0xD0);
        let k = 0.3;
        let fillet = 1.0 - smoothstep(0.02 * k, (0.40 + 0.15 * patch) * k, off);
        let line = smoothstep(0.02, 0.5 + 0.3 * patch + 0.25 * v, above);
        // Dust on the flat tops, with an uneven edge.
        let dust = smoothstep(0.72, 0.93, n[1] + 0.12 * patch) * 0.85;
        let rock = fillet * line * (1.0 - dust);
        // The shade: dark streaks down the walls, dark joints, less sky in
        // the hollows.
        let wall = 1.0 - (n[1].abs() / 0.6).clamp(0.0, 1.0);
        let streak = noise3(p[0] / 1.7, p[1] / 14.0, p[2] / 1.7, look.seed ^ 0x5A);
        let mut shade = 1.0 - wall * (streak * 0.5 + 0.35).clamp(0.0, 1.0) * 0.3;
        shade *= 1.0 + 0.08 * noise3(p[0] / 4.0, p[1] / 4.0, p[2] / 4.0, form.seed ^ 0x7);
        if look.joint_m > 0.0 && form.fabric.joints > 0.0 {
            shade *= 1.0 - 0.4 * form.fabric.joints * look.joints(p, v) / look.joint_m;
        }
        let mut open = 0.0;
        for d in [0.8f32, 2.5] {
            let d = d.max(v);
            let q = add(p, scale(n, d));
            let u = Under {
                y: self.ground.height(q[0], q[2]),
                up: 1.0,
            };
            open += 0.5 * (form.field(look, q, u, v) / d).clamp(0.0, 1.0);
        }
        shade *= 0.55 + 0.45 * open;
        let c = self.cover(p, above);
        // At the ground line the light is the light of the ground.
        let t = 1.0 - (fillet * line).clamp(0.0, 1.0);
        let gn = self.ground.normal(p[0], p[2]);
        // Only where the rock lies nearly as the ground: on a steep face a
        // flat normal gives sun light where the shadow map has shadow.
        let lies = smoothstep(0.75, 0.95, dot(n, gn));
        let near = t * lies * (1.0 - smoothstep(0.1, 1.2, above));
        let nn = normalize(add(scale(n, 1.0 - near), scale(gn, near)));
        // The hollows of the cover are darker too, but not at the line.
        let cs = 1.0 - (1.0 - (0.55 + 0.45 * open)) * smoothstep(0.1, 1.0, above) * 0.7;
        if form.kind == Kind::Towers {
            // Lime, the same in each world, with a little of its own rock, and
            // dull in the hollows between the knobs.
            const LIME: [f32; 3] = [0.90, 0.85, 0.74];
            let pale = self.palette.layer(&look.strata, self.one);
            let light = shade * (0.86 + 0.14 * patch) * (0.6 + 0.4 * open);
            let c = [0, 1, 2].map(|i| (LIME[i] + (pale[i] - LIME[i]) * 0.25) * light);
            return ([c[0], c[1], c[2], 0.0], [0.0, 0.5], n);
        }
        (
            [c[0] * cs, c[1] * cs, c[2] * cs, rock.clamp(0.0, 1.0)],
            [
                if form.fabric.strata > 0.0 {
                    look.strata.coord(p) / look.strata.period_m
                } else {
                    // Rock with no layers (granite) has one tone with
                    // wide soft patches.
                    let wide = noise3(p[0] / 9.0, p[1] / 9.0, p[2] / 9.0, form.seed ^ 0x61);
                    self.one + 0.012 * wide
                },
                (shade * 0.5).clamp(0.0, 1.0),
            ],
            nn,
        )
    }

    /// The colour and the UV of a corner of a basalt column. `tone` (0 to
    /// 1) is the place of the column in the table of the layers.
    pub fn column(&self, p: V3, n: V3, tone: f32, light: f32) -> ([f32; 4], [f32; 2]) {
        let above = p[1] - self.ground.height(p[0], p[2]);
        let patch = noise3(p[0] / 3.0, p[1] / 3.0, p[2] / 3.0, self.form.seed ^ 0xD0);
        // Sand lies on the lowest part only: a low column that fades into
        // the ground looks as if it floats.
        let line = smoothstep(-0.05, 0.22, above);
        let dust = smoothstep(0.8, 0.97, n[1]) * (0.35 + 0.45 * patch).clamp(0.0, 0.8);
        let deep = 0.72 + 0.28 * smoothstep(0.0, 3.0, above);
        let c = self.cover(p, above);
        (
            [c[0], c[1], c[2], line * (1.0 - dust)],
            [
                tone,
                (0.5 * deep * light * (0.92 + 0.12 * patch)).clamp(0.0, 1.0),
            ],
        )
    }
}

/// Makes the near mesh of a form (its picture up close, its collision).
pub fn near_mesh(form: &Form, look: &Look, palette: &Palette, ground: &Ground) -> RockMesh {
    match &form.own {
        Some(Own::Columns(c)) => c.mesh(form, look, palette, ground, false),
        Some(Own::Logs(l)) => l.mesh(form, palette, ground, false),
        None => mesh_form(form, look, palette, ground, form.voxel_m),
    }
}

/// Makes the far mesh of a form. `near`: its near mesh. The coarse voxels can
/// show a lump that the near mesh has not (a loose bit, a thin tip), or lose one,
/// and it would come and go in the view: then the far mesh gets smaller voxels.
pub fn far_mesh(
    form: &Form,
    look: &Look,
    palette: &Palette,
    ground: &Ground,
    near: &RockMesh,
) -> RockMesh {
    /// A far vertex this far from the near mesh is on such a lump, in metres.
    const LUMP_M: f32 = 1.8;
    match &form.own {
        Some(Own::Columns(c)) => c.mesh(form, look, palette, ground, true),
        Some(Own::Logs(l)) => l.mesh(form, palette, ground, true),
        None => {
            let mut v = form.far_voxel_m();
            loop {
                let far = mesh_form(form, look, palette, ground, v);
                let lump = |p: &V3, other: &RockMesh| {
                    p[1] > ground.height(p[0], p[2]) + LUMP_M
                        && other.positions.iter().all(|q| {
                            let d = sub(*p, *q);
                            d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > LUMP_M * LUMP_M
                        })
                };
                let fine = v <= form.voxel_m * 1.05;
                // The same for a tooth of the near mesh that goes away. (Its
                // vertices are close to each other: some of them are enough.)
                let come = || far.positions.iter().any(|p| lump(p, near));
                let gone = || near.positions.iter().step_by(4).any(|p| lump(p, &far));
                if fine || !(come() || gone()) {
                    return far;
                }
                v = (0.75 * v).max(form.voxel_m);
            }
        }
    }
}

/// The grid of a form: the first sample, the counts and the voxel.
struct Grid {
    at: V3,
    n: [usize; 3],
    v: f32,
    under: Vec<Under>,
}

fn grid(form: &Form, look: &Look, ground: &Ground, voxel_m: f32, skirt_m: f32) -> Grid {
    let (lo, hi) = form.bounds(look);
    let mut v = voxel_m;
    loop {
        let nx = ((hi[0] - lo[0]) / v).ceil() as usize + 3;
        let nz = ((hi[2] - lo[2]) / v).ceil() as usize + 3;
        let (x0, z0) = (lo[0] - v, lo[2] - v);
        // The ground under each column of the grid.
        let mut under = Vec::with_capacity(nx * nz);
        let (mut gmin, mut gmax) = (f32::INFINITY, f32::NEG_INFINITY);
        for iz in 0..nz {
            for ix in 0..nx {
                let u = ground.under(x0 + ix as f32 * v, z0 + iz as f32 * v);
                gmin = gmin.min(u.y);
                gmax = gmax.max(u.y);
                under.push(u);
            }
        }
        let y0 = gmin - skirt_m - 2.0 * v;
        // The rock stops at the top of the form, and the fillet at the
        // ground under it.
        let ytop = hi[1].max((gmax + 1.0).min(hi[1] + form.fillet_m)) + 2.0 * v;
        let ny = ((ytop - y0) / v).ceil() as usize + 1;
        if nx * ny * nz <= MAX_SAMPLES {
            return Grid {
                at: [x0, y0, z0],
                n: [nx, ny, nz],
                v,
                under,
            };
        }
        v *= 1.15;
    }
}

/// The number of near triangles that a form makes, measured on a coarse
/// grid (two triangles for each edge of the grid that goes through the
/// surface; the count grows with the square of the voxel).
pub fn count_triangles(form: &Form, look: &Look, ground: &Ground) -> f32 {
    if let Some(c) = &form.own {
        return c.triangles();
    }
    let k = 2.5;
    let g = grid(form, look, ground, form.voxel_m * k, SKIRT_M);
    let [nx, ny, nz] = g.n;
    let mut row = vec![false; nx * ny];
    let mut edges = 0u32;
    for iz in 0..nz {
        let mut here = vec![false; nx * ny];
        for iy in 0..ny {
            for ix in 0..nx {
                let w = [
                    g.at[0] + ix as f32 * g.v,
                    g.at[1] + iy as f32 * g.v,
                    g.at[2] + iz as f32 * g.v,
                ];
                let i = iy * nx + ix;
                here[i] = form.field(look, w, g.under[iz * nx + ix], form.voxel_m) < 0.0;
                edges += u32::from(ix > 0 && here[i] != here[i - 1]);
                edges += u32::from(iy > 0 && here[i] != here[i - nx]);
                edges += u32::from(iz > 0 && here[i] != row[i]);
            }
        }
        row = here;
    }
    let scale = g.v / form.voxel_m;
    edges as f32 * 2.0 * scale * scale
}

/// Makes the mesh of a form with a voxel of `voxel_m`.
pub fn mesh_form(
    form: &Form,
    look: &Look,
    palette: &Palette,
    ground: &Ground,
    voxel_m: f32,
) -> RockMesh {
    mesh_field(
        form,
        look,
        palette,
        ground,
        voxel_m,
        SKIRT_M,
        |w, under, _| form.field(look, w, under, form.voxel_m),
        |p| ground.height(p[0], p[2]) - p[1],
    )
}

/// The same for any field of a form. `field_at` gives the value at a point
/// over the ground there, for a voxel. `depth` tells how deep a point is in
/// the ground (for the test that a part is not loose). The mesh goes
/// `skirt_m` under the lowest ground.
#[allow(clippy::too_many_arguments)]
pub fn mesh_field(
    form: &Form,
    look: &Look,
    palette: &Palette,
    ground: &Ground,
    voxel_m: f32,
    skirt_m: f32,
    field_at: impl Fn(V3, Under, f32) -> f32,
    depth: impl Fn(V3) -> f32,
) -> RockMesh {
    let g = grid(form, look, ground, voxel_m, skirt_m);
    let ([x0, y0, z0], [nx, ny, nz], v) = (g.at, g.n, g.v);
    let mut field = vec![0.0f32; nx * ny * nz];
    let mut box_touches = 0;
    for iz in 0..nz {
        for iy in 0..ny {
            for ix in 0..nx {
                let w = [x0 + ix as f32 * v, y0 + iy as f32 * v, z0 + iz as f32 * v];
                let mut f = field_at(w, g.under[iz * nx + ix], v);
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
        normals: buffer.normals.iter().map(|n| normalize(*n)).collect(),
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
    let (mut loose, mut loose_biggest_m) = (0, 0.0f32);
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
            let mut lo = [f32::INFINITY; 3];
            let mut hi = [f32::NEG_INFINITY; 3];
            for &i in part {
                for k in 0..3 {
                    lo[k] = lo[k].min(raw.positions[i as usize][k]);
                    hi[k] = hi[k].max(raw.positions[i as usize][k]);
                }
            }
            let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            loose_biggest_m = loose_biggest_m.max((size[0] * size[1] * size[2]).cbrt());
        }
    }
    let mut remap = vec![u32::MAX; raw.positions.len()];
    let mut out = RockMesh {
        loose_parts: loose,
        loose_biggest_m,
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
    // First all places, then the normals: near the ground, a normal goes
    // half of the way to the mean of its real faces. If not, the sun light
    // and the shadow map disagree at the foot (stripes, dark shards).
    let deep: Vec<bool> = out.positions.iter().map(|p| depth(*p) > 0.6).collect();
    for i in (0..deep.len()).filter(|i| !deep[*i]) {
        let f = |p: V3| field_at(p, ground.under(p[0], p[2]), v);
        let (p, n) = settle(f, out.positions[i], out.normals[i], v);
        out.positions[i] = p;
        out.normals[i] = n;
    }
    let mut faces = vec![[0.0f32; 3]; deep.len()];
    for t in out.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| out.positions[t[k] as usize]);
        let n = cross(super::sdf::sub(c, a), super::sdf::sub(b, a));
        for &i in t {
            faces[i as usize] = add(faces[i as usize], n);
        }
    }
    let paint = Paint::new(form, look, palette, ground, v);
    for i in 0..deep.len() {
        let (c, uv, n) = if deep[i] {
            // Nobody sees it.
            ([0.5, 0.5, 0.5, 0.0], [0.0, 0.5], out.normals[i])
        } else {
            let p = out.positions[i];
            let above = -depth(p);
            let (c, uv, n) = paint.vertex(p, out.normals[i], above);
            let near = 0.6 * (1.0 - smoothstep(0.8, 2.0, above));
            let l = dot(faces[i], faces[i]).sqrt();
            if l > 1e-9 {
                let face = scale(faces[i], near / l);
                (c, uv, normalize(add(scale(n, 1.0 - near), face)))
            } else {
                (c, uv, n)
            }
        };
        out.normals[i] = n;
        out.colours.push(c);
        out.uvs.push(uv);
    }
    let above: Vec<f32> = out.positions.iter().map(|p| -depth(*p)).collect();
    split_creases(&mut out, &above);
    out
}

/// Gives each face at a crease near the ground its own corners. One normal for
/// the two sides of a ledge fits neither: the sun light and the shadow map
/// disagree there (stripes, dark shards).
fn split_creases(out: &mut RockMesh, above: &[f32]) {
    /// The faces up to this high over the ground, in metres.
    const FOOT_M: f32 = 1.5;
    /// The cosine of the angle from which a corner is a crease.
    const CREASE: f32 = 0.74;
    for t in 0..out.indices.len() / 3 {
        let ids = [0, 1, 2].map(|k| out.indices[3 * t + k] as usize);
        if ids.iter().all(|&i| above[i] < 0.0) || ids.iter().any(|&i| above[i] > FOOT_M) {
            continue;
        }
        let [a, b, c] = ids.map(|i| out.positions[i]);
        let n = cross(super::sdf::sub(c, a), super::sdf::sub(b, a));
        let l = dot(n, n).sqrt();
        if l < 1e-6 {
            continue;
        }
        let face = scale(n, 1.0 / l);
        for (k, &i) in ids.iter().enumerate() {
            let own = out.normals[i];
            let along = dot(own, face);
            if along >= CREASE {
                continue;
            }
            // Turned to the face until it is well inside the limit.
            let side = add(own, scale(face, -along));
            let s = dot(side, side).sqrt().max(1e-6);
            let normal = normalize(add(scale(face, 0.85), scale(side, 0.5 / s)));
            out.indices[3 * t + k] = out.positions.len() as u32;
            out.positions.push(out.positions[i]);
            out.normals.push(normal);
            out.colours.push(out.colours[i]);
            out.uvs.push(out.uvs[i]);
        }
    }
}

/// Moves a vertex onto the true surface. Gives its place and its normal.
fn settle(f: impl Fn(V3) -> f32, start: V3, n0: V3, v: f32) -> (V3, V3) {
    let slope = |p: V3, e: f32| -> V3 {
        // Four samples on the corners of a tetrahedron.
        const K: [V3; 4] = [
            [1.0, -1.0, -1.0],
            [-1.0, -1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
        ];
        let mut g = [0.0; 3];
        for k in K {
            g = add(g, scale(k, f(add(p, scale(k, e)))));
        }
        scale(g, 1.0 / (4.0 * e))
    };
    let mut p = start;
    let mut n = n0;
    for _ in 0..2 {
        let g = slope(p, 0.3 * v);
        let g2 = dot(g, g);
        if g2 < 0.04 {
            break;
        }
        n = normalize(g);
        let step = (f(p) / g2.sqrt()).clamp(-0.35 * v, 0.35 * v);
        p = add(p, scale(n, -step));
    }
    // A vertex must not go far from its cell: the triangles would fold.
    let d = super::sdf::sub(p, start);
    let l = dot(d, d).sqrt();
    if l > 0.6 * v {
        p = add(start, scale(d, 0.6 * v / l));
    }
    // The normal of Surface Nets keeps a wrong slope at a crease small.
    (p, normalize(add(scale(n, 0.75), scale(n0, 0.25))))
}

//! The SDF of the caves, the spatial grid, the bound check and the
//! queries.
//!
//! Each shape has a "base" distance without the wall bumps. The wall
//! bumps add one shared noise value `n` (-1 to 1) times the bump height
//! of the shape. A shape counts at a point only if its base distance is
//! less than its reach. This rule depends only on the point. Thus a
//! point query, a chunk fill and a brute-force loop over all shapes give
//! the same bits, and two chunks agree at their shared samples.

use super::duct::{AirOwner, Duct, StoneShape};
use super::forms::{self, Gours, Mat, Sponge, CARVE_SMOOTH_M};
use super::grain::{Grain, GrainWorld};
use super::noise3::{fbm3, noise3};
use super::{
    CaveKind, CaveParams, CaveSystem, Caves, ChamberRef, EdgeKind, MouthKind, NodeKind, RockKind,
};
use crate::detmath::exp;
use crate::detmath::smoothstep;
use crate::heightmap::HeightMap;
use rayon::prelude::*;
use std::sync::Arc;

/// The cave value is never larger than this, in metres. Values far
/// inside the rock do not matter for meshes or queries.
pub(crate) const FAR_M: f32 = 6.0;
/// The grain counts to this depth in the air, past its own height.
const GRAIN_DEEP_M: f32 = 3.0;
/// The side of the small blocks of a fill, in samples.
const FILL_BLOCK: usize = 9;
/// A safe upper limit for the slope of the air value along a ray. The
/// wall bumps make the field change faster than 1 m for each metre.
const RAY_LIPSCHITZ: f32 = 4.0;
/// The bumps of a chamber floor, as a part of the bumps of its walls.
pub(crate) const FLOOR_BUMPS: f32 = 0.3;
/// The rough bumps of a floor, as a part of the rough bumps of its walls.
const FLOOR_ROUGH: f32 = 0.3;
/// The bumps of the cut in front of a hillside mouth, as a part of the
/// bumps of a tunnel of its width.
const CUT_BUMPS: f32 = 0.3;
/// The depth below the ground where the hole test looks for cave air.
pub(super) const HOLE_PROBE_M: f32 = 0.25;
/// The cave value is never smaller than minus this, in metres. Deep air
/// far from all walls does not matter for meshes or queries, and the
/// limit lets a rock form stop at its reach with no step in the field.
pub(crate) const DEEP_M: f32 = 12.0;

/// The lip of a mouth is worn round over this distance, in metres: the
/// smooth join of the open air and the cave air. A sharp lip made teeth in
/// the 1 m mesh. It takes away at most a quarter of this.
pub(crate) const LIP_ROUND_M: f32 = 1.8;

#[derive(Clone, Debug)]
pub(crate) enum Form {
    /// A flattened ball (an ellipsoid with axes `rx`, `hy`, `rx`) with a
    /// flat floor at `floor_y`. `ratio` is `rx / hy` (1 or more).
    Chamber {
        c: [f32; 3],
        rx: f32,
        hy: f32,
        ratio: f32,
        floor_y: f32,
    },
    /// A capsule from `a` to `b` with radius `ra` at `a` and `rb` at `b`.
    Tube {
        a: [f32; 3],
        ab: [f32; 3],
        inv_len2: f32,
        ra: f32,
        rb: f32,
    },
    /// An upright cylinder with flat ends, from `c` (the middle of the
    /// bottom) up `h` metres. The radius is `r0` at the bottom and `r1`
    /// at the top.
    Cyl {
        c: [f32; 3],
        h: f32,
        r0: f32,
        r1: f32,
    },
    /// A flat slab of rock along a part of a path: a box with rounded
    /// edges, `len` long from `a` along `e`, `w` wide each side of it
    /// (along `s`) and `t` thick each side of it (along `u`, near up).
    /// Bridges and arches are chains of slabs, so they are flat decks
    /// and not round logs.
    Slab {
        a: [f32; 3],
        e: [f32; 3],
        s: [f32; 3],
        u: [f32; 3],
        len: f32,
        w: f32,
        t: f32,
    },
    /// A swept solid with a flat floor (`duct.rs`): canyons, halls, bells,
    /// pillars.
    Duct(Duct),
    /// The network of a gyroid that fills a room (`forms.rs`).
    Sponge(Arc<Sponge>),
    /// Rimstone terraces against a wall (`forms.rs`).
    Gours(Arc<Gours>),
}

/// The distance to a slab (see [`Form::Slab`]). Each end reaches half a
/// thickness past `len`, so the slabs of a chain overlap at the bends.
/// `size` is the length, the half width and the half thickness.
fn slab_dist(
    p: [f32; 3],
    a: [f32; 3],
    e: [f32; 3],
    s: [f32; 3],
    u: [f32; 3],
    size: [f32; 3],
) -> f32 {
    let [l, w, t] = size;
    let ap = sub(p, a);
    let k = 0.35 * t;
    let qx = (dot(ap, e) - l * 0.5).abs() - (l * 0.5 + t * 0.5) + k;
    let qy = dot(ap, u).abs() - t + k;
    let qz = dot(ap, s).abs() - w + k;
    let out = len([qx.max(0.0), qy.max(0.0), qz.max(0.0)]);
    out + qx.max(qy).max(qz).min(0.0) - k
}

/// The shared noise values at one point: the big wall bumps (`n`), the
/// ridged rough bumps (`ridge`) and the phase of the rock layers
/// (`layer`). Each is from -1 to 1 (`layer` from -0.5 to 0.5).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bumps {
    pub n: f32,
    pub ridge: f32,
    pub layer: f32,
    /// How far a floor is moved up, in parts of its step height.
    pub tread: f32,
}

impl Bumps {
    /// No rough bumps and no layers (the coarse far walls).
    #[inline]
    fn smooth(self) -> Self {
        Self {
            ridge: 0.0,
            layer: 0.0,
            tread: 0.0,
            ..self
        }
    }
}

/// The part of the graph that a shape comes from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Owner {
    Node(u32),
    Edge,
    /// A rock form in the cave air (a column, an arch ...). It takes
    /// air away.
    Rock,
    /// A bed cut into the finished floor, also through a rock form.
    Carve,
}

#[derive(Clone, Debug)]
pub(crate) struct Shape {
    pub form: Form,
    /// The height of the wall bumps.
    pub noise_m: f32,
    /// The height of the rough (ridged) bumps of the walls.
    pub rough_m: f32,
    /// How far the rock layers push out of the walls.
    pub layer_m: f32,
    /// A chamber: the height of the large bumps of its floor.
    pub relief_m: f32,
    /// How the rock breaks here (`grain.rs`), and the height of a step of
    /// the floor. The layers then follow the grain.
    pub grain: Grain,
    pub tread_m: f32,
    /// The smooth join with the shapes before it, in metres. Hard rocks have
    /// sharp corners. It is never more than `CaveParams::smooth_m`.
    pub join_m: f32,
    /// The rough bumps, the layers and the floor bumps together never
    /// move the value more than this (with `noise_m`: the bound).
    pub detail_m: f32,
    /// The shape counts at a point only if its base distance is less.
    pub reach_m: f32,
    /// A tube: the Lipschitz constant of its base distance.
    pub lip: f32,
    /// Outside this box the base distance is surely `reach_m` or more.
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub system: u16,
    pub owner: Owner,
    /// The distance to the nearest mouth at both ends (sky visibility).
    pub path_a: f32,
    pub path_b: f32,
    /// What its surface is made of.
    pub mat: Mat,
    /// A rock form that the far walls show too ([`Fill::Far`]).
    pub far: bool,
    /// A block of rock is in this ball, with its bumps: a quick test.
    pub ball: Option<([f32; 3], f32)>,
    /// The mouths near it (the middle and the radius) and the heights of the
    /// pools in it. The grain dies away there: the edge of the terrain and the
    /// shore need an even wall.
    /// The last number makes the ball flat: up and down counts this much more.
    pub calm: Vec<([f32; 3], f32, f32)>,
    pub shores: Vec<f32>,
}

/// A rock form is on the far walls only if it is at least this thick from
/// end to end (its radius, in metres). A thinner one is less than two of
/// the 4 m voxels, and breaks into floating bits.
const FAR_FORM_RADIUS_M: f32 = 4.0;

#[inline]
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn len(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

/// The distance to an upright cylinder with flat ends (see [`Form::Cyl`]).
#[inline]
fn cyl_dist(p: [f32; 3], c: [f32; 3], h: f32, r0: f32, r1: f32) -> f32 {
    let l = (p[0] - c[0]).hypot(p[2] - c[2]);
    let t = ((p[1] - c[1]) / h.max(1e-3)).clamp(0.0, 1.0);
    let ex = l - (r0 + (r1 - r0) * t);
    let ey = (c[1] - p[1]).max(p[1] - c[1] - h);
    if ex > 0.0 && ey > 0.0 {
        ex.hypot(ey)
    } else {
        ex.max(ey)
    }
}

/// The smooth layer curve: from 0.5 at the foot of a layer down to -0.5
/// near its top, and back to 0.5 at the next foot. `u` is the place in
/// the layer (0 to 1).
#[inline]
pub(crate) fn layer_curve(u: f32) -> f32 {
    const RISE: f32 = 0.6;
    if u < RISE {
        let v = u / RISE;
        0.5 - v * v
    } else {
        let v = (u - RISE) / (1.0 - RISE);
        -0.5 + v * v * (3.0 - 2.0 * v)
    }
}

/// Polynomial smooth maximum: the mirror of [`smin`].
#[inline]
pub(crate) fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

/// Polynomial smooth minimum. It is never more than `k` below the
/// smaller value, also after many joins in a row.
#[inline]
pub(crate) fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

impl Shape {
    /// The two easy bounds of a chamber: `s` (Lipschitz 1, never larger
    /// than the true distance outside) and `u` (`s` times `ratio`).
    #[inline]
    fn chamber_su(q: [f32; 3], rx: f32, ratio: f32) -> (f32, f32) {
        let u = len([q[0], q[1] * ratio, q[2]]) - rx;
        (u / ratio, u)
    }

    /// The distance without the wall bumps. Negative inside the shape.
    #[inline]
    pub fn base(&self, p: [f32; 3]) -> f32 {
        let (wall, floor) = self.parts(p);
        wall.max(floor)
    }

    /// The distance with the bumps of `b`, from the distances to the wall and
    /// to the floor. A chamber floor gets smaller bumps than its walls, so
    /// that the bear can walk on it. The result is never more than
    /// [`Shape::bumps_m`] from the base distance.
    #[inline]
    fn value_of(&self, (wall, floor): (f32, f32), b: Bumps) -> f32 {
        let a = self.noise_m * b.n;
        let rough = self.rough_m * b.ridge;
        let wall = wall - a + rough + self.layer_m * b.layer;
        let floor = floor - a * FLOOR_BUMPS + rough * FLOOR_ROUGH - self.relief_m * b.n
            + self.tread_m * b.tread;
        wall.max(floor)
    }

    /// A rock form: the cave value that it gives (positive in the rock,
    /// negative in the air around it), with the bumps of `b`, from its base
    /// distance.
    #[inline]
    fn rock_value_of(&self, base: f32, b: Bumps) -> f32 {
        -base - self.noise_m * b.n + self.rough_m * b.ridge + self.layer_m * b.layer
    }

    /// The bound of all bumps of this shape.
    #[inline]
    pub fn bumps_m(&self) -> f32 {
        self.noise_m + self.detail_m
    }

    #[inline]
    pub fn is_rock(&self) -> bool {
        matches!(self.owner, Owner::Rock)
    }

    /// The distance to the wall (or the tube) and to the floor plane.
    /// A tube has no floor plane.
    #[inline]
    fn parts(&self, p: [f32; 3]) -> (f32, f32) {
        match self.form {
            Form::Chamber {
                c,
                rx,
                hy,
                ratio,
                floor_y,
            } => {
                let q = sub(p, c);
                let (s, u) = Self::chamber_su(q, rx, ratio);
                // Inigo Quilez's ellipsoid estimate. It is near the true
                // distance; the clamp keeps it between the two bounds.
                let k0 = len([q[0] / rx, q[1] / hy, q[2] / rx]);
                let k1 = len([q[0] / (rx * rx), q[1] / (hy * hy), q[2] / (rx * rx)]);
                let est = if k1 > 1e-12 {
                    k0 * (k0 - 1.0) / k1
                } else {
                    -hy
                };
                let (lo, hi) = if s < u { (s, u) } else { (u, s) };
                (est.clamp(lo, hi), floor_y - p[1])
            }
            Form::Tube {
                a,
                ab,
                inv_len2,
                ra,
                rb,
            } => {
                let ap = sub(p, a);
                let t = (dot(ap, ab) * inv_len2).clamp(0.0, 1.0);
                let d = [ap[0] - ab[0] * t, ap[1] - ab[1] * t, ap[2] - ab[2] * t];
                (len(d) - (ra + (rb - ra) * t), f32::NEG_INFINITY)
            }
            Form::Cyl { c, h, r0, r1 } => (cyl_dist(p, c, h, r0, r1), f32::NEG_INFINITY),
            Form::Slab {
                a,
                e,
                s,
                u,
                len,
                w,
                t,
            } => (slab_dist(p, a, e, s, u, [len, w, t]), f32::NEG_INFINITY),
            Form::Duct(ref d) => d.parts(p),
            Form::Sponge(ref g) => (g.dist(p), f32::NEG_INFINITY),
            Form::Gours(ref g) => (g.dist(p), f32::NEG_INFINITY),
        }
    }

    /// The lowest and the highest base distance in a ball with centre
    /// `c` and radius `r`.
    pub fn base_bounds(&self, c: [f32; 3], r: f32) -> (f32, f32) {
        match self.form {
            Form::Chamber {
                c: centre,
                rx,
                ratio,
                floor_y,
                ..
            } => {
                let (s, u) = Self::chamber_su(sub(c, centre), rx, ratio);
                let lo = (s - r).min(u - ratio * r);
                let hi = (s + r).max(u + ratio * r);
                let plane = floor_y - c[1];
                (lo.max(plane - r), hi.max(plane + r))
            }
            Form::Tube { .. }
            | Form::Cyl { .. }
            | Form::Slab { .. }
            | Form::Duct(_)
            | Form::Sponge(_)
            | Form::Gours(_) => {
                let b = self.base(c);
                (b - self.lip * r, b + self.lip * r)
            }
        }
    }

    #[inline]
    fn outside_box(&self, p: [f32; 3]) -> bool {
        p[0] < self.lo[0]
            || p[0] > self.hi[0]
            || p[1] < self.lo[1]
            || p[1] > self.hi[1]
            || p[2] < self.lo[2]
            || p[2] > self.hi[2]
    }

    /// 0 at a mouth, 1 where the walls have all their bumps.
    fn far_from_mouths(&self, p: [f32; 3]) -> f32 {
        self.calm.iter().fold(1.0, |part, (c, r, flat)| {
            let mut d = sub(p, *c);
            d[1] *= flat;
            part.min(smoothstep(*r, r + CALM_M, dot(d, d).sqrt()))
        })
    }

    /// The distance to the nearest mouth at the point of the shape that
    /// is nearest to `p`.
    fn path_at(&self, p: [f32; 3]) -> f32 {
        match self.form {
            Form::Chamber { .. }
            | Form::Cyl { .. }
            | Form::Slab { .. }
            | Form::Sponge(_)
            | Form::Gours(_) => self.path_a,
            Form::Tube {
                a, ab, inv_len2, ..
            } => {
                let t = (dot(sub(p, a), ab) * inv_len2).clamp(0.0, 1.0);
                self.path_a + (self.path_b - self.path_a) * t
            }
            Form::Duct(ref d) => self.path_a + (self.path_b - self.path_a) * d.t_of(p),
        }
    }
}

/// Makes the SDF shapes from the cave graph.
pub(crate) fn make_shapes(
    systems: &[CaveSystem],
    params: &CaveParams,
    world: Option<&GrainWorld>,
) -> Vec<Shape> {
    let k = params.smooth_m;
    let rough_of = |part: f32, size: f32| (part * size).min(params.rough_max_m).max(0.0);
    let mut shapes = Vec::new();
    for sys in systems {
        for (ni, n) in sys.nodes.iter().enumerate() {
            if n.kind != NodeKind::Chamber || n.own {
                continue;
            }
            let (rx, hy) = (n.radius_m, n.half_height_m);
            let ratio = rx / hy;
            let noise = (params.chamber_noise_part * hy).min(params.noise_max_m);
            let rough = rough_of(params.chamber_rough_part, hy);
            let layer = params.strata_depth_m;
            // The walls move by the rough bumps and half the layers; the
            // floor by its own part of the bumps and its relief.
            let detail = (rough + 0.5 * layer)
                .max(n.relief_m + FLOOR_ROUGH * rough - (1.0 - FLOOR_BUMPS) * noise);
            let reach = FAR_M + 2.0 * k + noise + detail;
            let c = n.pos;
            let side = rx + reach * ratio;
            shapes.push(Shape {
                form: Form::Chamber {
                    c,
                    rx,
                    hy,
                    ratio,
                    floor_y: n.floor_y,
                },
                noise_m: noise,
                rough_m: rough,
                layer_m: layer,
                relief_m: n.relief_m,
                grain: Grain::Soft,
                tread_m: 0.0,
                join_m: params.smooth_m,
                detail_m: detail,
                reach_m: reach,
                lip: 1.0,
                lo: [c[0] - side, n.floor_y.max(c[1] - hy) - reach, c[2] - side],
                hi: [c[0] + side, c[1] + hy + reach, c[2] + side],
                system: sys.index as u16,
                owner: Owner::Node(ni as u32),
                path_a: n.mouth_path_m,
                path_b: n.mouth_path_m,
                mat: Mat::Wall,
                far: false,
                ball: None,
                calm: Vec::new(),
                shores: Vec::new(),
            });
        }
        for e in &sys.edges {
            if e.kind == EdgeKind::Inside || e.own {
                continue;
            }
            let scale = if e.kind == EdgeKind::Shaft {
                params.shaft_light_scale
            } else {
                1.0
            };
            let (da, db) = (sys.nodes[e.a].mouth_path_m, sys.nodes[e.b].mouth_path_m);
            let mut along = 0.0;
            for j in 0..e.path.len().saturating_sub(1) {
                let (a, b) = (e.path[j], e.path[j + 1]);
                let (ra, rb) = (e.radii[j], e.radii[j + 1]);
                let ab = sub(b, a);
                let l2 = dot(ab, ab).max(1e-6);
                let seg = l2.sqrt();
                let noise = (params.tunnel_noise_part * ra.max(rb)).min(params.noise_max_m);
                // A shaft keeps clean walls, so its hole in the ground
                // stays open.
                let (rough, layer) = if e.kind == EdgeKind::Shaft {
                    (rough_of(params.tunnel_rough_part * 0.5, ra.min(rb)), 0.0)
                } else {
                    (
                        rough_of(params.tunnel_rough_part, ra.min(rb)),
                        params.strata_depth_m * 0.5,
                    )
                };
                let detail = rough + 0.5 * layer;
                let reach = FAR_M + 2.0 * k + noise + detail;
                let grow = ra.max(rb) + reach;
                let path = |s: f32| (da + s * scale).min(db + (e.length_m - s) * scale);
                shapes.push(Shape {
                    form: Form::Tube {
                        a,
                        ab,
                        inv_len2: 1.0 / l2,
                        ra,
                        rb,
                    },
                    noise_m: noise,
                    rough_m: rough,
                    layer_m: layer,
                    relief_m: 0.0,
                    grain: Grain::Soft,
                    tread_m: 0.0,
                    join_m: params.smooth_m,
                    detail_m: detail,
                    reach_m: reach,
                    lip: 1.0 + (rb - ra).abs() / seg,
                    lo: [
                        a[0].min(b[0]) - grow,
                        a[1].min(b[1]) - grow,
                        a[2].min(b[2]) - grow,
                    ],
                    hi: [
                        a[0].max(b[0]) + grow,
                        a[1].max(b[1]) + grow,
                        a[2].max(b[2]) + grow,
                    ],
                    system: sys.index as u16,
                    owner: Owner::Edge,
                    path_a: path(along),
                    path_b: path(along + seg),
                    mat: Mat::Wall,
                    far: false,
                    ball: None,
                    calm: Vec::new(),
                    shores: Vec::new(),
                });
                along += seg;
            }
        }
        // The cuts in front of the hillside mouths: open boxes of air
        // with a flat floor. They see the sky (a path of 0).
        for c in &sys.cuts {
            let w = c.half_width_m;
            // Small bumps: the floor of the cut is flat enough to walk,
            // and the rock layers give the walls their look.
            let noise = (params.tunnel_noise_part * w * CUT_BUMPS).min(params.noise_max_m);
            let rough = rough_of(params.tunnel_rough_part * CUT_BUMPS, w);
            let layer = params.strata_depth_m * 0.5;
            let detail = rough + 0.5 * layer;
            let reach = FAR_M + 2.0 * k + noise + detail;
            let t = ((c.top_y - c.back[1]) * 0.5).max(1.0);
            let out = [c.out[0], 0.0, c.out[1]];
            let side = [-c.out[1], 0.0, c.out[0]];
            let a = [
                c.back[0] + out[0] * t * 0.5,
                c.back[1] + t,
                c.back[2] + out[2] * t * 0.5,
            ];
            let l = (c.length_m - t).max(0.5);
            let far = l + t * 0.5;
            let ends = [
                [c.back[0], c.back[2]],
                [a[0] + out[0] * far, a[2] + out[2] * far],
            ];
            let grow = w + reach;
            let (x0, x1) = (ends[0][0].min(ends[1][0]), ends[0][0].max(ends[1][0]));
            let (z0, z1) = (ends[0][1].min(ends[1][1]), ends[0][1].max(ends[1][1]));
            shapes.push(Shape {
                form: Form::Slab {
                    a,
                    e: out,
                    s: side,
                    u: [0.0, 1.0, 0.0],
                    len: l,
                    w,
                    t,
                },
                noise_m: noise,
                rough_m: rough,
                layer_m: layer,
                relief_m: 0.0,
                grain: Grain::Soft,
                tread_m: 0.0,
                join_m: params.smooth_m,
                detail_m: detail,
                reach_m: reach,
                lip: 1.0,
                lo: [x0 - grow, c.back[1] - reach, z0 - grow],
                hi: [x1 + grow, c.back[1] + 2.0 * t + reach, z1 + grow],
                system: sys.index as u16,
                owner: Owner::Edge,
                path_a: 0.0,
                path_b: 0.0,
                mat: Mat::Wall,
                far: false,
                ball: None,
                calm: Vec::new(),
                shores: Vec::new(),
            });
        }
        // The hollows: air cylinders that join the chamber air.
        for v in &sys.voids {
            let (r0, r1, h) = (v.radius_bottom_m, v.radius_top_m, v.height_m.max(0.5));
            let noise = (params.tunnel_noise_part * r0.min(r1)).min(params.noise_max_m);
            let rough = rough_of(params.tunnel_rough_part, r0.min(r1));
            let layer = params.strata_depth_m * 0.5;
            let detail = rough + 0.5 * layer;
            let reach = FAR_M + 2.0 * k + noise + detail;
            let grow = r0.max(r1) + reach;
            let c = v.base;
            let path = sys.nodes[v.node].mouth_path_m;
            shapes.push(Shape {
                form: Form::Cyl { c, h, r0, r1 },
                noise_m: noise,
                rough_m: rough,
                layer_m: layer,
                relief_m: 0.0,
                grain: Grain::Soft,
                tread_m: 0.0,
                join_m: params.smooth_m,
                detail_m: detail,
                reach_m: reach,
                lip: (1.0 + ((r1 - r0) / h).powi(2)).sqrt(),
                lo: [c[0] - grow, c[1] - reach, c[2] - grow],
                hi: [c[0] + grow, c[1] + h + reach, c[2] + grow],
                system: sys.index as u16,
                owner: Owner::Edge,
                path_a: path,
                path_b: path,
                mat: Mat::Wall,
                far: false,
                ball: None,
                calm: Vec::new(),
                shores: Vec::new(),
            });
        }
        for rock in &sys.rocks {
            // A bridge is a flat slab, thinner than its radius.
            let far = !matches!(rock.kind, RockKind::Bridge | RockKind::Arch)
                && rock.radii.iter().all(|r| *r >= FAR_FORM_RADIUS_M);
            let rock_shape = |form: Form,
                              r_small: f32,
                              r_big: f32,
                              lip: f32,
                              lo: [f32; 3],
                              hi: [f32; 3],
                              layer: f32| {
                let noise = (params.rock_noise_part * r_small).min(params.noise_max_m);
                let rough = rough_of(params.tunnel_rough_part, r_small);
                let detail = rough + 0.5 * layer;
                // Past this distance the rock never changes the value
                // (the value is never below -DEEP_M).
                let reach = DEEP_M + params.rock_smooth_m + noise + detail;
                let _ = r_big;
                Shape {
                    form,
                    noise_m: noise,
                    rough_m: rough,
                    layer_m: layer,
                    relief_m: 0.0,
                    grain: Grain::Soft,
                    tread_m: 0.0,
                    join_m: params.smooth_m,
                    detail_m: detail,
                    reach_m: reach,
                    lip,
                    lo,
                    hi,
                    system: sys.index as u16,
                    owner: Owner::Rock,
                    path_a: f32::INFINITY,
                    path_b: f32::INFINITY,
                    mat: Mat::Wall,
                    far,
                    ball: None,
                    calm: Vec::new(),
                    shores: Vec::new(),
                }
            };
            if matches!(rock.kind, RockKind::Mesa | RockKind::Ledge) {
                let (a, b) = (rock.path[0], rock.path[rock.path.len() - 1]);
                let (r0, r1) = (rock.radii[0], rock.radii[rock.radii.len() - 1]);
                let h = (b[1] - a[1]).max(0.5);
                // Half layers: bands on the cliffs, not a stack of discs.
                // A terrace step gets a quarter, so its edge stays sharp.
                let ledge = rock.kind == RockKind::Ledge;
                // A tall thin tower gets few layers too: on a thin block
                // they look like a stack of discs.
                let tower = (b[1] - a[1]) > 2.5 * rock.radii[rock.radii.len() - 1];
                let layer = params.strata_depth_m * if ledge || tower { 0.2 } else { 0.5 };
                let mut sh = rock_shape(
                    Form::Cyl { c: a, h, r0, r1 },
                    r0.min(r1),
                    r0.max(r1),
                    (1.0 + ((r1 - r0) / h).powi(2)).sqrt(),
                    [0.0; 3],
                    [0.0; 3],
                    layer,
                );
                // A mesa keeps its steep sides and flat top: small big
                // bumps. Its box grows with all bumps.
                sh.noise_m = if ledge {
                    (0.08 * r0.min(r1)).min(1.2)
                } else {
                    (0.2 * r0.min(r1)).min(3.5)
                };
                sh.reach_m = DEEP_M + params.rock_smooth_m + sh.noise_m + sh.detail_m;
                let grow = r0.max(r1) + sh.reach_m;
                sh.lo = [a[0] - grow, a[1] - sh.reach_m, a[2] - grow];
                sh.hi = [a[0] + grow, a[1] + h + sh.reach_m, a[2] + grow];
                shapes.push(sh);
                continue;
            }
            // A part of a chain changes its radius at most 1.5 times, and
            // its bumps follow the smaller end, so a thin tip gets small
            // bumps and does not break up into floating bits.
            for j in 0..rock.path.len().saturating_sub(1) {
                let (a0, b0) = (rock.path[j], rock.path[j + 1]);
                let (ra0, rb0) = (rock.radii[j], rock.radii[j + 1]);
                let ratio = ra0.max(rb0) / ra0.min(rb0).max(0.1);
                let parts = if ratio > 1.5 {
                    ((ratio.ln() / 1.5f32.ln()).ceil() as usize).clamp(1, 6)
                } else {
                    1
                };
                for q in 0..parts {
                    let t0 = q as f32 / parts as f32;
                    let t1 = (q + 1) as f32 / parts as f32;
                    let lerp = |t: f32| {
                        [
                            a0[0] + (b0[0] - a0[0]) * t,
                            a0[1] + (b0[1] - a0[1]) * t,
                            a0[2] + (b0[2] - a0[2]) * t,
                        ]
                    };
                    let (a, b) = (lerp(t0), lerp(t1));
                    let (ra, rb) = (ra0 + (rb0 - ra0) * t0, ra0 + (rb0 - ra0) * t1);
                    let ab = sub(b, a);
                    let l2 = dot(ab, ab).max(1e-6);
                    let seg = l2.sqrt();
                    let flat = matches!(rock.kind, RockKind::Bridge | RockKind::Arch);
                    let r_mid = (ra + rb) * 0.5;
                    let form = if flat {
                        // A flat deck: wider than thick, with its top
                        // where the top of the round span was.
                        let e = [ab[0] / seg, ab[1] / seg, ab[2] / seg];
                        let up = [-e[0] * e[1], 1.0 - e[1] * e[1], -e[2] * e[1]];
                        let ul = len(up).max(1e-3);
                        let u = [up[0] / ul, up[1] / ul, up[2] / ul];
                        let s = [
                            e[1] * u[2] - e[2] * u[1],
                            e[2] * u[0] - e[0] * u[2],
                            e[0] * u[1] - e[1] * u[0],
                        ];
                        let t = r_mid * params.slab_thick_part;
                        let lift = r_mid - t;
                        Form::Slab {
                            a: [a[0] + u[0] * lift, a[1] + u[1] * lift, a[2] + u[2] * lift],
                            e,
                            s,
                            u,
                            len: seg,
                            w: r_mid * params.slab_width_part,
                            t,
                        }
                    } else {
                        Form::Tube {
                            a,
                            ab,
                            inv_len2: 1.0 / l2,
                            ra,
                            rb,
                        }
                    };
                    let lip = if flat {
                        1.0
                    } else {
                        1.0 + (rb - ra).abs() / seg
                    };
                    let mut sh = rock_shape(
                        form,
                        ra.min(rb),
                        ra.max(rb),
                        lip,
                        [0.0; 3],
                        [0.0; 3],
                        // No layers on columns, spikes and arches: they
                        // made rings like a stack of discs.
                        0.0,
                    );
                    if flat {
                        // A deck is rough rock, not a smooth log.
                        sh.rough_m = rough_of(params.bridge_rough_part, ra.min(rb));
                        sh.detail_m = sh.rough_m;
                        sh.reach_m = DEEP_M + params.rock_smooth_m + sh.noise_m + sh.detail_m;
                    }
                    let grow = ra.max(rb) * params.slab_width_part.max(1.0) + sh.reach_m;
                    sh.lo = [
                        a[0].min(b[0]) - grow,
                        a[1].min(b[1]) - grow,
                        a[2].min(b[2]) - grow,
                    ];
                    sh.hi = [
                        a[0].max(b[0]) + grow,
                        a[1].max(b[1]) + grow,
                        a[2].max(b[2]) + grow,
                    ];
                    shapes.push(sh);
                }
            }
        }
        ducts(sys, params, &mut shapes);
        forms::shapes(sys, params, &mut shapes);
    }
    if let Some(w) = world {
        for s in &mut shapes {
            let sys = &systems[s.system as usize];
            dress(s, w, sys.kind, params);
            if s.grain != Grain::Soft {
                calm(s, sys);
                // The corners at a mouth and at a pool are round: a sharp one
                // is a kink in the edge of the terrain and in the shore.
                if !s.calm.is_empty() || !s.shores.is_empty() {
                    s.join_m = params.smooth_m;
                }
            }
        }
    }
    shapes
}

/// The grain comes back over this distance from a mouth, in metres.
const CALM_M: f32 = 4.0;
/// The part of the grain that hard rock keeps at a mouth.
const MOUTH_GRAIN: f32 = 0.7;
/// The rim of a wide pit is even this far over and under the ground, in metres.
const EDGE_DEEP_M: f32 = 6.0;
/// The wall is even this far over and under a shore, and has its whole grain
/// at the second distance, in metres.
const SHORE_M: (f32, f32) = (0.7, 1.9);

/// Notes the mouths and the pools of a shape.
fn calm(s: &mut Shape, sys: &CaveSystem) {
    let gap = |p: [f32; 3]| {
        let d = [0, 1, 2].map(|k| (s.lo[k] - p[k]).max(p[k] - s.hi[k]).max(0.0));
        dot(d, d).sqrt()
    };
    s.calm = sys
        .mouths
        .iter()
        .flat_map(|m| {
            let r = 1.3 * m.radius_m + 2.0;
            // A pit that broke open goes on beside its shaft: only its edge.
            let wide = (m.exempt_radius_m - 5.0) / 1.4 + 1.5;
            let edge = m.kind == MouthKind::Sinkhole && wide > r + 1.0;
            [
                Some((m.pos, r, 1.0)),
                edge.then_some((m.pos, wide, wide / EDGE_DEEP_M)),
            ]
        })
        .flatten()
        .chain(sys.extra.faces.iter().map(|(p, r)| (*p, *r, 1.0)))
        .filter(|(p, r, _)| gap(*p) < r + CALM_M)
        .collect();
    s.shores = sys
        .extra
        .pools
        .iter()
        .filter(|p| gap([p.at[0], p.level, p.at[2]]) < 1.0)
        .map(|p| p.level)
        .collect();
    s.shores.sort_by(f32::total_cmp);
    s.shores.dedup();
}

/// Gives a shape the grain of the rock at its middle.
fn dress(s: &mut Shape, w: &GrainWorld, kind: CaveKind, params: &CaveParams) {
    if matches!(s.owner, Owner::Carve) || s.mat != Mat::Wall {
        return;
    }
    let (x, z) = ((s.lo[0] + s.hi[0]) * 0.5, (s.lo[2] + s.hi[2]) * 0.5);
    s.grain = match kind {
        CaveKind::LavaTube => Grain::Lining,
        _ => GrainWorld::of(w.geology.rock_at(x, z)),
    };
    if s.grain == Grain::Soft {
        return;
    }
    let join: f32 = match s.grain {
        Grain::Slabs | Grain::Blocks | Grain::Columns => 0.6,
        Grain::Beds => 0.9,
        Grain::Knobs | Grain::Cups => 1.4,
        _ => 2.0,
    };
    s.join_m = join.min(params.smooth_m);
    // The round balls and tubes of a kind, and the halls of the old plan, have
    // the ridges of the old walls. The grain takes their place.
    if !matches!(s.form, Form::Duct(_)) {
        let small = match s.form {
            Form::Chamber { hy, .. } => hy,
            Form::Tube { ra, rb, .. } => ra.min(rb),
            _ => 0.0,
        };
        if small <= 0.0 || s.is_rock() {
            s.grain = Grain::Soft;
            return;
        }
        s.layer_m = grain_depth(s.grain, small);
        s.rough_m = 0.0;
        let hard = !matches!(s.grain, Grain::Cups | Grain::Flutes | Grain::Lining);
        if hard {
            s.noise_m *= 0.6;
        }
    }
    if !s.is_rock() {
        let narrow = match s.form {
            Form::Duct(d) => d.half[0].min(d.half[1]).min(d.high[0].min(d.high[1]) * 0.4),
            Form::Tube { .. } => 0.0,
            _ => f32::MAX,
        };
        s.tread_m = (0.45 * narrow).min(GrainWorld::tread_m(s.grain));
    }
    let detail = (s.rough_m + 0.5 * s.layer_m).max(
        s.relief_m + 0.5 * s.tread_m + FLOOR_ROUGH * s.rough_m - (1.0 - FLOOR_BUMPS) * s.noise_m,
    );
    let more = detail - s.detail_m;
    s.detail_m = detail;
    if more > 0.0 {
        s.reach_m += more;
        s.lo = s.lo.map(|v| v - more);
        s.hi = s.hi.map(|v| v + more);
        if let Some((_, r)) = &mut s.ball {
            *r += more;
        }
    }
}

/// How far the grain moves a wall in all, for a way that is `small` metres
/// from its middle to its wall.
pub(crate) fn grain_depth(grain: Grain, small: f32) -> f32 {
    let (part, most) = match grain {
        Grain::Soft => (0.25, 0.9),
        Grain::Beds => (0.5, 2.2),
        Grain::Slabs => (0.6, 2.8),
        Grain::Blocks => (0.6, 2.6),
        Grain::Columns => (0.6, 2.4),
        Grain::Lining => (0.3, 1.3),
        Grain::Cups => (0.5, 1.7),
        Grain::Flutes => (0.5, 1.9),
        Grain::Knobs => (0.6, 2.2),
    };
    (part * small).min(most)
}

/// The shapes of the ducts of air and of the stones of a system
/// (`kinds/`).
fn ducts(sys: &CaveSystem, params: &CaveParams, out: &mut Vec<Shape>) {
    let grown = |(lo, hi): ([f32; 3], [f32; 3]), by: f32| (lo.map(|v| v - by), hi.map(|v| v + by));
    for f in &sys.air {
        let k = f.skin;
        // The floor moves by its own part of the bumps and its relief.
        let detail = (k.rough + 0.5 * k.layers)
            .max(f.relief_m + FLOOR_ROUGH * k.rough - (1.0 - FLOOR_BUMPS) * k.bumps);
        let reach = FAR_M + 2.0 * params.smooth_m + k.bumps + detail;
        let (lo, hi) = grown(f.duct.bounds(), reach);
        let (owner, path_a, path_b) = match f.owner {
            AirOwner::Room(n) => {
                let far = sys.nodes[n].mouth_path_m;
                (Owner::Node(n as u32), far, far)
            }
            AirOwner::Way(e, t0, t1) => {
                let e = &sys.edges[e];
                let scale = if e.kind == EdgeKind::Shaft {
                    params.shaft_light_scale
                } else {
                    1.0
                };
                let (da, db) = (sys.nodes[e.a].mouth_path_m, sys.nodes[e.b].mouth_path_m);
                let at =
                    |t: f32| (da + t * e.length_m * scale).min(db + (1.0 - t) * e.length_m * scale);
                (Owner::Edge, at(t0), at(t1))
            }
        };
        out.push(Shape {
            form: Form::Duct(f.duct),
            noise_m: k.bumps,
            rough_m: k.rough,
            layer_m: k.layers,
            relief_m: f.relief_m,
            grain: Grain::Soft,
            tread_m: 0.0,
            join_m: params.smooth_m,
            detail_m: detail,
            reach_m: reach,
            lip: f.duct.lip(),
            lo,
            hi,
            system: sys.index as u16,
            owner,
            path_a,
            path_b,
            mat: Mat::Wall,
            far: false,
            ball: None,
            calm: Vec::new(),
            shores: Vec::new(),
        });
    }
    for s in &sys.stones {
        let k = s.skin;
        let detail = k.rough + 0.5 * k.layers;
        let reach = DEEP_M + params.rock_smooth_m + k.bumps + detail;
        let (form, lip, thick, bounds) = match s.shape {
            StoneShape::Duct(d) => {
                let thin = d.prof.iter().copied().fold(f32::MAX, f32::min);
                let thick = d.half[0].min(d.half[1]) * thin;
                (Form::Duct(d), d.lip(), thick, d.bounds())
            }
            StoneShape::Block { c, axes, half } => {
                let t = half[2];
                let [e, w, u] = axes;
                // The ends of a slab reach half a thickness past its line.
                let long = (2.0 * half[0] - t).max(0.1);
                let r = [0, 1, 2].map(|i| (0..3).map(|j| axes[j][i].abs() * half[j]).sum::<f32>());
                let form = Form::Slab {
                    a: [0, 1, 2].map(|i| c[i] - e[i] * long * 0.5),
                    e,
                    s: w,
                    u,
                    len: long,
                    w: half[1],
                    t,
                };
                let lo = [0, 1, 2].map(|i| c[i] - r[i]);
                let hi = [0, 1, 2].map(|i| c[i] + r[i]);
                (form, 1.0, t, (lo, hi))
            }
        };
        let (lo, hi) = grown(bounds, reach);
        out.push(Shape {
            form,
            noise_m: k.bumps,
            rough_m: k.rough,
            layer_m: k.layers,
            relief_m: 0.0,
            grain: Grain::Soft,
            tread_m: 0.0,
            join_m: params.smooth_m,
            detail_m: detail,
            reach_m: reach,
            lip,
            lo,
            hi,
            system: sys.index as u16,
            owner: Owner::Rock,
            path_a: f32::INFINITY,
            path_b: f32::INFINITY,
            mat: Mat::Wall,
            far: thick >= FAR_FORM_RADIUS_M,
            ball: match s.shape {
                StoneShape::Block { .. } => {
                    let (c, r) = s.shape.ball();
                    Some((c, r + k.bumps + detail))
                }
                StoneShape::Duct(_) => None,
            },
            calm: Vec::new(),
            shores: Vec::new(),
        });
    }
}

/// A grid of square columns over the zone. Each column lists the shapes
/// whose box touches it, in the order of the shape list.
#[derive(Clone, Debug)]
pub(crate) struct Grid {
    half: f32,
    cell: f32,
    n: usize,
    starts: Vec<u32>,
    items: Vec<u32>,
}

impl Grid {
    pub fn new(shapes: &[Shape], half: f32, cell: f32) -> Self {
        let cell = cell.max(1.0);
        let n = ((2.0 * half / cell).ceil() as usize).max(1);
        let mut lists: Vec<Vec<u32>> = vec![Vec::new(); n * n];
        let mut grid = Self {
            half,
            cell,
            n,
            starts: Vec::new(),
            items: Vec::new(),
        };
        for (i, s) in shapes.iter().enumerate() {
            let (x0, z0) = grid.column(s.lo[0], s.lo[2]);
            let (x1, z1) = grid.column(s.hi[0], s.hi[2]);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    lists[z * n + x].push(i as u32);
                }
            }
        }
        grid.starts.reserve(n * n + 1);
        for list in &lists {
            grid.starts.push(grid.items.len() as u32);
            grid.items.extend_from_slice(list);
        }
        grid.starts.push(grid.items.len() as u32);
        grid
    }

    /// The column of a point. Points outside the zone use the nearest
    /// column at the border.
    #[inline]
    fn column(&self, x: f32, z: f32) -> (usize, usize) {
        let max = self.n as isize - 1;
        let cx = (((x + self.half) / self.cell).floor() as isize).clamp(0, max) as usize;
        let cz = (((z + self.half) / self.cell).floor() as isize).clamp(0, max) as usize;
        (cx, cz)
    }

    #[inline]
    fn at(&self, x: f32, z: f32) -> &[u32] {
        let (cx, cz) = self.column(x, z);
        let i = cz * self.n + cx;
        &self.items[self.starts[i] as usize..self.starts[i + 1] as usize]
    }

    /// All shapes in the columns that touch a rectangle, sorted.
    fn in_rect(&self, x0: f32, z0: f32, x1: f32, z1: f32) -> Vec<u32> {
        let (cx0, cz0) = self.column(x0, z0);
        let (cx1, cz1) = self.column(x1, z1);
        let mut ids = Vec::new();
        for z in cz0..=cz1 {
            for x in cx0..=cx1 {
                let i = z * self.n + x;
                ids.extend_from_slice(
                    &self.items[self.starts[i] as usize..self.starts[i + 1] as usize],
                );
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

/// Which shapes a fill of the field reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// All shapes, as a point query.
    All,
    /// The mesh of a near chunk: no crystals and no rimstone (it adds
    /// their exact faces).
    Mesh,
    /// The coarse far walls: only the thick rock forms, no rough bumps and
    /// no layers. At 4 m a rough fin would make a floating fleck.
    Far,
}

/// How a block of the zone meets the caves (the bound check).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// No cave air in the block. A cave chunk here needs no mesh.
    NoCave,
    /// Only cave air in the block. A cave chunk here needs no mesh.
    CaveAir,
    /// The block can have a cave wall. Sample it and mesh it.
    Mixed,
}

impl Caves {
    #[inline]
    fn wall_noise(&self, p: [f32; 3]) -> f32 {
        let f = 1.0 / self.params.wall_noise_wavelength_m;
        fbm3(p[0] * f, p[1] * f, p[2] * f, self.noise_seed, 4)
    }

    /// All shared noise values at a point (see [`Bumps`]).
    #[inline]
    pub(crate) fn bumps(&self, p: [f32; 3]) -> Bumps {
        let n = self.wall_noise(p);
        let f = 1.0 / self.params.rough_wavelength_m.max(0.5);
        let s = self.noise_seed ^ 0x0BAD_5EED;
        let r1 = noise3(p[0] * f, p[1] * f, p[2] * f, s);
        let g = f * 2.2;
        let r2 = noise3(p[0] * g, p[1] * g, p[2] * g, s.wrapping_add(0x9E37_79B9));
        // Ridged: fins of rock where the noise crosses zero. The fold is
        // rounded, so a fin is never much thinner than a voxel of the mesh.
        let v = r1 + 0.35 * r2;
        let ridge = (1.0 - 2.0 * (v * v + 0.05).sqrt() / 1.35).clamp(-1.0, 1.0);
        // The layers lie flat, with a slow wave from the big bumps.
        let t = self.params.strata_m.max(0.5);
        let y = p[1] / t + n * 0.6 + r1 * 0.08;
        // The layers push out more in some places than in others, so a
        // column does not look like a stack of discs.
        let layer = layer_curve(y - y.floor()) * (0.55 + 0.45 * r1);
        Bumps {
            n,
            ridge,
            layer,
            tread: 0.0,
        }
    }

    /// The noise values for the shape `s`: with the grain of its rock. `parts`
    /// is what [`Shape::parts`] gives at `p`. `last` keeps the wall value of
    /// the last grain, because the shapes at a point mostly share it.
    #[inline]
    fn grained(
        &self,
        s: &Shape,
        p: [f32; 3],
        parts: (f32, f32),
        n: Bumps,
        last: &mut Option<(Grain, f32)>,
    ) -> Bumps {
        let Some(w) = self.grain.as_ref().filter(|_| s.grain != Grain::Soft) else {
            return n;
        };
        let mouth = s.far_from_mouths(p);
        // Far from its surface the grain changes nothing that shows.
        let deep = -(GRAIN_DEEP_M + s.bumps_m());
        if parts.0.max(parts.1) < deep {
            return Bumps {
                n: n.n * (0.4 + 0.6 * mouth),
                ridge: n.ridge * mouth,
                layer: 0.0,
                tread: 0.0,
            };
        }
        let bed = w.bed_base(p[0], p[2]);
        let layer = match *last {
            Some((g, v)) if g == s.grain => v,
            _ => {
                let v = w.wall(s.grain, p, n.n, bed);
                *last = Some((s.grain, v));
                v
            }
        };
        let tread = if s.tread_m > 0.0 && parts.1 > deep {
            w.tread(s.grain, p, parts.1 + p[1], bed)
        } else {
            0.0
        };
        // Rock breaks at its cracks and beds at a mouth too: with no grain there,
        // each mouth was a smooth hole, as if from a drill. Rock that water or
        // lava shaped is smoother.
        let keep = match s.grain {
            Grain::Slabs | Grain::Blocks | Grain::Columns | Grain::Beds => MOUTH_GRAIN,
            _ => 0.6 * MOUTH_GRAIN,
        };
        let mut part = keep + (1.0 - keep) * mouth;
        for y in &s.shores {
            part = part.min(smoothstep(SHORE_M.0, SHORE_M.1, (p[1] - y).abs()));
        }
        Bumps {
            n: n.n * (0.4 + 0.6 * mouth),
            ridge: n.ridge * mouth,
            layer: layer * part,
            tread: tread * part,
        }
    }

    /// Gives the number of the rock layer at a point, the place in the
    /// layer (0 to 1) and the ridged rough value there (-1 to 1), for the
    /// colours of the cave walls.
    pub fn rock_layer(&self, p: [f32; 3]) -> (i32, f32, f32) {
        let b = self.bumps(p);
        let t = self.params.strata_m.max(0.5);
        let y = p[1] / t + b.n * 0.6;
        (y.floor() as i32, y - y.floor(), b.ridge)
    }

    /// The cave value from a sorted list of shapes that holds all shapes
    /// that can count at `p`.
    fn cave_from(&self, p: [f32; 3], ids: &[u32]) -> f32 {
        self.cave_from_mode(p, ids, Fill::All)
    }

    #[inline]
    fn cave_from_mode(&self, p: [f32; 3], ids: &[u32], fill: Fill) -> f32 {
        let mut acc: Option<f32> = None;
        let mut rock: Option<f32> = None;
        let mut sharp: Option<f32> = None;
        let mut carve: Option<f32> = None;
        let mut noise: Option<Bumps> = None;
        let mut last = None;
        for &i in ids {
            let s = &self.shapes[i as usize];
            if s.outside_box(p) {
                continue;
            }
            if let Some((c, r)) = s.ball {
                // The highest value that this stone can give here. The stones
                // join with a hard maximum, so a lower one changes nothing.
                let least = rock.unwrap_or(-DEEP_M - self.params.rock_smooth_m);
                let far = r - least;
                let d = sub(p, c);
                if far <= 0.0 || dot(d, d) >= far * far {
                    continue;
                }
            }
            let parts = s.parts(p);
            let b = parts.0.max(parts.1);
            if b >= s.reach_m {
                continue;
            }
            let n = *noise.get_or_insert_with(|| {
                let b = self.bumps(p);
                if fill == Fill::Far {
                    b.smooth()
                } else {
                    b
                }
            });
            let n = if fill == Fill::Far {
                n
            } else {
                self.grained(s, p, parts, n, &mut last)
            };
            if s.is_rock() {
                // The sponge is the walls of its room, also from far away.
                let exact = matches!(s.mat, Mat::Crystal | Mat::Travertine);
                let skip = match fill {
                    Fill::All => false,
                    Fill::Mesh => exact,
                    Fill::Far => !s.far,
                };
                if skip {
                    continue;
                }
                // The rock forms join each other with a hard maximum.
                let d = s.rock_value_of(b, n);
                if exact {
                    // Its mesh is its own, so it does not change the wall.
                    sharp = Some(sharp.map_or(d, |r| r.max(d)));
                    continue;
                }
                rock = Some(rock.map_or(d, |r| r.max(d)));
                continue;
            }
            let d = s.value_of(parts, n);
            if matches!(s.owner, Owner::Carve) {
                if fill != Fill::Far {
                    carve = Some(carve.map_or(d, |c| c.min(d)));
                }
                continue;
            }
            acc = Some(match acc {
                None => d,
                Some(a) => smin(a, d, s.join_m),
            });
        }
        let air = acc.map_or(FAR_M, |a| a.clamp(-DEEP_M, FAR_M));
        let value = match rock {
            // A rock form grows out of the floor and the roof with a
            // smooth join, as a stalagmite does.
            Some(r) => smax(air, r, self.params.rock_smooth_m).min(FAR_M),
            None => air,
        };
        let value = match carve {
            Some(c) => smin(value, c, CARVE_SMOOTH_M),
            None => value,
        };
        sharp.map_or(value, |s| value.max(s.min(FAR_M)))
    }

    /// True if some shape of a cave can be over or under a place.
    pub fn wall_near(&self, x: f32, z: f32) -> bool {
        self.grid.at(x, z).iter().any(|&i| {
            let s = &self.shapes[i as usize];
            let r = s.reach_m - s.bumps_m() - self.params.smooth_m;
            !s.is_rock() && x > s.lo[0] + r && x < s.hi[0] - r && z > s.lo[2] + r && z < s.hi[2] - r
        })
    }

    /// The places on a grid of `step` metres where cave air comes up to the
    /// ground, to `deep` metres under it: the grid numbers (x, z) and the
    /// system. A place can come more than once.
    pub(crate) fn open_columns(
        &self,
        ground: &HeightMap,
        step: f32,
        deep: f32,
    ) -> Vec<(i32, i32, u16)> {
        let look = |s: &Shape| {
            let mut out = Vec::new();
            // The box of the air itself, with its bumps and the smooth join.
            let r = s.reach_m - s.bumps_m() - self.params.smooth_m;
            let top = s.hi[1] - r;
            let i = |v: f32| (v / step).ceil() as i32;
            for z in i(s.lo[2] + r)..i(s.hi[2] - r) {
                for x in i(s.lo[0] + r)..i(s.hi[0] - r) {
                    let (wx, wz) = (x as f32 * step, z as f32 * step);
                    let p = [wx, ground.sample_world(wx, wz) - deep, wz];
                    if p[1] < top && self.cave_value(p) < 0.0 {
                        out.push((x, z, s.system));
                    }
                }
            }
            out
        };
        self.shapes
            .par_iter()
            .filter(|s| !s.is_rock() && !matches!(s.owner, Owner::Carve))
            .flat_map_iter(look)
            .collect()
    }

    /// The cave value without the crystals and the rimstone.
    pub fn wall_value(&self, p: [f32; 3]) -> f32 {
        self.cave_from_mode(p, self.grid.at(p[0], p[2]), Fill::Mesh)
    }

    /// The cave value of the far walls ([`Fill::Far`]).
    pub fn far_value(&self, p: [f32; 3]) -> f32 {
        self.cave_from_mode(p, self.grid.at(p[0], p[2]), Fill::Far)
    }

    /// The material of the surface at a point: the special form whose
    /// surface is there, or the rock of the walls.
    pub fn material(&self, p: [f32; 3]) -> Mat {
        let mut best = (1.0f32, Mat::Wall);
        for &i in self.grid.at(p[0], p[2]) {
            let s = &self.shapes[i as usize];
            // Crystals and rimstone have their own mesh.
            let exact = matches!(s.mat, Mat::Crystal | Mat::Travertine);
            if s.mat == Mat::Wall || exact || s.outside_box(p) {
                continue;
            }
            // The bumps move the surface off the base distance, and the
            // voxels too, a little.
            let d = s.base(p).abs() / (0.4 + s.bumps_m());
            if d < best.0 {
                best = (d, s.mat);
            }
        }
        best.1
    }

    /// Gives the cave value at a point: negative in cave air, positive in
    /// rock. The value is about the distance to the nearest cave wall in
    /// metres, and never more than 6 m. It does not know the ground.
    pub fn cave_value(&self, p: [f32; 3]) -> f32 {
        self.cave_from(p, self.grid.at(p[0], p[2]))
    }

    /// The same as [`Caves::cave_value`], with a loop over all shapes.
    /// It is slow. The tests use it to check the grid.
    pub fn cave_value_slow(&self, p: [f32; 3]) -> f32 {
        let all: Vec<u32> = (0..self.shapes.len() as u32).collect();
        self.cave_from(p, &all)
    }

    /// Gives the air value at a point: positive in air (open air or cave
    /// air), negative in rock. This is the field that a cave chunk meshes.
    pub fn air_value(&self, ground: &HeightMap, p: [f32; 3]) -> f32 {
        let above = p[1] - ground.sample_world(p[0], p[2]);
        smax(above, -self.cave_value(p), LIP_ROUND_M)
    }

    /// Gives true if the point is in cave air under the ground. A point
    /// in the open air above a mouth is not in a cave.
    pub fn in_cave(&self, ground: &HeightMap, p: [f32; 3]) -> bool {
        p[1] < ground.sample_world(p[0], p[2]) && self.cave_value(p) < 0.0
    }

    /// Fills `out` with the cave value on a grid of points. The point
    /// (`ix`, `iy`, `iz`) is `origin + i * step`, and its index is
    /// `ix + dims[0] * (iy + dims[1] * iz)` (x changes fastest). The
    /// values are the same bits as [`Caves::cave_value`].
    pub fn fill_cave(&self, origin: [f32; 3], step: f32, dims: [usize; 3], out: &mut Vec<f32>) {
        self.fill_cave_with(origin, step, dims, Fill::All, out);
    }

    /// The same as [`Caves::fill_cave`], with the rock forms or without.
    pub fn fill_cave_with(
        &self,
        origin: [f32; 3],
        step: f32,
        dims: [usize; 3],
        fill: Fill,
        out: &mut Vec<f32>,
    ) {
        let far = [
            origin[0] + (dims[0].max(1) - 1) as f32 * step,
            origin[2] + (dims[2].max(1) - 1) as f32 * step,
        ];
        // Only the shapes whose box meets the block (the grid knows no
        // height). The others give nothing at any sample.
        let top = origin[1] + (dims[1].max(1) - 1) as f32 * step;
        let ids: Vec<u32> = self
            .grid
            .in_rect(origin[0], origin[2], far[0], far[1])
            .into_iter()
            .filter(|&i| {
                let s = &self.shapes[i as usize];
                s.lo[1] <= top
                    && s.hi[1] >= origin[1]
                    && s.lo[0] <= far[0]
                    && s.hi[0] >= origin[0]
                    && s.lo[2] <= far[1]
                    && s.hi[2] >= origin[2]
            })
            .collect();
        out.clear();
        out.resize(dims[0] * dims[1] * dims[2], 0.0);
        // In small blocks: each reads only the shapes that count somewhere in
        // it. The rule is the one of a single point, so the bits are the same.
        let at = |a: usize, i: usize| origin[a] + i as f32 * step;
        let mut near: Vec<u32> = Vec::with_capacity(ids.len());
        for bz in (0..dims[2]).step_by(FILL_BLOCK) {
            for by in (0..dims[1]).step_by(FILL_BLOCK) {
                for bx in (0..dims[0]).step_by(FILL_BLOCK) {
                    let first = [bx, by, bz];
                    let end = [0, 1, 2].map(|a| (first[a] + FILL_BLOCK).min(dims[a]));
                    let lo = [0, 1, 2].map(|a| at(a, first[a]));
                    let hi = [0, 1, 2].map(|a| at(a, end[a] - 1));
                    let c = [0, 1, 2].map(|a| (lo[a] + hi[a]) * 0.5);
                    // A little more, for rounding.
                    let r = len(sub(hi, c)) + 0.05;
                    near.clear();
                    near.extend(ids.iter().copied().filter(|&i| {
                        let s = &self.shapes[i as usize];
                        (0..3).all(|a| s.lo[a] <= hi[a] && s.hi[a] >= lo[a])
                            && (ids.len() < 12 || s.base_bounds(c, r).0 < s.reach_m)
                    }));
                    for iz in bz..end[2] {
                        for iy in by..end[1] {
                            for ix in bx..end[0] {
                                let p = [at(0, ix), at(1, iy), at(2, iz)];
                                out[ix + dims[0] * (iy + dims[1] * iz)] =
                                    self.cave_from_mode(p, &near, fill);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Fills `out` with the air value on a grid of points, in the order
    /// of [`Caves::fill_cave`]. Give the result to Surface Nets.
    pub fn fill_air(
        &self,
        ground: &HeightMap,
        origin: [f32; 3],
        step: f32,
        dims: [usize; 3],
        out: &mut Vec<f32>,
    ) {
        self.fill_air_with(ground, origin, step, dims, Fill::Mesh, out);
    }

    /// The same as [`Caves::fill_air`], with the rock forms or without.
    /// The far walls of a big chamber leave the rock forms out: at 4 m
    /// they would poke through the near mesh.
    pub fn fill_air_with(
        &self,
        ground: &HeightMap,
        origin: [f32; 3],
        step: f32,
        dims: [usize; 3],
        fill: Fill,
        out: &mut Vec<f32>,
    ) {
        self.fill_cave_with(origin, step, dims, fill, out);
        let mut heights = Vec::with_capacity(dims[0] * dims[2]);
        for iz in 0..dims[2] {
            for ix in 0..dims[0] {
                heights.push(
                    ground.sample_world(origin[0] + ix as f32 * step, origin[2] + iz as f32 * step),
                );
            }
        }
        for iz in 0..dims[2] {
            for iy in 0..dims[1] {
                let y = origin[1] + iy as f32 * step;
                for ix in 0..dims[0] {
                    let i = ix + dims[0] * (iy + dims[1] * iz);
                    out[i] = smax(y - heights[iz * dims[0] + ix], -out[i], LIP_ROUND_M);
                }
            }
        }
    }

    /// The bound check: tells how the cube with corner `min` and side
    /// `size` meets the caves, without sampling it. A cube that the
    /// first check finds mixed is checked again as eight cubes of half
    /// the size (a smaller ball around each, so a tighter bound): if all
    /// eight have no cave, or all have only cave air, so has the cube.
    pub fn classify_block(&self, min: [f32; 3], size: f32) -> Block {
        let first = self.classify_one(min, size);
        if first != Block::Mixed || size < 8.0 {
            return first;
        }
        let h = size * 0.5;
        let mut seen = None;
        for i in 0..8 {
            let m = [
                min[0] + h * (i & 1) as f32,
                min[1] + h * ((i >> 1) & 1) as f32,
                min[2] + h * ((i >> 2) & 1) as f32,
            ];
            let b = self.classify_one(m, h);
            if b == Block::Mixed || seen.is_some_and(|s| s != b) {
                return Block::Mixed;
            }
            seen = Some(b);
        }
        seen.unwrap_or(Block::Mixed)
    }

    /// One bound check of a cube, with the ball around it.
    fn classify_one(&self, min: [f32; 3], size: f32) -> Block {
        let h = size * 0.5;
        let c = [min[0] + h, min[1] + h, min[2] + h];
        let r = h * 3f32.sqrt();
        let ids = self
            .grid
            .in_rect(min[0], min[2], min[0] + size, min[2] + size);
        let mut lower = FAR_M;
        // The highest air value in the block that some one shape gives
        // (the smooth joins only make it lower).
        let mut air_max = f32::INFINITY;
        // The highest value that a rock form near the block gives.
        let mut rock_max = f32::NEG_INFINITY;
        let mut inside_rock = false;
        let mut carved = false;
        for i in ids {
            let s = &self.shapes[i as usize];
            let apart = (0..3).any(|a| min[a] > s.hi[a] || min[a] + size < s.lo[a]);
            if apart {
                continue;
            }
            let (lo, hi) = s.base_bounds(c, r);
            if lo >= s.reach_m {
                continue;
            }
            if s.is_rock() {
                // A rock form only adds rock: it cannot make a block of
                // rock into air, but it can put a wall into a block of air.
                // A block deep in a rock form (a mesa) is all rock.
                // The faces of a crystal are a wall too, so it does not count.
                let exact = matches!(s.mat, Mat::Crystal | Mat::Travertine);
                if hi + s.bumps_m() < 0.0 && !exact {
                    inside_rock = true;
                }
                rock_max = rock_max.max(-lo + s.bumps_m());
                continue;
            }
            lower = lower.min(lo - s.bumps_m());
            if matches!(s.owner, Owner::Carve) {
                // A bed can open a block that is deep in a rock form.
                carved |= lo - s.bumps_m() < CARVE_SMOOTH_M;
                continue;
            }
            air_max = air_max.min(hi + s.bumps_m());
        }
        // The smooth maximum of the air and the rock forms is never more
        // than a quarter of its size above the larger of the two.
        let join = self.params.rock_smooth_m * 0.25;
        let all_air = air_max < 0.0;
        if inside_rock && !carved {
            Block::NoCave
        } else if air_max.max(rock_max) + join < 0.0 {
            Block::CaveAir
        } else if !all_air && lower - self.params.smooth_m > 0.0 {
            Block::NoCave
        } else {
            Block::Mixed
        }
    }

    /// Moves along a ray until it meets rock. `dir` must have length 1.
    /// Gives the distance, or `None` if the ray meets no rock within
    /// `max_m`. A start point in rock gives `Some(0.0)`.
    pub fn ray_hit(
        &self,
        ground: &HeightMap,
        from: [f32; 3],
        dir: [f32; 3],
        max_m: f32,
    ) -> Option<f32> {
        let at = |t: f32| {
            [
                from[0] + dir[0] * t,
                from[1] + dir[1] * t,
                from[2] + dir[2] * t,
            ]
        };
        let mut t = 0.0;
        let mut before = 0.0;
        for _ in 0..4096 {
            let v = self.air_value(ground, at(t));
            if v <= 0.0 {
                if t == 0.0 {
                    return Some(0.0);
                }
                // The wall is between `before` and `t`.
                let (mut a, mut b) = (before, t);
                for _ in 0..12 {
                    let m = (a + b) * 0.5;
                    if self.air_value(ground, at(m)) <= 0.0 {
                        b = m;
                    } else {
                        a = m;
                    }
                }
                return Some(b);
            }
            if t >= max_m {
                return None;
            }
            before = t;
            t = (t + (v / RAY_LIPSCHITZ).max(0.05)).min(max_m);
        }
        None
    }

    /// Gives the height (y) of the floor below a point: the first rock
    /// straight down, in a cave or on the ground. Gives `None` if the
    /// point is in rock or if no floor is within `max_drop_m`.
    pub fn floor_below(&self, ground: &HeightMap, p: [f32; 3], max_drop_m: f32) -> Option<f32> {
        if self.air_value(ground, p) <= 0.0 {
            return None;
        }
        self.ray_hit(ground, p, [0.0, -1.0, 0.0], max_drop_m)
            .map(|t| p[1] - t)
    }

    /// Gives the chamber that holds a point in its air, or `None`.
    pub fn chamber_at(&self, p: [f32; 3]) -> Option<ChamberRef> {
        let mut best: Option<(f32, ChamberRef)> = None;
        let mut noise: Option<Bumps> = None;
        for &i in self.grid.at(p[0], p[2]) {
            let s = &self.shapes[i as usize];
            let Owner::Node(node) = s.owner else {
                continue;
            };
            if s.outside_box(p) {
                continue;
            }
            let b = s.base(p);
            if b >= s.bumps_m() {
                continue;
            }
            let n = *noise.get_or_insert_with(|| self.bumps(p));
            let parts = s.parts(p);
            let d = s.value_of(parts, self.grained(s, p, parts, n, &mut None));
            if d < 0.0 && best.is_none_or(|(bd, _)| d < bd) {
                let r = ChamberRef {
                    system: s.system as usize,
                    node: node as usize,
                };
                best = Some((d, r));
            }
        }
        best.map(|(_, r)| r)
    }

    /// The kind of the cave that a point in or beside a wall belongs to.
    pub fn kind_at(&self, p: [f32; 3]) -> Option<CaveKind> {
        self.grid
            .at(p[0], p[2])
            .iter()
            .map(|&i| &self.shapes[i as usize])
            .filter(|s| !s.outside_box(p))
            .map(|s| (s.base(p), s.system))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| self.systems[i as usize].kind)
    }

    /// Gives how much sky a point sees, from 0 (none) to 1 (open sky).
    /// The value falls with the distance along the tunnels to the
    /// nearest mouth (`sky_falloff_m`). Rock gives 0. Open air above the
    /// ground gives 1.
    pub fn sky_visibility(&self, ground: &HeightMap, p: [f32; 3]) -> f32 {
        if p[1] >= ground.sample_world(p[0], p[2]) {
            return 1.0;
        }
        let ids = self.grid.at(p[0], p[2]);
        if self.cave_from(p, ids) >= 0.0 {
            return 0.0;
        }
        let n = self.bumps(p);
        let mut last = None;
        let mut path = f32::INFINITY;
        for &i in ids {
            let s = &self.shapes[i as usize];
            if s.is_rock() || matches!(s.owner, Owner::Carve) || s.outside_box(p) {
                continue;
            }
            // The cut in front of a hillside mouth (the one slab of air)
            // is open to the sky.
            if matches!(s.form, Form::Slab { .. }) && s.path_a == 0.0 && s.base(p) < 0.0 {
                return 1.0;
            }
            let b = s.base(p);
            if b >= s.reach_m {
                continue;
            }
            let parts = s.parts(p);
            let d = s.value_of(parts, self.grained(s, p, parts, n, &mut last));
            path = path.min(s.path_at(p) + d.max(0.0));
        }
        let sky = if path.is_finite() {
            exp(-path / self.params.sky_falloff_m.max(0.1)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        sky.max(self.beam_light(p))
    }

    /// The light of the cones under the holes at a point (0 to 1): a
    /// bright patch on the floor straight under a sinkhole or a drop
    /// hole, and on the walls and rocks in the cone. The rock between
    /// is not checked (the generator keeps the column under a shaft clear).
    pub fn beam_light(&self, p: [f32; 3]) -> f32 {
        let pr = &self.params;
        let mut best = 0.0_f32;
        for b in &self.beams {
            let below = b.top[1] - p[1];
            if below < -1.0 || p[1] < b.floor_y - 3.0 {
                continue;
            }
            let below = below.max(0.0);
            let cone = b.radius_m + below * pr.beam_spread;
            let d = (p[0] - b.top[0]).hypot(p[2] - b.top[2]);
            if d >= cone * 1.6 {
                continue;
            }
            let t = ((d - cone * 0.6) / cone).clamp(0.0, 1.0);
            let edge = 1.0 - t * t * (3.0 - 2.0 * t);
            let fade = pr.beam_half_m / (pr.beam_half_m + below);
            best = best.max(pr.beam_light * edge * fade);
        }
        best
    }

    /// Gives the hole mask for the Terrain3D control map, one byte for
    /// each heightmap sample: 2 where cave air comes up to the ground (a
    /// mouth), 1 in a band of `band_cells` samples around it, 0 at all
    /// other samples. Give the hole bit to the samples with 1 and 2.
    pub fn hole_mask(&self, ground: &HeightMap, band_cells: usize) -> Vec<u8> {
        let size = ground.size;
        let half = size as f32 * 0.5;
        let spacing = ground.spacing;
        let mut mask = vec![0u8; size * size];
        let index = |w: f32| ((w / spacing + half).round() as isize).clamp(0, size as isize - 1);
        for m in self.mouths() {
            let reach = m.exempt_radius_m + band_cells as f32 * spacing;
            let (x0, x1) = (index(m.pos[0] - reach), index(m.pos[0] + reach));
            let (z0, z1) = (index(m.pos[2] - reach), index(m.pos[2] + reach));
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let wx = (x as f32 - half) * spacing;
                    let wz = (z as f32 - half) * spacing;
                    let h = ground.get(x, z);
                    if self.cave_value([wx, h - HOLE_PROBE_M, wz]) < 0.0 {
                        mask[z as usize * size + x as usize] = 2;
                    }
                }
            }
            // A narrow hole can fall between the samples: the sample
            // nearest to the middle of an open mouth is a hole then.
            let (x, z) = (index(m.pos[0]), index(m.pos[2]));
            let h = ground.sample_world(m.pos[0], m.pos[2]);
            if self.cave_value([m.pos[0], h - HOLE_PROBE_M, m.pos[2]]) < 0.0 {
                mask[z as usize * size + x as usize] = 2;
            }
        }
        if band_cells > 0 {
            let holes = mask.clone();
            let b = band_cells as isize;
            for z in 0..size as isize {
                for x in 0..size as isize {
                    if holes[z as usize * size + x as usize] != 2 {
                        continue;
                    }
                    for dz in -b..=b {
                        for dx in -b..=b {
                            let (nx, nz) = (x + dx, z + dz);
                            if nx < 0 || nz < 0 || nx >= size as isize || nz >= size as isize {
                                continue;
                            }
                            let i = nz as usize * size + nx as usize;
                            mask[i] = mask[i].max(1);
                        }
                    }
                }
            }
        }
        mask
    }
}

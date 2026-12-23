//! The signed distance fields of the rock forms.
//!
//! A form is a few simple parts (ellipsoids, rounded boxes, cones, tori,
//! superellipse blocks) in the local frame of the form, joined with a
//! smooth union. Holes cut the parts with a smooth difference. Then the
//! look of the world bends and breaks the surface:
//! - **domain warp**: 3D noise moves the point before the parts read it,
//!   so straight parts become organic;
//! - **roughness**: fractal 3D noise moves the surface in and out;
//! - **strata**: the rock has layers in world height. Soft layers are
//!   recessed, hard layers stand out as ledges. All forms of a world
//!   share the same layers, like real geology;
//! - **joints**: Voronoi (Worley) cells in world space. Thin grooves run
//!   where two cells meet, so the rock looks fractured into blocks.
//!
//! Signs: negative in rock, positive in air (the same as the caves).
//! Only `+`, `-`, `*`, `/`, `sqrt` and `floor` are used, so the same seed
//! gives the same bits on all computers.

use super::shapes::Shape;
use super::strata::Strata;
use crate::caves::noise3::{fbm3, hash3, noise3};

/// A vector in metres.
pub type V3 = [f32; 3];

#[inline]
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
pub fn scale(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

#[inline]
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}

#[inline]
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn normalize(a: V3) -> V3 {
    let l = length(a);
    if l < 1e-9 {
        [0.0, 1.0, 0.0]
    } else {
        scale(a, 1.0 / l)
    }
}

/// Smooth union (polynomial smooth minimum) with the radius `k`.
#[inline]
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// Smooth difference: `a` with `b` cut out.
#[inline]
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

#[inline]
pub(super) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One simple part of a form, in the local frame of the form (metres, Y
/// up, the origin on the ground at the middle of the form).
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// An ellipsoid with the half sizes `r`.
    Ellipsoid { c: V3, r: V3 },
    /// A box with the half sizes `h` and round edges of radius `round`.
    RoundBox { c: V3, h: V3, round: f32 },
    /// A box in its own frame: `axes` are three unit vectors (the rows
    /// of the turn), `h` the half sizes along them.
    TurnedBox {
        c: V3,
        axes: [V3; 3],
        h: V3,
        round: f32,
    },
    /// A cut cone on the ground plane: base centre `c`, height `h`,
    /// radius `r0` at the bottom and `r1` at the top.
    Cone { c: V3, h: f32, r0: f32, r1: f32 },
    /// A torus that stands in the local X-Y plane (an arch): centre `c`,
    /// ring radius `big`, tube radius `small`, tube depth `depth` (along
    /// Z; more than `small` makes a flat fin).
    Torus {
        c: V3,
        big: f32,
        small: f32,
        depth: f32,
    },
    /// An ellipsoid cut by planes (a chipped, angular stone): each plane
    /// is a unit normal and its distance from `c`.
    Chipped { c: V3, r: V3, planes: Vec<[f32; 4]> },
    /// A block with a rounded-square footprint (a superellipse of power
    /// 4) and a flat top: a mesa or a butte. `c` is the base centre.
    Block { c: V3, rx: f32, rz: f32, h: f32 },
    /// A column with a flat top (a butte tower): like `Block`, but the
    /// radius gets smaller up the column by the part `taper` (0: straight
    /// sides), and `square` sets the footprint from an ellipse (0) to the
    /// rounded square of `Block` (1).
    Column {
        c: V3,
        rx: f32,
        rz: f32,
        h: f32,
        taper: f32,
        square: f32,
    },
    /// A shape with its own distance function (`shapes.rs`).
    Shape(Shape),
}

impl Part {
    /// The box that holds the part, in the local frame: (low, high).
    pub fn aabb(&self) -> (V3, V3) {
        let around = |c: &V3, h: V3| (sub(*c, h), add(*c, h));
        match self {
            Part::Shape(s) => s.aabb(),
            Part::Ellipsoid { c, r } | Part::Chipped { c, r, .. } => around(c, *r),
            Part::RoundBox { c, h, .. } => around(c, *h),
            Part::TurnedBox { c, h, .. } => {
                // A turned box fits in the sphere of its half diagonal.
                let d = length(*h);
                around(c, [d, d, d])
            }
            Part::Cone { c, h, r0, r1 } => {
                let r = r0.max(*r1);
                ([c[0] - r, c[1], c[2] - r], [c[0] + r, c[1] + h, c[2] + r])
            }
            Part::Torus {
                c,
                big,
                small,
                depth,
            } => {
                let r = big + small;
                around(c, [r, r, depth * 0.5 + small])
            }
            Part::Block { c, rx, rz, h } | Part::Column { c, rx, rz, h, .. } => (
                [c[0] - rx, c[1], c[2] - rz],
                [c[0] + rx, c[1] + h, c[2] + rz],
            ),
        }
    }

    /// The signed distance from a local point.
    pub fn distance(&self, p: V3) -> f32 {
        match self {
            Part::Shape(s) => s.distance(p),
            Part::Ellipsoid { c, r } => {
                let q = sub(p, *c);
                let k0 = length([q[0] / r[0], q[1] / r[1], q[2] / r[2]]);
                let k1 = length([
                    q[0] / (r[0] * r[0]),
                    q[1] / (r[1] * r[1]),
                    q[2] / (r[2] * r[2]),
                ]);
                if k1 < 1e-9 {
                    -r[0].min(r[1]).min(r[2])
                } else {
                    k0 * (k0 - 1.0) / k1
                }
            }
            Part::RoundBox { c, h, round } => round_box(sub(p, *c), *h, *round),
            Part::Chipped { c, r, planes } => {
                let mut d = Part::Ellipsoid { c: *c, r: *r }.distance(p);
                let q = sub(p, *c);
                for pl in planes {
                    d = d.max(q[0] * pl[0] + q[1] * pl[1] + q[2] * pl[2] - pl[3]);
                }
                d
            }
            Part::TurnedBox { c, axes, h, round } => {
                let q = sub(p, *c);
                let l = [dot(q, axes[0]), dot(q, axes[1]), dot(q, axes[2])];
                round_box(l, *h, *round)
            }
            Part::Cone { c, h, r0, r1 } => {
                // A capped cone (a frustum): the 2D distance in the
                // plane of the radius and the height.
                let q = sub(p, *c);
                let rad = (q[0] * q[0] + q[2] * q[2]).sqrt();
                let hh = h * 0.5;
                let y = q[1] - hh;
                let (qx, qy) = (rad, y);
                let k1 = (*r1, hh);
                let k2 = (r1 - r0, 2.0 * hh);
                let ca = (qx - qx.min(if qy < 0.0 { *r0 } else { *r1 }), qy.abs() - hh);
                let k2d = k2.0 * k2.0 + k2.1 * k2.1;
                let t = (((k1.0 - qx) * k2.0 + (k1.1 - qy) * k2.1) / k2d).clamp(0.0, 1.0);
                let cb = (qx - k1.0 + k2.0 * t, qy - k1.1 + k2.1 * t);
                let s = if cb.0 < 0.0 && ca.1 < 0.0 { -1.0 } else { 1.0 };
                let d2 = (ca.0 * ca.0 + ca.1 * ca.1).min(cb.0 * cb.0 + cb.1 * cb.1);
                s * d2.sqrt()
            }
            Part::Torus {
                c,
                big,
                small,
                depth,
            } => {
                let q = sub(p, *c);
                let ring = (q[0] * q[0] + q[1] * q[1]).sqrt() - big;
                // A rounded rectangle tube: `small` across the ring,
                // `depth` along Z.
                let a = ring.abs() - small * 0.5;
                let b = q[2].abs() - depth * 0.5;
                let r = (small * 0.45).min(depth * 0.45);
                let (a, b) = (a + r, b + r);
                let out = (a.max(0.0) * a.max(0.0) + b.max(0.0) * b.max(0.0)).sqrt();
                out + a.max(b).min(0.0) - r
            }
            Part::Block { c, rx, rz, h } => {
                let q = sub(p, *c);
                let (x, z) = (q[0] / rx, q[2] / rz);
                let s = (x * x * x * x + z * z * z * z).sqrt().sqrt();
                let d2 = (s - 1.0) * rx.min(*rz);
                let dy = (q[1] - h * 0.5).abs() - h * 0.5;
                let out = (d2.max(0.0) * d2.max(0.0) + dy.max(0.0) * dy.max(0.0)).sqrt();
                out + d2.max(dy).min(0.0)
            }
            Part::Column {
                c,
                rx,
                rz,
                h,
                taper,
                square,
            } => {
                let q = sub(p, *c);
                let t = (q[1] / h).clamp(0.0, 1.0);
                let k = 1.0 - taper * t;
                let (rx, rz) = (rx * k, rz * k);
                let (x, z) = (q[0] / rx, q[2] / rz);
                let round = (x * x + z * z).sqrt();
                let sq = (x * x * x * x + z * z * z * z).sqrt().sqrt();
                let s = round + (sq - round) * square;
                // The slope of the side: the distance across a sloped wall
                // is a little less than across a straight one.
                let slope = taper * rx.max(rz) / (h * k.max(0.1));
                let d2 = (s - 1.0) * rx.min(rz) / (1.0 + slope * slope).sqrt();
                let dy = (q[1] - h * 0.5).abs() - h * 0.5;
                let out = (d2.max(0.0) * d2.max(0.0) + dy.max(0.0) * dy.max(0.0)).sqrt();
                out + d2.max(dy).min(0.0)
            }
        }
    }
}

pub(super) fn round_box(q: V3, h: V3, round: f32) -> f32 {
    let d = [
        q[0].abs() - h[0] + round,
        q[1].abs() - h[1] + round,
        q[2].abs() - h[2] + round,
    ];
    let out = length([d[0].max(0.0), d[1].max(0.0), d[2].max(0.0)]);
    out + d[0].max(d[1]).max(d[2]).min(0.0) - round
}

/// The look of the rock of a world: how bent, rough, layered and broken
/// it is. All forms of a world share it.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub seed: u32,
    /// The domain warp, as a part of the size of a form (0 to 0.15).
    pub warp: f32,
    /// The height of the roughness bumps, as a part of their size (0 to
    /// 0.5).
    pub rough: f32,
    /// The size of the roughness bumps, in metres.
    pub rough_m: f32,
    /// The depth of the vertical flutes (the gullies that rain cuts in a
    /// cliff), as a part of their width (0: none).
    pub flute: f32,
    /// The width of a flute, in metres.
    pub flute_m: f32,
    /// The depth of a soft layer, in metres (0: no layers).
    pub strata_m: f32,
    /// The layers of the zone (the same for all forms).
    pub strata: Strata,
    /// The depth of a joint groove, in metres (0: no joints).
    pub joint_m: f32,
    /// The size of a joint cell, in metres.
    pub joint_cell_m: f32,
    /// The joint cells are this many times taller than wide (columns).
    pub joint_stretch: f32,
    /// The main direction of the joints (a unit vector on X and Z). Fins,
    /// arches and dykes of the zone follow it.
    pub joint_dir: [f32; 2],
    /// Where the wind of the zone blows to (a unit vector on X and Z).
    /// All yardangs of the zone point along it.
    pub wind_dir: [f32; 2],
}

/// How much of each part of the look a form shows (1: all of it). Granite
/// has no layers, a stone polished by the wind has no joints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fabric {
    pub warp: f32,
    pub rough: f32,
    pub flute: f32,
    pub strata: f32,
    pub joints: f32,
}

impl Fabric {
    pub const ALL: Fabric = Fabric {
        warp: 1.0,
        rough: 1.0,
        flute: 1.0,
        strata: 1.0,
        joints: 1.0,
    };
}

impl Look {
    /// The most that the look moves a surface, in metres, for a form of
    /// the size `size_m`. The mesh box needs this much room.
    pub fn reach(&self, size_m: f32) -> f32 {
        self.warp * size_m
            + self.rough * self.rough_m
            + self.flute * self.flute_m
            + self.strata_m
            + self.joint_m
            + 0.5
    }

    /// The recess of the soft layers at a world point (0 or more), as a
    /// mesh with voxels of `voxel_m` can show it.
    pub fn strata_recess(&self, w: V3, voxel_m: f32) -> f32 {
        if self.strata_m <= 0.0 {
            return 0.0;
        }
        // The mean over 1.6 voxels: a layer thinner than that is not cut,
        // so it does not make steps of the grid.
        let soft = self
            .strata
            .soft(self.strata.coord(w), (voxel_m * 1.6).max(0.3));
        smoothstep(0.1, 0.85, soft) * self.strata_m
    }

    /// The distance to the nearest joint (0 on it), in metres.
    pub fn joint_gap(&self, w: V3) -> f32 {
        let cell = self.joint_cell_m;
        let (x, y, z) = (w[0] / cell, w[1] / (cell * self.joint_stretch), w[2] / cell);
        let (ix, iy, iz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
        let mut f1 = f32::MAX;
        let mut f2 = f32::MAX;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (cx, cy, cz) = (ix + dx, iy + dy, iz + dz);
                    let h = hash3(cx, cy, cz, self.seed ^ 0x701A);
                    let px = cx as f32 + (h & 0x3FF) as f32 / 1024.0;
                    let py = cy as f32 + ((h >> 10) & 0x3FF) as f32 / 1024.0;
                    let pz = cz as f32 + ((h >> 20) & 0x3FF) as f32 / 1024.0;
                    let d = (px - x) * (px - x) + (py - y) * (py - y) + (pz - z) * (pz - z);
                    if d < f1 {
                        f2 = f1;
                        f1 = d;
                    } else if d < f2 {
                        f2 = d;
                    }
                }
            }
        }
        (f2.sqrt() - f1.sqrt()) * 0.5 * cell
    }

    /// The depth of the joint grooves at a world point (0 or more), as a
    /// mesh with voxels of `voxel_m` can show it: a groove is at least 1.2
    /// voxels wide, and cells smaller than 4 voxels have no grooves.
    pub fn joints(&self, w: V3, voxel_m: f32) -> f32 {
        let show = 1.0 - smoothstep(0.2, 0.4, voxel_m / self.joint_cell_m);
        if self.joint_m <= 0.0 || show <= 0.0 {
            return 0.0;
        }
        let width = (0.06 * self.joint_cell_m).max(1.2 * voxel_m);
        (1.0 - smoothstep(0.0, width, self.joint_gap(w))) * self.joint_m * show
    }

    /// The warp of a local point (a move in metres) for a form of the
    /// size `size_m`.
    pub fn warp_of(&self, w: V3, size_m: f32, seed: u32) -> V3 {
        if self.warp <= 0.0 {
            return [0.0; 3];
        }
        let f = 1.0 / (size_m * 0.6).max(2.0);
        let a = self.warp * size_m;
        let (x, y, z) = (w[0] * f, w[1] * f, w[2] * f);
        [
            noise3(x, y, z, seed ^ 0x0A01) * a,
            noise3(x + 3.1, y, z, seed ^ 0x0A02) * a * 0.5,
            noise3(x, y + 5.7, z, seed ^ 0x0A03) * a,
        ]
    }

    /// The roughness of the surface at a world point, in metres.
    pub fn rough_of(&self, w: V3, size_m: f32, seed: u32, voxel_m: f32) -> f32 {
        if self.rough <= 0.0 {
            return 0.0;
        }
        // Small forms get smaller bumps.
        let k = (size_m / 6.0).clamp(0.3, 1.0);
        let wave = (self.rough_m * k).min(4.0);
        // The octaves that the mesh can show: a wave of 3 voxels at least.
        let octaves = if wave > 6.0 * voxel_m * 2.03 {
            3
        } else if wave > 3.0 * voxel_m * 1.4 {
            2
        } else {
            1
        };
        let wave = wave.max(3.0 * voxel_m);
        let f = 1.0 / wave;
        fbm3(w[0] * f, w[1] * f, w[2] * f, seed ^ 0x0B01, octaves) * self.rough * self.rough_m * k
    }

    /// The depth of the vertical flutes at a world point (0 or more).
    pub fn flutes(&self, w: V3, size_m: f32, voxel_m: f32) -> f32 {
        if self.flute <= 0.0 || size_m <= 5.0 {
            return 0.0;
        }
        let g = 1.0 / self.flute_m.max(4.0 * voxel_m);
        let n = noise3(w[0] * g, w[1] * g / 6.0, w[2] * g, self.seed ^ 0x0F1);
        // A groove where the noise is near zero: sharp gullies, round ribs
        // between them.
        (0.5 - n.abs() * 1.6).max(0.0) * self.flute * self.flute_m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_sign(part: &Part, inside: V3, outside: V3) {
        assert!(part.distance(inside) < 0.0, "{part:?} at {inside:?}");
        assert!(part.distance(outside) > 0.0, "{part:?} at {outside:?}");
    }

    #[test]
    fn parts_are_negative_inside_and_positive_outside() {
        check_sign(
            &Part::Ellipsoid {
                c: [0.0, 2.0, 0.0],
                r: [3.0, 2.0, 1.0],
            },
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 1.5],
        );
        check_sign(
            &Part::RoundBox {
                c: [0.0; 3],
                h: [2.0, 1.0, 1.0],
                round: 0.3,
            },
            [1.5, 0.0, 0.0],
            [2.5, 0.0, 0.0],
        );
        check_sign(
            &Part::Cone {
                c: [0.0; 3],
                h: 10.0,
                r0: 3.0,
                r1: 1.0,
            },
            [2.5, 0.5, 0.0],
            [2.5, 9.5, 0.0],
        );
        check_sign(
            &Part::Torus {
                c: [0.0; 3],
                big: 10.0,
                small: 2.0,
                depth: 3.0,
            },
            [0.0, 10.0, 0.0],
            [0.0, 5.0, 0.0],
        );
        check_sign(
            &Part::Column {
                c: [0.0; 3],
                rx: 4.0,
                rz: 3.0,
                h: 12.0,
                taper: 0.3,
                square: 0.5,
            },
            [0.0, 11.0, 0.0],
            [3.5, 11.0, 0.0],
        );
        check_sign(
            &Part::Block {
                c: [0.0; 3],
                rx: 20.0,
                rz: 10.0,
                h: 15.0,
            },
            [18.0, 14.0, 0.0],
            [0.0, 16.0, 0.0],
        );
    }

    #[test]
    fn the_cone_distance_is_about_right() {
        let c = Part::Cone {
            c: [0.0; 3],
            h: 10.0,
            r0: 2.0,
            r1: 2.0,
        };
        let d = c.distance([5.0, 5.0, 0.0]);
        assert!((d - 3.0).abs() < 1e-4, "{d}");
        let d = c.distance([0.0, 12.0, 0.0]);
        assert!((d - 2.0).abs() < 1e-4, "{d}");
    }

    #[test]
    fn smooth_union_is_below_both() {
        for (a, b) in [(1.0, 2.0), (-1.0, 0.5), (0.2, 0.2)] {
            let s = smin(a, b, 1.0);
            assert!(s <= a.min(b) + 1e-6);
        }
    }
}

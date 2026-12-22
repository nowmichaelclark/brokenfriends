//! Columns of basalt: flat prisms from a Voronoi pattern.
//!
//! Lava that cools cracks into columns with five to seven sides. The
//! pattern of the cracks moves towards even cells while they grow
//! (Goehring and Morris 2008). Lloyd's method does the same: move each
//! point to the middle of its Voronoi cell, some times. A second pattern
//! uses the golden angle (the seeds of a sunflower): its cells make
//! spiral arms.
//!
//! The columns are not cut from voxels: each one is an own closed prism
//! with sharp edges, so a hundred columns cost only a few thousand
//! triangles. All columns bend by the same curve, so no gap opens.

use super::mesh::{Ground, Paint, RockMesh};
use super::sdf::{cross, dot, normalize, sub, Look, V3};
use super::{Form, Palette, SKIRT_M};
use crate::noise::hash01;

/// One column, in the local frame of the form.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub site: [f32; 2],
    /// The corners, counter-clockwise from above (X to Z).
    pub poly: Vec<[f32; 2]>,
    /// The height of the top.
    pub top: f32,
    /// The tilt of the top (rise for each metre along X and Z).
    pub tilt: [f32; 2],
}

/// The columns of a form.
#[derive(Clone, Debug, PartialEq)]
pub struct Columns {
    pub cells: Vec<Column>,
    /// The side shift at the height y is `bend * y * y`.
    pub bend: [f32; 2],
}

/// The Voronoi cells of the points inside a square of half size `half`.
pub fn voronoi(sites: &[[f32; 2]], half: f32) -> Vec<Vec<[f32; 2]>> {
    let mut near: Vec<(f32, usize)> = Vec::new();
    sites
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut poly = vec![[-half, -half], [half, -half], [half, half], [-half, half]];
            near.clear();
            near.extend(
                sites
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(j, t)| {
                        (
                            (t[0] - s[0]) * (t[0] - s[0]) + (t[1] - s[1]) * (t[1] - s[1]),
                            j,
                        )
                    }),
            );
            // The nearest points decide nearly every cell, so the others
            // are sorted only when a cell needs them.
            let order =
                |a: &(f32, usize), b: &(f32, usize)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
            let first = near.len().min(32);
            if first < near.len() {
                near.select_nth_unstable_by(first, order);
            }
            near[..first].sort_unstable_by(order);
            for i in 0..near.len() {
                if i == first {
                    near[first..].sort_unstable_by(order);
                }
                let (d2, j) = near[i];
                // A point more than twice as far as the farthest corner
                // cannot cut the cell.
                let far = poly
                    .iter()
                    .map(|p| (p[0] - s[0]) * (p[0] - s[0]) + (p[1] - s[1]) * (p[1] - s[1]))
                    .fold(0.0, f32::max);
                if d2 > 4.0 * far {
                    break;
                }
                let t = sites[j];
                let n = [t[0] - s[0], t[1] - s[1]];
                let c = 0.5 * (t[0] * t[0] + t[1] * t[1] - s[0] * s[0] - s[1] * s[1]);
                let side = |p: &[f32; 2]| p[0] * n[0] + p[1] * n[1] - c;
                let mut out = Vec::with_capacity(poly.len() + 1);
                for k in 0..poly.len() {
                    let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                    let (da, db) = (side(&a), side(&b));
                    if da <= 0.0 {
                        out.push(a);
                    }
                    if (da < 0.0) != (db < 0.0) && (da - db).abs() > 1e-9 {
                        let t = da / (da - db);
                        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
                    }
                }
                poly = out;
                if poly.len() < 3 {
                    break;
                }
            }
            poly
        })
        .collect()
}

/// The middle of a polygon (of its area).
fn centre(poly: &[[f32; 2]]) -> [f32; 2] {
    let (mut a, mut x, mut z) = (0.0, 0.0, 0.0);
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let c = p[0] * q[1] - q[0] * p[1];
        a += c;
        x += (p[0] + q[0]) * c;
        z += (p[1] + q[1]) * c;
    }
    if a.abs() < 1e-6 {
        return poly.first().copied().unwrap_or([0.0; 2]);
    }
    [x / (3.0 * a), z / (3.0 * a)]
}

/// Moves each point to the middle of its cell, `rounds` times.
pub fn lloyd(sites: &mut [[f32; 2]], half: f32, rounds: usize) {
    for _ in 0..rounds {
        let cells = voronoi(sites, half);
        for (s, c) in sites.iter_mut().zip(&cells) {
            if c.len() >= 3 {
                *s = centre(c);
            }
        }
    }
}

/// Drops corners nearer than `min` to the one before, and pulls all
/// corners towards the site by `gap` metres.
pub fn trim(poly: &[[f32; 2]], site: [f32; 2], min: f32, gap: f32) -> Vec<[f32; 2]> {
    let mut out: Vec<[f32; 2]> = Vec::new();
    for p in poly {
        let far = |q: &[f32; 2]| (p[0] - q[0]).abs() + (p[1] - q[1]).abs() > min;
        if out.last().is_none_or(far) && out.first().is_none_or(far) {
            out.push(*p);
        }
    }
    for p in &mut out {
        let d = [p[0] - site[0], p[1] - site[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-3);
        let k = ((l - gap) / l).max(0.3);
        *p = [site[0] + d[0] * k, site[1] + d[1] * k];
    }
    out
}

impl Columns {
    fn shift(&self, y: f32) -> [f32; 2] {
        let y = y.max(0.0);
        [self.bend[0] * y * y, self.bend[1] * y * y]
    }

    /// The signed distance from a local point (about).
    pub fn distance(&self, p: V3) -> f32 {
        let s = self.shift(p[1]);
        let (x, z) = (p[0] - s[0], p[2] - s[1]);
        let mut best = f32::MAX;
        for c in &self.cells {
            let near = (x - c.site[0]).abs().max((z - c.site[1]).abs()) - 2.5;
            if near >= best {
                continue;
            }
            let mut side = f32::MIN;
            for i in 0..c.poly.len() {
                let (a, b) = (c.poly[i], c.poly[(i + 1) % c.poly.len()]);
                let n = [b[1] - a[1], a[0] - b[0]];
                let l = (n[0] * n[0] + n[1] * n[1]).sqrt().max(1e-6);
                side = side.max(((x - a[0]) * n[0] + (z - a[1]) * n[1]) / l);
            }
            best = best.min(side.max(p[1] - c.top));
        }
        best
    }

    /// The highest top.
    pub fn top(&self) -> f32 {
        self.cells.iter().map(|c| c.top).fold(0.0, f32::max)
    }

    /// The radius that holds all columns, bent or not.
    pub fn radius(&self) -> f32 {
        let s = self.shift(self.top());
        let bend = (s[0] * s[0] + s[1] * s[1]).sqrt();
        self.cells
            .iter()
            .flat_map(|c| &c.poly)
            .map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt())
            .fold(0.0, f32::max)
            + bend
    }

    fn bent(&self) -> bool {
        self.bend != [0.0; 2]
    }

    /// The number of triangles of the near mesh (about).
    pub fn triangles(&self) -> f32 {
        let k = if self.bent() { 14.0 } else { 10.0 };
        self.cells.iter().map(|c| c.poly.len() as f32 * k).sum()
    }

    /// Makes the mesh. The far mesh has no bevels and fewer rows.
    pub fn mesh(
        &self,
        form: &Form,
        look: &Look,
        palette: &Palette,
        ground: &Ground,
        far: bool,
    ) -> RockMesh {
        let paint = Paint::new(form, look, palette, ground, 0.4);
        let mut m = RockMesh {
            voxel_m: 0.1,
            ..RockMesh::default()
        };
        let oy = form.origin[1];
        for (ci, c) in self.cells.iter().enumerate() {
            let n = c.poly.len();
            if n < 3 {
                continue;
            }
            // Each column has its own tone, and no layers.
            let tone = hash01(ci as i32, 3, form.seed);
            let place = |p: [f32; 2], y: f32| -> V3 {
                let s = self.shift(y);
                form.to_world([p[0] + s[0], y, p[1] + s[1]])
            };
            let under: Vec<f32> = c
                .poly
                .iter()
                .map(|p| {
                    let w = form.to_world([p[0], 0.0, p[1]]);
                    ground.height(w[0], w[2]) - oy
                })
                .collect();
            let bevel = if far { 0.0 } else { 0.07 };
            let base = under.iter().copied().fold(f32::INFINITY, f32::min) - SKIRT_M;
            let inset = 1.0 - 0.09 * f32::from(u8::from(!far));
            let top_at = |p: [f32; 2]| {
                c.top + c.tilt[0] * (p[0] - c.site[0]) + c.tilt[1] * (p[1] - c.site[1])
            };
            // The rows of points up each corner.
            let rows: Vec<Vec<V3>> = (0..n)
                .map(|i| {
                    let p = c.poly[i];
                    let end = top_at(p) - bevel;
                    let foot = (under[i] + 0.05).min(end - 0.02);
                    let dust = (foot + 0.25).min(end - 0.01);
                    let mut ys = vec![base, foot, dust];
                    let mid = if far || !self.bent() { 1 } else { 3 };
                    for k in 1..=mid {
                        ys.push(dust + (end - dust) * k as f32 / mid as f32);
                    }
                    ys.iter().map(|y| place(p, *y)).collect()
                })
                .collect();
            let mut face = |pts: &[V3], out: V3, tone_mul: f32| {
                // A flat face with its own corners.
                let nrm = {
                    let v = cross(sub(pts[1], pts[0]), sub(pts[2], pts[0]));
                    let v = normalize(v);
                    if dot(v, out) < 0.0 {
                        [-v[0], -v[1], -v[2]]
                    } else {
                        v
                    }
                };
                let i0 = m.positions.len() as u32;
                for p in pts {
                    let (col, uv) = paint.column(*p, nrm, tone, tone_mul);
                    m.positions.push(*p);
                    m.normals.push(nrm);
                    m.colours.push(col);
                    m.uvs.push(uv);
                }
                for k in 1..pts.len() as u32 - 1 {
                    let (a, b, c) = (0, k as usize, k as usize + 1);
                    let v = cross(sub(pts[b], pts[a]), sub(pts[c], pts[a]));
                    // Clockwise seen from the air.
                    if dot(v, nrm) > 0.0 {
                        m.indices.extend([i0, i0 + k + 1, i0 + k]);
                    } else {
                        m.indices.extend([i0, i0 + k, i0 + k + 1]);
                    }
                }
            };
            let count = rows[0].len();
            for i in 0..n {
                let j = (i + 1) % n;
                let mid = [
                    0.5 * (c.poly[i][0] + c.poly[j][0]) - c.site[0],
                    0.5 * (c.poly[i][1] + c.poly[j][1]) - c.site[1],
                ];
                let w0 = form.to_world([0.0; 3]);
                let out = sub(form.to_world([mid[0], 0.0, mid[1]]), w0);
                for r in 0..count - 1 {
                    face(
                        &[rows[i][r], rows[j][r], rows[j][r + 1], rows[i][r + 1]],
                        out,
                        1.0,
                    );
                }
            }
            let inner = |p: [f32; 2]| {
                let q = [
                    c.site[0] + (p[0] - c.site[0]) * inset,
                    c.site[1] + (p[1] - c.site[1]) * inset,
                ];
                place(q, top_at(q))
            };
            let ring: Vec<V3> = c.poly.iter().map(|p| inner(*p)).collect();
            if !far {
                for i in 0..n {
                    let j = (i + 1) % n;
                    face(
                        &[rows[i][count - 1], rows[j][count - 1], ring[j], ring[i]],
                        [0.0, 1.0, 0.0],
                        1.12,
                    );
                }
                face(&ring, [0.0, 1.0, 0.0], 1.0);
            } else {
                let lid: Vec<V3> = rows.iter().map(|r| r[count - 1]).collect();
                face(&lid, [0.0, 1.0, 0.0], 1.0);
            }
            let floor: Vec<V3> = rows.iter().map(|r| r[0]).collect();
            face(&floor, [0.0, -1.0, 0.0], 1.0);
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lloyd_makes_six_sides_on_the_mean() {
        let mut s: Vec<[f32; 2]> = (0..200)
            .map(|i| [hash01(i, 1, 9) * 20.0 - 10.0, hash01(i, 2, 9) * 20.0 - 10.0])
            .collect();
        lloyd(&mut s, 10.0, 6);
        let cells = voronoi(&s, 10.0);
        let area: f32 = cells
            .iter()
            .map(|p| {
                0.5 * (0..p.len())
                    .map(|i| {
                        let q = p[(i + 1) % p.len()];
                        p[i][0] * q[1] - q[0] * p[i][1]
                    })
                    .sum::<f32>()
            })
            .sum();
        assert!(
            (area - 400.0).abs() < 0.5,
            "the cells fill the square: {area}"
        );
        let inside: Vec<usize> = s
            .iter()
            .zip(&cells)
            .filter(|(p, _)| p[0].abs().max(p[1].abs()) < 7.0)
            .map(|(_, c)| c.len())
            .collect();
        let mean = inside.iter().sum::<usize>() as f32 / inside.len() as f32;
        assert!((5.7..6.3).contains(&mean), "{mean} sides");
    }
}

//! The seam between the ground and the caves (wave "nature", mouths).
//!
//! One shared curve cuts the ground at each mouth: the line where the cave
//! air comes nearer than [`CUT_M`] to the ground surface. The **edge
//! value** of a heightmap sample is its distance to that line on the
//! ground plane: negative at a mouth, positive on whole ground.
//!
//! - The game puts the value in the alpha of the ground colour map. The
//!   terrain shader leaves out each pixel with a negative value, so the
//!   opening has the same smooth outline on every ring of the terrain.
//! - A sample with a negative value has the hole bit, so the collision of
//!   the terrain has no cell that the picture cuts.
//! - The cave mesh (`crate::cave_mesh`) draws the ground from the cave to
//!   the line. Past the line it goes on under the terrain (a skirt), so no
//!   sky shows where a coarse ring is higher or lower than the ground.

use super::{CaveKind, CaveSystem, Caves, Mouth, NodeKind};
use crate::heightmap::HeightMap;

/// The ground is cut where the cave air is nearer to it than this, in
/// metres. The lip is worn round (`LIP_ROUND_M`), and it lies inside the
/// line: at the line the mesh is on the ground again.
pub const CUT_M: f32 = 1.6;
/// The edge value goes from minus this to plus this, in metres.
pub const EDGE_RANGE_M: f32 = 4.0;
/// The steps of the stored value for each metre.
const STEPS: f32 = 127.5 / EDGE_RANGE_M;

/// The edge value of each heightmap sample, as a byte: 0 to 127 is cut,
/// 128 to 255 is ground.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeMap {
    pub size: usize,
    pub spacing: f32,
    pub bytes: Vec<u8>,
}

/// The byte of an edge value. It keeps the sign.
pub fn encode(value: f32) -> u8 {
    if value < 0.0 {
        (127.5 + value * STEPS).round().clamp(0.0, 127.0) as u8
    } else {
        (127.5 + value * STEPS).round().clamp(128.0, 255.0) as u8
    }
}

/// The edge value of a byte.
pub fn decode(byte: u8) -> f32 {
    (byte as f32 - 127.5) / STEPS
}

impl EdgeMap {
    /// Makes the map from the caves and the final ground.
    pub fn new(caves: &Caves, ground: &HeightMap) -> Self {
        let size = ground.size;
        let mut bytes = vec![255u8; size * size];
        // A patch that ends inside the opening of another mouth has no line
        // there, and its last samples read as deep in the hole: the edge of that
        // opening jumped to the end of the patch. Those samples stay out.
        let own = caves.systems.iter().any(|s| s.kind != CaveKind::Halls);
        let rim = if own { EDGE_RANGE_M } else { 0.0 };
        for m in caves.mouths() {
            let reach = m.exempt_radius_m + CUT_M + EDGE_RANGE_M + rim;
            let patch = Patch::new(caves, ground, [m.pos[0], m.pos[2]], reach);
            patch.write(&mut bytes, size, (rim / ground.spacing) as usize);
        }
        Self {
            size,
            spacing: ground.spacing,
            bytes,
        }
    }

    /// The edge value at a place: the same linear mix of four samples as
    /// the texture filter of the terrain shader.
    pub fn at(&self, x: f32, z: f32) -> f32 {
        let half = self.size as f32 * 0.5;
        let top = self.size as f32 - 1.001;
        let fx = (x / self.spacing + half).clamp(0.0, top);
        let fz = (z / self.spacing + half).clamp(0.0, top);
        let (ix, iz) = (fx as usize, fz as usize);
        let (tx, tz) = (fx - ix as f32, fz - iz as f32);
        let get = |x: usize, z: usize| decode(self.bytes[z * self.size + x]);
        let a = get(ix, iz) * (1.0 - tx) + get(ix + 1, iz) * tx;
        let b = get(ix, iz + 1) * (1.0 - tx) + get(ix + 1, iz + 1) * tx;
        a * (1.0 - tz) + b * tz
    }

    /// The hole mask of the control map: 1 for each sample that is cut.
    pub fn mask(&self) -> Vec<u8> {
        self.bytes.iter().map(|&b| u8::from(b < 128)).collect()
    }
}

/// The way into the cave from a mouth: the points and the radius of the
/// tunnel (or the shaft), from the outer end to the first chamber.
pub fn way_in(system: &CaveSystem, mouth: &Mouth) -> Vec<([f32; 3], f32)> {
    let mut out: Vec<([f32; 3], f32)> = Vec::new();
    let mut node = mouth.node;
    for _ in 0..8 {
        let Some(e) = system
            .edges
            .iter()
            .find(|e| e.a == node && e.path.len() > 1)
        else {
            break;
        };
        if system.nodes[e.b].kind == NodeKind::Chamber {
            break;
        }
        let skip = usize::from(!out.is_empty());
        out.extend(
            e.path
                .iter()
                .copied()
                .zip(e.radii.iter().copied())
                .skip(skip),
        );
        node = e.b;
    }
    out
}

/// The point, the direction (length 1) and the radius `s` metres along a
/// way in, or at its end. `None` for a way with no length.
pub fn along(way: &[([f32; 3], f32)], s: f32) -> Option<([f32; 3], [f32; 3], f32)> {
    let mut left = s.max(0.0);
    let mut last = None;
    for w in way.windows(2) {
        let (a, b) = (w[0].0, w[1].0);
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if l < 1e-3 {
            continue;
        }
        let t = (left / l).min(1.0);
        let at = [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t];
        last = Some((at, d.map(|v| v / l), w[0].1 + (w[1].1 - w[0].1) * t));
        if left <= l {
            return last;
        }
        left -= l;
    }
    last
}

/// The game always shows the first part of the way in of a mouth, this
/// long, in metres. Behind it a dark cap closes the way for an eye that is
/// far away.
pub fn porch_m(radius_m: f32) -> f32 {
    3.0 * radius_m + 6.0
}

/// A crust thinner than this is open in the mesh: half of `LIP_ROUND_M`, in
/// metres.
const THIN_M: f32 = 0.9;

/// Where the crust over a way in is thin but whole, its bumps would cut the
/// ground into a row of small holes. A cut with no open air in it goes away.
fn heal_the_crust(value: &mut [f32], nx: usize) {
    let mut seen = vec![false; value.len()];
    for first in 0..value.len() {
        if seen[first] || value[first] >= 0.0 {
            continue;
        }
        let mut cut = vec![first];
        seen[first] = true;
        let mut open = false;
        let mut k = 0;
        while k < cut.len() {
            let i = cut[k];
            k += 1;
            // The cave air is over the ground here, or so near under it that
            // the round lip (`LIP_ROUND_M`) opens the crust.
            open |= value[i] < THIN_M - CUT_M;
            let near = [
                (i % nx > 0).then(|| i - 1),
                (i % nx + 1 < nx).then_some(i + 1),
                i.checked_sub(nx),
                (i + nx < value.len()).then_some(i + nx),
            ];
            for j in near.into_iter().flatten() {
                if !seen[j] && value[j] < 0.0 {
                    seen[j] = true;
                    cut.push(j);
                }
            }
        }
        if !open {
            for i in cut {
                value[i] = 0.3 - value[i];
            }
        }
    }
}

/// The ground is cut this far round each sample in the air of a cave of a
/// planet, in metres.
const WIDE_M: f32 = 1.6;

/// Cuts the thin slivers of ground between two parts of one opening: from the
/// side they were fins of rock as thin as paper, with a jagged edge.
fn close_slivers(value: &mut [f32], nx: usize, nz: usize) {
    /// The cut samples on both sides are this near, in samples.
    const NEAR: isize = 2;
    let old = value.to_vec();
    let cut = |x: isize, z: isize| {
        x >= 0
            && z >= 0
            && x < nx as isize
            && z < nz as isize
            && old[z as usize * nx + x as usize] < 0.0
    };
    for (i, v) in value.iter_mut().enumerate().filter(|(_, v)| **v >= 0.0) {
        let (x, z) = ((i % nx) as isize, (i / nx) as isize);
        let side = |dx: isize, dz: isize| (1..=NEAR).any(|k| cut(x + k * dx, z + k * dz));
        let between = [(1, 0), (0, 1), (1, 1), (1, -1)]
            .iter()
            .any(|&(dx, dz)| side(dx, dz) && side(-dx, -dz));
        if between {
            *v = -0.4;
        }
    }
}

/// One light blur (1, 2, 1) along both sides of a patch.
fn blur(value: &mut [f32], nx: usize) {
    let nz = value.len() / nx;
    for (step, n) in [(1usize, nx), (nx, nz)] {
        let old = value.to_vec();
        for i in 0..value.len() {
            let k = if step == 1 { i % nx } else { i / nx };
            if k > 0 && k + 1 < n {
                value[i] = 0.25 * old[i - step] + 0.5 * old[i] + 0.25 * old[i + step];
            }
        }
    }
}

/// The samples around one mouth.
struct Patch {
    x0: usize,
    z0: usize,
    nx: usize,
    nz: usize,
    spacing: f32,
    /// The distance to the cave air minus [`CUT_M`], made a little smooth.
    value: Vec<f32>,
}

impl Patch {
    fn new(caves: &Caves, ground: &HeightMap, at: [f32; 2], reach: f32) -> Self {
        let size = ground.size;
        let half = size as f32 * 0.5;
        let spacing = ground.spacing;
        let index =
            |w: f32| ((w / spacing + half).round() as isize).clamp(0, size as isize - 1) as usize;
        let (x0, x1) = (index(at[0] - reach), index(at[0] + reach));
        let (z0, z1) = (index(at[1] - reach), index(at[1] + reach));
        let (nx, nz) = (x1 - x0 + 1, z1 - z0 + 1);
        let mut value = Vec::with_capacity(nx * nz);
        for z in z0..=z1 {
            for x in x0..=x1 {
                let p = [
                    (x as f32 - half) * spacing,
                    ground.get(x as isize, z as isize),
                    (z as f32 - half) * spacing,
                ];
                value.push(caves.cave_value(p) - CUT_M);
            }
        }
        let own = caves.systems.iter().any(|s| s.kind != CaveKind::Halls);
        if own {
            heal_the_crust(&mut value, nx);
        }
        // In a wall that is nearly upright the opening is one or two samples
        // wide on the ground plane: the blur would close it.
        let sharp = if own { value.clone() } else { Vec::new() };
        // One light blur (1, 2, 1): a bump of one sample makes no tooth.
        blur(&mut value, nx);
        for (v, raw) in value.iter_mut().zip(&sharp) {
            if *raw < -CUT_M {
                *v = v.min(raw + 0.5 * CUT_M);
            }
        }
        // In a steep wall the opening was a slit of one sample, with corners
        // all round. It is at least this wide on the ground plane.
        if own {
            let r = (WIDE_M / spacing).ceil() as isize;
            let old = value.clone();
            for (i, v) in value.iter_mut().enumerate() {
                let (x, z) = ((i % nx) as isize, (i / nx) as isize);
                for dz in -r..=r {
                    for dx in -r..=r {
                        let (a, b) = (x + dx, z + dz);
                        if a < 0 || b < 0 || a >= nx as isize || b >= nz as isize {
                            continue;
                        }
                        let k = b as usize * nx + a as usize;
                        if sharp[k] < -CUT_M {
                            let d = ((dx * dx + dz * dz) as f32).sqrt() * spacing;
                            *v = v.min((d - WIDE_M).max(old[k]));
                        }
                    }
                }
            }
            close_slivers(&mut value, nx, nz);
        }
        let mut patch = Self {
            x0,
            z0,
            nx,
            nz,
            spacing,
            value,
        };
        if own {
            patch.smooth_the_line(&sharp);
        }
        patch
    }

    /// The pieces of the zero line, in samples of the patch (marching
    /// squares).
    fn line(&self) -> Vec<[[f32; 2]; 2]> {
        let mut out = Vec::new();
        for z in 0..self.nz.saturating_sub(1) {
            for x in 0..self.nx.saturating_sub(1) {
                let corner = [(x, z), (x + 1, z), (x + 1, z + 1), (x, z + 1)];
                let v = corner.map(|(x, z)| self.value[z * self.nx + x]);
                let mut cross = Vec::with_capacity(4);
                for i in 0..4 {
                    let j = (i + 1) % 4;
                    if (v[i] < 0.0) != (v[j] < 0.0) {
                        let t = v[i] / (v[i] - v[j]);
                        let (a, b) = (corner[i], corner[j]);
                        cross.push([
                            a.0 as f32 + (b.0 as f32 - a.0 as f32) * t,
                            a.1 as f32 + (b.1 as f32 - a.1 as f32) * t,
                        ]);
                    }
                }
                for pair in cross.chunks_exact(2) {
                    out.push([pair[0], pair[1]]);
                }
            }
        }
        out
    }

    /// The distance of each sample to the line, in samples and with no sign.
    fn far_from_line(&self) -> Vec<f32> {
        let far = EDGE_RANGE_M / self.spacing;
        let mut dist = vec![far; self.value.len()];
        for [a, b] in self.line() {
            let lo = |k: usize| (a[k].min(b[k]) - far).floor().max(0.0) as usize;
            let hi = |k: usize, n: usize| ((a[k].max(b[k]) + far).ceil() as usize).min(n - 1);
            for z in lo(1)..=hi(1, self.nz) {
                for x in lo(0)..=hi(0, self.nx) {
                    let d = &mut dist[z * self.nx + x];
                    *d = d.min(segment_distance([x as f32, z as f32], a, b));
                }
            }
        }
        dist
    }

    /// Takes the kinks out of the line: a corner that stands out by less than a
    /// metre reads as a tooth. The distance to the line has a blur where the value
    /// had one, because the value of a wall jumps. A sample in the air stays cut.
    fn smooth_the_line(&mut self, sharp: &[f32]) {
        let mut near = self.far_from_line();
        for (d, v) in near.iter_mut().zip(&self.value) {
            *d = (*d * self.spacing).max(0.02) * v.signum();
        }
        for _ in 0..2 {
            blur(&mut near, self.nx);
        }
        for ((v, d), raw) in self.value.iter_mut().zip(near).zip(sharp) {
            *v = if *raw < -CUT_M { v.min(-0.02) } else { d };
        }
    }

    /// Writes the edge values of the patch into the map of the zone, but for the
    /// outer `rim` samples.
    fn write(&self, bytes: &mut [u8], size: usize, rim: usize) {
        let dist = self.far_from_line();
        for z in rim..self.nz.saturating_sub(rim) {
            for x in rim..self.nx.saturating_sub(rim) {
                let i = z * self.nx + x;
                // A sample on the line keeps the sign of its value.
                let d = (dist[i] * self.spacing).max(0.02);
                let byte = encode(if self.value[i] < 0.0 { -d } else { d });
                let j = (z + self.z0) * size + x + self.x0;
                bytes[j] = bytes[j].min(byte);
            }
        }
    }
}

fn segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let l2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-12);
    let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / l2).clamp(0.0, 1.0);
    let d = [ap[0] - ab[0] * t, ap[1] - ab[1] * t];
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thin_sliver_between_two_holes_goes_and_a_bank_stays() {
        // A row of nine samples: hole, a fin of two samples, hole, and a bank.
        let row = [-1.0, -1.0, 0.4, 0.4, -1.0, -1.0, 1.0, 2.0, 3.0];
        let mut value: Vec<f32> = [row; 3].concat();
        close_slivers(&mut value, 9, 3);
        assert!(value[9 + 2] < 0.0 && value[9 + 3] < 0.0);
        assert_eq!(&value[9 + 6..18], &row[6..]);
    }

    #[test]
    fn a_tooth_in_the_line_goes_and_the_air_stays_cut() {
        // The left half is cut, with a tooth of one sample to the right.
        let n = 21;
        let mut value: Vec<f32> = (0..n * n).map(|i| (i % n) as f32 - 9.5).collect();
        value[10 * n + 10] = -0.5;
        value[10 * n + 11] = -0.5;
        let mut patch = Patch {
            x0: 0,
            z0: 0,
            nx: n,
            nz: n,
            spacing: 1.0,
            value: value.clone(),
        };
        patch.smooth_the_line(&vec![1.0; n * n]);
        assert!(patch.value[10 * n + 11] > 0.0, "the tooth is still there");
        assert!(patch.value[4 * n + 9] < 0.0 && patch.value[4 * n + 10] > 0.0);
        // The same tooth is open air: it stays.
        let mut sharp = vec![1.0; n * n];
        sharp[10 * n + 11] = -CUT_M - 1.0;
        patch.value = value;
        patch.smooth_the_line(&sharp);
        assert!(patch.value[10 * n + 11] < 0.0);
    }

    #[test]
    fn a_byte_keeps_the_sign_and_the_value() {
        for i in -400..=400 {
            let v = i as f32 * 0.01;
            let b = encode(v);
            assert_eq!(b < 128, v < 0.0, "{v}");
            assert!((decode(b) - v).abs() <= 0.02, "{v} {}", decode(b));
        }
        assert_eq!(encode(99.0), 255);
        assert_eq!(encode(-99.0), 0);
    }
}

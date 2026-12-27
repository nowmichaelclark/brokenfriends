//! Solids with exact flat faces: a crystal, a block, a slab, a column.
//!
//! Each solid is convex: rings of the same number of points, from the foot to
//! the head, and at the end a flat face or a point. So its faces are flat, the
//! distance to it is easy, and a crystal of 80 m has 20 to 40 triangles.

use crate::rocks::sdf::{add, cross, dot, length, normalize, scale, sub, V3};

/// One convex solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    /// The rings, from the foot to the head. All have the same count.
    pub rings: Vec<Vec<V3>>,
    /// The point at the end. `None`: the last ring is a flat face.
    pub apex: Option<V3>,
    /// The colour between the two colours of the giant, 0 to 1.
    pub tint: f32,
    /// How many other solids must hold it (0: its foot is in the ground).
    pub rests: u8,
    /// The outer sides: a direction and how far out it is.
    planes: Vec<(V3, f32)>,
    /// The box.
    pub lo: V3,
    pub hi: V3,
}

/// The frame of a solid: where it goes, and its two sides.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub axis: V3,
    /// To the side. Level, when the frame has no roll.
    pub side: V3,
    /// The upper side.
    pub up: V3,
}

impl Frame {
    /// The frame of a direction on the ground (x, z), a lean over the
    /// horizon (its sine and cosine) and a roll (sine, cosine).
    pub fn new(way: [f32; 2], lean: (f32, f32), roll: (f32, f32)) -> Self {
        let axis = [way[0] * lean.1, lean.0, way[1] * lean.1];
        let side = [way[1], 0.0, -way[0]];
        let up = cross(axis, side);
        Self {
            axis,
            side: add(scale(side, roll.1), scale(up, roll.0)),
            up: sub(scale(up, roll.1), scale(side, roll.0)),
        }
    }

    pub fn along(axis: V3) -> Self {
        let a = normalize(axis);
        let h = (a[0] * a[0] + a[2] * a[2]).sqrt();
        let way = if h > 1e-4 {
            [a[0] / h, a[2] / h]
        } else {
            [1.0, 0.0]
        };
        Self::new(way, (a[1], h), (0.0, 1.0))
    }

    pub fn at(&self, foot: V3, along: f32, s: [f32; 2]) -> V3 {
        [0, 1, 2].map(|k| foot[k] + self.axis[k] * along + self.side[k] * s[0] + self.up[k] * s[1])
    }
}

impl Solid {
    pub fn new(rings: Vec<Vec<V3>>, apex: Option<V3>, tint: f32) -> Self {
        let mut s = Self {
            rings,
            apex,
            tint,
            rests: 0,
            planes: Vec::new(),
            lo: [f32::MAX; 3],
            hi: [f32::MIN; 3],
        };
        s.measure();
        s
    }

    /// The same solid, held by others.
    pub fn resting(mut self) -> Self {
        self.rests = 1;
        self
    }

    /// The same solid, held at both ends.
    pub fn bridging(mut self) -> Self {
        self.rests = 2;
        self
    }

    fn measure(&mut self) {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in self.points() {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (self.lo, self.hi) = (lo, hi);
        let mut planes = Vec::new();
        self.faces(|f| {
            let n = face_normal(f);
            planes.push((n, dot(n, f[0])));
        });
        self.planes = planes;
    }

    pub fn points(&self) -> impl Iterator<Item = V3> + '_ {
        self.rings
            .iter()
            .flatten()
            .copied()
            .chain(self.apex.iter().copied())
    }

    pub fn middle(&self, ring: usize) -> V3 {
        middle(&self.rings[ring])
    }

    /// Each face as a loop of points, seen from outside against the clock.
    fn faces(&self, mut f: impl FnMut(&[V3])) {
        let n = self.rings[0].len();
        let foot: Vec<V3> = self.rings[0].iter().rev().copied().collect();
        f(&foot);
        for w in self.rings.windows(2) {
            for i in 0..n {
                let j = (i + 1) % n;
                f(&[w[0][i], w[0][j], w[1][j], w[1][i]]);
            }
        }
        let last = self.rings.last().expect("a ring");
        match self.apex {
            Some(a) => {
                for i in 0..n {
                    f(&[last[i], last[(i + 1) % n], a]);
                }
            }
            None => f(last),
        }
    }

    /// The signed distance (exact near a face, too small past an edge).
    pub fn distance(&self, p: V3) -> f32 {
        self.planes
            .iter()
            .map(|(n, d)| dot(*n, p) - d)
            .fold(f32::MIN, f32::max)
    }

    /// Tells if two solids are grown into each other (about: it looks at the
    /// corners and at the line through the middle of each).
    pub fn touches(&self, o: &Solid) -> bool {
        if (0..3).any(|k| self.lo[k] > o.hi[k] || o.lo[k] > self.hi[k]) {
            return false;
        }
        let half = |a: &Solid, b: &Solid| {
            let head = a.apex.unwrap_or_else(|| a.middle(a.rings.len() - 1));
            let foot = a.middle(0);
            let mid = |t: f32| add(scale(foot, 1.0 - t), scale(head, t));
            // The corners, a little toward the middle.
            let c = mid(0.5);
            a.points()
                .any(|p| b.distance(add(scale(p, 0.97), scale(c, 0.03))) < 0.0)
                || (0..=12).any(|i| b.distance(mid(i as f32 / 12.0)) < 0.0)
        };
        half(self, o) || half(o, self)
    }

    /// Moves the solid.
    pub fn shifted(mut self, by: V3) -> Self {
        for p in self.rings.iter_mut().flatten() {
            *p = add(*p, by);
        }
        self.apex = self.apex.map(|a| add(a, by));
        self.measure();
        self
    }

    /// Adds the triangles.
    pub fn mesh(&self, colour: [f32; 3], out: &mut GiantMesh) {
        let n = self.rings[0].len();
        // The face in the ground.
        let foot: Vec<V3> = self.rings[0].iter().rev().copied().collect();
        fan(&foot, colour, out);
        for w in self.rings.windows(2) {
            for i in 0..n {
                let j = (i + 1) % n;
                side(w[0][i], w[0][j], w[1][j], w[1][i], colour, out);
            }
        }
        let last = self.rings.last().expect("a ring");
        match self.apex {
            Some(a) => {
                for i in 0..n {
                    fan(&[last[i], last[(i + 1) % n], a], colour, out);
                }
            }
            None => fan(last, colour, out),
        }
    }
}

fn middle(p: &[V3]) -> V3 {
    let s = p.iter().fold([0.0; 3], |a, b| add(a, *b));
    scale(s, 1.0 / p.len() as f32)
}

/// The outer direction of a loop (the mean of its corners: a loop can be a
/// little bent).
fn face_normal(f: &[V3]) -> V3 {
    let m = middle(f);
    let mut n = [0.0; 3];
    for i in 0..f.len() {
        n = add(n, cross(sub(f[i], m), sub(f[(i + 1) % f.len()], m)));
    }
    normalize(n)
}

/// The mesh of a giant: each triangle has its own corners, so each face is
/// flat. `uv` tells the shader how far an edge is: x is the way across the
/// face from its middle line, y the way along from the head; `size` is half of
/// the width of the face and its length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GiantMesh {
    pub positions: Vec<V3>,
    pub normals: Vec<V3>,
    pub colours: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub size: Vec<[f32; 2]>,
}

/// The length of a face that has no end (the caps).
const NO_END: f32 = 1000.0;

impl GiantMesh {
    pub fn triangles(&self) -> usize {
        self.positions.len() / 3
    }

    fn tri(&mut self, p: [V3; 3], n: V3, c: [f32; 3], uv: [[f32; 2]; 3], size: [[f32; 2]; 3]) {
        // Godot draws the faces that turn with the clock.
        for k in [0, 2, 1] {
            self.positions.push(p[k]);
            self.normals.push(n);
            self.colours.push(c);
            self.uv.push(uv[k]);
            self.size.push(size[k]);
        }
    }
}

fn fan(f: &[V3], c: [f32; 3], out: &mut GiantMesh) {
    let m = middle(f);
    let n = face_normal(f);
    for i in 0..f.len() {
        let (a, b) = (f[i], f[(i + 1) % f.len()]);
        let e = normalize(sub(b, a));
        let v = sub(m, a);
        let r = length(sub(v, scale(e, dot(v, e))));
        let mid = NO_END * 0.5;
        out.tri(
            [a, b, m],
            n,
            c,
            [[r, mid], [r, mid], [0.0, mid]],
            [[r, NO_END]; 3],
        );
    }
}

/// A side: `a`, `b` at the foot, `c`, `d` at the head.
fn side(a: V3, b: V3, c: V3, d: V3, col: [f32; 3], out: &mut GiantMesh) {
    let n = face_normal(&[a, b, c, d]);
    let (low, high) = (0.5 * length(sub(b, a)), 0.5 * length(sub(c, d)));
    let len = length(sub(middle(&[c, d]), middle(&[a, b])));
    let uv = [[-low, len], [low, len], [high, 0.0], [-high, 0.0]];
    let size = [[low, len], [low, len], [high, len], [high, len]];
    let p = [a, b, c, d];
    for t in [[0, 1, 2], [0, 2, 3]] {
        out.tri(
            t.map(|i| p[i]),
            n,
            col,
            t.map(|i| uv[i]),
            t.map(|i| size[i]),
        );
    }
}

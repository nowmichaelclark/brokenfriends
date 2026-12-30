//! The shapes of the caves of a planet with a geology (`kinds/`): one simple
//! solid that makes canyons, slots, low halls, bells and pillars.
//!
//! A **duct** is a line on the ground plane with a width, pushed up from a
//! floor to a roof. Its width can change with the height (a profile), so the
//! same solid is a slot with straight walls, a bell that grows downward, a
//! vault or a pillar like an hourglass. The ends are round on the plan, so
//! the parts of a bent passage join with no gap.

/// A swept solid. See the head of the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duct {
    /// The two ends of the line, at the height of the floor. Both can be the
    /// same point: an upright shaft or a round room.
    pub a: [f32; 3],
    pub b: [f32; 3],
    /// Half the width at both ends.
    pub half: [f32; 2],
    /// The height from the floor to the roof at both ends.
    pub high: [f32; 2],
    /// The part of the half width at the floor, at one third, at two thirds
    /// of the height and at the roof.
    pub prof: [f32; 4],
    /// How far the solid leans for each metre up (x, z).
    pub lean: [f32; 2],
    /// The edge between the wall and the roof is this round, in metres.
    pub round: f32,
    /// The way of a crack (x, z): the outline is a block between two sets of
    /// cracks with its corners off, not a circle. Its length is how much longer
    /// the block is that way. (0, 0): a circle.
    pub facet: [f32; 2],
}

impl Duct {
    /// The place along the line (0 to 1) that is nearest to (x, z).
    #[inline]
    fn along(&self, x: f32, z: f32) -> f32 {
        let (ax, az) = (self.b[0] - self.a[0], self.b[2] - self.a[2]);
        let l2 = ax * ax + az * az;
        if l2 < 1e-6 {
            return 0.0;
        }
        (((x - self.a[0]) * ax + (z - self.a[2]) * az) / l2).clamp(0.0, 1.0)
    }

    /// The part of the half width at the height `u` (0 floor, 1 roof).
    #[inline]
    fn part(&self, u: f32) -> f32 {
        let v = u.clamp(0.0, 1.0) * 3.0;
        let i = (v as usize).min(2);
        let f = v - i as f32;
        self.prof[i] + (self.prof[i + 1] - self.prof[i]) * f
    }

    /// The place along the line for a point, with the lean taken out.
    #[inline]
    pub fn t_of(&self, p: [f32; 3]) -> f32 {
        let t = self.along(p[0], p[2]);
        let up = self.up_of(p, t);
        self.along(p[0] - self.lean[0] * up, p[2] - self.lean[1] * up)
    }

    #[inline]
    fn up_of(&self, p: [f32; 3], t: f32) -> f32 {
        let floor = self.a[1] + (self.b[1] - self.a[1]) * t;
        let high = self.high[0] + (self.high[1] - self.high[0]) * t;
        (p[1] - floor).clamp(0.0, high)
    }

    /// How far a point is from the line, as the outline counts it.
    #[inline]
    fn from_line(&self, x: f32, z: f32) -> f32 {
        let [jx, jz] = self.facet;
        if jx == 0.0 && jz == 0.0 {
            return (x * x + z * z).sqrt();
        }
        let l2 = jx * jx + jz * jz;
        let l = l2.sqrt();
        let along = (x * jx + z * jz).abs() / l2;
        let over = (z * jx - x * jz).abs() / l;
        along.max(over).max(0.62 * (along + over))
    }

    /// The distance to the walls and the roof, and to the floor plane.
    /// Negative inside.
    #[inline]
    pub fn parts(&self, p: [f32; 3]) -> (f32, f32) {
        let t0 = self.along(p[0], p[2]);
        let up = self.up_of(p, t0);
        let (x, z) = (p[0] - self.lean[0] * up, p[2] - self.lean[1] * up);
        let t = self.along(x, z);
        let floor = self.a[1] + (self.b[1] - self.a[1]) * t;
        let high = self.high[0] + (self.high[1] - self.high[0]) * t;
        let half = self.half[0] + (self.half[1] - self.half[0]) * t;
        let qx = x - (self.a[0] + (self.b[0] - self.a[0]) * t);
        let qz = z - (self.a[2] + (self.b[2] - self.a[2]) * t);
        let u = (p[1] - floor) / high.max(0.1);
        let k = self.round;
        let wall = self.from_line(qx, qz) - half * self.part(u) + k;
        let roof = p[1] - floor - high + k;
        let d = if wall > 0.0 && roof > 0.0 {
            (wall * wall + roof * roof).sqrt() - k
        } else {
            wall.max(roof) - k
        };
        (d, floor - p[1])
    }

    /// How much the distance changes at most for each metre.
    pub fn lip(&self) -> f32 {
        let flat = (self.b[0] - self.a[0])
            .hypot(self.b[2] - self.a[2])
            .max(1.0);
        let wide = self.half[0].max(self.half[1]);
        let low = self.high[0].min(self.high[1]).max(0.5);
        let step = (0..3)
            .map(|i| (self.prof[i + 1] - self.prof[i]).abs())
            .fold(0.0, f32::max);
        let lean = self.lean[0].hypot(self.lean[1]);
        // Up and down: the profile and the lean.
        let up = wide * step * 3.0 / low + lean;
        // Along the line: the width, the floor and the height change.
        let along = (self.half[1] - self.half[0]).abs()
            + (self.b[1] - self.a[1]).abs()
            + (self.high[1] - self.high[0]).abs();
        let along = along / flat * (1.0 + up);
        (1.0 + up * up).sqrt() * (1.0 + lean) + along
    }

    /// The box round the solid.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let w = self.half[0].max(self.half[1]) * self.prof.iter().copied().fold(0.0, f32::max);
        // The corners of a block lie farther out than its sides.
        let long = self.facet[0].hypot(self.facet[1]);
        let w = if long > 0.0 { 1.2 * long * w } else { w };
        let h = self.high[0].max(self.high[1]);
        let mut lo = [0.0f32; 3];
        let mut hi = [0.0f32; 3];
        for i in [0, 2] {
            let l = self.lean[i / 2] * h;
            lo[i] = self.a[i].min(self.b[i]) - w + l.min(0.0);
            hi[i] = self.a[i].max(self.b[i]) + w + l.max(0.0);
        }
        lo[1] = self.a[1].min(self.b[1]);
        hi[1] = (self.a[1] + self.high[0]).max(self.b[1] + self.high[1]);
        (lo, hi)
    }
}

/// How rough a surface is: the big bumps, the ridged bumps and the rock
/// layers, all in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Skin {
    pub bumps: f32,
    pub rough: f32,
    pub layers: f32,
}

/// What a duct of air belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AirOwner {
    /// A room node.
    Room(usize),
    /// An edge, with the part of its length (0 to 1) at both ends.
    Way(usize, f32, f32),
}

/// A duct of air in the rock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirForm {
    pub duct: Duct,
    pub owner: AirOwner,
    pub skin: Skin,
    /// The height of the bumps of its floor.
    pub relief_m: f32,
}

/// A body of rock that stands or lies in a cave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StoneShape {
    /// A pillar, a cone or a wall.
    Duct(Duct),
    /// A block: its middle, its three axes (unit vectors, at right angles)
    /// and half its size along each. The first size is the largest.
    Block {
        c: [f32; 3],
        axes: [[f32; 3]; 3],
        half: [f32; 3],
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stone {
    pub shape: StoneShape,
    pub skin: Skin,
}

impl StoneShape {
    /// The middle and the radius of a ball round it.
    pub fn ball(&self) -> ([f32; 3], f32) {
        match self {
            StoneShape::Block { c, half, .. } => (
                *c,
                (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt(),
            ),
            StoneShape::Duct(d) => {
                let (lo, hi) = d.bounds();
                let c = [0, 1, 2].map(|i| (lo[i] + hi[i]) * 0.5);
                let r = [0, 1, 2].map(|i| (hi[i] - lo[i]) * 0.5);
                (c, (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt())
            }
        }
    }

    /// About the distance from a point to it, negative inside.
    pub fn dist(&self, p: [f32; 3]) -> f32 {
        match self {
            StoneShape::Duct(d) => {
                let (wall, floor) = d.parts(p);
                wall.max(floor)
            }
            StoneShape::Block { c, axes, half } => {
                let q = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
                let e = [0, 1, 2].map(|i| {
                    let a = axes[i];
                    (q[0] * a[0] + q[1] * a[1] + q[2] * a[2]).abs() - half[i]
                });
                let out = e.map(|v| v.max(0.0));
                (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt()
                    + e[0].max(e[1]).max(e[2]).min(0.0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duct_has_a_flat_floor_a_flat_roof_and_round_ends() {
        let d = Duct {
            a: [0.0, 10.0, 0.0],
            b: [20.0, 10.0, 0.0],
            half: [2.0, 2.0],
            high: [6.0, 6.0],
            prof: [1.0; 4],
            lean: [0.0; 2],
            round: 0.5,
            facet: [0.0; 2],
        };
        let at = |p: [f32; 3]| {
            let (w, f) = d.parts(p);
            w.max(f)
        };
        assert!(at([10.0, 13.0, 0.0]) < -1.9);
        assert!(at([10.0, 13.0, 2.5]) > 0.4);
        assert!(at([10.0, 9.9, 0.0]) > 0.0 && at([10.0, 10.1, 0.0]) < 0.0);
        assert!(at([10.0, 15.9, 0.0]) < 0.0 && at([10.0, 16.1, 0.0]) > 0.0);
        assert!(at([21.9, 13.0, 0.0]) < 0.0 && at([22.1, 13.0, 0.0]) > 0.0);
    }

    #[test]
    fn the_distance_never_changes_faster_than_its_limit() {
        let d = Duct {
            a: [0.0, 0.0, 0.0],
            b: [12.0, 4.0, 5.0],
            half: [6.0, 3.0],
            high: [14.0, 9.0],
            prof: [1.0, 0.8, 0.5, 0.2],
            lean: [0.2, -0.1],
            round: 0.7,
            facet: [0.0; 2],
        };
        let lip = d.lip();
        let base = |p: [f32; 3]| {
            let (w, f) = d.parts(p);
            w.max(f)
        };
        let u = |i: i32, s: i32| crate::noise::hash01(i, s, 5) * 40.0 - 15.0;
        for i in 0..20_000 {
            let p = [u(i, 1), u(i, 2) * 0.7, u(i, 3)];
            let q = [0, 1, 2].map(|k| p[k] + (u(i, 4 + k as i32) - 5.0) * 0.02);
            let far = [0, 1, 2].map(|k| p[k] - q[k]);
            let far = (far[0] * far[0] + far[1] * far[1] + far[2] * far[2]).sqrt();
            let change = (base(p) - base(q)).abs();
            assert!(
                change <= lip * far + 1e-3,
                "{change} in {far} at {p:?}, limit {lip}"
            );
        }
    }
}

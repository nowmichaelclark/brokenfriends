//! The shape of the teddy bear, made in code from signed distance fields.
//!
//! A signed distance field (SDF) gives the distance from a point to the
//! nearest surface. The value is negative inside the shape. Each part
//! of the bear (body, head, ears, arms, legs) is a union of simple SDF
//! shapes: ellipsoids and round cones. `fast-surface-nets` changes each
//! group of shapes into a low-poly mesh. Then the points move onto the
//! true surface and the normals come from the field, so a few triangles
//! look round. The threads of the mouth, the nose and the claws are small
//! tubes that this module makes directly.
//!
//! The body is the round bear (R35): a big head, a short snout and short,
//! thick limbs. The joints are at the neck, the shoulders and the hips.
//!
//! This module does not use Godot. All positions are in metres. The
//! origin is between the feet, Y is up and the bear looks along +Z.
//! The left side of the bear is +X.

use bf_worldgen::detmath;
use bf_worldgen::noise::hash01;
use fast_surface_nets::ndshape::{RuntimeShape, Shape as _};
use fast_surface_nets::{surface_nets, SurfaceNetsBuffer};
use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};

/// The parts of the bear. Each part is a separate mesh that can come off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartId {
    Body,
    Head,
    LeftEar,
    RightEar,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
}

impl PartId {
    /// All parts. A parent comes before its children.
    pub const ALL: [PartId; 8] = [
        PartId::Body,
        PartId::Head,
        PartId::LeftEar,
        PartId::RightEar,
        PartId::LeftArm,
        PartId::RightArm,
        PartId::LeftLeg,
        PartId::RightLeg,
    ];

    /// The name of the part. The Godot node of the part has this name.
    pub fn name(self) -> &'static str {
        match self {
            PartId::Body => "Body",
            PartId::Head => "Head",
            PartId::LeftEar => "LeftEar",
            PartId::RightEar => "RightEar",
            PartId::LeftArm => "LeftArm",
            PartId::RightArm => "RightArm",
            PartId::LeftLeg => "LeftLeg",
            PartId::RightLeg => "RightLeg",
        }
    }

    /// The part that this part is sewn onto.
    pub fn parent(self) -> Option<PartId> {
        match self {
            PartId::Body => None,
            PartId::LeftEar | PartId::RightEar => Some(PartId::Head),
            _ => Some(PartId::Body),
        }
    }

    /// Finds a part from its name.
    pub fn from_name(name: &str) -> Option<PartId> {
        PartId::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// The look of a part of the surface. The mesh stores it in the vertex
/// colour, and the fur shader reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// 1 is mohair fur, 0 is a smooth surface.
    pub fur: f32,
    /// 1 is the pale colour of the felt pads.
    pub pale: f32,
    /// 1 is the dark colour of the thread and the buttons.
    pub dark: f32,
    /// 1 is a glossy surface (the button eyes).
    pub gloss: f32,
}

impl Look {
    pub const FUR: Look = Look::new(1.0, 0.0, 0.0, 0.0);
    pub const FELT: Look = Look::new(0.0, 1.0, 0.0, 0.0);
    pub const BUTTON: Look = Look::new(0.0, 0.0, 1.0, 1.0);

    pub const fn new(fur: f32, pale: f32, dark: f32, gloss: f32) -> Look {
        Look {
            fur,
            pale,
            dark,
            gloss,
        }
    }

    /// The look as four numbers (red, green, blue, alpha of the vertex colour).
    pub fn to_array(self) -> [f32; 4] {
        [self.fur, self.pale, self.dark, self.gloss]
    }
}

/// One simple SDF shape.
#[derive(Clone, Copy, Debug)]
pub enum Sdf {
    /// An ellipsoid. The columns of `basis` are its axes.
    Ellipsoid {
        centre: Vec3,
        radii: Vec3,
        basis: Mat3,
    },
    /// A capsule whose radius changes from `ra` at `a` to `rb` at `b`.
    Cone { a: Vec3, b: Vec3, ra: f32, rb: f32 },
}

impl Sdf {
    pub fn ellipsoid(centre: Vec3, radii: Vec3) -> Sdf {
        Sdf::Ellipsoid {
            centre,
            radii,
            basis: Mat3::IDENTITY,
        }
    }

    /// An ellipsoid whose Z axis points along `facing`.
    pub fn ellipsoid_facing(centre: Vec3, radii: Vec3, facing: Vec3) -> Sdf {
        Sdf::Ellipsoid {
            centre,
            radii,
            basis: basis_facing(facing),
        }
    }

    pub fn cone(a: Vec3, b: Vec3, ra: f32, rb: f32) -> Sdf {
        Sdf::Cone { a, b, ra, rb }
    }

    /// The distance from `p` to the surface. Negative inside.
    pub fn distance(&self, p: Vec3) -> f32 {
        match *self {
            Sdf::Ellipsoid {
                centre,
                radii,
                basis,
            } => {
                // Inigo Quilez's ellipsoid bound.
                let q = basis.transpose() * (p - centre);
                let k0 = (q / radii).length();
                let k1 = (q / (radii * radii)).length();
                if k1 < 1e-9 {
                    -radii.min_element()
                } else {
                    k0 * (k0 - 1.0) / k1
                }
            }
            Sdf::Cone { a, b, ra, rb } => round_cone(p, a, b, ra, rb),
        }
    }

    /// The smallest radius. The mesh cell must be smaller than this.
    fn smallest_radius(&self) -> f32 {
        match *self {
            Sdf::Ellipsoid { radii, .. } => radii.min_element(),
            Sdf::Cone { ra, rb, .. } => ra.min(rb),
        }
    }

    /// A box that holds the shape: (min, max).
    fn bounds(&self) -> (Vec3, Vec3) {
        match *self {
            Sdf::Ellipsoid { centre, radii, .. } => {
                let r = Vec3::splat(radii.max_element());
                (centre - r, centre + r)
            }
            Sdf::Cone { a, b, ra, rb } => {
                let r = Vec3::splat(ra.max(rb));
                (a.min(b) - r, a.max(b) + r)
            }
        }
    }
}

/// Inigo Quilez's exact round cone.
fn round_cone(p: Vec3, a: Vec3, b: Vec3, r1: f32, r2: f32) -> f32 {
    let sign = |x: f32| {
        if x > 0.0 {
            1.0
        } else if x < 0.0 {
            -1.0
        } else {
            0.0
        }
    };
    let ba = b - a;
    let l2 = ba.dot(ba);
    if l2 < 1e-12 {
        return (p - a).length() - r1.max(r2);
    }
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pa = p - a;
    let y = pa.dot(ba);
    let z = y - l2;
    let x2 = (pa * l2 - ba * y).length_squared();
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = sign(rr) * rr * rr * x2;
    if sign(z) * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - r2;
    }
    if sign(y) * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - r1;
    }
    ((x2 * a2 * il2).sqrt() + y * rr) * il2 - r1
}

/// A smooth union of two distances. `k` is the size of the blend in metres.
fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// A smooth cut: the shape `a` without the shape `b`.
fn smooth_cut(a: f32, b: f32, k: f32) -> f32 {
    -smooth_min(-a, b, k)
}

/// An orthonormal basis whose Z axis is `facing`.
pub fn basis_facing(facing: Vec3) -> Mat3 {
    let z = facing.normalize_or(Vec3::Z);
    let helper = if z.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let x = helper.cross(z).normalize();
    let y = z.cross(x);
    Mat3::from_cols(x, y, z)
}

/// A group of shapes that becomes one closed mesh.
#[derive(Clone, Debug)]
pub struct Piece {
    /// The shapes and their looks. The piece is their smooth union.
    pub shapes: Vec<(Sdf, Look)>,
    /// Shapes that are cut out of the union.
    pub cuts: Vec<Sdf>,
    /// The size of the smooth union and the cuts, in metres.
    pub blend: f32,
    /// The size of the mesh cells, if this piece needs its own.
    pub cell: Option<f32>,
}

impl Piece {
    pub fn new(blend: f32) -> Piece {
        Piece {
            shapes: Vec::new(),
            cuts: Vec::new(),
            blend,
            cell: None,
        }
    }

    pub fn fine(mut self, cell: f32) -> Piece {
        self.cell = Some(cell);
        self
    }

    pub fn with(mut self, sdf: Sdf, look: Look) -> Piece {
        self.shapes.push((sdf, look));
        self
    }

    pub fn cut(mut self, sdf: Sdf) -> Piece {
        self.cuts.push(sdf);
        self
    }

    /// The distance from `p` to the surface of the piece.
    pub fn distance(&self, p: Vec3) -> f32 {
        let mut d = f32::MAX;
        for (sdf, _) in &self.shapes {
            d = smooth_min(d, sdf.distance(p), self.blend);
        }
        for cut in &self.cuts {
            d = smooth_cut(d, cut.distance(p), self.blend * 0.5);
        }
        d
    }

    /// The look at `p`: the look of the nearest shape.
    fn look_at(&self, p: Vec3) -> Look {
        let mut best = (f32::MAX, Look::FUR);
        for (sdf, look) in &self.shapes {
            let d = sdf.distance(p);
            if d < best.0 {
                best = (d, *look);
            }
        }
        best.1
    }
}

/// A tube along a path of points, for thread.
#[derive(Clone, Debug)]
pub struct Tube {
    /// The centre line.
    pub points: Vec<Vec3>,
    pub radius: f32,
    /// The look at each point.
    pub looks: Vec<Look>,
}

/// The ring where a part is sewn onto its parent. A tear starts here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seam {
    /// The centre of the ring, in the space of the part.
    pub centre: Vec3,
    /// The axis of the ring, away from the parent.
    pub axis: Vec3,
    /// The mean radius of the ring in metres.
    pub radius: f32,
}

/// The sizes of a bear, in metres at a height of 0.40 m. Later friends can
/// use other values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    /// The height from the soles to the top of the ears. All other sizes
    /// scale with it.
    pub height: f32,
    /// The size of the mesh cells on the fur.
    pub cell: f32,
    /// From the ankle to the hip.
    pub leg: f32,
    /// From the hip to the neck.
    pub torso: f32,
    /// The belly: its radii, and its place over the hip and forward.
    pub belly: [f32; 3],
    pub belly_at: [f32; 2],
    /// The chest: its radii, and its place over the hip and forward.
    pub chest: [f32; 3],
    pub chest_at: [f32; 2],
    /// The hump: its radius, and its place over the hip and forward.
    pub hump: f32,
    pub hump_at: [f32; 2],
    /// The skull: its radii, and its middle over the neck and forward.
    pub skull: [f32; 3],
    pub skull_at: [f32; 2],
    /// The radius of the cheeks (0: none).
    pub cheek: f32,
    /// The snout: its length, its radius at the root and at the tip, how
    /// far it starts below the middle of the skull and how far it drops.
    pub snout: [f32; 5],
    /// The ears: the half width, the depth of the cup, the direction from
    /// the middle of the skull (side, up, forward), how deep they sit.
    pub ear: f32,
    pub ear_cup: f32,
    pub ear_dir: [f32; 3],
    pub ear_sink: f32,
    /// The eyes: the radius, and the direction (side, up, forward).
    pub eye: f32,
    pub eye_dir: [f32; 3],
    /// The nose: half the width and half the height.
    pub nose: [f32; 2],
    /// How low the ends of the mouth are (1 is low, 0 is a wide smile).
    pub mouth: f32,
    /// The arms: the length, the shoulder (side, over the hip), the radius
    /// at the shoulder, the middle and the wrist, how far the wrist curves
    /// forward, and how far the arm stands off to the side.
    pub arm: f32,
    pub shoulder: [f32; 2],
    pub arm_r: [f32; 3],
    pub arm_curve: f32,
    pub arm_out: f32,
    /// The paws: half the width, the thickness and half the length.
    pub paw: [f32; 3],
    /// The legs: the side of the hip, and the radius at the hip, the
    /// middle and the ankle.
    pub hip: f32,
    pub leg_r: [f32; 3],
    /// The feet: half the width, the height and half the length, how far
    /// they reach forward, and how far the toes turn out, in degrees.
    pub foot: [f32; 3],
    pub foot_forward: f32,
    pub splay: f32,
    /// The claws of thread on each paw and foot.
    pub claws: u32,
}

impl Default for Recipe {
    fn default() -> Recipe {
        Recipe {
            height: 0.40,
            cell: 0.0115,
            leg: 0.110,
            torso: 0.118,
            belly: [0.075, 0.066, 0.069],
            belly_at: [0.026, 0.012],
            chest: [0.058, 0.055, 0.053],
            chest_at: [0.076, 0.0],
            hump: 0.031,
            hump_at: [0.082, -0.029],
            skull: [0.069, 0.060, 0.058],
            skull_at: [0.052, 0.010],
            cheek: 0.028,
            snout: [0.036, 0.032, 0.0225, 0.015, 0.005],
            ear: 0.025,
            ear_cup: 0.012,
            ear_dir: [0.82, 0.62, -0.05],
            ear_sink: 0.013,
            eye: 0.0085,
            eye_dir: [0.42, 0.10, 0.90],
            nose: [0.0125, 0.0085],
            mouth: 0.25,
            arm: 0.156,
            shoulder: [0.048, 0.084],
            arm_r: [0.0285, 0.0260, 0.0220],
            arm_curve: 0.030,
            arm_out: 0.018,
            paw: [0.0230, 0.0200, 0.0270],
            hip: 0.038,
            leg_r: [0.037, 0.032, 0.0260],
            foot: [0.0300, 0.0240, 0.0450],
            foot_forward: 0.018,
            splay: 8.0,
            claws: 0,
        }
    }
}

/// The definition of one part, before meshing.
#[derive(Clone, Debug)]
pub struct PartDef {
    pub id: PartId,
    /// The joint of the part, in bear space. The part turns around it.
    pub joint: Vec3,
    pub pieces: Vec<Piece>,
    pub tubes: Vec<Tube>,
    /// The seam ring, in the space of the part (relative to the joint).
    pub seam: Option<Seam>,
    /// A point that the animation uses, in bear space. For a leg, it is
    /// the middle of the sole. For an arm, it is the paw. For the body,
    /// it is the centre of the hump. For other parts, it is the joint.
    pub tip: Vec3,
}

/// The mesh of one part, ready for Godot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartMesh {
    /// Positions relative to the joint of the part.
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// The look of each vertex: fur, pale, dark, gloss.
    pub looks: Vec<[f32; 4]>,
    /// Three indices for each triangle, clockwise seen from outside
    /// (the front face in Godot).
    pub indices: Vec<u32>,
}

impl PartMesh {
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    fn append(&mut self, other: PartMesh) {
        let offset = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.looks.extend(other.looks);
        self.indices
            .extend(other.indices.iter().map(|i| i + offset));
    }
}

/// A finished part: its joint, its mesh and its seam.
#[derive(Clone, Debug)]
pub struct Part {
    pub id: PartId,
    /// The joint in bear space.
    pub joint: Vec3,
    pub mesh: PartMesh,
    pub seam: Option<Seam>,
    /// The animation point of the part in bear space (see `PartDef`).
    pub tip: Vec3,
}

/// Finds the surface along a ray that starts inside the shape.
pub fn surface_along(distance: &dyn Fn(Vec3) -> f32, from: Vec3, dir: Vec3) -> Vec3 {
    let dir = dir.normalize_or(Vec3::Y);
    let (mut inside, mut outside) = (0.0_f32, 0.25_f32);
    for _ in 0..40 {
        let mid = 0.5 * (inside + outside);
        if distance(from + dir * mid) < 0.0 {
            inside = mid;
        } else {
            outside = mid;
        }
    }
    from + dir * outside
}

/// The outward normal of a field at `p`, from central differences.
pub fn gradient(distance: &dyn Fn(Vec3) -> f32, p: Vec3) -> Vec3 {
    let e = 1e-4;
    Vec3::new(
        distance(p + Vec3::X * e) - distance(p - Vec3::X * e),
        distance(p + Vec3::Y * e) - distance(p - Vec3::Y * e),
        distance(p + Vec3::Z * e) - distance(p - Vec3::Z * e),
    )
    .normalize_or(Vec3::Y)
}

/// Moves a point onto the surface of a field.
pub fn project(distance: &dyn Fn(Vec3) -> f32, mut p: Vec3) -> Vec3 {
    for _ in 0..6 {
        p -= gradient(distance, p) * distance(p);
    }
    p
}

const THREAD: Look = Look::new(0.0, 0.0, 1.0, 0.10);

/// A thread that lies on a field, through some points near it.
fn thread_on(distance: &dyn Fn(Vec3) -> f32, points: &[Vec3], radius: f32, lift: f32) -> Tube {
    let mut path = Vec::new();
    for pair in points.windows(2) {
        for i in 0..5 {
            path.push(pair[0].lerp(pair[1], i as f32 / 5.0));
        }
    }
    path.push(*points.last().unwrap_or(&Vec3::ZERO));
    let points: Vec<Vec3> = path
        .into_iter()
        .map(|p| {
            let on = project(distance, p);
            on + gradient(distance, on) * lift
        })
        .collect();
    Tube {
        looks: vec![THREAD; points.len()],
        points,
        radius,
    }
}

/// Makes the definitions of the eight parts from a recipe.
pub fn define(p: &Recipe) -> Vec<PartDef> {
    let v = Vec3::new;
    let ankle_y = 0.026;
    let hip_y = ankle_y + p.leg;
    let neck = v(0.0, hip_y + p.torso, 0.004);
    let at = |place: [f32; 2]| v(0.0, hip_y + place[0], place[1]);
    let radii = |r: [f32; 3]| v(r[0], r[1], r[2]);
    let mut parts = Vec::new();

    // The body.
    let body = Piece::new(0.045)
        .with(Sdf::ellipsoid(at(p.belly_at), radii(p.belly)), Look::FUR)
        .with(Sdf::ellipsoid(at(p.chest_at), radii(p.chest)), Look::FUR)
        .with(
            Sdf::ellipsoid(at(p.hump_at), v(1.12, 1.0, 1.0) * p.hump),
            Look::FUR,
        );
    parts.push(PartDef {
        id: PartId::Body,
        joint: v(0.0, hip_y + 0.06, 0.0),
        pieces: vec![body],
        tubes: Vec::new(),
        seam: None,
        tip: at(p.hump_at),
    });

    // The head.
    let head_c = neck + v(0.0, p.skull_at[0], p.skull_at[1]);
    let [snout_len, snout_ra, snout_rb, snout_low, snout_drop] = p.snout;
    let snout_a = head_c + v(0.0, -snout_low, 0.45 * p.skull[2]);
    let snout_b = snout_a + v(0.0, -snout_drop, snout_len);
    let mut skull = Piece::new(0.024)
        .with(Sdf::ellipsoid(head_c, radii(p.skull)), Look::FUR)
        .with(
            Sdf::cone(snout_a, snout_b, snout_ra, snout_rb),
            Look::new(1.0, 0.35, 0.0, 0.0),
        );
    if p.cheek > 0.0 {
        for side in [-1.0_f32, 1.0] {
            skull = skull.with(
                Sdf::ellipsoid(
                    head_c
                        + v(
                            0.62 * p.skull[0] * side,
                            -0.42 * p.skull[1],
                            0.30 * p.skull[2],
                        ),
                    Vec3::splat(p.cheek),
                ),
                Look::FUR,
            );
        }
    }
    let skull_d = |q: Vec3| skull.distance(q);
    let mut pieces = Vec::new();
    for side in [-1.0_f32, 1.0] {
        let dir = v(p.eye_dir[0] * side, p.eye_dir[1], p.eye_dir[2]);
        let on = surface_along(&skull_d, head_c, dir);
        let n = gradient(&skull_d, on);
        // A boot button: nearly half a ball on the fur.
        pieces.push(
            Piece::new(0.0)
                .with(
                    Sdf::ellipsoid_facing(on, v(1.0, 1.0, 0.72) * p.eye, n),
                    Look::BUTTON,
                )
                .fine(p.eye * 0.32),
        );
    }
    let tip = surface_along(&skull_d, snout_b, v(0.0, 0.42, 1.0));
    let n = gradient(&skull_d, tip);
    let nose = Piece::new(0.004)
        .with(
            Sdf::ellipsoid_facing(tip - n * 0.0022, v(p.nose[0], p.nose[1], 0.0052), n),
            THREAD,
        )
        .with(
            // The lower point of the nose.
            Sdf::ellipsoid_facing(
                tip - n * 0.0022 - basis_facing(n).y_axis * p.nose[1] * 0.62,
                v(p.nose[0] * 0.45, p.nose[1] * 0.62, 0.0048),
                n,
            ),
            THREAD,
        )
        .fine(0.0028);
    let nose_d = |q: Vec3| nose.distance(q);
    let mut tubes = Vec::new();
    // The nose is stitched: threads side by side, from the top to the bottom.
    let basis = basis_facing(n);
    let stitches = 7;
    for i in 0..stitches {
        let s = (i as f32 + 0.5) / stitches as f32 * 2.0 - 1.0;
        let x = basis.x_axis * s * p.nose[0] * 0.92;
        let h = p.nose[1] * (1.0 - s * s * 0.75).max(0.1).sqrt();
        let low = h * (1.0 + 0.45 * (1.0 - s.abs()));
        let mut thread = thread_on(
            &nose_d,
            &[
                tip + x + basis.y_axis * h * 0.96,
                tip + x + n * 0.002,
                tip + x - basis.y_axis * low * 0.98,
            ],
            p.nose[0] * 0.13,
            0.0005,
        );
        thread.looks.fill(Look::new(0.0, 0.0, 0.93, 0.30));
        tubes.push(thread);
    }
    // The mouth: one thread down from the nose, then an upside-down V.
    let rb = snout_rb;
    let short = 0.0005;
    let mid = snout_b + v(0.0, -0.92 * rb, 0.42 * rb);
    let under = snout_b + v(0.0, -0.45 * rb, 0.90 * rb);
    tubes.push(thread_on(&skull_d, &[under, mid], 0.0011, short));
    for side in [-1.0_f32, 1.0] {
        let bend = snout_b + v(0.50 * rb * side, -rb, 0.05 * rb);
        let end = snout_b + v(0.86 * rb * side, -p.mouth * rb, -0.55 * rb);
        tubes.push(thread_on(&skull_d, &[mid, bend, end], 0.0011, short));
    }
    pieces.push(nose.clone());
    pieces.insert(0, skull.clone());
    parts.push(PartDef {
        id: PartId::Head,
        joint: neck,
        pieces,
        tubes,
        seam: Some(Seam {
            centre: v(0.0, 0.010, 0.0),
            axis: Vec3::Y,
            radius: 0.036,
        }),
        tip: neck,
    });

    // The ears.
    for (id, side) in [(PartId::LeftEar, 1.0_f32), (PartId::RightEar, -1.0)] {
        let dir = v(p.ear_dir[0] * side, p.ear_dir[1], p.ear_dir[2]);
        let base = surface_along(&skull_d, head_c, dir);
        let out = gradient(&skull_d, base);
        let centre = base + out * (p.ear * 0.95 - p.ear_sink);
        let face = v(0.32 * side, 0.12, 1.0);
        let mut ear = Piece::new(0.005).with(
            Sdf::ellipsoid_facing(centre, v(p.ear, p.ear * 0.96, 0.0105), face),
            Look::FUR,
        );
        let f = face.normalize();
        ear = ear
            .cut(Sdf::ellipsoid_facing(
                centre + f * (0.0125 + p.ear * 0.42 - p.ear_cup * 0.35),
                v(p.ear * 0.78, p.ear * 0.76, p.ear * 0.55),
                face,
            ))
            .fine(0.0062);
        parts.push(PartDef {
            id,
            joint: base,
            pieces: vec![ear],
            tubes: Vec::new(),
            seam: Some(Seam {
                centre: Vec3::ZERO,
                axis: out,
                radius: p.ear * 0.8,
            }),
            tip: base,
        });
    }

    // The arms.
    for (id, side) in [(PartId::LeftArm, 1.0_f32), (PartId::RightArm, -1.0)] {
        let shoulder = v(p.shoulder[0] * side, hip_y + p.shoulder[1], 0.0);
        let s = |x: f32, y: f32, z: f32| shoulder + v(x * side, y, z);
        let len = p.arm - p.paw[2] * 0.55;
        let top = s(0.005, -0.009, 0.0);
        let elbow = s(0.012 + p.arm_out * 0.75, -len * 0.50, -0.002);
        let wrist = s(0.010 + p.arm_out, -len * 0.86, p.arm_curve * 0.55);
        // The paw bends forward, as a spoon.
        let paw_c = s(0.009 + p.arm_out, -len, p.arm_curve);
        let paw_dir = (paw_c - wrist).normalize_or(-Vec3::Y);
        let arm = Piece::new(0.018)
            .with(Sdf::cone(top, elbow, p.arm_r[0], p.arm_r[1]), Look::FUR)
            .with(Sdf::cone(elbow, wrist, p.arm_r[1], p.arm_r[2]), Look::FUR)
            .with(
                Sdf::ellipsoid_facing(paw_c, v(p.paw[1], p.paw[0], p.paw[2]), paw_dir),
                Look::FUR,
            );
        let arm_d = |q: Vec3| arm.distance(q);
        // The felt pad looks to the body and forward.
        let pad_dir = v(-0.80 * side, -0.05, 0.60);
        let pad_at = surface_along(&arm_d, paw_c + paw_dir * 0.004, pad_dir);
        let pad_n = gradient(&arm_d, pad_at);
        let along = (paw_dir - pad_n * paw_dir.dot(pad_n)).normalize_or(Vec3::Y);
        let pad_r = v(p.paw[0] * 0.70, p.paw[2] * 0.74, 0.011);
        let pad = Piece::new(0.0).with(
            Sdf::Ellipsoid {
                centre: pad_at - pad_n * (pad_r.z - 0.0019),
                radii: pad_r,
                basis: Mat3::from_cols(along.cross(pad_n), along, pad_n),
            },
            Look::FELT,
        );
        let mut tubes = Vec::new();
        let across = along.cross(pad_n).normalize_or(Vec3::X);
        for c in 0..p.claws {
            let t = (c as f32 + 0.5) / p.claws as f32 * 2.0 - 1.0;
            let end = paw_c + paw_dir * p.paw[2] + across * t * p.paw[0] * 0.72;
            let a = end - pad_n * 0.001;
            let b = end - pad_n * 0.008 - paw_dir * 0.007;
            tubes.push(thread_on(&arm_d, &[a, b], 0.0011, 0.0004));
        }
        parts.push(PartDef {
            id,
            joint: shoulder,
            pieces: vec![arm, pad],
            tubes,
            seam: Some(Seam {
                centre: v(0.010 * side, -0.036, 0.0),
                axis: (shoulder - elbow).normalize(),
                radius: p.arm_r[0] * 0.95,
            }),
            tip: paw_c + paw_dir * p.paw[2] * 0.6,
        });
    }

    // The legs.
    for (id, side) in [(PartId::LeftLeg, 1.0_f32), (PartId::RightLeg, -1.0)] {
        let hip = v(p.hip * side, hip_y, 0.0);
        let ankle = v((p.hip + 0.004) * side, ankle_y + 0.004, 0.0);
        let knee = hip.lerp(ankle, 0.52) + v(0.002 * side, 0.0, 0.003);
        let (sin, cos) = (p.splay.to_radians() * side).sin_cos();
        let toes = v(sin, 0.0, cos);
        let foot_c = v(ankle.x, p.foot[1] + 0.001, 0.0) + toes * p.foot_forward;
        let across = v(cos, 0.0, -sin);
        let leg = Piece::new(0.020)
            .with(
                Sdf::cone(hip + v(0.0, 0.008, 0.0), knee, p.leg_r[0], p.leg_r[1]),
                Look::FUR,
            )
            .with(Sdf::cone(knee, ankle, p.leg_r[1], p.leg_r[2]), Look::FUR)
            .with(
                Sdf::Ellipsoid {
                    centre: foot_c,
                    radii: radii(p.foot),
                    basis: Mat3::from_cols(across, Vec3::Y, toes),
                },
                Look::FUR,
            );
        let leg_d = |q: Vec3| leg.distance(q);
        let sole = surface_along(&leg_d, foot_c, -Vec3::Y);
        let pad_r = v(p.foot[0] * 0.80, p.foot[2] * 0.80, 0.014);
        let pad = Piece::new(0.0).with(
            Sdf::Ellipsoid {
                centre: sole + Vec3::Y * (pad_r.z - 0.0019),
                radii: pad_r,
                basis: Mat3::from_cols(across, toes, -Vec3::Y),
            },
            Look::FELT,
        );
        let mut tubes = Vec::new();
        for c in 0..p.claws {
            let t = (c as f32 + 0.5) / p.claws as f32 * 2.0 - 1.0;
            let end = foot_c + toes * p.foot[2] * 0.97 + across * t * p.foot[0] * 0.74;
            let a = end - Vec3::Y * 0.001;
            let b = end + Vec3::Y * 0.010 - toes * 0.010;
            tubes.push(thread_on(&leg_d, &[a, b], 0.0011, 0.0004));
        }
        parts.push(PartDef {
            id,
            joint: hip,
            pieces: vec![leg, pad],
            tubes,
            seam: Some(Seam {
                centre: v(0.0, -0.030, 0.0),
                axis: -Vec3::Y,
                radius: p.leg_r[0] * 0.92,
            }),
            tip: v(sole.x, sole.y, 0.012),
        });
    }
    // Scale all parts to the height of the recipe.
    let k = p.height / 0.40;
    if (k - 1.0).abs() > 1e-6 {
        for part in &mut parts {
            scale_part(part, k);
        }
    }
    parts
}

/// The surface of one part, for things that lie on the bear (a rope, a
/// strap). All positions are in the space of the part: its origin is the
/// joint, as in the `MeshInstance3D` of the part. So a thing that is a
/// child of that node moves with the part.
#[derive(Clone, Debug)]
pub struct Skin {
    joint: Vec3,
    pieces: Vec<Piece>,
}

/// A point on a skin, and the direction away from the bear there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinPoint {
    pub at: Vec3,
    pub out: Vec3,
}

#[allow(dead_code)] // The rope is not in the game yet.
impl Skin {
    pub fn new(def: &PartDef) -> Skin {
        Skin {
            joint: def.joint,
            pieces: def.pieces.clone(),
        }
    }

    /// The distance from `p` to the surface. Negative inside.
    pub fn distance(&self, p: Vec3) -> f32 {
        let p = p + self.joint;
        self.pieces
            .iter()
            .map(|piece| piece.distance(p))
            .fold(f32::MAX, f32::min)
    }

    /// The point of the surface nearest to `p`, moved out by `gap` metres.
    pub fn nearest(&self, p: Vec3, gap: f32) -> SkinPoint {
        let field = |q: Vec3| self.distance(q);
        let on = project(&field, p);
        let out = gradient(&field, on);
        SkinPoint {
            at: on + out * gap,
            out,
        }
    }

    /// The surface that a ray from `from` (a point inside) along `dir`
    /// comes to, moved out by `gap` metres.
    pub fn along(&self, from: Vec3, dir: Vec3, gap: f32) -> SkinPoint {
        let field = |q: Vec3| self.distance(q);
        let on = surface_along(&field, from, dir);
        let out = gradient(&field, on);
        SkinPoint {
            at: on + out * gap,
            out,
        }
    }

    /// A closed loop around the part, as a strap lies on it: the line where
    /// a plane cuts the surface. `centre` is a point inside, `axis` is the
    /// direction across the plane. The loop has `count` points.
    pub fn loop_around(&self, centre: Vec3, axis: Vec3, gap: f32, count: usize) -> Vec<SkinPoint> {
        let basis = basis_facing(axis);
        (0..count)
            .map(|i| {
                let angle = i as f32 / count as f32 * std::f32::consts::TAU;
                let (sin, cos) = detmath::sin_cos(angle);
                self.along(centre, basis.x_axis * cos + basis.y_axis * sin, gap)
            })
            .collect()
    }
}

fn scale_part(part: &mut PartDef, k: f32) {
    part.joint *= k;
    part.tip *= k;
    for piece in &mut part.pieces {
        piece.blend *= k;
        for (sdf, _) in &mut piece.shapes {
            scale_sdf(sdf, k);
        }
        for sdf in &mut piece.cuts {
            scale_sdf(sdf, k);
        }
    }
    for tube in &mut part.tubes {
        tube.radius *= k;
        for p in &mut tube.points {
            *p *= k;
        }
    }
    if let Some(seam) = &mut part.seam {
        seam.centre *= k;
        seam.radius *= k;
    }
}

fn scale_sdf(sdf: &mut Sdf, k: f32) {
    match sdf {
        Sdf::Ellipsoid { centre, radii, .. } => {
            *centre *= k;
            *radii *= k;
        }
        Sdf::Cone { a, b, ra, rb } => {
            *a *= k;
            *b *= k;
            *ra *= k;
            *rb *= k;
        }
    }
}

/// The largest grid side of one piece. It limits the time and the triangles.
const MAX_GRID: u32 = 96;

/// Meshes one piece with Surface Nets. The positions are in bear space.
fn mesh_piece(piece: &Piece, base_cell: f32) -> PartMesh {
    let smallest = piece
        .shapes
        .iter()
        .map(|(s, _)| s.smallest_radius())
        .fold(f32::MAX, f32::min);
    // At least 1.8 cells in the smallest radius, so the shape does not vanish.
    let mut cell = base_cell.min(smallest / 1.8).max(0.0008);
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for (sdf, _) in &piece.shapes {
        let (a, b) = sdf.bounds();
        lo = lo.min(a);
        hi = hi.max(b);
    }
    let size = hi - lo;
    if size.max_element() / cell > (MAX_GRID - 4) as f32 {
        cell = size.max_element() / (MAX_GRID - 4) as f32;
    }
    // Two empty cells on each side keep the mesh closed.
    let lo = lo - Vec3::splat(cell * 2.0);
    let dims = ((size / cell).ceil() + 5.0)
        .as_uvec3()
        .min(glam::UVec3::splat(MAX_GRID));
    let shape = RuntimeShape::<u32, 3>::new([dims.x, dims.y, dims.z]);
    let mut field = vec![1.0_f32; shape.usize()];
    for (i, value) in field.iter_mut().enumerate() {
        let [x, y, z] = shape.delinearize(i as u32);
        let p = lo + Vec3::new(x as f32, y as f32, z as f32) * cell;
        // Surface Nets works in cells, so the field is in cells too.
        *value = piece.distance(p) / cell;
    }
    let mut buffer = SurfaceNetsBuffer::default();
    surface_nets(
        &field,
        &shape,
        [0; 3],
        [dims.x - 1, dims.y - 1, dims.z - 1],
        &mut buffer,
    );

    let mut mesh = PartMesh::default();
    for (p, n) in buffer.positions.iter().zip(&buffer.normals) {
        let world = lo + Vec3::from_array(*p) * cell;
        mesh.positions.push(world.to_array());
        mesh.normals
            .push(Vec3::from_array(*n).normalize_or(Vec3::Y).to_array());
        mesh.looks.push(piece.look_at(world).to_array());
    }
    // Surface Nets gives counter-clockwise triangles. Godot wants
    // clockwise front faces, so swap two corners of each triangle.
    for tri in buffer.indices.chunks_exact(3) {
        mesh.indices.extend([tri[0], tri[2], tri[1]]);
    }
    mesh
}

/// The number of sides of a tube.
const TUBE_SIDES: usize = 5;

/// Makes the mesh of a tube. The positions are in bear space.
fn mesh_tube(tube: &Tube) -> PartMesh {
    let mut mesh = PartMesh::default();
    let n = tube.points.len();
    if n < 2 {
        return mesh;
    }
    let mut ring_starts = Vec::with_capacity(n);
    for i in 0..n {
        let prev = if i > 0 {
            tube.points[i - 1]
        } else {
            tube.points[i]
        };
        let next = if i + 1 < n {
            tube.points[i + 1]
        } else {
            tube.points[i]
        };
        let basis = basis_facing(next - prev);
        ring_starts.push(mesh.positions.len() as u32);
        for s in 0..TUBE_SIDES {
            let angle = s as f32 / TUBE_SIDES as f32 * std::f32::consts::TAU;
            let (sin, cos) = detmath::sin_cos(angle);
            let dir = basis.x_axis * cos + basis.y_axis * sin;
            mesh.positions
                .push((tube.points[i] + dir * tube.radius).to_array());
            mesh.normals.push(dir.to_array());
            mesh.looks.push(tube.looks[i].to_array());
        }
    }
    let segments = n - 1;
    let sides = TUBE_SIDES as u32;
    for i in 0..segments {
        let a = ring_starts[i];
        let b = ring_starts[i + 1];
        for s in 0..sides {
            let t = (s + 1) % sides;
            // Clockwise seen from outside.
            mesh.indices
                .extend([a + s, b + s, a + t, b + s, b + t, a + t]);
        }
    }
    // Close the two ends with a fan.
    for (start, flip) in [(ring_starts[0], true), (ring_starts[n - 1], false)] {
        for s in 1..sides - 1 {
            if flip {
                mesh.indices.extend([start, start + s, start + s + 1]);
            } else {
                mesh.indices.extend([start, start + s + 1, start + s]);
            }
        }
    }
    mesh
}

/// Removes the triangles that are deep inside an other piece of the
/// same part. Nobody sees them. Also removes the unused vertices.
fn cull_hidden(mesh: PartMesh, others: &[&Piece], margin: f32) -> PartMesh {
    if others.is_empty() {
        return mesh;
    }
    let hidden: Vec<bool> = mesh
        .positions
        .iter()
        .map(|p| {
            let p = Vec3::from_array(*p);
            others.iter().any(|o| o.distance(p) < -margin)
        })
        .collect();
    let mut out = PartMesh::default();
    let mut remap = vec![u32::MAX; mesh.positions.len()];
    for tri in mesh.indices.chunks_exact(3) {
        if tri.iter().all(|&i| hidden[i as usize]) {
            continue;
        }
        for &i in tri {
            let i = i as usize;
            if remap[i] == u32::MAX {
                remap[i] = out.positions.len() as u32;
                out.positions.push(mesh.positions[i]);
                out.normals.push(mesh.normals[i]);
                out.looks.push(mesh.looks[i]);
            }
            out.indices.push(remap[i]);
        }
    }
    out
}

/// Meshes one part. The positions of the result are relative to the joint.
pub fn mesh_part(def: &PartDef, cell: f32) -> Part {
    let mut mesh = PartMesh::default();
    for (i, piece) in def.pieces.iter().enumerate() {
        let others: Vec<&Piece> = def
            .pieces
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, p)| p)
            .collect();
        let piece_mesh = mesh_piece(piece, piece.cell.unwrap_or(cell));
        mesh.append(cull_hidden(piece_mesh, &others, 0.0015));
    }
    for tube in &def.tubes {
        mesh.append(mesh_tube(tube));
    }
    for p in &mut mesh.positions {
        *p = (Vec3::from_array(*p) - def.joint).to_array();
    }
    Part {
        id: def.id,
        joint: def.joint,
        mesh,
        seam: def.seam,
        tip: def.tip,
    }
}

/// Makes all parts of a bear.
pub fn build(recipe: &Recipe) -> Vec<Part> {
    let cell = recipe.cell * recipe.height / 0.40;
    let defs = define(recipe);
    defs.iter()
        .map(|def| {
            let mut part = mesh_part(def, cell);
            smooth(def, &mut part);
            shade_folds(def, &defs, &mut part);
            part
        })
        .collect()
}

/// Moves the points of the pieces onto the true surface and takes the
/// normals from the field. The threads stay.
fn smooth(def: &PartDef, part: &mut Part) {
    let mesh = &mut part.mesh;
    for (i, pos) in mesh.positions.iter_mut().enumerate() {
        let at = Vec3::from_array(*pos) + def.joint;
        // The threads come after the pieces. A point of a piece is near
        // the surface of its piece.
        let look = mesh.looks[i];
        let near = def
            .pieces
            .iter()
            .filter(|piece| piece.shapes.iter().any(|(_, l)| l.to_array() == look))
            .map(|piece| (piece, piece.distance(at)))
            .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        let Some((piece, d)) = near else {
            continue;
        };
        if d.abs() > 0.004 {
            continue;
        }
        let field = |q: Vec3| piece.distance(q);
        let on = project(&field, at);
        if on.distance(at) < 0.006 {
            *pos = (on - def.joint).to_array();
            mesh.normals[i] = gradient(&field, on).to_array();
        }
    }
}

/// Makes the fur darker in the folds: between the snout and the head, in
/// the cup of an ear, where the foot meets the leg, and at the neck. The
/// field tells how much room there is above each point. The shade goes into
/// the "dark" of the look, so it costs nothing to draw.
fn shade_folds(def: &PartDef, all: &[PartDef], part: &mut Part) {
    // The head and the body stay together. The limbs move too much.
    let near: Vec<&PartDef> = all
        .iter()
        .filter(|d| match def.id {
            PartId::Body => matches!(d.id, PartId::Body | PartId::Head),
            PartId::Head => d.id != PartId::Body && d.joint.y >= def.joint.y,
            id => {
                d.id == id
                    || (matches!(id, PartId::LeftEar | PartId::RightEar) && d.id == PartId::Head)
            }
        })
        .collect();
    let field = |q: Vec3| {
        near.iter()
            .flat_map(|d| &d.pieces)
            .map(|p| p.distance(q))
            .fold(f32::MAX, f32::min)
    };
    let mesh = &mut part.mesh;
    for i in 0..mesh.positions.len() {
        if mesh.looks[i][2] > 0.0 {
            continue;
        }
        let at = Vec3::from_array(mesh.positions[i]) + def.joint;
        let n = Vec3::from_array(mesh.normals[i]);
        let mut closed = 0.0;
        for (step, weight) in [(0.006, 0.35), (0.015, 0.35), (0.035, 0.30)] {
            closed += weight * ((step - field(at + n * step)) / step).clamp(0.0, 1.0);
        }
        mesh.looks[i][2] = 0.60 * closed;
    }
}

/// Makes the fur texture: short, uneven mohair fibres that tile.
///
/// The result has `size * size` pixels with four bytes each:
/// - red: the brightness of the fibres
/// - green: tufts, a little larger than the fibres
/// - blue: worn places, where the fur is thin
/// - alpha: the gaps between the fibres (dark is a gap)
pub fn fur_texture(size: usize, seed: u32) -> Vec<u8> {
    let n = size.max(8);
    let mut fibres = vec![0.35_f32; n * n];
    let mut gaps = vec![0.0_f32; n * n];
    let wrap = |x: i32| x.rem_euclid(n as i32) as usize;
    let count = n * n / 10;
    for f in 0..count as i32 {
        let rand = |k: i32| hash01(f, k, seed);
        let (x0, y0) = (rand(0) * n as f32, rand(1) * n as f32);
        // The fibres lie mostly in one direction, as on a worn bear.
        let angle = 1.1 + (rand(2) - 0.5) * 1.3;
        let (sin, cos) = detmath::sin_cos(angle);
        let length = 4.0 + rand(3) * 8.0;
        let bright = 0.55 + rand(4) * 0.45;
        let steps = length as i32 * 2;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let (x, y) = (x0 + cos * length * t, y0 + sin * length * t);
            let i = wrap(y as i32) * n + wrap(x as i32);
            // The fibre is a little darker at its root.
            let v = bright * (0.75 + 0.25 * t);
            fibres[i] = fibres[i].max(v);
            gaps[i] = 1.0;
        }
    }
    // Tileable value noise for the tufts and the worn places.
    let value_noise = |x: usize, y: usize, cells: usize, salt: u32| {
        let c = (n / cells).max(1) as f32;
        let (fx, fy) = (x as f32 / c, y as f32 / c);
        let (ix, iy) = (fx.floor() as i32, fy.floor() as i32);
        let (tx, ty) = (fx - ix as f32, fy - iy as f32);
        let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
        let m = cells as i32;
        let h = |a: i32, b: i32| hash01(a.rem_euclid(m), b.rem_euclid(m), seed ^ salt);
        let top = h(ix, iy) + (h(ix + 1, iy) - h(ix, iy)) * sx;
        let bottom = h(ix, iy + 1) + (h(ix + 1, iy + 1) - h(ix, iy + 1)) * sx;
        top + (bottom - top) * sy
    };
    let mut out = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let tuft = value_noise(x, y, 16, 0x7f4a_7c15);
            let worn = detmath::smoothstep(0.55, 0.8, value_noise(x, y, 4, 0x2c1b_3c6d));
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            out.extend([
                byte(fibres[i]),
                byte(tuft),
                byte(worn),
                byte(0.4 + 0.6 * gaps[i]),
            ]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(parts: &[Part]) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for part in parts {
            for p in &part.mesh.positions {
                let p = Vec3::from_array(*p) + part.joint;
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        (lo, hi)
    }

    #[test]
    fn the_bear_is_about_40_cm_tall() {
        let parts = build(&Recipe::default());
        let (lo, hi) = bounds(&parts);
        let height = hi.y - lo.y;
        assert!((0.37..=0.42).contains(&height), "height {height}");
        assert!(lo.y > -0.01, "the soles are near the ground: {}", lo.y);
        // The bear is symmetric from left to right.
        assert!((lo.x + hi.x).abs() < 0.005, "{lo} {hi}");
    }

    #[test]
    fn each_part_has_a_mesh_and_a_small_triangle_count() {
        let parts = build(&Recipe::default());
        assert_eq!(parts.len(), PartId::ALL.len());
        let mut total = 0;
        for part in &parts {
            let m = &part.mesh;
            assert!(m.triangles() > 20, "{:?}", part.id);
            assert_eq!(m.positions.len(), m.normals.len());
            assert_eq!(m.positions.len(), m.looks.len());
            assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
            total += m.triangles();
        }
        // The R15 detail budget: a few thousand triangles for the player.
        assert!(total < 12_000, "{total} triangles");
    }

    #[test]
    fn the_triangles_face_outward_in_godot_order() {
        let parts = build(&Recipe::default());
        for part in &parts {
            let m = &part.mesh;
            let mut agree = 0;
            for tri in m.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from_array(m.positions[tri[k] as usize]));
                let n = Vec3::from_array(m.normals[tri[0] as usize]);
                // Clockwise seen from outside: the cross product points in.
                if (b - a).cross(c - a).dot(n) < 0.0 {
                    agree += 1;
                }
            }
            let part_agree = agree as f32 / m.triangles() as f32;
            assert!(part_agree > 0.97, "{:?}: {part_agree}", part.id);
        }
    }

    #[test]
    fn the_arms_reach_past_the_hips() {
        let parts = build(&Recipe::default());
        let lowest = |id: PartId| {
            let part = parts.iter().find(|p| p.id == id).unwrap();
            part.mesh
                .positions
                .iter()
                .map(|p| p[1] + part.joint.y)
                .fold(f32::MAX, f32::min)
        };
        let hip = parts
            .iter()
            .find(|p| p.id == PartId::LeftLeg)
            .unwrap()
            .joint
            .y;
        assert!(lowest(PartId::LeftArm) < hip - 0.01);
        assert!(lowest(PartId::RightArm) < hip - 0.01);
    }

    #[test]
    fn the_same_recipe_gives_the_same_bear() {
        let a = build(&Recipe::default());
        let b = build(&Recipe::default());
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.mesh, b.mesh);
        }
    }

    #[test]
    fn a_smaller_recipe_scales_the_bear() {
        let small = Recipe {
            height: 0.2,
            ..Recipe::default()
        };
        let (lo, hi) = bounds(&build(&small));
        let height = hi.y - lo.y;
        assert!((0.18..=0.21).contains(&height), "height {height}");
    }

    #[test]
    fn the_seams_sit_on_the_surface() {
        let defs = define(&Recipe::default());
        for def in &defs {
            let Some(seam) = def.seam else {
                assert_eq!(def.id, PartId::Body);
                continue;
            };
            assert!((seam.axis.length() - 1.0).abs() < 1e-4);
            assert!((0.01..0.05).contains(&seam.radius), "{:?}", def.id);
        }
    }

    /// Prints the sizes. Run it with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_the_sizes() {
        for part in build(&Recipe::default()) {
            let (lo, hi) = bounds(std::slice::from_ref(&part));
            println!(
                "{:?}: {} triangles, joint {:.4}, tip {:.4}, reach {:.4}, box {:.3} to {:.3}",
                part.id,
                part.mesh.triangles(),
                part.joint,
                part.tip,
                part.joint.distance(part.tip),
                lo,
                hi
            );
        }
    }

    #[test]
    fn a_strap_lies_on_the_body() {
        let defs = define(&Recipe::default());
        let skin = Skin::new(&defs[0]);
        // From the right shoulder down to the left side.
        let strap = skin.loop_around(Vec3::ZERO, Vec3::new(0.7, 0.7, 0.0), 0.004, 32);
        assert_eq!(strap.len(), 32);
        for (i, p) in strap.iter().enumerate() {
            assert!((skin.distance(p.at) - 0.004).abs() < 0.0015, "{i}: {p:?}");
            assert!((p.out.length() - 1.0).abs() < 1e-3);
            let next = strap[(i + 1) % strap.len()].at;
            assert!(p.at.distance(next) < 0.03, "{i}: a gap");
        }
        let chest = skin.nearest(Vec3::new(0.0, 0.0, 0.2), 0.0);
        assert!(chest.out.z > 0.9 && skin.distance(chest.at).abs() < 1e-3);
    }

    #[test]
    fn the_round_cone_is_a_capsule_with_equal_radii() {
        let (a, b) = (Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0));
        let d = round_cone(Vec3::new(0.5, 0.5, 0.0), a, b, 0.2, 0.2);
        assert!((d - 0.3).abs() < 1e-5);
        let d = round_cone(Vec3::new(0.0, 1.5, 0.0), a, b, 0.2, 0.2);
        assert!((d - 0.3).abs() < 1e-5);
    }

    #[test]
    fn the_fur_texture_tiles_and_repeats() {
        let a = fur_texture(64, 3);
        assert_eq!(a.len(), 64 * 64 * 4);
        assert_eq!(a, fur_texture(64, 3));
        assert_ne!(a, fur_texture(64, 4));
        let mean = a.iter().step_by(4).map(|&v| v as f32).sum::<f32>() / (64.0 * 64.0);
        assert!((90.0..220.0).contains(&mean), "mean {mean}");
    }

    #[test]
    fn part_names_round_trip() {
        for id in PartId::ALL {
            assert_eq!(PartId::from_name(id.name()), Some(id));
            if let Some(parent) = id.parent() {
                let order = |p| PartId::ALL.iter().position(|&q| q == p);
                assert!(order(parent) < order(id));
            }
        }
    }
}

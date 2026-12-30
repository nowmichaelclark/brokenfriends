//! Other bodies for the bear, to compare with the bear of today.
//!
//! Status: an exploration (Mikey, 2026-12-30: "It's possible the bear itself
//! also needs a redesign"). The game uses `bear_shape` unless the command
//! line has `--bf-bear-look=NAME`. The names: `refined` (the same bear with
//! its faults repaired), `mohair` (closer to a real bear of 1905, with
//! long fur) and `round` (a younger, rounder bear). `+bend` after a name
//! gives limbs that bend, a mock-up of knees and elbows (`mohair+bend`).
//!
//! The parts, the joints and the seams are the same eight as in
//! `bear_shape`, so the animation, the tears and the ragdoll work with no
//! change. The differences in the making:
//! - The points of the mesh move onto the true surface, and the normals
//!   come from the field. So the outline is round with the same cells, and
//!   the shins have no dark dents.
//! - No ring of thread around the limbs and the neck.
//! - The nose is stitched, and the paws and feet have claws of thread.

use crate::bear_shape::{
    basis_facing, gradient, mesh_part, project, surface_along, Look, Part, PartDef, PartId, Piece,
    Sdf, Seam, Tube,
};
use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};

/// The sizes of a body, in metres at a height of 0.40 m.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plush {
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
    /// A stitched seam down the belly.
    pub belly_seam: bool,
    /// The colours (linear red, green, blue) of the fur, the felt and the
    /// worn cloth.
    pub fur: [f32; 3],
    pub felt: [f32; 3],
    pub worn: [f32; 3],
    /// How much of the fur is worn (0 to 1).
    pub worn_amount: f32,
    /// The length of the fur (0: only a texture), and its layers.
    pub pile: f32,
    pub layers: u32,
    /// The limbs bend: 1 is a limb with no slack, 1.05 is a soft knee.
    /// 0 is a stiff limb.
    pub bend: f32,
}

impl Default for Plush {
    fn default() -> Plush {
        Plush::refined()
    }
}

impl Plush {
    /// The bear of today with its faults repaired: the same height, the
    /// same joints, the same idea.
    pub fn refined() -> Plush {
        Plush {
            cell: 0.0095,
            leg: 0.118,
            torso: 0.142,
            belly: [0.068, 0.064, 0.064],
            belly_at: [0.024, 0.010],
            chest: [0.054, 0.062, 0.05],
            chest_at: [0.090, 0.000],
            hump: 0.042,
            hump_at: [0.106, -0.036],
            skull: [0.056, 0.050, 0.050],
            skull_at: [0.044, 0.008],
            cheek: 0.0,
            snout: [0.052, 0.030, 0.0175, 0.012, 0.007],
            ear: 0.022,
            ear_cup: 0.012,
            ear_dir: [0.80, 0.66, -0.10],
            ear_sink: 0.010,
            eye: 0.0070,
            eye_dir: [0.40, 0.24, 0.88],
            nose: [0.0125, 0.0085],
            mouth: 0.66,
            arm: 0.18,
            shoulder: [0.047, 0.104],
            arm_r: [0.0255, 0.0215, 0.0165],
            arm_curve: 0.030,
            arm_out: 0.014,
            paw: [0.0200, 0.0165, 0.0290],
            hip: 0.038,
            leg_r: [0.034, 0.027, 0.0195],
            foot: [0.0240, 0.0200, 0.0500],
            foot_forward: 0.022,
            splay: 8.0,
            claws: 4,
            belly_seam: false,
            fur: [0.36, 0.235, 0.125],
            felt: [0.60, 0.50, 0.36],
            worn: [0.44, 0.34, 0.23],
            worn_amount: 0.25,
            pile: 0.0,
            layers: 0,
            bend: 0.0,
        }
    }

    /// Finds a body by its name.
    ///
    /// `+bend` after a name gives that body limbs that bend.
    pub fn named(name: &str) -> Option<Plush> {
        if let Some(body) = name.strip_suffix("+bend") {
            return Plush::named(body).map(|p| Plush { bend: 1.04, ..p });
        }
        let refined = Plush::refined();
        Some(match name {
            "refined" => refined,
            // Closer to a jointed mohair bear of about 1905.
            "mohair" => Plush {
                cell: 0.0115,
                skull: [0.051, 0.047, 0.052],
                skull_at: [0.046, 0.01],
                snout: [0.06, 0.029, 0.017, 0.01, 0.012],
                ear: 0.021,
                ear_dir: [0.92, 0.52, -0.08],
                ear_sink: 0.012,
                eye: 0.0062,
                eye_dir: [0.35, 0.2, 0.9],
                nose: [0.0125, 0.0085],
                belly: [0.062, 0.062, 0.06],
                chest: [0.051, 0.066, 0.049],
                chest_at: [0.092, 0.0],
                hump: 0.047,
                hump_at: [0.108, -0.042],
                shoulder: [0.046, 0.106],
                arm: 0.198,
                arm_r: [0.0255, 0.0205, 0.015],
                arm_out: 0.014,
                arm_curve: 0.042,
                paw: [0.018, 0.015, 0.034],
                leg_r: [0.036, 0.026, 0.0175],
                foot: [0.0225, 0.0185, 0.056],
                foot_forward: 0.026,
                fur: [0.44, 0.27, 0.12],
                worn: [0.5, 0.38, 0.24],
                worn_amount: 0.3,
                pile: 0.0075,
                layers: 9,
                ..refined
            },
            // Closer to a bear of the 1930s and later: a big head, a short snout.
            "round" => Plush {
                cell: 0.0115,
                leg: 0.106,
                torso: 0.12,
                skull: [0.068, 0.059, 0.057],
                skull_at: [0.052, 0.01],
                cheek: 0.027,
                snout: [0.036, 0.031, 0.0215, 0.015, 0.005],
                ear: 0.025,
                ear_dir: [0.82, 0.62, -0.05],
                ear_sink: 0.011,
                eye: 0.0085,
                eye_dir: [0.42, 0.1, 0.9],
                nose: [0.0125, 0.0085],
                mouth: 0.25,
                belly: [0.073, 0.064, 0.067],
                belly_at: [0.026, 0.012],
                chest: [0.055, 0.052, 0.05],
                chest_at: [0.076, 0.0],
                hump: 0.028,
                hump_at: [0.082, -0.028],
                shoulder: [0.05, 0.086],
                arm: 0.15,
                arm_r: [0.0275, 0.025, 0.021],
                arm_out: 0.018,
                arm_curve: 0.03,
                paw: [0.022, 0.019, 0.026],
                leg_r: [0.036, 0.031, 0.025],
                foot: [0.029, 0.023, 0.044],
                foot_forward: 0.018,
                claws: 0,
                fur: [0.4, 0.25, 0.13],
                pile: 0.006,
                layers: 8,
                ..refined
            },
            _ => return None,
        })
    }

    /// The body of the command line: `--bf-bear-look=NAME`, or
    /// `--bf-bear-look=FILE.json` to try sizes with no new build.
    pub fn from_args() -> Option<Plush> {
        use godot::classes::Os;
        use godot::obj::Singleton;
        let args = Os::singleton().get_cmdline_user_args();
        let name = args.as_slice().iter().find_map(|a| {
            a.to_string()
                .strip_prefix("--bf-bear-look=")
                .map(str::to_string)
        })?;
        if name.ends_with(".json") {
            let text = std::fs::read_to_string(&name).ok()?;
            match serde_json::from_str(&text) {
                Ok(p) => return Some(p),
                Err(e) => {
                    godot::global::godot_error!("--bf-bear-look: {e}");
                    return None;
                }
            }
        }
        Plush::named(&name)
    }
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
        ring: false,
    }
}

/// Makes the definitions of the eight parts.
pub fn define(p: &Plush) -> Vec<PartDef> {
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
    let mut tubes = Vec::new();
    if p.belly_seam {
        let body_d = |q: Vec3| body.distance(q);
        for i in 0..9 {
            // Short cross stitches down the belly, as on a bear that was
            // closed by hand.
            let y = hip_y + 0.100 - 0.0125 * i as f32;
            let on = surface_along(&body_d, v(0.0, y, 0.0), Vec3::Z);
            let half = 0.0042;
            let slant = 0.002;
            tubes.push(thread_on(
                &body_d,
                &[on + v(-half, -slant, 0.0), on + v(half, slant, 0.0)],
                0.0009,
                0.0006 + p.pile * 0.55,
            ));
        }
    }
    parts.push(PartDef {
        id: PartId::Body,
        joint: v(0.0, hip_y + 0.06, 0.0),
        pieces: vec![body],
        tubes,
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
        let out = p.pile * 0.45;
        pieces.push(
            Piece::new(0.0)
                .with(
                    Sdf::ellipsoid_facing(on + n * out, v(1.0, 1.0, 0.72) * p.eye, n),
                    Look::BUTTON,
                )
                .fine(p.eye * 0.24),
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
        .fine(0.0018);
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
    let short = 0.0005 + p.pile * 0.25;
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
            .fine(if p.layers > 0 { 0.0055 } else { 0.0038 });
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
        let top = s(0.008, -0.006, 0.0);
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
        let pad_r = v(p.paw[0] * 0.66, p.paw[2] * 0.72, 0.008);
        let pad = Piece::new(0.0).with(
            Sdf::Ellipsoid {
                centre: pad_at - pad_n * (pad_r.z - 0.0020 - p.pile * 0.35),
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
            tubes.push(thread_on(&arm_d, &[a, b], 0.0011, 0.0004 + p.pile * 0.5));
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
        let pad_r = v(p.foot[0] * 0.76, p.foot[2] * 0.82, 0.008);
        let pad = Piece::new(0.0).with(
            Sdf::Ellipsoid {
                centre: sole + Vec3::Y * (pad_r.z - 0.0020),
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
            tubes.push(thread_on(&leg_d, &[a, b], 0.0011, 0.0004 + p.pile * 0.5));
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
    parts
}

/// A part and how long the fur is at each point (0 to 1).
pub struct FurPart {
    pub part: Part,
    pub pile: Vec<f32>,
}

/// The fur is short on the snout and the ears, and there is none next to
/// the felt, the thread and the buttons, so it does not cover them.
fn pile_scale(def: &PartDef, part: &Part, pile: f32) -> Vec<f32> {
    let bare: Vec<&Piece> = def.pieces.iter().skip(1).collect();
    part.mesh
        .positions
        .iter()
        .zip(&part.mesh.looks)
        .map(|(pos, look)| {
            let at = Vec3::from_array(*pos) + def.joint;
            let mut k: f32 = match def.id {
                PartId::LeftEar | PartId::RightEar => 0.6,
                PartId::Head => 0.8 - 1.6 * look[1],
                _ => 1.0,
            };
            // A thread lies in the fur: half of the fur next to it.
            for tube in &def.tubes {
                for q in &tube.points {
                    let d = q.distance(at) / (pile * 0.9 + 0.001);
                    k = k.min(0.28 + 0.72 * d.clamp(0.0, 1.0));
                }
            }
            for piece in &bare {
                let d = (piece.distance(at) - 0.0005) / (pile * 0.9 + 0.001);
                k = k.min(d.clamp(0.0, 1.0));
            }
            k.max(0.0)
        })
        .collect()
}

/// Makes the meshes of a body.
pub fn build(p: &Plush) -> Vec<FurPart> {
    define(p)
        .iter()
        .map(|def| {
            let mut part = mesh_part(def, p.cell);
            smooth(def, &mut part);
            let pile = pile_scale(def, &part, p.pile);
            FurPart { part, pile }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_look_has_eight_parts_with_seams_and_stands_on_the_ground() {
        for name in ["refined", "refined+bend", "mohair", "round"] {
            let plush = Plush::named(name).unwrap();
            let parts = build(&plush);
            assert_eq!(parts.len(), PartId::ALL.len(), "{name}");
            let (mut low, mut high) = (f32::MAX, f32::MIN);
            for part in parts.iter().map(|p| &p.part) {
                assert!(part.mesh.triangles() > 20, "{name} {:?}", part.id);
                assert_eq!(part.seam.is_none(), part.id == PartId::Body);
                for p in &part.mesh.positions {
                    assert!(p.iter().all(|v| v.is_finite()));
                    low = low.min(p[1] + part.joint.y);
                    high = high.max(p[1] + part.joint.y);
                }
            }
            assert!(low.abs() < 0.01, "{name}: the soles are at {low}");
            assert!(
                (0.36..0.43).contains(&(high - low)),
                "{name}: {}",
                high - low
            );
        }
    }

    #[test]
    fn an_unknown_look_is_the_bear_of_today() {
        assert_eq!(Plush::named("today"), None);
    }
}

//! The special rooms and passages of the caves (nature wave, 2026-12-21,
//! Mikey: "more advanced math, more exotic structures, more interesting
//! setups"). It works on the finished cave graph, with its own random
//! numbers, so a zone with all chances at 0 (the plain zone) has the
//! same caves as before.
//!
//! What it makes, and the real thing behind each:
//! - **Stream beds** and **canyons**. Water that filled a tube falls and
//!   cuts a slot in its floor: a keyhole passage. A bed is a small one,
//!   with the stream in it.
//! - **Lake rooms.** A basin in the floor with an island, a ridge of rock
//!   just under the water that leads to it, and a landmark on it.
//! - **Rimstone rooms** (gours). Water that runs down a slope builds dams
//!   of calcite along the height lines. The terraces here are the height
//!   lines of a sloping field with noise, each with a rim and a pool.
//! - **Crystal rooms.** Six-sided beams of selenite, up to 14 m long, as
//!   in the cave of Naica. They have flat faces: the mesh adds the exact
//!   prisms, and the field has a capsule for each.
//! - **Sponge rooms.** The network of a gyroid, a surface that divides
//!   space in two equal parts and repeats in all three directions. Only
//!   in wild zones.
//! - **Rib passages.** Arcs of pale rock round a tunnel. Only in wild
//!   zones.
//! - **Grown pillars.** Each column gets a stacked outline, thin pipes
//!   along it and small ones beside it.

use super::field::{Form, Owner, Shape, DEEP_M, FAR_M};
use super::{CaveKind, CaveNode, CaveParams, CaveSystem, EdgeKind, MouthFront, NodeKind, RockKind};
use crate::detmath::sin_cos;
use crate::noise::{gradient_noise, hash01};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// The settings of the special forms. All chances are 0 in the plain zone.
#[derive(Clone, Debug, PartialEq)]
pub struct FormParams {
    /// The part of the gentle tunnels that have a stream bed.
    pub bed_chance: f32,
    /// The depth of a stream bed under the floor of the tunnel.
    pub bed_depth_m: f32,
    /// The part of the long tunnels that have a canyon in the floor.
    pub canyon_chance: f32,
    /// The smallest and the largest depth of a canyon.
    pub canyon_depth_m: (f32, f32),
    /// The part of the columns that are grown pillars.
    pub pillar_chance: f32,
    /// The chance of a lake room in a system that has a place for one.
    pub lake_chance: f32,
    /// The same, for a room with rimstone terraces.
    pub gour_chance: f32,
    /// The same, for a room with giant crystals.
    pub crystal_chance: f32,
    /// The same, for a sponge room.
    pub sponge_chance: f32,
    /// The part of the long tunnels that have ribs.
    pub rib_chance: f32,
    /// How much the crystals have a colour and a light of their own (0:
    /// clear selenite, 1: they glow).
    pub crystal_glow: f32,
    /// The crystals of a mineral world (`mineral_crystal`). `None`: long
    /// prisms of selenite.
    pub mineral: Option<MineralCrystal>,
    /// The water of a mineral world (`mineral_water.rs`).
    pub water: Option<crate::cave_water::CaveTable>,
    /// The water of the terraces of hot springs, if the zone can have them
    /// (`terraces.rs`).
    pub terraces: Option<crate::water::Look>,
}

/// The shape that a mineral grows in: a ring of sides with a point on it. The
/// numbers are parts of the radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Habit {
    /// The number of the sides.
    pub sides: u8,
    /// How wide the ring is along its two axes.
    pub flat: (f32, f32),
    /// How high the point is over the ring.
    pub point: f32,
    /// How far the point is from the axis: a slanted end.
    pub slant: f32,
    pub build: Build,
    /// How long a crystal is and how thick, next to a prism of selenite.
    pub long: f32,
    pub thick: f32,
}

/// What is under the point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    /// Long sides.
    Prism,
    /// Sides as high as the crystal is wide, and a flat end.
    Block,
    /// A second point: the crystal is two pyramids, foot to foot.
    Pyramids,
}

impl Habit {
    /// A long six-sided prism with a slanted end (selenite, quartz). Not a
    /// regular six-side: two faces are wider (as selenite).
    pub const PRISM: Self = Self {
        sides: 6,
        flat: (1.12, 0.9),
        point: 1.3,
        slant: 0.25,
        build: Build::Prism,
        long: 1.0,
        thick: 1.0,
    };
    /// A short thick six-sided prism (olivine, dioptase).
    pub const STUB: Self = Self {
        point: 0.55,
        long: 0.62,
        thick: 2.6,
        ..Self::PRISM
    };
    /// A cube (rock salt).
    pub const CUBE: Self = Self {
        sides: 4,
        flat: (1.0, 1.0),
        point: 0.0,
        slant: 0.0,
        build: Build::Block,
        long: 0.5,
        thick: 6.0,
    };
    /// Two high pyramids, foot to foot (sulphur).
    pub const PYRAMIDS: Self = Self {
        point: 1.9,
        build: Build::Pyramids,
        long: 0.7,
        thick: 3.6,
        ..Self::CUBE
    };
    /// Two low pyramids, foot to foot (diamond, spinel).
    pub const OCTAHEDRON: Self = Self {
        point: 1.0,
        long: 0.42,
        thick: 5.2,
        ..Self::PYRAMIDS
    };
    /// Two steep pyramids with six sides (dog tooth calcite).
    pub const DOG_TOOTH: Self = Self {
        sides: 6,
        point: 2.6,
        long: 0.9,
        thick: 2.4,
        ..Self::PYRAMIDS
    };
    /// Two pyramids with three sides: a leaning block (calcite, ruby).
    pub const RHOMB: Self = Self {
        sides: 3,
        flat: (1.1, 1.1),
        point: 0.95,
        long: 0.5,
        thick: 5.0,
        ..Self::PYRAMIDS
    };
    /// A thin prism (natrolite, stibnite).
    pub const NEEDLE: Self = Self {
        point: 1.8,
        slant: 0.0,
        long: 1.0,
        thick: 0.6,
        ..Self::PRISM
    };
    /// A thick plate on its edge (barite).
    pub const TABLET: Self = Self {
        sides: 6,
        flat: (1.45, 0.55),
        point: 0.35,
        slant: 0.0,
        long: 0.55,
        thick: 3.6,
        ..Self::PRISM
    };
    /// A prism with three sides (tourmaline).
    pub const THREE_SIDES: Self = Self {
        sides: 3,
        flat: (1.15, 1.15),
        point: 0.45,
        slant: 0.0,
        long: 0.9,
        thick: 1.7,
        ..Self::PRISM
    };
    /// A square prism with a pyramid on it (zircon, rutile).
    pub const SQUARE_PRISM: Self = Self {
        sides: 4,
        flat: (1.0, 1.0),
        point: 1.0,
        slant: 0.0,
        long: 0.75,
        thick: 2.0,
        ..Self::PRISM
    };

    /// All shapes.
    pub const ALL: [Self; 11] = [
        Self::PRISM,
        Self::CUBE,
        Self::PYRAMIDS,
        Self::OCTAHEDRON,
        Self::STUB,
        Self::DOG_TOOTH,
        Self::RHOMB,
        Self::NEEDLE,
        Self::TABLET,
        Self::THREE_SIDES,
        Self::SQUARE_PRISM,
    ];
}

impl Habit {
    /// A number of its own for each shape, for the checksum.
    fn number(&self) -> f32 {
        Self::ALL.iter().position(|h| h == self).unwrap_or(99) as f32
    }
}

impl Default for Habit {
    fn default() -> Self {
        Self::PRISM
    }
}

/// The crystals of the mineral of a world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MineralCrystal {
    pub habit: Habit,
    /// Two colours (linear). Each crystal is between them.
    pub colours: [[f32; 3]; 2],
}

/// The crystals of a world, by the name of its ground colours
/// (`plan/mineral-worlds.md`).
pub fn mineral_crystal(ground_name: &str) -> Option<MineralCrystal> {
    let (habit, colours) = match ground_name {
        // Rock salt: clear, and pink from iron.
        "salt pan" => (Habit::CUBE, [[0.74, 0.72, 0.70], [0.78, 0.42, 0.36]]),
        "teal salt" => (Habit::CUBE, [[0.62, 0.74, 0.72], [0.20, 0.52, 0.56]]),
        "sulphur" => (Habit::PYRAMIDS, [[0.80, 0.62, 0.05], [0.72, 0.42, 0.03]]),
        // Amethyst and citrine: quartz with iron.
        "rainbow strata" => (Habit::PRISM, [[0.42, 0.20, 0.66], [0.74, 0.46, 0.14]]),
        // Dioptase and blue vitriol.
        "copper" => (Habit::STUB, [[0.03, 0.46, 0.27], [0.06, 0.26, 0.68]]),
        "olivine" => (Habit::STUB, [[0.34, 0.52, 0.08], [0.20, 0.38, 0.06]]),
        "graphite" => (Habit::OCTAHEDRON, [[0.70, 0.76, 0.82], [0.46, 0.62, 0.80]]),
        // Kunzite, the lilac kind of a lithium mineral.
        "violet" => (Habit::PRISM, [[0.72, 0.44, 0.70], [0.46, 0.26, 0.68]]),
        _ => return None,
    };
    Some(MineralCrystal { habit, colours })
}

impl FormParams {
    /// The shape of the crystals.
    fn habit(&self) -> Habit {
        self.mineral.map_or(Habit::PRISM, |m| m.habit)
    }
}

impl Default for FormParams {
    fn default() -> Self {
        Self {
            bed_chance: 0.0,
            bed_depth_m: 0.75,
            canyon_chance: 0.0,
            canyon_depth_m: (3.5, 8.0),
            pillar_chance: 0.0,
            lake_chance: 0.0,
            gour_chance: 0.0,
            crystal_chance: 0.0,
            sponge_chance: 0.0,
            rib_chance: 0.0,
            crystal_glow: 0.0,
            mineral: None,
            water: None,
            terraces: None,
        }
    }
}

/// What a surface is made of, for its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mat {
    /// The rock of the walls.
    #[default]
    Wall,
    /// Pale calcite that water left (pillars).
    Calcite,
    /// Cream and orange rimstone.
    Travertine,
    /// Clear pale crystal. The field has it, the voxel mesh does not:
    /// `cave_mesh` adds the exact faces.
    Crystal,
    /// Pale smooth rock, like bone.
    Bone,
}

/// The kind of a special room or passage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RoomKind {
    Lake,
    Gours,
    Crystals,
    Sponge,
    Canyon,
    Ribs,
}

impl RoomKind {
    pub const ALL: [RoomKind; 6] = [
        RoomKind::Lake,
        RoomKind::Gours,
        RoomKind::Crystals,
        RoomKind::Sponge,
        RoomKind::Canyon,
        RoomKind::Ribs,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RoomKind::Lake => "lake",
            RoomKind::Gours => "gours",
            RoomKind::Crystals => "crystals",
            RoomKind::Sponge => "sponge",
            RoomKind::Canyon => "canyon",
            RoomKind::Ribs => "ribs",
        }
    }
}

/// A special room or passage, for the views, the checks and the report.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveRoom {
    pub kind: RoomKind,
    /// The chamber node, or the edge for a canyon and ribs.
    pub node: usize,
    /// The landmark: a point to look at.
    pub look: [f32; 3],
    /// Points on the ways through the room at the floor (door, middle,
    /// door ...).
    pub way: Vec<[f32; 3]>,
    pub radius_m: f32,
}

/// Water that a room asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct PoolPlan {
    pub at: [f32; 3],
    pub level: f32,
    /// A pool of a rimstone room: the terraces and the number of the step.
    pub gour: Option<(Arc<Gours>, i32)>,
    pub note: &'static str,
    /// The look of the lake outside that this water is a part of.
    pub lake: Option<([f32; 3], f32)>,
}

impl PoolPlan {
    /// The level at try `k`: each try is a little lower.
    pub fn level_at(&self, k: usize) -> f32 {
        self.level - 0.35 * k as f32
    }

    /// The most cells of water that it can have. The search for the level of a
    /// lake that leaks goes through all of them, and there are many dips.
    pub fn most_cells(&self) -> usize {
        if self.note == DIP {
            350
        } else {
            9000
        }
    }
}

/// The note of the water in a dip of a passage.
pub const DIP: &str = "the dip of a passage";
/// The note of a lake that a river in a cave runs through.
pub const RIVER_LAKE: &str = "a hall that a river runs through";

/// A line cut in the floor of a tunnel.
#[derive(Clone, Debug, PartialEq)]
pub struct Trench {
    /// The edge of the system.
    pub edge: usize,
    /// The middle of the bottom at each point.
    pub path: Vec<[f32; 3]>,
    /// The half width at the top (a bed) or of the slot (a canyon).
    pub half_width_m: Vec<f32>,
    /// The depth under the floor of the tunnel.
    pub depth_m: Vec<f32>,
    /// The top of the slot over the bottom: into the air of the tunnel.
    pub rise_m: Vec<f32>,
}

/// A chain of capsules of rock, or one ball (`path` has one point).
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub path: Vec<[f32; 3]>,
    pub radii: Vec<f32>,
    pub mat: Mat,
}

/// A flattened ball: a basin of air or a mound of rock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub at: [f32; 3],
    pub rx: f32,
    pub hy: f32,
}

/// A crystal. The most are six-sided with a pointed end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crystal {
    /// The foot, in the rock.
    pub foot: [f32; 3],
    pub dir: [f32; 3],
    pub len_m: f32,
    pub radius_m: f32,
    /// The turn round its axis.
    pub turn: f32,
    pub habit: Habit,
}

/// The special forms of one cave system.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaveExtra {
    pub rooms: Vec<CaveRoom>,
    pub beds: Vec<Trench>,
    pub canyons: Vec<Trench>,
    pub basins: Vec<Ball>,
    /// The clear air over rimstone terraces, and the height of its flat
    /// floor: the bumps of the wall would bury the steps.
    pub alcoves: Vec<(Ball, f32)>,
    pub mounds: Vec<Ball>,
    pub chains: Vec<Chain>,
    pub crystals: Vec<Crystal>,
    pub sponges: Vec<Arc<Sponge>>,
    pub gours: Vec<Arc<Gours>>,
    pub pools: Vec<PoolPlan>,
    /// Where the rock closes over a mouth, away from its foot, and how wide it is:
    /// the wall has few bumps there, so the outline is even.
    pub faces: Vec<([f32; 3], f32)>,
}

impl CaveExtra {
    /// Gives all numbers of the forms to `put`, for the checksum.
    pub fn numbers(&self, mut put: impl FnMut(f32)) {
        let mut all = |v: &[f32]| v.iter().for_each(|x| put(*x));
        for r in &self.rooms {
            all(&r.look);
            all(&[r.kind as u32 as f32, r.radius_m]);
        }
        for t in self.beds.iter().chain(&self.canyons) {
            for (q, w) in t.path.iter().zip(&t.half_width_m) {
                all(q);
                all(&[*w]);
            }
        }
        for b in self.basins.iter().chain(&self.mounds) {
            all(&b.at);
            all(&[b.rx, b.hy]);
        }
        for (b, y) in &self.alcoves {
            all(&b.at);
            all(&[b.rx, b.hy, *y]);
        }
        for c in &self.chains {
            for (q, r) in c.path.iter().zip(&c.radii) {
                all(q);
                all(&[*r]);
            }
        }
        for (p, r) in &self.faces {
            all(p);
            all(&[*r]);
        }
        for c in &self.crystals {
            all(&c.foot);
            all(&c.dir);
            all(&[c.len_m, c.radius_m, c.turn, c.habit.number()]);
        }
        for g in &self.sponges {
            all(&g.shift);
            all(&[g.cell_m, g.level, g.mix]);
        }
        for g in &self.gours {
            all(&g.at);
            all(&[g.reach_m, g.height_m, g.step_m]);
        }
    }
}

/// The rock of a sponge room: the thick side of a gyroid.
#[derive(Clone, Debug, PartialEq)]
pub struct Sponge {
    pub at: [f32; 3],
    /// It fills the ball of the chamber, a little past its walls.
    pub rx: f32,
    pub hy: f32,
    /// The size of one cell of the pattern.
    pub cell_m: f32,
    /// The rock is where the pattern is above this. 0 is half rock; at
    /// 1.41 the network breaks up.
    pub level: f32,
    /// 0: gyroid, 1: Schwarz P (round rooms with six doors).
    pub mix: f32,
    pub shift: [f32; 3],
    /// The ways that stay open: segments with a radius.
    pub lanes: Vec<([f32; 3], [f32; 3], f32)>,
    pub seed: u32,
}

/// The terraces of a rimstone room: a fan that falls from a point at the
/// wall into the room.
#[derive(Clone, Debug, PartialEq)]
pub struct Gours {
    /// The top of the fan, at the height of the lowest step.
    pub at: [f32; 3],
    pub reach_m: f32,
    pub height_m: f32,
    /// The height of one step.
    pub step_m: f32,
    pub seed: u32,
}

/// The slope of a terrace surface is never more than this.
const GOUR_SLOPE: f32 = 3.6;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + b[0] * t, a[1] + b[1] * t, a[2] + b[2] * t]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn len(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = len(a).max(1e-6);
    a.map(|v| v / l)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn seg_dist(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab = sub(b, a);
    let t = (dot(sub(p, a), ab) / dot(ab, ab).max(1e-6)).clamp(0.0, 1.0);
    len(sub(p, add(a, ab, t)))
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Sponge {
    /// The distance to the rock (negative in the rock), no larger than
    /// the true distance.
    pub fn dist(&self, p: [f32; 3]) -> f32 {
        let q = sub(p, self.at);
        let ball =
            (len([q[0] / self.rx, q[1] / self.hy, q[2] / self.rx]) - 1.0) * self.hy.min(self.rx);
        if ball > DEEP_M * 1.6 {
            return ball;
        }
        // A slow bend, so the pattern is not a machine part.
        let b = gradient_noise(p[0] / 37.0, p[2] / 37.0, self.seed).value;
        let c = gradient_noise(p[1] / 31.0, p[0] / 43.0, self.seed ^ 0x51).value;
        let k = TAU / self.cell_m;
        let x = (p[0] + 5.0 * c + self.shift[0]) * k;
        let y = (p[1] * 0.85 + 4.0 * b + self.shift[1]) * k;
        let z = (p[2] + 5.0 * b + self.shift[2]) * k;
        let ((sx, cx), (sy, cy), (sz, cz)) = (sin_cos(x), sin_cos(y), sin_cos(z));
        let g = sx * cy + sy * cz + sz * cx;
        let s = (cx + cy + cz) * 0.8;
        let v = g + (s - g) * self.mix;
        // The slope of the pattern is at most about 1.9 k with the bend.
        let mut d = (self.level - v) / (1.9 * k);
        d = d.max(ball);
        for (a, b, r) in &self.lanes {
            d = d.max(r - seg_dist(p, *a, *b));
        }
        d
    }
}

impl Gours {
    /// The slope field: the height of the fan over its lowest step before
    /// the steps are cut.
    pub fn field(&self, x: f32, z: f32) -> f32 {
        let d = (x - self.at[0]).hypot(z - self.at[2]);
        let n1 = gradient_noise(x / 11.0, z / 11.0, self.seed).value;
        let n2 = gradient_noise(x / 4.7, z / 4.7, self.seed ^ 0x77).value;
        let t = d / self.reach_m;
        (self.height_m * (1.0 - t) + self.step_m * (1.1 * n1 + 0.35 * n2)).min(self.height_m)
    }

    /// The sheet ends inside this distance from the middle: the noise of
    /// `field` is at most 1.45 steps, and the sheet ends one step down.
    pub fn far_m(&self) -> f32 {
        self.reach_m * (1.0 + 2.45 * self.step_m / self.height_m)
    }

    /// The number of the step at a place and the place in it (0 to 1):
    /// up to `RISE` the outer face of the dam, then the pool.
    pub fn step_at(&self, x: f32, z: f32) -> (i32, f32) {
        let s = self.field(x, z) / self.step_m;
        (s.floor() as i32, s - s.floor())
    }

    const RISE: f32 = 0.13;
    /// The depth of a pool, as a part of the step.
    const HOLLOW: f32 = 0.5;

    /// The height of the surface at a place, or `None` past the fan.
    pub fn top(&self, x: f32, z: f32) -> Option<f32> {
        let (i, f) = self.step_at(x, z);
        if i < 0 {
            return None;
        }
        let g = if f < Self::RISE {
            smooth(0.0, Self::RISE, f)
        } else if f < 0.45 {
            1.0 - Self::HOLLOW * smooth(Self::RISE + 0.05, 0.4, f)
        } else {
            1.0 - Self::HOLLOW * (1.0 - smooth(0.7, 1.0, f))
        };
        Some(self.at[1] + (i as f32 + g) * self.step_m)
    }

    /// The height of the surface, also past the fan, where the foot of the
    /// lowest dam goes on down under the floor. `None` far outside.
    pub fn sheet(&self, x: f32, z: f32) -> Option<f32> {
        self.top(x, z).or_else(|| {
            let s = self.field(x, z) / self.step_m;
            (s > -1.0).then(|| self.at[1] + 1.6 * s * self.step_m)
        })
    }

    /// Points on the outer end of the sheet: the points of the mesh there
    /// and the middles between them.
    fn outline(&self) -> Vec<[f32; 3]> {
        let c = 0.5 * crate::cave_mesh::GOUR_CELL_M;
        let far = self.far_m();
        let span = |a: f32| ((a - far) / c).floor() as i32..=((a + far) / c).ceil() as i32;
        let mut out = Vec::new();
        for j in span(self.at[2]) {
            for i in span(self.at[0]) {
                let (x, z) = (i as f32 * c, j as f32 * c);
                let s = self.field(x, z) / self.step_m;
                if s > -1.0 && s < -0.5 {
                    if let Some(y) = self.sheet(x, z) {
                        out.push([x, y, z]);
                    }
                }
            }
        }
        out
    }

    /// The water level of a step.
    pub fn level(&self, i: i32) -> f32 {
        self.at[1] + (i as f32 + 0.9) * self.step_m
    }

    /// About the distance from the crest of the dam of step `i` into its
    /// pool, in metres (negative past the crest or on another step).
    pub fn shore(&self, i: i32, x: f32, z: f32) -> f32 {
        let s = self.field(x, z) / self.step_m - i as f32;
        let run = self.reach_m * self.step_m / self.height_m;
        ((s - Self::RISE).min(1.02 - s)) * run
    }

    /// The distance to the rock (negative in the rock).
    pub fn dist(&self, p: [f32; 3]) -> f32 {
        let slope = (1.0 + GOUR_SLOPE * GOUR_SLOPE).sqrt();
        match self.top(p[0], p[2]) {
            Some(y) => (p[1] - y) / slope,
            None => {
                // Past the fan: the foot of the lowest dam is near.
                let s = -self.field(p[0], p[2]) / self.step_m;
                let run = self.reach_m * self.step_m / self.height_m;
                let up = (p[1] - self.at[1]) / slope;
                up.max(s * run / slope)
            }
        }
    }
}

/// Seeded random numbers of this file.
struct Rng {
    seed: u32,
    stream: i32,
    n: i32,
}

impl Rng {
    fn new(seed: u32, stream: i32) -> Self {
        Self {
            seed: seed ^ 0x0F0A_57E1,
            stream,
            n: 0,
        }
    }
    fn f(&mut self) -> f32 {
        self.n += 1;
        hash01(self.n, self.stream, self.seed)
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
}

/// The ends of the tunnels and shafts at a chamber: (the point, the
/// radius, true for a shaft or a door high over the floor).
fn doors(sys: &CaveSystem, c: &CaveNode) -> Vec<([f32; 3], f32, bool)> {
    let mut out = Vec::new();
    for e in &sys.edges {
        if e.kind == EdgeKind::Inside {
            continue;
        }
        for (q, r) in [
            (e.path[0], e.radii[0]),
            (e.path[e.path.len() - 1], e.radii[e.radii.len() - 1]),
        ] {
            let d = (q[0] - c.pos[0]).hypot(q[2] - c.pos[2]);
            if d < c.radius_m + 25.0
                && q[1] > c.floor_y - 15.0
                && q[1] < c.pos[1] + c.half_height_m + 60.0
            {
                let high = e.kind == EdgeKind::Shaft || q[1] - r > c.floor_y + 4.0;
                out.push((q, r, high));
            }
        }
    }
    out
}

/// The ways over the floor of a room: from each low door to the middle.
fn lanes(c: &CaveNode, doors: &[([f32; 3], f32, bool)]) -> Vec<([f32; 3], [f32; 3])> {
    let y = c.floor_y + 1.6;
    let hub = [c.pos[0], y, c.pos[2]];
    doors
        .iter()
        .filter(|d| !d.2)
        .map(|(q, _, _)| ([q[0], y, q[2]], hub))
        .collect()
}

/// Adds the special forms to the systems of a zone.
pub(crate) fn add_forms(systems: &mut [CaveSystem], seed: u32, p: &CaveParams) {
    let f = &p.forms;
    if *f == FormParams::default() {
        return;
    }
    // All tunnels and rooms of all systems, so a canyon meets none.
    let others = Obstacles::new(systems);
    for (si, sys) in systems.iter_mut().enumerate() {
        // The numbers come from the key of the system, not from its place in
        // the list.
        let seed = seed ^ sys.key;
        // The other kinds have rooms of their own. Only their stream beds
        // come from here.
        let mut own = p.clone();
        let halls = sys.kind == CaveKind::Halls;
        if !halls {
            own.forms.canyon_chance = 0.0;
            own.forms.rib_chance = 0.0;
            own.forms.bed_chance = match sys.kind {
                CaveKind::Stream | CaveKind::Ice => f.bed_chance.max(0.55),
                CaveKind::Salt | CaveKind::Arch => 0.4 * f.bed_chance,
                _ => 0.0,
            };
        }
        let mut rng = Rng::new(seed, 0);
        if !halls {
            // Their lakes and their sponge are their own already.
            own.forms.lake_chance = 0.0;
            own.forms.sponge_chance = 0.0;
        }
        if halls || matches!(sys.kind, CaveKind::Spheres | CaveKind::Acid) {
            add_rooms(sys, &mut rng, &own);
        }
        let mut rng = Rng::new(seed, 1);
        add_trenches(sys, si, &others, &mut rng, &own);
        let mut rng = Rng::new(seed, 2);
        add_pillars(sys, &mut rng, p);
        for n in &sys.extra.canyons {
            for q in &n.path {
                sys.lowest_y = sys.lowest_y.min(q[1]);
            }
        }
        for b in &sys.extra.basins {
            sys.lowest_y = sys.lowest_y.min(b.at[1] - b.hy);
        }
    }
}

/// Picks the rooms: each kind at most once for each system, the largest
/// free chamber that fits first for a lake and a sponge.
fn add_rooms(sys: &mut CaveSystem, rng: &mut Rng, p: &CaveParams) {
    let f = p.forms.clone();
    let mut rooms: Vec<usize> = sys.chambers().filter(|c| !sys.lobes.contains(c)).collect();
    rooms.sort_by(|&a, &b| {
        sys.nodes[b]
            .radius_m
            .total_cmp(&sys.nodes[a].radius_m)
            .then(a.cmp(&b))
    });
    let mut used: Vec<usize> = Vec::new();
    // Who finds the cave behind a waterfall or over a lake finds crystals in it, if a room
    // has the size for them.
    let hidden = sys.mouths.iter().any(|m| m.front != MouthFront::Ground);
    let crystals_part = if hidden { 1.0 } else { f.crystal_chance };
    let plan = [
        (RoomKind::Sponge, f.sponge_chance),
        (RoomKind::Lake, f.lake_chance),
        (RoomKind::Gours, f.gour_chance),
        (RoomKind::Crystals, crystals_part),
    ];
    for (kind, chance) in plan {
        if !rng.chance(chance) {
            continue;
        }
        let order: Vec<usize> = match kind {
            // Crystals: a small room, so they fill it.
            RoomKind::Crystals => rooms.iter().rev().copied().collect(),
            _ => rooms.clone(),
        };
        for ci in order {
            if used.contains(&ci) {
                continue;
            }
            let made = match kind {
                RoomKind::Lake => lake(sys, ci, rng, p),
                RoomKind::Gours => gours(sys, ci, rng, p),
                RoomKind::Crystals => crystals(sys, ci, rng, p),
                _ => sponge(sys, ci, rng, p),
            };
            if made {
                used.push(ci);
                break;
            }
        }
    }
}

/// Takes the loose rock forms out of a room (the terraces up to high
/// doors, the bridges and the cones on the roof can stay).
fn clear_rocks(sys: &mut CaveSystem, ci: usize, keep_roof: bool) {
    sys.rocks.retain(|r| {
        r.node != ci
            || matches!(r.kind, RockKind::Ledge | RockKind::Bridge)
            || (keep_roof && r.kind == RockKind::Stalactite)
    });
}

/// Makes the floor of a room nearly flat: the wall bumps move the floor
/// too, by up to 2 m, and a relief below 0 takes that away again. So a
/// lake has one shore and a terrace has a foot.
fn flat_floor(sys: &mut CaveSystem, ci: usize, p: &CaveParams) {
    let n = &mut sys.nodes[ci];
    let noise = (p.chamber_noise_part * n.half_height_m).min(p.noise_max_m);
    n.relief_m = -0.85 * super::field::FLOOR_BUMPS * noise;
}

fn lake(sys: &mut CaveSystem, ci: usize, rng: &mut Rng, p: &CaveParams) -> bool {
    let c = sys.nodes[ci];
    if c.radius_m < 32.0 || c.pos[1] + c.half_height_m - c.floor_y < 14.0 {
        return false;
    }
    let doors = doors(sys, &c);
    // The basin: the place with the most room between the doors, the
    // terraces and the hollows.
    let mut best: Option<([f32; 2], f32)> = None;
    for k in 0..24 {
        let (s, co) = sin_cos(rng.range(0.0, TAU));
        let t = if k == 0 {
            0.0
        } else {
            rng.f().sqrt() * 0.4 * c.radius_m
        };
        let (x, z) = (c.pos[0] + co * t, c.pos[2] + s * t);
        let mut r = (c.radius_m * 0.82 - t).min(46.0);
        for (q, dr, high) in &doors {
            let gap = if *high { 9.0 } else { 7.0 };
            r = r.min((q[0] - x).hypot(q[2] - z) - dr - gap);
        }
        for rock in sys.rocks.iter().filter(|k| k.node == ci) {
            if matches!(rock.kind, RockKind::Ledge | RockKind::Bridge) {
                for (q, rr) in rock.path.iter().zip(&rock.radii) {
                    r = r.min((q[0] - x).hypot(q[2] - z) - rr - 4.0);
                }
            }
        }
        for v in sys.voids.iter().filter(|v| v.node == ci) {
            if v.base[1] < c.floor_y {
                r = r.min((v.base[0] - x).hypot(v.base[2] - z) - v.radius_top_m - 8.0);
            }
        }
        for &l in &sys.lobes {
            let n = &sys.nodes[l];
            if n.floor_y < c.floor_y - 1.0 {
                r = r.min((n.pos[0] - x).hypot(n.pos[2] - z) - n.radius_m - 6.0);
            }
        }
        if best.is_none_or(|b| r > b.1) {
            best = Some(([x, z], r));
        }
    }
    let Some(([x, z], r)) = best.filter(|b| b.1 >= 13.0) else {
        return false;
    };
    clear_rocks(sys, ci, true);
    flat_floor(sys, ci, p);
    let y = c.floor_y;
    let depth = (r * 0.24).clamp(3.5, 9.0);
    let level = y - 0.45;
    let e = &mut sys.extra;
    e.basins.push(Ball {
        at: [x, y, z],
        rx: r,
        hy: depth,
    });
    // The island: off the middle, with its flank under the water.
    let (s, co) = sin_cos(rng.range(0.0, TAU));
    let off = r * 0.18;
    let (ix, iz) = (x + co * off, z + s * off);
    let over = rng.range(1.0, 2.2);
    let hy = depth + over;
    let shore = (r * 0.3).clamp(5.0, 12.0);
    let q = (depth - 0.45) / hy;
    let rx = shore / (1.0 - q * q).max(0.05).sqrt();
    let rx = rx.min(r * 0.85);
    e.mounds.push(Ball {
        at: [ix, y - depth, iz],
        rx,
        hy,
    });
    // The ridge: from the shore nearest to a door to the island, its top
    // a little under the water. It bends.
    let door = doors
        .iter()
        .filter(|d| !d.2)
        .map(|d| d.0)
        .min_by(|a, b| {
            let d = |q: &[f32; 3]| (q[0] - ix).hypot(q[2] - iz);
            d(a).total_cmp(&d(b))
        })
        .unwrap_or([x + r, y, z]);
    let to = unit([door[0] - ix, 0.0, door[2] - iz]);
    let from_c = [ix - x, iz - z];
    // The shore along the ray from the island.
    let b = from_c[0] * to[0] + from_c[1] * to[2];
    let cc = from_c[0] * from_c[0] + from_c[1] * from_c[1] - (r + 1.5) * (r + 1.5);
    let far = -b + (b * b - cc).max(0.0).sqrt();
    let side = [-to[2], 0.0, to[0]];
    let bend = rng.range(-0.16, 0.16) * far;
    let rr = 2.2;
    let mut path = Vec::new();
    for k in 0..=6 {
        let t = k as f32 / 6.0;
        let d = shore * 0.4 + (far - shore * 0.4) * t;
        let w = bend * 4.0 * t * (1.0 - t);
        path.push([
            ix + to[0] * d + side[0] * w,
            level - 0.05 - rr - 0.25 * (k % 2) as f32,
            iz + to[2] * d + side[2] * w,
        ]);
    }
    e.chains.push(Chain {
        radii: vec![rr; path.len()],
        path,
        mat: Mat::Wall,
    });
    // The landmark on the island.
    let top = y - depth + hy;
    let crystal = rng.chance(0.45);
    if crystal {
        cluster(
            e,
            rng,
            [ix, top - 0.6, iz],
            [0.0, 1.0, 0.0],
            6,
            (6.5, 11.0, 1.8),
            p.forms.habit(),
        );
    } else {
        let roof = roof_at(&c, ix, iz);
        pillar(
            e,
            rng,
            [ix, top - 3.0, iz],
            roof + 5.0,
            (shore * 0.22).clamp(1.2, 2.4),
        );
    }
    e.pools.push(PoolPlan {
        at: [x - (ix - x) * 2.0, y - depth * 0.5, z - (iz - z) * 2.0],
        level,
        gour: None,
        note: "a lake with an island",
        lake: None,
    });
    e.rooms.push(CaveRoom {
        kind: RoomKind::Lake,
        node: ci,
        look: [ix, top + 2.0, iz],
        way: vec![[door[0], y + 1.0, door[2]]],
        radius_m: r,
    });
    true
}

fn roof_at(c: &CaveNode, x: f32, z: f32) -> f32 {
    let t = (x - c.pos[0]).hypot(z - c.pos[2]) / c.radius_m;
    c.pos[1] + c.half_height_m * (1.0 - t * t).max(0.0).sqrt()
}

fn gours(sys: &mut CaveSystem, ci: usize, rng: &mut Rng, p: &CaveParams) -> bool {
    let c = sys.nodes[ci];
    let height = c.pos[1] + c.half_height_m - c.floor_y;
    if c.radius_m < 20.0 || height < 12.0 {
        return false;
    }
    let doors = doors(sys, &c);
    // The side of the room with the most space from the doors.
    let start = rng.range(0.0, TAU);
    let mut best: Option<([f32; 2], f32)> = None;
    for k in 0..24 {
        let (s, co) = sin_cos(start + TAU * k as f32 / 24.0);
        let back = c.radius_m * 0.93;
        let (x, z) = (c.pos[0] + co * back, c.pos[2] + s * back);
        let mut r: f32 = (c.radius_m * 1.05).min(34.0);
        for (q, dr, _) in &doors {
            r = r.min((q[0] - x).hypot(q[2] - z) - dr - 5.0);
        }
        for v in sys.voids.iter().filter(|v| v.node == ci) {
            r = r.min((v.base[0] - x).hypot(v.base[2] - z) - v.radius_bottom_m - 3.0);
        }
        for &l in &sys.lobes {
            let n = &sys.nodes[l];
            r = r.min((n.pos[0] - x).hypot(n.pos[2] - z) - n.radius_m);
        }
        for rock in sys.rocks.iter().filter(|k| k.node == ci) {
            if matches!(rock.kind, RockKind::Ledge | RockKind::Bridge) {
                for (q, rr) in rock.path.iter().zip(&rock.radii) {
                    r = r.min((q[0] - x).hypot(q[2] - z) - rr - 2.0);
                }
            }
        }
        if best.is_none_or(|b| r > b.1) {
            best = Some(([x, z], r));
        }
    }
    let Some(([x, z], r)) = best.filter(|b| b.1 >= 17.0) else {
        return false;
    };
    clear_rocks(sys, ci, true);
    flat_floor(sys, ci, p);
    // Each step is 4 to 6 m wide, so a pool is larger than the bear and
    // larger than a voxel.
    let step = rng.range(0.85, 1.2);
    let steps = (r / rng.range(4.2, 5.4)).floor().clamp(3.0, 7.0);
    let tall = (steps * step).min(height * 0.45);
    let g = Arc::new(Gours {
        at: [x, c.floor_y - step * 0.45, z],
        reach_m: r,
        height_m: tall,
        step_m: step,
        seed: rng.seed ^ (ci as u32).wrapping_mul(0x9E37_79B9),
    });
    let e = &mut sys.extra;
    let inward = unit([c.pos[0] - x, 0.0, c.pos[2] - z]);
    e.pools.extend(gour_pools(&g));
    let hy = tall * 1.2 + 5.0;
    e.alcoves.push((
        Ball {
            at: [
                x + inward[0] * r * 0.42,
                c.floor_y + tall * 0.6,
                z + inward[2] * r * 0.42,
            ],
            rx: r * 0.72,
            hy,
        },
        // Under the floor of the lowest pool, or bumps of rock come up in it.
        c.floor_y - 0.35,
    ));
    e.rooms.push(CaveRoom {
        kind: RoomKind::Gours,
        node: ci,
        look: [
            x + inward[0] * r * 0.55,
            c.floor_y + tall * 0.35,
            z + inward[2] * r * 0.55,
        ],
        way: vec![[
            x + inward[0] * (r + 7.0),
            c.floor_y + 1.0,
            z + inward[2] * (r + 7.0),
        ]],
        radius_m: r,
    });
    e.gours.push(g);
    true
}

/// The pools of a fan of terraces, from the lowest step up.
fn gour_pools(g: &Arc<Gours>) -> Vec<PoolPlan> {
    (0..(g.height_m / g.step_m).ceil() as i32)
        .map(|i| PoolPlan {
            at: [g.at[0], g.level(i), g.at[2]],
            level: g.level(i),
            gour: Some((g.clone(), i)),
            note: "a rimstone terrace",
            lake: None,
        })
        .collect()
}

/// A form must go this deep into the rock at its end, in metres.
const EMBED_M: f32 = 0.12;

/// Checks the exact forms against the finished walls. A crystal whose foot
/// is in the air gets a longer foot, or it goes. Terraces whose outer end
/// is in the air (over a pit or a lower floor) get smaller, or they go.
/// Gives true if something changed.
pub(super) fn settle(caves: &mut super::Caves) -> bool {
    let mut changed = false;
    for si in 0..caves.systems.len() {
        let extra = &caves.systems[si].extra;
        if extra.crystals.is_empty() && extra.gours.is_empty() {
            continue;
        }
        let deep = |p: [f32; 3]| caves.wall_value(p) > EMBED_M;
        let crystals: Vec<Crystal> = extra
            .crystals
            .iter()
            .filter_map(|c| {
                (0..=8).find_map(|k| {
                    let more = k as f32;
                    let longer = Crystal {
                        foot: add(c.foot, c.dir, -more),
                        // A cube goes into the rock as it is.
                        len_m: if c.habit.build == Build::Block {
                            c.len_m
                        } else {
                            c.len_m + more
                        },
                        ..*c
                    };
                    longer.foot_ring().into_iter().all(deep).then_some(longer)
                })
            })
            .collect();
        let gours: Vec<Arc<Gours>> = extra
            .gours
            .iter()
            .filter_map(|g| {
                let steps = |r: f32| (g.height_m / g.step_m).min((r / 4.4).floor());
                (0..8)
                    .map(|k| g.reach_m * (1.0 - 0.07 * k as f32))
                    .filter(|r| steps(*r) >= 2.0)
                    .map(|reach_m| Gours {
                        reach_m,
                        height_m: steps(reach_m) * g.step_m,
                        ..(**g).clone()
                    })
                    .find(|g| g.outline().into_iter().all(deep))
                    .map(Arc::new)
            })
            .collect();
        let e = &mut caves.systems[si].extra;
        if crystals == e.crystals && gours == e.gours {
            continue;
        }
        changed = true;
        if crystals.is_empty() {
            e.rooms.retain(|r| r.kind != RoomKind::Crystals);
        }
        if gours.is_empty() {
            e.rooms.retain(|r| r.kind != RoomKind::Gours);
            e.alcoves.clear();
        }
        e.pools.retain(|p| p.gour.is_none());
        e.pools.extend(gours.iter().flat_map(gour_pools));
        e.crystals = crystals;
        e.gours = gours;
    }
    changed
}

/// Adds a cluster of crystals that spread from `foot` round `dir`.
fn cluster(
    e: &mut CaveExtra,
    rng: &mut Rng,
    foot: [f32; 3],
    dir: [f32; 3],
    count: usize,
    size_m: (f32, f32, f32),
    habit: Habit,
) {
    // The least and the most length, and the part in the rock.
    let (least, most, back_m) = size_m;
    let (long, thick) = (habit.long, habit.thick);
    let s = unit(if dir[1].abs() > 0.9 {
        cross(dir, [1.0, 0.0, 0.0])
    } else {
        cross(dir, [0.0, 1.0, 0.0])
    });
    let u = cross(dir, s);
    let turn = rng.range(0.0, TAU);
    for k in 0..count {
        // The first one is the largest and stands nearly on the axis.
        let first = k == 0;
        let (sn, co) = sin_cos(turn + TAU * k as f32 / count as f32 + rng.range(-0.4, 0.4));
        let spread = if first {
            rng.range(0.0, 0.18)
        } else {
            rng.range(0.35, 0.95)
        };
        let d = unit(add(add(dir, s, co * spread), u, sn * spread));
        let l = long * rng.range(least, most) * if first { 1.0 } else { 0.62 };
        let r = (l * rng.range(0.07, 0.1) * thick).clamp(0.28, 1.15 * thick);
        // A cube is not longer than it is wide.
        let l = if habit.build == Build::Block {
            l.min(1.3 * r)
        } else {
            l
        };
        let side = if first { 0.0 } else { r * 1.2 };
        let at = add(add(foot, s, co * side), u, sn * side);
        e.crystals.push(Crystal {
            foot: add(at, d, -back_m),
            dir: d,
            len_m: l + back_m,
            radius_m: r,
            turn: rng.range(0.0, TAU),
            habit,
        });
    }
}

fn crystals(sys: &mut CaveSystem, ci: usize, rng: &mut Rng, p: &CaveParams) -> bool {
    let c = sys.nodes[ci];
    let height = c.pos[1] + c.half_height_m - c.floor_y;
    if !(16.0..=48.0).contains(&c.radius_m) || height < 12.0 {
        return false;
    }
    let ds = doors(sys, &c);
    let ways = lanes(&c, &ds);
    if ways.is_empty() {
        return false;
    }
    let noise = (p.chamber_noise_part * c.half_height_m).min(p.noise_max_m);
    clear_rocks(sys, ci, true);
    flat_floor(sys, ci, p);
    let e = &mut sys.extra;
    let want = ((c.radius_m * c.radius_m * PI / 260.0) as usize).clamp(6, 15);
    let habit = p.forms.habit();
    let mut made = 0;
    for _ in 0..want * 6 {
        if made >= want {
            break;
        }
        let (s, co) = sin_cos(rng.range(0.0, TAU));
        let (foot, dir, back) = if rng.chance(0.5) {
            // On the floor.
            let t = rng.f().sqrt() * 0.8 * c.radius_m;
            let at = [c.pos[0] + co * t, c.floor_y, c.pos[2] + s * t];
            let (a, b) = sin_cos(rng.range(0.0, TAU));
            let tilt = rng.range(0.1, 0.8);
            (at, unit([a * tilt, 1.0, b * tilt]), 2.5)
        } else {
            // Out of a wall, over the room.
            let y = c.floor_y + rng.range(0.15, 0.7) * height;
            let q = ((y - c.pos[1]) / c.half_height_m).clamp(-1.0, 1.0);
            let w = c.radius_m * (1.0 - q * q).max(0.0).sqrt();
            let at = [c.pos[0] + co * w, y, c.pos[2] + s * w];
            let d = unit([-co, rng.range(-0.25, 0.55), -s]);
            (at, d, noise + 3.0)
        };
        let l = (
            7.0f32.max(c.radius_m * 0.28),
            13.0f32.min(height * 0.75).max(7.5),
        );
        let tip = add(foot, dir, l.1);
        let clear = ways.iter().all(|(a, b)| {
            (0..=4).all(|k| {
                let q = add(foot, dir, l.1 * k as f32 / 4.0);
                seg_dist(q, *a, *b) > 5.0
            })
        }) && ds.iter().all(|(q, r, _)| seg_dist(*q, foot, tip) > r + 4.5);
        if !clear {
            continue;
        }
        let n = 3 + (rng.f() * 4.0) as usize;
        cluster(e, rng, foot, dir, n, (l.0, l.1, back), habit);
        made += 1;
    }
    if made < 3 {
        // Too many ways cross the room: it is no crystal room.
        return made > 0;
    }
    let from = ways[0].0;
    e.rooms.push(CaveRoom {
        kind: RoomKind::Crystals,
        node: ci,
        look: [c.pos[0], c.floor_y + height * 0.3, c.pos[2]],
        way: vec![[from[0], c.floor_y + 1.0, from[2]]],
        radius_m: c.radius_m,
    });
    true
}

fn sponge(sys: &mut CaveSystem, ci: usize, rng: &mut Rng, p: &CaveParams) -> bool {
    let c = sys.nodes[ci];
    let height = c.pos[1] + c.half_height_m - c.floor_y;
    if !(28.0..=100.0).contains(&c.radius_m) || height < 18.0 {
        return false;
    }
    let ds = doors(sys, &c);
    let ways = lanes(&c, &ds);
    if ways.is_empty() {
        return false;
    }
    sys.rocks
        .retain(|r| r.node != ci || r.kind == RockKind::Ledge);
    flat_floor(sys, ci, p);
    let mut open: Vec<([f32; 3], [f32; 3], f32)> =
        ways.iter().map(|(a, b)| (*a, *b, 4.2)).collect();
    // A shaft and a high door keep the air in front of them.
    for (q, r, high) in &ds {
        if *high {
            open.push((*q, [q[0], c.floor_y, q[2]], r + 2.0));
        } else {
            open.push((*q, *q, r + 3.0));
        }
    }
    for r in sys.rocks.iter().filter(|r| r.node == ci) {
        for (q, rr) in r.path.iter().zip(&r.radii) {
            open.push((*q, add(*q, [0.0, 1.0, 0.0], 5.0), rr + 1.0));
        }
    }
    // The tunnels go through the sponge at the wall, also those that only
    // pass: without this it closed them (S-259).
    let near = |q: &[f32; 3]| {
        let d = sub(*q, c.pos);
        let (rx, hy) = (c.radius_m + 12.0, c.half_height_m + 12.0);
        len([d[0] / rx, d[1] / hy, d[2] / rx]) < 1.0
    };
    for e in sys.edges.iter().filter(|e| e.kind == EdgeKind::Tunnel) {
        for (w, r) in e.path.windows(2).zip(e.radii.windows(2)) {
            if near(&w[0]) || near(&w[1]) {
                open.push((w[0], w[1], r[0].max(r[1]) + 0.8));
            }
        }
    }
    // A clear place in the middle, with a view up.
    let hub = [c.pos[0], c.floor_y + 2.0, c.pos[2]];
    open.push((hub, add(hub, [0.0, 1.0, 0.0], height * 0.3), 7.0));
    let e = &mut sys.extra;
    let noise = 6.0;
    e.sponges.push(Arc::new(Sponge {
        at: c.pos,
        rx: c.radius_m + noise,
        hy: c.half_height_m + noise,
        cell_m: rng.range(19.0, 30.0).min(height * 0.95),
        level: rng.range(0.62, 0.85),
        mix: if rng.chance(0.35) {
            rng.range(0.5, 1.0)
        } else {
            0.0
        },
        shift: [
            rng.range(0.0, 40.0),
            rng.range(0.0, 40.0),
            rng.range(0.0, 40.0),
        ],
        lanes: open,
        seed: rng.seed ^ (ci as u32).wrapping_mul(0x85EB_CA6B),
    }));
    let from = ways[0].0;
    e.rooms.push(CaveRoom {
        kind: RoomKind::Sponge,
        node: ci,
        look: [c.pos[0], c.floor_y + height * 0.3, c.pos[2]],
        way: vec![[from[0], c.floor_y + 1.0, from[2]]],
        radius_m: c.radius_m,
    });
    true
}

/// The tunnels and rooms of all systems, as points with a radius.
struct Obstacles {
    /// (system, edge or `usize::MAX`, point, radius).
    points: Vec<(usize, usize, [f32; 3], f32)>,
    rooms: Vec<CaveNode>,
}

impl Obstacles {
    fn new(systems: &[CaveSystem]) -> Self {
        let mut points = Vec::new();
        let mut rooms = Vec::new();
        for (si, sys) in systems.iter().enumerate() {
            for (ei, e) in sys.edges.iter().enumerate() {
                if e.kind == EdgeKind::Inside {
                    continue;
                }
                for (w, r) in e.path.windows(2).zip(e.radii.windows(2)) {
                    let n = (len(sub(w[1], w[0])) / 3.0).ceil().max(1.0) as usize;
                    for k in 0..=n {
                        let t = k as f32 / n as f32;
                        points.push((
                            si,
                            ei,
                            add(w[0], sub(w[1], w[0]), t),
                            r[0] + (r[1] - r[0]) * t,
                        ));
                    }
                }
            }
            rooms.extend(sys.nodes.iter().filter(|n| n.kind == NodeKind::Chamber));
        }
        Self { points, rooms }
    }

    /// True if a ball at `p` keeps 4 m from all other tunnels and rooms.
    fn free(&self, si: usize, ei: usize, p: [f32; 3], r: f32) -> bool {
        self.points
            .iter()
            .all(|(s, e, q, qr)| (*s == si && *e == ei) || len(sub(p, *q)) > r + qr + 4.0)
            && self.rooms.iter().all(|c| {
                let q = sub(p, c.pos);
                let k = len([
                    q[0] / (c.radius_m + r + 4.0),
                    q[1] / (c.half_height_m + r + 4.0),
                    q[2] / (c.radius_m + r + 4.0),
                ]);
                k > 1.0 || p[1] + r + 4.0 < c.floor_y
            })
    }
}

/// The points of a tunnel each `step` m: (point, radius).
fn walk_edge(path: &[[f32; 3]], radii: &[f32], step: f32) -> Vec<([f32; 3], f32)> {
    let mut out = Vec::new();
    let mut carry = 0.0;
    for (w, r) in path.windows(2).zip(radii.windows(2)) {
        let d = sub(w[1], w[0]);
        let l = len(d);
        let mut s = carry;
        while s < l {
            let t = s / l;
            out.push((add(w[0], d, t), r[0] + (r[1] - r[0]) * t));
            s += step;
        }
        carry = s - l;
    }
    out
}

/// The longest part of a tunnel that is gentle and outside of the rooms.
fn gentle(
    sys: &CaveSystem,
    pts: &[([f32; 3], f32)],
    slope_max: f32,
    r_min: f32,
    room_gap: f32,
) -> Option<(usize, usize)> {
    let mut best = (0, 0);
    let mut start = None;
    for i in 0..=pts.len() {
        let ok = i < pts.len() && {
            let (a, b) = (
                pts[i.saturating_sub(2)].0,
                pts[(i + 2).min(pts.len() - 1)].0,
            );
            let run = (b[0] - a[0]).hypot(b[2] - a[2]).max(0.1);
            let (p, r) = pts[i];
            (b[1] - a[1]).abs() / run < slope_max
                && r >= r_min
                && sys
                    .mouths
                    .iter()
                    .all(|m| (m.pos[0] - p[0]).hypot(m.pos[2] - p[2]) > m.radius_m + 18.0)
                && sys
                    .nodes
                    .iter()
                    .filter(|n| n.kind == NodeKind::Chamber)
                    .all(|n| {
                        let q = sub(p, n.pos);
                        len([
                            q[0] / (n.radius_m + room_gap),
                            q[1] / (n.half_height_m + room_gap),
                            q[2] / (n.radius_m + room_gap),
                        ]) > 1.0
                    })
        };
        match (ok, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s > best.1 - best.0 {
                    best = (s, i);
                }
                start = None;
            }
            _ => {}
        }
    }
    (best.1 > best.0).then_some(best)
}

fn add_trenches(
    sys: &mut CaveSystem,
    si: usize,
    others: &Obstacles,
    rng: &mut Rng,
    p: &CaveParams,
) {
    let f = &p.forms;
    let deepest = sys.highest_mouth_y() - p.depth_max_m + 3.0;
    let mut ribs_left = 2;
    for ei in 0..sys.edges.len() {
        let e = &sys.edges[ei];
        if e.kind != EdgeKind::Tunnel {
            continue;
        }
        // Fixed draws for each tunnel, so one form does not move another.
        let (r_canyon, r_bed, r_rib) = (rng.f(), rng.f(), rng.f());
        let (d1, d2, d3) = (rng.f(), rng.f(), rng.f());
        const STEP: f32 = 2.0;
        let pts = walk_edge(&e.path, &e.radii, STEP);
        if pts.len() < 8 {
            continue;
        }
        let mut canyon = false;
        if r_canyon < f.canyon_chance {
            if let Some((a, b)) = gentle(sys, &pts, 0.35, 2.6, 2.0) {
                let n = b - a;
                let full = f.canyon_depth_m.0 + (f.canyon_depth_m.1 - f.canyon_depth_m.0) * d1;
                let taper = full * 2.6;
                let long = n as f32 * STEP;
                if long > 2.0 * taper + 8.0 {
                    let mut t = Trench {
                        edge: ei,
                        path: Vec::new(),
                        half_width_m: Vec::new(),
                        depth_m: Vec::new(),
                        rise_m: Vec::new(),
                    };
                    let mut free = true;
                    for (k, (q, r)) in pts[a..b].iter().enumerate() {
                        let s = k as f32 * STEP;
                        let end = s.min(long - s);
                        let d = full * smooth(0.0, taper, end);
                        // The slot swings a little from side to side.
                        let w = (r * 0.36).clamp(1.35, 2.4)
                            * (1.0 + 0.25 * gradient_noise(s / 9.0, d2 * 50.0, 7).value);
                        let y = q[1] - r - d;
                        if d > 1.5 && (y < deepest || !others.free(si, ei, [q[0], y, q[2]], w)) {
                            free = false;
                            break;
                        }
                        t.path.push([q[0], y, q[2]]);
                        t.half_width_m.push(w);
                        t.depth_m.push(d);
                        t.rise_m.push(d + r * 0.7);
                    }
                    if free {
                        let m = n / 2;
                        let q = t.path[m];
                        // From the round top, down along the slot.
                        let b = m.saturating_sub(7);
                        let back = add(t.path[b], [0.0, 1.0, 0.0], t.depth_m[b]);
                        sys.extra.rooms.push(CaveRoom {
                            kind: RoomKind::Canyon,
                            node: ei,
                            look: [q[0], q[1] + 2.0, q[2]],
                            way: vec![[back[0], back[1] + 1.0, back[2]]],
                            radius_m: 18.0,
                        });
                        sys.extra.canyons.push(t);
                        canyon = true;
                    }
                }
            }
        }
        // (The kinds can bring the bed of a river of their own.)
        let own = sys.extra.beds.iter().any(|t| t.edge == ei);
        if !canyon && !own && r_bed < f.bed_chance {
            if let Some((a, b)) = gentle(sys, &pts, 0.28, 1.9, -3.0) {
                let n = b - a;
                if n as f32 * STEP >= 18.0 {
                    let mut t = Trench {
                        edge: ei,
                        path: Vec::new(),
                        half_width_m: Vec::new(),
                        depth_m: Vec::new(),
                        rise_m: Vec::new(),
                    };
                    for (k, (q, r)) in pts[a..b].iter().enumerate() {
                        let end = k.min(n - 1 - k) as f32 * STEP;
                        let next = pts[(a + k + 1).min(pts.len() - 1)].0;
                        let before = pts[(a + k).saturating_sub(1)].0;
                        let h = unit([next[0] - before[0], 0.0, next[2] - before[2]]);
                        // It winds over the floor; the floor of a round
                        // tunnel is higher at the side.
                        let off = r
                            * 0.42
                            * gradient_noise(k as f32 * STEP / 13.0, d3 * 90.0 + ei as f32, 5)
                                .value;
                        let up = r - (r * r - off * off).max(0.0).sqrt();
                        let fade = smooth(0.0, 7.0, end);
                        let d = f.bed_depth_m * (fade * 1.15 - 0.15);
                        t.path
                            .push([q[0] - h[2] * off, q[1] - r + up - d, q[2] + h[0] * off]);
                        t.half_width_m
                            .push((r * 0.42).clamp(0.9, 2.0) * (0.55 + 0.45 * fade));
                        t.depth_m.push(d);
                        t.rise_m.push(0.0);
                    }
                    sys.extra.beds.push(t);
                }
            }
        }
        if ribs_left > 0 && !canyon && r_rib < f.rib_chance {
            if let Some((a, b)) = gentle(sys, &pts, 0.45, 2.4, 1.0) {
                let gap = 4.0 + 2.0 * d1;
                let count = (((b - a) as f32 * STEP) / gap) as usize;
                if count >= 4 {
                    ribs_left -= 1;
                    let mut look = pts[a].0;
                    let mut from = look;
                    for k in 0..count.min(16) {
                        let i = a + ((k as f32 + 0.5) * gap / STEP) as usize;
                        let (q, r) = pts[i.min(b - 1)];
                        if k == 0 {
                            from = q;
                        }
                        if k == count.min(16) / 2 {
                            look = q;
                        }
                        let next = pts[(i + 1).min(pts.len() - 1)].0;
                        let before = pts[i.saturating_sub(1)].0;
                        let h = unit([next[0] - before[0], 0.0, next[2] - before[2]]);
                        let side = [-h[2], 0.0, h[0]];
                        // One rib: an arc from floor to floor over the roof,
                        // thick at its feet, that leans back a little.
                        let thick = (0.2 * r).clamp(0.6, 1.25);
                        let mut path = Vec::new();
                        let mut radii = Vec::new();
                        const N: usize = 10;
                        for j in 0..=N {
                            let u = j as f32 / N as f32;
                            let (sn, co) = sin_cos(-0.62 + (PI + 1.24) * u);
                            let v = 2.0 * u - 1.0;
                            let rr = r + 0.15 * thick;
                            let lean = 0.9 * (1.0 - v * v);
                            path.push([
                                q[0] + side[0] * co * rr + h[0] * lean,
                                q[1] + sn * rr,
                                q[2] + side[2] * co * rr + h[2] * lean,
                            ]);
                            radii.push(thick * (0.75 + 0.6 * v * v));
                        }
                        sys.extra.chains.push(Chain {
                            path,
                            radii,
                            mat: Mat::Bone,
                        });
                    }
                    sys.extra.rooms.push(CaveRoom {
                        kind: RoomKind::Ribs,
                        node: ei,
                        look,
                        way: vec![from],
                        radius_m: 16.0,
                    });
                }
            }
        }
    }
}

/// Adds one grown pillar: a core with a stacked outline, thin pipes along
/// it and small ones beside it.
fn pillar(e: &mut CaveExtra, rng: &mut Rng, foot: [f32; 3], top: f32, r: f32) {
    let h = top - foot[1];
    let n = ((h / (2.2 * r).max(2.5)) as usize).clamp(4, 9);
    let waist = rng.range(0.42, 0.62);
    let turn = rng.range(0.0, TAU);
    let mut path = Vec::new();
    let mut radii = Vec::new();
    for k in 0..=n {
        let t = k as f32 / n as f32;
        // Wide at the foot and the top, thin where the drip stone from
        // above and from below met; each swelling is one time of growth.
        let v = 2.0 * t - 1.0;
        let flare = waist + (1.35 - waist) * v * v * v.abs();
        let swell = if k % 2 == 0 { 1.12 } else { 0.86 } * rng.range(0.9, 1.1);
        let (s, c) = sin_cos(turn + t * 2.0);
        let wander = r * 0.22 * (1.0 - v * v);
        path.push([foot[0] + c * wander, foot[1] + h * t, foot[2] + s * wander]);
        radii.push(r * flare * if k == 0 || k == n { 1.0 } else { swell });
    }
    // The pipes: thin columns that touch the core, some from the roof
    // down, some from the floor up, some all the way.
    let pipes = 5 + (rng.f() * 5.0) as usize;
    for j in 0..pipes {
        let (s, c) = sin_cos(turn + TAU * (j as f32 + rng.range(-0.3, 0.3)) / pipes as f32);
        let rr = (r * rng.range(0.2, 0.34)).max(0.5);
        let (t0, t1) = match (rng.f() * 3.0) as usize {
            0 => (0.0, rng.range(0.35, 0.65)),
            1 => (rng.range(0.4, 0.7), 1.0),
            _ => (0.0, 1.0),
        };
        let at = |t: f32| -> [f32; 3] {
            let x = t * n as f32;
            let i = (x as usize).min(n - 1);
            let u = x - i as f32;
            let q = add(path[i], sub(path[i + 1], path[i]), u);
            let cr = radii[i] + (radii[i + 1] - radii[i]) * u;
            [q[0] + c * cr * 0.95, q[1], q[2] + s * cr * 0.95]
        };
        let m = 5;
        let mut pp = Vec::new();
        let mut pr = Vec::new();
        for i in 0..=m {
            let t = t0 + (t1 - t0) * i as f32 / m as f32;
            pp.push(at(t));
            // A free end is a tip, inside the core.
            let free = (t0 > 0.0 && i == 0) || (t1 < 1.0 && i == m);
            pr.push(if free { 0.35 } else { rr });
        }
        e.chains.push(Chain {
            path: pp,
            radii: pr,
            mat: Mat::Calcite,
        });
    }
    // Small ones beside it, from the floor.
    for _ in 0..2 + (rng.f() * 3.0) as usize {
        let (s, c) = sin_cos(rng.range(0.0, TAU));
        let d = r * rng.range(1.7, 2.5) + 0.8;
        let l = (h * rng.range(0.08, 0.22)).clamp(1.5, 7.0) + 3.0;
        let b = (l * 0.16).clamp(0.6, 1.3);
        let q = [foot[0] + c * d, foot[1], foot[2] + s * d];
        e.chains.push(Chain {
            path: vec![
                q,
                [q[0], q[1] + l * 0.5, q[2]],
                [q[0], q[1] + l * 0.62, q[2]],
                [q[0], q[1] + l, q[2]],
            ],
            radii: vec![b * 1.3, b * 0.72, b * 0.8, 0.4],
            mat: Mat::Calcite,
        });
    }
    e.chains.push(Chain {
        path,
        radii,
        mat: Mat::Calcite,
    });
}

/// Turns the plain columns (a smooth cone up and a smooth cone down) into
/// grown pillars at the same places.
fn add_pillars(sys: &mut CaveSystem, rng: &mut Rng, p: &CaveParams) {
    let mut grown: Vec<([f32; 3], f32, f32)> = Vec::new();
    let chance = p.forms.pillar_chance;
    sys.rocks.retain(|r| {
        if r.kind != RockKind::Column || !rng.chance(chance) {
            return true;
        }
        let (a, b) = (r.path[0], r.path[r.path.len() - 1]);
        grown.push((a, b[1], r.radii[0] / 1.4));
        false
    });
    for (foot, top, r) in grown {
        pillar(&mut sys.extra, rng, foot, top, r.min(7.0));
    }
}

/// Makes the SDF shapes of the special forms of a system.
pub(super) fn shapes(sys: &CaveSystem, params: &CaveParams, out: &mut Vec<Shape>) {
    let e = &sys.extra;
    let k = params.smooth_m;
    let system = sys.index as u16;
    let path_of = |p: [f32; 3]| {
        // The way to the mouth: over the node that gives the shortest one.
        // It is never 0: that value marks the open cut in front of a mouth.
        sys.nodes
            .iter()
            .map(|n| n.mouth_path_m + len(sub(n.pos, p)))
            .fold(f32::INFINITY, f32::min)
            .clamp(1.0, 1e6)
    };
    let hollows = e
        .basins
        .iter()
        .map(|b| (b, b.at[1] - b.hy - 2.0, Owner::Edge))
        .chain(e.alcoves.iter().map(|(b, y)| (b, *y, Owner::Carve)));
    for (b, floor_y, owner) in hollows {
        let ratio = b.rx / b.hy;
        let noise = 0.1 * b.hy;
        let rough = 0.25;
        let reach = FAR_M + 2.0 * k + noise + rough;
        let side = b.rx + reach * ratio;
        let path = path_of(b.at);
        out.push(Shape {
            form: Form::Chamber {
                c: b.at,
                rx: b.rx,
                hy: b.hy,
                ratio,
                floor_y,
            },
            noise_m: noise,
            rough_m: rough,
            layer_m: 0.0,
            relief_m: 0.0,
            grain: super::grain::Grain::Soft,
            tread_m: 0.0,
            join_m: params.smooth_m,
            detail_m: rough,
            reach_m: reach,
            lip: 1.0,
            lo: [b.at[0] - side, b.at[1] - b.hy - reach, b.at[2] - side],
            hi: [b.at[0] + side, b.at[1] + b.hy + reach, b.at[2] + side],
            system,
            owner,
            path_a: path,
            path_b: path,
            mat: Mat::Wall,
            far: false,
            ball: None,
            calm: Vec::new(),
            shores: Vec::new(),
        });
    }
    let rock = |form: Form, noise: f32, rough: f32, lip: f32, mat: Mat| {
        let reach = DEEP_M + params.rock_smooth_m + noise + rough;
        // The sponge is the walls of its room, also from far away.
        let far = matches!(form, Form::Sponge(_));
        Shape {
            form,
            noise_m: noise,
            rough_m: rough,
            layer_m: 0.0,
            relief_m: 0.0,
            grain: super::grain::Grain::Soft,
            tread_m: 0.0,
            join_m: params.smooth_m,
            detail_m: rough,
            reach_m: reach,
            lip,
            lo: [0.0; 3],
            hi: [0.0; 3],
            system,
            owner: Owner::Rock,
            path_a: f32::INFINITY,
            path_b: f32::INFINITY,
            mat,
            far,
            ball: None,
            calm: Vec::new(),
            shores: Vec::new(),
        }
    };
    for b in &e.mounds {
        let ratio = b.rx / b.hy;
        let mut s = rock(
            Form::Chamber {
                c: b.at,
                rx: b.rx,
                hy: b.hy,
                ratio,
                floor_y: b.at[1] - b.hy - 2.0,
            },
            0.6,
            0.3,
            1.0,
            Mat::Wall,
        );
        let side = b.rx + s.reach_m * ratio;
        s.lo = [b.at[0] - side, b.at[1] - b.hy - s.reach_m, b.at[2] - side];
        s.hi = [b.at[0] + side, b.at[1] + b.hy + s.reach_m, b.at[2] + side];
        out.push(s);
    }
    let around = |s: &mut Shape, a: [f32; 3], b: [f32; 3], r: f32| {
        let g = r + s.reach_m;
        s.lo = [0, 1, 2].map(|i| a[i].min(b[i]) - g);
        s.hi = [0, 1, 2].map(|i| a[i].max(b[i]) + g);
    };
    for c in &e.chains {
        for (w, r) in c.path.windows(2).zip(c.radii.windows(2)) {
            let ab = sub(w[1], w[0]);
            let l2 = dot(ab, ab).max(1e-6);
            let small = r[0].min(r[1]);
            let bone = c.mat == Mat::Bone;
            let mut s = rock(
                Form::Tube {
                    a: w[0],
                    ab,
                    inv_len2: 1.0 / l2,
                    ra: r[0],
                    rb: r[1],
                },
                if bone { 0.0 } else { (0.16 * small).min(0.8) },
                if bone { 0.0 } else { (0.1 * small).min(0.35) },
                1.0 + (r[1] - r[0]).abs() / l2.sqrt(),
                c.mat,
            );
            around(&mut s, w[0], w[1], r[0].max(r[1]));
            out.push(s);
        }
    }
    for c in &e.crystals {
        // The round body is inside the faces.
        let (round, end) = c.body();
        let b = add(c.foot, c.dir, end);
        let ab = sub(b, c.foot);
        let mut s = rock(
            Form::Tube {
                a: c.foot,
                ab,
                inv_len2: 1.0 / dot(ab, ab).max(1e-6),
                ra: c.radius_m * round[0],
                rb: c.radius_m * round[1],
            },
            0.0,
            0.0,
            1.02,
            Mat::Crystal,
        );
        around(&mut s, c.foot, b, c.radius_m);
        out.push(s);
    }
    for g in &e.sponges {
        let mut s = rock(Form::Sponge(g.clone()), 0.35, 0.3, 1.6, Mat::Bone);
        let (rx, hy) = (g.rx + 1.7 * s.reach_m, g.hy + 1.7 * s.reach_m);
        s.lo = [g.at[0] - rx, g.at[1] - hy, g.at[2] - rx];
        s.hi = [g.at[0] + rx, g.at[1] + hy, g.at[2] + rx];
        out.push(s);
    }
    for g in &e.gours {
        let mut s = rock(Form::Gours(g.clone()), 0.0, 0.05, 1.3, Mat::Travertine);
        let far = g.far_m() + 2.6 * s.reach_m;
        let up = g.height_m + 2.0 * g.step_m + 2.7 * s.reach_m;
        s.lo = [g.at[0] - far, g.at[1] - 14.0, g.at[2] - far];
        s.hi = [g.at[0] + far, g.at[1] + up, g.at[2] + far];
        out.push(s);
    }
    for t in &e.canyons {
        for i in 0..t.path.len().saturating_sub(1) {
            let (a, b) = (t.path[i], t.path[i + 1]);
            let w = (t.half_width_m[i] + t.half_width_m[i + 1]) * 0.5;
            let rise = (t.rise_m[i] + t.rise_m[i + 1]) * 0.5;
            let d = sub(b, a);
            let l = len(d).max(1e-3);
            let ex = d.map(|v| v / l);
            let side = unit([-ex[2], 0.0, ex[0]]);
            let up = cross(side, ex);
            let up = if up[1] < 0.0 { up.map(|v| -v) } else { up };
            let half = rise * 0.5;
            let mid = add(a, up, half);
            // The walls of the slot are wavy (scallops), its floor is not.
            let (noise, rough) = (0.3, 0.45);
            let reach = FAR_M + 2.0 * k + noise + rough;
            let path = path_of(a);
            let mut s = Shape {
                form: Form::Slab {
                    a: mid,
                    e: ex,
                    s: side,
                    u: up,
                    len: l,
                    w,
                    t: half,
                },
                noise_m: noise,
                rough_m: rough,
                layer_m: params.strata_depth_m * 0.35,
                relief_m: 0.0,
                grain: super::grain::Grain::Soft,
                tread_m: 0.0,
                join_m: params.smooth_m,
                detail_m: rough + 0.5 * params.strata_depth_m * 0.35,
                reach_m: reach,
                lip: 1.0,
                lo: [0.0; 3],
                hi: [0.0; 3],
                system,
                owner: Owner::Edge,
                path_a: path,
                path_b: path,
                mat: Mat::Wall,
                far: false,
                ball: None,
                calm: Vec::new(),
                shores: Vec::new(),
            };
            around(&mut s, mid, add(mid, ex, l), half.max(w) + 1.5 * half);
            out.push(s);
        }
    }
    for t in &e.beds {
        // The bumps of the bed are the bumps of its tunnel, so the bed
        // stays the same depth under the floor.
        let edge = &sys.edges[t.edge];
        let big = edge.radii.iter().fold(0.0f32, |m, r| m.max(*r));
        let noise = (params.tunnel_noise_part * big).min(params.noise_max_m);
        for i in 0..t.path.len().saturating_sub(1) {
            let ball = |j: usize| {
                let (w, d) = (t.half_width_m[j], params.forms.bed_depth_m);
                let r = (w * w + d * d) / (2.0 * d);
                (add(t.path[j], [0.0, 1.0, 0.0], r), r)
            };
            let ((a, ra), (b, rb)) = (ball(i), ball(i + 1));
            let ab = sub(b, a);
            let l2 = dot(ab, ab).max(1e-6);
            let rough = 0.12;
            let mut s = Shape {
                form: Form::Tube {
                    a,
                    ab,
                    inv_len2: 1.0 / l2,
                    ra,
                    rb,
                },
                noise_m: noise,
                rough_m: rough,
                layer_m: 0.0,
                relief_m: 0.0,
                grain: super::grain::Grain::Soft,
                tread_m: 0.0,
                join_m: params.smooth_m,
                detail_m: rough,
                reach_m: FAR_M + CARVE_SMOOTH_M + noise + rough,
                lip: 1.0 + (rb - ra).abs() / l2.sqrt(),
                lo: [0.0; 3],
                hi: [0.0; 3],
                system,
                owner: Owner::Carve,
                path_a: f32::INFINITY,
                path_b: f32::INFINITY,
                mat: Mat::Wall,
                far: false,
                ball: None,
                calm: Vec::new(),
                shores: Vec::new(),
            };
            around(&mut s, a, b, ra.max(rb));
            out.push(s);
        }
    }
}

/// A bed joins the floor with a small round edge.
pub(super) const CARVE_SMOOTH_M: f32 = 0.7;

impl Crystal {
    /// Points on the edge of the foot: the corners, and the middle of each
    /// side (a side can cross a hollow between two corners in the rock).
    fn foot_ring(&self) -> Vec<[f32; 3]> {
        let low = |p: &[f32; 3]| dot(sub(*p, self.foot), self.dir).abs() < 0.01;
        self.faces()
            .iter()
            .flat_map(|(t, _)| (0..3).map(|k| (t[k], t[(k + 1) % 3])))
            .filter(|(a, b)| low(a) && low(b))
            .flat_map(|(a, b)| [a, [0, 1, 2].map(|k| 0.5 * (a[k] + b[k])), b])
            .collect()
    }

    /// The height of the upper pyramid.
    fn pyramid_m(&self) -> f32 {
        (self.radius_m * self.habit.point).min(self.len_m * 0.7)
    }

    /// The round body of the crystal in the field: how thick it is at its
    /// foot and at its end (parts of the radius), and where the middle of
    /// its round end is, from the foot.
    pub(super) fn body(&self) -> ([f32; 2], f32) {
        let r = self.radius_m;
        let h = &self.habit;
        // The circle in the ring of the sides, next to the one in a cube.
        let round = h.flat.0.min(h.flat.1).max(0.5 * h.flat.0)
            * crate::detmath::sin_cos(PI / f32::from(h.sides)).1
            / 0.707;
        match h.build {
            // Six sides are nearly round.
            Build::Prism if h.sides == 6 && h.flat.1 > 0.8 => ([0.93, 0.85], self.len_m - r),
            Build::Prism => {
                let wide = 0.7 * round;
                ([wide, 0.9 * wide], self.len_m - r * (0.5 * h.point + wide))
            }
            Build::Block => ([0.7, 0.7], self.len_m - 0.7 * r),
            Build::Pyramids => {
                let wide = if h.point > 1.5 { 0.6 } else { 0.55 };
                (
                    [0.4 * round.min(1.0), wide * round.min(1.0)],
                    self.len_m - self.pyramid_m(),
                )
            }
        }
    }

    /// The faces of the crystal: triangles with flat normals, clockwise
    /// seen from the air. The foot has no face (it is in the rock).
    pub fn faces(&self) -> Vec<([[f32; 3]; 3], [f32; 3])> {
        let d = self.dir;
        let s = unit(if d[1].abs() > 0.9 {
            cross(d, [1.0, 0.0, 0.0])
        } else {
            cross(d, [0.0, 1.0, 0.0])
        });
        let u = cross(d, s);
        let (sides, flat) = (self.habit.sides as usize, self.habit.flat);
        let ring = |along: f32, r: f32| -> Vec<[f32; 3]> {
            (0..sides)
                .map(|k| {
                    let (sn, co) = sin_cos(TAU * k as f32 / sides as f32);
                    let (x, y) = (co * r * flat.0, sn * r * flat.1);
                    let (st, ct) = sin_cos(self.turn);
                    let (x, y) = (x * ct - y * st, x * st + y * ct);
                    add(add(add(self.foot, d, along), s, x), u, y)
                })
                .collect()
        };
        let r = self.radius_m;
        let (low, high, tip) = match self.habit.build {
            Build::Prism => (
                ring(0.0, r * 1.05),
                ring(self.len_m - self.habit.point * r, r * 0.95),
                // The point is a slanted edge, not the tip of a pencil.
                add(add(self.foot, d, self.len_m), s, self.habit.slant * r),
            ),
            Build::Block => (
                ring(0.0, r),
                ring(self.len_m, r),
                add(self.foot, d, self.len_m),
            ),
            Build::Pyramids => {
                let high = self.pyramid_m();
                let foot = (1.0 - (self.len_m - high) / high).max(0.4);
                (
                    ring(0.0, r * foot),
                    ring(self.len_m - high, r),
                    add(self.foot, d, self.len_m),
                )
            }
        };
        let mut out = Vec::new();
        let axis = add(self.foot, d, self.len_m * 0.5);
        let mut tri = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
            let mut n = unit(cross(sub(b, a), sub(c, a)));
            // Outward: away from the axis (or along it at the point).
            let m = [0, 1, 2].map(|i| (a[i] + b[i] + c[i]) / 3.0);
            let v = sub(m, axis);
            let v = add(v, d, -dot(v, d) * 0.9);
            // Godot: the front face is clockwise, so the cross product of
            // the edges points away from the eye.
            if dot(n, v) > 0.0 {
                out.push(([a, c, b], n));
            } else {
                n = n.map(|v| -v);
                out.push(([a, b, c], n));
            }
        };
        for k in 0..sides {
            let m = (k + 1) % sides;
            tri(low[k], low[m], high[m]);
            tri(low[k], high[m], high[k]);
            tri(high[k], high[m], tip);
        }
        out
    }

    /// A point of the crystal in the air of the room: its mesh goes into
    /// the chunk of this point.
    pub fn middle(&self) -> [f32; 3] {
        add(self.foot, self.dir, self.len_m * 0.6)
    }
}

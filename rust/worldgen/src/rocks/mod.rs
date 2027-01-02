//! The rock forms on the surface of a zone: arches, natural bridges,
//! hoodoos, spires, mesas, buttes, rock shelves, ledges in bands, tors,
//! balanced rocks and boulder fields.
//!
//! **Math, not models.** Each form is a signed distance field (`sdf.rs`):
//! a few simple parts joined with a smooth union, then bent by a domain
//! warp, made rough by 3D noise, cut into layers (strata) and broken by
//! Voronoi joints. Surface Nets makes the mesh (`mesh.rs`). No two forms
//! are the same.
//!
//! **Each world has its own mix.** The wildness of the zone recipe
//! (`recipe.rs`) chooses a temper (plain, mundane, wild or
//! extraordinary) and how many and how big the forms are. The ground
//! colours of the recipe (`looks.rs`) give the rock colours. The seed
//! chooses the weight of each kind (some kinds are missing) and the look
//! of the rock (bent, rough, layered, jointed). A plain world
//! has a few boulders and tors. An extraordinary world has giant arches,
//! tall spires and forests of hoodoos.
//!
//! **The forms meet the ground.** The walls go straight into the
//! ground, and the colour at the foot is the colour of the ground. Under
//! the ground, the form goes down `SKIRT_M`, so no crack shows. A part of a mesh that does not reach the ground (a loose
//! bit of noise) is removed.
//!
//! **Where.** Not in or near water, rivers, falls, cave mouths, the start
//! point, the obstacles or the smoke edge, and not over a thin cave roof.
//!
//! This layer does not change the heightmap, the water, the caves or the
//! scatter, so the zone fingerprint does not move.

pub mod columns;
pub mod kinds;
mod lintel;
pub mod logs;
pub mod mesh;
pub mod portal;
pub mod sdf;
pub mod shapes;
pub mod strata;
pub mod views;

use crate::caves::Caves;
use crate::detmath::sin_cos;
use crate::giants::Giants;
use crate::highlands::Zone;
use crate::looks::GroundPalette;
use crate::noise::hash2;
use crate::obstacles::Obstacle;
use crate::recipe::{Dial, Mode, ZoneRecipe};
use crate::scatter::{exclusions, ScatterParams};
use kinds::{Ctx, Draft, Route};
use rayon::prelude::*;
use sdf::{add, length, normalize, sub, Fabric, Look, Part, V3};
use shapes::Shape;
use strata::Strata;

/// The form goes this far below the ground, so no crack shows.
pub const SKIRT_M: f32 = 2.0;
/// The fillet tail sinks this far under the ground, so the fillet and the
/// terrain do not fight.
pub const FILLET_SINK_M: f32 = 0.15;
/// No form within this distance of the zone edge (the smoke edge).
pub const EDGE_KEEP_M: f32 = 200.0;
/// The most near triangles that the forms of a zone should make (a guess
/// for the Intel GPU; the audit rule `rock_triangles` checks the real
/// number).
pub const TRIANGLE_BUDGET: f32 = 290_000.0;
/// The radius from the zone centre inside which the forms stand: where
/// the smoke front never comes (`caves::safe_radius`, 584 m in a 2 km
/// zone), so the bear can reach every form and does not die there.
pub fn rock_radius(half_size_m: f32) -> f32 {
    crate::caves::safe_radius(half_size_m, &crate::smoke::SmokeParams::default(), 0.0)
}

/// The cell of the keep-out map, in metres.
const KEEP_CELL_M: f32 = 4.0;

/// The kinds of rock form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Mesa,
    Butte,
    Arch,
    Bridge,
    Hoodoos,
    Spire,
    Shelf,
    Ledges,
    Tor,
    Balanced,
    Boulders,
    Columns,
    Amphitheatre,
    Fins,
    Yardangs,
    StoneForest,
    Dome,
    Dyke,
    Concretions,
    StoneCircle,
    Gyroid,
    Lattice,
    Ribs,
    Helix,
    Knot,
    Chimneys,
    Blades,
    Logs,
    Towers,
}

/// The number of kinds.
pub const KINDS: usize = 29;
/// The kinds of the first build. The plain recipe has only these, so the
/// plain zones of the tests and the bot keep their mix.
const FIRST_KINDS: usize = 11;
/// The kinds up to the knots. The kinds after them belong to the chemistry
/// of a world ([`mineral_kinds`]).
const DICE_KINDS: usize = 25;
const MINERAL_KINDS: usize = 2;

/// How much of the chimneys and of the blades a world has, by the name of its
/// ground colours. Chimneys grow where water runs through rock with olivine
/// or at the floor of a sea that dried. Blades grow where a solid goes into the
/// air, as sulphur and salt frost do.
fn mineral_kinds(ground_name: &str) -> [f32; MINERAL_KINDS] {
    match ground_name {
        "olivine" => [1.6, 0.0],
        "salt pan" => [1.2, 0.8],
        "copper" => [0.8, 0.0],
        "sulphur" => [0.5, 1.6],
        "teal salt" => [0.6, 0.6],
        _ => [0.0; MINERAL_KINDS],
    }
}

impl Kind {
    pub const ALL: [Kind; KINDS] = [
        Kind::Mesa,
        Kind::Butte,
        Kind::Arch,
        Kind::Bridge,
        Kind::Hoodoos,
        Kind::Spire,
        Kind::Shelf,
        Kind::Ledges,
        Kind::Tor,
        Kind::Balanced,
        Kind::Boulders,
        Kind::Columns,
        Kind::Amphitheatre,
        Kind::Fins,
        Kind::Yardangs,
        Kind::StoneForest,
        Kind::Dome,
        Kind::Dyke,
        Kind::Concretions,
        Kind::StoneCircle,
        Kind::Gyroid,
        Kind::Lattice,
        Kind::Ribs,
        Kind::Helix,
        Kind::Knot,
        Kind::Chimneys,
        Kind::Blades,
        Kind::Logs,
        Kind::Towers,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Mesa => "mesa",
            Kind::Butte => "butte",
            Kind::Arch => "arch",
            Kind::Bridge => "natural bridge",
            Kind::Hoodoos => "hoodoos",
            Kind::Spire => "spire",
            Kind::Shelf => "rock shelf",
            Kind::Ledges => "ledges",
            Kind::Tor => "tor",
            Kind::Balanced => "balanced rock",
            Kind::Boulders => "boulder field",
            Kind::Columns => "basalt columns",
            Kind::Amphitheatre => "amphitheatre",
            Kind::Fins => "fins",
            Kind::Yardangs => "yardangs",
            Kind::StoneForest => "stone forest",
            Kind::Dome => "dome",
            Kind::Dyke => "dyke",
            Kind::Concretions => "concretions",
            Kind::StoneCircle => "stone circle",
            Kind::Gyroid => "gyroid",
            Kind::Lattice => "lattice shell",
            Kind::Ribs => "ribs",
            Kind::Helix => "helix spire",
            Kind::Knot => "knot",
            Kind::Chimneys => "chimneys",
            Kind::Blades => "blades",
            Kind::Logs => "stone logs",
            Kind::Towers => "lake towers",
        }
    }

    /// Tells if the kind is one that no real place on Earth has. Such
    /// kinds come more often in a strange world.
    pub fn is_strange(self) -> bool {
        matches!(
            self,
            Kind::Gyroid | Kind::Lattice | Kind::Ribs | Kind::Helix | Kind::Knot
        )
    }

    /// The place in the order of the placement: the kinds that need the
    /// most room or the flattest ground come first.
    fn rank(self) -> u8 {
        match self {
            Kind::Mesa | Kind::Dome | Kind::Fins => 0,
            Kind::Butte
            | Kind::Amphitheatre
            | Kind::Yardangs
            | Kind::Dyke
            | Kind::StoneForest
            | Kind::Columns => 1,
            Kind::StoneCircle
            | Kind::Ribs
            | Kind::Gyroid
            | Kind::Lattice
            | Kind::Knot
            | Kind::Helix
            | Kind::Arch
            | Kind::Chimneys
            | Kind::Blades
            | Kind::Logs
            | Kind::Towers
            | Kind::Bridge => 2,
            Kind::Hoodoos | Kind::Spire => 3,
            Kind::Shelf | Kind::Ledges => 4,
            Kind::Tor | Kind::Balanced | Kind::Concretions => 5,
            Kind::Boulders => 6,
        }
    }

    /// The kinds that need wide flat ground and still look right at half
    /// the size. Fins and yardangs do not: their lanes keep one width.
    fn can_be_smaller(self) -> bool {
        matches!(
            self,
            Kind::Mesa | Kind::Dome | Kind::Butte | Kind::Amphitheatre | Kind::StoneCircle
        )
    }

    /// The name in file names and in the kinds of the look tour.
    pub fn slug(self) -> String {
        self.name().replace(' ', "_")
    }

    fn index(self) -> usize {
        Kind::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }
}

/// The character of the rocks of a world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Temper {
    /// A few boulders, tors and ledges.
    Plain,
    /// Some of everything, of normal size.
    Mundane,
    /// Many forms, big arches and hoodoo fields.
    Wild,
    /// Giant forms, tall spires, strange colours.
    Extraordinary,
}

impl Temper {
    pub fn name(self) -> &'static str {
        match self {
            Temper::Plain => "plain",
            Temper::Mundane => "mundane",
            Temper::Wild => "wild",
            Temper::Extraordinary => "extraordinary",
        }
    }
}

/// The rock colours of a world (red, green, blue, 0 to 1, sRGB).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub name: &'static str,
    /// The colour of the soft layers.
    pub soft: [f32; 3],
    /// The colour of the hard layers.
    pub hard: [f32; 3],
    /// The colour of the dust on the tops.
    pub dust: [f32; 3],
    /// The minerals of some layers, and the part of the layers with one.
    pub seams: [[f32; 3]; 3],
    pub seam_part: f32,
}

impl Palette {
    /// The rock colours of a zone from its ground colours: the soft
    /// layers are the steep rock of the ground, the hard layers are
    /// between the rock and the bands of the ground, a little lighter, and
    /// the dust is the flat ground. A wilder zone has more contrast
    /// between the layers.
    pub fn from_ground(ground: &GroundPalette, name: &'static str, wild: f32) -> Self {
        let band = 0.35 + 0.5 * wild.clamp(0.0, 1.0);
        let mut hard = [0.0; 3];
        let mut dust = [0.0; 3];
        for i in 0..3 {
            let h = ground.rock[i] + (ground.band[i] - ground.rock[i]) * band;
            hard[i] = (h * 1.15).min(0.95);
            dust[i] = 0.5 * (ground.flat[i] + ground.flat2[i]);
        }
        Self {
            name,
            soft: ground.rock,
            hard,
            dust,
            seams: ground.seams,
            seam_part: ground.seam_part,
        }
    }

    /// The colour of the rock at a place `u` of the table of the layers
    /// (1 is one period): the same as the texture of the shader.
    pub fn layer(&self, strata: &Strata, u: f32) -> [f32; 3] {
        let i = ((u - u.floor()) * strata::TABLE_N as f32) as usize;
        self.layer_at(strata, i.min(strata::TABLE_N - 1))
    }

    /// The colour of one sample of the table.
    pub fn layer_at(&self, strata: &Strata, i: usize) -> [f32; 3] {
        let (soft, tone) = (strata.soft[i], strata.tone[i]);
        let at = strata.mineral[i] / self.seam_part.max(1e-3);
        let own = (at < 1.0).then(|| self.seams[(at * 2.999) as usize]);
        let mut c = [0.0; 3];
        for (k, c) in c.iter_mut().enumerate() {
            let mut base = self.hard[k] + (self.soft[k] - self.hard[k]) * soft;
            if let Some(own) = own {
                base += (own[k] - base) * 0.8;
            }
            *c = (base * (1.0 + 0.16 * tone)).clamp(0.0, 1.0);
        }
        c
    }
}

/// The rock style of a world: what the seed chose.
#[derive(Clone, Debug, PartialEq)]
pub struct RockStyle {
    pub temper: Temper,
    /// The number of forms that the placement tries to put.
    pub target: u32,
    /// The weight of each kind, in the order of [`Kind::ALL`].
    pub weights: [f32; KINDS],
    /// The groups of towers in the lakes, over the target.
    pub towers: u32,
    /// Multiplies the size of the forms.
    pub size_scale: f32,
    /// The part of the forms near a group centre (0 to 1).
    pub grouping: f32,
    pub palette: Palette,
    pub look: Look,
}

/// A small random number generator from the hash of `noise.rs`.
pub(crate) struct Rng {
    seed: u32,
    n: i32,
}

impl Rng {
    pub(crate) fn new(seed: u32, stream: u32) -> Self {
        Self {
            seed: seed ^ stream.wrapping_mul(0x9E37_79B9),
            n: 0,
        }
    }

    pub(crate) fn u32(&mut self) -> u32 {
        self.n = self.n.wrapping_add(1);
        hash2(self.n, 0x5EED, self.seed)
    }

    /// A number from 0 to 1.
    pub(crate) fn f(&mut self) -> f32 {
        (self.u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    pub(crate) fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }

    pub(crate) fn int(&mut self, a: u32, b: u32) -> u32 {
        a + self.u32() % (b - a + 1)
    }
}

/// The wildness where each temper starts. The last two are the cuts of
/// `WildClass` (`recipe.rs`), so a wild world has wild rocks and an
/// extraordinary world has extraordinary rocks. A calm world below the
/// first cut is plain; the rest of the calm worlds and the ordinary
/// worlds are mundane. In a hundred seeded worlds that is near 23 plain,
/// 47 mundane, 20 wild and 10 extraordinary (the wildness is
/// `unit ^ 2.2`).
pub const TEMPER_CUTS: [f32; 3] = [0.04, 0.45, 0.8];

impl RockStyle {
    /// Chooses the style of a world from its recipe: the wildness of the
    /// zone sets the temper and the count, and the ground colours of the
    /// zone set the rock colours. So the rocks agree with the rest of the
    /// world. The plain recipe (the tests and the bot) gets a middle
    /// style with all kinds.
    pub fn for_recipe(recipe: &ZoneRecipe) -> Self {
        let plain = recipe.mode == Mode::Plain;
        let mut style = Self::for_world(
            recipe.zone_seed(),
            recipe.dials.wild,
            recipe.dials.get(Dial::Strange),
            plain,
            &recipe.looks.ground,
            recipe.looks.palette_name(),
        );
        // The bare lands show what rock and water make by themselves: no
        // lattices, no ribs like bones, and no ring that someone set up (Mikey,
        // 2026-12-26: plain worlds, no skeletons).
        if recipe.highlands.land.is_some() {
            for k in Kind::ALL.into_iter().take(DICE_KINDS) {
                if k.is_strange() || k == Kind::StoneCircle {
                    style.weights[k.index()] = 0.0;
                }
            }
            if style.weights.iter().all(|w| *w <= 0.0) {
                style.weights[Kind::Boulders.index()] = 1.0;
            }
        }
        if let Some(own) = &recipe.looks.mineral {
            style.weights[DICE_KINDS..][..MINERAL_KINDS].copy_from_slice(&own.rock_forms());
        }
        // Where springs with lime come up in a salt lake, towers grow in it.
        if !plain {
            let more = crate::noise::hash01(9, 9, recipe.zone_seed() ^ 0x7FA);
            style.towers = if more < 0.35 {
                0
            } else {
                (6.0 + 12.0 * more) as u32
            };
        }
        // Stone trees come out of soft rock that lies in layers, and out of
        // the sand of a desert.
        let land = &recipe.highlands;
        let chance = match (land.slots.most > 0, land.dunes.height_m > 0.0) {
            (true, _) => 0.7,
            (_, true) => 0.4,
            _ => 0.0,
        };
        if crate::noise::hash01(7, 7, recipe.zone_seed() ^ 0x1065) < chance {
            style.weights[Kind::Logs.index()] = 0.22 * style.weights.iter().sum::<f32>();
        }
        style
    }

    /// The style from a seed, a wildness (0 to 1), a strangeness (-1 to 1)
    /// and the ground colours.
    pub fn for_world(
        seed: u32,
        wild: f32,
        strange: f32,
        plain: bool,
        ground: &GroundPalette,
        ground_name: &'static str,
    ) -> Self {
        let mut r = Rng::new(seed, 0xA0C5);
        let wild = wild.clamp(0.0, 1.0);
        let (temper, lo_w, hi_w) = if plain {
            (Temper::Mundane, 0.0, 1.0)
        } else if wild < TEMPER_CUTS[0] {
            (Temper::Plain, 0.0, TEMPER_CUTS[0])
        } else if wild < TEMPER_CUTS[1] {
            (Temper::Mundane, TEMPER_CUTS[0], TEMPER_CUTS[1])
        } else if wild < TEMPER_CUTS[2] {
            (Temper::Wild, TEMPER_CUTS[1], TEMPER_CUTS[2])
        } else {
            (Temper::Extraordinary, TEMPER_CUTS[2], 1.0)
        };
        // Where the zone is inside its temper, 0 to 1. A wilder zone gets
        // more and bigger forms than a calmer zone of the same temper.
        let inside = if plain {
            0.5
        } else {
            ((wild - lo_w) / (hi_w - lo_w)).clamp(0.0, 1.0)
        };
        // The base weights of each kind for each temper, in the order of
        // `Kind::ALL`: mesa, butte, arch, bridge, hoodoos, spire, shelf,
        // ledges, tor, balanced, boulders.
        let base: [f32; 11] = match temper {
            Temper::Plain => [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.6, 0.8, 1.0, 0.2, 1.6],
            Temper::Mundane => [0.3, 0.4, 0.5, 0.4, 0.6, 0.3, 0.8, 0.8, 1.0, 0.4, 1.2],
            Temper::Wild => [0.6, 0.6, 1.0, 0.7, 1.2, 0.7, 0.7, 0.8, 0.8, 0.6, 0.8],
            Temper::Extraordinary => [0.7, 0.8, 1.4, 0.9, 1.3, 1.3, 0.6, 0.7, 0.6, 1.0, 0.6],
        };
        let mut weights = [0.0; KINDS];
        for (w, b) in weights.iter_mut().zip(base) {
            // A random factor squared: some kinds are rare or missing in
            // a world, others are common. The plain recipe keeps all kinds
            // of the first build.
            let f = r.f();
            let f = if plain {
                1.0
            } else if f < 0.38 {
                0.0
            } else {
                f * f * 2.0
            };
            *w = b * f;
        }
        if !plain {
            // The second set of kinds, from its own dice: columns,
            // amphitheatre, fins, yardangs, stone forest, dome, dyke,
            // concretions, stone circle, gyroid, lattice, ribs, helix, knot.
            let more: [f32; DICE_KINDS - FIRST_KINDS] = match temper {
                Temper::Plain => [
                    0.2, 0.0, 0.0, 0.3, 0.0, 0.3, 0.3, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                ],
                Temper::Mundane => [
                    0.6, 0.2, 0.4, 0.5, 0.4, 0.6, 0.6, 0.5, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0,
                ],
                Temper::Wild => [
                    0.9, 0.5, 0.9, 0.7, 0.8, 0.5, 0.6, 0.5, 0.4, 0.35, 0.3, 0.45, 0.4, 0.3,
                ],
                Temper::Extraordinary => [
                    0.8, 0.7, 0.8, 0.5, 0.9, 0.4, 0.5, 0.4, 0.5, 1.0, 0.9, 1.0, 1.0, 0.9,
                ],
            };
            let mut d = Rng::new(seed, 0x2ED5);
            for (i, b) in more.into_iter().enumerate() {
                let f = d.f();
                let f = if f < 0.42 { 0.0 } else { f * f * 2.0 };
                let odd = if Kind::ALL[FIRST_KINDS + i].is_strange() {
                    0.6 + 0.8 * strange.clamp(0.0, 1.0)
                } else {
                    1.0
                };
                weights[FIRST_KINDS + i] = b * f * odd;
            }
            // One or two kinds are the mark of the world.
            let live: Vec<usize> = (0..DICE_KINDS).filter(|i| weights[*i] > 0.0).collect();
            for _ in 0..2 {
                if !live.is_empty() {
                    weights[live[d.int(0, live.len() as u32 - 1) as usize]] *= 2.5;
                }
            }
        }
        if !plain {
            for (w, m) in weights[DICE_KINDS..]
                .iter_mut()
                .zip(mineral_kinds(ground_name))
            {
                *w = m;
            }
        }
        // At least two kinds.
        if weights.iter().filter(|w| **w > 0.0).count() < 2 {
            weights[Kind::Boulders.index()] = 1.0;
            weights[Kind::Tor.index()] = 0.6;
        }
        let (lo, hi, size_lo, size_hi) = match temper {
            Temper::Plain => (8.0, 16.0, 0.6, 0.9),
            Temper::Mundane => (22.0, 38.0, 0.85, 1.15),
            Temper::Wild => (45.0, 75.0, 1.0, 1.4),
            Temper::Extraordinary => (60.0, 100.0, 1.3, 1.9),
        };
        let mix = |lo: f32, hi: f32, t: f32| lo + (hi - lo) * t;
        // Half from the wildness, half from the dice.
        let size = mix(size_lo, size_hi, 0.5 * inside + 0.5 * r.f());
        let target = mix(lo, hi, 0.5 * inside + 0.5 * r.f()).round() as u32;
        let palette = Palette::from_ground(ground, ground_name, wild);
        let roughen = match temper {
            Temper::Plain => 0.5,
            Temper::Mundane => 0.8,
            Temper::Wild => 1.1,
            Temper::Extraordinary => 1.4,
        };
        let mut lay = Rng::new(seed, 0x1A7E);
        let joint_dir = dir(lay.range(0.0, std::f32::consts::TAU));
        let wind_dir = dir(lay.range(0.0, std::f32::consts::TAU));
        let layered = r.f() < 0.88;
        let jointed = r.f() < 0.65;
        let look = Look {
            seed: seed ^ 0x0C0C_A11E,
            warp: r.range(0.02, 0.10) * roughen,
            rough: r.range(0.18, 0.45),
            rough_m: r.range(0.8, 2.5),
            flute: if r.f() < 0.7 { r.range(0.25, 0.6) } else { 0.0 },
            flute_m: r.range(1.5, 4.5),
            strata_m: if layered { r.range(0.3, 1.1) } else { 0.0 },
            strata: Strata::new(
                seed ^ 0x57A7,
                r.range(0.9, 3.2),
                {
                    // Wilder worlds have steeper layers.
                    let k = if plain { 1.0 } else { 1.0 + 2.5 * wild };
                    [r.range(-0.08, 0.08) * k, r.range(-0.08, 0.08) * k]
                },
                if plain { 0.2 } else { wild },
            ),
            joint_m: if jointed { r.range(0.15, 0.55) } else { 0.0 },
            joint_cell_m: r.range(2.5, 7.0),
            joint_stretch: if r.f() < 0.3 {
                r.range(2.0, 4.0)
            } else {
                r.range(0.8, 1.4)
            },
            joint_dir,
            wind_dir,
        };
        Self {
            temper,
            target,
            weights,
            towers: 0,
            size_scale: size,
            grouping: r.range(0.0, 0.8),
            palette,
            look,
        }
    }

    /// One line about the style, for the reports.
    pub fn summary(&self) -> String {
        let mut kinds: Vec<(f32, &str)> = Kind::ALL
            .iter()
            .zip(self.weights)
            .filter(|(_, w)| *w > 0.0)
            .map(|(k, w)| (w, k.name()))
            .collect();
        kinds.sort_by(|a, b| b.0.total_cmp(&a.0));
        let names: Vec<&str> = kinds.iter().map(|k| k.1).collect();
        format!(
            "{} ({} forms tried, size x{:.2}, {} rock{}{}): {}",
            self.temper.name(),
            self.target,
            self.size_scale,
            self.palette.name,
            if self.look.strata_m > 0.0 {
                ", layered"
            } else {
                ""
            },
            if self.look.joint_m > 0.0 {
                ", jointed"
            } else {
                ""
            },
            names.join(", ")
        )
    }
}

/// One rock form, ready to mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub kind: Kind,
    /// The number of the form in the zone.
    pub number: u32,
    /// The world position of the local origin (on the ground).
    pub origin: V3,
    /// The turn of the form: (cos, sin) of the yaw.
    pub turn: [f32; 2],
    /// The parts, in the local frame.
    pub parts: Vec<Part>,
    /// The box of the parts.
    parts_box: (V3, V3),
    /// The holes, in the local frame.
    pub holes: Vec<Part>,
    /// The radius of the smooth union of the parts.
    pub blend_m: f32,
    /// The free strip round the foot, where no prop stands. The rock at
    /// the mouths has a fillet of this radius.
    pub fillet_m: f32,
    /// The radius of the form on the ground plane (with the fillet).
    pub reach_m: f32,
    /// The top of the form above `origin`.
    pub top_m: f32,
    /// The size that scales the look (the warp and the roughness).
    pub size_m: f32,
    /// The voxel of the near mesh, in metres.
    pub voxel_m: f32,
    /// A bend of the footprint on the ground plane, in metres (mesas and
    /// buttes: their outline is not a rounded square).
    pub plan_warp_m: f32,
    /// Half of the thinnest part that must stay whole: the look cuts at
    /// most a part of it away, and the voxels are not bigger.
    pub thin_m: f32,
    pub fabric: Fabric,
    /// Places (local X and Z) where the rock must stand in the ground.
    pub feet: Vec<[f32; 2]>,
    /// The bench that winds up a tower.
    pub route: Option<Route>,
    /// Solids with sharp edges in place of the parts.
    pub own: Option<Own>,
    pub seed: u32,
}

/// Solids that a form has in place of voxels.
#[derive(Clone, Debug, PartialEq)]
pub enum Own {
    /// Columns of basalt.
    Columns(columns::Columns),
    /// Drums of stone trees.
    Logs(logs::Logs),
}

impl Own {
    /// The signed distance from a local point (about).
    pub fn distance(&self, p: V3) -> f32 {
        match self {
            Own::Columns(c) => c.distance(p),
            Own::Logs(l) => l.distance(p),
        }
    }

    /// The number of triangles of the near mesh (about).
    pub fn triangles(&self) -> f32 {
        match self {
            Own::Columns(c) => c.triangles(),
            Own::Logs(l) => l.triangles(),
        }
    }
}

/// The length of a flat vector. Not `hypot`: it comes from the C library,
/// so it can differ from one system to the next.
pub(crate) fn flat(x: f32, z: f32) -> f32 {
    (x * x + z * z).sqrt()
}

/// The ground under a point.
#[derive(Clone, Copy, Debug)]
pub struct Under {
    /// Its height.
    pub y: f32,
    /// The upright part of its normal (1: flat). The height over a slope
    /// times this is the distance to the slope.
    pub up: f32,
}

impl Form {
    /// Tells if a scatter prop touches the form or its fillet.
    fn holds(&self, look: &Look, i: &crate::scatter::Instance) -> bool {
        let half = 0.5 * i.scale[0].max(i.scale[2]);
        let far = self.outer_m(look) + half;
        if flat(self.origin[0] - i.pos[0], self.origin[2] - i.pos[2]) > far {
            return false;
        }
        // A big rock needs all of its width; a pebble may lie at the foot.
        let room = half * 1.1 + (0.4 * self.fillet_m).min(0.6);
        [0.1f32, 0.6].iter().any(|t| {
            let p = [i.pos[0], i.pos[1] + t * i.scale[1], i.pos[2]];
            self.shape(look, p, self.voxel_m) < room
        })
    }

    /// The radius that holds all rock of the form. The weather and the bend
    /// of the outline can put rock outside `reach_m`.
    fn outer_m(&self, look: &Look) -> f32 {
        self.reach_m.max(self.parts_radius()) + self.look_reach(look) + self.blend_m + 1.0
    }

    /// From world to local (the turn and the move).
    pub fn to_local(&self, w: V3) -> V3 {
        let d = sub(w, self.origin);
        let [c, s] = self.turn;
        [c * d[0] + s * d[2], d[1], -s * d[0] + c * d[2]]
    }

    /// From local to world.
    pub fn to_world(&self, l: V3) -> V3 {
        let [c, s] = self.turn;
        add(
            [c * l[0] - s * l[2], l[1], s * l[0] + c * l[2]],
            self.origin,
        )
    }

    /// The voxel of the far mesh: a thin form keeps smaller voxels, so no
    /// part of it goes away at the change of the meshes.
    pub fn far_voxel_m(&self) -> f32 {
        (self.voxel_m * mesh::FAR_VOXEL)
            .min(self.thin_m * 0.85)
            .min(1.15)
            .max(self.voxel_m)
    }

    /// The distance field of the form without the ground, at a world
    /// point, as a mesh with voxels of `voxel_m` can show it (0: all of
    /// it).
    pub fn shape(&self, look: &Look, w: V3, voxel_m: f32) -> f32 {
        if let Some(own) = &self.own {
            return own.distance(self.to_local(w));
        }
        // Far from the parts, the warp and the look cannot make rock:
        // give the plain distance (it is only used for its sign).
        let reach = self.look_reach(look) + self.blend_m + self.fillet_m + 1.0;
        let far = self.box_distance(self.to_local(w));
        if far > reach {
            return far;
        }
        let mut warp = look.warp_of(w, self.size_m, self.seed);
        for v in &mut warp {
            *v *= self.fabric.warp;
        }
        if self.plan_warp_m > 0.0 {
            // A 2D warp of x and z only: the walls stay upright.
            let f = 1.0 / (self.size_m * 0.45);
            let s = self.seed ^ 0x9A11;
            warp[0] +=
                crate::noise::fbm(w[0] * f, w[2] * f, s, 3, 2.0, 0.5).value * self.plan_warp_m;
            warp[2] += crate::noise::fbm(w[0] * f + 7.3, w[2] * f, s ^ 1, 3, 2.0, 0.5).value
                * self.plan_warp_m;
        }
        let l = self.to_local(add(w, warp));
        let mut d = f32::MAX;
        for p in &self.parts {
            // A part whose box is farther than the best one cannot change
            // the union.
            let (lo, hi) = p.aabb();
            let out = [
                (lo[0] - l[0]).max(l[0] - hi[0]).max(0.0),
                (l[1] - hi[1]).max(0.0),
                (lo[2] - l[2]).max(l[2] - hi[2]).max(0.0),
            ];
            if length(out) * 0.8 > d.max(0.0) + self.blend_m + 0.5 {
                continue;
            }
            d = sdf::smin(d, p.distance(l), self.blend_m);
        }
        for h in &self.holes {
            d = sdf::smax(d, -h.distance(l), self.blend_m * 0.5);
        }
        // The look acts only near the surface, so far points stay cheap.
        if d.abs() < reach {
            let cap = 0.24 * self.thin_m;
            let f = &self.fabric;
            // What the weather takes away: never more than `cap`, so a
            // neck or a leg stays whole and a tower is not a string of
            // beads.
            let mut cut = 0.0;
            if f.strata > 0.0 {
                cut += f.strata * look.strata_recess(w, voxel_m);
            }
            if f.joints > 0.0 {
                cut += f.joints * look.joints(w, voxel_m);
            }
            if f.flute > 0.0 {
                cut += f.flute * look.flutes(w, self.size_m, voxel_m);
            }
            d += cut * cap / (cut + cap);
            if f.rough > 0.0 {
                let bumps = f.rough * look.rough_of(w, self.size_m, self.seed, voxel_m);
                d += bumps.clamp(-0.5 * self.thin_m, 0.2 * self.thin_m);
            }
            if let Some(route) = &self.route {
                d += route.recess(l);
            }
        }
        d
    }

    /// The distance to the box of all parts (never more than the distance
    /// to the nearest part).
    fn box_distance(&self, l: V3) -> f32 {
        let (lo, hi) = self.parts_box;
        length([
            (lo[0] - l[0]).max(l[0] - hi[0]).max(0.0),
            (l[1] - hi[1]).max(0.0),
            (lo[2] - l[2]).max(l[2] - hi[2]).max(0.0),
        ])
    }

    /// The most that the look moves the surface.
    fn look_reach(&self, look: &Look) -> f32 {
        look.reach(self.size_m) + self.plan_warp_m
    }

    /// The field of the form with the ground: the cut under it. Negative in
    /// rock. The walls go straight into the ground, and the colour makes the
    /// foot soft. A fillet was one row of steep triangles at this size of
    /// voxel: it had teeth and hard shadows (2026-12-22).
    pub fn field(&self, look: &Look, w: V3, ground: Under, voxel_m: f32) -> f32 {
        let d = self.shape(look, w, voxel_m);
        // Nothing below the skirt.
        let up = if self.own.is_some() { 1.0 } else { ground.up };
        d.max((ground.y - SKIRT_M - w[1]) * up)
    }

    /// The box that holds the form, in world space: (low corner, high
    /// corner), without the ground part.
    pub fn bounds(&self, look: &Look) -> (V3, V3) {
        let pad = self.look_reach(look) + self.blend_m + 1.0;
        let r = self.reach_m.max(self.parts_radius()) + pad;
        let (lo, hi) = self.parts_aabb();
        (
            [
                self.origin[0] - r,
                self.origin[1] + lo[1].min(-SKIRT_M) - pad,
                self.origin[2] - r,
            ],
            [
                self.origin[0] + r,
                self.origin[1] + hi[1].max(self.top_m) + pad,
                self.origin[2] + r,
            ],
        )
    }

    /// The local box of all parts.
    pub fn parts_aabb(&self) -> (V3, V3) {
        self.parts_box
    }

    fn make_box(parts: &[Part]) -> (V3, V3) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in parts {
            let (a, b) = p.aabb();
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        }
        (lo, hi)
    }

    /// The radius on the ground plane that holds all parts.
    pub fn parts_radius(&self) -> f32 {
        let (lo, hi) = self.parts_aabb();
        let x = lo[0].abs().max(hi[0].abs());
        let z = lo[2].abs().max(hi[2].abs());
        (x * x + z * z).sqrt()
    }
}

/// The rock forms of a zone.
#[derive(Clone, Debug)]
pub struct Rocks {
    pub style: RockStyle,
    pub forms: Vec<Form>,
    /// The number of tries of each kind that found no place.
    pub misses: [u32; KINDS],
    /// The giant crystals (`giants/`). They are no voxels: `BfGiants` draws
    /// them.
    pub giants: Giants,
}

impl Rocks {
    /// Leaves out the scatter props that stand in a form or on the foot of
    /// one (they would be cut by it, or hang under it).
    pub fn clear_props(&self, props: &mut Vec<crate::scatter::Instance>) {
        let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
        for i in props.iter() {
            for (k, v) in [i.pos[0], i.pos[2]].into_iter().enumerate() {
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
        let near: Vec<&Form> = self
            .forms
            .iter()
            .filter(|f| {
                let r = f.outer_m(&self.style.look) + 3.0;
                let (x, z) = (f.origin[0], f.origin[2]);
                x + r > lo[0] && x - r < hi[0] && z + r > lo[1] && z - r < hi[1]
            })
            .collect();
        self.giants.clear_props(props, lo, hi);
        if near.is_empty() {
            return;
        }
        props.retain(|i| !near.iter().any(|f| f.holds(&self.style.look, i)));
    }

    /// The form that a prop stands in, if there is one, and how deep the
    /// middle of the prop is in it (metres).
    pub fn prop_depth(&self, i: &crate::scatter::Instance) -> f32 {
        self.forms
            .iter()
            .filter(|f| {
                let d = flat(f.origin[0] - i.pos[0], f.origin[2] - i.pos[2]);
                d < f.outer_m(&self.style.look)
            })
            .map(|f| {
                -f.shape(
                    &self.style.look,
                    [i.pos[0], i.pos[1] + 0.4 * i.scale[1], i.pos[2]],
                    f.voxel_m,
                )
            })
            .fold(f32::MIN, f32::max)
    }
}

/// The keep-out map: the distance to the nearest place where no rock may
/// stand, in metres, on a grid of `KEEP_CELL_M`.
pub struct KeepOut {
    n: usize,
    half: f32,
    /// The distance to water, falls, mouths, the start, the obstacles and
    /// the zone edge.
    dist: Vec<f32>,
    /// The distance to a dry riverbed. A form may reach over the side of
    /// a riverbed, not over its middle (springs and rivers can use it).
    bed: Vec<f32>,
}

impl KeepOut {
    /// Makes the map of a zone.
    pub fn new(zone: &Zone, caves: Option<&Caves>, obstacles: &[Obstacle]) -> Self {
        Self::with(zone, caves, obstacles, false)
    }

    /// The same, with or without the still water as a place for rock.
    fn with(zone: &Zone, caves: Option<&Caves>, obstacles: &[Obstacle], lakes: bool) -> Self {
        let h = &zone.heights;
        let world = h.world_size();
        let half = world * 0.5;
        let n = (world / KEEP_CELL_M).ceil() as usize;
        let mut blocked = vec![false; n * n];
        let mut beds = vec![false; n * n];
        let cell_of = |x: f32, z: f32| -> Option<usize> {
            let cx = ((x + half) / KEEP_CELL_M).floor();
            let cz = ((z + half) / KEEP_CELL_M).floor();
            if cx < 0.0 || cz < 0.0 || cx >= n as f32 || cz >= n as f32 {
                None
            } else {
                Some(cz as usize * n + cx as usize)
            }
        };
        // The water, the riverbeds, and the lava: a flow goes round a rock or
        // over it, so none stands in it.
        let size = h.size;
        for z in 0..size {
            for x in 0..size {
                let i = z * size + x;
                let owner = zone.water.owner.get(i).copied().unwrap_or(0) as usize;
                let still = lakes
                    && owner > 0
                    && zone.water.bodies[owner - 1].kind != crate::water::WaterKind::River;
                let wet = owner != 0 && !still || zone.lava.cover.get(i).is_some_and(|c| *c > 40);
                let bed = zone.riverbed[i] > 96;
                if wet || bed {
                    let (wx, wz) = (
                        (x as f32 - size as f32 * 0.5) * h.spacing,
                        (z as f32 - size as f32 * 0.5) * h.spacing,
                    );
                    if let Some(c) = cell_of(wx, wz) {
                        if wet {
                            blocked[c] = true;
                        } else {
                            beds[c] = true;
                        }
                    }
                }
            }
        }
        let mut stamp = |x: f32, z: f32, r: f32| {
            let reach = (r / KEEP_CELL_M).ceil() as i32 + 1;
            let Some(c) = cell_of(x, z) else {
                return;
            };
            let (cx, cz) = ((c % n) as i32, (c / n) as i32);
            for dz in -reach..=reach {
                for dx in -reach..=reach {
                    let (ix, iz) = (cx + dx, cz + dz);
                    if ix < 0 || iz < 0 || ix >= n as i32 || iz >= n as i32 {
                        continue;
                    }
                    let px = (ix as f32 + 0.5) * KEEP_CELL_M - half;
                    let pz = (iz as f32 + 0.5) * KEEP_CELL_M - half;
                    if (px - x) * (px - x) + (pz - z) * (pz - z) <= r * r {
                        blocked[iz as usize * n + ix as usize] = true;
                    }
                }
            }
        };
        // The falls: their path, with room for the spray and the pool.
        for f in &zone.water.falls {
            for p in &f.path {
                stamp(p[0], p[2], f.width_m * 0.5 + 14.0);
            }
        }
        // The slot canyons, with their walls.
        for s in &zone.slots {
            for (q, half) in s.path.iter().zip(&s.half_m).step_by(2) {
                stamp(q[0], q[2], half + 9.0);
            }
        }
        // The start point and the obstacles.
        for e in exclusions(zone, obstacles, &ScatterParams::default()) {
            stamp(e.x, e.z, e.radius.max(4.0) + 6.0);
        }
        let (sx, sz) = zone.start_point();
        stamp(sx, sz, 45.0);
        // The cave mouths and their rims.
        if let Some(caves) = caves {
            for m in caves.mouths() {
                stamp(m.pos[0], m.pos[2], m.exempt_radius_m + m.radius_m + 14.0);
            }
        }
        // The smoke edge: only the part where the smoke front never comes
        // (the same circle as the caves), and not near the zone border.
        let safe = rock_radius(half);
        let edge = (EDGE_KEEP_M / KEEP_CELL_M).ceil() as usize;
        for z in 0..n {
            for x in 0..n {
                let px = (x as f32 + 0.5) * KEEP_CELL_M - half;
                let pz = (z as f32 + 0.5) * KEEP_CELL_M - half;
                let out = (px * px + pz * pz).sqrt() > safe;
                if out || x < edge || z < edge || x + edge >= n || z + edge >= n {
                    blocked[z * n + x] = true;
                }
            }
        }
        let dist = chamfer(&blocked, n);
        let bed = chamfer(&beds, n);
        Self { n, half, dist, bed }
    }

    /// A map with no room.
    fn empty() -> Self {
        Self {
            n: 0,
            half: 0.0,
            dist: Vec::new(),
            bed: Vec::new(),
        }
    }

    /// The room around a point: the distance to the nearest keep-out
    /// place, in metres (less one cell, to be safe).
    pub fn room(&self, x: f32, z: f32) -> f32 {
        self.read(&self.dist, x, z)
    }

    /// The distance to the nearest dry riverbed, in metres.
    pub fn bed_room(&self, x: f32, z: f32) -> f32 {
        self.read(&self.bed, x, z)
    }

    /// Closes a circle: its room gets smaller all round it.
    fn close(&mut self, x: f32, z: f32, r: f32) {
        for i in 0..self.dist.len() {
            let px = ((i % self.n) as f32 + 0.5) * KEEP_CELL_M - self.half;
            let pz = ((i / self.n) as f32 + 0.5) * KEEP_CELL_M - self.half;
            let d = (flat(px - x, pz - z) - r).max(0.0);
            self.dist[i] = self.dist[i].min(d);
        }
    }

    fn read(&self, map: &[f32], x: f32, z: f32) -> f32 {
        let cx = ((x + self.half) / KEEP_CELL_M).floor();
        let cz = ((z + self.half) / KEEP_CELL_M).floor();
        if cx < 0.0 || cz < 0.0 || cx >= self.n as f32 || cz >= self.n as f32 {
            return 0.0;
        }
        (map[cz as usize * self.n + cx as usize] - KEEP_CELL_M).max(0.0)
    }
}

/// A chamfer distance (two passes, 8 neighbours) to the `true` cells, in
/// metres.
fn chamfer(blocked: &[bool], n: usize) -> Vec<f32> {
    let big = 1.0e9;
    let mut dist: Vec<f32> = blocked.iter().map(|b| if *b { 0.0 } else { big }).collect();
    let (a, d) = (KEEP_CELL_M, KEEP_CELL_M * std::f32::consts::SQRT_2);
    for z in 0..n {
        for x in 0..n {
            let mut v = dist[z * n + x];
            if x > 0 {
                v = v.min(dist[z * n + x - 1] + a);
            }
            if z > 0 {
                v = v.min(dist[(z - 1) * n + x] + a);
                if x > 0 {
                    v = v.min(dist[(z - 1) * n + x - 1] + d);
                }
                if x + 1 < n {
                    v = v.min(dist[(z - 1) * n + x + 1] + d);
                }
            }
            dist[z * n + x] = v;
        }
    }
    for z in (0..n).rev() {
        for x in (0..n).rev() {
            let mut v = dist[z * n + x];
            if x + 1 < n {
                v = v.min(dist[z * n + x + 1] + a);
            }
            if z + 1 < n {
                v = v.min(dist[(z + 1) * n + x] + a);
                if x + 1 < n {
                    v = v.min(dist[(z + 1) * n + x + 1] + d);
                }
                if x > 0 {
                    v = v.min(dist[(z + 1) * n + x - 1] + d);
                }
            }
            dist[z * n + x] = v;
        }
    }
    dist
}

/// The ground around a place: the lowest and highest point on a circle
/// and its middle, and the downhill direction.
struct Site {
    centre: f32,
    low: f32,
    high: f32,
    /// The slope at the centre (rise for each metre).
    slope: f32,
    /// The downhill direction (x, z), length 1.
    down: [f32; 2],
}

fn site(zone: &Zone, x: f32, z: f32, r: f32) -> Site {
    let h = &zone.heights;
    let g = |x: f32, z: f32| h.sample_world(x, z);
    let centre = g(x, z);
    let (mut low, mut high) = (centre, centre);
    for i in 0..12 {
        let (s, c) = sin_cos(i as f32 * (std::f32::consts::PI / 6.0));
        for k in [0.5, 1.0] {
            let v = g(x + c * r * k, z + s * r * k);
            low = low.min(v);
            high = high.max(v);
        }
    }
    let e = 3.0;
    let gx = (g(x + e, z) - g(x - e, z)) / (2.0 * e);
    let gz = (g(x, z + e) - g(x, z - e)) / (2.0 * e);
    let slope = (gx * gx + gz * gz).sqrt();
    let down = if slope > 1e-6 {
        [-gx / slope, -gz / slope]
    } else {
        [1.0, 0.0]
    };
    Site {
        centre,
        low,
        high,
        slope,
        down,
    }
}

/// The steepest ground (rise for each metre, over 4 m) on twelve lines from
/// a place out to `r`.
fn steepest(zone: &Zone, x: f32, z: f32, r: f32) -> f32 {
    const STEP_M: f32 = 4.0;
    let h = &zone.heights;
    let mut most = 0.0f32;
    for i in 0..12 {
        let (s, c) = sin_cos(i as f32 * (std::f32::consts::PI / 6.0));
        for k in 0..4 {
            let from = r * k as f32 / 3.0;
            let y = |d: f32| h.sample_world(x + c * d, z + s * d);
            most = most.max((y(from + STEP_M) - y(from)).abs() / STEP_M);
        }
    }
    most
}

/// Tells if the rock under a place is thick enough over the caves.
fn roof_is_thick(zone: &Zone, caves: Option<&Caves>, x: f32, z: f32, r: f32) -> bool {
    let Some(caves) = caves else {
        return true;
    };
    let h = &zone.heights;
    // The middle and rings at most 8 m apart: a cave can lie under the
    // middle of a wide mesa.
    let rings = (r / 8.0).ceil().max(1.0) as i32;
    for i in 0..=8 * rings {
        let (px, pz) = if i == 0 {
            (x, z)
        } else {
            let (s, c) = sin_cos(i as f32 * (std::f32::consts::PI / 4.0));
            let q = r * ((i - 1) / 8 + 1) as f32 / rings as f32;
            (x + c * q, z + s * q)
        };
        let g = h.sample_world(px, pz);
        for depth in [SKIRT_M + 1.0, SKIRT_M + 4.0] {
            if caves.cave_value([px, g - depth, pz]) < 1.5 {
                return false;
            }
        }
    }
    true
}

/// The tries to find a place for a form at its full size.
const TRIES: u32 = 200;
/// The more tries for a big kind, from 0.9 down to 0.5 of the size. In
/// steep highlands no mesa found a place in 16 worlds (2026-12-21).
const SMALLER_TRIES: u32 = 600;

/// Makes the rock forms of a zone. The same zone gives the same forms.
pub fn place(
    zone: &Zone,
    caves: Option<&Caves>,
    obstacles: &[Obstacle],
    recipe: &ZoneRecipe,
) -> Rocks {
    let style = RockStyle::for_recipe(recipe);
    let mut keep = KeepOut::new(zone, caves, obstacles);
    // The giant crystals first: the rocks keep out of them.
    let giants = if zone.geology.is_some() {
        let lakes = KeepOut::with(zone, caves, obstacles, true);
        crate::giants::place(zone, caves, &keep, &lakes, recipe)
    } else {
        Giants::default()
    };
    for g in giants.list.iter().filter(|g| !g.cave) {
        keep.close(g.origin[0], g.origin[2], g.reach_m);
    }
    place_in(zone, caves, obstacles, style, keep, giants)
}

/// The same as [`place`], with a given style.
pub fn place_with(
    zone: &Zone,
    caves: Option<&Caves>,
    obstacles: &[Obstacle],
    style: RockStyle,
) -> Rocks {
    let keep = KeepOut::new(zone, caves, obstacles);
    place_in(zone, caves, obstacles, style, keep, Giants::default())
}

fn place_in(
    zone: &Zone,
    caves: Option<&Caves>,
    obstacles: &[Obstacle],
    style: RockStyle,
    keep: KeepOut,
    giants: Giants,
) -> Rocks {
    let mut r = Rng::new(zone.seed, 0x50C4);
    let world = zone.heights.world_size();
    let span = rock_radius(world * 0.5).min(world * 0.5 - EDGE_KEEP_M);
    let mut forms: Vec<Form> = Vec::new();
    let mut misses = [0u32; KINDS];
    let total_w: f32 = style.weights.iter().sum();
    if total_w <= 0.0 || style.target == 0 {
        return Rocks {
            style,
            forms,
            misses,
            giants,
        };
    }
    // The group centres.
    let groups: Vec<[f32; 2]> = (0..r.int(2, 5))
        .map(|_| [r.range(-span, span), r.range(-span, span)])
        .collect();
    // The big kinds first: they need the most room.
    let mut order: Vec<Kind> = Vec::new();
    for _ in 0..style.target {
        let mut pick = r.f() * total_w;
        let mut kind = Kind::Boulders;
        for (k, w) in Kind::ALL.iter().zip(style.weights) {
            if pick < w {
                kind = *k;
                break;
            }
            pick -= w;
        }
        order.push(kind);
    }
    order.sort_by_key(|k| (k.rank(), *k));
    // The towers come last, from their own places, so the other forms of a
    // world do not move.
    order.extend((0..style.towers).map(|_| Kind::Towers));
    let (lake_keep, shallows) = if order.contains(&Kind::Towers) {
        (
            KeepOut::with(zone, caves, obstacles, true),
            kinds::shallows(zone, span),
        )
    } else {
        (KeepOut::empty(), Vec::new())
    };
    for kind in order {
        let mut placed = false;
        let in_lake = kind == Kind::Towers;
        if in_lake && shallows.is_empty() {
            misses[kind.index()] += 1;
            continue;
        }
        let keep = if in_lake { &lake_keep } else { &keep };
        let tries = if kind.can_be_smaller() {
            TRIES + SMALLER_TRIES
        } else {
            TRIES
        };
        let mut small = style.clone();
        for try_ in 0..tries {
            if try_ >= TRIES {
                let t = (try_ - TRIES) as f32 / SMALLER_TRIES as f32;
                small.size_scale = style.size_scale * (0.9 - 0.4 * t);
            }
            let (x, z) = if in_lake {
                shallows[r.int(0, shallows.len() as u32 - 1) as usize]
            } else if r.f() < style.grouping {
                let g = groups[r.int(0, groups.len() as u32 - 1) as usize];
                let spread = r.range(20.0, 160.0);
                let (s, c) = sin_cos(r.range(0.0, std::f32::consts::TAU));
                (g[0] + c * spread, g[1] + s * spread)
            } else {
                (r.range(-span, span), r.range(-span, span))
            };
            let number = forms.len() as u32;
            let seed = hash2(number as i32, kind.index() as i32, zone.seed ^ 0xF0F0);
            let mut fr = Rng::new(seed, 1);
            // The free radius, before the slow work of a form.
            let room = forms
                .iter()
                .map(|f| flat(f.origin[0] - x, f.origin[2] - z) - f.reach_m)
                .fold(keep.room(x, z), f32::min)
                - 3.0;
            if room <= 0.0 {
                continue;
            }
            let cx = Ctx {
                zone,
                style: &small,
                x,
                z,
                room,
            };
            let Some(form) = make_form(kind, &cx, number, seed, &mut fr) else {
                continue;
            };
            let room = keep.room(form.origin[0], form.origin[2]);
            if room < form.reach_m + 3.0 {
                continue;
            }
            // A bridge spans a gully on purpose; the others keep the
            // middle of a riverbed free.
            let bed_need = if kind == Kind::Bridge {
                0.0
            } else {
                form.reach_m * 0.5
            };
            if keep.bed_room(form.origin[0], form.origin[2]) < bed_need {
                continue;
            }
            let crowded = forms.iter().any(|f| {
                let dx = f.origin[0] - form.origin[0];
                let dz = f.origin[2] - form.origin[2];
                let gap = if in_lake {
                    1.0
                } else if kind == Kind::Boulders || f.kind == Kind::Boulders {
                    3.0
                } else {
                    8.0
                };
                (dx * dx + dz * dz).sqrt() < f.reach_m + form.reach_m + gap
            });
            if crowded {
                continue;
            }
            if !roof_is_thick(zone, caves, form.origin[0], form.origin[2], form.reach_m) {
                continue;
            }
            if !shows(&form, &style.look, zone) {
                continue;
            }
            // In the steep lands of a planet a foot can end over a hollow: then
            // it would hang. (The plain worlds keep what they had.)
            let hangs = zone.geology.is_some()
                && form.feet.iter().any(|foot| {
                    let w = form.to_world([foot[0], 0.0, foot[1]]);
                    let y = zone.heights.sample_world(w[0], w[2]) - 0.3;
                    // `fit_budget` can make its voxels larger, and that moves it.
                    form.shape(&style.look, [w[0], y, w[2]], form.voxel_m) > -0.1
                });
            // On a step of a cliff the foot of an arch is drawn as dark shards.
            let on_a_step = zone.geology.is_some()
                && matches!(kind, Kind::Arch | Kind::Bridge)
                && form.feet.iter().any(|foot| {
                    let w = form.to_world([foot[0], 0.0, foot[1]]);
                    let y = |dx: f32, dz: f32| zone.heights.sample_world(w[0] + dx, w[2] + dz);
                    (y(FOOT_M, 0.0) - y(-FOOT_M, 0.0)).hypot(y(0.0, FOOT_M) - y(0.0, -FOOT_M))
                        > 2.0 * FOOT_M * FOOT_SLOPE
                });
            if hangs || on_a_step {
                continue;
            }
            forms.push(form);
            placed = true;
            break;
        }
        if !placed {
            misses[kind.index()] += 1;
        }
    }
    fit_budget(&mut forms, &style.look, zone);
    Rocks {
        style,
        forms,
        misses,
        giants,
    }
}

/// The slope of the ground at the foot of an arch counts over this far to each
/// side, in metres, and may be this much.
const FOOT_M: f32 = 2.5;
const FOOT_SLOPE: f32 = 1.5;

/// True if a part of the form stands at least `SHOWS_M` over the ground. On
/// uneven ground the whole form can be in the slope.
fn shows(form: &Form, look: &Look, zone: &Zone) -> bool {
    const SHOWS_M: f32 = 1.0;
    const N: i32 = 8;
    let r = form.reach_m;
    (-N..=N).any(|iz| {
        (-N..=N).any(|ix| {
            let x = form.origin[0] + r * ix as f32 / N as f32;
            let z = form.origin[2] + r * iz as f32 / N as f32;
            let y = zone.heights.sample_world(x, z) + SHOWS_M;
            form.shape(look, [x, y, z], 0.0) < 0.0
        })
    })
}

/// Keeps the near triangles of the zone inside `TRIANGLE_BUDGET`. When the
/// forms would make too many, the voxels grow, but not over the size that
/// the thinnest part of a form needs. If that is not enough, the last
/// forms (the small ones) go.
fn fit_budget(forms: &mut Vec<Form>, look: &Look, zone: &Zone) {
    let ground = mesh::Ground {
        heights: &zone.heights,
        colours: &[],
    };
    let counts: Vec<f32> = forms
        .par_iter()
        .map(|f| mesh::count_triangles(f, look, &ground))
        .collect();
    let mut k = 1.0f32;
    let grow = |f: &Form, k: f32| {
        if f.own.is_some() {
            1.0
        } else {
            k.min((0.75 * f.thin_m / f.voxel_m).max(1.0))
        }
    };
    let total = |forms: &[Form], k: f32| -> f32 {
        forms
            .iter()
            .zip(&counts)
            .map(|(f, c)| c / (grow(f, k) * grow(f, k)))
            .sum()
    };
    while total(forms, k) > TRIANGLE_BUDGET && k < 2.0 {
        k *= 1.05;
    }
    while total(forms, k) > TRIANGLE_BUDGET && forms.len() > 1 {
        forms.pop();
    }
    for f in forms.iter_mut() {
        f.voxel_m *= grow(f, k);
    }
}

/// An angular stone: an ellipsoid with the half sizes `r`, cut by 5 to 9
/// random planes. Each plane cuts off 10 % to 35 % of the radius.
pub(crate) fn chipped(c: V3, r: V3, rng: &mut Rng) -> Part {
    let n = rng.int(5, 9);
    let mut planes = Vec::new();
    for _ in 0..n {
        // A random direction (rejection in the unit cube).
        let mut v = [0.0f32; 3];
        for _ in 0..8 {
            v = [
                rng.range(-1.0, 1.0),
                rng.range(-0.7, 1.0),
                rng.range(-1.0, 1.0),
            ];
            let l = length(v);
            if l > 0.2 && l <= 1.0 {
                break;
            }
        }
        let v = normalize(v);
        // The support of the ellipsoid in that direction.
        let reach = length([v[0] * r[0], v[1] * r[1], v[2] * r[2]]);
        planes.push([v[0], v[1], v[2], reach * rng.range(0.65, 0.9)]);
    }
    Part::Chipped { c, r, planes }
}

/// A unit vector on the ground plane at an angle.
/// The ground under a local point of a form that stands at `x`, `z` and
/// is turned by `turn` (the same turn as `Form::to_world`).
fn ground_local(zone: &Zone, x: f32, z: f32, turn: [f32; 2], px: f32, pz: f32) -> f32 {
    let [c, s] = turn;
    zone.heights
        .sample_world(x + c * px - s * pz, z + s * px + c * pz)
}

fn dir(a: f32) -> [f32; 2] {
    let (s, c) = sin_cos(a);
    [c, s]
}

/// Makes one form of a kind near (x, z), or `None` if the ground there
/// does not suit it.
#[allow(clippy::too_many_arguments)]
fn make_form(kind: Kind, cx: &Ctx, number: u32, seed: u32, r: &mut Rng) -> Option<Form> {
    let &Ctx {
        zone, style, x, z, ..
    } = cx;
    if kind.index() >= FIRST_KINDS {
        let d = kinds::build(kind, cx, r)?;
        return Some(finish(kind, number, seed, [x, d.y, z], d));
    }
    let k = style.size_scale;
    let yaw = r.range(0.0, std::f32::consts::TAU);
    let mut turn = dir(yaw);
    let mut parts = Vec::new();
    let mut holes = Vec::new();
    let blend;
    let fillet;
    let mut plan_warp = 0.0;
    let thin;
    let mut fabric = Fabric::ALL;
    let mut feet: Vec<[f32; 2]> = Vec::new();
    let mut route = None;
    let reach;
    let top;
    let size;
    let mut origin = [x, 0.0, z];
    match kind {
        Kind::Butte => {
            // A tower of hard rock on an apron of soft rock and fallen
            // blocks: a cone for the apron, then one to three tiers that
            // get narrower and move a little off centre (benches), a cap
            // that hangs over on some, clefts down the walls, and on some
            // a second, thinner tower beside it.
            let w = r.range(9.0, 20.0) * k;
            let first = w * r.range(0.75, 0.95);
            // Between a little lower than wide and a little taller than
            // wide: a butte is a tower, not a chimney.
            let h = 2.0 * first * r.range(0.55, 1.3);
            let s = site(zone, x, z, w * 1.6);
            if s.slope > 0.6 || s.high - s.low > h * 0.8 {
                return None;
            }
            // On a sharp ridge the slope at the centre is small. A foot that
            // goes over the edge of the ridge gets wrong light.
            if steepest(zone, x, z, w * 1.2) > 0.9 {
                return None;
            }
            let top_y = h + (s.high - s.low);
            let apron_h = top_y * r.range(0.25, 0.5);
            let apron_r = w * r.range(1.4, 1.8);
            parts.push(Part::Cone {
                c: [0.0, -SKIRT_M, 0.0],
                h: apron_h + SKIRT_M,
                r0: apron_r,
                r1: w * r.range(0.75, 0.95),
            });
            let stretch = r.range(0.55, 1.0);
            let square = r.range(0.1, 0.6);
            let mut rad = first;
            let mut centre = [0.0f32, 0.0f32];
            let mut y0 = -SKIRT_M;
            let tiers = r.int(1, 3);
            let mut low_top = top_y;
            for i in 0..tiers {
                let y1 = if i + 1 == tiers {
                    top_y
                } else {
                    apron_h + (top_y - apron_h) * (i + 1) as f32 / tiers as f32 * r.range(0.8, 1.0)
                };
                if i == 0 {
                    low_top = y1;
                }
                parts.push(Part::Column {
                    c: [centre[0], y0, centre[1]],
                    rx: rad,
                    rz: rad * stretch,
                    h: y1 - y0,
                    taper: r.range(0.04, 0.18),
                    square,
                });
                let shrink = r.range(0.6, 0.85);
                let d = dir(r.range(0.0, std::f32::consts::TAU));
                let off = rad * (1.0 - shrink) * r.range(0.3, 0.9);
                centre = [centre[0] + d[0] * off, centre[1] + d[1] * off];
                if i + 1 < tiers {
                    rad *= shrink;
                }
                // Well into the tier below, so the weather does not cut
                // between them.
                y0 = y1 - 2.5;
            }
            // The cap: a hard layer a little wider than the top tier.
            if r.f() < 0.6 {
                // Thick enough that the weather leaves the same lip in the
                // near and in the far mesh.
                let cap = r.range(2.3, 3.4) * k.clamp(1.0, 1.4);
                parts.push(Part::Column {
                    c: [centre[0], top_y - cap, centre[1]],
                    rx: rad,
                    rz: rad * stretch,
                    h: cap,
                    taper: 0.0,
                    square,
                });
            }
            // A second, thinner tower on the apron.
            if r.f() < 0.3 {
                let d = dir(r.range(0.0, std::f32::consts::TAU));
                let f = r.range(1.05, 1.35);
                parts.push(Part::Column {
                    c: [d[0] * first * f, -SKIRT_M, d[1] * first * stretch * f],
                    rx: first * r.range(0.34, 0.48),
                    rz: first * r.range(0.34, 0.48),
                    h: SKIRT_M + top_y * r.range(0.5, 0.85),
                    taper: r.range(0.15, 0.35),
                    square: square * 0.5,
                });
            }
            // Clefts down the walls of the lowest tier, along the joints of
            // the rock. In the thin upper tiers they cut a part off.
            for _ in 0..r.int(0, 3) {
                let d = dir(r.range(0.0, std::f32::consts::TAU));
                let half = (low_top - apron_h).max(2.0) * r.range(0.25, 0.45);
                holes.push(Part::TurnedBox {
                    c: [d[0] * first, low_top - half * 0.8, d[1] * first * stretch],
                    axes: [[-d[1], 0.0, d[0]], [0.0, 1.0, 0.0], [d[0], 0.0, d[1]]],
                    h: [r.range(0.5, 1.2) * k.sqrt(), half, first * 0.2],
                    round: 0.3,
                });
            }
            blend = r.range(0.6, 1.5);
            fillet = r.range(2.0, 4.0);
            reach = apron_r + fillet + w * 0.35;
            top = top_y;
            size = w.max(h);
            thin = (rad * stretch * 0.6).min(2.2);
            feet.push([0.0, 0.0]);
            route = Some(Route {
                c: [0.0, 0.0],
                // One turn or a little more: a bench, not a screw.
                pitch: (top_y * r.range(0.6, 0.95)).max(8.0),
                width: r.range(1.0, 1.5),
                side: if r.f() < 0.5 { 1.0 } else { -1.0 },
                phase: r.range(0.0, std::f32::consts::TAU),
                end: f32::INFINITY,
                // Not into the second tower: it is thin.
                out: first,
            });
            plan_warp = w * r.range(0.1, 0.25);
            origin[1] = s.low;
        }
        Kind::Mesa => {
            let (w, h) = (r.range(22.0, 55.0) * k, r.range(10.0, 26.0) * k);
            let s = site(zone, x, z, w);
            if s.slope > 0.6 || s.high - s.low > h * 0.9 {
                return None;
            }
            let rx = w;
            let rz = w * r.range(0.5, 1.0);
            // The talus: a wide low cone of fallen rock round the foot.
            let talus = r.range(0.15, 0.35);
            parts.push(Part::Block {
                c: [0.0, -SKIRT_M, 0.0],
                rx,
                rz,
                h: h + SKIRT_M + (s.high - s.low),
            });
            parts.push(Part::Ellipsoid {
                c: [0.0, -SKIRT_M, 0.0],
                r: [
                    rx * (1.0 + talus),
                    h * talus * 1.4 + 1.0,
                    rz * (1.0 + talus),
                ],
            });
            // Lower blocks against the sides: a mesa is a stack of steps,
            // not one box.
            for _ in 0..r.int(1, 3) {
                let d = dir(r.range(0.0, std::f32::consts::TAU));
                let f = r.range(0.45, 0.85);
                let sx = rx * r.range(0.35, 0.6);
                let sz = rz * r.range(0.35, 0.6);
                parts.push(Part::Block {
                    c: [d[0] * rx * f, -SKIRT_M, d[1] * rz * f],
                    rx: sx,
                    rz: sz,
                    h: (h + SKIRT_M) * r.range(0.35, 0.8),
                });
            }
            // Alcoves cut into the walls.
            for _ in 0..r.int(0, 3) {
                let d = dir(r.range(0.0, std::f32::consts::TAU));
                let a = r.range(0.25, 0.5) * rx.min(rz);
                holes.push(Part::Ellipsoid {
                    c: [d[0] * rx * 1.02, r.range(0.25, 0.75) * h, d[1] * rz * 1.02],
                    r: [a, a * r.range(0.5, 1.0), a],
                });
            }
            // A cap layer that hangs over a little on some mesas.
            if r.f() < 0.5 {
                let cap = r.range(2.6, 4.2) * k.clamp(1.0, 1.4);
                parts.push(Part::Block {
                    c: [0.0, h + (s.high - s.low) - cap, 0.0],
                    rx: rx * 1.02,
                    rz: rz * 1.02,
                    h: cap,
                });
            }
            blend = r.range(1.0, 3.0);
            fillet = r.range(2.0, 4.0);
            reach = rx.max(rz) * (1.0 + talus) + fillet + w * 0.35;
            top = h + (s.high - s.low);
            size = w.max(h);
            thin = 4.0;
            if h > 12.0 {
                route = Some(Route {
                    c: [0.0, 0.0],
                    // A mesa is wide: half a turn goes to the top.
                    pitch: h * r.range(1.3, 1.9),
                    width: r.range(1.3, 2.0),
                    side: if r.f() < 0.5 { 1.0 } else { -1.0 },
                    phase: r.range(0.0, std::f32::consts::TAU),
                    end: f32::INFINITY,
                    out: f32::INFINITY,
                });
            }
            plan_warp = w * r.range(0.15, 0.35);
            origin[1] = s.low;
        }
        Kind::Arch => {
            let half = r.range(6.0, 16.0) * k;
            let s = site(zone, x, z, half);
            if s.slope > 0.75 {
                return None;
            }
            let g = |t: [f32; 2], lx: f32| zone.heights.sample_world(x + t[0] * lx, z + t[1] * lx);
            // The arch goes along the joints of the zone if the ground
            // lets it; if not, along the turn whose feet are the most
            // level.
            let joint = style.look.joint_dir;
            let mut best = (f32::MAX, turn);
            for i in 0..12 {
                let t = if i == 0 {
                    joint
                } else {
                    dir(yaw + i as f32 * std::f32::consts::PI / 12.0)
                };
                let step = (g(t, -half) - g(t, half)).abs();
                let cost = if i == 0 { step * 0.5 } else { step };
                if cost < best.0 {
                    best = (cost, t);
                }
            }
            turn = best.1;
            let base = g(turn, -half).min(g(turn, half));
            let step = (g(turn, -half) - g(turn, half)).abs();
            let high = half * r.range(0.75, 1.5);
            let foot_r = half * r.range(0.2, 0.3);
            let neck = (foot_r * r.range(0.4, 0.65)).max(0.8);
            // Not over the crest, and with an opening of 3 m or more.
            let mid = g(turn, 0.0) - base;
            if step > half * 0.6 || high - neck - mid < 3.0 {
                return None;
            }
            let wide = r.range(1.1, 2.0);
            let lean = r.range(-0.25, 0.25) * half;
            let mut arcs = vec![(turn, 0.0f32, half)];
            // A double arch: a second one from the same foot.
            if r.f() < 0.35 {
                arcs.push((
                    dir(r.range(0.45, 1.1) * if r.f() < 0.5 { 1.0 } else { -1.0 }),
                    1.0,
                    half * r.range(0.6, 0.85),
                ));
            }
            let power = r.range(2.0, 3.2);
            let mut hi: f32 = 0.0;
            for (n, (t, second, len)) in arcs.iter().enumerate() {
                // The first arch runs along local X. The second starts at
                // its foot at -X and turns away by `t`.
                let at = |u: f32| -> [f32; 2] {
                    if *second > 0.0 {
                        let d = (u + 1.0) * len;
                        [-half + t[0] * d, t[1] * d]
                    } else {
                        [u * half, 0.0]
                    }
                };
                let gl = |p: [f32; 2]| ground_local(zone, x, z, turn, p[0], p[1]) - base;
                let (g0, g1) = (gl(at(-1.0)), gl(at(1.0)));
                if n > 0 && ((g1 - g0).abs() > len * 0.7 || gl(at(0.0)) > high * 0.4) {
                    continue;
                }
                let rise = high * len / half;
                let m = 18;
                let mut pts = Vec::new();
                for (u, y) in [(-1.0, g0), (1.0, g1)] {
                    // The foot goes 1.8 m into its own ground.
                    let p = at(u);
                    let foot = [p[0], y - 1.8, p[1], foot_r * 1.1];
                    if u < 0.0 {
                        pts.push(foot);
                        for i in 0..=m {
                            let v = i as f32 / m as f32 * 2.0 - 1.0;
                            let p = at(v);
                            let a = v.abs();
                            let arc = 1.0 - crate::detmath::pow(a.max(1e-4), power);
                            let gy = g0 + (g1 - g0) * (v + 1.0) * 0.5;
                            pts.push([
                                p[0] + lean * arc * 0.5,
                                gy + rise * arc,
                                p[1],
                                neck + (foot_r - neck) * a * a * a,
                            ]);
                        }
                    } else {
                        pts.push(foot);
                    }
                    feet.push(p);
                }
                hi = hi.max(g0.max(g1) + rise + neck);
                parts.push(Part::Shape(Shape::Tube { pts, wide }));
            }
            // The local Z of a tube that turns away is not across it.
            blend = foot_r * 0.4;
            fillet = (foot_r * 0.7).min(2.2);
            reach = half + foot_r * wide + fillet;
            top = hi;
            size = half;
            thin = neck * 0.9;
            fabric.warp = 0.8;
            fabric.flute = 0.3;
            fabric.joints = 0.6;
            origin[1] = base;
        }
        Kind::Bridge => {
            // A slab over a dip of the ground: a gully between two
            // higher banks.
            let len = r.range(14.0, 34.0) * k;
            let mut best: Option<(f32, [f32; 2])> = None;
            let gc = zone.heights.sample_world(x, z);
            let g = |d: [f32; 2], l: f32| zone.heights.sample_world(x + d[0] * l, z + d[1] * l);
            for i in 0..12 {
                let d = dir(i as f32 * std::f32::consts::PI / 12.0);
                let (g1, g2) = (g(d, len * 0.5), g(d, -len * 0.5));
                let dip = g1.min(g2) - gc;
                if dip > 4.0 && (g1 - g2).abs() < len * 0.25 && best.is_none_or(|b| dip > b.0) {
                    best = Some((dip, d));
                }
            }
            let (dip, d) = best?;
            turn = d;
            let mid_r = r.range(1.3, 2.0) * k.min(1.4);
            // The local X runs along the span. The tube starts 2 m under
            // the ground of one bank and ends 2 m under the other one.
            let camber = r.range(0.4, 1.4);
            let (ga, gb) = (g(d, -len * 0.5) - gc, g(d, len * 0.5) - gc);
            let m = 14;
            let mut pts = vec![[
                -len * 0.5 - 2.5,
                g(d, -len * 0.5 - 2.5) - gc - 2.0,
                0.0,
                mid_r * 1.7,
            ]];
            let mut hi: f32 = 0.0;
            for i in 0..=m {
                let v = i as f32 / m as f32 * 2.0 - 1.0;
                let line = ga + (gb - ga) * (v + 1.0) * 0.5;
                // The top of the slab is level with the banks.
                let rad = mid_r * (1.0 + 0.7 * v * v);
                let y = line + camber * (1.0 - v * v) - rad * 0.75;
                pts.push([v * len * 0.5, y, 0.0, rad]);
                hi = hi.max(y + rad);
            }
            pts.push([
                len * 0.5 + 2.5,
                g(d, len * 0.5 + 2.5) - gc - 2.0,
                0.0,
                mid_r * 1.7,
            ]);
            // Each foot stands in the ground, also where the bank is rough.
            for (end, at) in [(0, 1), (m + 2, m + 1)] {
                let [ax, ay, _, ar] = pts[at];
                let [bx, by, _, br] = pts[end];
                let t = 0.6;
                let (y, rad) = (ay + (by - ay) * t, ar + (br - ar) * t);
                let want = g(d, ax + (bx - ax) * t) - gc - 0.3;
                if (y - want).abs() > 0.85 * rad {
                    let y = want + (y - want).signum() * 0.7 * rad;
                    pts[end][1] = ay + (y - ay) / t;
                }
            }
            // The ground must stay under the slab: a bridge that lies on
            // the bank for half its way is no bridge.
            let open = (1..m)
                .filter(|i| {
                    let p = pts[*i + 1];
                    p[1] - p[3] > g(d, p[0]) - gc + 1.0
                })
                .count();
            if open < 6 {
                return None;
            }
            let wide = r.range(1.5, 2.4);
            feet.push([-len * 0.5 - 1.5, 0.0]);
            feet.push([len * 0.5 + 1.5, 0.0]);
            parts.push(Part::Shape(Shape::Tube { pts, wide }));
            blend = 0.5;
            fillet = 1.2;
            reach = len * 0.5 + 5.0 + mid_r;
            top = hi;
            size = (len * 0.4).min(10.0) + dip * 0.1;
            thin = mid_r * 0.9;
            fabric.warp = 0.5;
            fabric.flute = 0.0;
            fabric.joints = 0.6;
            origin[1] = gc;
        }
        Kind::Hoodoos => {
            let area = r.range(5.0, 16.0) * k;
            let s = site(zone, x, z, area);
            if s.slope > 0.45 {
                return None;
            }
            let count = r.int(1, 7);
            let mut tallest: f32 = 0.0;
            for i in 0..count {
                let (px, pz) = if i == 0 {
                    (0.0, 0.0)
                } else {
                    let d = dir(r.range(0.0, std::f32::consts::TAU));
                    let a = r.range(0.35, 1.0) * area;
                    (d[0] * a, d[1] * a)
                };
                let gy = ground_local(zone, x, z, turn, px, pz) - s.low;
                let h = r.range(4.0, 14.0) * k * if i == 0 { 1.3 } else { 1.0 };
                let r0 = r.range(0.9, 2.2) * k.min(1.5) * (h / 10.0).max(0.6);
                // The column: one tube, thin at the necks. A stack of cones
                // that only touch has a field near 0 at each joint, so the
                // weather cut it through there.
                let mut y = gy - SKIRT_M;
                let mut rad = r0 * 1.3;
                let steps = [0.0, 0.35, 0.7, 1.0];
                let mut pts = vec![[px, y, pz, rad]];
                for w in steps.windows(2) {
                    let seg = (w[1] - w[0]) * (h + SKIRT_M);
                    let next = (r0 * r.range(0.6, 1.05)).max(0.95);
                    y += seg;
                    rad = next;
                    pts.push([px, y, pz, rad]);
                }
                parts.push(Part::Shape(Shape::Tube { pts, wide: 1.0 }));
                // The cap rock, wider than the neck.
                let cap = r.range(1.1, 1.8) * r0;
                let (cy, cz) = (cap * r.range(0.35, 0.6), cap * r.range(0.8, 1.1));
                parts.push(chipped([px, y + cap * 0.25, pz], [cap, cy, cz], r));
                // A seat: a plane can cut the underside of the cap away.
                parts.push(Part::Ellipsoid {
                    c: [px, y, pz],
                    r: [rad * 1.15, cap * 0.45, rad * 1.15],
                });
                tallest = tallest.max(y - gy + cap);
                feet.push([px, pz]);
            }
            thin = 0.85;
            fabric.warp = 0.5;
            fabric.rough = 0.7;
            fabric.joints = 0.4;
            blend = 0.5;
            fillet = 1.2;
            reach = area + 4.0 + fillet;
            top = tallest + (s.high - s.low);
            size = 6.0 * k;
            origin[1] = s.low;
        }
        Kind::Spire => {
            let h = r.range(14.0, 40.0) * k;
            let r0 = r.range(2.5, 5.5) * k.min(1.6);
            let s = site(zone, x, z, r0 * 2.0);
            if s.slope > 0.7 || s.centre - s.low > h * 0.5 {
                return None;
            }
            let mut y = -SKIRT_M - (s.centre - s.low);
            // From the lowest ground to `h` over the middle.
            let long = h - y;
            let mut rad = r0 * 1.4;
            let segs = r.int(2, 4);
            let mut cx = 0.0;
            let mut cz = 0.0;
            let mut pts = vec![[cx, y, cz, rad]];
            for i in 0..segs {
                let seg = long / segs as f32;
                let next = rad * r.range(0.5, 0.85);
                // A blunt tip: a needle of 0.3 m went away in the far mesh.
                let next = if i + 1 == segs { next * 0.45 } else { next }.max(1.0);
                y += seg;
                rad = next;
                // A bend at each joint.
                cx += r.range(-0.4, 0.4) * rad;
                cz += r.range(-0.4, 0.4) * rad;
                pts.push([cx, y, cz, rad]);
            }
            // One tube, for the same reason as the hoodoos.
            parts.push(Part::Shape(Shape::Tube { pts, wide: 1.0 }));
            blend = 0.8;
            fillet = 1.5;
            reach = r0 * 1.5 + fillet + 2.0;
            top = h;
            size = r0 * 3.0;
            thin = (r0 * 0.4).min(0.9);
            feet.push([0.0, 0.0]);
            route = Some(Route {
                c: [0.0, 0.0],
                pitch: (h * r.range(0.4, 0.65)).max(7.0),
                width: (r0 * 0.22).clamp(0.6, 1.0),
                side: if r.f() < 0.5 { 1.0 } else { -1.0 },
                phase: r.range(0.0, std::f32::consts::TAU),
                // Not in the thin tip.
                end: h * 0.6,
                out: f32::INFINITY,
            });
            origin[1] = s.centre;
        }
        Kind::Shelf | Kind::Ledges => {
            let s = site(zone, x, z, 6.0);
            if s.slope < 0.7 || s.slope > 3.0 {
                return None;
            }
            // The local X runs along the contour, the local +Z runs
            // uphill (`Shape::Bench`).
            turn = [-s.down[1], s.down[0]];
            let n = if kind == Kind::Shelf { 1 } else { r.int(4, 7) };
            let len = if kind == Kind::Shelf {
                r.range(6.0, 13.0) * k
            } else {
                r.range(6.0, 11.0) * k
            };
            let step = r.range(2.2, 3.6) * k.min(1.3);
            let thick = r.range(0.7, 1.2) * k.min(1.4);
            let (mut lo_u, mut hi_u) = (0.0f32, 0.0f32);
            let mut hi: f32 = 0.0;
            let mut up_at = 0.0;
            let mut most_out: f32 = 0.0;
            for i in 0..n {
                // Each ledge is `step` higher than the last one and to its
                // other side, so the ledges are a way up in zigzag.
                let goal = i as f32 * step;
                let shift = if n == 1 {
                    0.0
                } else {
                    len * 0.33 * if i % 2 == 0 { 1.0 } else { -1.0 } + r.range(-0.1, 0.1) * len
                };
                let gl = |u: f32| ground_local(zone, x, z, turn, shift, u) - s.centre;
                let from = up_at;
                while gl(up_at) < goal && up_at < from + 7.0 {
                    up_at += 0.25;
                }
                if gl(up_at) < goal {
                    // The slope ends here: the way up ends too.
                    break;
                }
                let gy = gl(up_at);
                let half = len * 0.5 * r.range(0.75, 1.1);
                let out = if kind == Kind::Shelf {
                    r.range(2.5, 4.5) * k.min(1.4)
                } else {
                    r.range(1.3, 2.2) * k.min(1.3)
                };
                parts.push(Part::Shape(Shape::Bench {
                    c: [shift, gy + 0.1, up_at],
                    half,
                    out,
                    thick,
                }));
                feet.push([shift, up_at]);
                lo_u = lo_u.min(up_at - out);
                hi_u = hi_u.max(up_at + 2.0);
                hi = hi.max(gy);
                most_out = most_out.max(out);
            }
            if kind == Kind::Ledges && parts.len() < 3 {
                return None;
            }
            blend = 0.35;
            fillet = 0.6;
            reach = flat(len + 1.0, hi_u.max(-lo_u)) + 1.5;
            top = hi + 1.0;
            size = 5.0;
            thin = thick * 0.6;
            fabric.warp = 0.35;
            fabric.flute = 0.0;
            fabric.joints = 0.5;
            // The top of a ledge stays flat.
            fabric.rough = 0.5;
            fabric.strata = 0.4;
            origin[1] = s.centre;
        }
        Kind::Tor => {
            let w = r.range(2.5, 6.0) * k;
            let s = site(zone, x, z, w * 1.5);
            if s.slope > 0.6 {
                return None;
            }
            let n = r.int(2, 5);
            let mut y = -SKIRT_M - (s.centre - s.low);
            let mut size_now = w;
            let (mut cx, mut cz) = (0.0, 0.0);
            for i in 0..n {
                let hy = size_now * r.range(0.35, 0.6);
                // The first block reaches from under the lowest ground to
                // its height over the middle.
                let extra = if i == 0 {
                    SKIRT_M + (s.centre - s.low)
                } else {
                    0.0
                };
                parts.push(Part::RoundBox {
                    c: [cx, y + (hy + extra) * 0.5 + 0.0, cz],
                    h: [
                        size_now * 0.5,
                        (hy + extra) * 0.5,
                        size_now * r.range(0.35, 0.5),
                    ],
                    round: hy * 0.28,
                });
                // The blocks sit 0.35 of their height in each other, so no
                // block comes loose.
                y += hy * 0.65 + extra;
                size_now *= r.range(0.72, 0.95);
                cx += r.range(-0.18, 0.18) * size_now;
                cz += r.range(-0.18, 0.18) * size_now;
            }
            blend = 0.25;
            fillet = 0.8;
            reach = w * 0.8 + fillet + 1.0;
            top = y + 0.5;
            thin = (size_now * 0.35).clamp(0.6, 2.0);
            feet.push([0.0, 0.0]);
            fabric.warp = 0.5;
            fabric.rough = 0.6;
            size = w;
            origin[1] = s.centre;
        }
        Kind::Balanced => {
            let ped_h = r.range(2.0, 7.0) * k;
            let ped_r = r.range(1.0, 2.4) * k.min(1.5);
            let s = site(zone, x, z, ped_r * 3.0);
            if s.slope > 0.5 {
                return None;
            }
            let base = -SKIRT_M - (s.centre - s.low);
            let neck_f = r.range(0.5, 0.75);
            let br = r.range(1.6, 3.2) * ped_r;
            let neck = (ped_r * neck_f).max(0.8);
            parts.push(Part::Cone {
                c: [0.0, base, 0.0],
                h: ped_h - base,
                r0: ped_r * 1.4,
                r1: neck,
            });
            let by = br * r.range(0.55, 0.8);
            let off = r.range(-0.25, 0.25) * br;
            let bz = br * r.range(0.7, 1.0);
            parts.push(chipped([off, ped_h + by * 0.85, 0.0], [br, by, bz], r));
            // A seat between the neck and the stone: a plane of the
            // chipped stone can cut its underside away, and then the
            // stone would float and the mesh would drop it.
            parts.push(Part::Ellipsoid {
                c: [off * 0.5, ped_h + by * 0.2, 0.0],
                r: [neck * 1.3, by * 0.45, neck * 1.3],
            });
            blend = neck * 0.6;
            fillet = 1.0;
            reach = br + off.abs() + fillet + 1.0;
            top = ped_h + by * 1.9;
            size = br * 1.5;
            thin = neck * 0.9;
            feet.push([0.0, 0.0]);
            fabric.warp = 0.45;
            fabric.joints = 0.5;
            fabric.flute = 0.3;
            origin[1] = s.centre;
        }
        Kind::Boulders => {
            let area = r.range(6.0, 22.0) * k;
            let s = site(zone, x, z, area);
            if s.slope > 0.8 {
                return None;
            }
            let n = r.int(5, 26);
            let mut hi: f32 = 0.0;
            for _ in 0..n {
                let d = dir(r.range(0.0, std::f32::consts::TAU));
                let a = r.f().sqrt() * area;
                let (px, pz) = (d[0] * a, d[1] * a);
                // Not smaller than two voxels, so the mesh can show it.
                let size_b = r.range(0.8, 2.2) * (1.0 + r.f() * r.f() * 2.0) * k.min(1.5);
                let gy = ground_local(zone, x, z, turn, px, pz) - s.centre;
                // No boulder rests on the edge of a cliff.
                let edge = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].map(|e| {
                    let (qx, qz) = (px + e[0] * size_b, pz + e[1] * size_b);
                    ground_local(zone, x, z, turn, qx, qz) - s.centre - gy
                });
                let drop = edge.iter().fold(0.0f32, |a, e| a.max(e.abs()));
                if zone.geology.is_some() && drop > 2.0 * size_b {
                    continue;
                }
                let ry = size_b * r.range(0.5, 0.9);
                // A third of the boulder is under the ground, and at least
                // 0.8 m, so the mesh keeps it (`GROUNDED_M`).
                let rz = (size_b * r.range(0.6, 1.0)).max(0.7);
                let ry = ry.max(0.7);
                let cy = gy + (ry * 0.4).min(ry - 0.8);
                parts.push(chipped([px, cy, pz], [size_b, ry, rz], r));
                hi = hi.max(gy + ry * 1.4);
            }
            blend = 0.15;
            fillet = 0.4;
            reach = area + 7.0;
            top = hi + 0.5;
            size = 2.0;
            thin = 0.7;
            fabric.strata = 0.35;
            fabric.joints = 0.4;
            origin[1] = s.centre;
        }
        // The second set is in `kinds.rs`.
        _ => return None,
    }
    Some(finish(
        kind,
        number,
        seed,
        origin,
        Draft {
            y: origin[1],
            turn,
            parts,
            holes,
            blend,
            fillet,
            plan_warp,
            reach,
            top,
            size,
            thin,
            fabric,
            feet,
            route,
            own: None,
        },
    ))
}

/// Makes the form of a draft: the voxel, the box and the full reach.
fn finish(kind: Kind, number: u32, seed: u32, origin: V3, d: Draft) -> Form {
    let voxel = (d.size * 0.075)
        .clamp(0.38, 1.5)
        .min((0.75 * d.thin).max(0.38));
    let mut form = Form {
        kind,
        number,
        origin,
        turn: d.turn,
        parts_box: Form::make_box(&d.parts),
        parts: d.parts,
        holes: d.holes,
        blend_m: d.blend,
        fillet_m: d.fillet,
        reach_m: d.reach,
        top_m: d.top,
        size_m: d.size,
        voxel_m: voxel,
        plan_warp_m: d.plan_warp,
        thin_m: d.thin,
        fabric: d.fabric,
        feet: d.feet,
        route: d.route,
        own: d.own,
        seed,
    };
    // The reach holds all parts (a wide cap rock can stand out of the
    // circle of its group), so the spacing and the keep-out see them.
    form.reach_m = form.reach_m.max(form.parts_radius() + form.fillet_m);
    form.top_m = form.top_m.max(form.parts_aabb().1[1]);
    form
}

#[cfg(test)]
mod tests;

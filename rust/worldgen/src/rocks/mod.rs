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
//! **The forms meet the ground.** The field is joined to the ground with
//! a fillet, so a form grows out of the ground and the bear can walk or
//! climb onto it. Under the ground, the form goes down `SKIRT_M`, so no
//! crack shows. A part of a mesh that does not reach the ground (a loose
//! bit of noise) is removed.
//!
//! **Where.** Not in or near water, rivers, falls, cave mouths, the start
//! point, the obstacles or the smoke edge, and not over a thin cave roof.
//!
//! This layer does not change the heightmap, the water, the caves or the
//! scatter, so the zone fingerprint does not move.

pub mod mesh;
pub mod portal;
pub mod sdf;

use crate::caves::Caves;
use crate::detmath::sin_cos;
use crate::highlands::Zone;
use crate::looks::GroundPalette;
use crate::noise::hash2;
use crate::obstacles::Obstacle;
use crate::recipe::{Mode, ZoneRecipe};
use crate::scatter::{exclusions, ScatterParams};
use sdf::{add, length, normalize, scale, sub, Look, Part, V3};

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
}

impl Kind {
    pub const ALL: [Kind; 11] = [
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
        }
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
        }
    }
}

/// The rock style of a world: what the seed chose.
#[derive(Clone, Debug, PartialEq)]
pub struct RockStyle {
    pub temper: Temper,
    /// The number of forms that the placement tries to put.
    pub target: u32,
    /// The weight of each kind, in the order of [`Kind::ALL`].
    pub weights: [f32; 11],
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
        Self::for_world(
            recipe.zone_seed(),
            recipe.dials.wild,
            plain,
            &recipe.looks.ground,
            recipe.looks.palette_name(),
        )
    }

    /// The style from a seed, a wildness (0 to 1) and the ground colours.
    pub fn for_world(
        seed: u32,
        wild: f32,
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
        let mut weights = [0.0; 11];
        for (w, b) in weights.iter_mut().zip(base) {
            // A random factor squared: some kinds are rare or missing in
            // a world, others are common. The plain recipe keeps all kinds.
            let f = r.f();
            let f = if plain {
                1.0
            } else if f < 0.2 {
                0.0
            } else {
                f * f * 2.0
            };
            *w = b * f;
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
            layer_m: r.range(0.9, 3.2),
            dip: [r.range(-0.08, 0.08), r.range(-0.08, 0.08)],
            joint_m: if jointed { r.range(0.15, 0.55) } else { 0.0 },
            joint_cell_m: r.range(2.5, 7.0),
            joint_stretch: if r.f() < 0.3 {
                r.range(2.0, 4.0)
            } else {
                r.range(0.8, 1.4)
            },
        };
        Self {
            temper,
            target,
            weights,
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
    /// The holes, in the local frame.
    pub holes: Vec<Part>,
    /// The radius of the smooth union of the parts.
    pub blend_m: f32,
    /// The radius of the fillet to the ground.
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
    pub seed: u32,
}

impl Form {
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

    /// The distance field of the form without the ground, at a world
    /// point.
    pub fn shape(&self, look: &Look, w: V3) -> f32 {
        // Far from the parts, the warp and the look cannot make rock:
        // give the plain distance (it is only used for its sign).
        let reach = look.reach(self.size_m) + self.plan_warp_m + self.blend_m + self.fillet_m + 1.0;
        let plain = self.parts_distance(self.to_local(w));
        if plain > reach {
            return plain;
        }
        let mut warp = look.warp_of(w, self.size_m, self.seed);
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
            d = sdf::smin(d, p.distance(l), self.blend_m);
        }
        for h in &self.holes {
            d = sdf::smax(d, -h.distance(l), self.blend_m * 0.5);
        }
        // The look acts only near the surface, so far points stay cheap.
        if d < look.reach(self.size_m) + 1.0 {
            d += look.rough_of(w, self.size_m, self.seed) + look.strata(w) + look.joints(w);
        }
        d
    }

    /// The distance to the parts without the holes and the look.
    fn parts_distance(&self, l: V3) -> f32 {
        let mut d = f32::MAX;
        for p in &self.parts {
            d = d.min(p.distance(l));
        }
        d
    }

    /// The field of the form with the ground: the fillet, the skirt and
    /// the cut under it. Negative in rock. `ground` gives the ground
    /// height at (x, z).
    pub fn field(&self, look: &Look, w: V3, ground: f32) -> f32 {
        let d = self.shape(look, w);
        let k = self.fillet_m;
        let above = w[1] - ground + FILLET_SINK_M;
        let joined = sdf::smin(d, above, k).max(d - k);
        // Nothing below the skirt.
        joined.max(ground - SKIRT_M - w[1])
    }

    /// The box that holds the form, in world space: (low corner, high
    /// corner), without the ground part.
    pub fn bounds(&self, look: &Look) -> (V3, V3) {
        let pad = look.reach(self.size_m) + self.plan_warp_m + self.blend_m + 1.0;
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

    /// A rough guess of the near triangles of the form (Surface Nets
    /// makes about two triangles for each voxel face on the surface).
    pub fn triangle_guess(&self) -> f32 {
        let (lo, hi) = self.parts_aabb();
        let w = (hi[0] - lo[0]).max(0.0);
        let d = (hi[2] - lo[2]).max(0.0);
        let h = self.top_m.max(1.0);
        // The surface of the box without its bottom, times a fill part.
        let area = (w * d + 2.0 * h * (w + d)) * 0.4;
        2.0 * area / (self.voxel_m * self.voxel_m)
    }

    /// The local box of all parts.
    pub fn parts_aabb(&self) -> (V3, V3) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &self.parts {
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
    pub misses: [u32; 11],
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
        // The water and the riverbeds.
        let size = h.size;
        for z in 0..size {
            for x in 0..size {
                let i = z * size + x;
                let wet = !zone.water.owner.is_empty() && zone.water.owner[i] != 0;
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

    /// The room around a point: the distance to the nearest keep-out
    /// place, in metres (less one cell, to be safe).
    pub fn room(&self, x: f32, z: f32) -> f32 {
        self.read(&self.dist, x, z)
    }

    /// The distance to the nearest dry riverbed, in metres.
    pub fn bed_room(&self, x: f32, z: f32) -> f32 {
        self.read(&self.bed, x, z)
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

/// Tells if the rock under a place is thick enough over the caves.
fn roof_is_thick(zone: &Zone, caves: Option<&Caves>, x: f32, z: f32, r: f32) -> bool {
    let Some(caves) = caves else {
        return true;
    };
    let h = &zone.heights;
    for i in 0..9 {
        let (px, pz) = if i == 0 {
            (x, z)
        } else {
            let (s, c) = sin_cos(i as f32 * (std::f32::consts::PI / 4.0));
            (x + c * r, z + s * r)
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

/// Makes the rock forms of a zone. The same zone gives the same forms.
pub fn place(
    zone: &Zone,
    caves: Option<&Caves>,
    obstacles: &[Obstacle],
    recipe: &ZoneRecipe,
) -> Rocks {
    let style = RockStyle::for_recipe(recipe);
    place_with(zone, caves, obstacles, style)
}

/// The same as [`place`], with a given style.
pub fn place_with(
    zone: &Zone,
    caves: Option<&Caves>,
    obstacles: &[Obstacle],
    style: RockStyle,
) -> Rocks {
    let keep = KeepOut::new(zone, caves, obstacles);
    let mut r = Rng::new(zone.seed, 0x50C4);
    let world = zone.heights.world_size();
    let span = rock_radius(world * 0.5).min(world * 0.5 - EDGE_KEEP_M);
    let mut forms: Vec<Form> = Vec::new();
    let mut misses = [0u32; 11];
    let total_w: f32 = style.weights.iter().sum();
    if total_w <= 0.0 || style.target == 0 {
        return Rocks {
            style,
            forms,
            misses,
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
    order.sort();
    for kind in order {
        let mut placed = false;
        for _try in 0..200 {
            let (x, z) = if r.f() < style.grouping {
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
            let Some(form) = make_form(kind, zone, &style, x, z, number, seed, &mut fr) else {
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
                let gap = if kind == Kind::Boulders || f.kind == Kind::Boulders {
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
            forms.push(form);
            placed = true;
            break;
        }
        if !placed {
            misses[kind.index()] += 1;
        }
    }
    // The triangle budget of the zone: when the forms would make too
    // many near triangles, all voxels grow by the same factor.
    let est: f32 = forms.iter().map(Form::triangle_guess).sum();
    if est > TRIANGLE_BUDGET {
        let k = (est / TRIANGLE_BUDGET).sqrt();
        for f in &mut forms {
            f.voxel_m *= k;
        }
    }
    Rocks {
        style,
        forms,
        misses,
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
fn make_form(
    kind: Kind,
    zone: &Zone,
    style: &RockStyle,
    x: f32,
    z: f32,
    number: u32,
    seed: u32,
    r: &mut Rng,
) -> Option<Form> {
    let k = style.size_scale;
    let yaw = r.range(0.0, std::f32::consts::TAU);
    let mut turn = dir(yaw);
    let mut parts = Vec::new();
    let mut holes = Vec::new();
    let blend;
    let fillet;
    let mut plan_warp = 0.0;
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
            for i in 0..tiers {
                let y1 = if i + 1 == tiers {
                    top_y
                } else {
                    apron_h + (top_y - apron_h) * (i + 1) as f32 / tiers as f32 * r.range(0.8, 1.0)
                };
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
                y0 = y1 - 0.4;
            }
            // The cap: a hard layer a little wider than the top tier.
            if r.f() < 0.6 {
                let cap = r.range(1.0, 2.5) * k.min(1.4);
                parts.push(Part::Column {
                    c: [centre[0], top_y - cap, centre[1]],
                    rx: rad * 1.07,
                    rz: rad * stretch * 1.07,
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
                    rx: first * r.range(0.25, 0.4),
                    rz: first * r.range(0.25, 0.4),
                    h: SKIRT_M + top_y * r.range(0.5, 0.85),
                    taper: r.range(0.15, 0.35),
                    square: square * 0.5,
                });
            }
            // Clefts down the walls, along the joints of the rock.
            for _ in 0..r.int(0, 3) {
                let d = dir(r.range(0.0, std::f32::consts::TAU));
                let half = (top_y - apron_h) * r.range(0.25, 0.45);
                holes.push(Part::TurnedBox {
                    c: [d[0] * first, top_y - half * 0.8, d[1] * first * stretch],
                    axes: [[-d[1], 0.0, d[0]], [0.0, 1.0, 0.0], [d[0], 0.0, d[1]]],
                    h: [r.range(0.5, 1.2) * k.sqrt(), half, first * 0.3],
                    round: 0.3,
                });
            }
            blend = r.range(0.6, 1.5);
            fillet = r.range(2.0, 4.0);
            reach = apron_r + fillet + w * 0.35;
            top = top_y;
            size = w.max(h);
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
                let cap = r.range(1.2, 3.0) * k.min(1.4);
                parts.push(Part::Block {
                    c: [0.0, h + (s.high - s.low) - cap, 0.0],
                    rx: rx * 1.04,
                    rz: rz * 1.04,
                    h: cap,
                });
            }
            blend = r.range(1.0, 3.0);
            fillet = r.range(2.0, 4.0);
            reach = rx.max(rz) * (1.0 + talus) + fillet + w * 0.35;
            top = h + (s.high - s.low);
            size = w.max(h);
            plan_warp = w * r.range(0.15, 0.35);
            origin[1] = s.low;
        }
        Kind::Arch => {
            let span = r.range(8.0, 22.0) * k;
            let s = site(zone, x, z, span);
            if s.slope > 0.75 {
                return None;
            }
            let small = r.range(0.26, 0.42) * span;
            let depth = small * r.range(1.1, 2.4);
            let sink = r.range(0.08, 0.35) * span;
            // Some arches lean a little to one side.
            let lean = r.range(-0.2, 0.2) * span;
            // Turn the arch so its two feet are at about the same height
            // (along the slope): try 8 turns from the random one.
            let g = |t: [f32; 2], lx: f32| zone.heights.sample_world(x + t[0] * lx, z + t[1] * lx);
            let mut best = (f32::MAX, turn, 0.0, 0.0);
            for i in 0..8 {
                let t = dir(yaw + i as f32 * std::f32::consts::PI / 8.0);
                let (g1, g2) = (g(t, lean - span), g(t, lean + span));
                if (g1 - g2).abs() < best.0 {
                    best = ((g1 - g2).abs(), t, g1, g2);
                }
            }
            let (step, t, g1, g2) = best;
            if step > span * 0.5 {
                return None;
            }
            turn = t;
            // The origin is at the lower foot. The ring passes the feet at
            // `-sink`, so both feet are in the ground.
            let base = g1.min(g2);
            // The opening under the arch, over the higher foot: at least
            // 3 m.
            if span - small * 0.5 - sink - step < 3.0 {
                return None;
            }
            parts.push(Part::Torus {
                c: [lean, -sink, 0.0],
                big: span,
                small,
                depth,
            });
            // The feet are thicker.
            for (side, gy) in [(-1.0, g1), (1.0, g2)] {
                parts.push(Part::Ellipsoid {
                    c: [lean + side * span, gy - base, 0.0],
                    r: [small * 1.1, small * 1.6, depth * 0.75],
                });
            }
            blend = small * 0.4;
            fillet = small * 0.6;
            reach = span + small + fillet + lean.abs();
            top = span - sink + small * 0.5;
            size = span;
            origin[1] = base;
        }
        Kind::Bridge => {
            // A slab over a dip of the ground: a gully between two
            // higher banks.
            let len = r.range(14.0, 34.0) * k;
            let mut best: Option<(f32, [f32; 2], f32, f32, f32)> = None;
            let gc = zone.heights.sample_world(x, z);
            for i in 0..8 {
                let d = dir(i as f32 * std::f32::consts::PI / 8.0);
                let g1 = zone
                    .heights
                    .sample_world(x + d[0] * len * 0.5, z + d[1] * len * 0.5);
                let g2 = zone
                    .heights
                    .sample_world(x - d[0] * len * 0.5, z - d[1] * len * 0.5);
                let dip = g1.min(g2) - gc;
                if dip > 3.0 && (g1 - g2).abs() < len * 0.3 && best.is_none_or(|b| dip > b.0) {
                    best = Some((dip, d, g1, g2, gc));
                }
            }
            let (dip, d, g1, g2, _) = best?;
            turn = d;
            let thick = r.range(1.4, 3.0) * k.min(1.5);
            let wide = r.range(3.0, 7.0) * k.min(1.5);
            // The local X runs along the span. The slab goes from
            // (-L/2, g2) to (L/2, g1), a little into each bank.
            let y1 = g1 - gc;
            let y2 = g2 - gc;
            let a = [-len * 0.5 - thick, y2, 0.0];
            let b = [len * 0.5 + thick, y1, 0.0];
            let along = normalize(sub(b, a));
            let up = normalize(sdf::cross([0.0, 0.0, 1.0], along));
            let mid = scale(add(a, b), 0.5);
            let half_len = length(sub(b, a)) * 0.5;
            parts.push(Part::TurnedBox {
                c: add(mid, scale(up, thick * 0.3)),
                axes: [along, up, [0.0, 0.0, 1.0]],
                h: [half_len, thick * 0.5 + 0.6, wide * 0.5],
                round: thick * 0.4,
            });
            // The underside is an arch.
            holes.push(Part::Ellipsoid {
                c: [0.0, mid[1] - thick * 0.6 - dip * 0.2, 0.0],
                r: [len * 0.42, dip * 0.55, wide * 2.0],
            });
            blend = thick * 0.4;
            fillet = 1.5;
            reach = half_len + wide + fillet;
            top = y1.max(y2) + thick;
            size = len * 0.5;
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
                // The column: three cones, thin at the necks.
                let mut y = gy - SKIRT_M;
                let mut rad = r0 * 1.3;
                let steps = [0.0, 0.35, 0.7, 1.0];
                for w in steps.windows(2) {
                    let seg = (w[1] - w[0]) * (h + SKIRT_M);
                    let next = r0 * r.range(0.45, 1.05);
                    parts.push(Part::Cone {
                        c: [px, y, pz],
                        h: seg,
                        r0: rad,
                        r1: next,
                    });
                    y += seg;
                    rad = next;
                }
                // The cap rock, wider than the neck.
                let cap = r.range(1.1, 1.8) * r0;
                let (cy, cz) = (cap * r.range(0.35, 0.6), cap * r.range(0.8, 1.1));
                parts.push(chipped([px, y + cap * 0.25, pz], [cap, cy, cz], r));
                tallest = tallest.max(y - gy + cap);
            }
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
            if s.slope > 0.7 {
                return None;
            }
            let mut y = -SKIRT_M - (s.centre - s.low);
            let mut rad = r0 * 1.4;
            let segs = r.int(2, 4);
            let mut cx = 0.0;
            let mut cz = 0.0;
            for i in 0..segs {
                let seg = (h + SKIRT_M) / segs as f32;
                let next = rad * r.range(0.5, 0.85);
                let next = if i + 1 == segs { next * 0.35 } else { next };
                parts.push(Part::Cone {
                    c: [cx, y, cz],
                    h: seg,
                    r0: rad,
                    r1: next.max(0.3),
                });
                y += seg;
                rad = next.max(0.3);
                // A bend at each joint.
                cx += r.range(-0.3, 0.3) * rad;
                cz += r.range(-0.3, 0.3) * rad;
            }
            blend = 0.8;
            fillet = 1.5;
            reach = r0 * 1.5 + fillet + 2.0;
            top = h;
            size = r0 * 3.0;
            origin[1] = s.centre;
        }
        Kind::Shelf | Kind::Ledges => {
            let s = site(zone, x, z, 6.0);
            if s.slope < 0.7 || s.slope > 3.0 {
                return None;
            }
            // The local X runs along the slope (the contour), the local
            // Z runs downhill.
            turn = [-s.down[1], s.down[0]];
            let n = if kind == Kind::Shelf { 1 } else { r.int(3, 6) };
            let len = if kind == Kind::Shelf {
                r.range(6.0, 16.0) * k
            } else {
                r.range(12.0, 30.0) * k
            };
            let out = if kind == Kind::Shelf {
                r.range(3.0, 7.0) * k.min(1.4)
            } else {
                r.range(1.2, 3.0) * k.min(1.4)
            };
            let thick = r.range(1.0, 2.2) * k.min(1.4);
            let step = r.range(3.0, 7.0) * k.min(1.4);
            let mut hi: f32 = 0.0;
            let run = step / s.slope.max(0.7);
            for i in 0..n {
                // Each ledge sits higher up the slope. The local +Z runs
                // uphill, so a ledge at `u` is `u` metres up the slope.
                let u = i as f32 * run;
                let wx = x - s.down[0] * u;
                let wz = z - s.down[1] * u;
                let gy = zone.heights.sample_world(wx, wz) - s.centre;
                let shrink = 1.0 - i as f32 * 0.08;
                parts.push(Part::RoundBox {
                    c: [r.range(-0.15, 0.15) * len, gy, u - out * 0.3],
                    h: [len * 0.5 * shrink, thick * 0.5, out + 2.0],
                    round: thick * 0.45,
                });
                hi = hi.max(gy + thick);
            }
            blend = thick * 0.5;
            fillet = 0.8;
            reach = len * 0.5 + out + 3.0 + n as f32 * run;
            top = hi + 1.0;
            size = len * 0.4;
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
                    round: hy * 0.35,
                });
                y += hy + extra;
                size_now *= r.range(0.6, 0.9);
                cx += r.range(-0.25, 0.25) * size_now;
                cz += r.range(-0.25, 0.25) * size_now;
            }
            blend = 0.25;
            fillet = 0.8;
            reach = w * 0.8 + fillet + 1.0;
            top = y + 0.5;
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
            let neck_f = r.range(0.4, 0.65);
            let br = r.range(1.6, 3.2) * ped_r;
            // The neck is at least two voxels wide, so the mesh does not
            // break there and lose the top stone as a loose part.
            let voxel = (br * 1.5 * 0.075).clamp(0.4, 2.0);
            let neck = (ped_r * neck_f).max(voxel * 2.0).min(ped_r * 1.2);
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
                let ry = size_b * r.range(0.5, 0.9);
                // A third of the boulder is under the ground, and at least
                // 0.5 m, so the mesh keeps it (`GROUNDED_M`).
                let rz = size_b * r.range(0.6, 1.0);
                let cy = gy + (ry * 0.4).min(ry - 0.5);
                parts.push(chipped([px, cy, pz], [size_b, ry, rz], r));
                hi = hi.max(gy + ry * 1.4);
            }
            blend = 0.15;
            fillet = 0.4;
            reach = area + 7.0;
            top = hi + 0.5;
            size = 2.0;
            origin[1] = s.centre;
        }
    }
    let voxel = (size * 0.075).clamp(0.4, 2.0);
    let mut form = Form {
        kind,
        number,
        origin,
        turn,
        parts,
        holes,
        blend_m: blend,
        fillet_m: fillet,
        reach_m: reach,
        top_m: top,
        size_m: size,
        voxel_m: voxel,
        plan_warp_m: plan_warp,
        seed,
    };
    // The reach holds all parts (a wide cap rock can stand out of the
    // circle of its group), so the spacing and the keep-out see them.
    form.reach_m = form.reach_m.max(form.parts_radius() + fillet);
    form.top_m = form.top_m.max(form.parts_aabb().1[1]);
    Some(form)
}

#[cfg(test)]
mod tests;

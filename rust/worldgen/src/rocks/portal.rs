//! The rock around the cave mouths (wave "nature"): a real entrance is a
//! place where hard rock comes out of the slope, not a hole in the soil.
//!
//! **What.** Each mouth gets one rock form, made with the same math as the
//! other forms of the world (`sdf.rs`: parts, a smooth union, the layers
//! and the joints of the world) and with the same colours. So an entrance
//! belongs to its rocks. The way in stays free: a passage is cut out of
//! the form last, after all bumps.
//!
//! **The kinds** (the sources are in `game/systems/caves.md`):
//! - `Crag`: a cliff outcrop with a brow over a round-topped opening, two
//!   jambs and fallen blocks (karst, limestone).
//! - `Shelter`: a wide, low opening under a thick bed that hangs far out
//!   (a rock shelter: the soft layer under a hard one is gone).
//! - `Slot`: a tall, narrow opening between two slabs (a joint).
//! - `Arch`: a crag with a free arch in front (what is left of a roof).
//! - `Blocks`: giant blocks that lean on each other (a talus cave).
//! - `Collar`: a broken ring of clints around a shaft, one slab over it.
//! - `Fluted`: a low swell of rock with a wavy, fluted hole (a karst shaft).
//! - `Petals`, `Ribs`, `Pores`, `Chimney`: the strange ones, for wild
//!   worlds: a flower outline of leaning blades (the superformula), a
//!   ribbed throat, a mass full of round holes, and a tall vent.
//!
//! **Which one.** The slope, the size of the mouth and the seed choose
//! among the natural kinds. The wildness of the recipe gives the chance of
//! a strange one. The plain zone has none, so it stays as it was.
//!
//! **The field.** `joined = smin(shape, air, fillet)`, where `air` is the
//! field of the ground and the caves together (`Caves::air_value`), so a
//! form grows out of the soil and out of the rock wall of the entrance.

use super::mesh::{mesh_field, Ground, RockMesh};
use super::sdf::{self, length, normalize, smax, sub, Look, Part, V3};
use super::{chipped, Fabric, Form, Kind, Palette, Rng, RockStyle, FILLET_SINK_M, SKIRT_M};
use rayon::prelude::*;

use crate::caves::mouths::{along, way_in};
use crate::caves::{CaveSystem, Caves, Mouth, MouthKind};
use crate::detmath::sin_cos;
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::noise::{hash01, hash2};
use crate::obstacles::Obstacle;
use crate::recipe::{Mode, ZoneRecipe};
use crate::scatter::{exclusions, Exclusion, ScatterParams};

/// The kinds of rock around a mouth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PortalKind {
    Crag,
    Shelter,
    Slot,
    Arch,
    Blocks,
    Collar,
    Fluted,
    Petals,
    Ribs,
    Pores,
    Chimney,
    /// The rock over the mouth of a cave with a shape of its own (`lintel.rs`).
    Lintel,
    /// A shelf of hard rock on a steep face, with no mouth (`lintel.rs`).
    Shelf,
}

impl PortalKind {
    pub const ALL: [PortalKind; 13] = [
        PortalKind::Crag,
        PortalKind::Shelter,
        PortalKind::Slot,
        PortalKind::Arch,
        PortalKind::Blocks,
        PortalKind::Collar,
        PortalKind::Fluted,
        PortalKind::Petals,
        PortalKind::Ribs,
        PortalKind::Pores,
        PortalKind::Chimney,
        PortalKind::Lintel,
        PortalKind::Shelf,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PortalKind::Crag => "crag mouth",
            PortalKind::Shelter => "rock shelter",
            PortalKind::Slot => "slot mouth",
            PortalKind::Arch => "arch mouth",
            PortalKind::Blocks => "block mouth",
            PortalKind::Collar => "clint collar",
            PortalKind::Fluted => "fluted shaft",
            PortalKind::Petals => "petal mouth",
            PortalKind::Ribs => "ribbed throat",
            PortalKind::Pores => "pore mouth",
            PortalKind::Chimney => "vent",
            PortalKind::Lintel => "lintel",
            PortalKind::Shelf => "shelf",
        }
    }
}

/// The outline of the opening, in the local X-Y plane (for a shaft: the
/// X-Z plane). `w` is the half width, `h` the height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Outline {
    /// Straight sides and a round top.
    Round { w: f32, h: f32 },
    /// A flat half ellipse.
    Low { w: f32, h: f32 },
    /// Narrower to the top, and leaning by `lean` metres for each metre.
    Cleft { w: f32, h: f32, lean: f32 },
    /// The superformula with `m` lobes of the part `deep`: a flower.
    Flower { w: f32, h: f32, m: f32, deep: f32 },
    /// The roof of a cave as it is, and a free lane before it (`lintel.rs`).
    Door { w: f32, h: f32, lane: f32 },
    /// No way in (`lintel.rs`).
    Open,
}

impl Outline {
    /// The distance to the outline (about), negative in the opening. The
    /// point (0, 0) is the middle of the floor.
    fn distance(self, x: f32, y: f32) -> f32 {
        match self {
            Outline::Open => f32::MAX,
            Outline::Round { w, h } => {
                let c = (h - w).max(0.0);
                if y < c {
                    x.abs() - w
                } else {
                    // A round top, a little flat when the opening is low.
                    let k = (h - c) / w;
                    let q = (y - c) / k;
                    ((x * x + q * q).sqrt() - w) * k.min(1.0)
                }
            }
            Outline::Low { w, h } => {
                let q = y.max(0.0) * (w / h);
                ((x * x + q * q).sqrt() - w) * (h / w).min(1.0)
            }
            Outline::Cleft { w, h, lean } => {
                let t = (y / h).clamp(0.0, 1.2);
                let half = w * (1.0 - t * t * 0.95);
                (x - lean * y).abs() - half
            }
            Outline::Flower { w, h, m, deep } => {
                let (cx, cy) = (x, (y - h * 0.45) * (w / (h * 0.55)));
                let l = (cx * cx + cy * cy).sqrt();
                l - w * flower(cx, cy, l, m, deep)
            }
            Outline::Door { w, h, .. } => (x.abs() - w).max(y - 0.94 * h),
        }
    }
}

/// The radius of the flower outline in the direction (x, y), 1 at a petal
/// and `1 - deep` between two. It is the superformula with the exponents
/// 2, 1, 1, made from the angle with no `atan2`: |cos(m a / 2)| comes
/// from the half-angle steps of the Chebyshev rule.
fn flower(x: f32, y: f32, l: f32, m: f32, deep: f32) -> f32 {
    if l < 1e-4 {
        return 1.0;
    }
    // cos(m a) from cos(a), with a petal that points up.
    let c = y / l;
    let (mut a, mut b) = (1.0f32, c);
    for _ in 1..m as i32 {
        (a, b) = (b, 2.0 * c * b - a);
    }
    let _ = x;
    1.0 - deep * (0.5 - 0.5 * b)
}

/// The look of the world, made fit for parts about `t` metres thick: a
/// deep layer or joint would eat a thin bed away. The layers keep their
/// height: all rock of a world shares one table of layers.
fn fit(look: &Look, t: f32) -> Look {
    let mut l = look.clone();
    l.strata_m = l.strata_m.min(0.22 * t);
    l.joint_m = l.joint_m.min(0.14 * t);
    l.rough = l.rough.min(0.20 * t / l.rough_m.max(0.1));
    l.flute = l.flute.min(0.16 * t / l.flute_m.max(0.1));
    l.warp = l.warp.min(0.05);
    l
}

/// The rock around one mouth.
#[derive(Clone, Debug)]
pub struct Portal {
    pub kind: PortalKind,
    /// The place of the mouth on the ground.
    pub mouth: V3,
    /// The number of the system and of the mouth in it.
    pub system: usize,
    pub index: usize,
    /// The parts, in a frame with X to the side, Y up and Z out of the
    /// hill. The origin is on the floor under the brow.
    pub form: Form,
    /// The look of its rock.
    pub look: Look,
    outline: Outline,
    /// A shaft: the opening looks up, not out.
    shaft: bool,
    /// The opening gets wider by this much for each metre outward.
    flare: f32,
    /// Behind this local Z, the passage is the tunnel itself.
    throat_m: f32,
    way: Vec<(V3, f32)>,
    /// The rock that stands out of the hill round the way in (`lintel.rs`).
    outcrop: Option<super::lintel::Outcrop>,
}

/// The rock of a portal stays this far out of the tunnel of the way in.
const WALL_M: f32 = 0.1;

impl Portal {
    /// A portal over the door of a cave that has its own walls.
    pub(super) fn over_a_door(
        kind: PortalKind,
        mouth: V3,
        (system, index): (usize, usize),
        form: Form,
        look: &Look,
        outline: Outline,
        outcrop: super::lintel::Outcrop,
    ) -> Self {
        Self {
            kind,
            mouth,
            system,
            index,
            look: fit(look, 1.0),
            form,
            outline,
            shaft: false,
            flare: 0.0,
            throat_m: 0.0,
            way: Vec::new(),
            outcrop: Some(outcrop),
        }
    }

    /// The passage at a world point: negative where no rock may be. `cave`
    /// is the cave value there and `above` the height over the ground.
    fn passage(&self, w: V3, cave: f32, above: f32) -> f32 {
        let l = self.form.to_local(w);
        if self.outline == Outline::Open {
            // Only the caves behind it stay free.
            return cave - 0.2;
        }
        if let Outline::Door { w, h, lane } = self.outline {
            // In the hill the cave has its own walls. Before it the lane is as
            // high as the bear needs, and the overhang starts over the roof.
            let near = self.outline.distance(l[0], l[1]).max(l[2] - 0.6 * w - 1.0);
            let far = (l[0].abs() - lane.min(w + 0.3)).max(l[1] - 0.94 * h.min(2.6));
            return (cave - 0.2).max(above + 0.2).min(near).min(far);
        }
        if self.shaft {
            // The hole gets wider upward.
            let k = 1.0 + self.flare * l[1].max(0.0);
            let q = match self.outline {
                Outline::Open => f32::MAX,
                Outline::Flower { w, m, deep, .. } => {
                    let r = (l[0] * l[0] + l[2] * l[2]).sqrt();
                    r - w * k * flower(l[0], l[2], r, m, deep)
                }
                Outline::Round { w, .. }
                | Outline::Low { w, .. }
                | Outline::Cleft { w, .. }
                | Outline::Door { w, .. } => (l[0] * l[0] + l[2] * l[2]).sqrt() - w * k,
            };
            return q;
        }
        // Behind the throat, the cave has its own walls: the rock of the
        // portal stays out of the cave air, half a metre in the wall. Over
        // the ground there is no such wall, so there the crest may close
        // the thin roof, down to the round tunnel.
        let deep = (l[2] + self.throat_m).max(above + 0.3);
        let inner = (cave - 0.5).max(deep);
        let k = 1.0 + self.flare * l[2].max(0.0);
        let front = (self.outline.distance(l[0] / k, l[1]) * k).max(-l[2] - self.throat_m);
        front.min(self.tunnel(w)).min(inner)
    }

    /// The distance to the tunnel of the way in, with its walls.
    fn tunnel(&self, w: V3) -> f32 {
        let mut best = f32::MAX;
        for s in self.way.windows(2) {
            let (a, b) = (s[0].0, s[1].0);
            let ab = sub(b, a);
            let ap = sub(w, a);
            let l2 = sdf::dot(ab, ab).max(1e-6);
            let t = (sdf::dot(ap, ab) / l2).clamp(0.0, 1.0);
            let d = length([ap[0] - ab[0] * t, ap[1] - ab[1] * t, ap[2] - ab[2] * t]);
            let r = s[0].1 + (s[1].1 - s[0].1) * t;
            best = best.min(d - r - WALL_M);
        }
        best
    }

    /// The field of the portal: negative in its rock.
    /// `voxel_m`: the voxel that has to show it.
    pub fn field(&self, caves: &Caves, ground: &HeightMap, w: V3, voxel_m: f32) -> f32 {
        let k = self.form.fillet_m;
        let mut d = self.form.shape(&self.look, w, voxel_m);
        let above = w[1] - ground.sample_world(w[0], w[2]);
        if let Some(outcrop) = &self.outcrop {
            let off = outcrop.off(w, |x, z| ground.sample_world(x, z));
            d = sdf::smin(d, outcrop.distance(self.form.to_local(w), off, above), 0.2);
        }
        if d > k {
            return d;
        }
        let cave = caves.cave_value(w);
        let free = self.passage(w, cave, above);
        d = smax(d, -free, 0.5);
        if d > k {
            return d;
        }
        let air = above.max(-cave);
        let joined = sdf::smin(d, air + FILLET_SINK_M, k).max(d - k);
        // The fillet must not close the way in either.
        let joined = joined.max(-free - 0.6);
        let joined = joined.max(-air - SKIRT_M);
        if self.kind == PortalKind::Shelf {
            // Its foot in the hill does not come through the wall of a cave.
            return joined.max(SHELF_TO_CAVE_M - cave);
        }
        joined
    }

    /// The mesh with a voxel of `voxel_m`.
    pub fn mesh(
        &self,
        palette: &Palette,
        caves: &Caves,
        ground: &Ground,
        voxel_m: f32,
    ) -> RockMesh {
        let heights = ground.heights;
        let low = self.form.origin[1] - 4.0;
        let g = heights.sample_world(self.form.origin[0], self.form.origin[2]);
        let mut mesh = mesh_field(
            &self.form,
            &self.look,
            palette,
            ground,
            voxel_m,
            SKIRT_M + (g - low).clamp(0.0, 30.0),
            |w, _, v| self.field(caves, heights, w, v),
            |p| -caves.air_value(heights, p),
        );
        if let Some(outcrop) = &self.outcrop {
            // A small piece high on the hill is a crumb that hangs on a wall.
            let floor = self.form.origin[1];
            let shelf = self.kind == PortalKind::Shelf;
            mesh.keep_parts(|lo, hi| {
                let size = [0, 1, 2].map(|k| hi[k] - lo[k]);
                if shelf {
                    return size[0].max(size[2]) > 4.5;
                }
                lo[1] < floor + 1.0 && size[1] < 1.5 || size[0].max(size[1]).max(size[2]) > 2.2
            });
            // The rock is the rock of its hill, so it has the layers and the colours
            // of the face behind it (`outcrop.gdshader`).
            for (i, p) in mesh.positions.iter().enumerate() {
                let q = outcrop.behind(*p, |x, z| heights.sample_world(x, z));
                if let Some(c) = ground.colour(q[0], q[1]) {
                    mesh.colours[i] = [c[0], c[1], c[2], 1.0];
                }
            }
        }
        mesh
    }
}

/// The rock that stays between the wall of a cave and the foot of a shelf, in
/// metres.
const SHELF_TO_CAVE_M: f32 = 1.6;

/// The bare rock round the mouths of all caves of a world with a land
/// (`lintel.rs`). It does not change the zone or its caves.
pub fn outcrops(
    zone: &Zone,
    caves: &Caves,
    obstacles: &[Obstacle],
    recipe: &ZoneRecipe,
) -> Vec<Portal> {
    if recipe.mode == Mode::Plain || zone.land.is_none() {
        return Vec::new();
    }
    let style = RockStyle::for_recipe(recipe);
    let busy = exclusions(zone, obstacles, &ScatterParams::default());
    let all: Vec<_> = caves
        .systems
        .iter()
        .enumerate()
        .flat_map(|(si, sys)| {
            sys.mouths
                .iter()
                .enumerate()
                .map(move |(mi, m)| (si, mi, m))
        })
        .collect();
    let mut out: Vec<Portal> = all
        .into_par_iter()
        .filter_map(|(si, mi, m)| {
            let seed = hash2(si as i32 * 97 + mi as i32, 0x0907, zone.seed ^ 0x11E1);
            super::lintel::make(zone, caves, &busy, (si, mi), m, &style, seed)
        })
        .collect();
    out.extend(shelves(zone, caves, &busy, &style));
    out
}

/// The shelves of hard rock on the steep faces of a world.
fn shelves(zone: &Zone, caves: &Caves, busy: &[Exclusion], style: &RockStyle) -> Vec<Portal> {
    use super::lintel::Site;
    /// One try in each square of this size, in metres.
    const CELL_M: f32 = 20.0;
    /// The most shelves of a world.
    const MOST: usize = 260;
    // The bear goes about 600 m from the middle of a zone.
    let half = (0.5 * zone.heights.size as f32 * zone.heights.spacing - 30.0).min(740.0);
    let n = (2.0 * half / CELL_M) as i32;
    let seed = zone.seed ^ 0x5E1F;
    let mut sites: Vec<(u32, [f32; 2], Site)> = (0..n * n)
        .into_par_iter()
        .filter_map(|c| {
            let (i, k) = (c % n, c / n);
            let at = |a: i32, salt: u32| (a as f32 + hash01(i, k, seed ^ salt)) * CELL_M - half;
            let p = [at(i, 1), at(k, 2)];
            let near = |x: f32, z: f32, r: f32| (x - p[0]).hypot(z - p[1]) < r;
            let free = !busy.iter().any(|b| near(b.x, b.z, b.radius + 6.0))
                && !caves
                    .mouths()
                    .any(|m| near(m.pos[0], m.pos[2], m.radius_m + 16.0));
            if !free {
                return None;
            }
            let hash = hash2(i, k, seed ^ 3);
            if let Some(q) = super::lintel::notch(zone, p) {
                return Some((hash, q, Site::Notch));
            }
            (!crate::caves::wet_near(zone, p[0], p[1], 6.0)).then_some((hash, p, Site::Face))
        })
        .collect();
    let clear = |p: [f32; 2]| {
        let near = |x: f32, z: f32, r: f32| (x - p[0]).hypot(z - p[1]) < r;
        !busy.iter().any(|b| near(b.x, b.z, b.radius + 3.0))
            && !caves
                .mouths()
                .any(|m| near(m.pos[0], m.pos[2], m.radius_m + 9.0))
    };
    sites.extend(
        super::lintel::beside_falls(zone)
            .into_iter()
            .enumerate()
            .filter(|(_, (p, _))| p[0].abs() < half && p[1].abs() < half && clear(*p))
            .map(|(i, (p, way))| (hash2(i as i32, 5, seed), p, Site::Fall(way))),
    );
    // The falls and the notches first: there are few of them.
    sites.sort_unstable_by_key(|s| (s.2.rank(), s.0));
    let mut made: Vec<Portal> = sites
        .par_iter()
        .filter_map(|(hash, p, site)| super::lintel::shelf(zone, *p, *site, style, *hash))
        .collect();
    made.truncate(MOST);
    for (i, p) in made.iter_mut().enumerate() {
        p.index = i;
        p.form.number = 10_000 + i as u32;
    }
    made
}

/// Makes the rock of all mouths of a zone. The plain recipe has none.
pub fn place(
    zone: &Zone,
    caves: &Caves,
    obstacles: &[Obstacle],
    recipe: &ZoneRecipe,
) -> Vec<Portal> {
    if recipe.mode == Mode::Plain {
        return Vec::new();
    }
    let style = RockStyle::for_recipe(recipe);
    let busy = exclusions(zone, obstacles, &ScatterParams::default());
    let mut out: Vec<Portal> = Vec::new();
    for (si, sys) in caves.systems.iter().enumerate() {
        // The mouths of the other kinds have the shape of their own cave.
        if sys.kind != crate::caves::CaveKind::Halls {
            continue;
        }
        for (mi, m) in sys.mouths.iter().enumerate() {
            let seed = hash2(si as i32 * 97 + mi as i32, 0x0907, zone.seed ^ 0x9027);
            let mut r = Rng::new(seed, 3);
            let kind = choose(zone, m, &style, recipe.dials.wild, &mut r);
            if let Some(p) = make(zone, &busy, sys, (si, mi), m, kind, &style, seed, &mut r) {
                out.push(p);
            }
        }
    }
    out
}

/// Chooses the kind for a mouth.
fn choose(zone: &Zone, m: &Mouth, style: &RockStyle, wild: f32, r: &mut Rng) -> PortalKind {
    let pick = |list: &[(PortalKind, f32)], r: &mut Rng| {
        let total: f32 = list.iter().map(|k| k.1).sum();
        let mut x = r.f() * total;
        for (k, w) in list {
            if x < *w {
                return *k;
            }
            x -= w;
        }
        list[0].0
    };
    // In a calm world one mouth in thirty is strange, in the wildest world
    // more than half of them.
    let strange = r.f() < 0.03 + 0.55 * wild * wild && zone.land.is_none();
    if m.kind != MouthKind::Hillside {
        if strange {
            return pick(&[(PortalKind::Petals, 1.0), (PortalKind::Chimney, 1.0)], r);
        }
        return pick(&[(PortalKind::Collar, 1.2), (PortalKind::Fluted, 1.0)], r);
    }
    if strange {
        return pick(
            &[
                (PortalKind::Petals, 1.0),
                (PortalKind::Ribs, 1.0),
                (PortalKind::Pores, 1.0),
            ],
            r,
        );
    }
    let slope = slope_at(&zone.heights, m);
    let small = m.radius_m < 2.6;
    let layered = style.look.strata_m > 0.5;
    let jointed = style.look.joint_m > 0.0;
    pick(
        &[
            (PortalKind::Crag, 1.2),
            (
                PortalKind::Shelter,
                if small { 0.1 } else { 0.4 } + if layered { 0.5 } else { 0.0 },
            ),
            (
                PortalKind::Slot,
                if small { 1.4 } else { 0.15 } + if jointed { 0.3 } else { 0.0 },
            ),
            (
                PortalKind::Arch,
                if small { 0.1 } else { 0.35 + 0.5 * wild },
            ),
            // Blocks lie at the foot of steep ground.
            (PortalKind::Blocks, (slope * 0.9).min(0.8)),
        ],
        r,
    )
}

/// The slope of the ground at a mouth (rise for each metre).
fn slope_at(h: &HeightMap, m: &Mouth) -> f32 {
    let up = m.facing;
    let a = h.sample_world(m.pos[0] + up[0] * 6.0, m.pos[2] + up[1] * 6.0);
    let b = h.sample_world(m.pos[0] - up[0] * 6.0, m.pos[2] - up[1] * 6.0);
    ((a - b) / 12.0).max(0.0)
}

/// Where the brow of a hillside mouth stands: the point on the floor and
/// the direction out of the hill, and the half width of the trench there.
fn brow(zone: &Zone, sys: &CaveSystem, m: &Mouth, way: &[(V3, f32)]) -> (V3, [f32; 2], f32) {
    let out = [-m.facing[0], -m.facing[1]];
    let r = m.radius_m;
    let cut = sys.cuts.iter().find(|c| {
        let d = [c.back[0] - m.pos[0], c.back[2] - m.pos[2]];
        (d[0] * d[0] + d[1] * d[1]).sqrt() < 40.0
            && c.out[0] * out[0] + c.out[1] * out[1] > 0.99
            && (d[0] * out[1] - d[1] * out[0]).abs() < 0.5
    });
    if let Some(c) = cut {
        // In front of the face of the cut, by a part of the radius.
        let f = 0.35 * r;
        return (
            [c.back[0] + out[0] * f, c.back[1], c.back[2] + out[1] * f],
            out,
            c.half_width_m,
        );
    }
    // No face: the tunnel dives under the slope. The brow stands out over
    // the place where the ground is as high as the top of the tunnel.
    let mut s = 0.0;
    let mut at = way.first().map_or(m.pos, |w| w.0);
    while s < 40.0 {
        let Some((c, _, _)) = along(way, s) else {
            break;
        };
        at = c;
        if zone.heights.sample_world(c[0], c[2]) >= c[1] + r {
            break;
        }
        s += 0.5;
    }
    let (at, _, _) = along(way, (s - 1.2 * r).max(0.0)).unwrap_or((at, [0.0; 3], r));
    ([at[0], at[1] - 0.8 * r, at[2]], out, r)
}

#[allow(clippy::too_many_arguments)]
fn make(
    zone: &Zone,
    busy: &[Exclusion],
    sys: &CaveSystem,
    (system, index): (usize, usize),
    m: &Mouth,
    kind: PortalKind,
    style: &RockStyle,
    seed: u32,
    r: &mut Rng,
) -> Option<Portal> {
    let shaft = m.kind != MouthKind::Hillside;
    let way = way_in(sys, m);
    let rad = m.radius_m;
    let (origin, out, trench) = if shaft {
        let (s, c) = sin_cos(r.range(0.0, std::f32::consts::TAU));
        let top = way.first().map_or(m.pos, |w| w.0);
        // The lowest ground of the rim: the ring stands on it.
        let mut low = f32::INFINITY;
        for i in 0..8 {
            let (s, c) = sin_cos(i as f32 * std::f32::consts::FRAC_PI_4);
            let q = rad + 1.0;
            low = low.min(zone.heights.sample_world(top[0] + c * q, top[2] + s * q));
        }
        ([top[0], low, top[2]], [-s, c], rad)
    } else {
        brow(zone, sys, m, &way)
    };
    // Local Z looks along `out`.
    let turn = [out[1], -out[0]];
    let to_world = |x: f32, z: f32| {
        [
            origin[0] + turn[0] * x - turn[1] * z,
            origin[2] + turn[1] * x + turn[0] * z,
        ]
    };
    // The ground under a local point, over the origin.
    let floor = |x: f32, z: f32| {
        let p = to_world(x, z);
        zone.heights.sample_world(p[0], p[1]) - origin[1]
    };
    // No rock in the water, on a riverbed or in an obstacle.
    let free = |x: f32, z: f32, size: f32| {
        let p = to_world(x, z);
        let wet = |x: f32, z: f32| {
            let h = &zone.heights;
            let i = |v: f32| {
                let i = (v / h.spacing + h.size as f32 * 0.5).round();
                (i.max(0.0) as usize).min(h.size - 1)
            };
            zone.water.body_at(x, z).is_some() || zone.riverbed[i(z) * h.size + i(x)] > 96
        };
        let mut ok = !wet(p[0], p[1]);
        for i in 0..6 {
            let (s, c) = sin_cos(i as f32 * std::f32::consts::FRAC_PI_3);
            ok &= !wet(p[0] + c * size, p[1] + s * size);
        }
        ok && !busy.iter().any(|o| {
            let d = [o.x - p[0], o.z - p[1]];
            (d[0] * d[0] + d[1] * d[1]).sqrt() < o.radius + size + 1.0
        })
    };
    let mut b = Builder {
        parts: Vec::new(),
        r: std::cell::RefCell::new(&mut *r),
        floor: &floor,
        free: &free,
        trench,
    };
    // The unit of the rock: thicker around a big mouth.
    let t = 0.32 * rad + 1.3;
    let mut flare = 0.05;
    let mut blend = 0.35;
    let mut throat = 0.5 * rad + 1.0;
    let mut h = 1.75 * rad;
    let outline = match kind {
        PortalKind::Crag | PortalKind::Arch => {
            let w = rad * b.range(0.85, 1.0);
            b.crag(w, h, t, rad, 0.45 * t + 0.6);
            if kind == PortalKind::Arch {
                // A free arch in front: its feet stand on the slope.
                let z = 1.1 * rad + 2.2 * t;
                let (l, rr) = ((b.floor)(-w - t, z), (b.floor)(w + t, z));
                let foot = l.min(rr).min(0.0);
                let big = w + 0.9 * t;
                if (b.free)(-big, z, t) && (b.free)(big, z, t) {
                    b.parts.push(Part::Torus {
                        c: [0.0, foot + (h - foot) * 0.55, z],
                        big: big.max((h - foot) * 0.5),
                        small: t * 1.15,
                        depth: t * 1.5,
                    });
                }
            }
            b.talus(w, t, rad, 5);
            Outline::Round { w, h }
        }
        PortalKind::Shelter => {
            let w = rad * b.range(1.5, 1.9);
            h = 1.45 * rad;
            // A thick bed with a second one on it, a step back.
            let over = 0.9 * rad + 0.6 * t;
            let tilt = b.range(0.02, 0.10);
            b.bed(
                [0.0, h + 0.55 * t, 0.35 * over],
                [w + 1.5 * t, 0.62 * t, over],
                tilt,
            );
            b.bed(
                [b.range(-0.8, 0.8), h + 1.7 * t, -0.4 * over],
                [w + 1.0 * t, 0.75 * t, 0.9 * over],
                tilt,
            );
            for side in [-1.0, 1.0] {
                let k = b.range(0.85, 1.25);
                b.stone(
                    [side * (w + 0.9 * t), h * 0.36, -0.2 * t],
                    [1.3 * t * k, h * 0.78, 1.7 * t],
                );
            }
            b.mass(w, h, t, rad);
            b.crest(w, h, t, 0.9 * rad, 1.2 * t);
            b.talus(w, t, rad, 6);
            Outline::Low { w, h }
        }
        PortalKind::Slot => {
            let w = (0.55 * rad + 0.6).max(1.1);
            h = 2.1 * rad + 1.4;
            let lean = b.range(-0.22, 0.22);
            for side in [-1.0f32, 1.0] {
                let k = b.range(0.85, 1.3);
                let tall = h * b.range(0.95, 1.35);
                b.slab(
                    [
                        side * (w + 0.85 * t * k) + lean * tall * 0.4,
                        tall * 0.45,
                        side * b.range(-0.3, 0.5) * t,
                    ],
                    [0.85 * t * k, tall * 0.62, 1.5 * t + 0.3 * rad],
                    lean - side * 0.05,
                    b.range(-0.15, 0.15),
                );
                let (x, z) = (side * (w + 2.3 * t), b.range(-0.8, 0.6) * t);
                let f = (b.floor)(x, z);
                b.stone([x, f + 0.25 * tall, z], [t, 0.45 * tall, 1.2 * t]);
            }
            b.mass(w + 0.4 * t, h, 0.8 * t, rad);
            b.crest(w, 0.8 * h, t, 0.7 * rad, 1.3 * t);
            b.talus(w, t, rad, 4);
            Outline::Cleft {
                w: w * 1.25,
                h,
                lean,
            }
        }
        PortalKind::Blocks => {
            let w = rad * 0.85;
            h = 1.6 * rad;
            blend = 0.15;
            // The blocks that carry, then the ones that lie on them.
            for side in [-1.0f32, 1.0] {
                let k = b.range(1.0, 1.4);
                b.block(
                    [side * (w + 0.9 * t * k), h * 0.4, 0.1 * t],
                    [t * k, h * 0.62, 1.3 * t],
                    0.30,
                );
                let (x, z) = (side * (w + 2.6 * t), 0.4 * t);
                let f = (b.floor)(x, z);
                b.block([x, f + 0.5 * t, z], [1.1 * t, 0.9 * t, t], 0.5);
            }
            b.block(
                [0.3 * t, h + 0.75 * t, 0.35 * t],
                [w + 1.5 * t, 0.85 * t, 1.2 * t + 0.3 * rad],
                0.18,
            );
            b.block(
                [-0.7 * t, h + 1.9 * t, -0.7 * t],
                [w * 0.7 + t, 0.9 * t, 1.1 * t],
                0.35,
            );
            b.mass(w, h, t, rad);
            b.crest(w, 0.9 * h, t, 0.7 * rad, 1.1 * t);
            b.talus(w, t, rad, 9);
            Outline::Round { w, h }
        }
        PortalKind::Petals => {
            let m = b.int(5, 9) as f32;
            blend = 0.6;
            if shaft {
                let n = m as i32;
                for i in 0..n {
                    // One petal is missing: the way to the edge.
                    if i == 0 {
                        continue;
                    }
                    let a = i as f32 * std::f32::consts::TAU / m;
                    b.blade_flat(a, rad + 0.9, 0.9 * t + 0.4 * rad, t);
                }
                h = 0.0;
                Outline::Flower {
                    w: rad + 0.6,
                    h: 1.0,
                    m,
                    deep: 0.12,
                }
            } else {
                let w = rad * 1.05;
                h = 1.9 * rad;
                let n = m as i32;
                let (cy, ry) = (h * 0.45, h * 0.55);
                for i in 0..n {
                    let a = i as f32 * std::f32::consts::TAU / m;
                    let (s, c) = sin_cos(a);
                    if c < -0.6 {
                        continue;
                    }
                    b.blade(
                        [s * (w + 0.5 * t), cy + c * (ry + 0.5 * t)],
                        [s, c],
                        0.9 * t + 0.35 * rad,
                        t,
                    );
                }
                b.mass(w, h, t, rad);
                Outline::Flower {
                    w,
                    h,
                    m,
                    deep: 0.25,
                }
            }
        }
        PortalKind::Ribs => {
            let w = rad * 0.95;
            blend = 0.8;
            let n = b.int(4, 6);
            let step = 0.55 * t + 0.6;
            for i in 0..n {
                let k = i as f32;
                let z = -0.4 * t + k * step * 1.5;
                let grow = 0.9 + 0.09 * k;
                let (cy, big) = (h * 0.42 - 0.12 * k, (w + 0.75 * t) * grow);
                let small = t * (1.25 - 0.09 * k);
                let feet = [-big, big].map(|x| ((b.floor)(x, z), x));
                // The way in cuts the low half of a rib, so a rib stands on
                // two legs. The row ends where the ground falls away.
                if i > 1 && feet.iter().any(|f| cy - f.0 > 1.3 * rad + t) {
                    break;
                }
                b.parts.push(Part::Torus {
                    c: [0.0, cy, z],
                    big,
                    small,
                    depth: step,
                });
                for (f, x) in feet {
                    let low = f - 0.8 * t;
                    if low < cy {
                        b.parts.push(Part::RoundBox {
                            c: [x, (low + cy) * 0.5, z],
                            h: [small * 0.9, (cy - low) * 0.5 + 0.2 * t, step * 0.9],
                            round: small.min(step) * 0.45,
                        });
                    }
                }
            }
            b.mass(w, h, t, rad);
            flare = 0.06;
            Outline::Round { w, h }
        }
        // It has a door, not a mouth: `lintel.rs` makes it.
        PortalKind::Lintel | PortalKind::Shelf => return None,
        PortalKind::Pores => {
            let w = rad * 0.95;
            blend = 0.9;
            b.mass(w, h, 1.5 * t, rad);
            let rx = w + 2.2 * t;
            b.parts.push(Part::Ellipsoid {
                c: [0.0, h * 0.5, 0.0],
                r: [rx, h * 0.62 + 1.5 * t, 0.7 * rad + 1.6 * t],
            });
            Outline::Round { w, h }
        }
        PortalKind::Collar => {
            let n = b.int(7, 11);
            for i in 0..n {
                // A gap of two stones: the way to the edge.
                if i < 2 {
                    continue;
                }
                let a = (i as f32 + b.range(-0.25, 0.25)) * std::f32::consts::TAU / n as f32;
                let (s, c) = sin_cos(a);
                let q = rad + 0.6 * t + b.range(-0.1, 0.8);
                let (x, z) = (s * q, c * q);
                let f = (b.floor)(x, z);
                let high = b.range(0.35, 1.0) * t;
                b.stone(
                    [x, f + high * 0.35, z],
                    [t * b.range(0.8, 1.3), high, t * b.range(0.8, 1.2)],
                );
            }
            // One slab hangs over the hole.
            let a = b.range(2.0, 4.6);
            let (s, c) = sin_cos(a);
            let q = rad + 0.25 * t;
            let f = (b.floor)(s * q, c * q);
            if (b.free)(s * q, c * q, 1.5 * t) {
                b.parts.push(Part::TurnedBox {
                    c: [s * q, f + 0.35 * t, c * q],
                    axes: [
                        [c, 0.0, -s],
                        normalize([-0.12 * s, 1.0, -0.12 * c]),
                        normalize([s, 0.12, c]),
                    ],
                    h: [1.3 * t, 0.42 * t, 0.7 * rad.min(3.0) + 1.1 * t],
                    round: 0.2,
                });
            }
            h = 0.0;
            flare = 0.0;
            Outline::Round {
                w: (rad - 0.35 * rad.min(3.0) * 0.5).max(1.2),
                h: 1.0,
            }
        }
        PortalKind::Fluted => {
            blend = 0.8;
            let q = rad + 1.6 * t;
            let mean = (0..8)
                .map(|i| {
                    let (s, c) = sin_cos(i as f32 * std::f32::consts::FRAC_PI_4);
                    (b.floor)(c * q * 0.7, s * q * 0.7)
                })
                .sum::<f32>()
                / 8.0;
            b.parts.push(Part::Ellipsoid {
                c: [0.0, mean - 0.3 * t, 0.0],
                r: [q, 1.0 * t, q * b.range(0.8, 1.0)],
            });
            for _ in 0..3 {
                let a = b.range(0.0, std::f32::consts::TAU);
                let (s, c) = sin_cos(a);
                let (x, z) = (s * q * 0.8, c * q * 0.8);
                let f = (b.floor)(x, z);
                b.stone([x, f + 0.2 * t, z], [0.9 * t, 0.7 * t, 0.8 * t]);
            }
            h = 0.0;
            flare = 0.10;
            Outline::Flower {
                w: rad + 0.7,
                h: 1.0,
                m: b.int(7, 11) as f32,
                deep: 0.22,
            }
        }
        PortalKind::Chimney => {
            blend = 0.7;
            let tall = b.range(1.6, 2.6) * t;
            let low = (0..8)
                .map(|i| {
                    let (s, c) = sin_cos(i as f32 * std::f32::consts::FRAC_PI_4);
                    (b.floor)(c * (rad + t), s * (rad + t))
                })
                .fold(f32::INFINITY, f32::min);
            b.parts.push(Part::Cone {
                c: [0.0, low - 2.0, 0.0],
                h: tall + 2.0,
                r0: rad + 2.6 * t,
                r1: rad + 0.7 * t,
            });
            h = 0.0;
            flare = 0.03;
            Outline::Flower {
                w: rad + 0.3,
                h: 1.0,
                m: 5.0,
                deep: 0.08,
            }
        }
    };
    let mut parts = b.parts;
    if parts.is_empty() {
        return None;
    }
    let mut holes = Vec::new();
    match kind {
        PortalKind::Pores => {
            // Round holes over the front, small ones between big ones.
            let (rx, ry, rz) = (rad + 2.2 * t, h * 0.62 + 1.5 * t, 0.7 * rad + 1.6 * t);
            for _ in 0..26 {
                let (s, c) = sin_cos(r.range(0.0, std::f32::consts::TAU));
                let e = r.f();
                let q = (1.0 - e * e).max(0.0).sqrt();
                let size = r.range(0.25, 0.75) * r.range(0.6, 1.0) * t;
                holes.push(Part::Ellipsoid {
                    c: [c * q * rx, h * 0.5 + s * q * ry, e * rz],
                    r: [size, size, size * 1.6],
                });
            }
        }
        PortalKind::Chimney => {
            // A break in the wall: the way in for the bear.
            holes.push(Part::Ellipsoid {
                c: [0.0, 2.2 * t, rad + 1.4 * t],
                r: [0.8 * rad + 0.9, 2.1 * t, 2.6 * t],
            });
        }
        _ => {}
    }
    // Parts in the water or in an obstacle go; the mass at the mouth
    // itself has been checked by the cave generator.
    parts.retain(|p| {
        let (lo, hi) = p.aabb();
        let (x, z) = ((lo[0] + hi[0]) * 0.5, (lo[2] + hi[2]) * 0.5);
        free(x, z, ((hi[0] - lo[0]).min(hi[2] - lo[2])) * 0.35)
    });
    if parts.is_empty() {
        return None;
    }
    let size = 2.0 * rad + 3.0 * t;
    let mut form = Form {
        kind: Kind::Tor,
        number: (system * 100 + index) as u32,
        origin,
        turn,
        parts_box: Form::make_box(&parts),
        parts,
        holes,
        blend_m: blend,
        fillet_m: 0.9,
        reach_m: 0.0,
        top_m: 0.0,
        size_m: size,
        voxel_m: (0.3 + 0.022 * size).clamp(0.38, 0.8),
        plan_warp_m: 0.0,
        thin_m: t,
        fabric: Fabric::ALL,
        feet: Vec::new(),
        route: None,
        own: None,
        seed,
    };
    let (_, hi) = form.parts_aabb();
    form.top_m = hi[1];
    form.reach_m = form.parts_radius() + form.fillet_m;
    if kind == PortalKind::Slot || kind == PortalKind::Shelter {
        throat = 0.35 * rad + 0.8;
    }
    Some(Portal {
        kind,
        look: fit(&style.look, t),
        mouth: m.pos,
        system,
        index,
        form,
        outline,
        shaft,
        flare,
        throat_m: throat,
        way,
        outcrop: None,
    })
}

/// Collects the parts of one portal.
struct Builder<'a> {
    parts: Vec<Part>,
    r: std::cell::RefCell<&'a mut Rng>,
    floor: &'a dyn Fn(f32, f32) -> f32,
    free: &'a dyn Fn(f32, f32, f32) -> bool,
    /// The half width of the trench in front of the mouth.
    trench: f32,
}

impl Builder<'_> {
    fn range(&self, a: f32, b: f32) -> f32 {
        self.r.borrow_mut().range(a, b)
    }

    fn int(&self, a: u32, b: u32) -> u32 {
        self.r.borrow_mut().int(a, b)
    }

    fn unit(&self) -> f32 {
        self.r.borrow_mut().f()
    }

    fn stone(&mut self, c: V3, r: V3) {
        let p = chipped(c, r, &mut self.r.borrow_mut());
        self.parts.push(p);
    }

    /// A flat bed of rock that tilts down to the outside.
    fn bed(&mut self, c: V3, h: V3, tilt: f32) {
        let roll = self.range(-0.06, 0.06);
        self.parts.push(turned(c, h, [tilt, 0.0, roll], 0.3));
    }

    /// An upright slab that leans to the side.
    fn slab(&mut self, c: V3, h: V3, lean: f32, yaw: f32) {
        self.parts.push(turned(c, h, [0.04, yaw, -lean], 0.3));
    }

    /// A block with a random turn of up to `a` radians.
    fn block(&mut self, c: V3, h: V3, a: f32) {
        let t = [
            self.range(-a, a) * 0.6,
            self.range(-a, a) * 1.6,
            self.range(-a, a) * 0.6,
        ];
        self.parts.push(turned(c, h, t, 0.25));
    }

    /// The mass of rock behind the opening, mostly in the hill.
    fn mass(&mut self, w: f32, h: f32, t: f32, rad: f32) {
        let x = self.range(-0.4, 0.4) * t;
        let k = self.range(0.9, 1.15);
        self.stone(
            [x, h * 0.52, -0.55 * rad - 0.5 * t],
            [w + 2.3 * t, (h * 0.55 + 1.25 * t) * k, 0.8 * rad + 1.4 * t],
        );
        // The wall of the trench beside the opening is rock too, up to the
        // slope: the frame grows out of both sides.
        let x = w + 0.7 * t;
        if self.trench + 1.2 > x + 0.6 * t {
            let half = (self.trench + 1.5 - w) * 0.5;
            for side in [-1.0f32, 1.0] {
                let c = [side * (w + half), h * 0.30, -0.25 * t];
                let tall = h * self.range(0.62, 0.8);
                let turn = [0.05, side * self.range(0.0, 0.25), side * 0.08];
                self.parts
                    .push(turned(c, [half + 0.35 * t, tall, 0.9 * t], turn, 0.4 * t));
            }
        }
    }

    /// The crest over the brow: it fills the space between the brow and
    /// the slope behind it, so the brow is the edge of a cliff and not a
    /// plank. `back` is how far it goes into the hill.
    fn crest(&mut self, w: f32, h: f32, t: f32, back: f32, step: f32) {
        // How high the slope is behind: a low slope gets a longer back.
        let mut z = 0.0;
        while z < 3.0 * back && (self.floor)(0.0, -z) < h + 0.3 * t {
            z += 0.5;
        }
        let long = z.max(back) * 0.5 + 0.8 * t;
        let c = [
            self.range(-0.3, 0.3) * t,
            h * 0.62 + 0.35 * t,
            0.4 * t - long,
        ];
        let half = [w + step, h * 0.38 + 0.75 * t, long];
        let tilt = self.range(-0.03, 0.05);
        self.parts.push(turned(
            c,
            half,
            [tilt, 0.0, self.range(-0.05, 0.05)],
            0.6 * t,
        ));
        for side in [-1.0f32, 1.0] {
            let k = self.range(0.8, 1.2);
            self.stone(
                [
                    side * (w + 0.8 * step),
                    h * 0.45,
                    0.2 * t - long * self.range(0.7, 1.2),
                ],
                [1.2 * t * k, h * 0.5 + 0.6 * t * k, long * 0.9],
            );
        }
    }

    /// The cliff outcrop: a mass, a brow, two jambs and lower steps to
    /// both sides that end in the slope.
    fn crag(&mut self, w: f32, h: f32, t: f32, rad: f32, over: f32) {
        self.mass(w, h, t, rad);
        self.crest(w, h, t, 0.8 * rad, 1.4 * t);
        let shift = self.range(-0.35, 0.35) * t;
        let tilt = self.range(0.05, 0.2);
        self.bed(
            [shift, h + 0.5 * t, over * 0.5],
            [w + 1.15 * t, 0.6 * t, 0.9 * t + over],
            tilt,
        );
        for side in [-1.0f32, 1.0] {
            let k = self.range(0.8, 1.35);
            self.stone(
                [
                    side * (w + 0.85 * t * k),
                    h * 0.45,
                    self.range(-0.2, 0.5) * t,
                ],
                [1.35 * t * k, h * self.range(0.7, 0.85), 1.4 * t],
            );
            let mut x = w + 1.9 * t;
            for step in 0..2 {
                let k = self.range(0.7, 1.2) * (1.0 - 0.3 * step as f32);
                x += 0.9 * t * k;
                let z = self.range(-0.9, 0.4) * t;
                let f = (self.floor)(side * x, z);
                // Only where the ground is near: no tower on a drop.
                if f > -h && f < h * 1.6 {
                    self.stone(
                        [side * x, f + 0.15 * t, z],
                        [1.1 * t * k, t * k, 1.2 * t * k],
                    );
                }
            }
        }
    }

    /// Fallen blocks on both sides of the way, on the slope below.
    fn talus(&mut self, w: f32, t: f32, rad: f32, n: u32) {
        for i in 0..n {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let z = self.range(0.4 * t, 1.6 * rad + 3.2 * t);
            let x = side * (w + 0.7 + self.unit() * self.unit() * 3.0 * t + 0.15 * z);
            let s = (0.28 + 0.5 * self.unit() * self.unit()) * t + 0.25;
            let f = (self.floor)(x, z);
            if (self.free)(x, z, s) {
                let k = [
                    self.range(0.8, 1.3),
                    self.range(0.6, 1.0),
                    self.range(0.8, 1.3),
                ];
                self.stone([x, f + 0.25 * s, z], [s * k[0], s * k[1], s * k[2]]);
            }
        }
    }

    /// A petal around a hillside mouth: a blade that starts at the outline
    /// and leans out and forward. `d` is its direction in the X-Y plane.
    fn blade(&mut self, at: [f32; 2], d: [f32; 2], long: f32, t: f32) {
        let fwd = self.range(0.7, 1.1);
        let along = normalize([d[0], d[1], fwd]);
        let side = normalize([d[1], -d[0], 0.0]);
        let thin = sdf::cross(along, side);
        let c = [
            at[0] + along[0] * long * 0.55,
            at[1] + along[1] * long * 0.55,
            along[2] * long * 0.55 - 0.3 * t,
        ];
        self.parts.push(Part::TurnedBox {
            c,
            axes: [side, along, thin],
            h: [0.85 * t, long, 0.38 * t],
            round: 0.37 * t,
        });
    }

    /// A petal around a shaft at the angle `a`: it stands on the rim and
    /// leans out.
    fn blade_flat(&mut self, a: f32, q: f32, long: f32, t: f32) {
        let (s, c) = sin_cos(a);
        let (x, z) = (s * q, c * q);
        let f = (self.floor)(x, z);
        let along = normalize([s * 0.75, 1.0, c * 0.75]);
        let side = [c, 0.0, -s];
        let thin = sdf::cross(along, side);
        self.parts.push(Part::TurnedBox {
            c: [
                x + along[0] * long * 0.4,
                f + along[1] * long * 0.4,
                z + along[2] * long * 0.4,
            ],
            axes: [side, along, thin],
            h: [0.8 * t, long, 0.36 * t],
            round: 0.35 * t,
        });
    }
}

/// A box that is turned about X (it tips to the front), Y and Z.
pub(super) fn turned(c: V3, h: V3, a: V3, round: f32) -> Part {
    let (sx, cx) = sin_cos(a[0]);
    let (sy, cy) = sin_cos(a[1]);
    let (sz, cz) = sin_cos(a[2]);
    // The rows of Rz * Ry * Rx, as the axes of the box in local space.
    let rot = |v: V3| -> V3 {
        let v = [v[0], cx * v[1] - sx * v[2], sx * v[1] + cx * v[2]];
        let v = [cy * v[0] + sy * v[2], v[1], -sy * v[0] + cy * v[2]];
        [cz * v[0] - sz * v[1], sz * v[0] + cz * v[1], v[2]]
    };
    Part::TurnedBox {
        c,
        axes: [
            rot([1.0, 0.0, 0.0]),
            rot([0.0, 1.0, 0.0]),
            rot([0.0, 0.0, 1.0]),
        ],
        h,
        round: round.min(h[0]).min(h[1]).min(h[2]),
    }
}

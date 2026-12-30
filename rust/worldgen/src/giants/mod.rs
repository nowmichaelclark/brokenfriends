//! Giant crystals and mineral structures, 10 to 90 m, that the bear climbs.
//!
//! Mikey (2026-12-26): "I don't just want crystals but bigger... I want you to
//! actual research the way different minerals turn into various forms of
//! structures." So each kind follows how its mineral grows or stays: gypsum
//! makes few long blades that cross, quartz a fan of six-sided columns, salt a
//! stair of cubes, a vein stays as a wall when the rock round it goes
//! (`plan/bare-worlds.md`). The rock of the world (`geology.rs`) picks one to
//! three kinds.
//!
//! **Flat faces.** A giant is a list of convex solids (`solid.rs`), not voxels:
//! its edges are sharp and it has 200 to 3000 triangles. The game uses the
//! same triangles for the picture and for the body (`BfGiants`).
//!
//! **Where.** Not like props: a field follows the cracks of the rock, the
//! contact of two rocks or a shore, the first one stands in view of the start,
//! and some crystals lie across a gorge as a bridge. The feet keep out of the
//! same places as the rocks (`rocks::KeepOut`); a blade can hang over them.
//!
//! The plain worlds have none.

mod hall;
pub mod kinds;
pub mod solid;

use crate::caves::Caves;
use crate::geology::{Geology, Rock};
use crate::highlands::Zone;
use crate::noise::hash2;
use crate::recipe::ZoneRecipe;
use crate::rocks::sdf::{add, scale, V3};
use crate::rocks::{rock_radius, KeepOut, Rng};
use crate::water::WaterKind;
use solid::{GiantMesh, Solid};

/// The kinds of giant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Blades of selenite that lean and cross.
    Beams,
    /// Six-sided columns of quartz that fan out of one root.
    Quartz,
    /// Cubes of salt or ore, grown into each other.
    Cubes,
    /// Walls of vein quartz that stay when the rock goes.
    Veins,
    /// Columns of basalt as a stair.
    Columns,
    /// A honeycomb of thin walls.
    Boxwork,
    /// Hollow towers of a spring.
    Tufa,
    /// Slabs of ice that were pushed over each other.
    Slabs,
    /// Plates that grew through each other like the leaves of a rose.
    Rose,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Beams,
        Kind::Quartz,
        Kind::Cubes,
        Kind::Veins,
        Kind::Columns,
        Kind::Boxwork,
        Kind::Tufa,
        Kind::Slabs,
        Kind::Rose,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Beams => "beams",
            Kind::Quartz => "quartz",
            Kind::Cubes => "cubes",
            Kind::Veins => "veins",
            Kind::Columns => "columns",
            Kind::Boxwork => "boxwork",
            Kind::Tufa => "tufa",
            Kind::Slabs => "slabs",
            Kind::Rose => "rose",
        }
    }

    /// True if it can grow in the still water of a lake.
    fn in_lake(self) -> bool {
        matches!(self, Kind::Beams | Kind::Cubes | Kind::Tufa | Kind::Slabs)
    }

    /// The free ground that it needs round its middle, in metres.
    fn room_m(self) -> f32 {
        match self {
            Kind::Beams | Kind::Quartz | Kind::Rose => 14.0,
            Kind::Veins => 8.0,
            Kind::Boxwork => 16.0,
            _ => 20.0,
        }
    }

    /// How the light goes through it: 1 clear, 0 a stone, -1 a metal.
    fn clear(self, rock: Rock) -> f32 {
        match self {
            Kind::Beams | Kind::Slabs => 0.8,
            Kind::Quartz => 0.9,
            Kind::Cubes if rock == Rock::Ironstone => -1.0,
            Kind::Cubes => 0.7,
            Kind::Veins => 0.3,
            Kind::Rose if rock == Rock::Ironstone => -0.8,
            Kind::Rose => 0.25,
            Kind::Columns | Kind::Boxwork | Kind::Tufa => 0.0,
        }
    }
}

/// The kinds of a rock, with a weight.
fn kinds_of(rock: Rock) -> &'static [(Kind, f32)] {
    use Kind::*;
    match rock {
        Rock::Gypsum => &[(Beams, 4.0), (Rose, 1.5)],
        Rock::Limestone => &[(Boxwork, 1.6), (Beams, 1.2), (Tufa, 1.4), (Quartz, 0.8)],
        Rock::Marble => &[(Quartz, 2.0), (Veins, 0.4), (Boxwork, 0.8)],
        Rock::Salt => &[(Cubes, 4.0), (Tufa, 1.0)],
        Rock::Sandstone => &[(Boxwork, 1.5), (Rose, 1.2), (Veins, 0.4)],
        Rock::Quartzite => &[(Quartz, 3.0), (Veins, 0.5)],
        Rock::Mudstone => &[(Veins, 0.7), (Rose, 1.5), (Cubes, 0.6)],
        Rock::Basalt => &[(Columns, 4.0), (Quartz, 0.7)],
        Rock::Granite => &[(Quartz, 2.5), (Veins, 0.7)],
        Rock::Ironstone => &[(Rose, 2.0), (Cubes, 2.0), (Veins, 1.0)],
        Rock::Ice => &[(Slabs, 4.0)],
    }
}

/// One giant.
#[derive(Clone, Debug, PartialEq)]
pub struct Giant {
    pub kind: Kind,
    /// A bridge over a gorge.
    pub bridge: bool,
    /// A hall in a cave: no sun, and only near by to see.
    pub cave: bool,
    /// The middle, on the ground.
    pub origin: V3,
    pub solids: Vec<Solid>,
    /// How far the solids go from the middle, in metres, on the ground plane.
    pub reach_m: f32,
    /// The top above `origin`.
    pub top_m: f32,
    /// Two colours (sRGB, 0 to 1). Each solid is between them.
    pub colours: [[f32; 3]; 2],
    /// See `Kind::clear`.
    pub clear: f32,
}

impl Giant {
    pub fn mesh(&self) -> GiantMesh {
        let mut out = GiantMesh::default();
        for s in &self.solids {
            let c = [0, 1, 2]
                .map(|k| self.colours[0][k] + (self.colours[1][k] - self.colours[0][k]) * s.tint);
            s.mesh(c, &mut out);
        }
        out
    }

    /// The signed distance to the nearest solid (at least).
    pub fn distance(&self, p: V3) -> f32 {
        self.solids
            .iter()
            .map(|s| s.distance(p))
            .fold(f32::MAX, f32::min)
    }
}

/// The giants of a zone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Giants {
    pub list: Vec<Giant>,
}

impl Giants {
    /// Leaves out the props that stand in a giant or at its foot. `lo`, `hi`:
    /// the box of the props on the ground plane.
    pub fn clear_props(
        &self,
        props: &mut Vec<crate::scatter::Instance>,
        lo: [f32; 2],
        hi: [f32; 2],
    ) {
        /// The free strip round a solid, in metres.
        const FREE_M: f32 = 0.5;
        let near: Vec<&Solid> = self
            .list
            .iter()
            .flat_map(|g| &g.solids)
            .filter(|s| {
                s.lo[0] < hi[0] + 3.0
                    && s.hi[0] > lo[0] - 3.0
                    && s.lo[2] < hi[1] + 3.0
                    && s.hi[2] > lo[1] - 3.0
            })
            .collect();
        if !near.is_empty() {
            props.retain(|i| {
                let p = [i.pos[0], i.pos[1] + 0.4 * i.scale[1], i.pos[2]];
                let r = FREE_M + 0.3 * i.scale[0];
                !near.iter().any(|s| s.distance(p) < r)
            });
        }
    }
}

/// The size of a giant on a planet with weak gravity, next to the Earth.
/// A guess of ours: a crystal breaks when it is too long for its weight.
fn size_of(g: &Geology) -> f32 {
    (1.25 - 0.3 * g.gravity).clamp(0.85, 1.15)
}

/// The colours of a kind in a world.
fn colours(kind: Kind, rock: Rock, recipe: &ZoneRecipe, r: &mut Rng) -> [[f32; 3]; 2] {
    let ground = &recipe.looks.ground;
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
    let mineral = recipe
        .looks
        .mineral
        .as_ref()
        .map(|m| m.crystal())
        .or_else(|| crate::caves::forms::mineral_crystal(recipe.looks.palette_name()))
        .map(|m| m.colours.map(|c| c.map(|v| v.max(0.0).sqrt())));
    // Of two that the seed picks, the one that stands out from the ground.
    let far = |c: &[[f32; 3]; 2]| -> f32 {
        let of = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>();
        of(c[0], ground.flat) + of(c[1], ground.flat) + 0.5 * of(c[1], ground.rock)
    };
    let pick = |r: &mut Rng, list: &[[[f32; 3]; 2]]| {
        let n = list.len() as u32 - 1;
        let (a, b) = (list[r.int(0, n) as usize], list[r.int(0, n) as usize]);
        if far(&a) > far(&b) {
            a
        } else {
            b
        }
    };
    match kind {
        Kind::Beams => {
            let own = pick(
                r,
                &[
                    [[0.93, 0.89, 0.78], [0.86, 0.76, 0.58]],
                    [[0.90, 0.93, 0.92], [0.72, 0.82, 0.84]],
                    [[0.92, 0.78, 0.52], [0.80, 0.58, 0.34]],
                ],
            );
            mineral.map_or(own, |m| [mix(own[0], m[0], 0.55), mix(own[1], m[1], 0.7)])
        }
        Kind::Quartz => mineral.unwrap_or_else(|| {
            pick(
                r,
                &[
                    // Rock crystal, amethyst, citrine, smoky, rose.
                    [[0.88, 0.92, 0.95], [0.66, 0.76, 0.84]],
                    [[0.66, 0.44, 0.86], [0.36, 0.18, 0.58]],
                    [[0.96, 0.74, 0.30], [0.80, 0.46, 0.12]],
                    [[0.62, 0.54, 0.48], [0.30, 0.25, 0.23]],
                    [[0.93, 0.74, 0.76], [0.80, 0.54, 0.58]],
                ],
            )
        }),
        Kind::Cubes if rock == Rock::Ironstone => [[0.80, 0.70, 0.44], [0.58, 0.47, 0.27]],
        Kind::Cubes => {
            let own = pick(
                r,
                &[
                    // Salt: clear, rose, blue, amber.
                    [[0.90, 0.93, 0.95], [0.60, 0.72, 0.84]],
                    [[0.96, 0.78, 0.74], [0.84, 0.44, 0.44]],
                    [[0.74, 0.86, 0.97], [0.30, 0.46, 0.86]],
                    [[0.97, 0.80, 0.56], [0.86, 0.52, 0.26]],
                ],
            );
            mineral.map_or(own, |m| [mix(own[0], m[0], 0.4), mix(own[1], m[1], 0.6)])
        }
        Kind::Veins => match rock {
            Rock::Ironstone | Rock::Sandstone => [[0.48, 0.27, 0.19], [0.30, 0.17, 0.15]],
            _ => [[0.95, 0.90, 0.84], [0.80, 0.66, 0.54]],
        },
        Kind::Columns => [
            mix(ground.rock, [0.27, 0.26, 0.28], 0.6),
            mix(ground.rock, [0.52, 0.49, 0.46], 0.65),
        ],
        Kind::Boxwork => [
            mix(ground.band, [0.62, 0.42, 0.26], 0.55),
            mix(ground.rock, [0.36, 0.22, 0.15], 0.5),
        ],
        Kind::Tufa => [
            mix(ground.flat, [0.84, 0.80, 0.72], 0.75),
            mix(ground.flat2, [0.64, 0.58, 0.50], 0.65),
        ],
        Kind::Slabs => [[0.80, 0.91, 0.96], [0.42, 0.66, 0.80]],
        Kind::Rose if rock == Rock::Ironstone => [[0.36, 0.33, 0.36], [0.24, 0.20, 0.25]],
        Kind::Rose => [
            mix(ground.flat, [0.88, 0.76, 0.60], 0.6),
            mix(ground.rock, [0.66, 0.48, 0.34], 0.6),
        ],
    }
}

/// No giant comes nearer than this to the start point of the bear, in metres.
const START_FREE_M: f32 = 16.0;
/// The free ground between two giants, in metres.
const GAP_M: f32 = 12.0;
/// The places that one field looks at.
const LOOKS: u32 = 260;
/// How many of the best places get a real giant, until one fits.
const FITS: usize = 14;

/// What a giant is made from.
pub(crate) struct Ctx<'a> {
    pub zone: &'a Zone,
    /// The size (1 on Earth).
    pub size: f32,
    pub at: [f32; 2],
    /// The way of the field: along the cracks.
    pub way: [f32; 2],
    /// The other cracks.
    pub cross: [f32; 2],
}

impl Ctx<'_> {
    pub fn ground(&self, x: f32, z: f32) -> f32 {
        self.zone.heights.sample_world(x, z)
    }

    /// The ground, or the water over it: what the height of a giant counts
    /// from, so it shows in a lake too.
    pub fn level(&self, x: f32, z: f32) -> f32 {
        let y = self.ground(x, z);
        let deep = self.zone.water.at(&self.zone.heights, x, z);
        y + deep.map_or(0.0, |w| w.depth.max(0.0))
    }
}

struct Checks<'a> {
    zone: &'a Zone,
    caves: Option<&'a Caves>,
    keep: &'a KeepOut,
    start: V3,
    /// It may lean on a steep wall: where nothing else fits.
    lean: bool,
}

impl Checks<'_> {
    /// Tells if a solid can stand: its foot is in the ground where the bear
    /// needs no way, with no cave round it.
    fn stands(&self, s: &Solid) -> bool {
        let g = |p: V3| self.zone.heights.sample_world(p[0], p[2]);
        // All of it is in the ground: nobody sees it.
        if s.points().all(|p| p[1] < g(p) - 0.2) {
            return false;
        }
        if s.rests > 0 {
            let m = scale(add(s.lo, s.hi), 0.5);
            return s.distance([self.start[0], self.start[1] + 1.5, self.start[2]]) > START_FREE_M
                && (s.lo[1] > g(m) + 4.0 || self.keep.room(m[0], m[2]) > 1.0)
                && self
                    .caves
                    .is_none_or(|c| c.cave_value([m[0], m[1].min(g(m) - 1.0), m[2]]) > 1.0);
        }
        if s.rings[0].iter().any(|p| p[1] > g(*p) - 0.3) {
            return false;
        }
        if s.distance([self.start[0], self.start[1] + 1.5, self.start[2]]) < START_FREE_M {
            return false;
        }
        let (a, b) = (s.middle(0), s.apex.unwrap_or(s.middle(s.rings.len() - 1)));
        let r = 0.5
            * crate::rocks::sdf::length(crate::rocks::sdf::sub(
                s.rings[0][0],
                s.rings[0][s.rings[0].len() / 2],
            ));
        // From the foot up to the place where it leaves the ground.
        for i in 0..=12 {
            let t = i as f32 / 12.0;
            let p = add(scale(a, 1.0 - t), scale(b, t));
            if let Some(c) = self.caves {
                if c.cave_value(p) < r.min(4.0) + 1.0 {
                    return false;
                }
            }
            if p[1] > g(p) {
                // A tip that looks out of a cliff seems to hang in the air.
                if t > 0.55 && !self.lean {
                    return false;
                }
                // A crystal grows away from its wall. One that comes up along a
                // steep wall looks as if it hangs before it.
                let slope = [
                    0.5 * (g([p[0] + 1.0, 0.0, p[2]]) - g([p[0] - 1.0, 0.0, p[2]])),
                    0.5 * (g([p[0], 0.0, p[2] + 1.0]) - g([p[0], 0.0, p[2] - 1.0])),
                ];
                let up = 1.0 / (1.0 + slope[0] * slope[0] + slope[1] * slope[1]).sqrt();
                let d = crate::rocks::sdf::sub(b, a);
                let out = up * (d[1] - slope[0] * d[0] - slope[1] * d[2]);
                if !self.lean && up < 0.62 && out < 0.55 * crate::rocks::sdf::length(d) {
                    return false;
                }
                return self.keep.room(p[0], p[2]) > (r * 0.6).min(6.0);
            }
        }
        // It lies under the ground.
        true
    }
}

/// Takes away the solids that hang in the air: each must be in the ground, or
/// grown into one that is held.
fn hold(solids: &mut Vec<Solid>) {
    let mut held: Vec<bool> = solids.iter().map(|s| s.rests == 0).collect();
    let mut needs: Vec<u8> = solids.iter().map(|s| s.rests).collect();
    let mut open: Vec<usize> = (0..solids.len()).filter(|i| held[*i]).collect();
    while let Some(i) = open.pop() {
        for j in 0..solids.len() {
            if !held[j] && solids[i].touches(&solids[j]) {
                needs[j] -= 1;
                if needs[j] == 0 {
                    held[j] = true;
                    open.push(j);
                }
            }
        }
    }
    let mut at = 0;
    solids.retain(|_| {
        at += 1;
        held[at - 1]
    });
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    crate::rocks::flat(a[0] - b[0], a[1] - b[1])
}

/// Makes the giants of a zone. The same zone gives the same giants.
pub fn place(
    zone: &Zone,
    caves: Option<&Caves>,
    keep: &KeepOut,
    lake_keep: &KeepOut,
    recipe: &ZoneRecipe,
) -> Giants {
    let Some(geology) = &zone.geology else {
        return Giants::default();
    };
    let seed = zone.seed ^ 0x61A7;
    let mut r = Rng::new(seed, 1);
    let h = &zone.heights;
    let half = h.world_size() * 0.5;
    let span = rock_radius(half).min(half - crate::rocks::EDGE_KEEP_M);
    let (sx, sz) = zone.start_point();
    let start = [sx, h.sample_world(sx, sz), sz];

    // The fields: a kind of the main rock first, then others.
    let pick = |rock: Rock, not: &[(Kind, Rock)], r: &mut Rng| -> Option<(Kind, Rock)> {
        let list: Vec<(Kind, f32)> = kinds_of(rock)
            .iter()
            .copied()
            .filter(|k| not.iter().all(|n| n.0 != k.0))
            .collect();
        let mut at = r.f() * list.iter().map(|k| k.1).sum::<f32>();
        for (k, w) in &list {
            at -= w;
            if at <= 0.0 {
                return Some((*k, rock));
            }
        }
        list.last().map(|k| (k.0, rock))
    };
    let mut kinds: Vec<(Kind, Rock)> = Vec::new();
    kinds.extend(pick(geology.rock, &kinds, &mut r));
    if r.f() < 0.75 {
        kinds.extend(pick(geology.other, &kinds, &mut r));
    }
    if r.f() < 0.3 {
        kinds.extend(pick(geology.rock, &kinds, &mut r));
    }
    let looks: Vec<[[f32; 3]; 2]> = kinds
        .iter()
        .map(|(k, rock)| colours(*k, *rock, recipe, &mut r))
        .collect();
    // The first kind has the most fields.
    let fields: Vec<usize> = match kinds.len() {
        0 => return Giants::default(),
        1 => vec![0, 0, 0, 0],
        2 => vec![0, 1, 0, 1, 0],
        _ => vec![0, 1, 0, 2, 0],
    };
    let mut list: Vec<Giant> = Vec::new();
    let size = size_of(geology);
    for (n, &ki) in fields.iter().enumerate() {
        let (kind, rock) = kinds[ki];
        let mut r = Rng::new(hash2(n as i32, 0x91A, seed), 2);
        let turn = usize::from(r.f() < 0.35);
        let (way, cross) = (geology.joints[turn], geology.joints[1 - turn]);
        let part = std::cell::Cell::new(1.0);
        let lean = std::cell::Cell::new(false);
        let make = |at: [f32; 2], number: i32, bridge: Option<[[f32; 3]; 2]>, wet: bool| {
            let mut fr = Rng::new(hash2(number, n as i32, seed ^ 0xF17), 3);
            let cx = Ctx {
                zone,
                size: size * part.get() * fr.range(0.85, 1.15),
                at,
                way,
                cross,
            };
            let mut solids = match bridge {
                Some(ends) => kinds::bridge(kind, ends, &mut fr),
                None => kinds::make(kind, &cx, &mut fr),
            };
            let checks = Checks {
                zone,
                caves,
                keep: if wet { lake_keep } else { keep },
                start,
                lean: lean.get(),
            };
            let all = solids.len();
            let first = solids.first().map(|s| s.lo);
            solids.retain(|s| checks.stands(s));
            hold(&mut solids);
            // The main solid and most of the others must stand.
            if solids.is_empty() || solids.first().map(|s| s.lo) != first {
                return None;
            }
            if bridge.is_none() && (solids.len() as f32) < 0.7 * all as f32 {
                return None;
            }
            let y = h.sample_world(at[0], at[1]);
            let reach = solids
                .iter()
                .flat_map(Solid::points)
                .map(|p| dist([p[0], p[2]], at))
                .fold(0.0, f32::max);
            let top = solids.iter().map(|s| s.hi[1]).fold(f32::MIN, f32::max) - y;
            Some(Giant {
                kind,
                bridge: bridge.is_some(),
                cave: false,
                origin: [at[0], y, at[1]],
                solids,
                reach_m: reach,
                top_m: top,
                colours: looks[ki],
                clear: kind.clear(rock),
            })
        };
        // The places, the best first.
        let mut spots: Vec<(f32, [f32; 2], bool)> = Vec::new();
        for _ in 0..LOOKS {
            let u = r.f();
            let (s, c) = crate::detmath::sin_cos(r.range(0.0, std::f32::consts::TAU));
            let d = if n == 0 {
                r.range(65.0, 210.0)
            } else {
                r.range(120.0, 2.0 * span) * r.range(0.5, 1.0)
            };
            let (x, z) = (sx + c * d, sz + s * d);
            if crate::rocks::flat(x, z) > span {
                continue;
            }
            let wet = zone.water.at(h, x, z).is_some_and(|w| {
                w.body.kind != WaterKind::River && w.depth > 1.0 && w.depth < 14.0
            });
            // Fields 1 and 3 can grow in a lake; the others are to walk to.
            if wet && !(kind.in_lake() && n % 2 == 1) {
                continue;
            }
            let room = if wet { lake_keep } else { keep }.room(x, z);
            if room < kind.room_m() {
                continue;
            }
            if list
                .iter()
                .any(|g| dist([x, z], [g.origin[0], g.origin[2]]) < g.reach_m + 45.0)
            {
                continue;
            }
            let score = score(zone, geology, start, [x, z], wet, n) + 0.35 * u;
            spots.push((score, [x, z], wet));
        }
        spots.sort_by(|a, b| b.0.total_cmp(&a.0));
        let find = |most: usize| {
            spots
                .iter()
                .take(most)
                .find_map(|(_, at, wet)| Some((make(*at, 0, None, *wet)?, *at, *wet)))
        };
        let mut found = find(FITS);
        // The first field must stand near the start. On rough ground it takes a
        // place that is less good, or it is smaller.
        for (smaller, leans) in [
            (1.0, false),
            (0.7, false),
            (0.5, false),
            (1.0, true),
            (0.5, true),
        ] {
            if n == 0 && found.is_none() {
                part.set(smaller);
                lean.set(leans);
                found = find(usize::MAX);
            }
        }
        let Some((g, at, wet)) = found else {
            continue;
        };
        let reach = g.reach_m;
        list.push(g);
        // More of the same field, along the cracks.
        let more = if kind == Kind::Veins { 1 } else { r.int(1, 2) };
        let mut found = 0;
        for i in 1..=6 {
            if found == more {
                break;
            }
            let sign = if i % 2 == 0 { -1.0 } else { 1.0 };
            let d = sign * (1.5 * reach + GAP_M) * ((i + 1) / 2) as f32;
            let off = r.range(-0.3, 0.3) * reach;
            let p = [
                at[0] + way[0] * d + cross[0] * off,
                at[1] + way[1] * d + cross[1] * off,
            ];
            if crate::rocks::flat(p[0], p[1]) > span {
                continue;
            }
            let near = |g: &Giant| {
                dist(p, [g.origin[0], g.origin[2]]) < 0.62 * (g.reach_m + reach) + GAP_M
            };
            if list.iter().any(near) {
                continue;
            }
            if let Some(g) = make(p, i, None, wet) {
                list.push(g);
                found += 1;
            }
        }
        // A crystal over a gorge, one for the first and the second kind.
        if n < 2 {
            if let Some(ends) = gorge(zone, keep, &list, start, span, size, &mut r) {
                let at = [
                    0.5 * (ends[0][0] + ends[1][0]),
                    0.5 * (ends[0][2] + ends[1][2]),
                ];
                list.extend(make(at, 90, Some(ends), false));
            }
        }
    }
    // A crystal hall, in a world with crystals that grow in water or a cleft.
    let clear = |k: Kind| matches!(k, Kind::Beams | Kind::Quartz | Kind::Cubes | Kind::Slabs);
    let own = kinds
        .iter()
        .position(|(k, rock)| clear(*k) && *rock != Rock::Ironstone);
    if let (Some(ki), Some(caves)) = (own, caves) {
        let mut r = Rng::new(seed ^ 0xCA7E, 5);
        let under = |p: V3| p[1] < h.sample_world(p[0], p[2]) - 4.0;
        if let Some((at, solids)) = hall::hall(kinds[ki].0, caves, &under, &mut r) {
            let reach = solids
                .iter()
                .flat_map(Solid::points)
                .map(|p| dist([p[0], p[2]], [at[0], at[2]]))
                .fold(0.0, f32::max);
            let top = solids.iter().map(|s| s.hi[1]).fold(f32::MIN, f32::max) - at[1];
            list.push(Giant {
                kind: kinds[ki].0,
                bridge: false,
                cave: true,
                origin: at,
                solids,
                reach_m: reach,
                top_m: top,
                colours: looks[ki],
                clear: kinds[ki].0.clear(kinds[ki].1),
            });
        }
    }
    Giants { list }
}

/// How good a place is: in view of the start, on a contact or a shore, on a
/// rise, and not too steep.
fn score(zone: &Zone, g: &Geology, start: V3, at: [f32; 2], wet: bool, field: usize) -> f32 {
    let h = &zone.heights;
    let y = h.sample_world(at[0], at[1]);
    let ring = |d: f32| {
        [
            [1.0, 0.0],
            [0.7, 0.7],
            [0.0, 1.0],
            [-0.7, 0.7],
            [-1.0, 0.0],
            [-0.7, -0.7],
            [0.0, -1.0],
            [0.7, -0.7],
        ]
        .map(|q| h.sample_world(at[0] + q[0] * d, at[1] + q[1] * d) - y)
    };
    let near = ring(14.0);
    let rough = near.iter().map(|v| v.abs()).fold(0.0, f32::max);
    let rise = -ring(60.0).iter().sum::<f32>() / 8.0;
    let wide = ring(28.0).iter().map(|v| v.abs()).fold(0.0, f32::max);
    let mut s = 0.5 * (rise / 20.0).clamp(-1.0, 1.0)
        - 0.9 * ((rough - 4.0) / 8.0).clamp(0.0, 2.0)
        - 0.7 * ((wide - 9.0) / 14.0).clamp(0.0, 2.0);
    let d = dist(at, [start[0], start[2]]);
    if field == 0 || d < 420.0 {
        // The line from the eye of the bear to 15 m over the place.
        let free = (1..24).all(|i| {
            let t = i as f32 / 24.0;
            let (x, z) = (
                start[0] + (at[0] - start[0]) * t,
                start[2] + (at[1] - start[2]) * t,
            );
            h.sample_world(x, z) < start[1] + 1.0 + (y + 15.0 - start[1] - 1.0) * t
        });
        s += if free { 1.0 } else { 0.0 } * if field == 0 { 2.0 } else { 0.5 };
    }
    let c = g.contact_m(at[0], at[1]).abs() / 45.0;
    s += 0.6 * (1.0 - c).max(0.0);
    if wet {
        s += 0.5;
    } else if [[40.0, 0.0], [-40.0, 0.0], [0.0, 40.0], [0.0, -40.0]]
        .iter()
        .any(|q| zone.water.at(h, at[0] + q[0], at[1] + q[1]).is_some())
    {
        s += 0.3;
    }
    s
}

/// Two rims with a gorge between them: the ends of a bridge.
fn gorge(
    zone: &Zone,
    keep: &KeepOut,
    list: &[Giant],
    start: V3,
    span: f32,
    size: f32,
    r: &mut Rng,
) -> Option<[V3; 2]> {
    /// The gorge is at least this deep under the bridge, in metres.
    const DEEP_M: f32 = 11.0;
    let h = &zone.heights;
    let mut best: Option<(f32, [V3; 2])> = None;
    for _ in 0..2600 {
        let (x, z) = (r.range(-span, span), r.range(-span, span));
        let len = r.range(24.0, 62.0) * size;
        let (s, c) = crate::detmath::sin_cos(r.range(0.0, std::f32::consts::PI));
        let end = |k: f32| {
            let (px, pz) = (x + c * len * k, z + s * len * k);
            [px, h.sample_world(px, pz), pz]
        };
        let (a, b) = (end(-0.5), end(0.5));
        let line = |k: f32| a[1] + (b[1] - a[1]) * (k + 0.5);
        if (a[1] - b[1]).abs() > 0.22 * len || line(0.0) - end(0.0)[1] < DEEP_M {
            continue;
        }
        // Both rims stand up to the ends, and the gorge is free between.
        if line(-0.25) - end(-0.25)[1] < 2.0 || line(0.25) - end(0.25)[1] < 2.0 {
            continue;
        }
        if keep.room(a[0], a[2]) < 4.0 || keep.room(b[0], b[2]) < 4.0 {
            continue;
        }
        if crate::rocks::flat(x, z) > span
            || list
                .iter()
                .any(|g| dist([x, z], [g.origin[0], g.origin[2]]) < g.reach_m + 0.5 * len)
        {
            continue;
        }
        let d = dist([x, z], [start[0], start[2]]);
        let worth = ((line(0.0) - end(0.0)[1]) / 30.0).min(1.2) - d / 700.0;
        if best.as_ref().is_none_or(|b| worth > b.0) {
            best = Some((worth, [a, b]));
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests;

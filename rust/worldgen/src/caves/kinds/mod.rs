//! The kinds of caves of a planet with a geology (`plan/bare-worlds.md`).
//!
//! Mikey (2026-12-26): "each cave mouth seems to always have the same long
//! throat", "it mostly still felt like the same old big cave room". So the
//! rock and the way that the hole opened decide the plan, the section of the
//! passages, the rooms and the mouth. The old plan (`build.rs`) is one kind
//! of many: the great halls.
//!
//! A world gets one to three large systems of different kinds, some of middle
//! size and many small caves. The recipes are in `flow.rs` (water and lava
//! that ran), `rooms.rs` (rooms and halls), and `small.rs`. They dig with the
//! tools of `dig.rs`.

mod bays;
mod deep;
mod dig;
mod fallen;
mod flow;
mod fronts;
mod river;
mod rooms;
mod small;
#[cfg(test)]
mod tests;

use super::build::{dist2, measure, Land, Rng};
use super::field::HOLE_PROBE_M;
use super::{CaveParams, CaveSystem, Caves, Mouth, MouthKind, Skin, Stone, StoneShape};
use crate::geology::{Carve, Crust, Geology, Rock, Wear};
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::noise::hash2;
use dig::{Dig, Ground, LowMap};
use rayon::prelude::*;
use std::collections::HashSet;

/// What made a cave system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CaveKind {
    /// The old plan: a long throat, great round halls in a chain.
    #[default]
    Halls,
    /// A stream in limestone: a tree of tubes, canyons and shafts, in levels.
    Stream,
    /// Water rose through a thin bed with cracks: a grid of slots.
    Maze,
    /// Salt: a narrow winding canyon, then a wide low hall.
    Salt,
    /// A weak bed washed out: wide low halls with pillars like hourglasses.
    Pillars,
    /// Sour gas from below: smooth rooms at one level, cracks in the floor.
    Acid,
    /// Warm water from below: spheres on spheres over a lake.
    Spheres,
    /// Lava ran out from under its roof: one long tube.
    LavaTube,
    /// A drained vent: a bottle under a small hole.
    Vent,
    /// Melt water in ice: a deep round shaft and a winding canyon.
    Ice,
    /// Blocks slid apart: tall slits side by side.
    Cracks,
    /// The gaps between fallen blocks.
    Blocks,
    /// Ore shrank and the rock over it sank: a dome over a hill of blocks,
    /// with a crack round it.
    OreDome,
    /// Soft rock under a hard crust: low rooms on a string under one lip.
    Beads,
    /// A room that is open to the day.
    Shelter,
    /// A way right through the rock.
    Arch,
    /// A pit that gets wider downward.
    BellPit,
    /// One small room with a short way in.
    Den,
    /// A small cave with two mouths, one over the other.
    TwoDoors,
    /// A narrow slit down into the rock.
    Slit,
    /// A great hall whose roof fell in: the day on a hill of rock.
    Sunken,
}

/// The skins of the walls of a cave, for the shader. The first four numbers:
/// how much shows of the beds and of the cracks of the rock, of the lines that
/// water draws down, and of its veins. Then the colour of the coat (linear
/// light) and how much of the wall it covers.
/// - 0: broken rock, as it is.
/// - 1: worn smooth by a stream, with its mud.
/// - 2: eaten by damp air: bare and even.
/// - 3: acid left a crust of white gypsum.
/// - 4: glazed and burnt by heat.
/// - 5: rust from ore.
/// - 6: calcite that ran down the walls.
/// - 7: weathered by wind and rain, with dark streaks.
pub const SKINS: [([f32; 4], [f32; 4]); 8] = [
    ([1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 0.0, 0.0]),
    ([0.4, 0.45, 0.8, 0.7], [0.25, 0.19, 0.13, 0.24]),
    ([0.07, 0.1, 0.4, 0.4], [0.50, 0.44, 0.36, 0.42]),
    ([0.1, 0.2, 0.0, 0.0], [0.66, 0.65, 0.60, 0.86]),
    ([0.0, 0.0, 1.6, 0.0], [0.105, 0.04, 0.03, 0.62]),
    ([0.3, 0.9, 1.0, 0.5], [0.34, 0.12, 0.035, 0.6]),
    ([0.12, 0.15, 2.6, 0.3], [0.56, 0.45, 0.29, 0.92]),
    ([0.65, 0.5, 2.2, 0.6], [0.1, 0.075, 0.06, 0.24]),
];

impl CaveKind {
    pub const ALL: [CaveKind; 20] = [
        CaveKind::Halls,
        CaveKind::Stream,
        CaveKind::Maze,
        CaveKind::Salt,
        CaveKind::Pillars,
        CaveKind::Acid,
        CaveKind::Spheres,
        CaveKind::LavaTube,
        CaveKind::Vent,
        CaveKind::Ice,
        CaveKind::Cracks,
        CaveKind::Blocks,
        CaveKind::OreDome,
        CaveKind::Beads,
        CaveKind::Shelter,
        CaveKind::Arch,
        CaveKind::BellPit,
        CaveKind::Den,
        CaveKind::TwoDoors,
        CaveKind::Sunken,
    ];

    /// The skin of its walls (`SKINS`): what made the cave also finished it.
    pub fn skin(self) -> usize {
        match self {
            CaveKind::Halls | CaveKind::Maze | CaveKind::Blocks | CaveKind::Cracks => 0,
            CaveKind::Sunken => 0,
            // The rock itself has the look.
            CaveKind::Salt | CaveKind::Ice => 0,
            CaveKind::Stream | CaveKind::TwoDoors | CaveKind::Arch => 1,
            CaveKind::Spheres => 2,
            CaveKind::Acid => 3,
            CaveKind::LavaTube | CaveKind::Vent => 4,
            CaveKind::OreDome => 5,
            CaveKind::Beads | CaveKind::Pillars => 6,
            CaveKind::Shelter | CaveKind::Den | CaveKind::Slit | CaveKind::BellPit => 7,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            CaveKind::Halls => "halls",
            CaveKind::Stream => "stream",
            CaveKind::Maze => "maze",
            CaveKind::Salt => "salt",
            CaveKind::Pillars => "pillars",
            CaveKind::Acid => "acid",
            CaveKind::Spheres => "spheres",
            CaveKind::LavaTube => "lavatube",
            CaveKind::Vent => "vent",
            CaveKind::Ice => "ice",
            CaveKind::Cracks => "cracks",
            CaveKind::Blocks => "blocks",
            CaveKind::OreDome => "oredome",
            CaveKind::Beads => "beads",
            CaveKind::Shelter => "shelter",
            CaveKind::Arch => "arch",
            CaveKind::BellPit => "bellpit",
            CaveKind::Den => "den",
            CaveKind::TwoDoors => "twodoors",
            CaveKind::Slit => "slit",
            CaveKind::Sunken => "sunken",
        }
    }
}

/// How large a system is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Size {
    Small,
    Middle,
    Big,
}

impl Size {
    /// One of three values.
    pub fn of<T: Copy>(self, v: [T; 3]) -> T {
        v[self as usize]
    }
}

/// A place on the ground where a cave could open.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub x: f32,
    pub z: f32,
    pub y: f32,
    /// The direction up the hill, and the slope there.
    pub up: [f32; 2],
    pub slope: f32,
    /// How much higher the ground is 40 m up the hill, and lower 40 m down.
    pub behind: f32,
    pub below: f32,
    pub key: u32,
}

impl Place {
    /// Flat land: a cave starts here from a hole in the ground.
    pub fn flat(&self) -> bool {
        self.slope < 0.35
    }
}

/// The places are on a grid with this step, in metres.
const PLACE_STEP_M: f32 = 9.0;

fn place_at(g: &Ground, x: f32, z: f32, key: u32) -> Place {
    let (up, slope) = g.land.uphill(x, z);
    let y = g.land.at(x, z);
    Place {
        x,
        z,
        y,
        up,
        slope,
        behind: g.land.at(x + up[0] * 40.0, z + up[1] * 40.0) - y,
        below: y - g.land.at(x - up[0] * 40.0, z - up[1] * 40.0),
        key,
    }
}

fn places(g: &Ground) -> Vec<Place> {
    let n = (g.safe / PLACE_STEP_M) as i32;
    let mut out = Vec::new();
    for iz in -n..=n {
        for ix in -n..=n {
            let (x, z) = (ix as f32 * PLACE_STEP_M, iz as f32 * PLACE_STEP_M);
            if g.safe_at(x, z, 16.0) {
                out.push(place_at(g, x, z, hash2(ix, iz, g.geology.seed ^ 0x9A7E)));
            }
        }
    }
    out.sort_by_key(|p| p.key);
    out
}

/// True if this kind can open at such a place.
fn suits(kind: CaveKind, p: &Place) -> bool {
    use CaveKind::*;
    let hill = p.slope > 0.6 && p.behind > 14.0;
    match kind {
        Vent | BellPit | Slit => p.slope < 0.7,
        Sunken => p.slope < 0.5,
        Ice => p.slope < 0.7,
        LavaTube => p.below > 5.0 && p.slope < 0.9,
        Cracks => p.slope > 0.6 && p.behind > 24.0,
        Shelter | Beads | TwoDoors => p.slope > 0.6 && p.behind > 16.0,
        Arch => p.slope > 0.5 && p.behind > 8.0,
        Blocks => p.flat() || p.slope > 0.4 && p.behind > 10.0,
        // The other kinds go in at a slope, or down from flat land.
        _ => hill || p.flat(),
    }
}

/// How often each large kind comes in this rock.
fn weights(g: &Geology, rock: Rock) -> Vec<(CaveKind, f32)> {
    use CaveKind::*;
    let below = if g.from_below { 3.0 } else { 0.0 };
    let mut w = match rock {
        Rock::Limestone => vec![(Stream, 3.0), (Maze, 1.0), (OreDome, 1.0), (Halls, 0.6)],
        Rock::Marble => vec![(Stream, 2.0), (Cracks, 1.6), (OreDome, 0.8), (Halls, 0.5)],
        Rock::Gypsum => vec![(Maze, 4.0), (Stream, 1.2), (BellPit, 1.0), (Pillars, 0.5)],
        Rock::Salt => vec![(Salt, 4.0), (Pillars, 0.7), (BellPit, 1.0), (Arch, 0.5)],
        Rock::Sandstone => vec![(Pillars, 2.2), (Cracks, 1.6), (Shelter, 1.0), (Beads, 0.6)],
        Rock::Quartzite => vec![
            (Pillars, 3.5),
            (Cracks, 1.2),
            (Shelter, 0.6),
            (BellPit, 0.6),
        ],
        Rock::Mudstone => vec![(Salt, 1.2), (BellPit, 1.0), (Blocks, 0.8)],
        Rock::Basalt => vec![(LavaTube, 3.5), (Vent, 1.6), (Blocks, 0.8), (Cracks, 1.0)],
        Rock::Granite => vec![(Blocks, 2.5), (Cracks, 2.5), (Shelter, 0.8), (Arch, 0.8)],
        Rock::Ironstone => vec![(Beads, 3.0), (OreDome, 1.2), (Pillars, 0.8), (Shelter, 0.6)],
        Rock::Ice => vec![(Ice, 4.0), (Cracks, 1.2), (Arch, 0.8), (BellPit, 0.6)],
    };
    if rock.soluble() > 0.3 && rock != Rock::Ice {
        w.push((Acid, below));
        w.push((Spheres, below));
    }
    if g.crust == Crust::Volcanic {
        w.push((Vent, 0.8));
        w.push((LavaTube, if rock == Rock::Basalt { 1.5 } else { 0.0 }));
    }
    if g.wear == Wear::Collapse {
        w.push((BellPit, 1.2));
    }
    // A roof falls in where it is wide: in rock that water eats, and over beds
    // that washed out.
    let falls_in = match rock {
        Rock::Limestone | Rock::Marble | Rock::Gypsum => 1.6,
        Rock::Sandstone | Rock::Quartzite => 0.9,
        Rock::Basalt | Rock::Ironstone | Rock::Salt => 0.6,
        Rock::Ice => 0.4,
        Rock::Granite | Rock::Mudstone => 0.0,
    };
    let often = if g.wear == Wear::Collapse { 2.0 } else { 1.0 };
    w.push((Sunken, falls_in * often));
    w
}

/// The kinds of the small caves in this rock.
fn small_weights(g: &Geology, rock: Rock) -> Vec<(CaveKind, f32)> {
    use CaveKind::*;
    let mut w = vec![
        (Den, 1.2),
        (TwoDoors, 0.8),
        (Shelter, 0.8),
        (Arch, 1.2),
        (Slit, 0.12),
        (BellPit, 0.15),
    ];
    match rock {
        Rock::Limestone | Rock::Marble => {
            w.extend([(Stream, 1.0), (Spheres, 0.4)]);
        }
        Rock::Gypsum => w.extend([(Maze, 1.4), (BellPit, 0.3)]),
        Rock::Salt | Rock::Mudstone => w.extend([(Salt, 1.4), (BellPit, 0.2)]),
        Rock::Sandstone | Rock::Quartzite => {
            w.extend([(Shelter, 1.2), (Pillars, 1.2), (Cracks, 0.7)]);
        }
        Rock::Basalt => w.extend([(LavaTube, 1.4), (Blocks, 0.5)]),
        Rock::Granite => w.extend([(Blocks, 1.6), (Cracks, 1.2)]),
        Rock::Ironstone => w.push((Beads, 1.6)),
        Rock::Ice => w.push((Ice, 1.6)),
    }
    if g.from_below && rock.soluble() > 0.3 {
        w.push((Spheres, 1.0));
    }
    w
}

/// Digs one system, or gives `None` where it does not fit.
fn dig_one(g: &Ground, kind: CaveKind, p: &Place, size: Size, index: usize) -> Option<CaveSystem> {
    use CaveKind::*;
    let rock = match kind {
        // A few kinds have only one rock.
        LavaTube | Vent => Rock::Basalt,
        _ => g.geology.rock_at(p.x, p.z),
    };
    let key = hash2(p.key as i32, kind as i32 * 7 + size as i32, 0xCA5E);
    let mut d = Dig::new(g, rock, key);
    d.one_rock = kind == LavaTube;
    d.vary = match kind {
        // Lava and a grid of cracks make even ways.
        LavaTube | Maze => 0.5,
        Arch | BellPit | Beads | Spheres => 0.0,
        Salt | Blocks | Vent => 0.7,
        _ => 0.9,
    };
    d.floors = match kind {
        // The gas of an acid cave eats flat floors, one over the other, and no
        // stream cuts them. Melt water saws deep into ice, and brine into salt.
        Acid => [2.0, 0.0],
        Ice => [0.0, 2.2],
        Salt => [0.6, 1.6],
        LavaTube => [1.5, 0.6],
        _ => [1.0; 2],
    };
    let mut rng = Rng::new(key, 3);
    let (d1, r) = (&mut d, &mut rng);
    match kind {
        Halls => None,
        Stream => flow::stream(d1, r, p, size),
        Salt => flow::salt(d1, r, p, size),
        Ice => flow::ice(d1, r, p, size),
        LavaTube => flow::lava_tube(d1, r, p, size),
        Maze => rooms::maze(d1, r, p, size),
        Pillars => rooms::pillars(d1, r, p, size),
        Acid => rooms::acid(d1, r, p, size),
        Spheres => rooms::spheres(d1, r, p, size),
        Vent => rooms::vent(d1, r, p, size),
        OreDome => rooms::ore_dome(d1, r, p, size),
        Blocks => rooms::blocks(d1, r, p, size),
        Cracks => rooms::cracks(d1, r, p, size),
        Beads => small::beads(d1, r, p, size),
        Shelter => small::shelter(d1, r, p, size),
        Arch => small::arch(d1, r, p, size),
        BellPit => small::bell_pit(d1, r, p, size),
        Den => small::den(d1, r, p),
        TwoDoors => small::two_doors(d1, r, p),
        Slit => small::slit(d1, r, p),
        Sunken => rooms::sunken(d1, r, p, size),
    }?;
    let goal = match kind {
        Shelter | Arch | BellPit | Den | TwoDoors | Slit | Vent | Spheres => 0,
        _ => size.of([2, 3, 5]) + rng.below(size.of([1, 2, 4])) as usize,
    };
    if goal > 0 && size != Size::Small {
        deep::go_deep(&mut d, &mut rng, size);
        deep::break_into(&mut d, &mut rng, kind);
        // Lava leaves no floors one over the other.
        if kind != LavaTube && (size == Size::Big || rng.f() < 0.6) {
            fallen::collapse(&mut d, &mut rng, size);
        }
    }
    d.more_doors(&mut rng, goal, size.of([24.0, 80.0, 130.0]));
    done(d, kind, key, index)
}

/// A block this far over a floor can be a bridge, in metres. A lower one comes
/// down on the floor.
const BRIDGE_M: f32 = 1.8;

/// Turns the digging into a system. `None` if a room has no way in.
fn done(mut d: Dig, kind: CaveKind, key: u32, index: usize) -> Option<CaveSystem> {
    if d.mouths.is_empty() {
        return None;
    }
    d.free_the_sponges();
    d.settle_the_blocks(&[], BRIDGE_M);
    d.free_the_ways();
    d.drop_the_loose_blocks();
    let mut nodes = d.nodes;
    let (mut lowest, mut highest) = measure(d.on.params, &mut nodes, &d.edges, &d.mouths, &[]);
    if nodes.iter().any(|n| !n.mouth_path_m.is_finite()) {
        return None;
    }
    for f in &d.air {
        let (lo, hi) = f.duct.bounds();
        lowest = lowest.min(lo[1]);
        highest = highest.max(hi[1]);
    }
    Some(CaveSystem {
        index,
        key,
        nodes,
        edges: d.edges,
        mouths: d.mouths,
        rocks: Vec::new(),
        voids: Vec::new(),
        cuts: Vec::new(),
        lobes: Vec::new(),
        cavern: None,
        drop: None,
        lowest_y: lowest,
        highest_y: highest,
        extra: d.extra,
        kind,
        air: d.air,
        stones: d.stones,
    })
}

/// The halls of a cave that another cave can break into.
fn rooms_of(s: &CaveSystem) -> Vec<deep::Room> {
    s.chambers()
        .map(|n| &s.nodes[n])
        .filter(|n| n.radius_m > 5.0 && n.pos[1] + n.half_height_m - n.floor_y > 6.0)
        .map(|n| deep::Room {
            floor: [n.pos[0], n.floor_y, n.pos[2]],
            half: n.radius_m,
            high: n.pos[1] + n.half_height_m - n.floor_y,
            kind: s.kind,
        })
        .collect()
}

/// How many tries a system of one kind gets before another kind has its turn.
const TRIES: usize = 60;
/// The small caves near the start point: how many, and how far.
const NEAR_CAVES: usize = 4;
const NEAR_M: (f32, f32) = (45.0, 210.0);

/// Makes the caves of a world, after the systems in `made`. `halls` digs one
/// system of the old plan.
pub(super) fn build(
    zone: &Zone,
    geology: &Geology,
    safe: f32,
    deep: f32,
    p: &CaveParams,
    mouths: &[[f32; 3]],
    made: &mut Vec<CaveSystem>,
) {
    let land = Land {
        h: &zone.heights,
        water: &zone.water,
        half: zone.heights.world_size() * 0.5,
    };
    let (sx, sz) = zone.start_point();
    let low = LowMap::new(&land);
    let mut g = Ground {
        low,
        land,
        safe,
        deep,
        start: [sx, sz],
        mouths: mouths.to_vec(),
        geology,
        params: p,
        level_y: 0.0,
        rooms: made.iter().flat_map(rooms_of).collect(),
    };
    let all = places(&g);
    // The lowest stand of the water: just over the valley floors.
    let mut heights: Vec<f32> = all.iter().map(|p| p.y).collect();
    heights.sort_by(f32::total_cmp);
    g.level_y = heights.get(heights.len() / 8).copied().unwrap_or(0.0) + 3.0;
    let mut rng = Rng::new(zone.seed ^ 0x0CA7_E51D, 0);
    let add = |g: &mut Ground, s: CaveSystem, made: &mut Vec<CaveSystem>| {
        g.mouths
            .extend(s.mouths.iter().map(|m| [m.pos[0], m.pos[2], m.radius_m]));
        g.rooms.extend(rooms_of(&s));
        made.push(s);
    };
    // The ways that the land asks for come first: a river needs them.
    for (i, c) in zone.carves.iter().enumerate() {
        let key = hash2(i as i32, 0xCA, zone.seed);
        let mut d = Dig::new(&g, geology.rock_at(c.path[0][0], c.path[0][2]), key);
        if small::carve(&mut d, c).is_some() {
            if let Some(mut s) = done(d, CaveKind::Arch, key, made.len()) {
                if let Some((_, level, look)) = zone.swims.iter().find(|w| w.0 == i) {
                    s.extra.pools.push(super::forms::PoolPlan {
                        at: c.path[c.path.len() / 2],
                        level: *level,
                        gour: None,
                        note: crate::cave_water::under_rock_note(look.0),
                        lake: Some(*look),
                    });
                }
                add(&mut g, s, made);
            }
        }
    }
    // One kind at a time, for tests and pictures.
    if let Some(kind) = p.only_kind {
        for size in [
            Size::Big,
            Size::Middle,
            Size::Middle,
            Size::Small,
            Size::Small,
        ] {
            let found = all
                .iter()
                .filter(|q| suits(kind, q))
                .take(900)
                .find_map(|q| {
                    let clear = made.iter().all(|s| far_from(s, q, 120.0));
                    clear.then(|| dig_one(&g, kind, q, size, made.len()))?
                });
            if let Some(s) = found {
                add(&mut g, s, made);
            }
        }
        return;
    }
    // The rivers that go through a hill, because few hills have two sides: the
    // longest ways of the whole world.
    let rivers = 1 + rng.below(2) as usize;
    let mut ways: Vec<(f32, usize, river::Line)> = all
        .par_iter()
        .enumerate()
        .filter(|(_, q)| q.slope > 0.45 && !q.flat())
        .filter_map(|(i, q)| {
            let mut r = Rng::new(hash2(q.key as i32, 0x51EE, zone.seed), 5);
            let line = river::through(&g, &mut r, q)?;
            Some((line.long * r.range(0.45, 1.0), i, line))
        })
        .collect();
    ways.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut dug = 0;
    let mut lines: Vec<(usize, river::Line)> = Vec::new();
    for &(_, i, line) in ways.iter().take(160) {
        if dug == rivers {
            break;
        }
        let q = &all[i];
        let alone = |(k, l): &(usize, river::Line)| river::apart((&all[*k], l), (q, &line));
        if !made.iter().all(|s| far_from(s, q, 60.0)) || !lines.iter().all(alone) {
            continue;
        }
        let key = hash2(q.key as i32, 0x51EF, zone.seed);
        let mut d = Dig::new(&g, geology.rock_at(q.x, q.z), key);
        d.vary = 0.9;
        let mut r = Rng::new(key, 3);
        if river::river(&mut d, &mut r, q, line).is_none() {
            continue;
        }
        deep::break_into(&mut d, &mut r, CaveKind::Stream);
        if let Some(s) = done(d, CaveKind::Stream, key, made.len()) {
            add(&mut g, s, made);
            lines.push((i, line));
            dug += 1;
        }
    }
    // Large and middle systems: each kind once, as long as others are left.
    let bigs = 1 + rng.below(3) as usize;
    let middles = 2 + rng.below(4) as usize;
    let mut seen: Vec<CaveKind> = made.iter().map(|s| s.kind).collect();
    let mut from = 0;
    for i in 0..bigs + middles {
        let size = if i < bigs { Size::Big } else { Size::Middle };
        for _ in 0..7 {
            // A place gives its rock, and the rock gives the kind.
            let Some(at) = all.get((rng.f() * all.len() as f32) as usize) else {
                break;
            };
            let mut list = weights(geology, geology.rock_at(at.x, at.z));
            for w in &mut list {
                // The halls have their own maker. No kind comes three times.
                match seen.iter().filter(|k| **k == w.0).count() {
                    _ if w.0 == CaveKind::Halls => w.1 = 0.0,
                    0 => {}
                    1 => w.1 *= 0.04,
                    _ => w.1 = 0.0,
                }
            }
            let w: Vec<f32> = list.iter().map(|w| w.1).collect();
            if w.iter().all(|w| *w <= 0.0) {
                continue;
            }
            let kind = list[rng.pick(&w)].0;
            let mut tries = 0;
            let n = all.len();
            let mut found = None;
            // Every second one starts near a large one, so that the two can
            // break into each other.
            let beside = (i % 2 == 1)
                .then(|| made.iter().rfind(|s| s.nodes.len() > 25))
                .flatten()
                .map(|s| [s.nodes[0].pos[0], s.nodes[0].pos[2]]);
            let near = |q: &Place| beside.is_none_or(|b| dist2(b, [q.x, q.z]) < BESIDE_M);
            for k in 0..n {
                let q = &all[(from + k) % n];
                if !near(q) {
                    continue;
                }
                if !suits(kind, q)
                    || !weights(geology, geology.rock_at(q.x, q.z))
                        .iter()
                        .any(|w| w.0 == kind)
                    || !made.iter().all(|s| far_from(s, q, 90.0))
                {
                    continue;
                }
                tries += 1;
                if tries > TRIES {
                    break;
                }
                if let Some(s) = dig_one(&g, kind, q, size, made.len()) {
                    from = (from + k + 1) % n;
                    found = Some(s);
                    break;
                }
            }
            if let Some(s) = found {
                seen.push(kind);
                add(&mut g, s, made);
                break;
            }
        }
    }
    // The small ones: a few near the start first, then all over the land.
    let count = 12 + rng.below(9) as usize;
    let start = g.start;
    let mut near: Vec<&Place> = all
        .iter()
        .filter(|q| {
            let d = dist2([q.x, q.z], start);
            d > NEAR_M.0 && d < NEAR_M.1
        })
        .collect();
    near.sort_by_key(|q| q.key ^ 0x55);
    let mut last: Vec<CaveKind> = Vec::new();
    let mut left = [NEAR_CAVES, count];
    for (group, list) in [near, all.iter().collect()].into_iter().enumerate() {
        for q in list {
            if left[group] == 0 {
                break;
            }
            let gap = if group == 0 { 40.0 } else { 75.0 };
            if g.mouths
                .iter()
                .any(|m| dist2([m[0], m[1]], [q.x, q.z]) < gap)
            {
                continue;
            }
            let mut r = Rng::new(q.key, 11);
            let mut list = small_weights(geology, geology.rock_at(q.x, q.z));
            list.retain(|w| suits(w.0, q));
            for w in &mut list {
                // Neighbours differ.
                if last.iter().rev().take(3).any(|k| *k == w.0) {
                    w.1 *= 0.05;
                }
                // And no kind fills a land where few others fit (seeded 6: half
                // of the caves between its spires were dens).
                if 3 * last.iter().filter(|k| **k == w.0).count() > NEAR_CAVES + count {
                    w.1 = 0.0;
                }
            }
            if list.iter().all(|w| w.1 <= 0.0) {
                continue;
            }
            let w: Vec<f32> = list.iter().map(|w| w.1).collect();
            let kind = list[r.pick(&w)].0;
            if let Some(s) = dig_one(&g, kind, q, Size::Small, made.len()) {
                last.push(kind);
                add(&mut g, s, made);
                left[group] -= 1;
            }
        }
    }
    bays::open(&g, made, zone.seed);
    small::melt(&g, made, &mut rng);
    dig::free_the_others(made);
    // Where one cave cuts into another, a block can lose what held it.
    let mut air: Vec<dig::Boxed> = Vec::new();
    for s in made.iter() {
        air.extend(s.air.iter().map(|f| dig::boxed(f.duct)));
        let halls = s.chambers().filter(|c| !s.nodes[*c].own);
        air.extend(halls.map(|c| dig::boxed(bays::hall_air(&s.nodes[c]))));
    }
    made.par_iter_mut()
        .for_each(|s| dig::drop_the_loose(&mut s.stones, &air, |p| g.land.at(p[0], p[2])));
}

/// The great halls get their sponge rooms after all caves are there
/// (`forms::add_forms`), and a way of another cave can go through one.
pub(super) fn open_the_lanes(made: &mut [CaveSystem]) {
    dig::open_the_lanes(made);
}

/// A cave that starts beside another one is at most this far from it.
const BESIDE_M: f32 = 260.0;

/// The step of the search for holes that no recipe planned, in metres.
const HOLE_STEP_M: f32 = 1.5;
/// Holes nearer to each other than this are one.
const HOLE_REACH_M: f32 = 11.0;

/// Rock with no air in this distance is no pile of blocks, in metres.
const THICK_M: f32 = 3.0;

/// Looks if the rock at a place goes on: more than `most` cells of a metre, or
/// up to rock that does (`solid`, or thick rock). If not, gives its cells.
fn loose_rock(
    caves: &Caves,
    from: [i32; 3],
    most: usize,
    solid: &mut HashSet<[i32; 3]>,
) -> Option<HashSet<[i32; 3]>> {
    let mut seen = HashSet::from([from]);
    // The last one goes first, and that is the one below: the floor is there.
    let mut open = vec![from];
    while let Some(c) = open.pop() {
        if solid.contains(&c) || seen.len() > most {
            solid.extend(seen);
            return None;
        }
        for (axis, step) in [(1, 1), (0, -1), (0, 1), (2, -1), (2, 1), (1, -1)] {
            let mut n = c;
            n[axis] += step;
            if seen.contains(&n) {
                continue;
            }
            let rock = caves.wall_value(n.map(|v| v as f32));
            if rock > THICK_M {
                solid.extend(seen);
                return None;
            }
            if rock > 0.0 {
                seen.insert(n);
                open.push(n);
            }
        }
    }
    Some(seen)
}

/// Takes away the small piles that hang in the air of a cave in the end: the
/// bumps of a wall can leave a block that its form still holds
/// ([`dig::drop_the_loose`]). Gives true if there was one: the shapes are then
/// old.
pub(super) fn drop_what_floats(caves: &mut Caves) -> bool {
    /// A larger pile than this lies on the rock, in cubic metres.
    const PILE: usize = 500;
    let cell = |s: &Stone| match s.shape {
        StoneShape::Block { c, .. } => Some(c.map(|v| v.round() as i32)),
        StoneShape::Duct(_) => None,
    };
    let caves_now = &*caves;
    let floats: HashSet<[i32; 3]> = caves_now
        .systems
        .par_iter()
        .flat_map_iter(|s| {
            let mut solid = HashSet::new();
            let mut floats: HashSet<[i32; 3]> = HashSet::new();
            for at in s.stones.iter().filter_map(cell) {
                if floats.contains(&at) || caves_now.wall_value(at.map(|v| v as f32)) <= 0.0 {
                    continue;
                }
                if let Some(pile) = loose_rock(caves_now, at, PILE, &mut solid) {
                    floats.extend(pile);
                }
            }
            floats
        })
        .collect();
    let mut any = false;
    for s in &mut caves.systems {
        let before = s.stones.len();
        s.stones
            .retain(|s| cell(s).is_none_or(|c| !floats.contains(&c)));
        any |= s.stones.len() < before;
    }
    any
}

/// The ground over a cave is at least this thick away from the mouths: a
/// thinner crust breaks up in the voxels of the mesh, which are 1 m.
const CRUST_M: f32 = 2.4;
/// The step between two of the plates that make it thicker, and half the side
/// of a plate.
const PLATE_STEP_M: f32 = 3.0;
const PLATE_HALF_M: f32 = 2.7;

/// Puts plates of rock under the ground where the crust over a cave is thin.
/// Gives true if it made some: the shapes are then old.
///
/// A way in can run just under a steep side of its hill for a long time. There
/// the crust gets thicker too, but not at the hole itself.
pub(super) fn thicken_the_crust(caves: &mut Caves, ground: &HeightMap) -> bool {
    /// A plate stays this far from a hole, in cells of the search.
    const RIM_CELLS: i32 = 3;
    let all: std::collections::BTreeSet<(i32, i32)> = caves
        .open_columns(ground, HOLE_STEP_M, 0.1)
        .into_iter()
        .map(|(i, j, _)| (i, j))
        .collect();
    // Only the hole of a mouth itself: a second one beside it, where a notch in
    // the land meets the roof, has no rim and gets closed.
    let mut holes = std::collections::BTreeSet::new();
    let mut next: Vec<(i32, i32)> = all
        .iter()
        .copied()
        .filter(|(i, j)| {
            let p = [*i as f32 * HOLE_STEP_M, *j as f32 * HOLE_STEP_M];
            let by = |m: &Mouth| dist2([m.pos[0], m.pos[2]], p) < m.radius_m + 4.0;
            caves.mouths().any(by)
        })
        .collect();
    while let Some((i, j)) = next.pop() {
        if holes.insert((i, j)) {
            let beside = (-1..=1).flat_map(|a| (-1..=1).map(move |b| (i + a, j + b)));
            next.extend(beside.filter(|c| all.contains(c) && !holes.contains(c)));
        }
    }
    let by_a_hole = |i: i32, j: i32| {
        (-RIM_CELLS..=RIM_CELLS)
            .any(|a| (-RIM_CELLS..=RIM_CELLS).any(|b| holes.contains(&(i + a, j + b))))
    };
    // Straight down it is more than the thickness on a steep slope.
    let slope = |i: i32, j: i32| {
        let (x, z, e) = (i as f32 * HOLE_STEP_M, j as f32 * HOLE_STEP_M, 1.5);
        let a = ground.sample_world(x + e, z) - ground.sample_world(x - e, z);
        let b = ground.sample_world(x, z + e) - ground.sample_world(x, z - e);
        a.hypot(b) / (2.0 * e)
    };
    let mut near = caves.open_columns(ground, HOLE_STEP_M, CRUST_M);
    for (deep, from) in [(1.7, 1.0), (3.2, 2.0)] {
        let beside = caves.open_columns(ground, HOLE_STEP_M, deep * CRUST_M);
        near.extend(beside.into_iter().filter(|(i, j, _)| slope(*i, *j) > from));
    }
    let thin: Vec<(i32, i32, u16)> = near
        .into_iter()
        .filter(|(i, j, _)| {
            let p = [*i as f32 * HOLE_STEP_M, *j as f32 * HOLE_STEP_M];
            let apart = |m: &Mouth| dist2([m.pos[0], m.pos[2]], p);
            caves.mouths().all(|m| apart(m) > m.exempt_radius_m - 2.5)
                || !by_a_hole(*i, *j) && caves.mouths().all(|m| apart(m) > m.radius_m + 6.0)
        })
        .collect();
    let cell = |v: i32| (v as f32 * HOLE_STEP_M / PLATE_STEP_M).round() as i32;
    let mut plates: Vec<(i32, i32, u16)> = thin
        .iter()
        .map(|(i, j, s)| (cell(*i), cell(*j), *s))
        .collect();
    plates.sort_unstable();
    plates.dedup_by_key(|p| (p.0, p.1));
    let ways = dig::all_ways(&caves.systems);
    let mut any = false;
    for (i, j, system) in &plates {
        let (x, z) = (*i as f32 * PLATE_STEP_M, *j as f32 * PLATE_STEP_M);
        let e = 2.0;
        let gx = (ground.sample_world(x + e, z) - ground.sample_world(x - e, z)) / (2.0 * e);
        let gz = (ground.sample_world(x, z + e) - ground.sample_world(x, z - e)) / (2.0 * e);
        let unit = |v: [f32; 3]| {
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            v.map(|c| c / l)
        };
        // The plate lies along the slope.
        let up = unit([-gx, 1.0, -gz]);
        let along = unit([1.0, gx, 0.0]);
        let side = [
            along[1] * up[2] - along[2] * up[1],
            along[2] * up[0] - along[0] * up[2],
            along[0] * up[1] - along[1] * up[0],
        ];
        let thick = 0.5 * CRUST_M + 0.4;
        let y = ground.sample_world(x, z);
        // On a broken slope a wide plate lies deep, down in the way itself.
        // There a smaller one does it.
        let plate = [1.0f32, 0.7, 0.45].iter().find_map(|part| {
            let half = PLATE_HALF_M * part;
            // No corner of it looks out of a round slope.
            let out = |a: f32, b: f32| {
                let q = [0, 1, 2]
                    .map(|k| [x, y, z][k] + (along[k] * a + side[k] * b) * half + 0.2 * up[k]);
                q[1] - ground.sample_world(q[0], q[2])
            };
            let over = [-1.0, -0.5, 0.0, 0.5, 1.0]
                .iter()
                .flat_map(|a| [-1.0, -0.5, 0.0, 0.5, 1.0].map(|b| out(*a, b)))
                .fold(0.0f32, f32::max);
            let down = thick - 0.2 + (over + 0.1) * up[1];
            let stone = Stone {
                shape: StoneShape::Block {
                    c: [0, 1, 2].map(|k| [x, y, z][k] - up[k] * down),
                    axes: [along, side, up],
                    half: [half, half, thick],
                },
                skin: Skin::default(),
            };
            (!dig::closes(&stone, &ways)).then_some(stone)
        });
        if let Some(plate) = plate {
            caves.systems[*system as usize].stones.push(plate);
            any = true;
        }
    }
    any
}

/// Finds the places where cave air comes through the ground with no mouth
/// there (the bumps of a wall, or two kinds that met), and makes each a pit:
/// the mesh of the ground is cut only at a mouth. Gives the number of holes.
pub(super) fn name_the_holes(caves: &mut Caves, ground: &HeightMap) -> usize {
    let mouths: Vec<[f32; 3]> = caves
        .mouths()
        .map(|m| [m.pos[0], m.pos[2], m.exempt_radius_m - 2.5])
        .collect();
    let mut found: Vec<(i32, i32, u16)> = caves
        .open_columns(ground, HOLE_STEP_M, HOLE_PROBE_M)
        .into_iter()
        .filter(|(i, j, _)| {
            let (x, z) = (*i as f32 * HOLE_STEP_M, *j as f32 * HOLE_STEP_M);
            mouths.iter().all(|m| dist2([m[0], m[1]], [x, z]) > m[2])
        })
        .collect();
    found.sort_unstable();
    found.dedup_by_key(|f| (f.0, f.1));
    let mut holes = 0;
    while let Some(&(i, j, system)) = found.first() {
        let at = |f: &(i32, i32, u16)| [f.0 as f32 * HOLE_STEP_M, f.1 as f32 * HOLE_STEP_M];
        let c = at(&(i, j, system));
        let (own, rest): (Vec<_>, Vec<_>) =
            found.iter().partition(|f| dist2(at(f), c) < HOLE_REACH_M);
        found = rest;
        let n = own.len() as f32;
        let sum = own
            .iter()
            .map(at)
            .fold([0.0f32; 2], |a, b| [a[0] + b[0], a[1] + b[1]]);
        let m = sum.map(|v| v / n);
        let r = own.iter().map(|f| dist2(at(f), m)).fold(0.0, f32::max) + 1.0;
        let y = ground.sample_world(m[0], m[1]);
        let sys = &mut caves.systems[system as usize];
        let near = |p: &[f32; 3]| dist2([p[0], p[2]], m) + (p[1] - y).abs();
        let Some(node) = (0..sys.nodes.len())
            .min_by(|a, b| near(&sys.nodes[*a].pos).total_cmp(&near(&sys.nodes[*b].pos)))
        else {
            continue;
        };
        sys.nodes[node].mouth_path_m = sys.nodes[node].mouth_path_m.min(near(&sys.nodes[node].pos));
        sys.mouths.push(Mouth {
            pos: [m[0], y, m[1]],
            kind: MouthKind::Sinkhole,
            radius_m: r.min(8.0),
            node,
            facing: [0.0, 0.0],
            exempt_radius_m: r + 7.0,
            front: Default::default(),
        });
        holes += 1;
    }
    holes
}

/// True if a place is at least `m` metres from the mouths of a system.
fn far_from(s: &CaveSystem, q: &Place, m: f32) -> bool {
    s.mouths
        .iter()
        .all(|o| dist2([o.pos[0], o.pos[2]], [q.x, q.z]) >= m)
}

/// How long the throat of a mouth is: often none at all.
fn throat(rng: &mut Rng) -> f32 {
    match rng.pick(&[0.45, 0.3, 0.2, 0.05]) {
        0 => 0.0,
        1 => rng.range(5.0, 15.0),
        2 => rng.range(20.0, 45.0),
        _ => rng.range(45.0, 75.0),
    }
}

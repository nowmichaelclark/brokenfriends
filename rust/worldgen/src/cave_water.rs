//! Water inside the caves (cave water pass, 2026-12-20, Mikey: "various
//! water things in caves themselves", "procedurally generated using
//! advance math rather than making cookie cutter models", "a lot of
//! variety in the different worlds").
//!
//! The water fills the cave field. Nothing is a model:
//! - **Pools and lakes.** A priority flood (the method of Barnes, Lehman
//!   and Mulla 2014) runs over the cave floor on a grid of 1 m cells from
//!   a low place: the lowest floor of a chamber, a pit lobe, a pothole or
//!   the foot of a fall. It finds the spill height of the hollow. The
//!   water fills a seeded part of it. A second pass reads the floor again
//!   just above the level, so water goes under bridges and arches.
//! - **Streams and flooded passages.** A stream runs down the floor of a
//!   tunnel. Its level comes from the floor profile, from the low end up:
//!   each level is the floor plus the stream depth, but never lower than
//!   the level downstream. So a dip in the tunnel floor fills to its lower
//!   lip: a flooded passage. The width of a stream is where the round
//!   tunnel floor is below the level.
//! - **Falls.** A fall drops from a ledge or a high side tunnel (the
//!   water hooks of the caves), or down a sinkhole from the ground. A
//!   plunge pool can form at its foot.
//!
//! Each zone gets a seeded mood (dry, damp, wet or flooded), and each
//! system can move one step from it, so worlds and systems differ. Each
//! system has a look (clear, turquoise, milky, rust, silty, mud, sulphur,
//! glowing green or glowing blue); some pools take their own.
//!
//! The bear stays safe: no water within `landing_clear_m` of a drop or
//! sinkhole landing, no water near a hillside mouth, and a deep pool
//! always has a low bank to climb out on.
//!
//! The same caves always give the same water. The code uses no `sin`,
//! `cos`, `exp` or `powf` from the standard library.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::cave_light::Lamps;
use crate::cave_shore::{self, Surface};
use crate::caves::forms::{Gours, PoolPlan, Trench, DIP, RIVER_LAKE};
use crate::caves::{Caves, EdgeKind, HookKind, MouthKind, VoidKind};
use crate::heightmap::HeightMap;
use crate::noise::hash01;
use rayon::prelude::*;

/// The settings of the cave water.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveWaterParams {
    /// The weights of the zone mood: dry, damp, wet, flooded.
    pub mood_weights: [f32; 4],
    /// The chance (0 to 1) that a system has a mood one step away from
    /// the zone mood.
    pub mood_shift_chance: f32,
    /// The side of one water cell in metres.
    pub cell_m: f32,
    /// The first flood reads the floor from this height above the low
    /// place. It limits the depth of a pool.
    pub probe_m: f32,
    /// A pool has at least this depth.
    pub pool_depth_min_m: f32,
    /// The largest pool in a zone that is not flooded, in m².
    pub pool_area_max_m2: f32,
    /// The largest pool in a flooded system, in m².
    pub flooded_area_max_m2: f32,
    /// A pool flood stops this far from its start.
    pub pool_reach_m: f32,
    /// The smallest and the largest depth of a stream.
    pub stream_depth_m: (f32, f32),
    /// The air between the water and the tunnel roof is at least this.
    pub headroom_m: f32,
    /// The shortest stream.
    pub stream_min_m: f32,
    /// No water within this distance of the landing under a drop hole
    /// or a sinkhole (plus the shaft radius).
    pub landing_clear_m: f32,
    /// No pool within this distance of a hillside mouth.
    pub mouth_clear_m: f32,
    /// A bank this high above the water or lower is easy to climb out
    /// on (the bear's `bank_max_m` is 0.30).
    pub bank_max_m: f32,
    /// The smallest and the largest width of a fall.
    pub fall_width_m: (f32, f32),
    /// The highest fall in a cave.
    pub fall_height_max_m: f32,
}

impl Default for CaveWaterParams {
    fn default() -> Self {
        Self {
            mood_weights: [0.2, 0.3, 0.3, 0.2],
            mood_shift_chance: 0.35,
            cell_m: 1.0,
            probe_m: 6.0,
            pool_depth_min_m: 0.25,
            pool_area_max_m2: 9000.0,
            flooded_area_max_m2: 40000.0,
            pool_reach_m: 220.0,
            stream_depth_m: (0.18, 0.5),
            headroom_m: 1.5,
            stream_min_m: 14.0,
            landing_clear_m: 8.0,
            mouth_clear_m: 14.0,
            bank_max_m: 0.28,
            fall_width_m: (1.2, 9.0),
            fall_height_max_m: 140.0,
        }
    }
}

/// How much water a zone or a system has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mood {
    Dry,
    Damp,
    Wet,
    Flooded,
}

const MOODS: [Mood; 4] = [Mood::Dry, Mood::Damp, Mood::Wet, Mood::Flooded];

impl Mood {
    pub fn name(self) -> &'static str {
        match self {
            Mood::Dry => "dry",
            Mood::Damp => "damp",
            Mood::Wet => "wet",
            Mood::Flooded => "flooded",
        }
    }

    /// The chances of each kind of water in a system of this mood:
    /// chamber pool, pit pool, pothole pool, stream, fall, sink fall.
    fn chances(self) -> Chances {
        let c = |pool, pit, pothole, stream, fall, sink, fill: (f32, f32)| Chances {
            pool,
            pit,
            pothole,
            stream,
            fall,
            sink,
            fill,
        };
        match self {
            Mood::Dry => c(0.15, 0.25, 0.3, 0.06, 0.06, 0.15, (0.3, 0.6)),
            Mood::Damp => c(0.4, 0.5, 0.45, 0.22, 0.25, 0.35, (0.35, 0.8)),
            Mood::Wet => c(0.65, 0.75, 0.6, 0.45, 0.5, 0.6, (0.45, 0.95)),
            Mood::Flooded => c(0.9, 0.95, 0.8, 0.7, 0.7, 0.8, (0.7, 1.0)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Chances {
    pool: f32,
    pit: f32,
    pothole: f32,
    stream: f32,
    fall: f32,
    sink: f32,
    /// The range of the part of a hollow that a pool fills.
    fill: (f32, f32),
}

/// The look of cave water. There is no sun in a cave, so there is no
/// algae; minerals and life give the colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaveLook {
    /// Clear and dark: the floor shows through deep water.
    Clear,
    /// Limestone water: clear blue green.
    Turquoise,
    /// Milky white blue (calcite).
    Milky,
    /// Iron: rust orange.
    Rust,
    /// Silty brown.
    Silty,
    /// Thick grey brown mud (only shallow).
    Mud,
    /// Sulphur: pale yellow green.
    Sulphur,
    /// Glowing green (bioluminescent).
    GlowGreen,
    /// Glowing blue (bioluminescent).
    GlowBlue,
    /// Strong brine, pink from the small things in it. This look and the next
    /// ones come only in mineral worlds (`mineral_water.rs`).
    Brine,
    /// Blue water on copper ore.
    Copper,
    /// Thin black oil.
    Oil,
    /// Clear water with a metal in it, in its colour (`chemistry.rs`).
    Solution([u8; 3]),
}

/// The weights of the looks, in the order of `CAVE_LOOKS`.
pub type CaveLookWeights = [f32; 12];
/// The looks of a mineral world, each with its weight.
pub type CaveTable = [(CaveLook, f32); 13];

pub const CAVE_LOOKS: [CaveLook; 12] = [
    CaveLook::Clear,
    CaveLook::Turquoise,
    CaveLook::Milky,
    CaveLook::Rust,
    CaveLook::Silty,
    CaveLook::Mud,
    CaveLook::Sulphur,
    CaveLook::GlowGreen,
    CaveLook::GlowBlue,
    CaveLook::Brine,
    CaveLook::Copper,
    CaveLook::Oil,
];

impl CaveLook {
    pub fn name(self) -> &'static str {
        match self {
            CaveLook::Clear => "clear",
            CaveLook::Turquoise => "turquoise",
            CaveLook::Milky => "milky",
            CaveLook::Rust => "rust",
            CaveLook::Silty => "silty",
            CaveLook::Mud => "mud",
            CaveLook::Sulphur => "sulphur",
            CaveLook::GlowGreen => "glow_green",
            CaveLook::GlowBlue => "glow_blue",
            CaveLook::Brine => "brine",
            CaveLook::Copper => "copper",
            CaveLook::Oil => "oil",
            CaveLook::Solution(_) => "solution",
        }
    }

    /// A number of its own for each look, for the checksums.
    fn number(self) -> u32 {
        match self {
            CaveLook::Solution(c) => 0x0100_0000 + u32::from_be_bytes([0, c[0], c[1], c[2]]),
            fixed => CAVE_LOOKS.iter().position(|l| *l == fixed).unwrap_or(0) as u32,
        }
    }

    pub fn glows(self) -> bool {
        matches!(self, CaveLook::GlowGreen | CaveLook::GlowBlue)
    }

    /// The deep colour (sRGB, 0 to 1).
    pub fn colour(self) -> [f32; 3] {
        match self {
            CaveLook::Clear => [0.07, 0.22, 0.26],
            CaveLook::Turquoise => [0.10, 0.48, 0.50],
            CaveLook::Milky => [0.42, 0.52, 0.55],
            CaveLook::Rust => [0.55, 0.24, 0.08],
            CaveLook::Silty => [0.36, 0.27, 0.15],
            CaveLook::Mud => [0.33, 0.28, 0.21],
            CaveLook::Sulphur => [0.58, 0.60, 0.24],
            CaveLook::GlowGreen => [0.12, 0.80, 0.55],
            CaveLook::GlowBlue => [0.18, 0.45, 1.0],
            CaveLook::Brine => [0.62, 0.26, 0.33],
            CaveLook::Copper => [0.05, 0.30, 0.56],
            CaveLook::Oil => [0.06, 0.045, 0.035],
            CaveLook::Solution(c) => c.map(|v| f32::from(v) / 255.0),
        }
    }

    /// The range of the clarity in metres.
    fn clarity(self) -> (f32, f32) {
        match self {
            CaveLook::Clear => (4.0, 9.0),
            CaveLook::Turquoise => (2.0, 5.0),
            CaveLook::Milky => (0.3, 0.8),
            CaveLook::Rust => (0.5, 1.2),
            CaveLook::Silty => (0.4, 1.0),
            CaveLook::Mud => (0.15, 0.3),
            CaveLook::Sulphur => (0.4, 1.0),
            CaveLook::GlowGreen => (1.0, 3.0),
            CaveLook::GlowBlue => (1.0, 3.0),
            CaveLook::Brine => (0.6, 1.6),
            CaveLook::Copper => (1.5, 3.5),
            CaveLook::Oil => (0.3, 0.6),
            CaveLook::Solution(_) => (1.2, 3.2),
        }
    }

    pub fn viscosity(self) -> f32 {
        match self {
            CaveLook::Mud => 0.6,
            CaveLook::Rust | CaveLook::Silty => 0.15,
            CaveLook::Milky | CaveLook::Sulphur | CaveLook::Brine | CaveLook::Oil => 0.1,
            _ => 0.0,
        }
    }

    fn density(self) -> f32 {
        match self {
            CaveLook::Mud => 1.4,
            CaveLook::Milky => 1.08,
            CaveLook::Brine => 1.18,
            _ => 1.02,
        }
    }

    /// Picks a look for a system of a mood, or from the table of a mineral
    /// world.
    fn pick(rng: &mut Rng, mood: Mood, mineral: Option<&CaveTable>) -> CaveLook {
        match mineral {
            Some(table) => table[rng.pick(&table.map(|t| t.1))].0,
            None => CAVE_LOOKS[rng.pick(&Self::weights(mood))],
        }
    }

    /// The table of a mineral world from the weights of the fixed looks. The
    /// last entry is free for one more look.
    pub fn table(more: Option<(CaveLook, f32)>, weights: &CaveLookWeights) -> CaveTable {
        let mut out = [more.unwrap_or((CaveLook::Clear, 0.0)); 13];
        for (t, (look, w)) in out.iter_mut().zip(CAVE_LOOKS.iter().zip(weights)) {
            *t = (*look, *w);
        }
        out
    }

    /// The weights of the looks for a system of each mood.
    fn weights(mood: Mood) -> CaveLookWeights {
        let mut out = [0.0; 12];
        //        clear turq milky rust silty mud  sulph glowG glowB
        out[..9].copy_from_slice(&match mood {
            Mood::Dry => [1.0, 0.6, 0.5, 0.8, 1.0, 0.8, 0.4, 0.3, 0.2],
            Mood::Damp => [1.0, 1.0, 0.6, 0.6, 0.7, 0.4, 0.4, 0.5, 0.4],
            Mood::Wet => [1.0, 1.2, 0.6, 0.5, 0.5, 0.2, 0.4, 0.7, 0.6],
            Mood::Flooded => [0.8, 1.2, 0.5, 0.3, 0.3, 0.1, 0.3, 1.1, 1.0],
        });
        out
    }
}

/// The kind of a body of cave water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaveWaterKind {
    /// Still water in a hollow of the floor.
    Pool,
    /// Water that runs down a tunnel (with its flooded dips).
    Stream,
}

impl CaveWaterKind {
    pub fn name(self) -> &'static str {
        match self {
            CaveWaterKind::Pool => "cave_pool",
            CaveWaterKind::Stream => "cave_stream",
        }
    }
}

/// One cell of a body. A dry cell is in the ring around the water: the
/// mesh reaches over it, and the shader fades the water there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterCell {
    pub wet: bool,
    /// The water level (a ring cell has the level of a wet neighbour).
    pub level: f32,
    /// The floor height; `NaN` in rock (a wall).
    pub floor: f32,
    /// The flow in m/s (x, z).
    pub flow: [f32; 2],
    /// The foam, 0 to 1.
    pub foam: f32,
    /// The distance to the shore in metres (wet cells); 0 in the ring.
    pub shore_m: f32,
    /// The sky visibility just above the water.
    pub sky: f32,
}

/// A cell beside a stream whose floor is deeper than this is past an open
/// end. It is more than the 0.4 m of the picture (`cave_shore.rs`), which
/// reads a level that is a little lower there.
const STRIP_DEEP_M: f32 = 0.7;
/// The note of a river in a cave.
const RIVER: &str = "a river down a cave";

/// A cell that is only in part water (see `CaveWater::strip`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Strip {
    body: u32,
    level: f32,
    floor: f32,
    flow: [f32; 2],
}

/// One pool or stream.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveBody {
    /// The number in [`CaveWater::bodies`].
    pub number: u32,
    pub kind: CaveWaterKind,
    /// The index of the cave system.
    pub system: usize,
    pub look: CaveLook,
    /// The deep colour (sRGB).
    pub colour: [f32; 3],
    pub clarity_m: f32,
    pub viscosity: f32,
    pub density: f32,
    /// The highest level of the body.
    pub level: f32,
    pub area_m2: f32,
    pub max_depth_m: f32,
    /// The cells, by their index (x, z) on the zone grid of `cell_m`.
    /// The cell (i, j) has its middle at (i × cell_m, j × cell_m).
    pub cells: Vec<((i32, i32), WaterCell)>,
    /// A stream: the points of its line, from the high end to the low
    /// end (for the views and the tests).
    pub line: Vec<[f32; 3]>,
    /// What feeds the body or where it goes, for the report.
    pub note: String,
    /// A pool of a rimstone room: the terraces and the number of its step.
    pub gour: Option<(Arc<Gours>, i32)>,
}

/// Where a fall gets its water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallSource {
    /// Over the edge of a shelf.
    Ledge,
    /// Out of a side tunnel high on a wall.
    WallOutlet,
    /// Down a sinkhole from the ground (rain water that comes in).
    Sink,
    /// A river in a cave, over a step of its bed.
    River,
}

impl FallSource {
    pub fn name(self) -> &'static str {
        match self {
            FallSource::Ledge => "ledge",
            FallSource::WallOutlet => "wall_outlet",
            FallSource::Sink => "sink",
            FallSource::River => "river",
        }
    }
}

/// A fall in a cave.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveFall {
    pub source: FallSource,
    pub system: usize,
    /// Where the water leaves the rock.
    pub top: [f32; 3],
    /// Where it lands.
    pub bottom: [f32; 3],
    /// The direction over the edge (x, z); (0, 0) for a sink.
    pub dir: [f32; 2],
    pub width_m: f32,
    pub look: CaveLook,
    pub colour: [f32; 3],
    /// The sky visibility at the top and at the bottom.
    pub sky: [f32; 2],
    /// The pool at its foot, if one formed.
    pub pool: Option<u32>,
}

impl CaveFall {
    pub fn height_m(&self) -> f32 {
        self.top[1] - self.bottom[1]
    }

    /// How far out from the edge the sheet lands (without its bow), and how much
    /// it bows out, in metres.
    fn reach_m(&self) -> (f32, f32) {
        let h = self.height_m().max(0.5);
        let half = (self.width_m * 0.5).max(0.3);
        let horiz = (self.bottom[0] - self.top[0]).hypot(self.bottom[2] - self.top[2]);
        let throw = 1.2 * (2.0 * h / 9.8).sqrt();
        // A river falls between two walls: the sheet stays as wide as its bed.
        let river = self.source == FallSource::River;
        (
            horiz.clamp(0.3, throw.max(0.3)),
            (half * if river { 0.12 } else { 0.45 }).clamp(0.2, 2.0),
        )
    }

    /// The same fall, with its foot on the floor where the sheet lands. That is
    /// not always the place that the caves name, and the floor is not level: a
    /// foot too high hung in the air, with the end of the sheet under it.
    fn on_the_floor(&self, floor: impl Fn([f32; 3]) -> Option<f32>) -> Self {
        let mut f = self.clone();
        if f.pool.is_some() || matches!(f.source, FallSource::Sink | FallSource::River) {
            return f;
        }
        let (reach, bow) = f.reach_m();
        let out = 0.2 + reach + bow;
        let at = [
            f.top[0] + f.dir[0] * out,
            f.bottom[1],
            f.top[2] + f.dir[1] * out,
        ];
        if let Some(y) = floor(at) {
            f.bottom[1] = y.min(f.top[1] - 0.5);
        }
        f
    }
}

/// The water of one place: the body, the level, the depth and the flow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaveWaterHere<'a> {
    pub body: &'a CaveBody,
    pub level: f32,
    /// The level minus the floor.
    pub depth: f32,
    pub flow: [f32; 2],
}

/// All water in the caves of one zone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaveWater {
    pub cell_m: f32,
    /// The mood of the zone.
    pub mood: Option<Mood>,
    /// The mood of each system.
    pub system_moods: Vec<Mood>,
    pub bodies: Vec<CaveBody>,
    pub falls: Vec<CaveFall>,
    /// The light of the glowing water (and of the crystals) on the rock.
    pub lamps: Lamps,
    /// The glowing fungus (`groves.rs`). It keeps away from the water.
    pub groves: Vec<crate::groves::Grove>,
    /// How often each step made water or gave up (for the report).
    pub stats: BTreeMap<&'static str, u32>,
    /// The wet cells: (cell) -> (body, index in its `cells`).
    index: HashMap<(i32, i32), Vec<(u32, u32)>>,
    /// The water beside the wet cells, up to the rock: the middle of such a
    /// cell is in the rock or on the bank, but a part of it is open water.
    /// (The body, its level, the floor, the flow.)
    strip: HashMap<(i32, i32), Vec<Strip>>,
}

/// A seeded number from 0 to 1.
struct Rng {
    seed: u32,
    stream: i32,
    n: i32,
}

impl Rng {
    fn new(seed: u32, stream: i32) -> Self {
        Self { seed, stream, n: 0 }
    }
    /// Its own numbers for one thing, from a number that belongs to the
    /// thing. So the water in the other places stays when this one goes.
    fn fork(&self, tag: u32) -> Self {
        Self::new(
            crate::noise::hash2(tag as i32, self.stream, self.seed),
            tag as i32,
        )
    }
    /// The same for a place (in cells of 8 m).
    fn at(&self, p: [f32; 3]) -> Self {
        let cell = |v: f32| (v / 8.0).round() as i32;
        self.fork(crate::noise::hash2(cell(p[0]), cell(p[2]), 0x00CA_7E57))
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
    fn pick(&mut self, weights: &[f32]) -> usize {
        let total: f32 = weights.iter().map(|w| w.max(0.0)).sum();
        let mut u = self.f() * total;
        for (i, w) in weights.iter().enumerate() {
            let w = w.max(0.0);
            if u < w {
                return i;
            }
            u -= w;
        }
        weights.iter().rposition(|w| *w > 0.0).unwrap_or(0)
    }
}

/// An item of the flood queue: the lowest floor comes first.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Low {
    h: f32,
    cell: (i32, i32),
}

impl Eq for Low {}

impl Ord for Low {
    fn cmp(&self, other: &Self) -> Ordering {
        // BinaryHeap is a max-heap: reverse it. Ties go by the cell.
        other
            .h
            .total_cmp(&self.h)
            .then_with(|| other.cell.cmp(&self.cell))
    }
}

impl PartialOrd for Low {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A disc where no water may be (a landing or a mouth).
#[derive(Clone, Copy, Debug)]
struct Keep {
    x: f32,
    z: f32,
    r: f32,
    /// The disc counts only for water between these heights.
    top: f32,
    bottom: f32,
    mouth: bool,
}

/// A place where a pool can start.
#[derive(Clone, Copy, Debug)]
struct Start {
    at: [f32; 3],
    /// The first flood reads the floor from this far above `at`.
    probe_m: f32,
    note: &'static str,
    fall: Option<usize>,
}

/// The wet cells of a pool and the floor of each.
type Wet = HashMap<(i32, i32), f32>;

/// A stream follows a tunnel floor no steeper than this (rise per metre).
const MAX_STREAM_SLOPE: f32 = 0.3;

/// The floor of a lake is at most this far below its water.
const LAKE_DEPTH_M: f32 = 10.5;
/// Water at least this deep takes a fall from a hole in the roof, in metres.
const SOFT_LANDING_M: f32 = 1.8;
/// How often a planned lake tries again with less water.
const LAKE_TRIES: usize = 16;

/// The first flood crosses a lip this much lower than its rim.
const SPILL_TOLERANCE_M: f32 = 0.25;

/// A room of the kinds of a planet (`caves/kinds`) holds a pool only if its
/// half width is this large, and less often than a chamber of the halls.
const OWN_POOL_MIN_M: f32 = 4.5;
const OWN_POOL_PART: f32 = 0.5;
const N4: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const N8: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// The rings of the foam under a fall on a dry floor, and how far the foam
/// lies above the rock.
const SPLASH_RINGS: u32 = 7;
const SPLASH_LIFT_M: f32 = 0.35;
/// The foam is gone where the floor is this far above or below the foot.
const SPLASH_SLOPE_M: f32 = 1.5;

/// The water in a way through the rock that is a part of a lake at both ends
/// (`Zone::swims`). The note of its plan says which look is nearest to the look
/// of the lake.
const UNDER_ROCK: [(&str, CaveLook); 9] = [
    ("a way under the rock (clear)", CaveLook::Clear),
    ("a way under the rock (turquoise)", CaveLook::Turquoise),
    ("a way under the rock (milky)", CaveLook::Milky),
    ("a way under the rock (rust)", CaveLook::Rust),
    ("a way under the rock (silty)", CaveLook::Silty),
    ("a way under the rock (mud)", CaveLook::Mud),
    ("a way under the rock (sulphur)", CaveLook::Sulphur),
    ("a way under the rock (brine)", CaveLook::Brine),
    ("a way under the rock (copper)", CaveLook::Copper),
];

/// The note for the water under the rock of a lake with this colour.
pub fn under_rock_note(lake: [f32; 3]) -> &'static str {
    let off = |look: CaveLook| -> f32 {
        let c = look.colour();
        (0..3).map(|k| (c[k] - lake[k]).powi(2)).sum()
    };
    let near = UNDER_ROCK
        .iter()
        .min_by(|a, b| off(a.1).total_cmp(&off(b.1)));
    near.map_or(UNDER_ROCK[0].0, |n| n.0)
}

/// The one look of the water of a cave that a river made. `None` for the others.
fn river_look(
    seed: u32,
    sys: &crate::caves::CaveSystem,
    mood: Mood,
    mineral: Option<&CaveTable>,
) -> Option<CaveLook> {
    let of_river = |p: &PoolPlan| p.note == RIVER_LAKE || p.note == DIP;
    if !sys.extra.pools.iter().any(of_river) {
        return None;
    }
    let mut r = Rng::new(seed ^ sys.key, 901);
    Some(match r.pick(&[1.0, 0.7, 0.35, 0.2, 0.25]) {
        _ if mineral.is_some() => CaveLook::pick(&mut r, mood, mineral),
        0 => CaveLook::Turquoise,
        1 => CaveLook::Clear,
        2 => CaveLook::Milky,
        3 => CaveLook::GlowBlue,
        _ => CaveLook::Silty,
    })
}

/// The look that a plan asks for, if it is the water of a way under the rock.
fn under_rock_look(note: &str) -> Option<CaveLook> {
    UNDER_ROCK.iter().find(|n| n.0 == note).map(|n| n.1)
}

/// True for the water of a way under the rock.
pub fn is_under_rock(body: &CaveBody) -> bool {
    body.note.contains("a way under the rock (")
}

/// How far down the search for the floor of a cell goes, in metres.
const FLOOR_SEARCH_M: f32 = 60.0;

/// Two waters at one cell are in the same passage if one is less than this
/// over the other, in metres.
const AIR_OVER_M: f32 = 8.0;
/// Or less than this under its floor.
const ROCK_UNDER_M: f32 = 5.0;

struct Gen<'a> {
    caves: &'a Caves,
    ground: &'a HeightMap,
    p: &'a CaveWaterParams,
    cell: f32,
    keep: Vec<Keep>,
    /// The wet cells of the bodies made so far, with the floor and the level
    /// of the water. Two caves can lie one over the other, each with its own
    /// water.
    taken: HashMap<(i32, i32), Vec<(f32, f32)>>,
    /// A cache of the floor reads: (cell, probe height in cm) -> floor.
    floors: HashMap<(i32, i32, i32), Option<f32>>,
    stats: BTreeMap<&'static str, u32>,
    /// The water of the lakes outside in the caves (`under_rock`), found first.
    under: HashMap<(usize, usize), (Wet, f32)>,
    /// The first level that holds, for each planned lake (by its number).
    first: HashMap<(usize, usize), Option<usize>>,
    /// The air over a floor that a lake found: the floor and how high the air
    /// is known to go.
    spans: HashMap<(i32, i32), Vec<(f32, f32)>>,
}

impl Gen<'_> {
    fn note(&mut self, what: &'static str) {
        *self.stats.entry(what).or_insert(0) += 1;
    }

    /// Walks down the floor to the lowest cell near `start` (a local
    /// lowest point of the 8 neighbours). Gives the cell and its floor.
    fn descend(&mut self, start: (i32, i32), probe_y: f32) -> Option<((i32, i32), f32)> {
        let mut c = start;
        let mut f = self.floor(c, probe_y)?;
        for _ in 0..400 {
            let mut best = (c, f);
            for (dx, dz) in N8 {
                let n = (c.0 + dx, c.1 + dz);
                if let Some(fn_) = self.floor(n, probe_y) {
                    if fn_ < best.1 - 0.005 {
                        best = (n, fn_);
                    }
                }
            }
            if best.0 == c {
                return Some((c, f));
            }
            (c, f) = best;
        }
        Some((c, f))
    }

    /// The path of water that runs down the floor from `from` (steepest
    /// descent on the cells), up to `max_m`. Gives the floor points and
    /// true if it ends in a hollow (a lowest cell).
    fn runoff(&mut self, from: [f32; 3], max_m: f32) -> (Vec<[f32; 3]>, bool) {
        let mut c = self.cell_of(from[0], from[2]);
        let probe = from[1] + 2.5;
        let mut path = Vec::new();
        let Some(mut f) = self.floor(c, probe) else {
            return (path, false);
        };
        let mut seen: HashMap<(i32, i32), ()> = HashMap::new();
        let steps = (max_m / self.cell) as usize;
        for _ in 0..steps {
            let (x, z) = self.world(c);
            path.push([x, f, z]);
            seen.insert(c, ());
            // The probe follows the floor down, so a lower floor is read.
            let probe = f + 2.5;
            let mut best: Option<((i32, i32), f32)> = None;
            for (dx, dz) in N8 {
                let n = (c.0 + dx, c.1 + dz);
                if seen.contains_key(&n) {
                    continue;
                }
                if let Some(fn_) = self.floor(n, probe) {
                    // Diagonal steps are longer.
                    let run = if dx != 0 && dz != 0 { 1.414 } else { 1.0 };
                    let drop = (f - fn_) / run;
                    if drop > 0.002 && best.is_none_or(|b| drop > (f - b.1) / 1.2) {
                        best = Some((n, fn_));
                    }
                }
            }
            match best {
                Some((n, fn_)) => {
                    if (f - fn_) > 2.5 {
                        // A drop: the runoff stops at a step.
                        return (path, false);
                    }
                    c = n;
                    f = fn_;
                }
                None => return (path, true),
            }
        }
        (path, false)
    }

    fn world(&self, c: (i32, i32)) -> (f32, f32) {
        (c.0 as f32 * self.cell, c.1 as f32 * self.cell)
    }

    fn cell_of(&self, x: f32, z: f32) -> (i32, i32) {
        (
            (x / self.cell).round() as i32,
            (z / self.cell).round() as i32,
        )
    }

    /// The cave floor of a cell, read down from `from_y`. `None` if that
    /// point is in rock or not in a cave.
    fn floor(&mut self, c: (i32, i32), from_y: f32) -> Option<f32> {
        let key = (c.0, c.1, (from_y * 100.0).round() as i32);
        if let Some(f) = self.floors.get(&key) {
            return *f;
        }
        let (x, z) = self.world(c);
        let g = self.ground.sample_world(x, z);
        let f = if from_y >= g - 0.5 || self.caves.cave_value([x, from_y, z]) >= 0.0 {
            None
        } else {
            self.caves
                .floor_below(self.ground, [x, from_y, z], FLOOR_SEARCH_M)
                .filter(|f| *f < g - 1.0)
        };
        self.floors.insert(key, f);
        f
    }

    /// As `floor`, for a lake: the same basin is tried at many levels, and the
    /// floor under a point in air is also the floor under all air between.
    fn lake_floor(&mut self, c: (i32, i32), from_y: f32) -> Option<f32> {
        let spans = self.spans.get(&c).into_iter().flatten();
        if let Some((f, _)) = spans.clone().find(|s| s.0 < from_y && from_y <= s.1) {
            return Some(*f);
        }
        let f = self.floor(c, from_y)?;
        self.spans.entry(c).or_default().push((f, from_y));
        Some(f)
    }

    /// The cave floor of a cell where the ground is only a little over the
    /// lake outside: the last cells before the shore of that lake.
    fn floor_at_shore(&self, c: (i32, i32), level: f32) -> Option<f32> {
        let (x, z) = self.world(c);
        let g = self.ground.sample_world(x, z);
        let p = [x, level - 0.02, z];
        (g > level && g < level + 1.6 && self.caves.cave_value(p) < 0.0)
            .then(|| self.caves.floor_below(self.ground, p, FLOOR_SEARCH_M))?
    }

    /// `true` if the cell is in the air of a cave, but `floor` found no floor
    /// there: a shaft that is deeper than its search. Water drains into it.
    fn no_bottom(&self, c: (i32, i32), from_y: f32) -> bool {
        let (x, z) = self.world(c);
        let p = [x, from_y, z];
        from_y < self.ground.sample_world(x, z) - 0.5
            && self.caves.cave_value(p) < 0.0
            && self
                .caves
                .floor_below(self.ground, p, FLOOR_SEARCH_M)
                .is_none()
    }

    fn take(&mut self, c: (i32, i32), floor: f32, level: f32) {
        self.taken.entry(c).or_default().push((floor, level));
    }

    /// `true` if there is other water at this cell, in the same passage.
    fn is_taken(&self, c: (i32, i32), floor: f32, level: f32) -> bool {
        // The water with its air over it, and the rock under it.
        let near = |(f, l): (f32, f32), y: f32| {
            let f = if f.is_finite() { f } else { l - 1.0 };
            y > f - ROCK_UNDER_M && y < l + AIR_OVER_M
        };
        self.taken.get(&c).is_some_and(|all| {
            all.iter()
                .any(|&o| near(o, level) || near((floor, level), o.1))
        })
    }

    /// True if the floor at `at` ends beside a drop within `r`.
    fn at_an_edge(&self, at: [f32; 3], r: f32) -> bool {
        if self.caves.grain.is_none() {
            return false;
        }
        let air = |q: [f32; 3]| self.caves.cave_value(q) < -0.3;
        (0..16).any(|k| {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let far = if k < 8 { r + 0.5 } else { 0.5 * r };
            let (x, z) = (at[0] + far * a.cos(), at[2] + far * a.sin());
            [0.4, -0.6, -1.4, -2.2]
                .iter()
                .all(|up| air([x, at[1] + up, z]))
        })
    }

    fn kept_out(&self, x: f32, z: f32, y: f32) -> bool {
        self.keep.iter().any(|k| {
            let (dx, dz) = (x - k.x, z - k.z);
            y < k.top && y > k.bottom && dx * dx + dz * dz < k.r * k.r
        })
    }

    /// The same for the mouths alone.
    fn at_mouth(&self, x: f32, z: f32, y: f32) -> bool {
        self.keep.iter().filter(|k| k.mouth).any(|k| {
            let (dx, dz) = (x - k.x, z - k.z);
            y < k.top && y > k.bottom && dx * dx + dz * dz < k.r * k.r
        })
    }

    /// The first flood: from `start`, finds the spill height of the
    /// hollow. Gives the floor at the start and the spill height.
    fn spill(
        &mut self,
        start: (i32, i32),
        probe_y: f32,
        area_max: f32,
    ) -> Option<((i32, i32), f32, f32)> {
        let (start, f0) = self.descend(start, probe_y)?;
        let reach2 = (self.p.pool_reach_m / self.cell).powi(2);
        let max_cells = (area_max / (self.cell * self.cell)) as usize;
        let mut heap = BinaryHeap::new();
        let mut seen: HashMap<(i32, i32), ()> = HashMap::new();
        heap.push(Low { h: f0, cell: start });
        seen.insert(start, ());
        let mut rim = f32::NEG_INFINITY;
        let mut popped = 0usize;
        while let Some(Low { h, cell }) = heap.pop() {
            if h < rim - SPILL_TOLERANCE_M {
                // Downhill past the rim: the hollow spills at `rim`. A
                // small lip (rough rock) is crossed: the water fills both
                // sides of it.
                return Some((start, f0, rim));
            }
            rim = rim.max(h);
            popped += 1;
            if popped > max_cells {
                return Some((start, f0, rim.min(heap.peek().map_or(rim, |l| l.h))));
            }
            for (dx, dz) in N4 {
                let n = (cell.0 + dx, cell.1 + dz);
                if seen.contains_key(&n) {
                    continue;
                }
                seen.insert(n, ());
                let (ddx, ddz) = ((n.0 - start.0) as f32, (n.1 - start.1) as f32);
                if ddx * ddx + ddz * ddz > reach2 {
                    // The edge of the search drains the hollow.
                    return Some((start, f0, rim));
                }
                if let Some(f) = self.floor(n, probe_y) {
                    heap.push(Low { h: f, cell: n });
                }
            }
        }
        // Rock all around: the hollow is full at its rim.
        Some((start, f0, rim))
    }

    /// The second pass: the wet cells at `level`, read just above the
    /// water, connected to `start`. Gives `None` if the water leaks (more
    /// than `max_cells`).
    /// `deep_m`: a floor this far below the floor at the start is a way out.
    /// `under`: the water goes on below a low roof and under a ledge, up to the
    /// rock.
    fn fill(
        &mut self,
        start: (i32, i32),
        level: f32,
        deep_m: f32,
        max_cells: usize,
        under: bool,
    ) -> Option<HashMap<(i32, i32), f32>> {
        let probe = level + 0.8;
        let mut wet: HashMap<(i32, i32), f32> = HashMap::new();
        let mut queue = VecDeque::new();
        let f = self.floor(start, probe)?;
        let floor_min = f - deep_m;
        if f >= level {
            return None;
        }
        wet.insert(start, f);
        queue.push_back(start);
        while let Some(c) = queue.pop_front() {
            for (dx, dz) in N4 {
                let n = (c.0 + dx, c.1 + dz);
                if wet.contains_key(&n) {
                    continue;
                }
                let mut floor = if under {
                    self.lake_floor(n, probe)
                } else {
                    self.floor(n, probe)
                };
                if under && floor.is_none_or(|f| f >= level - 0.01) {
                    floor = self.lake_floor(n, level + 0.05).or(floor);
                }
                if floor.is_none() && self.no_bottom(n, probe) {
                    return None;
                }
                // A thin ledge at the shore can hide a shaft: the water runs out
                // under the ledge.
                if !under && self.caves.grain.is_some() && floor.is_some_and(|f| f >= level) {
                    let low = self.floor(n, level + 0.05);
                    if low.is_some_and(|f| f < floor_min) {
                        return None;
                    }
                }
                if let Some(f) = floor {
                    if f < floor_min {
                        // A hole down to a lower passage: the water drains.
                        return None;
                    }
                    if f < level - 0.01 {
                        wet.insert(n, f);
                        if wet.len() > max_cells {
                            return None;
                        }
                        queue.push_back(n);
                    }
                }
            }
        }
        Some(wet)
    }

    /// Counts the ring cells of `wet` that are a low bank (a floor at
    /// most `bank_max_m` above the water).
    fn low_banks(&mut self, wet: &HashMap<(i32, i32), f32>, level: f32) -> usize {
        let mut n = 0;
        let mut seen: HashMap<(i32, i32), ()> = HashMap::new();
        let mut keys: Vec<(i32, i32)> = wet.keys().copied().collect();
        keys.sort_unstable();
        for c in keys {
            for (dx, dz) in N4 {
                let r = (c.0 + dx, c.1 + dz);
                if wet.contains_key(&r) || seen.contains_key(&r) {
                    continue;
                }
                seen.insert(r, ());
                if let Some(f) = self.floor(r, level + 0.8) {
                    if f - level <= self.p.bank_max_m {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// The part of a lake that goes on in a way through the rock: all cells
    /// from the middle of the way out to its open ends, with no banks.
    fn under_rock(&mut self, start: (i32, i32), level: f32) -> Option<(Wet, f32)> {
        let mut wet = Wet::new();
        let mut queue = VecDeque::from([start]);
        while let Some(c) = queue.pop_front() {
            if wet.contains_key(&c) || wet.len() > 9000 {
                continue;
            }
            let found = self.floor(c, level + 0.6).filter(|f| *f < level - 0.02);
            // Under a low roof or a ledge the water goes on to the rock.
            let found = found.or_else(|| self.floor(c, level + 0.05));
            let found = found.or_else(|| self.floor_at_shore(c, level));
            let Some(f) = found.filter(|f| *f < level - 0.02) else {
                continue;
            };
            if self.is_taken(c, f, level) {
                continue;
            }
            wet.insert(c, f);
            queue.extend(N4.map(|(dx, dz)| (c.0 + dx, c.1 + dz)));
        }
        if wet.len() < 12 {
            self.note("under rock: no water");
            return None;
        }
        Some((wet, level))
    }

    /// The wet cells of a lake with this level, if the basin holds it. `most`: the
    /// most cells that it can have.
    fn lake(&mut self, start: (i32, i32), level: f32, most: usize) -> Option<Wet> {
        let f = self.floor(start, level + 0.8)?;
        let deep = (f - level + LAKE_DEPTH_M).max(3.0);
        self.fill(start, level, deep, most, true)
    }

    /// The first of the levels `at(0)`, `at(1)`…, each lower than the last, where
    /// a lake holds. A fill that leaks is slow, and a lower lake leaks less: so
    /// it halves the levels, and does not try them one by one.
    fn first_that_holds(&mut self, plan: &PoolPlan) -> Option<usize> {
        let start = self.cell_of(plan.at[0], plan.at[2]);
        let at = |k: usize| plan.level_at(k);
        if self.lake(start, at(0), plan.most_cells()).is_some() {
            return Some(0);
        }
        if plan.note == DIP {
            // Much lower than planned there is nothing to swim in.
            return (1..3).find(|k| self.lake(start, at(*k), plan.most_cells()).is_some());
        }
        let mut good = (0..LAKE_TRIES).rev().find(|&k| {
            self.floor(start, at(k) + 0.8)
                .is_some_and(|f| f < at(k) - 0.5)
        })?;
        self.lake(start, at(good), plan.most_cells())?;
        let mut leaks = 0;
        while good - leaks > 1 {
            let mid = (good + leaks) / 2;
            if self.lake(start, at(mid), plan.most_cells()).is_some() {
                good = mid;
            } else {
                leaks = mid;
            }
        }
        Some(good)
    }

    /// The water that a special room asks for: the wet cells and the level.
    /// `id`: the numbers of the cave system and of the plan in it.
    fn planned(&mut self, id: (usize, usize), plan: &PoolPlan) -> Option<(Wet, f32)> {
        if let Some((g, i)) = &plan.gour {
            let r = (g.far_m() / self.cell).ceil() as i32;
            let c = self.cell_of(g.at[0], g.at[2]);
            let mut wet = Wet::new();
            for dz in -r..=r {
                for dx in -r..=r {
                    let q = (c.0 + dx, c.1 + dz);
                    let (x, z) = self.world(q);
                    if g.shore(*i, x, z) < 0.1 {
                        continue;
                    }
                    if let Some(f) = self.floor(q, plan.level + 0.6) {
                        if f < plan.level - 0.02 && f > plan.level - 2.0 * g.step_m {
                            wet.insert(q, f);
                        }
                    }
                }
            }
            return (wet.len() >= 4).then_some((wet, plan.level));
        }
        let start = self.cell_of(plan.at[0], plan.at[2]);
        if under_rock_look(plan.note).is_some() || self.under.contains_key(&id) {
            return self.under.remove(&id);
        }
        // A basin whose rim is lower than planned gets less water.
        let Some(first) = self.first.get(&id).copied().flatten() else {
            self.note("lake: leaks");
            return None;
        };
        let tries = match () {
            _ if plan.note == DIP => 3,
            _ if self.caves.grain.is_some() => LAKE_TRIES.min(first + 5),
            _ => LAKE_TRIES,
        };
        for k in first..tries {
            let level = plan.level_at(k);
            let Some(mut wet) = self.lake(start, level, plan.most_cells()) else {
                self.note("lake: leaks");
                continue;
            };
            if self.open_ends(&wet, level) {
                self.note("lake: goes on under a ledge");
                continue;
            }
            // Another water keeps its cells. This one does not end in the open
            // beside it.
            let all = wet.len();
            wet.retain(|c, f| !self.is_taken(*c, *f, level));
            if wet.len() < all && self.open_ends(&wet, level) {
                self.note("lake: another water in it");
                continue;
            }
            let kept = wet
                .iter()
                .filter(|&(&c, &f)| {
                    let (x, z) = self.world(c);
                    // A lake under a hole in the roof: deep water is a soft
                    // landing.
                    let deep = level - f > SOFT_LANDING_M;
                    if deep {
                        self.at_mouth(x, z, level)
                    } else {
                        self.kept_out(x, z, level)
                    }
                })
                .count();
            if kept > 0 {
                self.note("lake: at a landing or a mouth");
                continue;
            }
            if wet.len() < 40 || self.low_banks(&wet, level) < 3 {
                self.note("lake: too small or no bank");
                continue;
            }
            return Some((wet, level));
        }
        None
    }

    /// True if the air at the level of the water goes on past its last cells:
    /// under a ledge the surface would end in the open.
    fn open_ends(&self, wet: &Wet, level: f32) -> bool {
        wet.keys().any(|&(x, z)| {
            [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| {
                let q = (x + d.0, z + d.1);
                let (wx, wz) = self.world(q);
                !wet.contains_key(&q) && self.caves.cave_value([wx, level, wz]) < -0.45
            })
        })
    }

    /// Makes a pool from a start, if the hollow holds one.
    fn pool(&mut self, s: &Start, mood: Mood, rng: &mut Rng) -> Option<(Wet, f32)> {
        let ch = mood.chances();
        let area_max = if mood == Mood::Flooded {
            self.p.flooded_area_max_m2
        } else {
            self.p.pool_area_max_m2 * rng.range(0.2, 1.0)
        };
        let start = self.cell_of(s.at[0], s.at[2]);
        let probe = s.at[1] + s.probe_m;
        let Some((start, f0, spill)) = self.spill(start, probe, area_max) else {
            self.note("pool: no floor at the start");
            return None;
        };
        if !spill.is_finite() || spill - f0 < self.p.pool_depth_min_m + 0.05 {
            self.note("pool: hollow too shallow");
            return None;
        }
        let part = rng.range(ch.fill.0, ch.fill.1);
        let mut level = (f0 + part * (spill - f0)).min(spill - 0.05);
        if level - f0 < self.p.pool_depth_min_m {
            level = (f0 + self.p.pool_depth_min_m).min(spill - 0.05);
        }
        let max_cells = ((area_max * 1.3) / (self.cell * self.cell)) as usize + 64;
        let Some(mut wet) = self.fill(start, level, 1.5, max_cells, false) else {
            self.note("pool: leaks in the second pass");
            return None;
        };
        let deep = wet.values().fold(0.0f32, |m, f| m.max(level - f));
        // The bear must get out: a deep pool needs low banks.
        if deep > 0.35 && self.low_banks(&wet, level) < 3 {
            let full = spill - 0.05;
            if full > level + 0.02 {
                level = full;
                let Some(w) = self.fill(start, level, 1.5, max_cells, false) else {
                    self.note("pool: leaks when full");
                    return None;
                };
                wet = w;
            }
            if self.low_banks(&wet, level) < 3 {
                self.note("pool: no low bank to climb out");
                return None;
            }
        }
        // No water at a landing, at a mouth or on other water.
        for &c in wet.keys() {
            let (x, z) = self.world(c);
            if self.kept_out(x, z, level) {
                self.note("pool: at a landing or a mouth");
                return None;
            }
            if self.is_taken(c, wet[&c], level) {
                self.note("pool: on other water");
                return None;
            }
        }
        if wet.len() < 6 {
            self.note("pool: too small");
            return None;
        }
        // (The plain worlds keep their pools.)
        if self.caves.grain.is_some() && self.open_ends(&wet, level) {
            self.note("pool: goes on under a ledge");
            return None;
        }
        Some((wet, level))
    }
}

/// Makes the floor line of a tunnel: points every `step` m with the
/// radius there.
fn resample(path: &[[f32; 3]], radii: &[f32], step: f32) -> Vec<([f32; 3], f32)> {
    let mut out = Vec::new();
    if path.len() < 2 {
        return out;
    }
    let mut carry = 0.0f32;
    for i in 0..path.len() - 1 {
        let (a, b) = (path[i], path[i + 1]);
        let (ra, rb) = (radii[i], radii[i + 1]);
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len < 1e-4 {
            continue;
        }
        let mut s = carry;
        while s < len {
            let t = s / len;
            out.push((
                [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t],
                ra + (rb - ra) * t,
            ));
            s += step;
        }
        carry = s - len;
    }
    out.push((path[path.len() - 1], radii[radii.len() - 1]));
    out
}

impl CaveWater {
    /// Makes the water of the caves of a zone.
    pub fn generate(caves: &Caves, ground: &HeightMap, params: &CaveWaterParams) -> Self {
        let cell = params.cell_m.max(0.25);
        let mut zone_rng = Rng::new(caves.seed ^ 0x0C47_E5A7, -7);
        let zone_mood = MOODS[zone_rng.pick(&params.mood_weights)];
        let system_moods: Vec<Mood> = (caves.systems.iter())
            .map(|sys| {
                let mut r = Rng::new(caves.seed ^ sys.key, 1);
                if r.chance(params.mood_shift_chance) {
                    let i = zone_mood as i32 + if r.chance(0.5) { 1 } else { -1 };
                    MOODS[i.clamp(0, 3) as usize]
                } else {
                    zone_mood
                }
            })
            .collect();

        // A landing or a mouth keeps only the water near its own height
        // away: a lake 200 m under a mouth is no danger there. The plain
        // zone keeps its old rule (no water in the whole column).
        let near = caves.params.forms != crate::caves::FormParams::default();
        let bottom = |y: f32| if near { y } else { f32::NEG_INFINITY };
        let mut keep = Vec::new();
        for b in &caves.beams {
            keep.push(Keep {
                x: b.top[0],
                z: b.top[2],
                r: b.radius_m + params.landing_clear_m,
                top: f32::INFINITY,
                bottom: bottom(b.floor_y - 8.0),
                mouth: false,
            });
        }
        for m in caves.mouths() {
            keep.push(Keep {
                x: m.pos[0],
                z: m.pos[2],
                r: m.radius_m + params.mouth_clear_m,
                top: f32::INFINITY,
                bottom: bottom(m.pos[1] - 40.0),
                // A pit is the hole in a roof.
                mouth: m.kind != MouthKind::Sinkhole,
            });
        }
        let new_gen = || Gen {
            caves,
            ground,
            p: params,
            cell,
            keep: keep.clone(),
            taken: HashMap::new(),
            floors: HashMap::new(),
            under: HashMap::new(),
            first: HashMap::new(),
            spans: HashMap::new(),
            stats: BTreeMap::new(),
        };
        let mut gen = new_gen();
        // The search for the levels of the lakes is the slow part, and no lake
        // needs to know of another one there.
        let plans: Vec<((usize, usize), &PoolPlan)> = (caves.systems.iter().enumerate())
            .flat_map(|(si, sys)| {
                let pools = sys.extra.pools.iter().enumerate();
                pools.map(move |(pi, plan)| ((si, pi), plan))
            })
            .filter(|(_, p)| p.gour.is_none() && under_rock_look(p.note).is_none())
            .collect();
        let found: Vec<_> = plans
            .par_iter()
            .map(|(id, plan)| {
                let mut g = new_gen();
                (*id, g.first_that_holds(plan), g.floors, g.spans)
            })
            .collect();
        for (id, first, floors, spans) in found {
            gen.first.insert(id, first);
            gen.floors.extend(floors);
            for (c, all) in spans {
                gen.spans.entry(c).or_default().extend(all);
            }
        }
        let mut out = CaveWater {
            cell_m: cell,
            mood: Some(zone_mood),
            system_moods: system_moods.clone(),
            ..Default::default()
        };

        let mineral = caves.params.forms.water.as_ref();
        // The lakes outside come into the caves before all other water: a
        // stream of another cave ends where it comes to one.
        for (si, sys) in caves.systems.iter().enumerate() {
            for (pi, plan) in sys.extra.pools.iter().enumerate() {
                if plan.gour.is_some() || under_rock_look(plan.note).is_none() {
                    continue;
                }
                let start = gen.cell_of(plan.at[0], plan.at[2]);
                if let Some((wet, level)) = gen.under_rock(start, plan.level) {
                    for (&c, &f) in &wet {
                        gen.take(c, f, level);
                    }
                    gen.under.insert((si, pi), (wet, level));
                }
            }
        }
        // So do the lakes of a river: its parts end in them.
        for (si, sys) in caves.systems.iter().enumerate() {
            for (pi, plan) in sys.extra.pools.iter().enumerate() {
                if plan.note != RIVER_LAKE {
                    continue;
                }
                if let Some((wet, level)) = gen.planned((si, pi), plan) {
                    for (&c, &f) in &wet {
                        gen.take(c, f, level);
                    }
                    gen.under.insert((si, pi), (wet, level));
                }
            }
        }
        for (si, sys) in caves.systems.iter().enumerate() {
            let mood = system_moods[si];
            let ch = mood.chances();
            let mut rng = Rng::new(caves.seed ^ sys.key, 100);
            let look = CaveLook::pick(&mut rng, mood, mineral);
            // All the water of a river is one water: its pools, its lakes and its
            // streams.
            let river = river_look(caves.seed, sys, mood, mineral);

            // Falls first: their feet are pool starts.
            let mut starts: Vec<Start> = Vec::new();
            let mut falls: Vec<CaveFall> = Vec::new();
            for h in caves.hooks.iter().filter(|h| h.system == si) {
                let mut rng = rng.at(h.top);
                let source = match h.kind {
                    HookKind::Ledge => FallSource::Ledge,
                    HookKind::WallOutlet => FallSource::WallOutlet,
                    HookKind::Sink => FallSource::Sink,
                    HookKind::Spring => continue,
                };
                // A drop hole is a landing: no fall into it.
                if source == FallSource::Sink {
                    let is_drop = h.mouth.is_some() && sys.drop == h.mouth;
                    if is_drop || !rng.chance(ch.sink) {
                        continue;
                    }
                } else if !rng.chance(ch.fall) {
                    continue;
                }
                let height = h.drop_m();
                if !(1.5..=params.fall_height_max_m).contains(&height) {
                    continue;
                }
                let w = match source {
                    FallSource::Sink => rng.range(0.4, 1.6).min(h.width_m * 0.3),
                    _ => rng
                        .range(params.fall_width_m.0, params.fall_width_m.1)
                        .min(h.width_m * 0.8)
                        .max(params.fall_width_m.0),
                };
                let fall_look = if rng.chance(0.75) {
                    look
                } else {
                    CaveLook::pick(&mut rng, mood, mineral)
                };
                let fall_look = if fall_look == CaveLook::Mud {
                    CaveLook::Silty
                } else {
                    fall_look
                };
                let sky = [
                    caves.sky_visibility(ground, [h.top[0], h.top[1] - 0.5, h.top[2]]),
                    caves.sky_visibility(ground, [h.bottom[0], h.bottom[1] + 0.5, h.bottom[2]]),
                ];
                falls.push(CaveFall {
                    source,
                    system: si,
                    top: h.top,
                    bottom: h.bottom,
                    dir: h.dir,
                    width_m: w,
                    look: fall_look,
                    colour: fall_look.colour(),
                    sky,
                    pool: None,
                });
            }

            // Streams down the tunnels.
            let mut streams: Vec<CaveBody> = Vec::new();
            if let Some(look) = river {
                let (s, f) = river_down(&mut gen, si, &sys.extra.beds, look, &mut rng);
                streams.extend(s);
                falls.extend(f);
            }
            // The water of a river goes on over its falls: nothing seeps from it.
            let of_river = streams.len();
            for f in &mut falls {
                if f.source == FallSource::River {
                    f.sky = [f.top, f.bottom]
                        .map(|q| caves.sky_visibility(ground, [q[0], q[1] + 0.5, q[2]]));
                }
            }
            for (ei, e) in sys.edges.iter().enumerate() {
                if e.kind != EdgeKind::Tunnel || river.is_some() {
                    continue;
                }
                // Where the caves have cut stream beds, the streams run in
                // the beds and nowhere else.
                let mut rng = rng.fork(e.noise_seed);
                let bed = sys.extra.beds.iter().find(|t| t.edge == ei);
                if bed.is_some_and(|t| t.path.is_empty()) {
                    continue;
                }
                let roll = rng.chance(ch.stream);
                if !(bed.is_some() || roll && caves.params.forms.bed_chance <= 0.0) {
                    continue;
                }
                let mut depth = rng.range(params.stream_depth_m.0, params.stream_depth_m.1)
                    * if mood == Mood::Flooded { 1.4 } else { 1.0 };
                let mut path = e.path.clone();
                let mut radii = e.radii.clone();
                if let Some(t) = bed {
                    // The line a little over the bottom of the bed, and
                    // water that leaves a bank free.
                    path = t.path.iter().map(|q| [q[0], q[1] + 1.2, q[2]]).collect();
                    radii = t.half_width_m.iter().map(|w| w + 0.7).collect();
                    depth = caves.params.forms.bed_depth_m * rng.range(0.5, 0.75);
                }
                let stream_look = if rng.chance(0.8) {
                    look
                } else {
                    CaveLook::pick(&mut rng, mood, mineral)
                };
                let stream_look = river.unwrap_or(stream_look);
                let stream_look = if stream_look == CaveLook::Mud {
                    CaveLook::Silty
                } else {
                    stream_look
                };
                if let Some(b) = make_stream(
                    &mut gen,
                    si,
                    &path,
                    &radii,
                    depth,
                    stream_look,
                    &mut rng,
                    false,
                ) {
                    gen.note("stream: made");
                    streams.push(b);
                }
            }

            // Rivulets: water runs down the floor from the foot of each
            // fall and the low end of each stream (steepest descent), into
            // the hollow where it stops, which can hold a pool.
            let mut sources: Vec<([f32; 3], CaveLook, Option<usize>)> = Vec::new();
            for (fi, f) in falls.iter().enumerate() {
                if f.source != FallSource::Sink && f.source != FallSource::River {
                    sources.push((f.bottom, f.look, Some(fi)));
                }
            }
            for b in &streams[of_river..] {
                if let Some(end) = b.line.last() {
                    sources.push((*end, b.look, None));
                }
            }
            let mut rivulets: Vec<CaveBody> = Vec::new();
            for (at, rl, fall) in sources {
                let mut rng = rng.at([at[0] + 1000.0, at[1], at[2]]);
                let (path, hollow) = gen.runoff(at, 160.0);
                let end = path.last().copied();
                if path.len() as f32 * gen.cell >= 8.0 && rng.chance(0.85) {
                    let up: Vec<[f32; 3]> = path.iter().map(|q| [q[0], q[1] + 1.5, q[2]]).collect();
                    let width = rng.range(0.6, 2.2);
                    let radii = vec![width; up.len()];
                    let depth = rng.range(0.06, 0.16);
                    if let Some(b) =
                        make_stream(&mut gen, si, &up, &radii, depth, rl, &mut rng, false)
                    {
                        gen.note("rivulet: made");
                        rivulets.push(b);
                    }
                }
                if hollow {
                    if let Some(end) = end {
                        starts.push(Start {
                            at: end,
                            probe_m: params.probe_m,
                            note: if fall.is_some() {
                                "the hollow below a fall"
                            } else {
                                "the hollow at the end of a stream"
                            },
                            fall,
                        });
                    }
                } else if let Some(fi) = fall {
                    starts.push(Start {
                        at: [
                            falls[fi].bottom[0],
                            falls[fi].bottom[1],
                            falls[fi].bottom[2],
                        ],
                        probe_m: params.probe_m,
                        note: "the foot of a fall",
                        fall: Some(fi),
                    });
                }
            }
            streams.extend(rivulets);

            // Pools in the chambers, the pits and the potholes.
            for ci in sys.chambers() {
                let node = sys.nodes[ci];
                let is_lobe = sys.lobes.contains(&ci);
                let p = if is_lobe { ch.pit } else { ch.pool };
                // A maze has a hundred small rooms: most of them are dry.
                let p = match node.own {
                    true if node.radius_m < OWN_POOL_MIN_M => 0.0,
                    true => p * OWN_POOL_PART,
                    false => p,
                };
                if !rng.at(node.pos).chance(p) {
                    continue;
                }
                if let Some(low) = lowest_floor(
                    &mut gen,
                    node.pos,
                    node.radius_m,
                    node.floor_y,
                    node.relief_m,
                ) {
                    starts.push(Start {
                        at: low,
                        probe_m: params.probe_m + if is_lobe { 8.0 } else { 0.0 },
                        note: if is_lobe {
                            "a pit"
                        } else {
                            "the low floor of a chamber"
                        },
                        fall: None,
                    });
                }
            }
            for v in sys.voids.iter().filter(|v| v.kind == VoidKind::Pothole) {
                if rng.at(v.base).chance(ch.pothole) {
                    starts.push(Start {
                        at: v.base,
                        probe_m: v.height_m + 2.0,
                        note: "a pothole",
                        fall: None,
                    });
                }
            }

            // Streams take their cells first, then the pools (a pool
            // takes the end of a stream that runs into it).
            let mut pools: Vec<(Start, Wet, f32, CaveLook)> = Vec::new();
            let mut planned: Vec<usize> = Vec::new();
            for (pi, plan) in sys.extra.pools.iter().enumerate() {
                let Some((wet, lvl)) = gen.planned((si, pi), plan) else {
                    gen.note("planned pool: does not hold");
                    continue;
                };
                // Water that builds rimstone is clear or milky blue. A lake
                // is clear enough to show how deep it is, or it glows.
                let mut r = Rng::new(caves.seed ^ sys.key, 900);
                let glow = caves.params.forms.crystal_glow;
                let pool_look = match r.pick(&[1.0, 0.8, 0.5, 0.2 + glow, 0.2 + glow]) {
                    _ if mineral.is_some() => CaveLook::pick(&mut r, mood, mineral),
                    0 => CaveLook::Turquoise,
                    1 => CaveLook::Clear,
                    2 if plan.gour.is_some() => CaveLook::Milky,
                    2 | 3 => CaveLook::GlowBlue,
                    _ => CaveLook::GlowGreen,
                };
                let pool_look = under_rock_look(plan.note).unwrap_or(pool_look);
                let pool_look = river.unwrap_or(pool_look);
                if under_rock_look(plan.note).is_none() {
                    for (&c, &f) in &wet {
                        gen.take(c, f, lvl);
                    }
                }
                let s = Start {
                    at: plan.at,
                    probe_m: params.probe_m,
                    note: plan.note,
                    fall: None,
                };
                planned.push(pi);
                pools.push((s, wet, lvl, pool_look));
            }
            for s in &starts {
                let mut rng = rng.at([s.at[0], s.at[1], s.at[2] + 1000.0]);
                let pool_look = if rng.chance(0.7) {
                    look
                } else {
                    CaveLook::pick(&mut rng, mood, mineral)
                };
                let pool_look = river.unwrap_or(pool_look);
                let Some((wet, lvl)) = gen.pool(s, mood, &mut rng) else {
                    continue;
                };
                // Mud stays shallow; a deep mud pool is silty instead.
                let deep = wet.values().fold(0.0f32, |m, f| m.max(lvl - f));
                let pool_look = if pool_look == CaveLook::Mud && deep > 0.6 {
                    CaveLook::Silty
                } else {
                    pool_look
                };
                let id = (out.bodies.len() + streams.len() + pools.len()) as u32;
                for (&c, &f) in &wet {
                    gen.take(c, f, lvl);
                }
                if let Some(fi) = s.fall {
                    falls[fi].pool = Some(id);
                }
                pools.push((*s, wet, lvl, pool_look));
            }

            for mut b in streams {
                b.cells
                    .retain(|(c, cell)| !cell.wet || !gen.is_taken(*c, cell.floor, cell.level));
                if b.cells.iter().filter(|(_, c)| c.wet).count() < 8 {
                    continue;
                }
                b.number = out.bodies.len() as u32;
                for (c, cell) in &b.cells {
                    if cell.wet {
                        gen.take(*c, cell.floor, cell.level);
                    }
                }
                out.bodies.push(b);
            }
            for (k, (s, wet, level, pool_look)) in pools.into_iter().enumerate() {
                let number = out.bodies.len() as u32;
                let mut rng = rng.at([s.at[0], s.at[1], s.at[2] + 2000.0]);
                let mut b = make_pool(&mut gen, number, si, &s, &wet, level, pool_look, &mut rng);
                if let Some(l) = planned.get(k).and_then(|&i| sys.extra.pools[i].lake) {
                    (b.colour, b.clarity_m) = l;
                }
                b.gour = planned
                    .get(k)
                    .and_then(|&i| sys.extra.pools[i].gour.clone());
                if let Some(fi) = s.fall {
                    falls[fi].pool = Some(number);
                }
                out.bodies.push(b);
            }
            out.falls.extend(falls);
        }
        out.stats = std::mem::take(&mut gen.stats);
        // The sky visibility of each cell.
        for b in &mut out.bodies {
            b.cells.par_iter_mut().for_each(|(c, w)| {
                let (x, z) = (c.0 as f32 * cell, c.1 as f32 * cell);
                w.sky = caves.sky_visibility(ground, [x, w.level + 0.4, z]);
            });
        }
        out.rebuild_index();
        out.find_strips(caves, ground);
        out.groves = crate::groves::groves(caves, ground, &out, caves.params.groves_max);
        out.lamps = Lamps::new(caves, ground, &out);
        out
    }

    /// Finds the open water in the ring cells of each body.
    fn find_strips(&mut self, caves: &Caves, ground: &HeightMap) {
        self.strip.clear();
        let cell = self.cell_m;
        // The water of a river goes over its lip only where its sheet takes it.
        // (At both sides of the sheet it stood out in the air.)
        let over_a_lip = |c: (i32, i32), level: f32| {
            let (x, z) = (c.0 as f32 * cell, c.1 as f32 * cell);
            let falls = self.falls.iter();
            falls.filter(|f| f.source == FallSource::River).any(|f| {
                let (dx, dz) = (x - f.top[0], z - f.top[2]);
                let (out, side) = (dx * f.dir[0] + dz * f.dir[1], dz * f.dir[0] - dx * f.dir[1]);
                (level - f.top[1]).abs() < 2.0
                    && out.abs() < 3.0
                    && side.abs() < f.width_m * 0.5 - 0.5 * cell
            })
        };
        for b in &self.bodies {
            let wet: HashMap<(i32, i32), f32> = b
                .cells
                .iter()
                .filter(|c| c.1.wet)
                .map(|c| (c.0, c.1.level))
                .collect();
            let ring: HashMap<(i32, i32), WaterCell> =
                b.cells.iter().filter(|c| !c.1.wet).copied().collect();
            // All cells beside a wet one, with its level.
            let mut beside: BTreeMap<(i32, i32), WaterCell> = BTreeMap::new();
            for (c, w) in b.cells.iter().filter(|c| c.1.wet) {
                for d in N8 {
                    let q = (c.0 + d.0, c.1 + d.1);
                    if !wet.contains_key(&q) {
                        let free = WaterCell {
                            floor: f32::NAN,
                            ..*w
                        };
                        let w = ring.get(&q).copied().unwrap_or(free);
                        beside.entry(q).or_insert(w);
                    }
                }
            }
            let beside: Vec<_> = beside.into_iter().collect();
            let strip = |(c, w): &((i32, i32), WaterCell)| -> Option<((i32, i32), Strip)> {
                // A stream falls from cell to cell: the mean of the wet cells
                // beside this one.
                let levels = N8.iter().filter_map(|d| wet.get(&(c.0 + d.0, c.1 + d.1)));
                let (sum, count) = levels.fold((0.0, 0), |a, l| (a.0 + l, a.1 + 1));
                let w = WaterCell {
                    level: sum / count.max(1) as f32,
                    ..*w
                };
                if b.gour.is_none() && w.floor < w.level - STRIP_DEEP_M {
                    // Past an open end: the surface does not show there. The one
                    // of a river bends over the lip of its fall.
                    return (b.note == RIVER && over_a_lip(*c, w.level)).then_some((
                        *c,
                        Strip {
                            body: b.number,
                            level: w.level,
                            floor: w.level - STRIP_DEEP_M,
                            flow: w.flow,
                        },
                    ));
                }
                // Also on the very edge of the cell: against a wall that leans, the
                // last water is a wedge there.
                let floor = N8
                    .iter()
                    .flat_map(|d| [(d, 0.42f32), (d, 0.5)])
                    .filter_map(|(d, part)| {
                        let x = (c.0 as f32 + part * d.0 as f32) * cell;
                        let z = (c.1 as f32 + part * d.1 as f32) * cell;
                        if b.gour
                            .as_ref()
                            .is_some_and(|(g, i)| g.shore(*i, x, z) < 0.05)
                        {
                            return None;
                        }
                        caves.floor_below(ground, [x, w.level, z], 60.0)
                    })
                    .filter(|f| *f < w.level - 0.05)
                    .fold(f32::INFINITY, f32::min);
                let in_the_air = floor < w.level - STRIP_DEEP_M;
                if in_the_air && b.note == RIVER && !over_a_lip(*c, w.level) {
                    return None;
                }
                floor.is_finite().then(|| {
                    let s = Strip {
                        body: b.number,
                        level: w.level,
                        floor,
                        flow: w.flow,
                    };
                    (*c, s)
                })
            };
            let found: Vec<_> = beside.par_iter().filter_map(strip).collect();
            for (c, s) in found {
                self.strip.entry(c).or_default().push(s);
            }
        }
    }

    fn rebuild_index(&mut self) {
        self.index.clear();
        for b in &self.bodies {
            for (i, (c, w)) in b.cells.iter().enumerate() {
                if w.wet {
                    self.index.entry(*c).or_default().push((b.number, i as u32));
                }
            }
        }
    }

    /// Gives the cave water at a place, if the point is in it or just
    /// above it (feet up to `above_m` over the surface, or down to 0.5 m
    /// under the floor).
    pub fn at(&self, x: f32, y: f32, z: f32, above_m: f32) -> Option<CaveWaterHere<'_>> {
        let c = (
            (x / self.cell_m).round() as i32,
            (z / self.cell_m).round() as i32,
        );
        let mut best: Option<(f32, CaveWaterHere)> = None;
        for &(b, i) in self.index.get(&c).into_iter().flatten() {
            let body = &self.bodies[b as usize];
            let w = body.cells[i as usize].1;
            let floor = if w.floor.is_finite() {
                w.floor
            } else {
                w.level - 1.0
            };
            if y > w.level + above_m || y < floor - 0.5 {
                continue;
            }
            let gap = (y - w.level).abs();
            if best.as_ref().is_none_or(|(g, _)| gap < *g) {
                best = Some((
                    gap,
                    CaveWaterHere {
                        body,
                        level: w.level,
                        depth: w.level - floor,
                        flow: w.flow,
                    },
                ));
            }
        }
        if best.is_none() {
            let strips = self.strip.get(&c).into_iter().flatten();
            best = strips
                .filter(|s| y <= s.level + above_m && y >= s.floor - 0.5)
                .map(|s| {
                    let here = CaveWaterHere {
                        body: &self.bodies[s.body as usize],
                        level: s.level,
                        depth: s.level - s.floor,
                        flow: s.flow,
                    };
                    ((y - s.level).abs(), here)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
        }
        best.map(|(_, h)| h)
    }

    /// How damp the rock at a place is (0 to 1): 1 at the water line and
    /// under the water, 0 from about half a metre over it.
    pub fn damp(&self, p: [f32; 3]) -> f32 {
        let c = (
            (p[0] / self.cell_m).round() as i32,
            (p[2] / self.cell_m).round() as i32,
        );
        let mut best = 0.0f32;
        for dz in -2..=2 {
            for dx in -2..=2 {
                let q = (c.0 + dx, c.1 + dz);
                let Some(list) = self.index.get(&q) else {
                    continue;
                };
                let side = (q.0 as f32 * self.cell_m - p[0]).hypot(q.1 as f32 * self.cell_m - p[2])
                    - 0.7 * self.cell_m;
                for &(b, i) in list {
                    let w = self.bodies[b as usize].cells[i as usize].1;
                    let up = p[1] - w.level;
                    if up < -12.0 {
                        continue;
                    }
                    let k = 1.0 - (up.max(0.0) / 0.55).max(side.max(0.0) / 1.6);
                    best = best.max(k);
                }
            }
        }
        best.clamp(0.0, 1.0)
    }

    /// The number of wet cells.
    pub fn wet_cells(&self) -> usize {
        self.index.len()
    }

    /// A one-line summary for the log.
    pub fn summary(&self) -> String {
        let pools = self
            .bodies
            .iter()
            .filter(|b| b.kind == CaveWaterKind::Pool)
            .count();
        let streams = self.bodies.len() - pools;
        let area: f32 = self.bodies.iter().map(|b| b.area_m2).sum();
        let mut looks: Vec<&str> = self.bodies.iter().map(|b| b.look.name()).collect();
        looks.sort_unstable();
        looks.dedup();
        format!(
            "mood {} (systems {}), {} pools, {} streams, {} falls, {:.0} m² of water, looks {}",
            self.mood.map_or("none", |m| m.name()),
            self.system_moods
                .iter()
                .map(|m| m.name())
                .collect::<Vec<_>>()
                .join("/"),
            pools,
            streams,
            self.falls.len(),
            area,
            looks.join(",")
        )
    }

    /// Gives a hash of the water. Use it to compare two zones.
    pub fn checksum(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut put = |v: u32| {
            for b in v.to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        for b in &self.bodies {
            put(b.kind as u32);
            put(b.look.number());
            for (c, w) in &b.cells {
                put(c.0 as u32);
                put(c.1 as u32);
                put(w.level.to_bits());
                put(u32::from(w.wet));
            }
        }
        for f in &self.falls {
            for v in f.top.iter().chain(&f.bottom) {
                put(v.to_bits());
            }
            put(f.width_m.to_bits());
        }
        h
    }
}

/// How far each vertex of a sheet moves out, so that the water runs over the
/// rock that sticks out below the lip and does not go into it. `rock` gives
/// the rock value at a place of the sheet (down, across) that is moved out
/// by a distance. The answer has `cols + 1` values for each row.
fn over_the_rock(rows: usize, cols: usize, rock: impl Fn(f32, f32, f32) -> f32) -> Vec<f32> {
    const STEP_M: f32 = 0.25;
    const MOST_M: f32 = 7.0;
    let w = cols + 1;
    let mut push = vec![0.0f32; (rows + 1) * w];
    for r in 1..=rows {
        for k in 0..w {
            let s = r as f32 / rows as f32;
            let a = k as f32 / cols as f32 * 2.0 - 1.0;
            let above = push[(r - 1) * w + k];
            push[r * w + k] = (0..=(MOST_M / STEP_M) as i32)
                .map(|k| k as f32 * STEP_M)
                .find(|m| rock(s, a, *m) < 0.0)
                // Falling water does not come back under a bulge at once.
                // With no way out of the rock it stays behind it.
                .map_or(above, |m| {
                    (if m > 0.0 { m + STEP_M } else { 0.0 }).max(above * 0.7)
                });
        }
        // Water holds together: the sheet bends across and does not tear.
        for _ in 0..3 {
            let row: Vec<f32> = push[r * w..(r + 1) * w].to_vec();
            for k in 0..w {
                let (l, n) = (row[k.saturating_sub(1)], row[(k + 1).min(cols)]);
                push[r * w + k] = 0.25 * l + 0.5 * row[k] + 0.25 * n;
            }
        }
    }
    push
}

/// The cave floor at a point of the splash of a dry fall. `p` is at the
/// height of the foot. `None` where the floor is far from that height.
fn splash_floor(caves: &Caves, ground: &HeightMap, p: [f32; 3]) -> Option<f32> {
    // From the lowest start that is in the air, so a shelf over the foot
    // does not take the foam.
    (1..=4).find_map(|k| {
        let from = p[1] + k as f32 * 0.6;
        (caves.cave_value([p[0], from, p[2]]) < 0.0)
            .then(|| caves.floor_below(ground, [p[0], from, p[2]], 5.0))
            .flatten()
    })
}

/// Finds the lowest floor in a chamber on a 4 m grid.
fn lowest_floor(
    gen: &mut Gen,
    centre: [f32; 3],
    radius: f32,
    floor_y: f32,
    relief: f32,
) -> Option<[f32; 3]> {
    let step = 4.0f32;
    let n = (radius * 0.85 / step) as i32;
    let from = floor_y + relief + 3.0;
    let mut best: Option<[f32; 3]> = None;
    for i in -n..=n {
        for j in -n..=n {
            let (x, z) = (centre[0] + i as f32 * step, centre[2] + j as f32 * step);
            let c = gen.cell_of(x, z);
            if let Some(f) = gen.floor(c, from) {
                if f < floor_y - relief - 30.0 {
                    continue;
                }
                if best.is_none_or(|b| f < b[1]) {
                    best = Some([x, f, z]);
                }
            }
        }
    }
    best
}

/// A river down its beds (`caves/kinds/river.rs`): a stream on each level, and a
/// fall at each step from one level to the next one.
fn river_down(
    gen: &mut Gen,
    system: usize,
    beds: &[Trench],
    look: CaveLook,
    rng: &mut Rng,
) -> (Vec<CaveBody>, Vec<CaveFall>) {
    /// The next level starts at least this much higher, in less than this far.
    const STEP_M: (f32, f32) = (0.6, 7.0);
    /// Steeper than this the water falls.
    const STEEP: f32 = 0.5;
    let (mut streams, mut falls) = (Vec::new(), Vec::new());
    let depth = gen.caves.params.forms.bed_depth_m * rng.range(0.5, 0.75);
    // The level parts of all beds, from the lowest one up. The true floor says
    // where a part ends: rock does not follow the plan of the bed to the metre.
    let mut levels: Vec<Vec<([f32; 3], f32)>> = Vec::new();
    for t in beds.iter().filter(|t| t.path.len() > 1) {
        let mut part: Vec<([f32; 3], f32)> = Vec::new();
        for (q, w) in resample(&t.path, &t.half_width_m, gen.cell) {
            let Some(y) = gen.floor(gen.cell_of(q[0], q[2]), q[1] + 1.2) else {
                levels.push(std::mem::take(&mut part));
                continue;
            };
            let steep = part.last().is_some_and(|(o, _)| {
                (y - o[1]).abs() > STEEP * (q[0] - o[0]).hypot(q[2] - o[2]).max(gen.cell)
            });
            if steep {
                levels.push(std::mem::take(&mut part));
            }
            part.push(([q[0], y, q[2]], w));
        }
        levels.push(part);
    }
    // A short step is a part of the fall.
    levels.retain(|p| p.len() as f32 * gen.cell > 3.5);
    for p in &levels {
        let line: Vec<_> = p.iter().map(|(q, _)| [q[0], q[1] + 1.2, q[2]]).collect();
        let wide: Vec<f32> = p.iter().map(|(_, w)| w + 0.7).collect();
        let b = make_stream(gen, system, &line, &wide, depth, look, rng, true);
        gen.note(if b.is_some() {
            "river: a level"
        } else {
            "river: a level with no water"
        });
        streams.extend(b);
    }
    for two in levels.windows(2) {
        let (Some(&(foot, _)), Some(&(lip, half))) = (two[0].last(), two[1].first()) else {
            continue;
        };
        let (dx, dz) = (foot[0] - lip[0], foot[2] - lip[2]);
        let l = dx.hypot(dz);
        if l > STEP_M.1 || lip[1] - foot[1] < STEP_M.0 || l < 1e-3 {
            continue;
        }
        // Down the stream is back along the line.
        let dir = [dx / l, dz / l];
        let at = |m: f32, y: f32| [lip[0] + m * dir[0], y, lip[2] + m * dir[1]];
        let (up, land) = (at(-2.4, lip[1] + 1.2), at(1.5f32.max(l + 0.4), lip[1]));
        let (Some(top), Some(low)) = (
            gen.floor(gen.cell_of(up[0], up[2]), up[1]),
            gen.floor(gen.cell_of(land[0], land[2]), land[1]),
        ) else {
            gen.note("river: a step with no floor");
            continue;
        };
        if !(0.6..=14.0).contains(&(top - low)) {
            gen.note("river: a step that is no fall");
            continue;
        }
        // It lands on the water of the next level.
        let near = |w: &WaterCell| w.level > low && w.level < top;
        let here = gen.cell_of(land[0], land[2]);
        let level = streams
            .iter()
            .flat_map(|b: &CaveBody| &b.cells)
            .filter(|(c, w)| (c.0 - here.0).abs() + (c.1 - here.1).abs() <= 1 && w.wet && near(w))
            .map(|(_, w)| w.level)
            .fold(f32::INFINITY, f32::min);
        let level = if level.is_finite() {
            level
        } else {
            low + depth
        };
        // It starts at the water of the upper level.
        let over = gen.cell_of(up[0], up[2]);
        let from = streams
            .iter()
            .flat_map(|b: &CaveBody| &b.cells)
            .filter(|(c, w)| {
                (c.0 - over.0).abs() + (c.1 - over.1).abs() <= 2
                    && w.wet
                    && (top..top + 2.5).contains(&w.level)
            })
            .map(|(_, w)| w.level)
            .fold(f32::INFINITY, f32::min);
        let from = if from.is_finite() {
            from
        } else {
            top + 0.5 * depth
        };
        falls.push(CaveFall {
            source: FallSource::River,
            system,
            top: [lip[0], from, lip[2]],
            bottom: [land[0], level, land[2]],
            dir,
            width_m: 1.7 * half,
            look,
            colour: look.colour(),
            sky: [0.0; 2],
            pool: None,
        });
        gen.note("river: a fall");
    }
    (streams, falls)
}

/// Makes a stream along a tunnel path, or `None` if the tunnel floor
/// does not hold one.
#[allow(clippy::too_many_arguments)]
fn make_stream(
    gen: &mut Gen,
    system: usize,
    path: &[[f32; 3]],
    radii: &[f32],
    depth: f32,
    look: CaveLook,
    rng: &mut Rng,
    river: bool,
) -> Option<CaveBody> {
    let pts = resample(path, radii, gen.cell);
    // The floor under each point of the line.
    let mut floor: Vec<Option<f32>> = Vec::with_capacity(pts.len());
    for (p, _) in &pts {
        let c = gen.cell_of(p[0], p[2]);
        floor.push(gen.floor(c, p[1]));
    }
    // The slope of the floor over 3 points: a steep tunnel is a cascade,
    // not a stream (the surface stood up as a wedge).
    let steep = |i: usize| -> bool {
        let a = i.saturating_sub(2);
        let b = (i + 2).min(pts.len() - 1);
        match (floor[a], floor[b]) {
            (Some(fa), Some(fb)) => {
                let run = ((pts[b].0[0] - pts[a].0[0]).powi(2)
                    + (pts[b].0[2] - pts[a].0[2]).powi(2))
                .sqrt()
                .max(0.5);
                (fa - fb).abs() / run > MAX_STREAM_SLOPE
            }
            _ => true,
        }
    };
    // A shelf over a hall: the water would end in the open at its edge.
    let edge: Vec<bool> = pts
        .iter()
        .zip(&floor)
        .map(|((p, r), f)| f.is_some_and(|f| gen.at_an_edge([p[0], f, p[2]], *r)))
        .collect();
    // The longest gentle run with a floor and no landing or mouth.
    let mut best = (0usize, 0usize);
    let mut run_start = None;
    for i in 0..=pts.len() {
        let ok = i < pts.len()
            && floor[i].is_some()
            // (A river is cut in parts at its falls: it runs to their lips.)
            && (river || !steep(i) && !edge[i])
            && !gen.keep.iter().any(|k| {
                let (dx, dz) = (pts[i].0[0] - k.x, pts[i].0[2] - k.z);
                // The water beside the line stays out too.
                let r = k.r + pts[i].1.min(3.0);
                pts[i].0[1] > k.bottom && dx * dx + dz * dz < r * r
            });
        match (ok, run_start) {
            (true, None) => run_start = Some(i),
            (false, Some(s)) => {
                if i - s > best.1 - best.0 {
                    best = (s, i);
                }
                run_start = None;
            }
            _ => {}
        }
    }
    let (a, b) = best;
    // Between two falls a level can be short.
    let least_m = if river { 4.0 } else { gen.p.stream_min_m };
    if ((b - a) as f32) * gen.cell < least_m {
        gen.note("stream: no long run of floor");
        return None;
    }
    let mut line: Vec<([f32; 3], f32, f32)> = (a..b)
        .map(|i| (pts[i].0, pts[i].1, floor[i].unwrap_or(pts[i].0[1])))
        .collect();
    // Flow from the high end to the low end.
    if line[0].2 < line[line.len() - 1].2 {
        line.reverse();
    }
    let mut level = stream_levels(&line, depth, river);
    // Air above the water: a flooded dip that reaches the roof is a sump.
    // The water above it is under the rock; the stream starts after it.
    let mut cut = None;
    for k in 0..line.len() {
        // The line point is in the tunnel air (above the floor).
        let (p, _, _) = line[k];
        let roof = p[1]
            + gen
                .caves
                .ray_hit(gen.ground, p, [0.0, 1.0, 0.0], 40.0)
                .unwrap_or(40.0);
        // (A river goes on under a low roof.)
        if !river && level[k] > roof - gen.p.headroom_m {
            cut = Some(k);
        }
    }
    if let Some(k) = cut {
        gen.note("stream: starts after a sump");
        line.drain(..=k);
        if (line.len() as f32) * gen.cell < least_m {
            gen.note("stream: too short after a sump");
            return None;
        }
        level = stream_levels(&line, depth, river);
    }
    let n = line.len();
    // Flow along the line, faster where the level falls more.
    let mut flow = vec![[0.0f32; 2]; n];
    let mut foam = vec![0.0f32; n];
    for k in 0..n {
        let k0 = k.saturating_sub(1);
        let k1 = (k + 1).min(n - 1);
        let (p0, p1) = (line[k0].0, line[k1].0);
        let (dx, dz) = (p1[0] - p0[0], p1[2] - p0[2]);
        let l = (dx * dx + dz * dz).sqrt().max(1e-3);
        let slope = ((level[k0] - level[k1]) / l).max(0.0);
        let pooled = level[k] - line[k].2 > depth + 0.3;
        let speed = if pooled {
            0.08
        } else {
            (0.25 + 4.0 * slope.sqrt()).min(3.2)
        };
        flow[k] = [dx / l * speed, dz / l * speed];
        foam[k] = if pooled {
            0.0
        } else {
            ((slope - 0.12) * 3.0).clamp(0.0, 0.8)
        };
    }
    // The cells: each cell near the line takes the nearest line point.
    let mut near: HashMap<(i32, i32), (f32, usize)> = HashMap::new();
    for (k, (p, r, _)) in line.iter().enumerate() {
        let reach = (r + 1.0) / gen.cell;
        let c = gen.cell_of(p[0], p[2]);
        let ri = reach.ceil() as i32;
        for di in -ri..=ri {
            for dj in -ri..=ri {
                let q = (c.0 + di, c.1 + dj);
                let (qx, qz) = gen.world(q);
                let d2 = (qx - p[0]).powi(2) + (qz - p[2]).powi(2);
                if d2 > (r + 1.0) * (r + 1.0) {
                    continue;
                }
                let e = near.entry(q).or_insert((f32::INFINITY, k));
                if d2 < e.0 {
                    *e = (d2, k);
                }
            }
        }
    }
    let mut keys: Vec<(i32, i32)> = near.keys().copied().collect();
    keys.sort_unstable();
    let mut cells: HashMap<(i32, i32), WaterCell> = HashMap::new();
    for q in keys {
        let k = near[&q].1;
        let lv = level[k];
        let f = gen.floor(q, lv + 0.8);
        // A floor far below the line is another passage under the stream
        // (a hole), not its bed.
        let bed = line[k].2 - (lv - line[k].2) - 1.0;
        let wet = f.is_some_and(|f| f < lv - 0.01 && f > bed);
        if wet {
            cells.insert(
                q,
                WaterCell {
                    wet: true,
                    level: lv,
                    floor: f.unwrap_or(f32::NAN),
                    flow: flow[k],
                    foam: foam[k],
                    shore_m: 0.0,
                    sky: 0.0,
                },
            );
        }
    }
    // Smooth the levels across the cells: the nearest line point jumps
    // at a bend, which made steps in the surface.
    for _ in 0..3 {
        let keys: Vec<(i32, i32)> = {
            let mut k: Vec<(i32, i32)> = cells.keys().copied().collect();
            k.sort_unstable();
            k
        };
        let old: HashMap<(i32, i32), f32> = cells.iter().map(|(c, w)| (*c, w.level)).collect();
        for c in keys {
            let (mut sum, mut n) = (old[&c], 1.0f32);
            for (dx, dz) in N8 {
                if let Some(l) = old.get(&(c.0 + dx, c.1 + dz)) {
                    sum += l;
                    n += 1.0;
                }
            }
            let w = cells.get_mut(&c).expect("a cell");
            // The water stays over its floor.
            w.level = (sum / n).max(w.floor + 0.03);
        }
    }
    // Only the wet cells joined to the line count (no stray puddles).
    let wet_keys = connected_to_line(
        &cells,
        &line
            .iter()
            .map(|l| gen.cell_of(l.0[0], l.0[2]))
            .collect::<Vec<_>>(),
    );
    cells.retain(|c, _| wet_keys.contains_key(c));
    let keys: Vec<(i32, i32)> = cells.keys().copied().collect();
    for c in keys {
        let (x, z) = gen.world(c);
        let here = cells[&c];
        if gen.is_taken(c, here.floor, here.level) || gen.kept_out(x, z, f32::NEG_INFINITY) {
            cells.remove(&c);
        }
    }
    if cells.len() < if river { 4 } else { 8 } {
        gen.note("stream: too few wet cells");
        return None;
    }
    if gen.caves.grain.is_some() {
        let air = |q: (i32, i32), y: f32| {
            let (x, z) = gen.world(q);
            [0.3, 1.0, 2.0]
                .iter()
                .all(|d| gen.caves.cave_value([x, y - d, z]) < -0.3)
        };
        let open = cells
            .iter()
            .filter(|(c, w)| {
                [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| {
                    let q = (c.0 + d.0, c.1 + d.1);
                    !cells.contains_key(&q) && air(q, w.level)
                })
            })
            .count();
        // A level of a river is open at its lip.
        let most = if river { 4 } else { 12 };
        if most * open > cells.len() {
            gen.note("stream: hangs over an edge");
            return None;
        }
    }
    let max_depth = cells.values().fold(0.0f32, |m, w| m.max(w.level - w.floor));
    let top = level[0];
    let mut body = finish_body(
        gen,
        0,
        CaveWaterKind::Stream,
        system,
        look,
        cells,
        top,
        max_depth,
        rng,
        if river {
            RIVER
        } else {
            "a stream down a tunnel"
        }
        .to_string(),
    );
    body.line = line
        .iter()
        .zip(&level)
        .map(|((p, _, _), l)| [p[0], *l, p[2]])
        .collect();
    Some(body)
}

/// The levels of a stream along its line (floor points from the high end
/// to the low end): the floor plus `depth`, never lower than the level
/// downstream, so a dip fills to its lower lip. The ends thin out (the
/// water seeps in at the source and soaks away at the end), but not those of a
/// river: it goes on.
fn stream_levels(line: &[([f32; 3], f32, f32)], depth: f32, river: bool) -> Vec<f32> {
    let n = line.len();
    let mut level = vec![0.0f32; n];
    let taper = if river { 0 } else { 4usize.min(n / 4) };
    let d = |k: usize| {
        let from_end = (n - 1 - k).min(k);
        if from_end < taper {
            depth * (from_end as f32 + 1.0) / (taper as f32 + 1.0)
        } else {
            depth
        }
    };
    level[n - 1] = line[n - 1].2 + d(n - 1);
    for k in (0..n - 1).rev() {
        level[k] = (line[k].2 + d(k)).max(level[k + 1]);
    }
    level
}

/// The wet cells that are 4-connected to a cell of the line.
fn connected_to_line(
    cells: &HashMap<(i32, i32), WaterCell>,
    line: &[(i32, i32)],
) -> HashMap<(i32, i32), ()> {
    let mut seen: HashMap<(i32, i32), ()> = HashMap::new();
    let mut queue = VecDeque::new();
    for c in line {
        if cells.contains_key(c) && !seen.contains_key(c) {
            seen.insert(*c, ());
            queue.push_back(*c);
        }
    }
    while let Some(c) = queue.pop_front() {
        for (dx, dz) in N4 {
            let n = (c.0 + dx, c.1 + dz);
            if cells.contains_key(&n) && !seen.contains_key(&n) {
                seen.insert(n, ());
                queue.push_back(n);
            }
        }
    }
    seen
}

/// Makes the body of a pool from its wet cells.
#[allow(clippy::too_many_arguments)]
fn make_pool(
    gen: &mut Gen,
    number: u32,
    system: usize,
    s: &Start,
    wet: &HashMap<(i32, i32), f32>,
    level: f32,
    look: CaveLook,
    rng: &mut Rng,
) -> CaveBody {
    let mut cells: HashMap<(i32, i32), WaterCell> = HashMap::new();
    for (&c, &f) in wet {
        cells.insert(
            c,
            WaterCell {
                wet: true,
                level,
                floor: f,
                flow: [0.0, 0.0],
                foam: 0.0,
                shore_m: 0.0,
                sky: 0.0,
            },
        );
    }
    let max_depth = wet.values().fold(0.0f32, |m, f| m.max(level - f));
    let mut b = finish_body(
        gen,
        number,
        CaveWaterKind::Pool,
        system,
        look,
        cells,
        level,
        max_depth,
        rng,
        format!("a pool in {}", s.note),
    );
    // A pool under a fall foams near the foot.
    if s.fall.is_some() {
        let (sx, sz) = (s.at[0], s.at[2]);
        for (c, w) in &mut b.cells {
            let (x, z) = gen.world(*c);
            let d = ((x - sx).powi(2) + (z - sz).powi(2)).sqrt();
            w.foam = (1.0 - d / 5.0).clamp(0.0, 1.0) * 0.9;
        }
    }
    b
}

/// Adds the ring of dry cells, the distance to the shore and the look.
#[allow(clippy::too_many_arguments)]
fn finish_body(
    gen: &mut Gen,
    number: u32,
    kind: CaveWaterKind,
    system: usize,
    look: CaveLook,
    mut cells: HashMap<(i32, i32), WaterCell>,
    level: f32,
    max_depth: f32,
    rng: &mut Rng,
    note: String,
) -> CaveBody {
    let area = cells.len() as f32 * gen.cell * gen.cell;
    // The distance to the shore: a BFS from the wet cells at the edge.
    let mut dist: HashMap<(i32, i32), u32> = HashMap::new();
    let mut queue = VecDeque::new();
    let mut keys: Vec<(i32, i32)> = cells.keys().copied().collect();
    keys.sort_unstable();
    for &c in &keys {
        if N4
            .iter()
            .any(|(dx, dz)| !cells.contains_key(&(c.0 + dx, c.1 + dz)))
        {
            dist.insert(c, 1);
            queue.push_back(c);
        }
    }
    while let Some(c) = queue.pop_front() {
        let d = dist[&c];
        for (dx, dz) in N4 {
            let n = (c.0 + dx, c.1 + dz);
            if cells.contains_key(&n) && !dist.contains_key(&n) {
                dist.insert(n, d + 1);
                queue.push_back(n);
            }
        }
    }
    for (c, w) in cells.iter_mut() {
        w.shore_m = dist.get(c).map_or(1.0, |d| *d as f32 - 0.5) * gen.cell;
    }
    // The ring: dry cells next to the water (8 neighbours), with the
    // level of their wettest neighbour.
    let mut ring: Vec<((i32, i32), WaterCell)> = Vec::new();
    for &c in &keys {
        let w = cells[&c];
        for (dx, dz) in N8 {
            let r = (c.0 + dx, c.1 + dz);
            if cells.contains_key(&r) || ring.iter().any(|(q, _)| *q == r) {
                continue;
            }
            let f = gen.floor(r, w.level + 0.8);
            ring.push((
                r,
                WaterCell {
                    wet: false,
                    level: w.level,
                    floor: f.unwrap_or(f32::NAN),
                    flow: w.flow,
                    foam: 0.0,
                    shore_m: 0.0,
                    sky: 0.0,
                },
            ));
        }
    }
    let mut all: Vec<((i32, i32), WaterCell)> = cells.into_iter().collect();
    all.extend(ring);
    all.sort_unstable_by_key(|a| a.0);
    let (c0, c1) = look.clarity();
    let colour = look.colour();
    // A small seeded shift of the colour, so two pools of one look differ.
    let shift = rng.range(-0.06, 0.06);
    let colour = [
        (colour[0] * (1.0 + shift)).clamp(0.0, 1.0),
        (colour[1] * (1.0 - shift * 0.5)).clamp(0.0, 1.0),
        (colour[2] * (1.0 + shift * 0.7)).clamp(0.0, 1.0),
    ];
    CaveBody {
        number,
        kind,
        system,
        look,
        colour,
        clarity_m: rng.range(c0, c1),
        viscosity: look.viscosity(),
        density: look.density(),
        level,
        area_m2: area,
        max_depth_m: max_depth,
        cells: all,
        line: Vec::new(),
        note,
        gour: None,
    }
}

/// `UV.y` of a vertex: the foam (0 to 0.99) plus this for water that
/// glows.
pub const CAVE_GLOW_FLAG: f32 = 10.0;
/// `UV.y` of a vertex has this times the sky step (0 to 9) added.
pub const CAVE_SKY_STEP: f32 = 20.0;
/// `UV.y` of a fall vertex has this added.
pub const CAVE_FALL_FLAG: f32 = 1000.0;
/// The sheet of a river fall starts this far behind its lip, in metres.
const OVER_LIP_M: f32 = 2.4;
/// `UV.y` of a splash vertex has this added.
pub const CAVE_SPLASH_FLAG: f32 = 2000.0;
/// `UV.y` of a spray vertex has this added.
pub const CAVE_MIST_FLAG: f32 = 3000.0;
/// `UV2.y` of still water is this (a stream has its flow there).
pub const CAVE_STILL_FLAG: f32 = 1000.0;
/// The colour gets darker down to this depth plus two times the clarity.
const DEPTH_TINT_M: f32 = 1.5;
/// Shallow water and deep water: the colour of the body times these.
const SHALLOW_LIFT: f32 = 1.25;
const DEEP_DARK: f32 = 0.3;

/// The colour (linear) and the opacity of water of a depth: shallow water
/// is light and shows the floor, deep water is dark and hides it.
fn water_colour(b: &CaveBody, depth_m: f32) -> [f32; 4] {
    let lin = srgb_to_linear(b.colour);
    let d = depth_m.max(0.0);
    let t = (d / (DEPTH_TINT_M + 2.0 * b.clarity_m)).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let k = SHALLOW_LIFT + (DEEP_DARK - SHALLOW_LIFT) * t;
    // Shallow water takes a little of the rock under it (grey).
    let grey = (lin[0] + lin[1] + lin[2]) / 3.0;
    let mix = 0.3 * (1.0 - (d / 0.8).clamp(0.0, 1.0));
    let c = lin.map(|v| ((v + (grey - v) * mix) * k).clamp(0.0, 1.0));
    let opacity = 1.0 - crate::detmath::exp(-d / b.clarity_m.max(0.05));
    let tint = 0.62 * (d / 0.9).clamp(0.0, 1.0);
    [c[0], c[1], c[2], opacity.max(tint).max(0.22)]
}

/// How far the sheet of a fall goes under the floor or the pool, in metres. The shader
/// (`cave_water.gdshader`) fades it over this way.
const FOOT_UNDER_M: f32 = 1.5;
/// How far the lip of a fall follows the ledge up or down, in metres.
const LIP_M: f32 = 0.9;

/// The side of a tile of the surface of the cave water, in metres.
const TILE_M: f32 = 48.0;

/// The mesh of the water of one cave system. `bf-game` gives it to Godot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaveWaterMesh {
    pub system: usize,
    /// Some of this water sees the sky: it can show from outside.
    pub in_day: bool,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// The colour (linear) and the opacity at the depth of the vertex
    /// (a fall: its half width / 8).
    pub colours: Vec<[f32; 4]>,
    pub uv: Vec<[f32; 2]>,
    pub uv2: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    /// The middle of the box around the mesh and the half of its diagonal.
    pub centre: [f32; 3],
    pub radius: f32,
}

pub(crate) fn srgb_to_linear(c: [f32; 3]) -> [f32; 3] {
    let f = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    [f(c[0]), f(c[1]), f(c[2])]
}

fn flags(foam: f32, glow: bool, sky: f32, base: f32) -> f32 {
    base + foam.clamp(0.0, 0.99)
        + if glow { CAVE_GLOW_FLAG } else { 0.0 }
        + CAVE_SKY_STEP * (sky.clamp(0.0, 1.0) * 9.0).round()
}

impl CaveWaterMesh {
    /// The same water in tiles. A river is hundreds of metres long, and only the
    /// tiles at its mouths show from outside.
    fn in_tiles(self, body: &CaveBody, cell_m: f32) -> Vec<Self> {
        let tile = |x: f32, z: f32| ((x / TILE_M).floor() as i32, (z / TILE_M).floor() as i32);
        let mut bright = HashSet::new();
        for ((x, z), _) in body.cells.iter().filter(|c| c.1.sky > 0.01) {
            let (x, z) = (*x as f32 * cell_m, *z as f32 * cell_m);
            for (dx, dz) in [(-3.0, -3.0), (-3.0, 3.0), (3.0, -3.0), (3.0, 3.0)] {
                bright.insert(tile(x + dx, z + dz));
            }
        }
        let mut of: BTreeMap<(i32, i32), (Self, HashMap<u32, u32>)> = BTreeMap::new();
        for t in self.indices.chunks_exact(3) {
            let p = t.iter().map(|i| self.positions[*i as usize]);
            let (x, z) = p.fold((0.0, 0.0), |a, p| (a.0 + p[0] / 3.0, a.1 + p[2] / 3.0));
            let key = tile(x, z);
            let (m, new) = of.entry(key).or_insert_with(|| {
                let m = Self {
                    system: self.system,
                    in_day: bright.contains(&key),
                    ..Default::default()
                };
                (m, HashMap::new())
            });
            for &i in t {
                let k = *new.entry(i).or_insert_with(|| {
                    let i = i as usize;
                    m.positions.push(self.positions[i]);
                    m.normals.push(self.normals[i]);
                    m.colours.push(self.colours[i]);
                    m.uv.push(self.uv[i]);
                    m.uv2.push(self.uv2[i]);
                    m.positions.len() as u32 - 1
                });
                m.indices.push(k);
            }
        }
        of.into_values().map(|(m, _)| m).collect()
    }

    fn vertex(
        &mut self,
        p: [f32; 3],
        n: [f32; 3],
        c: [f32; 4],
        uv: [f32; 2],
        uv2: [f32; 2],
    ) -> u32 {
        self.positions.push(p);
        self.normals.push(n);
        self.colours.push(c);
        self.uv.push(uv);
        self.uv2.push(uv2);
        (self.positions.len() - 1) as u32
    }

    /// Adds the surface of a pool or a stream. The colour and the opacity
    /// of each vertex have the depth in them (`water_colour`).
    fn add_body(&mut self, b: &CaveBody, surface: &Surface) {
        let glow = b.look.glows();
        let base = self.positions.len() as u32;
        for v in &surface.vertices {
            let uv2 = if b.kind == CaveWaterKind::Pool {
                [0.0, CAVE_STILL_FLAG]
            } else {
                v.flow
            };
            // Under the lowest opacity (0.22) the shader fades the light too.
            let mut colour = water_colour(b, v.depth_m);
            colour[3] *= v.full;
            self.vertex(
                v.pos,
                [0.0, 1.0, 0.0],
                colour,
                [v.shore_m, flags(v.foam, glow, v.sky, 0.0)],
                uv2,
            );
        }
        self.indices
            .extend(surface.indices.iter().map(|i| base + i));
    }

    /// Adds a grid of `rows` × `cols` quads; `at(s, a)` gives a vertex for
    /// the place `s` (0 at the top, 1 at the foot) and `a` (-1 to 1 across).
    fn add_grid(
        &mut self,
        rows: usize,
        cols: usize,
        mut at: impl FnMut(f32, f32) -> ([f32; 3], [f32; 3], [f32; 4], [f32; 2], [f32; 2]),
    ) {
        let base = self.positions.len() as u32;
        for r in 0..=rows {
            let s = r as f32 / rows as f32;
            for k in 0..=cols {
                let a = k as f32 / cols as f32 * 2.0 - 1.0;
                let (p, n, c, uv, uv2) = at(s, a);
                self.vertex(p, n, c, uv, uv2);
            }
        }
        let w = (cols + 1) as u32;
        for r in 0..rows as u32 {
            for k in 0..cols as u32 {
                let a = base + r * w + k;
                let b = a + w;
                self.indices
                    .extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }

    /// Adds a fall: a curved, thick sheet over an edge, or a column down a
    /// sinkhole, with a splash and a skirt of spray at its foot.
    /// `rock` gives the rock value of a point (below 0 in the air) and
    /// `floor` the cave floor near a point at the foot.
    fn add_fall(
        &mut self,
        f: &CaveFall,
        rock: impl Fn([f32; 3]) -> f32,
        floor: impl Fn([f32; 3]) -> Option<f32>,
    ) {
        let lin = srgb_to_linear(f.colour);
        let dark = [lin[0] * 0.55, lin[1] * 0.55, lin[2] * 0.55];
        let glow = f.look.glows();
        let h = f.height_m().max(0.5);
        let half = (f.width_m * 0.5).max(0.3);
        let rows = ((h / 0.8).ceil() as usize).clamp(6, 100);
        let sky_at = |s: f32| f.sky[0] + (f.sky[1] - f.sky[0]) * s;
        let key = (f.top[0] * 3.0) as i32 ^ ((f.top[2] * 3.0) as i32).rotate_left(11);
        // Seeded ribs along the flow: each column of the water bulges a
        // little out or in, so the sheet has folds, not a flat face.
        let rib = |a: f32| -> f32 {
            let x = (a + 1.0) * 4.0;
            let i = x.floor();
            let t = x - i;
            let r0 = crate::noise::hash01(i as i32, key, 0x000F_A115) - 0.5;
            let r1 = crate::noise::hash01(i as i32 + 1, key, 0x000F_A115) - 0.5;
            let t = t * t * (3.0 - 2.0 * t);
            r0 + (r1 - r0) * t
        };
        let (fx, fz);
        if f.source == FallSource::Sink {
            // A round column, and a thin shell of spray around it.
            let core = half.max(0.45);
            (fx, fz) = (f.bottom[0], f.bottom[2]);
            for (shell, colour) in [(1.0f32, lin), (1.8, lin)] {
                let mist = shell > 1.0;
                self.add_grid(rows, 10, |s, a| {
                    let ang = (a + 1.0) * std::f32::consts::PI;
                    let (sn, cs) = crate::detmath::sin_cos(ang);
                    let rad = core * shell * (1.0 + 0.6 * s) * (1.0 + 0.25 * rib(a));
                    let y = f.top[1] - h * s;
                    (
                        [fx + cs * rad, y, fz + sn * rad],
                        [cs, 0.0, sn],
                        [colour[0], colour[1], colour[2], rad / 8.0],
                        [
                            s,
                            flags(
                                if mist { 0.5 } else { 0.0 },
                                glow,
                                sky_at(s),
                                CAVE_FALL_FLAG,
                            ),
                        ],
                        [a * rad * std::f32::consts::PI, h * s],
                    )
                });
            }
        } else {
            // A sheet that leaves the lip and falls in an arc. It bows out
            // in the middle (water piles up where the lip is lowest), its
            // ends curl back to the rock, and it widens as it falls. A
            // darker back layer gives it body.
            let d = f.dir;
            let side = [-d[1], d[0]];
            let (reach, bow) = f.reach_m();
            let thick = (0.25 + half * 0.12).min(0.9);
            let spread = |s: f32| match f.source {
                FallSource::River => 1.0 + 0.12 * s,
                _ => 1.0 + 0.5 * s + 0.9 * s * s * s,
            };
            // The front of the sheet at a place, moved out by `more`.
            let at = |s: f32, a: f32, more: f32| -> [f32; 3] {
                // It spreads and breaks up near the foot.
                let wide = half * spread(s);
                let curl = a * a * a * a;
                let out = 0.2 + more + reach * s.sqrt() + bow * (1.0 - a * a) - curl * bow * 0.8
                    + rib(a) * thick * (0.5 + s);
                [
                    f.top[0] + d[0] * out + side[0] * wide * a,
                    f.top[1] - h * s,
                    f.top[2] + d[1] * out + side[1] * wide * a,
                ]
            };
            const COLS: usize = 12;
            // The lip is no straight line: the water comes over the ledge where
            // the rock is, a little higher or lower for each column.
            let lip: Vec<f32> = (0..=COLS)
                .map(|k| {
                    let a = half * (k as f32 / COLS as f32 * 2.0 - 1.0);
                    let back = |m: f32| {
                        let x = f.top[0] - d[0] * m + side[0] * a;
                        floor([x, f.top[1], f.top[2] - d[1] * m + side[1] * a])
                    };
                    let high = back(0.4).or_else(|| back(1.0));
                    high.map_or(0.0, |y| (y + 0.1 - f.top[1]).clamp(-LIP_M, LIP_M))
                })
                .collect();
            let lip = |k: usize| {
                if f.source == FallSource::River {
                    return 0.0;
                }
                let (l, n) = (lip[k.saturating_sub(1)], lip[(k + 1).min(COLS)]);
                0.25 * l + 0.5 * lip[k] + 0.25 * n
            };
            // The floor is not flat, and a pool can be smaller than the foot. The
            // sheet goes on under both, if not its foot is a straight line in the
            // air (seeded 404).
            let long = 1.0 + FOOT_UNDER_M / h;
            let push = over_the_rock(rows, COLS, |s, a, more| {
                rock(at((s * long).min(1.0), a, more))
            });
            // A river comes over the rock of its lip before it falls: the sheet
            // starts this far back. (The water ended over the lip, and the fall
            // started under it, with bare rock between the two.)
            let back = match f.source {
                FallSource::River => OVER_LIP_M,
                _ => 0.0,
            };
            if back > 0.0 {
                self.add_grid(4, COLS, |t, a| {
                    let k = ((a + 1.0) * 0.5 * COLS as f32).round() as usize;
                    let end = at(0.0, a, push[k]);
                    let m = back * (1.0 - t);
                    let wide = half * (0.75 + 0.25 * t);
                    let x = end[0] - d[0] * m - side[0] * (half - wide) * a;
                    let z = end[2] - d[1] * m - side[1] * (half - wide) * a;
                    // (Just under the water that it comes from.)
                    let y = end[1] - 0.03 * (1.0 - t);
                    (
                        [x, y, z],
                        [0.4 * d[0], 0.9, 0.4 * d[1]],
                        [lin[0], lin[1], lin[2], half / 8.0],
                        [
                            t * back / (h + back),
                            flags(0.0, glow, sky_at(0.0), CAVE_FALL_FLAG),
                        ],
                        [a * half, t * back],
                    )
                });
            }
            for (layer, colour) in [(0.0f32, dark), (1.0, lin)] {
                self.add_grid(rows, COLS, |s, a| {
                    let (r, k) = (s * rows as f32, (a + 1.0) * 0.5 * COLS as f32);
                    let push = push[r.round() as usize * (COLS + 1) + k.round() as usize];
                    let s = s * long;
                    let wide = half * spread(s);
                    let mut p = at(s, a, push - (1.0 - layer) * thick);
                    p[1] += lip(k.round() as usize) * (1.0 - s * h / 3.0).max(0.0);
                    // The normal turns with the bow, so the light rolls
                    // across the sheet.
                    let n = [d[0] - side[0] * a * 0.7, 0.0, d[1] - side[1] * a * 0.7];
                    (
                        p,
                        n,
                        [colour[0], colour[1], colour[2], wide / 8.0],
                        [
                            (h * s + back) / (h + back),
                            flags(0.0, glow, sky_at(s), CAVE_FALL_FLAG),
                        ],
                        [a * wide, h * s + back],
                    )
                });
            }
            // The splash is where the sheet lands, past the rock.
            let row = (rows as f32 / long).round() as usize;
            let out = 0.2 + reach + bow + push[row * (COLS + 1) + COLS / 2];
            fx = f.top[0] + d[0] * out;
            fz = f.top[2] + d[1] * out;
        }
        // The splash: a disc of foam at the foot. It is flat on a pool. On a
        // dry floor it follows the rock, or the rock cuts it with hard edges.
        let river = f.source == FallSource::River;
        let rad = match river {
            true => half + 0.9 + 0.15 * h,
            false => half * 2.0 + 1.0 + (h * 0.05).min(3.0),
        };
        let y = f.bottom[1] + 0.05;
        let rings = SPLASH_RINGS;
        let seg = 24u32;
        let mut spot = |r: f32, sn: f32, cs: f32| {
            let (x, z) = (fx + cs * r * rad, fz + sn * r * rad);
            // Foam does not lie on a slope: it fades where the floor goes
            // up or down from the foot.
            // On a pool it is flat, up to where the floor comes out of the water.
            let wet = f.pool.is_some() || river;
            let under = floor([x, f.bottom[1], z]);
            let (at, r) = match under {
                Some(v) if !wet || v + SPLASH_LIFT_M > y => {
                    // (Between the walls of a river it does not climb up them.)
                    let slope = if river { 0.35 } else { SPLASH_SLOPE_M };
                    let off = (v - f.bottom[1]).abs() / slope;
                    (v + SPLASH_LIFT_M, r.max(off.min(1.0)))
                }
                _ if wet => (y, r),
                _ => (y, 1.0),
            };
            self.vertex(
                [x, at, z],
                [0.0, 1.0, 0.0],
                [lin[0], lin[1], lin[2], rad / 8.0],
                [rad, flags(0.0, glow, f.sky[1], CAVE_SPLASH_FLAG)],
                [cs * r, sn * r],
            )
        };
        let centre = spot(0.0, 0.0, 0.0);
        for ring in 1..=rings {
            for k in 0..seg {
                let a = k as f32 / seg as f32;
                let (sn, cs) = crate::detmath::sin_cos(a * std::f32::consts::TAU);
                spot(ring as f32 / rings as f32, sn, cs);
            }
        }
        for k in 0..seg {
            let n = (k + 1) % seg;
            let first = centre + 1;
            self.indices
                .extend_from_slice(&[centre, first + n, first + k]);
            for ring in 1..rings {
                let (i, o) = (first + (ring - 1) * seg, first + ring * seg);
                self.indices
                    .extend_from_slice(&[i + k, o + n, o + k, i + k, i + n, o + n]);
            }
        }
        // A skirt of spray that rises from the foot and thins out upward.
        let mist_h = if river {
            0.5 + 0.25 * h
        } else {
            (1.5 + h * 0.14).min(9.0)
        };
        let mist_r = rad * 0.8;
        self.add_grid(3, 16, |s, a| {
            let ang = (a + 1.0) * std::f32::consts::PI;
            let (sn, cs) = crate::detmath::sin_cos(ang);
            // s = 0 at the top of the skirt: it is wider there.
            let r = mist_r * (0.7 + 0.5 * (1.0 - s));
            (
                [fx + cs * r, y + mist_h * (1.0 - s), fz + sn * r],
                [cs, 0.0, sn],
                [lin[0], lin[1], lin[2], r / 8.0],
                [1.0 - s, flags(0.0, glow, f.sky[1], CAVE_MIST_FLAG)],
                [a, mist_h * (1.0 - s)],
            )
        });
    }

    fn finish(&mut self) {
        if self.positions.is_empty() {
            return;
        }
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        self.centre = [
            (lo[0] + hi[0]) * 0.5,
            (lo[1] + hi[1]) * 0.5,
            (lo[2] + hi[2]) * 0.5,
        ];
        let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        self.radius = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() * 0.5;
    }
}

impl CaveWater {
    /// The surface of each body, in the order of [`CaveWater::bodies`].
    pub fn surfaces(&self, caves: &Caves, ground: &HeightMap) -> Vec<Surface> {
        self.bodies
            .par_iter()
            .map(|b| cave_shore::surface(b, caves, ground, self.cell_m))
            .collect()
    }

    /// Makes one mesh for each body, and one for the falls of each cave system.
    /// Small meshes let the game leave out all water that is not in view.
    pub fn meshes(&self, caves: &Caves, ground: &HeightMap) -> Vec<CaveWaterMesh> {
        let new = |system: usize| CaveWaterMesh {
            system,
            ..Default::default()
        };
        let mut out: Vec<CaveWaterMesh> = Vec::new();
        for (b, s) in self.bodies.iter().zip(self.surfaces(caves, ground)) {
            let mut m = new(b.system);
            m.add_body(b, &s);
            out.extend(m.in_tiles(b, self.cell_m));
        }
        let floor = |p: [f32; 3]| splash_floor(caves, ground, p);
        for falls in self.falls.chunk_by(|a, b| a.system == b.system) {
            let mut m = new(falls[0].system);
            m.in_day = falls.iter().any(|f| f.sky.iter().any(|s| *s > 0.01));
            for f in falls {
                m.add_fall(&f.on_the_floor(floor), |p| caves.cave_value(p), floor);
            }
            out.push(m);
        }
        out.retain(|m| !m.positions.is_empty());
        for m in &mut out {
            m.finish();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::game_zone;

    #[test]
    fn a_sheet_runs_over_the_rock_below_its_lip() {
        // A step of rock, 2 m out, from the middle of the fall to the foot.
        let rock = |s: f32, _a: f32, more: f32| if s > 0.5 { 2.0 - more } else { -1.0 };
        let (rows, cols) = (20, 12);
        let push = over_the_rock(rows, cols, rock);
        for r in 0..=rows {
            let s = r as f32 / rows as f32;
            for k in 0..=cols {
                let m = push[r * (cols + 1) + k];
                assert!(rock(s, 0.0, m) < 0.0, "row {r}, column {k}: {m} m");
            }
        }
        // A free fall does not move, and a wall with no way out neither.
        for value in [-1.0, 1.0] {
            let push = over_the_rock(rows, cols, |_, _, _| value);
            assert!(push.iter().all(|m| *m == 0.0));
        }
    }

    fn water(seed: u32) -> (crate::fingerprint::GameZone, CaveWater) {
        let g = game_zone(seed);
        let w = CaveWater::generate(&g.caves, &g.zone.heights, &CaveWaterParams::default());
        (g, w)
    }

    #[test]
    fn same_caves_give_the_same_water() {
        let (g, a) = water(7);
        let b = CaveWater::generate(&g.caves, &g.zone.heights, &CaveWaterParams::default());
        assert_eq!(a.checksum(), b.checksum());
        assert!(!a.bodies.is_empty(), "seed 7 has cave water");
    }

    #[test]
    fn no_water_at_landings_or_mouths_and_pools_have_banks() {
        let p = CaveWaterParams::default();
        for seed in [7, 42] {
            let (g, w) = water(seed);
            for b in &w.bodies {
                for (c, cell) in b.cells.iter().filter(|c| c.1.wet) {
                    let (x, z) = (c.0 as f32 * w.cell_m, c.1 as f32 * w.cell_m);
                    for beam in &g.caves.beams {
                        let d = (x - beam.top[0]).hypot(z - beam.top[2]);
                        assert!(
                            d >= beam.radius_m + p.landing_clear_m - 1.0,
                            "seed {seed}: body {} is {d:.1} m from a landing",
                            b.number
                        );
                    }
                    for m in g.caves.mouths() {
                        let d = (x - m.pos[0]).hypot(z - m.pos[2]);
                        assert!(
                            d >= m.radius_m + p.mouth_clear_m - 1.0,
                            "seed {seed}: body {} is {d:.1} m from a mouth",
                            b.number
                        );
                    }
                    assert!(cell.level > cell.floor, "water over its floor");
                    // The cell is under the ground (in a cave).
                    assert!(cell.level < g.zone.heights.sample_world(x, z));
                }
                if b.kind == CaveWaterKind::Pool && b.max_depth_m > 0.35 {
                    let banks = b
                        .cells
                        .iter()
                        .filter(|c| {
                            !c.1.wet && c.1.floor.is_finite() && c.1.floor - b.level <= p.bank_max_m
                        })
                        .count();
                    assert!(
                        banks >= 3,
                        "seed {seed}: pool {} has {banks} low banks",
                        b.number
                    );
                }
            }
        }
    }

    #[test]
    fn streams_run_down_and_the_lookup_finds_the_water() {
        let (_, w) = water(42);
        let mut streams = 0;
        for b in &w.bodies {
            if b.kind == CaveWaterKind::Stream {
                streams += 1;
                for pair in b.line.windows(2) {
                    assert!(pair[1][1] <= pair[0][1] + 1e-4, "a stream never rises");
                }
            }
            let (c, cell) = b.cells.iter().find(|c| c.1.wet).expect("a wet cell");
            let (x, z) = (c.0 as f32 * w.cell_m, c.1 as f32 * w.cell_m);
            let here = w
                .at(x, cell.level - 0.05, z, 1.5)
                .expect("water at a wet cell");
            assert!(here.depth > 0.0);
            assert!(
                w.at(x, cell.level + 3.0, z, 1.5).is_none(),
                "nothing high above"
            );
        }
        assert!(streams > 0, "seed 42 has streams");
    }
}

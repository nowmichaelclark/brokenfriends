//! Still water: lakes and ponds from the basin records (S-160,
//! `plan/demo-2.md`, "Water bodies"). The rivers (S-162) are in
//! `rivers.rs`; their bodies are in the same list, after the still water.
//!
//! The drainage step (`drainage.rs`) gives a record for each closed
//! basin. A deep basin becomes a lake with a seeded level. Some shallow
//! basins keep their hollow and become ponds. Each body gets a seeded
//! look: a kind, a deep colour, a clarity, a viscosity, a density and a
//! temperature. The same seed always gives the same bodies.
//!
//! The level of a body is checked on the full grid. A small window
//! around the basin is filled (priority flood), so the water never
//! leaks through a gap that the coarse drainage grid did not see.

use crate::drainage::{fill_basins, Basin};
use crate::heightmap::HeightMap;
use crate::noise::hash01;
use crate::recipe::{value, Dial, Dials, Draw, Knob};
pub use crate::rivers::{RiverCell, RiverEdge, RiverStep};
use std::collections::VecDeque;

/// The settings of the water bodies. Lengths are in metres.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterParams {
    /// The lowest seeded fill part of a lake (0 to 1). The level is
    /// `floor + part * (spill - floor)`.
    pub lake_part_min: f32,
    /// The chance that a lake is full (part 1), so it spills at its
    /// spill cell. The other lakes get a part from `lake_part_min` to 1.
    pub full_lake_chance: f32,
    /// The part of the bodies with cloudy water that are clear instead: on a
    /// bare world the shape of the ground goes on under the water (0: none).
    pub clear_part: f32,
    /// The highest seeded fill part of a lake that is not full.
    pub lake_part_max: f32,
    /// The part of the deep basins that hold no lake: the water sinks into the
    /// rock (`landform/mod.rs`).
    pub dry_chance: f32,
    /// The drainage cells (sorted) whose basin has a low lake: the round holes
    /// (`holes.rs`). `generate` fills it.
    pub low_lakes: Vec<u32>,
    /// The cells whose basins hold no water, sorted: the bowls with lava.
    pub no_lakes: Vec<u32>,
    /// The lakes that a place of the land asks for (`landform/places.rs`): the
    /// floor cell of the basin and the part of it that the water fills, sorted.
    pub stands: Vec<(u32, f32)>,
    /// The part of the shallow basins that keep their hollow and become
    /// ponds (0 to 1).
    pub pond_part: f32,
    /// A shallow basin must be this deep to become a pond.
    pub pond_min_depth_m: f32,
    /// A shallow basin must have this area to become a pond, in square
    /// metres.
    pub pond_min_area_m2: f32,
    /// A pond is this much lower than its spill height, at least.
    pub pond_drop_min_m: f32,
    /// A pond is this much lower than its spill height, at most.
    pub pond_drop_max_m: f32,
    /// A body with less water than this at its deepest place is left out.
    pub min_depth_m: f32,
    /// A body with less area than this is left out, in square metres.
    pub min_area_m2: f32,
    /// The ground is damp up to this height above the water level.
    pub damp_height_m: f32,
    /// A riverbed has water if its wet area is more than this, in square
    /// metres (S-162). The wet area does not count the rain that a closed
    /// lake keeps.
    pub wet_min_area_m2: f32,
    /// The lowest seeded part of the bed depth that a river fills (0 to 1).
    pub river_part_min: f32,
    /// The highest seeded part of the bed depth that a river fills.
    pub river_part_max: f32,
    /// A river stays this much below the lowest bank next to it, in
    /// metres. Thus the water never stands above the ground beside it.
    pub bank_margin_m: f32,
    /// A drop of more than this from one river cell to the next is a
    /// rapid, in metres.
    pub rapid_drop_m: f32,
    /// A drop of more than this is a waterfall, in metres (S-165 draws it).
    pub fall_drop_m: f32,
    /// A drop steeper than this (rise divided by run, 1 is 45 degrees) is
    /// a waterfall.
    pub fall_slope: f32,
    /// Two falls of one river join into one fall when every step between
    /// them is a rapid at least this steep (rise divided by run). A steep
    /// reach of short falls and cascades was a patchwork of small
    /// curtains and white quads; now it is one curtain.
    pub fall_join_slope: f32,
    /// Up to this many river cells (2 m each) of gentle water between two
    /// drops are a pool of one fall.
    pub fall_gap_cells: usize,
    /// The tall fall of a zone is at least this high, in metres (S-165).
    pub tall_fall_m: f32,
    /// The wide fall of a zone is at least this wide, in metres: the
    /// widest fall of the zone (`fall_shape.rs` gives each fall a width).
    pub wide_fall_m: f32,
    /// The wide fall is the best fall that is at least this high, in
    /// metres.
    pub wide_min_height_m: f32,
    /// The slowest river flow, in metres each second.
    pub flow_min_mps: f32,
    /// The flow gets this much faster for each unit of the square root
    /// of the slope of the water surface.
    pub flow_slope_k: f32,
    /// The fastest river flow, in metres each second.
    pub flow_max_mps: f32,
    /// A river with fewer coarse cells than this is left out.
    pub river_min_cells: u32,
    /// The shape of the river channels (`channel.rs`).
    pub channel: crate::channel::ChannelParams,
    /// The looks of a mineral world (`mineral_water.rs`).
    pub mineral: Option<crate::mineral_water::MineralWater>,
    /// The most hot lakes with rings of colour (`hot_lakes.rs`).
    pub hot_lakes: u32,
}

impl Default for WaterParams {
    fn default() -> Self {
        Self {
            lake_part_min: 0.2,
            full_lake_chance: 0.25,
            clear_part: 0.0,
            lake_part_max: 1.0,
            dry_chance: 0.0,
            low_lakes: Vec::new(),
            no_lakes: Vec::new(),
            stands: Vec::new(),
            pond_part: 0.3,
            pond_min_depth_m: 0.6,
            pond_min_area_m2: 60.0,
            pond_drop_min_m: 0.1,
            pond_drop_max_m: 0.5,
            min_depth_m: 0.3,
            min_area_m2: 25.0,
            damp_height_m: 0.6,
            wet_min_area_m2: 50_000.0,
            river_part_min: 0.4,
            river_part_max: 0.8,
            bank_margin_m: 0.1,
            rapid_drop_m: 0.5,
            fall_drop_m: 2.5,
            fall_slope: 1.0,
            fall_join_slope: 0.45,
            fall_gap_cells: 7,
            tall_fall_m: 40.0,
            wide_fall_m: 30.0,
            wide_min_height_m: 3.0,
            flow_min_mps: 0.3,
            flow_slope_k: 6.0,
            flow_max_mps: 3.5,
            river_min_cells: 6,
            channel: crate::channel::ChannelParams::default(),
            mineral: None,
            hot_lakes: 0,
        }
    }
}

/// The kind of a water body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterKind {
    /// Water in a deep basin.
    Lake,
    /// Water in a shallow hollow.
    Pond,
    /// One river system: a tree of riverbeds with water (S-162).
    River,
}

impl WaterKind {
    pub fn name(self) -> &'static str {
        match self {
            WaterKind::Lake => "lake",
            WaterKind::Pond => "pond",
            WaterKind::River => "river",
        }
    }
}

/// The look of a water body (`demo-2.md`, "Look kinds", assumed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    ClearSpring,
    SiltyBrown,
    MilkyAlkaline,
    RustOrange,
    GreenAlgae,
    GreyMud,
    BlackTar,
    /// Water that glows by itself, as if it is full of bioluminescent
    /// life (Mikey, 2026-12-19: "some that look more bioluminescent").
    Glow,
    /// The looks from here on come only in mineral worlds
    /// (`mineral_water.rs`). Brine, pink from the small things in it.
    PinkBrine,
    /// Hot acid with much iron.
    AcidYellow,
    /// Milky turquoise, as in the crater of a volcano.
    CraterBlue,
    /// Clear blue water on copper ore.
    CopperBlue,
    /// Thin black oil: dark as tar, but the bear swims in it as in water.
    DarkOil,
    /// Clear water with a metal in it, in its colour (`chemistry.rs`).
    Solution([u8; 3]),
    /// The same, with fine grains that make it cloudy.
    Cloud([u8; 3]),
}

/// All looks of the plain world, in the order of the weight tables.
pub const LOOKS: [Look; 8] = [
    Look::ClearSpring,
    Look::SiltyBrown,
    Look::MilkyAlkaline,
    Look::RustOrange,
    Look::GreenAlgae,
    Look::GreyMud,
    Look::BlackTar,
    Look::Glow,
];

impl Look {
    pub fn name(self) -> &'static str {
        match self {
            Look::ClearSpring => "clear_spring",
            Look::SiltyBrown => "silty_brown",
            Look::MilkyAlkaline => "milky_alkaline",
            Look::RustOrange => "rust_orange",
            Look::GreenAlgae => "green_algae",
            Look::GreyMud => "grey_mud",
            Look::BlackTar => "black_tar",
            Look::Glow => "glow",
            Look::PinkBrine => "pink_brine",
            Look::AcidYellow => "acid_yellow",
            Look::CraterBlue => "crater_blue",
            Look::CopperBlue => "copper_blue",
            Look::DarkOil => "dark_oil",
            Look::Solution(_) => "solution",
            Look::Cloud(_) => "cloud",
        }
    }

    /// A number of its own for each look, for the checksums.
    pub(crate) fn number(self) -> u32 {
        let rgb = |c: [u8; 3]| u32::from_be_bytes([0, c[0], c[1], c[2]]);
        match self {
            Look::PinkBrine => 8,
            Look::AcidYellow => 9,
            Look::CraterBlue => 10,
            Look::CopperBlue => 11,
            Look::DarkOil => 12,
            Look::Solution(c) => 0x0100_0000 + rgb(c),
            Look::Cloud(c) => 0x0200_0000 + rgb(c),
            plain => LOOKS.iter().position(|l| *l == plain).unwrap_or(0) as u32,
        }
    }

    /// True for a look that glows by itself (the shaders add its colour
    /// as light).
    pub fn glows(self) -> bool {
        self == Look::Glow
    }

    /// The viscosity of the look, from 0 (water) to 1.
    pub fn viscosity(self) -> f32 {
        match self {
            Look::ClearSpring => 0.0,
            Look::SiltyBrown => 0.1,
            Look::MilkyAlkaline => 0.15,
            Look::RustOrange => 0.2,
            Look::GreenAlgae => 0.3,
            Look::GreyMud => 0.6,
            Look::BlackTar => 0.85,
            Look::Glow => 0.05,
            Look::PinkBrine => 0.15,
            Look::AcidYellow | Look::CraterBlue | Look::DarkOil => 0.1,
            Look::CopperBlue | Look::Solution(_) => 0.0,
            Look::Cloud(_) => 0.1,
        }
    }

    /// The deep colour (sRGB, 0 to 1).
    pub(crate) fn colour(self) -> [f32; 3] {
        match self {
            Look::ClearSpring => [0.10, 0.36, 0.40],
            Look::SiltyBrown => [0.36, 0.27, 0.15],
            Look::MilkyAlkaline => [0.66, 0.74, 0.68],
            Look::RustOrange => [0.62, 0.30, 0.12],
            Look::GreenAlgae => [0.26, 0.38, 0.12],
            Look::GreyMud => [0.40, 0.37, 0.33],
            Look::BlackTar => [0.06, 0.05, 0.045],
            Look::Glow => [0.12, 0.78, 0.66],
            Look::PinkBrine => [0.74, 0.34, 0.40],
            Look::AcidYellow => [0.62, 0.64, 0.14],
            Look::CraterBlue => [0.30, 0.66, 0.66],
            Look::CopperBlue => [0.05, 0.34, 0.60],
            Look::DarkOil => [0.075, 0.055, 0.04],
            Look::Solution(c) | Look::Cloud(c) => c.map(|v| f32::from(v) / 255.0),
        }
    }

    /// The range of the clarity: the depth in metres at which the water
    /// hides about 63% of the ground below it.
    pub(crate) fn clarity(self) -> (f32, f32) {
        match self {
            Look::ClearSpring => (4.0, 8.0),
            Look::SiltyBrown => (0.4, 1.0),
            Look::MilkyAlkaline => (0.3, 0.8),
            Look::RustOrange => (0.5, 1.2),
            Look::GreenAlgae => (0.6, 1.5),
            Look::GreyMud => (0.2, 0.3),
            Look::BlackTar => (0.2, 0.2),
            Look::Glow => (1.0, 2.5),
            Look::PinkBrine => (0.5, 1.4),
            Look::AcidYellow => (0.5, 1.2),
            Look::CraterBlue => (0.4, 1.0),
            Look::CopperBlue => (1.5, 3.5),
            Look::DarkOil => (0.3, 0.6),
            Look::Solution(_) => (1.2, 3.2),
            Look::Cloud(_) => (0.4, 1.0),
        }
    }

    /// The range of the density (1 is water).
    pub(crate) fn density(self) -> (f32, f32) {
        match self {
            Look::GreyMud => (1.3, 1.6),
            Look::BlackTar => (1.15, 1.35),
            Look::MilkyAlkaline => (1.05, 1.15),
            // Strong brine carries a body high.
            Look::PinkBrine => (1.15, 1.22),
            _ => (1.0, 1.05),
        }
    }
}

/// One lake, pond or river system.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterBody {
    /// The number of the body. The lakes and ponds are numbered in the
    /// order of their spill cells. The rivers come after them, in the
    /// order of their mouths.
    pub number: u32,
    pub kind: WaterKind,
    /// The height of the water surface in metres. A river has a level
    /// for each cell (`Water::level_at_sample`); this is the level at
    /// its mouth, the lowest one.
    pub level: f32,
    /// The spill height of the basin in metres. For a river: the highest
    /// level (at its sources).
    pub spill: f32,
    /// The sample where water leaves the basin (x, z). For a river: its
    /// mouth.
    pub spill_sample: (u32, u32),
    /// The deepest sample (x, z).
    pub deepest_sample: (u32, u32),
    /// The first sample of the box around the wet samples (x, z).
    pub min: (u32, u32),
    /// The last sample of the box around the wet samples (x, z).
    pub max: (u32, u32),
    /// The number of wet samples.
    pub wet_samples: u32,
    /// The area of the water in square metres.
    pub area_m2: f32,
    /// The largest depth of the water in metres.
    pub max_depth_m: f32,
    /// The part of the basin that is filled (1: the lake spills). For a
    /// river: the seeded part of the bed depth.
    pub fill_part: f32,
    pub look: Look,
    /// The colour of deep water (sRGB, 0 to 1).
    pub deep_colour: [f32; 3],
    /// The depth in metres at which the water hides about 63% of the
    /// ground below it (0.2 to 8 m).
    pub clarity_m: f32,
    /// From 0 (water) to 1 (thick tar).
    pub viscosity: f32,
    /// 1.0 to 1.6. A dense body holds the bear higher.
    pub density: f32,
    /// From 0 (cold) to 1 (hot). Above 0.7 the water steams (later).
    pub temperature: f32,
    /// The mean flow speed in metres each second (0 for still water).
    pub flow_mps: f32,
}

/// All water of a zone: the lakes, the ponds and the rivers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    /// The number of samples on each side of the zone.
    pub size: usize,
    /// The distance between two samples in metres.
    pub spacing: f32,
    /// The bodies, in the order of their numbers.
    pub bodies: Vec<WaterBody>,
    /// The terraces of hot springs (`terraces.rs`). Their pools are ponds.
    pub terraces: Vec<crate::terraces::Terrace>,
    /// The numbers of the hot lakes (`hot_lakes.rs`).
    pub hot: Vec<u32>,
    /// The cones of the lava flows (x, y, z): smoke stands over them
    /// (`lava.rs`).
    pub vents: Vec<[f32; 3]>,
    /// Where a dust devil can dance (x, y, z), and how high it is (`dunes.rs`).
    pub devils: Vec<[f32; 4]>,
    /// The colour of its dust.
    pub dust: [f32; 3],
    /// For each sample: 0 if dry, else the index of the body plus 1.
    /// It is empty if the zone has no water.
    pub owner: Vec<u16>,
    /// The ground is damp up to this height above the water level.
    pub damp_height_m: f32,
    /// The coarse cells of the rivers that have water (S-162), in the
    /// order of their cell indexes.
    pub river_cells: Vec<RiverCell>,
    /// The wet samples of the rivers (`z * size + x`), from low to high.
    pub river_samples: Vec<u32>,
    /// For each item of `river_samples`: its index in `river_cells`.
    pub river_sample_cell: Vec<u32>,
    /// For each item of `river_samples`: the level of the water there
    /// (S-248). It goes down the river between the levels of the cells.
    pub river_sample_level: Vec<f32>,
    /// For each item of `river_samples`: the flow in m/s (x, z) and the
    /// foam from 0 to 1.
    pub river_sample_flow: Vec<[f32; 2]>,
    pub river_sample_foam: Vec<f32>,
    /// For each item of `river_samples`: under or beside the curtain of a
    /// fall. The curtain draws the water there, not the river.
    pub river_sample_fall: Vec<bool>,
    /// The samples (sorted) where a river reaches past its line at the lip
    /// or the foot of a fall. The mesh cuts the sheet on the line there.
    pub river_meet: Vec<u32>,
    /// The dry samples beside the rivers, from low to high, with the level
    /// that the river has there. The shore is between them and the wet
    /// samples.
    pub river_edge: Vec<RiverEdge>,
    /// The rapids and the waterfalls of the rivers.
    pub river_steps: Vec<RiverStep>,
    /// The waterfalls: the fall steps of the rivers, joined (S-165).
    pub falls: Vec<crate::waterfalls::Waterfall>,
}

/// A dry sample beside water has its level at least this far under its
/// ground, in metres.
const DRY_UNDER_M: f32 = 0.02;

/// The water at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterHere<'a> {
    pub body: &'a WaterBody,
    /// The height of the water surface here, in metres.
    pub level: f32,
    /// The water level minus the ground height, in metres.
    pub depth: f32,
    /// The flow of the water in metres each second (x, z). Still water
    /// has none.
    pub flow: [f32; 2],
}

/// A seeded number from 0 to 1 for a body. `salt` selects which one.
pub(crate) fn rand(key: u32, seed: u32, salt: u32) -> f32 {
    hash01(
        key as i32,
        salt as i32,
        seed ^ 0x3A7E_2B00 ^ salt.wrapping_mul(0x9E37_79B9),
    )
}

/// Selects the shallow basins that keep their hollow and become ponds.
/// `river_cells` tells if a cell has a riverbed: a pond is not on a
/// river. Gives the index of each selected basin in `basins`.
pub fn choose_ponds(
    basins: &[Basin],
    cell_area_m2: f32,
    seed: u32,
    params: &WaterParams,
    river_cells: impl Fn(u32) -> bool,
) -> Vec<usize> {
    basins
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            !b.deep
                && b.pass == 0
                && b.depth >= params.pond_min_depth_m
                && b.cells.len() as f32 * cell_area_m2 >= params.pond_min_area_m2
                && !b.cells.iter().any(|&c| river_cells(c))
                && rand(b.spill_cell, seed, 1) < params.pond_part
        })
        .map(|(i, _)| i)
        .collect()
}

/// Gives the seeded fill part of the lake in a deep basin (0 to 1). A
/// lake with part 1 is full: it spills at its spill cell.
pub fn lake_part(basin: &Basin, seed: u32, params: &WaterParams) -> f32 {
    let key = basin.spill_cell;
    let own = params
        .stands
        .binary_search_by_key(&basin.floor_cell, |s| s.0);
    if let Ok(i) = own {
        return params.stands[i].1;
    }
    if params.no_lakes.binary_search(&basin.floor_cell).is_ok() {
        return 0.0;
    }
    if params.low_lakes.binary_search(&basin.floor_cell).is_ok() {
        return 0.25 + 0.2 * rand(key, seed, 3);
    }
    if params.dry_chance > 0.0 && rand(key, seed, 21) < params.dry_chance {
        return 0.0;
    }
    if rand(key, seed, 2) < params.full_lake_chance {
        1.0
    } else {
        let lo = params.lake_part_min.clamp(0.0, 1.0);
        lo + (params.lake_part_max - lo) * rand(key, seed, 3)
    }
}

/// A basin that can hold water, with the grid of the drainage step.
pub struct Candidate<'a> {
    pub basin: &'a Basin,
    pub kind: WaterKind,
}

/// One body before the bodies get their numbers.
struct Found {
    kind: WaterKind,
    level: f32,
    spill: f32,
    spill_sample: (u32, u32),
    deepest: (u32, u32),
    fill_part: f32,
    wet: Vec<u32>,
    max_depth: f32,
}

/// Makes the water bodies of a zone.
///
/// `heights` is the full grid. The basins are on the coarse grid of the
/// drainage step: each coarse cell is `step` samples.
pub fn make_water(
    heights: &HeightMap,
    candidates: &[Candidate],
    coarse_size: usize,
    step: usize,
    seed: u32,
    params: &WaterParams,
) -> Water {
    let size = heights.size;
    let spacing = heights.spacing;
    let to_sample = |c: u32| {
        let (cx, cz) = (c as usize % coarse_size, c as usize / coarse_size);
        ((cx * step).min(size - 1), (cz * step).min(size - 1))
    };

    let mut found: Vec<Found> = Vec::new();
    for cand in candidates {
        let b = cand.basin;
        let key = b.spill_cell;
        let (target, part) = match cand.kind {
            WaterKind::Lake => {
                let part = lake_part(b, seed, params);
                if part <= 0.0 {
                    continue;
                }
                (b.floor + part * (b.spill - b.floor), part)
            }
            WaterKind::Pond => {
                let drop = params.pond_drop_min_m
                    + (params.pond_drop_max_m - params.pond_drop_min_m) * rand(key, seed, 4);
                // A shallow pond keeps at least half of its depth.
                let drop = drop.min(b.depth * 0.5);
                (b.spill - drop, 1.0 - drop / b.depth.max(0.01))
            }
            // Rivers do not come from basins (`rivers.rs`).
            WaterKind::River => continue,
        };

        // The window: the box of the basin cells and a margin.
        let margin = 3 * step + 2;
        let (mut x0, mut z0, mut x1, mut z1) = (usize::MAX, usize::MAX, 0, 0);
        for &c in &b.cells {
            let (x, z) = to_sample(c);
            x0 = x0.min(x);
            z0 = z0.min(z);
            x1 = x1.max(x);
            z1 = z1.max(z);
        }
        let x0 = x0.saturating_sub(margin);
        let z0 = z0.saturating_sub(margin);
        let x1 = (x1 + margin).min(size - 1);
        let z1 = (z1 + margin).min(size - 1);
        let (w, h) = (x1 - x0 + 1, z1 - z0 + 1);
        if w < 3 || h < 3 {
            continue;
        }

        // The deepest sample near the floor cell of the basin.
        let (fx, fz) = to_sample(b.floor_cell);
        let mut deepest = (fx, fz);
        for z in fz.saturating_sub(step)..=(fz + step).min(size - 1) {
            for x in fx.saturating_sub(step)..=(fx + step).min(size - 1) {
                let here = heights.data[z * size + x];
                let best = heights.data[deepest.1 * size + deepest.0];
                if here < best {
                    deepest = (x, z);
                }
            }
        }

        // Fill the window on the full grid. Its border is the outlet.
        let n = w.max(h);
        let mut window = vec![f32::MAX; n * n];
        for z in 0..h {
            for x in 0..w {
                window[z * n + x] = heights.data[(z0 + z) * size + x0 + x];
            }
        }
        // `fill_basins` needs a square grid. The extra cells are very
        // high, so they are a wall; the border of the real window is
        // the outlet.
        let mut outlets = vec![false; n * n];
        for z in 0..h {
            for x in 0..w {
                if x == 0 || z == 0 || x == w - 1 || z == h - 1 {
                    outlets[z * n + x] = true;
                }
            }
        }
        for v in window.iter_mut() {
            if *v == f32::MAX {
                *v = 1.0e6;
            }
        }
        let filled = fill_basins(&window, n, 0.0, Some(&outlets));
        let local = (deepest.1 - z0) * n + (deepest.0 - x0);
        let full_spill = filled[local];
        let level = target.min(full_spill - 0.02);
        let ground = heights.data[deepest.1 * size + deepest.0];
        if level - ground < params.min_depth_m {
            continue;
        }

        // The wet samples: all samples below the level that join the
        // deepest sample.
        let mut seen = vec![false; w * h];
        let mut wet = Vec::new();
        let mut queue = VecDeque::new();
        seen[(deepest.1 - z0) * w + (deepest.0 - x0)] = true;
        queue.push_back(deepest);
        while let Some((x, z)) = queue.pop_front() {
            wet.push((z * size + x) as u32);
            let around = [
                (x.wrapping_sub(1), z),
                (x + 1, z),
                (x, z.wrapping_sub(1)),
                (x, z + 1),
            ];
            for (nx, nz) in around {
                if nx < x0 || nz < z0 || nx > x1 || nz > z1 {
                    continue;
                }
                let li = (nz - z0) * w + (nx - x0);
                if seen[li] || heights.data[nz * size + nx] >= level {
                    continue;
                }
                seen[li] = true;
                queue.push_back((nx, nz));
            }
        }
        let area = wet.len() as f32 * spacing * spacing;
        if area < params.min_area_m2 {
            continue;
        }
        wet.sort_unstable();
        found.push(Found {
            kind: cand.kind,
            level,
            spill: b.spill,
            spill_sample: {
                let (x, z) = to_sample(b.spill_cell);
                (x as u32, z as u32)
            },
            deepest: (deepest.0 as u32, deepest.1 as u32),
            fill_part: part,
            wet,
            max_depth: level - ground,
        });
    }

    // A body under the water of a higher body is left out. The higher
    // bodies claim their samples first.
    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_by(|&a, &b| {
        found[b]
            .level
            .total_cmp(&found[a].level)
            .then(found[a].spill_sample.cmp(&found[b].spill_sample))
            .then(found[a].wet[0].cmp(&found[b].wet[0]))
    });
    let mut claimed = vec![false; size * size];
    let mut keep = vec![false; found.len()];
    for i in order {
        if found[i].wet.iter().any(|&s| claimed[s as usize]) {
            continue;
        }
        for &s in &found[i].wet {
            claimed[s as usize] = true;
        }
        keep[i] = true;
    }
    let mut kept: Vec<Found> = found
        .into_iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(f, _)| f)
        .collect();
    let spill_index = |f: &Found| f.spill_sample.1 as usize * size + f.spill_sample.0 as usize;
    kept.sort_by(|a, b| {
        spill_index(a)
            .cmp(&spill_index(b))
            .then(a.wet[0].cmp(&b.wet[0]))
    });
    kept.truncate(u16::MAX as usize - 1);

    let mut owner = if kept.is_empty() {
        Vec::new()
    } else {
        vec![0u16; size * size]
    };
    let bodies = kept
        .into_iter()
        .enumerate()
        .map(|(number, f)| {
            let id = number as u16 + 1;
            let (mut min, mut max) = ((u32::MAX, u32::MAX), (0, 0));
            for &s in &f.wet {
                owner[s as usize] = id;
                let (x, z) = (s % size as u32, s / size as u32);
                min = (min.0.min(x), min.1.min(z));
                max = (max.0.max(x), max.1.max(z));
            }
            let key = spill_index(&f) as u32;
            let look = clear_up(
                pick_look(&f, spacing, key, seed),
                params.clear_part,
                key,
                seed,
            );
            let v = look_values(look, key, seed);
            WaterBody {
                number: number as u32,
                kind: f.kind,
                level: f.level,
                spill: f.spill,
                spill_sample: f.spill_sample,
                deepest_sample: f.deepest,
                min,
                max,
                wet_samples: f.wet.len() as u32,
                area_m2: f.wet.len() as f32 * spacing * spacing,
                max_depth_m: f.max_depth,
                fill_part: f.fill_part,
                look,
                deep_colour: v.deep_colour,
                clarity_m: v.clarity_m,
                viscosity: look.viscosity(),
                density: v.density,
                temperature: v.temperature,
                flow_mps: 0.0,
            }
        })
        .collect();
    Water {
        size,
        spacing,
        bodies,
        owner,
        damp_height_m: params.damp_height_m,
        ..Water::default()
    }
}

/// The seeded values of a look for one body.
pub(crate) struct LookValues {
    pub deep_colour: [f32; 3],
    pub clarity_m: f32,
    pub density: f32,
    pub temperature: f32,
}

/// Gives the seeded colour, clarity, density and temperature of a body.
/// `key` is the sample of the spill cell (or the mouth of a river).
pub(crate) fn look_values(look: Look, key: u32, seed: u32) -> LookValues {
    let colour = look.colour();
    let vary = |salt: u32| 0.92 + 0.16 * rand(key, seed, salt);
    let (c0, c1) = look.clarity();
    let (d0, d1) = look.density();
    let t = rand(key, seed, 14);
    LookValues {
        deep_colour: [
            (colour[0] * vary(10)).min(1.0),
            (colour[1] * vary(11)).min(1.0),
            (colour[2] * vary(12)).min(1.0),
        ],
        clarity_m: c0 + (c1 - c0) * rand(key, seed, 13),
        density: d0 + (d1 - d0) * rand(key, seed, 15),
        // Most water is cool. A few bodies are warm.
        temperature: t * t,
    }
}

/// Water less deep than this does not show (the shader fades it out).
const FILM_M: f32 = 0.12;
/// A film of water is a fault this far from the shore, in samples.
const FILM_FAR: u32 = 8;

/// Digs out the wide, flat shelves of the lakes and the ponds. Over a shelf
/// the water is a film of some centimetres that does not show: the lake
/// looked like dry ground with a shore line (seeded 62 at (-426, 811)). The
/// ground now goes down slowly from the shore.
pub(crate) fn deepen_shelves(water: &Water, heights: &mut HeightMap) {
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    // Few lakes have such a shelf: a sample of it has the same water on all
    // four sides.
    let far = FILM_FAR as usize;
    let mut films = vec![0u32; water.bodies.len()];
    for z in (far..n - far).step_by(3) {
        for x in (far..n - far).step_by(3) {
            let i = z * n + x;
            let id = water.owner[i];
            if id != 0
                && water.bodies[id as usize - 1].kind != WaterKind::River
                && water.bodies[id as usize - 1].level - heights.data[i] < FILM_M
                && [i - far, i + far, i - far * n, i + far * n]
                    .iter()
                    .all(|&j| water.owner[j] == id)
            {
                films[id as usize - 1] += 1;
            }
        }
    }
    for (b, _) in water.bodies.iter().zip(&films).filter(|(_, &f)| f > 0) {
        let id = b.number as u16 + 1;
        // The distance to the shore, in steps over the sides.
        let mut wet = Vec::new();
        for z in b.min.1 as usize..=b.max.1 as usize {
            for x in b.min.0 as usize..=b.max.0 as usize {
                if water.owner[z * n + x] == id {
                    wet.push(z * n + x);
                }
            }
        }
        let mut dist: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
        let around = |i: usize| [i.wrapping_sub(1), i + 1, i.wrapping_sub(n), i + n];
        let mut front: Vec<usize> = Vec::new();
        for &i in &wet {
            if around(i).iter().any(|&j| water.owner.get(j) != Some(&id)) {
                dist.insert(i, 0);
                front.push(i);
            }
        }
        let mut step = 0;
        while !front.is_empty() {
            step += 1;
            let mut next = Vec::new();
            for &i in &front {
                for j in around(i) {
                    if water.owner.get(j) == Some(&id) && !dist.contains_key(&j) {
                        dist.insert(j, step);
                        next.push(j);
                    }
                }
            }
            front = next;
        }
        for i in wet {
            let d = (dist.get(&i).copied().unwrap_or(0) as f32 - 2.0).max(0.0) * water.spacing;
            // A slope of 5%, and a hollow of half a metre in the middle.
            let deep = (0.05 * d).min(0.5);
            heights.data[i] = heights.data[i].min(b.level - deep);
        }
    }
}

/// Gives the still water of a sand land a clear shore. The wind made the ground
/// so flat that the depth grew by one centimetre in a metre: the water began to
/// show one sample too late. Now the ground goes down faster at the shore, which
/// stays where it is.
pub(crate) fn crisp_shores(water: &Water, heights: &mut HeightMap) {
    let n = water.size;
    if water.owner.len() != n * n || heights.data.len() != n * n {
        return;
    }
    for (h, id) in heights.data.iter_mut().zip(&water.owner) {
        let Some(b) = (*id as usize).checked_sub(1).map(|i| &water.bodies[i]) else {
            continue;
        };
        let deep = b.level - *h;
        if b.kind != WaterKind::River && deep > 0.0 {
            *h -= 0.4 * deep / (deep + 0.05);
        }
    }
}

/// Selects the look of a body from weights. The weights change with
/// the kind and the size of the body (`demo-2.md`, "Look kinds").
fn pick_look(f: &Found, spacing: f32, key: u32, seed: u32) -> Look {
    let area = f.wet.len() as f32 * spacing * spacing;
    // The order is the order of `LOOKS`: clear, silty, milky, rust,
    // algae, mud, tar, glow. Most water looks natural; a few bodies are
    // strange (assumed, question 1 in `demo-2.md`).
    let weights: [f32; 8] = match f.kind {
        // A very large lake is never mud or tar: it is the main water
        // of its part of the zone.
        WaterKind::Lake if area >= 20_000.0 => [2.0, 3.0, 2.5, 1.5, 0.6, 0.0, 0.0, 0.3],
        WaterKind::Lake if f.fill_part < 1.0 => [1.0, 2.0, 3.0, 1.5, 1.0, 0.5, 0.4, 0.4],
        WaterKind::Lake => [2.0, 3.0, 1.0, 1.5, 1.0, 0.3, 0.1, 0.4],
        WaterKind::Pond if f.max_depth < 1.0 => [0.8, 1.0, 0.5, 0.5, 2.0, 3.0, 0.3, 0.4],
        WaterKind::Pond if area < 400.0 => [3.0, 1.0, 0.5, 0.5, 2.5, 1.5, 0.2, 0.6],
        WaterKind::Pond => [2.0, 1.5, 1.0, 0.8, 3.0, 1.0, 0.2, 0.6],
        WaterKind::River => crate::rivers::RIVER_LOOK_WEIGHTS,
    };
    look_from_weights(&weights, key, seed)
}

/// Lets the mud settle in a part of the bodies.
pub(crate) fn clear_up(look: Look, part: f32, key: u32, seed: u32) -> Look {
    let cloudy = matches!(
        look,
        Look::SiltyBrown
            | Look::MilkyAlkaline
            | Look::RustOrange
            | Look::GreenAlgae
            | Look::GreyMud
    );
    if !cloudy || rand(key, seed, 77) >= part {
        look
    } else if rand(key, seed, 78) < 0.25 {
        Look::CopperBlue
    } else {
        Look::ClearSpring
    }
}

/// Selects a seeded look from weights in the order of `LOOKS`.
pub(crate) fn look_from_weights(weights: &[f32; 8], key: u32, seed: u32) -> Look {
    let total: f32 = weights.iter().sum();
    let mut r = rand(key, seed, 9) * total;
    for (look, &w) in LOOKS.iter().zip(weights) {
        if r < w {
            return *look;
        }
        r -= w;
    }
    LOOKS[0]
}

impl Water {
    /// Gives the body at a sample, if the sample is wet.
    pub fn body_at_sample(&self, x: usize, z: usize) -> Option<&WaterBody> {
        if self.owner.is_empty() || x >= self.size || z >= self.size {
            return None;
        }
        match self.owner[z * self.size + x] {
            0 => None,
            id => self.bodies.get(id as usize - 1),
        }
    }

    /// Gives the body at a world position (the nearest sample).
    pub fn body_at(&self, wx: f32, wz: f32) -> Option<&WaterBody> {
        if self.owner.is_empty() {
            return None;
        }
        let half = self.size as f32 * 0.5;
        let index = |w: f32| (w / self.spacing + half).round();
        let (x, z) = (index(wx), index(wz));
        if x < 0.0 || z < 0.0 {
            return None;
        }
        self.body_at_sample(x as usize, z as usize)
    }

    /// Gives the water at a world position, with the depth from the
    /// ground of `heights`. A place with no water gives `None`.
    ///
    /// It reads the same triangles as the mesh (`water_mesh.rs`): the level
    /// between the samples, and the shore where the level meets the ground.
    /// So the bear swims in the water that the player sees, and a bear that
    /// walks along a bank gets no steps (Mikey's play, seed 1, river #44).
    pub fn at(&self, heights: &HeightMap, wx: f32, wz: f32) -> Option<WaterHere<'_>> {
        if self.owner.is_empty() {
            return None;
        }
        let half = self.size as f32 * 0.5;
        let (fx, fz) = (wx / self.spacing + half, wz / self.spacing + half);
        let last = self.size as f32 - 1.0;
        if !(0.0..=last).contains(&fx) || !(0.0..=last).contains(&fz) {
            return None;
        }
        let x0 = (fx as usize).min(self.size - 2);
        let z0 = (fz as usize).min(self.size - 2);
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let i = z0 * self.size + x0;
        // The two triangles of the cell, as the mesh cuts it: from corner 1
        // to corner 2, or from 0 to 3 if those two are dry.
        let (n, e, s) = (i + 1, i + self.size + 1, i + self.size);
        let corners = if self.owner[n] == 0 && self.owner[s] == 0 {
            if tx >= tz {
                [(i, 1.0 - tx), (n, tx - tz), (e, tz)]
            } else {
                [(i, 1.0 - tz), (e, tx), (s, tz - tx)]
            }
        } else if tx + tz <= 1.0 {
            [(i, 1.0 - tx - tz), (n, tx), (s, tz)]
        } else {
            [(n, 1.0 - tz), (e, tx + tz - 1.0), (s, 1.0 - tx)]
        };
        // The body of the wet corner with the most weight.
        let main = corners.iter().filter(|&&(j, _)| self.owner[j] != 0).fold(
            None,
            |b: Option<(usize, f32)>, &(j, w)| match b {
                Some(b) if b.1 >= w => Some(b),
                _ => Some((j, w)),
            },
        );
        // The ground between three dry corners can hang a little under the
        // sheet that the other half of the cell draws: read its water.
        let main = match main {
            Some((j, _)) => j,
            None => [i, n, e, s].into_iter().find(|&j| self.owner[j] != 0)?,
        };
        // Two waters can meet in this cell.
        let other = |&&(j, _): &&(usize, f32)| ![0, self.owner[main]].contains(&self.owner[j]);
        let other = corners.iter().find(other).map(|c| c.0);
        let mut here = self.sheet_at(heights, (wx, wz), corners, main, None);
        if let (Some(q), Some(_)) = (here.as_mut(), other) {
            if let Some(l) = self.meeting_level(heights, corners) {
                q.depth += l - q.level;
                q.level = l;
            }
        }
        if here.is_some() {
            return here;
        }
        // The nearer one ends before this point: the mesh draws the other one here.
        if let Some(j) = other {
            return self.sheet_at(heights, (wx, wz), corners, j, self.level_of(main));
        }
        // The sheet of another water can go under a bank of this cell, and
        // its edge lies higher in the bank than the one of this water.
        let dry = corners.iter().filter(|c| self.owner[c.0] == 0);
        let (_, id) = dry.clone().find_map(|c| self.damp_water(c.0, heights))?;
        let level: f32 = corners
            .iter()
            .map(|&(j, w)| {
                let l = match self.owner[j] {
                    0 => self.dry_level(j, id).unwrap_or(f32::MIN),
                    _ => self.level_of(j).unwrap_or(f32::MIN),
                };
                w * l.min(if self.owner[j] == 0 {
                    heights.data[j] - DRY_UNDER_M
                } else {
                    f32::MAX
                })
            })
            .sum();
        let depth = level - heights.sample_world(wx, wz);
        (depth > 0.0).then(|| WaterHere {
            body: &self.bodies[id as usize - 1],
            level,
            depth,
            flow: [0.0; 2],
        })
    }

    /// The level of the sheet in a triangle with two wet corners of two waters and
    /// a dry one, with its bends at the same places as in the mesh: each water
    /// goes to the bank on its own side (`water_mesh::build_meshes`). `None`: it is
    /// another kind of triangle, or the point is past the sheet.
    fn meeting_level(&self, heights: &HeightMap, corners: [(usize, f32); 3]) -> Option<f32> {
        let dry = (0..3).find(|&k| self.owner[corners[k].0] == 0)?;
        let d = corners[dry].0;
        if self.damp_level(d, heights).is_some() {
            return None;
        }
        // The corners of the sheet: how much of each corner of the triangle they
        // have, and their level.
        let mut poly: Vec<([f32; 3], f32)> = Vec::with_capacity(4);
        for k in 0..3 {
            let next = (k + 1) % 3;
            let one = |k: usize| [0, 1, 2].map(|c| f32::from(c == k));
            let own = self.level_of(corners[k].0);
            if k != dry {
                poly.push((one(k), own?));
            }
            if (k == dry) == (next == dry) {
                continue;
            }
            let wet = if k == dry { next } else { k };
            let w = corners[wet].0;
            let own = self.level_of(w)?;
            let id = self.owner[w];
            let o = (self.dry_level(d, id))
                .or_else(|| self.bank_level(d, id))
                .unwrap_or(own)
                .min(heights.data[d] - DRY_UNDER_M);
            let (a, b) = (own - heights.data[w], o - heights.data[d]);
            let shore = if a <= 0.0 { 0.0 } else { a / (a - b) };
            let side = w % self.size == d % self.size || w / self.size == d / self.size;
            let run = self.spacing * if side { 1.0 } else { std::f32::consts::SQRT_2 };
            let t = (shore + crate::water_mesh::SKIRT_M / run).min(0.96);
            let (at, to) = (one(wet), one(dry));
            poly.push((
                [0, 1, 2].map(|c| at[c] + (to[c] - at[c]) * t),
                own + (o - own) * t,
            ));
        }
        let p = corners.map(|c| c.1);
        (1..poly.len().max(1) - 1).find_map(|q| {
            let (a, b, c) = (poly[0], poly[q], poly[q + 1]);
            let cross = |u: [f32; 3], v: [f32; 3]| {
                (u[0] - a.0[0]) * (v[1] - a.0[1]) - (u[1] - a.0[1]) * (v[0] - a.0[0])
            };
            let whole = cross(b.0, c.0);
            if whole.abs() < 1e-9 {
                return None;
            }
            let (v, w) = (cross(p, c.0) / whole, cross(b.0, p) / whole);
            let inside = v >= -1e-4 && w >= -1e-4 && v + w <= 1.0001;
            inside.then_some(a.1 + (b.1 - a.1) * v + (c.1 - a.1) * w)
        })
    }

    /// The water of the wet sample `main` at a position in a triangle with
    /// these corners and weights. `beside` is the level of another water in the
    /// cell: over a dry corner the sheet stands between the two.
    fn sheet_at(
        &self,
        heights: &HeightMap,
        (wx, wz): (f32, f32),
        corners: [(usize, f32); 3],
        main: usize,
        beside: Option<f32>,
    ) -> Option<WaterHere<'_>> {
        let id = self.owner[main];
        let body = self.bodies.get(id as usize - 1)?;
        let own = self.level_of(main)?;
        let (mut level, mut flow, mut flow_w) = (0.0, [0.0f32; 2], 0.0f32);
        for (j, w) in corners {
            let l = match self.owner[j] {
                0 => self
                    .damp_level(j, heights)
                    .or_else(|| self.dry_level(j, id))
                    .or_else(|| self.bank_level(j, id))
                    .map(|l| beside.map_or(l, |b| 0.5 * (l + b)))
                    .unwrap_or(own)
                    .min(heights.data[j] - DRY_UNDER_M),
                _ => {
                    let l = self.level_of(j).unwrap_or(own);
                    if self.owner[j] != id && (l - own).abs() > crate::water_mesh::JOIN_STEP_M {
                        own
                    } else {
                        l
                    }
                }
            };
            level += w * l;
            if self.owner[j] == id {
                if let Some(k) = self.river_sample_index(j % self.size, j / self.size) {
                    let f = self.river_sample_flow[k];
                    flow = [flow[0] + w * f[0], flow[1] + w * f[1]];
                }
                flow_w += w;
            }
        }
        let depth = level - heights.sample_world(wx, wz);
        if flow_w == 0.0 {
            if let Some(k) = self.river_sample_index(main % self.size, main / self.size) {
                (flow, flow_w) = (self.river_sample_flow[k], 1.0);
            }
        }
        let k = 1.0 / flow_w.max(1e-4);
        (depth > 0.0).then_some(WaterHere {
            body,
            level,
            depth,
            flow: [flow[0] * k, flow[1] * k],
        })
    }

    /// The level at a wet sample.
    fn level_of(&self, i: usize) -> Option<f32> {
        self.level_at_sample(i % self.size, i / self.size)
    }

    /// The level that the body `id` would have at a dry sample beside it.
    /// `None`: the river does not know it.
    pub(crate) fn dry_level(&self, i: usize, id: u16) -> Option<f32> {
        let body = &self.bodies[id as usize - 1];
        if body.kind != WaterKind::River {
            return Some(body.level);
        }
        let k = self
            .river_edge
            .binary_search_by_key(&(i as u32), |e| e.sample)
            .ok()?;
        let e = &self.river_edge[k];
        (e.body == id - 1).then_some(e.level)
    }

    /// The level of the body `id` at a dry sample whose `river_edge` belongs to
    /// another river: the mean of its wet samples beside it.
    fn bank_level(&self, i: usize, id: u16) -> Option<f32> {
        let (x, z) = (i % self.size, i / self.size);
        let near = |v: usize| v.saturating_sub(1)..=(v + 1).min(self.size - 1);
        let (mut sum, mut n) = (0.0f32, 0.0f32);
        for (z, x) in near(z).flat_map(|z| near(x).map(move |x| (z, x))) {
            if self.owner[z * self.size + x] == id {
                let k = self.river_sample_index(x, z);
                // The water of a fall is much higher or lower a step on: it
                // counts only where there is no other.
                let w = match k {
                    Some(k) if self.river_sample_fall[k] => 1e-4,
                    _ => 1.0,
                };
                if let Some(l) = self.level_at_sample(x, z) {
                    (sum, n) = (sum + w * l, n + w);
                }
            }
        }
        (n > 0.0).then(|| sum / n)
    }

    /// The level of the water at a dry sample whose ground is only a little
    /// over it: the mesh draws the sheet under the ground there
    /// (`water_mesh::damp_samples`), also beside other water. The highest
    /// water of those beside it counts.
    fn damp_level(&self, i: usize, heights: &HeightMap) -> Option<f32> {
        self.damp_water(i, heights).map(|d| d.0)
    }

    /// The same, with the body that the water belongs to.
    fn damp_water(&self, i: usize, heights: &HeightMap) -> Option<(f32, u16)> {
        let (x, z) = (i % self.size, i / self.size);
        let near = |v: usize| v.saturating_sub(1)..=(v + 1).min(self.size - 1);
        let mut best: Option<(f32, u16)> = None;
        for (z, x) in near(z).flat_map(|z| near(x).map(move |x| (z, x))) {
            let id = self.owner[z * self.size + x];
            if id == 0 {
                continue;
            }
            let Some(l) = self.dry_level(i, id) else {
                continue;
            };
            let damp = (0.0..crate::water_mesh::DAMP_M).contains(&(heights.data[i] - l));
            if damp
                && best.is_none_or(|b| l > b.0)
                && !self
                    .river_sample_index(x, z)
                    .is_some_and(|k| self.river_sample_fall[k])
            {
                best = Some((l, id));
            }
        }
        best
    }

    /// The level at each sample of the zone: of the water at a wet sample,
    /// of the river beside it at a dry one, and NaN elsewhere.
    pub fn level_field(&self) -> Vec<f32> {
        let mut level: Vec<f32> = self
            .owner
            .iter()
            .map(|&o| match o {
                0 => f32::NAN,
                id => self.bodies[id as usize - 1].level,
            })
            .collect();
        for e in &self.river_edge {
            level[e.sample as usize] = e.level;
        }
        for (&s, &l) in self.river_samples.iter().zip(&self.river_sample_level) {
            level[s as usize] = l;
        }
        level
    }

    /// The level that the water at the wet sample `wet` would have at the
    /// dry sample `dry` beside it. `level` is the `level_field`.
    ///
    /// It is always under the ground there: the shore is between the two
    /// samples. If the ground is lower than the water (under a fall, or past
    /// the reach of `settle`), the surface bends down to the ground, so no
    /// sheet stops in the air.
    pub(crate) fn level_beside(
        &self,
        level: &[f32],
        heights: &HeightMap,
        wet: usize,
        dry: usize,
    ) -> f32 {
        let id = self.owner[wet];
        self.dry_level(dry, id)
            .or_else(|| self.bank_level(dry, id))
            .unwrap_or(level[wet])
            .min(heights.data[dry] - DRY_UNDER_M)
    }

    /// Where the shore is between a wet and a dry sample: 0 at the wet one,
    /// 1 at the dry one.
    pub(crate) fn shore_part(
        &self,
        level: &[f32],
        heights: &HeightMap,
        wet: usize,
        dry: usize,
    ) -> f32 {
        let a = level[wet] - heights.data[wet];
        let b = self.level_beside(level, heights, wet, dry) - heights.data[dry];
        if a <= 0.0 {
            return 0.0;
        }
        a / (a - b)
    }

    /// Makes the water agree with ground that changed after it was made (a
    /// stream cut its bed to the shore, an obstacle dug a pit): water flows
    /// into lower ground beside it, and ground above the water is dry. Call
    /// it once, when the ground is final.
    pub fn settle(&mut self, heights: &HeightMap) {
        if self.owner.is_empty() {
            return;
        }
        let size = self.size;
        let mut level = self.level_field();
        let mut river: std::collections::BTreeMap<u32, (u32, f32, [f32; 2], f32, bool)> = self
            .river_samples
            .iter()
            .enumerate()
            .map(|(k, &s)| {
                let v = (
                    self.river_sample_cell[k],
                    self.river_sample_level[k],
                    self.river_sample_flow[k],
                    self.river_sample_foam[k],
                    self.river_sample_fall[k],
                );
                (s, v)
            })
            .collect();
        let mut changed = false;
        let mut dried: Vec<RiverEdge> = Vec::new();
        for (i, &surface) in level.iter().enumerate() {
            let id = self.owner[i];
            if id != 0 && heights.data[i] >= surface {
                self.owner[i] = 0;
                changed = true;
                if river.remove(&(i as u32)).is_some() {
                    dried.push(RiverEdge {
                        sample: i as u32,
                        body: id - 1,
                        level: level[i],
                    });
                }
            }
        }
        // The water flows at most this far past its shore. A lake takes only a
        // hollow that it can fill: where a stream cut its rim, it does not run
        // down the valley (it bends down to the bed of the stream).
        const REACH: usize = 24;
        let mut tried = vec![false; size * size];
        for first in 0..size * size {
            let id = self.owner[first];
            let (x, z) = (first % size, first / size);
            if id == 0 || x == 0 || z == 0 || x + 1 >= size || z + 1 >= size {
                continue;
            }
            let is_river = self.bodies[id as usize - 1].kind == WaterKind::River;
            // (the new sample, the wet one before it, its level, the steps)
            let mut new: Vec<(usize, usize, f32, usize)> = Vec::new();
            let mut closed = true;
            let mut k = 0;
            let mut from = (first, 0);
            loop {
                let (i, steps) = from;
                let (x, z) = (i % size, i / size);
                if x == 0 || z == 0 || x + 1 >= size || z + 1 >= size {
                    closed = false;
                } else {
                    for j in [i - 1, i + 1, i - size, i + size] {
                        if self.owner[j] != 0 || tried[j] {
                            continue;
                        }
                        // A river flows only where its channel knows the
                        // level.
                        let Some(l) = self.dry_level(j, id) else {
                            continue;
                        };
                        if heights.data[j] >= l {
                            continue;
                        }
                        if steps >= REACH {
                            closed = false;
                            continue;
                        }
                        tried[j] = true;
                        new.push((j, i, l, steps + 1));
                    }
                }
                if k >= new.len() {
                    break;
                }
                from = (new[k].0, new[k].3);
                k += 1;
            }
            if !closed && !is_river {
                continue;
            }
            for (j, i, l, _) in new {
                self.owner[j] = id;
                level[j] = l;
                changed = true;
                if let Some(&(cell, _, _, _, fall)) = river.get(&(i as u32)) {
                    river.insert(j as u32, (cell, l, [0.0; 2], 0.0, fall));
                }
                let b = &mut self.bodies[id as usize - 1];
                let (jx, jz) = ((j % size) as u32, (j / size) as u32);
                b.min = (b.min.0.min(jx), b.min.1.min(jz));
                b.max = (b.max.0.max(jx), b.max.1.max(jz));
            }
        }
        // The deepest place of each body, on the new ground.
        let mut deepest: Vec<(f32, u32)> = vec![(0.0, u32::MAX); self.bodies.len()];
        for i in 0..size * size {
            if self.owner[i] == 0 {
                continue;
            }
            let d = level[i] - heights.data[i];
            let b = &mut deepest[self.owner[i] as usize - 1];
            if d > b.0 {
                *b = (d, i as u32);
            }
        }
        for (b, (d, i)) in self.bodies.iter_mut().zip(deepest) {
            if i != u32::MAX {
                b.max_depth_m = d;
                b.deepest_sample = (i % size as u32, i / size as u32);
            }
        }
        if !changed {
            return;
        }
        self.river_edge.extend(dried);
        self.river_edge.sort_by_key(|e| e.sample);
        self.river_edge.dedup_by_key(|e| e.sample);
        let owner = &self.owner;
        self.river_edge.retain(|e| owner[e.sample as usize] == 0);
        self.river_samples = river.keys().copied().collect();
        self.river_sample_cell = river.values().map(|v| v.0).collect();
        self.river_sample_level = river.values().map(|v| v.1).collect();
        self.river_sample_flow = river.values().map(|v| v.2).collect();
        self.river_sample_foam = river.values().map(|v| v.3).collect();
        self.river_sample_fall = river.values().map(|v| v.4).collect();
    }

    /// Gives the nearest sample (x, z) of a world position, if it is in
    /// the zone.
    pub fn nearest_sample(&self, wx: f32, wz: f32) -> Option<(usize, usize)> {
        let half = self.size as f32 * 0.5;
        let index = |w: f32| (w / self.spacing + half).round();
        let (x, z) = (index(wx), index(wz));
        (x >= 0.0 && z >= 0.0 && (x as usize) < self.size && (z as usize) < self.size)
            .then_some((x as usize, z as usize))
    }

    /// Gives the index of a wet river sample in `river_samples`.
    pub(crate) fn river_sample_index(&self, x: usize, z: usize) -> Option<usize> {
        let s = (z * self.size + x) as u32;
        self.river_samples.binary_search(&s).ok()
    }

    /// Gives the river cell of a wet river sample.
    pub fn river_cell_at_sample(&self, x: usize, z: usize) -> Option<&RiverCell> {
        let i = self.river_sample_index(x, z)?;
        self.river_cells.get(self.river_sample_cell[i] as usize)
    }

    /// Gives the water level at a wet sample: the level of the lake or
    /// pond, or the level of the river at that sample.
    pub fn level_at_sample(&self, x: usize, z: usize) -> Option<f32> {
        let body = self.body_at_sample(x, z)?;
        match body.kind {
            WaterKind::River => self
                .river_sample_index(x, z)
                .map(|i| self.river_sample_level[i]),
            _ => Some(body.level),
        }
    }

    /// Gives the world position (x, z) of a sample.
    pub fn world(&self, x: u32, z: u32) -> (f32, f32) {
        let half = self.size as f32 * 0.5;
        (
            (x as f32 - half) * self.spacing,
            (z as f32 - half) * self.spacing,
        )
    }

    /// Gives the lake with the largest area, if the zone has a lake.
    pub fn largest_lake(&self) -> Option<&WaterBody> {
        self.largest_lake_within(f32::MAX)
    }

    /// Gives the lake with the largest area whose deepest place is
    /// nearer to the centre of the zone than `radius_m`.
    pub fn largest_lake_within(&self, radius_m: f32) -> Option<&WaterBody> {
        self.bodies
            .iter()
            .filter(|b| b.kind == WaterKind::Lake)
            .filter(|b| {
                let (x, z) = self.world(b.deepest_sample.0, b.deepest_sample.1);
                x * x + z * z < radius_m * radius_m
            })
            .max_by(|a, b| {
                a.wet_samples
                    .cmp(&b.wet_samples)
                    .then(b.number.cmp(&a.number))
            })
    }

    /// Gives a hash of all bodies. Use it to compare two zones.
    pub fn checksum(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |bits: u32| {
            for b in bits.to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        for b in &self.bodies {
            eat(b.number);
            eat(b.kind as u32);
            eat(b.level.to_bits());
            eat(b.wet_samples);
            eat(b.look.number());
            eat(b.clarity_m.to_bits());
            eat(b.density.to_bits());
        }
        for &o in &self.owner {
            eat(u32::from(o));
        }
        for c in &self.river_cells {
            eat(c.body);
            eat(c.level.to_bits());
            eat(c.foam.to_bits());
            eat(c.flow[0].to_bits());
        }
        eat(self.river_steps.len() as u32);
        for f in &self.falls {
            eat(f.body);
            eat(f.height_m.to_bits());
            eat(f.width_m.to_bits());
        }
        h
    }

    /// Makes the ground damp along each shore: a darker colour just
    /// above the water level. `colours` has one colour for each sample.
    pub fn damp_shores(&self, heights: &HeightMap, colours: &mut [[u8; 3]]) {
        let damp_height_m = self.damp_height_m;
        if self.owner.is_empty() || damp_height_m <= 0.0 {
            return;
        }
        let size = self.size;
        // The damp band is at most a few samples wide.
        let reach = (damp_height_m.max(1.0) * 4.0 / self.spacing).ceil() as usize;
        // A river spans much of the zone: it has its own, faster pass.
        self.damp_river_shores(heights, colours, reach);
        for b in self.bodies.iter().filter(|b| b.kind != WaterKind::River) {
            let x0 = (b.min.0 as usize).saturating_sub(reach);
            let z0 = (b.min.1 as usize).saturating_sub(reach);
            let x1 = (b.max.0 as usize + reach).min(size - 1);
            let z1 = (b.max.1 as usize + reach).min(size - 1);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let i = z * size + x;
                    if self.owner[i] != 0 {
                        continue;
                    }
                    let above = heights.data[i] - b.level;
                    if !(0.0..damp_height_m).contains(&above) {
                        continue;
                    }
                    // Only near the water of this body.
                    let id = b.number as usize + 1;
                    let near = (1..=reach as isize).any(|d| {
                        [
                            (1, 0),
                            (-1, 0),
                            (0, 1),
                            (0, -1),
                            (1, 1),
                            (-1, -1),
                            (1, -1),
                            (-1, 1),
                        ]
                        .iter()
                        .any(|&(dx, dz)| {
                            let (xx, zz) = (x as isize + dx * d, z as isize + dz * d);
                            xx >= 0
                                && zz >= 0
                                && (xx as usize) < size
                                && (zz as usize) < size
                                && self.owner[zz as usize * size + xx as usize] as usize == id
                        })
                    });
                    if !near {
                        continue;
                    }
                    let t = above / damp_height_m;
                    let dark = 0.62 + 0.38 * t * t;
                    for c in colours[i].iter_mut() {
                        *c = (*c as f32 * dark).round() as u8;
                    }
                }
            }
        }
    }
}

/// A fixed camera view of a lake for the Water view test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LakeView {
    /// The place of the camera in world space.
    pub eye: [f32; 3],
    /// The point that the camera looks at.
    pub target: [f32; 3],
    /// The length of water in front of the camera, in metres.
    pub fetch_m: f32,
}

impl Water {
    /// Gives a view across a body: the camera is over the water near
    /// the shore, `eye_height_m` above the level, and looks across the
    /// longest stretch of water. On a large lake, the water fills about
    /// half of the screen. A view that looks toward the centre of the
    /// zone (away from the smoke wall) gets up to 50% more score.
    pub fn view_across(&self, body: &WaterBody, eye_height_m: f32) -> LakeView {
        let id = body.number as usize + 1;
        let wet = |x: f32, z: f32| {
            let (xi, zi) = (x.round(), z.round());
            xi >= 0.0
                && zi >= 0.0
                && (xi as usize) < self.size
                && (zi as usize) < self.size
                && self.owner[zi as usize * self.size + xi as usize] as usize == id
        };
        let (cx, cz) = (body.deepest_sample.0 as f32, body.deepest_sample.1 as f32);
        // The distance along a direction until the water ends, in samples.
        let run = |x: f32, z: f32, dx: f32, dz: f32| {
            let mut d = 0.0;
            while wet(x + dx * (d + 1.0), z + dz * (d + 1.0)) && d < 4096.0 {
                d += 1.0;
            }
            d
        };
        // 16 directions, from a fixed table (no `sin` and `cos`).
        const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
        const DIRS: [(f32, f32); 16] = [
            (1.0, 0.0),
            (0.9239, 0.3827),
            (H, H),
            (0.3827, 0.9239),
            (0.0, 1.0),
            (-0.3827, 0.9239),
            (-H, H),
            (-0.9239, 0.3827),
            (-1.0, 0.0),
            (-0.9239, -0.3827),
            (-H, -H),
            (-0.3827, -0.9239),
            (0.0, -1.0),
            (0.3827, -0.9239),
            (H, -H),
            (0.9239, -0.3827),
        ];
        let half = self.size as f32 * 0.5;
        let mut best = (-1.0f32, 0.0, (cx, cz), (1.0, 0.0));
        for (dx, dz) in DIRS {
            // Go from the deepest place to the shore, then back a little.
            let out = run(cx, cz, dx, dz);
            let back = (3.0 / self.spacing).min(out);
            let (ex, ez) = (cx + dx * (out - back), cz + dz * (out - back));
            let fetch = run(ex, ez, -dx, -dz);
            // The camera looks along (-dx, -dz). The centre of the zone
            // is at the sample (half, half).
            let (tx, tz) = (half - ex, half - ez);
            let length = (tx * tx + tz * tz).sqrt().max(1.0);
            let toward = (-dx * tx - dz * tz) / length;
            let score = fetch * (1.25 + 0.25 * toward);
            if score > best.0 {
                best = (score, fetch, (ex, ez), (-dx, -dz));
            }
        }
        let (_, fetch, (ex, ez), (dx, dz)) = best;
        let world = |s: f32| (s - half) * self.spacing;
        let look = (fetch * self.spacing).clamp(5.0, 60.0);
        LakeView {
            eye: [world(ex), body.level + eye_height_m, world(ez)],
            target: [world(ex) + dx * look, body.level, world(ez) + dz * look],
            fetch_m: fetch * self.spacing,
        }
    }
}

/// The seeded values of the water (`plan/recipe.md`, `plan/variety.md`).
/// The main dial is `wet`: a few low lakes at -1, full lakes, many ponds
/// and many wet rivers at +1. Only the amounts; the looks of the water
/// stay with the water thread. The ends are a first guess [unverified].
pub const KNOBS: &[Knob] = &[
    Knob {
        name: "water.full_lake_chance",
        lo: 0.05,
        hi: 0.7,
        dial: Dial::Wet,
        dial_part: 1.0,
        wobble: 0.3,
    },
    Knob {
        name: "water.lake_part_min",
        lo: 0.12,
        hi: 0.6,
        dial: Dial::Wet,
        dial_part: 0.8,
        wobble: 0.3,
    },
    Knob {
        name: "water.pond_part",
        lo: 0.08,
        hi: 0.7,
        dial: Dial::Wet,
        dial_part: 1.0,
        wobble: 0.3,
    },
    Knob {
        name: "water.wet_min_area_m2",
        lo: 20_000.0,
        hi: 160_000.0,
        dial: Dial::Wet,
        dial_part: -1.0,
        wobble: 0.3,
    },
];

/// Makes the `WaterParams` of a zone from the base, the dials and the
/// draws.
pub fn seeded(base: &WaterParams, dials: &Dials, draw: &Draw) -> WaterParams {
    let v = |i: usize, b: f32| value(&KNOBS[i], b, dials, draw);
    let mut p = base.clone();
    p.full_lake_chance = v(0, base.full_lake_chance);
    p.lake_part_min = v(1, base.lake_part_min);
    p.pond_part = v(2, base.pond_part);
    p.wet_min_area_m2 = v(3, base.wet_min_area_m2);
    p
}

/// Repairs the rules between the values of the water, in a fixed
/// order. It runs after `seeded`. None yet.
pub fn fix(_params: &mut WaterParams) {}

#[cfg(test)]
mod recipe_tests {
    use super::*;

    #[test]
    fn plain_dials_give_the_base() {
        let base = WaterParams::default();
        assert_eq!(seeded(&base, &Dials::plain(), &Draw::new(1, 0)), base);
        let mut fixed = base.clone();
        fix(&mut fixed);
        assert_eq!(fixed, base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drainage::partial_fill_basins;

    /// A bowl with a rim at 50 m and a deep part in the centre.
    fn bowl(size: usize) -> HeightMap {
        HeightMap::from_fn(size, 1.0, |x, z| {
            let d = ((x as f32 - 64.0).powi(2) + (z as f32 - 64.0).powi(2)).sqrt();
            if d < 40.0 {
                20.0 + d * 0.75
            } else {
                90.0 - d
            }
        })
    }

    /// The lakes of a map. The drainage runs on each `step`-th sample.
    fn lakes_step(map: &HeightMap, step: usize, seed: u32, params: &WaterParams) -> Water {
        let cs = map.size.div_ceil(step);
        let coarse: Vec<f32> = (0..cs * cs)
            .map(|i| map.get(((i % cs) * step) as isize, ((i / cs) * step) as isize))
            .collect();
        let r = partial_fill_basins(&coarse, cs, 1e-3, 6.0, 0.2, None, None);
        let cands: Vec<Candidate> = r
            .basins
            .iter()
            .filter(|b| b.deep)
            .map(|basin| Candidate {
                basin,
                kind: WaterKind::Lake,
            })
            .collect();
        make_water(map, &cands, cs, step, seed, params)
    }

    fn lakes_of(map: &HeightMap, seed: u32, params: &WaterParams) -> Water {
        lakes_step(map, 1, seed, params)
    }

    #[test]
    fn a_bowl_gets_a_lake_below_its_rim() {
        let map = bowl(129);
        let water = lakes_of(&map, 7, &WaterParams::default());
        assert_eq!(water.bodies.len(), 1);
        let lake = &water.bodies[0];
        assert_eq!(lake.kind, WaterKind::Lake);
        // The level is between the floor and the rim.
        assert!(
            lake.level > 20.0 && lake.level < 50.0,
            "level {}",
            lake.level
        );
        // Each wet sample is below the level, and the box holds it.
        for (i, &o) in water.owner.iter().enumerate() {
            if o != 0 {
                assert!(map.data[i] < lake.level);
            }
        }
        let wet = water.owner.iter().filter(|&&o| o != 0).count() as u32;
        assert_eq!(wet, lake.wet_samples);
        // The centre is wet, the rim is dry.
        assert!(water.body_at(0.0, 0.0).is_some());
        assert!(water.body_at(-62.0, 0.0).is_none());
        let here = water.at(&map, 0.5, 0.5).unwrap();
        assert!((here.depth - (lake.level - map.sample_world(0.5, 0.5))).abs() < 1e-4);
    }

    #[test]
    fn a_full_lake_does_not_leak_through_a_gap() {
        // A thin channel at 40 m through the rim, on an odd row. The
        // drainage grid (each second sample) does not see it.
        let base = bowl(129);
        let map = HeightMap::from_fn(129, 1.0, |x, z| {
            let h = base.data[z * 129 + x];
            if z == 65 && x > 70 {
                h.min(40.0)
            } else {
                h
            }
        });
        let params = WaterParams {
            full_lake_chance: 1.0,
            ..WaterParams::default()
        };
        let water = lakes_step(&map, 2, 3, &params);
        let lake = &water.bodies[0];
        assert!(lake.spill > 45.0, "coarse spill {}", lake.spill);
        assert!(lake.level < 40.0, "level {}", lake.level);
        // No wet sample is outside the rim.
        for (i, &o) in water.owner.iter().enumerate() {
            let (x, z) = ((i % 129) as f32 - 64.0, (i / 129) as f32 - 64.0);
            if o != 0 {
                assert!((x * x + z * z).sqrt() < 41.0);
            }
        }
    }

    #[test]
    fn same_seed_same_water() {
        let map = bowl(129);
        let p = WaterParams::default();
        let a = lakes_of(&map, 11, &p);
        let b = lakes_of(&map, 11, &p);
        assert_eq!(a.checksum(), b.checksum());
        // Other seeds give other levels or looks.
        let differs = (12..30).any(|s| lakes_of(&map, s, &p).checksum() != a.checksum());
        assert!(differs);
    }

    #[test]
    fn looks_are_in_range() {
        let map = bowl(129);
        for seed in 0..40 {
            let w = lakes_of(&map, seed, &WaterParams::default());
            for b in &w.bodies {
                assert!((0.2..=8.0).contains(&b.clarity_m), "{}", b.clarity_m);
                assert!((1.0..=1.6).contains(&b.density));
                assert!((0.0..=1.0).contains(&b.temperature));
                assert!((0.0..=1.0).contains(&b.viscosity));
                assert!(b.fill_part >= 0.2 - 1e-4 && b.fill_part <= 1.0);
            }
        }
    }

    #[test]
    fn the_view_looks_across_the_water() {
        let map = bowl(129);
        let water = lakes_of(&map, 7, &WaterParams::default());
        let lake = &water.bodies[0];
        let v = water.view_across(lake, 4.0);
        assert!((v.eye[1] - lake.level - 4.0).abs() < 1e-4);
        assert!(water.body_at(v.eye[0], v.eye[2]).is_some());
        assert!(v.fetch_m > 10.0, "fetch {}", v.fetch_m);
    }

    #[test]
    fn shores_get_damp() {
        let map = bowl(129);
        let water = lakes_of(&map, 7, &WaterParams::default());
        let mut colours = vec![[200u8; 3]; 129 * 129];
        water.damp_shores(&map, &mut colours);
        let dark = colours.iter().filter(|c| c[0] < 200).count();
        assert!(dark > 0);
        // The wet samples and the far ground keep their colour.
        assert_eq!(colours[0], [200; 3]);
        let lake = &water.bodies[0];
        let (x, z) = lake.deepest_sample;
        assert_eq!(colours[z as usize * 129 + x as usize], [200; 3]);
    }
}

#[cfg(test)]
mod zone_tests {
    use crate::highlands::{generate, HighlandsParams};
    use crate::water::WaterKind;

    /// The river level that the bear reads has no steps (Mikey's play of
    /// 2026-12-20: seed 1, river #44, the swim started and ended every
    /// metre along a diagonal bank). The falls have their own beds since
    /// 2026-12-21, which moved that place, so the test now walks diagonals
    /// over all rivers of the zone. The falls themselves are steps.
    #[test]
    fn the_smooth_river_level_has_no_steps() {
        let zone = generate(1, 2048, 1.0, &HighlandsParams::default());
        let (w, h) = (&zone.water, &zone.heights);
        let n = 200;
        let mut jump = 0.0f32;
        let mut walks = 0;
        // A place within 3 m of a larger step is on a fall or a rapid.
        let steep = |x: f32, z: f32| {
            let mut range = (f32::MAX, f32::MIN);
            for (dx, dz) in (-3..=3).flat_map(|a| (-3..=3).map(move |b| (a, b))) {
                if let Some(q) = w.at(h, x + dx as f32, z + dz as f32) {
                    range = (range.0.min(q.level), range.1.max(q.level));
                }
            }
            range.1 - range.0 > 1.2
        };
        for &s in w.river_samples.iter().step_by(211) {
            let (sx, sz) = ((s as usize % w.size) as u32, (s as usize / w.size) as u32);
            let (x0, z0) = w.world(sx, sz);
            if steep(x0, z0) {
                continue;
            }
            for turn in [1.0f32, -1.0] {
                let mut last: Option<f32> = None;
                let mut here = 0.0f32;
                for k in 0..=n {
                    let d = k as f32 * 4.0 / n as f32;
                    let (x, z) = (x0 + d, z0 + d * turn);
                    let level = w.at(h, x, z).map(|q| q.level);
                    if let (Some(l), Some(o)) = (level, last) {
                        here = here.max((l - o).abs());
                    }
                    last = level;
                }
                if !steep(x0 + 4.0, z0 + 4.0 * turn) {
                    walks += 1;
                    jump = jump.max(here);
                }
            }
        }
        assert!(walks > 100, "only {walks} walks");
        assert!(jump < 0.05, "the level steps by {jump} m in 3 cm");
    }

    #[test]
    fn the_test_seeds_have_lakes_and_the_rules_hold() {
        for seed in [1, 7, 42] {
            let zone = generate(seed, 2048, 1.0, &HighlandsParams::default());
            let w = &zone.water;
            assert!(
                w.largest_lake_within(580.0).is_some(),
                "seed {seed} has no lake inside the smoke wall"
            );
            // The water level is above the ground in each wet sample.
            for (i, &o) in w.owner.iter().enumerate() {
                if o != 0 {
                    let level = w.level_at_sample(i % w.size, i / w.size).unwrap();
                    assert!(zone.heights.data[i] < level, "seed {seed}");
                }
            }
            // Each test seed has a wet river inside the smoke wall
            // (`demo-2.md`, "Done when").
            assert!(
                w.river_view(580.0, 3.0).is_some(),
                "seed {seed} has no wet river inside the smoke wall"
            );
            // The bear does not start in the water.
            let (sx, sz) = zone.start_point();
            assert!(w.body_at(sx, sz).is_none(), "seed {seed}");
            for b in &w.bodies {
                assert!(b.max_depth_m >= 0.3 && b.area_m2 >= 25.0);
                assert!(b.level <= b.spill + 1e-3 || b.kind == WaterKind::Pond);
            }
        }
        // The same seed gives the same water.
        let p = HighlandsParams::default();
        let a = generate(7, 1024, 2.0, &p);
        let b = generate(7, 1024, 2.0, &p);
        assert_eq!(a.water.checksum(), b.water.checksum());
        assert!(!a.water.bodies.is_empty());
    }

    /// Prints the water of the test seeds (run with `--ignored --nocapture`).
    #[test]
    #[ignore]
    fn print_water_of_the_test_seeds() {
        for seed in [1, 7, 42, 3, 5, 9] {
            let t = std::time::Instant::now();
            let zone = generate(seed, 2048, 1.0, &HighlandsParams::default());
            let secs = t.elapsed().as_secs_f32();
            let w = &zone.water;
            let lakes: Vec<_> = w
                .bodies
                .iter()
                .filter(|b| b.kind == WaterKind::Lake)
                .collect();
            let rivers = w
                .bodies
                .iter()
                .filter(|b| b.kind == WaterKind::River)
                .count();
            let ponds = w.bodies.len() - lakes.len() - rivers;
            let area: f32 = w.bodies.iter().map(|b| b.area_m2).sum();
            let river_area: f32 = w
                .bodies
                .iter()
                .filter(|b| b.kind == WaterKind::River)
                .map(|b| b.area_m2)
                .sum();
            let rapids = w.river_steps.iter().filter(|s| !s.fall).count();
            let falls = w.river_steps.len() - rapids;
            println!(
                "seed {seed}: {secs:.2} s, {} lakes, {ponds} ponds, {rivers} rivers \
                 ({} cells, {rapids} rapids, {falls} falls, {river_area:.0} m2), {:.0} m2 of water",
                lakes.len(),
                w.river_cells.len(),
                area
            );
            for b in &w.bodies {
                let (x, z) = w.world(b.deepest_sample.0, b.deepest_sample.1);
                println!(
                    "  #{} {} {} at ({x:.0}, {z:.0}): {:.0} m2, deep {:.1} m, part {:.2}, \
                     clarity {:.1}, level {:.1} to {:.1}, flow {:.1} m/s",
                    b.number,
                    b.kind.name(),
                    b.look.name(),
                    b.area_m2,
                    b.max_depth_m,
                    b.fill_part,
                    b.clarity_m,
                    b.level,
                    b.spill,
                    b.flow_mps
                );
            }
            if let Some(v) = w.river_view(580.0, 3.0) {
                println!(
                    "  river view: river #{}, rapid {:.2} m, eye {:?}, target {:?}",
                    v.body, v.drop_m, v.eye, v.target
                );
            }
            let (sx, sz) = zone.start_point();
            println!("  start ({sx}, {sz})");
        }
    }

    #[test]
    fn a_wide_flat_shelf_gets_deeper_and_a_steep_pond_stays() {
        let (water, steep) = crate::water_mesh::tests::pond();
        let mut h = steep.clone();
        crate::water::deepen_shelves(&water, &mut h);
        assert_eq!(h, steep, "a deep pond does not change");
        for (y, &o) in h.data.iter_mut().zip(&water.owner) {
            if o != 0 {
                *y = 0.95;
            }
        }
        let film = h.clone();
        crate::water::deepen_shelves(&water, &mut h);
        assert!(h.sample_world(0.0, 0.0) < 0.75, "the middle is deeper");
        for (i, &o) in water.owner.iter().enumerate() {
            assert!(o != 0 || h.data[i] == film.data[i], "dry ground stays");
        }
    }
}

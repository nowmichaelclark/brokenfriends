//! The scorched highlands: the first biome.
//!
//! The steps of the generator:
//! 1. Domain warp bends the positions, so the ranges are not straight.
//! 2. Ridged noise makes the mountain ranges.
//! 3. The erosion filter cuts gullies into the slopes.
//! 4. Fine noise makes the ground a little rough.
//! 5. The drainage step fills closed basins (dry lake beds) and cuts
//!    riverbeds where much rain came together.
//! 6. The water step fills the lakes and ponds (S-160) and the large
//!    riverbeds (S-162, `rivers.rs`).

use crate::crags::{read_row, shape_light, CragParams};
use crate::detmath::smoothstep;
use crate::drainage::{flow, partial_fill_basins, Basin, PartialFill};
use crate::erosion_filter::{erosion_filter, ErosionParams};
use crate::fall_shape::{shape_falls, FallShapeParams, ShapeInput};
use crate::heightmap::HeightMap;
use crate::noise::{fbm, gradient_noise};
use crate::recipe::{value, Dial, Dials, Draw, Knob};
use crate::rivers::{add_rivers, RiverInput};
use crate::water::{choose_ponds, lake_part, make_water, Candidate, Water, WaterKind, WaterParams};
use rayon::prelude::*;

/// The settings of the scorched-highlands generator. Lengths are in
/// metres.
#[derive(Clone, Debug, PartialEq)]
pub struct HighlandsParams {
    /// The height of the base terrain, from the lowest to the highest
    /// point, before erosion.
    pub relief_m: f32,
    /// The distance between two mountain ranges.
    pub ridge_wavelength_m: f32,
    /// The number of noise layers in the ranges.
    pub ridge_octaves: u32,
    /// More than 1 makes wide valleys and thin ridges.
    pub ridge_sharpness: f32,
    /// The size of the bends that the domain warp makes.
    pub warp_wavelength_m: f32,
    /// How far the domain warp moves a position.
    pub warp_amount_m: f32,
    /// The size of the high and low parts of the zone.
    pub massif_wavelength_m: f32,
    /// How much lower the low parts are (0 to 1).
    pub massif_amount: f32,
    /// The erosion filter reads the slope of the base terrain across
    /// this distance. A longer distance makes smoother gully directions.
    pub slope_radius_m: f32,
    /// The reference length of the erosion filter. The filter settings
    /// are parts of this length.
    pub erosion_length_m: f32,
    /// The settings of the erosion filter.
    pub erosion: ErosionParams,
    /// The height of the fine roughness of the ground.
    pub detail_height_m: f32,
    /// The size of the fine roughness of the ground.
    pub detail_wavelength_m: f32,
    /// A sample can be this much higher or lower than the mean of its
    /// 4 neighbours. A smaller value removes more thin spikes.
    pub max_bend_m: f32,
    /// The drainage runs on each n-th sample. 2 is 4 times faster than 1.
    pub drainage_step: usize,
    /// A closed basin that is less deep than this is filled to its rim.
    pub shallow_basin_m: f32,
    /// A deeper basin keeps its shape. Only this part of its depth (0 to
    /// 1) is filled. The flat floor is a dry lake bed.
    pub lake_floor_part: f32,
    /// The noise value where a range ends and the valley floor starts
    /// (0.2 makes thin ranges and wide valleys, 1 makes no valley floor).
    pub valley_at: f32,
    /// The height of the low hills on the valley floors.
    pub floor_height_m: f32,
    /// The size of the low hills on the valley floors.
    pub floor_wavelength_m: f32,
    /// How round the tops of the ranges are (0.05 is sharp, 0.5 is
    /// round). The erosion filter makes the sharp ridges.
    pub ridge_rounding: f32,
    /// The rain area that starts a riverbed, in square metres.
    pub river_min_area_m2: f32,
    /// The width of the smallest riverbed.
    pub river_min_width_m: f32,
    /// The width of the largest riverbed.
    pub river_max_width_m: f32,
    /// The depth of a riverbed, as a part of its width.
    pub river_depth_ratio: f32,
    /// A riverbed is never deeper than this, in metres.
    pub river_max_depth_m: f32,
    /// The bank that a riverbed cuts beside itself is never wider, in metres.
    pub river_max_bank_m: f32,
    /// The settings of the lakes and ponds (S-160).
    pub water: WaterParams,
    /// The widths of the waterfalls (`fall_shape.rs`).
    pub falls: FallShapeParams,
    /// A riverbed sample that stands more than this over the ground
    /// around it is a spire left where bed stamps meet, and is lowered.
    pub bed_spike_m: f32,
    /// The radius of the ring around a riverbed sample for the spire test.
    pub bed_spike_ring_m: f32,
    /// The ledges on the steep dry slopes (`crags.rs`).
    pub crags: CragParams,
    /// The start point search looks on a finer, wider grid when the
    /// first grid has no flat place. The seeded recipe turns it on
    /// (`plan/variety.md`). Off, the plain zones keep their start.
    pub fine_start: bool,
    /// The impact craters (`craters.rs`). The plain zones have none.
    pub craters: crate::craters::CraterParams,
    /// The sand dunes (`dunes.rs`). The plain zones have none.
    pub dunes: crate::dunes::DuneParams,
    /// The lava flows (`lava.rs`). The plain zones have none.
    pub lava: crate::lava::LavaParams,
    /// The round holes with a lake (`holes.rs`). The plain zones have none.
    pub holes: crate::holes::HoleParams,
    /// The fields of stone towers (`karst.rs`).
    pub karst: crate::karst::KarstParams,
    /// The ash volcanoes (`cones.rs`). The plain zones have none.
    pub cones: crate::cones::ConeParams,
    /// The slot canyons (`slots.rs`). The plain zones have none.
    pub slots: crate::slots::SlotParams,
    /// The basics of the planet (`geology.rs`). The plain zones have none.
    pub geology: Option<crate::geology::Geology>,
    /// The landforms (`landform/mod.rs`). The plain zones have none.
    pub land: Option<crate::landform::LandParams>,
    /// How much the rain works on the landforms (`landform/valleys.rs`).
    pub valleys: crate::landform::valleys::ValleyParams,
}

impl Default for HighlandsParams {
    fn default() -> Self {
        Self {
            relief_m: 430.0,
            ridge_wavelength_m: 1300.0,
            ridge_octaves: 2,
            ridge_sharpness: 1.2,
            warp_wavelength_m: 900.0,
            warp_amount_m: 170.0,
            massif_wavelength_m: 1900.0,
            massif_amount: 0.4,
            slope_radius_m: 16.0,
            erosion_length_m: 2048.0,
            erosion: ErosionParams {
                strength: 0.16,
                // More rounding than the default of the filter. With less
                // rounding, the ridge tops get thin fins.
                rounding: [0.15, 0.03, 4.0, 2.0],
                ..ErosionParams::default()
            },
            detail_height_m: 0.35,
            detail_wavelength_m: 11.0,
            max_bend_m: 0.5,
            drainage_step: 2,
            shallow_basin_m: 6.0,
            lake_floor_part: 0.2,
            valley_at: 0.5,
            floor_height_m: 40.0,
            floor_wavelength_m: 350.0,
            ridge_rounding: 0.3,
            river_min_area_m2: 30_000.0,
            river_min_width_m: 3.0,
            river_max_width_m: 18.0,
            river_depth_ratio: 0.22,
            river_max_depth_m: f32::INFINITY,
            river_max_bank_m: f32::INFINITY,
            water: WaterParams::default(),
            falls: FallShapeParams::default(),
            bed_spike_m: 4.0,
            bed_spike_ring_m: 6.0,
            crags: CragParams::default(),
            fine_start: false,
            craters: Default::default(),
            dunes: Default::default(),
            lava: Default::default(),
            holes: Default::default(),
            karst: Default::default(),
            cones: Default::default(),
            slots: Default::default(),
            geology: None,
            land: None,
            valleys: Default::default(),
        }
    }
}

/// One generated zone.
#[derive(Clone, Debug)]
pub struct Zone {
    /// The seed that made the zone.
    pub seed: u32,
    /// The basics of the planet (`geology.rs`). The plain zones have none.
    pub geology: Option<crate::geology::Geology>,
    /// The landforms (`landform/mod.rs`). The plain zones have none.
    pub land: Option<crate::landform::LandParams>,
    /// The ways through the rock that the land asks the caves for.
    pub carves: Vec<crate::geology::Carve>,
    /// The water in some of these ways: the number of the way, the height, and
    /// the look of the lake that it belongs to.
    pub swims: Vec<(usize, f32, crate::landform::places::LakeLook)>,
    /// The places that the land made for the water (`landform/places.rs`).
    pub places: crate::landform::places::Places,
    /// The start point search also looks on a finer grid when the 20 m
    /// grid has no flat place (`HighlandsParams::fine_start`).
    pub fine_start: bool,
    /// The start point from before the ledges, which keep away from it.
    /// `None`: `start_point` looks for it.
    pub start: Option<(f32, f32)>,
    /// The ground heights in metres.
    pub heights: HeightMap,
    /// For each sample: 255 in the bed of a dry river, 0 away from it.
    pub riverbed: Vec<u8>,
    /// For each sample: 255 on a dry lake bed, 0 away from it.
    pub lakebed: Vec<u8>,
    /// The lakes and ponds (S-160).
    pub water: Water,
    /// The impact craters, the largest first (`craters.rs`).
    pub craters: Vec<crate::craters::Crater>,
    /// The plain that the dunes lie on (`dunes.rs`).
    pub sand_plain: Option<crate::dunes::SandPlain>,
    /// How deep the sand of the dunes is, for each sample: 255 is half a metre
    /// and more. Empty in a zone with no dunes (`dunes.rs`).
    pub dunes: Vec<u8>,
    /// How much bare rock shows in the gentle ground, for each sample (255: no
    /// soil at all). Empty in a zone where all of it is soil.
    pub bare: Vec<u8>,
    /// The lava flows (`lava.rs`).
    pub lava: crate::lava::Lava,
    /// The round holes with a lake (`holes.rs`).
    pub holes: Vec<crate::holes::Hole>,
    /// The stone towers (`karst.rs`).
    pub towers: Vec<crate::karst::Tower>,
    /// The ash volcanoes, the largest first (`cones.rs`).
    pub cones: Vec<crate::cones::Cone>,
    /// The slot canyons (`slots.rs`).
    pub slots: Vec<crate::slots::Slot>,
    /// The layers of the rock and their colours (`strata.rs`).
    pub strata: Option<crate::strata::Strata>,
}

/// The ground types at one place. Each value is a part from 0 to 1.
/// The colours and the grip of the ground come from these values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// 0 is soil, 1 is rock.
    pub rock: f32,
    /// The colour band of the rock: 0 is rust rock, 1 is ash rock.
    pub ash: f32,
    /// 1 on a dry lake bed.
    pub lake: f32,
    /// 1 on the sand of a dry riverbed.
    pub sand: f32,
    /// 1 under the water of a lake or a pond.
    pub water: f32,
}

impl Ground {
    /// Gives the grip of the ground from the grip of each ground type.
    /// A grip of 1 holds fully. A grip of 0 does not hold.
    pub fn grip(&self, rust_rock: f32, ash_rock: f32, soil: f32, sand: f32) -> f32 {
        let rock = rust_rock + (ash_rock - rust_rock) * self.ash;
        let ground = soil + (rock - soil) * self.rock;
        ground + (sand - ground) * self.sand
    }

    /// Gives the name of the main ground type: "water", "sand", "lake
    /// bed", "ash rock", "rust rock" or "soil".
    pub fn name(&self) -> &'static str {
        if self.water >= 0.5 {
            "water"
        } else if self.sand >= 0.5 {
            "sand"
        } else if self.lake >= 0.5 {
            "lake bed"
        } else if self.rock >= 0.5 {
            if self.ash >= 0.5 {
                "ash rock"
            } else {
                "rust rock"
            }
        } else {
            "soil"
        }
    }
}

/// Ridged noise: the absolute value of noise, turned over. The zero
/// lines of the noise become sharp ridges. The result is from 0 to 1.
pub(crate) fn ridged(
    x: f32,
    y: f32,
    seed: u32,
    octaves: u32,
    rounding: f32,
    valley_at: f32,
) -> f32 {
    let mut sum = 0.0;
    let mut norm = 0.0;
    let mut amp = 1.0;
    let mut freq = 1.0;
    let mut weight = 1.0;
    for i in 0..octaves {
        let n = gradient_noise(
            x * freq,
            y * freq,
            seed.wrapping_add(i.wrapping_mul(0x51ED_270B)),
        );
        // A soft absolute value. The ridge is round on top, thus the
        // slope has no sudden change of direction.
        let n = n.value / valley_at;
        let soft_abs = (n * n + rounding * rounding).sqrt() - rounding;
        let r = 1.0 - soft_abs.min(1.0);
        let r = r * r * weight;
        // A high layer makes the next layer stronger: ridges get detail,
        // valleys stay smooth.
        weight = (r * 2.0).clamp(0.0, 1.0);
        sum += r * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.1;
    }
    sum / norm
}

/// The base terrain before erosion, in metres, at a world position.
pub(crate) fn base_height(wx: f32, wz: f32, seed: u32, p: &HighlandsParams) -> f32 {
    let (qx, qz) = (wx / p.warp_wavelength_m, wz / p.warp_wavelength_m);
    let warp_x = fbm(qx, qz, seed ^ 0x1111_1111, 3, 2.0, 0.5).value;
    let warp_z = fbm(qx + 5.2, qz + 1.3, seed ^ 0x2222_2222, 3, 2.0, 0.5).value;
    let x = (wx + warp_x * p.warp_amount_m) / p.ridge_wavelength_m;
    let z = (wz + warp_z * p.warp_amount_m) / p.ridge_wavelength_m;

    let r = ridged(
        x,
        z,
        seed ^ 0x3333_3333,
        p.ridge_octaves,
        p.ridge_rounding,
        p.valley_at,
    );
    let r = crate::detmath::pow(r, p.ridge_sharpness);

    let m = fbm(
        wx / p.massif_wavelength_m,
        wz / p.massif_wavelength_m,
        seed ^ 0x4444_4444,
        2,
        2.0,
        0.5,
    );
    let massif = 1.0 - p.massif_amount * (0.5 - 0.5 * m.value).clamp(0.0, 1.0);
    let floor = fbm(
        wx / p.floor_wavelength_m,
        wz / p.floor_wavelength_m,
        seed ^ 0xAAAA_AAAA,
        3,
        2.0,
        0.5,
    );
    r * massif * p.relief_m + (floor.value * 0.5 + 0.5) * p.floor_height_m
}

/// Removes thin spikes and thin holes. A sample that is much higher or
/// lower than the mean of its 4 neighbours moves toward that mean.
fn remove_spikes(mut map: HeightMap, max_bend: f32) -> HeightMap {
    let size = map.size;
    for _ in 0..3 {
        let before = map.clone();
        map.data
            .par_chunks_mut(size)
            .enumerate()
            .for_each(|(z, row)| {
                let zi = z as isize;
                for (x, h) in row.iter_mut().enumerate() {
                    let xi = x as isize;
                    let mean = (before.get(xi - 1, zi)
                        + before.get(xi + 1, zi)
                        + before.get(xi, zi - 1)
                        + before.get(xi, zi + 1))
                        * 0.25;
                    *h = h.clamp(mean - max_bend, mean + max_bend);
                }
            });
    }
    map
}

/// Makes a zone of scorched highlands.
///
/// `size` is the number of samples on each side. `spacing` is the
/// distance between samples in metres. The same seed and settings
/// always make the same zone.
pub fn generate(seed: u32, size: usize, spacing: f32, params: &HighlandsParams) -> Zone {
    let half = size as f32 * 0.5;
    let world = |i: usize| (i as f32 - half) * spacing;
    let mut own = params.clone();
    if let Some(land) = &params.land {
        land.set(&mut own);
    }
    let params = &own;

    // Steps 1 and 2: the base terrain.
    let land = params
        .land
        .map(|l| crate::landform::base(&l, params, size, spacing, crate::dunes::wind(seed)));
    let mut base = match &land {
        Some(land) => land.heights.clone(),
        None => HeightMap::from_fn(size, spacing, |x, z| {
            base_height(world(x), world(z), seed, params)
        }),
    };
    let sand_plain = crate::dunes::sand_plain(&base, seed, &params.dunes);
    if let Some(plain) = &sand_plain {
        crate::dunes::stamp(&mut base, plain);
    }
    let craters = crate::craters::craters(&base, seed, &params.craters);
    crate::craters::stamp(&mut base, &craters);
    let base = base;
    let (lo, hi) = base.min_max();
    let mid = (lo + hi) * 0.5;
    let half_range = ((hi - lo) * 0.5).max(1e-3);

    // Steps 3 and 4: the erosion filter and the fine roughness.
    let length = params.erosion_length_m;
    let reach = ((params.slope_radius_m / spacing).round() as isize).max(1);
    let run = 2.0 * reach as f32 * spacing;
    let eroded = HeightMap::from_fn(size, spacing, |x, z| {
        let (xi, zi) = (x as isize, z as isize);
        let h = base.get(xi, zi);
        // A landform says where the gullies cut.
        let gullies = land.as_ref().map_or(1.0, |l| l.gullies[z * size + x]);
        let fine = |wx: f32, wz: f32| {
            let detail = fbm(
                wx / params.detail_wavelength_m,
                wz / params.detail_wavelength_m,
                seed ^ 0x6666_6666,
                3,
                2.0,
                0.5,
            );
            detail.value * params.detail_height_m
        };
        if gullies < 0.01 {
            return h + fine(world(x), world(z));
        }
        let slope = (
            (base.get(xi + reach, zi) - base.get(xi - reach, zi)) / run,
            (base.get(xi, zi + reach) - base.get(xi, zi - reach)) / run,
        );
        let (wx, wz) = (world(x), world(z));
        let fade_target = (h - mid) / half_range;
        let e = erosion_filter(
            (wx / length, wz / length),
            slope,
            fade_target,
            &params.erosion,
            seed ^ 0x5555_5555,
        );
        match &land {
            None => h + e.height * length + fine(wx, wz),
            Some(l) => l.beds(h + e.height * length * gullies, wx, wz) + fine(wx, wz),
        }
    });

    let mut eroded = remove_spikes(eroded, params.max_bend_m);
    // The layers of the rock: the ledges of the cliffs and the colours have the
    // same ones.
    let strata = match (&land, &params.geology) {
        (Some(l), Some(g)) => {
            let (low, high) = eroded.min_max();
            let high = high + params.valleys.rise_m;
            crate::strata::Strata::of(g, l.breaks.as_deref(), l.lean, (low, high))
        }
        _ => None,
    };
    // Sand and broken ice have no beds and no cliffs of rock.
    // (Nor do the soft steps of lime.)
    let rock = params
        .land
        .is_some_and(|l| !l.kind.loose() && l.kind != crate::landform::Kind::Pools);
    let mut rivers = None;
    if let (true, Some(l), Some(g)) = (rock, &params.land, &params.geology) {
        let level = land.as_ref().and_then(|b| b.sea).filter(|_| l.sea > 0.0);
        let wide = land.as_ref().and_then(|b| b.cataract.as_ref());
        let first = wide.map(|_| eroded.data.clone());
        rivers = crate::landform::valleys::cut(
            &mut eroded,
            &params.valleys,
            strata.as_ref(),
            level,
            land.as_ref().and_then(|b| b.inflow),
            g,
        );
        // A wide river made its bed, its edge and its gorge itself: the rain
        // and the small streams do not tear them.
        if let (Some(wide), Some(first)) = (wide, first) {
            let (n, m) = (eroded.size, eroded.spacing);
            let at = |v: usize| (v as f32 - n as f32 * 0.5) * m;
            let keep = |i: usize| 1.0 - smoothstep(8.0, 70.0, wide.off(at(i % n), at(i / n)));
            eroded.data.par_iter_mut().enumerate().for_each(|(i, h)| {
                *h += (first[i] - *h) * keep(i);
            });
        }
        let bench = params.valleys.bench;
        crate::landform::benches::cut(&mut eroded, strata.as_ref(), g, rivers.as_ref(), bench);
        // A bare dome stands because its rock has no cracks: it stays round.
        if l.kind != crate::landform::Kind::Domes {
            crate::landform::cliffs::joints(&mut eroded, g);
        }
        crate::landform::cliffs::ledges(&mut eroded, strata.as_ref(), g);
        // The wide fall needs its river bed as it is.
        if l.kind != crate::landform::Kind::GreatFall {
            crate::landform::cliffs::runnels(&mut eroded, g);
            crate::landform::flats::roll(&mut eroded, g);
            // The last of them, so the small runnels do not hide the flat faces.
            if l.kind != crate::landform::Kind::Domes {
                crate::landform::facets::cut(&mut eroded, g, rivers.as_ref());
            }
        }
    }
    if let Some(b) = land.as_ref().filter(|b| rock && b.cataract.is_none()) {
        if let (Some(_), Some(r)) = (b.inflow, &rivers) {
            let half = 0.45 * params.river_max_width_m;
            crate::landform::valleys::open_way(&mut eroded, &r.way, half);
        }
    }
    let sea = match (&params.land, &params.geology) {
        (Some(l), Some(g)) if l.sea > 0.0 => Some(crate::landform::sea::flood(
            &mut eroded,
            l.sea,
            land.as_ref().and_then(|b| b.sea),
            g,
        )),
        _ => None,
    };
    // The land before the cuts of the places and the water.
    let mut before = match params.land {
        Some(l) if rock && l.kind != crate::landform::Kind::GreatFall => eroded.data.clone(),
        _ => Vec::new(),
    };
    // The places where water and rock made each other.
    let places = match (&params.land, &params.geology) {
        (Some(_), Some(g)) if rock => {
            let w = &params.water;
            let part = 0.5 * (w.lake_part_min + w.lake_part_max);
            let fill = part + (1.0 - part) * w.full_lake_chance;
            let plan = land.as_ref().and_then(|l| l.cataract.as_ref());
            crate::landform::places::choose(
                &eroded,
                g,
                fill,
                params.land.is_some_and(|l| l.kind.great()),
                |at, r| {
                    // A great river does not run through a ring lake or a maze.
                    plan.is_none_or(|p| p.far_from(at, r + 20.0))
                        && rivers.as_ref().is_none_or(|v| v.far_from(at, r + 12.0))
                },
            )
        }
        _ => Default::default(),
    };
    places.stamp(&mut eroded);
    if params
        .land
        .is_some_and(|l| l.kind != crate::landform::Kind::Ranges)
    {
        if params
            .land
            .is_some_and(|l| l.kind == crate::landform::Kind::Sheer)
        {
            crate::landform::no_steeper(&mut eroded, 9.5);
        }
        crate::landform::dress(&mut eroded);
    }
    let holes = crate::holes::holes(&eroded, seed, &params.holes);
    crate::holes::cut(&mut eroded, &holes);
    let towers = crate::karst::towers(&eroded, seed, &params.karst);
    crate::karst::stamp(&mut eroded, &towers);
    let cones = crate::cones::cones(&eroded, seed, &params.cones, params.lava.flows > 0);
    let bare = eroded.data.clone();
    crate::cones::stamp(&mut eroded, &cones);
    // A cone is loose ash: it has no ledges.
    for ((b, a), c) in before.iter_mut().zip(&bare).zip(&eroded.data) {
        if a != c {
            *b = *c;
        }
    }
    drop(bare);
    let eroded = eroded;

    // Step 5: drainage on a grid with fewer samples.
    let step = params.drainage_step.max(1);
    let csize = size.div_ceil(step);
    let cell_m = spacing * step as f32;
    let coarse: Vec<f32> = (0..csize * csize)
        .map(|i| eroded.get(((i % csize) * step) as isize, ((i / csize) * step) as isize))
        .collect();
    // The lakes in the round holes stand low.
    let mut own = params.clone();
    let bowls = |hot: bool| -> Vec<([f32; 2], f32)> {
        let some = cones.iter().filter(|c| c.hot == hot);
        some.map(crate::cones::Cone::bowl).collect()
    };
    let mut low: Vec<_> = holes.iter().map(|h| (h.at, h.radius_m)).collect();
    low.extend(bowls(false));
    own.water.low_lakes = crate::holes::cells(&low, csize, cell_m);
    own.water.no_lakes = crate::holes::cells(&bowls(true), csize, cell_m);
    let params = &own;
    let index = |w: f32| (((w / spacing + half) / step as f32) as usize).min(csize - 1);
    let keep = places.keep(csize, |i| ((i * step) as f32 - half) * spacing);
    let PartialFill {
        mut fill,
        lake,
        basins,
    } = partial_fill_basins(
        &coarse,
        csize,
        0.0005 * cell_m,
        params.shallow_basin_m,
        params.lake_floor_part,
        keep.as_deref(),
        params.land.map(|_| seed ^ 0x0BE2_D5A1),
    );
    let mut basins = basins;
    let cell_at = |p: [f32; 2]| index(p[1]) * csize + index(p[0]);
    let mut own = params.clone();
    let found = basins.len();
    basins.extend(places.behind_of(&basins, cell_at));
    let place_of = |c: usize| [c % csize, c / csize].map(|i| ((i * step) as f32 - half) * spacing);
    own.water.stands = places.stands_of(&basins, place_of);
    if let Some(level) = sea {
        let mut all = crate::landform::sea::stands(level, &basins);
        all.extend(&own.water.stands);
        all.sort_by_key(|s| s.0);
        all.dedup_by_key(|s| s.0);
        own.water.stands = all;
    }
    let params = &own;
    let mut surface: Vec<f32> = coarse.iter().zip(&fill).map(|(h, f)| h + f).collect();
    // The wet flow (S-162): a full lake passes its water on at its spill
    // cell, and a closed lake keeps it. The riverbeds and the rivers use
    // this flow.
    let full = full_lake_plateaus(
        &basins[..found],
        csize,
        seed,
        &params.water,
        0.0005 * cell_m,
    );
    let mut routing: Vec<f32> = surface
        .iter()
        .zip(&full)
        .map(|(&s, &f)| if f.is_nan() { s } else { f })
        .collect();
    let mut rain = flow(&routing, csize);
    if let Some((at, area)) = land.as_ref().and_then(|l| l.inflow) {
        add_inflow(&mut rain, cell_at(at), area / (cell_m * cell_m));
    }
    for (at, area) in &places.springs {
        add_inflow(&mut rain, cell_at(*at), area / (cell_m * cell_m));
    }

    if params.land.is_some() {
        let least = params.river_min_area_m2 / (cell_m * cell_m);
        let wide = |area: f32| {
            (params.river_min_width_m * (area / least).max(1.0).sqrt())
                .min(params.river_max_width_m)
                / cell_m
        };
        let on = |i: usize| !lake[i] && full[i].is_nan();
        rain.join_beside(&routing, csize, least, wide, on);
        // No river stays on a rib of rock: it saws a gap into it, as deep as
        // the land after the rib lets it. Where that is not enough, a small
        // stream does not come this way: it starts below the rib.
        let mut away = vec![false; csize * csize];
        let sides_of = |land: &[f32], i: usize, r: usize, area: f32| {
            let (x, z) = ((i % csize) as f32, (i / csize) as f32);
            let (dx, dz) = ((r % csize) as f32 - x, (r / csize) as f32 - z);
            let out = (wide(area) * 0.5 + RIB_M / cell_m) / dx.hypot(dz);
            let side = |s: f32| {
                let of = |v: f32| v.round().clamp(0.0, csize as f32 - 1.0) as usize;
                land[of(z + dx * out * s) * csize + of(x - dz * out * s)]
            };
            side(1.0).max(side(-1.0))
        };
        for &i in rain.order.iter().rev() {
            let (i, r) = (i as usize, rain.receiver[i as usize] as usize);
            if r == i || rain.area[i] < least || !on(i) {
                continue;
            }
            let top = sides_of(&surface, i, r, rain.area[i]) + RIB_TOP_M;
            if surface[i] > top {
                surface[i] = top.max(surface[r]);
                routing[i] = surface[i];
            }
        }
        // Two streams side by side saw away the ground between them, and the
        // higher one stood on a rib again.
        let mut cut = surface.clone();
        for &i in &rain.order {
            let i = i as usize;
            if rain.area[i] < least || !on(i) {
                continue;
            }
            let (x, z) = ((i % csize) as isize, (i / csize) as isize);
            for (dx, dz) in (-3..=3).flat_map(|a| (-3..=3).map(move |b| (a, b))) {
                let (x, z) = (x + dx, z + dz);
                if x >= 0 && z >= 0 && (x as usize) < csize && (z as usize) < csize {
                    let off = ((dx * dx + dz * dz) as f32).sqrt() * cell_m;
                    let bank = surface[i] + 0.8 * (off - RIB_TOP_M).max(0.0);
                    let c = &mut cut[z as usize * csize + x as usize];
                    *c = c.min(bank);
                }
            }
        }
        for &i in rain.order.iter().rev() {
            let (i, r) = (i as usize, rain.receiver[i as usize] as usize);
            if r == i || rain.area[i] < least || !on(i) {
                continue;
            }
            let sides = sides_of(&cut, i, r, rain.area[i]);
            away[i] =
                away[r] || surface[i] > sides + RIB_MOST_M && rain.area[i] < RIB_STREAM * least;
        }
        for (area, away) in rain.area.iter_mut().zip(&away) {
            if *away {
                *area = 0.0;
            }
        }
    }

    // A river that runs into a basin makes a lake there, also in a dry land. (It
    // stopped dead at the edge of the dry bed.)
    let mut own = params.clone();
    if params.land.is_some() {
        let wet = params.water.wet_min_area_m2 / (cell_m * cell_m);
        for b in basins.iter().filter(|b| b.deep) {
            let dry = lake_part(b, seed, &params.water) <= 0.0
                && params.water.no_lakes.binary_search(&b.floor_cell).is_err();
            if dry && b.cells.iter().any(|&c| rain.area[c as usize] >= wet) {
                let deep = 1.5 + 6.0 * crate::water::rand(b.spill_cell, seed, 27);
                let part = (deep / (b.spill - b.floor).max(0.1)).min(0.85);
                let stands = &mut own.water.stands;
                match stands.binary_search_by_key(&b.floor_cell, |s| s.0) {
                    Ok(i) => stands[i].1 = part,
                    Err(i) => stands.insert(i, (b.floor_cell, part)),
                }
            }
        }
    }
    let params = &own;

    // Some shallow basins away from the rivers keep their hollow: they
    // become ponds. The flow above still uses the filled surface, thus
    // the rivers do not change.
    let cell_area = cell_m * cell_m;
    let ponds = choose_ponds(&basins[..found], cell_area, seed, &params.water, |c| {
        rain.area[c as usize] * cell_area >= params.river_min_area_m2
    });
    for &p in &ponds {
        for &c in &basins[p].cells {
            fill[c as usize] = 0.0;
        }
    }

    // Put the fill on the full grid. `fill_at` gives the depth of the fill.
    let cell = |cx: isize, cz: isize| {
        let max = csize as isize - 1;
        cz.clamp(0, max) as usize * csize + cx.clamp(0, max) as usize
    };
    let fill_at = |cx: isize, cz: isize| fill[cell(cx, cz)];
    let lake_at = |cx: isize, cz: isize| if lake[cell(cx, cz)] { 1.0 } else { 0.0 };
    let mut heights = eroded;
    let mut lakebed = vec![0u8; size * size];
    heights
        .data
        .par_chunks_mut(size)
        .zip(lakebed.par_chunks_mut(size))
        .enumerate()
        .for_each(|(z, (row, lake_row))| {
            let fz = z as f32 / step as f32;
            let z0 = fz.floor();
            let tz = fz - z0;
            for (x, (h, lake)) in row.iter_mut().zip(lake_row.iter_mut()).enumerate() {
                let fx = x as f32 / step as f32;
                let x0 = fx.floor();
                let tx = fx - x0;
                let (cx, cz) = (x0 as isize, z0 as isize);
                let top = fill_at(cx, cz) * (1.0 - tx) + fill_at(cx + 1, cz) * tx;
                let bottom = fill_at(cx, cz + 1) * (1.0 - tx) + fill_at(cx + 1, cz + 1) * tx;
                let fill = top * (1.0 - tz) + bottom * tz;
                *h += fill;
                let top = lake_at(cx, cz) * (1.0 - tx) + lake_at(cx + 1, cz) * tx;
                let bottom = lake_at(cx, cz + 1) * (1.0 - tx) + lake_at(cx + 1, cz + 1) * tx;
                *lake = ((top * (1.0 - tz) + bottom * tz) * 255.0) as u8;
            }
        });

    // Cut the riverbeds (S-249). Each river cell stamps a capsule along
    // the line to its receiver: the bed and the width go linearly from
    // one cell to the next. A disc with the flat bed of its cell made a
    // staircase of 2 m treads on a steep bed, and a comb on a diagonal.
    // A cell whose receiver has no riverbed (a mouth) stamps a disc.
    // For each sample, the stamp with the most effect wins, then the
    // nearest river line, then the lower bed. Thus the order of the
    // stamps does not change the result.
    let cataract = land.as_ref().and_then(|l| l.cataract.as_ref());
    let natural_width = |i: usize| {
        let area = rain.area[i] * cell_area;
        // A river stops at the shore of a dry lake and of a full lake.
        if area < params.river_min_area_m2 || lake[i] || !full[i].is_nan() {
            return 0.0;
        }
        // No river cuts the bed of the wide one.
        let [x, z] = place_of(i);
        if cataract.is_some_and(|c| c.keeps(x, z)) {
            return 0.0;
        }
        (params.river_min_width_m * (area / params.river_min_area_m2).sqrt())
            .min(params.river_max_width_m)
            // The discs of two river cells must touch.
            .max(cell_m * 1.5)
    };
    let natural: Vec<f32> = (0..csize * csize).map(natural_width).collect();
    // The width of each waterfall (2026-12-19): a creek to a fall as
    // wide as Niagara. The channel of a fall is cut as wide as the fall,
    // so the width is chosen here, before the beds (`fall_shape.rs`).
    let mut still = vec![false; csize * csize];
    for (i, s) in still.iter_mut().enumerate() {
        *s = lake[i] || !full[i].is_nan();
    }
    for &pi in &ponds {
        for &c in &basins[pi].cells {
            still[c as usize] = true;
        }
    }
    let wet: Vec<bool> = (0..csize * csize)
        .map(|i| natural[i] > 0.0 && rain.area[i] * cell_area >= params.water.wet_min_area_m2)
        .collect();
    let shaped = shape_falls(
        &ShapeInput {
            csize,
            step,
            cell_m,
            receiver: &rain.receiver,
            order: &rain.order,
            surface: &routing,
            natural: &natural,
            wet: &wet,
            still: &still,
            heights: &heights,
        },
        seed,
        &params.falls,
    );
    let widths = shaped.width.clone();
    let river_width = |i: usize| widths[i];
    // The band of a bed stamp outside its flat bed: 0.9 widths for a
    // natural river, but a wide fall channel gets steeper sides (a
    // gorge), so it does not cut away the hills beside it.
    let band = |w: f32, w0: f32| {
        (w * 0.9)
            .min(w0 * 0.9 + 6.0 + 0.3 * (w - w0).max(0.0))
            .min(params.river_max_bank_m)
    };
    // The level of each riverbed. Go from the lowest cell to the highest
    // cell. A bed is never lower than the bed after it, thus a river
    // does not cut a hole where it stops. The depth comes from the
    // natural width: a wide fall channel is wide and shallow.
    let mut bed_level = routing.clone();
    for &i in rain.order.iter().rev() {
        let i = i as usize;
        let width = river_width(i);
        if width > 0.0 {
            let after = bed_level[rain.receiver[i] as usize];
            bed_level[i] = (surface[i]
                - (natural[i] * params.river_depth_ratio).min(params.river_max_depth_m))
            .max(after);
        }
    }
    // The cliff of each fall: the bed drops in the first part of the
    // reach and is flat below it (a pool and an apron), so a fall drops
    // over an edge, not down a long even ramp. The bed never rises
    // downstream, so the order of the beds holds.
    for (cells, part) in &shaped.reaches {
        if *part >= 0.999 || cells.len() < 3 {
            continue;
        }
        let (lip, foot) = (cells[0] as usize, cells[cells.len() - 1] as usize);
        let (top, bottom) = (bed_level[lip], bed_level[foot]);
        let mut run = vec![0.0f32; cells.len()];
        for k in 1..cells.len() {
            let (a, b) = (cells[k - 1] as usize, cells[k] as usize);
            let diag = a % csize != b % csize && a / csize != b / csize;
            run[k] = run[k - 1]
                + if diag {
                    cell_m * std::f32::consts::SQRT_2
                } else {
                    cell_m
                };
        }
        let total = run[cells.len() - 1].max(1e-3);
        // A wide fall drops over a steep cliff, never steeper than
        // `steep_slope_wide`, so its sheet falls free of the rock: on a
        // gentler cliff the sheet lay on the rock (2026-12-20).
        let mut part = *part;
        if shaped.width[lip] >= params.falls.class_widths[3].0 {
            let steep = ((top - bottom) / params.falls.steep_slope_wide).max(cell_m * 2.0);
            part = part.min(steep / total);
        }
        for (k, &c) in cells.iter().enumerate().skip(1) {
            let t = (run[k] / total / part).min(1.0);
            // A rounded lip: the bed starts to drop gently.
            let drop = t * t * (3.0 - 2.0 * t) * 0.3 + t * 0.7;
            bed_level[c as usize] = top + (bottom - top) * drop;
        }
    }
    let mut best_f = vec![0.0f32; size * size];
    let mut best_bed = vec![0.0f32; size * size];
    let mut best_d = vec![f32::MAX; size * size];
    // The river cell whose stamp wins at each sample (S-162): the nearer
    // end of the capsule.
    let mut best_cell = vec![u32::MAX; size * size];
    let mut riverbed = vec![0u8; size * size];
    for (i, &bed) in bed_level.iter().enumerate() {
        let width = river_width(i);
        if width <= 0.0 {
            continue;
        }
        let r = rain.receiver[i] as usize;
        let r_width = if r != i { river_width(r) } else { 0.0 };
        // The capsule goes from cell i to cell r, or is a disc at i.
        let (r, r_width, r_bed) = if r_width > 0.0 {
            (r, r_width, bed_level[r])
        } else {
            (i, width, bed)
        };
        let (ax, az) = (((i % csize) * step) as f32, ((i / csize) * step) as f32);
        let (bx, bz) = (((r % csize) * step) as f32, ((r / csize) * step) as f32);
        let (sx, sz) = (bx - ax, bz - az);
        let len2 = sx * sx + sz * sz;
        let (w0, r_w0) = (natural[i], if r != i { natural[r] } else { natural[i] });
        let widest = width.max(r_width);
        let reach = ((widest * 0.5 + band(widest, w0.max(r_w0)) + spacing) / spacing).ceil();
        let (x0, x1) = (ax.min(bx) - reach, ax.max(bx) + reach);
        let (z0, z1) = (az.min(bz) - reach, az.max(bz) + reach);
        let (x0, x1) = (x0.max(0.0) as usize, (x1 as isize).min(size as isize - 1));
        let (z0, z1) = (z0.max(0.0) as usize, (z1 as isize).min(size as isize - 1));
        if x1 < 0 || z1 < 0 {
            continue;
        }
        for z in z0..=z1 as usize {
            for x in x0..=x1 as usize {
                let (px, pz) = (x as f32, z as f32);
                let t = if len2 > 0.0 {
                    (((px - ax) * sx + (pz - az) * sz) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (qx, qz) = (ax + sx * t, az + sz * t);
                let dist = ((px - qx).powi(2) + (pz - qz).powi(2)).sqrt() * spacing;
                let w = width + (r_width - width) * t;
                let inner = w * 0.5;
                let outer = inner + band(w, w0 + (r_w0 - w0) * t) + spacing;
                if dist >= outer {
                    continue;
                }
                let here = bed + (r_bed - bed) * t;
                let f = 1.0 - smoothstep(inner, outer, dist);
                let idx = z * size + x;
                // The most effect wins, then the nearest river line, then
                // the lower bed. In the middle of a bed every stamp has
                // the full effect: the nearest line gives the bed, so a
                // lower cell does not flatten the cell beside it.
                let wins = f > best_f[idx]
                    || (f == best_f[idx]
                        && (dist < best_d[idx] || (dist == best_d[idx] && here < best_bed[idx])));
                if wins {
                    best_f[idx] = f;
                    best_d[idx] = dist;
                    best_bed[idx] = here;
                    best_cell[idx] = if t < 0.5 { i as u32 } else { r as u32 };
                }
                let mask = 1.0 - smoothstep(inner * 0.8, inner * 1.6 + spacing, dist);
                let mask = (mask * 255.0) as u8;
                if mask > riverbed[idx] {
                    riverbed[idx] = mask;
                }
            }
        }
    }
    let max_raise = params.river_min_width_m * params.river_depth_ratio;
    for (((h, &f), &bed), &cell) in heights
        .data
        .iter_mut()
        .zip(&best_f)
        .zip(&best_bed)
        .zip(&best_cell)
    {
        if f > 0.0 {
            // The bed follows the river line. It cuts high ground, and it
            // fills small holes (more in the wide channel of a fall).
            let fill = if cell == u32::MAX {
                0.0
            } else {
                shaped.fill[cell as usize]
            };
            let target = bed.min(*h + max_raise + fill);
            *h += (target - *h) * f;
        }
    }

    // The lip of a wide fall (2026-12-20, Mikey: wide falls looked like a
    // dam gate). Inside the channel, the ground follows the bed profile of
    // the reach, but the cliff edge is curved: the sides drop later than
    // the middle (a horseshoe, seeded depth), so the lip is not a ruler
    // line. (Noise across the channel stood out as rock pillars on the
    // steep cliff; the sheet's own torn edge and breaks are enough.)
    for (cells, _) in &shaped.reaches {
        let w = widths[cells[0] as usize];
        if w < params.falls.class_widths[3].0 || cells.len() < 3 {
            continue;
        }
        let raw: Vec<(f32, f32)> = cells
            .iter()
            .map(|&c| {
                let c = c as usize;
                (((c % csize) * step) as f32, ((c / csize) * step) as f32)
            })
            .collect();
        // The cells zigzag (diagonal steps); on a steep cliff the nearest
        // point of a zigzag line jumps, and the rock showed spikes. A
        // smoothed line gives an even distance along the reach.
        let pts: Vec<(f32, f32)> = (0..raw.len())
            .map(|k| {
                let (a, b) = (k.saturating_sub(3), (k + 3).min(raw.len() - 1));
                let n = (b - a + 1) as f32;
                let (sx, sz) = raw[a..=b]
                    .iter()
                    .fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
                (sx / n, sz / n)
            })
            .collect();
        let beds: Vec<f32> = cells.iter().map(|&c| bed_level[c as usize]).collect();
        let mut run = vec![0.0f32; pts.len()];
        for k in 1..pts.len() {
            run[k] =
                run[k - 1] + ((pts[k].0 - pts[k - 1].0).hypot(pts[k].1 - pts[k - 1].1)) * spacing;
        }
        let total = run[pts.len() - 1];
        let profile = |s: f32| {
            let s = s.clamp(0.0, total);
            let k = run.partition_point(|&r| r <= s).clamp(1, run.len() - 1);
            let t = (s - run[k - 1]) / (run[k] - run[k - 1]).max(1e-3);
            beds[k - 1] + (beds[k] - beds[k - 1]) * t
        };
        let key = cells[0];
        let horseshoe = w * params.falls.lip_curve_part * crate::water::rand(key, seed, 70);
        let half_w = w * 0.5;
        let reach = (half_w / spacing).ceil() + 2.0;
        let (mut x0, mut x1, mut z0, mut z1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for &(x, z) in &pts {
            x0 = x0.min(x - reach);
            x1 = x1.max(x + reach);
            z0 = z0.min(z - reach);
            z1 = z1.max(z + reach);
        }
        let (x0, x1) = (x0.max(0.0) as usize, (x1.max(0.0) as usize).min(size - 1));
        let (z0, z1) = (z0.max(0.0) as usize, (z1.max(0.0) as usize).min(size - 1));
        for z in z0..=z1 {
            for x in x0..=x1 {
                let (px, pz) = (x as f32, z as f32);
                // The nearest point of the reach line: along and across.
                let mut best: Option<(f32, f32, f32, bool, bool)> = None;
                for k in 1..pts.len() {
                    let (a, b) = (pts[k - 1], pts[k]);
                    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
                    let len2 = (dx * dx + dz * dz).max(1e-6);
                    let t_raw = ((px - a.0) * dx + (pz - a.1) * dz) / len2;
                    let t = t_raw.clamp(0.0, 1.0);
                    // Before the lip of the reach.
                    let outside = k == 1 && t_raw < 0.0;
                    // Past the foot of the reach.
                    let past = k == pts.len() - 1 && t_raw > 1.0;
                    let (qx, qz) = (a.0 + dx * t, a.1 + dz * t);
                    let d2 = (px - qx).powi(2) + (pz - qz).powi(2);
                    let cross = (dx * (pz - a.1) - dz * (px - a.0)) / len2.sqrt();
                    if best.is_none_or(|bb| d2 < bb.0) {
                        // Above the lip, the distance is negative.
                        let tt = if outside { t_raw } else { t };
                        let along = run[k - 1] + (run[k] - run[k - 1]) * tt;
                        best = Some((d2, along, cross, outside, past));
                    }
                }
                // Above the lip it eases: it flattened half a disc as wide
                // as the fall there, an 8 m step cut under the river above
                // the lip (2026-12-20, seed 1, where the bear went under the
                // ground).
                let Some((d2, along, cross, above, below)) = best else {
                    continue;
                };
                let o = cross * spacing;
                if d2.sqrt() * spacing > half_w || o.abs() > half_w {
                    continue;
                }
                let idx = z * size + x;
                if best_f[idx] < 0.999 {
                    continue;
                }
                let u = o / half_w;
                let shifted = along - horseshoe * u * u;
                heights.data[idx] = if above {
                    // Above the lip the ground eases to the lip over
                    // `lip_ease_m` upstream and 6 m toward the sides, so the
                    // pass leaves no wall or step.
                    let h = heights.data[idx];
                    let ease = ((half_w - o.abs()) / 6.0).clamp(0.0, 1.0)
                        * (1.0 + along.min(0.0) / params.falls.lip_ease_m).clamp(0.0, 1.0);
                    h + (profile(shifted) - h) * ease
                } else if below {
                    // Past the foot the river has its own bed. This pass must
                    // not lift it: half a disc as wide as the fall, at the
                    // height of the foot, was a wall under the river (seed
                    // 33, (-178, 598), 20 m).
                    heights.data[idx].min(profile(shifted))
                } else {
                    profile(shifted)
                };
            }
        }
    }

    lower_bed_spires(&mut heights, &riverbed, params);

    // The lakes (all deep basins) and the ponds get their water.
    let mut candidates: Vec<Candidate> = basins
        .iter()
        .filter(|b| b.deep)
        .map(|basin| Candidate {
            basin,
            kind: WaterKind::Lake,
        })
        .collect();
    candidates.extend(ponds.iter().map(|&p| Candidate {
        basin: &basins[p],
        kind: WaterKind::Pond,
    }));
    let mut water = make_water(&heights, &candidates, csize, step, seed, &params.water);

    // A river that ends on dry ground goes on to the water below it.
    let mut beds = crate::river_ends::Beds {
        receiver: rain.receiver.clone(),
        order: rain.order.clone(),
        area: rain.area.clone(),
        width: widths.clone(),
        natural: natural.clone(),
        bed: bed_level.clone(),
    };
    if params.land.is_some() {
        let sizes = crate::river_ends::Sizes {
            cells: csize,
            step,
            wet: params.water.wet_min_area_m2 / cell_area,
            depth_ratio: params.river_depth_ratio,
            depth_m: (0.5, params.river_max_depth_m),
            seed,
        };
        beds.run_on(&water, &heights, sizes);
    }

    // The large riverbeds get water (S-162).
    add_rivers(
        &mut water,
        &mut heights,
        &RiverInput {
            coarse_size: csize,
            step,
            receiver: &beds.receiver,
            order: &beds.order,
            area_cells: &beds.area,
            width: &beds.width,
            natural_width: &beds.natural,
            bed: &beds.bed,
            depth_ratio: params.river_depth_ratio,
            max_depth_m: params.river_max_depth_m,
            max_bank_m: params.river_max_bank_m,
            stamp_cell: &best_cell,
        },
        seed,
        &params.water,
    );

    if let Some(mineral) = &params.water.mineral {
        mineral.fill(&mut water, seed);
    }

    let mut bare = Vec::new();
    // The ways under the bridges of the rifts.
    let mut under_bridges = Vec::new();
    // Each fall shapes its own ground, pools and water (`fall_site.rs`).
    crate::fall_site::build_sites(
        &mut heights,
        &mut riverbed,
        &mut water,
        shaped,
        seed,
        &params.falls,
        &params.water,
    );
    crate::water::deepen_shelves(&water, &mut heights);
    if params.land.is_some() {
        crate::rims::drop_undercut_falls(&mut water, &mut heights);
        crate::rims::bank_up_lakes(&mut water, &mut heights);
        crate::rims::drop_streams_on_walls(&mut water, &mut heights);
        crate::rims::settle_hanging(&mut water, &mut heights);
        crate::rims::drop_thin_arms(&mut water, &mut heights);
        crate::rims::fill_pits(&water, &mut heights);
        crate::rims::part_rivers(&mut water, &mut heights);
        crate::rims::ease_mouths(&mut water);
        crate::rims::mend(&mut water, &mut heights);
        crate::rims::ease_floors(&water, &mut heights);
        crate::rims::shave_fins(&water, &mut heights);
        if let Some(plan) = cataract {
            crate::cataract::build(plan, &mut water, &mut heights, seed);
        }
        crate::rims::thicken(&water, &mut heights);
        crate::rims::ease_slabs(&water, &mut heights);
        crate::fall_site::deepen_mouths(&water, &mut heights, &riverbed);
        if let (false, Some(g)) = (before.is_empty(), &params.geology) {
            crate::landform::cliffs::weather(&mut heights, &before, &water, strata.as_ref(), g);
            // The benches of the valleys are the steps of a slope. Low steps on
            // each hillside hid its shape.
            if params.valleys.cut <= 0.0 {
                crate::landform::cliffs::flights(&mut heights, &water, g);
            }
            crate::landform::cliffs::talus(&mut heights, &water, g);
            bare = crate::landform::pavement::show(&mut heights, &water, g);
        }
        crate::rims::clear_lost_falls(&mut water);
        crate::rims::forget_dry_cells(&mut water);
        crate::rims::share_looks(&mut water);
        crate::rims::sink_bumps(&water, &mut heights);
        // The crest of a dune beside a lagoon is round already. Lower, it lay under
        // the level of the water with no water on it.
        if params.land.map(|l| l.kind) != Some(crate::landform::Kind::Dunes) {
            crate::rims::round_crests(&water, &mut heights);
        } else {
            crate::water::crisp_shores(&water, &mut heights);
        }
        if let (true, Some(g)) = (rock, &params.geology) {
            under_bridges = crate::landform::rifts::open(&mut heights, &water, g);
            crate::landform::outcrops::stand(&mut heights, &water, g, &mut bare);
            crate::rims::shoulder_rivers(&water, &mut heights);
            crate::rims::ease_ribs(&water, &mut heights);
            crate::rims::join_split_falls(&mut water);
            crate::rims::narrow_falls(&mut water, &heights);
            crate::rims::free_buried_falls(&water, &mut heights);
            crate::rims::clear_lost_falls(&mut water);
            crate::landform::gorges::terrace(&mut heights, &water, g, &mut bare);
            crate::landform::gorges::blunt(&mut heights, &water);
        }
    }
    crate::holes::cut_ways(&mut heights, &water, &holes);
    crate::hot_lakes::heat(&mut water, &heights, params.water.hot_lakes, seed);
    let (carves, swims) = match (&params.land, &params.geology) {
        (Some(l), Some(g)) => {
            let mut made = places.dug(&heights, &water);
            made.append(&mut under_bridges);
            let all = crate::landform::ways(l, g, &heights, made);
            let swims = places.swims(&all, &heights, &water);
            (all, swims)
        }
        _ => Default::default(),
    };

    Zone {
        strata,
        seed,
        fine_start: params.fine_start,
        start: None,
        heights,
        riverbed,
        lakebed,
        water,
        towers,
        cones,
        craters,
        sand_plain,
        dunes: land.as_ref().map_or(Vec::new(), |l| l.sand.clone()),
        bare,
        lava: Default::default(),
        holes,
        slots: Vec::new(),
        geology: params.geology.clone(),
        land: params.land,
        carves,
        swims,
        places,
    }
}

/// Adds the water of a river that comes in from outside the zone at a cell. It
/// goes down with the rest of the rain.
fn add_inflow(rain: &mut crate::drainage::Flow, mut cell: usize, area: f32) {
    loop {
        rain.area[cell] += area;
        let next = rain.receiver[cell] as usize;
        if next == cell {
            return;
        }
        cell = next;
    }
}

/// Lowers the thin spires that the bed carving can leave in a riverbed
/// (2026-12-20, seed 99: a 4 m wide column 40 m over the gorge floor
/// beside a wide fall, where the stamps of two reaches meet and a few
/// samples keep their old height). A sample in or at the edge of a
/// riverbed that stands more
/// than `bed_spike_m` over nearly all of a ring around it (13 of 16
/// points, 3 m lower or more) takes the height of the highest point of
/// the ring. The ring reads the heights before the pass, so the
/// order of the samples does not matter. Two passes, for wider columns.
fn lower_bed_spires(heights: &mut HeightMap, riverbed: &[u8], params: &HighlandsParams) {
    let size = heights.size as isize;
    let r = params.bed_spike_ring_m / heights.spacing;
    let ring: Vec<(isize, isize)> = (0..16)
        .map(|k| {
            let (sn, cs) = crate::detmath::sin_cos(k as f32 * std::f32::consts::TAU / 16.0);
            ((cs * r).round() as isize, (sn * r).round() as isize)
        })
        .collect();
    for _ in 0..2 {
        let old = heights.data.clone();
        let lowered: Vec<(usize, f32)> = (0..old.len())
            .into_par_iter()
            .filter(|&i| riverbed[i] > 0)
            .filter_map(|i| {
                let (x, z) = ((i as isize) % size, (i as isize) / size);
                let g = old[i];
                let mut around = [0.0f32; 16];
                for (k, (dx, dz)) in ring.iter().enumerate() {
                    let (rx, rz) = ((x + dx).clamp(0, size - 1), (z + dz).clamp(0, size - 1));
                    around[k] = old[(rz * size + rx) as usize];
                }
                let below = around.iter().filter(|&&v| v < g - 3.0).count();
                let mean = around.iter().sum::<f32>() / 16.0;
                if below < 13 || g - mean <= params.bed_spike_m {
                    return None;
                }
                // The highest point of the ring: a spire comes down to
                // the ground around it, but a thin wall (a bank between a
                // river and lower ground) keeps its height, as the ring
                // meets the wall on both sides (2026-12-20: lowering such
                // a wall let a river over its bank, seed 4).
                let top = around.iter().copied().fold(f32::MIN, f32::max);
                Some((i, top.min(g)))
            })
            .collect();
        if lowered.is_empty() {
            break;
        }
        for (i, v) in lowered {
            heights.data[i] = v;
        }
    }
}

/// Gives the routing height of each cell of a full lake, or NaN (S-162).
///
/// A full lake is flat at its spill height, with a small rise of
/// `epsilon` for each cell away from its spill cell. Thus the wet flow
/// crosses the lake to its spill cell. The higher lakes come last, so a
/// full lake inside a higher full lake does not keep the water.
fn full_lake_plateaus(
    basins: &[Basin],
    size: usize,
    seed: u32,
    params: &WaterParams,
    epsilon: f32,
) -> Vec<f32> {
    let n = size * size;
    let mut out = vec![f32::NAN; n];
    let mut full: Vec<&Basin> = basins
        .iter()
        .filter(|b| b.deep && lake_part(b, seed, params) >= 1.0)
        .collect();
    full.sort_by(|a, b| {
        a.spill
            .total_cmp(&b.spill)
            .then(a.spill_cell.cmp(&b.spill_cell))
    });
    let mut steps = vec![u32::MAX; n];
    let mut queue = std::collections::VecDeque::new();
    for b in full {
        // The distance in cells from the spill cell, inside the basin.
        for &c in &b.cells {
            steps[c as usize] = u32::MAX - 1;
        }
        let (sx, sz) = (b.spill_cell as usize % size, b.spill_cell as usize / size);
        let around = |x: usize, z: usize| {
            let mut v = Vec::with_capacity(8);
            for dz in -1isize..=1 {
                for dx in -1isize..=1 {
                    let (nx, nz) = (x as isize + dx, z as isize + dz);
                    if (dx, dz) != (0, 0)
                        && nx >= 0
                        && nz >= 0
                        && (nx as usize) < size
                        && (nz as usize) < size
                    {
                        v.push(nz as usize * size + nx as usize);
                    }
                }
            }
            v
        };
        for c in around(sx, sz) {
            if steps[c] == u32::MAX - 1 {
                steps[c] = 1;
                queue.push_back(c);
            }
        }
        if queue.is_empty() {
            let f = b.floor_cell as usize;
            steps[f] = 1;
            queue.push_back(f);
        }
        while let Some(c) = queue.pop_front() {
            out[c] = b.spill + epsilon * steps[c] as f32;
            for nc in around(c % size, c / size) {
                if steps[nc] == u32::MAX - 1 {
                    steps[nc] = steps[c] + 1;
                    queue.push_back(nc);
                }
            }
        }
        // A cell that the search did not reach keeps its height.
        for &c in &b.cells {
            if steps[c as usize] == u32::MAX - 1 {
                steps[c as usize] = u32::MAX;
            }
        }
    }
    out
}

impl Zone {
    /// Gives the slope at a sample, as rise divided by run.
    pub fn slope(&self, x: usize, z: usize) -> (f32, f32) {
        let (xi, zi) = (x as isize, z as isize);
        let k = 1.0 / (2.0 * self.heights.spacing);
        (
            (self.heights.get(xi + 1, zi) - self.heights.get(xi - 1, zi)) * k,
            (self.heights.get(xi, zi + 1) - self.heights.get(xi, zi - 1)) * k,
        )
    }

    /// Gives the ground types at a sample.
    pub fn ground_at_sample(&self, x: usize, z: usize) -> Ground {
        let size = self.heights.size;
        let (x, z) = (x.min(size - 1), z.min(size - 1));
        let half = size as f32 * 0.5;
        let spacing = self.heights.spacing;
        let (sx, sz) = self.slope(x, z);
        let steep = (sx * sx + sz * sz).sqrt();
        let h = self.heights.data[z * size + x];
        let (wx, wz) = ((x as f32 - half) * spacing, (z as f32 - half) * spacing);

        // Rock starts at a slope of about 35 degrees. At 50 degrees
        // all the ground is rock.
        let rock = smoothstep(0.70, 1.19, steep);
        let seed = self.seed;
        let wobble = gradient_noise(wx / 60.0, wz / 60.0, seed ^ 0x8888_8888).value;
        let band = gradient_noise((h + wobble * 12.0) / 9.0, 0.5, seed ^ 0x9999_9999).value;
        Ground {
            rock,
            ash: smoothstep(-0.25, 0.35, band),
            lake: f32::from(self.lakebed[z * size + x]) / 255.0,
            sand: f32::from(self.riverbed[z * size + x]) / 255.0,
            water: if self.water.body_at_sample(x, z).is_some() {
                1.0
            } else {
                0.0
            },
        }
    }

    /// How much sand of a dune lies at a world position, 0 to 1.
    pub fn dune_at(&self, wx: f32, wz: f32) -> f32 {
        if self.dunes.is_empty() {
            return 0.0;
        }
        let size = self.heights.size;
        let half = size as f32 * 0.5;
        let index =
            |w: f32| ((w / self.heights.spacing + half).round().max(0.0) as usize).min(size - 1);
        f32::from(self.dunes[index(wz) * size + index(wx)]) / 255.0
    }

    /// How much bare rock shows in the gentle ground at a world position, 0 to 1.
    pub fn bare_at(&self, wx: f32, wz: f32) -> f32 {
        if self.bare.is_empty() {
            return 0.0;
        }
        let size = self.heights.size;
        let half = size as f32 * 0.5;
        let index =
            |w: f32| ((w / self.heights.spacing + half).round().max(0.0) as usize).min(size - 1);
        f32::from(self.bare[index(wz) * size + index(wx)]) / 255.0
    }

    /// How much of a world position is under lava, 0 to 1.
    pub fn lava_at(&self, wx: f32, wz: f32) -> f32 {
        if self.lava.cover.is_empty() {
            return 0.0;
        }
        let size = self.heights.size;
        let half = size as f32 * 0.5;
        let index =
            |w: f32| ((w / self.heights.spacing + half).round().max(0.0) as usize).min(size - 1);
        f32::from(self.lava.cover[index(wz) * size + index(wx)]) / 255.0
    }

    /// Gives the ground types at a world position (the nearest sample).
    pub fn ground_at(&self, wx: f32, wz: f32) -> Ground {
        let half = self.heights.size as f32 * 0.5;
        let index = |w: f32| (w / self.heights.spacing + half).round().max(0.0) as usize;
        self.ground_at_sample(index(wx), index(wz))
    }

    /// Gives the colour of the ground for each sample, as red, green and
    /// blue from 0 to 255, with the palette of today (the plain recipe).
    /// Flat ground is pale ochre. Steep rock is rust with bands of ash.
    /// Riverbeds and lake beds are pale.
    pub fn ground_colours(&self) -> Vec<[u8; 3]> {
        self.ground_colours_in(&crate::looks::LookParams::default().ground)
    }

    /// Gives the colour of the ground for each sample, with the palette
    /// of the zone (`looks.rs`).
    pub fn ground_colours_in(&self, palette: &crate::looks::GroundPalette) -> Vec<[u8; 3]> {
        let ochre = palette.flat;
        let dust = palette.flat2;
        let rust = palette.rock;
        let ash = palette.band;
        let sand = palette.sand;
        let lake = palette.lake;

        fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]
        }

        let size = self.heights.size;
        let spacing = self.heights.spacing;
        let half = size as f32 * 0.5;
        let seed = self.seed;
        let light = shape_light(&self.heights);
        let faces = self
            .land
            .is_some()
            .then(|| crate::crags::face_light(&self.heights));
        // The tone of the thin rock layers, from low to high.
        let mut sums = vec![0.0f64];
        for i in 0..LAYERS {
            let own = gradient_noise(i as f32 / 16.0, 7.5, seed ^ 0x51ED_6E04).value;
            sums.push(sums[i] + f64::from(own));
        }
        // Rock with no beds has no layers of colour: each slab has its tone, water
        // leaves streaks on the walls, and the minerals stand in upright veins.
        let solid = self.geology.as_ref().filter(|_| {
            self.strata.is_none() && self.land.as_ref().is_some_and(|l| !l.kind.loose())
        });
        let vein = solid.map(|g| g.joints[1]);
        let tones = solid.and_then(|g| crate::landform::facets::tones(g, half * spacing));
        // Some layers have a mineral of their own.
        let minerals = crate::looks::Minerals::new(palette, seed);
        // The height where the lowest and the highest ground start.
        let ends = (palette.high.1 + palette.low.1 > 0.0).then(|| {
            let mut some: Vec<f32> = self.heights.data.iter().step_by(61).copied().collect();
            some.sort_unstable_by(f32::total_cmp);
            [0.04, 0.2, 0.8, 0.95].map(|q| some[((some.len() - 1) as f32 * q) as usize])
        });
        // The slow noises, one value for 4 x 4 samples: they change over 20 m
        // and more.
        const SLOW: usize = 4;
        let n = size.div_ceil(SLOW);
        let slow = |f: &(dyn Fn(f32, f32) -> f32 + Sync)| -> Vec<f32> {
            (0..n * n)
                .into_par_iter()
                .map(|c| {
                    let at = |i: usize| ((i * SLOW) as f32 + 1.5 - half) * spacing;
                    f(at(c % n), at(c / n))
                })
                .collect()
        };
        let patches = slow(&|x, z| fbm(x / 90.0, z / 90.0, seed ^ 0x7777_7777, 3, 2.0, 0.5).value);
        let lies = slow(&|x, z| gradient_noise(x / 95.0, z / 95.0, seed ^ 0x51ED_6E03).value);
        let mut out = vec![[0u8; 3]; size * size];
        out.par_chunks_mut(size).enumerate().for_each(|(z, row)| {
            let mut light = light(z);
            if let Some(faces) = &faces {
                let own = faces(z);
                light.iter_mut().zip(own).for_each(|(l, f)| *l *= f);
            }
            let patches = read_row(&patches, n, SLOW, z, size);
            let lies = read_row(&lies, n, SLOW, z, size);
            for (x, px) in row.iter_mut().enumerate() {
                let g = self.ground_at_sample(x, z);
                let patches = patches[x];
                let bare = g.rock * (1.0 - g.sand);
                // Thin layers in the steep rock, in the lie of the ledges.
                let (wx, wz) = ((x as f32 - half) * spacing, (z as f32 - half) * spacing);
                let u = match vein {
                    Some(v) => (wx * v[0] + wz * v[1] + lies[x] * 30.0) / 6.0 * 16.0,
                    None => (self.heights.data[z * size + x] + lies[x] * 9.0) / 2.3 * 16.0,
                };
                let ash_part = match vein {
                    Some(_) => smoothstep(-0.2, 0.3, patches),
                    None => g.ash,
                };
                let mut c = mix(ochre, dust, (patches * 0.9 + 0.5).clamp(0.0, 1.0));
                match &self.strata {
                    // A layer also shows on the loose rock of its own slope.
                    Some(layers) => {
                        let (sx, sz) = self.slope(x, z);
                        let part = smoothstep(0.34, 0.66, sx.hypot(sz)) * (1.0 - 0.5 * g.sand);
                        let at = |i: usize| (i as f32 - half) * spacing;
                        let h = self.heights.data[z * size + x] + lies[x] * 3.0;
                        c = mix(c, layers.at(h, at(x), at(z), palette), part);
                    }
                    None => c = mix(c, mix(rust, ash, ash_part), g.rock),
                }
                if let Some(shows) = self.bare.get(z * size + x) {
                    let part = f32::from(*shows) / 255.0 * (1.0 - g.rock) * (1.0 - g.sand);
                    if part > 0.0 {
                        let at = |i: usize| (i as f32 - half) * spacing;
                        let own = match &self.strata {
                            Some(layers) => {
                                let h = self.heights.data[z * size + x] + lies[x] * 3.0;
                                layers.at(h, at(x), at(z), palette)
                            }
                            None => mix(rust, ash, ash_part),
                        };
                        // Dust lies on it, more in some places.
                        let clean = (0.62 + 0.5 * patches).clamp(0.3, 0.85);
                        c = mix(c, own, part * clean);
                    }
                }
                if let (Some(m), true) = (&minerals, bare > 0.0) {
                    let h = |x: usize, z: usize| {
                        self.heights.data[z.min(size - 1) * size + x.min(size - 1)]
                    };
                    let rise = (h(x + 1, z) - h(x.saturating_sub(1), z))
                        .abs()
                        .max((h(x, z + 1) - h(x, z.saturating_sub(1))).abs());
                    let (own, part) = m.at(u / 16.0, 0.3 + 0.6 * rise / 2.3);
                    c = mix(c, own, 0.85 * bare * part);
                }
                if let Some([low0, low1, high0, high1]) = ends {
                    // Patches at the edge, and little on the steep rock.
                    let h = self.heights.data[z * size + x];
                    let step = |a: f32, b: f32| {
                        let t = ((h - a) / (b - a).abs().max(0.1) * (b - a).signum()
                            + patches * 0.9)
                            .clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    };
                    let up = step(high0, high1) * (1.0 - 0.75 * g.rock);
                    let down = step(low1, low0) * (1.0 - 0.9 * g.rock);
                    c = mix(c, palette.high.0, palette.high.1 * up);
                    c = mix(c, palette.low.0, palette.low.1 * down);
                }
                if let Some(deep) = self.dunes.get(z * size + x) {
                    let own = mix(dust, sand, 0.25);
                    c = mix(c, own, 0.85 * f32::from(*deep) / 255.0);
                }
                c = mix(c, lake, g.lake * (1.0 - g.rock));
                c = mix(c, sand, g.sand);
                if let Some(on) = self.lava.cover.get(z * size + x).filter(|v| **v > 0) {
                    // Young basalt, with a skin like dull silver here and
                    // there, and rust where it is older.
                    let own = mix([0.16, 0.145, 0.14], [0.27, 0.25, 0.25], patches.max(0.0));
                    let own = mix(own, rust, 0.12);
                    c = mix(c, own, f32::from(*on) / 255.0);
                }
                let mut tone = light[x];
                if let (Some(_), true) = (vein, bare > 0.0) {
                    let own = tones.as_ref().map_or(0.0, |t| t(wx, wz));
                    let streak = gradient_noise(wx / 3.1, wz / 3.1, seed ^ 0x57EA).value;
                    tone *= 1.0 + bare * (0.16 * own + 0.14 * streak);
                } else if bare > 0.0 {
                    // The mean over the height that the sample covers: on a
                    // steep face one sample goes over some layers, and the
                    // tone of one of them made a grid of stripes.
                    let h = |x: usize, z: usize| self.heights.data[z * size + x];
                    let (x1, z1) = ((x + 1).min(size - 1), (z + 1).min(size - 1));
                    let rise = 0.5
                        * ((h(x1, z) - h(x.saturating_sub(1), z)).abs()
                            + (h(x, z1) - h(x, z.saturating_sub(1))).abs());
                    let wide = (rise / 2.3 * 16.0).max(1.0);
                    let layer = mean_layer(&sums, u - 0.5 * wide, wide);
                    tone *= 1.0 + layer * 0.22 * bare;
                }

                *px = c.map(|v| (v * tone * 255.0).round().clamp(0.0, 255.0) as u8);
            }
        });
        self.water.damp_shores(&self.heights, &mut out);
        if palette.seam_part > 0.0 {
            crate::mineral_water::paint_crusts(&self.water, &self.heights, self.seed, &mut out);
            let white = [0.97, 0.94, 0.88];
            let stone = [0, 1, 2].map(|c| 0.15 * palette.seams[0][c] + 0.85 * white[c]);
            crate::terraces::paint(&self.water, &self.heights, stone, &mut out);
        }
        crate::hot_lakes::paint(&self.water, &self.heights, self.seed, &mut out);
        self.wet_falls(&mut out);
        out
    }
}

/// The number of thin rock layers before they repeat.
/// A river stands on a rib if the ground this far from its shores, on both
/// sides, is more than `RIB_TOP_M` lower.
const RIB_M: f32 = 12.0;
const RIB_TOP_M: f32 = 2.0;
/// A river that must stand this much over both sides goes another way.
const RIB_MOST_M: f32 = 4.0;
/// A stream with up to this many times the least area leaves such a rib.
const RIB_STREAM: f32 = 8.0;
const LAYERS: usize = 4096;

/// The mean tone of the layers from `from` over `wide` layers, from the sums of
/// the tones up to each layer.
fn mean_layer(sums: &[f64], from: f32, wide: f32) -> f32 {
    let upto = |u: f32| {
        let whole = u.floor();
        let i = (whole as i64).rem_euclid(LAYERS as i64) as usize;
        let turns = ((whole as i64) - i as i64) / LAYERS as i64;
        let part = f64::from(u - whole) * (sums[i + 1] - sums[i]);
        turns as f64 * sums[LAYERS] + sums[i] + part
    };
    ((upto(from + wide) - upto(from)) / f64::from(wide)) as f32
}

/// The spray of a fall wets the rock this far to each side of the water:
/// this part of its height, and at least and at most these (metres).
const SPRAY_PART: f32 = 0.22;
const SPRAY_M: (f32, f32) = (4.0, 26.0);

impl Zone {
    /// Makes the rock beside each fall dark and wet, with streaks down the
    /// cliff, and the ground at its foot. A thick fall (mud, tar) and a low
    /// one throw no spray.
    fn wet_falls(&self, colours: &mut [[u8; 3]]) {
        let (size, spacing) = (self.heights.size, self.heights.spacing);
        let half = size as f32 * 0.5;
        // The wet samples of one fall, and how wet they are.
        let spray = |f: &crate::waterfalls::Waterfall| -> Vec<(usize, f32)> {
            let mut found = Vec::new();
            // A thin creek throws little spray, from any height.
            let most = (SPRAY_M.0 + 1.5 * f.width_m).min(SPRAY_M.1);
            let side = (f.height_m * SPRAY_PART).clamp(SPRAY_M.0, most);
            let top = f.path[0][1];
            for (k, w) in f.path.windows(2).enumerate() {
                let (a, b) = (w[0], w[1]);
                let last = k + 2 == f.path.len();
                let wide = f.widths.get(k).copied().unwrap_or(f.width_m) * 0.5;
                let reach = wide + side * if last { 1.6 } else { 1.0 };
                let (x0, x1) = (a[0].min(b[0]) - reach, a[0].max(b[0]) + reach);
                let (z0, z1) = (a[2].min(b[2]) - reach, a[2].max(b[2]) + reach);
                let at = |v: f32| ((v / spacing + half).round().max(0.0) as usize).min(size - 1);
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let l2 = (dx * dx + dz * dz).max(1e-4);
                for z in at(z0)..=at(z1) {
                    for x in at(x0)..=at(x1) {
                        let (wx, wz) = ((x as f32 - half) * spacing, (z as f32 - half) * spacing);
                        let t = (((wx - a[0]) * dx + (wz - a[2]) * dz) / l2).clamp(0.0, 1.0);
                        let d = (wx - a[0] - dx * t).hypot(wz - a[2] - dz * t) - wide;
                        // The spray grows on the way down.
                        let y = a[1] + (b[1] - a[1]) * t;
                        let down = ((top - y) / f.height_m.max(1.0)).clamp(0.0, 1.0);
                        let r =
                            side * (0.35 + 0.65 * down) * if last { 1.0 + 0.6 * t } else { 1.0 };
                        let i = z * size + x;
                        if d >= r || self.heights.data[i] > top + 2.0 {
                            continue;
                        }
                        // Streaks that run down the cliff, and a soft end.
                        let across = wx * f.dir[1] - wz * f.dir[0];
                        let run =
                            gradient_noise(across / 2.1, f.number as f32 * 3.7, self.seed).value;
                        let v = 1.0 - (d / r).max(0.0);
                        let v = (v * 1.4 + run * 0.45 - 0.05).clamp(0.0, 1.0);
                        if v > 0.0 {
                            found.push((i, v));
                        }
                    }
                }
            }
            found
        };
        let falls: Vec<_> = self
            .water
            .falls
            .iter()
            .filter(|f| !f.thick && f.height_m >= 4.0)
            .collect();
        // Two parts of a fall, or two falls, can wet the same sample.
        let mut wet = vec![0.0f32; size * size];
        let sprays: Vec<_> = falls.par_iter().map(|f| spray(f)).collect();
        for &(i, v) in sprays.iter().flatten() {
            wet[i] = wet[i].max(v);
        }
        for &(i, _) in sprays.iter().flatten() {
            // Each sample gets its darkest value once.
            let v = std::mem::take(&mut wet[i]);
            if v == 0.0 {
                continue;
            }
            // Wet rock is darker, and a little cooler.
            let dark = [0.50, 0.46, 0.40];
            for (c, k) in colours[i].iter_mut().zip(dark) {
                *c = (f32::from(*c) * (1.0 - (1.0 - k) * v)).round() as u8;
            }
        }
    }
}

/// The seeded values of the terrain (`plan/recipe.md`, `plan/variety.md`).
/// The main dial is `rugged`: low round hills at -1, high sharp ranges
/// at +1. `wet` moves the riverbeds and the basins that keep water. The
/// ends are a first guess [unverified]; the audit, bot and drop checks
/// passed at them on the seeds of the PR.
pub const KNOBS: &[Knob] = &[
    Knob {
        name: "terrain.relief_m",
        lo: 300.0,
        hi: 560.0,
        dial: Dial::Rugged,
        dial_part: 1.0,
        wobble: 0.25,
    },
    Knob {
        name: "terrain.ridge_sharpness",
        lo: 0.9,
        hi: 1.7,
        dial: Dial::Rugged,
        dial_part: 0.8,
        wobble: 0.3,
    },
    Knob {
        name: "terrain.ridge_rounding",
        lo: 0.18,
        hi: 0.45,
        dial: Dial::Rugged,
        dial_part: -0.8,
        wobble: 0.3,
    },
    Knob {
        name: "terrain.erosion_strength",
        lo: 0.10,
        hi: 0.22,
        dial: Dial::Rugged,
        dial_part: 0.6,
        wobble: 0.3,
    },
    Knob {
        name: "terrain.detail_height_m",
        lo: 0.25,
        hi: 0.42,
        dial: Dial::Rugged,
        dial_part: 0.5,
        wobble: 0.3,
    },
    Knob {
        name: "terrain.river_min_area_m2",
        lo: 16_000.0,
        hi: 60_000.0,
        dial: Dial::Wet,
        dial_part: -0.9,
        wobble: 0.3,
    },
    Knob {
        name: "terrain.shallow_basin_m",
        lo: 3.5,
        hi: 9.0,
        dial: Dial::Wet,
        dial_part: -0.6,
        wobble: 0.3,
    },
    Knob {
        name: "terrain.crag_share",
        lo: 0.35,
        hi: 1.0,
        dial: Dial::Rugged,
        dial_part: 0.8,
        wobble: 0.4,
    },
];

/// The part of the seeded zones with impact craters.
const CRATER_CHANCE: f32 = 0.3;

/// Makes the `HighlandsParams` of a zone from the base, the dials and the
/// draws. The water part (`params.water`) is the job of `water::seeded`.
pub fn seeded(base: &HighlandsParams, dials: &Dials, draw: &Draw) -> HighlandsParams {
    let v = |i: usize, b: f32| value(&KNOBS[i], b, dials, draw);
    let mut p = base.clone();
    p.relief_m = v(0, base.relief_m);
    p.ridge_sharpness = v(1, base.ridge_sharpness);
    p.ridge_rounding = v(2, base.ridge_rounding);
    p.erosion.strength = v(3, base.erosion.strength);
    p.detail_height_m = v(4, base.detail_height_m);
    p.river_min_area_m2 = v(5, base.river_min_area_m2);
    p.shallow_basin_m = v(6, base.shallow_basin_m);
    p.crags.share = v(7, base.crags.share);
    p.fine_start = base.fine_start || dials.wobble > 0.0;
    if dials.wobble > 0.0 {
        p.craters.chance = p.craters.chance.max(CRATER_CHANCE);
    }
    p
}

/// Repairs the rules between the values of the terrain, in a fixed
/// order. It runs after `seeded`. None yet.
///
/// The layout values (valley floor, warp, range spacing, massif, floor
/// hills) are not knobs. A change of them moves each lake and river, and
/// in the audit of 30 seeds a quarter of those zones went over a gate of
/// the water or the scatter (`plan/variety.md`).
pub fn fix(_params: &mut HighlandsParams) {}

#[cfg(test)]
mod recipe_tests {
    use super::*;

    #[test]
    fn plain_dials_give_the_base() {
        let base = HighlandsParams::default();
        assert_eq!(seeded(&base, &Dials::plain(), &Draw::new(1, 0)), base);
        let mut fixed = base.clone();
        fix(&mut fixed);
        assert_eq!(fixed, base);
    }

    #[test]
    fn the_knob_order_matches_seeded() {
        // `seeded` reads the knobs by index. Each knob of the table moves
        // its own field: a full dial and no wobble move only that field.
        let base = HighlandsParams::default();
        for (i, k) in KNOBS.iter().enumerate() {
            let mut d = Dials::plain();
            d.set(k.dial, 1.0);
            let p = seeded(&base, &d, &Draw::new(1, 0));
            assert_ne!(p, base, "knob {i} {} moves nothing", k.name);
        }
    }

    #[test]
    fn rugged_makes_higher_sharper_ranges() {
        let base = HighlandsParams::default();
        let mut d = Dials::plain();
        d.set(Dial::Rugged, 1.0);
        let hi = seeded(&base, &d, &Draw::new(1, 0));
        d.set(Dial::Rugged, -1.0);
        let lo = seeded(&base, &d, &Draw::new(1, 0));
        assert!(hi.relief_m > base.relief_m && lo.relief_m < base.relief_m);
        assert!(hi.ridge_sharpness > lo.ridge_sharpness);
        assert!(hi.ridge_rounding < lo.ridge_rounding);
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn ground_names() {
        let g = |rock, ash, lake, sand| Ground {
            rock,
            ash,
            lake,
            sand,
            water: 0.0,
        };
        assert_eq!(g(0.0, 0.0, 0.0, 0.0).name(), "soil");
        assert_eq!(g(1.0, 0.2, 0.0, 0.0).name(), "rust rock");
        assert_eq!(g(1.0, 0.8, 0.0, 0.0).name(), "ash rock");
        assert_eq!(g(1.0, 0.8, 0.0, 0.9).name(), "sand");
        assert_eq!(g(0.0, 0.0, 1.0, 0.0).name(), "lake bed");
        let wet = Ground {
            water: 1.0,
            ..g(0.0, 0.0, 1.0, 0.0)
        };
        assert_eq!(wet.name(), "water");
    }

    use super::*;

    #[test]
    fn same_seed_same_zone() {
        let p = HighlandsParams::default();
        let a = generate(7, 256, 8.0, &p);
        let b = generate(7, 256, 8.0, &p);
        let c = generate(8, 256, 8.0, &p);
        assert_eq!(a.heights.checksum(), b.heights.checksum());
        assert_eq!(a.riverbed, b.riverbed);
        assert_ne!(a.heights.checksum(), c.heights.checksum());
    }

    #[test]
    fn grip_mixes_the_ground_types() {
        let g = |rock, ash, sand| Ground {
            rock,
            ash,
            lake: 0.0,
            sand,
            water: 0.0,
        };
        assert!((g(1.0, 0.0, 0.0).grip(1.0, 0.4, 0.8, 0.1) - 1.0).abs() < 1e-6);
        assert!((g(1.0, 1.0, 0.0).grip(1.0, 0.4, 0.8, 0.1) - 0.4).abs() < 1e-6);
        assert!((g(0.0, 1.0, 0.0).grip(1.0, 0.4, 0.8, 0.1) - 0.8).abs() < 1e-6);
        assert!((g(1.0, 0.0, 1.0).grip(1.0, 0.4, 0.8, 0.1) - 0.1).abs() < 1e-6);
        // The lookup at a world position reads the nearest sample.
        let zone = generate(3, 64, 8.0, &HighlandsParams::default());
        assert_eq!(zone.ground_at(-256.0, -256.0), zone.ground_at_sample(0, 0));
        assert_eq!(zone.ground_at(9.0, 0.0), zone.ground_at_sample(33, 32));
    }

    #[test]
    fn the_zone_has_mountains_and_riverbeds() {
        let zone = generate(3, 256, 8.0, &HighlandsParams::default());
        let (lo, hi) = zone.heights.min_max();
        assert!(zone.heights.data.iter().all(|h| h.is_finite()));
        assert!(hi - lo > 300.0, "relief {}", hi - lo);
        assert!(hi - lo < 900.0, "relief {}", hi - lo);
        let river_samples = zone.riverbed.iter().filter(|&&r| r > 128).count();
        assert!(river_samples > 50, "river samples {river_samples}");
    }

    #[test]
    fn riverbeds_have_no_deep_pools() {
        // If a riverbed has a hole, the basin fill shows it. The dry
        // lakes are outlets, because a river can stop there.
        use crate::drainage::fill_basins;
        let zone = generate(5, 512, 2.0, &HighlandsParams::default());
        let size = zone.heights.size;
        let lakes: Vec<bool> = zone.lakebed.iter().map(|&l| l > 0).collect();
        let filled = fill_basins(&zone.heights.data, size, 0.001, Some(&lakes));
        let mut worst = 0.0f32;
        let mut pools = 0;
        for (i, (level, ground)) in filled.iter().zip(&zone.heights.data).enumerate() {
            if zone.riverbed[i] == 255 && zone.lakebed[i] == 0 {
                let depth = level - ground;
                worst = worst.max(depth);
                pools += usize::from(depth > 2.5);
            }
        }
        assert!(
            pools == 0,
            "{pools} riverbed samples are in pools, the deepest is {worst} m"
        );
    }
}

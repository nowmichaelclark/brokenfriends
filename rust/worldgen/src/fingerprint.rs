//! The zone fingerprint (S-217): one 64-bit number for a zone, and one
//! number for each part of it.
//!
//! A test (`tests` below) stores the numbers of seeds 1, 7 and 42. If a
//! change moves a number, the test names the part, so a session sees which
//! system changed. The zones are made as the game makes them: size 2048,
//! spacing 1.0, all `Default` settings, caves on.
//!
//! **A session that changes a plain zone on purpose stores the new
//! numbers in `EXPECTED` and says so in its commit message.** A change
//! that must not move a zone (a refactor, the recipe core of S-218)
//! leaves the numbers as they are.
//!
//! The hash is FNV-1a on the bytes of the values (floats by `to_bits`,
//! little endian), written here. It does not use `std`'s `DefaultHasher`,
//! whose output can change between Rust versions. The numbers are the same
//! in each run: `generate` writes each row of the map on its own with
//! rayon and never adds floats across threads (checked in S-217).
//!
//! The scatter part uses the 4 chunks of each class that meet at the
//! start point (a 2 by 2 block). Only the Linux build runs the test in
//! the GitHub workflow `ci.yml`.

use crate::caves::{CaveParams, Caves, EdgeKind, MouthKind, NodeKind};
use crate::highlands::{generate, HighlandsParams, Zone};
use crate::obstacles::{place_obstacles, Kind, Obstacle, ObstacleParams};
use crate::scatter::{chunk_instances, exclusions, Class, ScatterParams};
use crate::smoke::SmokeParams;
use crate::water::Water;

/// The size of the zone of the game (`BfTerrain::zone_size_m`).
pub const GAME_SIZE: usize = 2048;
/// The spacing of the game (`BfTerrain::vertex_spacing`).
pub const GAME_SPACING: f32 = 1.0;
/// The cave hole band of the game, in cells (`BfTerrain::hole_band_cells`).
pub const HOLE_BAND_CELLS: f32 = 2.0;
/// The cave rim ring of the game, in cells (`BfTerrain::rim_ring_cells`).
pub const RIM_RING_CELLS: f32 = 2.0;

/// An FNV-1a hash of 64 bits.
#[derive(Clone, Copy)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    pub fn u8(&mut self, v: u8) {
        self.0 ^= u64::from(v);
        self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
    }
    pub fn u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.u8(b);
        }
    }
    pub fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }
    pub fn f32s(&mut self, v: &[f32]) {
        for &x in v {
            self.f32(x);
        }
    }
    pub fn len(&mut self, n: usize) {
        self.u32(n as u32);
    }
    pub fn finish(self) -> u64 {
        self.0
    }
}

/// The names of the parts, in the order of [`Fingerprint::parts`].
pub const PART_NAMES: [&str; 8] = [
    "heights",
    "riverbed",
    "lakebed",
    "water",
    "falls",
    "caves",
    "obstacles",
    "scatter",
];

/// The numbers of one zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub seed: u32,
    /// The heights from `generate`, before the caves and the obstacles.
    pub heights: u64,
    /// The dry riverbed map.
    pub riverbed: u64,
    /// The dry lakebed map.
    pub lakebed: u64,
    /// The water bodies, the river cells and the river steps.
    pub water: u64,
    /// The waterfalls.
    pub falls: u64,
    /// The cave graph: nodes, edges and mouths.
    pub caves: u64,
    /// The obstacles after `place_obstacles`, and the heights after
    /// their pits.
    pub obstacles: u64,
    /// The props of the 4 chunks at the start point, for each class.
    pub scatter: u64,
}

impl Fingerprint {
    /// The numbers of the parts, in the order of [`PART_NAMES`].
    pub fn parts(&self) -> [u64; 8] {
        [
            self.heights,
            self.riverbed,
            self.lakebed,
            self.water,
            self.falls,
            self.caves,
            self.obstacles,
            self.scatter,
        ]
    }

    /// The one number of the zone: a hash of the numbers of the parts.
    pub fn total(&self) -> u64 {
        let mut h = Fnv::default();
        for p in self.parts() {
            for b in p.to_le_bytes() {
                h.u8(b);
            }
        }
        h.finish()
    }

    /// One line for each part, and the total. Use it in test messages.
    pub fn report(&self) -> String {
        let mut text = format!("seed {}: total {:016x}", self.seed, self.total());
        for (name, p) in PART_NAMES.iter().zip(self.parts()) {
            text += &format!("\n  {name:<10} {p:016x}");
        }
        text
    }
}

fn hash_u8s(v: &[u8]) -> u64 {
    let mut h = Fnv::default();
    h.len(v.len());
    for &b in v {
        h.u8(b);
    }
    h.finish()
}

fn hash_water(w: &Water) -> u64 {
    let mut h = Fnv::default();
    h.len(w.size);
    h.f32(w.spacing);
    h.f32(w.damp_height_m);
    h.len(w.bodies.len());
    for b in &w.bodies {
        h.u32(b.number);
        h.u32(b.kind as u32);
        h.u32(b.look.number());
        h.f32s(&[b.level, b.spill, b.area_m2, b.max_depth_m, b.fill_part]);
        h.f32s(&[
            b.clarity_m,
            b.viscosity,
            b.density,
            b.temperature,
            b.flow_mps,
        ]);
        h.f32s(&b.deep_colour);
        h.u32(b.wet_samples);
        for (x, z) in [b.spill_sample, b.deepest_sample, b.min, b.max] {
            h.u32(x);
            h.u32(z);
        }
    }
    h.len(w.owner.len());
    for &o in &w.owner {
        h.u8(o as u8);
        h.u8((o >> 8) as u8);
    }
    h.len(w.river_cells.len());
    for c in &w.river_cells {
        h.u32(c.body);
        h.u32(c.sample.0);
        h.u32(c.sample.1);
        h.f32s(&[c.level, c.bed, c.flow[0], c.flow[1], c.foam, c.width_m]);
        h.u32(c.next);
    }
    h.len(w.river_samples.len());
    for &s in &w.river_samples {
        h.u32(s);
    }
    h.len(w.river_steps.len());
    for s in &w.river_steps {
        h.u32(s.body);
        h.u32(s.from);
        h.u32(s.to);
        h.f32(s.drop_m);
        h.u8(u8::from(s.fall));
    }
    h.finish()
}

fn hash_falls(w: &Water) -> u64 {
    let mut h = Fnv::default();
    h.len(w.falls.len());
    for f in &w.falls {
        h.u32(f.number);
        h.u32(f.body);
        h.len(f.path.len());
        for p in &f.path {
            h.f32s(p);
        }
        h.f32s(&[f.width_m, f.height_m, f.length_m, f.flow_mps]);
        h.f32s(&f.dir);
        h.f32s(&f.colour);
        h.u8(u8::from(f.thick));
        h.u32(f.feature as u32);
    }
    h.finish()
}

fn hash_caves(caves: Option<&Caves>) -> u64 {
    let mut h = Fnv::default();
    let Some(caves) = caves else {
        h.u8(0);
        return h.finish();
    };
    h.len(caves.systems.len());
    for s in &caves.systems {
        h.len(s.index);
        h.f32s(&[s.lowest_y, s.highest_y]);
        h.len(s.nodes.len());
        for n in &s.nodes {
            h.f32s(&n.pos);
            h.f32s(&[n.radius_m, n.half_height_m, n.floor_y, n.mouth_path_m]);
            h.u8(match n.kind {
                NodeKind::Chamber => 0,
                NodeKind::Joint => 1,
            });
        }
        h.len(s.edges.len());
        for e in &s.edges {
            h.len(e.a);
            h.len(e.b);
            h.f32s(&[e.radius_start_m, e.radius_end_m, e.length_m]);
            h.u32(e.noise_seed);
            h.u8(match e.kind {
                EdgeKind::Tunnel => 0,
                EdgeKind::Shaft => 1,
                EdgeKind::Inside => 2,
            });
            h.len(e.path.len());
            for p in &e.path {
                h.f32s(p);
            }
            h.f32s(&e.radii);
        }
        h.len(s.mouths.len());
        for m in &s.mouths {
            h.f32s(&m.pos);
            h.f32s(&[m.radius_m, m.exempt_radius_m]);
            h.f32s(&m.facing);
            h.len(m.node);
            h.u8(match m.kind {
                MouthKind::Hillside => 0,
                MouthKind::Sinkhole => 1,
                MouthKind::CrumblingFloor => 2,
            });
        }
    }
    h.finish()
}

fn hash_obstacles(list: &[Obstacle], heights_after: u64) -> u64 {
    let mut h = Fnv::default();
    h.len(list.len());
    for o in list {
        h.u32(o.id);
        h.u8(o.kind.index() as u8);
        h.f32s(&o.pos);
        h.f32s(&o.dir);
        h.f32s(&[o.period, o.phase, o.difficulty]);
        match &o.kind {
            Kind::AshCrust { radius, depth, lid } | Kind::SinkingSand { radius, depth, lid } => {
                h.f32s(&[*radius, *depth, lid.corner[0], lid.corner[1], lid.spacing]);
                h.len(lid.n);
                h.f32s(&lid.heights);
            }
            Kind::RollingStones {
                radius,
                count,
                run_m,
            } => {
                h.f32(*radius);
                h.u32(*count);
                h.f32(*run_m);
            }
            Kind::Gust {
                half_length,
                half_width,
            } => h.f32s(&[*half_length, *half_width]),
            Kind::VentPush { range } => h.f32(*range),
            Kind::VentLaunch { rise, reach } => h.f32s(&[*rise, *reach]),
            Kind::SteppingStones {
                count,
                spacing,
                radius,
                half_length,
                half_width,
                depth,
                ys,
            } => {
                h.u32(*count);
                h.f32s(&[*spacing, *radius, *half_length, *half_width, *depth]);
                h.len(ys.len());
                h.f32s(ys);
            }
            Kind::Updraft { radius, height } => h.f32s(&[*radius, *height]),
            Kind::ThornSnag { radius } => h.f32(*radius),
            Kind::RockTeeth { half_width, count } => {
                h.f32(*half_width);
                h.u32(*count);
            }
            Kind::FallingRocks {
                radius,
                drop_m,
                spread,
            } => h.f32s(&[*radius, *drop_m, *spread]),
        }
    }
    // The pits of the ash crusts and the sinking sand change the heights.
    h.u32(heights_after as u32);
    h.u32((heights_after >> 32) as u32);
    h.finish()
}

/// The 4 chunks of each class that meet at the start point.
fn hash_scatter(zone: &Zone, obstacles: &[Obstacle]) -> u64 {
    let params = ScatterParams::default();
    let excl = exclusions(zone, obstacles, &params);
    let (sx, sz) = zone.start_point();
    let mut h = Fnv::default();
    // The plain worlds have no reeds.
    for class in [Class::Rock, Class::Pebble, Class::Shrub] {
        let chunk = params.chunk_m(class);
        // The chunk edge nearest to the start point is the corner of the
        // 2 by 2 block.
        let cx = (sx / chunk).round() as i32 - 1;
        let cz = (sz / chunk).round() as i32 - 1;
        h.u8(class.index() as u8);
        for dz in 0..2 {
            for dx in 0..2 {
                let list = chunk_instances(zone, &params, &excl, class, cx + dx, cz + dz);
                h.len(list.len());
                for i in &list {
                    h.f32s(&i.pos);
                    h.f32s(&i.tilt);
                    h.f32s(&i.scale);
                    h.f32s(&[i.yaw, i.tone, i.shade]);
                    h.u8(i.variant);
                }
            }
        }
    }
    h.finish()
}

/// A zone as the game makes it (`BfTerrain::regenerate` with all exports
/// at their defaults): the ground, the caves and the obstacles. The
/// fingerprint (S-217) and the world audit (S-214) both read it.
pub struct GameZone {
    /// The zone after the obstacles dug their pits.
    pub zone: Zone,
    pub caves: Caves,
    pub obstacles: Vec<Obstacle>,
    /// The checksum of the heights before the obstacles dug their pits.
    pub heights_before_obstacles: u64,
    /// The scatter values of the zone (the defaults, or the recipe).
    pub scatter: crate::scatter::ScatterParams,
    /// The recipe of the zone (the plain recipe for `game_zone`). The rock
    /// forms read the wildness and the colours from it.
    pub recipe: crate::recipe::ZoneRecipe,
}

/// The obstacle settings of the game: the cave mouths keep the obstacles
/// away.
pub fn game_obstacle_params(caves: &Caves) -> ObstacleParams {
    let mut params = ObstacleParams::default();
    let pad = (HOLE_BAND_CELLS + RIM_RING_CELLS) * GAME_SPACING + 3.0;
    params.keep_out = caves
        .mouths()
        .map(|m| [m.pos[0], m.pos[2], m.exempt_radius_m + pad])
        .collect();
    params
}

/// Makes the zone of a seed as the game makes it.
pub fn game_zone(seed: u32) -> GameZone {
    let mut zone = generate(seed, GAME_SIZE, GAME_SPACING, &HighlandsParams::default());
    let heights_before_obstacles = zone.heights.checksum();
    // The caves read the heights before the obstacles dig their pits.
    let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
    crate::joins::join_cave_water(&mut zone, &caves, &CaveParams::default());
    crate::crags::cut_ledges(&mut zone, Some(&caves), &HighlandsParams::default().crags);
    // The streams cut the ground: no obstacle stands where they let the
    // water in.
    zone.water.settle(&zone.heights);
    let obstacles = place_obstacles(&mut zone, &game_obstacle_params(&caves));
    zone.water.settle(&zone.heights);
    GameZone {
        zone,
        caves,
        obstacles,
        heights_before_obstacles,
        scatter: crate::scatter::ScatterParams::default(),
        recipe: crate::recipe::ZoneRecipe::plain(seed, &crate::recipe::Base::default()),
    }
}

/// Makes the zone of a recipe as the game makes it (the seeded audit,
/// `plan/variety.md`). With a plain recipe of the defaults it is
/// `game_zone`.
pub fn game_zone_of(recipe: &crate::recipe::ZoneRecipe) -> GameZone {
    let mut zone = generate(
        recipe.zone_seed(),
        GAME_SIZE,
        GAME_SPACING,
        &recipe.highlands,
    );
    let heights_before_obstacles = zone.heights.checksum();
    let caves = Caves::generate(&zone, &recipe.smoke, &recipe.caves);
    crate::joins::join_cave_water(&mut zone, &caves, &recipe.caves);
    crate::crags::cut_ledges(&mut zone, Some(&caves), &recipe.highlands.crags);
    crate::dunes::lay_dunes(&mut zone, Some(&caves), &recipe.highlands.dunes);
    crate::slots::cut_slots(&mut zone, Some(&caves), &recipe.highlands.slots);
    crate::lava::lay_lava(&mut zone, Some(&caves), &recipe.highlands.lava);
    // The streams cut the ground: no obstacle stands where they let the
    // water in.
    zone.water.settle(&zone.heights);
    let mut params = recipe.obstacles.clone();
    params.keep_out = game_obstacle_params(&caves).keep_out;
    let obstacles = place_obstacles(&mut zone, &params);
    zone.water.settle(&zone.heights);
    GameZone {
        zone,
        caves,
        obstacles,
        heights_before_obstacles,
        scatter: recipe.scatter.clone(),
        recipe: recipe.clone(),
    }
}

/// Makes the zone of a seed as the game makes it and gives its numbers.
pub fn zone_fingerprint(seed: u32) -> Fingerprint {
    let g = game_zone(seed);
    let zone = &g.zone;
    Fingerprint {
        seed,
        heights: g.heights_before_obstacles,
        riverbed: hash_u8s(&zone.riverbed),
        lakebed: hash_u8s(&zone.lakebed),
        water: hash_water(&zone.water),
        falls: hash_falls(&zone.water),
        caves: hash_caves(Some(&g.caves)),
        obstacles: hash_obstacles(&g.obstacles, zone.heights.checksum()),
        scatter: hash_scatter(zone, &g.obstacles),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stored numbers: `[seed, heights, riverbed, lakebed, water,
    /// falls, caves, obstacles, scatter]`. Store new numbers here only
    /// when a change moves a plain zone on purpose, and say so in the
    /// commit message.
    const EXPECTED: [(u32, [u64; 8]); 3] = [
        (
            1,
            [
                0x582a_101a_db03_322b,
                0xc884_5109_a50d_c7e7,
                0xf9ac_46ee_8b55_3b09,
                0x765c_f390_6bae_e50c,
                0x4e52_81e3_10ad_b7d0,
                0xc791_8a16_9c4c_66bb,
                0x86b6_b805_c13e_d61b,
                0x45c1_4072_b817_6c06,
            ],
        ),
        (
            7,
            [
                0x2768_232a_2186_4e03,
                0x7f4d_aa94_5c68_7d4e,
                0x3199_6d09_6f23_1dbe,
                0x8294_37de_c8a8_90e2,
                0xfa98_c1fc_ae9a_5a2d,
                0x80cf_044d_41a4_ad74,
                0xf056_05f3_b72a_aa0f,
                0x4198_af3a_216b_43da,
            ],
        ),
        (
            42,
            [
                0x0460_f064_e217_9728,
                0xeebb_d870_9ad0_4e95,
                0x7521_74a8_eb53_4665,
                0x99b6_65e6_1b68_e759,
                0x8075_2286_bf86_b74f,
                0xeed3_025e_b4d9_5af5,
                0x0681_6bef_8faa_2174,
                0x9761_cdf4_5158_ad31,
            ],
        ),
    ];

    #[test]
    fn fnv_is_fnv1a() {
        // The published test values of FNV-1a 64: "" and "a".
        assert_eq!(Fnv::default().finish(), 0xcbf2_9ce4_8422_2325);
        let mut h = Fnv::default();
        h.u8(b'a');
        assert_eq!(h.finish(), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn plain_zones_do_not_change() {
        let mut faults = String::new();
        for (seed, expected) in EXPECTED {
            let now = zone_fingerprint(seed);
            let got = now.parts();
            if got != expected {
                faults += &format!("\n{}", now.report());
                for (i, name) in PART_NAMES.iter().enumerate() {
                    if got[i] != expected[i] {
                        faults += &format!(
                            "\n  CHANGED {name}: stored {:016x}, now {:016x}",
                            expected[i], got[i]
                        );
                    }
                }
            }
        }
        assert!(
            faults.is_empty(),
            "A plain zone changed (S-217). If this is on purpose, store the \
             numbers below in EXPECTED and say so in the commit.{faults}"
        );
    }
}

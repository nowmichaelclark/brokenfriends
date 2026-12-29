//! The cave layer (demo 2, `plan/demo-2.md`, "The cave layer").
//!
//! The caves are a separate layer under the heightmap. Each zone has
//! two to five cave systems. Each system is a seeded graph:
//! - a **node** is a chamber (a flattened ball with a flat floor) or a
//!   joint (a point where tunnels meet);
//! - an **edge** is a tunnel (a chain of capsules with a changing
//!   radius, bent by noise) or a shaft (a vertical tunnel).
//!
//! Smooth union joins the shapes. A signed distance field (SDF) gives
//! the distance to the nearest cave wall. The layer does not store the
//! SDF. It computes the SDF from the graph when a chunk or a query needs
//! it. A spatial grid lists the shapes near each column of the zone, so
//! a query reads only a few shapes. A block with no shape near it has no
//! cave (the bound check).
//!
//! **Signs.** [`Caves::cave_value`] is negative in cave air and positive
//! in rock. [`Caves::air_value`] joins the caves and the ground: it is
//! positive in air (open air or cave air) and negative in rock. Surface
//! Nets (`fast-surface-nets`) takes negative values as "inside", so the
//! rock is inside and the normals point into the air.
//!
//! The same zone and the same settings always give the same caves, with
//! the same bits on all computers. The code uses no `sin`, `cos`,
//! `exp`, `powf` or `powi` from the standard library (`detmath` has
//! the ones that it needs).

mod build;
mod duct;
mod field;
pub mod forms;
pub mod grain;
mod kinds;
mod landing;
pub mod mouths;
pub(crate) mod noise3;
#[cfg(test)]
mod tests;
mod walk;

pub use duct::{AirForm, AirOwner, Duct, Skin, Stone, StoneShape};
pub use field::{Block, Fill};
pub use forms::{CaveExtra, FormParams, Habit, Mat, MineralCrystal, RoomKind};
pub use kinds::{CaveKind, SKINS};
pub use landing::{mouths_by_distance, sees_mouth, Landing, LANDING_MAX_SLOPE};
pub use walk::{Tour, TourPoint, TOUR_PARTS, TOUR_REACH_M};

use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::recipe::{Dial, Dials, Draw, Knob};
use crate::smoke::SmokeParams;

/// The settings of the cave generator. Lengths are in metres. A slope
/// is the rise for each metre on the ground plane (1.0 is 45 degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct CaveParams {
    /// The fewest cave systems in a zone.
    pub systems_min: u32,
    /// The most cave systems in a zone.
    pub systems_max: u32,
    /// The mouths and the holes in the ground stay this far inside the
    /// nearest place of the smoke front.
    pub edge_margin_m: f32,
    /// The rooms and tunnels under the ground stay this far inside the
    /// border of the zone. They can go under the smoke: there is no
    /// smoke under the ground (Mikey, 2026-12-20).
    pub deep_border_m: f32,
    /// The smallest distance between the hillside mouths of two systems.
    pub system_spacing_m: f32,
    /// No mouth is nearer than this to the start point of the zone.
    pub start_clear_m: f32,
    /// The first system has its hillside mouth within this distance of
    /// the start point, if the zone has a place for it.
    pub near_mouth_m: f32,
    /// A system goes down at least this far below its highest mouth.
    pub depth_min_m: f32,
    /// A system goes down at most this far below its highest mouth.
    pub depth_max_m: f32,
    /// The largest height between the floors of two chambers in a chain.
    pub link_drop_m: f32,
    /// The first chamber of each system (the hall) is at least this wide.
    pub hall_width_min_m: f32,
    /// The smallest width of a chamber.
    pub chamber_width_min_m: f32,
    /// The largest width of a chamber.
    pub chamber_width_max_m: f32,
    /// The smallest height of a chamber.
    pub chamber_height_min_m: f32,
    /// The largest height of a chamber.
    pub chamber_height_max_m: f32,
    /// The height of a chamber is at least this part of its width.
    pub chamber_flat_min: f32,
    /// The height of a chamber is at most this part of its width.
    pub chamber_flat_max: f32,
    /// The flat floor cuts the ball at this part of its half height
    /// below the centre (0 is the middle, 1 is the bottom).
    pub floor_cut: f32,
    /// The smallest width of a tunnel.
    pub tunnel_width_min_m: f32,
    /// The largest width of a tunnel.
    pub tunnel_width_max_m: f32,
    /// The smallest width of a hillside mouth.
    pub mouth_width_min_m: f32,
    /// The largest width of a hillside mouth.
    pub mouth_width_max_m: f32,
    /// The smallest width of a sinkhole shaft.
    pub shaft_width_min_m: f32,
    /// The largest width of a sinkhole shaft.
    pub shaft_width_max_m: f32,
    /// The longest sinkhole shaft, from the ground to the chamber roof.
    pub shaft_length_max_m: f32,
    /// The chance (0 to 1) that a system has a sinkhole.
    pub sinkhole_chance: f32,
    /// The most dead-end side tunnels in a system.
    pub branch_max: u32,
    /// The chance (0 to 1) of an extra tunnel that makes a loop.
    pub loop_chance: f32,
    /// A hillside mouth is on a slope of at least this value.
    pub hill_slope_min: f32,
    /// A hillside mouth is on a slope of at most this value.
    pub hill_slope_max: f32,
    /// The slope of the first tunnel from a hillside mouth into the hill.
    pub entry_descent: f32,
    /// The rock over a hillside mouth, as a part of its radius: the
    /// mouth opens in a rock face with this much rock above the opening.
    pub mouth_lip_part: f32,
    /// The rock over a hillside mouth is at least this thick, in metres.
    pub mouth_lip_min_m: f32,
    /// The half width of the cut in front of a hillside mouth, as a
    /// part of the mouth radius.
    pub mouth_cut_width_part: f32,
    /// The face of a hillside mouth is at most this far into the hill
    /// from its site, in metres. Further in (on gentle ground), the
    /// mouth has no cut and opens in the slope as before.
    pub mouth_cut_max_m: f32,
    /// The way into a hillside mouth is open to the sky for at most so many
    /// widths of its tunnel. A longer one is a trench (S-261).
    pub mouth_open_widths: f32,
    /// The tunnel from the entrance to the hall is not steeper than this.
    pub walk_slope: f32,
    /// The steepest tunnel between two chambers.
    pub steep_slope: f32,
    /// The thinnest rock between a cave and the ground above it, except
    /// at mouths.
    pub roof_min_m: f32,
    /// The length of one capsule of a tunnel.
    pub segment_m: f32,
    /// How far noise bends a tunnel to the side.
    pub bend_m: f32,
    /// How far noise bends a tunnel up or down.
    pub bend_up_m: f32,
    /// The length of one bend of a tunnel.
    pub bend_wavelength_m: f32,
    /// How much the radius of a tunnel changes along it (0 to 1).
    pub radius_wobble: f32,
    /// The size of the bumps in the cave walls.
    pub wall_noise_wavelength_m: f32,
    /// The height of the bumps in a chamber, as a part of its half height.
    pub chamber_noise_part: f32,
    /// The height of the bumps in a tunnel, as a part of its radius.
    pub tunnel_noise_part: f32,
    /// The bumps are never higher than this.
    pub noise_max_m: f32,
    /// The size of the smooth join between two shapes (the smooth-union
    /// radius). The join adds at most this much air.
    pub smooth_m: f32,
    /// The side of one cell of the spatial grid.
    pub grid_cell_m: f32,
    /// Sky visibility falls to 37% at this distance along the tunnels
    /// from a mouth.
    pub sky_falloff_m: f32,
    /// The light goes this much farther down a vertical shaft than
    /// along a tunnel (a part: 0.35 counts each metre of shaft as 0.35 m).
    pub shaft_light_scale: f32,

    // The shapes of the cave rework (caves rework, 2026-12-19). A
    // "weights" list gives how often each choice comes; the values do
    // not need to add up to 1.
    /// The chance (0 to 1) that one chamber of the chain is a cavern:
    /// a very large chamber, often with a drop hole in its roof.
    pub cavern_chance: f32,
    /// The smallest width of a cavern.
    pub cavern_width_min_m: f32,
    /// The largest width of a cavern.
    pub cavern_width_max_m: f32,
    /// The smallest height of a cavern.
    pub cavern_height_min_m: f32,
    /// The largest height of a cavern.
    pub cavern_height_max_m: f32,
    /// The most lobes of a chamber. A lobe is a smaller chamber that
    /// bulges out of the side of a chamber, with its floor higher (a
    /// shelf), at the same height or lower (a pit). The steps between
    /// the floors make the cliffs and the edges.
    pub lobes_max: u32,
    /// The weights of the floor of a lobe: a pit, the same level, a shelf.
    pub lobe_weights: [f32; 3],
    /// The smallest step between the floor of a chamber and a shelf or a pit.
    pub tier_min_m: f32,
    /// The largest step between the floor of a chamber and a shelf or a pit.
    pub tier_max_m: f32,
    /// The rock forms in each 10 000 m² of chamber floor.
    pub rock_density: f32,
    /// The most rock forms in one chamber.
    pub rocks_max: u32,
    /// The weights of the rock forms: a column (floor to roof), a
    /// stalagmite, a stalactite, an arch (a rock bridge over the
    /// floor), a boulder.
    pub rock_weights: [f32; 5],
    /// The smallest radius at the foot of a rock form.
    pub rock_radius_min_m: f32,
    /// The largest radius at the foot of a rock form.
    pub rock_radius_max_m: f32,
    /// A cavern (`cavern_width_min_m`) has one giant pillar for each this
    /// many metres of its width (0: none).
    pub giant_spacing_m: f32,
    /// The longest arch.
    pub arch_span_max_m: f32,
    /// The height of the bumps of a rock form, as a part of its radius.
    pub rock_noise_part: f32,
    /// The size of the smooth join between a rock form and the cave wall.
    pub rock_smooth_m: f32,
    /// The chance (0 to 1) that a system gets a drop hole: a small
    /// hole in the ground with a shaft into the roof of the cavern, or
    /// of another room at least `drop_room_min_m` wide.
    pub drop_chance: f32,
    /// A drop hole leads into a room at least this wide.
    pub drop_room_min_m: f32,
    /// The smallest width of a drop hole.
    pub drop_width_min_m: f32,
    /// The largest width of a drop hole.
    pub drop_width_max_m: f32,
    /// The fall from the ground at a drop hole to the cavern floor is at
    /// least this long.
    pub drop_fall_min_m: f32,
    /// The fall from the ground at a drop hole to the cavern floor is at
    /// most this long.
    pub drop_fall_max_m: f32,
    /// The longest shaft of a drop hole, from the ground to the cavern roof.
    pub drop_shaft_max_m: f32,
    /// The most sinkholes of a system (a drop hole does not count).
    pub sinkholes_max: u32,
    /// The weights of the size of a sinkhole: small, medium, a wide pit.
    pub sinkhole_weights: [f32; 3],
    /// The smallest width of a wide pit.
    pub pit_width_min_m: f32,
    /// The largest width of a wide pit.
    pub pit_width_max_m: f32,
    /// The weights of the size of a hillside mouth: a small crack, a
    /// normal mouth (`mouth_width_min_m` to `mouth_width_max_m`), a
    /// huge arch.
    pub mouth_weights: [f32; 3],
    /// The smallest width of a small hillside mouth.
    pub crack_width_min_m: f32,
    /// The smallest width of a huge hillside mouth.
    pub huge_mouth_width_min_m: f32,
    /// The largest width of a huge hillside mouth.
    pub huge_mouth_width_max_m: f32,
    /// The weights of how many hillside mouths a system has: one, two,
    /// and so on up to eight. Many systems have one or two, a few have
    /// many. A sinkhole or a drop hole comes on top of these.
    pub entrance_weights: [f32; 8],
    /// An extra hillside mouth is at most this far from a chamber of its
    /// system, on the ground plane.
    pub extra_mouth_reach_m: f32,
    /// The most extra tunnels between two chambers (loops, so more than
    /// one way goes through a system). Each has `loop_chance`.
    pub links_max: u32,
    /// The chance (0 to 1) that a side tunnel leaves a chamber high on
    /// its wall (an opening above a drop).
    pub ledge_exit_chance: f32,
    /// A water hook is made only where the water falls at least this far.
    pub hook_fall_min_m: f32,

    // The second cave pass (2026-12-20): rough rock, sizes and inner
    // structures.
    /// The weights of the size of a tunnel: a squeeze
    /// (`squeeze_width_min_m` to `tunnel_width_min_m`), a normal tunnel,
    /// a wide gallery (`gallery_width_min_m` to `tunnel_width_max_m`).
    pub tunnel_weights: [f32; 3],
    /// The smallest width of a squeeze.
    pub squeeze_width_min_m: f32,
    /// The smallest width of a wide gallery.
    pub gallery_width_min_m: f32,
    /// The weights of the size of a chamber of the chain: a small room
    /// (up to `room_small_max_m` wide), a medium room, a large hall
    /// (`room_large_min_m` or more).
    pub room_weights: [f32; 3],
    /// A small room is at most this wide.
    pub room_small_max_m: f32,
    /// A large hall is at least this wide.
    pub room_large_min_m: f32,
    /// The size of the rough bumps of the rock (ridged noise).
    pub rough_wavelength_m: f32,
    /// The height of the rough bumps of a chamber wall, as a part of its
    /// half height.
    pub chamber_rough_part: f32,
    /// The height of the rough bumps of a tunnel wall, as a part of its
    /// radius.
    pub tunnel_rough_part: f32,
    /// The rough bumps are never higher than this.
    pub rough_max_m: f32,
    /// The rough bumps of a floor, as a part of the rough bumps of its
    /// walls.
    pub floor_rough_part: f32,
    /// The rock layers: the height of one layer. Each layer pushes out
    /// a little at its foot, so the walls get ledges and overhangs.
    pub strata_m: f32,
    /// How far the rock layers push out of a chamber wall.
    pub strata_depth_m: f32,
    /// The weights of the floor of a chamber: flat, rolling, broken.
    pub floor_weights: [f32; 3],
    /// The highest bumps of a rolling floor.
    pub rolling_relief_m: f32,
    /// The highest bumps of a broken floor.
    pub broken_relief_m: f32,
    /// The mesas (flat-topped rock blocks with steep sides, a raised
    /// floor that makes cliffs) in each 10 000 m² of a chamber floor
    /// 120 m wide or more.
    pub mesa_density: f32,
    /// The lowest mesa.
    pub mesa_height_min_m: f32,
    /// The highest mesa.
    pub mesa_height_max_m: f32,
    /// The smallest radius of a mesa.
    pub mesa_radius_min_m: f32,
    /// The largest radius of a mesa.
    pub mesa_radius_max_m: f32,
    /// The chance (0 to 1) that a pit lobe gets a natural bridge over it,
    /// at the height of the chamber floor.
    pub bridge_chance: f32,
    /// The chance (0 to 1) that a high side tunnel of a chamber gets a
    /// ledge path along the wall from the floor up to it.
    pub ledge_path_chance: f32,
    /// The steepest part of a ledge path.
    pub ledge_path_slope: f32,
    /// The most alcoves (small rooms in the wall) of a chamber.
    pub alcoves_max: u32,
    /// The smallest width of an alcove.
    pub alcove_width_min_m: f32,
    /// The largest width of an alcove.
    pub alcove_width_max_m: f32,
    /// The most chimneys (narrow shafts up from the roof that end in the
    /// rock) of a chamber.
    pub chimneys_max: u32,
    /// The most potholes (round holes with steep walls in a floor) of a
    /// chamber.
    pub potholes_max: u32,
    /// The deepest pothole.
    pub pothole_depth_max_m: f32,
    /// The chance (0 to 1) that a stalactite is a cluster of thin ones.
    pub cluster_chance: f32,
    /// A rock form ends in a tip at least this wide (a radius), so no
    /// part of it breaks off and floats.
    pub rock_tip_min_m: f32,
    /// The light from a sinkhole or a drop hole: the cone of light grows
    /// this much wider for each metre that it falls.
    pub beam_spread: f32,
    /// The light of the bright patch under a hole (0 to 1, as the sky
    /// visibility).
    pub beam_light: f32,
    /// The light of the patch falls to half at this depth below the hole.
    pub beam_half_m: f32,
    /// How much of the light on the floor under a hole goes on to the rock
    /// around (0: none). It is baked in the cave mesh.
    pub beam_bounce: f32,
    /// A system where no drop hole fits the limits above tries again with
    /// these: the steepest ground at the hole,
    pub drop_far_slope: f32,
    /// the longest shaft from the ground to the room roof,
    pub drop_far_shaft_m: f32,
    /// and the longest fall to the floor.
    pub drop_far_fall_m: f32,
    /// The chance (0 to 1) that a shelf lobe more than 6 m up gets a stair
    /// of terraces. A big chamber with no stair gets one to a lookout at
    /// the same chance. A high side tunnel gets one at `ledge_path_chance`.
    pub stair_chance: f32,
    /// The chance (0 to 1) that two mesas near each other get a high
    /// natural bridge between their tops.
    pub high_bridge_chance: f32,
    /// The longest natural bridge over a pit.
    pub bridge_span_max_m: f32,
    /// How rough a natural bridge is, as a part of its radius. Above about
    /// 0.4 a thin span can break into floating bits.
    pub bridge_rough_part: f32,
    /// A bridge or an arch is a flat deck: its half width and its half
    /// thickness as parts of its radius.
    pub slab_width_part: f32,
    pub slab_thick_part: f32,

    // The world joins (2026-12-20): the caves meet the water and the
    // hills (`crate::joins`).
    /// How much a hillside site with a river below it is preferred for a
    /// mouth: its order key is divided by `1 + weight`. 0 turns it off.
    pub spring_site_weight: f32,
    /// The most caves with their mouth behind a waterfall. Each is one more
    /// cave system, so the others do not change. 0 in the plain zone.
    pub veils_max: usize,
    /// The most caves with their mouth in a cliff over a lake, made the same
    /// way.
    pub grottos_max: usize,
    /// The most groves of glowing fungus (`groves.rs`).
    pub groves_max: usize,
    /// How much a steep hillside site (a cliff) is preferred, at the
    /// steepest slope (`hill_slope_max`). 0 turns it off.
    pub cliff_site_weight: f32,
    /// How much a sinkhole place with a river above it is preferred:
    /// the sinkhole takes the best of its tries. 0: the first try that fits.
    pub sink_site_weight: f32,
    /// A spring walks at most this far from its mouth to find water; a
    /// hillside site with a calm river this near below it (0.45 of it) is
    /// preferred.
    pub spring_reach_m: f32,
    /// The chance (0 to 1) that a hillside mouth with water below it gets
    /// a spring stream: each zone draws its own between these two, so in
    /// some worlds most mouths run and in others nearly all stay dry.
    pub mouth_spring_chance_min: f32,
    pub mouth_spring_chance_max: f32,
    /// The width of a spring stream: a part of the mouth width, from
    /// `stream_width_min_m` to `stream_width_max_m`.
    pub spring_width_part: f32,
    /// A river cell this near a sinkhole, and higher, can send a stream
    /// into it.
    pub sink_reach_m: f32,
    /// The chance (0 to 1) that a sinkhole with a river above it gets a
    /// stream. Off for now (2026-12-20): the one sink that passes the
    /// rules (seed 7) is a short slab at the bank, and no picture shows
    /// it pour into its hole.
    pub sink_chance: f32,
    /// The narrowest stream at a cave.
    pub stream_width_min_m: f32,
    /// The widest stream at a cave.
    pub stream_width_max_m: f32,
    /// A sink stream falls this far into the shaft before it ends.
    pub sink_plunge_m: f32,
    /// A spring widens by this much for each metre that it runs (it
    /// gathers water), from `stream_width_min_m`.
    pub spring_widen_per_m: f32,
    /// A spring fans out over its last metres where it meets the water.
    pub spring_fan_m: f32,
    /// The width at the very end of the fan, as a part of the width before it.
    pub spring_fan_part: f32,
    /// The most streams that start on open ground (seeps and high
    /// springs) in the wettest zone. A zone draws its wetness from 0 to 1.
    pub seeps_max: u32,
    /// The fewest and the most streams of all kinds in a zone (driest and
    /// wettest).
    pub streams_min: u32,
    pub streams_max: u32,
    /// The spacing of the grid on which seep places are looked for.
    pub seep_grid_m: f32,
    /// A seep place is this much lower than the ring 12 m around it (a
    /// hollow where water gathers).
    pub seep_hollow_min_m: f32,
    /// How much high ground is preferred for a seep (a spring on a high
    /// shoulder), against how hollow the place is.
    pub seep_high_weight: f32,
    /// The width of a seep where it starts: a trickle.
    pub seep_width_start_m: f32,
    /// Two streams start at least this far apart.
    pub source_spacing_m: f32,
    /// The special rooms and passages (`forms.rs`). None in the plain zone.
    pub forms: FormParams,
    /// The length of the way from the entrance to the hall.
    pub hall_way_m: (f32, f32),
    /// The shortest way between two chambers of the chain.
    pub link_way_min_m: f32,
    /// Only this kind of cave, in a zone with a geology: for tests and
    /// pictures.
    pub only_kind: Option<CaveKind>,
}

impl Default for CaveParams {
    fn default() -> Self {
        Self {
            systems_min: 2,
            systems_max: 5,
            edge_margin_m: 10.0,
            deep_border_m: 100.0,
            system_spacing_m: 220.0,
            start_clear_m: 80.0,
            near_mouth_m: 450.0,
            depth_min_m: 160.0,
            depth_max_m: 460.0,
            link_drop_m: 110.0,
            hall_width_min_m: 100.0,
            chamber_width_min_m: 40.0,
            chamber_width_max_m: 250.0,
            chamber_height_min_m: 20.0,
            chamber_height_max_m: 120.0,
            chamber_flat_min: 0.25,
            chamber_flat_max: 0.6,
            floor_cut: 0.6,
            tunnel_width_min_m: 3.0,
            tunnel_width_max_m: 28.0,
            mouth_width_min_m: 4.0,
            mouth_width_max_m: 10.0,
            shaft_width_min_m: 6.0,
            shaft_width_max_m: 16.0,
            shaft_length_max_m: 150.0,
            sinkhole_chance: 0.5,
            branch_max: 2,
            loop_chance: 0.35,
            hill_slope_min: 0.35,
            hill_slope_max: 1.2,
            entry_descent: 0.15,
            mouth_lip_part: 0.5,
            mouth_lip_min_m: 2.5,
            mouth_cut_width_part: 1.25,
            mouth_cut_max_m: 45.0,
            mouth_open_widths: 2.0,
            walk_slope: 0.36,
            steep_slope: 0.9,
            roof_min_m: 8.0,
            segment_m: 10.0,
            bend_m: 5.0,
            bend_up_m: 1.5,
            bend_wavelength_m: 60.0,
            radius_wobble: 0.2,
            wall_noise_wavelength_m: 40.0,
            chamber_noise_part: 0.2,
            tunnel_noise_part: 0.2,
            noise_max_m: 8.0,
            smooth_m: 3.0,
            grid_cell_m: 16.0,
            sky_falloff_m: 24.0,
            shaft_light_scale: 0.35,
            cavern_chance: 0.85,
            cavern_width_min_m: 200.0,
            cavern_width_max_m: 380.0,
            cavern_height_min_m: 60.0,
            cavern_height_max_m: 140.0,
            lobes_max: 4,
            lobe_weights: [0.3, 0.25, 0.45],
            tier_min_m: 6.0,
            tier_max_m: 34.0,
            rock_density: 2.5,
            rocks_max: 24,
            rock_weights: [0.25, 0.3, 0.2, 0.1, 0.15],
            rock_radius_min_m: 1.5,
            rock_radius_max_m: 7.0,
            giant_spacing_m: 120.0,
            arch_span_max_m: 90.0,
            rock_noise_part: 0.4,
            rock_smooth_m: 3.0,
            drop_chance: 0.9,
            drop_room_min_m: 120.0,
            drop_width_min_m: 3.0,
            drop_width_max_m: 6.0,
            drop_fall_min_m: 60.0,
            drop_fall_max_m: 240.0,
            drop_shaft_max_m: 180.0,
            sinkholes_max: 2,
            sinkhole_weights: [0.4, 0.4, 0.2],
            pit_width_min_m: 18.0,
            pit_width_max_m: 36.0,
            mouth_weights: [0.25, 0.6, 0.15],
            crack_width_min_m: 3.0,
            huge_mouth_width_min_m: 12.0,
            huge_mouth_width_max_m: 18.0,
            entrance_weights: [0.3, 0.24, 0.17, 0.11, 0.07, 0.05, 0.035, 0.025],
            extra_mouth_reach_m: 320.0,
            links_max: 2,
            ledge_exit_chance: 0.4,
            hook_fall_min_m: 4.0,
            tunnel_weights: [0.15, 0.65, 0.2],
            squeeze_width_min_m: 2.2,
            gallery_width_min_m: 14.0,
            room_weights: [0.3, 0.45, 0.25],
            room_small_max_m: 60.0,
            room_large_min_m: 140.0,
            rough_wavelength_m: 9.0,
            chamber_rough_part: 0.06,
            tunnel_rough_part: 0.18,
            rough_max_m: 2.2,
            floor_rough_part: 0.3,
            strata_m: 5.5,
            strata_depth_m: 1.6,
            floor_weights: [0.25, 0.5, 0.25],
            rolling_relief_m: 2.5,
            broken_relief_m: 5.0,
            mesa_density: 0.5,
            mesa_height_min_m: 5.0,
            mesa_height_max_m: 22.0,
            mesa_radius_min_m: 5.0,
            mesa_radius_max_m: 22.0,
            bridge_chance: 0.6,
            ledge_path_chance: 0.6,
            ledge_path_slope: 0.45,
            alcoves_max: 4,
            alcove_width_min_m: 6.0,
            alcove_width_max_m: 18.0,
            chimneys_max: 2,
            potholes_max: 2,
            pothole_depth_max_m: 14.0,
            cluster_chance: 0.4,
            rock_tip_min_m: 1.3,
            beam_spread: 0.18,
            beam_light: 0.6,
            beam_half_m: 60.0,
            beam_bounce: 2.0,
            drop_far_slope: 1.3,
            drop_far_shaft_m: 280.0,
            drop_far_fall_m: 330.0,
            stair_chance: 0.7,
            high_bridge_chance: 0.6,
            bridge_span_max_m: 70.0,
            bridge_rough_part: 0.3,
            slab_width_part: 1.5,
            slab_thick_part: 0.6,
            spring_site_weight: 3.0,
            veils_max: 0,
            grottos_max: 0,
            groves_max: 0,
            cliff_site_weight: 0.5,
            sink_site_weight: 1.0,
            spring_reach_m: 200.0,
            mouth_spring_chance_min: 0.15,
            mouth_spring_chance_max: 0.6,
            spring_width_part: 0.5,
            sink_reach_m: 70.0,
            sink_chance: 0.0,
            stream_width_min_m: 1.5,
            stream_width_max_m: 4.0,
            sink_plunge_m: 14.0,
            spring_widen_per_m: 0.04,
            spring_fan_m: 8.0,
            spring_fan_part: 2.2,
            seeps_max: 6,
            streams_min: 3,
            streams_max: 10,
            seep_grid_m: 24.0,
            seep_hollow_min_m: 0.6,
            seep_high_weight: 0.8,
            seep_width_start_m: 0.6,
            source_spacing_m: 120.0,
            forms: FormParams::default(),
            hall_way_m: (60.0, 180.0),
            link_way_min_m: 40.0,
            only_kind: None,
        }
    }
}

/// The kind of a node of the cave graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// A chamber: a flattened ball with a flat floor.
    Chamber,
    /// A point where tunnels meet, or the end of a tunnel.
    Joint,
}

/// One node of a cave system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaveNode {
    /// The centre (x, y, z) in metres.
    pub pos: [f32; 3],
    /// A chamber: half of its width. A joint: the radius of its tunnel.
    pub radius_m: f32,
    /// A chamber: half of its height (of the full ball). A joint: 0.
    pub half_height_m: f32,
    /// A chamber: the height (y) of its flat floor. A joint: its centre.
    pub floor_y: f32,
    /// A chamber: the height of the large bumps of its floor (0 is a
    /// flat floor). A joint: 0.
    pub relief_m: f32,
    /// The kind of the node.
    pub kind: NodeKind,
    /// The distance along the tunnels to the nearest mouth, for the sky
    /// visibility. A metre of shaft counts as `shaft_light_scale` m.
    pub mouth_path_m: f32,
    /// A chamber whose air is in [`CaveSystem::air`], not a ball. The numbers
    /// here are then only about right.
    pub own: bool,
}

/// The kind of an edge of the cave graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    /// A tunnel: capsules along a bent path.
    Tunnel,
    /// A vertical tunnel from a sinkhole mouth down to a chamber.
    Shaft,
    /// A link from a chamber to a joint inside it. It makes no shape.
    Inside,
}

/// One edge of a cave system.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveEdge {
    /// The index of the first node in [`CaveSystem::nodes`].
    pub a: usize,
    /// The index of the second node.
    pub b: usize,
    /// The radius at node `a`.
    pub radius_start_m: f32,
    /// The radius at node `b`.
    pub radius_end_m: f32,
    /// The seed of the noise of this edge.
    pub noise_seed: u32,
    /// The kind of the edge.
    pub kind: EdgeKind,
    /// The bent path from node `a` to node `b`, with both ends.
    pub path: Vec<[f32; 3]>,
    /// The radius at each point of `path`.
    pub radii: Vec<f32>,
    /// The length of `path` in metres.
    pub length_m: f32,
    /// The air of the edge is in [`CaveSystem::air`], not a round tunnel.
    pub own: bool,
}

/// The kind of a cave mouth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouthKind {
    /// A tunnel comes out of a slope sideways.
    Hillside,
    /// A shaft opens upward from a chamber.
    Sinkhole,
    /// A floor that breaks and drops the bear into a cave (R23). The
    /// generator does not make these yet (S-172).
    CrumblingFloor,
}

/// One place where a cave opens to the surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Mouth {
    /// The point on the ground at the middle of the mouth.
    pub pos: [f32; 3],
    /// The kind of the mouth.
    pub kind: MouthKind,
    /// The radius of the tunnel or shaft at the mouth.
    pub radius_m: f32,
    /// The index of the node at the outer end of the mouth tunnel.
    pub node: usize,
    /// The direction into the cave on the ground plane (x, z), a unit
    /// vector. A sinkhole has (0, 0).
    pub facing: [f32; 2],
    /// The rock above the cave can be thinner than `roof_min_m` in
    /// this horizontal distance from `pos`.
    pub exempt_radius_m: f32,
    /// What is in front of the mouth.
    pub front: MouthFront,
}

/// What a bear crosses to come to a mouth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouthFront {
    #[default]
    Ground,
    /// The mouth is behind the curtain of a waterfall, over its pool.
    Fall,
    /// The mouth is in a cliff on the shore of a lake: a bear swims to it.
    Lake,
}

/// The kind of a rock form in the cave air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RockKind {
    /// A column from the floor to the roof, thin in the middle.
    Column,
    /// A cone that grows up from the floor.
    Stalagmite,
    /// A cone that hangs from the roof.
    Stalactite,
    /// A rock bridge over the floor, from wall to wall.
    Arch,
    /// A large round rock on the floor.
    Boulder,
    /// A rock block with a flat top and steep sides: a raised floor in a
    /// chamber, with a cliff all around. A tall thin one is a tower.
    /// `path` has the foot and the top, `radii` the radius at each.
    Mesa,
    /// A natural bridge over a pit, with its top near the chamber floor.
    Bridge,
    /// A ledge path along a chamber wall, from the floor up to a high
    /// side tunnel.
    Ledge,
}

/// The kind of a hollow in the rock of a chamber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoidKind {
    /// A round hole with steep walls in the floor.
    Pothole,
    /// A narrow shaft up from the roof that ends in the rock.
    Chimney,
}

/// The cut in the hillside in front of a hillside mouth: an open notch
/// with a flat floor and steep rock walls. Its back is a rock face, and
/// the mouth tunnel goes into the face with rock over it, so the mouth
/// is a dark opening in a face and not a hole in the slope.
#[derive(Clone, Debug, PartialEq)]
pub struct MouthCut {
    /// The middle of the back of the floor, at the foot of the face.
    pub back: [f32; 3],
    /// The direction out of the hill (x, z), a unit vector.
    pub out: [f32; 2],
    /// The length of the floor from the face out to the slope.
    pub length_m: f32,
    /// The half width of the floor.
    pub half_width_m: f32,
    /// The walls go up to this height (above the ground of the cut).
    pub top_y: f32,
}

/// A hollow of a chamber: an upright cylinder of air with flat ends.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveVoid {
    /// The kind of the hollow.
    pub kind: VoidKind,
    /// The chamber node that holds it.
    pub node: usize,
    /// The middle of the bottom end.
    pub base: [f32; 3],
    /// The height from the bottom to the top.
    pub height_m: f32,
    /// The radius at the bottom.
    pub radius_bottom_m: f32,
    /// The radius at the top.
    pub radius_top_m: f32,
}

/// A smaller chamber gets no stars ([`Caves::star_chamber`]).
const STAR_MIN_RADIUS_M: f32 = 40.0;

/// A cone of light under a sinkhole or a drop hole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    /// The middle of the hole at the lower end of the shaft.
    pub top: [f32; 3],
    /// The radius of the shaft.
    pub radius_m: f32,
    /// The height of the floor under the hole.
    pub floor_y: f32,
}

/// A rock form in a chamber: a chain of capsules with a changing
/// radius. It takes air away from the chamber.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveRock {
    /// The kind of the form.
    pub kind: RockKind,
    /// The chamber node that holds it.
    pub node: usize,
    /// The points of the chain.
    pub path: Vec<[f32; 3]>,
    /// The radius at each point.
    pub radii: Vec<f32>,
}

/// The kind of a place where water can come into a cave, fall in it or
/// leave it. The cave makes the place; the water code can put a fall
/// there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookKind {
    /// A sinkhole or a drop hole: water on the ground can fall down the
    /// shaft to the floor below. `top` is the middle of the hole on the
    /// ground.
    Sink,
    /// A hillside mouth: water from the cave can flow out over the lip
    /// and down the slope. `top` is the floor at the lip.
    Spring,
    /// The edge of a shelf over a lower floor in a chamber.
    Ledge,
    /// A side tunnel that opens high on a chamber wall.
    WallOutlet,
}

/// A place for a waterfall at a cave.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterHook {
    /// The kind of the place.
    pub kind: HookKind,
    /// The index of the system in [`Caves::systems`].
    pub system: usize,
    /// Where the water starts to fall (on the floor, the ground or the lip).
    pub top: [f32; 3],
    /// Where the water lands: the floor straight below `top`, or, for a
    /// spring, the ground below the lip.
    pub bottom: [f32; 3],
    /// The width of the opening or the edge.
    pub width_m: f32,
    /// The direction in which the water goes over the edge (x, z), a
    /// unit vector. A sink has (0, 0).
    pub dir: [f32; 2],
    /// A sink or a spring: the index of its mouth in
    /// [`CaveSystem::mouths`].
    pub mouth: Option<usize>,
}

impl WaterHook {
    /// The height of the fall.
    pub fn drop_m(&self) -> f32 {
        self.top[1] - self.bottom[1]
    }
}

/// One cave system: a graph of chambers and tunnels.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveSystem {
    /// The number of the system in the zone (0, 1, 2 ...).
    pub index: usize,
    /// A seeded number from the place of the first mouth. It stays the same
    /// when another system of the zone comes or goes.
    pub key: u32,
    /// The chambers and joints.
    pub nodes: Vec<CaveNode>,
    /// The tunnels, shafts and inside links.
    pub edges: Vec<CaveEdge>,
    /// The mouths. The first mouth is a hillside mouth.
    pub mouths: Vec<Mouth>,
    /// The rock forms in the chambers.
    pub rocks: Vec<CaveRock>,
    /// The potholes and chimneys of the chambers.
    pub voids: Vec<CaveVoid>,
    /// The cuts in the hillside in front of the hillside mouths.
    pub cuts: Vec<MouthCut>,
    /// The chamber nodes that are lobes of another chamber (also in
    /// `nodes`).
    pub lobes: Vec<usize>,
    /// The cavern of the system, if it has one.
    pub cavern: Option<usize>,
    /// The drop hole of the system: its index in `mouths`.
    pub drop: Option<usize>,
    /// The lowest point of cave air (without the wall bumps).
    pub lowest_y: f32,
    /// The highest point of cave air (without the wall bumps). A mouth
    /// tunnel can come out above the ground.
    pub highest_y: f32,
    /// The special rooms and passages (`forms.rs`).
    pub extra: CaveExtra,
    /// What made the system (`kinds/`).
    pub kind: CaveKind,
    /// The air of the rooms and ways that are not round.
    pub air: Vec<AirForm>,
    /// Pillars, blocks and walls of rock in that air.
    pub stones: Vec<Stone>,
}

impl CaveSystem {
    /// Gives the height of the highest mouth (on the ground).
    pub fn highest_mouth_y(&self) -> f32 {
        self.mouths
            .iter()
            .map(|m| m.pos[1])
            .fold(f32::NEG_INFINITY, f32::max)
    }

    /// Gives the indices of the chamber nodes.
    pub fn chambers(&self) -> impl Iterator<Item = usize> + '_ {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == NodeKind::Chamber)
            .map(|(i, _)| i)
    }
}

/// A chamber of the zone: the system number and the node number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChamberRef {
    /// The index in [`Caves::systems`].
    pub system: usize,
    /// The index in [`CaveSystem::nodes`].
    pub node: usize,
}

/// The cave layer of one zone.
#[derive(Clone, Debug)]
pub struct Caves {
    /// The seed of the zone.
    pub seed: u32,
    /// The settings that made the caves.
    pub params: CaveParams,
    /// All mouths and holes in the ground are inside this radius from the
    /// centre of the zone, inside the smoke front.
    pub safe_radius_m: f32,
    /// All cave air is inside this radius from the centre of the zone. It
    /// reaches under the smoke.
    pub reach_radius_m: f32,
    /// The cave systems.
    pub systems: Vec<CaveSystem>,
    /// The number of tunnel parts that could not get a roof of
    /// `roof_min_m`. It is 0 in a good zone.
    pub roof_faults: usize,
    /// The places for waterfalls at the caves.
    pub hooks: Vec<WaterHook>,
    /// The cones of light under the sinkholes and the drop holes.
    pub beams: Vec<Beam>,
    shapes: Vec<field::Shape>,
    grid: field::Grid,
    noise_seed: u32,
    /// How the rock breaks, in a world with a geology.
    pub grain: Option<grain::GrainWorld>,
}

/// Gives the radius inside which the smoke front never comes, minus
/// `margin_m`. `half_size_m` is half the side of the zone.
pub fn safe_radius(half_size_m: f32, smoke: &SmokeParams, margin_m: f32) -> f32 {
    let nearest_front = ((smoke.front_fraction - smoke.swing_fraction) * half_size_m)
        .max(smoke.min_front_m)
        .min((half_size_m - smoke.border_margin_m).max(smoke.min_front_m));
    (nearest_front - margin_m).max(0.0)
}

/// Water (a lake, a river, a fall) near a point of a zone.
pub(crate) fn wet_near(zone: &Zone, x: f32, z: f32, r: f32) -> bool {
    let land = build::Land {
        h: &zone.heights,
        water: &zone.water,
        half: zone.heights.world_size() * 0.5,
    };
    land.wet(x, z, r)
}

impl Caves {
    /// Makes the caves of a zone. Make them right after
    /// `highlands::generate` and before `place_obstacles`: the caves read
    /// the heights, and the ash-crust pits change them. The roof has 1 m
    /// more rock than `roof_min_m` for the pits (0.55 m). `smoke` gives
    /// the safe part of the zone.
    pub fn generate(zone: &Zone, smoke: &SmokeParams, params: &CaveParams) -> Self {
        let half = zone.heights.world_size() * 0.5;
        let safe = safe_radius(half, smoke, params.edge_margin_m);
        let reach = (half - params.deep_border_m).max(safe);
        let (mut systems, roof_faults, drafts) = build::build(zone, safe, reach, params);
        forms::add_forms(&mut systems, zone.seed, params);
        if zone.geology.is_some() {
            kinds::open_the_lanes(&mut systems);
        }
        let noise_seed = zone.seed ^ 0xCA7E_5EED;
        let grain = zone.geology.as_ref().map(grain::GrainWorld::new);
        let shapes = field::make_shapes(&systems, params, grain.as_ref());
        let grid = field::Grid::new(&shapes, half, params.grid_cell_m);
        let mut caves = Self {
            seed: zone.seed,
            params: params.clone(),
            safe_radius_m: safe,
            reach_radius_m: reach,
            systems,
            roof_faults,
            hooks: Vec::new(),
            beams: Vec::new(),
            shapes,
            grid,
            noise_seed,
            grain,
        };
        // The bumps of the walls are only known now: each crystal and each
        // terrace must end in the rock.
        if forms::settle(&mut caves) {
            caves.shapes = field::make_shapes(&caves.systems, params, caves.grain.as_ref());
            caves.grid = field::Grid::new(&caves.shapes, half, params.grid_cell_m);
        }
        if zone.geology.is_some() {
            kinds::name_the_holes(&mut caves, &zone.heights);
            let fell = kinds::drop_what_floats(&mut caves);
            if kinds::thicken_the_crust(&mut caves, &zone.heights) || fell {
                caves.shapes = field::make_shapes(&caves.systems, params, caves.grain.as_ref());
                caves.grid = field::Grid::new(&caves.shapes, half, params.grid_cell_m);
            }
        }
        caves.hooks = drafts
            .iter()
            .filter_map(|h| caves.check_hook(&zone.heights, h))
            .collect();
        caves.beams = caves.find_beams(&zone.heights);
        caves
    }

    /// The chamber with the glowing points on its roof, like stars: the
    /// widest one with no daylight. A zone has one, so it is a find.
    pub fn star_chamber(&self) -> Option<ChamberRef> {
        let mut best: Option<(f32, ChamberRef)> = None;
        for (system, sys) in self.systems.iter().enumerate() {
            for node in sys.chambers() {
                let c = &sys.nodes[node];
                let lit = self.beams.iter().any(|b| {
                    (b.top[0] - c.pos[0]).hypot(b.top[2] - c.pos[2]) < c.radius_m + b.radius_m
                        && b.floor_y < c.pos[1] + c.half_height_m
                        && b.top[1] > c.floor_y
                });
                if !lit && c.radius_m >= STAR_MIN_RADIUS_M && best.is_none_or(|b| c.radius_m > b.0)
                {
                    best = Some((c.radius_m, ChamberRef { system, node }));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Finds the cone of light under each sinkhole and drop hole: the
    /// lower end of its shaft and the floor below it.
    fn find_beams(&self, ground: &HeightMap) -> Vec<Beam> {
        let mut beams = Vec::new();
        for sys in &self.systems {
            for m in &sys.mouths {
                if m.kind != MouthKind::Sinkhole {
                    continue;
                }
                let Some(e) = sys
                    .edges
                    .iter()
                    .find(|e| e.kind == EdgeKind::Shaft && (e.a == m.node || e.b == m.node))
                else {
                    continue;
                };
                let low = if e.a == m.node {
                    e.path[e.path.len() - 1]
                } else {
                    e.path[0]
                };
                let Some(floor_y) = self.floor_below(ground, low, 600.0) else {
                    continue;
                };
                beams.push(Beam {
                    top: low,
                    radius_m: m.radius_m,
                    floor_y,
                });
            }
        }
        beams
    }

    /// Checks a water hook against the cave field and finds where the
    /// water starts and lands. Gives `None` if the place does not hold a
    /// fall (or, for a spring, an open lip).
    fn check_hook(&self, ground: &HeightMap, h: &build::HookDraft) -> Option<WaterHook> {
        let min = self.params.hook_fall_min_m;
        let make = |top: [f32; 3], bottom: [f32; 3], dir: [f32; 2]| WaterHook {
            kind: h.kind,
            system: h.system,
            top,
            bottom,
            width_m: h.width_m,
            dir,
            mouth: h.mouth,
        };
        match h.kind {
            HookKind::Sink => {
                let floor = self.floor_below(ground, h.from, 600.0)?;
                let top = [
                    h.from[0],
                    ground.sample_world(h.from[0], h.from[2]),
                    h.from[2],
                ];
                (top[1] - floor >= min)
                    .then(|| make(top, [h.from[0], floor, h.from[2]], [0.0, 0.0]))
            }
            HookKind::Spring => {
                let lip = self.floor_below(ground, h.from, 60.0)?;
                let low = ground.sample_world(h.to[0], h.to[1]);
                let v = [h.to[0] - h.from[0], h.to[1] - h.from[2]];
                let l = v[0].hypot(v[1]).max(1e-3);
                Some(make(
                    [h.from[0], lip, h.from[2]],
                    [h.to[0], low.min(lip), h.to[1]],
                    [v[0] / l, v[1] / l],
                ))
            }
            HookKind::Ledge | HookKind::WallOutlet => {
                let (top, bottom, dir) = self.find_edge(ground, h.from, h.to, min)?;
                Some(make(top, bottom, dir))
            }
        }
    }

    /// Walks on the ground plane from `from` toward `to`, at the height
    /// of `from`, and finds the first edge where the floor falls at
    /// least `min` m with a slope steeper than 1. Gives the top of the
    /// edge, the foot of the fall and the direction of the walk.
    fn find_edge(
        &self,
        ground: &HeightMap,
        from: [f32; 3],
        to: [f32; 2],
        min: f32,
    ) -> Option<([f32; 3], [f32; 3], [f32; 2])> {
        const STEP: f32 = 0.5;
        let v = [to[0] - from[0], to[1] - from[2]];
        let len = v[0].hypot(v[1]);
        if len < 1.0 {
            return None;
        }
        let dir = [v[0] / len, v[1] / len];
        let at = |s: f32| [from[0] + dir[0] * s, from[1], from[2] + dir[1] * s];
        let floor = |s: f32| {
            let q = at(s);
            if self.cave_value(q) >= 0.0 {
                None
            } else {
                self.floor_below(ground, q, 600.0)
            }
        };
        let steps = (len / STEP) as usize;
        let mut high: Option<f32> = None;
        let mut top: Option<(f32, f32)> = None;
        for i in 0..=steps {
            let s = i as f32 * STEP;
            let Some(f) = floor(s) else {
                continue;
            };
            let base = *high.get_or_insert(f);
            if f >= base - 1.0 {
                top = Some((s, f));
                continue;
            }
            let (ts, tf) = top?;
            if tf - f < min {
                continue;
            }
            // The foot: walk on while the floor still goes down.
            let mut foot = (s, f);
            let mut j = i + 1;
            while j <= steps {
                let sj = j as f32 * STEP;
                match floor(sj) {
                    Some(fj) if fj < foot.1 - 0.05 => foot = (sj, fj),
                    _ => break,
                }
                j += 1;
            }
            if foot.0 - ts > (tf - foot.1) + 2.0 {
                // A ramp, not a fall.
                return None;
            }
            let t = at(ts);
            let b = at(foot.0);
            return Some(([t[0], tf, t[2]], [b[0], foot.1, b[2]], dir));
        }
        None
    }

    /// Gives all mouths of all systems.
    pub fn mouths(&self) -> impl Iterator<Item = &Mouth> {
        self.systems.iter().flat_map(|s| s.mouths.iter())
    }

    /// Gives the number of SDF shapes (chambers and capsules).
    pub fn shape_count(&self) -> usize {
        self.shapes.len()
    }

    /// Gives a hash of the cave graph. Use it to compare two zones.
    pub fn checksum(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut put = |v: u32| {
            for b in v.to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        for s in &self.systems {
            put(s.index as u32);
            for n in &s.nodes {
                for v in n.pos {
                    put(v.to_bits());
                }
                put(n.radius_m.to_bits());
                put(n.half_height_m.to_bits());
                put(n.floor_y.to_bits());
                put(n.relief_m.to_bits());
                put(n.kind as u32);
                put(n.mouth_path_m.to_bits());
            }
            for e in &s.edges {
                put(e.a as u32);
                put(e.b as u32);
                put(e.noise_seed);
                put(e.kind as u32);
                for (p, r) in e.path.iter().zip(&e.radii) {
                    for v in p {
                        put(v.to_bits());
                    }
                    put(r.to_bits());
                }
            }
            for r in &s.rocks {
                put(r.kind as u32);
                for (q, rr) in r.path.iter().zip(&r.radii) {
                    for v in q {
                        put(v.to_bits());
                    }
                    put(rr.to_bits());
                }
            }
            for v in &s.voids {
                put(v.kind as u32);
                for x in v.base {
                    put(x.to_bits());
                }
                put(v.height_m.to_bits());
                put(v.radius_bottom_m.to_bits());
                put(v.radius_top_m.to_bits());
            }
            for m in &s.mouths {
                for v in m.pos {
                    put(v.to_bits());
                }
                put(m.kind as u32);
                put(m.radius_m.to_bits());
            }
            s.extra.numbers(|v| put(v.to_bits()));
        }
        h
    }
}

/// The seeded values of the caves (`plan/recipe.md`, S-218). The
/// special rooms (`forms.rs`) are not in this table: `seeded` sets their
/// chances from the wildness. The main dial of the caves is `hollow`.
pub const KNOBS: &[Knob] = &[];

/// Makes the `CaveParams` of a zone from the base, the dials and the
/// draws. A seeded zone has stream beds and grown pillars. Natural rooms
/// (a lake, rimstone, crystals, a canyon) come in all zones, more in wild
/// ones. The strange ones (a sponge, ribs) come only in wild zones.
pub fn seeded(base: &CaveParams, dials: &Dials, draw: &Draw) -> CaveParams {
    let mut p = base.clone();
    if dials.wobble <= 0.0 {
        return p;
    }
    let wild = dials.wild.clamp(0.0, 1.0);
    let wet = dials.get(Dial::Wet);
    let hollow = dials.get(Dial::Hollow);
    let strange = dials
        .get(Dial::Strange)
        .max(((wild - 0.45) / 0.55).max(0.0));
    let part = |v: f32| v.clamp(0.0, 1.0);
    let f = &mut p.forms;
    f.bed_chance = part(0.38 + 0.3 * wet + 0.12 * draw.signed("caves.beds"));
    f.canyon_chance = part(0.16 + 0.35 * wild + 0.1 * draw.signed("caves.canyons"));
    f.pillar_chance = part(0.75 + 0.25 * wild);
    f.lake_chance = part(0.3 + 0.3 * wild + 0.25 * wet + 0.1 * hollow);
    f.gour_chance = part(0.3 + 0.35 * wild + 0.15 * wet);
    f.crystal_chance = part(0.16 + 0.55 * wild + 0.1 * draw.signed("caves.crystals"));
    f.sponge_chance = part(0.9 * strange);
    f.rib_chance = part(0.6 * strange);
    f.crystal_glow = part(1.2 * strange);
    p.veils_max = 1 + (draw.unit("caves.veils") < 0.35) as usize;
    p.grottos_max = (draw.unit("caves.grottos") < 0.7) as usize;
    p.groves_max = (3.7 * draw.unit("caves.groves")) as usize;
    p
}

/// A mineral world has the crystals of its mineral, and more often a room
/// for them.
pub fn with_mineral(
    params: &mut CaveParams,
    ground_name: &str,
    own: Option<&crate::chemistry::Chemistry>,
) {
    let f = &mut params.forms;
    f.mineral = forms::mineral_crystal(ground_name);
    f.water = crate::mineral_water::mineral_cave_water(ground_name);
    f.terraces = crate::terraces::terrace_look(ground_name);
    if let Some(own) = own {
        f.mineral = Some(own.crystal());
        f.water = Some(own.cave_water());
        f.terraces = f.terraces.map(|_| own.terrace());
        f.crystal_glow = f.crystal_glow.max(own.glow);
    }
    if f.mineral.is_some() {
        f.crystal_chance = f.crystal_chance.max(0.85);
    }
}

/// Repairs the rules between the values of the caves, in a fixed
/// order. It runs after `seeded`. None yet.
pub fn fix(_params: &mut CaveParams) {}

#[cfg(test)]
mod recipe_tests {
    use super::*;

    #[test]
    fn plain_dials_give_the_base() {
        let base = CaveParams::default();
        assert_eq!(seeded(&base, &Dials::plain(), &Draw::new(1, 0)), base);
        let mut fixed = base.clone();
        fix(&mut fixed);
        assert_eq!(fixed, base);
    }
}

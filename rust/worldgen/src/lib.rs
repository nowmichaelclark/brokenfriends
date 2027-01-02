//! World generation for Broken Friends.
//!
//! This crate does not use Godot. All functions are pure: the same seed
//! always gives the same result. The code uses no `sin`, `cos` or `powf`
//! in generation, so the results are the same on all computers.

pub mod audit;
pub mod brows;
mod cataract;
pub mod cave_light;
pub mod cave_mesh;
pub mod cave_shore;
mod cave_stones;
pub mod cave_water;
pub mod caves;
pub mod channel;
pub mod chemistry;
pub mod cones;
pub mod crags;
pub mod craters;
pub mod detmath;
pub mod drainage;
pub mod dunes;
pub mod erosion_filter;
pub mod fall_shape;
pub mod fall_site;
pub mod fingerprint;
pub mod geology;
pub mod giants;
pub mod ground_relief;
pub mod ground_shade;
pub mod groves;
pub mod heightmap;
pub mod highlands;
pub mod holes;
mod hot_lakes;
pub mod joins;
pub mod karst;
pub mod landform;
pub mod lava;
pub mod looks;
pub mod measure;
pub mod mineral_water;
pub mod noise;
pub mod obstacles;
pub mod plants;
pub mod props;
pub mod recipe;
mod rims;
pub mod river_ends;
pub mod rivers;
pub mod rocks;
pub mod salt_cells;
pub mod scatter;
pub mod sky_bodies;
pub mod slots;
pub mod smoke;
pub mod stones;
pub mod strata;
pub mod sun_map;
pub mod terraces;
pub mod vista;
pub mod water;
pub mod water_far;
pub mod water_mesh;
pub mod waterfall_mesh;
pub mod waterfalls;

pub use heightmap::HeightMap;
pub use highlands::{Ground, HighlandsParams, Zone};
pub use obstacles::{Obstacle, ObstacleParams};

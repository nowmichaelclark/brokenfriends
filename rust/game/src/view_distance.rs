//! The view distance: how far the game draws (S-113, S-118).
//!
//! The smog hides all objects that are far away. Thus, the game does
//! not need to draw them. `BfViewDistance` finds the distance at which
//! the smog is almost solid and gives it to three places:
//!
//! - the far plane of each camera (group `bf_view_cameras`),
//! - the number of mesh rings of Terrain3D (`BfTerrain::set_draw_distance`),
//! - the end of the visibility range of each prop (group `bf_view_ranged`).
//!   A prop can set its own limit with the metadata `bf_view_max_m` and
//!   `bf_view_margin_m`.
//!
//! The dev menu can force a different distance (for the tests).

use crate::atmosphere::ATMOSPHERE_GROUP;
use crate::smoke_edge::SMOKE_GROUP;
use crate::terrain::TERRAIN_GROUP;
use godot::classes::{Camera3D, GeometryInstance3D, INode, Node};
use godot::prelude::*;

/// The group that holds the `BfViewDistance` node.
pub const VIEW_DISTANCE_GROUP: &str = "bf_view_distance";

/// The group of the cameras that get the far plane. Each camera of
/// the game joins it.
pub const VIEW_CAMERA_GROUP: &str = "bf_view_cameras";

/// The group of the props (`GeometryInstance3D`) that get a visibility
/// range. The range ends at the view distance. A prop is not drawn
/// beyond it. Scatter (rocks, shrubs) joins this group.
pub const VIEW_RANGED_GROUP: &str = "bf_view_ranged";

/// The metadata of a ranged prop: the longest range that it keeps, in
/// metres. A pebble needs no range of 700 m. Without this value, the
/// range is the view distance.
pub const VIEW_MAX_META: &str = "bf_view_max_m";

/// The metadata of a ranged prop: metres that the end of the range
/// gets in addition. A MultiMesh chunk is one big node. Godot measures
/// its distance from the middle of its box, not from its origin
/// [checked: <https://github.com/godotengine/godot-docs/pull/11511>,
/// Godot 4.5, 2026-12-22], so the margin must be about half the diagonal
/// of the chunk.
pub const VIEW_MARGIN_META: &str = "bf_view_margin_m";

/// Gives the end of the visibility range of a prop in metres. The range
/// is the view distance, or `max_m` if that is shorter (0 means no
/// limit), plus `margin_m`.
pub fn ranged_end(distance: f32, max_m: f32, margin_m: f32) -> f32 {
    let base = if max_m > 0.0 {
        distance.min(max_m)
    } else {
        distance
    };
    base + margin_m.max(0.0)
}

/// Gives the distance at which the exponential smog has this part of
/// its full strength, in metres. Godot makes the smog of an object at
/// distance `d` as `1 - exp(-d * density)`.
pub fn smog_distance(density: f32, cutoff: f32, min_m: f32, max_m: f32) -> f32 {
    let cutoff = cutoff.clamp(0.5, 0.9999);
    let d = if density > 1.0e-6 {
        -(1.0 - cutoff).ln() / density
    } else {
        max_m
    };
    d.clamp(min_m, max_m.max(min_m))
}

/// Gives the distance that a camera at (x, z) needs to see the far side
/// of the smoke wall: the distance from the camera to the centre of the
/// zone plus the half size of the zone.
pub fn wall_far(x: f32, z: f32, half_size_m: f32) -> f32 {
    (x * x + z * z).sqrt() + half_size_m
}

/// Gives the number of Terrain3D mesh LODs that reach this distance.
/// A LOD is one ring of the clipmap. Each ring has the same number of
/// vertices and twice the size of the ring before it. The ring `n` (from
/// 0) reaches `2 * mesh_size * 2^n * spacing` metres from the camera
/// [unverified: S-118 measures this with the primitive count].
pub fn terrain_lods(distance_m: f32, mesh_size: i32, spacing: f32, max_lods: i32) -> i32 {
    let first_ring = 2.0 * mesh_size.max(2) as f32 * spacing.max(0.1);
    let mut lods = 1;
    while first_ring * (1u32 << (lods - 1)) as f32 <= distance_m && lods < max_lods {
        lods += 1;
    }
    lods
}

/// Gives the far plane to the cameras and the draw range to the
/// terrain. The distance comes from the smog, or from a forced value.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfViewDistance {
    /// If this is on, the view distance follows the smog. If it is off,
    /// the view distance is the longest one (the camera draws all).
    #[export]
    #[init(val = true)]
    follow_smog: bool,

    /// If this is on, the far plane of a camera also reaches the smoke
    /// wall at the border of the zone (S-115). The wall must show from
    /// far away. Terrain and props still end at the view distance.
    /// A forced distance (the tests) ignores this value.
    #[export]
    #[init(val = true)]
    keep_smoke_wall: bool,

    /// The part of the smog (0.5 to 0.9999) at which the game stops to
    /// draw. At 0.99 the smog hides 99% of an object. The object is
    /// then almost the colour of the smog, and nobody sees it go.
    #[export]
    #[init(val = 0.99)]
    smog_cutoff: f32,

    /// The shortest view distance in metres.
    #[export]
    #[init(val = 100.0)]
    min_distance_m: f32,

    /// The props end here, also where the smog is thin and the land shows
    /// from farther away, in metres. Each is small on the screen by then.
    #[export]
    #[init(val = 760.0)]
    prop_distance_m: f32,

    /// The longest view distance in metres. In the clear air of a seeded world
    /// the smog hides 97% of the land there; the terrain needs no more rings
    /// for it than for the 770 m of the usual smog.
    #[export]
    #[init(val = 1200.0)]
    max_distance_m: f32,

    /// The far plane of a camera is the view distance multiplied by
    /// this value. A value above 1 gives a margin for the camera angle.
    #[export]
    #[init(val = 1.05)]
    far_margin: f32,

    /// The time between two reads of the smog, in seconds.
    #[export]
    #[init(val = 0.5)]
    update_interval: f64,

    /// A forced view distance in metres. Zero uses the smog. The dev
    /// menu and the tests set this.
    #[export]
    #[init(val = 0.0)]
    forced_distance_m: f32,

    current_m: f32,
    time_to_update: f64,
    base: Base<Node>,
}

#[godot_api]
impl INode for BfViewDistance {
    fn ready(&mut self) {
        self.base_mut().add_to_group(VIEW_DISTANCE_GROUP);
    }

    fn process(&mut self, delta: f64) {
        self.time_to_update -= delta;
        if self.time_to_update > 0.0 {
            return;
        }
        self.time_to_update = self.update_interval;
        self.apply();
    }
}

#[godot_api]
impl BfViewDistance {
    /// Forces a view distance in metres. Give 0 to use the smog.
    #[func]
    pub fn set_forced_distance(&mut self, metres: f32) {
        self.forced_distance_m = metres.max(0.0);
        self.apply();
    }

    /// Gives the forced view distance in metres, or 0.
    #[func]
    pub fn get_forced_distance(&self) -> f32 {
        self.forced_distance_m
    }

    /// Gives the distance that the smog sets, in metres.
    #[func]
    pub fn smog_distance_m(&self) -> f32 {
        let density = self
            .atmosphere_zone_fog_density()
            .or_else(|| self.atmosphere_value("fog_density"))
            .unwrap_or(0.006)
            .max(0.0);
        smog_distance(
            density,
            self.smog_cutoff,
            self.min_distance_m,
            self.max_distance_m,
        )
    }

    /// Gives the view distance that the game uses now, in metres.
    /// Objects with a visibility range use this as the end of the range.
    #[func]
    pub fn view_distance_m(&self) -> f32 {
        if self.forced_distance_m > 0.0 {
            self.forced_distance_m
        } else if self.follow_smog {
            self.smog_distance_m()
        } else {
            self.max_distance_m
        }
    }

    /// Gives the distance to the cameras and to the terrain. A camera
    /// that was made after the last call gets it at the next call.
    #[func]
    pub fn apply(&mut self) {
        if !self.base().is_inside_tree() {
            return;
        }
        let distance = self.view_distance_m();
        self.current_m = distance;
        let far = (distance * self.far_margin.max(1.0)).max(1.0);
        let tree = self.base().get_tree();
        // The smoke wall: its far side is at most this far from the centre.
        let wall_reach = if self.keep_smoke_wall
            && self.forced_distance_m <= 0.0
            && tree.get_first_node_in_group(SMOKE_GROUP).is_some()
        {
            tree.get_first_node_in_group(TERRAIN_GROUP)
                .and_then(|t| t.get("zone_size_m").try_to::<f32>().ok())
                .map(|size| size * 0.5)
        } else {
            None
        };
        for node in tree.get_nodes_in_group(VIEW_CAMERA_GROUP).iter_shared() {
            if let Ok(mut camera) = node.try_cast::<Camera3D>() {
                let mut camera_far = far;
                if let Some(half) = wall_reach {
                    let p = camera.get_global_position();
                    camera_far = camera_far.max(wall_far(p.x, p.z, half));
                }
                if (camera.get_far() - camera_far).abs() > 0.5 {
                    camera.set_far(camera_far);
                }
            }
        }
        if let Some(mut terrain) = tree.get_first_node_in_group(TERRAIN_GROUP) {
            terrain.call("set_draw_distance", &[distance.to_variant()]);
        }
        let props = distance.min(self.prop_distance_m);
        for node in tree.get_nodes_in_group(VIEW_RANGED_GROUP).iter_shared() {
            if let Ok(mut prop) = node.try_cast::<GeometryInstance3D>() {
                let meta = |name: &str| {
                    if prop.has_meta(name) {
                        prop.get_meta(name).try_to::<f32>().unwrap_or(0.0)
                    } else {
                        0.0
                    }
                };
                let end = ranged_end(props, meta(VIEW_MAX_META), meta(VIEW_MARGIN_META));
                if (prop.get_visibility_range_end() - end).abs() > 0.5 {
                    prop.set_visibility_range_end(end);
                }
            }
        }
    }
}

impl BfViewDistance {
    /// The smog density of the zone (the export times the zone looks).
    fn atmosphere_zone_fog_density(&self) -> Option<f32> {
        if !self.base().is_inside_tree() {
            return None;
        }
        let mut node = self
            .base()
            .get_tree()
            .get_first_node_in_group(ATMOSPHERE_GROUP)?;
        if !node.has_method("zone_fog_density") {
            return None;
        }
        node.call("zone_fog_density", &[]).try_to::<f32>().ok()
    }

    fn atmosphere_value(&self, name: &str) -> Option<f32> {
        if !self.base().is_inside_tree() {
            return None;
        }
        let node = self
            .base()
            .get_tree()
            .get_first_node_in_group(ATMOSPHERE_GROUP)?;
        node.get(name).try_to::<f32>().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smog_distance_of_the_normal_smog() {
        // Density 0.006: the smog is 99% at 767 m.
        let d = smog_distance(0.006, 0.99, 100.0, 3000.0);
        assert!((d - 767.5).abs() < 1.0, "{d}");
    }

    #[test]
    fn thicker_smog_gives_a_shorter_distance() {
        let thin = smog_distance(0.003, 0.99, 100.0, 3000.0);
        let thick = smog_distance(0.012, 0.99, 100.0, 3000.0);
        assert!(thick < thin);
        assert!((thick * 4.0 - thin).abs() < 1.0);
    }

    #[test]
    fn smog_distance_has_limits() {
        assert_eq!(smog_distance(0.0, 0.99, 100.0, 3000.0), 3000.0);
        assert_eq!(smog_distance(0.00001, 0.99, 100.0, 3000.0), 3000.0);
        assert_eq!(smog_distance(5.0, 0.99, 100.0, 3000.0), 100.0);
        // A cutoff of 1 would be infinite: the value is clamped.
        assert!(smog_distance(0.006, 1.0, 100.0, 3000.0) <= 3000.0);
    }

    #[test]
    fn terrain_lods_reach_the_distance() {
        // Mesh size 48 at 1 m: the rings reach 96, 192, 384, 768, 1536 ...
        assert_eq!(terrain_lods(50.0, 48, 1.0, 7), 1);
        assert_eq!(terrain_lods(300.0, 48, 1.0, 7), 3);
        assert_eq!(terrain_lods(500.0, 48, 1.0, 7), 4);
        assert_eq!(terrain_lods(767.5, 48, 1.0, 7), 4);
        assert_eq!(terrain_lods(800.0, 48, 1.0, 7), 5);
        assert_eq!(terrain_lods(3000.0, 48, 1.0, 7), 6);
        assert_eq!(terrain_lods(100000.0, 48, 1.0, 7), 7);
    }

    #[test]
    fn a_ranged_prop_keeps_its_own_limit() {
        // No limit: the view distance.
        assert_eq!(ranged_end(767.0, 0.0, 0.0), 767.0);
        // A limit that is shorter than the view distance.
        assert_eq!(ranged_end(767.0, 50.0, 0.0), 50.0);
        // A limit that is longer: the view distance wins.
        assert_eq!(ranged_end(100.0, 320.0, 0.0), 100.0);
        // The margin of a chunk is added at the end.
        assert_eq!(ranged_end(767.0, 50.0, 23.0), 73.0);
        assert_eq!(ranged_end(767.0, 50.0, -5.0), 50.0);
    }

    #[test]
    fn the_wall_far_plane() {
        assert!((wall_far(0.0, 0.0, 1024.0) - 1024.0).abs() < 0.01);
        assert!((wall_far(300.0, 400.0, 1024.0) - 1524.0).abs() < 0.01);
    }

    #[test]
    fn terrain_lods_follow_the_spacing() {
        assert_eq!(terrain_lods(300.0, 48, 2.0, 7), 2);
    }
}

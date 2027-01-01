//! The GDExtension of Broken Friends.
//!
//! Godot loads this library through `game/bf.gdextension`. Each module
//! registers one node class. The class names start with `Bf`.

use godot::classes::Engine;
use godot::prelude::*;

mod anim;
mod anim_swim;
mod atmosphere;
mod autoplay;
mod ball;
mod bear;
mod bear_course;
mod bear_looks;
mod bear_model;
mod bear_options;
mod bear_puffs;
mod bear_shape;
mod bear_sight;
mod bear_studio;
mod bear_trip;
mod button_hint;
mod camera_probe;
mod cave_camera_check;
mod cave_mesh;
mod cave_water;
mod caves;
mod climb;
mod cost_check;
mod cutscene;
mod cutscene_frame;
mod dev_menu;
mod drop_check;
mod flow;
mod fly_camera;
mod follow_camera;
mod giant_check;
mod giants;
mod ground_tile;
mod hill_camera_check;
mod keep_loaded;
mod knock;
mod knot_pose;
mod limbs;
mod look_tour;
mod lost_limb;
mod motion;
mod mouth_caps;
mod mouth_check;
mod music;
mod music_feed;
mod obstacle_sim;
mod obstacles;
mod orb;
mod overlay;
mod playtest;
mod ragdoll;
mod recorder;
mod replay;
mod rock_check;
mod rocks;
mod rope;
mod rope_best;
mod rope_cord;
mod rope_film;
mod rope_left;
mod rope_lie;
mod rope_look;
mod rope_pose;
mod rope_sign;
mod rope_throw;
mod rope_trigger;
mod rope_view;
mod rope_wall;
mod scatter;
mod sew;
mod sew_pose;
mod smoke_cave_check;
mod smoke_dose;
mod smoke_edge;
mod spring;
mod stamina;
mod swim;
mod swim_check;
mod swim_film;
mod tear;
mod terrain;
mod test_runner;
mod throw_pose;
mod touch_check;
mod tumble;
mod under_water;
mod verlet;
mod view_distance;
mod water;
mod water_mesh;
mod waterfall;
mod waterfall_mesh;
mod wetness;
mod worn_rope;
mod zone_colours;

struct BfExtension;

#[gdextension]
unsafe impl ExtensionLibrary for BfExtension {
    fn on_stage_init(stage: InitStage) {
        if stage == InitStage::Scene
            && !Engine::singleton().is_editor_hint()
            && !keep_loaded::keep_loaded()
        {
            godot_warn!(
                "The library can go while a thread uses it: the game may crash when it quits."
            );
        }
    }
}

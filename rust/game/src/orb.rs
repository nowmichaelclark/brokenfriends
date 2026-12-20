//! `BfOrb`: a glowing orb. When the bear takes it, a Bent Fables scene
//! plays (R33, the first test of a cutscene in the game).
//!
//! The orb waits until the bear has landed in the zone, then shows a
//! short way in front of the bear. When the bear comes near, the orb goes
//! and `BfCutscene` plays its scene. The user argument `--bf-orb-now`
//! puts the orb on the bear, so it is taken at once (for tests).

use crate::bear::BEAR_GROUP;
use crate::cutscene::{BfCutscene, CUTSCENE_GROUP};
use godot::classes::{
    base_material_3d::Feature, INode3D, MeshInstance3D, Node3D, OmniLight3D, Os, SphereMesh,
    StandardMaterial3D,
};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct BfOrb {
    base: Base<Node3D>,
    /// The scene that plays, as a path in `game/`.
    #[export]
    scene: GString,
    /// The radius of the orb in metres.
    #[export]
    radius: f32,
    /// The bear takes the orb nearer than this, in metres.
    #[export]
    take_distance: f32,
    /// The seconds after the start before the orb shows.
    #[export]
    show_after: f32,
    /// How far in front of the bear the orb shows, in metres.
    #[export]
    ahead: f32,
    time: f32,
    /// Seconds that the bear has moved slower than `STILL_SPEED`.
    still: f32,
    last_bear: Option<Vector3>,
    state: State,
    rest: Vector3,
    /// The frames left of the shader warm-up: the orb shows small in
    /// front of the camera, so its material and light compile at the
    /// start and not when it first shows (2026-12-20: an 816 ms freeze
    /// on seed 2 when it showed in a cavern).
    warm_frames: u32,
}

/// The frames of the warm-up.
const WARM_FRAMES: u32 = 3;

/// The bear counts as landed below this speed in metres a second.
const STILL_SPEED: f32 = 1.0;
/// The bear must be landed this long before the orb shows.
const STILL_SECONDS: f32 = 1.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Waiting,
    Shown,
    Taken,
}

#[godot_api]
impl INode3D for BfOrb {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            base,
            scene: "cutscenes/scenes/kurd-man-test.scene.json".into(),
            radius: 0.12,
            take_distance: 0.45,
            show_after: 4.0,
            ahead: 1.5,
            time: 0.0,
            still: 0.0,
            last_bear: None,
            state: State::Waiting,
            rest: Vector3::ZERO,
            warm_frames: WARM_FRAMES,
        }
    }

    fn ready(&mut self) {
        let mut mesh = SphereMesh::new_gd();
        mesh.set_radius(self.radius);
        mesh.set_height(self.radius * 2.0);
        let mut mat = StandardMaterial3D::new_gd();
        mat.set_albedo(Color::from_rgb(1.0, 0.85, 0.4));
        mat.set_feature(Feature::EMISSION, true);
        mat.set_emission(Color::from_rgb(1.0, 0.75, 0.3));
        mat.set_emission_energy_multiplier(3.0);
        mesh.set_material(&mat);
        let mut inst = MeshInstance3D::new_alloc();
        inst.set_mesh(&mesh);
        let mut light = OmniLight3D::new_alloc();
        light.set_color(Color::from_rgb(1.0, 0.8, 0.45));
        light.set_param(godot::classes::light_3d::Param::RANGE, 2.0);
        self.base_mut().add_child(&inst);
        self.base_mut().add_child(&light);
        self.base_mut().set_visible(false);
    }

    fn process(&mut self, delta: f64) {
        if self.warm_frames > 0 && self.state == State::Waiting {
            self.warm_up();
            return;
        }
        self.time += delta as f32;
        let Some(bear) = self.bear() else {
            return;
        };
        let bear_at = bear.get_global_position();
        let dt = (delta as f32).max(1e-4);
        let speed = self
            .last_bear
            .map_or(f32::MAX, |p| p.distance_to(bear_at) / dt);
        self.last_bear = Some(bear_at);
        self.still = if speed < STILL_SPEED {
            self.still + dt
        } else {
            0.0
        };
        match self.state {
            State::Waiting if self.time >= self.show_after && self.still >= STILL_SECONDS => {
                let now = orb_now();
                let fwd = -bear.get_global_basis().col_c();
                self.rest = place(bear_at, fwd, if now { 0.0 } else { self.ahead });
                let rest = self.rest;
                self.base_mut().set_global_position(rest);
                self.base_mut().set_visible(true);
                self.state = State::Shown;
                godot_print!("BfOrb: shown at {:.1?}", self.rest);
                if now {
                    self.take();
                }
            }
            State::Shown => {
                let bob = Vector3::UP * (0.05 * (self.time * 2.5).sin());
                let at = self.rest + bob;
                self.base_mut().set_global_position(at);
                if bear_at.distance_to(self.rest) <= self.take_distance {
                    self.take();
                }
            }
            _ => {}
        }
    }
}

impl BfOrb {
    /// One frame of the warm-up: the orb, at a tenth of its size, just in
    /// front of the camera. The last frame hides it again.
    fn warm_up(&mut self) {
        let camera = self.base().get_viewport().and_then(|v| v.get_camera_3d());
        let Some(camera) = camera else {
            return;
        };
        self.warm_frames -= 1;
        if self.warm_frames == 0 {
            self.base_mut().set_scale(Vector3::ONE);
            self.base_mut().set_visible(false);
            return;
        }
        let t = camera.get_global_transform();
        let at = t.origin - t.basis.col_c() * (camera.get_near() + 0.05);
        self.base_mut().set_global_position(at);
        self.base_mut().set_scale(Vector3::splat(0.1));
        self.base_mut().set_visible(true);
    }

    fn bear(&self) -> Option<Gd<Node3D>> {
        self.base()
            .get_tree()
            .get_first_node_in_group(BEAR_GROUP)?
            .try_cast::<Node3D>()
            .ok()
    }

    fn take(&mut self) {
        self.state = State::Taken;
        self.base_mut().set_visible(false);
        godot_print!("BfOrb: taken");
        let scene = self.scene.clone();
        let cutscene = self
            .base()
            .get_tree()
            .get_first_node_in_group(CUTSCENE_GROUP)
            .and_then(|n| n.try_cast::<BfCutscene>().ok());
        match cutscene {
            Some(mut c) => {
                c.bind_mut().play(scene);
            }
            None => godot_error!("BfOrb: no BfCutscene in the scene"),
        }
    }
}

/// Where the orb shows: `ahead` metres along the flat part of `forward`
/// from the bear, a little above the bear's feet.
fn place(bear: Vector3, forward: Vector3, ahead: f32) -> Vector3 {
    let flat = Vector3::new(forward.x, 0.0, forward.z);
    let dir = if flat.length() > 1e-4 {
        flat.normalized()
    } else {
        Vector3::new(0.0, 0.0, -1.0)
    };
    bear + dir * ahead + Vector3::UP * 0.2
}

fn orb_now() -> bool {
    let flag = GString::from("--bf-orb-now");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .contains(&flag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_orb_shows_ahead_of_the_bear_on_the_flat() {
        let at = place(
            Vector3::new(10.0, 5.0, 0.0),
            Vector3::new(0.0, -0.5, -2.0),
            1.5,
        );
        assert!(
            (at - Vector3::new(10.0, 5.2, -1.5)).length() < 1e-5,
            "{at:?}"
        );
        // A bear that looks straight down still gets an orb.
        let down = place(Vector3::ZERO, Vector3::new(0.0, -1.0, 0.0), 1.0);
        assert!(
            (down - Vector3::new(0.0, 0.2, -1.0)).length() < 1e-5,
            "{down:?}"
        );
    }
}

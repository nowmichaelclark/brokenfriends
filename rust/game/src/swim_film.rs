//! The swim film (S-170, `tools/swim-film.sh`): plays a short script on the
//! bear in the water, through the real controls and the real follow camera,
//! and saves the frames. A session makes clips and pictures with it. It needs
//! a window (or `xvfb-run`).
//!
//! `-- --bf-test=swim-film --bf-film-out=DIR --bf-film-seed=1
//!  --bf-film-place=lake --bf-film-script="float 1;paddle 3;dive 2;under 3;up 2"`
//!
//! - **Place:** `lake`, `thick`, `river`, `steep`, `cave` (the places of the
//!   swim check), or `x,z` (the bear drops into the water there).
//!   `--bf-film-shore=M` starts M metres from the nearest shore.
//! - **Script:** steps `name seconds[@yaw/pitch]` with `;` between them. The
//!   names: `float` (no push), `paddle`, `jog`, `dive` (down), `down` (down
//!   and forward), `under` (forward), `fast` (under with jog), `up`, `rise`
//!   (up and forward), `shore` (forward to the shore), `throw` and `toss` (a
//!   hard and a soft tumble),
//!   `turn` (forward in a curve). The camera is at `yaw` degrees from behind the
//!   bear and `pitch` degrees up; it keeps the last value, and moves there
//!   smoothly.
//! - **Limbs:** `--bf-film-limbs=LeftArm,RightLeg` come off before the start.
//!   They stay in the world.
//! - `--bf-film-every=N` saves each Nth drawn frame (default 1), as JPEG.
//! - `--bf-film-heading=DEG` sets the way of the bear (default: away from the
//!   shore, along the deep water).

use crate::bear::{BfBear, BEAR_GROUP};
use crate::follow_camera::{BfFollowCamera, FOLLOW_CAMERA_GROUP};
use crate::overlay::OVERLAY_GROUP;
use crate::swim_check::find_spots;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::{INode, Node3D, Os};
use godot::prelude::*;

/// The time that the zone gets to show all its parts, in seconds.
const SETTLE_S: f32 = 1.5;

#[derive(Clone, Debug, PartialEq)]
struct Step {
    name: String,
    seconds: f32,
    /// The camera: yaw from behind the bear and pitch, in degrees.
    camera: Option<(f32, f32)>,
}

/// Reads the script. A step that cannot be read is an error with its text.
fn parse_script(text: &str) -> Result<Vec<Step>, String> {
    text.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let bad = || format!("cannot read the step '{s}'");
            let (what, camera) = match s.split_once('@') {
                Some((a, c)) => {
                    let (yaw, pitch) = c.split_once('/').ok_or_else(bad)?;
                    let yaw = yaw.trim().parse().map_err(|_| bad())?;
                    let pitch = pitch.trim().parse().map_err(|_| bad())?;
                    (a, Some((yaw, pitch)))
                }
                None => (s, None),
            };
            let mut words = what.split_whitespace();
            let name = words.next().ok_or_else(bad)?.to_string();
            let seconds = words.next().unwrap_or("1").parse().map_err(|_| bad())?;
            Ok(Step {
                name,
                seconds,
                camera,
            })
        })
        .collect()
}

struct Film {
    out: String,
    seed: i64,
    place: String,
    script: Vec<Step>,
    limbs: Vec<String>,
    every: u32,
    shore_m: Option<f32>,
    heading: Option<f32>,
    // The state.
    requested: bool,
    settle: f32,
    started: bool,
    index: usize,
    time: f32,
    way: Vector2,
    shore: Vector2,
    camera: (f32, f32),
    drawn: u32,
    saved: u32,
}

/// The swim film test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfSwimFilm {
    film: Option<Film>,
    base: Base<Node>,
}

#[godot_api]
impl INode for BfSwimFilm {
    fn ready(&mut self) {
        let args: Vec<String> = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .map(|a| a.to_string())
            .collect();
        if !args.iter().any(|a| a == "--bf-test=swim-film") {
            return;
        }
        let get = |name: &str| {
            let prefix = format!("--bf-film-{name}=");
            args.iter()
                .find_map(|a| a.strip_prefix(&prefix).map(str::to_string))
        };
        let script = match parse_script(&get("script").unwrap_or_else(|| "float 2".into())) {
            Ok(s) => s,
            Err(e) => {
                godot_error!("BfSwimFilm: {e}");
                self.base().get_tree().quit_ex().exit_code(1).done();
                return;
            }
        };
        self.film = Some(Film {
            out: get("out").unwrap_or_else(|| "/tmp/swim-film".into()),
            seed: get("seed").and_then(|s| s.parse().ok()).unwrap_or(1),
            place: get("place").unwrap_or_else(|| "lake".into()),
            script,
            limbs: get("limbs").map_or(Vec::new(), |l| {
                l.split(',').map(|s| s.trim().to_string()).collect()
            }),
            every: get("every")
                .and_then(|s| s.parse().ok())
                .unwrap_or(1)
                .max(1),
            shore_m: get("shore").and_then(|s| s.parse().ok()),
            heading: get("heading").and_then(|s| s.parse().ok()),
            requested: false,
            settle: 0.0,
            started: false,
            index: 0,
            time: 0.0,
            way: Vector2::new(0.0, 1.0),
            shore: Vector2::new(0.0, -1.0),
            camera: (0.0, 18.0),
            drawn: 0,
            saved: 0,
        });
        // After the camera, so that the saved frame is the drawn one.
        self.base_mut().set_process_priority(200);
    }

    fn process(&mut self, delta: f64) {
        let Some(mut film) = self.film.take() else {
            return;
        };
        if self.step(&mut film, delta as f32) {
            self.film = Some(film);
        } else {
            godot_print!("BfSwimFilm: {} frames in {}", film.saved, film.out);
            self.base().get_tree().quit();
        }
    }
}

impl BfSwimFilm {
    fn node(&self, group: &str) -> Option<Gd<Node>> {
        self.base().get_tree().get_first_node_in_group(group)
    }

    /// One frame. Gives false at the end of the film.
    fn step(&mut self, f: &mut Film, delta: f32) -> bool {
        let terrain = self
            .node(TERRAIN_GROUP)
            .and_then(|n| n.try_cast::<BfTerrain>().ok());
        let bear = self
            .node(BEAR_GROUP)
            .and_then(|n| n.try_cast::<BfBear>().ok());
        let camera = self
            .node(FOLLOW_CAMERA_GROUP)
            .and_then(|n| n.try_cast::<BfFollowCamera>().ok());
        let (Some(mut terrain), Some(mut bear), Some(mut camera)) = (terrain, bear, camera) else {
            return true;
        };
        let busy = terrain.call("is_generating", &[]).booleanize()
            || terrain.call("generation_seconds", &[]).to::<f32>() <= 0.0;
        if busy {
            return true;
        }
        if !f.requested {
            f.requested = true;
            if terrain.call("current_seed", &[]).to::<i64>() != f.seed {
                terrain.call("make_zone", &[f.seed.to_variant()]);
                return true;
            }
        }
        if !f.started {
            if f.settle == 0.0 && !place_bear(f, &terrain, &mut bear) {
                godot_error!("BfSwimFilm: no place '{}' on seed {}", f.place, f.seed);
                return false;
            }
            f.settle += delta;
            let first = f.script.first().and_then(|s| s.camera);
            f.camera = first.unwrap_or(f.camera);
            aim(&mut camera, f);
            if let Some(o) = self.node(OVERLAY_GROUP) {
                if let Ok(mut o) = o.try_cast::<godot::classes::CanvasLayer>() {
                    o.set_visible(false);
                }
            }
            bear.bind_mut().set_test_input(Vector2::ZERO, false);
            if f.settle < SETTLE_S {
                return true;
            }
            f.started = true;
            // Not before: a bear that floats beside its limb sews it on.
            for limb in &f.limbs {
                bear.bind_mut().set_limb(GString::from(limb), false);
            }
            let _ = std::fs::create_dir_all(&f.out);
        }

        // Save the frame that was drawn last.
        f.drawn += 1;
        if f.drawn > 1 && f.drawn.is_multiple_of(f.every) {
            let image = self
                .base()
                .get_viewport()
                .and_then(|v| v.get_texture())
                .and_then(|t| t.get_image());
            if let Some(image) = image {
                let path = format!("{}/{:04}.jpg", f.out, f.saved);
                image.save_jpg_ex(&path).quality(0.92).done();
                f.saved += 1;
            }
        }

        let Some(step) = f.script.get(f.index).cloned() else {
            return false;
        };
        if f.time == 0.0 && (step.name == "throw" || step.name == "toss") {
            let hard = step.name == "throw";
            bear.call("tumble_now", &[hard.to_variant()]);
        }
        if step.name == "turn" {
            f.way = f.way.rotated(0.7 * delta);
        }
        let (forward, dive, jog) = match step.name.as_str() {
            "paddle" | "under" | "turn" => (1.0, 0.0, false),
            "jog" | "fast" => (1.0, 0.0, true),
            "dive" => (0.0, -1.0, false),
            "down" => (1.0, -1.0, false),
            "up" => (0.0, 1.0, false),
            "rise" => (1.0, 1.0, false),
            "shore" => {
                f.way = f.shore;
                (1.0, 0.0, false)
            }
            _ => (0.0, 0.0, false),
        };
        {
            let mut b = bear.bind_mut();
            b.set_test_input(f.way * forward, jog);
            b.set_test_dive(dive);
        }
        if let Some(to) = step.camera {
            let k = 1.0 - (-2.5 * delta).exp();
            f.camera.0 += (to.0 - f.camera.0) * k;
            f.camera.1 += (to.1 - f.camera.1) * k;
        }
        aim(&mut camera, f);
        f.time += delta;
        if f.time >= step.seconds {
            f.time = 0.0;
            f.index += 1;
        }
        true
    }
}

/// Turns the follow camera: `f.camera` is relative to the way of the bear.
fn aim(camera: &mut Gd<BfFollowCamera>, f: &Film) {
    let behind = (-f.way.x).atan2(-f.way.y);
    camera
        .bind_mut()
        .set_look(behind + f.camera.0.to_radians(), f.camera.1.to_radians());
}

/// Drops the bear at the place of the film. Gives false if there is none.
fn place_bear(f: &mut Film, terrain: &Gd<BfTerrain>, bear: &mut Gd<BfBear>) -> bool {
    let t = terrain.bind();
    let xz = f
        .place
        .split_once(',')
        .and_then(|(x, z)| Some((x.trim().parse::<f32>().ok()?, z.trim().parse::<f32>().ok()?)));
    let (mut at, level) = if let Some((x, z)) = xz {
        let level = t.water_level_at(x, z);
        let y = if level.is_finite() {
            level
        } else {
            t.height_at(x, z)
        };
        (Vector2::new(x, z), y)
    } else {
        let Some(s) = find_spots(&t).into_iter().find(|s| s.name() == f.place) else {
            return false;
        };
        f.shore = Vector2::new(s.shore[0], s.shore[1]);
        let mut at = Vector2::new(s.x, s.z);
        if let Some(m) = f.shore_m {
            at += f.shore * (s.shore_m - m).max(0.0);
        }
        (at, s.level)
    };
    f.way = match f.heading {
        Some(deg) => Vector2::new(deg.to_radians().sin(), deg.to_radians().cos()),
        None => -f.shore,
    };
    if !at.is_finite() {
        at = Vector2::ZERO;
    }
    drop(t);
    godot_print!(
        "BfSwimFilm: seed {} at ({:.1}, {level:.1}, {:.1})",
        f.seed,
        at.x,
        at.y
    );
    let place = Vector3::new(at.x, level + 0.05, at.y);
    bear.bind_mut().restore_limbs();
    bear.bind_mut().go_to_facing(place, f.way);
    bear.clone()
        .upcast::<Node3D>()
        .reset_physics_interpolation();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_has_steps_with_a_time_and_a_camera() {
        let s = parse_script("float 1.5; dive 2@90/10 ;up").unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!((s[0].name.as_str(), s[0].seconds), ("float", 1.5));
        assert_eq!(s[1].camera, Some((90.0, 10.0)));
        assert_eq!(s[2].seconds, 1.0);
        assert!(parse_script("dive x").is_err());
        assert!(parse_script("dive 1@9").is_err());
    }
}

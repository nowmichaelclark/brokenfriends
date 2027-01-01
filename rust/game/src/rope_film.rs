//! The rope film (`plan/rope.md`, `tools/rope-film.sh`): plays a short script
//! on the bear and its rope, through the real controls and the real follow
//! camera. It checks that each thing happens, and it saves the frames for a
//! clip. With no `--bf-rope-out`, it runs headless as a check: the exit code
//! is 1 if an event of the script does not come.
//!
//! `-- --bf-test=rope --bf-rope-seed=7 --bf-rope-place=cliff
//!  --bf-rope-script="plant 0.5!rope_plant;walk 3!rope_catch;down 4;up 9!rope_top"`
//!
//! - **Place:** `cliff` (3 m before the edge of a high drop, near the start),
//!   `room` (a cave room with a roof that the rope reaches), or `x,y,z`.
//!   `--bf-rope-nth=N` takes the Nth best place, `--bf-rope-heading=DEG` sets
//!   the way of the bear, and `--bf-rope-back=M` puts it M metres back.
//! - **Script:** steps `names seconds[!event][@yaw/pitch]` with `;` between
//!   them. `names` is one or more pushes with `+` between them. A step with an
//!   event ends when the event comes, and the script fails if it does not.
//!   The event `~rise` comes when the bear swings ahead and up.
//!   The pushes: `stand`, `walk`, `jog`, `back` (the stick back), `left`,
//!   `right`, `swing` (the stick goes with the swing), `leap` (jump, a short
//!   press), `off` (let go, a short press), `plant` (the rope button, a short
//!   press), `aim` (hold the rope button; the next step lets it go), `up`,
//!   `down`, `lt` and `rt` (the triggers, held), `lb` (the button for the paws, held),
//!   `to_rope` (walks to the rope that the bear left), `throw` and `toss` (a hard and a soft tumble), `flip` (turns the
//!   way of the bear around), `again` (puts the bear back at the start, so
//!   that one run can try many moves), `turn45` (turns the way by degrees),
//!   `yank_seconds:0.2` (sets a value of `BfRope`), `throw:2` (sets a switch of
//!   `bear_options.rs`).
//! - The camera is at `yaw` degrees from behind the bear and `pitch` degrees
//!   up. It keeps the last value, and moves there smoothly.
//! - `--bf-rope-free=M` looks from a camera of the film, M metres away, and
//!   not through the camera of the game. It shows the whole swing.
//! - `--bf-rope-limbs=LeftArm,RightLeg` come off before the start.
//! - `--bf-rope-trace` prints the state of the bear 20 times a second.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::follow_camera::{BfFollowCamera, FOLLOW_CAMERA_GROUP};
use crate::overlay::OVERLAY_GROUP;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::{Camera3D, INode, Node3D, Os, PhysicsRayQueryParameters3D};
use godot::prelude::*;

/// The time that the zone gets to make its walls near the bear, in seconds.
const SETTLE_S: f32 = 2.0;
/// A short press of a button, in seconds.
const TAP_S: f32 = 0.1;

#[derive(Clone, Debug, PartialEq)]
struct Step {
    names: Vec<String>,
    seconds: f32,
    /// The step ends at this event, and it must come.
    event: Option<String>,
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
            let (what, event) = match what.split_once('!') {
                Some((a, e)) => (a, Some(e.trim().to_string())),
                None => (what, None),
            };
            let mut words = what.split_whitespace();
            let names = words.next().ok_or_else(bad)?;
            let seconds = words.next().unwrap_or("1").parse().map_err(|_| bad())?;
            Ok(Step {
                names: names.split('+').map(str::to_string).collect(),
                seconds,
                event,
                camera,
            })
        })
        .collect()
}

struct Film {
    out: Option<String>,
    seed: i64,
    place: String,
    nth: usize,
    back: f32,
    heading: Option<f32>,
    script: Vec<Step>,
    limbs: Vec<String>,
    every: u32,
    trace: bool,
    // The state.
    requested: bool,
    settle: f32,
    started: bool,
    index: usize,
    time: f32,
    total: f32,
    way: Vector2,
    camera: (f32, f32),
    /// The free camera, its distance, and the place that it looks at.
    free: Option<f32>,
    eye: Option<Gd<Camera3D>>,
    looks_at: Vector3,
    drawn: u32,
    saved: u32,
    last_trace: f32,
    fastest: f32,
    failed: u32,
}

/// The rope film test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfRopeFilm {
    film: Option<Film>,
    base: Base<Node>,
}

#[godot_api]
impl INode for BfRopeFilm {
    fn ready(&mut self) {
        let args: Vec<String> = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .map(|a| a.to_string())
            .collect();
        if !args.iter().any(|a| a == "--bf-test=rope") {
            return;
        }
        let get = |name: &str| {
            let prefix = format!("--bf-rope-{name}=");
            args.iter()
                .find_map(|a| a.strip_prefix(&prefix).map(str::to_string))
        };
        let number = |name: &str| get(name).and_then(|s| s.parse::<f32>().ok());
        let script = match parse_script(&get("script").unwrap_or_else(|| "stand 1".into())) {
            Ok(s) => s,
            Err(e) => {
                godot_error!("BfRopeFilm: {e}");
                self.base().get_tree().quit_ex().exit_code(1).done();
                return;
            }
        };
        self.film = Some(Film {
            out: get("out"),
            seed: get("seed").and_then(|s| s.parse().ok()).unwrap_or(7),
            place: get("place").unwrap_or_else(|| "cliff".into()),
            nth: number("nth").unwrap_or(0.0) as usize,
            back: number("back").unwrap_or(0.0),
            heading: number("heading"),
            script,
            limbs: get("limbs").map_or(Vec::new(), |l| {
                l.split(',').map(|s| s.trim().to_string()).collect()
            }),
            every: number("every").map_or(1, |n| n as u32).max(1),
            trace: args.iter().any(|a| a == "--bf-rope-trace"),
            requested: false,
            settle: 0.0,
            started: false,
            index: 0,
            time: 0.0,
            total: 0.0,
            way: Vector2::new(0.0, 1.0),
            camera: (0.0, 18.0),
            free: number("free"),
            eye: None,
            looks_at: Vector3::ZERO,
            drawn: 0,
            saved: 0,
            last_trace: -1.0,
            fastest: 0.0,
            failed: 0,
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
            return;
        }
        godot_print!(
            "BfRopeFilm: seed {} {}: {:.1} s, fastest {:.1} m/s, {} frames, {} missing event(s)",
            film.seed,
            film.place,
            film.total,
            film.fastest,
            film.saved,
            film.failed
        );
        let code = i32::from(film.failed > 0);
        self.base().get_tree().quit_ex().exit_code(code).done();
    }
}

impl BfRopeFilm {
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
                godot_error!("BfRopeFilm: no place '{}' on seed {}", f.place, f.seed);
                f.failed += 1;
                return false;
            }
            f.settle += delta;
            let first = f.script.first().and_then(|s| s.camera);
            f.camera = first.unwrap_or(f.camera);
            aim(&mut camera, f);
            f.looks_at = bear.get_global_position();
            if let Some(o) = self.node(OVERLAY_GROUP) {
                if let Ok(mut o) = o.try_cast::<godot::classes::CanvasLayer>() {
                    o.set_visible(false);
                }
            }
            let mut b = bear.bind_mut();
            b.set_test_input(Vector2::ZERO, false);
            if f.settle < SETTLE_S {
                return true;
            }
            f.started = true;
            for limb in &f.limbs {
                b.set_limb(GString::from(limb), false);
            }
            b.set_event_tap(true);
            if let Some(out) = &f.out {
                let _ = std::fs::create_dir_all(out);
            }
        }
        self.save_frame(f);

        let v = bear.get_velocity();
        f.fastest = f.fastest.max(v.length());
        let events = bear.bind_mut().take_tap_events();
        if f.trace {
            for e in &events {
                let y = bear.get_global_position().y;
                godot_print!("  {:.2} s event {e} y {y:.2} v {:.1}", f.total, v.length());
            }
            if f.total - f.last_trace >= 0.05 {
                f.last_trace = f.total;
                let at = bear.get_global_position();
                godot_print!(
                    "  {:.2} s at ({:.2}, {:.2}, {:.2}) v ({:.2}, {:.2}, {:.2}) camera {:.2} m {}",
                    f.total,
                    at.x,
                    at.y,
                    at.z,
                    v.x,
                    v.y,
                    v.z,
                    camera
                        .get_global_position()
                        .distance_to(at + Vector3::UP * 0.2),
                    bear.bind().debug_text()
                );
            }
        }

        let Some(step) = f.script.get(f.index).cloned() else {
            return false;
        };
        // `~rise`: the bear goes ahead and up, the best moment to let go.
        let rises = v.y > (0.35 * v.length()).max(2.0) && f.way.dot(Vector2::new(v.x, v.z)) > 1.0;
        let came = step.event.as_ref().is_some_and(|want| {
            let sees = events.iter().any(|e| e.starts_with(want.as_str()));
            f.time > 0.0 && (sees || (want == "~rise" && rises))
        });
        if came || f.time >= step.seconds {
            if let (false, Some(want)) = (came, &step.event) {
                godot_print!(
                    "BfRopeFilm: step {} ({}) had no event {want}",
                    f.index + 1,
                    step.names.join("+")
                );
                f.failed += 1;
            }
            f.time = 0.0;
            f.index += 1;
            return true;
        }
        if f.time == 0.0 {
            for (name, value) in step.names.iter().filter_map(|n| n.split_once(':')) {
                if let Ok(value) = value.parse::<i32>() {
                    if bear.bind_mut().set_option(GString::from(name), value) {
                        continue;
                    }
                }
                let rope = self.node(crate::rope_look::ROPE_GROUP);
                if let (Some(mut rope), Ok(value)) = (rope, value.parse::<f32>()) {
                    let value = match name {
                        "real_throw" => (value > 0.0).to_variant(),
                        _ => value.to_variant(),
                    };
                    rope.set(name, &value);
                }
            }
        }
        if f.time == 0.0 && step.names.iter().any(|n| n == "again") {
            godot_print!("  {:.2} s event again", f.total);
            let limbs = f.limbs.clone();
            place_bear(f, &terrain, &mut bear);
            for limb in &limbs {
                bear.bind_mut().set_limb(GString::from(limb), false);
            }
            f.looks_at = bear.get_global_position();
        }
        push(f, &step, &mut bear, v);
        if let Some(to) = step.camera {
            let k = 1.0 - (-3.0 * delta).exp();
            f.camera.0 += (to.0 - f.camera.0) * k;
            f.camera.1 += (to.1 - f.camera.1) * k;
        }
        aim(&mut camera, f);
        self.move_eye(f, &mut bear, delta);
        f.time += delta;
        f.total += delta;
        true
    }

    /// Moves the free camera: it keeps its side, and rock pushes it nearer.
    fn move_eye(&mut self, f: &mut Film, bear: &mut Gd<BfBear>, delta: f32) {
        let Some(far) = f.free else {
            return;
        };
        let mut eye = f.eye.take().unwrap_or_else(|| {
            let mut eye = Camera3D::new_alloc();
            eye.set_fov(60.0);
            eye.set_near(0.03);
            self.base_mut().add_child(&eye);
            eye
        });
        let at = bear.get_global_transform_interpolated().origin + Vector3::UP * 0.25;
        // The camera is a little late, so that the speed shows.
        let ahead = f.looks_at + bear.get_velocity() * (0.96 * delta);
        f.looks_at = ahead + (at - ahead) * (1.0 - (-6.0 * delta).exp());
        let yaw = (-f.way.x).atan2(-f.way.y) + f.camera.0.to_radians();
        let pitch = f.camera.1.to_radians();
        let dir = Vector3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            yaw.cos() * pitch.cos(),
        );
        let mut far = far;
        let to = f.looks_at + dir * (far + 0.3);
        if let Some(mut query) = PhysicsRayQueryParameters3D::create(f.looks_at, to) {
            query.set_exclude(&Array::from(&[bear.get_rid()]));
            let hit = bear
                .get_world_3d()
                .and_then(|w| w.get_direct_space_state())
                .map(|mut space| space.intersect_ray(&query))
                .and_then(|hit| hit.get("position"));
            if let Some(hit) = hit.and_then(|p| p.try_to::<Vector3>().ok()) {
                far = (hit.distance_to(f.looks_at) - 0.3).max(0.8);
            }
        }
        eye.look_at_from_position(f.looks_at + dir * far, f.looks_at);
        eye.make_current();
        f.eye = Some(eye);
    }

    /// Saves the frame that was drawn last.
    fn save_frame(&self, f: &mut Film) {
        f.drawn += 1;
        let Some(out) = &f.out else {
            return;
        };
        if f.drawn < 2 || !f.drawn.is_multiple_of(f.every) {
            return;
        }
        let image = self
            .base()
            .get_viewport()
            .and_then(|v| v.get_texture())
            .and_then(|t| t.get_image());
        if let Some(image) = image {
            let path = format!("{out}/{:04}.jpg", f.saved);
            image.save_jpg_ex(&path).quality(0.92).done();
            f.saved += 1;
        }
    }
}

/// Pushes the buttons of a step.
fn push(f: &mut Film, step: &Step, bear: &mut Gd<BfBear>, v: Vector3) {
    let (mut wish, mut jog) = (Vector2::ZERO, false);
    let (mut dive, mut rope, mut climb) = (0.0, false, 0.0);
    let (mut aims, mut throws, mut paws) = (false, false, false);
    let tap = f.time < TAP_S;
    let side = Vector2::new(-f.way.y, f.way.x);
    for name in &step.names {
        match name.as_str() {
            "walk" => wish += f.way,
            // To the rope that the bear left.
            "to_rope" => {
                let way = bear.bind().way_to_rope();
                wish += way
                    .filter(|w| w.length() > 0.25)
                    .map_or(Vector2::ZERO, |w| w.normalized());
            }
            "jog" => {
                wish += f.way;
                jog = true;
            }
            "back" => wish -= f.way,
            "left" => wish -= side,
            "right" => wish += side,
            "swing" => {
                let along = f.way.dot(Vector2::new(v.x, v.z));
                wish += f.way * if along < -0.05 { -1.0 } else { 1.0 };
            }
            "leap" if tap => dive = 1.0,
            "off" if tap => dive = -1.0,
            "plant" => rope = tap,
            "aim" => rope = true,
            // The triggers, held: aim, and throw.
            "lt" => aims = true,
            "rt" => throws = true,
            "lb" => paws = true,
            "up" => climb = 1.0,
            "down" => climb = -1.0,
            "flip" if f.time == 0.0 => f.way = -f.way,
            "throw" | "toss" if f.time == 0.0 => {
                bear.bind_mut().tumble_now(name == "throw");
            }
            // `turn45`: the way of the bear, from the way of the place.
            name if f.time == 0.0 => {
                if let Some(turn) = name
                    .strip_prefix("turn")
                    .and_then(|n| n.parse::<f32>().ok())
                {
                    f.way = f.way.rotated(-turn.to_radians());
                }
            }
            _ => {}
        }
    }
    let mut b = bear.bind_mut();
    b.set_test_input(wish.limit_length(Some(1.0)), jog);
    b.set_test_dive(dive);
    b.set_test_rope(rope, climb);
    b.set_test_triggers(aims, throws);
    b.set_test_paws(paws);
}

/// Turns the follow camera: `f.camera` is relative to the way of the bear.
fn aim(camera: &mut Gd<BfFollowCamera>, f: &Film) {
    let behind = (-f.way.x).atan2(-f.way.y);
    camera
        .bind_mut()
        .set_look(behind + f.camera.0.to_radians(), f.camera.1.to_radians());
}

/// A place for the film: the feet of the bear and its way.
struct Spot {
    at: Vector3,
    way: Vector2,
    score: f32,
}

/// Places on flat ground, 3 m before a drop of 7 m or more that is steep
/// from its edge.
fn cliffs(t: &BfTerrain) -> Vec<Spot> {
    let start = t.start_point();
    let mut out = Vec::new();
    for i in -100..=100 {
        for k in -100..=100 {
            let (x, z) = (start.x + i as f32 * 4.0, start.y + k as f32 * 4.0);
            let h = t.height_at(x, z);
            if !h.is_finite() || t.water_level_at(x, z) > h {
                continue;
            }
            for a in 0..8 {
                let a = a as f32 * std::f32::consts::TAU / 8.0;
                let way = Vector2::new(a.sin(), a.cos());
                let at = |d: f32| t.height_at(x + way.x * d, z + way.y * d);
                let flat = [-2.0, -1.0, 1.0, 2.0, 3.0]
                    .iter()
                    .all(|d| (at(*d) - h).abs() < 0.35 * d.abs());
                let foot = at(8.0);
                if !flat || h - at(5.5) < 5.0 || h - foot < 7.0 {
                    continue;
                }
                let water = t.water_level_at(x + way.x * 8.0, z + way.y * 8.0);
                if water > foot {
                    continue;
                }
                let far = Vector2::new(x, z).distance_to(start);
                out.push(Spot {
                    at: Vector3::new(x, h, z),
                    way,
                    score: (h - at(5.5)) - far * 0.01,
                });
            }
        }
    }
    out
}

/// The middle of cave rooms with a roof 5 to 13 m up and room to swing. The
/// first ones have a roof near `high`.
fn rooms(t: &BfTerrain, high: f32) -> Vec<Spot> {
    let Some(world) = t.cave_world() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for sys in &world.caves.systems {
        for ci in sys.chambers() {
            let c = &sys.nodes[ci];
            let (x, z) = (c.pos[0], c.pos[2]);
            let from = [x, c.floor_y + 2.0, z];
            let Some(floor) = world.caves.floor_below(&world.ground, from, 40.0) else {
                continue;
            };
            let eye = Vector3::new(x, floor + 1.0, z);
            if !t.in_cave(eye.x, eye.y, eye.z) || t.water_level_at(x, z) > floor {
                continue;
            }
            let roof = t.cave_ray(eye, Vector3::UP, 40.0) + 1.0;
            if !(5.0..13.0).contains(&roof) {
                continue;
            }
            let (mut way, mut best) = (Vector2::new(0.0, 1.0), 0.0);
            for a in 0..16 {
                let a = a as f32 * std::f32::consts::TAU / 16.0;
                let d = Vector3::new(a.sin(), 0.0, a.cos());
                let room = t.cave_ray(eye, d, 20.0).min(t.cave_ray(eye, -d, 20.0));
                if room > best {
                    (way, best) = (Vector2::new(d.x, d.z), room);
                }
            }
            out.push(Spot {
                at: Vector3::new(x, floor, z),
                way,
                score: best.min(10.0) - (roof - high).abs(),
            });
        }
    }
    out
}

/// Puts the bear at the place of the film. Gives false if there is none.
fn place_bear(f: &mut Film, terrain: &Gd<BfTerrain>, bear: &mut Gd<BfBear>) -> bool {
    let t = terrain.bind();
    let numbers: Vec<f32> = f
        .place
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    let mut spots = match f.place.as_str() {
        "cliff" => cliffs(&t),
        "room" => rooms(&t, 8.0),
        // A swing from a high roof leaves time for the next throw.
        "hall" => rooms(&t, 11.0),
        _ if numbers.len() == 3 => vec![Spot {
            at: Vector3::new(numbers[0], numbers[1], numbers[2]),
            way: Vector2::new(0.0, 1.0),
            score: 0.0,
        }],
        _ => Vec::new(),
    };
    spots.sort_by(|a, b| b.score.total_cmp(&a.score));
    // Not the same cliff again for the next number.
    let mut chosen: Vec<Spot> = Vec::new();
    for s in spots {
        if chosen.iter().all(|c| c.at.distance_to(s.at) > 12.0) {
            chosen.push(s);
        }
        if chosen.len() > f.nth {
            break;
        }
    }
    let Some(s) = chosen.into_iter().nth(f.nth) else {
        return false;
    };
    f.way = match f.heading {
        Some(deg) => Vector2::new(deg.to_radians().sin(), deg.to_radians().cos()),
        None => s.way,
    };
    let mut at = s.at - Vector3::new(f.way.x, 0.0, f.way.y) * f.back;
    let floor = t.floor_at(at.x, at.y + 1.0, at.z);
    if floor.is_finite() && (floor - at.y).abs() < 2.0 {
        at.y = floor;
    }
    at.y += 0.05;
    drop(t);
    godot_print!(
        "BfRopeFilm: seed {} at ({:.1}, {:.1}, {:.1}), way {:.0} degrees",
        f.seed,
        at.x,
        at.y,
        at.z,
        f.way.x.atan2(f.way.y).to_degrees()
    );
    bear.bind_mut().restore_limbs();
    bear.bind_mut().go_to_facing(at, f.way);
    bear.clone()
        .upcast::<Node3D>()
        .reset_physics_interpolation();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_has_pushes_a_time_an_event_and_a_camera() {
        let s = parse_script("plant 0.5!rope_plant; walk+up 3@90/10 ;stand").unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].event.as_deref(), Some("rope_plant"));
        assert_eq!(s[1].names, ["walk", "up"]);
        assert_eq!((s[1].seconds, s[1].camera), (3.0, Some((90.0, 10.0))));
        assert_eq!(s[2].seconds, 1.0);
        assert!(parse_script("walk x").is_err());
        assert!(parse_script("walk 1@9").is_err());
    }
}

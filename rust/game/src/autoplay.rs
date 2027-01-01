//! The autoplay bot (S-133, `plan/diagnostics.md`, "Autoplay").
//!
//! The bot plays the bear through virtual gamepad input: it sends
//! joypad events to Godot's `Input`, as a real gamepad does. The bear
//! reads them in `BfBear::read_input`, so the bot tests the real
//! controls. Only the teleport at the start of a task and the limb
//! changes use the dev tools. The tasks, the search and the report are
//! in `crate::playtest::autoplay`, with unit tests.
//!
//! - **Tour:** fixed tasks for each seed (a far walk, a climb, a ledge
//!   jump, one obstacle of each type, the smoke edge, each limb set).
//! - **Wander:** seeded random input at random places.
//!
//! The dev menu starts the tour ("Tests" page). The command line
//! `-- --bf-autoplay=tour` (or `wander`) starts it when the first zone
//! shows and quits at the end, with the exit code 1 if the bear fell
//! through the ground or a zone did not load.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::camera_probe::CameraProbe;
use crate::caves::{BfCaves, CAVES_GROUP};
use crate::dev_menu::{BfDevMenu, DEV_MENU_GROUP};
use crate::follow_camera::FOLLOW_CAMERA_GROUP;
use crate::obstacles::OBSTACLES_GROUP;
use crate::playtest::autoplay::{
    build, smoke_angles, stick_for, tour_tasks, wander_tasks, AutoReport, BearState, Ctx, Mode,
    ObstacleInfo, Pad, Request, SeedResult, TaskKind, TaskRun, View, TOUR_SEEDS,
};
use crate::playtest::camera::{CameraFound, CameraParams};
use crate::playtest::detect::{
    ground_does_not_hold, held_by_current, Detectors, Found, FrameInput,
};
use crate::playtest::menu::LIMB_NAMES;
use crate::playtest::menu_bot::{moves_the_world, MenuBot};
use crate::playtest::physics_check::{BearSample, BodySample, PhysicsChecks, PhysicsParams};
use crate::recorder::RECORDER_GROUP;
use crate::smoke_edge::SMOKE_GROUP;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::node::ProcessMode;
use godot::classes::{
    Camera3D, CanvasLayer, DisplayServer, INode, Input, InputEvent, InputEventJoypadButton,
    InputEventJoypadMotion, InputEventKey, Label, Os, RigidBody3D, SceneTree, Time,
};
use godot::global::{JoyAxis, JoyButton, Key};
use godot::prelude::*;

/// The group that holds the autoplay bot.
pub const AUTOPLAY_GROUP: &str = "bf_autoplay";

/// The longest wait for the caves, in seconds of real time (S-250).
const CAVE_WAIT_LIMIT_SECONDS: f32 = 30.0;

/// What the bot does now.
enum Phase {
    /// Wait until the zone of the seed shows. `waited` is game time.
    /// `started` is real time: with `--fixed-fps`, a headless run makes
    /// game time much faster than the zone generation.
    Zone {
        requested: bool,
        waited: f32,
        started: std::time::Instant,
    },
    /// The zone shows. Wait, so the collision and the load hitches pass.
    Settle { left: f32 },
    /// Run the tasks of the seed.
    Tasks,
}

/// A run of the bot.
struct Active {
    mode: Mode,
    seeds: Vec<i64>,
    seed_index: usize,
    minutes: f32,
    phase: Phase,
    tasks: Vec<TaskKind>,
    task_index: usize,
    run: Option<TaskRun>,
    seed: SeedResult,
    results: Vec<SeedResult>,
    detectors: Detectors,
    /// NaN, speed spikes, bodies below the floor, no progress.
    physics: PhysicsChecks,
    /// The time to the next check of the rigid bodies, in seconds.
    body_check_left: f32,
    /// The camera probes (S-213).
    camera: CameraProbe,
    /// The game time of this seed, in seconds.
    seed_t: f64,
    /// The times of the last ends of a swim (a leap out of the water is none).
    swims_at: Vec<f64>,
    /// The time after a teleport, in which a bear below the ground
    /// does not fail the build.
    grace_left: f32,
    /// The pad that Godot has now (to send only changes).
    sent: Pad,
    sent_stick: [f32; 2],
    start_usec: u64,
    saved_seed: i64,
    quit_at_end: bool,
    out_path: Option<String>,
    /// The real time when the bot paused the world for the caves (S-250).
    cave_wait: Option<std::time::Instant>,
    /// The waits for the caves, and the waits that hit the time limit.
    cave_waits: u32,
    cave_wait_timeouts: u32,
    /// The caves hit the time limit; do not wait until they are done.
    cave_gave_up: bool,
    /// The process mode of the bot and of the caves before the run.
    saved_modes: Vec<(Gd<Node>, ProcessMode)>,
}

/// The autoplay bot. It plays the bear through the gamepad.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfAutoplay {
    /// The time to wait after a zone shows, before the first task, in seconds.
    #[export]
    #[init(val = 2.0)]
    settle_seconds: f32,

    /// After a teleport or a restart, a bear below the ground does not
    /// fail the run for this time, in seconds. Terrain3D makes the
    /// collision only near the camera, so it can be late there.
    #[export]
    #[init(val = 2.0)]
    teleport_grace_seconds: f32,

    /// The longest wait for a zone, in seconds of real time.
    #[export]
    #[init(val = 120.0)]
    zone_timeout_seconds: f32,

    /// The camera is "below the ground" this far below the terrain or
    /// the cave floor, in metres (S-213).
    #[export]
    #[init(val = 0.02)]
    camera_tolerance_m: f32,

    /// The line from the camera to the bear must be blocked this long
    /// before it counts, in seconds (S-213).
    #[export]
    #[init(val = 0.5)]
    camera_blocked_seconds: f64,

    /// The stick must be held this long, with the bear in a small
    /// circle, for a "no progress" spot, in seconds.
    #[export]
    #[init(val = 10.0)]
    no_progress_seconds: f64,

    /// The radius of the circle of "no progress", in metres.
    #[export]
    #[init(val = 1.0)]
    no_progress_radius_m: f32,

    /// The bear must move a path this long in the circle for a "no
    /// progress" spot, in metres. A slow wander is not "no progress".
    #[export]
    #[init(val = 5.0)]
    no_progress_path_m: f32,

    /// A "stuck" while the bear swims in a current of this speed or
    /// more is not counted: the bear paddles against the current and
    /// holds its place, as `swim.rs` intends (seed 4, S-254 follow-up).
    #[export]
    #[init(val = 0.1)]
    stuck_current_min_mps: f32,

    /// The bear is "too fast" above this speed, in m/s. A fall from
    /// 50 m gives about 31 m/s.
    #[export]
    #[init(val = 50.0)]
    bear_max_speed: f32,

    /// A rigid body (a ragdoll part or a lost limb) is "too fast"
    /// above this speed, in m/s.
    #[export]
    #[init(val = 60.0)]
    body_max_speed: f32,

    /// A rigid body is "below the floor" this far below the terrain or
    /// the cave floor, in metres.
    #[export]
    #[init(val = 0.5)]
    body_floor_tolerance_m: f32,

    /// The time between two checks of the rigid bodies, in seconds.
    #[export]
    #[init(val = 0.25)]
    body_check_seconds: f32,

    /// The minutes of a wander run on each seed (the command line
    /// `--bf-autoplay-minutes=` changes it).
    #[export]
    #[init(val = 3.0)]
    wander_minutes: f32,

    /// The most camera clips through the ground or a shape in a whole
    /// run. More fails the run. The command line `--bf-camera-limit=N`
    /// sets it. Without it, the clips are only counted.
    camera_limit: Option<u32>,
    /// Only the tasks with a name that starts so. Empty: all tasks.
    only_tasks: Vec<String>,
    /// `--bf-autoplay-trace=FILE`: one line for each step (S-257).
    trace: Option<std::io::BufWriter<std::fs::File>>,
    /// `--bf-autoplay-menu`: random use of the dev menu during the run.
    use_menu: bool,
    menu_bot: Option<MenuBot>,
    /// The bear is in a cave (S-171).
    in_cave: bool,
    /// The bear is in the curtain of a fall (S-204), and the time since
    /// then in seconds. A bear at its foot goes in and out all the time.
    in_fall: bool,
    #[init(val = 1000.0)]
    since_fall: f32,
    active: Option<Active>,
    /// A run from the command line. It starts when the first zone shows.
    pending: Option<(Mode, Vec<i64>, f32, Option<String>)>,
    /// The nodes that run while the world is on hold before the run, with
    /// their process modes before that.
    held_modes: Vec<(Gd<Node>, ProcessMode)>,
    label: Option<Gd<Label>>,
    base: Base<Node>,
}

/// All the arguments of the process, with those that Godot uses itself.
///
/// `Os::get_cmdline_args` leaves out each argument that the engine
/// reads, so `--fixed-fps` is never in it (Godot 4.7.1). The rocks and
/// the scatter looked for it there and never found it (S-257).
pub fn command_line(os: &Gd<Os>) -> Vec<String> {
    std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .chain(
            os.get_cmdline_args()
                .as_slice()
                .iter()
                .map(|a| a.to_string()),
        )
        .collect()
}

/// The game runs with `--fixed-fps` (the bot, the checks). Then the work
/// of the threads must not change what a frame has.
pub fn fixed_fps() -> bool {
    command_line(&Os::singleton())
        .iter()
        .any(|a| a.starts_with("--fixed-fps"))
}

/// Lets a node run while the tree is paused. Keeps its old mode one time.
fn keep_awake(mut node: Gd<Node>, saved: &mut Vec<(Gd<Node>, ProcessMode)>) {
    if saved.iter().any(|(n, _)| *n == node) {
        return;
    }
    saved.push((node.clone(), node.get_process_mode()));
    node.set_process_mode(ProcessMode::ALWAYS);
}

#[godot_api]
impl INode for BfAutoplay {
    fn ready(&mut self) {
        self.base_mut().add_to_group(AUTOPLAY_GROUP);
        self.read_command_line();
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(104);
        let mut label = Label::new_alloc();
        // Below the lines of the F3 overlay.
        label.set_position(Vector2::new(12.0, 230.0));
        label.add_theme_font_size_override("font_size", 20);
        label.add_theme_color_override("font_color", Color::from_rgb(0.8, 1.0, 0.9));
        label.add_theme_color_override("font_outline_color", Color::from_rgb(0.0, 0.0, 0.0));
        label.add_theme_constant_override("outline_size", 6);
        label.set_visible(false);
        layer.add_child(&label);
        self.base_mut().add_child(&layer);
        self.label = Some(label);
    }

    fn physics_process(&mut self, delta: f64) {
        if self.active.is_none() {
            if self.pending.is_some() {
                self.hold_world();
            }
            self.start_pending();
            return;
        }
        if self.wait_for_world() {
            return;
        }
        self.step(delta as f32);
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        if self.active.is_none() || crate::dev_menu::is_open() {
            return;
        }
        // Esc or the Start button stops the bot. B is a button of the
        // bot (let go), so it cannot stop it.
        let stop = if let Ok(button) = event.clone().try_cast::<InputEventJoypadButton>() {
            button.is_pressed() && button.get_button_index() == JoyButton::START
        } else if let Ok(key) = event.try_cast::<InputEventKey>() {
            key.is_pressed() && !key.is_echo() && key.get_keycode() == Key::ESCAPE
        } else {
            false
        };
        if stop {
            self.finish(true);
        }
    }

    fn exit_tree(&mut self) {
        self.finish(true);
    }
}

#[godot_api]
impl BfAutoplay {
    /// Starts the bot: "tour" on seeds 1, 7 and 42, or "wander" on the
    /// seed of the zone now. Gives true if it started.
    #[func]
    pub fn start_autoplay(&mut self, mode: GString) -> bool {
        let Some(mode) = Mode::from_name(&mode.to_string()) else {
            godot_error!("BfAutoplay: unknown mode '{mode}'");
            return false;
        };
        let seeds = match mode {
            Mode::Tour => TOUR_SEEDS.to_vec(),
            Mode::Wander => {
                let seed = self
                    .node(TERRAIN_GROUP)
                    .map(|mut t| t.call("current_seed", &[]).to::<i64>())
                    .unwrap_or(1);
                vec![seed]
            }
        };
        let minutes = self.wander_minutes;
        self.start(mode, seeds, minutes, None, false)
    }

    /// Stops the bot. The result so far goes into the report.
    #[func]
    pub fn stop_autoplay(&mut self) {
        self.finish(true);
    }

    /// Tells if the bot runs now.
    #[func]
    pub fn is_running(&self) -> bool {
        self.active.is_some()
    }
}

impl BfAutoplay {
    fn node(&self, group: &str) -> Option<Gd<Node>> {
        if !self.base().is_inside_tree() {
            return None;
        }
        self.base().get_tree().get_first_node_in_group(group)
    }

    fn bear(&self) -> Option<Gd<BfBear>> {
        self.node(BEAR_GROUP)?.try_cast::<BfBear>().ok()
    }

    fn terrain(&self) -> Option<Gd<BfTerrain>> {
        self.node(TERRAIN_GROUP)?.try_cast::<BfTerrain>().ok()
    }

    /// Reads `--bf-autoplay=tour`, `--bf-autoplay-seeds=1,7,42`,
    /// `--bf-autoplay-minutes=3`, `--bf-autoplay-out=<file.md>` and
    /// `--bf-autoplay-tasks=swim,cave` (only the tasks with these names, or
    /// with a name that starts so). `--bf-autoplay-menu` also does random
    /// actions of the dev menu.
    fn read_command_line(&mut self) {
        let mut mode = None;
        let mut seeds = None;
        let mut minutes = self.wander_minutes;
        let mut out = None;
        for arg in Os::singleton().get_cmdline_user_args().as_slice() {
            let arg = arg.to_string();
            if let Some(name) = arg.strip_prefix("--bf-autoplay=") {
                match Mode::from_name(name) {
                    Some(m) => mode = Some(m),
                    None => godot_error!("BfAutoplay: unknown mode '{name}'"),
                }
            } else if arg == "--bf-autoplay" {
                mode = Some(Mode::Tour);
            } else if let Some(list) = arg.strip_prefix("--bf-autoplay-seeds=") {
                let parsed: Vec<i64> = list
                    .split(',')
                    .filter_map(|s| s.trim().parse().ok())
                    .collect();
                if !parsed.is_empty() {
                    seeds = Some(parsed);
                }
            } else if let Some(m) = arg.strip_prefix("--bf-autoplay-minutes=") {
                if let Ok(m) = m.parse::<f32>() {
                    minutes = m.max(0.1);
                }
            } else if let Some(list) = arg.strip_prefix("--bf-autoplay-tasks=") {
                self.only_tasks = list
                    .split(',')
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .collect();
            } else if let Some(path) = arg.strip_prefix("--bf-autoplay-trace=") {
                match std::fs::File::create(path) {
                    Ok(f) => self.trace = Some(std::io::BufWriter::new(f)),
                    Err(e) => godot_error!("BfAutoplay: no trace in {path}: {e}"),
                }
            } else if arg == "--bf-autoplay-menu" {
                self.use_menu = true;
            } else if let Some(n) = arg.strip_prefix("--bf-camera-limit=") {
                self.camera_limit = n.parse().ok();
            } else if let Some(path) = arg.strip_prefix("--bf-autoplay-out=") {
                out = Some(path.to_string());
            }
        }
        if let Some(mode) = mode {
            let seeds = seeds.unwrap_or_else(|| TOUR_SEEDS.to_vec());
            self.pending = Some((mode, seeds, minutes, out));
        }
    }

    /// Writes the bear and the number of nodes of each system that makes
    /// bodies (S-257). Two runs of the same tour must give the same file;
    /// `cmp` finds the first line that differs.
    fn write_trace(&mut self, pos: Vector3, vel: Vector3, events: &[String]) {
        use std::io::Write as _;
        if self.trace.is_none() {
            return;
        }
        let tree = self.base().get_tree();
        let count = |group: &str| {
            tree.get_first_node_in_group(group)
                .map_or(0, |n| n.get_child_count())
        };
        let nodes = [
            count(CAVES_GROUP),
            count(crate::rocks::ROCKS_GROUP),
            count(crate::scatter::SCATTER_GROUP),
            count(OBSTACLES_GROUP),
        ];
        let (task, t) = self
            .active
            .as_ref()
            .map_or((0, 0.0), |a| (a.task_index, a.seed_t));
        if let Some(f) = &mut self.trace {
            let _ = writeln!(
                f,
                "{t:.3} task {task} pos {} {} {} vel {} {} {} caves {} rocks {} scatter {} obstacles {} {}",
                pos.x, pos.y, pos.z, vel.x, vel.y, vel.z, nodes[0], nodes[1], nodes[2], nodes[3],
                events.join(" ")
            );
        }
    }

    /// Pauses the world from the first step until the run starts (S-257).
    /// The first zone takes a different time on each computer and in each
    /// run. If the bear plays in that time, it stands at another place when
    /// the zone of the run comes, and the rocks and the scatter make their
    /// bodies in another order. Jolt then rounds some contacts in another
    /// way, and after some seconds the bear goes another way.
    fn hold_world(&mut self) {
        if !self.held_modes.is_empty() {
            return;
        }
        let Some(terrain) = self.node(TERRAIN_GROUP) else {
            return;
        };
        let mut held = Vec::new();
        keep_awake(self.to_gd().upcast::<Node>(), &mut held);
        keep_awake(terrain, &mut held);
        self.held_modes = held;
        self.base().get_tree().set_pause(true);
    }

    /// Starts the run from the command line when the first zone shows.
    fn start_pending(&mut self) {
        if self.pending.is_none() {
            return;
        }
        let Some(mut terrain) = self.node(TERRAIN_GROUP) else {
            return;
        };
        let ready = !terrain.call("is_generating", &[]).booleanize()
            && terrain.call("generation_seconds", &[]).to::<f32>() > 0.0;
        if ready {
            if let Some((mode, seeds, minutes, out)) = self.pending.take() {
                self.start(mode, seeds, minutes, out, true);
            }
        }
    }

    fn start(
        &mut self,
        mode: Mode,
        seeds: Vec<i64>,
        minutes: f32,
        out_path: Option<String>,
        quit_at_end: bool,
    ) -> bool {
        if self.active.is_some() || seeds.is_empty() || !self.base().is_inside_tree() {
            return false;
        }
        let (Some(mut terrain), Some(mut bear)) = (self.node(TERRAIN_GROUP), self.bear()) else {
            godot_error!("BfAutoplay: there is no terrain or no bear.");
            return false;
        };
        // The bear reads the gamepad only through the follow camera.
        if let Some(camera) = self.node(FOLLOW_CAMERA_GROUP) {
            if let Ok(mut camera) = camera.try_cast::<Camera3D>() {
                camera.make_current();
            }
        }
        bear.bind_mut().set_event_tap(true);
        let saved_seed = terrain.call("current_seed", &[]).to::<i64>();
        godot_print!(
            "BfAutoplay: start {} on seeds {:?}{}",
            mode.name(),
            seeds,
            if mode == Mode::Wander {
                format!(", {minutes} min each")
            } else {
                String::new()
            }
        );
        self.active = Some(Active {
            mode,
            seeds,
            seed_index: 0,
            minutes,
            phase: Phase::Zone {
                requested: false,
                waited: 0.0,
                started: std::time::Instant::now(),
            },
            tasks: Vec::new(),
            task_index: 0,
            run: None,
            seed: SeedResult::default(),
            results: Vec::new(),
            detectors: Detectors::default(),
            physics: PhysicsChecks::default(),
            body_check_left: 0.0,
            camera: CameraProbe::new(CameraParams {
                tolerance_m: self.camera_tolerance_m,
                blocked_seconds: self.camera_blocked_seconds,
                ..Default::default()
            }),
            seed_t: 0.0,
            swims_at: Vec::new(),
            grace_left: 0.0,
            sent: Pad::default(),
            sent_stick: [0.0, 0.0],
            start_usec: Time::singleton().get_ticks_usec(),
            saved_seed,
            quit_at_end,
            out_path,
            cave_wait: None,
            cave_waits: 0,
            cave_wait_timeouts: 0,
            cave_gave_up: false,
            saved_modes: Vec::new(),
        });
        // The bot, the terrain and the caves run while the bot pauses the
        // world for a new zone or for the cave chunks (`wait_for_world`).
        let mut saved = std::mem::take(&mut self.held_modes);
        let me = self.to_gd().upcast::<Node>();
        let nodes = [Some(me), self.node(TERRAIN_GROUP), self.node(CAVES_GROUP)];
        for node in nodes.into_iter().flatten() {
            keep_awake(node, &mut saved);
        }
        if let Some(a) = &mut self.active {
            a.saved_modes = saved;
        }
        self.begin_seed();
        true
    }

    /// Starts the work on the seed at `seed_index`.
    fn begin_seed(&mut self) {
        let physics = PhysicsParams {
            bear_max_speed: self.bear_max_speed,
            body_max_speed: self.body_max_speed,
            body_floor_tolerance: self.body_floor_tolerance_m,
            no_progress_seconds: self.no_progress_seconds,
            no_progress_radius: self.no_progress_radius_m,
            no_progress_path: self.no_progress_path_m,
        };
        let Some(a) = &mut self.active else {
            return;
        };
        let seed = a.seeds[a.seed_index];
        a.seed = SeedResult {
            seed,
            ..Default::default()
        };
        a.tasks = match a.mode {
            Mode::Tour => tour_tasks(),
            Mode::Wander => wander_tasks(a.minutes),
        };
        if !self.only_tasks.is_empty() {
            let only = &self.only_tasks;
            a.tasks
                .retain(|t| only.iter().any(|o| t.name().starts_with(o.as_str())));
        }
        self.menu_bot = self.use_menu.then(|| MenuBot::new(seed as u64));
        a.task_index = 0;
        a.run = None;
        a.detectors = Detectors::default();
        a.physics = PhysicsChecks::new(physics);
        a.body_check_left = 0.0;
        a.seed_t = 0.0;
        a.swims_at.clear();
        a.phase = Phase::Zone {
            requested: false,
            waited: 0.0,
            started: std::time::Instant::now(),
        };
    }

    /// The work of one physics step.
    fn step(&mut self, dt: f32) {
        let Some(mut terrain) = self.node(TERRAIN_GROUP) else {
            self.finish(true);
            return;
        };
        let generating = terrain.call("is_generating", &[]).booleanize();
        let current_seed = terrain.call("current_seed", &[]).to::<i64>();
        let zone_timeout = self.zone_timeout_seconds;
        let settle = self.settle_seconds.max(0.0);

        enum Next {
            Nothing,
            MakeZone(i64),
            Tasks,
            SeedDone,
        }
        let mut next = Next::Nothing;
        let text;
        {
            let Some(a) = &mut self.active else {
                return;
            };
            let seed = a.seeds[a.seed_index];
            let title = a.mode.title();
            let of = format!("seed {} ({}/{})", seed, a.seed_index + 1, a.seeds.len());
            match &mut a.phase {
                Phase::Zone {
                    requested,
                    waited,
                    started,
                } => {
                    *waited += dt;
                    if !generating && current_seed == seed && (*requested || *waited > 0.2) {
                        a.phase = Phase::Settle { left: settle };
                    } else if !generating && !*requested {
                        *requested = true;
                        next = Next::MakeZone(seed);
                    } else if started.elapsed().as_secs_f32() > zone_timeout {
                        godot_warn!("BfAutoplay: the zone of seed {seed} did not load in time.");
                        next = Next::SeedDone;
                    }
                    text = format!("{title}: {of}: the zone is in work ...");
                }
                Phase::Settle { left } => {
                    *left -= dt;
                    if *left <= 0.0 {
                        a.seed.ran = true;
                        a.phase = Phase::Tasks;
                    }
                    text = format!("{title}: {of}: wait ...");
                }
                Phase::Tasks => {
                    next = Next::Tasks;
                    let task = a.run.as_ref().map_or("next", |r| r.name());
                    let leg = a.run.as_ref().map_or("", |r| r.leg_name());
                    text = format!(
                        "{title}: {of}, task {} ({}/{}), {leg}. Esc or Start stops.",
                        task,
                        (a.task_index + 1).min(a.tasks.len()),
                        a.tasks.len()
                    );
                }
            }
        }
        if let Some(label) = &mut self.label {
            label.set_text(&text);
            label.set_visible(true);
        }
        match next {
            Next::Nothing => {}
            Next::MakeZone(seed) => {
                terrain.call("make_zone", &[seed.to_variant()]);
            }
            Next::Tasks => self.task_step(dt),
            Next::SeedDone => self.seed_done(),
        }
    }

    /// One step of the tasks: look, count, act.
    fn task_step(&mut self, dt: f32) {
        self.menu_step(dt);
        let (Some(mut bear), Some(terrain)) = (self.bear(), self.terrain()) else {
            self.finish(true);
            return;
        };
        // Start the next task if there is none.
        let need_task = self
            .active
            .as_ref()
            .is_some_and(|a| a.run.as_ref().is_none_or(|r| r.is_done()));
        if need_task && !self.next_task() {
            self.seed_done();
            return;
        }
        // The task can move the bear (an obstacle), so look after it.
        let grace = self.teleport_grace_seconds.max(0.0);
        let mut events = bear.bind_mut().take_tap_events();
        let state_dict = bear.bind().recorder_state();
        let pos = bear.get_global_position();
        self.write_trace(pos, bear.get_velocity(), &events);
        // The bear in a cave or not (S-171): the middle of the bear, because
        // the rock starts at its feet.
        for e in &events {
            if e.starts_with("fall_in") {
                self.in_fall = true;
            } else if e == "fall_out" {
                self.in_fall = false;
            } else if e.starts_with("dev:go_to") || e == "restart" {
                self.in_fall = false;
                self.since_fall = 1000.0;
            }
        }
        self.since_fall = if self.in_fall {
            0.0
        } else {
            self.since_fall + dt
        };
        let in_fall = self.since_fall < 2.0;
        let in_cave = self
            .node(CAVES_GROUP)
            .and_then(|n| n.try_cast::<BfCaves>().ok())
            .is_some_and(|c| c.bind().is_in_cave(pos + Vector3::UP * 0.2));
        if in_cave != self.in_cave {
            self.in_cave = in_cave;
            events.push(if in_cave { "cave_enter" } else { "cave_leave" }.into());
        }
        let state_name = state_dict
            .get("state")
            .map(|v| v.to_string())
            .unwrap_or_default();
        let state = BearState::from_name(&state_name);
        let stick_held = state_dict
            .get("stick_held")
            .and_then(|v| v.try_to::<bool>().ok())
            .unwrap_or(false);
        // The cave floor in a cave (S-164). On a cell that twists, the
        // collision can be below the bilinear floor (seed 42).
        let ground = {
            let t = terrain.bind();
            t.floor_at(pos.x, pos.y, pos.z) - t.floor_slack_at(pos.x, pos.y, pos.z)
        };
        let velocity = state_dict
            .get("velocity")
            .and_then(|v| v.try_to::<Vector3>().ok())
            .unwrap_or(Vector3::ZERO);
        let tree = self.base().get_tree();
        let camera_tolerance = self.camera_tolerance_m;
        // The rigid bodies, each `body_check_seconds` (a search of the
        // whole tree is slow).
        let bodies_due = self
            .active
            .as_ref()
            .is_some_and(|a| a.body_check_left - dt <= 0.0);
        let bodies = if bodies_due {
            body_samples(&tree, &terrain)
        } else {
            Vec::new()
        };
        let body_check = self.body_check_seconds.max(0.05);
        let stuck_current = self.stuck_current_min_mps;
        let loose_grip = self.bear().map_or(0.25, |b| {
            b.get("loose_grip").try_to::<f32>().unwrap_or(0.25)
        });

        let Some(a) = &mut self.active else {
            return;
        };
        a.seed_t += f64::from(dt);
        a.grace_left = (a.grace_left - dt).max(0.0);
        for e in &events {
            if e == "restart" || e.starts_with("dev:go_to") {
                a.grace_left = grace;
            }
            let in_grace = a.grace_left > 0.0;
            a.seed.counts.bear_event(e, in_grace);
            if e.starts_with("back_on_ground") {
                godot_print!(
                    "BfAutoplay: seed {} {e}{} at ({:.1}, {:.1}, {:.1}), task {} ({})",
                    a.seed.seed,
                    if in_grace { " after a teleport" } else { "" },
                    pos.x,
                    pos.y,
                    pos.z,
                    a.run.as_ref().map_or("?", |r| r.name()),
                    a.run.as_ref().map_or("", |r| r.leg_name())
                );
            }
            if e.starts_with("swim_end") {
                a.swims_at.retain(|t| a.seed_t - t < 6.0);
                a.swims_at.push(a.seed_t);
                if a.swims_at.len() >= 4 {
                    a.swims_at.clear();
                    a.seed.counts.swim_loops += 1;
                    godot_print!(
                        "BfAutoplay: seed {} swim loop at ({:.1}, {:.1}, {:.1}), task {}",
                        a.seed.seed,
                        pos.x,
                        pos.y,
                        pos.z,
                        a.run.as_ref().map_or("?", |r| r.name())
                    );
                }
            }
            if e == "grab" {
                if let Some(Found::ClimbLoop { .. }) =
                    a.detectors.grab(a.seed_t, [pos.x, pos.y, pos.z])
                {
                    let grip = terrain.bind().grip_at(pos.x, pos.z);
                    if ground_does_not_hold(grip, loose_grip) {
                        godot_print!(
                            "BfAutoplay: seed {} climb loop on ground with grip {grip:.2} at ({:.1}, {:.1}, {:.1}) (not counted: it does not hold), task {}",
                            a.seed.seed,
                            pos.x,
                            pos.y,
                            pos.z,
                            a.run.as_ref().map_or("?", |r| r.name())
                        );
                        continue;
                    }
                    a.seed.counts.climb_loops += 1;
                    godot_print!(
                        "BfAutoplay: seed {} climb loop at ({:.1}, {:.1}, {:.1}), task {}",
                        a.seed.seed,
                        pos.x,
                        pos.y,
                        pos.z,
                        a.run.as_ref().map_or("?", |r| r.name())
                    );
                }
            }
        }
        let on_wall = matches!(state, BearState::Climb | BearState::Mantle);
        let found = a.detectors.frame(FrameInput {
            t: a.seed_t,
            // Not a real frame time: the bot does not look for hitches.
            frame_ms: 1000.0 / 60.0,
            bear: Some([pos.x, pos.y, pos.z]),
            stick_held,
            ground: (!on_wall).then_some(ground),
        });
        let task_name = a.run.as_ref().map_or("?", |r| r.name()).to_string();
        let mut spots = a.physics.bear(&BearSample {
            t: a.seed_t,
            pos: [pos.x, pos.y, pos.z],
            velocity: [velocity.x, velocity.y, velocity.z],
            stick_held,
            state: state_name.clone(),
            teleported: a.grace_left > 0.0,
        });
        a.body_check_left -= dt;
        if bodies_due {
            a.body_check_left = body_check;
            spots.extend(a.physics.bodies(a.seed_t, &bodies));
        }
        for mut spot in spots {
            spot.task.clone_from(&task_name);
            godot_print!(
                "BfAutoplay: seed {} {} {:.2} at ({:.1}, {:.1}, {:.1}), {}, task {}",
                a.seed.seed,
                spot.kind.name(),
                spot.value,
                spot.pos[0],
                spot.pos[1],
                spot.pos[2],
                spot.what,
                spot.task
            );
            a.seed.counts.spot(spot);
        }
        for f in found {
            match f {
                // The fall pushes the bear back: that is the rule of S-165.
                Found::Stuck if in_fall => {}
                Found::Stuck => {
                    let flow = if state_name == "swim" {
                        terrain
                            .bind()
                            .water_at(pos.x, pos.z)
                            .map_or([0.0, 0.0], |w| w.flow)
                    } else {
                        [0.0, 0.0]
                    };
                    if held_by_current(flow, stuck_current) {
                        godot_print!(
                            "BfAutoplay: seed {} held by a current of {:.2} m/s at ({:.1}, {:.1}, {:.1}) (not counted as stuck), task {}",
                            a.seed.seed,
                            flow[0].hypot(flow[1]),
                            pos.x,
                            pos.y,
                            pos.z,
                            a.run.as_ref().map_or("?", |r| r.name())
                        );
                        continue;
                    }
                    a.seed.counts.stuck += 1;
                    godot_print!(
                        "BfAutoplay: seed {} stuck at ({:.1}, {:.1}, {:.1}), {}, task {} ({})",
                        a.seed.seed,
                        pos.x,
                        pos.y,
                        pos.z,
                        state_name,
                        a.run.as_ref().map_or("?", |r| r.name()),
                        a.run.as_ref().map_or("", |r| r.leg_name())
                    );
                }
                Found::ThroughGround { depth } => {
                    if a.grace_left > 0.0 {
                        a.seed.counts.after_teleport += 1;
                    } else {
                        a.seed.counts.through_ground += 1;
                        a.seed.counts.deepest_m = a.seed.counts.deepest_m.max(depth);
                        godot_print!(
                            "BfAutoplay: seed {} below the ground by {depth:.2} m at ({:.1}, {:.1}, {:.1}), task {}",
                            a.seed.seed,
                            pos.x,
                            pos.y,
                            pos.z,
                            a.run.as_ref().map_or("?", |r| r.name())
                        );
                    }
                }
                _ => {}
            }
        }

        // The camera (S-213). Not right after a teleport: the old camera
        // is still at the old place for a moment.
        let task = a.run.as_ref().map_or("?", |r| r.name()).to_string();
        for f in a
            .camera
            .check(&tree, a.seed_t, a.grace_left > 0.0, camera_tolerance)
        {
            match f {
                CameraFound::Start {
                    kind,
                    depth,
                    what,
                    camera,
                } => {
                    a.seed.counts.camera.start(kind);
                    godot_print!(
                        "BfAutoplay: seed {} camera_clip {} {depth:.2} m {what} camera ({:.1}, {:.1}, {:.1}) bear ({:.1}, {:.1}, {:.1}), task {task}",
                        a.seed.seed,
                        kind.name(),
                        camera[0],
                        camera[1],
                        camera[2],
                        pos.x,
                        pos.y,
                        pos.z
                    );
                }
                CameraFound::End(ep) => a.seed.counts.camera.end(ep, &task),
            }
        }

        let Some(run) = &mut a.run else {
            return;
        };
        let view = View {
            dt,
            pos: [pos.x, pos.y, pos.z],
            state,
            events: &events,
        };
        let (pad, request) = run.step(&view);
        match request {
            Some(Request::Teleport { x, z }) => {
                let (ground, water) = {
                    let t = terrain.bind();
                    (t.height_at(x, z), t.water_level_at(x, z))
                };
                a.grace_left = grace;
                let y = crate::playtest::autoplay::start_height(ground, water);
                bear.bind_mut().go_to(Vector3::new(x, y, z));
            }
            Some(Request::TeleportTo([x, y, z])) => {
                a.grace_left = grace;
                bear.bind_mut().go_to(Vector3::new(x, y + 0.3, z));
            }
            Some(Request::Limbs(set)) => {
                for (name, present) in LIMB_NAMES.iter().zip(set) {
                    bear.bind_mut().set_limb(GString::from(*name), present);
                }
            }
            None => {}
        }
        self.send_pad(pad);
    }

    /// Does the next random action of the dev menu, if one is due.
    fn menu_step(&mut self, dt: f32) {
        let terrain = self.node(TERRAIN_GROUP);
        let Some(bot) = &mut self.menu_bot else {
            return;
        };
        let busy = terrain.is_some_and(|mut t| t.call("is_generating", &[]).booleanize());
        // Headless, a zone takes minutes of game time. Fewer actions then,
        // so most of them come in a zone that is done.
        let action = bot.step(if busy { dt * 0.1 } else { dt });
        let grace = self.teleport_grace_seconds.max(3.0);
        if let Some(a) = &mut self.active {
            if busy || action.is_some_and(moves_the_world) {
                a.grace_left = a.grace_left.max(grace);
            }
        }
        let Some(action) = action else {
            return;
        };
        godot_print!(
            "BfAutoplay: menu {action:?}{}",
            if busy { " (a zone is in work)" } else { "" }
        );
        if let Some(menu) = self.node(DEV_MENU_GROUP) {
            if let Ok(mut menu) = menu.try_cast::<BfDevMenu>() {
                menu.bind_mut().queue(action);
            }
        }
    }

    /// Builds the next task of the seed. Gives false if there is none.
    fn next_task(&mut self) -> bool {
        // Keep the result of the task that ended.
        if let Some(a) = &mut self.active {
            if let Some(run) = a.run.take() {
                a.seed.tasks.push(run.result());
                a.task_index += 1;
            }
            if a.task_index >= a.tasks.len() {
                return false;
            }
        }
        let Some(kind) = self.active.as_ref().map(|a| a.tasks[a.task_index]) else {
            return false;
        };
        let seed = self.active.as_ref().map_or(0, |a| a.seeds[a.seed_index]);
        let (Some(bear), Some(terrain)) = (self.bear(), self.terrain()) else {
            return false;
        };

        // The parts that need Godot: the obstacle and the smoke wall.
        let mut obstacle = None;
        if let TaskKind::Obstacle(_) = kind {
            if let Some(mut node) = self.node(OBSTACLES_GROUP) {
                let found = node.call("go_to_next", &[]).to::<VarDictionary>();
                let kind = found.get("kind").map(|v| v.to_string());
                let pos = found.get("pos").and_then(|v| v.try_to::<Vector3>().ok());
                let dir = found
                    .get("dir")
                    .and_then(|v| v.try_to::<Vector3>().ok())
                    .unwrap_or(Vector3::ZERO);
                if let (Some(kind), Some(pos)) = (kind, pos) {
                    obstacle = Some(ObstacleInfo {
                        kind,
                        pos: [pos.x, pos.y, pos.z],
                        dir: [dir.x, dir.z],
                    });
                    if let Some(a) = &mut self.active {
                        a.grace_left = self.teleport_grace_seconds.max(0.0);
                    }
                }
            }
        }
        let mut smoke_fronts = Vec::new();
        if kind == TaskKind::Smoke {
            if let Some(mut smoke) = self.node(SMOKE_GROUP) {
                for a in smoke_angles(seed) {
                    let front = smoke.call("front_m_at", &[a.to_variant()]).to::<f32>();
                    smoke_fronts.push((a, front));
                }
            }
        }
        let pos = bear.get_global_position();
        let task = {
            let t = terrain.bind();
            let Some(zone) = t.zone() else {
                return false;
            };
            let start = t.start_point();
            let ctx = Ctx {
                heights: &zone.heights,
                seed,
                start: [start.x, start.y],
                bear: [pos.x, pos.y, pos.z],
                obstacle: obstacle.as_ref(),
                smoke_fronts: &smoke_fronts,
                water: Some(&zone.water),
                caves: t.cave_world().map(|c| c.as_ref()),
                slots: &zone.slots,
            };
            build(kind, &ctx)
        };
        godot_print!(
            "BfAutoplay: seed {seed}, task {} ({})",
            task.name,
            task.note
        );
        if let Some(mut b) = self.bear() {
            b.bind_mut()
                .report_event(GString::from(&format!("autoplay:{}", task.name)));
        }
        if let Some(a) = &mut self.active {
            a.run = Some(TaskRun::new(task));
        }
        true
    }

    /// Ends the seed: keeps its result and starts the next seed or ends the run.
    fn seed_done(&mut self) {
        self.send_pad(Pad::default());
        if let Some(mut bear) = self.bear() {
            bear.bind_mut().restore_limbs();
        }
        let Some(a) = &mut self.active else {
            return;
        };
        if let Some(run) = a.run.take() {
            a.seed.tasks.push(run.result());
        }
        a.seed.seconds = a.seed_t as f32;
        for f in a.camera.detector.flush() {
            if let CameraFound::End(ep) = f {
                a.seed.counts.camera.end(ep, "end of the seed");
            }
        }
        let done = std::mem::take(&mut a.seed);
        let c = &done.counts;
        godot_print!(
            "BfAutoplay: seed {} done in {:.0} s: {} of {} tasks reached, below ground {}, put back {}, small put-back {}, after teleport {}, stuck {}, climb loops {}, camera clips {} (ground {}, near plane {}, shape {}, blocked {}, in the bear {})",
            done.seed,
            done.seconds,
            done.tasks.iter().filter(|t| t.reached).count(),
            done.tasks.len(),
            c.through_ground,
            c.back_on_ground,
            c.small_put_back,
            c.after_teleport,
            c.stuck,
            c.climb_loops,
            c.camera.total(),
            c.camera.below_ground,
            c.camera.near_plane,
            c.camera.in_shape,
            c.camera.blocked,
            c.camera.in_bear
        );
        a.results.push(done);
        a.seed_index += 1;
        if a.seed_index >= a.seeds.len() {
            self.finish(false);
        } else {
            self.begin_seed();
        }
    }

    /// Sends the pad to Godot as joypad events (device 0). Only changes go.
    fn send_pad(&mut self, pad: Pad) {
        let yaw = self
            .node(FOLLOW_CAMERA_GROUP)
            .and_then(|n| n.try_cast::<Node3D>().ok())
            .map_or(0.0, |c| c.get_global_rotation().y);
        let stick = stick_for(pad.dir, yaw);
        let Some(a) = &mut self.active else {
            return;
        };
        let mut input = Input::singleton();
        for (axis, value, old) in [
            (JoyAxis::LEFT_X, stick[0], a.sent_stick[0]),
            (JoyAxis::LEFT_Y, stick[1], a.sent_stick[1]),
            (JoyAxis::RIGHT_X, pad.look[0], a.sent.look[0]),
            (JoyAxis::RIGHT_Y, pad.look[1], a.sent.look[1]),
        ] {
            if (value - old).abs() > 1e-4 {
                let mut e = InputEventJoypadMotion::new_gd();
                e.set_device(0);
                e.set_axis(axis);
                e.set_axis_value(value);
                input.parse_input_event(&e);
            }
        }
        for (button, down, old) in [
            (JoyButton::A, pad.jump, a.sent.jump),
            (JoyButton::B, pad.let_go, a.sent.let_go),
            (JoyButton::RIGHT_SHOULDER, pad.jog, a.sent.jog),
        ] {
            if down != old {
                let mut e = InputEventJoypadButton::new_gd();
                e.set_device(0);
                e.set_button_index(button);
                e.set_pressed(down);
                input.parse_input_event(&e);
            }
        }
        a.sent = pad;
        a.sent_stick = stick;
    }

    /// Ends the run: writes the report and puts back the game state.
    /// Pauses the world while a zone is made and while the caves make
    /// chunks (S-250). Both run on worker threads, so their result came
    /// in another frame on a slower computer: the bear landed at another
    /// time, or it went into a new zone with another state. While the bot
    /// runs, no physics frame runs with this work left: the world waits,
    /// in real time, and then goes on. Gives true while the bot must wait
    /// too (the caves); in a zone wait, the bot itself goes on.
    fn wait_for_world(&mut self) -> bool {
        let caves_busy = self
            .node(CAVES_GROUP)
            .and_then(|n| n.try_cast::<BfCaves>().ok())
            .is_some_and(|c| {
                let s = c.bind().stats();
                s.queue > 0 || s.jobs > 0
            });
        let mut tree = self.base().get_tree();
        let Some(a) = &mut self.active else {
            return false;
        };
        if matches!(a.phase, Phase::Zone { .. }) {
            a.cave_wait = None;
            if !tree.is_paused() {
                tree.set_pause(true);
            }
            return false;
        }
        // The dev menu can make a zone at any time, so there is no wait.
        let caves_busy = caves_busy && self.menu_bot.is_none();
        if caves_busy && !a.cave_gave_up {
            let since = *a.cave_wait.get_or_insert_with(|| {
                a.cave_waits += 1;
                std::time::Instant::now()
            });
            if since.elapsed().as_secs_f32() < CAVE_WAIT_LIMIT_SECONDS {
                if !tree.is_paused() {
                    tree.set_pause(true);
                }
                return true;
            }
            godot_warn!(
                "BfAutoplay: the caves did not finish in {CAVE_WAIT_LIMIT_SECONDS} s; the run goes on, and it can differ from run to run."
            );
            a.cave_wait_timeouts += 1;
            a.cave_gave_up = true;
        }
        if !caves_busy {
            a.cave_gave_up = false;
        }
        a.cave_wait = None;
        if tree.is_paused() {
            tree.set_pause(false);
        }
        false
    }

    fn finish(&mut self, cancelled: bool) {
        if self.active.is_none() {
            return;
        }
        let mut tree = self.base().get_tree();
        if let Some(a) = &mut self.active {
            if tree.is_paused() {
                tree.set_pause(false);
            }
            for (mut node, mode) in std::mem::take(&mut a.saved_modes) {
                if node.is_instance_valid() {
                    node.set_process_mode(mode);
                }
            }
            godot_print!(
                "BfAutoplay: waited for the caves {} times ({} hit the limit)",
                a.cave_waits,
                a.cave_wait_timeouts
            );
        }
        self.send_pad(Pad::default());
        let Some(mut a) = self.active.take() else {
            return;
        };
        if cancelled && a.seed_index < a.seeds.len() {
            if let Some(run) = a.run.take() {
                a.seed.tasks.push(run.result());
            }
            a.seed.seconds = a.seed_t as f32;
            for f in a.camera.detector.flush() {
                if let CameraFound::End(ep) = f {
                    a.seed.counts.camera.end(ep, "stopped");
                }
            }
            a.results.push(std::mem::take(&mut a.seed));
        }
        if let Some(mut bear) = self.bear() {
            let mut b = bear.bind_mut();
            b.set_event_tap(false);
            b.restore_limbs();
        }
        let wall = Time::singleton()
            .get_ticks_usec()
            .saturating_sub(a.start_usec) as f32
            / 1e6;
        let report = AutoReport {
            mode: a.mode,
            seeds: a.results,
            cancelled,
            headless: DisplayServer::singleton().get_name() == "headless",
            wall_seconds: wall,
            camera_limit: self.camera_limit,
        };
        let markdown = report.markdown();
        let data = serde_json::to_string_pretty(&report).unwrap_or_default();
        godot_print!("BfAutoplay: report\n{markdown}");
        let name = format!("autoplay-{}", a.mode.name());
        if let Some(mut recorder) = self.node(RECORDER_GROUP) {
            recorder.call(
                "add_test_result",
                &[name.to_variant(), markdown.to_variant(), data.to_variant()],
            );
        }
        if let Some(path) = &a.out_path {
            let json_path = match path.strip_suffix(".md") {
                Some(stem) => format!("{stem}.json"),
                None => format!("{path}.json"),
            };
            if std::fs::write(path, &markdown).is_err()
                || std::fs::write(&json_path, &data).is_err()
            {
                godot_warn!("BfAutoplay: could not write {path}");
            }
        }
        let passed = report.passed();
        godot_print!(
            "BfAutoplay: result {}",
            if passed { "pass" } else { "fail" }
        );
        for f in report.failures() {
            godot_print!("BfAutoplay: failure: {f}");
        }
        if let Some(label) = &mut self.label {
            label.set_visible(false);
        }
        if !self.base().is_inside_tree() {
            return;
        }
        if a.quit_at_end {
            let code = if passed { 0 } else { 1 };
            self.base().get_tree().quit_ex().exit_code(code).done();
        } else if let Some(mut terrain) = self.node(TERRAIN_GROUP) {
            if terrain.call("current_seed", &[]).to::<i64>() != a.saved_seed {
                terrain.call("make_zone", &[a.saved_seed.to_variant()]);
            }
        }
    }
}

/// The rigid bodies in the tree now (ragdoll parts and lost limbs),
/// with the floor below each.
fn body_samples(tree: &Gd<SceneTree>, terrain: &Gd<BfTerrain>) -> Vec<BodySample> {
    let root = tree.get_root();
    let t = terrain.bind();
    root.find_children_ex("*")
        .type_("RigidBody3D")
        .recursive(true)
        .owned(false)
        .done()
        .iter_shared()
        .filter_map(|n| n.try_cast::<RigidBody3D>().ok())
        .map(|b| {
            let p = b.get_global_position();
            let v = b.get_linear_velocity();
            let finite = p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
            BodySample {
                id: b.instance_id().to_i64(),
                name: b.get_name().to_string(),
                pos: [p.x, p.y, p.z],
                velocity: [v.x, v.y, v.z],
                floor: finite.then(|| t.floor_at(p.x, p.y, p.z)),
            }
        })
        .collect()
}

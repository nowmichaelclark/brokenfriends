//! The Look tour (S-215, `plan/diagnostics.md`, "Finding bugs").
//!
//! `-- --bf-test=look-tour` flies a still camera to one view of each kind
//! of thing on each seed (`crate::playtest::look` chooses the views from
//! the zone data). At each view the node hides the overlay, waits for the
//! streaming, and saves a full picture, a burst of 5 frames and a caption.
//! The pictures go to a folder outside the repo: `--bf-look-out=PATH`.
//!
//! Options: `--bf-look-seeds=1,7,42`, `--bf-look-kinds=deep_chamber,wide`
//! (a filter on the kind names), `--bf-look-out=PATH`.
//!
//! A free view (S-245) makes one picture at a place, with no other view:
//! `--bf-look-at=seed,x,z,yaw,pitch[,height]`, more places after a `;` (yaw 0 looks to -Z, yaw 90 to
//! -X, pitch up is positive, height above the ground, default 1.5 m), or
//! `--bf-look-mark=DIR,N` (mark N of an unzipped playtest folder: the
//! seed, the camera and the bear of the mark). `--bf-look-bear=x,z` puts
//! the bear on the ground there. These options start the tour alone.
//!
//! `--bf-look-hide=fog,dust,Water` turns parts off for the whole run, to
//! find which part makes a fault (S-212). The words: `fog` (the fog of the
//! environment), `sky` (a black background), `ambient`, `grade` (the colour
//! grading), `sun`, `dust`, or
//! the name of a node of the scene (`Water`, `Scatter`, `SmokeEdge`,
//! `Obstacles`, `Terrain3D`, `Caves` ...). The air words stop the refresh
//! of `BfAtmosphere`. The test quits at the end, so nothing is put back.
//!
//! `--bf-look-leak` draws the views with a flat magenta sky and no fog, and
//! counts the pixels that show it through rock (`crate::playtest::leak`).
//! The leaks are yellow in the picture.
//!
//! `--bf-look-time=60` also measures each view: after the pictures the same
//! view is drawn that many times more, and the report gives the middle and
//! the least render time. The camera stands still, so two builds draw the
//! same picture and their times can be compared.

use crate::atmosphere::ATMOSPHERE_GROUP;
use crate::bear::BEAR_GROUP;
use crate::caves::{BfCaves, CAVES_GROUP};
use crate::overlay::OVERLAY_GROUP;
use crate::playtest::leak;
use crate::playtest::look::{
    burst_change, caption, check, free_kind, free_look_view, free_spec, kinds, make_json,
    make_markdown, mark_view, mean_luma, middle_and_least, parse_look_at, parse_look_bear,
    select_views, FreeView, KindSpec, LookView, LookWorld, Pick, ViewResult,
};
use crate::recorder::RECORDER_GROUP;
use crate::smoke_edge::SMOKE_GROUP;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use crate::view_distance::VIEW_CAMERA_GROUP;
use godot::classes::environment::BgMode;
use godot::classes::image::{Format, Interpolation};
use godot::classes::{
    Camera3D, CanvasItem, CanvasLayer, DirectionalLight3D, GpuParticles3D, INode, Image, Node3D,
    Os, RenderingServer, Time, WorldEnvironment,
};
use godot::prelude::*;
use std::cell::RefCell;
use std::path::PathBuf;

/// The frames in a burst.
const BURST_FRAMES: usize = 5;

enum Phase {
    /// Wait for the zone of the seed.
    Zone { requested: bool },
    /// Choose the views of the seed.
    Select,
    /// The camera moved to a view. Wait for the streaming.
    Settle { left: f32, waited: f32 },
    /// Save the burst.
    Shoot,
    /// Draw the view again and measure it (`--bf-look-time`).
    Time,
}

struct Active {
    seeds: Vec<i64>,
    seed_index: usize,
    spec_list: Vec<KindSpec>,
    /// The views of the seed that runs now, not yet shot.
    queue: Vec<LookView>,
    current: Option<LookView>,
    picks: Vec<(i64, Vec<Pick>)>,
    results: Vec<ViewResult>,
    phase: Phase,
    frames: Vec<Vec<u8>>,
    size: (i32, i32),
    out: PathBuf,
    camera: Gd<Camera3D>,
    previous_camera: Option<Gd<Camera3D>>,
    /// The nodes that the tour hid, and if they showed before.
    hidden: Vec<(Gd<Node>, bool)>,
    bear_was_visible: bool,
    filter: Vec<String>,
    /// The views of a free run (S-245). Empty: the normal tour.
    free: Vec<FreeView>,
    /// Count the sky that shows through rock (`--bf-look-leak`).
    leak: bool,
    /// The leaking pixels of the view that runs now.
    leak_px: Option<usize>,
    /// The frames to measure at each view (0: none).
    time_frames: usize,
    /// The render times of the view that runs now, in ms.
    times: Vec<f32>,
}

/// The Look tour test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfLookTour {
    /// The least time to wait at each view, in seconds, so the terrain, the
    /// scatter and the cave meshes can stream.
    #[export]
    #[init(val = 2.5)]
    settle_seconds: f32,

    /// The longest extra time to wait for the cave meshes, in seconds.
    #[export]
    #[init(val = 12.0)]
    max_extra_seconds: f32,

    /// The field of view of the camera, in degrees.
    #[export]
    #[init(val = 75.0)]
    fov_degrees: f32,

    /// The near plane of the camera, in metres (the follow camera uses 0.03).
    #[export]
    #[init(val = 0.05)]
    near_m: f32,

    /// The width of a burst frame in the files, in pixels (the full
    /// picture keeps the window size).
    #[export]
    #[init(val = 960)]
    burst_width: i32,

    pending: bool,
    active: Option<Active>,
    base: Base<Node>,
}

#[godot_api]
impl INode for BfLookTour {
    fn ready(&mut self) {
        for arg in Os::singleton().get_cmdline_user_args().as_slice() {
            let arg = arg.to_string();
            if arg == "--bf-test=look-tour"
                || arg.starts_with("--bf-look-at=")
                || arg.starts_with("--bf-look-mark=")
            {
                self.pending = true;
            }
        }
    }

    fn process(&mut self, delta: f64) {
        if self.active.is_none() {
            if self.pending {
                self.try_start();
            }
            return;
        }
        self.step(delta as f32);
    }

    fn exit_tree(&mut self) {
        self.finish(true);
    }
}

/// Tells if the tour makes the view of a kind. A word of the filter that
/// ends with `*` takes all kinds that start with it (`rock_*`). With no
/// filter, the foot and far views of the rock forms are left out, so the
/// full tour stays short.
fn wanted(filter: &[String], kind: &str) -> bool {
    if filter.is_empty() {
        return !(kind.starts_with("rock_") && (kind.ends_with("_foot") || kind.ends_with("_far")));
    }
    filter.iter().any(|w| match w.strip_suffix('*') {
        Some(start) => kind.starts_with(start),
        None => w == kind,
    })
}

/// Shows or hides a canvas node. Gives the visibility before.
fn set_shown(node: &Gd<Node>, shown: bool) -> bool {
    if let Ok(mut item) = node.clone().try_cast::<CanvasItem>() {
        let was = item.is_visible();
        item.set_visible(shown);
        was
    } else if let Ok(mut layer) = node.clone().try_cast::<CanvasLayer>() {
        let was = layer.is_visible();
        layer.set_visible(shown);
        was
    } else {
        false
    }
}

fn arg_value(name: &str) -> Option<String> {
    let prefix = format!("--bf-look-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

/// The free views of the command line, if there are some.
fn free_from_args() -> Result<Vec<FreeView>, String> {
    let mut free = match (arg_value("at"), arg_value("mark")) {
        (Some(_), Some(_)) => return Err("give --bf-look-at or --bf-look-mark, not both".into()),
        (Some(at), None) => at.split(';').map(parse_look_at).collect::<Result<_, _>>()?,
        (None, Some(mark)) => {
            let (dir, n) = mark.rsplit_once(',').ok_or("--bf-look-mark needs DIR,N")?;
            let n: u32 = n
                .trim()
                .parse()
                .map_err(|_| format!("mark '{n}' is not a number"))?;
            let dir = PathBuf::from(dir);
            let read = |p: PathBuf| {
                std::fs::read_to_string(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))
            };
            let events = read(dir.join("events.jsonl"))?;
            let frames = read(dir.join("marks").join(format!("mark-{n:02}.jsonl")))?;
            vec![mark_view(&events, &frames, n)?]
        }
        (None, None) => Vec::new(),
    };
    if let Some(bear) = arg_value("bear") {
        let at = parse_look_bear(&bear)?;
        if free.is_empty() {
            return Err("--bf-look-bear needs --bf-look-at or --bf-look-mark".into());
        }
        for f in &mut free {
            f.bear = Some((at, None));
        }
    }
    Ok(free)
}

impl BfLookTour {
    /// Turns off the parts of `--bf-look-hide`. Gives the words that it used.
    fn hide_parts(&self, words: &[String]) -> Vec<String> {
        let root = self.base().get_tree().get_root();
        let all = |class: &str| -> Vec<Gd<Node>> {
            root.find_children_ex("*")
                .type_(class)
                .recursive(true)
                .owned(false)
                .done()
                .iter_shared()
                .collect()
        };
        // The atmosphere gives its values to the environment, the sun and
        // the dust again each 0.5 s: stop it, or it undoes the change.
        let air = ["fog", "sky", "leak", "ambient", "grade", "sun", "dust"];
        if words.iter().any(|w| air.contains(&w.as_str())) {
            if let Some(mut atmosphere) = self.node(ATMOSPHERE_GROUP) {
                atmosphere.set_process(false);
            }
        }
        let mut done = Vec::new();
        for w in words {
            let ok = match w.as_str() {
                "fog" | "sky" | "leak" | "ambient" | "grade" => {
                    let mut any = false;
                    for n in all("WorldEnvironment") {
                        let Some(mut env) = n.cast::<WorldEnvironment>().get_environment() else {
                            continue;
                        };
                        match w.as_str() {
                            "fog" => {
                                env.set_fog_enabled(false);
                                // The cave walls have their own smog fog.
                                for c in all("BfCaves") {
                                    if let Ok(mut caves) = c.try_cast::<crate::caves::BfCaves>() {
                                        caves.bind_mut().set_smog_fog_on(false);
                                    }
                                }
                            }
                            "grade" => env.set_adjustment_enabled(false),
                            "sky" | "leak" => {
                                env.set_background(BgMode::COLOR);
                                env.set_bg_color(if w == "sky" {
                                    Color::BLACK
                                } else {
                                    Color::from_rgb(1.0, 0.0, 1.0)
                                });
                            }
                            _ => env.set_ambient_light_energy(0.0),
                        }
                        any = true;
                    }
                    any
                }
                "sun" | "dust" => {
                    let class = if w == "sun" {
                        "DirectionalLight3D"
                    } else {
                        "GPUParticles3D"
                    };
                    let list = all(class);
                    for n in &list {
                        if let Ok(mut l) = n.clone().try_cast::<DirectionalLight3D>() {
                            l.set_visible(false);
                        } else if let Ok(mut p) = n.clone().try_cast::<GpuParticles3D>() {
                            p.set_visible(false);
                        }
                    }
                    !list.is_empty()
                }
                name => match root.find_child_ex(name).recursive(true).owned(false).done() {
                    Some(n) => match n.try_cast::<Node3D>() {
                        Ok(mut n3) => {
                            // The water and the falls show themselves again
                            // each frame from their own switch (S-248).
                            if let Ok(mut water) = n3.clone().try_cast::<crate::water::BfWater>() {
                                water.bind_mut().set_water_shown(false);
                            }
                            if let Ok(mut falls) =
                                n3.clone().try_cast::<crate::waterfall::BfWaterfalls>()
                            {
                                falls.bind_mut().set_falls_shown(false);
                            }
                            n3.set_visible(false);
                            true
                        }
                        Err(_) => false,
                    },
                    None => false,
                },
            };
            if ok {
                done.push(w.clone());
            } else {
                godot_warn!("BfLookTour: --bf-look-hide: no part '{w}'");
            }
        }
        done
    }

    fn node(&self, group: &str) -> Option<Gd<Node>> {
        if !self.base().is_inside_tree() {
            return None;
        }
        self.base().get_tree().get_first_node_in_group(group)
    }

    /// Starts when the first zone shows.
    fn try_start(&mut self) {
        let Some(mut terrain) = self.node(TERRAIN_GROUP) else {
            return;
        };
        let ready = !terrain.call("is_generating", &[]).booleanize()
            && terrain.call("generation_seconds", &[]).to::<f32>() > 0.0;
        if !ready {
            return;
        }
        self.pending = false;
        let free = match free_from_args() {
            Ok(f) => f,
            Err(e) => {
                godot_error!("BfLookTour: {e}");
                self.base().get_tree().quit();
                return;
            }
        };
        let seeds: Vec<i64> = arg_value("seeds")
            .map(|s| s.split(',').filter_map(|v| v.trim().parse().ok()).collect())
            .filter(|v: &Vec<i64>| !v.is_empty())
            .unwrap_or_else(|| vec![1, 7, 42]);
        let seeds = if free.is_empty() {
            seeds
        } else {
            let mut own: Vec<i64> = Vec::new();
            for f in &free {
                if !own.contains(&f.seed) {
                    own.push(f.seed);
                }
            }
            own
        };
        let mut spec_list = kinds();
        spec_list.extend((0..free.len()).map(free_spec));
        let filter: Vec<String> = arg_value("kinds")
            .map(|s| s.split(',').map(|v| v.trim().to_string()).collect())
            .unwrap_or_default();
        let stamp = Time::singleton()
            .get_datetime_string_from_system()
            .to_string()
            .replace([':', 'T'], "-");
        let out = match arg_value("out") {
            Some(p) => PathBuf::from(p),
            None => PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
                .join(".cache/broken-friends/look-tour")
                .join(stamp),
        };
        if let Err(e) = std::fs::create_dir_all(&out) {
            godot_error!("BfLookTour: cannot make {}: {e}", out.display());
            self.base().get_tree().quit();
            return;
        }
        let previous_camera = self.base().get_viewport().and_then(|v| v.get_camera_3d());
        let mut camera = Camera3D::new_alloc();
        camera.set_name("LookCamera");
        camera.set_fov(self.fov_degrees);
        camera.set_near(self.near_m.max(0.01));
        camera.add_to_group(VIEW_CAMERA_GROUP);
        self.base_mut().add_child(&camera);
        camera.make_current();

        let hide: Vec<String> = arg_value("hide")
            .map(|s| {
                s.split(',')
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let leak = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-look-leak");
        let time_frames = arg_value("time")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        if time_frames > 0 {
            if let Some(v) = self.base().get_viewport() {
                RenderingServer::singleton()
                    .viewport_set_measure_render_time(v.get_viewport_rid(), true);
            }
        }
        let mut hide = hide;
        if leak {
            hide.extend(
                ["fog", "leak", "grade", "dust", "SmokeEdge"]
                    .iter()
                    .map(|w| w.to_string()),
            );
        }
        if !hide.is_empty() {
            let done = self.hide_parts(&hide);
            godot_print!("BfLookTour: parts off: {done:?}");
        }
        // Hide the overlay and the stamina ring.
        let mut hidden = Vec::new();
        if let Some(n) = self.node(OVERLAY_GROUP) {
            hidden.push(n);
        }
        let root = self.base().get_tree().get_root();
        if let Some(n) = root.find_child_ex("StaminaRing").recursive(true).done() {
            hidden.push(n);
        }
        let hidden: Vec<(Gd<Node>, bool)> = hidden
            .into_iter()
            .map(|n| {
                let was = set_shown(&n, false);
                (n, was)
            })
            .collect();
        let bear_was_visible = self
            .node(BEAR_GROUP)
            .and_then(|b| b.try_cast::<Node3D>().ok())
            .is_some_and(|b| b.is_visible());
        godot_print!("BfLookTour: start, seeds {seeds:?}, out {}", out.display());
        self.active = Some(Active {
            seeds,
            seed_index: 0,
            spec_list,
            queue: Vec::new(),
            current: None,
            picks: Vec::new(),
            results: Vec::new(),
            phase: Phase::Zone { requested: false },
            frames: Vec::new(),
            size: (0, 0),
            out,
            camera,
            previous_camera,
            hidden,
            bear_was_visible,
            filter,
            free,
            leak,
            leak_px: None,
            time_frames,
            times: Vec::new(),
        });
    }

    fn step(&mut self, delta: f32) {
        let Some(mut terrain) = self.node(TERRAIN_GROUP) else {
            self.finish(true);
            return;
        };
        let generating = terrain.call("is_generating", &[]).booleanize();
        let current_seed = terrain.call("current_seed", &[]).to::<i64>();
        let cave_queue = self
            .node(CAVES_GROUP)
            .and_then(|c| c.try_cast::<BfCaves>().ok())
            .map_or(0, |c| c.bind().stats().queue);
        let rocks_built = self
            .node(crate::rocks::ROCKS_GROUP)
            .and_then(|n| n.try_cast::<crate::rocks::BfRocks>().ok())
            .is_none_or(|n| n.bind().is_ready());
        let settle = self.settle_seconds.max(0.0);
        let max_extra = self.max_extra_seconds.max(0.0);

        enum Next {
            Nothing,
            MakeZone(i64),
            Select,
            Shoot,
            Time,
        }
        let mut next = Next::Nothing;
        {
            let Some(a) = &mut self.active else {
                return;
            };
            match &mut a.phase {
                Phase::Zone { requested } => {
                    let seed = a.seeds[a.seed_index];
                    if !*requested {
                        if !generating && current_seed == seed {
                            a.phase = Phase::Select;
                        } else if !generating {
                            *requested = true;
                            next = Next::MakeZone(seed);
                        }
                    } else if !generating {
                        a.phase = Phase::Select;
                    }
                }
                Phase::Select => next = Next::Select,
                Phase::Settle { left, waited } => {
                    *left -= delta;
                    *waited += delta;
                    let streaming = generating || cave_queue > 0 || !rocks_built;
                    if *left <= 0.0 && (!streaming || *waited > settle + max_extra) {
                        a.phase = Phase::Shoot;
                    }
                }
                Phase::Shoot => next = Next::Shoot,
                Phase::Time => next = Next::Time,
            }
        }
        match next {
            Next::Nothing => {}
            Next::MakeZone(seed) => {
                terrain.call("make_zone", &[seed.to_variant()]);
            }
            Next::Select => {
                self.select_seed();
                self.next_view(settle);
            }
            Next::Shoot => {
                if self.shoot() {
                    match &mut self.active {
                        Some(a) if a.time_frames > 0 => a.phase = Phase::Time,
                        _ => self.next_view(settle),
                    }
                }
            }
            Next::Time => {
                if self.time() {
                    self.next_view(settle);
                }
            }
        }
    }

    /// Chooses the views of the seed that runs now.
    fn select_seed(&mut self) {
        let Some(terrain) = self
            .node(TERRAIN_GROUP)
            .and_then(|t| t.try_cast::<BfTerrain>().ok())
        else {
            return;
        };
        let smoke = self.node(SMOKE_GROUP).map(RefCell::new);
        let front_at = |angle: f32| -> f32 {
            smoke.as_ref().map_or(0.0, |n| {
                n.borrow_mut()
                    .call("front_m_at", &[angle.to_variant()])
                    .to::<f32>()
            })
        };
        let t = terrain.bind();
        let Some(zone) = t.zone() else {
            return;
        };
        let (sx, sz) = zone.start_point();
        let start = [sx, zone.heights.sample_world(sx, sz), sz];
        let cave_world = t.cave_world().cloned();
        let world = LookWorld {
            zone,
            caves: cave_world.as_ref().map(|w| &w.caves),
            obstacles: t.obstacles(),
            rocks: t.rocks().map(|r| r.as_ref()),
            start,
        };
        let seed = zone.seed as i64;
        let free = self.active.as_ref().map_or(Vec::new(), |a| a.free.clone());
        let picks: Vec<Pick> = if free.is_empty() {
            select_views(&world, seed, &front_at)
        } else {
            let mine = free.iter().enumerate().filter(|(_, f)| f.seed == seed);
            mine.map(|(i, f)| Pick {
                kind: free_kind(i),
                view: Some(free_look_view(zone, f, i)),
                missing: String::new(),
            })
            .collect()
        };
        drop(t);
        let Some(a) = &mut self.active else {
            return;
        };
        for p in &picks {
            match &p.view {
                Some(v) => godot_print!("BfLookTour: seed {seed} {}: {}", p.kind, v.place),
                None => godot_print!("BfLookTour: seed {seed} {}: none ({})", p.kind, p.missing),
            }
        }
        a.queue = picks
            .iter()
            .filter(|p| !a.free.is_empty() || wanted(&a.filter, &p.kind))
            .filter_map(|p| p.view.clone())
            .rev()
            .collect();
        a.picks.push((seed, picks));
    }

    /// Goes to the next view, or the next seed, or ends the test.
    fn next_view(&mut self, settle: f32) {
        let Some(a) = &mut self.active else {
            return;
        };
        if let Some(view) = a.queue.pop() {
            a.current = Some(view.clone());
            a.frames.clear();
            a.phase = Phase::Settle {
                left: settle,
                waited: 0.0,
            };
            self.place(&view);
            return;
        }
        a.seed_index += 1;
        if a.seed_index >= a.seeds.len() {
            self.finish(false);
            return;
        }
        a.phase = Phase::Zone { requested: false };
    }

    /// Puts the camera (and the bear) at a view.
    fn place(&mut self, view: &LookView) {
        let bear = self.node(BEAR_GROUP);
        if let Some(mut bear) = bear {
            let shows = view.bear.is_some();
            if let Ok(mut b3) = bear.clone().try_cast::<Node3D>() {
                b3.set_visible(shows);
            }
            if let Some(p) = view.bear {
                bear.call("go_to", &[Vector3::new(p[0], p[1], p[2]).to_variant()]);
            }
        }
        if let Some(a) = &mut self.active {
            let eye = Vector3::new(view.eye[0], view.eye[1], view.eye[2]);
            let target = Vector3::new(view.target[0], view.target[1], view.target[2]);
            a.camera.set_global_position(eye);
            if eye.distance_to(target) > 0.01 {
                a.camera.look_at(target);
            }
        }
    }

    /// Reads one frame. Gives the RGB bytes and the size.
    fn grab(&self) -> Option<(Gd<Image>, Vec<u8>)> {
        let texture = self.base().get_viewport()?.get_texture()?;
        let mut image = texture.get_image()?;
        if image.is_empty() {
            return None;
        }
        image.convert(Format::RGB8);
        let data = image.get_data().to_vec();
        Some((image, data))
    }

    /// Finds the pixels of a picture that show the magenta sky through rock.
    fn find_leaks(&self, image: &Gd<Image>, rgb: &[u8]) -> leak::Leaks {
        let terrain = self
            .node(TERRAIN_GROUP)
            .and_then(|t| t.try_cast::<BfTerrain>().ok());
        let (Some(terrain), Some(a)) = (terrain, &self.active) else {
            return leak::Leaks::default();
        };
        let at = a.camera.get_global_transform();
        let v = |v: Vector3| [v.x, v.y, v.z];
        let eye = leak::Eye {
            pos: v(at.origin),
            right: v(at.basis.col_a()),
            up: v(at.basis.col_b()),
            forward: v(-at.basis.col_c()),
            tan_half: (a.camera.get_fov().to_radians() * 0.5).tan(),
        };
        let size = (image.get_width() as usize, image.get_height() as usize);
        let t = terrain.bind();
        let caves = t.cave_world().map(|w| &w.caves);
        t.zone().map_or_else(leak::Leaks::default, |z| {
            leak::find(rgb, size, &eye, &z.heights, caves, 2)
        })
    }

    /// Saves one frame of the burst. Gives true when the burst is done.
    fn shoot(&mut self) -> bool {
        let Some((image, data)) = self.grab() else {
            godot_error!("BfLookTour: no picture (a window and a GPU are needed)");
            self.finish(true);
            return false;
        };
        let bear_pos = self
            .node(BEAR_GROUP)
            .and_then(|b| b.try_cast::<Node3D>().ok())
            .map(|b| b.get_global_position());
        let first = self
            .active
            .as_ref()
            .is_some_and(|a| a.leak && a.frames.is_empty());
        let leaks = first.then(|| self.find_leaks(&image, &data));
        let mut image = image;
        if let Some(l) = &leaks {
            let yellow = Color::from_rgb(1.0, 1.0, 0.0);
            for &(x, y) in &l.at {
                image.set_pixel(x as i32, y as i32, yellow);
            }
        }
        let burst_width = self.burst_width.max(64);
        let Some(a) = &mut self.active else {
            return false;
        };
        let Some(view) = a.current.clone() else {
            return false;
        };
        if let Some(l) = &leaks {
            a.leak_px = Some(l.pixels);
        }
        let n = a.frames.len();
        let dir = a.out.join(format!("{}", view.seed));
        let _ = std::fs::create_dir_all(&dir);
        if n == 0 {
            a.size = (image.get_width(), image.get_height());
            let _ = image.save_png(
                dir.join(format!("{}.png", view.kind))
                    .to_string_lossy()
                    .as_ref(),
            );
        }
        // The frames of the burst, smaller, as JPEG.
        let mut small = image.clone();
        let h = (burst_width as f32 * a.size.1 as f32 / a.size.0.max(1) as f32) as i32;
        small
            .resize_ex(burst_width, h.max(16))
            .interpolation(Interpolation::BILINEAR)
            .done();
        let burst_dir = dir.join(format!("{}-burst", view.kind));
        let _ = std::fs::create_dir_all(&burst_dir);
        let _ = small.save_jpg(
            burst_dir
                .join(format!("{n}.jpg"))
                .to_string_lossy()
                .as_ref(),
        );
        a.frames.push(data);
        if a.frames.len() < BURST_FRAMES {
            return false;
        }
        let brightness = mean_luma(&a.frames[0]);
        let change = burst_change(&a.frames);
        let bear_error_m = match (view.bear, bear_pos) {
            (Some(p), Some(b)) => b.distance_to(Vector3::new(p[0], p[1], p[2])),
            _ => 0.0,
        };
        let result = ViewResult {
            view: view.clone(),
            brightness,
            change,
            size: a.size,
            file: format!("{}/{}.png", view.seed, view.kind),
            bear_error_m,
            leak_px: a.leak_px.take(),
            gpu_ms: None,
        };
        let spec = a.spec_list.iter().find(|s| s.id == view.kind).cloned();
        if let Some(spec) = &spec {
            let _ = std::fs::write(
                dir.join(format!("{}.txt", view.kind)),
                caption(spec, &result),
            );
            godot_print!(
                "BfLookTour: seed {} {}: brightness {:.1}, change {:.2} {}",
                view.seed,
                view.kind,
                brightness,
                change,
                check(spec, &result).join("; ")
            );
        }
        a.results.push(result);
        a.frames.clear();
        true
    }

    /// Measures one more frame of the view. Gives true when it has them all.
    fn time(&mut self) -> bool {
        // The time that the renderer gives is of a frame before this one,
        // so the first ones still belong to the burst.
        const SKIP: usize = 5;
        let ms = self.base().get_viewport().map_or(0.0, |v| {
            RenderingServer::singleton().viewport_get_measured_render_time_gpu(v.get_viewport_rid())
                as f32
        });
        let Some(a) = &mut self.active else {
            return false;
        };
        a.times.push(ms);
        if a.times.len() < a.time_frames + SKIP {
            return false;
        }
        let times = std::mem::take(&mut a.times);
        if let Some(r) = a.results.last_mut() {
            r.gpu_ms = middle_and_least(&times[SKIP..]);
        }
        true
    }

    /// Writes the report and puts back what the test changed.
    fn finish(&mut self, cancelled: bool) {
        let Some(mut a) = self.active.take() else {
            return;
        };
        let markdown = make_markdown(&a.spec_list, &a.picks, &a.results);
        let json = make_json(&a.picks, &a.results, &a.spec_list);
        let _ = std::fs::write(a.out.join("report.md"), &markdown);
        let _ = std::fs::write(a.out.join("report.json"), json.to_string());
        godot_print!("BfLookTour: {markdown}");
        if let Some(mut recorder) = self.node(RECORDER_GROUP) {
            recorder.call(
                "add_test_result",
                &[
                    "look-tour".to_variant(),
                    markdown.to_variant(),
                    json.to_string().to_variant(),
                ],
            );
        }
        if a.camera.is_instance_valid() {
            a.camera.clear_current();
            a.camera.queue_free();
        }
        if let Some(mut previous) = a.previous_camera.take() {
            if previous.is_instance_valid() {
                previous.make_current();
            }
        }
        for (n, was) in &a.hidden {
            if n.is_instance_valid() {
                set_shown(n, *was);
            }
        }
        if let Some(bear) = self
            .node(BEAR_GROUP)
            .and_then(|b| b.try_cast::<Node3D>().ok())
        {
            let mut bear = bear;
            bear.set_visible(a.bear_was_visible);
        }
        godot_print!(
            "BfLookTour: the test is done{} ({} pictures in {})",
            if cancelled { " (stopped)" } else { "" },
            a.results.len(),
            a.out.display()
        );
        if self.base().is_inside_tree() {
            self.base().get_tree().quit();
        }
    }
}

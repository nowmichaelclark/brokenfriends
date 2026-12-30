//! The swim check (S-163, `tools/README.md`): drops the bear into a lake,
//! a thick body and a river on each seed, with a fixed push (no gamepad),
//! and tells what it did. It needs no window: run it headless.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=swim-check --bf-swim-seeds=1,7,42`
//!
//! For each seed:
//! - **lake:** the bear drops into the deepest place of the largest lake
//!   near the centre, floats (the float line, the wet fur), paddles to
//!   the nearest shore and gets out (a pull-up or a wade), then the fur
//!   dries.
//! - **thick:** the same in the thickest body with a deep place (if the
//!   seed has one): the paddle speed is told.
//! - **river:** the bear drops into the fastest deep river place and
//!   floats with no push: the current carries it.
//! - **tumble:** a hard throw from 3 m above the deepest place of the
//!   lake. The tumble ends at the surface and the bear floats.
//! - **cave:** the deepest place of the largest deep cave pool: the bear
//!   floats and paddles to a low bank.
//!
//! `--bf-swim-kinds=lake,thick,river,tumble,cave` runs only these cases; `--bf-swim-trace=1`
//! prints the bear twice each second. The result goes to the log and to `--bf-swim-out=FILE` (Markdown). The
//! exit code is 1 if a check fails. The checks are limits, not exact
//! numbers: they find a bear that does not float, does not get out or
//! does not dry.

use crate::bear::BEAR_GROUP;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::{INode, Os};
use godot::prelude::*;
use std::fmt::Write as _;

/// The longest time that a bear paddles to a shore, in seconds.
const PADDLE_LIMIT_S: f32 = 150.0;
/// The longest time that a bear wades to dry ground after a swim, in seconds.
const WADE_LIMIT_S: f32 = 8.0;
/// The time after the exit in which the fur must dry, in seconds.
const DRY_LIMIT_S: f32 = 75.0;
/// The time that the bear floats with no push, in seconds.
const FLOAT_S: f32 = 4.0;
/// The dive: how long the bear goes down, how long it swims along with no
/// button, and how long it may take to come up, in seconds.
const DIVE_DOWN_S: f32 = 3.0;
const DIVE_ALONG_S: f32 = 3.0;
const RISE_LIMIT_S: f32 = 12.0;
/// The lake, the thick body and the river must be nearer to the centre of
/// the zone than this, in metres (inside the smoke wall).
const RADIUS_M: f32 = 580.0;

/// What one case does.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Lake,
    Thick,
    River,
    /// The steepest shore of a lake near the centre: the bear is dropped
    /// 3 m from it and pushes at it.
    Steep,
    /// The deepest place of the lake: a hard throw from 3 m above the
    /// water. The tumble must end at the surface and the bear swim
    /// (2026-12-20: on seed 1 the ragdoll sank 17 m to the bed).
    Tumble,
    /// The deepest place of the largest deep pool in a cave (cave water
    /// pass, 2026-12-20): the bear floats and paddles to a low bank.
    Cave,
    /// The same deep places of the lake and of the cave pool: the bear dives,
    /// swims under the water and comes up again (S-170).
    Dive,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Lake => "lake",
            Kind::Thick => "thick",
            Kind::River => "river",
            Kind::Steep => "steep",
            Kind::Tumble => "tumble",
            Kind::Cave => "cave",
            Kind::Dive => "dive",
        }
    }
}

/// A place to drop the bear.
#[derive(Clone)]
pub(crate) struct Spot {
    kind: Kind,
    body: u32,
    pub(crate) x: f32,
    pub(crate) z: f32,
    pub(crate) level: f32,
    viscosity: f32,
    density: f32,
    /// The speed of the current at the spot, in m/s.
    flow: [f32; 2],
    /// The unit direction to the nearest shore, and the distance.
    pub(crate) shore: [f32; 2],
    pub(crate) shore_m: f32,
    /// The slope of the shore (rise over run), for the steep case.
    rise: f32,
    /// The depth of the water, in metres.
    depth: f32,
}

impl Spot {
    /// The kind of the place, for example "lake".
    pub(crate) fn name(&self) -> &'static str {
        self.kind.name()
    }
}

enum Stage {
    /// Wait for the zone.
    Zone { requested: bool },
    /// Drop the bear and wait.
    Float { t: f32 },
    /// Paddle to the shore.
    Paddle { t: f32 },
    /// Wait for the fur to dry.
    Dry { t: f32 },
    /// Go down, swim under the water, and come up.
    Dive { t: f32 },
}

struct Active {
    seeds: Vec<i64>,
    seed_index: usize,
    spots: Vec<Spot>,
    spot_index: usize,
    stage: Stage,
    /// Facts about the case that runs now.
    facts: Facts,
    report: String,
    failures: u32,
    out: Option<String>,
    /// Print the state of the bear twice each second (`--bf-swim-trace=1`).
    trace: bool,
    trace_t: f32,
    /// Pictures to save (`--bf-swim-shots=DIR`, needs a window): the time
    /// until the picture, and its name.
    shots: Vec<(f32, String)>,
    shots_dir: Option<String>,
}

#[derive(Default)]
struct Facts {
    events: Vec<String>,
    float_error_m: f32,
    wet_after_float: f32,
    speed_sum: f32,
    speed_n: u32,
    drift: [f32; 2],
    exit_s: f32,
    exit_by: String,
    /// How long the bear wades on its way out now, in seconds.
    wade_s: f32,
    min_wet_dry_s: f32,
    stamina_min: f32,
    /// The state of the bear at the end of the float.
    end_state: String,
    /// How far the bear went from the drop place in the float, in metres.
    moved_m: f32,
    /// The deepest place of the bear in the dive, below the surface, in metres.
    deepest_m: f32,
    /// Where the swim under the water began, and how far the bear came.
    under_from: Option<Vector3>,
    under_m: f32,
    /// How long the bear came up, in seconds.
    rise_s: f32,
}

/// The swim check test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfSwimCheck {
    pending: bool,
    active: Option<Active>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-swim-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

#[godot_api]
impl INode for BfSwimCheck {
    fn ready(&mut self) {
        self.pending = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .map(|a| a.to_string())
            .any(|a| a == "--bf-test=swim-check");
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
}

impl BfSwimCheck {
    fn node(&self, group: &str) -> Option<Gd<Node>> {
        self.base().get_tree().get_first_node_in_group(group)
    }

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
        let seeds: Vec<i64> = arg("seeds")
            .map(|s| s.split(',').filter_map(|v| v.trim().parse().ok()).collect())
            .filter(|v: &Vec<i64>| !v.is_empty())
            .unwrap_or_else(|| vec![1, 7, 42]);
        if let Some(mut bear) = self.node(BEAR_GROUP) {
            bear.call("set_event_tap", &[true.to_variant()]);
        }
        godot_print!("BfSwimCheck: start, seeds {seeds:?}");
        self.active = Some(Active {
            seeds,
            seed_index: 0,
            spots: Vec::new(),
            spot_index: 0,
            stage: Stage::Zone { requested: false },
            facts: Facts::default(),
            report: String::from("# Swim check\n"),
            failures: 0,
            out: arg("out"),
            trace: arg("trace").is_some(),
            trace_t: 0.0,
            shots: Vec::new(),
            shots_dir: arg("shots"),
        });
    }

    fn step(&mut self, delta: f32) {
        let Some(mut terrain) = self.node(TERRAIN_GROUP) else {
            self.finish();
            return;
        };
        let Some(mut bear) = self.node(BEAR_GROUP) else {
            self.finish();
            return;
        };
        let generating = terrain.call("is_generating", &[]).booleanize();
        let current_seed = terrain.call("current_seed", &[]).to::<i64>();
        let Some(a) = &mut self.active else {
            return;
        };
        // The events of the bear, for the case that runs.
        let events: Vec<String> = bear
            .clone()
            .try_cast::<crate::bear::BfBear>()
            .map(|mut b| b.bind_mut().take_tap_events())
            .unwrap_or_default();
        if a.trace {
            for e in &events {
                godot_print!("swim-trace: event {e}");
            }
        }
        if events.iter().any(|e| e.starts_with("bank_exit")) {
            a.shots.push((0.12, "pull_up".to_string()));
        }
        a.facts.events.extend(events);
        let state = bear.call("recorder_state", &[]).to::<VarDictionary>();
        let get = |k: &str| {
            state
                .get(k)
                .and_then(|v| v.try_to::<f32>().ok())
                .unwrap_or(0.0)
        };
        let pos = state
            .get("pos")
            .and_then(|v| v.try_to::<Vector3>().ok())
            .unwrap_or_default();
        let vel = state
            .get("velocity")
            .and_then(|v| v.try_to::<Vector3>().ok())
            .unwrap_or_default();

        if a.trace {
            a.trace_t += delta;
            if a.trace_t >= 0.5 {
                a.trace_t = 0.0;
                godot_print!(
                    "swim-trace: {:?} state {} pos ({:.1}, {:.2}, {:.1}) vel ({:.2}, {:.2}, {:.2}) wet {:.2} stamina {:.2}",
                    a.spots.get(a.spot_index).map(|s| s.kind.name()),
                    state.get("state").map(|v| v.to_string()).unwrap_or_default(),
                    pos.x, pos.y, pos.z, vel.x, vel.y, vel.z, get("wet"), get("stamina")
                );
            }
        }
        match &mut a.stage {
            Stage::Zone { requested } => {
                let seed = a.seeds[a.seed_index];
                if !generating && current_seed == seed && *requested {
                    // The zone shows: find the spots.
                    let only = arg("kinds");
                    let spots: Vec<Spot> = terrain
                        .clone()
                        .try_cast::<BfTerrain>()
                        .ok()
                        .map(|t| find_spots(&t.bind()))
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|s| only.as_ref().is_none_or(|o| o.contains(s.kind.name())))
                        .collect();
                    let _ = writeln!(a.report, "\n## Seed {seed}\n");
                    for kind in [
                        Kind::Lake,
                        Kind::Thick,
                        Kind::River,
                        Kind::Steep,
                        Kind::Tumble,
                        Kind::Cave,
                        Kind::Dive,
                    ] {
                        if !spots.iter().any(|s| s.kind == kind) {
                            let _ = writeln!(a.report, "- {}: no place in this zone", kind.name());
                        }
                    }
                    a.spots = spots;
                    a.spot_index = 0;
                    self.begin_case(&mut bear);
                } else if !generating && !*requested {
                    *requested = true;
                    if current_seed != seed {
                        terrain.call("make_zone", &[seed.to_variant()]);
                    }
                }
            }
            Stage::Float { t } => {
                *t += delta;
                let spot = a.spots[a.spot_index].clone();
                let float_s = if spot.kind == Kind::River {
                    3.0
                } else {
                    FLOAT_S
                };
                if *t >= 3.5 && *t - delta < 3.5 {
                    a.shots.push((0.0, "float".to_string()));
                }
                if *t > float_s - 1.0 {
                    a.facts.drift = [a.facts.drift[0] + vel.x, a.facts.drift[1] + vel.z];
                    a.facts.speed_n += 1;
                }
                if *t >= float_s {
                    let n = a.facts.speed_n.max(1) as f32;
                    a.facts.drift = [a.facts.drift[0] / n, a.facts.drift[1] / n];
                    a.facts.wet_after_float = get("wet");
                    // The level at the bear: a river falls along its way.
                    let level = terrain
                        .call("water_level_at", &[pos.x.to_variant(), pos.z.to_variant()])
                        .to::<f32>();
                    let level = if level.is_nan() || matches!(spot.kind, Kind::Cave | Kind::Dive) {
                        spot.level
                    } else {
                        level
                    };
                    let line = (0.18 + 0.08 * get("wet")) / spot.density.max(0.5);
                    a.facts.float_error_m = pos.y - (level - line);
                    a.facts.end_state = state
                        .get("state")
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    a.facts.moved_m = Vector2::new(pos.x - spot.x, pos.z - spot.z).length();
                    a.facts.speed_n = 0;
                    a.facts.speed_sum = 0.0;
                    if matches!(spot.kind, Kind::River | Kind::Tumble) {
                        self.end_case(&mut bear);
                    } else if spot.kind == Kind::Dive {
                        a.stage = Stage::Dive { t: 0.0 };
                        bear.call("set_test_dive", &[(-1.0f32).to_variant()]);
                    } else {
                        a.stage = Stage::Paddle { t: 0.0 };
                        bear.call(
                            "set_test_input",
                            &[
                                Vector2::new(spot.shore[0], spot.shore[1]).to_variant(),
                                false.to_variant(),
                            ],
                        );
                    }
                }
            }
            Stage::Paddle { t } => {
                *t += delta;
                let spot = &a.spots[a.spot_index];
                let swimming = state.get("state").is_some_and(|v| v.to_string() == "swim");
                let on_water = state.get("water_body").is_some();
                if *t >= 6.0 && *t - delta < 6.0 {
                    a.shots.push((0.0, "paddle".to_string()));
                }
                if swimming && *t > 1.0 {
                    a.facts.speed_sum += Vector2::new(vel.x, vel.z).length();
                    a.facts.speed_n += 1;
                }
                let stamina = get("stamina");
                if a.facts.stamina_min == 0.0 || stamina < a.facts.stamina_min {
                    a.facts.stamina_min = stamina;
                }
                // Out of the swim and on the ground: the exit. A thick body
                // is only measured for 10 s.
                let out = !swimming
                    && *t > 1.0
                    && state.get("state").is_some_and(|v| {
                        let s = v.to_string();
                        s == "idle" || s == "walk" || s == "jog"
                    });
                // A bear that wades goes on to dry ground, for a while: its fur
                // cannot dry in the water.
                a.facts.wade_s = if out && on_water {
                    a.facts.wade_s + delta
                } else {
                    0.0
                };
                let out = out && (!on_water || a.facts.wade_s > WADE_LIMIT_S);
                let measured = spot.kind == Kind::Thick && *t >= 10.0;
                if out || measured || *t > PADDLE_LIMIT_S {
                    a.facts.exit_s = *t;
                    a.facts.exit_by = if measured {
                        "measured only".into()
                    } else if out && !on_water {
                        a.facts
                            .events
                            .iter()
                            .rev()
                            .find(|e| e.starts_with("swim_end"))
                            .cloned()
                            .unwrap_or_else(|| "no event".into())
                    } else if out {
                        "wade".into()
                    } else {
                        "NOT OUT".into()
                    };
                    bear.call(
                        "set_test_input",
                        &[Vector2::ZERO.to_variant(), false.to_variant()],
                    );
                    if spot.kind == Kind::Lake && out {
                        a.stage = Stage::Dry { t: 0.0 };
                        a.facts.min_wet_dry_s = -1.0;
                    } else {
                        self.end_case(&mut bear);
                    }
                }
            }
            Stage::Dive { t } => {
                let spot = &a.spots[a.spot_index];
                let was = *t;
                *t += delta;
                let deep = spot.level - pos.y;
                if deep > a.facts.deepest_m {
                    a.facts.deepest_m = deep;
                }
                // Down, then along with no button, then up.
                let along = DIVE_DOWN_S + DIVE_ALONG_S;
                if was < DIVE_DOWN_S && *t >= DIVE_DOWN_S {
                    a.shots.push((0.0, "deep".to_string()));
                    a.facts.under_from = Some(pos);
                    bear.call("set_test_dive", &[0.0f32.to_variant()]);
                    // To the shore in the small pool: the bank stops the bear.
                    bear.call(
                        "set_test_input",
                        &[
                            Vector2::new(spot.shore[0], spot.shore[1]).to_variant(),
                            false.to_variant(),
                        ],
                    );
                }
                if was < along && *t >= along {
                    let from = a.facts.under_from.unwrap_or(pos);
                    a.facts.under_m = Vector2::new(pos.x - from.x, pos.z - from.z).length();
                    bear.call(
                        "set_test_input",
                        &[Vector2::ZERO.to_variant(), false.to_variant()],
                    );
                    bear.call("set_test_dive", &[1.0f32.to_variant()]);
                }
                let line = (0.18 + 0.08 * get("wet")) / spot.density.max(0.5);
                if *t >= along && a.facts.rise_s == 0.0 && deep < line + 0.06 {
                    a.facts.rise_s = *t - along;
                    bear.call("set_test_dive", &[0.0f32.to_variant()]);
                }
                let up = a.facts.rise_s > 0.0 && *t > along + a.facts.rise_s + 2.0;
                if up || *t > along + RISE_LIMIT_S {
                    a.facts.float_error_m = line - deep;
                    a.facts.wet_after_float = get("wet");
                    self.end_case(&mut bear);
                }
            }
            Stage::Dry { t } => {
                *t += delta;
                for at in [1.0f32, 15.0, 30.0, 50.0] {
                    if *t >= at && *t - delta < at {
                        a.shots.push((0.0, format!("land_{at:.0}s")));
                    }
                }
                // The bear stands on the bank. Dry means every part below 0.02.
                if get("wet") < 0.02 && a.facts.min_wet_dry_s < 0.0 {
                    a.facts.min_wet_dry_s = *t;
                }
                if a.facts.min_wet_dry_s >= 0.0 || *t >= DRY_LIMIT_S {
                    self.end_case(&mut bear);
                }
            }
        }
        self.take_shots(delta);
    }

    /// Saves the pictures that are due (`--bf-swim-shots=DIR`).
    fn take_shots(&mut self, delta: f32) {
        let Some(a) = &mut self.active else {
            return;
        };
        let Some(dir) = a.shots_dir.clone() else {
            a.shots.clear();
            return;
        };
        let spot = a.spots.get(a.spot_index).map_or("x", |s| s.kind.name());
        let seed = a.seeds.get(a.seed_index).copied().unwrap_or(0);
        let mut due = Vec::new();
        a.shots.retain_mut(|(left, name)| {
            *left -= delta;
            if *left <= 0.0 {
                due.push(name.clone());
                false
            } else {
                true
            }
        });
        for name in due {
            let _ = std::fs::create_dir_all(&dir);
            let image = self
                .base()
                .get_viewport()
                .and_then(|v| v.get_texture())
                .and_then(|t| t.get_image());
            if let Some(image) = image {
                let path = format!("{dir}/{seed}-{spot}-{name}.png");
                image.save_png(&path);
            }
        }
    }

    /// Drops the bear at the spot of the case.
    fn begin_case(&mut self, bear: &mut Gd<Node>) {
        let Some(a) = &mut self.active else {
            return;
        };
        let Some(spot) = a.spots.get(a.spot_index).cloned() else {
            self.next_seed();
            return;
        };
        a.facts = Facts::default();
        // A drop from 0.5 m above the surface tests the fall in. The
        // tumble case is a hard throw from 3 m.
        let above = if spot.kind == Kind::Tumble { 3.0 } else { 0.5 };
        bear.call(
            "go_to",
            &[Vector3::new(spot.x, spot.level + above, spot.z).to_variant()],
        );
        if spot.kind == Kind::Tumble {
            bear.call("tumble_now", &[true.to_variant()]);
        }
        bear.call(
            "set_test_input",
            &[Vector2::ZERO.to_variant(), false.to_variant()],
        );
        a.stage = Stage::Float { t: 0.0 };
    }

    fn end_case(&mut self, bear: &mut Gd<Node>) {
        let Some(a) = &mut self.active else {
            return;
        };
        let spot = a.spots[a.spot_index].clone();
        let f = &a.facts;
        let starts = f
            .events
            .iter()
            .filter(|e| e.starts_with("swim_start"))
            .count();
        let pulls = f
            .events
            .iter()
            .filter(|e| e.starts_with("bank_exit"))
            .count();
        let stuck = f
            .events
            .iter()
            .filter(|e| e.starts_with("bank_stuck"))
            .count();
        let grabs = f.events.iter().filter(|e| *e == "grab").count();
        let mut problems: Vec<String> = Vec::new();
        if starts == 0 && spot.kind != Kind::River {
            problems.push("never started to swim".into());
        }
        // A river is shallow in places: a bear that left the swim is no fault.
        let floating = spot.kind != Kind::River || f.end_state == "swim";
        if floating && f.float_error_m.abs() > 0.06 {
            problems.push(format!("float line off by {:.2} m", f.float_error_m));
        }
        if floating && f.wet_after_float < 0.3 {
            problems.push(format!("fur not wet ({:.2})", f.wet_after_float));
        }
        match spot.kind {
            Kind::Lake => {
                if f.exit_by == "NOT OUT" {
                    problems.push("did not get out in 150 s".into());
                }
                if f.min_wet_dry_s < 0.0 {
                    problems.push("fur not dry in 75 s".into());
                }
                if stuck > 0 {
                    problems.push("bank_stuck".into());
                }
            }
            Kind::River => {
                let flow = (spot.flow[0] * spot.flow[0] + spot.flow[1] * spot.flow[1]).sqrt();
                let drift = (f.drift[0] * f.drift[0] + f.drift[1] * f.drift[1]).sqrt();
                if flow > 0.5 && drift < flow * 0.5 {
                    problems.push(format!(
                        "drift {drift:.2} m/s but the flow is {flow:.2} m/s"
                    ));
                }
            }
            Kind::Thick => {}
            Kind::Tumble => {
                if !f.events.iter().any(|e| e.starts_with("tumble_water")) {
                    problems.push("the tumble did not end at the water".into());
                }
            }
            Kind::Dive => {
                let want = (spot.depth - 0.6).clamp(0.2, 2.0);
                if f.deepest_m < want {
                    problems.push(format!("went only {:.2} m down", f.deepest_m));
                }
                if f.deepest_m > spot.depth + 0.3 {
                    problems.push(format!("went {:.2} m down, through the bed", f.deepest_m));
                }
                if f.under_m < 1.0 {
                    problems.push(format!("swam only {:.1} m under the water", f.under_m));
                }
                if f.rise_s == 0.0 {
                    problems.push(format!("did not come up in {RISE_LIMIT_S:.0} s"));
                }
                for want in ["dive_start", "dive_end"] {
                    if !f.events.iter().any(|e| e.starts_with(want)) {
                        problems.push(format!("no {want}"));
                    }
                }
            }
            Kind::Steep | Kind::Cave => {
                if f.exit_by == "NOT OUT" {
                    problems.push("did not get out of the water in 150 s".into());
                }
                if stuck > 0 {
                    problems.push("bank_stuck".into());
                }
            }
        }
        let flow = (spot.flow[0] * spot.flow[0] + spot.flow[1] * spot.flow[1]).sqrt();
        let mean_speed = f.speed_sum / f.speed_n.max(1) as f32;
        let _ = write!(
            a.report,
            "- **{}** #{} at ({:.0}, {:.0}), viscosity {:.2}, density {:.2}, flow {:.2} m/s: float error {:+.3} m, wet {:.2}",
            spot.kind.name(),
            spot.body,
            spot.x,
            spot.z,
            spot.viscosity,
            spot.density,
            flow,
            f.float_error_m,
            f.wet_after_float
        );
        match spot.kind {
            Kind::Tumble => {
                let _ = write!(a.report, ", state {} after {FLOAT_S:.0} s", f.end_state);
            }
            Kind::Dive => {
                let _ = write!(
                    a.report,
                    ", water {:.1} m deep, down to {:.1} m in {DIVE_DOWN_S:.0} s, {:.1} m along in {DIVE_ALONG_S:.0} s, up in {:.1} s",
                    spot.depth, f.deepest_m, f.under_m, f.rise_s
                );
            }
            Kind::River => {
                let _ = write!(
                    a.report,
                    ", drift {:.2} m/s, moved {:.1} m in 3 s, state {}",
                    (f.drift[0] * f.drift[0] + f.drift[1] * f.drift[1]).sqrt(),
                    f.moved_m,
                    f.end_state
                );
            }
            _ => {
                if spot.kind == Kind::Steep {
                    let _ = write!(
                        a.report,
                        ", shore slope {:.0} degrees",
                        spot.rise.atan().to_degrees()
                    );
                }
                let _ = write!(
                    a.report,
                    ", shore {:.0} m away, paddle speed {:.2} m/s, out after {:.0} s ({}), lowest stamina {:.2}, pull-ups {pulls}, grabs {grabs}, dry after {:.0} s",
                    spot.shore_m, mean_speed, f.exit_s, f.exit_by, f.stamina_min, f.min_wet_dry_s
                );
            }
        }
        if problems.is_empty() {
            a.report.push_str(" - ok\n");
        } else {
            a.failures += 1;
            let _ = writeln!(a.report, " - **FAIL: {}**", problems.join(", "));
        }
        bear.call(
            "set_test_input",
            &[Vector2::ZERO.to_variant(), false.to_variant()],
        );
        bear.call("set_test_dive", &[0.0f32.to_variant()]);
        a.spot_index += 1;
        if a.spot_index < a.spots.len() {
            self.begin_case(bear);
        } else {
            self.next_seed();
        }
    }

    fn next_seed(&mut self) {
        let Some(a) = &mut self.active else {
            return;
        };
        a.seed_index += 1;
        if a.seed_index >= a.seeds.len() {
            self.finish();
        } else {
            a.stage = Stage::Zone { requested: false };
        }
    }

    fn finish(&mut self) {
        let Some(a) = self.active.take() else {
            return;
        };
        godot_print!("BfSwimCheck: {}", a.report);
        godot_print!("BfSwimCheck: {} failure(s)", a.failures);
        if let Some(path) = &a.out {
            let _ = std::fs::write(path, &a.report);
        }
        if let Some(mut bear) = self.node(BEAR_GROUP) {
            bear.call("clear_test_input", &[]);
        }
        let code = i32::from(a.failures > 0);
        self.base().get_tree().quit_ex().exit_code(code).done();
    }
}

/// Finds the places to drop the bear: the deepest place of the largest
/// lake, of the thickest deep body and of the fastest deep river place,
/// all inside the smoke wall.
pub(crate) fn find_spots(terrain: &BfTerrain) -> Vec<Spot> {
    let Some(zone) = terrain.zone() else {
        return Vec::new();
    };
    let water = &zone.water;
    let near = |x: f32, z: f32| x * x + z * z < RADIUS_M * RADIUS_M;
    let mut out = Vec::new();
    let spot = |kind: Kind, body: u32, (x, z): (f32, f32)| -> Option<Spot> {
        let here = water.at(&zone.heights, x, z)?;
        if here.depth < 0.45 {
            return None;
        }
        let (shore, shore_m) = nearest_shore(terrain, x, z)?;
        Some(Spot {
            kind,
            body,
            x,
            z,
            level: here.level,
            viscosity: here.body.viscosity,
            density: here.body.density,
            flow: here.flow,
            shore,
            shore_m,
            rise: 0.0,
            depth: here.depth,
        })
    };
    if let Some(b) = water.largest_lake_within(RADIUS_M) {
        let at = water.world(b.deepest_sample.0, b.deepest_sample.1);
        out.extend(spot(Kind::Lake, b.number, at));
        out.extend(spot(Kind::Tumble, b.number, at));
    }
    out.extend(steep_spot(terrain));
    // The thickest body that is not a river, deep enough, near the centre.
    let thick = water
        .bodies
        .iter()
        .filter(|b| b.kind != bf_worldgen::water::WaterKind::River && b.viscosity >= 0.5)
        .filter(|b| b.max_depth_m >= 0.6)
        .filter(|b| {
            let (x, z) = water.world(b.deepest_sample.0, b.deepest_sample.1);
            near(x, z)
        })
        .max_by(|a, b| a.viscosity.total_cmp(&b.viscosity));
    if let Some(b) = thick {
        let at = water.world(b.deepest_sample.0, b.deepest_sample.1);
        out.extend(spot(Kind::Thick, b.number, at));
    }
    // The fastest river cell with deep water, with no drop of more than
    // 0.8 m in the next 16 m downstream (a fall would end the check).
    let calm = |first: &bf_worldgen::rivers::RiverCell| {
        let mut c = first;
        for _ in 0..8 {
            // The bear drifts for some metres: a river that ends in a lake
            // before that carries it into still water.
            let Some(next) = water.river_cells.get(c.next as usize) else {
                return false;
            };
            if first.level - next.level > 0.8 {
                return false;
            }
            c = next;
        }
        true
    };
    let river = water
        .river_cells
        .iter()
        .filter(|c| c.foam < 0.5 && calm(c))
        .filter_map(|c| {
            let at = (c.at[0], c.at[1]);
            let here = water.at(&zone.heights, at.0, at.1)?;
            (near(at.0, at.1) && here.depth >= 0.3).then_some((c, at))
        })
        .max_by(|a, b| {
            let speed = |c: &bf_worldgen::rivers::RiverCell| c.flow[0].hypot(c.flow[1]);
            speed(a.0).total_cmp(&speed(b.0))
        });
    if let Some((c, at)) = river {
        out.extend(spot(Kind::River, c.body, at));
    }
    out.extend(cave_spot(terrain));
    // The dives use the deep places of the lake and of the cave pool.
    let dives: Vec<Spot> = out
        .iter()
        .filter(|s| matches!(s.kind, Kind::Lake | Kind::Cave) && s.depth >= 1.0)
        .map(|s| Spot {
            kind: Kind::Dive,
            ..s.clone()
        })
        .collect();
    out.extend(dives);
    out
}

/// The deepest cell of the largest cave pool that is 0.6 m deep or more,
/// with the direction to its nearest low bank.
fn cave_spot(terrain: &BfTerrain) -> Option<Spot> {
    use bf_worldgen::cave_water::CaveWaterKind;
    let world = terrain.cave_world()?;
    let w = &world.water;
    let body = w
        .bodies
        .iter()
        .filter(|b| b.kind == CaveWaterKind::Pool && b.max_depth_m >= 0.6 && b.viscosity < 0.5)
        .max_by(|a, b| a.area_m2.total_cmp(&b.area_m2))?;
    let (c, cell) = body
        .cells
        .iter()
        .filter(|c| c.1.wet)
        .max_by(|a, b| (a.1.level - a.1.floor).total_cmp(&(b.1.level - b.1.floor)))?;
    let (x, z) = (c.0 as f32 * w.cell_m, c.1 as f32 * w.cell_m);
    // The nearest low bank: a dry ring cell with its floor just above the water.
    let bank = body
        .cells
        .iter()
        .filter(|c| !c.1.wet && c.1.floor.is_finite() && c.1.floor - body.level <= 0.28)
        .map(|(q, _)| {
            let (bx, bz) = (q.0 as f32 * w.cell_m, q.1 as f32 * w.cell_m);
            ((bx - x).hypot(bz - z), [bx - x, bz - z])
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    let d = bank.0.max(0.1);
    Some(Spot {
        kind: Kind::Cave,
        body: 10_000 + body.number,
        x,
        z,
        level: cell.level,
        viscosity: body.viscosity,
        density: body.density,
        flow: [0.0, 0.0],
        shore: [bank.1[0] / d, bank.1[1] / d],
        shore_m: d,
        rise: 0.0,
        depth: cell.level - cell.floor,
    })
}

/// The steepest shore of a lake or a pond near the centre, with 8 m of open
/// water of the same body in front of it. The spot is 3 m out in the water.
fn steep_spot(terrain: &BfTerrain) -> Option<Spot> {
    let zone = terrain.zone()?;
    let w = &zone.water;
    let n = w.size as i64;
    let mut best: Option<(f32, Spot)> = None;
    for body in &w.bodies {
        if body.kind == bf_worldgen::water::WaterKind::River {
            continue;
        }
        let (cx, cz) = w.world(body.deepest_sample.0, body.deepest_sample.1);
        if cx * cx + cz * cz > RADIUS_M * RADIUS_M || body.max_depth_m < 0.6 {
            continue;
        }
        let id = body.number as usize + 1;
        for z in (body.min.1 as i64 - 1).max(0)..=(body.max.1 as i64 + 1).min(n - 1) {
            for x in (body.min.0 as i64 - 1).max(0)..=(body.max.0 as i64 + 1).min(n - 1) {
                if w.owner[(z * n + x) as usize] != 0 {
                    continue;
                }
                let mut acc = [0.0f32, 0.0];
                for (dx, dz) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, nz) = (x + dx, z + dz);
                    if nx >= 0
                        && nz >= 0
                        && nx < n
                        && nz < n
                        && w.owner[(nz * n + nx) as usize] as usize == id
                    {
                        acc[0] += dx as f32;
                        acc[1] += dz as f32;
                    }
                }
                let len = acc[0].hypot(acc[1]);
                if len < 0.5 {
                    continue;
                }
                let out_dir = [acc[0] / len, acc[1] / len];
                let (wx, wz) = w.world(x as u32, z as u32);
                // The far end of a large lake can be in the smoke wall.
                if wx * wx + wz * wz > RADIUS_M * RADIUS_M {
                    continue;
                }
                let h0 = zone.heights.sample_world(wx, wz);
                let h1 = zone
                    .heights
                    .sample_world(wx - out_dir[0] * 3.0, wz - out_dir[1] * 3.0);
                let rise = ((h1 - h0) / 3.0).max(0.0);
                // 8 m of open water in front, deep enough to float.
                let open = [3.0, 5.5, 8.0].iter().all(|d| {
                    terrain
                        .water_at(wx + out_dir[0] * d, wz + out_dir[1] * d)
                        .is_some_and(|b| b.depth >= 0.3 && b.number == body.number)
                });
                if open && best.as_ref().is_none_or(|(r, _)| rise > *r) {
                    let (sx, sz) = (wx + out_dir[0] * 3.0, wz + out_dir[1] * 3.0);
                    if let Some(here) = w.at(&zone.heights, sx, sz) {
                        best = Some((
                            rise,
                            Spot {
                                kind: Kind::Steep,
                                body: body.number,
                                x: sx,
                                z: sz,
                                level: here.level,
                                viscosity: here.body.viscosity,
                                density: here.body.density,
                                flow: [0.0, 0.0],
                                shore: [-out_dir[0], -out_dir[1]],
                                shore_m: 3.0,
                                rise,
                                depth: here.depth,
                            },
                        ));
                    }
                }
            }
        }
    }
    best.map(|(_, s)| s).filter(|s| s.rise >= 0.3)
}

/// Finds the direction and the distance to the nearest place without
/// deep water, by 24 rays of 0.5 m steps.
fn nearest_shore(terrain: &BfTerrain, x: f32, z: f32) -> Option<([f32; 2], f32)> {
    let mut best: Option<([f32; 2], f32)> = None;
    for i in 0..24 {
        let a = i as f32 / 24.0 * std::f32::consts::TAU;
        let dir = [a.cos(), a.sin()];
        let mut d = 0.5;
        while d < 200.0 {
            let w = terrain.water_at(x + dir[0] * d, z + dir[1] * d);
            if w.is_none_or(|w| w.depth < 0.1) {
                if best.is_none_or(|b| d < b.1) {
                    best = Some((dir, d));
                }
                break;
            }
            d += 0.5;
        }
    }
    best
}

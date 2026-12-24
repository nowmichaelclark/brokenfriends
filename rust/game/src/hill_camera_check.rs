//! The hill camera check (Mikey, 2026-12-23: "when a steep hill is behind
//! the bear ... I can't bring the camera closer to the bear and look up").
//!
//! It puts the bear at places with something close behind it, points the
//! camera as a player does, and measures if the camera looks where the
//! player asked. The kinds of place:
//! - `slope`: the bear stands on a slope of 35 to 48 degrees.
//! - `foot`: the bear stands at the foot of a steep hill or a cliff.
//! - `rock`: the bear stands close to a rock form.
//! - `climb`: the bear hangs on a wall.
//! - `cave`: the bear stands at the wall of a cave chamber.
//! - `shore`: the bear stands on the shore of a lake.
//! - `swim`: the bear floats in a lake.
//!
//! At each place the camera stands on the side of the hill (`hill`), then
//! on the other three sides, and looks down, level and up. Then it turns
//! slowly from down to up on the side of the hill, to find jumps. The camera
//! probes (`camera_probe.rs`) count the clips. No window needed.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=hill-camera --bf-hillcam-seeds=1,7,42`
//!
//! `--bf-hillcam-kinds=slope,foot` (default all), `--bf-hillcam-places=N`
//! (default 3 of each kind), `--bf-hillcam-out=FILE` (Markdown),
//! `--bf-hillcam-shots=DIR` saves a picture of each view on the side of the
//! hill, and only those views (needs a window), `--bf-hillcam-limit=N` (default 0): more faults
//! than N fail the run (exit code 1). A fault is a view more than 3 degrees
//! from the asked one, or a camera in the ground, in a shape or in the bear.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::camera_probe::CameraProbe;
use crate::caves::{BfCaves, CAVES_GROUP};
use crate::follow_camera::{BfFollowCamera, FOLLOW_CAMERA_GROUP};
use crate::overlay::OVERLAY_GROUP;
use crate::playtest::camera::{CameraFound, CameraParams, ClipKind};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use bf_worldgen::caves::NodeKind;
use godot::classes::{INode, Os};
use godot::prelude::*;
use std::fmt::Write as _;

/// The places must be nearer to the centre than this, in metres.
const RADIUS_M: f32 = 600.0;
/// The pitches of the look, in degrees: positive looks up.
const LOOK_UP_DEG: [f32; 5] = [-30.0, 0.0, 20.0, 40.0, 60.0];
/// The sides of the camera around the bear: the hill first.
const SIDES: [(&str, f32); 4] = [
    ("hill", 0.0),
    ("open", 180.0),
    ("left", 90.0),
    ("right", -90.0),
];
/// The camera stays at each view this long, in seconds.
const STEP_S: f32 = 0.6;
/// The slow turn from down to up, in degrees per second.
const SWEEP_DEG_S: f32 = 40.0;
/// The bear settles this long at a place, in seconds.
const SETTLE_S: f32 = 1.5;
/// The bear pushes into the wall this long to grab it, in seconds.
const GRAB_S: f32 = 4.0;
/// The longest wait for the cave chunks at a place, in seconds.
const CHUNK_WAIT_S: f32 = 20.0;
/// A view that is further than this from the asked one is a fault, in degrees.
const LOOK_LIMIT_DEG: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Slope,
    Foot,
    Rock,
    Climb,
    Cave,
    Shore,
    Swim,
}

impl Kind {
    const ALL: [Kind; 7] = [
        Kind::Slope,
        Kind::Foot,
        Kind::Rock,
        Kind::Climb,
        Kind::Cave,
        Kind::Shore,
        Kind::Swim,
    ];

    fn name(self) -> &'static str {
        match self {
            Kind::Slope => "slope",
            Kind::Foot => "foot",
            Kind::Rock => "rock",
            Kind::Climb => "climb",
            Kind::Cave => "cave",
            Kind::Shore => "shore",
            Kind::Swim => "swim",
        }
    }
}

#[derive(Clone, Copy)]
struct Place {
    kind: Kind,
    /// The feet of the bear.
    at: Vector3,
    /// The yaw of the camera that puts it on the side of the hill.
    hill_yaw: f32,
}

enum Stage {
    Zone {
        requested: bool,
    },
    Settle {
        t: f32,
        wait: f32,
    },
    Look {
        step: usize,
        t: f32,
    },
    /// The slow turn, after the camera is back on the side of the hill (`wait`).
    Sweep {
        wait: f32,
        up_deg: f32,
        last: Option<Look>,
    },
}

/// The camera in one frame.
#[derive(Clone, Copy)]
struct Look {
    /// The camera relative to the feet of the bear.
    offset: Vector3,
    forward: Vector3,
}

#[derive(Default)]
struct PlaceCount {
    clips: [u32; 5],
    /// The views that are too far from the asked one.
    wrong: u32,
    /// The highest look up on the side of the hill, in degrees.
    highest_deg: f32,
    /// (asked, got, distance to the look point) on the side of the hill.
    hill: Vec<(f32, f32, f32)>,
    /// The largest jump of the camera in one frame of the slow turn.
    jump_m: f32,
    jump_deg: f32,
}

struct Active {
    seeds: Vec<i64>,
    seed_index: usize,
    kinds: Vec<Kind>,
    max_places: usize,
    places: Vec<Place>,
    place_index: usize,
    stage: Stage,
    count: PlaceCount,
    clock: f64,
    faults: u32,
    skipped: u32,
    limit: u32,
    /// For each kind: places, wrong views, clips, the lowest "highest look".
    totals: Vec<(Kind, u32, u32, u32, f32)>,
    report: String,
    out: Option<String>,
    shots: Option<String>,
}

/// The hill camera check.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfHillCameraCheck {
    pending: bool,
    active: Option<Active>,
    probe: Option<CameraProbe>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-hillcam-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

#[godot_api]
impl INode for BfHillCameraCheck {
    fn ready(&mut self) {
        self.pending = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=hill-camera");
        // It reads the camera after the camera moved in this frame.
        self.base_mut().set_process_priority(100);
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

impl BfHillCameraCheck {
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
        let kinds: Vec<Kind> = arg("kinds").map_or_else(
            || Kind::ALL.to_vec(),
            |s| {
                Kind::ALL
                    .into_iter()
                    .filter(|k| s.split(',').any(|w| w.trim() == k.name()))
                    .collect()
            },
        );
        godot_print!("BfHillCameraCheck: start, seeds {seeds:?}");
        if arg("shots").is_some() {
            // A clean picture.
            if let Some(mut node) = self.node(OVERLAY_GROUP) {
                node.set("visible", &false.to_variant());
            }
        }
        self.probe = Some(CameraProbe::new(CameraParams::default()));
        self.active = Some(Active {
            seeds,
            seed_index: 0,
            totals: kinds.iter().map(|k| (*k, 0, 0, 0, f32::INFINITY)).collect(),
            kinds,
            max_places: arg("places").and_then(|v| v.parse().ok()).unwrap_or(3),
            places: Vec::new(),
            place_index: 0,
            stage: Stage::Zone { requested: false },
            count: PlaceCount::default(),
            clock: 0.0,
            faults: 0,
            skipped: 0,
            limit: arg("limit").and_then(|v| v.parse().ok()).unwrap_or(0),
            report: String::from(
                "# Hill camera check\n\nThe camera stands on the side of the hill and looks \
                 at -30, 0, 20, 40 and 60 degrees (positive is up). \"Got\" is the look that \
                 the camera gave, with its distance from the look point.\n",
            ),
            out: arg("out"),
            shots: arg("shots"),
        });
    }

    fn step(&mut self, delta: f32) {
        let (Some(mut terrain), Some(mut bear), Some(caves), Some(camera)) = (
            self.node(TERRAIN_GROUP),
            self.node(BEAR_GROUP)
                .and_then(|c| c.try_cast::<BfBear>().ok()),
            self.node(CAVES_GROUP)
                .and_then(|c| c.try_cast::<BfCaves>().ok()),
            self.node(FOLLOW_CAMERA_GROUP)
                .and_then(|c| c.try_cast::<BfFollowCamera>().ok()),
        ) else {
            self.finish();
            return;
        };
        let tree = self.base().get_tree();
        let generating = terrain.call("is_generating", &[]).booleanize();
        let current_seed = terrain.call("current_seed", &[]).to::<i64>();
        if self
            .active
            .as_ref()
            .is_some_and(|a| a.seed_index >= a.seeds.len())
        {
            self.finish();
            return;
        }
        let Some(a) = &mut self.active else {
            return;
        };
        a.clock += f64::from(delta);
        let place = a.places.get(a.place_index).copied();
        // The player cannot look past the limits of the camera.
        let lowest = camera.get("min_pitch_degrees").to::<f32>();
        let highest = camera.get("max_pitch_degrees").to::<f32>();
        let look_height = camera.get("look_height").to::<f32>();
        let feet = bear.get_global_position();
        let transform = camera.get_global_transform();
        let look = Look {
            offset: transform.origin - feet,
            forward: -transform.basis.col_c(),
        };
        let set_look = |yaw: f32, up_deg: f32| {
            let pitch = (-up_deg).clamp(lowest, highest).to_radians();
            camera.clone().bind_mut().set_look(yaw, pitch);
        };
        match &mut a.stage {
            Stage::Zone { requested } => {
                let seed = a.seeds[a.seed_index];
                if !generating && current_seed == seed && *requested {
                    a.places = terrain
                        .clone()
                        .try_cast::<BfTerrain>()
                        .ok()
                        .map(|t| find_places(&t.bind(), &a.kinds, a.max_places, seed))
                        .unwrap_or_default();
                    let _ = writeln!(a.report, "\n## Seed {seed}\n");
                    a.place_index = 0;
                    Self::begin_place(a, &mut bear);
                } else if !generating && !*requested {
                    *requested = true;
                    if current_seed != seed {
                        terrain.call("make_zone", &[seed.to_variant()]);
                    }
                }
            }
            Stage::Settle { t, wait } => {
                let Some(place) = place else {
                    return;
                };
                set_look(place.hill_yaw, -20.0);
                let s = caves.bind().stats();
                let busy = s.queue > 0 || s.jobs > 0;
                if busy && *wait < CHUNK_WAIT_S {
                    *wait += delta;
                    return;
                }
                *t += delta;
                let mut end = SETTLE_S;
                if place.kind == Kind::Climb {
                    end += GRAB_S;
                    // Into the wall, then hang.
                    let on = bear.bind().is_climbing();
                    let push = Vector2::new(place.hill_yaw.sin(), place.hill_yaw.cos());
                    let wish = if *t < GRAB_S { push } else { Vector2::ZERO };
                    bear.bind_mut().set_test_input(wish, false);
                    if *t >= GRAB_S + 0.2 && !on {
                        a.skipped += 1;
                        let _ = writeln!(a.report, "- climb: no grab, skipped");
                        Self::next_place(a, &mut bear);
                        return;
                    }
                }
                if *t >= end {
                    a.count = PlaceCount {
                        highest_deg: -90.0,
                        ..Default::default()
                    };
                    a.stage = Stage::Look { step: 0, t: 0.0 };
                }
            }
            Stage::Look { step, t } => {
                let Some(place) = place else {
                    return;
                };
                let views = SIDES.len() * LOOK_UP_DEG.len();
                let (side, turn) = SIDES[*step / LOOK_UP_DEG.len()];
                let up = LOOK_UP_DEG[*step % LOOK_UP_DEG.len()];
                let yaw = place.hill_yaw + turn.to_radians();
                *t += delta;
                if *t >= STEP_S {
                    let got = look.forward.y.clamp(-1.0, 1.0).asin().to_degrees();
                    let p = (-up).to_radians();
                    let asked = Vector3::new(-yaw.sin() * p.cos(), -p.sin(), -yaw.cos() * p.cos());
                    let off = asked.angle_to(look.forward).to_degrees();
                    let wrong = off > LOOK_LIMIT_DEG;
                    a.count.wrong += u32::from(wrong);
                    if side == "hill" {
                        let far = (look.offset - Vector3::new(0.0, look_height, 0.0)).length();
                        a.count.hill.push((up, got, far));
                        a.count.highest_deg = a.count.highest_deg.max(got);
                        if let Some(dir) = &a.shots {
                            let name = format!(
                                "{dir}/{}-{}-{}-{up:+03.0}.png",
                                a.seeds[a.seed_index],
                                place.kind.name(),
                                a.place_index
                            );
                            if let Some(image) = tree
                                .get_root()
                                .get_texture()
                                .and_then(|texture| texture.get_image())
                            {
                                let _ = image.save_png(&GString::from(name.as_str()));
                            }
                        }
                    }
                    *t = 0.0;
                    *step += 1;
                    // Pictures are slow: only the side of the hill.
                    if a.shots.is_some() && *step >= LOOK_UP_DEG.len() {
                        Self::end_place(a, place);
                        Self::next_place(a, &mut bear);
                        return;
                    }
                    if *step >= views {
                        a.stage = Stage::Sweep {
                            wait: 1.0,
                            up_deg: LOOK_UP_DEG[0],
                            last: None,
                        };
                        set_look(place.hill_yaw, LOOK_UP_DEG[0]);
                        return;
                    }
                }
                let (_, turn) = SIDES[*step / LOOK_UP_DEG.len()];
                let up = LOOK_UP_DEG[*step % LOOK_UP_DEG.len()];
                set_look(place.hill_yaw + turn.to_radians(), up);
                Self::count_clips(&mut self.probe, a, &tree);
            }
            Stage::Sweep { wait, up_deg, last } => {
                let Some(place) = place else {
                    return;
                };
                if *wait > 0.0 {
                    *wait -= delta;
                    set_look(place.hill_yaw, LOOK_UP_DEG[0]);
                    return;
                }
                if let Some(l) = *last {
                    let asked = SWEEP_DEG_S * delta;
                    a.count.jump_m = a.count.jump_m.max((look.offset - l.offset).length());
                    let turned = l.forward.angle_to(look.forward).to_degrees();
                    a.count.jump_deg = a.count.jump_deg.max(turned - asked);
                }
                *last = Some(look);
                *up_deg += SWEEP_DEG_S * delta;
                set_look(place.hill_yaw, *up_deg);
                let over = *up_deg >= LOOK_UP_DEG[LOOK_UP_DEG.len() - 1];
                Self::count_clips(&mut self.probe, a, &tree);
                if over {
                    Self::end_place(a, place);
                    Self::next_place(a, &mut bear);
                }
            }
        }
    }

    fn count_clips(probe: &mut Option<CameraProbe>, a: &mut Active, tree: &Gd<SceneTree>) {
        let Some(probe) = probe.as_mut() else {
            return;
        };
        for f in probe.check(tree, a.clock, false, 0.02) {
            if let CameraFound::Start { kind, what, .. } = f {
                let i = ClipKind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
                a.count.clips[i] += 1;
                godot_print!("BfHillCameraCheck: clip {} {what}", kind.name());
            }
        }
    }

    fn begin_place(a: &mut Active, bear: &mut Gd<BfBear>) {
        let Some(p) = a.places.get(a.place_index).copied() else {
            a.seed_index += 1;
            a.stage = Stage::Zone { requested: false };
            return;
        };
        let mut b = bear.bind_mut();
        // The mesh of a cave can be higher than its field: drop the bear.
        let drop = if p.kind == Kind::Cave { 0.5 } else { 0.1 };
        b.go_to(p.at + Vector3::new(0.0, drop, 0.0));
        b.set_test_input(Vector2::ZERO, false);
        a.stage = Stage::Settle { t: 0.0, wait: 0.0 };
    }

    fn next_place(a: &mut Active, bear: &mut Gd<BfBear>) {
        a.place_index += 1;
        Self::begin_place(a, bear);
    }

    fn end_place(a: &mut Active, p: Place) {
        let c = &a.count;
        // `blocked` (a thing on the line) is told, but is no fault here.
        let clips = c.clips[0] + c.clips[1] + c.clips[2] + c.clips[4];
        a.faults += c.wrong + clips;
        if let Some(t) = a.totals.iter_mut().find(|t| t.0 == p.kind) {
            t.1 += 1;
            t.2 += c.wrong;
            t.3 += clips;
            t.4 = t.4.min(c.highest_deg);
        }
        let views: Vec<String> = c
            .hill
            .iter()
            .map(|(asked, got, far)| format!("{asked:.0}: {got:.0} at {far:.2} m"))
            .collect();
        let parts: Vec<String> = ClipKind::ALL
            .iter()
            .zip(c.clips)
            .filter(|(_, n)| *n > 0)
            .map(|(k, n)| format!("{} {n}", k.name()))
            .collect();
        let line = format!(
            "- {} at ({:.1}, {:.1}, {:.1}), camera yaw {:.0}: {}; wrong views {} of 20; clips: {}; \
             slow turn: largest jump {:.2} m and {:.1} degrees in a frame",
            p.kind.name(),
            p.at.x,
            p.at.y,
            p.at.z,
            p.hill_yaw.to_degrees(),
            views.join(", "),
            c.wrong,
            if parts.is_empty() {
                "none".to_string()
            } else {
                parts.join(", ")
            },
            c.jump_m,
            c.jump_deg
        );
        godot_print!("BfHillCameraCheck: {line}");
        let _ = writeln!(a.report, "{line}");
    }

    fn finish(&mut self) {
        let Some(a) = self.active.take() else {
            return;
        };
        let mut report = a.report;
        let fail = a.faults > a.limit;
        let _ = writeln!(
            report,
            "\n| Place | Places | Wrong views | Clips | Highest look up with the hill behind (worst place) |\n|---|---|---|---|---|"
        );
        for (kind, places, wrong, clips, highest) in &a.totals {
            let best = if highest.is_finite() {
                format!("{highest:.0} of 60 degrees")
            } else {
                "–".into()
            };
            let _ = writeln!(
                report,
                "| {} | {places} | {wrong} of {} | {clips} | {best} |",
                kind.name(),
                places * 20
            );
        }
        let _ = writeln!(
            report,
            "\nIn all: {} faults (limit {}), {} places skipped. {}",
            a.faults,
            a.limit,
            a.skipped,
            if fail { "**FAIL**" } else { "ok" }
        );
        godot_print!("BfHillCameraCheck: {report}");
        if let Some(path) = &a.out {
            let _ = std::fs::write(path, &report);
        }
        if let Some(mut bear) = self.node(BEAR_GROUP) {
            bear.call("clear_test_input", &[]);
        }
        self.base()
            .get_tree()
            .quit_ex()
            .exit_code(i32::from(fail))
            .done();
    }
}

/// A small random source with a seed: the places are the same in each run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    fn at(&mut self) -> (f32, f32) {
        (
            (self.next() * 2.0 - 1.0) * RADIUS_M,
            (self.next() * 2.0 - 1.0) * RADIUS_M,
        )
    }
}

/// The yaw of a camera that stands in the direction (x, z) from the bear.
fn yaw_of(x: f32, z: f32) -> f32 {
    x.atan2(z)
}

fn find_places(t: &BfTerrain, kinds: &[Kind], max: usize, seed: i64) -> Vec<Place> {
    let mut all = Vec::new();
    for &kind in kinds {
        let mut rng = Rng(seed as u64 ^ ((kind as u64) << 32));
        let mut found: Vec<Place> = Vec::new();
        if kind == Kind::Cave {
            found = cave_walls(t, max);
        } else {
            for _ in 0..60_000 {
                if found.len() >= max {
                    break;
                }
                let (x, z) = if kind == Kind::Rock {
                    let Some(p) = by_a_rock(t, &mut rng) else {
                        break;
                    };
                    p
                } else {
                    rng.at()
                };
                if let Some(p) = place_at(t, kind, x, z) {
                    found.push(p);
                }
            }
        }
        godot_print!("BfHillCameraCheck: {} {} places", found.len(), kind.name());
        all.extend(found);
    }
    all
}

/// A random point on the ground 0.1 to 0.6 m from the face of a rock form.
fn by_a_rock(t: &BfTerrain, rng: &mut Rng) -> Option<(f32, f32)> {
    let forms = &t.rocks()?.forms;
    if forms.is_empty() {
        return None;
    }
    let f = &forms[((rng.next() * forms.len() as f32) as usize).min(forms.len() - 1)];
    let turn = rng.next() * std::f32::consts::TAU;
    let r = f.reach_m * (0.6 + 0.5 * rng.next());
    Some((f.origin[0] + turn.cos() * r, f.origin[2] + turn.sin() * r))
}

fn place_at(t: &BfTerrain, kind: Kind, x: f32, z: f32) -> Option<Place> {
    let h = t.height_at(x, z);
    if x.hypot(z) > RADIUS_M || t.near_cave(x, h, z) {
        return None;
    }
    let level = t.water_level_at(x, z);
    let wet = level.is_finite() && level > h;
    let e = 0.6;
    let gx = (t.height_at(x + e, z) - t.height_at(x - e, z)) / (2.0 * e);
    let gz = (t.height_at(x, z + e) - t.height_at(x, z - e)) / (2.0 * e);
    let slope = gx.hypot(gz).atan().to_degrees();
    let at = Vector3::new(x, h, z);
    let uphill = yaw_of(gx, gz);
    let place = |hill_yaw: f32| Some(Place { kind, at, hill_yaw });
    // Each kind but a swim is on dry ground.
    if (kind == Kind::Swim) != wet {
        return None;
    }
    match kind {
        Kind::Slope => (35.0..48.0).contains(&slope).then(|| place(uphill))?,
        Kind::Foot | Kind::Climb => {
            // Nearly flat here, and a steep hill in one direction.
            if slope > 40.0 {
                return None;
            }
            (0..16).find_map(|i| {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                let rise =
                    |d: f32| t.height_at(x + a.sin() * d, z + a.cos() * d) - t.height_at(x, z);
                let steep = rise(1.5) - rise(0.5) > 1.7 && rise(2.5) - rise(1.5) > 1.7;
                (steep && rise(0.25) < 0.15).then(|| place(a))?
            })
        }
        Kind::Rock => {
            let forms = &t.rocks()?.forms;
            if slope > 25.0 {
                return None;
            }
            let (_, yaw) = forms
                .iter()
                .map(|f| (f.origin[0] - x, f.origin[2] - z, f.reach_m))
                .filter(|(dx, dz, r)| dx.hypot(*dz) < r * 1.2)
                .map(|(dx, dz, _)| (dx.hypot(dz), yaw_of(dx, dz)))
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            // The face of the rock is close on that side, and not here.
            let face = rock_distance(t, [x, h + 0.3, z], yaw)?;
            (0.2..0.7).contains(&face).then(|| place(yaw))?
        }
        Kind::Shore => {
            if slope > 30.0 {
                return None;
            }
            (0..16).find_map(|i| {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                let (wx, wz) = (x + a.sin() * 0.6, z + a.cos() * 0.6);
                let level = t.water_level_at(wx, wz);
                (level.is_finite() && level > t.height_at(wx, wz) + 0.1).then(|| place(a))?
            })
        }
        Kind::Swim => (level - h > 1.5).then(|| place(uphill))?,
        Kind::Cave => None,
    }
}

/// The distance from a point to the first rock form in the direction of
/// `yaw`, from the shape field (the far rocks have no collision). `None`
/// if the point is in a rock or no rock is within 2 m.
fn rock_distance(t: &BfTerrain, at: [f32; 3], yaw: f32) -> Option<f32> {
    let rocks = t.rocks()?;
    let look = &rocks.style.look;
    let shape = |d: f32| {
        let w = [at[0] + yaw.sin() * d, at[1], at[2] + yaw.cos() * d];
        rocks
            .forms
            .iter()
            .filter(|f| (f.origin[0] - w[0]).hypot(f.origin[2] - w[2]) < f.reach_m + 3.0)
            .map(|f| f.shape(look, w, 0.1))
            .fold(f32::INFINITY, f32::min)
    };
    if shape(0.0) < 0.05 {
        return None;
    }
    (1..40).map(|i| i as f32 * 0.05).find(|&d| shape(d) < 0.0)
}

/// Places at the walls of the widest chambers near the centre.
fn cave_walls(t: &BfTerrain, max: usize) -> Vec<Place> {
    let Some(world) = t.cave_world() else {
        return Vec::new();
    };
    let mut chambers: Vec<(f32, [f32; 3])> = world
        .caves
        .systems
        .iter()
        .flat_map(|s| s.nodes.iter())
        .filter(|n| n.kind == NodeKind::Chamber)
        .filter(|n| n.pos[0].hypot(n.pos[2]) < RADIUS_M)
        .map(|n| (n.radius_m, [n.pos[0], n.floor_y, n.pos[2]]))
        .collect();
    chambers.sort_by(|a, b| b.0.total_cmp(&a.0));
    chambers
        .into_iter()
        .filter_map(|(radius, p)| {
            let from = Vector3::new(p[0], t.floor_at(p[0], p[1] + 2.0, p[2]) + 0.6, p[2]);
            // Walk to the wall over the floor, in the first direction that works.
            (0..8).find_map(|i| {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let dir = Vector3::new(a.sin(), 0.0, a.cos());
                let mut at = from;
                for _ in 0..((radius * 6.0) as usize).max(20) {
                    if t.cave_ray(at, dir, 0.7) < 0.7 {
                        let feet = Vector3::new(at.x, t.floor_at(at.x, at.y, at.z), at.z);
                        let flat = (feet.y + 0.6 - at.y).abs() < 0.3;
                        return flat.then_some(Place {
                            kind: Kind::Cave,
                            at: feet,
                            hill_yaw: a,
                        });
                    }
                    at += dir * 0.3;
                    at.y = t.floor_at(at.x, at.y, at.z) + 0.6;
                }
                None
            })
        })
        .take(max)
        .collect()
}

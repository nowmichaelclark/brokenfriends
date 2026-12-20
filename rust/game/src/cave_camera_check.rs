//! The cave camera check (2026-12-20, `tools/README.md`): the follow
//! camera in the large chambers of the caves. Mikey's play of seed 2
//! found the camera in the cave rock about 60 times, and the deep-cave
//! cut on and off about 30 times in 70 s. The autoplay tour does not go
//! into caves (S-171), so no tool saw it.
//!
//! For each seed, the bear stands on the floor of the widest chambers
//! near the centre. At each place the camera turns once around the bear
//! at three pitches. The camera probes of the recorder (`camera_probe.rs`)
//! count the clips, and the check counts the changes of the deep-cave
//! cut. No window needed.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=cave-camera --bf-cavecam-seeds=2,1,7,42`
//!
//! `--bf-cavecam-places=N` (default 4) chambers for each seed;
//! `--bf-cavecam-at=X,Y,Z;X,Y,Z` adds places of the bear (the floor under
//! each point), for example the places of a play;
//! `--bf-cavecam-out=FILE` writes the report (Markdown);
//! `--bf-cavecam-limit=N` (default 0) fails the run if there are more
//! clips of the camera in rock (`below_ground`, `near_plane`, `in_shape`)
//! than N in all. The cut changes are told, with no limit.

use crate::bear::BEAR_GROUP;
use crate::camera_probe::CameraProbe;
use crate::caves::{BfCaves, CAVES_GROUP};
use crate::follow_camera::{BfFollowCamera, FOLLOW_CAMERA_GROUP};
use crate::playtest::camera::{CameraFound, CameraParams, ClipKind};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use bf_worldgen::caves::NodeKind;
use godot::classes::{INode, Os};
use godot::prelude::*;
use std::fmt::Write as _;

/// The chambers must be nearer to the centre than this, in metres.
const RADIUS_M: f32 = 600.0;
/// The bear settles this long at a place before the camera turns, in
/// seconds (after the cave chunks near it are built).
const SETTLE_S: f32 = 1.0;
/// The camera turns in this many steps around the bear.
const YAW_STEPS: u32 = 24;
/// The pitches of the turns, in degrees.
const PITCHES_DEG: [f32; 3] = [-20.0, 10.0, 45.0];
/// The camera stays at each step this long, in seconds.
const STEP_S: f32 = 0.2;
/// The longest wait for the cave chunks at a place, in seconds.
const CHUNK_WAIT_S: f32 = 20.0;

enum Stage {
    Zone {
        requested: bool,
    },
    /// The bear is at a place: wait for the cave chunks (`wait`), then
    /// settle (`t`).
    Settle {
        t: f32,
        wait: f32,
    },
    /// The camera turns: `step` counts the yaw and pitch steps.
    Turn {
        step: u32,
        t: f32,
    },
}

#[derive(Default)]
struct PlaceCount {
    clips: [u32; 5],
    cut_changes: u32,
    cut_at_start: bool,
    /// The pipeline compiles from the arrival of the bear to the end.
    compiles: u32,
    /// The longest frame from the arrival to the end, in milliseconds.
    max_frame_ms: f32,
}

struct Active {
    seeds: Vec<i64>,
    seed_index: usize,
    places: Vec<Vector3>,
    place_index: usize,
    max_places: usize,
    stage: Stage,
    count: PlaceCount,
    clock: f64,
    cut_was: bool,
    compiles_at_arrival: u32,
    compiles_seen: u32,
    max_frame_ms: f32,
    rock_clips: u32,
    cut_changes: u32,
    limit: u32,
    report: String,
    out: Option<String>,
}

/// The cave camera check.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfCaveCameraCheck {
    pending: bool,
    active: Option<Active>,
    probe: Option<CameraProbe>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-cavecam-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

#[godot_api]
impl INode for BfCaveCameraCheck {
    fn ready(&mut self) {
        self.pending = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=cave-camera");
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

impl BfCaveCameraCheck {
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
            .unwrap_or_else(|| vec![2, 1, 7, 42]);
        godot_print!("BfCaveCameraCheck: start, seeds {seeds:?}");
        self.probe = Some(CameraProbe::new(CameraParams::default()));
        self.active = Some(Active {
            seeds,
            seed_index: 0,
            places: Vec::new(),
            place_index: 0,
            max_places: arg("places").and_then(|v| v.parse().ok()).unwrap_or(4),
            stage: Stage::Zone { requested: false },
            count: PlaceCount::default(),
            clock: 0.0,
            cut_was: false,
            compiles_at_arrival: 0,
            compiles_seen: 0,
            max_frame_ms: 0.0,
            rock_clips: 0,
            cut_changes: 0,
            limit: arg("limit").and_then(|v| v.parse().ok()).unwrap_or(0),
            report: String::from(
                "# Cave camera check\n\nThe camera turns once around the bear at the pitches \
                 -20, 10 and 45 degrees, on the floor of the widest chambers near the centre.\n",
            ),
            out: arg("out"),
        });
    }

    fn step(&mut self, delta: f32) {
        let (Some(mut terrain), Some(mut bear), Some(caves), Some(camera)) = (
            self.node(TERRAIN_GROUP),
            self.node(BEAR_GROUP),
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
        if self.active.as_ref().is_some_and(Active::done) {
            self.finish();
            return;
        }
        let Some(a) = &mut self.active else {
            return;
        };
        a.clock += f64::from(delta);
        if !matches!(a.stage, Stage::Zone { .. }) {
            a.max_frame_ms = a.max_frame_ms.max(delta * 1000.0);
            let now = crate::recorder::pipeline_compiles();
            if now != a.compiles_seen {
                godot_print!(
                    "BfCaveCameraCheck: {} pipeline compiles at {:.2} s {:?}",
                    now - a.compiles_seen,
                    a.clock,
                    crate::recorder::pipeline_compiles_by_kind()
                );
                a.compiles_seen = now;
            }
        }
        match &mut a.stage {
            Stage::Zone { requested } => {
                let seed = a.seeds[a.seed_index];
                if !generating && current_seed == seed && *requested {
                    a.places = terrain
                        .clone()
                        .try_cast::<BfTerrain>()
                        .ok()
                        .map(|t| {
                            let t = t.bind();
                            let mut v = given_places(&t);
                            v.extend(chamber_places(&t, a.max_places));
                            v
                        })
                        .unwrap_or_default();
                    let _ = writeln!(a.report, "\n## Seed {seed}\n");
                    if a.places.is_empty() {
                        let _ = writeln!(a.report, "- no chamber near the centre");
                    }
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
                let s = caves.bind().stats();
                let busy = s.queue > 0 || s.jobs > 0;
                // The settle time starts when the chunks are there.
                if busy && *wait < CHUNK_WAIT_S {
                    *wait += delta;
                } else {
                    *t += delta;
                }
                if *t >= SETTLE_S {
                    a.stage = Stage::Turn { step: 0, t: 0.0 };
                    a.count = PlaceCount::default();
                    a.cut_was = caves.bind().is_cut_on();
                    a.count.cut_at_start = a.cut_was;
                }
            }
            Stage::Turn { step, t } => {
                let total = YAW_STEPS * PITCHES_DEG.len() as u32;
                let yaw = (*step % YAW_STEPS) as f32 / YAW_STEPS as f32 * std::f32::consts::TAU;
                let pitch = PITCHES_DEG[(*step / YAW_STEPS) as usize % PITCHES_DEG.len()];
                let mut cam = camera.clone();
                cam.bind_mut().set_look(yaw, pitch.to_radians());
                *t += delta;
                if *t >= STEP_S {
                    *t = 0.0;
                    *step += 1;
                }
                let cut = caves.bind().is_cut_on();
                if cut != a.cut_was {
                    a.count.cut_changes += 1;
                    a.cut_was = cut;
                }
                if let Some(probe) = self.probe.as_mut() {
                    for f in probe.check(&tree, a.clock, false, 0.02) {
                        if let CameraFound::Start { kind, .. } = f {
                            let i = ClipKind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
                            a.count.clips[i] += 1;
                        }
                    }
                }
                if *step >= total {
                    Self::end_place(a, &mut bear);
                }
            }
        }
    }

    fn begin_place(a: &mut Active, bear: &mut Gd<Node>) {
        let Some(p) = a.places.get(a.place_index).copied() else {
            Self::next_seed(a);
            return;
        };
        bear.call("go_to", &[(p + Vector3::new(0.0, 0.3, 0.0)).to_variant()]);
        bear.call(
            "set_test_input",
            &[Vector2::ZERO.to_variant(), false.to_variant()],
        );
        a.stage = Stage::Settle { t: 0.0, wait: 0.0 };
        a.compiles_at_arrival = crate::recorder::pipeline_compiles();
        a.compiles_seen = a.compiles_at_arrival;
        godot_print!(
            "BfCaveCameraCheck: at arrival, compiles by kind {:?}",
            crate::recorder::pipeline_compiles_by_kind()
        );
        a.max_frame_ms = 0.0;
    }

    fn end_place(a: &mut Active, bear: &mut Gd<Node>) {
        let p = a.places[a.place_index];
        a.count.compiles = crate::recorder::pipeline_compiles() - a.compiles_at_arrival;
        godot_print!(
            "BfCaveCameraCheck: compiles by kind (canvas, mesh, surface, draw, specialization) now {:?}",
            crate::recorder::pipeline_compiles_by_kind()
        );
        a.count.max_frame_ms = a.max_frame_ms;
        let c = &a.count;
        let rock = c.clips[0] + c.clips[1] + c.clips[2];
        a.rock_clips += rock;
        a.cut_changes += c.cut_changes;
        let parts: Vec<String> = ClipKind::ALL
            .iter()
            .zip(c.clips)
            .map(|(k, n)| format!("{} {n}", k.name()))
            .collect();
        let _ = writeln!(
            a.report,
            "- chamber at ({:.0}, {:.0}, {:.0}): {}; cut {} at the start, {} changes; \
             {} pipeline compiles, longest frame {:.0} ms",
            p.x,
            p.y,
            p.z,
            parts.join(", "),
            if c.cut_at_start { "on" } else { "off" },
            c.cut_changes,
            c.compiles,
            c.max_frame_ms
        );
        a.place_index += 1;
        Self::begin_place(a, bear);
    }

    fn next_seed(a: &mut Active) {
        a.seed_index += 1;
        a.stage = Stage::Zone { requested: false };
    }

    fn finish(&mut self) {
        let Some(a) = self.active.take() else {
            return;
        };
        let mut report = a.report;
        let fail = a.rock_clips > a.limit;
        let _ = writeln!(
            report,
            "\nIn all: {} clips of the camera in rock (limit {}), {} cut changes. {}",
            a.rock_clips,
            a.limit,
            a.cut_changes,
            if fail { "**FAIL**" } else { "ok" }
        );
        godot_print!("BfCaveCameraCheck: {report}");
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

impl Active {
    fn done(&self) -> bool {
        self.seed_index >= self.seeds.len()
    }
}

/// The floor points of the widest chambers near the centre, widest
/// first, at most `max`.
fn chamber_places(terrain: &BfTerrain, max: usize) -> Vec<Vector3> {
    let Some(world) = terrain.cave_world() else {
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
        .take(max)
        .map(|(_, p)| {
            let floor = terrain.floor_at(p[0], p[1] + 2.0, p[2]);
            Vector3::new(p[0], floor, p[2])
        })
        .collect()
}

/// The places of `--bf-cavecam-at`: the floor under each point.
fn given_places(terrain: &BfTerrain) -> Vec<Vector3> {
    arg("at")
        .map(|s| {
            s.split(';')
                .filter_map(|p| {
                    let v: Vec<f32> = p.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    (v.len() == 3).then(|| {
                        let floor = terrain.floor_at(v[0], v[1] + 0.5, v[2]);
                        Vector3::new(v[0], floor, v[2])
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

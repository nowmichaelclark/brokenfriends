//! The mouth check (S-187, `tools/README.md`): tests the dev menu line
//! "go to the nearest cave mouth". For each seed, the bear is dropped
//! into the largest lake (if the seed has one) and floats, then the line
//! runs. The bear must stand on dry ground in front of a mouth, and not
//! swim. The wet fur must stay. With the caves off, the line must do
//! nothing. No window needed.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=mouth-check --bf-mouth-seeds=1,7,42`
//!
//! `--bf-mouth-out=FILE` writes the report (Markdown). The exit code is 1
//! if a check fails.

use crate::bear::BEAR_GROUP;
use crate::caves::CAVES_GROUP;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::{INode, Os};
use godot::prelude::*;
use std::fmt::Write as _;

/// The lake must be nearer to the centre than this, in metres.
const RADIUS_M: f32 = 580.0;
/// The bear must float in the lake within this time, in seconds.
const SWIM_WAIT_S: f32 = 8.0;
/// The time that the bear settles after the line, in seconds.
const SETTLE_S: f32 = 2.5;
/// The bear lands at most this far from the mouth, in metres.
const MAX_FROM_MOUTH_M: f32 = 32.0;
/// The bear stands at most this far from the ground, in metres.
const MAX_ABOVE_GROUND_M: f32 = 0.5;

enum Stage {
    Zone {
        requested: bool,
    },
    /// Wait until the bear floats in the lake.
    Swim {
        t: f32,
    },
    /// The line ran: let the bear settle.
    Settle {
        t: f32,
        wet_before: f32,
        mouth: Vector3,
    },
}

struct Active {
    seeds: Vec<i64>,
    seed_index: usize,
    stage: Stage,
    /// The lake drop place (x, level, z) of this zone, if it has one.
    lake: Option<Vector3>,
    swam: bool,
    report: String,
    failures: u32,
    out: Option<String>,
}

/// The mouth check test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfMouthCheck {
    pending: bool,
    active: Option<Active>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-mouth-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

#[godot_api]
impl INode for BfMouthCheck {
    fn ready(&mut self) {
        self.pending = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=mouth-check");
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

impl BfMouthCheck {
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
        godot_print!("BfMouthCheck: start, seeds {seeds:?}");
        self.active = Some(Active {
            seeds,
            seed_index: 0,
            stage: Stage::Zone { requested: false },
            lake: None,
            swam: false,
            report: String::from("# Mouth check\n"),
            failures: 0,
            out: arg("out"),
        });
    }

    fn step(&mut self, delta: f32) {
        let (Some(mut terrain), Some(mut bear), Some(mut caves)) = (
            self.node(TERRAIN_GROUP),
            self.node(BEAR_GROUP),
            self.node(CAVES_GROUP),
        ) else {
            self.finish();
            return;
        };
        let generating = terrain.call("is_generating", &[]).booleanize();
        let current_seed = terrain.call("current_seed", &[]).to::<i64>();
        let Some(a) = &mut self.active else {
            return;
        };
        let state = bear.call("recorder_state", &[]).to::<VarDictionary>();
        let state_name = state
            .get("state")
            .map(|v| v.to_string())
            .unwrap_or_default();
        let pos = state
            .get("pos")
            .and_then(|v| v.try_to::<Vector3>().ok())
            .unwrap_or_default();
        let wet = state
            .get("wet")
            .and_then(|v| v.try_to::<f32>().ok())
            .unwrap_or(0.0);
        match &mut a.stage {
            Stage::Zone { requested } => {
                let seed = a.seeds[a.seed_index];
                if !generating && current_seed == seed && *requested {
                    let _ = writeln!(a.report, "\n## Seed {seed}\n");
                    a.lake = terrain
                        .clone()
                        .try_cast::<BfTerrain>()
                        .ok()
                        .and_then(|t| lake_spot(&t.bind()));
                    a.swam = false;
                    if let Some(l) = a.lake {
                        bear.call("go_to", &[Vector3::new(l.x, l.y + 0.5, l.z).to_variant()]);
                        bear.call("make_wet", &[1.0_f32.to_variant()]);
                        bear.call(
                            "set_test_input",
                            &[Vector2::ZERO.to_variant(), false.to_variant()],
                        );
                    } else {
                        let _ = writeln!(
                            a.report,
                            "- no lake near the centre: the swim is not tested"
                        );
                    }
                    a.stage = Stage::Swim { t: 0.0 };
                } else if !generating && !*requested {
                    *requested = true;
                    if current_seed != seed {
                        terrain.call("make_zone", &[seed.to_variant()]);
                    }
                }
            }
            Stage::Swim { t } => {
                *t += delta;
                let swimming = state_name == "swim";
                a.swam |= swimming;
                let done = a.lake.is_none() || swimming || *t > SWIM_WAIT_S;
                if !done || caves.call("mouth_count", &[]).to::<i64>() == 0 && *t < 1.0 {
                    return;
                }
                let seed = a.seeds[a.seed_index];
                let mouths = caves.call("mouth_count", &[]).to::<i64>();
                let _ = writeln!(a.report, "- mouths in the zone: {mouths}");
                // With the caves off the line must do nothing.
                caves.call("set_caves_enabled", &[false.to_variant()]);
                let off = caves.call("go_to_nearest_mouth", &[]).to::<VarDictionary>();
                caves.call("set_caves_enabled", &[true.to_variant()]);
                check(a, "caves off: the line does nothing", off.is_empty());
                if a.lake.is_some() {
                    check(a, "the bear floats in the lake before the line", a.swam);
                }
                let found = caves.call("go_to_nearest_mouth", &[]).to::<VarDictionary>();
                if found.is_empty() {
                    check(a, "the line found a mouth", mouths == 0);
                    let _ = writeln!(
                        a.report,
                        "- seed {seed}: the line found nothing ({mouths} mouths)"
                    );
                    self.next_seed();
                    return;
                }
                let mouth = found
                    .get("mouth")
                    .and_then(|v| v.try_to::<Vector3>().ok())
                    .unwrap_or_default();
                let kind = found.get("kind").map(|v| v.to_string()).unwrap_or_default();
                let in_view = found.get("in_view").is_some_and(|v| v.booleanize());
                check(a, "the mouth is in view from the landing", in_view);
                let after = bear.call("recorder_state", &[]).to::<VarDictionary>();
                let wet_after = after
                    .get("wet")
                    .and_then(|v| v.try_to::<f32>().ok())
                    .unwrap_or(0.0);
                let _ = writeln!(
                    a.report,
                    "- the line: {kind} mouth at ({:.0}, {:.0}, {:.0}), wet {:.2} before and {:.2} after",
                    mouth.x, mouth.y, mouth.z, wet, wet_after
                );
                a.stage = Stage::Settle {
                    t: 0.0,
                    wet_before: wet,
                    mouth,
                };
                bear.call("clear_test_input", &[]);
            }
            Stage::Settle {
                t,
                wet_before,
                mouth,
            } => {
                *t += delta;
                if *t < SETTLE_S {
                    return;
                }
                let (wet_before, mouth) = (*wet_before, *mouth);
                let ground = terrain
                    .call("height_at", &[pos.x.to_variant(), pos.z.to_variant()])
                    .to::<f32>();
                let from_mouth = (pos.x - mouth.x).hypot(pos.z - mouth.z);
                let above = pos.y - ground;
                let _ = writeln!(
                    a.report,
                    "- after {SETTLE_S} s: state {state_name}, {from_mouth:.1} m from the mouth, {above:.2} m above the ground, wet {wet:.2}, water: {}",
                    state.get("water_state").map(|v| v.to_string()).unwrap_or_else(|| "none".into())
                );
                check(a, "the bear does not swim", state_name != "swim");
                check(
                    a,
                    "no water at the feet",
                    !state.contains_key("water_state") || state_name == "wade",
                );
                check(
                    a,
                    "the bear stands on the ground",
                    above.abs() <= MAX_ABOVE_GROUND_M,
                );
                check(
                    a,
                    "the bear is near the mouth",
                    from_mouth <= MAX_FROM_MOUTH_M,
                );
                if a.swam {
                    check(
                        a,
                        "the fur stays wet (at least 85% of before, less 0.1 for the drying)",
                        wet >= wet_before * 0.85 - 0.1,
                    );
                }
                self.next_seed();
            }
        }
    }

    fn next_seed(&mut self) {
        let Some(a) = &mut self.active else {
            return;
        };
        a.seed_index += 1;
        if a.seed_index >= a.seeds.len() {
            self.finish();
            return;
        }
        a.stage = Stage::Zone { requested: false };
    }

    fn finish(&mut self) {
        let Some(a) = self.active.take() else {
            return;
        };
        godot_print!("BfMouthCheck: {}", a.report);
        godot_print!("BfMouthCheck: {} failure(s)", a.failures);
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

fn check(a: &mut Active, what: &str, ok: bool) {
    if !ok {
        a.failures += 1;
    }
    let _ = writeln!(a.report, "- {}: {what}", if ok { "ok" } else { "FAIL" });
}

/// The deepest place of the largest lake near the centre: (x, level, z).
fn lake_spot(terrain: &BfTerrain) -> Option<Vector3> {
    let zone = terrain.zone()?;
    let water = &zone.water;
    let b = water.largest_lake_within(RADIUS_M)?;
    let (x, z) = water.world(b.deepest_sample.0, b.deepest_sample.1);
    let here = water.at(&zone.heights, x, z)?;
    (here.depth >= 0.6).then(|| Vector3::new(x, here.level, z))
}

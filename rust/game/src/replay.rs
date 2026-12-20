//! The playtest replay (S-124, `plan/diagnostics.md`, "Replay").
//!
//! `BfReplay` reads a tape (`crate::playtest::tape`) from the command
//! line: `-- --bf-replay=<file.tape>`. For each zone of the tape, it
//! makes the zone with the same seed. The bear (`bear/tape_glue.rs`)
//! then takes its input from the tape, tick for tick, and compares its
//! position with the tape each second. At the end the node writes a
//! report (`--bf-replay-out=<file.md>`) and quits.
//!
//! With a window, `--bf-replay-watch` shows the replay at normal speed
//! and does not quit. `--bf-replay-from=<seconds>` runs fast up to that
//! time of the tape, then at normal speed. `tools/replay.sh` starts it.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::playtest::tape::{self, Segment, SegmentResult, Tape};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::display_server::VSyncMode;
use godot::classes::{CanvasLayer, DisplayServer, Engine, INode, Label, Os};
use godot::prelude::*;

/// Plays a tape back (S-124). It does nothing without `--bf-replay=`.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfReplay {
    /// The segments that still wait, with their number on the tape.
    queue: Vec<(usize, Segment)>,
    /// The number of the segment that is armed or plays now.
    current: Option<usize>,
    /// The results, one for each segment of the tape.
    results: Vec<Option<SegmentResult>>,
    tape: Option<Tape>,
    tape_name: String,
    out_path: Option<String>,
    watch: bool,
    /// Run fast up to this time of the tape, in seconds (watch only).
    from_seconds: f64,
    /// The seconds of the segments that ended.
    done_seconds: f64,
    /// The zone was asked for the armed segment.
    requested: bool,
    /// The terrain made a zone in the last physics step.
    was_generating: bool,
    /// The first zone of the game showed.
    first_zone_seen: bool,
    fast: bool,
    finished: bool,
    label: Option<Gd<Label>>,
    base: Base<Node>,
}

#[godot_api]
impl INode for BfReplay {
    fn ready(&mut self) {
        let mut path = None;
        for arg in Os::singleton().get_cmdline_user_args().as_slice() {
            let arg = arg.to_string();
            if let Some(p) = arg.strip_prefix("--bf-replay=") {
                path = Some(p.to_string());
            } else if let Some(p) = arg.strip_prefix("--bf-replay-out=") {
                self.out_path = Some(p.to_string());
            } else if arg == "--bf-replay-watch" {
                self.watch = true;
            } else if let Some(s) = arg.strip_prefix("--bf-replay-from=") {
                self.from_seconds = s.parse::<f64>().unwrap_or(0.0).max(0.0);
            }
        }
        let Some(path) = path else {
            return;
        };
        self.tape_name = std::path::Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());
        let tape = match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| tape::parse(&text))
        {
            Ok(tape) => tape,
            Err(e) => {
                godot_error!("BfReplay: cannot read the tape {path}: {e}");
                self.base().get_tree().quit_ex().exit_code(2).done();
                return;
            }
        };
        godot_print!(
            "BfReplay: {} with {} zones, build {}, args: {}",
            self.tape_name,
            tape.segments.len(),
            tape.build,
            tape.args.join(" ")
        );
        let here: Vec<String> = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .map(|a| a.to_string())
            .filter(|a| tape::is_world_arg(a))
            .collect();
        if here != tape.args {
            godot_warn!(
                "BfReplay: the tape was made with the args [{}], this run has [{}]. \
                 tools/replay.sh gives the same args.",
                tape.args.join(" "),
                here.join(" ")
            );
        }
        self.results = vec![None; tape.segments.len()];
        for (n, s) in tape.segments.iter().enumerate() {
            if s.is_empty() {
                self.results[n] = Some(SegmentResult {
                    seed: s.seed,
                    seconds: s.seconds(),
                    drift: Default::default(),
                    skipped: Some("no input".into()),
                });
            } else {
                self.queue.push((n, s.clone()));
            }
        }
        self.tape = Some(tape);
        if let Some(mut bear) = self.bear() {
            bear.bind_mut().start_replay();
        }
        if self.watch {
            self.make_label();
            self.set_fast(self.from_seconds > 0.0);
        }
        self.base_mut()
            .set_process_mode(godot::classes::node::ProcessMode::ALWAYS);
    }

    fn physics_process(&mut self, _delta: f64) {
        if self.tape.is_none() || self.finished {
            return;
        }
        let (Some(mut bear), Some(mut terrain)) = (self.bear(), self.terrain()) else {
            return;
        };
        let (generating, seed, seeded, ready) = {
            let t = terrain.bind();
            (
                t.is_generating(),
                t.current_seed(),
                t.is_recipe_seeded(),
                t.generation_seconds() > 0.0,
            )
        };
        // Wait for the first zone of the game, as the bot does.
        if !self.first_zone_seen {
            if generating || !ready {
                return;
            }
            self.first_zone_seen = true;
        }

        // Segments that ended.
        for player in bear.bind_mut().take_replay_finished() {
            let Some(n) = self.current.take() else {
                continue;
            };
            let seconds = player.tick() as f64 / 60.0;
            self.done_seconds += player.segment().seconds();
            let drift = player.drift.clone();
            godot_print!(
                "BfReplay: zone {} (seed {}) {}: {} checks, {} exact, max drift {:.3} m, at end {:.3} m",
                n + 1,
                player.segment().seed,
                drift.verdict(),
                drift.checks,
                drift.exact,
                drift.max_m,
                drift.last_m
            );
            self.results[n] = Some(SegmentResult {
                seed: player.segment().seed,
                seconds,
                drift,
                skipped: None,
            });
        }

        let armed = bear.bind().replay_armed();
        let playing = bear.bind().replay_progress();
        if playing.is_none() && !armed {
            // Arm the next segment, or end.
            if self.queue.is_empty() {
                self.end();
                return;
            }
            let (n, segment) = self.queue.remove(0);
            self.current = Some(n);
            bear.bind_mut().arm_replay(segment);
            self.requested = false;
        }

        // Ask for the zone of the armed segment. A zone that ended and
        // did not start the segment (another seed) is asked for again.
        if bear.bind().replay_armed() {
            if self.was_generating && !generating {
                self.requested = false;
            }
            if !generating && !self.requested {
                let want = self
                    .current
                    .and_then(|n| self.tape.as_ref().map(|t| &t.segments[n]))
                    .map(|s| (s.seed, s.seeded));
                if let Some((want_seed, want_seeded)) = want {
                    let mut t = terrain.bind_mut();
                    let asked = if want_seeded != seeded {
                        t.set_recipe_mode(want_seeded)
                    } else {
                        t.make_zone(want_seed)
                    };
                    self.requested = asked;
                    if asked && want_seeded == seeded {
                        godot_print!("BfReplay: makes the zone of seed {want_seed} (was {seed})");
                    }
                }
            }
        }
        self.was_generating = generating;

        if self.watch {
            self.watch_step(playing);
        }
    }
}

impl BfReplay {
    fn bear(&self) -> Option<Gd<BfBear>> {
        self.base()
            .get_tree()
            .get_first_node_in_group(BEAR_GROUP)
            .and_then(|n| n.try_cast::<BfBear>().ok())
    }

    fn terrain(&self) -> Option<Gd<BfTerrain>> {
        self.base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|n| n.try_cast::<BfTerrain>().ok())
    }

    /// The label and the speed in a replay with a window.
    fn watch_step(&mut self, playing: Option<(i64, u64, u64)>) {
        let now = self.done_seconds + playing.map_or(0.0, |(_, t, _)| t as f64 / 60.0);
        if self.fast && now >= self.from_seconds {
            self.set_fast(false);
            godot_print!("BfReplay: normal speed from {}", tape::clock(now));
        }
        // The time of the zones that the replay plays (not the skipped ones).
        let total: f64 = self.tape.as_ref().map_or(0.0, |t| {
            t.segments
                .iter()
                .filter(|s| !s.is_empty())
                .map(|s| s.seconds())
                .sum()
        });
        let text = match (playing, self.current) {
            (Some((seed, _, _)), Some(n)) => format!(
                "Replay {}: zone {} (seed {seed}), {} / {}{}",
                self.tape_name,
                n + 1,
                tape::clock(now),
                tape::clock(total),
                if self.fast { ", fast forward" } else { "" }
            ),
            _ => format!("Replay {}: the zone is in work ...", self.tape_name),
        };
        if let Some(label) = &mut self.label {
            label.set_text(&text);
        }
    }

    /// Fast: no frame cap and no vsync. Else 60 frames each second.
    /// The game runs with `--fixed-fps 60`, so each frame is one tick
    /// either way, and the replay stays the same.
    fn set_fast(&mut self, fast: bool) {
        self.fast = fast;
        let mut engine = Engine::singleton();
        engine.set_max_fps(if fast { 0 } else { 60 });
        DisplayServer::singleton().window_set_vsync_mode(if fast {
            VSyncMode::DISABLED
        } else {
            VSyncMode::ENABLED
        });
    }

    fn make_label(&mut self) {
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(104);
        let mut label = Label::new_alloc();
        // At the bottom left: the F3 overlay is at the top.
        let height = self
            .base()
            .get_viewport()
            .map_or(1080.0, |v| v.get_visible_rect().size.y);
        label.set_position(Vector2::new(12.0, height - 48.0));
        label.add_theme_font_size_override("font_size", 20);
        label.add_theme_color_override("font_color", Color::from_rgb(1.0, 0.95, 0.7));
        label.add_theme_color_override("font_outline_color", Color::from_rgb(0.0, 0.0, 0.0));
        label.add_theme_constant_override("outline_size", 6);
        layer.add_child(&label);
        self.base_mut().add_child(&layer);
        self.label = Some(label);
    }

    /// Writes the report. Quits without a window; shows "done" with one.
    fn end(&mut self) {
        self.finished = true;
        let Some(tape) = &self.tape else {
            return;
        };
        let results: Vec<SegmentResult> = self
            .results
            .iter()
            .zip(&tape.segments)
            .map(|(r, s)| {
                r.clone().unwrap_or(SegmentResult {
                    seed: s.seed,
                    seconds: s.seconds(),
                    drift: Default::default(),
                    skipped: Some("did not run".into()),
                })
            })
            .collect();
        let markdown = tape::report(
            &self.tape_name,
            tape,
            &crate::recorder::build_id(),
            &results,
        );
        godot_print!("BfReplay: report\n{markdown}");
        if let Some(path) = &self.out_path {
            if std::fs::write(path, &markdown).is_err() {
                godot_warn!("BfReplay: could not write {path}");
            }
        }
        if self.watch {
            if self.fast {
                self.set_fast(false);
            }
            if let Some(label) = &mut self.label {
                label.set_text("Replay done. The bear is yours now: close the window to quit.");
            }
            if let Some(mut bear) = self.bear() {
                bear.bind_mut().stop_replay();
            }
        } else {
            self.base().get_tree().quit_ex().exit_code(0).done();
        }
    }
}

//! The replay tape of the bear (S-124). The format, the player and the
//! drift are in `crate::playtest::tape` (plain Rust, with tests). This
//! file records the input of each physics step, and gives the input of
//! a tape back in a replay (`replay.rs`).

use super::*;
use crate::playtest::tape::{Action, Segment, SegmentPlayer, TapeInput, TapeWriter};
use std::io::Write as _;
use std::path::PathBuf;

/// A tape that the bear records now.
#[derive(Default)]
pub(super) struct Recording {
    pub(super) writer: TapeWriter,
    /// The file that gets the text at each flush.
    pub(super) path: PathBuf,
    /// Ticks since the last flush.
    pub(super) since_flush: u32,
}

/// The replay state of the bear.
#[derive(Default)]
pub(super) struct Playback {
    /// The segment that starts at the next zone with its seed.
    pub(super) armed: Option<Segment>,
    /// The segment that plays now.
    pub(super) playing: Option<SegmentPlayer>,
    /// Segments that ended, for `BfReplay`.
    pub(super) finished: Vec<SegmentPlayer>,
}

/// A flush to the file each this many ticks (10 s), so a crash keeps most of the tape.
const FLUSH_TICKS: u32 = 600;

impl BfBear {
    /// Starts to record a tape into `path`. The tape starts at the next
    /// zone. The recorder calls this for a playtest, and `--bf-tape=` on
    /// the command line does it for any run (the bot).
    pub fn record_tape(&mut self, path: PathBuf) {
        if self.playback.is_some() {
            return;
        }
        let all: Vec<String> = godot::classes::Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .map(|a| a.to_string())
            .collect();
        let mut args: Vec<String> = all
            .iter()
            .filter(|a| crate::playtest::tape::is_world_arg(a))
            .cloned()
            .collect();
        // The recipe of the run, also when it is the default, so that a
        // replay makes the same zone (`plan/variety.md`).
        if !args.iter().any(|a| a.starts_with("--bf-recipe=")) {
            let seeded = crate::terrain::default_recipe_seeded(&all);
            args.push(format!(
                "--bf-recipe={}",
                if seeded { "seeded" } else { "plain" }
            ));
        }
        let writer = TapeWriter::new(&crate::recorder::build_id(), &args);
        // A new empty file: a second recording does not add to an old one.
        if std::fs::write(&path, "").is_err() {
            godot_warn!("BfBear: cannot write the tape {}", path.display());
            return;
        }
        self.recording = Some(Recording {
            writer,
            path,
            since_flush: 0,
        });
    }

    /// Writes the tape text so far to its file.
    pub fn flush_tape(&mut self) {
        let Some(rec) = &mut self.recording else {
            return;
        };
        rec.since_flush = 0;
        let text = rec.writer.take();
        let file = std::fs::OpenOptions::new().append(true).open(&rec.path);
        if let Ok(mut file) = file {
            let _ = file.write_all(text.as_bytes());
        }
    }

    /// Reads `--bf-bear=throw:2,rappel:0` on the command line.
    pub(super) fn options_from_command_line(&mut self) {
        for arg in godot::classes::Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
        {
            if let Some(text) = arg.to_string().strip_prefix("--bf-bear=") {
                for unknown in self.options.read(text) {
                    godot_warn!("BfBear: no such switch: {unknown}");
                }
            }
        }
    }

    /// The path of the tape that the bear records now.
    pub fn tape_path(&self) -> Option<PathBuf> {
        self.recording.as_ref().map(|r| r.path.clone())
    }

    /// Reads `--bf-tape=<file>` on the command line.
    pub(super) fn tape_from_command_line(&mut self) {
        for arg in godot::classes::Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
        {
            if let Some(path) = arg.to_string().strip_prefix("--bf-tape=") {
                self.record_tape(PathBuf::from(path));
            }
        }
    }

    /// A new zone shows: a new segment of the tape, or the start of
    /// the armed replay segment if the zone is its zone.
    pub(super) fn tape_zone_changed(&mut self) {
        let tree = self.base().get_tree();
        let Some(terrain) = tree.get_first_node_in_group(TERRAIN_GROUP) else {
            return;
        };
        let Ok(terrain) = terrain.try_cast::<BfTerrain>() else {
            return;
        };
        let (seed, seeded) = {
            let t = terrain.bind();
            (t.current_seed(), t.is_recipe_seeded())
        };
        if let Some(rec) = &mut self.recording {
            rec.writer.zone(seed, seeded);
            // The switches that are not at their start, so that a replay of this
            // zone alone is true.
            for (key, value) in self.options.changed() {
                let key = key.to_string();
                rec.writer.action(&Action::Switch { key, value });
            }
        }
        if let Some(pb) = &mut self.playback {
            if let Some(p) = pb.playing.take() {
                // A zone change in the middle of a segment: it ends here.
                pb.finished.push(p);
            }
            if pb
                .armed
                .as_ref()
                .is_some_and(|s| s.seed == seed && s.seeded == seeded)
            {
                let segment = pb.armed.take().unwrap_or_default();
                pb.playing = Some(SegmentPlayer::new(segment));
            }
        }
    }

    /// Applies the actions of the replay that are due now: after the
    /// start point of a new zone, and after each physics step.
    pub(super) fn replay_due_actions(&mut self) {
        let Some(player) = self.playback.as_mut().and_then(|pb| pb.playing.as_mut()) else {
            return;
        };
        for action in player.take_due_actions() {
            match action {
                Action::GoTo { pos, look } => self.go_to_facing(
                    Vector3::new(pos[0], pos[1], pos[2]),
                    Vector2::new(look[0], look[1]),
                ),
                Action::Seam { limb, health } => self.set_seam(limb as usize, health),
                Action::Tumble { hard } => self.tumble_now(hard),
                Action::Switch { key, value } => {
                    self.set_option(GString::from(&key), i32::from(value));
                }
            }
        }
    }

    /// Records an action before the next physics step.
    pub(super) fn tape_action(&mut self, action: Action) {
        if let Some(rec) = &mut self.recording {
            rec.writer.action(&action);
        }
    }

    /// The controls of this physics step: from the tape in a replay,
    /// else from the keys and the gamepad (and written to the tape).
    pub(super) fn tick_controls(&mut self) -> Controls {
        if self.playback.is_some() {
            return self.replay_controls();
        }
        let controls = self.read_input();
        let look = self.follow_camera().map(|c| c.bind().look());
        if let Some(rec) = &mut self.recording {
            if let Some((yaw, pitch)) = look {
                rec.writer.look([yaw, pitch]);
            }
            rec.writer.input(TapeInput {
                wish: [controls.wish.x, controls.wish.y],
                jog: controls.jog,
                jump: controls.jump,
                let_go: controls.let_go,
                rope: controls.rope.button,
                rope_up: controls.rope.up,
                rope_down: controls.rope.down,
                aim: controls.rope.aim,
                throw: controls.rope.throw,
                sew: controls.sew,
            });
        }
        controls
    }

    fn replay_controls(&mut self) -> Controls {
        let Some(pb) = &mut self.playback else {
            return Controls::default();
        };
        if pb.playing.as_ref().is_some_and(|p| p.is_done()) {
            if let Some(p) = pb.playing.take() {
                pb.finished.push(p);
            }
        }
        let Some(player) = &mut pb.playing else {
            return Controls::default();
        };
        let step = player.next();
        if let (Some(look), Some(mut camera)) = (step.look, self.follow_camera()) {
            camera.bind_mut().set_look(look[0], look[1]);
        }
        Controls {
            wish: Vector2::new(step.input.wish[0], step.input.wish[1]),
            jog: step.input.jog,
            jump: step.input.jump,
            let_go: step.input.let_go,
            rope: super::rope_glue::RopeInput {
                button: step.input.rope,
                up: step.input.rope_up,
                down: step.input.rope_down,
                aim: step.input.aim,
                throw: step.input.throw,
            },
            sew: step.input.sew,
        }
    }

    fn follow_camera(&self) -> Option<Gd<crate::follow_camera::BfFollowCamera>> {
        self.base()
            .get_tree()
            .get_first_node_in_group(FOLLOW_CAMERA_GROUP)
            .and_then(|n| n.try_cast().ok())
    }

    /// The end of a physics step: the position goes to the tape, or is
    /// compared with the tape.
    pub(super) fn tape_end_tick(&mut self) {
        if self.recording.is_none() && self.playback.is_none() {
            return;
        }
        let p = self.base().get_global_position();
        let pos = [p.x, p.y, p.z];
        let state = self.tape_state();
        if let Some(rec) = &mut self.recording {
            rec.writer.end_tick(pos, state);
            rec.since_flush += 1;
            if rec.since_flush >= FLUSH_TICKS {
                self.flush_tape();
            }
        } else if let Some(player) = self.playback.as_mut().and_then(|pb| pb.playing.as_mut()) {
            player.end_tick(pos, state);
            self.replay_due_actions();
        }
    }

    /// The mode in one word, for the positions on the tape.
    pub fn tape_state(&self) -> &'static str {
        match self.mode {
            Mode::Walk if self.swimming => "swim",
            Mode::Walk if self.hangs_on_rope() => "rope",
            Mode::Walk => "walk",
            Mode::Climb(_) => "climb",
            Mode::Mantle { .. } => "mantle",
            Mode::Slide(_) => "seat_slide",
            Mode::Roll(_) => "roll",
            Mode::Tumble => "tumble",
        }
    }

    /// Starts a replay: the bear takes its input from the tape from now
    /// on, and stops recording. `BfReplay` calls this.
    pub fn start_replay(&mut self) {
        self.recording = None;
        self.playback = Some(Playback::default());
    }

    /// Ends a replay: the keys and the gamepad move the bear again.
    pub fn stop_replay(&mut self) {
        self.playback = None;
    }

    /// Arms a segment: it starts at the next zone with its seed and recipe mode.
    pub fn arm_replay(&mut self, segment: Segment) {
        if let Some(pb) = &mut self.playback {
            pb.armed = Some(segment);
        }
    }

    /// Tells if a segment waits for its zone.
    pub fn replay_armed(&self) -> bool {
        self.playback.as_ref().is_some_and(|pb| pb.armed.is_some())
    }

    /// The segment that plays now: its seed, its ticks so far and its length.
    pub fn replay_progress(&self) -> Option<(i64, u64, u64)> {
        let p = self.playback.as_ref()?.playing.as_ref()?;
        Some((p.segment().seed, p.tick(), p.segment().ticks))
    }

    /// Gives the segments that ended since the last call.
    pub fn take_replay_finished(&mut self) -> Vec<SegmentPlayer> {
        self.playback
            .as_mut()
            .map(|pb| std::mem::take(&mut pb.finished))
            .unwrap_or_default()
    }
}

//! The replay tape (S-124, `plan/diagnostics.md`, "Replay").
//!
//! The bear writes the input of each physics tick to a tape: the move
//! direction in the world, jog, jump and let go. It also writes the
//! changes that come from outside the controls (a teleport, a limb
//! change, a throw from the dev menu), and its position each second.
//! A new zone starts a new segment with its seed.
//!
//! `BfReplay` (`replay.rs`) loads a tape, makes the same zones, and
//! gives the input back to the bear tick for tick. It compares the
//! position of the bear with the positions on the tape. Physics with
//! Jolt and the streaming of collision may not repeat exactly, so the
//! report says how far the replay drifts.
//!
//! The format is text, one record on each line:
//!
//! ```text
//! bf-tape 1
//! build <commit>
//! args <user args of the run that change the world>
//! zone <seed> <plain|seeded>
//! i <tick> <wish x> <wish z> <flags>   input from this tick (only changes)
//! c <tick> <yaw> <pitch>               the camera look from this tick (only changes)
//! a <tick> go_to <x> <y> <z> <look x> <look z>
//! a <tick> seam <limb 0-3> <health>
//! a <tick> tumble <0|1>
//! a <tick> switch <name> <value>       a switch of the bear (`bear_options.rs`)
//! p <tick> <x> <y> <z> <state>         the bear after the tick (each second)
//! t <tick>                             the ticks so far (each flush)
//! ```
//!
//! A tick is the number of bear physics steps since the zone showed.
//! An action with tick N happened after step N-1 and before step N. A
//! replay applies it right after step N-1 (or right after the zone
//! showed, for tick 0): the other nodes (the obstacles) step before
//! the bear, so they must see the action before the next frame.
//! Floats use Rust's shortest form, so they read back to the same bits.

use std::fmt::Write as _;

/// The version of the format. A reader refuses a newer one.
pub const TAPE_VERSION: u32 = 1;

/// A position is written each this many ticks (1 s at 60 Hz).
pub const CHECK_EVERY: u64 = 60;

/// The input of one tick, as `BfBear::read_input` gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TapeInput {
    /// The move direction in the world (x, z), 1 long at most.
    pub wish: [f32; 2],
    pub jog: bool,
    pub jump: bool,
    pub let_go: bool,
    /// The rope button (`rope.rs`), and the push up and down the rope.
    pub rope: bool,
    pub rope_up: bool,
    pub rope_down: bool,
    /// The two triggers: aim, and throw.
    pub aim: bool,
    pub throw: bool,
    pub sew: bool,
}

impl TapeInput {
    fn flags(&self) -> String {
        let mut s = String::new();
        for (on, c) in [
            (self.jog, 'g'),
            (self.jump, 'j'),
            (self.let_go, 'l'),
            (self.rope, 'r'),
            (self.rope_up, 'u'),
            (self.rope_down, 'd'),
            (self.aim, 'a'),
            (self.throw, 't'),
            (self.sew, 's'),
        ] {
            if on {
                s.push(c);
            }
        }
        if s.is_empty() {
            s.push('-');
        }
        s
    }

    fn is_zero(&self) -> bool {
        *self == Self::default()
    }
}

/// A change to the bear that does not come from the controls.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// `go_to` or `go_to_facing`. `look` is zero for a plain `go_to`.
    GoTo { pos: [f32; 3], look: [f32; 2] },
    /// A seam health set from outside (dev keys 1 to 4, `set_limb`,
    /// `restore_limbs`).
    Seam { limb: u8, health: f32 },
    /// The dev throw (`tumble_now`).
    Tumble { hard: bool },
    /// A switch of the bear and its rope (`crate::bear_options`).
    Switch { key: String, value: u8 },
}

/// One zone of a tape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Segment {
    pub seed: i64,
    /// The zone was made from a seeded recipe.
    pub seeded: bool,
    /// The input changes, in tick order.
    pub inputs: Vec<(u64, TapeInput)>,
    /// The actions, in tick order.
    pub actions: Vec<(u64, Action)>,
    /// The look of the follow camera (yaw, pitch), changes only.
    pub looks: Vec<(u64, [f32; 2])>,
    /// The positions of the bear after a tick, and its state.
    pub checks: Vec<(u64, [f32; 3], String)>,
    /// The number of ticks in the segment.
    pub ticks: u64,
}

impl Segment {
    /// Tells if nothing happened in the segment: no input and no action.
    /// A replay skips it (the zone at the start of a bot run).
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty() && self.inputs.iter().all(|(_, i)| i.is_zero())
    }

    /// The length in seconds at 60 ticks each second.
    pub fn seconds(&self) -> f64 {
        self.ticks as f64 / 60.0
    }
}

/// A tape that was read back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tape {
    pub build: String,
    /// The user args of the run that change the world (`--bf-recipe=`, `--bf-caves=off` ...).
    pub args: Vec<String>,
    pub segments: Vec<Segment>,
}

/// Tells if a user arg of the command line changes the world or the
/// bear. A replay needs the same ones. The args of the bot, the
/// recorder, the tests and the replay itself do not count.
pub fn is_world_arg(arg: &str) -> bool {
    const SKIP: [&str; 8] = [
        "--bf-autoplay",
        "--bf-camera-limit",
        "--bf-record",
        "--bf-tape",
        "--bf-replay",
        "--bf-test",
        "--bf-swim-",
        "--bf-look",
    ];
    arg.starts_with("--bf-") && !SKIP.iter().any(|s| arg.starts_with(s))
}

/// Writes a tape. The bear owns one while it records.
#[derive(Clone, Debug, Default)]
pub struct TapeWriter {
    out: String,
    tick: u64,
    in_zone: bool,
    last: Option<TapeInput>,
    last_look: Option<[f32; 2]>,
}

impl TapeWriter {
    /// Starts a tape with its header.
    pub fn new(build: &str, args: &[String]) -> Self {
        let mut out = format!("bf-tape {TAPE_VERSION}\nbuild {}\n", one_word(build));
        let args: Vec<String> = args.iter().map(|a| one_word(a)).collect();
        let _ = writeln!(out, "args {}", args.join(" "));
        Self {
            out,
            ..Default::default()
        }
    }

    /// A new zone shows: a new segment starts at tick 0.
    pub fn zone(&mut self, seed: i64, seeded: bool) {
        self.flush_tick();
        let mode = if seeded { "seeded" } else { "plain" };
        let _ = writeln!(self.out, "zone {seed} {mode}");
        self.tick = 0;
        self.in_zone = true;
        self.last = None;
        self.last_look = None;
    }

    /// Writes the look of the follow camera for this tick (only if it changed).
    pub fn look(&mut self, look: [f32; 2]) {
        if !self.in_zone || self.last_look == Some(look) {
            return;
        }
        let _ = writeln!(self.out, "c {} {:?} {:?}", self.tick, look[0], look[1]);
        self.last_look = Some(look);
    }

    /// Writes an action before the next tick.
    pub fn action(&mut self, action: &Action) {
        if !self.in_zone {
            return;
        }
        let t = self.tick;
        let _ = match action {
            Action::GoTo { pos, look } => writeln!(
                self.out,
                "a {t} go_to {:?} {:?} {:?} {:?} {:?}",
                pos[0], pos[1], pos[2], look[0], look[1]
            ),
            Action::Seam { limb, health } => writeln!(self.out, "a {t} seam {limb} {health:?}"),
            Action::Tumble { hard } => writeln!(self.out, "a {t} tumble {}", u8::from(*hard)),
            Action::Switch { key, value } => writeln!(self.out, "a {t} switch {key} {value}"),
        };
    }

    /// Writes the input of this tick (only if it changed).
    pub fn input(&mut self, input: TapeInput) {
        if !self.in_zone {
            return;
        }
        if self.last != Some(input) {
            let _ = writeln!(
                self.out,
                "i {} {:?} {:?} {}",
                self.tick,
                input.wish[0],
                input.wish[1],
                input.flags()
            );
            self.last = Some(input);
        }
    }

    /// Ends the tick. Writes the position each second.
    pub fn end_tick(&mut self, pos: [f32; 3], state: &str) {
        if !self.in_zone {
            return;
        }
        self.tick += 1;
        if self.tick.is_multiple_of(CHECK_EVERY) {
            let _ = writeln!(
                self.out,
                "p {} {:?} {:?} {:?} {}",
                self.tick,
                pos[0],
                pos[1],
                pos[2],
                one_word(state)
            );
        }
    }

    fn flush_tick(&mut self) {
        if self.in_zone {
            let _ = writeln!(self.out, "t {}", self.tick);
        }
    }

    /// Gives the text since the last call. Adds the tick count, so a
    /// tape that stops here (a crash) still knows its length.
    pub fn take(&mut self) -> String {
        self.flush_tick();
        std::mem::take(&mut self.out)
    }
}

fn one_word(s: &str) -> String {
    let w: String = s.split_whitespace().collect::<Vec<_>>().join("_");
    if w.is_empty() {
        "-".into()
    } else {
        w
    }
}

/// Reads a tape. Gives the line number and the fault of a bad line.
pub fn parse(text: &str) -> Result<Tape, String> {
    let mut tape = Tape::default();
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    match lines.next() {
        Some((_, first)) => {
            let version = first
                .strip_prefix("bf-tape ")
                .and_then(|v| v.trim().parse::<u32>().ok())
                .ok_or("line 1: this is not a replay tape")?;
            if version > TAPE_VERSION {
                return Err(format!(
                    "the tape has version {version}, this build reads {TAPE_VERSION} at most"
                ));
            }
        }
        None => return Err("the tape is empty".into()),
    }
    for (n, line) in lines {
        let bad = |what: &str| format!("line {}: {what}: {line}", n + 1);
        let words: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| -> Result<f32, String> {
            words
                .get(i)
                .and_then(|w| w.parse::<f32>().ok())
                .ok_or_else(|| bad("a number is missing"))
        };
        let tick = || -> Result<u64, String> {
            words
                .get(1)
                .and_then(|w| w.parse::<u64>().ok())
                .ok_or_else(|| bad("no tick"))
        };
        let seg = |tape: &mut Tape| -> Result<usize, String> {
            if tape.segments.is_empty() {
                Err(bad("a record before the first zone"))
            } else {
                Ok(tape.segments.len() - 1)
            }
        };
        match words[0] {
            "build" => tape.build = words.get(1).unwrap_or(&"-").to_string(),
            "args" => tape.args = words[1..].iter().map(|s| s.to_string()).collect(),
            "zone" => {
                let seed = words
                    .get(1)
                    .and_then(|w| w.parse::<i64>().ok())
                    .ok_or_else(|| bad("no seed"))?;
                tape.segments.push(Segment {
                    seed,
                    seeded: words.get(2) == Some(&"seeded"),
                    ..Default::default()
                });
            }
            "i" => {
                let s = seg(&mut tape)?;
                let t = tick()?;
                let flags = words.get(4).ok_or_else(|| bad("no flags"))?;
                let input = TapeInput {
                    wish: [num(2)?, num(3)?],
                    jog: flags.contains('g'),
                    jump: flags.contains('j'),
                    let_go: flags.contains('l'),
                    rope: flags.contains('r'),
                    rope_up: flags.contains('u'),
                    rope_down: flags.contains('d'),
                    aim: flags.contains('a'),
                    throw: flags.contains('t'),
                    sew: flags.contains('s'),
                };
                let segment = &mut tape.segments[s];
                segment.ticks = segment.ticks.max(t + 1);
                segment.inputs.push((t, input));
            }
            "a" => {
                let s = seg(&mut tape)?;
                let t = tick()?;
                let action = match words.get(2) {
                    Some(&"go_to") => Action::GoTo {
                        pos: [num(3)?, num(4)?, num(5)?],
                        look: [num(6)?, num(7)?],
                    },
                    Some(&"seam") => Action::Seam {
                        limb: num(3)?.clamp(0.0, 3.0) as u8,
                        health: num(4)?,
                    },
                    Some(&"tumble") => Action::Tumble {
                        hard: num(3)? > 0.5,
                    },
                    Some(&"switch") => Action::Switch {
                        key: words.get(3).ok_or_else(|| bad("no switch"))?.to_string(),
                        value: num(4)?.clamp(0.0, 255.0) as u8,
                    },
                    _ => return Err(bad("unknown action")),
                };
                let segment = &mut tape.segments[s];
                segment.ticks = segment.ticks.max(t);
                segment.actions.push((t, action));
            }
            "c" => {
                let s = seg(&mut tape)?;
                let t = tick()?;
                let look = [num(2)?, num(3)?];
                let segment = &mut tape.segments[s];
                segment.ticks = segment.ticks.max(t + 1);
                segment.looks.push((t, look));
            }
            "p" => {
                let s = seg(&mut tape)?;
                let t = tick()?;
                let pos = [num(2)?, num(3)?, num(4)?];
                let state = words.get(5).unwrap_or(&"-").to_string();
                let segment = &mut tape.segments[s];
                segment.ticks = segment.ticks.max(t);
                segment.checks.push((t, pos, state));
            }
            "t" => {
                let s = seg(&mut tape)?;
                let t = tick()?;
                let segment = &mut tape.segments[s];
                segment.ticks = segment.ticks.max(t);
            }
            _ => return Err(bad("unknown record")),
        }
    }
    Ok(tape)
}

/// The input of one replay tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReplayTick {
    pub input: TapeInput,
    /// The camera look of this tick, if the tape has one yet.
    pub look: Option<[f32; 2]>,
}

/// Plays one segment back, tick for tick, and compares the positions.
#[derive(Clone, Debug)]
pub struct SegmentPlayer {
    segment: Segment,
    tick: u64,
    next_input: usize,
    next_action: usize,
    next_check: usize,
    next_look: usize,
    input: TapeInput,
    look: Option<[f32; 2]>,
    pub drift: Drift,
}

impl SegmentPlayer {
    pub fn new(segment: Segment) -> Self {
        Self {
            segment,
            tick: 0,
            next_input: 0,
            next_action: 0,
            next_check: 0,
            next_look: 0,
            input: TapeInput::default(),
            look: None,
            drift: Drift::default(),
        }
    }

    pub fn segment(&self) -> &Segment {
        &self.segment
    }

    /// The ticks played so far.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Tells if all ticks of the segment were played.
    pub fn is_done(&self) -> bool {
        self.tick >= self.segment.ticks
    }

    /// Gives the actions that are due before the next tick, in order.
    /// Call it when the segment starts and after each `end_tick`.
    pub fn take_due_actions(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        let actions = &self.segment.actions;
        while self.next_action < actions.len() && actions[self.next_action].0 <= self.tick {
            out.push(actions[self.next_action].1.clone());
            self.next_action += 1;
        }
        out
    }

    /// Gives the input of the next tick.
    pub fn next(&mut self) -> ReplayTick {
        let t = self.tick;
        let mut out = ReplayTick::default();
        let inputs = &self.segment.inputs;
        while self.next_input < inputs.len() && inputs[self.next_input].0 <= t {
            self.input = inputs[self.next_input].1;
            self.next_input += 1;
        }
        out.input = self.input;
        let looks = &self.segment.looks;
        while self.next_look < looks.len() && looks[self.next_look].0 <= t {
            self.look = Some(looks[self.next_look].1);
            self.next_look += 1;
        }
        out.look = self.look;
        out
    }

    /// Ends the tick with the position of the replayed bear. Compares
    /// it with the tape when the tape has a position for this tick.
    pub fn end_tick(&mut self, pos: [f32; 3], state: &str) {
        self.tick += 1;
        let checks = &self.segment.checks;
        while self.next_check < checks.len() && checks[self.next_check].0 < self.tick {
            self.next_check += 1;
        }
        if let Some((t, want, want_state)) = checks.get(self.next_check) {
            if *t == self.tick {
                self.drift.add(self.tick, *want, pos, (want_state, state));
                self.next_check += 1;
            }
        }
    }
}

/// Drift above this many metres counts as "the replay went another way".
pub const DRIFT_LIMIT_M: f32 = 0.10;

/// How far a replay went from the tape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drift {
    /// Positions compared.
    pub checks: u32,
    /// Positions that were the same to the bit.
    pub exact: u32,
    /// Checks where the bear state (walk, climb ...) was different.
    pub state_differs: u32,
    /// The largest distance, in metres, and its tick.
    pub max_m: f32,
    pub max_tick: u64,
    /// The first tick with a distance above 1 mm, and above `DRIFT_LIMIT_M`.
    pub first_mm: Option<u64>,
    pub first_off: Option<u64>,
    /// The distance at the last check.
    pub last_m: f32,
    /// The first checks above 1 mm (at most `MAX_OFF`): tick, tape
    /// position, replay position, tape state, replay state.
    pub off: Vec<OffCheck>,
}

/// One check where the replay was more than 1 mm from the tape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OffCheck {
    pub tick: u64,
    pub want: [f32; 3],
    pub got: [f32; 3],
    pub want_state: String,
    pub got_state: String,
}

/// The report lists this many checks above 1 mm for each zone.
pub const MAX_OFF: usize = 6;

impl Drift {
    pub fn add(&mut self, tick: u64, want: [f32; 3], got: [f32; 3], states: (&str, &str)) {
        let same_state = states.0 == states.1;
        let d =
            ((want[0] - got[0]).powi(2) + (want[1] - got[1]).powi(2) + (want[2] - got[2]).powi(2))
                .sqrt();
        let d = if d.is_finite() { d } else { f32::INFINITY };
        self.checks += 1;
        if want == got {
            self.exact += 1;
        }
        if !same_state {
            self.state_differs += 1;
        }
        if d > self.max_m {
            self.max_m = d;
            self.max_tick = tick;
        }
        if d > 0.001 && self.first_mm.is_none() {
            self.first_mm = Some(tick);
        }
        if d > 0.001 && self.off.len() < MAX_OFF {
            self.off.push(OffCheck {
                tick,
                want,
                got,
                want_state: states.0.to_string(),
                got_state: states.1.to_string(),
            });
        }
        if d > DRIFT_LIMIT_M && self.first_off.is_none() {
            self.first_off = Some(tick);
        }
        self.last_m = d;
    }

    /// One word for the report.
    pub fn verdict(&self) -> &'static str {
        if self.checks == 0 {
            "no positions"
        } else if self.exact == self.checks {
            "exact"
        } else if self.first_off.is_none() {
            "close"
        } else {
            "went another way"
        }
    }
}

/// The result of one segment in a replay.
#[derive(Clone, Debug)]
pub struct SegmentResult {
    pub seed: i64,
    pub seconds: f64,
    pub drift: Drift,
    /// The segment was skipped, and why.
    pub skipped: Option<String>,
}

/// Formats seconds as m:ss.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Writes the replay report in Markdown.
pub fn report(tape_name: &str, tape: &Tape, this_build: &str, results: &[SegmentResult]) -> String {
    let mut out = format!("# Replay of {tape_name}\n\n");
    let _ = writeln!(
        out,
        "Tape build `{}`, replay build `{}`{}. Args: {}.\n",
        tape.build,
        this_build,
        if tape.build == this_build || tape.build == "-" {
            ""
        } else {
            " (not the same build: expect drift)"
        },
        if tape.args.is_empty() {
            "none".to_string()
        } else {
            tape.args.join(" ")
        }
    );
    out.push_str("| Zone | Seed | Length | Checks | Exact | Max drift | First > 1 mm | First > 10 cm | At end | State differs | Verdict |\n");
    out.push_str("|---|---|---|---|---|---|---|---|---|---|---|\n");
    for (n, r) in results.iter().enumerate() {
        if let Some(why) = &r.skipped {
            let _ = writeln!(
                out,
                "| {} | {} | {} | – | – | – | – | – | – | – | skipped: {why} |",
                n + 1,
                r.seed,
                clock(r.seconds)
            );
            continue;
        }
        let d = &r.drift;
        let at = |t: Option<u64>| t.map_or("–".to_string(), |t| clock(t as f64 / 60.0));
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {:.3} m at {} | {} | {} | {:.3} m | {} | {} |",
            n + 1,
            r.seed,
            clock(r.seconds),
            d.checks,
            d.exact,
            d.max_m,
            clock(d.max_tick as f64 / 60.0),
            at(d.first_mm),
            at(d.first_off),
            d.last_m,
            d.state_differs,
            d.verdict()
        );
    }
    let mut first = true;
    for (n, r) in results.iter().enumerate() {
        for o in &r.drift.off {
            if first {
                out.push_str("\nThe first checks more than 1 mm off (tape, then replay):\n\n");
                first = false;
            }
            let d = ((o.want[0] - o.got[0]).powi(2)
                + (o.want[1] - o.got[1]).powi(2)
                + (o.want[2] - o.got[2]).powi(2))
            .sqrt();
            let _ = writeln!(
                out,
                "- Zone {} at {}: {d:.3} m. Tape ({:.2}, {:.2}, {:.2}) {}, replay ({:.2}, {:.2}, {:.2}) {}.",
                n + 1,
                clock(o.tick as f64 / 60.0),
                o.want[0],
                o.want[1],
                o.want[2],
                o.want_state,
                o.got[0],
                o.got[1],
                o.got[2],
                o.got_state
            );
        }
    }
    out.push_str(
        "\nA check compares the bear's feet with the tape once each second. \
         \"Exact\": the same to the bit. \"Close\": never more than 10 cm off. \
         After the first time above 10 cm, the replay can show a different path \
         than the play.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(x: f32, jump: bool) -> TapeInput {
        TapeInput {
            wish: [x, -0.25],
            jog: true,
            jump,
            ..TapeInput::default()
        }
    }

    /// Writes a small tape: two zones, input, actions and positions.
    fn sample() -> String {
        let mut w = TapeWriter::new("abc1234", &["--bf-recipe=plain".into()]);
        // Before the first zone: not written.
        w.input(input(1.0, false));
        w.end_tick([0.0; 3], "idle");
        w.zone(7, false);
        let mut text = String::new();
        for t in 0..130u64 {
            if t == 5 {
                w.action(&Action::GoTo {
                    pos: [1.5, 2.25, -3.0],
                    look: [0.0, 1.0],
                });
            }
            if t == 70 {
                w.action(&Action::Seam {
                    limb: 2,
                    health: 0.0,
                });
            }
            let x = if t < 50 { 0.1 } else { 0.70710677 };
            w.input(input(x, t == 60));
            w.look([if t < 30 { 0.0 } else { 1.25 }, 0.35]);
            w.end_tick([t as f32 * 0.1, 1.0, 2.0], "walk");
            if t == 100 {
                text.push_str(&w.take());
            }
        }
        w.zone(42, true);
        w.action(&Action::Tumble { hard: true });
        w.action(&Action::Switch {
            key: "throw".into(),
            value: 2,
        });
        for _ in 0..10 {
            w.input(TapeInput::default());
            w.end_tick([0.0; 3], "tumble");
        }
        text.push_str(&w.take());
        text
    }

    #[test]
    fn round_trip() {
        let tape = parse(&sample()).unwrap();
        assert_eq!(tape.build, "abc1234");
        assert_eq!(tape.args, vec!["--bf-recipe=plain".to_string()]);
        assert_eq!(tape.segments.len(), 2);
        let s = &tape.segments[0];
        assert_eq!((s.seed, s.seeded, s.ticks), (7, false, 130));
        // Changes only: 0.1, 0.707, jump on at 60, off at 61.
        let ticks: Vec<u64> = s.inputs.iter().map(|(t, _)| *t).collect();
        assert_eq!(ticks, vec![0, 50, 60, 61]);
        assert_eq!(s.inputs[1].1.wish[0], 0.70710677);
        assert!(s.inputs[2].1.jump && s.inputs[2].1.jog);
        assert_eq!(s.actions.len(), 2);
        assert_eq!(s.looks, vec![(0, [0.0, 0.35]), (30, [1.25, 0.35])]);
        assert_eq!(
            s.actions[0],
            (
                5,
                Action::GoTo {
                    pos: [1.5, 2.25, -3.0],
                    look: [0.0, 1.0]
                }
            )
        );
        // Positions after ticks 60 and 120.
        assert_eq!(s.checks.len(), 2);
        assert_eq!(s.checks[0].0, 60);
        assert_eq!(s.checks[0].1, [5.9, 1.0, 2.0]);
        let s2 = &tape.segments[1];
        assert_eq!((s2.seed, s2.seeded, s2.ticks), (42, true, 10));
        let throw = Action::Switch {
            key: "throw".into(),
            value: 2,
        };
        assert_eq!(
            s2.actions,
            vec![(0, Action::Tumble { hard: true }), (0, throw)]
        );
        assert!(!s2.is_empty());
    }

    #[test]
    fn player_gives_the_same_ticks_back() {
        let tape = parse(&sample()).unwrap();
        let mut p = SegmentPlayer::new(tape.segments[0].clone());
        let mut seen = Vec::new();
        while !p.is_done() {
            let t = p.tick();
            let due = p.take_due_actions();
            if !due.is_empty() {
                seen.push((t, due.len()));
            }
            let step = p.next();
            let want_x = if t < 50 { 0.1 } else { 0.70710677 };
            assert_eq!(step.input.wish[0], want_x, "tick {t}");
            assert_eq!(step.input.jump, t == 60, "tick {t}");
            assert_eq!(
                step.look.map(|l| l[0]),
                Some(if t < 30 { 0.0 } else { 1.25 })
            );
            p.end_tick([t as f32 * 0.1, 1.0, 2.0], "walk");
        }
        assert_eq!(seen, vec![(5, 1), (70, 1)]);
        assert_eq!(p.drift.checks, 2);
        assert_eq!(p.drift.verdict(), "exact");
    }

    #[test]
    fn drift_is_measured() {
        let mut d = Drift::default();
        let same = ("walk", "walk");
        d.add(60, [0.0; 3], [0.0; 3], same);
        d.add(120, [0.0; 3], [0.0005, 0.0, 0.0], same);
        assert_eq!(d.verdict(), "close");
        d.add(180, [0.0; 3], [0.0, 0.002, 0.0], ("walk", "climb"));
        d.add(240, [0.0; 3], [0.3, 0.0, 0.4], same);
        assert_eq!(d.first_mm, Some(180));
        assert_eq!(d.first_off, Some(240));
        assert!((d.max_m - 0.5).abs() < 1e-6);
        assert_eq!(d.state_differs, 1);
        assert_eq!(d.off.len(), 2);
        assert_eq!(d.off[0].got_state, "climb");
        assert_eq!(d.verdict(), "went another way");
    }

    #[test]
    fn empty_segments_and_bad_tapes() {
        let mut w = TapeWriter::new("x", &[]);
        w.zone(1, false);
        for _ in 0..90 {
            w.input(TapeInput::default());
            w.end_tick([0.0; 3], "idle");
        }
        let tape = parse(&w.take()).unwrap();
        assert!(tape.segments[0].is_empty());
        assert_eq!(tape.segments[0].ticks, 90);

        assert!(parse("").is_err());
        assert!(parse("hello").is_err());
        assert!(parse("bf-tape 99\n").unwrap_err().contains("version 99"));
        assert!(parse("bf-tape 1\ni 0 0 0 -\n")
            .unwrap_err()
            .contains("before the first zone"));
        assert!(parse("bf-tape 1\nzone 1 plain\ni 0 x 0 -\n").is_err());
    }

    #[test]
    fn world_args() {
        assert!(is_world_arg("--bf-recipe=seeded"));
        assert!(is_world_arg("--bf-caves=off"));
        assert!(!is_world_arg("--bf-autoplay=wander"));
        assert!(!is_world_arg("--bf-tape=/tmp/x"));
        assert!(!is_world_arg("--bf-replay-out=r.md"));
        assert!(!is_world_arg("--bf-record"));
    }

    #[test]
    fn report_lists_each_zone() {
        let tape = parse(&sample()).unwrap();
        let results = vec![
            SegmentResult {
                seed: 7,
                seconds: 2.2,
                drift: Drift {
                    checks: 2,
                    exact: 2,
                    ..Default::default()
                },
                skipped: None,
            },
            SegmentResult {
                seed: 42,
                seconds: 0.2,
                drift: Drift::default(),
                skipped: Some("no input".into()),
            },
        ];
        let r = report("t.tape", &tape, "abc1234", &results);
        assert!(r.contains("| 1 | 7 | 0:02 | 2 | 2 |"));
        assert!(r.contains("skipped: no input"));
        assert!(!r.contains("not the same build"));
    }
}

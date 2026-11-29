//! `report.md`: the short summary of a playtest for Claude.

use super::frame_parts::FrameParts;
use super::stats::FrameHistogram;
use super::{Event, Sample};
use serde_json::Value;
use std::fmt::Write;

/// At most this many events show in the event list of the report.
const MAX_EVENT_ROWS: usize = 300;

/// Everything that the report needs.
pub struct ReportInput<'a> {
    /// The content of `session.json`.
    pub session: &'a Value,
    pub samples: &'a [Sample],
    pub events: &'a [Event],
    /// All frame times. If it is missing (after a crash), the report
    /// uses the samples.
    pub histogram: Option<&'a FrameHistogram>,
    /// The game quit normally.
    pub quit_normally: bool,
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "-".into(),
        Value::Array(items) => items.iter().map(value_text).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

fn clock(t: f64) -> String {
    let t = t.max(0.0);
    let minutes = (t / 60.0).floor();
    format!("{:02}:{:04.1}", minutes as u32, t - minutes * 60.0)
}

fn place(pos: Option<[f32; 3]>) -> String {
    pos.map_or_else(
        || "-".into(),
        |p| format!("{:.1}, {:.1}, {:.1}", p[0], p[1], p[2]),
    )
}

/// Writes the items of a JSON object as a bullet list.
fn object_list(out: &mut String, v: Option<&Value>) {
    let Some(Value::Object(map)) = v else {
        out.push_str("- (not recorded)\n");
        return;
    };
    for (key, value) in map {
        let _ = writeln!(out, "- {key}: {}", value_text(value));
    }
}

/// Makes the text of `report.md`.
pub fn make_report(r: &ReportInput) -> String {
    let mut out = String::new();
    let s = r.session;
    let last_sample = r.samples.last().map_or(0.0, |x| x.t);
    let play_time = last_sample.max(r.events.last().map_or(0.0, |e| e.t));
    let _ = writeln!(out, "# Playtest report\n");
    let _ = writeln!(out, "- build: {}", value_text(&s["build"]));
    let _ = writeln!(out, "- started: {}", value_text(&s["started"]));
    let _ = writeln!(out, "- play time: {} (min:s)", clock(play_time));
    let quit = if r.quit_normally {
        "yes"
    } else {
        "no (the game stopped without a normal quit; this report was made at the next start)"
    };
    let _ = writeln!(out, "- normal quit: {quit}");
    // The recipe of the last zone (S-219). An old session has none.
    let recipe = &s["recipe"];
    if recipe.is_object() {
        let _ = writeln!(
            out,
            "- recipe: version {}, {}, {}",
            value_text(&recipe["version"]),
            value_text(&recipe["mode"]),
            value_text(&recipe["text"])
        );
    }

    out.push_str("\n## Hardware\n\n");
    object_list(&mut out, s.get("hardware"));
    out.push_str("\n## Settings that change speed\n\n");
    object_list(&mut out, s.get("settings"));

    speed_section(&mut out, r);
    zone_section(&mut out, r.events);
    hitch_section(&mut out, r.events);
    mark_section(&mut out, r.events);
    obstacle_section(&mut out, r.events);
    tumble_section(&mut out, r.events);
    water_section(&mut out, r.samples, r.events);
    cave_section(&mut out, r.samples, r.events);
    camera_section(&mut out, r.events);
    event_section(&mut out, r.events);
    out
}

/// Adds the results of the tests (S-113) to the end of the report.
pub fn append_tests(report: &mut String, tests: &[String]) {
    if tests.is_empty() {
        return;
    }
    report.push_str("\n## Tests\n\n");
    report.push_str(
        "The dev menu ran these tests. The frame times are not part of the speed numbers above.\n\n",
    );
    for t in tests {
        report.push_str(t.trim_end());
        report.push_str("\n\n");
    }
}

fn speed_section(out: &mut String, r: &ReportInput) {
    out.push_str("\n## Speed\n\n");
    let fallback;
    let hist = match r.histogram {
        Some(h) if h.frames > 0 => Some(h),
        _ => {
            // After a crash: the samples give the average and the worst.
            fallback = r.samples.iter().fold(None::<(f64, f64, f32)>, |acc, x| {
                let (frames, ms, worst) = acc.unwrap_or((0.0, 0.0, 0.0));
                let f = x.frames.fps as f64;
                Some((
                    frames + f,
                    ms + f * x.frames.avg_ms as f64,
                    worst.max(x.frames.max_ms),
                ))
            });
            if let Some((frames, ms, worst)) = fallback {
                if ms > 0.0 {
                    let _ = writeln!(
                        out,
                        "- fps: average {:.1}, worst frame {worst:.1} ms (from the samples; \
                         the frame-time histogram was not saved)",
                        frames * 1000.0 / ms
                    );
                }
            }
            None
        }
    };
    if let Some(h) = hist {
        let _ = writeln!(
            out,
            "- fps: average {:.1}, 1% low {:.1} (the average of the slowest 1% of frames)",
            h.average_fps(),
            h.one_percent_low_fps()
        );
        let _ = writeln!(
            out,
            "- frame time: median {:.1} ms, p99 {:.1} ms, worst {:.1} ms ({} frames)",
            h.percentile_ms(0.5),
            h.percentile_ms(0.99),
            h.worst_ms,
            h.frames
        );
    }
    if r.samples.is_empty() {
        out.push_str("- no samples\n");
        return;
    }
    let n = r.samples.len() as f32;
    let avg = |f: &dyn Fn(&Sample) -> f32| r.samples.iter().map(f).sum::<f32>() / n;
    let max = |f: &dyn Fn(&Sample) -> f32| r.samples.iter().map(f).fold(0.0f32, f32::max);
    let low_seconds = r.samples.iter().filter(|x| x.frames.fps < 55.0).count();
    let _ = writeln!(
        out,
        "- seconds below 55 fps: {low_seconds} of {}",
        r.samples.len()
    );
    let _ = writeln!(
        out,
        "- render time each frame: CPU {:.2} ms, GPU {:.2} ms (averages; GPU 0 means not measured)",
        avg(&|x| x.cpu_ms),
        avg(&|x| x.gpu_ms)
    );
    let _ = writeln!(
        out,
        "- slowest step of each second (Godot monitors, average): process with draw and present \
         {:.2} ms, physics {:.2} ms. These are not script times.",
        avg(&|x| x.process_ms),
        avg(&|x| x.physics_ms)
    );
    let mut sum = FrameParts::default();
    let mut count = 0;
    for p in r.samples.iter().filter_map(|x| x.parts.as_ref()) {
        sum.add(p);
        count += 1;
    }
    if count > 0 {
        let _ = writeln!(
            out,
            "- parts of an average frame: {}",
            sum.divided(count).text()
        );
    }
    let _ = writeln!(
        out,
        "- the recorder itself: {:.3} ms each frame (average, without screenshots)",
        avg(&|x| x.recorder_ms)
    );
    let _ = writeln!(
        out,
        "- draw calls: average {:.0}, most {:.0}",
        avg(&|x| x.draw_calls as f32),
        max(&|x| x.draw_calls as f32)
    );
    let _ = writeln!(
        out,
        "- primitives: average {:.0}, most {:.0}",
        avg(&|x| x.primitives as f32),
        max(&|x| x.primitives as f32)
    );
    let _ = writeln!(
        out,
        "- video memory: most {:.0} MB; static memory: most {:.0} MB",
        max(&|x| x.video_mb),
        max(&|x| x.static_mb)
    );
}

fn zone_section(out: &mut String, events: &[Event]) {
    out.push_str("\n## Zones\n\n");
    let zones: Vec<&Event> = events.iter().filter(|e| e.kind == "zone").collect();
    if zones.is_empty() {
        out.push_str("- no zone was made\n");
    }
    for e in zones {
        let _ = writeln!(out, "- {} {}", clock(e.t), e.info);
    }
}

fn hitch_section(out: &mut String, events: &[Event]) {
    let mut hitches: Vec<&Event> = events
        .iter()
        .filter(|e| e.kind == "hitch" && !e.loading && !e.own)
        .collect();
    let loading = events
        .iter()
        .filter(|e| e.kind == "hitch" && e.loading)
        .count();
    let own = events
        .iter()
        .filter(|e| e.kind == "hitch" && e.own && !e.loading)
        .count();
    let _ = writeln!(
        out,
        "\n## The 10 worst hitches\n\n{} hitches in play. Not in this list: {loading} while a \
         zone loaded, {own} after a recorder screenshot.\n",
        hitches.len()
    );
    hitches.sort_by(|a, b| b.value.unwrap_or(0.0).total_cmp(&a.value.unwrap_or(0.0)));
    if hitches.is_empty() {
        return;
    }
    // Where the long frames went: the game code, or the driver and the compositor.
    let with_parts: Vec<&FrameParts> = hitches.iter().filter_map(|e| e.parts.as_ref()).collect();
    if !with_parts.is_empty() {
        let outside = with_parts.iter().filter(|p| p.outside_game()).count();
        let _ = writeln!(
            out,
            "{outside} of {} hitches were outside the game code (most of the frame was in the \
             draw, the present or the idle part: the driver, the compositor or the operating \
             system). {} were in the game code (physics, scripts).\n",
            with_parts.len(),
            with_parts.len() - outside
        );
    }
    out.push_str("| time | frame ms | place | info | shot |\n|---|---|---|---|---|\n");
    for e in hitches.into_iter().take(10) {
        let _ = writeln!(
            out,
            "| {} | {:.0} | {} | {} | {} |",
            clock(e.t),
            e.value.unwrap_or(0.0),
            place(e.pos),
            e.info,
            e.shot.as_deref().unwrap_or("-")
        );
    }
}

fn mark_section(out: &mut String, events: &[Event]) {
    out.push_str("\n## Marks\n\n");
    let marks: Vec<&Event> = events.iter().filter(|e| e.kind == "mark").collect();
    if marks.is_empty() {
        out.push_str("- no marks\n");
        return;
    }
    for e in marks {
        let n = e.value.unwrap_or(0.0) as u32;
        let _ = writeln!(
            out,
            "- mark {n} at {}, place {}, shot {}, frames `marks/mark-{n:02}.jsonl`. {}",
            clock(e.t),
            place(e.pos),
            e.shot.as_deref().unwrap_or("-"),
            e.info
        );
    }
}

/// Counts the obstacle events (R23) by obstacle type and by what
/// occurred. An obstacle event is a bear event with the text
/// `obstacle:<what>:<type>:#<number>`.
fn obstacle_section(out: &mut String, events: &[Event]) {
    out.push_str("\n## Obstacles\n\n");
    // (type, what, count)
    let mut counts: Vec<(&str, &str, usize)> = Vec::new();
    for e in events.iter().filter(|e| e.kind == "bear") {
        let mut parts = e.info.split(':');
        let (Some("obstacle"), Some(what), Some(kind)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        match counts.iter_mut().find(|c| c.0 == kind && c.1 == what) {
            Some(c) => c.2 += 1,
            None => counts.push((kind, what, 1)),
        }
    }
    if counts.is_empty() {
        out.push_str("- no obstacle did anything to the bear\n");
        return;
    }
    counts.sort();
    out.push_str(
        "`tell`: the obstacle started near the bear. `hit`, `push`, `launch`, `fall`: it got \
         the bear. `escape`: the bear left a crust in time, or got out of sinking sand. \
         `launch_reached`, `launch_missed`, `launch_wall`: where a launch ended. \
         `cross`: the bear went over the stepping stones. `fall` on stepping stones: the bear \
         fell into the trench. `ride`: the bear was in an updraft. `sink`, `stuck`: the bear \
         stood on sinking sand, and the sink was full. `snag`: the bear went into a thorn \
         bush. `tear`: an obstacle did damage to a seam. `pin`: a rock fell on a limb. `free`: \
         the bear waited until the rock broke. `escape` on falling rocks: the bear left the \
         landing place in time. `cross` on rock teeth: the bear went over them slowly.\n\n",
    );
    let mut kind = "";
    for (k, what, n) in counts {
        if k != kind {
            if !kind.is_empty() {
                out.push('\n');
            }
            let _ = write!(out, "- {k}:");
            kind = k;
        }
        let _ = write!(out, " {what} {n},");
    }
    out.push('\n');
}

/// The tumbles (R11) and the seams (R12): the causes and speeds of the
/// tumbles, how long each one lasted, and what happened to the limbs.
fn tumble_section(out: &mut String, events: &[Event]) {
    out.push_str("\n## Tumbles and limbs\n\n");
    let bear: Vec<&str> = events
        .iter()
        .filter(|e| e.kind == "bear")
        .map(|e| e.info.as_str())
        .collect();
    // (cause, count, fastest speed)
    let mut causes: Vec<(&str, usize, f32)> = Vec::new();
    let mut times: Vec<f32> = Vec::new();
    let mut limbs: Vec<(&str, &str, usize)> = Vec::new();
    for info in &bear {
        let parts: Vec<&str> = info.split(':').collect();
        match parts.as_slice() {
            ["tumble", cause, speed] => {
                let v = speed.trim_end_matches("m/s").parse::<f32>().unwrap_or(0.0);
                match causes.iter_mut().find(|c| c.0 == *cause) {
                    Some(c) => {
                        c.1 += 1;
                        c.2 = c.2.max(v);
                    }
                    None => causes.push((cause, 1, v)),
                }
            }
            ["get_up", time] => {
                times.push(time.trim_end_matches('s').parse::<f32>().unwrap_or(0.0));
            }
            ["seam", limb, stage] => count(&mut limbs, limb, stage),
            ["limb_lost", limb] => count(&mut limbs, limb, "lost"),
            ["limb_sewn", limb] => count(&mut limbs, limb, "sewn"),
            _ => {}
        }
    }
    if causes.is_empty() && limbs.is_empty() {
        out.push_str("- no tumble and no torn seam\n");
        return;
    }
    out.push_str(
        "Causes: `land` (a hard landing), `wall` (a wall in the air), `slide` (a fast slide off a \
         wall), `dev`, `dev_hard` (the dev menu or keys 5 and 6).\n\n",
    );
    for (cause, n, fastest) in &causes {
        let _ = writeln!(out, "- tumble {cause}: {n}, fastest {fastest:.1} m/s");
    }
    if !times.is_empty() {
        let mean = times.iter().sum::<f32>() / times.len() as f32;
        let longest = times.iter().copied().fold(0.0, f32::max);
        let _ = writeln!(
            out,
            "- time on the ground: mean {mean:.1} s, longest {longest:.1} s"
        );
    }
    limbs.sort();
    for (limb, what, n) in &limbs {
        let _ = writeln!(out, "- {limb}: {what} {n}");
    }
}

/// The water (S-160, S-163): the seconds in each water state, the starts of
/// the swim, the exits at a bank, the banks that held the bear, the time on
/// the water and the wet fur. Each sample is one second.
fn water_section(out: &mut String, samples: &[Sample], events: &[Event]) {
    out.push_str("\n## Water\n\n");
    let mut states: Vec<(String, usize)> = Vec::new();
    let mut bodies: Vec<(String, usize)> = Vec::new();
    for w in samples
        .iter()
        .filter_map(|s| s.bear.as_ref()?.water.as_ref())
    {
        match states.iter_mut().find(|(n, _)| *n == w.state) {
            Some(e) => e.1 += 1,
            None => states.push((w.state.clone(), 1)),
        }
        let body = format!("{} #{} (viscosity {:.2})", w.kind, w.body, w.viscosity);
        match bodies.iter_mut().find(|(n, _)| *n == body) {
            Some(e) => e.1 += 1,
            None => bodies.push((body, 1)),
        }
    }
    let bear_events = |prefix: &str| {
        events
            .iter()
            .filter(|e| e.kind == "bear" && e.info.starts_with(prefix))
            .count()
    };
    let starts = bear_events("swim_start");
    if states.is_empty() && starts == 0 {
        out.push_str("- the bear was not in water\n");
        return;
    }
    out.push_str("States: `shallow` (below 0.15 m), `wade`, `swim` (the bear floats).\n\n");
    for (state, n) in &states {
        let _ = writeln!(out, "- {state}: {n} s");
    }
    let _ = writeln!(out, "- swim starts: {starts}");
    let _ = writeln!(out, "- tired in the water: {}", bear_events("tired:swim"));
    let _ = writeln!(out, "- bank exits (pull-ups): {}", bear_events("bank_exit"));
    let _ = writeln!(
        out,
        "- banks that held the bear for 3 s (`bank_stuck`): {}",
        bear_events("bank_stuck")
    );
    let wet: Vec<f32> = samples
        .iter()
        .filter_map(|s| s.bear.as_ref().map(|b| b.wet))
        .collect();
    if let Some(most) = wet.iter().copied().reduce(f32::max).filter(|m| *m > 0.0) {
        let wet_s = wet.iter().filter(|w| **w > 0.05).count();
        let _ = writeln!(
            out,
            "- wet fur (average of the parts): most {most:.2}, more than 0.05 for {wet_s} s"
        );
    }
    bodies.sort_by_key(|b| std::cmp::Reverse(b.1));
    for (body, n) in bodies.iter().take(8) {
        let _ = writeln!(out, "- in {body}: {n} s");
    }
}

fn cave_section(out: &mut String, samples: &[Sample], events: &[Event]) {
    out.push_str("\n## Caves\n\n");
    let inside: Vec<_> = samples.iter().filter_map(|s| s.cave.as_ref()).collect();
    let count = |prefix: &str| {
        events
            .iter()
            .filter(|e| e.kind == "cave" && e.info.starts_with(prefix))
            .count()
    };
    let (enters, misses) = (count("cave_enter"), count("cave_no_collision"));
    if inside.is_empty() && enters == 0 {
        out.push_str("- the bear was not in a cave\n");
        return;
    }
    let _ = writeln!(out, "- time in caves: {} s", inside.len());
    let _ = writeln!(
        out,
        "- cave_enter: {enters}, cave_leave: {}",
        count("cave_leave")
    );
    let _ = writeln!(
        out,
        "- cave_no_collision (a cave chunk with no collision near the bear): {misses}"
    );
    if !inside.is_empty() {
        let n = inside.len() as f32;
        let sky = inside.iter().map(|c| c.sky).sum::<f32>() / n;
        let queue = inside.iter().map(|c| c.queue).max().unwrap_or(0);
        let upload = inside.iter().map(|c| c.upload_ms).fold(0.0f32, f32::max);
        let _ = writeln!(
            out,
            "- average sky visibility {sky:.2}, largest chunk queue {queue}, slowest cave frame {upload:.2} ms (of the samples)"
        );
    }
}

/// The camera probes (S-213): the clips by kind and the worst places.
fn camera_section(out: &mut String, events: &[Event]) {
    out.push_str("\n## Camera\n\n");
    let starts: Vec<&Event> = events.iter().filter(|e| e.kind == "camera_clip").collect();
    let ends: Vec<&Event> = events
        .iter()
        .filter(|e| e.kind == "camera_clip_end")
        .collect();
    if starts.is_empty() && ends.is_empty() {
        out.push_str("- no camera clip: the camera stayed out of the ground and shapes, and the view of the bear was free\n");
        return;
    }
    out.push_str(
        "Kinds: `below_ground` (the camera is below the terrain or the cave floor), `near_plane` (the camera is above it, but the near plane cuts it), `in_shape` (a collision shape touches the near plane), `blocked` (a shape blocks the line to the bear for more than 0.5 s), `in_bear` (the camera is in or at the bear).\n\n",
    );
    for kind in [
        "below_ground",
        "near_plane",
        "in_shape",
        "blocked",
        "in_bear",
    ] {
        let mine = |e: &&&Event| e.info.starts_with(kind);
        let n = starts.iter().filter(mine).count();
        if n > 0 {
            let _ = writeln!(out, "- {kind}: {n} clips");
        }
    }
    let _ = writeln!(
        out,
        "- pictures: {} (see the `shot` column)\n",
        starts.iter().filter(|e| e.shot.is_some()).count()
    );
    out.push_str("| time | clip | bear | picture |\n|---|---|---|---|\n");
    let mut shown: Vec<&&Event> = starts.iter().collect();
    // Clips in a loading time or with no picture go last.
    shown.sort_by_key(|e| (e.loading, e.shot.is_none()));
    for e in shown.iter().take(10) {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} |",
            clock(e.t),
            e.info.replace('|', "/"),
            place(e.pos),
            e.shot.as_deref().unwrap_or("-")
        );
    }
    if !ends.is_empty() {
        out.push_str("\nThe longest or deepest clips (end events):\n\n");
        let mut worst: Vec<&&Event> = ends.iter().collect();
        worst.sort_by(|a, b| b.value.unwrap_or(0.0).total_cmp(&a.value.unwrap_or(0.0)));
        for e in worst.iter().take(5) {
            let _ = writeln!(out, "- {} at {}: {}", clock(e.t), place(e.pos), e.info);
        }
    }
}

fn count<'a>(list: &mut Vec<(&'a str, &'a str, usize)>, limb: &'a str, what: &'a str) {
    match list.iter_mut().find(|c| c.0 == limb && c.1 == what) {
        Some(c) => c.2 += 1,
        None => list.push((limb, what, 1)),
    }
}

fn event_section(out: &mut String, events: &[Event]) {
    out.push_str("\n## All events\n\n");
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for e in events {
        match counts.iter_mut().find(|(k, _)| *k == e.kind) {
            Some((_, n)) => *n += 1,
            None => counts.push((&e.kind, 1)),
        }
    }
    let list: Vec<String> = counts.iter().map(|(k, n)| format!("{k} {n}")).collect();
    let _ = writeln!(out, "Counts: {}.\n", list.join(", "));
    if events.is_empty() {
        return;
    }
    out.push_str("| time | kind | info | place | shot |\n|---|---|---|---|---|\n");
    for e in events.iter().take(MAX_EVENT_ROWS) {
        let loading = match (e.loading, e.own) {
            (true, _) => " (loading)",
            (_, true) => " (recorder)",
            _ => "",
        };
        let _ = writeln!(
            out,
            "| {} | {} | {}{loading} | {} | {} |",
            clock(e.t),
            e.kind,
            e.info.replace('|', "/"),
            place(e.pos),
            e.shot.as_deref().unwrap_or("-")
        );
    }
    if events.len() > MAX_EVENT_ROWS {
        let _ = writeln!(
            out,
            "\n{} more events are in `events.jsonl`.",
            events.len() - MAX_EVENT_ROWS
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playtest::stats::FrameSummary;
    use serde_json::json;

    fn event(t: f64, kind: &str, value: Option<f64>, loading: bool) -> Event {
        Event {
            t,
            kind: kind.into(),
            info: format!("{kind} info"),
            value,
            pos: Some([1.0, 2.0, 3.0]),
            shot: None,
            loading,
            own: false,
            parts: None,
        }
    }

    #[test]
    fn report_has_the_main_parts() {
        let session = json!({
            "build": "abc1234",
            "started": "2026-11-14T15:30:02",
            "hardware": {"cpu": "Test CPU", "gpu": "Test GPU"},
            "settings": {"renderer": "mobile"},
            "recipe": {"version": 1, "mode": "seeded", "text": "Seed 7: wet +0.8"},
        });
        let samples: Vec<Sample> = (1..=3)
            .map(|i| Sample {
                t: i as f64,
                frames: FrameSummary {
                    fps: if i == 2 { 40.0 } else { 60.0 },
                    avg_ms: 16.6,
                    p95_ms: 17.0,
                    max_ms: 20.0,
                },
                draw_calls: 100 * i,
                ..Default::default()
            })
            .collect();
        let mut events = vec![
            event(0.5, "hitch", Some(400.0), true),
            event(1.0, "zone", None, false),
            event(2.0, "mark", Some(1.0), false),
        ];
        for i in 0..12 {
            events.push(event(2.0 + i as f64, "hitch", Some(60.0 + i as f64), false));
        }
        let mut hist = FrameHistogram::default();
        for _ in 0..100 {
            hist.add(16.6);
        }
        let text = make_report(&ReportInput {
            session: &session,
            samples: &samples,
            events: &events,
            histogram: Some(&hist),
            quit_normally: true,
        });
        assert!(text.contains("build: abc1234"), "{text}");
        assert!(
            text.contains("- recipe: version 1, seeded, Seed 7: wet +0.8"),
            "{text}"
        );
        // The recipe line is in the first lines, before the hardware.
        assert!(text.find("- recipe:").unwrap() < text.find("## Hardware").unwrap());
        assert!(text.contains("cpu: Test CPU"));
        assert!(text.contains("1% low 60.1"), "{text}");
        assert!(text.contains("seconds below 55 fps: 1 of 3"));
        assert!(
            text.contains("12 hitches in play. Not in this list: 1 while a zone loaded, 0 after")
        );
        // The worst hitch is first, and only 10 show.
        let table = text.split("## The 10 worst hitches").nth(1).unwrap();
        let table = table.split("## Marks").next().unwrap();
        assert_eq!(table.matches("| hitch info |").count(), 10);
        assert!(table.find("| 71 |").unwrap() < table.find("| 70 |").unwrap());
        assert!(text.contains("mark 1 at 00:02.0"));
        assert!(text.contains("marks/mark-01.jsonl"));
        assert!(text.contains("Counts: hitch 13, zone 1, mark 1."));
    }

    #[test]
    fn tests_are_added_at_the_end() {
        let mut report = String::from("# Playtest report\n");
        append_tests(&mut report, &[]);
        assert_eq!(report, "# Playtest report\n");
        append_tests(&mut report, &["### Test: A\n".into(), "### Test: B".into()]);
        assert!(report.contains("## Tests"));
        assert!(report.find("### Test: A").unwrap() < report.find("### Test: B").unwrap());
    }

    #[test]
    fn report_counts_the_tumbles_and_the_torn_seams() {
        let bear = |info: &str| Event {
            kind: "bear".into(),
            info: info.into(),
            ..Default::default()
        };
        let events = vec![
            bear("tumble:land:9.5m/s"),
            bear("seam:LeftLeg:torn"),
            bear("get_up:1.5s"),
            bear("tumble:land:14.0m/s"),
            bear("seam:LeftLeg:detached"),
            bear("limb_lost:LeftLeg"),
            bear("get_up:2.5s"),
            bear("limb_sewn:LeftLeg"),
            bear("tumble:dev:5.2m/s"),
        ];
        let mut out = String::new();
        tumble_section(&mut out, &events);
        assert!(out.contains("- tumble land: 2, fastest 14.0 m/s"), "{out}");
        assert!(out.contains("- tumble dev: 1, fastest 5.2 m/s"), "{out}");
        assert!(out.contains("mean 2.0 s, longest 2.5 s"), "{out}");
        assert!(out.contains("- LeftLeg: torn 1"), "{out}");
        assert!(out.contains("- LeftLeg: lost 1"), "{out}");
        assert!(out.contains("- LeftLeg: sewn 1"), "{out}");

        let mut out = String::new();
        tumble_section(&mut out, &[bear("jump")]);
        assert!(out.contains("no tumble"));
    }

    #[test]
    fn report_counts_the_obstacle_events_by_type() {
        let bear = |info: &str| Event {
            kind: "bear".into(),
            info: info.into(),
            ..Default::default()
        };
        let events = vec![
            bear("jump"),
            bear("obstacle:hit:rolling_stones:#12"),
            bear("obstacle:hit:rolling_stones:#12"),
            bear("obstacle:fall:ash_crust:#3"),
            bear("obstacle:escape:ash_crust:#4"),
            bear("obstacle:launch:vent_launch:#150"),
        ];
        let mut out = String::new();
        obstacle_section(&mut out, &events);
        assert!(out.contains("- ash_crust: escape 1, fall 1,"), "{out}");
        assert!(out.contains("- rolling_stones: hit 2,"), "{out}");
        assert!(out.contains("- vent_launch: launch 1,"), "{out}");

        let mut out = String::new();
        obstacle_section(&mut out, &[bear("jump")]);
        assert!(out.contains("no obstacle did anything"));
    }

    #[test]
    fn report_after_a_crash() {
        let session = json!({});
        let samples = vec![Sample {
            t: 1.0,
            frames: FrameSummary {
                fps: 50.0,
                avg_ms: 20.0,
                p95_ms: 25.0,
                max_ms: 70.0,
            },
            ..Default::default()
        }];
        let text = make_report(&ReportInput {
            session: &session,
            samples: &samples,
            events: &[],
            histogram: None,
            quit_normally: false,
        });
        assert!(text.contains("normal quit: no"));
        assert!(text.contains("average 50.0, worst frame 70.0 ms"), "{text}");
        assert!(text.contains("(not recorded)"));
    }

    #[test]
    fn clock_text() {
        assert_eq!(clock(0.0), "00:00.0");
        assert_eq!(clock(75.25), "01:15.2");
    }

    #[test]
    fn report_counts_the_time_in_water() {
        use crate::playtest::{BearSample, WaterSample};
        let in_water = |t: f64, state: &str| Sample {
            t,
            bear: Some(BearSample {
                wet: 0.6,
                water: Some(WaterSample {
                    body: 3,
                    kind: "lake".into(),
                    depth: 1.2,
                    state: state.into(),
                    viscosity: 0.1,
                    flow_mps: 0.0,
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let samples = vec![
            in_water(1.0, "wade"),
            in_water(2.0, "swim"),
            in_water(3.0, "swim"),
        ];
        let bear = |info: &str| Event {
            kind: "bear".into(),
            info: info.into(),
            ..Default::default()
        };
        let events = vec![
            bear("swim_start:#3:lake"),
            bear("bank_exit:0.12m"),
            bear("bank_stuck:#3"),
        ];
        let mut out = String::new();
        water_section(&mut out, &samples, &events);
        assert!(out.contains("- swim: 2 s"), "{out}");
        assert!(out.contains("- wade: 1 s"), "{out}");
        assert!(out.contains("- swim starts: 1"), "{out}");
        assert!(out.contains("- bank exits (pull-ups): 1"), "{out}");
        assert!(out.contains("(`bank_stuck`): 1"), "{out}");
        assert!(
            out.contains("wet fur (average of the parts): most 0.60"),
            "{out}"
        );
        assert!(out.contains("- in lake #3 (viscosity 0.10): 3 s"), "{out}");
        let mut dry = String::new();
        water_section(&mut dry, &[], &[]);
        assert!(dry.contains("not in water"));
    }

    #[test]
    fn report_counts_the_cave_events() {
        use crate::playtest::CaveSample;
        let samples: Vec<Sample> = (0..4)
            .map(|i| Sample {
                t: i as f64,
                cave: (i > 0).then(|| CaveSample {
                    sky: 0.5,
                    queue: i,
                    upload_ms: 0.2,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect();
        let ev = |info: &str| Event {
            kind: "cave".into(),
            info: info.into(),
            ..Default::default()
        };
        let events = vec![
            ev("cave_enter:sky=0.80"),
            ev("cave_no_collision:2"),
            ev("cave_leave"),
        ];
        let mut out = String::new();
        cave_section(&mut out, &samples, &events);
        assert!(out.contains("- time in caves: 3 s"), "{out}");
        assert!(out.contains("- cave_enter: 1, cave_leave: 1"), "{out}");
        assert!(out.contains("near the bear): 1"), "{out}");
        assert!(out.contains("largest chunk queue 3"), "{out}");
        let mut none = String::new();
        cave_section(&mut none, &[], &[]);
        assert!(none.contains("not in a cave"));
    }

    #[test]
    fn report_lists_the_camera_clips() {
        let ev = |kind: &str, info: &str, value: f64, shot: Option<&str>| Event {
            kind: kind.into(),
            info: info.into(),
            value: Some(value),
            pos: Some([10.0, 2.0, -5.0]),
            shot: shot.map(String::from),
            ..Default::default()
        };
        let events = vec![
            ev(
                "camera_clip",
                "below_ground: the camera is 0.12 m below the ground",
                0.12,
                Some("0003-00m10s-camera.jpg"),
            ),
            ev(
                "camera_clip_end",
                "below_ground: 1.5 s, deepest 0.40 m",
                0.4,
                None,
            ),
            ev(
                "camera_clip",
                "blocked: StaticBody3D rock blocks the line",
                0.0,
                None,
            ),
        ];
        let mut out = String::new();
        camera_section(&mut out, &events);
        assert!(out.contains("## Camera"), "{out}");
        assert!(out.contains("- below_ground: 1 clips"), "{out}");
        assert!(out.contains("- blocked: 1 clips"), "{out}");
        assert!(out.contains("0003-00m10s-camera.jpg"), "{out}");
        assert!(out.contains("deepest 0.40 m"), "{out}");
        let mut none = String::new();
        camera_section(&mut none, &[]);
        assert!(none.contains("no camera clip"), "{none}");
    }
}

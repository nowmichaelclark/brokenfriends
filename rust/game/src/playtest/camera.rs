//! The camera probes of the playtest recorder and the autoplay bot
//! (S-213, `plan/diagnostics.md`, "Finding bugs"). No Godot here.
//!
//! The Godot part is `crate::camera_probe`. It reads the world and
//! gives this module the numbers of one frame. This module has the
//! geometry (the corners of the near plane against the ground), the
//! time rules (the line of sight must be blocked for 0.5 s) and the
//! episodes: one start event and one end event for each clip.
//!
//! Five kinds of clip:
//! - `below_ground`: the camera is below the terrain or the cave floor.
//! - `near_plane`: the camera is above the ground, but a corner of its
//!   near plane is below it. The picture shows a hole in the ground.
//! - `in_shape`: a collision shape touches the box from the camera to the near plane.
//! - `blocked`: a shape blocks the line from the camera to the bear for
//!   longer than `blocked_seconds`.
//! - `in_bear`: the camera is in or at the bear (nearer than
//!   `bear_near_m` to its middle). The shape test leaves the bear out, so
//!   it needs its own kind (Mikey's marks 5 and 6 of 2026-11-29).

use serde::Serialize;

/// The limits of the camera probes.
#[derive(Clone, Debug)]
pub struct CameraParams {
    /// A point is "below the ground" this far below it, in metres. The
    /// Rust heightmap and the Terrain3D mesh differ by some centimetres.
    pub tolerance_m: f32,
    /// The line from the camera to the bear must be blocked this long
    /// before it is a clip, in seconds.
    pub blocked_seconds: f64,
    /// A clip that stops for less than this time does not end the
    /// episode, in seconds. A flicker is one clip.
    pub hold_seconds: f64,
    /// The camera is in the bear when it is nearer than this to the
    /// middle of the bear, in metres. The bear is 0.40 m tall.
    pub bear_near_m: f32,
}

/// The height of the middle of the bear above its feet, in metres.
pub const BEAR_MIDDLE_M: f32 = 0.2;

impl Default for CameraParams {
    fn default() -> Self {
        Self {
            tolerance_m: 0.02,
            blocked_seconds: 0.5,
            hold_seconds: 0.2,
            bear_near_m: 0.3,
        }
    }
}

/// The kinds of camera clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub enum ClipKind {
    BelowGround,
    NearPlane,
    InShape,
    Blocked,
    InBear,
}

impl ClipKind {
    pub const ALL: [ClipKind; 5] = [
        ClipKind::BelowGround,
        ClipKind::NearPlane,
        ClipKind::InShape,
        ClipKind::Blocked,
        ClipKind::InBear,
    ];

    /// The name in the report and the event.
    pub fn name(self) -> &'static str {
        match self {
            ClipKind::BelowGround => "below_ground",
            ClipKind::NearPlane => "near_plane",
            ClipKind::InShape => "in_shape",
            ClipKind::Blocked => "blocked",
            ClipKind::InBear => "in_bear",
        }
    }

    /// The camera shows the inside of the ground or of a shape. These
    /// kinds count for the limit of the build. `blocked` does not: it is
    /// a view that a thing blocks, and it can be a short, normal event.
    pub fn is_through(self) -> bool {
        self != ClipKind::Blocked
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// The camera as the geometry check needs it.
#[derive(Clone, Copy, Debug)]
pub struct CameraView {
    pub pos: [f32; 3],
    /// The direction that the camera looks, length 1.
    pub forward: [f32; 3],
    /// The up direction of the camera, length 1, square to `forward`.
    pub up: [f32; 3],
    /// The vertical field of view, in degrees.
    pub fov_y_deg: f32,
    /// The width of the picture divided by its height.
    pub aspect: f32,
    /// The distance of the near plane, in metres.
    pub near: f32,
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl CameraView {
    /// The half size of the near plane: (half width, half height), in metres.
    pub fn near_half_size(&self) -> (f32, f32) {
        let half_h = self.near * (self.fov_y_deg.to_radians() * 0.5).tan();
        (half_h * self.aspect, half_h)
    }

    /// The distance from the camera to a corner of the near plane, in
    /// metres. A sphere of this radius at the camera holds the near
    /// plane.
    pub fn near_radius(&self) -> f32 {
        let (w, h) = self.near_half_size();
        (self.near * self.near + w * w + h * h).sqrt()
    }

    /// The 3 by 3 points of the near plane: the corners, the middles of
    /// the edges and the centre. Row by row, from the bottom left.
    pub fn near_plane_points(&self) -> [[f32; 3]; 9] {
        let right = cross(self.forward, self.up);
        let (w, h) = self.near_half_size();
        let centre = add(self.pos, scale(self.forward, self.near));
        let mut out = [[0.0; 3]; 9];
        for (i, p) in out.iter_mut().enumerate() {
            let sx = (i % 3) as f32 - 1.0;
            let sy = (i / 3) as f32 - 1.0;
            *p = add(centre, add(scale(right, sx * w), scale(self.up, sy * h)));
        }
        out
    }
}

/// What the ground check found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundClip {
    /// `BelowGround` or `NearPlane`.
    pub kind: ClipKind,
    /// How far the deepest point is below the ground, in metres.
    pub depth: f32,
    /// The deepest point.
    pub at: [f32; 3],
}

/// Checks the camera against the ground. `floor(x, y, z)` gives the
/// height of the floor for a point (the heightmap, or the floor of a
/// cave: `BfTerrain::floor_at`). Gives `None` if the camera and its
/// near plane are above it.
///
/// The cost is one `floor` call in the normal case. The near plane
/// points need the call only if the camera is within the radius of the
/// near plane of the ground.
pub fn ground_clip(
    view: &CameraView,
    tolerance_m: f32,
    floor: impl Fn(f32, f32, f32) -> f32,
) -> Option<GroundClip> {
    let p = view.pos;
    let depth = floor(p[0], p[1], p[2]) - p[1];
    if depth.is_nan() {
        return None;
    }
    if depth > tolerance_m {
        return Some(GroundClip {
            kind: ClipKind::BelowGround,
            depth,
            at: p,
        });
    }
    // The camera is above the ground. If it is higher than the near
    // plane radius, no point of the plane can be below it, if the
    // ground is flat. A steep ground needs a margin: use two radii.
    if -depth > 2.0 * view.near_radius() + tolerance_m {
        return None;
    }
    let mut worst: Option<GroundClip> = None;
    for q in view.near_plane_points() {
        let d = floor(q[0], q[1], q[2]) - q[1];
        if d > tolerance_m && worst.is_none_or(|w| d > w.depth) {
            worst = Some(GroundClip {
                kind: ClipKind::NearPlane,
                depth: d,
                at: q,
            });
        }
    }
    worst
}

/// Gives how far the camera is from the middle of the bear, if it is
/// nearer than `bear_near_m`: the camera is in or at the bear.
pub fn bear_clip(camera: [f32; 3], feet: [f32; 3], bear_near_m: f32) -> Option<f32> {
    let d = [
        camera[0] - feet[0],
        camera[1] - feet[1] - BEAR_MIDDLE_M,
        camera[2] - feet[2],
    ];
    let distance = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    (distance < bear_near_m).then_some(distance)
}

/// One clip in one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipSample {
    pub kind: ClipKind,
    /// The depth below the ground in metres (0 for the other kinds).
    pub depth: f32,
    /// What the camera is in or what blocks it (a name), or empty.
    pub what: String,
}

/// What the Godot part knows about one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CameraFrame {
    /// The time in seconds. Any clock that does not stop.
    pub t: f64,
    pub camera: [f32; 3],
    /// The feet of the bear, if there is a bear.
    pub bear: Option<[f32; 3]>,
    /// The clips of this frame. At most one of each kind.
    pub clips: Vec<ClipSample>,
}

/// One clip from start to end.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ClipEpisode {
    pub kind: ClipKind,
    /// The time of the first frame (the time that the line was first
    /// blocked, for `blocked`).
    pub start_t: f64,
    pub seconds: f64,
    /// The deepest point below the ground, in metres.
    pub max_depth: f32,
    /// The camera at the deepest point (at the end for `blocked`).
    pub camera: [f32; 3],
    /// The feet of the bear at that time.
    pub bear: Option<[f32; 3]>,
    pub what: String,
}

impl ClipEpisode {
    /// A number to sort the worst clips: the depth for the ground, the
    /// seconds for the others.
    pub fn score(&self) -> f32 {
        match self.kind {
            ClipKind::BelowGround | ClipKind::NearPlane => self.max_depth,
            _ => self.seconds as f32,
        }
    }
}

/// Something that the camera detector found.
#[derive(Clone, Debug, PartialEq)]
pub enum CameraFound {
    /// A clip starts (for `blocked`: it is blocked for `blocked_seconds`).
    Start {
        kind: ClipKind,
        depth: f32,
        what: String,
        camera: [f32; 3],
    },
    /// A clip ended.
    End(ClipEpisode),
}

#[derive(Clone, Debug, Default)]
struct Track {
    /// The time of the first frame of this clip, if it runs.
    since: Option<f64>,
    /// The time of the last frame with this clip.
    last: f64,
    /// The episode, when it has started.
    episode: Option<ClipEpisode>,
}

/// The memory of the camera probes.
#[derive(Clone, Debug, Default)]
pub struct CameraDetector {
    pub params: CameraParams,
    tracks: [Track; 5],
}

impl CameraDetector {
    pub fn new(params: CameraParams) -> Self {
        Self {
            params,
            tracks: Default::default(),
        }
    }

    /// Looks at one frame. Gives the starts and the ends.
    pub fn frame(&mut self, f: &CameraFrame) -> Vec<CameraFound> {
        let mut found = Vec::new();
        for kind in ClipKind::ALL {
            let sample = f.clips.iter().find(|c| c.kind == kind);
            let min_seconds = if kind == ClipKind::Blocked {
                self.params.blocked_seconds
            } else {
                0.0
            };
            let hold = self.params.hold_seconds;
            let track = &mut self.tracks[kind.index()];
            match sample {
                Some(s) => {
                    let since = *track.since.get_or_insert(f.t);
                    track.last = f.t;
                    let seconds = f.t - since;
                    if let Some(ep) = &mut track.episode {
                        ep.seconds = seconds;
                        if s.depth > ep.max_depth || kind == ClipKind::Blocked {
                            ep.max_depth = ep.max_depth.max(s.depth);
                            ep.camera = f.camera;
                            ep.bear = f.bear;
                        }
                        if ep.what.is_empty() {
                            ep.what = s.what.clone();
                        }
                    } else if seconds >= min_seconds {
                        track.episode = Some(ClipEpisode {
                            kind,
                            start_t: since,
                            seconds,
                            max_depth: s.depth,
                            camera: f.camera,
                            bear: f.bear,
                            what: s.what.clone(),
                        });
                        found.push(CameraFound::Start {
                            kind,
                            depth: s.depth,
                            what: s.what.clone(),
                            camera: f.camera,
                        });
                    }
                }
                None => {
                    if track.since.is_some() && f.t - track.last >= hold {
                        track.since = None;
                        if let Some(ep) = track.episode.take() {
                            found.push(CameraFound::End(ep));
                        }
                    }
                }
            }
        }
        found
    }

    /// Ends all running episodes (at the end of a seed or a session).
    pub fn flush(&mut self) -> Vec<CameraFound> {
        let mut found = Vec::new();
        for track in &mut self.tracks {
            track.since = None;
            if let Some(ep) = track.episode.take() {
                found.push(CameraFound::End(ep));
            }
        }
        found
    }
}

/// How many worst places of each kind the counts keep.
pub const WORST_PER_KIND: usize = 3;

/// The camera counts of one seed in an autoplay run.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CameraCounts {
    pub below_ground: u32,
    pub near_plane: u32,
    pub in_shape: u32,
    pub blocked: u32,
    pub in_bear: u32,
    /// The worst places, `WORST_PER_KIND` for each kind, worst first.
    pub worst: Vec<Place>,
}

/// The place of a clip in an autoplay run.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Place {
    pub episode: ClipEpisode,
    /// The task that played when the clip started, or empty.
    pub task: String,
}

impl CameraCounts {
    /// Counts the start of a clip.
    pub fn start(&mut self, kind: ClipKind) {
        match kind {
            ClipKind::BelowGround => self.below_ground += 1,
            ClipKind::NearPlane => self.near_plane += 1,
            ClipKind::InShape => self.in_shape += 1,
            ClipKind::Blocked => self.blocked += 1,
            ClipKind::InBear => self.in_bear += 1,
        }
    }

    /// Keeps the place of a clip that ended, if it is one of the worst.
    pub fn end(&mut self, episode: ClipEpisode, task: &str) {
        self.worst.push(Place {
            episode,
            task: task.to_string(),
        });
        let mut keep = Vec::new();
        for k in ClipKind::ALL {
            let mut of_kind: Vec<Place> = self
                .worst
                .iter()
                .filter(|p| p.episode.kind == k)
                .cloned()
                .collect();
            of_kind.sort_by(|a, b| b.episode.score().total_cmp(&a.episode.score()));
            of_kind.truncate(WORST_PER_KIND);
            keep.extend(of_kind);
        }
        self.worst = keep;
    }

    /// The clips that show the inside of the ground or of a shape.
    pub fn through(&self) -> u32 {
        self.below_ground + self.near_plane + self.in_shape + self.in_bear
    }

    pub fn total(&self) -> u32 {
        self.through() + self.blocked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_at_the_head_of_the_bear_is_in_the_bear() {
        // Mikey's mark 5 (2026-11-29, seed 12): the camera was 0.35 m
        // above the feet, at the head. The normal camera is 1.8 m away.
        let feet = [177.7, 358.1, 79.1];
        let near = bear_clip([177.75, 358.45, 79.1], feet, 0.3);
        assert!(near.is_some_and(|d| d < 0.2), "{near:?}");
        assert_eq!(bear_clip([179.2, 358.9, 80.0], feet, 0.3), None);
    }

    fn view(pos: [f32; 3], forward: [f32; 3], up: [f32; 3]) -> CameraView {
        CameraView {
            pos,
            forward,
            up,
            fov_y_deg: 75.0,
            aspect: 16.0 / 9.0,
            near: 0.03,
        }
    }

    #[test]
    fn near_plane_size() {
        let v = view([0.0; 3], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        let (w, h) = v.near_half_size();
        assert!((h - 0.03 * 0.767).abs() < 1e-3, "{h}");
        assert!((w / h - 16.0 / 9.0).abs() < 1e-4);
        assert!(v.near_radius() > 0.03 && v.near_radius() < 0.07);
        let pts = v.near_plane_points();
        // The centre is in front of the camera.
        assert!((pts[4][2] + 0.03).abs() < 1e-6 && pts[4][0].abs() < 1e-6);
        // The bottom left corner is left and below.
        assert!(pts[0][0] < 0.0 && pts[0][1] < 0.0);
        assert!(pts[8][0] > 0.0 && pts[8][1] > 0.0);
        // The right of a camera that looks to -z is +x.
        assert!(pts[2][0] > 0.0);
    }

    #[test]
    fn camera_below_the_ground() {
        let v = view([0.0, 4.9, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        let c = ground_clip(&v, 0.02, |_, _, _| 5.0).unwrap();
        assert_eq!(c.kind, ClipKind::BelowGround);
        assert!((c.depth - 0.1).abs() < 1e-5);
    }

    #[test]
    fn above_a_flat_ground_is_clear() {
        let v = view([0.0, 5.15, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        assert_eq!(ground_clip(&v, 0.02, |_, _, _| 5.0), None);
        // Looking down at the ground from 0.5 m: clear.
        let v = view([0.0, 5.5, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]);
        assert_eq!(ground_clip(&v, 0.02, |_, _, _| 5.0), None);
    }

    #[test]
    fn a_wall_cuts_the_near_plane() {
        // The ground rises with 1 m for each metre in -z: a 45 degree
        // slope. The camera is above it by 0.01 m, and looks down the
        // slope... no, up the slope: the near plane is in the slope.
        let slope = |_x: f32, _y: f32, z: f32| -z;
        let v = view([0.0, 0.04, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        // Camera: floor at z=0 is 0, the camera is 0.04 above. The
        // near plane at z = -0.03 has floor 0.03: its low edge is at
        // y = 0.04 - 0.023 = 0.017, so it is below the floor.
        let c = ground_clip(&v, 0.005, slope).unwrap();
        assert_eq!(c.kind, ClipKind::NearPlane, "{c:?}");
        assert!(c.depth > 0.005 && c.depth < 0.03, "{c:?}");
        // The deepest point is on the bottom row.
        assert!(c.at[1] < 0.03);
        // Higher up, the plane is clear.
        let v = view([0.0, 0.2, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        assert_eq!(ground_clip(&v, 0.005, slope), None);
    }

    #[test]
    fn far_above_the_ground_costs_one_call() {
        let calls = std::cell::Cell::new(0);
        let v = view([0.0, 9.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        let r = ground_clip(&v, 0.02, |_, _, _| {
            calls.set(calls.get() + 1);
            5.0
        });
        assert_eq!(r, None);
        assert_eq!(calls.get(), 1);
        // Near the ground: the camera and the 9 points.
        let calls = std::cell::Cell::new(0);
        let v = view([0.0, 5.1, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        ground_clip(&v, 0.02, |_, _, _| {
            calls.set(calls.get() + 1);
            5.0
        });
        assert_eq!(calls.get(), 10);
    }

    fn frame(t: f64, clips: Vec<ClipSample>) -> CameraFrame {
        CameraFrame {
            t,
            camera: [t as f32, 0.0, 0.0],
            bear: Some([0.0, 0.0, 0.0]),
            clips,
        }
    }

    fn ground(depth: f32) -> ClipSample {
        ClipSample {
            kind: ClipKind::BelowGround,
            depth,
            what: String::new(),
        }
    }

    fn blocked() -> ClipSample {
        ClipSample {
            kind: ClipKind::Blocked,
            depth: 0.0,
            what: "StaticBody3D rock".into(),
        }
    }

    #[test]
    fn an_episode_has_a_start_and_an_end() {
        let mut d = CameraDetector::default();
        assert!(d.frame(&frame(1.0, vec![])).is_empty());
        let s = d.frame(&frame(1.1, vec![ground(0.1)]));
        assert!(matches!(
            s[..],
            [CameraFound::Start {
                kind: ClipKind::BelowGround,
                ..
            }]
        ));
        // It goes deeper, then stops.
        assert!(d.frame(&frame(1.2, vec![ground(0.4)])).is_empty());
        assert!(d.frame(&frame(1.3, vec![ground(0.2)])).is_empty());
        // A gap shorter than the hold time does not end it.
        assert!(d.frame(&frame(1.4, vec![])).is_empty());
        assert!(d.frame(&frame(1.45, vec![ground(0.1)])).is_empty());
        assert!(d.frame(&frame(1.5, vec![])).is_empty());
        let e = d.frame(&frame(1.8, vec![]));
        let [CameraFound::End(ep)] = &e[..] else {
            panic!("{e:?}");
        };
        assert_eq!(ep.kind, ClipKind::BelowGround);
        assert!((ep.max_depth - 0.4).abs() < 1e-6);
        assert!((ep.camera[0] - 1.2).abs() < 1e-6, "{:?}", ep.camera);
        assert!((ep.seconds - 0.35).abs() < 1e-6, "{}", ep.seconds);
        // A new clip is a new episode.
        let s = d.frame(&frame(5.0, vec![ground(0.1)]));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn blocked_needs_half_a_second() {
        let mut d = CameraDetector::default();
        let mut t = 0.0;
        let mut starts = 0;
        // Blocked for 0.4 s: no event.
        while t < 0.4 {
            t += 1.0 / 60.0;
            starts += d.frame(&frame(t, vec![blocked()])).len();
        }
        assert_eq!(starts, 0);
        // Free for a moment, blocked for 0.3 s: the time starts again.
        for _ in 0..30 {
            t += 1.0 / 60.0;
            starts += d.frame(&frame(t, vec![])).len();
        }
        let from = t;
        while t < from + 0.45 {
            t += 1.0 / 60.0;
            starts += d.frame(&frame(t, vec![blocked()])).len();
        }
        assert_eq!(starts, 0);
        // Blocked for 0.6 s: one start, at 0.5 s.
        let mut starts = Vec::new();
        for _ in 0..30 {
            t += 1.0 / 60.0;
            starts.extend(d.frame(&frame(t, vec![blocked()])));
        }
        assert_eq!(starts.len(), 1, "{starts:?}");
        // The end event says how long it was.
        let end = d.flush();
        let [CameraFound::End(ep)] = &end[..] else {
            panic!("{end:?}");
        };
        assert!(ep.seconds > 0.5 && ep.seconds < 1.1, "{}", ep.seconds);
        assert_eq!(ep.what, "StaticBody3D rock");
        assert!(d.flush().is_empty());
    }

    #[test]
    fn kinds_are_separate() {
        let mut d = CameraDetector::default();
        let near = ClipSample {
            kind: ClipKind::NearPlane,
            depth: 0.05,
            what: String::new(),
        };
        let s = d.frame(&frame(1.0, vec![near, ground(0.1)]));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn counts_keep_the_worst() {
        let mut c = CameraCounts::default();
        for (i, depth) in [0.1f32, 0.9, 0.3, 0.5, 0.2].iter().enumerate() {
            c.start(ClipKind::BelowGround);
            c.end(
                ClipEpisode {
                    kind: ClipKind::BelowGround,
                    start_t: i as f64,
                    seconds: 1.0,
                    max_depth: *depth,
                    camera: [0.0; 3],
                    bear: None,
                    what: String::new(),
                },
                "walk",
            );
        }
        assert_eq!(c.below_ground, 5);
        assert_eq!(c.worst.len(), WORST_PER_KIND);
        assert!((c.worst[0].episode.max_depth - 0.9).abs() < 1e-6);
        assert!((c.worst[2].episode.max_depth - 0.3).abs() < 1e-6);
        assert_eq!(c.through(), 5);
        c.start(ClipKind::Blocked);
        assert_eq!(c.through(), 5);
        assert_eq!(c.total(), 6);
    }
}

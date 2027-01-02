//! The bear course: the cases, the stage and the script, with no Godot
//! types. The node is `crate::bear_course::BfBearCourse`.
//!
//! A **case** is one short run of the bear: a place, the limbs that it
//! lost, and a script. A script has steps with `;` between them. A step is
//! `controls until #label`:
//!
//! - **Controls** with `+` between them: `0` (no stick), `f` `b` `l` `r`
//!   (`fl`, `fr`, `bl`, `br`) for the stick, from the way of the case, or
//!   `a45` (an angle in degrees, to the left), `half` (the stick half way),
//!   `s90` (the stick turns 90 degrees each second), `jog`, `jump`, `drop`
//!   (the let-go button, that also dives), `rope` (the button of the rope),
//!   `up` and `down` (along the rope): the keys R, E and Q. `lt`, `rt`, `x` and
//!   `y` are the gamepad: aim, throw, plant and down, up. `lb` puts a limb back
//!   on, and `off-Lr` takes limbs off at the start of the step (the letters of
//!   `Case::lost`; `torn-Lr` leaves them on a thread). All buttons are held.
//! - **Until**: a time in seconds, or `@what/limit` with a time limit.
//!   `what` is `air`, `land` (on the floor after the air), `climb`, `top`
//!   (on the feet after a climb), `tumble`, `up` (after a tumble), `swim`,
//!   `dive`, `surf` (at the surface after a dive), `dry` (on the feet after
//!   a swim), `rope` (hangs on it), `rise` (ahead and up in a swing),
//!   `floor`, or `z2.5` (2.5 m along the way).
//! - **Label**: a name of the change that starts here, for the table.
//!
//! The end of a step waits for what the bear does, not only for a time.
//! So a faster or a slower bear still gets to the same wall, and two
//! builds can be compared.

/// Where a case runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A piece of the built stage.
    Stage(Piece),
    /// The shore of the largest lake: the bear looks at the water.
    Beach,
    /// In the same water, the bear looks at the shore.
    Offshore,
    /// A built jetty in the same lake, 0.22 m above the water.
    Jetty,
    /// In the water in front of the jetty: the bear looks at it.
    JettyWater,
    /// The jetty, with a beam high over the water for the rope.
    JettyBeam,
    /// A real hill of 25 to 42 degrees, from its foot.
    HillUp,
    /// The same hill, from its top.
    HillDown,
    /// The same hill, along its side.
    HillSide,
    /// The foot of a real face that is too steep to walk.
    Cliff,
    /// The top edge of a real face that is too steep to stand on.
    Edge,
    /// Rough real ground.
    Rough,
}

impl Place {
    /// On the ground of a zone, and not on the stage.
    pub fn real(self) -> bool {
        !matches!(self, Place::Stage(_))
    }
}

/// A piece of the stage. Each piece has its own lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Flat,
    /// A block of this height in centimetres. The bear starts on it.
    Drop(u32),
    Gap,
    Steps,
    /// Up a slope, over a top of 2 m and down again. The slope in degrees.
    Hill(u32),
    /// A slope of 35 degrees across the way.
    Side,
    /// A top, then a face of 60 degrees down.
    Steep,
    /// A vertical wall of 1.8 m with a long top.
    Wall,
    /// A face of 62 degrees with the grip of ash rock (0.45).
    Slick,
    /// A slope up, a gap, a wall, a slope down and a drop, one after the other.
    Circuit,
    /// A high beam for the rope, over the flat floor.
    RopeFlat,
    /// Two beams, one after the other.
    RopeTwo,
    /// From a block under a beam to a face of 55 degrees.
    RopeSlide,
    /// A beam before a wall of 5 m.
    RopeWall,
    /// A block of 5 m with an edge to hang from.
    RopeEdge,
    /// The same with 12 m, for the rappel.
    RopeCliff,
    /// A wall that no paw holds, with the grip of a very slippery one (0.1).
    Slippery,
}

/// All pieces, in the order of their lanes.
pub const PIECES: [Piece; 22] = [
    Piece::Flat,
    Piece::Drop(40),
    Piece::Drop(80),
    Piece::Drop(110),
    Piece::Drop(200),
    Piece::Gap,
    Piece::Steps,
    Piece::Hill(25),
    Piece::Hill(42),
    Piece::Side,
    Piece::Steep,
    Piece::Wall,
    Piece::Slick,
    Piece::Circuit,
    // The place where a bear loses its limbs before a case.
    Piece::Drop(1),
    Piece::RopeFlat,
    Piece::RopeTwo,
    Piece::RopeSlide,
    Piece::RopeWall,
    Piece::RopeEdge,
    Piece::RopeCliff,
    Piece::Slippery,
];
/// The stage is over the middle of these first pieces, so more pieces at the
/// end do not move the old ones.
pub const FIRST_PIECES: usize = 15;

/// The distance between two lanes, in metres.
pub const LANE_M: f32 = 9.0;
/// The width of a piece in its lane, in metres.
const WIDE_M: f32 = 2.0;

impl Piece {
    /// The middle of the lane, in metres from the first lane.
    pub fn lane_x(self) -> f32 {
        let i = PIECES.iter().position(|p| *p == self).unwrap_or(0);
        i as f32 * LANE_M
    }

    /// Where the bear starts: the height and the place along the lane.
    pub fn start(self) -> (f32, f32) {
        match self {
            Piece::Drop(cm) => (cm as f32 / 100.0, 0.0),
            Piece::Gap => (0.6, 0.0),
            Piece::Side => (SIDE_TOP_M, 0.0),
            Piece::Steep => (STEEP_TOP_M, 0.0),
            Piece::Slick => (0.0, -1.2),
            Piece::RopeSlide => (5.0, 0.0),
            Piece::RopeEdge => (5.0, 0.0),
            Piece::RopeCliff => (12.0, 0.0),
            _ => (0.0, 0.0),
        }
    }

    /// The solid boxes of the piece, in the space of its lane.
    pub fn boxes(self) -> Vec<Block> {
        match self {
            Piece::Flat => vec![],
            Piece::Drop(cm) => vec![block(cm as f32 / 100.0, -2.0, 1.8)],
            Piece::Gap => vec![block(0.6, -2.0, 2.2), block(0.6, 3.3, 9.0)],
            // Steps of 2, 4, 6, 9, 13 and 18 cm.
            Piece::Steps => {
                let mut top = 0.0;
                let rise = [0.02, 0.04, 0.06, 0.09, 0.13, 0.18];
                (0..rise.len())
                    .map(|i| {
                        top += rise[i];
                        block(top, 1.0 + 0.9 * i as f32, 9.0)
                    })
                    .collect()
            }
            Piece::Hill(deg) => hill(deg as f32, 1.5, 1.2, 2.0),
            Piece::Side => vec![Block {
                size: [8.0, 1.0, 14.0],
                at: [
                    -0.5 * SIDE_DEG.to_radians().sin(),
                    SIDE_TOP_M - 0.5 * SIDE_DEG.to_radians().cos(),
                    4.0,
                ],
                pitch: 0.0,
                roll: SIDE_DEG,
                grip: 1.0,
            }],
            Piece::Steep => {
                let run = STEEP_TOP_M / 60f32.to_radians().tan();
                vec![
                    block(STEEP_TOP_M, -2.0, 1.2),
                    ramp([STEEP_TOP_M, 1.2], [0.0, 1.2 + run], 1.0),
                ]
            }
            Piece::Wall => vec![Block {
                size: [4.0, 1.8, 6.0],
                at: [0.0, 0.9, 4.5],
                ..block(1.8, 1.5, 7.5)
            }],
            Piece::Slick => {
                let run = 3.2 / 62f32.to_radians().tan();
                vec![
                    ramp([0.0, 0.0], [3.2, run], 0.45),
                    block(3.2, run, run + 3.0),
                ]
            }
            Piece::RopeFlat => vec![beam(4.0, 3.2, 7.0)],
            Piece::RopeTwo => vec![beam(4.0, 3.2, 7.0), beam(4.6, 10.0, 15.0)],
            Piece::RopeSlide => {
                let run = 5.5 / 55f32.to_radians().tan();
                vec![
                    block(5.0, -2.0, 2.0),
                    beam(9.0, 3.4, 6.6),
                    ramp([5.5, 7.3], [0.0, 7.3 + run], 1.0),
                ]
            }
            Piece::RopeWall => vec![beam(4.4, 3.2, 6.0), block(5.0, 8.2, 11.0)],
            Piece::RopeEdge => vec![block(5.0, -3.0, 2.0)],
            Piece::RopeCliff => vec![block(12.0, -3.0, 2.0)],
            Piece::Slippery => vec![Block {
                grip: 0.1,
                ..block(1.8, 1.4, 7.0)
            }],
            Piece::Circuit => {
                let down = 1.2 / 33f32.to_radians().tan();
                let end = 9.6 + down;
                vec![
                    // A slope up of 20 degrees to 0.6 m.
                    ramp([0.0, 1.2], [0.6, 2.85], 1.0),
                    block(0.6, 2.85, 4.6),
                    // A gap of 1 m, and a wall of 1.4 m.
                    block(0.6, 5.6, 7.4),
                    block(2.0, 7.4, 9.6),
                    // Down 33 degrees to 0.8 m, then a drop to the floor.
                    ramp([2.0, 9.6], [0.8, end], 1.0),
                    block(0.8, end, end + 1.2),
                ]
            }
        }
    }
}

const SIDE_DEG: f32 = 35.0;
const SIDE_TOP_M: f32 = 3.4;
const STEEP_TOP_M: f32 = 2.4;

/// A solid box: its size, its middle, its turns and its grip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub size: [f32; 3],
    pub at: [f32; 3],
    /// The turn around X in degrees: positive goes up along the way.
    pub pitch: f32,
    /// The turn around Z in degrees.
    pub roll: f32,
    pub grip: f32,
}

/// A level block from the floor to `top`, from `z0` to `z1`.
fn block(top: f32, z0: f32, z1: f32) -> Block {
    Block {
        size: [WIDE_M, top, z1 - z0],
        at: [0.0, 0.5 * top, 0.5 * (z0 + z1)],
        pitch: 0.0,
        roll: 0.0,
        grip: 1.0,
    }
}

/// A beam with its lower side at `under`, from `z0` to `z1`.
fn beam(under: f32, z0: f32, z1: f32) -> Block {
    Block {
        size: [WIDE_M, 0.5, z1 - z0],
        at: [0.0, under + 0.25, 0.5 * (z0 + z1)],
        ..block(under, z0, z1)
    }
}

/// A slope between two points (the height and the place along the way).
fn ramp(from: [f32; 2], to: [f32; 2], grip: f32) -> Block {
    let (dy, dz) = (to[0] - from[0], to[1] - from[1]);
    let angle = dy.atan2(dz);
    let thick = 0.4;
    let middle = [0.5 * (from[0] + to[0]), 0.5 * (from[1] + to[1])];
    Block {
        size: [WIDE_M, thick, dy.hypot(dz)],
        at: [
            0.0,
            middle[0] - 0.5 * thick * angle.cos(),
            middle[1] + 0.5 * thick * angle.sin(),
        ],
        pitch: angle.to_degrees(),
        roll: 0.0,
        grip,
    }
}

fn hill(deg: f32, high: f32, from: f32, flat: f32) -> Vec<Block> {
    let run = high / deg.to_radians().tan();
    let top = from + run;
    vec![
        ramp([0.0, from], [high, top], 1.0),
        block(high, top, top + flat),
        ramp([high, top + flat], [0.0, top + flat + run], 1.0),
    ]
}

/// What the stick and the buttons do in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hold {
    /// The angle of the stick from the way, in degrees to the left, and how
    /// far it is out (0 to 1).
    pub angle: f32,
    pub far: f32,
    /// The stick turns this fast, in degrees each second.
    pub spin: f32,
    pub jog: bool,
    pub jump: bool,
    pub drop: bool,
    /// The button of the rope, and the push along it (1 is up).
    pub rope: bool,
    pub climb: f32,
    /// The left trigger aims, and the right trigger throws. `x` and `y` are
    /// these buttons of the gamepad.
    pub aim: bool,
    pub throw: bool,
    pub x: bool,
    pub y: bool,
    /// The button that puts a limb back on.
    pub sew: bool,
    /// The health that the seam of each limb loses at the start of the step.
    pub off: [f32; 4],
    /// The camera looks from this height, in degrees (below 0: up). `None`: as
    /// always. An aimed throw goes where it looks.
    pub look: Option<f32>,
}

/// What a step waits for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wait {
    Time,
    Air,
    Land,
    Climb,
    Top,
    Tumble,
    Up,
    Swim,
    Dive,
    Surf,
    Dry,
    Rope,
    Rise,
    Floor,
    /// This far along the way, in metres.
    Along(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CourseStep {
    pub hold: Hold,
    pub wait: Wait,
    /// The time of the step, or its limit, in seconds.
    pub limit: f32,
    pub label: String,
}

/// One case of the course.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub name: String,
    pub place: Place,
    /// The limbs that the bear lost: letters of `LRlr` (left arm, right
    /// arm, left leg, right leg).
    pub lost: String,
    pub steps: Vec<CourseStep>,
}

fn parse_hold(text: &str) -> Option<Hold> {
    let mut h = Hold::default();
    let mut half = false;
    for token in text.split('+') {
        let angle = match token {
            "0" => None,
            "f" => Some(0.0),
            "fl" => Some(45.0),
            "l" => Some(90.0),
            "bl" => Some(135.0),
            "b" => Some(180.0),
            "br" => Some(-135.0),
            "r" => Some(-90.0),
            "fr" => Some(-45.0),
            "half" => {
                half = true;
                None
            }
            "jog" => {
                h.jog = true;
                None
            }
            "jump" => {
                h.jump = true;
                None
            }
            "drop" => {
                h.drop = true;
                None
            }
            "rope" => {
                h.rope = true;
                None
            }
            "lt" => {
                h.aim = true;
                None
            }
            "rt" => {
                h.throw = true;
                None
            }
            "lb" => {
                h.sew = true;
                None
            }
            t if t.starts_with("off-") || t.starts_with("torn-") => {
                let (how, limbs) = t.split_once('-')?;
                for c in limbs.chars() {
                    h.off["LRlr".find(c)?] = if how == "off" { 1.0 } else { 0.95 };
                }
                None
            }
            "x" => {
                h.x = true;
                None
            }
            "y" => {
                h.y = true;
                None
            }
            "up" | "down" => {
                h.climb = if token == "up" { 1.0 } else { -1.0 };
                None
            }
            other if other.starts_with("look") => {
                h.look = Some(other[4..].parse().ok()?);
                None
            }
            other if other.starts_with('s') => {
                h.spin = other[1..].parse().ok()?;
                None
            }
            other => Some(other.strip_prefix('a')?.parse().ok()?),
        };
        if let Some(a) = angle {
            h.angle = a;
            h.far = 1.0;
        }
    }
    if half {
        h.far *= 0.5;
    }
    Some(h)
}

fn parse_wait(text: &str) -> Option<(Wait, f32)> {
    let Some(what) = text.strip_prefix('@') else {
        return Some((Wait::Time, text.parse().ok()?));
    };
    let (what, limit) = what.split_once('/').unwrap_or((what, "4"));
    let wait = match what {
        "air" => Wait::Air,
        "land" => Wait::Land,
        "climb" => Wait::Climb,
        "top" => Wait::Top,
        "tumble" => Wait::Tumble,
        "up" => Wait::Up,
        "swim" => Wait::Swim,
        "dive" => Wait::Dive,
        "surf" => Wait::Surf,
        "dry" => Wait::Dry,
        "rope" => Wait::Rope,
        "rise" => Wait::Rise,
        "floor" => Wait::Floor,
        other => Wait::Along(other.strip_prefix('z')?.parse().ok()?),
    };
    Some((wait, limit.parse().ok()?))
}

/// Reads a script. A step that cannot be read is an error with its text.
pub fn parse_script(text: &str) -> Result<Vec<CourseStep>, String> {
    text.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let bad = || format!("cannot read the step '{s}'");
            let mut hold = None;
            let mut wait = None;
            let mut label = String::new();
            for word in s.split_whitespace() {
                if let Some(l) = word.strip_prefix('#') {
                    label = l.to_string();
                } else if hold.is_none() {
                    hold = Some(parse_hold(word).ok_or_else(bad)?);
                } else {
                    wait = Some(parse_wait(word).ok_or_else(bad)?);
                }
            }
            let (wait, limit) = wait.ok_or_else(bad)?;
            Ok(CourseStep {
                hold: hold.ok_or_else(bad)?,
                wait,
                limit,
                label,
            })
        })
        .collect()
}

/// Reads the name of a place: `flat`, `drop80`, `hill42`, `beach`.
pub fn parse_place(text: &str) -> Option<Place> {
    let number = |p: &str| text.strip_prefix(p).and_then(|n| n.parse::<u32>().ok());
    let place = match text {
        "flat" => Place::Stage(Piece::Flat),
        "gap" => Place::Stage(Piece::Gap),
        "steps" => Place::Stage(Piece::Steps),
        "side" => Place::Stage(Piece::Side),
        "steep" => Place::Stage(Piece::Steep),
        "wall" => Place::Stage(Piece::Wall),
        "slick" => Place::Stage(Piece::Slick),
        "circuit" => Place::Stage(Piece::Circuit),
        "beach" => Place::Beach,
        "offshore" => Place::Offshore,
        "jetty" => Place::Jetty,
        "jetty_water" => Place::JettyWater,
        "jetty_beam" => Place::JettyBeam,
        "rope_flat" => Place::Stage(Piece::RopeFlat),
        "rope_two" => Place::Stage(Piece::RopeTwo),
        "rope_slide" => Place::Stage(Piece::RopeSlide),
        "rope_wall" => Place::Stage(Piece::RopeWall),
        "rope_edge" => Place::Stage(Piece::RopeEdge),
        "slippery" => Place::Stage(Piece::Slippery),
        "rope_cliff" => Place::Stage(Piece::RopeCliff),
        "hill_up" => Place::HillUp,
        "hill_down" => Place::HillDown,
        "hill_side" => Place::HillSide,
        "cliff" => Place::Cliff,
        "edge" => Place::Edge,
        "rough" => Place::Rough,
        _ => {
            let piece = number("drop")
                .map(Piece::Drop)
                .or_else(|| number("hill").map(Piece::Hill))?;
            return PIECES.contains(&piece).then_some(Place::Stage(piece));
        }
    };
    Some(place)
}

/// The course: name, place, lost limbs, script.
const CASES: &[(&str, &str, &str, &str)] = &[
    // On flat ground.
    ("walk", "flat", "", "0 .5; f 1.3 #walk_start; 0 .9 #walk_stop"),
    ("jog", "flat", "", "0 .5; f+jog 1.3 #jog_start; 0 1 #jog_stop"),
    ("shift", "flat", "", "f 1; f+jog 1 #walk_to_jog; f 1 #jog_to_walk; f+half 1 #to_slow; 0 .6"),
    ("turn90", "flat", "", "f+jog 1; l+jog .9 #turn90; r+jog .9 #turn180; 0 .6"),
    ("turn180_walk", "flat", "", "f 1; b 1 #turn180; 0 .5"),
    ("turn180_jog", "flat", "", "f+jog 1.1; b+jog 1.1 #turn180; 0 .5"),
    ("turn_rest", "flat", "", "0 .5; b .7 #turn_from_rest; 0 .5; a30 .5 #small_turn; 0 .5"),
    ("weave", "flat", "", "f+jog .8; fl+jog .45 #weave; fr+jog .45 #weave; fl+jog .45 #weave; fr+jog .45 #weave; f+jog .4; 0 .5"),
    ("circle", "flat", "", "f+jog .8; f+jog+s140 3 #curve; 0 .6"),
    // Jumps.
    ("jump_stand", "flat", "", "0 .5; 0+jump .12 #jump; 0 @land/2; 0 .8"),
    ("jump_walk", "flat", "", "f .9; f+jump .12 #jump; f @land/2; f .7; 0 .5"),
    ("jump_jog", "flat", "", "f+jog 1; f+jog+jump .12 #jump; f+jog @land/2; f+jog .8; 0 .6"),
    ("jump_stop", "flat", "", "f+jog 1; f+jog+jump .12 #jump; 0 @land/2 #stick_off; 0 .8"),
    ("jump_turn", "flat", "", "f+jog 1; f+jog+jump .2 #jump; b+jog @land/2 #turn_in_air; b+jog .7; 0 .5"),
    ("jump_twice", "flat", "", "f+jog .8; f+jog+jump .12 #jump; f+jog @land/2; f+jog+jump .12 #jump_again; f+jog @land/2; f+jog .5; 0 .5"),
    ("gap", "gap", "", "f+jog @z1.9/3; f+jog+jump .15 #jump; f+jog @land/2; f+jog .8; 0 .6"),
    // Drops.
    ("drop40_walk", "drop40", "", "f @air/3; f @land/2; f .7; 0 .5"),
    ("drop40_jog", "drop40", "", "f+jog @air/3; f+jog @land/2; f+jog .7; 0 .5"),
    ("drop80_jog", "drop80", "", "f+jog @air/3; f+jog @land/2; f+jog .8; 0 .6"),
    ("drop80_still", "drop80", "", "f+jog @air/3; 0 @land/2; 0 1"),
    ("drop110_jog", "drop110", "", "f+jog @air/3; f+jog @land/2; f+jog .9; 0 .6"),
    ("drop200_jog", "drop200", "", "f+jog @tumble/3; f+jog @up/7; f+jog 1.2; 0 .6"),
    ("drop200_still", "drop200", "", "f+jog @tumble/3; 0 @up/7; 0 1"),
    // Steps and slopes.
    ("steps_jog", "steps", "", "f+jog @z7/4; f+jog .4; 0 .6"),
    ("steps_walk", "steps", "", "f @z7/6; 0 .6"),
    ("hill25_jog", "hill25", "", "f+jog @z9.8/8; f+jog .4; 0 .6"),
    ("hill42_jog", "hill42", "", "f+jog @z6.8/8; f+jog .5; 0 .6"),
    ("hill42_walk", "hill42", "", "f 2.2; 0 .8 #stop_on_slope; f @z4/5 #start_on_slope; f @z5.6/4; 0 .8 #stop_on_way_down; b 1 #turn_on_slope; 0 .5"),
    ("hill42_jump", "hill42", "", "f+jog @z4.6/6; f+jog+jump .12 #jump_down_slope; f+jog @land/2; f+jog 1; 0 .6"),
    ("side_jog", "side", "", "0 .6; f+jog 1.6; b+jog 1.2 #turn180; 0 .7"),
    ("steep_walk", "steep", "", "f @air/3; f @floor/6; f .8; 0 1"),
    ("steep_jog", "steep", "", "f+jog @air/3; f+jog @floor/6; f+jog .9; 0 1"),
    ("slick", "slick", "", "f+jog @climb/3; f 1.5 #climb; 0 1.5 #hold; f+jump .12 #hop; f 1; b+jump .15 #leap; 0 @land/3; 0 .7"),
    // The wall.
    ("wall_run", "wall", "", "f+jog @climb/4; f @top/7 #climb; f+jog .8; 0 .6"),
    ("wall_walk", "wall", "", "f @climb/4; f @top/7 #climb; f .8; 0 .6"),
    ("wall_jump", "wall", "", "f+jog @z.8/3; f+jog+jump .15 #jump; f @climb/2; f .4; f+jump .12 #hop; f .5; f+jump .12 #hop; f @top/7; f+jog .8; 0 .5"),
    ("wall_side", "wall", "", "f @climb/4; f .9; l .9 #climb_left; r .9 #climb_right; 0 .6 #hold; f .5; b @floor/4 #climb_down; b .5; 0 .5"),
    ("wall_drop", "wall", "", "f @climb/4; f .9; 0 .4; 0+drop .1 #let_go; 0 @land/3; 0 .8"),
    ("wall_leap", "wall", "", "f @climb/4; f .9; b+jump .15 #leap; b+jog @land/3; b+jog .8; 0 .5"),
    ("wall_top_back", "wall", "", "f @climb/4; f @top/7; f .4; b+jog @air/2 #turn_back; b+jog 4; 0 1"),
    // Limbs that are gone.
    ("no_arm", "flat", "L", "0 .5; f+jog 1.2 #jog_start; l+jog .8 #turn90; f+jog+jump .12 #jump; f+jog @land/2; f+jog .5; 0 .7"),
    ("no_arms", "flat", "LR", "0 .5; f+jog 1.2 #jog_start; l+jog .8 #turn90; f+jog+jump .12 #jump; f+jog @land/2; f+jog .5; 0 .7"),
    ("one_leg", "flat", "r", "0 .5; f+jog 1.6 #hop_start; l+jog 1 #turn90; f+jog+jump .12 #jump; f+jog @land/2; f+jog .7; 0 .8"),
    ("one_leg_hill", "hill25", "l", "f+jog @z4/8; b+jog 1.5 #turn180; 0 .8"),
    ("no_legs", "flat", "lr", "0 .5; f 1.8 #crawl_start; l 1.2 #turn90; 0 .8"),
    ("one_arm_drag", "flat", "Llr", "0 .5; f 2.2 #drag_start; 0 .8"),
    ("no_limbs", "flat", "LRlr", "0 .5; f 2.2 #wriggle_start; 0 .8"),
    ("wall_slippery", "slippery", "", "f @climb/4; f 6 #push; b 1; 0 .5"),
    ("one_leg_wall", "wall", "l", "f+jog @climb/5; f @top/9 #climb; f .8; 0 .6"),
    ("no_legs_wall", "wall", "lr", "f @climb/8; f @top/12 #climb; f .8; 0 .6"),
    // Long chains.
    ("chain_circuit", "circuit", "", "f+jog @z4.3/5; f+jog+jump .15 #jump_gap; f+jog @climb/4; f+jog @top/5 #climb; f+jog @z13/7; f+jog .5; 0 .7"),
    ("chain_flat", "flat", "", "f 0.6; f+jog .7; l+jog .4 #turn90; l+jog+jump .12 #jump; f+jog @land/2 #turn_in_air; f+jog .3; b .5 #turn180; b+jog .5; b+jog+jump .12 #jump; b+jog @land/2; r+jog .5 #turn90; 0 .3; f+jog .6 #start_again; 0 .7"),
    ("chain_circuit_one_leg", "circuit", "r", "f+jog @z4.45/7; f+jog+jump .15 #jump_gap; f+jog @climb/8; f+jog @top/8 #climb; f+jog 3; 0 .7"),
    // Water: on real lakes.
    ("beach_in", "beach", "", "f+jog @swim/8; f+jog 1.2 #swim_on; 0 1.2 #stop; f .8"),
    ("beach_out", "offshore", "", "f 1; f @dry/12; f+jog 1; 0 .7"),
    ("swim_turn", "offshore", "", "0 .8; b+jog 1.8 #swim_start; f+jog 1.8 #turn180; 0 1"),
    ("jetty_leap", "jetty", "", "f+jog @swim/4; f 1.2; 0 .8"),
    ("jetty_jump", "jetty", "", "f+jog @z1.4/3; f+jog+jump .15 #jump; f+jog @swim/3; f 1"),
    ("dive", "jetty", "", "f+jog @swim/4; f+drop @dive/2 #dive; f+drop 1; f 1 #swim_under; b 1.2 #turn180; b+jump @surf/5 #surface; b .8; 0 .6"),
    ("jetty_out", "jetty_water", "", "0 .5; f @dry/6; f+jog .8; 0 .6"),
    ("chain_water", "jetty", "", "f+jog @swim/4; f+drop 1 #dive; b 1.2 #turn180; b+jump @surf/5 #surface; b @dry/8; b+jog .7; f+jog 1 #turn180; f+jog 1; 0 .6"),
    ("water_one_arm_leg", "jetty", "Ll", "f+jog @swim/6; f+drop 1 #dive; b 1.2 #turn180; b+jump @surf/5 #surface; b @dry/9; b 1; 0 .6"),
    // Real ground.
    ("real_hill_up", "hill_up", "", "f+jog 3; 0 .7; f 1; 0 .4"),
    ("real_hill_down", "hill_down", "", "f+jog 3; 0 .8; f 1; 0 .4"),
    ("real_hill_side", "hill_side", "", "f+jog 1.5; b+jog 1.5 #turn180; f+jog+jump .12 #jump; f+jog @land/2; f+jog 1; 0 .6"),
    ("real_cliff", "cliff", "", "f+jog @climb/6; f 2 #climb; f+jump .12 #hop; f 1.5; b+jump .15 #leap; b @land/4; b 1.5; 0 .6"),
    ("real_edge", "edge", "", "f+jog 5; 0 1.5"),
    ("real_edge_walk", "edge", "", "f 5; 0 1.5"),
    ("real_rough", "rough", "", "f+jog 1.5; l+jog 1 #turn90; l+jog+jump .12 #jump; l+jog @land/2; f+jog 1.2; r+jog 1 #turn90; b+jog 1.2 #turn90; 0 .7"),
    ("real_rough_one_leg", "rough", "r", "f+jog 2.5; l+jog 1.5 #turn90; 0 .8"),
    // Last, so it doesn't change the step cycle of the others.
    ("stand", "flat", "", "f+jog .6; 0 7 #stand"),
    // The rope: it needs a build that has it (`BfRope`).
    ("rope_run", "rope_flat", "", "f+jog @z1.6/3; f+jog+jump .15; f+jog+rope @rope/1.5 #throw; f @rise/3 #swing; f .15; f+jog+jump .12 #leap; f+jog @land/3; f+jog 1; 0 .6"),
    ("rope_let_go", "rope_flat", "", "f+jog @z1.6/3; f+jog+jump .15; f+jog+rope @rope/1.5 #throw; f @rise/3 #swing; f .1; f+jog+drop .1 #let_go; f+jog @land/3; f+jog 1; 0 .6"),
    ("rope_pump", "rope_flat", "", "f+jog @z1.6/3; f+jog+jump .15; f+jog+rope @rope/1.5 #throw; f 1.2 #swing; b .9 #back; f 1 #ahead; b 1 #back; 0 1 #hang; 0+up 1.2 #up; 0+down 1 #down; 0+drop .1 #let_go; 0 @land/3; 0 .8"),
    ("rope_two", "rope_two", "", "f+jog @z1.6/3; f+jog+jump .15; f+jog+rope @rope/1.5 #throw; f @rise/3 #swing; f .1; f+jog+rope .1 #pull_back; f+jog .1; f+jog+rope @rope/1.5 #throw_again; f @rise/3 #swing; f .15; f+jog+jump .12 #leap; f+jog @land/3; f+jog 1; 0 .6"),
    ("rope_slide", "rope_slide", "", "f+jog @z1.0/3; f+jog+jump .15; f+jog+rope @rope/1.5 #throw; f @rise/3 #swing; f .75; 0+drop .1 #let_go; f+jog @floor/3; f+jog 1 #run_on; 0 .8"),
    ("rope_wall", "rope_wall", "", "f+jog @z1.6/3; f+jog+jump .15; f+jog+rope @rope/1.5 #throw; f @z5.4/3 #swing; f+jog+jump .12 #leap; f @climb/2; f @top/9 #climb; f .6; 0 .5"),
    ("rope_wall_hold", "rope_wall", "", "f+jog @z1.6/3; f+jog+jump .15; f+jog+rope @rope/1.5 #throw; f @climb/3 #swing_to_wall; f 1 #climb; 0 .5; b+jump .15 #leap_back; 0 1.5; 0 .5"),
    ("rope_water", "jetty_beam", "", "f+jog @z1.4/3; f+jog+jump .15; f+jog+rope @rope/1.5 #throw; f @rise/3 #swing; f .1; f+jog+jump .12 #leap; f+jog @swim/3; f 1.2 #swim_on; 0 .8"),
    ("rope_edge", "rope_edge", "", "f @z1.55/3; 0 .4; 0+rope .1 #plant; 0 .4; f @rope/3 #over_edge; 0 .8 #hang; 0+down 1.2 #down; 0 .5; 0+up @top/8 #up; b .8 #walk_on; 0+rope .1; 0 .6"),
    ("rope_edge_jog", "rope_edge", "", "f @z1.3/3; 0+rope .1 #plant; f+jog @rope/3 #over_edge; f 1.2; 0+up @top/8 #up; b .8 #walk_on; 0+rope .1; 0 .6"),
    // An aimed throw from the ground, and the pull that gets the spike back.
    ("rope_yank", "rope_wall", "", "f @z1.8/3; 0+look-22 .3; 0+rope+look-22 .5 #aim; 0+look-22 1.8 #throw; 0 .4; 0+rope .1 #yank; 0 2.2"),
    // The run button on the rope: slow and fast, up and down.
    ("rope_hurry", "rope_two", "", "f+jog @z1.6/3; f+jog+jump .15; f+jog+rope @rope/3 #throw; 0 2; 0+up .6 #up; 0+up+jog .4 #up_fast; 0 .5; 0+down .5 #down; 0+down+jog .4 #down_fast; 0 1"),
    // The gamepad (Mikey, 2027-01-01): RT throws and yanks at its release, LT
    // aims, X plants and goes down, and Y goes up.
    ("rope_pad_swing", "rope_two", "", "f+jog @z1.6/3; f+jog+jump .15; f+jog+rt @rope/2 #throw; f+rt @rise/3 #swing; f+rt .1; f+jog .3 #yank; f+jog+rt @rope/2.5 #throw_again; f+rt @rise/3 #swing; f+jog @land/3 #yank; f+jog 1; 0 .6"),
    ("rope_pad_aim", "rope_wall", "", "f @z1.8/3; 0+look-22 .3; 0+lt+look-22 .6 #aim; 0+lt+rt+look-22 2 #throw; 0+rt .6; 0 2.2 #yank"),
    ("rope_pad_short", "rope_wall", "", "f @z1.8/3; 0+rt .1 #throw; 0 3.5 #yank"),
    ("rope_pad_edge", "rope_edge", "", "f @z1.55/3; 0 .4; 0+x .1 #plant; 0 .4; 0+x @rope/3 #over_edge; 0 .6 #hang; 0+x 1.2 #down; 0 .5; 0+y @top/8 #up; b .8 #walk_on; 0+rt .1; 0 1.5 #yank"),
    // The rope and its spike stay, and the bear walks away (`rope_left.rs`).
    ("left_flat", "flat", "", "0+x .1 #plant; 0 .3; f 1; 0 .3; 0+lb .8 #leave; 0 2.5; f+jog 2 #walk_away; 0+rt .2 #where; 0 1; b+jog 1.9 #back; 0 .5; 0+lb .1 #tie; 0 .7; 0+rt .1 #yank; 0 1.6"),
    ("left_call", "flat", "", "0+x .1 #plant; 0 .3; f .6; 0 .3; 0+lb .8 #leave; 0 1; f+jog 2 #walk_away; 0+rt 1.2 #get_back; 0 .8"),
    ("left_edge", "rope_cliff", "", "f @z1.5/3; 0 .3; 0+x .1 #plant; 0 .4; 0+lb .8 #leave; 0 2.5; b+jog 1 #walk_away; f @z1.5/3 #back; 0 .3; 0+x @rope/3 #over_edge; 0+x @floor/12 #down; 0 1; f 1.2 #walk_away; b 1.2; 0 .3; 0+y @top/16 #up; 0 .6; b 1.2 #walk_on; 0 .5"),
    ("left_foot", "rope_cliff", "", "f @z1.5/3; 0 .3; 0+x .1 #plant; 0 .4; 0+x @rope/3 #over_edge; 0+x @floor/12 #down; 0 1; 0+lb .8 #leave; 0 2; f+jog 1.2 #walk_away; b+jog 1.1 #back; 0 .3; 0+y 3 #up; 0+drop .1 #let_go; 0 1.5"),
    ("left_jump", "rope_cliff", "", "f @z1.5/3; 0 .3; 0+x .1 #plant; 0 .4; 0+lb .8 #leave; 0 2.5; f @rope/3 #step_off; 0 1.5 #hang; 0+y 2 #up; 0 .5"),
    // The button that puts a limb back on (`sew.rs`): one case for each way.
    ("sew_arm_on_two_legs", "flat", "", "0+off-L 1.6; 0+lb .1 #sew; 0 3.2"),
    ("sew_arm_on_one_leg", "flat", "l", "0+off-L 1.6; 0+lb .1 #sew; 0 3.2"),
    ("sew_arm_no_legs", "flat", "lr", "0+off-L 1.6; 0+lb .1 #sew; 0 4"),
    ("sew_arm_no_arms", "flat", "R", "0+off-L 1.6; 0+lb .1 #sew; 0 3.8"),
    ("sew_arm_no_limbs", "flat", "Rlr", "0+off-L 1.6; 0+lb .1 #sew; 0 4.2"),
    ("sew_leg_two_arms", "flat", "", "0+off-l 1.6; 0+lb .1 #sew; 0 3.2"),
    ("sew_leg_no_legs", "flat", "", "0+off-lr 1.6; 0+lb .1 #sew; 0 3.2"),
    ("sew_leg_one_arm", "flat", "R", "0+off-l 1.6; 0+lb .1 #sew; 0 3.4"),
    ("sew_leg_arm_only", "flat", "Rl", "0+off-r 1.6; 0+lb .1 #sew; 0 3.8"),
    ("sew_leg_no_arms", "flat", "LR", "0+off-r 1.6; 0+lb .1 #sew; 0 4.2"),
    ("sew_leg_no_limbs", "flat", "LRl", "0+off-r 1.6; 0+lb .1 #sew; 0 4.2"),
    ("sew_all", "flat", "", "0+off-LRlr 1.6; 0+lb 13 #sew; f 1 #walk_on; 0 .6"),
    ("sew_water", "jetty", "", "f+jog @swim/6; f 1; 0 .8; 0+off-Lr 1.6; 0+lb 6.5 #sew; 0 1"),
    ("sew_wall", "wall", "", "f @climb/4; f .5; 0 .5; 0+torn-l .8; 0+lb .1 #sew; 0 3.4; 0+torn-L .5; 0+lb .1 #sew_arm; 0 3.4; f 1 #climb_on"),
    ("sew_rope", "rope_edge", "", "f @z1.55/3; 0 .4; 0+rope .1 #plant; 0 .4; f @rope/3 #over_edge; 0 1.2; 0+torn-Lr .6; 0+lb 7.5 #sew; 0 .6"),
    ("sew_stops", "flat", "", "0+off-L 1.6; 0+lb .1 #sew; 0 .9; f 1 #walk_off; b 1; 0 .8; 0+lb .1 #sew_again; 0 3.2"),
    ("sew_in_a_run", "flat", "", "0+off-L 1.4; b .6; f+jog .5; f+jog+lb .1 #sew; f+jog 2.8; f+jog 1 #runs_on"),
    // The rappel (`rope_wall.rs`).
    ("rappel_walk", "rope_cliff", "", "f @z1.5/3; 0 .3; 0+rope .1 #plant; 0 .4; 0+down @rope/3 #over_edge; 0+down 2.6 #walk_down; 0 .7 #stop; r 1 #to_the_side; 0 .4; 0+up 2 #up; 0+down @floor/9 #down; 0 .8"),
    ("rappel_bound", "rope_cliff", "", "f @z1.5/3; 0 .3; 0+rope .1 #plant; 0 .4; 0+down @rope/3 #over_edge; 0+down .6; 0+down+jog 2 #bounds; 0 .8 #brake; 0+down+jog @floor/6 #bounds_on; 0 .8"),
    ("rappel_kick", "rope_cliff", "", "f @z1.5/3; 0 .3; 0+rope .1 #plant; 0 .4; 0+down @rope/3 #over_edge; 0+down 1.5; 0+jump .15 #kick; 0 2 #swing_back; 0+up @top/12 #up; 0 .5"),
    ("rappel_one_arm", "rope_cliff", "R", "f @z1.5/3; 0 .3; 0+rope .1 #plant; 0 .4; 0+down @rope/3 #over_edge; 0+down 2; 0+down+jog 2 #bounds; 0 .8 #brake"),
];

/// All cases of the course.
pub fn cases() -> Vec<Case> {
    CASES
        .iter()
        .filter_map(|(name, place, lost, script)| {
            Some(Case {
                name: (*name).to_string(),
                place: parse_place(place)?,
                lost: (*lost).to_string(),
                steps: parse_script(script).ok()?,
            })
        })
        .collect()
}

/// A place on real ground: where the bear starts, and its way (x, z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub at: [f32; 2],
    pub way: [f32; 2],
}

/// The rise of the ground along `way` from `at` to `at + way * far`, in
/// steps of 0.5 m: the least and the largest slope in degrees.
fn slopes(h: &dyn Fn(f32, f32) -> f32, at: [f32; 2], way: [f32; 2], far: f32) -> (f32, f32) {
    let n = (far / 0.5) as usize;
    let y = |i: usize| {
        let d = i as f32 * 0.5;
        h(at[0] + way[0] * d, at[1] + way[1] * d)
    };
    (0..n).fold((90.0_f32, -90.0_f32), |(lo, hi), i| {
        let s = ((y(i + 1) - y(i)) / 0.5).atan().to_degrees();
        (lo.min(s), hi.max(s))
    })
}

/// The steepness of the ground at a place, in degrees, in any direction.
fn steepness(h: &dyn Fn(f32, f32) -> f32, x: f32, z: f32) -> f32 {
    let e = 0.4;
    let dx = (h(x + e, z) - h(x - e, z)) / (2.0 * e);
    let dz = (h(x, z + e) - h(x, z - e)) / (2.0 * e);
    dx.hypot(dz).atan().to_degrees()
}

/// Finds a place on real ground near (0, 0) of `centre`: the first that
/// fits, from the middle outward, so a zone always gives the same one.
/// `h` is the height of the ground, `dry` tells if a place has no water
/// and no thing in the way.
pub fn find_ground(
    place: Place,
    centre: [f32; 2],
    h: &dyn Fn(f32, f32) -> f32,
    dry: &dyn Fn(f32, f32) -> bool,
) -> Option<Ground> {
    let fits = |at: [f32; 2], way: [f32; 2]| -> bool {
        let free = |far: f32| {
            (0..=(far / 1.0) as i32).all(|i| {
                let d = i as f32;
                dry(at[0] + way[0] * d, at[1] + way[1] * d)
            })
        };
        // The bear can stand at each place of the way.
        let stands = |far: f32| {
            (0..=(far / 0.5) as i32).all(|i| {
                let d = i as f32 * 0.5;
                steepness(h, at[0] + way[0] * d, at[1] + way[1] * d) <= 46.0
            })
        };
        match place {
            Place::HillUp => {
                let (lo, hi) = slopes(h, at, way, 9.0);
                lo >= 22.0 && hi <= 44.0 && stands(9.0) && free(9.0)
            }
            Place::Edge => {
                let (lo, hi) = slopes(h, at, way, 2.0);
                let face = [at[0] + way[0] * 3.5, at[1] + way[1] * 3.5];
                let (down, least) = slopes(h, face, way, 5.0);
                let top = lo >= -30.0 && hi <= 15.0 && stands(2.0);
                top && down >= -70.0 && least <= -53.0 && free(8.0)
            }
            Place::Cliff => {
                let (lo, hi) = slopes(h, at, way, 2.0);
                let foot = lo >= -15.0 && hi <= 25.0;
                let face = [at[0] + way[0] * 3.0, at[1] + way[1] * 3.0];
                let (steep, _) = slopes(h, face, way, 1.5);
                foot && stands(2.0) && steep >= 60.0 && free(3.0)
            }
            Place::Rough => {
                let (lo, hi) = slopes(h, at, way, 10.0);
                lo <= -10.0 && hi >= 10.0 && hi - lo >= 25.0 && stands(10.0) && free(10.0)
            }
            _ => false,
        }
    };
    for ring in 0..60 {
        let r = ring as f32 * 3.0;
        let count = (ring * 6).max(1);
        for k in 0..count {
            let a = std::f32::consts::TAU * k as f32 / count as f32;
            let at = [centre[0] + r * a.cos(), centre[1] + r * a.sin()];
            for turn in 0..16 {
                let w = std::f32::consts::TAU * turn as f32 / 16.0;
                let way = [w.cos(), w.sin()];
                if fits(at, way) {
                    return Some(Ground { at, way });
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_case_of_the_course_can_be_read() {
        for (name, place, lost, script) in CASES {
            assert!(parse_place(place).is_some(), "{name}: {place}");
            assert!(parse_script(script).is_ok(), "{name}: {script}");
            assert!(lost.chars().all(|c| "LRlr".contains(c)), "{name}");
        }
        let all = cases();
        assert_eq!(all.len(), CASES.len());
        let mut names: Vec<&str> = CASES.iter().map(|c| c.0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len(), "two cases have the same name");
    }

    #[test]
    fn a_step_has_controls_an_end_and_a_label() {
        let s = parse_script("fl+jog+jump @land/2 #hop; a30+half .5; f+s90 1").unwrap();
        assert_eq!(s[0].hold.angle, 45.0);
        assert!(s[0].hold.jog && s[0].hold.jump && !s[0].hold.drop);
        assert_eq!((s[0].wait, s[0].limit), (Wait::Land, 2.0));
        assert_eq!(s[0].label, "hop");
        assert_eq!((s[1].hold.angle, s[1].hold.far), (30.0, 0.5));
        assert_eq!(s[2].hold.spin, 90.0);
        assert_eq!(parse_script("f @z2.5").unwrap()[0].wait, Wait::Along(2.5));
        assert!(parse_script("q 1").is_err());
        assert!(parse_script("f").is_err());
    }

    /// The height of the stage at a point of a lane, from the boxes.
    fn top(piece: Piece, z: f32) -> f32 {
        piece.boxes().iter().fold(0.0_f32, |best, b| {
            // The top plane of a box that is turned around X only.
            let a = b.pitch.to_radians();
            let along = (z - b.at[2] + 0.5 * b.size[1] * a.sin()) / a.cos();
            if along.abs() > 0.5 * b.size[2] {
                return best;
            }
            best.max(b.at[1] + 0.5 * b.size[1] * a.cos() + along * a.sin())
        })
    }

    #[test]
    fn the_slopes_of_the_stage_join_their_tops() {
        for deg in [25, 42] {
            let hill = Piece::Hill(deg);
            let run = 1.5 / (deg as f32).to_radians().tan();
            assert!((top(hill, 1.2 + 0.5 * run) - 0.75).abs() < 0.01);
            assert!((top(hill, 1.2 + run - 0.01) - 1.5).abs() < 0.03);
            assert!((top(hill, 1.2 + run + 1.0) - 1.5).abs() < 1e-3);
            assert!((top(hill, 3.2 + run + 0.5 * run) - 0.75).abs() < 0.01);
        }
        assert!((top(Piece::Steep, 1.21) - STEEP_TOP_M).abs() < 0.03);
    }

    #[test]
    fn a_hill_is_found_on_a_plain_with_one_hill() {
        // A cone of 30 degrees, 20 m high, 40 m from the middle.
        let h = |x: f32, z: f32| {
            let d = (x - 40.0).hypot(z);
            (20.0 - d * 30f32.to_radians().tan()).max(0.0)
        };
        let g = find_ground(Place::HillUp, [0.0, 0.0], &h, &|_, _| true).unwrap();
        let end = [g.at[0] + g.way[0] * 9.0, g.at[1] + g.way[1] * 9.0];
        assert!(h(end[0], end[1]) - h(g.at[0], g.at[1]) > 3.5);
        assert!(find_ground(Place::Cliff, [0.0, 0.0], &h, &|_, _| true).is_none());
    }
}

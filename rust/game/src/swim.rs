//! The rules of wading and swimming, with no Godot types (S-163,
//! `plan/demo-2.md`, "Swimming"). Unit tests cover this module. The bear
//! (`bear/swim_glue.rs`) reads the water, calls these functions and moves
//! the body.
//!
//! The water bodies give the seeded values (the viscosity, the density and
//! the flow of a river). Everything else is a tuning value of the bear
//! (`SwimParams`).

use crate::motion::approach;

/// What the water does to the bear at its feet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WaterState {
    /// No water, or the bear is in the air above it.
    #[default]
    Dry,
    /// Less than `shallow_below_m` deep: the bear walks.
    Shallow,
    /// From `shallow_below_m` to `swim_in_m`: the bear walks, slower.
    Wade,
    /// Deep: the bear floats and paddles.
    Swim,
}

impl WaterState {
    /// The name for the recorder.
    pub fn name(self) -> &'static str {
        match self {
            WaterState::Dry => "dry",
            WaterState::Shallow => "shallow",
            WaterState::Wade => "wade",
            WaterState::Swim => "swim",
        }
    }
}

/// The tuning values of the swim. The bear copies them from its exported
/// fields. Lengths are in metres, times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwimParams {
    /// Water less deep than this is shallow.
    pub shallow_below_m: f32,
    /// The bear starts to swim in water this deep.
    pub swim_in_m: f32,
    /// The bear stops to swim in water less deep than this.
    pub swim_out_m: f32,
    /// The part of the walk speed while the bear wades.
    pub wade_speed_part: f32,
    /// The walk speed in shallow water or in a wade falls by this part
    /// of the viscosity.
    pub walk_thick_slow: f32,
    /// The feet of a dry floating bear are this far below the surface.
    pub float_line_m: f32,
    /// A soaked bear floats this much lower.
    pub soaked_extra_m: f32,
    /// The spring of the float (1/s²).
    pub float_spring: f32,
    /// The damping of the float (1/s).
    pub float_damping: f32,
    /// In the thickest water, the float damping is this many times more.
    pub float_thick_damping: f32,
    /// The float spring lifts a bear deep under the surface at this
    /// speed at most, in m/s. Without it, the spring grows with the
    /// depth: at 190 m it gave 95 m/s (S-254).
    pub float_max_rise_speed: f32,
    /// The paddle speed in clear water, in m/s.
    pub paddle_speed: f32,
    /// The paddle speed with the jog button, in m/s.
    pub paddle_jog_speed: f32,
    /// The paddle speed of a bear with no stamina, in m/s.
    pub tired_paddle_speed: f32,
    /// In the thickest water (viscosity 1), the top speed is this part.
    pub thick_speed_part: f32,
    /// How fast the paddle gets to its speed, in m/s each second.
    pub paddle_acceleration: f32,
    /// In the thickest water, the acceleration loses this part.
    pub thick_accel_loss: f32,
    /// How fast a gliding bear loses speed in clear water, in 1/s.
    pub water_drag: f32,
    /// In the thickest water, the drag is this much more, in 1/s.
    pub thick_drag: f32,
    /// A paddle in water thicker than this uses stamina.
    pub thick_paddle_viscosity: f32,
    /// In the thickest water, a paddle empties the stamina in this time.
    pub thick_paddle_stamina_seconds: f32,
    /// A jog uses the stamina up in this time (the same as on land).
    pub jog_stamina_seconds: f32,
    /// A floating bear that does not spend stamina fills it in this time.
    pub swim_recover_seconds: f32,
    /// A tired bear can jog and use stamina again at this part (0 to 1).
    pub regrab_part: f32,
    /// A bank whose top is higher than this above the water is climbed.
    pub bank_max_m: f32,
    /// A bank top this far below the water still counts as dry.
    pub bank_min_m: f32,
    /// The time to pull up onto a bank in clear water.
    pub bank_pull_seconds: f32,
    /// In the thickest water, the pull takes this part more time.
    pub bank_thick_extra: f32,
    /// The bear pushes at a bank this long before the recorder
    /// writes `bank_stuck`.
    pub bank_stuck_seconds: f32,
}

impl Default for SwimParams {
    fn default() -> Self {
        Self {
            shallow_below_m: 0.15,
            swim_in_m: 0.25,
            swim_out_m: 0.22,
            wade_speed_part: 0.6,
            walk_thick_slow: 0.5,
            float_line_m: 0.18,
            soaked_extra_m: 0.08,
            float_spring: 30.0,
            float_damping: 7.0,
            float_thick_damping: 1.5,
            float_max_rise_speed: 1.5,
            paddle_speed: 0.8,
            paddle_jog_speed: 1.3,
            tired_paddle_speed: 0.3,
            thick_speed_part: 0.25,
            paddle_acceleration: 3.0,
            thick_accel_loss: 0.7,
            water_drag: 1.5,
            thick_drag: 5.0,
            thick_paddle_viscosity: 0.5,
            thick_paddle_stamina_seconds: 40.0,
            jog_stamina_seconds: 20.0,
            swim_recover_seconds: 12.0,
            regrab_part: 0.3,
            bank_max_m: 0.30,
            bank_min_m: 0.03,
            bank_pull_seconds: 0.35,
            bank_thick_extra: 2.0,
            bank_stuck_seconds: 3.0,
        }
    }
}

/// Gives the state of the bear in the water at its feet.
///
/// `depth` is the water level minus the ground (`None` where the ground
/// is dry). `below_m` is the water level minus the feet of the bear:
/// negative in the air above the water. `float_line_m` is the line where
/// a floating bear has its feet (`float_line`). A bear that falls in
/// starts to swim when its feet are half way down to that line.
pub fn classify(
    depth: Option<f32>,
    below_m: f32,
    was_swimming: bool,
    float_line_m: f32,
    p: &SwimParams,
) -> WaterState {
    let Some(depth) = depth else {
        return WaterState::Dry;
    };
    if was_swimming {
        if depth >= p.swim_out_m {
            return WaterState::Swim;
        }
    } else if depth >= p.swim_in_m && below_m >= float_line_m * 0.5 {
        return WaterState::Swim;
    }
    if below_m <= 0.0 {
        WaterState::Dry
    } else if depth >= p.shallow_below_m {
        WaterState::Wade
    } else {
        WaterState::Shallow
    }
}

/// Gives the part of the walk speed in this state. Thick water slows the
/// bear on its feet too.
pub fn walk_scale(state: WaterState, viscosity: f32, p: &SwimParams) -> f32 {
    let thick = 1.0 - p.walk_thick_slow.clamp(0.0, 1.0) * viscosity.clamp(0.0, 1.0);
    match state {
        WaterState::Shallow => thick,
        WaterState::Wade => p.wade_speed_part.clamp(0.0, 1.0) * thick,
        WaterState::Dry | WaterState::Swim => 1.0,
    }
}

/// Tells if a tumbling bear has fallen into water deep enough to swim:
/// the middle of its body is under the surface (`torso_y`), and the
/// water there is at least `swim_in_m` deep. The tumble then ends and the
/// bear floats at the surface (2026-12-20: on seed 1 a ragdoll that
/// landed in lake #32 sank 17 m to the bed, and the bear got up there).
pub fn tumble_ends_in_water(torso_y: f32, level: f32, depth: f32, p: &SwimParams) -> bool {
    depth >= p.swim_in_m && torso_y < level
}

/// Gives the height of the feet of a bear that floats at the surface
/// after a tumble or a teleport into water (`float_line` below it), or
/// the height that it has if it is already higher.
pub fn surface_feet_y(feet_y: f32, level: f32, line: f32) -> f32 {
    feet_y.max(level - line)
}

/// Gives the depth of the feet of a floating bear below the surface.
/// `wet` is the average wet value of the parts (0 to 1). A dense body
/// (mud, tar) holds the bear higher.
pub fn float_line(wet: f32, density: f32, p: &SwimParams) -> f32 {
    (p.float_line_m + p.soaked_extra_m * wet.clamp(0.0, 1.0)) / density.max(0.5)
}

/// What a floating bear does in one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwimInput {
    /// The velocity of the bear (x, y, z).
    pub velocity: [f32; 3],
    pub feet_y: f32,
    /// The water level at the bear.
    pub level: f32,
    pub density: f32,
    pub viscosity: f32,
    /// The flow of the water (x, z), in m/s. Zero in a lake.
    pub flow: [f32; 2],
    /// The direction that the player pushes (x, z), 1 long at most.
    pub wish: [f32; 2],
    pub jog: bool,
    /// The speed of the gait of the limbs, as a part of the normal speed.
    pub speed_scale: f32,
    /// The wind of an obstacle (x, z), in m/s.
    pub wind: [f32; 2],
    /// The average wet value of the parts.
    pub wet: f32,
    pub stamina: f32,
    pub exhausted: bool,
    pub dt: f32,
}

/// The result of one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwimOutput {
    pub velocity: [f32; 3],
    pub stamina: f32,
    pub exhausted: bool,
    /// The stamina became empty in this step.
    pub became_tired: bool,
    /// The bear paddles with its limbs now.
    pub paddling: bool,
}

/// One physics step of a floating bear: the float spring, the paddle,
/// the drag of the water, the current and the stamina.
///
/// Viscosity (0 to 1) lowers the top speed (to `thick_speed_part` at 1)
/// and the acceleration, raises the drag and the damping of the float,
/// and above `thick_paddle_viscosity` makes each paddle use stamina.
/// A bear with no stamina floats and paddles at `tired_paddle_speed`.
/// The water moves the bear: the speed is the speed in the water plus
/// the flow.
pub fn swim_step(i: &SwimInput, p: &SwimParams) -> SwimOutput {
    let visc = i.viscosity.clamp(0.0, 1.0);
    let wish_len = (i.wish[0] * i.wish[0] + i.wish[1] * i.wish[1]).sqrt();
    let paddling = wish_len > 0.01;

    // The stamina.
    let tired = i.exhausted;
    let jogging = i.jog && paddling && !tired && i.stamina > 0.0;
    let thick_paddle = paddling && !tired && visc > p.thick_paddle_viscosity;
    let mut use_rate = 0.0;
    if jogging {
        use_rate += 1.0 / p.jog_stamina_seconds.max(0.1);
    }
    if thick_paddle {
        use_rate += visc / p.thick_paddle_stamina_seconds.max(0.1);
    }
    let mut stamina = i.stamina;
    let mut exhausted = i.exhausted;
    let mut became_tired = false;
    if use_rate > 0.0 {
        stamina -= use_rate * i.dt;
        if stamina <= 0.0 {
            stamina = 0.0;
            exhausted = true;
            became_tired = true;
        }
    } else {
        stamina = (stamina + i.dt / p.swim_recover_seconds.max(0.1)).min(1.0);
    }
    if exhausted && stamina >= p.regrab_part.clamp(0.0, 1.0) {
        exhausted = false;
    }

    // The speed in the water. The current carries the bear.
    let base = if tired {
        p.tired_paddle_speed
    } else if jogging {
        p.paddle_jog_speed
    } else {
        p.paddle_speed
    };
    let top = base * i.speed_scale * (1.0 - (1.0 - p.thick_speed_part.clamp(0.0, 1.0)) * visc);
    let k = top / wish_len.max(1.0);
    let target = (i.wish[0] * k + i.wind[0], i.wish[1] * k + i.wind[1]);
    let mut rel = (i.velocity[0] - i.flow[0], i.velocity[2] - i.flow[1]);
    if paddling {
        let accel =
            p.paddle_acceleration.max(0.1) * (1.0 - p.thick_accel_loss.clamp(0.0, 0.95) * visc);
        rel = approach(rel, target, accel * i.dt);
    } else {
        // The water slows a gliding bear. Thick water does it faster.
        let keep = (-(p.water_drag + p.thick_drag * visc).max(0.0) * i.dt).exp();
        rel = (
            target.0 + (rel.0 - target.0) * keep,
            target.1 + (rel.1 - target.1) * keep,
        );
    }

    // The float: a soft spring holds the feet at the float line.
    let line = float_line(i.wet, i.density, p);
    let damping = p.float_damping * (1.0 + p.float_thick_damping * visc);
    let vy = (i.velocity[1]
        + (p.float_spring * (i.level - line - i.feet_y) - damping * i.velocity[1]) * i.dt)
        .min(p.float_max_rise_speed.max(0.1));

    SwimOutput {
        velocity: [rel.0 + i.flow[0], vy, rel.1 + i.flow[1]],
        stamina,
        exhausted,
        became_tired,
        paddling,
    }
}

/// What the rays found ahead of a swimming bear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BankProbe {
    /// A ray at the height of the body hit a surface within reach: the
    /// bear pushes at something.
    pub wall_ahead: bool,
    /// The height of the first surface that a ray down from above the
    /// bank found, just past the wall.
    pub top_y: Option<f32>,
    /// The Y part of the normal of that surface (1: flat).
    pub top_normal_y: f32,
}

/// A way out of the water onto a low bank.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BankPlan {
    /// The height of the bank top above the water, in metres.
    pub rise_m: f32,
    /// The time to pull up, in seconds.
    pub seconds: f32,
}

/// Plans a pull-up onto a bank. The bank top must be within `bank_max_m`
/// above the water and flatter than `max_slope_degrees`. Thick water makes
/// the pull slower. A higher or steeper bank is not a pull-up: the climb
/// from the water handles it.
pub fn plan_bank(
    probe: &BankProbe,
    level: f32,
    viscosity: f32,
    max_slope_degrees: f32,
    p: &SwimParams,
) -> Option<BankPlan> {
    if !probe.wall_ahead {
        return None;
    }
    let rise = probe.top_y? - level;
    if rise < -p.bank_min_m || rise > p.bank_max_m {
        return None;
    }
    if probe.top_normal_y < max_slope_degrees.to_radians().cos() {
        return None;
    }
    Some(BankPlan {
        rise_m: rise,
        seconds: p.bank_pull_seconds * (1.0 + p.bank_thick_extra * viscosity.clamp(0.0, 1.0)),
    })
}

/// Finds a bear that pushes at a bank and does not get out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StuckTimer {
    held: f32,
    reported: bool,
}

impl StuckTimer {
    /// Call it each step. `pushing` is true while the bear swims, pushes
    /// at something and does not move on. Gives true one time when the push
    /// lasts `seconds`; it gives true again only after the push stops.
    pub fn update(&mut self, dt: f32, pushing: bool, seconds: f32) -> bool {
        if !pushing {
            self.held = 0.0;
            self.reported = false;
            return false;
        }
        self.held += dt;
        if self.held >= seconds && !self.reported {
            self.reported = true;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: SwimParams = SwimParams {
        shallow_below_m: 0.15,
        swim_in_m: 0.25,
        swim_out_m: 0.22,
        wade_speed_part: 0.6,
        walk_thick_slow: 0.5,
        float_line_m: 0.18,
        soaked_extra_m: 0.08,
        float_spring: 30.0,
        float_damping: 7.0,
        float_thick_damping: 1.5,
        float_max_rise_speed: 1.5,
        paddle_speed: 0.8,
        paddle_jog_speed: 1.3,
        tired_paddle_speed: 0.3,
        thick_speed_part: 0.25,
        paddle_acceleration: 3.0,
        thick_accel_loss: 0.7,
        water_drag: 1.5,
        thick_drag: 5.0,
        thick_paddle_viscosity: 0.5,
        thick_paddle_stamina_seconds: 40.0,
        jog_stamina_seconds: 20.0,
        swim_recover_seconds: 12.0,
        regrab_part: 0.3,
        bank_max_m: 0.30,
        bank_min_m: 0.03,
        bank_pull_seconds: 0.35,
        bank_thick_extra: 2.0,
        bank_stuck_seconds: 3.0,
    };

    fn input() -> SwimInput {
        SwimInput {
            velocity: [0.0; 3],
            feet_y: 9.82,
            level: 10.0,
            density: 1.0,
            viscosity: 0.0,
            flow: [0.0; 2],
            wish: [0.0; 2],
            jog: false,
            speed_scale: 1.0,
            wind: [0.0; 2],
            wet: 0.0,
            stamina: 1.0,
            exhausted: false,
            dt: 1.0 / 60.0,
        }
    }

    /// Runs `steps` steps with a fixed input and gives the last output.
    fn run(mut i: SwimInput, steps: usize) -> (SwimInput, SwimOutput) {
        let mut out = swim_step(&i, &P);
        for _ in 0..steps {
            out = swim_step(&i, &P);
            i.velocity = out.velocity;
            i.feet_y += out.velocity[1] * i.dt;
            i.feet_y = i.feet_y.min(i.level);
            i.stamina = out.stamina;
            i.exhausted = out.exhausted;
        }
        (i, out)
    }

    #[test]
    fn a_bear_deep_under_the_surface_rises_slowly() {
        // S-254: on the bed of a 190 m deep lake the spring gave 95 m/s.
        let mut i = input();
        i.feet_y = i.level - 190.0;
        let mut top = 0.0f32;
        for _ in 0..600 {
            let out = swim_step(&i, &P);
            top = top.max(out.velocity[1]);
            i.velocity = out.velocity;
            i.feet_y += out.velocity[1] * i.dt;
        }
        assert!(top <= P.float_max_rise_speed + 1e-4, "{top}");
        assert!(top > P.float_max_rise_speed * 0.9, "{top}");
        // Near the float line the spring works as before.
        let (i, _) = run(input(), 600);
        let line = float_line(0.0, 1.0, &P);
        assert!((i.level - line - i.feet_y).abs() < 0.01, "{}", i.feet_y);
    }

    #[test]
    fn the_depth_makes_the_state_with_a_gap_at_the_edge() {
        let line = float_line(0.0, 1.0, &P);
        let s = |depth: f32, below: f32, was: bool| classify(Some(depth), below, was, line, &P);
        assert_eq!(classify(None, 0.0, false, line, &P), WaterState::Dry);
        assert_eq!(s(0.10, 0.10, false), WaterState::Shallow);
        assert_eq!(s(0.20, 0.20, false), WaterState::Wade);
        // 0.25 m starts the swim only if the feet are low enough.
        assert_eq!(s(0.25, 0.25, false), WaterState::Swim);
        assert_eq!(s(0.30, 0.02, false), WaterState::Wade);
        assert_eq!(s(0.30, -0.5, false), WaterState::Dry);
        // The swim goes on down to 0.22 m, and ends below it.
        assert_eq!(s(0.23, 0.2, true), WaterState::Swim);
        assert_eq!(s(0.21, 0.2, true), WaterState::Wade);
        assert_eq!(s(0.23, 0.2, false), WaterState::Wade);
    }

    #[test]
    fn a_wade_is_60_percent_and_thick_water_slows_the_walk() {
        assert_eq!(walk_scale(WaterState::Dry, 1.0, &P), 1.0);
        assert_eq!(walk_scale(WaterState::Shallow, 0.0, &P), 1.0);
        assert!((walk_scale(WaterState::Shallow, 1.0, &P) - 0.5).abs() < 1e-6);
        assert!((walk_scale(WaterState::Wade, 0.0, &P) - 0.6).abs() < 1e-6);
        assert!((walk_scale(WaterState::Wade, 1.0, &P) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn the_float_line_gets_lower_when_wet_and_higher_in_dense_water() {
        assert!((float_line(0.0, 1.0, &P) - 0.18).abs() < 1e-6);
        assert!((float_line(1.0, 1.0, &P) - 0.26).abs() < 1e-6);
        assert!((float_line(0.0, 1.6, &P) - 0.1125).abs() < 1e-6);
        assert!(float_line(1.0, 1.6, &P) > float_line(0.0, 1.6, &P));
    }

    #[test]
    fn the_spring_holds_the_bear_at_the_float_line() {
        let mut i = input();
        i.feet_y = 9.2; // dropped in, 0.8 m under the surface
        let (end, _) = run(i, 240);
        assert!((end.feet_y - (10.0 - 0.18)).abs() < 0.01, "{}", end.feet_y);
        assert!(end.velocity[1].abs() < 0.01);
    }

    #[test]
    fn a_soaked_bear_floats_lower() {
        let mut i = input();
        i.wet = 1.0;
        let (end, _) = run(i, 240);
        assert!((end.feet_y - (10.0 - 0.26)).abs() < 0.01, "{}", end.feet_y);
    }

    #[test]
    fn thick_water_damps_the_bob_faster() {
        let bob = |visc: f32| {
            let mut i = input();
            i.viscosity = visc;
            i.feet_y = 9.7;
            let mut peak = 0.0f32;
            let mut out;
            let mut j = i;
            for _ in 0..120 {
                out = swim_step(&j, &P);
                j.velocity = out.velocity;
                j.feet_y += out.velocity[1] * j.dt;
                peak = peak.max(j.feet_y - (10.0 - 0.18));
            }
            peak
        };
        assert!(bob(1.0) < bob(0.0), "{} {}", bob(1.0), bob(0.0));
    }

    #[test]
    fn the_paddle_speed_falls_with_the_viscosity() {
        let speed = |visc: f32, jog: bool| {
            let mut i = input();
            i.viscosity = visc;
            i.wish = [0.0, 1.0];
            i.jog = jog;
            let (end, _) = run(i, 600);
            end.velocity[2]
        };
        assert!((speed(0.0, false) - 0.8).abs() < 0.01);
        assert!((speed(0.0, true) - 1.3).abs() < 0.01);
        // At 1 the top speed is 25%.
        assert!(
            (speed(1.0, false) - 0.2).abs() < 0.01,
            "{}",
            speed(1.0, false)
        );
        assert!(speed(0.5, false) < speed(0.0, false));
    }

    #[test]
    fn thick_water_slows_the_start_and_the_glide() {
        let after = |visc: f32| {
            let mut i = input();
            i.viscosity = visc;
            i.wish = [0.0, 1.0];
            run(i, 30).0.velocity[2] // half a second
        };
        assert!(after(1.0) < after(0.0));
        // A glide: speed 0.8 and no push.
        let glide = |visc: f32| {
            let mut i = input();
            i.viscosity = visc;
            i.velocity = [0.0, 0.0, 0.8];
            run(i, 30).0.velocity[2]
        };
        assert!(glide(1.0) < glide(0.0));
        assert!(glide(0.0) > 0.0);
    }

    #[test]
    fn the_current_carries_the_bear_and_the_paddle_adds_to_it() {
        let mut i = input();
        i.flow = [2.0, 0.0];
        let (end, _) = run(i, 600);
        assert!((end.velocity[0] - 2.0).abs() < 0.01, "{:?}", end.velocity);
        // Paddle across the current: the sideways speed is the paddle.
        let mut i = input();
        i.flow = [2.0, 0.0];
        i.wish = [0.0, 1.0];
        let (end, _) = run(i, 600);
        assert!((end.velocity[0] - 2.0).abs() < 0.01);
        assert!((end.velocity[2] - 0.8).abs() < 0.01);
        // Paddle against the current: it is faster than the paddle only
        // if the paddle is faster than the flow.
        let mut i = input();
        i.flow = [2.0, 0.0];
        i.wish = [-1.0, 0.0];
        let (end, _) = run(i, 600);
        assert!(end.velocity[0] > 1.0, "{:?}", end.velocity);
    }

    #[test]
    fn the_velocity_does_not_jump_where_the_current_starts() {
        let mut i = input();
        i.velocity = [0.5, 0.0, 0.0];
        i.flow = [3.0, 0.0];
        let out = swim_step(&i, &P);
        assert!((out.velocity[0] - 0.5).abs() < 0.2, "{:?}", out.velocity);
    }

    #[test]
    fn a_jog_uses_stamina_and_a_normal_paddle_does_not() {
        let mut i = input();
        i.wish = [0.0, 1.0];
        i.stamina = 0.5;
        let (_, out) = run(i, 60);
        assert!(out.stamina > 0.5, "a normal paddle rests: {}", out.stamina);
        i.jog = true;
        let (_, out) = run(i, 60);
        assert!(out.stamina < 0.5, "a jog uses it: {}", out.stamina);
    }

    #[test]
    fn a_paddle_in_thick_water_uses_stamina_above_half() {
        let drain = |visc: f32| {
            let mut i = input();
            i.wish = [0.0, 1.0];
            i.viscosity = visc;
            i.stamina = 0.5;
            run(i, 60).1.stamina
        };
        assert!(drain(0.4) > 0.5);
        assert!(drain(0.8) < 0.5);
        assert!(drain(1.0) < drain(0.8));
    }

    #[test]
    fn a_bear_with_no_stamina_paddles_at_a_third_of_a_metre_and_comes_back() {
        let mut i = input();
        i.wish = [0.0, 1.0];
        i.viscosity = 1.0;
        i.stamina = 0.01;
        // The paddle uses the rest of the stamina.
        let mut out = swim_step(&i, &P);
        for _ in 0..60 {
            out = swim_step(&i, &P);
            i.stamina = out.stamina;
            i.exhausted = out.exhausted;
            if out.became_tired {
                break;
            }
        }
        assert!(out.became_tired);
        assert!(out.exhausted);
        // Clear water, tired: 0.3 m/s. It floats and does not sink.
        let mut t = input();
        t.wish = [0.0, 1.0];
        t.exhausted = true;
        t.stamina = 0.0;
        let (end, out) = run(t, 60);
        assert!((end.velocity[2] - 0.3).abs() < 0.02, "{:?}", end.velocity);
        assert!(!out.exhausted || out.stamina < 0.3);
        assert!((end.feet_y - 9.82).abs() < 0.01);
        // Rest: 12 s fills it, and the tired state ends at 30% (3.6 s).
        let mut r = input();
        r.exhausted = true;
        r.stamina = 0.0;
        let (end, out) = run(r, 60 * 4);
        assert!(!out.exhausted, "{}", end.stamina);
        assert!(end.stamina >= 0.3);
    }

    #[test]
    fn fewer_limbs_paddle_slower() {
        let mut i = input();
        i.wish = [0.0, 1.0];
        i.speed_scale = 0.5;
        let (end, _) = run(i, 600);
        assert!((end.velocity[2] - 0.4).abs() < 0.01);
    }

    fn bank(top: Option<f32>, normal_y: f32, wall: bool) -> BankProbe {
        BankProbe {
            wall_ahead: wall,
            top_y: top,
            top_normal_y: normal_y,
        }
    }

    #[test]
    fn a_low_flat_bank_is_a_pull_up() {
        let plan = plan_bank(&bank(Some(10.2), 1.0, true), 10.0, 0.0, 50.0, &P).unwrap();
        assert!((plan.rise_m - 0.2).abs() < 1e-5);
        assert!((plan.seconds - 0.35).abs() < 1e-6);
        // A bank at the water level counts.
        assert!(plan_bank(&bank(Some(10.0), 1.0, true), 10.0, 0.0, 50.0, &P).is_some());
    }

    #[test]
    fn a_high_steep_or_open_bank_is_no_pull_up() {
        // Higher than 0.30 m: a climb.
        assert!(plan_bank(&bank(Some(10.4), 1.0, true), 10.0, 0.0, 50.0, &P).is_none());
        // Too steep to walk on.
        assert!(plan_bank(&bank(Some(10.2), 0.5, true), 10.0, 0.0, 50.0, &P).is_none());
        // Under water: the bear wades.
        assert!(plan_bank(&bank(Some(9.8), 1.0, true), 10.0, 0.0, 50.0, &P).is_none());
        // Nothing ahead.
        assert!(plan_bank(&bank(Some(10.2), 1.0, false), 10.0, 0.0, 50.0, &P).is_none());
        assert!(plan_bank(&bank(None, 1.0, true), 10.0, 0.0, 50.0, &P).is_none());
    }

    #[test]
    fn thick_water_makes_the_pull_up_slower() {
        let b = bank(Some(10.1), 1.0, true);
        let thin = plan_bank(&b, 10.0, 0.0, 50.0, &P).unwrap().seconds;
        let thick = plan_bank(&b, 10.0, 1.0, 50.0, &P).unwrap().seconds;
        assert!((thick - thin * 3.0).abs() < 1e-5);
    }

    #[test]
    fn the_stuck_timer_reports_once_after_three_seconds() {
        let mut t = StuckTimer::default();
        let mut reports = 0;
        for _ in 0..(60 * 8) {
            if t.update(1.0 / 60.0, true, 3.0) {
                reports += 1;
            }
        }
        assert_eq!(reports, 1);
        // A pause re-arms it.
        t.update(1.0 / 60.0, false, 3.0);
        let mut again = 0;
        for _ in 0..(60 * 4) {
            if t.update(1.0 / 60.0, true, 3.0) {
                again += 1;
            }
        }
        assert_eq!(again, 1);
        // A short push does not report.
        let mut t = StuckTimer::default();
        assert!(!(0..120).any(|_| t.update(1.0 / 60.0, true, 3.0)));
    }

    #[test]
    fn a_tumble_into_deep_water_ends_at_the_surface() {
        let p = SwimParams::default();
        // Lake #32 of seed 1: level 17.5 m, 17 m deep where the bear sank.
        assert!(tumble_ends_in_water(17.0, 17.5, 17.0, &p));
        // Above the surface, or in shallow water: the tumble goes on.
        assert!(!tumble_ends_in_water(18.0, 17.5, 17.0, &p));
        assert!(!tumble_ends_in_water(17.4, 17.5, 0.1, &p));
        let line = float_line(0.0, 1.0, &p);
        let feet = surface_feet_y(0.8, 17.5, line);
        assert!((feet - (17.5 - line)).abs() < 1e-4);
        // The feet then are deep enough to start a swim.
        let state = classify(Some(16.7), 17.5 - feet, false, line, &p);
        assert_eq!(state, WaterState::Swim);
        // A bear already above the float line keeps its height.
        assert_eq!(surface_feet_y(18.0, 17.5, line), 18.0);
    }
}

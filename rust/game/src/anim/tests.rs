use super::*;
use crate::bear_shape::{define, Recipe};
use crate::limbs::{profile, GaitTuning};

const DT: f32 = 1.0 / 60.0;

/// A ground plane that rises along +Z, with one grip and softness.
struct Plane {
    rise: f32,
    grip: f32,
    soft: f32,
    casts: usize,
}

impl Plane {
    fn flat() -> Plane {
        Plane {
            rise: 0.0,
            grip: 1.0,
            soft: 0.0,
            casts: 0,
        }
    }

    fn height(&self, z: f32) -> f32 {
        self.rise * z
    }

    fn normal(&self) -> Vec3 {
        Vec3::new(0.0, 1.0, -self.rise).normalize()
    }
}

impl Surface for Plane {
    fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
        self.casts += 1;
        let y = self.height(from.z);
        (from.y >= y && to.y <= y).then(|| Hit {
            point: Vec3::new(from.x, y, from.z),
            normal: self.normal(),
            id: 0,
        })
    }

    fn grip(&mut self, _hit: &Hit) -> f32 {
        self.grip
    }
}

impl Ground for Plane {
    fn softness(&mut self, _hit: &Hit) -> f32 {
        self.soft
    }
}

fn rig() -> Rig {
    Rig::from_points(
        define(&Recipe::default())
            .iter()
            .map(|d| (d.id, d.joint, d.tip)),
    )
    .expect("the bear has a body and four limbs")
}

/// A bear that the test moves along +Z on a plane.
struct Walker {
    rig: Rig,
    p: AnimParams,
    anim: BearAnim,
    ground: Plane,
    z: f32,
    y: f32,
    pose: Pose,
    limbs: LimbSet,
    view: MoveView,
}

impl Walker {
    fn new(ground: Plane) -> Walker {
        let mut w = Walker {
            rig: rig(),
            p: AnimParams::default(),
            anim: BearAnim::default(),
            ground,
            z: 0.0,
            y: 0.0,
            pose: Pose {
                body: Affine3A::IDENTITY,
                head: Quat::IDENTITY,
                ears: [Quat::IDENTITY; 2],
                limbs: [Affine3A::IDENTITY; 4],
                hump: Vec3::ZERO,
                ends: [Quat::IDENTITY; 4],
            },
            limbs: LimbSet::ALL,
            view: MoveView::default(),
        };
        w.step(0.0, true);
        w
    }

    fn model(&self) -> Affine3A {
        Affine3A::from_translation(Vec3::new(0.0, self.y, self.z))
    }

    /// One step at a speed along +Z. On the floor, the bear follows
    /// the plane.
    fn step(&mut self, speed: f32, on_floor: bool) {
        self.step_in(AnimMode::Ground, speed, on_floor);
    }

    /// One step of a bear that swims at the surface.
    fn swim(&mut self, speed: f32) {
        let swim = SwimMove {
            paddling: true,
            velocity: Vec3::new(0.0, 0.0, speed),
            full_speed: speed,
            ..SwimMove::default()
        };
        self.step_in(AnimMode::Swim(swim), speed, false);
    }

    fn step_in(&mut self, mode: AnimMode, speed: f32, on_floor: bool) {
        self.z += speed * DT;
        if on_floor {
            self.y = self.ground.height(self.z);
        }
        let input = AnimInput {
            dt: DT,
            model: self.model(),
            on_floor,
            floor_normal: self.ground.normal(),
            mode,
            limbs: self.limbs,
            profile: profile(self.limbs, &GaitTuning::default()),
            view: self.view,
        };
        self.pose = self
            .anim
            .update(&self.rig, &self.p, &input, &mut self.ground);
        self.check();
    }

    fn run(&mut self, speed: f32, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            self.step(speed, true);
        }
    }

    /// The speed of the gait of the limbs, at a part of the walk speed.
    fn gait_speed(&self, walk: f32) -> f32 {
        walk * profile(self.limbs, &GaitTuning::default()).speed_scale
    }

    /// Gives the end of a limb in the world, from the pose.
    fn tip(&self, limb: usize) -> Vec3 {
        (self.model() * self.pose.body * self.pose.limbs[limb])
            .transform_point3(self.rig.limb_tip[limb])
    }

    fn check(&self) {
        let pose = &self.pose;
        assert!(pose.body.is_finite() && pose.head.is_finite() && pose.hump.is_finite());
        assert!(pose.limbs.iter().all(|l| l.is_finite()));
        assert!(pose.ears.iter().all(|e| e.is_finite()));
    }
}

#[test]
fn the_rig_has_the_size_of_the_bear() {
    let rig = rig();
    assert!((rig.hip_height() - 0.144).abs() < 0.01);
    assert!(rig.limb_joint[0].x > 0.0 && rig.limb_joint[1].x < 0.0);
    // The soles are on the ground, and the paws are below the hips.
    for foot in 0..2 {
        let sole = rig.body_joint + rig.limb_joint[2 + foot] + rig.limb_tip[2 + foot];
        assert!(sole.y.abs() < 0.005, "sole {sole}");
        let paw = rig.body_joint + rig.limb_joint[foot] + rig.limb_tip[foot];
        assert!(paw.y < rig.hip_height() && paw.y > 0.03, "paw {paw}");
    }
}

#[test]
fn a_bear_that_stands_has_its_rest_pose() {
    let mut w = Walker::new(Plane::flat());
    // Later, it moves its weight and its feet.
    w.run(0.0, 1.0);
    for foot in 0..2 {
        let home = w.rig.foot_home(foot);
        assert!(w.tip(2 + foot).distance(home) < 0.004, "foot {foot}");
        let rest = w.rig.body_joint + w.rig.limb_joint[foot] + w.rig.limb_tip[foot];
        assert!(w.tip(foot).distance(rest) < 0.035, "paw {foot}");
    }
    let lift = w.pose.body.translation.y - w.rig.body_joint.y;
    assert!(lift.abs() < 0.004, "lift {lift}");
    // A bear that stands uses no ray casts, until it moves a foot.
    let casts = w.ground.casts;
    w.run(0.0, 0.4);
    assert_eq!(w.ground.casts, casts);
}

#[test]
fn slow_is_a_walk_and_fast_is_a_run() {
    let p = AnimParams::default();
    let slow = duty_factor(stride_length(0.4, 0.0, &p), &p);
    let walk = duty_factor(stride_length(1.4, 0.0, &p), &p);
    let jog = duty_factor(stride_length(3.2, 0.0, &p), &p);
    assert!(slow > 0.5, "slow {slow}");
    assert!(walk < slow && jog < walk, "walk {walk}, jog {jog}");
    assert!(stride_length(3.2, 0.0, &p) > stride_length(1.4, 0.0, &p));
    // Slippery ground makes the strides shorter.
    assert!(stride_length(1.4, 1.0, &p) < stride_length(1.4, 0.0, &p));
}

#[test]
fn planted_feet_stay_at_their_place_and_the_legs_take_turns() {
    for speed in [0.5, 1.4, 3.2] {
        let mut w = Walker::new(Plane::flat());
        let mut last = [w.anim.foot(0), w.anim.foot(1)];
        let mut steps = [0; 2];
        let mut both_in_the_air = 0;
        let frames = (4.0 / DT) as usize;
        for _ in 0..frames {
            w.step(speed, true);
            let now = [w.anim.foot(0), w.anim.foot(1)];
            for foot in 0..2 {
                if now[foot].1 && last[foot].1 {
                    let moved = now[foot].0.distance(last[foot].0);
                    assert!(moved < 1e-5, "a planted foot moved {moved} m");
                }
                if now[foot].1 && !last[foot].1 {
                    steps[foot] += 1;
                }
            }
            if !now[0].1 && !now[1].1 {
                both_in_the_air += 1;
            }
            last = now;
        }
        let long = if speed > 2.5 {
            w.anim.flow.run_stride
        } else {
            1.0
        };
        let stride = long * stride_length(speed, 0.0, &w.p);
        let expected = (speed * 4.0 / stride) as i32;
        for count in steps {
            assert!(
                (count - expected).abs() <= 2,
                "speed {speed}: {count} steps, expected {expected}"
            );
        }
        if speed < 0.6 {
            assert_eq!(both_in_the_air, 0, "a walk has a foot on the ground");
        } else if speed < 2.0 {
            // A quick walk still carries its weight on one foot or the other.
            assert!(
                both_in_the_air < frames / 50,
                "{both_in_the_air} steps in the air"
            );
        } else {
            assert!(both_in_the_air > frames / 10, "a run has a flight part");
        }
    }
}

#[test]
fn the_legs_reach_their_feet() {
    let mut w = Walker::new(Plane::flat());
    w.run(1.4, 1.0);
    for _ in 0..120 {
        w.step(1.4, true);
        for foot in 0..2 {
            let (pos, planted) = w.anim.foot(foot);
            if planted {
                // The heel or the toes are at the foot. So the middle of the
                // sole is above it, by half of the length of a foot at most.
                let tip = w.tip(2 + foot);
                let half = w.p.foot_half_length;
                assert!(
                    flat(tip - pos).length() < 0.5 * half,
                    "tip {tip}, foot {pos}"
                );
                let up = tip.y - pos.y;
                assert!((-0.002..half).contains(&up), "tip {tip}, foot {pos}");
            }
        }
    }
}

#[test]
fn the_feet_follow_a_slope_and_the_body_leans() {
    let mut w = Walker::new(Plane {
        rise: 0.5,
        ..Plane::flat()
    });
    w.run(1.0, 3.0);
    for _ in 0..60 {
        w.step(1.0, true);
        for foot in 0..2 {
            let (pos, planted) = w.anim.foot(foot);
            if planted {
                assert!((pos.y - w.ground.height(pos.z)).abs() < 1e-4);
            }
        }
    }
    // The top of the body leans into the hill.
    let up = w.pose.body.matrix3 * Vec3::Y;
    let flat_walk = {
        let mut f = Walker::new(Plane::flat());
        f.run(1.0, 4.0);
        f.pose.body.matrix3 * Vec3::Y
    };
    assert!(up.z > flat_walk.z + 0.05, "up {up}, flat {flat_walk}");
}

#[test]
fn the_bear_sinks_into_sand() {
    let mut w = Walker::new(Plane {
        soft: 1.0,
        ..Plane::flat()
    });
    w.run(1.0, 2.0);
    w.run(0.0, 2.0);
    for foot in 0..2 {
        let (pos, planted) = w.anim.foot(foot);
        assert!(planted);
        assert!((pos.y + w.p.sink_depth).abs() < 1e-4, "foot at {}", pos.y);
    }
    let lift = w.pose.body.translation.y - w.rig.body_joint.y;
    assert!(lift < -0.5 * w.p.sink_depth, "lift {lift}");
}

#[test]
fn the_feet_slip_on_low_grip() {
    let mut w = Walker::new(Plane {
        grip: 0.1,
        ..Plane::flat()
    });
    w.run(1.4, 1.0);
    let mut slid = 0.0;
    let mut last = [w.anim.foot(0), w.anim.foot(1)];
    for _ in 0..120 {
        w.step(1.4, true);
        for foot in 0..2 {
            let now = w.anim.foot(foot);
            if now.1 && last[foot].1 {
                slid += now.0.z - last[foot].0.z;
            }
            last[foot] = now;
        }
    }
    assert!(slid > 0.1, "the planted feet slid {slid} m");
}

#[test]
fn the_feet_go_back_below_the_hips_after_a_stop() {
    let mut w = Walker::new(Plane::flat());
    w.run(3.2, 2.0);
    w.run(0.0, 1.5);
    for foot in 0..2 {
        let (pos, planted) = w.anim.foot(foot);
        let home = w.model().transform_point3(w.rig.foot_home(foot));
        assert!(planted, "foot {foot} is in the air");
        let limit = w.p.idle_step_distance + 1e-3;
        assert!(pos.distance(home) <= limit, "foot {foot} at {pos}");
    }
}

#[test]
fn a_landing_squashes_the_body_and_it_comes_back() {
    let mut w = Walker::new(Plane::flat());
    w.run(0.0, 0.5);
    // A fall of 0.5 s from 1 m.
    w.y = 1.0;
    let mut speed_y = 0.0;
    while w.y > 0.0 {
        speed_y -= 14.0 * DT;
        w.y = (w.y + speed_y * DT).max(0.0);
        w.step(0.0, false);
    }
    assert!(!w.anim.is_grounded());
    let mut shortest = 1.0_f32;
    for _ in 0..30 {
        w.step(0.0, true);
        shortest = shortest.min((w.pose.body.matrix3 * Vec3::Y).length());
    }
    assert!(
        shortest < 0.92,
        "the body is {shortest} tall at the landing"
    );
    w.run(0.0, 3.0);
    let tall = (w.pose.body.matrix3 * Vec3::Y).length();
    // The breath still moves it.
    assert!((tall - 1.0).abs() < 0.02, "the body is {tall} tall at rest");
}

#[test]
fn a_start_tilts_the_body_and_moves_the_ears_and_the_hump() {
    let mut w = Walker::new(Plane::flat());
    w.run(0.0, 1.0);
    let mut most_pitch = 0.0_f32;
    let mut most_hump = 0.0_f32;
    let mut most_ear = 0.0_f32;
    for _ in 0..40 {
        w.step(3.2, true);
        let up = w.pose.body.matrix3 * Vec3::Y;
        most_pitch = most_pitch.max(up.z);
        // The hump stays behind (-Z).
        most_hump = most_hump.max(-w.pose.hump.z);
        most_ear = most_ear.max(w.pose.ears[0].angle_between(Quat::IDENTITY));
    }
    assert!(most_pitch > 0.08, "pitch {most_pitch}");
    assert!(most_hump > 0.002, "hump {most_hump}");
    assert!(most_ear > 0.05, "ear {most_ear}");
}

#[test]
fn the_arms_swing_against_the_legs() {
    let mut w = Walker::new(Plane::flat());
    w.run(1.4, 2.0);
    let mut sum = 0.0;
    let mut swing = 0.0_f32;
    for _ in 0..240 {
        w.step(1.4, true);
        let to_model = w.model().inverse();
        let left_paw = to_model.transform_point3(w.tip(0)).z;
        let left_foot = to_model.transform_point3(w.tip(2)).z;
        let right_foot = to_model.transform_point3(w.tip(3)).z;
        // The left paw is in front when the right foot is in front.
        sum += (left_paw - 0.03) * (right_foot - left_foot);
        swing = swing.max((left_paw - 0.03).abs());
    }
    assert!(swing > 0.02, "the paw swings {swing} m");
    assert!(sum > 0.0, "the left arm swings with the left leg ({sum})");
}

#[test]
fn a_climb_gives_the_arms_the_wall_pose_and_a_restart_is_safe() {
    let mut w = Walker::new(Plane::flat());
    w.run(1.4, 1.0);
    for i in 0..90 {
        let input = AnimInput {
            dt: DT,
            model: w.model(),
            on_floor: false,
            floor_normal: Vec3::Y,
            mode: AnimMode::Climb {
                travel: i as f32 * 0.01,
            },
            limbs: LimbSet::ALL,
            profile: profile(LimbSet::ALL, &GaitTuning::default()),
            view: MoveView::default(),
        };
        w.pose = w.anim.update(&w.rig, &w.p, &input, &mut w.ground);
        w.check();
    }
    // The paws are above the shoulders.
    let shoulder = w.rig.body_joint + w.rig.limb_joint[0];
    assert!(w.tip(0).y > shoulder.y + 0.05, "paw at {}", w.tip(0));
    // A jump to a far place.
    w.z += 500.0;
    w.run(1.4, 1.0);
    let (pos, _) = w.anim.foot(0);
    assert!((pos.z - w.z).abs() < 0.3);
}

fn without(lost: &[usize]) -> LimbSet {
    lost.iter().fold(LimbSet::ALL, |s, &i| s.with(i, false))
}

#[test]
fn a_bear_on_one_leg_hops_and_bounces() {
    let mut w = Walker::new(Plane::flat());
    w.limbs = without(&[3]);
    let speed = w.gait_speed(1.4);
    w.run(speed, 1.0);
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    let mut steps = 0;
    let mut last = w.anim.foot(0).1;
    for _ in 0..180 {
        w.step(speed, true);
        let y = w.pose.body.translation.y;
        low = low.min(y);
        high = high.max(y);
        let planted = w.anim.foot(0).1;
        if planted && !last {
            steps += 1;
        }
        last = planted;
        // The one sole stays near the middle of the body.
        let sole = w.model().inverse().transform_point3(w.tip(2));
        assert!(sole.x.abs() < 0.05, "sole {sole}");
    }
    assert!(steps >= 4, "{steps} hops in 3 s");
    assert!(high - low > 0.6 * w.p.hop_height, "bounce {}", high - low);
    // The body leans over the left leg: its top goes to +X.
    let up = w.pose.body.matrix3 * Vec3::Y;
    assert!(up.x > 0.02, "up {up}");
}

#[test]
fn a_bear_without_legs_lies_and_pulls_with_its_arms() {
    let mut w = Walker::new(Plane::flat());
    w.limbs = without(&[2, 3]);
    let speed = w.gait_speed(1.4);
    w.run(speed, 2.0);
    let mut steps = [0; 2];
    let mut last = [w.anim.foot(0), w.anim.foot(1)];
    for _ in 0..240 {
        w.step(speed, true);
        // The body lies on its belly, low on the ground.
        // It gets longer and shorter, so only its way counts.
        let up = (w.pose.body.matrix3 * Vec3::Y).normalize();
        assert!(up.z > 0.85, "the body points ahead: {up}");
        let hips = w.pose.body.transform_point3(w.rig.hip_pivot);
        assert!(hips.y < 0.1, "hips at {hips}");
        for arm in 0..2 {
            let now = w.anim.foot(arm);
            if now.1 {
                // A planted paw stays, and the arm reaches it.
                if last[arm].1 {
                    assert!(now.0.distance(last[arm].0) < 1e-5);
                }
                let tip = w.tip(arm);
                assert!(tip.distance(now.0) < 0.03, "paw {tip}, contact {}", now.0);
            } else if last[arm].1 {
                steps[arm] += 1;
            }
            last[arm] = now;
        }
    }
    assert!(steps.iter().all(|&n| n >= 2), "steps {steps:?}");
}

#[test]
fn a_wriggle_turns_the_body_from_side_to_side_and_uses_no_rays() {
    let mut w = Walker::new(Plane::flat());
    w.limbs = without(&[0, 1, 2, 3]);
    let speed = w.gait_speed(1.4);
    w.run(speed, 2.0);
    let casts = w.ground.casts;
    let (mut left, mut right) = (0.0_f32, 0.0_f32);
    for _ in 0..240 {
        w.step(speed, true);
        let up = w.pose.body.matrix3 * Vec3::Y;
        left = left.max(up.x);
        right = right.min(up.x);
    }
    assert!(left > 0.05 && right < -0.05, "wriggle {right} to {left}");
    assert_eq!(w.ground.casts, casts);
}

#[test]
fn each_limb_set_gives_a_safe_pose() {
    for bits in 0..16_usize {
        let limbs = (0..4).fold(LimbSet::ALL, |s, i| s.with(i, bits & (1 << i) != 0));
        let mut w = Walker::new(Plane {
            rise: 0.3,
            grip: 0.5,
            soft: 0.5,
            casts: 0,
        });
        w.limbs = limbs;
        let speed = w.gait_speed(3.2);
        w.run(speed, 1.0);
        w.run(0.0, 0.5);
        // A fall, and a change to all limbs in the middle of a walk.
        w.y += 0.5;
        for _ in 0..20 {
            w.step(speed, false);
        }
        w.limbs = LimbSet::ALL;
        w.run(1.4, 0.5);
    }
}

/// A vertical wall at z = `at`. It faces -Z. Above `top`, it has no
/// surface.
struct Wall {
    at: f32,
    top: f32,
    casts: usize,
}

impl Surface for Wall {
    fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
        self.casts += 1;
        if from.z > self.at || to.z < self.at {
            return None;
        }
        let t = (self.at - from.z) / (to.z - from.z).max(1e-6);
        let point = from.lerp(to, t);
        (point.y <= self.top).then_some(Hit {
            point,
            normal: -Vec3::Z,
            id: 0,
        })
    }

    fn grip(&mut self, _hit: &Hit) -> f32 {
        1.0
    }
}

impl Ground for Wall {
    fn softness(&mut self, _hit: &Hit) -> f32 {
        0.0
    }
}

/// A bear that climbs the wall: the model looks at the wall.
struct Climber {
    rig: Rig,
    p: AnimParams,
    anim: BearAnim,
    wall: Wall,
    limbs: LimbSet,
    x: f32,
    y: f32,
    travel: f32,
    pose: Pose,
    view: MoveView,
}

impl Climber {
    fn new(limbs: LimbSet) -> Climber {
        let mut c = Climber {
            rig: rig(),
            p: AnimParams::default(),
            anim: BearAnim::default(),
            wall: Wall {
                at: 1.0,
                top: 100.0,
                casts: 0,
            },
            limbs,
            x: 0.0,
            y: 0.0,
            travel: 0.0,
            view: MoveView::default(),
            pose: Pose {
                body: Affine3A::IDENTITY,
                head: Quat::IDENTITY,
                ears: [Quat::IDENTITY; 2],
                limbs: [Affine3A::IDENTITY; 4],
                hump: Vec3::ZERO,
                ends: [Quat::IDENTITY; 4],
            },
        };
        c.step(0.0);
        c
    }

    fn model(&self) -> Affine3A {
        Affine3A::from_translation(Vec3::new(self.x, self.y, self.wall.at - WALL_Z))
    }

    /// One step up the wall at a speed.
    fn step(&mut self, speed: f32) {
        self.step_to(speed, 0.0);
    }

    /// One step up and to the side.
    fn step_to(&mut self, speed: f32, side: f32) {
        self.x += side * DT;
        self.y += speed * DT;
        self.travel += speed.hypot(side) * DT;
        let input = AnimInput {
            dt: DT,
            model: self.model(),
            on_floor: false,
            floor_normal: Vec3::Y,
            mode: AnimMode::Climb {
                travel: self.travel,
            },
            limbs: self.limbs,
            profile: profile(self.limbs, &GaitTuning::default()),
            view: self.view,
        };
        self.pose = self.anim.update(&self.rig, &self.p, &input, &mut self.wall);
        assert!(self.pose.body.is_finite());
        assert!(self.pose.limbs.iter().all(|l| l.is_finite()));
    }

    fn tip(&self, limb: usize) -> Vec3 {
        (self.model() * self.pose.body * self.pose.limbs[limb])
            .transform_point3(self.rig.limb_tip[limb])
    }
}

#[test]
fn the_hands_hold_the_wall_and_step_in_turn() {
    let mut c = Climber::new(LimbSet::ALL);
    for _ in 0..30 {
        c.step(0.0);
    }
    let mut last = [0, 1, 2, 3].map(|i| c.anim.hold(i));
    let mut steps = [0; 4];
    let mut both_off = 0;
    for _ in 0..180 {
        c.step(0.7);
        let now = [0, 1, 2, 3].map(|i| c.anim.hold(i));
        // The two hands never move at the same time for long.
        both_off = if now[0].1 || now[1].1 {
            0
        } else {
            both_off + 1
        };
        assert!(both_off < 4, "both hands are off the wall");
        for i in 0..4 {
            if now[i].1 {
                // A hold is on the wall and stays at its place.
                assert!((now[i].0.z - (c.wall.at - 0.012)).abs() < 1e-4);
                if last[i].1 {
                    assert!(now[i].0.distance(last[i].0) < 1e-5);
                }
                if !last[i].1 {
                    steps[i] += 1;
                }
            }
            last[i] = now[i];
        }
        // The paws reach their holds while the bear climbs.
        for hand in 0..2 {
            if now[hand].1 {
                let tip = c.tip(hand);
                let far = tip.distance(now[hand].0);
                let joint = c
                    .model()
                    .transform_point3(c.pose.body.transform_point3(c.rig.limb_joint[hand]));
                assert!(
                    far < 0.03,
                    "paw {tip} is {far} from {} (shoulder {joint})",
                    now[hand].0
                );
            }
        }
    }
    // 2.1 m in 3 s with long reaches: each limb steps many times.
    assert!(steps.iter().all(|&n| n >= 5), "steps {steps:?}");
}

/// Mikey, 2027-01-01: the paw goes straight to the next hold. It does not swing up
/// over the head, and it does not come from behind.
#[test]
fn a_paw_goes_straight_to_its_next_hold_in_front_of_the_shoulder() {
    for (speed, side) in [(0.4, 0.0), (0.7, 0.0), (1.0, 0.0), (-0.6, 0.0), (0.1, 0.6)] {
        let mut c = Climber::new(LimbSet::ALL);
        for _ in 0..40 {
            c.step(0.0);
        }
        let mut ways: [Vec<Vec3>; 2] = [Vec::new(), Vec::new()];
        let mut steps = 0;
        for _ in 0..240 {
            c.step_to(speed, side);
            for (arm, way) in ways.iter_mut().enumerate() {
                let joint = (c.model() * c.pose.body).transform_point3(c.rig.limb_joint[arm]);
                let paw = c.tip(arm);
                let off = paw - joint;
                // In front of the shoulder, and never straight up.
                assert!(off.z > 0.045, "{speed}: the paw is {off} from its shoulder");
                assert!(
                    off.y < 2.2 * off.z,
                    "{speed}: the paw is {off} over the head"
                );
                let (hold, held) = c.anim.hold(arm);
                way.push(hold);
                if !held {
                    continue;
                }
                let (from, to) = (way[0], hold);
                if from.distance(to) > 0.04 {
                    steps += 1;
                    let along = (to - from).normalize();
                    for at in &way[..] {
                        let w = *at - from;
                        let out = (w - along * w.dot(along)).length();
                        assert!(out < 0.02, "{speed}: {out} m off the line");
                    }
                }
                *way = vec![hold];
            }
        }
        assert!(steps >= 4, "{speed}: {steps} steps");
    }
}

#[test]
fn a_bear_that_holds_still_on_a_wall_uses_no_rays() {
    let mut c = Climber::new(LimbSet::ALL);
    for _ in 0..60 {
        c.step(0.7);
    }
    for _ in 0..30 {
        c.step(0.0);
    }
    let casts = c.wall.casts;
    for _ in 0..60 {
        c.step(0.0);
    }
    assert_eq!(c.wall.casts, casts);
    // Each step of a hand uses its fan of 4 rays, and a foot 2 rays.
    let mut c = Climber::new(LimbSet::ALL);
    assert_eq!(c.wall.casts, 4 + 4 + 2 + 2);
    for _ in 0..30 {
        c.step(0.0);
    }
    assert_eq!(c.wall.casts, 12);
}

#[test]
fn with_one_hand_the_body_hangs_to_its_side() {
    let mut c = Climber::new(without(&[0]));
    for _ in 0..90 {
        c.step(0.0);
    }
    // The right side (-X) is higher: the X axis of the body goes down.
    let x = c.pose.body.matrix3 * Vec3::X;
    assert!(x.y < -0.03, "x axis {x}");
    let full = {
        let mut c = Climber::new(LimbSet::ALL);
        for _ in 0..90 {
            c.step(0.0);
        }
        c.pose.body.translation.y
    };
    assert!(c.pose.body.translation.y < full, "one hand hangs lower");
}

#[test]
fn a_hand_above_the_top_of_the_wall_reaches_and_tries_again() {
    let mut c = Climber::new(LimbSet::ALL);
    c.wall.top = 0.5;
    for _ in 0..120 {
        c.step(0.5);
    }
    // The hands are above the top now. They cannot hold, and they try
    // again only after a short time.
    assert!(!c.anim.hold(0).1 && !c.anim.hold(1).1);
    let casts = c.wall.casts;
    c.step(0.0);
    assert!(c.wall.casts - casts <= 8);
}

/// The largest turn of a limb in one step, over a scene.
#[derive(Default)]
struct Smooth {
    last: Option<Pose>,
    limb: f32,
    body: f32,
}

impl Smooth {
    fn see(&mut self, rig: &Rig, pose: &Pose) {
        if let Some(last) = self.last {
            for i in 0..4 {
                let dir = |p: &Pose| p.limbs[i].transform_vector3(rig.limb_tip[i]).normalize();
                self.limb = self.limb.max(dir(&last).angle_between(dir(pose)));
            }
            let turn = |p: &Pose| p.body.to_scale_rotation_translation().1;
            self.body = self.body.max(turn(&last).angle_between(turn(pose)));
        }
        self.last = Some(*pose);
    }
}

/// How far forward the top of the body is from its hips, and how high.
fn spine(w: &Walker) -> Vec3 {
    (w.pose.body.transform_vector3(Vec3::Y)).normalize()
}

#[test]
fn a_bear_that_slides_sits_down_and_gets_up_with_no_jump() {
    for lost in [&[][..], &[2], &[0, 1], &[2, 3]] {
        let mut w = Walker::new(Plane::flat());
        w.limbs = without(lost);
        w.run(w.gait_speed(2.0), 1.0);
        let stands = w.pose.body.transform_point3(w.rig.hip_pivot).y;
        let mut seen = Smooth::default();
        w.view.state = MoveState::Slide;
        for _ in 0..60 {
            w.step(3.0, false);
            seen.see(&w.rig, &w.pose);
        }
        if w.limbs.legs() > 0 {
            let hips = w.pose.body.transform_point3(w.rig.hip_pivot).y;
            assert!(hips < 0.6 * stands, "hips {hips} of {stands}");
            assert!(spine(&w).z < -0.1, "it leans back");
            let leg = if w.limbs.has(2) { 2 } else { 3 };
            let foot = w.tip(leg) - Vec3::new(0.0, w.y, w.z);
            assert!(foot.z > 0.08, "the feet are ahead: {foot}");
        }
        w.view.state = MoveState::Run;
        for _ in 0..60 {
            w.step(w.gait_speed(2.0), true);
            seen.see(&w.rig, &w.pose);
        }
        assert!(seen.limb < 0.9, "{lost:?}: a limb turns by {}", seen.limb);
        assert!(seen.body < 0.4, "{lost:?}: the body turns by {}", seen.body);
    }
}

#[test]
fn a_roll_goes_around_one_time_and_ends_also_in_the_air() {
    // The whole roll, and one that ends early with a jump.
    for (steps, jump) in [(24, false), (11, true)] {
        let mut w = Walker::new(Plane::flat());
        w.run(3.0, 1.0);
        let mut seen = Smooth::default();
        let mut turned = 0.0;
        let mut last = spine(&w);
        let mut low = 1.0_f32;
        for i in 0..70 {
            if i < steps {
                w.view.state = MoveState::Roll;
                w.view.part = (i + 1) as f32 / 24.0;
                w.step(3.0, false);
            } else if jump && i < steps + 30 {
                w.view.state = MoveState::Air;
                w.y += (2.2 - 0.15 * (i - steps) as f32) * DT;
                w.step(3.0, false);
            } else {
                w.view.state = MoveState::Run;
                w.step(3.0, true);
            }
            seen.see(&w.rig, &w.pose);
            let now = spine(&w);
            turned += last.cross(now).x.atan2(last.dot(now));
            low = low.min(now.y);
            last = now;
        }
        assert!((turned - TAU).abs() < 0.5, "turned {turned}");
        assert!(low < -0.8, "the head goes under: {low}");
        assert!(last.y > 0.9, "it stands at the end");
        assert!(seen.body < 0.55, "the body turns by {}", seen.body);
        assert!(seen.limb < 0.95, "a limb turns by {}", seen.limb);
    }
}

#[test]
fn a_bear_that_waits_moves_and_a_step_ends_it_at_once() {
    let mut w = Walker::new(Plane::flat());
    let (mut left, mut right, mut high) = (0.0_f32, 0.0_f32, 0.0_f32);
    let mut seen = Smooth::default();
    for _ in 0..(60.0 / DT) as usize {
        w.step(0.0, true);
        seen.see(&w.rig, &w.pose);
        let x = w.pose.body.translation.x;
        left = left.max(x);
        right = right.min(x);
        high = high.max(w.tip(0).y).max(w.tip(1).y);
        // The feet stay on the ground, or take a small step.
        assert!(w.tip(2).y < 0.04 && w.tip(3).y < 0.04);
    }
    assert!(left > 0.006 && right < -0.006, "weight {left} {right}");
    assert!(high > 0.15, "a paw does something: {high}");
    assert!(
        seen.limb < 0.3 && seen.body < 0.15,
        "{} {}",
        seen.limb,
        seen.body
    );
    // The first step of a walk does not wait for it.
    let phase = w.anim.phase();
    w.step(1.4, true);
    w.step(1.4, true);
    assert!(w.anim.phase() != phase);
    assert!(!(w.anim.foot(0).1 && w.anim.foot(1).1), "a foot steps");
}

#[test]
fn a_fast_bear_dives_head_first_and_a_slow_one_feet_first() {
    // The speed, the way down to the water, and if there is a deck in it.
    for (speed, water, deck, dives) in [
        (3.2, 0.7, false, true),
        (0.6, 0.7, false, false),
        (3.2, 9.0, false, false),
        (3.2, 0.7, true, false),
    ] {
        let mut w = Walker::new(Plane::flat());
        for _ in 0..40 {
            w.step(speed, true);
        }
        w.view.state = MoveState::Air;
        // The ground is far below, or the bear comes back to it.
        w.ground.rise = if deck { 0.0 } else { -5.0 };
        w.view.drop = 3.0;
        let mut seen = Smooth::default();
        for i in 0..18 {
            let fall = 0.3 * i as f32;
            w.view.velocity = Vec3::new(0.0, -fall, speed);
            w.view.water = if water < 5.0 {
                (water - 0.5 * fall * i as f32 * DT).max(0.0)
            } else {
                f32::INFINITY
            };
            if !deck {
                w.y -= fall * DT;
            }
            w.step(speed, false);
            seen.see(&w.rig, &w.pose);
        }
        let up = (w.pose.body.transform_vector3(Vec3::Y)).y;
        assert_eq!(up < -0.2, dives, "{speed} {water} {deck}: {up}");
        assert!(seen.body < 0.35, "the body turns by {}", seen.body);
    }
}

#[test]
fn a_hit_from_each_side_shows_and_the_bear_runs_on() {
    let ways = [-Vec3::Z, Vec3::Z, Vec3::X, -Vec3::X, -Vec3::Y, Vec3::Y];
    for (i, way) in ways.into_iter().enumerate() {
        for lost in [&[][..], &[0], &[3], &[2, 3], &[0, 1, 2, 3]] {
            let limbs = without(lost);
            let mut hit = Walker::new(Plane::flat());
            hit.limbs = limbs;
            hit.view.wish = Vec2::Y;
            hit.run(hit.gait_speed(1.4), 1.0);
            let mut free = Walker::new(Plane::flat());
            free.limbs = limbs;
            free.view.wish = Vec2::Y;
            free.run(free.gait_speed(1.4), 1.0);
            let far = |a: &Walker, b: &Walker| {
                let heads = a.pose.head.angle_between(b.pose.head);
                let bodies = a.pose.body.translation - b.pose.body.translation;
                heads + bodies.length()
            };
            hit.view.hit_power = 0.6;
            hit.view.hit_normal = way;
            let mut most = 0.0f32;
            for step in 0..150 {
                let t = step as f32 * DT;
                hit.view.hit_age = t;
                hit.view.bonk = (1.0 - t / 0.3).max(0.0);
                let before = [0, 1].map(|arm| hit.tip(arm));
                let speed = hit.gait_speed(1.4);
                hit.step(speed, true);
                free.step(speed, true);
                for arm in 0..2 {
                    let moved = hit.tip(arm).distance(before[arm]);
                    assert!(moved < 0.13, "way {i}, arm {arm}, step {step}: {moved} m");
                }
                if step < 20 {
                    most = most.max(far(&hit, &free));
                }
            }
            assert!(most > 0.15, "way {i}, {lost:?}: {most}");
            assert!(
                far(&hit, &free) < 0.08,
                "way {i}, {lost:?}: it does not end"
            );
        }
    }
}

#[test]
fn a_bear_looks_at_the_place_of_a_lost_arm() {
    let mut w = Walker::new(Plane::flat());
    w.run(0.0, 0.5);
    // It comes back from a tumble without the arm.
    w.limbs = without(&[0]);
    w.anim.reset();
    w.run(0.0, 0.5);
    // The left side is +X.
    let nose = w.pose.head * Vec3::Z;
    assert!(nose.x > 0.35, "it looks to {nose}");
    w.run(0.0, 3.0);
    let nose = w.pose.head * Vec3::Z;
    assert!(nose.x.abs() < 0.8, "it still looks to {nose}");
}

#[test]
fn a_fall_that_stopped_before_the_ground_is_no_hard_landing() {
    let mut w = Walker::new(Plane::flat());
    w.y = 3.0;
    // The bear falls fast, and then a rope lets it down slowly.
    while w.y > 1.0 {
        w.y -= 9.0 * DT;
        w.step(0.0, false);
    }
    while w.y > 0.0 {
        w.y = (w.y - 1.0 * DT).max(0.0);
        w.step(0.0, false);
    }
    let hips = |w: &Walker| w.pose.body.transform_point3(w.rig.hip_pivot).y;
    let mut lowest = 1.0_f32;
    for _ in 0..40 {
        w.step(0.0, true);
        lowest = lowest.min(hips(&w));
    }
    assert!(
        lowest > 0.6 * w.rig.hip_height(),
        "the hips are at {lowest}"
    );
}

#[test]
fn a_gallop_up_a_slope_holds_it_and_never_jumps() {
    for lost in [&[][..], &[0], &[3], &[1, 2], &[2, 3]] {
        for speed in [1.0, 1.8, 2.6] {
            let limbs = without(lost);
            let mut c = Climber::new(limbs);
            for _ in 0..30 {
                c.step(0.5);
            }
            c.view.scramble = true;
            let mut held = 0;
            for step in 0..240 {
                let from = c.model().translation;
                let before = [0, 1, 2, 3].map(|limb| c.tip(limb));
                c.step((0.5 + 0.1 * step as f32).min(speed));
                let way = Vec3::from(c.model().translation - from);
                for limb in (0..4).filter(|&limb| limbs.has(limb)) {
                    let moved = c.tip(limb) - before[limb];
                    held += usize::from(moved.length() < 0.004);
                    let far = (moved - way).length();
                    assert!(
                        far < 0.07 + 0.026 * speed,
                        "{lost:?}, {speed} m/s, step {step}, limb {limb}: {far} m"
                    );
                }
            }
            // A limb that has hold does not slide.
            let part = held as f32 / (240 * limbs.count()) as f32;
            assert!(part > 0.1, "{lost:?}, {speed} m/s: {part}");
        }
    }
}

#[test]
fn a_slam_is_flat_on_the_wall() {
    let mut w = Walker::new(Plane::flat());
    let deep = |w: &Walker| w.pose.body.transform_vector3(Vec3::Z).length();
    let before = deep(&w);
    w.view.hit_normal = -Vec3::Z;
    w.view.hit_power = 1.5;
    w.view.flat = true;
    for step in 0..6 {
        w.view.hit_age = step as f32 * DT;
        w.step(0.0, true);
    }
    assert!(deep(&w) < 0.8 * before, "{} of {before}", deep(&w));
    // The paws are far apart on the wall.
    let wide = w.tip(0).x - w.tip(1).x;
    assert!(wide > 0.3, "{wide} m");
}

#[test]
fn a_bear_that_cannot_go_on_looks_up_and_shakes_its_head() {
    let mut c = Climber::new(LimbSet::ALL);
    for _ in 0..60 {
        c.step(0.0);
    }
    c.view.blocked = true;
    let (mut up, mut left, mut right) = (0.0_f32, 0.0_f32, 0.0_f32);
    let mut last = c.pose.head;
    for step in 0..100 {
        c.step(0.0);
        let nose = c.pose.head * Vec3::Z;
        up = up.max(nose.y);
        if step > 30 {
            (left, right) = (left.max(nose.x), right.min(nose.x));
        }
        let turn = last.angle_between(c.pose.head);
        assert!(turn < 0.3, "step {step}: {turn}");
        last = c.pose.head;
    }
    assert!(up > 0.35, "up {up}");
    assert!(left > 0.25 && right < -0.25, "left {left}, right {right}");
    // The climb goes on, and the head is free soon.
    c.view.blocked = false;
    for _ in 0..30 {
        c.step(0.7);
    }
    assert!((c.pose.head * Vec3::Z).x.abs() < 0.5);
}

#[test]
fn a_paw_feels_for_a_hold_and_slips_back() {
    let mut c = Climber::new(LimbSet::ALL);
    for _ in 0..60 {
        c.step(0.0);
    }
    let rest = c.tip(1).y;
    c.view.blocked = true;
    let (mut top, mut low) = (rest, rest);
    for step in 0..70 {
        c.step(0.0);
        let paw = c.tip(1).y;
        top = top.max(paw);
        if step > 50 {
            low = low.min(paw);
        }
    }
    assert!(top > rest + 0.05, "up from {rest} to {top}");
    assert!(low < top - 0.09, "from {top} down to {low}");
}

#[test]
fn a_roll_goes_on_into_the_water_with_no_flip() {
    // Into the water at each part of a roll, with all limbs and as a ball.
    for limbs in [LimbSet::ALL, without(&[0, 1, 2, 3])] {
        let ball = limbs.count() == 0;
        for at in 1..18 {
            let mut w = Walker::new(Plane::flat());
            w.limbs = limbs;
            w.run(0.5, 0.5);
            w.view.wish = Vec2::Y;
            let mut seen = Smooth::default();
            let steps = if ball { 20 + 2 * at } else { at + 4 };
            for step in 1..=steps {
                w.view.state = if ball {
                    MoveState::Ball
                } else {
                    MoveState::Roll
                };
                w.view.part = step as f32 / 24.0;
                w.step(2.0, true);
            }
            w.view.state = MoveState::Swim;
            for _ in 0..90 {
                w.swim(0.8);
                seen.see(&w.rig, &w.pose);
            }
            assert!(seen.body < 0.6, "ball {ball}, at {at}: {}", seen.body);
            let up = (w.pose.body.matrix3 * Vec3::Y).normalize();
            assert!(up.y > 0.3 && up.z > 0.0, "ball {ball}, at {at}: up is {up}");
        }
    }
}

#[test]
fn a_bear_with_no_limbs_rolls_and_comes_upright() {
    for speed in [0.8, 1.6, 2.6] {
        let mut w = Walker::new(Plane::flat());
        w.limbs = without(&[0, 1, 2, 3]);
        w.view.limb_near = Some(Vec3::new(1.0, 0.0, 9.0));
        w.run(0.1, 1.0);
        let mut turned = 0.0;
        let mut seen = Smooth::default();
        // The two ends of the egg, from the joint of the body.
        let ends = [Vec3::new(0.0, -0.05, 0.0), Vec3::new(0.0, 0.17, 0.0)];
        for step in 0..300 {
            w.view.state = if step < 180 {
                MoveState::Ball
            } else {
                MoveState::Stand
            };
            let now = if step < 180 { speed } else { 0.0 };
            w.view.wish = Vec2::new(0.0, f32::from(step < 180));
            let last = w.pose.body.matrix3 * Vec3::Y;
            w.step(now, true);
            seen.see(&w.rig, &w.pose);
            let up = w.pose.body.matrix3 * Vec3::Y;
            if step < 180 {
                turned += last.angle_between(up);
            }
            for end in ends {
                let at = w.pose.body.transform_point3(end);
                assert!(at.y > 0.0, "{speed} m/s, step {step}: {end} is at {at}");
            }
        }
        // It rolls as far as the ground goes by, and then it sits.
        let round = turned / (3.0 * speed / 0.105);
        assert!((0.75..1.35).contains(&round), "{speed} m/s: {round}");
        assert!(seen.body < 0.75, "{speed} m/s: {} in one step", seen.body);
        let up = (w.pose.body.matrix3 * Vec3::Y).normalize();
        assert!(up.y > 0.85, "{speed} m/s: up is {up}");
        // It sees the limb, on its left side.
        w.run(0.0, 1.0);
        let nose = w.pose.body.matrix3 * (w.pose.head * Vec3::Z);
        assert!(nose.x > 0.03, "{speed} m/s: it looks to {nose}");
        // Then it goes on as a worm.
        w.run(0.1, 2.0);
        let up = (w.pose.body.matrix3 * Vec3::Y).normalize();
        assert!(up.z > 0.7, "{speed} m/s: up is {up}");
    }
}

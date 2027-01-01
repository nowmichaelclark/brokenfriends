//! The hands and the feet on a wall, a leap up the wall, and the way over
//! an edge.

use super::*;

/// What a hand or a foot on a wall does now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum HoldState {
    /// No ray found a place to hold. The limb reaches to the wall, and tries
    /// again after a short time.
    Free { retry: f32 },
    /// The limb holds one place in the world.
    Held,
    /// The limb moves to a new place `to` in the world. `from` is the start,
    /// relative to the home of the limb. `u` goes from 0 to 1. Below 0,
    /// the limb waits.
    Reach { from: Vec3, to: Vec3, u: f32 },
}

/// A hand or a foot on a wall.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hold {
    /// The place of the paw or the sole in the world.
    pub pos: Vec3,
    pub state: HoldState,
    /// The speed that the limb brought to the wall, against the bear.
    pub speed: Vec3,
}

/// What the holds give to the pose.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct OnWall {
    /// The end of each limb in model space. `None` leaves it to its springs.
    pub targets: [Option<Vec3>; 4],
    /// The place of the body, relative to the middle of the bear.
    pub hang: Vec3,
    /// The roll and the turn of the body, toward the hand that holds.
    pub roll: f32,
    pub twist: f32,
    /// How far the body moves to the side, and how much it leans off the wall.
    pub shift: f32,
    pub back: f32,
    /// The hand that reaches now, for the eyes.
    pub look: Option<Vec3>,
    /// In a gallop up a slope: how far the chest rocks to the slope, and how
    /// much shorter the body is.
    pub rock: f32,
    pub squash: f32,
}

/// After a fan of rays finds no hold, a limb tries again after this time.
const HOLD_RETRY_S: f32 = 0.15;

/// The legs of a bear let go when it hangs this much from its arms, and this
/// is how quickly they swing.
const HANG_LEGS: f32 = 0.35;
const LEGS_PULL: f32 = 10.0;

/// A bear that goes up a wall faster than this leaps: all limbs let go.
const LEAP_SPEED: f32 = 1.15;

/// A gallop starts above this speed along the slope, and ends below the
/// second one.
const GALLOP_SPEEDS: (f32, f32) = (0.9, 0.75);

/// When each limb takes hold in a gallop, as a part of the stride: the two
/// paws one just after the other, and then the two feet.
const GALLOP_BEAT: [f32; 4] = [0.0, 0.14, 0.52, 0.64];

/// A limb holds the slope for this part of the stride in a gallop.
const GALLOP_DUTY: f32 = 0.40;
/// The most speed of a paw in a gallop as it reaches, in m/s to the body.
const GALLOP_REACH: f32 = 2.0;

/// A paw comes off the rock by this much on its way to the next hold, in metres.
/// More looks as if the bear reaches from behind itself.
const PAW_LIFT_M: f32 = 0.012;
/// A paw stays this part of the arm length away from its shoulder.
const PAST_SHOULDER: f32 = 0.55;

/// The bear steps onto an edge up to this height, in metres. A higher one
/// needs the hands.
const VAULT_RISE_M: f32 = 0.24;

impl Rig {
    /// Gives the place on the wall of a limb (an index of [`LIMBS`]), in
    /// model space: the hands above the shoulders, the feet below the hips.
    pub(super) fn wall_home(&self, p: &AnimParams, limb: usize) -> Vec3 {
        let joint = self.body_joint + self.limb_joint[limb];
        let length = self.limb_tip[limb].length();
        let offset = if limb < 2 {
            Vec3::new(SIDE[limb] * 0.025, length * p.hand_reach, 0.0)
        } else {
            Vec3::new(SIDE[limb] * 0.022, -length * 0.72, 0.0)
        };
        Vec3::new(joint.x + offset.x, joint.y + offset.y, WALL_Z)
    }
}

/// A way from `from` to `to`, both relative to a joint. A long turn goes by the
/// side `past` of the joint, with the length of the limb. A short one is straight.
fn around(from: Vec3, to: Vec3, u: f32, past: Vec3) -> Vec3 {
    let straight = from.lerp(to, u);
    let (a, b) = (from.normalize_or(past), to.normalize_or(past));
    let turned = smooth((0.6 - a.dot(b)) / 0.8);
    if turned == 0.0 {
        return straight;
    }
    let bow = past * (2.0 * u * (1.0 - u) * (1.0 - a.dot(b)));
    let way = (a.lerp(b, u) + bow).normalize_or(past);
    let length = from.length() + (to.length() - from.length()) * u;
    straight.lerp(way * length, turned)
}

/// The way of a paw to its next hold (Mikey, 2027-01-01): straight there, in front
/// of the shoulder. Only a paw that comes from beside or behind the body (the
/// first grab) goes around the shoulder, and not through it.
fn arm_way(from: Vec3, to: Vec3, u: f32, joint: Vec3, turn: Quat, side: f32) -> Vec3 {
    let in_front = (from - joint).dot(turn * Vec3::Z);
    let bent = 1.0 - smooth((in_front - 0.02) / 0.04);
    let straight = from.lerp(to, u);
    if bent == 0.0 {
        return straight;
    }
    let past = turn * Vec3::new(side * 0.6, 0.0, 0.8);
    straight.lerp(around(from - joint, to - joint, u, past) + joint, bent)
}

impl BearAnim {
    /// Moves the hands and the feet on a wall. Each limb holds a place in
    /// the world. When the body moves too far from it, the limb steps to a
    /// new place that a fan of rays finds. The two hands step in turn, and
    /// so do the two feet.
    pub(super) fn climb_holds(
        &mut self,
        rig: &Rig,
        p: &AnimParams,
        now: &Now,
        ground: &mut dyn Ground,
    ) -> OnWall {
        let (origin, turn, to_model, dt) = (now.origin, now.turn, now.to_model, now.dt);
        // Long reaches: fewer steps, and the body moves with each one.
        let p = &AnimParams {
            hand_reach: p.hand_reach * self.flow.wall_reach,
            hold_step: p.hold_step * self.flow.wall_step,
            ..*p
        };
        let start = !self.was_climbing;
        self.was_climbing = true;
        self.grab_time = if start { 0.0 } else { self.grab_time + dt };
        let along = Vec2::new(now.velocity_m.x, now.velocity_m.y);
        let dir = along.normalize_or_zero();
        let out = turn * -Vec3::Z;
        // A hop goes up or to the side. A slide down the wall is not a leap.
        let leaps = !start && along.length() > LEAP_SPEED && along.y > -0.4 * along.length();
        if start {
            self.runs_up = now.view.came_with.length() > 1.6;
        } else if along.length() < 0.8 {
            self.runs_up = false;
        }
        // A gallop: the wheel turns with the way along the slope.
        let speed = along.length();
        let least = if self.gallops {
            GALLOP_SPEEDS.1
        } else {
            GALLOP_SPEEDS.0
        };
        let galloped = self.gallops;
        self.gallops = now.view.scramble && speed > least && !start;
        let stride = 0.17 + 0.105 * speed;
        let turns = if self.gallops {
            speed * dt / stride
        } else {
            0.0
        };
        self.gallop = (self.gallop + turns).fract();
        let leaps = leaps && !self.gallops;
        let mut on = OnWall::default();
        for i in 0..4 {
            if !now.limbs.has(i) {
                continue;
            }
            let home = rig.wall_home(p, i);
            let home_world = origin + turn * home;
            if self.gallops {
                if !galloped {
                    // From a climb: each limb goes on from where it is.
                    let from = self.holds[i].pos - home_world;
                    if let HoldState::Reach { to, .. } = self.holds[i].state {
                        self.holds[i].state = HoldState::Reach { from, to, u: 0.0 };
                    }
                }
                let beat = (self.gallop - GALLOP_BEAT[i] + 1.0).fract();
                let target = {
                    let joint = rig.body_joint + rig.limb_joint[i];
                    self.gallop_limb(i, beat, stride, turns, (home, joint), p, now, ground)
                };
                if i < 2 && beat > GALLOP_DUTY {
                    on.look = Some(target);
                }
                on.targets[i] = Some(target);
                continue;
            }
            let step_time = if i < 2 {
                p.hand_step_time
            } else {
                p.foot_step_time
            }
            .max(0.02)
                * if self.grab_time < 0.2 || self.runs_up && i >= 2 {
                    0.75
                } else {
                    1.0
                };
            // The two hands step in turn, and so do the two feet.
            let partner = i ^ 1;
            let partner_moves = now.limbs.has(partner)
                && matches!(self.holds[partner].state, HoldState::Reach { .. });
            let mut hold = self.holds[i];
            if start {
                // The limb goes to its first hold from where it is.
                hold.pos = origin + turn * self.limbs[i].tip;
                hold.speed = turn * self.limbs[i].tip_speed;
            }
            hold.state = match hold.state {
                _ if start => match self.find_hold(ground, p, now, home, i) {
                    // The hands hit the wall first, one just after the other.
                    Some(to) => HoldState::Reach {
                        from: hold.pos - home_world,
                        to,
                        u: [0.0, -0.25, -0.1, -0.4][i],
                    },
                    None => HoldState::Free {
                        retry: HOLD_RETRY_S,
                    },
                },
                // A bear that runs up a wall takes steps on it.
                _ if leaps && (i < 2 || !self.runs_up) => HoldState::Free { retry: 0.0 },
                // Under a roof, the legs hang down.
                _ if i >= 2 && now.view.hang > HANG_LEGS => HoldState::Free { retry: 0.0 },
                HoldState::Free { retry } if retry > dt => HoldState::Free { retry: retry - dt },
                HoldState::Free { .. } => match self.find_hold(ground, p, now, home, i) {
                    Some(at) => HoldState::Reach {
                        from: hold.pos - home_world,
                        to: at,
                        u: if i % 2 == 0 { 0.0 } else { -0.3 },
                    },
                    None => HoldState::Free {
                        // Not all limbs in the same step.
                        retry: HOLD_RETRY_S * (1.0 + 0.12 * i as f32),
                    },
                },
                HoldState::Held => {
                    let at = to_model * (hold.pos - origin);
                    let offset = Vec2::new(at.x - home.x, at.y - home.y);
                    // A limb that is much too far away does not wait.
                    // On the way down, a paw lets go before its arm is straight up.
                    let hold_step = if i < 2 && along.y < 0.0 && offset.y > 0.0 {
                        0.6 * p.hold_step
                    } else {
                        p.hold_step
                    };
                    let far = offset.length() > 2.6 * hold_step;
                    // A foot steps with the hand of the other side.
                    let pair = 3 - i.min(3);
                    let with_hand = i < 2
                        || !now.limbs.has(pair)
                        || matches!(self.holds[pair].state, HoldState::Reach { .. })
                        || offset.length() > 1.5 * p.hold_step;
                    let steps = with_hand && !partner_moves || far;
                    if offset.length() > hold_step && steps {
                        // Reach ahead in the climb direction, so the hold is
                        // near the home when the step ends.
                        let lead = along * step_time + dir * (0.3 * p.hold_step);
                        let want = home + lead.extend(0.0);
                        match self.find_hold(ground, p, now, want, i) {
                            Some(to) => HoldState::Reach {
                                from: hold.pos - home_world,
                                to,
                                u: 0.0,
                            },
                            None => HoldState::Free {
                                retry: HOLD_RETRY_S,
                            },
                        }
                    } else {
                        HoldState::Held
                    }
                }
                HoldState::Reach { from, to, u } => {
                    // A long way takes longer, so the arm does not whip.
                    let way = (to - home_world - from).length();
                    let longer = (1.0 + 8.0 * (way - 0.2)).clamp(1.0, 2.2);
                    let u = u + dt / (step_time * longer);
                    if u >= 1.0 {
                        hold.pos = to;
                        if i < 2 {
                            // The body gives a little when a hand takes the
                            // weight.
                            self.hang.kick(Vec3::new(0.0, -0.08, 0.02));
                            // Then this arm and the legs pull it on.
                            let on = along.clamp_length_max(0.8) * self.flow.wall_pull;
                            self.hang.kick(on.extend(0.0));
                        }
                        HoldState::Held
                    } else {
                        HoldState::Reach { from, to, u }
                    }
                }
            };
            match hold.state {
                HoldState::Free { .. } if i >= 2 && now.view.hang > HANG_LEGS => {
                    // They swing after the body.
                    let joint = origin + turn * (rig.body_joint + rig.limb_joint[i]);
                    let want = joint - Vec3::Y * (0.93 * rig.limb_tip[i].length());
                    let off = want - (hold.pos + now.step * 0.6);
                    hold.speed += (off * LEGS_PULL * LEGS_PULL - hold.speed * LEGS_PULL) * dt;
                    hold.speed = hold.speed.clamp_length_max(4.0);
                    hold.pos += now.step * 0.6 + hold.speed * dt;
                }
                HoldState::Free { .. } => {
                    // In a leap, the hands fly ahead and the feet trail.
                    let fly = if !leaps {
                        Vec3::new(0.0, 0.0, -0.02)
                    } else if i < 2 {
                        // The hand on the side of the leap goes first.
                        let first = if dir.x * SIDE[i] > 0.3 { 0.02 } else { 0.0 };
                        (dir * (0.045 + first)).extend(-0.025)
                    } else {
                        let trail = if i == 2 { -0.045 } else { -0.02 };
                        (dir * trail).extend(-0.05)
                    };
                    let want = home_world + turn * fly;
                    // A soft pull with the speed that the limb has.
                    let pull = if leaps { 26.0 } else { 18.0 };
                    let off = want - (hold.pos + now.step);
                    hold.speed += (off * pull * pull - hold.speed * (1.8 * pull)) * dt;
                    hold.speed = hold.speed.clamp_length_max(6.0);
                    hold.pos += now.step + hold.speed * dt;
                }
                HoldState::Reach { from, to, u } => {
                    let lift = if i < 2 { PAW_LIFT_M } else { p.hold_lift };
                    let from = if u < 0.0 {
                        // The limb swings on while it waits.
                        let on = from + hold.speed * dt;
                        hold.state = HoldState::Reach { from: on, to, u };
                        on
                    } else {
                        from
                    };
                    let t = u.max(0.0);
                    let swing = hold.speed * (step_time * t * (1.0 - t) * (1.0 - t));
                    let mut way = (home_world + from).lerp(to, smooth(u));
                    if i < 2 {
                        let joint = origin + turn * (rig.body_joint + rig.limb_joint[i]);
                        way = arm_way(home_world + from, to, smooth(u), joint, turn, SIDE[i]);
                    }
                    hold.pos = way + swing + out * lift * (PI * t).sin().powi(2);
                    hold.speed *= if u < 0.0 { (-9.0 * dt).exp() } else { 1.0 };
                    if i < 2 {
                        on.look = Some(to_model * (to - origin));
                    }
                }
                HoldState::Held => hold.speed = Vec3::ZERO,
            }
            if i < 2 && hold.state != HoldState::Held {
                // Never through the shoulder: a paw near it goes past it.
                let joint = origin + turn * (rig.body_joint + rig.limb_joint[i]);
                let off = hold.pos - joint;
                let near = 1.0 - off.length() / (PAST_SHOULDER * rig.limb_tip[i].length());
                if near > 0.0 {
                    let past = turn * Vec3::new(SIDE[i] * 0.6, 0.0, 0.8);
                    let out = (off + past * 0.05).normalize_or(past);
                    let push = PAST_SHOULDER * rig.limb_tip[i].length() - off.length();
                    hold.pos += out * push * smooth(near / 0.3);
                }
            }
            self.holds[i] = hold;
            on.targets[i] = Some(to_model * (hold.pos - origin));
        }
        // No way on: one paw feels for a hold and slips back. The other one
        // holds the bear.
        if let Some((arm, at)) = self.feeling_paw().filter(|_| now.limbs.arms() == 2) {
            if let Some(target) = &mut on.targets[arm] {
                *target += Vec3::new(SIDE[arm] * 0.25 * at.x, at.x, -at.y);
                on.back = on.back.max(8.0 * at.x.max(0.0));
            }
        }

        if self.gallops {
            // The back bends when the feet come up below the belly, and it is
            // long when they push. The chest goes down to the slope with the
            // paws, and up when they fly ahead.
            let wave = |at: f32| (TAU * (self.gallop - at)).cos();
            let hard = smooth((speed - 0.6) / 1.2);
            on.rock = 0.20 * hard * wave(0.12);
            on.twist = 0.20 * hard * wave(0.57);
            on.squash = 0.13 * hard * wave(0.40);
            let up = 0.014 * hard * wave(0.72);
            on.hang = Vec3::new(0.0, up, self.flow.hug + 0.004 + 0.012 * hard * wave(0.30));
            on.roll = 0.15 * hard * wave(0.05) * dir.y + 0.12 * -dir.x;
            return on;
        }

        // The body hangs from the hands: it follows them a little, it hangs
        // lower while a hand steps, and the shoulders follow the line of the
        // hands. It turns to the wall with the hand that reaches.
        let mut sum = Vec2::ZERO;
        let mut held = 0.0;
        let mut moving = 0.0;
        let mut height = [None; 2];
        for arm in 0..2 {
            let Some(target) = on.targets[arm] else {
                continue;
            };
            let home = rig.wall_home(p, arm);
            height[arm] = Some((target.y - home.y).clamp(-0.08, 0.08));
            match self.holds[arm].state {
                HoldState::Reach { u, .. } => {
                    moving += (PI * u.max(0.0)).sin();
                    let k = (PI * u.max(0.0)).sin();
                    // Hand over hand, the whole body swings under that arm.
                    let swings = 1.0 + now.view.hang;
                    on.twist -= SIDE[arm] * 0.26 * k * swings;
                    // The weight goes under the hand that holds, and the
                    // chest comes off the wall to make room for the arm.
                    on.shift -= SIDE[arm] * self.flow.wall_sway * k * swings;
                    on.back = on.back.max(k);
                }
                _ => {
                    sum += Vec2::new(target.x - home.x, target.y - home.y);
                    held += 1.0;
                }
            }
        }
        let follow = if held > 0.0 {
            sum / held * p.hang_follow
        } else {
            Vec2::ZERO
        };
        let missing = 2.0 - now.limbs.arms() as f32;
        let sag = p.hang_sag * (1.0 + moving + missing);
        // The belly lies near the wall, so the short arms reach it.
        on.hang = Vec3::new(
            follow.x + on.shift,
            follow.y - sag - self.flow.wall_sag * moving,
            self.flow.hug - 0.008 * on.back,
        );
        on.roll = match height {
            [Some(left), Some(right)] => p.hang_roll * (left - right),
            // With one hand, the body hangs to the side of the hand.
            [Some(_), None] => 0.1,
            [None, Some(_)] => -0.1,
            [None, None] => 0.0,
        }
        .clamp(-0.35, 0.35);
        on
    }

    /// Moves one limb in a gallop up a slope. `beat` is the time since it
    /// took hold, as a part of the stride. Gives its end in model space.
    #[allow(clippy::too_many_arguments)]
    fn gallop_limb(
        &mut self,
        i: usize,
        beat: f32,
        stride: f32,
        turns: f32,
        (home, joint): (Vec3, Vec3),
        p: &AnimParams,
        now: &Now,
        ground: &mut dyn Ground,
    ) -> Vec3 {
        let (origin, turn) = (now.origin, now.turn);
        let along = Vec2::new(now.velocity_m.x, now.velocity_m.y);
        let home_world = origin + turn * home;
        let joint = origin + turn * joint;
        let mut hold = self.holds[i];
        let flies = beat > GALLOP_DUTY;
        // A turn or a late step leaves a hold behind: the paw drags, so that
        // the limb never gets too long.
        let near = |at: Vec3| {
            let off = (now.to_model * (at - home_world)).truncate();
            let too_far = off - off.clamp_length_max(0.42 * stride);
            at - turn * too_far.extend(0.0)
        };
        // The next hold is ahead of the home by half of the way that the body
        // makes over it.
        let ahead = along.normalize_or_zero() * (0.5 * GALLOP_DUTY * stride);
        // A long reach, from the pose of a climb, takes more steps.
        let most = |from: Vec3| {
            let far = (now.to_model * from - ahead.extend(0.0)).length();
            GALLOP_REACH * now.dt / far.max(0.1)
        };
        // How much of the stride is left until it takes hold again.
        let left = (1.0 - beat).max(0.0);
        hold.state = match hold.state {
            HoldState::Reach { from, to, u } if !flies => {
                // A limb that is late takes its hold soon.
                let to = near(to);
                let u = u + (turns / 0.17).min(most(from));
                if u >= 1.0 {
                    hold.pos = to;
                    HoldState::Held
                } else {
                    HoldState::Reach { from, to, u }
                }
            }
            HoldState::Free { .. } if !flies => HoldState::Free { retry: 0.0 },
            HoldState::Held if !flies => HoldState::Held,
            HoldState::Reach { from, to, u }
                if (now.to_model * (to - home_world)).truncate().dot(along) > 0.0 =>
            {
                let part = (1.0 - u) * (turns / (left + turns).max(1e-3));
                let u = u + part.min(most(from));
                HoldState::Reach { from, to, u }
            }
            _ => {
                let seconds = left * stride / along.length().max(0.1);
                let want = home + (ahead + along * seconds).extend(0.0);
                let to = self.find_hold(ground, p, now, want, i);
                HoldState::Reach {
                    from: hold.pos - home_world,
                    to: to.unwrap_or(origin + turn * want),
                    u: 0.0,
                }
            }
        };
        match hold.state {
            HoldState::Reach { from, to, u } => {
                let out = turn * -Vec3::Z;
                let lift = if i < 2 { 1.6 * PAW_LIFT_M } else { 0.042 };
                // A limb that is in the air already goes no further out.
                let is_out = (home_world + from - to).dot(out).max(0.0);
                let lift = (lift - is_out).max(0.0);
                let mut way = (home_world + from).lerp(to, smooth(u));
                if i < 2 {
                    way = arm_way(home_world + from, to, smooth(u), joint, turn, SIDE[i]);
                }
                hold.pos = way + out * lift * (PI * u).sin();
            }
            HoldState::Free { .. } => {
                hold.pos += (home_world - hold.pos) * blend(20.0, now.dt) + now.step;
            }
            HoldState::Held => {
                hold.pos = near(hold.pos);
            }
        }
        // A bear that jumps onto the slope: each limb swings on for a moment.
        let t = self.grab_time;
        if t > 0.35 {
            hold.speed = Vec3::ZERO;
        }
        let swing = hold.speed * (t * (-t / 0.05).exp());
        self.holds[i] = hold;
        now.to_model * (hold.pos + swing - origin)
    }

    /// Looks for a place to hold near `want` (model space) with a fan of
    /// rays into the wall: 4 rays for a hand, 2 for a foot. Each hit gets a
    /// score from its distance to `want`, how much it faces the bear, and
    /// its grip. A hand that finds nothing looks for the edge above the wall
    /// with one ray down. Gives the best place in the world.
    fn find_hold(
        &mut self,
        ground: &mut dyn Ground,
        p: &AnimParams,
        now: &Now,
        want: Vec3,
        limb: usize,
    ) -> Option<Vec3> {
        let (origin, turn, to_model) = (now.origin, now.turn, now.to_model);
        let s = p.fan_spread.max(0.005);
        let hand = [
            Vec2::ZERO,
            Vec2::new(s, 0.0),
            Vec2::new(-s, 0.0),
            Vec2::new(0.0, s),
        ];
        let foot = [Vec2::ZERO, Vec2::new(0.0, -s)];
        let fan: &[Vec2] = if limb < 2 { &hand } else { &foot };
        let out = turn * -Vec3::Z;
        let mut best: Option<(f32, Vec3)> = None;
        for offset in fan {
            let at = Vec2::new(want.x + offset.x, want.y + offset.y);
            let from = origin + turn * Vec3::new(at.x, at.y, -0.02);
            let to = origin + turn * Vec3::new(at.x, at.y, WALL_Z + 0.23);
            self.hold_casts += 1;
            let Some(hit) = ground.cast(from, to) else {
                continue;
            };
            let facing = hit.normal.dot(out);
            if facing < 0.2 {
                continue;
            }
            let point = to_model * (hit.point - origin);
            let distance = Vec2::new(point.x - want.x, point.y - want.y).length()
                + (point.z - WALL_Z).abs() * 0.5;
            let score = facing + ground.grip(&hit) - 0.5 * distance / s;
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, hit.point + hit.normal * 0.012));
            }
        }
        if best.is_none() && limb < 2 {
            let over = Vec3::new(want.x, want.y + 0.10, WALL_Z + 0.05);
            let from = origin + turn * over;
            self.hold_casts += 1;
            let hit = ground.cast(from, from - turn * Vec3::Y * 0.36)?;
            if hit.normal.y > 0.5 {
                return Some(hit.point + hit.normal * 0.012);
            }
        }
        best.map(|b| b.1)
    }

    /// How far the way over an edge is, from 0 to 1.
    pub(super) fn edge_part(&self, now: &Now) -> f32 {
        if now.view.state == MoveState::Mantle {
            now.view.part
        } else {
            (self.edge_time / 0.35).min(1.0)
        }
    }

    /// A step that a bear takes in its stride: one foot goes onto the step,
    /// the other one goes past it, and the arms swing free.
    pub(super) fn vaults(now: &Now) -> bool {
        let v = &now.view;
        let feet = now.limbs.has(2) && now.limbs.has(3);
        // The last bit of a climb is low too, but the bear hangs on its paws there.
        let climbed = v.before == MoveState::Climb;
        let low = v.rise > 0.0 && v.rise < VAULT_RISE_M;
        v.state == MoveState::Mantle && low && feet && !climbed
    }

    /// The bear pulls itself over an edge: the hands stay on it and push
    /// down, one leg comes up first and the other one follows.
    pub(super) fn over_edge(
        &mut self,
        rig: &Rig,
        now: &Now,
        ground: &mut dyn Ground,
    ) -> [Option<Vec3>; 4] {
        let mut targets = [None; 4];
        let vault = Self::vaults(now);
        if self.edge_time == 0.0 {
            self.edge_off = [false; 2];
            self.edge_first = usize::from(self.limbs[1].tip.y > self.limbs[0].tip.y);
            if vault {
                // The foot that is ahead takes the step.
                let ahead = |leg: usize| self.limbs[2 + leg].tip.z;
                self.edge_first = usize::from(ahead(1) > ahead(0));
            }
            // The place to stand: the ground in front of the chest.
            for leg in 0..2 {
                let past = vault && leg != self.edge_first;
                let far = if past { 0.07 } else { 0.0 };
                let ahead = Vec3::new(SIDE[leg] * 0.045, 0.40, BODY_RADIUS + 0.06 + far);
                let from = now.origin + now.turn * ahead;
                let hit = ground.cast(from, from - Vec3::Y * 0.6);
                self.edge_step[leg] = hit.map(|h| h.point);
                self.edge_from[leg] = now.origin + now.turn * self.limbs[2 + leg].tip;
            }
            // Both hands go onto the edge, if they are not there yet.
            for arm in 0..2 {
                let ahead = Vec3::new(SIDE[arm] * 0.065, 0.42, BODY_RADIUS + 0.045);
                let from = now.origin + now.turn * ahead;
                let hit = ground.cast(from, from - Vec3::Y * 0.5);
                self.holds[arm].pos = now.origin + now.turn * self.limbs[arm].tip;
                let hit = hit.map(|h| h.point + Vec3::Y * 0.012);
                // A bear that leaped up is over the edge already.
                let joint = rig.body_joint + rig.limb_joint[arm];
                let low = hit.is_some_and(|at| {
                    let to = now.to_model * (at - now.origin) - joint;
                    to.length() > 1.35 * rig.limb_tip[arm].length()
                });
                self.edge_off[arm] = low || vault;
                let off = |at: &Vec3| (at.y - self.holds[arm].pos.y).abs() > 0.02;
                self.edge_hand[arm] = hit.filter(off).filter(|_| !low && !vault);
            }
        }
        self.edge_time += now.dt;
        let part = self.edge_part(now);
        for i in 0..4 {
            if !now.limbs.has(i) {
                continue;
            }
            let joint = rig.body_joint + rig.limb_joint[i];
            let length = rig.limb_tip[i].length();
            if i < 2 {
                if let Some(to) = self.edge_hand[i] {
                    let pos = &mut self.holds[i].pos;
                    let way = (to - *pos) * blend(24.0, now.dt);
                    *pos += way.clamp_length_max(3.5 * now.dt);
                }
                let at = now.to_model * (self.holds[i].pos - now.origin);
                let far = (at - joint).length() / length;
                let near = (0.5..1.45).contains(&far);
                if near && part < 0.82 && at.z > -0.05 && !self.edge_off[i] {
                    targets[i] = Some(at);
                } else {
                    self.edge_off[i] = true;
                }
                continue;
            }
            let leg = i - 2;
            let Some(to) = self.edge_step[leg] else {
                continue;
            };
            // The leg on the side of the higher hand comes up first.
            let first = self.edge_first == leg;
            let u = match (vault, first) {
                (false, true) => part / 0.55,
                (false, false) => (part - 0.45) / 0.55,
                (true, true) => part / 0.5,
                (true, false) => (part - 0.3) / 0.7,
            };
            if u <= 0.0 {
                let at = now.to_model * (self.edge_from[leg] - now.origin);
                if (at - joint).length() < 1.25 * length {
                    targets[i] = Some(at);
                } else {
                    // It hangs free until its turn comes.
                    self.edge_from[leg] = now.origin + now.turn * self.limbs[i].tip;
                }
                continue;
            }
            let u = u.min(1.0);
            // The start of the step goes on with the body. Up and around the
            // edge, then onto it.
            self.edge_from[leg] += now.step * (1.0 - u);
            let from = self.edge_from[leg];
            let back = now.turn * -Vec3::Z * 0.05 + Vec3::Y * 0.05;
            let at = from.lerp(to, smooth(u)) + back * (PI * u).sin();
            targets[i] = Some(now.to_model * (at - now.origin));
        }
        targets
    }
}

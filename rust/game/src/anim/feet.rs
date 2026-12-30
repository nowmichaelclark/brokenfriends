//! The feet (and the paws of a bear that crawls) on the ground: planted
//! places, steps, take-offs and landings.

use super::*;

/// What a foot does now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FootState {
    /// The foot stands at one place in the world.
    Planted,
    /// The foot moves to its next place. `from` is the start of the step,
    /// relative to the place below the hip. It moves with the bear, so the
    /// leg does not stay far behind a fast bear. `off` is the speed of the
    /// foot at the start, against the bear. `u` goes from 0 to 1.
    Swing { from: Vec3, off: Vec3, u: f32 },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Foot {
    /// The place of the sole in the world.
    pub pos: Vec3,
    pub state: FootState,
    /// The grip of the ground below the foot (0 to 1).
    pub grip: f32,
    /// The softness of the ground below the foot (0 to 1).
    pub soft: f32,
    /// The normal of the ground where the foot stands or goes.
    pub normal: Vec3,
    /// The way that the foot points while it stands.
    pub heading: f32,
}

impl Default for Foot {
    fn default() -> Foot {
        Foot {
            pos: Vec3::ZERO,
            state: FootState::Planted,
            grip: 1.0,
            soft: 0.0,
            normal: Vec3::Y,
            heading: 0.0,
        }
    }
}

/// What a ray finds below a point.
pub(super) struct Below {
    pub point: Vec3,
    pub normal: Vec3,
    pub grip: f32,
    pub soft: f32,
}

/// Finds the ground below `at` with one ray. Without a hit, the point is at
/// the height `floor_y`. The grip and the softness are read only if `detail`
/// is set.
pub(super) fn probe(ground: &mut dyn Ground, at: Vec3, floor_y: f32, detail: bool) -> Below {
    let from = Vec3::new(at.x, floor_y + 0.2, at.z);
    let to = Vec3::new(at.x, floor_y - 0.3, at.z);
    match ground.cast(from, to) {
        Some(hit) => Below {
            point: hit.point,
            normal: hit.normal,
            grip: if detail { ground.grip(&hit) } else { 1.0 },
            soft: if detail { ground.softness(&hit) } else { 0.0 },
        },
        None => Below {
            point: Vec3::new(at.x, floor_y, at.z),
            normal: Vec3::Y,
            grip: 1.0,
            soft: 0.0,
        },
    }
}

/// The wave of a leg over one stride, as a smooth curve: 1 when the leg is
/// in front, -1 when it is behind, and falling through 0 in the middle of
/// its stance. The arms and the hips use it.
pub(super) fn leg_wave(phase: f32, duty: f32) -> f32 {
    -(TAU * (phase - 0.5 * duty)).sin()
}

/// One step of a foot, relative to the place below its hip, which moves with
/// the bear. The foot leaves the ground and comes down with the speed of the
/// ground, so it does not slide at both ends (a cubic Hermite curve).
#[derive(Clone, Copy, Debug)]
struct Stride {
    to: Vec3,
    /// The way that the foot would go in the time of the step with its speed
    /// at the start, and with the speed of the ground at the end.
    off: Vec3,
    ground: Vec3,
    lift: f32,
}

impl Stride {
    /// The part of the start, and all the rest, at the place `u` of the step.
    fn parts(&self, u: f32) -> (f32, Vec3) {
        let u = u.clamp(0.0, 1.0);
        let k = smooth(u);
        let ends =
            0.75 * (self.off * (u * (1.0 - u) * (1.0 - u)) - self.ground * (u * u * (1.0 - u)));
        // Up at once and down steeply: a foot that moves is off the ground.
        let up = (PI * u.powf(0.85)).sin().max(0.0);
        let rest = self.to * k + ends + Vec3::Y * (self.lift * up);
        (1.0 - k, rest)
    }

    fn at(&self, from: Vec3, u: f32) -> Vec3 {
        let (k, rest) = self.parts(u);
        from * k + rest
    }

    /// The start of a step for a foot that is at `at` now, when the step
    /// begins in its middle at `u`. Thus the foot goes on from where it is.
    fn start(&self, at: Vec3, u: f32) -> Vec3 {
        let (k, rest) = self.parts(u);
        (at - rest) / k.max(0.1)
    }
}

/// The part of a step that the stride wheel turns in one step of the physics.
fn by_wheel_part(phase_step: f32, duty: f32) -> f32 {
    phase_step / (1.0 - duty).max(0.1)
}

impl BearAnim {
    /// The limbs of the gait changed: each limb that carries the bear now
    /// takes a normal step to its new place, from where it is.
    pub(super) fn new_contacts(&mut self, homes: [Option<Vec3>; 2], now: &Now) {
        for c in 0..2 {
            let (Some(limb), Some(home)) = (contact_limb(self.gait, c), homes[c]) else {
                continue;
            };
            if !self.limbs[limb].had {
                // A limb that just came back starts at its place.
                self.feet[c].pos = now.origin + now.turn * home;
            } else {
                let tip = self.limbs[limb].tip;
                self.feet[c].pos = now.origin + now.turn * tip;
            }
            self.feet[c].state = FootState::Swing {
                from: self.feet[c].pos - (now.origin + now.turn * home),
                off: now.turn * self.limbs[limb].tip_speed,
                u: 0.0,
            };
        }
    }

    /// The bear lands. The leading foot stands where it comes down, and the
    /// other one steps after it: at once if the bear goes on, a little later
    /// if it lands on the spot. The stride wheel goes on from there.
    pub(super) fn land_feet(
        &mut self,
        homes: [Option<Vec3>; 2],
        now: &Now,
        p: &AnimParams,
        ground: &mut dyn Ground,
    ) {
        let limbs = [0, 1].map(|c| contact_limb(self.gait, c));
        let tips = [0, 1].map(|c| {
            contact_limb(self.gait, c)
                .filter(|_| homes[c].is_some())
                .map(|limb| self.limbs[limb].tip)
        });
        // The foot that is lower and further on in the way of the bear.
        let way = now.velocity_m.normalize_or_zero();
        let score = |c: usize| tips[c].map_or(f32::MIN, |t| t.dot(way) - 2.0 * t.y);
        let lead = usize::from(score(1) > score(0));
        let runs = now.speed > 0.5;
        self.landed = true;
        for c in 0..2 {
            let (Some(tip), Some(home)) = (tips[c], homes[c]) else {
                continue;
            };
            let at = now.origin + now.turn * tip;
            let below = probe(ground, at, now.origin.y, true);
            let gap = (at.y - below.point.y).abs();
            let foot = &mut self.feet[c];
            foot.pos = at;
            foot.heading = now.heading;
            // After a slide or a roll, the feet have to come under the bear
            // first.
            if c == lead && gap < 0.03 && self.last_hit > 0.6 {
                *foot = Foot {
                    pos: below.point - Vec3::Y * p.sink_depth * below.soft,
                    state: FootState::Planted,
                    grip: below.grip,
                    soft: below.soft,
                    normal: below.normal,
                    heading: now.heading,
                };
            } else {
                let u = match (c == lead, runs) {
                    // Out of a roll, one foot takes the bear at once, if it is
                    // near its place. A foot that is far away needs its time.
                    (true, true) => {
                        let place = home + way * (0.024 * now.speed.min(3.5));
                        let far = flat(tip - place).length();
                        0.7 - 0.5 * smooth((far - 0.05) / 0.08)
                    }
                    (true, false) => 0.35,
                    (false, true) => 0.0,
                    (false, false) => 0.2,
                };
                let home = now.origin + now.turn * home;
                let lift = 0.5 * p.step_height;
                let ground = Vec3::new(home.x, below.point.y, home.z);
                let off = limbs[c].map_or(Vec3::ZERO, |l| now.turn * self.limbs[l].tip_speed);
                let seconds = if runs {
                    0.22
                } else {
                    p.idle_step_time.max(0.02)
                };
                foot.state = FootState::Swing {
                    from: Stride {
                        to: ground - home,
                        off: off * seconds,
                        ground: Vec3::ZERO,
                        lift,
                    }
                    .start(at - home, u),
                    off,
                    u,
                };
            }
        }
        if runs {
            // The leading foot starts its stance when it is on the ground.
            let soon = match self.feet[lead].state {
                FootState::Swing { u, .. } => (1.0 - u) * (1.0 - self.duty),
                FootState::Planted => 0.0,
            };
            self.phase = (1.02 - soon + 0.5 * lead as f32).fract();
        }
    }

    /// Moves the contacts of a bear on the ground: a planted foot (or paw)
    /// stays, and a foot in a swing moves to its next place. `homes` gives
    /// the place of each contact in model space; `None` is no contact.
    /// `slow` is the speed scale of the gait.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_feet(
        &mut self,
        p: &AnimParams,
        homes: [Option<Vec3>; 2],
        now: &Now,
        slow: f32,
        stride: f32,
        phase_step: f32,
        ground: &mut dyn Ground,
    ) {
        let (origin, turn, dt) = (now.origin, now.turn, now.dt);
        let walks = now.speed > 0.15 * slow;
        let dir = if !walks {
            Vec3::ZERO
        } else if self.gait.lies() {
            flat(now.step) / now.step.length().max(1e-6)
        } else {
            flat(now.step).normalize_or_zero()
        };
        if walks && !self.walked && self.gait == Gait::Walk {
            // The first step of a walk comes at once, with the foot that is
            // further behind.
            let back = |c: usize| (self.feet[c].pos - origin).dot(dir);
            let foot = usize::from(back(1) < back(0));
            if self.feet.iter().all(|f| f.state == FootState::Planted) {
                // The other foot is below the hip: the middle of its stance.
                self.phase = (0.5 + 0.4 * self.duty - 0.5 * foot as f32).rem_euclid(1.0);
            }
        }
        self.walked = walks;
        // In the middle of a stance, the foot is below the hip. So a step
        // lands half a stance in front of the hip. A bear that brakes puts
        // its feet further ahead, and one that starts leaves them behind.
        let stance = self.duty * stride;
        let ahead = dir * (0.5 * stance * self.moving);
        let brace = flat(turn * self.brace_shift);
        // The ground goes back below the bear.
        let against = -flat(now.step);
        // A hop lifts the foot with the body.
        let hop = match self.gait {
            Gait::Hop { .. } => p.hop_height * self.moving,
            // A paw goes over the ground, and does not wipe it.
            gait if gait.lies() => 0.075 * self.moving,
            _ => 0.0,
        };
        let mut slip_sum = 0.0;
        let mut contacts = 0.0;
        for i in 0..2 {
            let Some(home_m) = homes[i] else {
                continue;
            };
            let other_planted =
                homes[1 - i].is_none() || self.feet[1 - i].state == FootState::Planted;
            let home = origin + turn * home_m;
            let target = home + ahead + brace;
            let p_leg = (self.phase + 0.5 * i as f32).fract();
            let foot = &mut self.feet[i];
            let slip = (1.0 - foot.grip / p.firm_grip.max(0.01)).clamp(0.0, 1.0)
                * p.slip_amount.clamp(0.0, 1.0);
            slip_sum += slip / p.slip_amount.clamp(0.01, 1.0);
            contacts += 1.0;
            match foot.state {
                FootState::Planted => {
                    // On low grip, the foot slides with the body.
                    foot.pos += flat(now.step) * slip;
                    let offset = flat(foot.pos - home);
                    let behind = offset.dot(dir) < 0.15 * stance;
                    // In a walk, one foot is always on the ground.
                    let free = other_planted || self.duty < 0.5;
                    let by_wheel = walks && p_leg >= self.duty && behind && free;
                    let too_far = offset.length() > stance + 0.03 && (free || !walks);
                    // A bear that stands steps when a foot is not below its
                    // hip, or when the bear turned over it.
                    let off = flat(foot.pos - home - brace).length();
                    let turned = crate::motion::angle_difference(foot.heading, now.heading).abs();
                    let twisted = turned > 0.6 && self.gait == Gait::Walk;
                    let by_idle =
                        !walks && other_planted && (off > p.idle_step_distance || twisted);
                    if by_wheel || too_far || by_idle {
                        // A step that starts late does not start at 0. Thus
                        // it ends at the correct place on the wheel.
                        let late = (p_leg - self.duty) / (1.0 - self.duty).max(0.1);
                        let u = if by_wheel { late.clamp(0.0, 0.5) } else { 0.0 };
                        let lift = p.step_height * (0.5 + 0.5 * self.moving) + hop;
                        let to = Vec3::new(target.x, foot.pos.y, target.z) - home;
                        let ground = against / by_wheel_part(phase_step, self.duty).max(dt / 0.3);
                        foot.state = FootState::Swing {
                            from: Stride {
                                to,
                                off: ground,
                                ground,
                                lift,
                            }
                            .start(foot.pos - home, u),
                            off: against / dt,
                            u,
                        };
                    }
                }
                FootState::Swing { from, off, u } => {
                    // The wheel moves a step. A step also has a longest time,
                    // so a foot does not hang in the air when the bear stops.
                    let by_time = dt
                        / if walks {
                            0.22
                        } else {
                            p.idle_step_time.max(0.02)
                        };
                    let by_wheel = by_wheel_part(phase_step, self.duty);
                    let before = u;
                    let u = u + by_time.max(by_wheel);
                    let done = u >= 1.0;
                    let below = probe(ground, target, origin.y, done);
                    foot.normal = foot
                        .normal
                        .lerp(below.normal, blend(20.0, dt))
                        .normalize_or(Vec3::Y);
                    if done {
                        let place = below.point - Vec3::Y * p.sink_depth * below.soft;
                        // Ground that is not where the bear thought it was
                        // costs it its balance.
                        let way = place - self.last_plant;
                        let surprise = (way.y - slope_height(turn * now.normal_m, way)).abs();
                        self.last_plant = place;
                        if self.moving > 0.3 {
                            self.stumble((surprise - 0.012).max(0.0) * 22.0, SIDE[i]);
                        }
                        self.feet[i] = Foot {
                            pos: place,
                            state: FootState::Planted,
                            grip: below.grip,
                            soft: below.soft,
                            normal: below.normal,
                            heading: now.heading,
                        };
                    } else {
                        // Soft ground needs higher steps.
                        let lift = p.step_height * (0.5 + 0.5 * self.moving)
                            + p.sink_depth * foot.soft
                            + hop;
                        let stride = Stride {
                            to: below.point - home,
                            off: off * (dt / by_time.max(by_wheel)),
                            ground: against / by_time.max(by_wheel),
                            lift,
                        };
                        // A step that begins in its middle goes on from the
                        // place where the foot is now.
                        let from = if self.landed {
                            stride.start(foot.pos - home, before)
                        } else {
                            from
                        };
                        let mut at = home + stride.at(from, u);
                        // The foot goes over a stone in its way, not into it.
                        if self.rough > 0.1 && u > 0.1 {
                            let under = probe(ground, at, origin.y, false).point.y;
                            at.y = at.y.max(under + 0.012 * (PI * u).sin());
                        }
                        foot.pos = at;
                        foot.heading = now.heading;
                        foot.state = FootState::Swing { from, off, u };
                    }
                }
            }
        }
        self.landed = false;
        let slip = if contacts > 0.0 {
            slip_sum / contacts
        } else {
            0.0
        };
        self.slip += (slip - self.slip) * blend(6.0, dt);
    }

    /// The bear loses its balance a little: the arms go out and the body
    /// rocks away from the foot at `side`.
    pub(super) fn stumble(&mut self, amount: f32, side: f32) {
        let amount = amount.clamp(0.0, 1.0);
        self.balance = (self.balance + amount).min(1.0);
        self.rough = (self.rough + 2.0 * amount).min(1.0);
        let push = self.flow.stumble * amount;
        self.tilt.kick(Vec2::new(0.6 * push, side * push));
    }

    /// The sole turns with a stiff leg: a leg that is ahead stands on its
    /// heel, and one that is behind stands on its toes. Gives how far the
    /// middle of the sole is from its place on the ground then, in the world,
    /// so that the heel or the toes stay at one place. `leg` is the turn of
    /// the leg in the world, and `n` the normal of the ground or the wall.
    pub(super) fn sole_roll(&self, n: Vec3, leg: Quat, p: &AnimParams) -> Vec3 {
        let mut off = Vec3::ZERO;
        for (axis, half) in [
            (leg * Vec3::Z, p.foot_half_length),
            (leg * Vec3::X, 0.55 * p.foot_half_length),
        ] {
            let up = axis.dot(n);
            let level = (axis - n * up).normalize_or_zero();
            off += (axis - level) * half * up.signum();
        }
        off * (1.0 - self.flow.flat_feet.clamp(0.0, 1.0))
    }

    /// The toes hang at the start of a step and come up at its end.
    fn foot_pitch(&self, c: usize) -> f32 {
        match self.feet[c].state {
            FootState::Planted => 0.0,
            FootState::Swing { u, .. } => {
                (0.55 * (1.0 - 1.9 * u)).clamp(-0.3, 0.55) * (PI * u).sin().max(0.0) * 1.3
            }
        }
    }

    /// How much higher the middle of a foot is when it hangs, so that its
    /// toes do not go into the ground.
    pub(super) fn foot_lift(&self, c: usize, p: &AnimParams) -> f32 {
        let up = self.foot_pitch(c).sin().abs() * 1.15 * p.foot_half_length;
        up * self.flow.flat_feet.clamp(0.0, 1.0)
    }

    /// How far each foot turns at its end to lie on the ground, in the space
    /// of the limb. `limb` is the turn of the leg in the world.
    pub(super) fn foot_turn(&self, c: usize, leg: Quat, now: &Now) -> Quat {
        let foot = &self.feet[c];
        let pitch = self.foot_pitch(c);
        let heading = match foot.state {
            FootState::Planted => foot.heading,
            FootState::Swing { .. } => now.heading,
        };
        let flat_foot = Quat::from_rotation_arc(Vec3::Y, foot.normal)
            * Quat::from_rotation_y(heading)
            * Quat::from_rotation_x(pitch);
        let turn = (leg.inverse() * flat_foot).normalize();
        // At most 50 degrees at the ankle.
        let angle = turn.angle_between(Quat::IDENTITY);
        Quat::IDENTITY.slerp(turn, (0.87 / angle.max(1e-3)).min(1.0))
    }
}

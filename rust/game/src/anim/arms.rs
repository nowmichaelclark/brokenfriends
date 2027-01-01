//! The arms and the legs that carry nothing: they swing with the walk, stay
//! behind when the bear starts, go out for balance, reach for a wall before
//! the bear is there, and get ready for the ground.

use super::*;

/// The way through the air now.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Air {
    /// 0 on the ground, 1 in the air.
    pub weight: f32,
    /// 1 when the bear goes up fast.
    pub rise: f32,
    /// 1 when the bear falls fast.
    pub fall: f32,
    /// 1 just before the bear lands.
    pub brace: f32,
    /// 1 in a long fall.
    pub long: f32,
    /// The leg (0 or 1) that goes first, and how much of a leap this is.
    pub lead: usize,
    pub leap: f32,
}

/// A wall that the bear comes to.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct WallAhead {
    /// The place on the wall in front of the chest, in the world.
    pub point: Vec3,
    pub normal: Vec3,
    /// 0 is no wall, 1 is a wall that the paws can touch now.
    pub near: f32,
}

/// The angles of an arm that goes up in front and over the head: past
/// straight ahead, "out" points in. This keeps the arm on its side.
pub(super) fn over_head(a: Vec2) -> Vec2 {
    Vec2::new(a.x, a.y * (1.0 - 2.0 * smooth((a.x - 1.25) / 0.65)))
}

impl BearAnim {
    /// Looks along the way of the bear for a wall. One ray in each step of a
    /// bear that moves fast enough to need one.
    pub(super) fn look_ahead(&mut self, rig: &Rig, now: &Now, ground: &mut dyn Ground) {
        // A bear in a corner pushes against the rock and does not move.
        let shut = now.mode_ground && now.view.blocked;
        let way = if shut {
            Vec3::new(now.view.wish.x, 0.0, now.view.wish.y)
        } else {
            flat(now.velocity)
        };
        let speed = way.length();
        let mut near = 0.0;
        let looks = now.mode_ground
            && !now.slides
            && self.roll.angle == 0.0
            && now.limbs.arms() > 0
            && !self.gait.lies();
        if looks && (speed > 0.5 || (self.wall.near > 0.3 && speed > 0.05)) {
            let chest = now.origin + Vec3::Y * (rig.body_joint.y + rig.limb_joint[0].y);
            // In a wedge, the rock is over the bear.
            let up = if shut { 0.6 } else { 0.0 };
            let dir = (way / speed + Vec3::Y * up).normalize();
            // The paws need this time to come up.
            let reach = BODY_RADIUS + 0.06 + speed * self.flow.reach_time;
            if let Some(hit) = ground.cast(chest, chest + dir * reach) {
                let steep = hit.normal.y < 0.64;
                let facing = -hit.normal.dot(dir);
                if steep && facing > 0.35 {
                    let left = ((hit.point - chest).length() - BODY_RADIUS).max(0.0);
                    near = 1.0 - smooth(left / (reach - BODY_RADIUS));
                    if shut {
                        near = 1.0;
                    }
                    self.wall.point = hit.point;
                    self.wall.normal = hit.normal;
                }
            }
        }
        let rate = if near > self.wall.near { 22.0 } else { 9.0 };
        self.wall.near += (near - self.wall.near) * blend(rate, now.dt);
    }

    /// Finds where the bear is on its way through the air. One ray in each
    /// step in the air.
    pub(super) fn look_down(&mut self, now: &Now, ground: &mut dyn Ground) {
        let k = blend(20.0, now.dt);
        let up = now.velocity.y;
        let in_air = now.flies;
        let mut brace = 0.0;
        if in_air && up < 1.0 {
            let from = now.origin + Vec3::Y * 0.1 + flat(now.velocity) * 0.1;
            if let Some(hit) = ground.cast(from, from - Vec3::Y * 2.0) {
                let gap = (now.origin.y - hit.point.y).max(0.0);
                let g = 17.0;
                let time = (up + (up * up + 2.0 * g * gap).sqrt()) / g;
                brace = 1.0 - smooth((time - 0.05) / self.flow.brace_time.max(0.05));
            }
        }
        let a = &mut self.air;
        a.weight = f32::from(in_air);
        a.rise += ((up / 3.0).clamp(0.0, 1.0) - a.rise) * k;
        a.fall += ((-up / 3.5).clamp(0.0, 1.0) - a.fall) * k;
        a.brace += (brace - a.brace) * blend(25.0, now.dt);
        a.long = smooth((self.air_time - 0.55) / 0.4) * a.fall;
    }

    /// The pose that an arm goes to: the angles (ahead, out) and the length.
    pub(super) fn arm_goal(
        &self,
        arm: usize,
        rig: &Rig,
        p: &AnimParams,
        now: &Now,
        body: &BodyNow,
    ) -> (Vec2, f32) {
        let f = &self.flow;
        let side = SIDE[arm];
        let hang = angles_near(side, rig.limb_tip[arm].normalize_or(-Vec3::Y), Vec2::ZERO);
        let noise = |rate: f32, seed: f32| smooth_noise(self.time * rate, seed + arm as f32 * 7.0);
        // An arm hangs down in the world, not along a body that leans.
        let mut a = hang + Vec2::new(0.75 * body.pitch, -0.6 * side * body.roll);
        let mut length = 1.0;

        // A run holds the arms a little up and bent.
        let run = body.walk * smooth((now.speed - 1.6) / 1.2);
        a.x += 0.30 * run;
        a.y += 0.10 * run;
        length -= 0.10 * run;
        // A start leaves the paws behind, a stop throws them ahead.
        let pull = now.accel_m.clamp_length_max(30.0);
        a.x -= p.arm_inertia * f.arm_drag * pull.z;
        a.y -= side * p.arm_inertia * f.arm_drag * pull.x;
        a.y -= 0.5 * p.arm_inertia * f.arm_drag * pull.y;

        // The arms go out to keep the balance, each in its own time.
        let hop = match self.gait {
            Gait::Hop { .. } => 1.0,
            _ => 0.0,
        };
        let sway = self.balance.max(0.6 * self.slip);
        a.y += (sway * f.balance_out + hop * p.hop_arms_out) * (1.0 + 0.35 * noise(3.1, 3.0));
        a.x += sway * 0.55 * noise(2.6, 11.0) + hop * 0.3 * p.hop_arms_out;
        // A bear that is about to fall over swings its arms around.
        let falls = (1.0 - now.view.balance.clamp(0.0, 1.0)).max(self.trips);
        let round = TAU * 2.3 * self.time + 2.1 * arm as f32;
        // The circle is in front of the shoulder, not behind the back.
        a += falls * Vec2::new(0.45 + 0.85 * round.sin(), 0.15 + 0.30 * round.cos());
        // A lean to one side lifts the arm of the other side.
        a.y += (side * body.roll * 1.2).clamp(-0.1, 0.5) * (1.0 - self.air.weight);
        a.y = a.y.min(1.05);
        // A bear that stands: the paws are never quite still.
        a.x += body.calm * 0.13 * noise(0.45, 21.0);
        a.y += body.calm * (0.05 + 0.05 * noise(0.4, 31.0)) - 2.0 * body.life.breath;

        // In the air: a throw up, out for the balance, and ready to land.
        let air = &self.air;
        if air.weight > 0.0 {
            let ahead = arm != air.lead; // against the leg of this side
            let split = air.leap * if ahead { 0.75 } else { -0.55 };
            let mut up = Vec2::new(0.45 + 1.25 * air.rise + 0.35 * air.fall, 0.45);
            up.x += split * (1.0 - air.brace);
            up.y += 0.55 * air.fall + 0.25 * (1.0 - air.rise);
            let wave = air.long * (1.0 - air.brace);
            up.y += wave * (0.5 + 0.35 * (self.time * 13.0 + 1.9 * arm as f32).sin());
            up.x += wave * 0.6 * (self.time * 13.0 + 1.9 * arm as f32).cos();
            let ready = Vec2::new(0.75, 0.80);
            up = up.lerp(ready, 0.8 * air.brace);
            a = up + Vec2::new(0.5 * body.pitch, 0.0);
            length = 1.0;
        }

        a = over_head(Vec2::new(a.x, a.y.clamp(-0.12, 1.9)));
        // What a bear that waits does with its paws.
        let (does, much) = body.life.arms[arm];
        a = a.lerp(does.truncate(), much);
        length += (does.z - length) * much;
        // Getting up, the paws push into the ground below the shoulders.
        let push = self.rise_pitch();
        if push > 0.0 {
            a = a.lerp(Vec2::new(body.pitch + 0.10, 0.12), push);
            length += (1.12 - length) * push;
        }
        // The paws come up to a wall before the bear is there.
        let near = self.wall.near;
        if near > 0.01 {
            let joint = body.place.transform_point3(rig.limb_joint[arm]);
            let right = self.wall.normal.cross(Vec3::Y).normalize_or_zero();
            let spread = now.turn * Vec3::X * side * 0.055;
            let high = 0.055 + 0.03 * noise(0.9, 5.0) + 0.05 * self.air.weight;
            // A paw that feels for a way on.
            let feels = self.feeling_paw().filter(|f| f.0 == arm);
            let feels = feels.map_or(Vec2::ZERO, |f| f.1);
            let at = self.wall.point
                + right * right.dot(spread)
                + Vec3::Y * (high + feels.x)
                + self.wall.normal * (0.012 + feels.y);
            let to = body.to_local * (now.to_model * (at - now.origin) - joint);
            let reach = angles_near(side, to.normalize_or(Vec3::Z), Vec2::new(1.4, 0.2));
            a = a.lerp(reach, near);
            length += (to.length() / rig.limb_tip[arm].length() - length).clamp(-0.4, 0.2) * near;
        }
        (a, length)
    }

    /// The pose of a leg that carries nothing.
    pub(super) fn leg_goal(&self, leg: usize, rig: &Rig, body: &BodyNow) -> (Vec2, f32) {
        let limb = 2 + leg;
        let side = SIDE[limb];
        let hang = angles_near(side, rig.limb_tip[limb].normalize_or(-Vec3::Y), Vec2::ZERO);
        let air = &self.air;
        let first = leg == air.lead;
        let leap = air.leap;
        // Up: the first leg goes ahead, the other one pushes behind.
        let up = if first {
            (0.30 + 0.75 * leap, 0.90)
        } else {
            (-0.15 - 0.70 * leap, 1.05)
        };
        // At the top, both legs come in.
        let top = if first {
            (0.70 + 0.30 * leap, 0.80)
        } else {
            (0.45 - 0.50 * leap, 0.84)
        };
        // Down: the legs reach for the ground, one before the other.
        let down = if first {
            (0.22 + 0.40 * leap, 1.02)
        } else {
            (0.02 - 0.45 * leap, 0.96)
        };
        let mix =
            |a: (f32, f32), b: (f32, f32), k: f32| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
        let g = mix(top, up, smooth(air.rise * 1.3 - 0.2));
        let g = mix(g, down, smooth(air.fall).max(air.brace));
        let kick = air.long * (1.0 - air.brace) * (self.time * 12.0 + PI * leg as f32).sin();
        let a = hang
            + Vec2::new(
                g.0 + 0.45 * kick + 0.85 * body.pitch,
                0.10 + 0.10 * air.fall - 0.5 * side * body.roll,
            );
        (a, g.1 + 0.08 * air.brace)
    }
}

//! How the bear fails, on the body: it meets walls, roofs and the ground, and
//! the rules of `knock.rs` say what comes of it.

use super::flow_glue::SLIDE_MAX_DEGREES;
use super::*;
use crate::knock::{self, bounce, holds_up_to, limb_hit, seen_from, Knock, KnockParams, Reach};

/// A roof is a surface that looks down more than this.
const ROOF_Y: f32 = -0.5;
/// A slam turns the bear this much faster than a fall of the same speed.
const SLAM_SPIN: f32 = 3.0;

/// A bear that is flat on a wall after a slam.
#[derive(Clone, Debug)]
pub(super) struct Flat {
    knock: Knock,
    velocity: Vec3,
    normal: Vec3,
    what: String,
    left: f32,
}

impl BfBear {
    pub(super) fn knock_params(&self) -> KnockParams {
        KnockParams {
            bonk: self.knock_bonk.max(0.5),
            run_bonk: self.knock_run_bonk,
            catch: self.knock_catch,
            timed_catch: self.knock_timed_catch,
            catch_window: self.knock_catch_window,
            slam: self.knock_slam.max(1.0),
            wreck: self.knock_wreck.max(1.5),
            scrape: self.knock_scrape,
            head: self.knock_head,
            land_bonk: self.knock_land_bonk,
            land_slam: self.knock_land_slam,
            land_wreck: self.knock_land_wreck,
            land_save: self.knock_land_save,
            sit: self.knock_sit,
            sit_touch: self.knock_sit_touch,
            bonk_seconds: self.knock_bonk_seconds,
            bonk_stop: self.knock_bonk_stop,
            recoil: self.knock_recoil,
            bonk_keep: self.knock_bonk_keep,
            bounce: self.knock_bounce,
            harm: (self.knock_harm_least, self.knock_harm_most),
        }
    }

    /// How the paws meet a wall with this normal.
    pub(super) fn reach_for(&self, normal: Vec3, wish: Vector2, on_floor: bool) -> Reach {
        if !self.gait_profile().climb.can_climb || self.exhausted || self.stagger.is_some() {
            return Reach::None;
        }
        if !on_floor && self.presses.jumped(self.knock_catch_window) && self.air_time > 0.2 {
            return Reach::Timed;
        }
        let to_wall = -Vec2::new(normal.x, normal.z).normalize_or_zero();
        if Vec2::new(wish.x, wish.y).dot(to_wall) < 0.5 {
            Reach::None
        } else if on_floor {
            Reach::Runs
        } else {
            Reach::Flies
        }
    }

    /// Tells if the paws can stop a bear that comes to a wall like this.
    pub(super) fn paws_hold(&self, speed: Vec3, normal: Vec3, wish: Vector2) -> bool {
        let p = self.knock_params();
        let reach = self.reach_for(normal, wish, self.base().is_on_floor());
        let into = (-speed.dot(normal)).max(0.0);
        into <= holds_up_to(reach, &p).max(p.bonk)
    }

    /// The bear moved with the velocity `v` and touched something: a wall or
    /// a roof can bonk it or slam it. Gives true if it did, or if the paws
    /// caught the wall.
    pub(super) fn meet_wall(&mut self, delta: f32, v: Vec3, wish: Vector2, on_floor: bool) -> bool {
        self.speed_before = v;
        let steep = self.max_slope_degrees.to_radians();
        let mut worst: Option<(f32, Vec3)> = None;
        for i in 0..self.base().get_slide_collision_count() {
            let Some(c) = self.base_mut().get_slide_collision(i) else {
                continue;
            };
            let n = to_glam(c.get_normal());
            let into = -v.dot(n);
            if slope_angle(n) > steep && into > worst.map_or(0.0, |(w, _)| w) {
                worst = Some((into, n));
            }
        }
        let Some((into, n)) = worst else {
            return false;
        };
        let p = self.knock_params();
        if n.y < ROOF_Y {
            if into < p.head || on_floor {
                return false;
            }
            let power = ((into - p.head) / 4.0).clamp(0.0, 1.0);
            self.start_bonk(v, n, power * 0.6, "head");
            return true;
        }
        // A bear that falls onto a steep face sits down on it (`try_slide`).
        let sits = slope_angle(n) < SLIDE_MAX_DEGREES.to_radians() && v.y < -0.6 * v.length();
        if sits && into < p.slam {
            return false;
        }
        let mut reach = self.reach_for(n, wish, on_floor);
        if reach == Reach::Timed && into > p.bonk && into <= p.timed_catch {
            let to_wall = Vector2::new(-n.x, -n.z).normalized_or_zero();
            if self.catch_wall(delta, to_wall) {
                return true;
            }
            // There is nothing to hold.
            reach = Reach::None;
        }
        self.knocked(knock::wall(v, n, reach, &p), v, n, "wall")
    }

    /// The bear takes a hit. Gives true if it is more than a scrape.
    pub(super) fn knocked(&mut self, k: Knock, v: Vec3, n: Vec3, what: &str) -> bool {
        match k {
            Knock::Scrape => false,
            Knock::Bonk(power) => {
                self.start_bonk(v, n, power, what);
                true
            }
            Knock::Slam(_) | Knock::Wreck => {
                if n.y.abs() < 0.5 && self.knock_flat_seconds > 0.0 {
                    self.start_flat(k, v, n, what);
                } else {
                    self.start_slam(k, v, n, what);
                }
                true
            }
        }
    }

    /// A bear that comes down on a steep face too fast to sit down on it falls
    /// down it, if the player does not press the button at the moment.
    pub(super) fn falls_on_face(&mut self, v: Vec3, n: Vec3) -> bool {
        let over = v.length() - self.knock_sit;
        let saves = self.presses.tucked(self.tuck_window) && over < 0.7 * self.knock_sit;
        let light = -v.dot(n) < self.knock_sit_touch;
        if !self.flow_fails || over <= 0.0 || saves || light {
            return false;
        }
        self.start_slam(Knock::Slam((over / 6.0).min(1.0)), v, n, "face");
        true
    }

    /// The bear bonks: it stops, goes back a little and staggers.
    fn start_bonk(&mut self, v: Vec3, n: Vec3, power: f32, what: &str) {
        let into = (-v.dot(n)).max(0.0);
        self.event(&format!("bonk:{what}:{into:.1}m/s"));
        let stagger = Stagger::start(v, n, power, &self.knock_params());
        if matches!(self.mode, Mode::Slide(_)) {
            self.leave_snap();
        }
        self.mode = Mode::Walk;
        self.regrab_left = self.regrab_left.max(stagger.seconds * 0.8);
        self.stagger = Some(stagger);
        self.timers = JumpTimers::default();
        self.presses = Presses::default();
        self.push_time = 0.0;
        self.thrown = None;
        self.show_hit(Knock::Bonk(power), n);
        self.base_mut().set_velocity(Vector3::ZERO);
    }

    /// The bear is flat on the wall for a moment, before it comes off.
    fn start_flat(&mut self, k: Knock, v: Vec3, n: Vec3, what: &str) {
        if matches!(self.mode, Mode::Slide(_)) {
            self.leave_snap();
        }
        self.mode = Mode::Walk;
        self.stagger = None;
        self.show_hit(k, n);
        self.base_mut().set_velocity(Vector3::ZERO);
        self.flat = Some(Flat {
            knock: k,
            velocity: v,
            normal: n,
            what: what.to_string(),
            left: self.knock_flat_seconds,
        });
    }

    /// One step of a bear that is flat on a wall. Gives false if it is not.
    pub(super) fn stays_flat(&mut self, delta: f32) -> bool {
        let Some(mut flat) = self.flat.take() else {
            return false;
        };
        flat.left -= delta;
        self.base_mut().set_velocity(Vector3::ZERO);
        if flat.left > 0.0 {
            self.flat = Some(flat);
        } else {
            let age = self.view.hit_age;
            self.start_slam(flat.knock, flat.velocity, flat.normal, &flat.what);
            // One hit, not two.
            self.view.hit_age = age;
        }
        true
    }

    /// The bear bounces off and tumbles, and the hit tears at a limb.
    pub(super) fn start_slam(&mut self, k: Knock, v: Vec3, n: Vec3, what: &str) {
        let p = self.knock_params();
        let into = (-v.dot(n)).max(0.0);
        let name = if k == Knock::Wreck { "wreck" } else { "slam" };
        self.event(&format!("{name}:{what}:{into:.1}m/s"));
        if matches!(self.mode, Mode::Slide(_)) {
            self.leave_snap();
        }
        self.mode = Mode::Walk;
        self.stagger = None;
        self.show_hit(k, n);
        self.slam_spin = SLAM_SPIN;
        self.start_tumble(to_godot(bounce(v, n, &p)), what);
        self.slam_spin = 1.0;
        // The way that the bear had goes on, but not into the rock.
        self.tumble_way = None;
        let from = seen_from(self.yaw, v.normalize_or_zero() * 0.4 - n);
        let health = [0, 1, 2, 3].map(|i| self.seams.health(i));
        if let Some(limb) = limb_hit(from, health) {
            if let Some(change) = self.seams.damage(limb, k.harm(&p)) {
                self.seam_changed(change);
            }
        }
    }

    /// The shake of the camera after a hit: a short swing along the hit.
    pub(crate) fn hit_shake(&self) -> Vec3 {
        let v = &self.view;
        let left = (-14.0 * v.hit_age).exp();
        if left < 0.01 {
            return Vec3::ZERO;
        }
        v.hit_normal * v.hit_power * left * (v.hit_age * 55.0).cos()
    }

    pub(super) fn show_hit(&mut self, k: Knock, n: Vec3) {
        self.view.hit_age = 0.0;
        self.view.hit_power = k.power();
        self.view.hit_normal = n;
    }

    /// One step of a bonk. Gives the stick that the player has now, or `None`
    /// if the bear stands still in this step.
    pub(super) fn staggers(&mut self, delta: f32, wish: Vector2) -> Option<Vector2> {
        let Some(mut s) = self.stagger else {
            return Some(wish);
        };
        let stood = s.time <= s.stop;
        s.time += delta;
        if s.time <= s.stop {
            self.stagger = Some(s);
            self.base_mut().set_velocity(Vector3::ZERO);
            return None;
        }
        if stood {
            self.base_mut().set_velocity(to_godot(s.go));
        }
        self.stagger = (!s.is_done()).then_some(s);
        Some(wish * s.control())
    }

    /// How firmly the feet stand in a bonk (0 to 1).
    pub(super) fn footing(&self) -> f32 {
        self.stagger.map_or(1.0, |s| s.control().max(0.2))
    }
}

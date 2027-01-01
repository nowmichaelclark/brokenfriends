//! The bear puts a limb back on in the world: the button, the limbs in reach,
//! and the limb that it holds. The rules are in `sew.rs`, the poses in
//! `sew_pose.rs`, and the hint on the screen in `button_hint.rs`.

use super::*;
use crate::bear_model::to_affine;
use crate::sew::{self, Stance, Way};
use crate::sew_pose::SewView;

/// A press waits so long for the bear to stand still, in seconds.
const WAITS_S: f32 = 0.8;
/// The bear looks for limbs in reach every so many steps.
const EVERY: u32 = 6;
/// The height of its eyes over its feet, in metres.
const EYES_M: f32 = 0.34;
/// The bear comes off its place: after this time it stops, in seconds.
const OFF_S: f32 = 0.25;
/// The bear turns to the player this fast, in rad/s.
const TURNS: f32 = 7.0;
/// Something pushes the bear: faster than this it stops, in m/s.
const PUSHED_MS: f32 = 1.5;

/// The state of the sewing.
#[derive(Default)]
pub(super) struct SewKit {
    button_was_down: bool,
    /// The player pushes the stick, also while the bear does not go.
    pushes: bool,
    /// The time that the last press still counts.
    wants: f32,
    /// The limbs in reach, and how far away each one is.
    near: Vec<(usize, f32)>,
    wait: u32,
    /// How long the bear stands still at a limb, for the switch `sew_auto`.
    hold: f32,
    /// The time that the bear was in the water not long ago.
    wet_left: f32,
    act: Option<Act>,
}

/// The bear puts a limb on now.
struct Act {
    way: Way,
    limb: Gd<BfLostLimb>,
    /// Where the limb was at the start, in the world.
    from: glam::Affine3A,
    time: f32,
    /// The limb is on, and the bear tries it.
    sewn: bool,
    /// The stick was in the middle since the press. A push after that stops it.
    stick_free: bool,
    /// The time off its place.
    off: f32,
    /// The bear turns here, so the player sees what it does.
    yaw: Option<f32>,
}

impl BfBear {
    /// Reads the button. Gives the push of the stick: a bear that sews, or stops
    /// for it, stays where it is. `other`: the player pressed another button.
    pub(super) fn sew_button(
        &mut self,
        delta: f32,
        down: bool,
        wish: Vector2,
        other: bool,
    ) -> Vector2 {
        let was_down = std::mem::replace(&mut self.sew.button_was_down, down);
        let pressed = down && !was_down;
        self.sew.wants = if pressed {
            WAITS_S
        } else {
            (self.sew.wants - delta).max(0.0)
        };
        if other {
            self.sew.wants = 0.0;
        }
        let pushes = wish != Vector2::ZERO;
        self.sew.pushes = pushes;
        let Some(act) = &mut self.sew.act else {
            let stops = self.sew.wants > 0.0 && !self.sew.near.is_empty();
            return if stops { Vector2::ZERO } else { wish };
        };
        act.stick_free |= !pushes;
        if act.sewn && (pushes || other) {
            // It works already: the player goes on.
            self.sew_end();
            return wish;
        }
        if other || pushes && act.stick_free {
            self.sew_stop(if other { "button" } else { "stick" });
            return wish;
        }
        Vector2::ZERO
    }

    /// The button for the paws: if the player holds it, and if it is for a limb now.
    /// If not, it is for the knot of the rope (`rope_glue/left.rs`).
    pub(super) fn paw_button(&self) -> (bool, bool) {
        let sews = self.sew.act.is_some() || !self.sew.near.is_empty();
        (self.sew.button_was_down, sews)
    }

    /// Where the bear could sew now. `None`: it runs, falls or dives.
    fn sew_place(&self) -> Option<sew::Place> {
        let speed = self.view.velocity.length();
        if self.diving || (self.swimming && self.dive_down) {
            return None;
        }
        match self.mode {
            Mode::Walk if self.hangs_on_rope() => (speed < 2.0).then_some(sew::Place::Rope),
            Mode::Walk if self.swimming => (speed < 0.8).then_some(sew::Place::Water),
            Mode::Walk => (self.base().is_on_floor() && speed < 0.4).then_some(sew::Place::Ground),
            Mode::Climb(climb) => (climb.velocity().length() < 0.1).then_some(sew::Place::Wall),
            Mode::Slide(slide) => (slide.velocity.length() < 0.3).then_some(sew::Place::Ground),
            _ => None,
        }
    }

    /// After each move: the sewing goes on, or a press starts it.
    pub(super) fn sew_step(&mut self, delta: f32, feet: Vector3) {
        if (0..4).any(|i| self.seams.stage(i) == Stage::Detached) {
            self.look_for_limbs(feet);
        } else {
            self.near_limb = None;
        }
        let place = self.sew_place();
        if self.sew.act.is_some() {
            self.sew_on(delta, place);
            return;
        }
        if (0..4).all(|i| self.seams.stage(i).works()) {
            self.sew.near.clear();
            self.sew.hold = 0.0;
            return;
        }
        self.sew.wait = self.sew.wait.saturating_sub(1);
        if self.sew.wait == 0 {
            self.sew.wait = EVERY;
            self.sew.near = self.limbs_in_reach();
        }
        let by_itself = self.stands_long_enough(delta, place);
        let (Some(place), true) = (place, self.sew.wants > 0.0 || by_itself) else {
            return;
        };
        if let Some(limb) = sew::first(&self.sew.near, self.limbs) {
            self.sew_start(limb, place);
        }
    }

    /// The switch `sew_auto`: the bear sews when it stands still at a limb for
    /// `sew_seconds`.
    fn stands_long_enough(&mut self, delta: f32, place: Option<sew::Place>) -> bool {
        // At the edge of the water, the bear floats in and out. One wave or one
        // swing does not start the time again.
        let wet = self.swimming || self.water_state != WaterState::Dry;
        self.sew.wet_left = if wet {
            1.0
        } else {
            (self.sew.wet_left - delta).max(0.0)
        };
        // On its seat, the stick up the hill holds the bear in its place.
        let holds = wet || matches!(self.mode, Mode::Slide(_));
        let still = place.is_some() && (holds || self.last_wish == Vector2::ZERO);
        let near = self.sew.near.iter().any(|n| n.1 <= self.sew_reach());
        self.sew.hold = if still && near {
            self.sew.hold + delta
        } else if near && (self.sew.wet_left > 0.0 || self.hangs_on_rope()) {
            (self.sew.hold - 0.5 * delta).max(0.0)
        } else {
            0.0
        };
        self.options.is_on("sew_auto") && self.sew.hold >= self.sew_seconds.max(0.05)
    }

    /// How near a limb must be that the bear does not need to see.
    fn sew_reach(&self) -> f32 {
        self.sew_distance_m.max(0.0) * if self.swimming { 1.5 } else { 1.0 }
    }

    fn lost_limbs(&self) -> Vec<Gd<BfLostLimb>> {
        let tree = self.base().get_tree();
        let nodes = tree.get_nodes_in_group(LOST_LIMB_GROUP);
        nodes
            .iter_shared()
            .filter_map(|n| n.try_cast::<BfLostLimb>().ok())
            .filter(|l| self.seams.stage(l.bind().limb()) == Stage::Detached)
            .collect()
    }

    /// The limbs that the bear can put on from here: one that hangs on its
    /// thread, one very near, and one a little farther that it sees.
    fn limbs_in_reach(&mut self) -> Vec<(usize, f32)> {
        // A bear that floats or holds a wall has its limb beside it, not at its
        // feet.
        let up = if self.swimming || self.is_climbing() || self.hangs_on_rope() {
            HALF_HEIGHT
        } else {
            0.1
        };
        let centre = self.base().get_global_position() + Vector3::new(0.0, up, 0.0);
        let mut near: Vec<(usize, f32)> = (0..4)
            .filter(|&i| self.seams.stage(i) == Stage::Dangling)
            .map(|i| (i, 0.0))
            .collect();
        // A press catches a limb that still rolls away. By itself, the bear waits.
        let waits = self.options.is_on("sew_auto");
        for limb in self.lost_limbs() {
            let rests = !waits || {
                let l = limb.bind();
                l.is_frozen() || l.is_afloat() || limb.get_linear_velocity().length() < 0.4
            };
            let far = limb.bind().distance_to(centre);
            if !rests || far > self.sew_reach().max(self.limb_hop_m) {
                continue;
            }
            let at = limb.get_global_position();
            // From its eyes too: a small bump in the ground hides nothing.
            let eyes = centre + Vector3::new(0.0, EYES_M - up, 0.0);
            let sees = |bear: &mut BfBear| {
                bear.surface().is_some_and(|mut rock| {
                    [centre, eyes].into_iter().any(|from| {
                        let hit = rock.cast(to_glam(from), to_glam(at));
                        hit.is_none_or(|h| to_godot(h.point).distance_to(at) < 0.15)
                    })
                })
            };
            if far <= self.sew_reach() || sees(self) {
                near.push((limb.bind().limb(), far));
            }
        }
        near
    }

    /// The limb that a press puts on next, and where it is, for the hint.
    pub fn sew_hint(&self) -> Option<(usize, Vector3)> {
        let busy = self.sew.act.is_some() || self.mode == Mode::Tumble || self.diving;
        if busy || self.view.velocity.length() > 2.5 {
            return None;
        }
        let limb = sew::first(&self.sew.near, self.limbs)?;
        let at = self
            .lost_limbs()
            .into_iter()
            .find(|l| l.bind().limb() == limb)
            .map_or(self.base().get_global_position(), |l| {
                l.get_global_position()
            });
        Some((limb, at))
    }

    /// What the bear does to put a limb on now, for the tests and the films.
    pub fn sew_way(&self) -> Option<&'static str> {
        self.sew.act.as_ref().map(|a| a.way.name())
    }

    fn sew_start(&mut self, limb: usize, place: sew::Place) {
        // A limb on its thread comes off for it.
        if self.seams.stage(limb) == Stage::Dangling {
            self.set_seam(limb, 0.0);
        }
        let found = self
            .lost_limbs()
            .into_iter()
            .find(|l| l.bind().limb() == limb);
        let Some(mut node) = found else {
            return;
        };
        let way = sew::way(limb, self.limbs, place);
        node.bind_mut().carry(true);
        self.event(&format!("sew:{}:{}", Seams::limb_name(limb), way.name()));
        self.sew.wants = 0.0;
        self.sew.hold = 0.0;
        self.sew.act = Some(Act {
            way,
            from: to_affine(&node.get_global_transform()),
            limb: node,
            time: 0.0,
            sewn: false,
            stick_free: !self.sew.pushes,
            off: 0.0,
            yaw: self.yaw_to_player(&way),
        });
        self.show_sew();
    }

    /// Where the bear looks while it sews: to the camera, with the side of the
    /// limb a little nearer. `None`: it stays as it is on a wall, on a rope and on
    /// a slope.
    fn yaw_to_player(&self, way: &Way) -> Option<f32> {
        let turns = self.mode == Mode::Walk && !self.hangs_on_rope();
        let camera = self.base().get_viewport()?.get_camera_3d()?;
        let to = camera.get_global_position() - self.base().get_global_position();
        let side = if way.limb.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        // A bear that lies shows its side. On its back, left is right.
        let aside = match way.stance {
            Stance::OnItsBack => -1.15,
            Stance::Rolls => 1.0,
            _ => 0.6,
        };
        turns.then(|| to.x.atan2(to.z) - side * aside)
    }

    /// One step of the sewing.
    fn sew_on(&mut self, delta: f32, place: Option<sew::Place>) {
        let speed = self.view.velocity.length();
        let loose = self.model.as_ref().and_then(|m| m.bind().loose_limb());
        let Some(act) = &mut self.sew.act else {
            return;
        };
        let (limb, sewn) = (act.way.limb, act.sewn);
        act.time += delta;
        act.off = if place.is_some() {
            0.0
        } else {
            act.off + delta
        };
        let part = act.time / act.way.seconds();
        if let Some(yaw) = act.yaw {
            let most = TURNS * delta;
            self.yaw += crate::motion::angle_difference(self.yaw, yaw).clamp(-most, most);
        }
        if !sewn {
            if !act.limb.is_instance_valid() || self.seams.stage(limb) != Stage::Detached {
                // Something else gave the limb back.
                self.sew_end();
                return;
            }
            let pushed = speed > PUSHED_MS && !self.hangs_on_rope();
            if act_is_off(self.sew.act.as_ref()) || pushed {
                self.sew_stop("pushed");
                return;
            }
            if let (Some(at), Some(act)) = (loose, &mut self.sew.act) {
                act.limb.set_global_transform(at);
            }
        }
        if !sewn && part >= sew::SEWN {
            if let Some(act) = &mut self.sew.act {
                act.sewn = true;
            }
            self.event(&format!("limb_sewn:{}", Seams::limb_name(limb)));
            if let Some(change) = self.seams.mend(limb) {
                self.seam_changed(change);
            }
            if let Some(model) = &mut self.model {
                model.bind_mut().set_sewn(limb, true);
            }
            self.puff(limb, 6);
        }
        if part >= 1.0 {
            self.sew_end();
            // A button that stays down goes on with the next limb.
            if self.sew.button_was_down {
                self.sew.near = self.limbs_in_reach();
                self.sew.wants = WAITS_S;
            }
            return;
        }
        self.show_sew();
    }

    fn show_sew(&mut self) {
        let view = self.sew.act.as_ref().map(|a| SewView {
            way: a.way,
            part: a.time / a.way.seconds(),
            from: a.from,
        });
        if let Some(model) = &mut self.model {
            model.bind_mut().set_sew(view);
        }
    }

    /// The bear stops before the limb is on, and the limb falls down beside it.
    pub(super) fn sew_stop(&mut self, why: &str) {
        let Some(act) = &mut self.sew.act else {
            return;
        };
        if !act.sewn && act.limb.is_instance_valid() {
            act.limb.bind_mut().carry(false);
            self.event(&format!("sew_stopped:{why}"));
        }
        self.sew_end();
    }

    fn sew_end(&mut self) {
        self.sew.act = None;
        self.sew.hold = 0.0;
        self.sew.wait = 0;
        self.sew.near.clear();
        self.show_sew();
    }
}

fn act_is_off(act: Option<&Act>) -> bool {
    act.is_some_and(|a| a.off > OFF_S)
}

//! The bear leaves its rope and its spike behind, and comes back to it
//! (`plan/rope.md`, "Leave it behind"). How the rope falls and lies is in
//! `rope_left.rs`.
//!
//! - The button that puts a limb back on, held on the ground: the bear unties the
//!   rope. It stays with its spike, and there is no throw until the bear has it
//!   again.
//! - The same button at the rope ties it on again.
//! - Up or down at the rope, or a jump at it: the bear holds it with its paws and
//!   climbs. It stays when the bear steps off.
//! - The throw button, held: the rope comes back, from anywhere. Thus a bear never
//!   stays in a place that it can't leave without its rope.

use super::*;
use crate::button_hint::Hint;
use crate::rope_left::LeftRope;

/// The player holds the button for so long to leave the rope, in seconds.
const UNTIES_S: f32 = 0.7;
/// The paws work at the knot for so long when the bear ties it on.
const TIES_S: f32 = 0.5;
/// The player holds the throw for so long to get the rope back.
const CALLS_S: f32 = 1.0;
/// The bear on the ground takes the rope from this far away, in metres, and a
/// bear in the air that jumps at it.
pub(super) const AT_ROPE_M: f32 = 0.9;
/// A bear on the ground that holds the rope lets go of it after this time.
const STEPS_OFF_S: f32 = 0.25;
/// The hint that the rope can stay comes when the bear stands for so long.
const STANDS_S: f32 = 0.8;
/// The sign at the rope stays for so long after a press of the throw.
const SHOWS_S: f32 = 3.0;
/// The rope falls on only while the bear is this near: farther away, its rock can
/// be gone.
const ROCK_IS_THERE_M: f32 = 25.0;

/// The buttons and the times of a rope that stays.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct LeftKit {
    button_was_down: bool,
    /// The bear unties the rope since so long. `None`: this press does not.
    unties: Option<f32>,
    /// The player holds the throw since so long.
    calls: f32,
    /// The sign at the rope shows for this time.
    shows: f32,
    stands: f32,
    /// The bear ties the rope on for so long still.
    ties: f32,
    /// The bear let go in the air: it falls on past its rope, and takes it again only
    /// if the player says so.
    pub(super) let_go: bool,
    /// The time on the ground with the rope in the paws.
    on_ground: f32,
}

impl BfBear {
    /// The rope stays in the world: the bear does not wear it.
    pub(super) fn rope_stays(&self) -> bool {
        matches!(&self.rope.rope, Rope::Planted(planted) if planted.left.is_some())
    }

    /// The rope lies in the world, and the bear does not hold it.
    pub(super) fn rope_lies(&self) -> bool {
        self.rope_stays() && !self.rope_on_bear()
    }

    fn rope_on_bear(&self) -> bool {
        matches!(&self.rope.rope, Rope::Planted(planted) if planted.on_bear)
    }

    /// The buttons of a rope that stays. `place` is where the bear is.
    pub(super) fn left_buttons(&mut self, delta: f32, input: RopeInput, place: Place) {
        let (down, sews) = self.paw_button();
        let was_down = std::mem::replace(&mut self.rope.left.button_was_down, down);
        // A lost limb at the bear comes first.
        let pressed = down && !was_down && !sews;
        let stands = place == Place::Ground
            && self.last_wish == Vector2::ZERO
            && self.view.velocity.length() < 0.6;
        let kit = &mut self.rope.left;
        kit.shows = (kit.shows - delta).max(0.0);
        kit.ties = (kit.ties - delta).max(0.0);
        kit.stands = if stands { kit.stands + delta } else { 0.0 };
        if self.rope_lies() {
            self.rope.left.unties = None;
            if input.throw || input.aim || input.button {
                self.rope.left.shows = SHOWS_S;
            }
            self.rope.left.calls = if input.throw {
                self.rope.left.calls + delta
            } else {
                0.0
            };
            if self.rope.left.calls >= CALLS_S {
                self.rope.left = LeftKit::default();
                self.rope.rope = Rope::Coiled;
                self.event("rope_called");
                self.rope_event(RopeEvent::Back, 0.0);
            } else if pressed && place == Place::Ground && self.take_left(AT_ROPE_M, false) {
                if let Rope::Planted(planted) = &mut self.rope.rope {
                    planted.left = None;
                }
                self.rope.left.ties = TIES_S;
                self.event("rope_tied");
            }
            return;
        }
        self.rope.left.calls = 0.0;
        let can = self.can_leave_rope();
        if pressed && stands && can {
            self.rope.left.unties = Some(0.0);
        }
        if !(down && stands && can) {
            self.rope.left.unties = None;
        }
        if let Some(time) = &mut self.rope.left.unties {
            *time += delta;
            if *time >= UNTIES_S {
                self.rope.left.unties = None;
                self.leave_rope_here(delta);
            }
        }
    }

    /// The bear has its rope on it, and the spike is in a surface.
    fn can_leave_rope(&self) -> bool {
        let tied = matches!(&self.rope.rope, Rope::Planted(planted)
            if planted.on_bear && !planted.hanging && planted.left.is_none());
        tied && self.rope.yanks.is_none() && !self.rope.trigger.held()
    }

    /// The drawn way of the rope from the spike to the knot at the belly.
    fn way_to_knot(&mut self) -> Vec<Vec3> {
        let body = self.middle();
        let mut rock = self.drawn_rock();
        let Rope::Planted(planted) = &self.rope.rope else {
            return Vec::new();
        };
        let mut way = match &mut rock {
            Some(rock) => self.rope.laid.lay(rock, planted, body, false).0,
            None => planted.line.pins().collect(),
        };
        way.push(self.knot());
        way
    }

    fn knot(&self) -> Vec3 {
        let over = self.rope_over_bear(to_godot(self.middle() + Vec3::Y));
        over.last().map_or(self.middle(), |k| to_glam(*k))
    }

    /// The knot is open: the rope falls down, or over an edge that is right there.
    fn leave_rope_here(&mut self, delta: f32) {
        let p = self.rope.p;
        let body = self.middle();
        let way = self.way_to_knot();
        let feet = to_glam(self.base().get_global_position());
        let ahead = Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos());
        let side = ahead.cross(Vec3::Y) * if self.rope.arm == 0 { -1.0 } else { 1.0 };
        let slope = p.max_slope;
        let wall_p = self.rope.wall_p.unwrap_or_default();
        let edge = self.surface().and_then(|mut rock| {
            find_edge(
                &mut rock,
                feet,
                [ahead, side, -side, -ahead],
                slope,
                &wall_p,
            )
        });
        let Rope::Planted(planted) = &mut self.rope.rope else {
            return;
        };
        // At the foot of a wall with the spike above, the rope hangs already.
        let hangs = planted.line.pin().y > body.y + 0.5;
        let over = edge.filter(|_| !hangs).map(|e| e.out);
        planted.leave(LeftRope::falls_from(&way, side, over, delta, &p));
        self.rope.cord = None;
        self.rope.strain = 0.0;
        self.event(if over.is_some() {
            "rope_left:over_edge"
        } else {
            "rope_left"
        });
    }

    /// The bear takes the rope that lies or hangs here. `hangs`: only if it comes
    /// from above. Tells if the bear has it now.
    pub(super) fn take_left(&mut self, reach: f32, hangs: bool) -> bool {
        let p = self.rope.p;
        let body = self.middle();
        let Some(mut rock) = self.surface() else {
            return false;
        };
        let Rope::Planted(planted) = &mut self.rope.rope else {
            return false;
        };
        planted.take_left(&mut rock, body, reach, hangs, &p)
    }

    /// The bear lets go of its rope in the air. A rope that stays falls back to its
    /// place. The other one hangs down, and comes along if the bear goes away.
    pub(super) fn rope_falls(&mut self) {
        let p = self.rope.p;
        if self.rope_stays() {
            let way = self.way_to_knot();
            if let Rope::Planted(planted) = &mut self.rope.rope {
                planted.drop_left(&way, &p);
            }
            self.rope.left.on_ground = 0.0;
            self.rope.left.let_go = true;
        } else if let Some(mut surface) = self.surface() {
            self.rope.rope.let_go(&mut surface, &p);
        }
    }

    /// The end of a step: the rope in the world falls and comes to rest, and the
    /// part below the paws hangs.
    pub(super) fn left_step(&mut self, delta: f32, body: Vec3, on_floor: bool) {
        if !self.rope_stays() {
            return;
        }
        let p = self.rope.p;
        if self.rope_on_bear() {
            let stands = on_floor && self.mode == Mode::Walk && !self.rope.rope.hangs();
            let kit = &mut self.rope.left;
            kit.on_ground = if stands { kit.on_ground + delta } else { 0.0 };
            if kit.on_ground > STEPS_OFF_S {
                self.rope_falls();
                self.event("rope_steps_off");
            }
        } else if let Rope::Planted(planted) = &self.rope.rope {
            if planted.left.as_ref().is_some_and(LeftRope::rests) {
                return;
            }
        }
        let knot = self.knot();
        let mut rock = self.drawn_rock();
        let Rope::Planted(planted) = &mut self.rope.rope else {
            return;
        };
        let (held, out) = (planted.on_bear, planted.line.out());
        let Some(left) = &mut planted.left else {
            return;
        };
        match &mut rock {
            Some(rock) if held => left.hangs(rock, knot, out, delta, &p),
            Some(rock) if left.near(body).far < ROCK_IS_THERE_M => left.step(rock, delta),
            _ => left.stop(),
        }
    }

    /// The paws are at the knot now.
    pub(super) fn at_knot(&self) -> bool {
        self.rope.left.unties.is_some() || self.rope.left.ties > 0.0
    }

    /// What the player can do with the rope now, and where the sign is.
    pub fn rope_hint(&self) -> Option<(Hint, Vector3)> {
        let Rope::Planted(planted) = &self.rope.rope else {
            return None;
        };
        let feet = self.base().get_global_position();
        let over_head = feet + Vector3::new(0.0, 0.5, 0.0);
        let on_ground = self.rope_place() == Place::Ground && self.mode == Mode::Walk;
        let Some(left) = &planted.left else {
            let shows = self.rope.left.stands > STANDS_S || self.rope.left.unties.is_some();
            let part = self.rope.left.unties.map_or(0.0, |time| time / UNTIES_S);
            return (shows && self.can_leave_rope()).then_some((Hint::LeaveRope(part), over_head));
        };
        if planted.on_bear {
            return None;
        }
        let body = self.middle();
        let near = left.near(body);
        if on_ground && near.far <= AT_ROPE_M {
            let hangs = left.points()[0].y > body.y + 0.5;
            return Some((Hint::TakeRope { hangs }, over_head));
        }
        if self.rope.left.shows <= 0.0 {
            return None;
        }
        let part = (self.rope.left.calls / CALLS_S).min(1.0);
        let at = left.points()[0];
        let far = at.distance(body);
        Some((Hint::RopeAway { far, part }, to_godot(at)))
    }

    /// The way from the bear to the rope that it left, in the plane, for the films.
    pub fn way_to_rope(&self) -> Option<Vector2> {
        let Rope::Planted(planted) = &self.rope.rope else {
            return None;
        };
        let body = self.middle();
        let to = planted.left.as_ref()?.near(body).at - body;
        Some(Vector2::new(to.x, to.z))
    }

    /// Where the rope is while it stays, for the tests and the films.
    pub fn left_rope(&self) -> Option<&'static str> {
        self.rope_stays().then_some(if self.rope_lies() {
            "rope_lies"
        } else {
            "rope_in_paws"
        })
    }
}

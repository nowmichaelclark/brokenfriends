//! The rope with a spike, with no Godot types. Unit tests cover this
//! module. `plan/rope.md` is the spec.
//!
//! The spike holds in a surface. The rope goes from the spike to the
//! belly of the bear. The rope is not a chain of bodies: it is one
//! distance to its last bend (hub wiki, `Lab/A rope with a spike`). It
//! gets a bend where the line to the bear meets rock, and it loses the
//! bend when the line is free again.
//!
//! The body at the end of the rope is only a place and a velocity.
//! Thus a different thing can hang on that end later.

use crate::climb::{Hit, Surface};
use crate::limbs::LimbSet;
use crate::rope_left::LeftRope;
use glam::{Vec2, Vec3};

/// The most bends in one rope.
const MAX_BENDS: usize = 24;
/// The rope is tight when the body is this near to its end, in metres.
const TIGHT: f32 = 0.002;
/// The body can be this far past the end of the rope, in metres.
const SLIP: f32 = 0.05;
/// The same for a rope whose bend slips.
const TIGHT_AT_A_BEND: f32 = 0.02;

/// The tuning values of the rope. The bear copies them from its
/// exported fields. Lengths are in metres, times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RopeParams {
    /// The length of the rope.
    pub length: f32,
    /// The least rope between the spike (or the last bend) and the body.
    pub shortest: f32,
    /// A bear in the free air pulls itself up to this distance from the spike.
    /// At a wall, it goes on to `shortest`, to get over the top.
    pub close: f32,
    /// How far the paws reach to plant the spike by hand.
    pub hand_reach: f32,
    /// On rock this far from its spike, a press of the button takes the spike
    /// along: it comes back, and the bear plants it where it is. 0: a press only
    /// pulls it back.
    pub replant_far: f32,
    /// A tired bear that comes off the rock hangs on its rope and pants until it
    /// has this much strength (0 to 1). 0: it does not.
    pub pants_until: f32,
    /// The speed of a thrown spike in m/s.
    pub throw_speed: f32,
    /// The speed of a spike that comes back in m/s.
    pub return_speed: f32,
    /// The time that the bear pulls before the spike comes out, in seconds.
    pub yank: f32,
    /// The bear can fall on while the spike flies. The rope then gives this
    /// much more than its length, in metres. Farther away, it does not hold.
    pub spare: f32,
    /// How far the game looks around the aim for a good place, in radians.
    pub aim_help: f32,
    /// A throw in the air with no aim goes this far up over the way of the
    /// bear, in radians.
    pub swing_aim: f32,
    /// The player holds the button this long to aim.
    pub hold_to_aim: f32,
    /// On the water surface, a throw goes this part of the length.
    pub water_throw_part: f32,
    /// With this grip or less, the spike does not hold.
    pub no_hold_grip: f32,
    /// With this grip or more, the spike holds for ever.
    pub firm_hold_grip: f32,
    /// Just below `firm_hold_grip`, the spike holds a load this long.
    pub loose_hold_seconds: f32,
    /// The rope catches a bear that falls this far below its last step.
    pub catch_drop: f32,
    /// The rope does not catch a bear with ground this near below it.
    pub catch_clearance: f32,
    /// Ground is a place to stand up to this slope, in radians.
    pub max_slope: f32,
    /// The speed up the rope in m/s.
    pub up_speed: f32,
    /// The speed down the rope in m/s.
    pub down_speed: f32,
    /// With the run button: up is this many times as fast, and down in the free
    /// air goes at this speed.
    pub hurry_up: f32,
    pub hurry_down: f32,
    /// A full stamina lasts this long on the way up the rope.
    pub up_stamina_seconds: f32,
    /// A bear that hangs still fills its stamina in this time. 0: the
    /// stamina does not come back on the rope.
    pub rest_seconds: f32,
    /// How fast the speed up and down the rope changes, in m/s each second.
    pub reel_accel: f32,
    /// The bear pulls itself up at this speed, so that its swing goes over
    /// the ground and not into it. In m/s.
    pub lift_speed: f32,
    /// The middle of the bear stays this far over the ground at the lowest
    /// place of a swing.
    pub lift_clear: f32,
    /// On a slope, one swing pulls the bear up by this part of its rope.
    pub skim_part: f32,
    /// The speed of a kick off a wall in m/s.
    pub kick_speed: f32,
    /// The feet of a bear on the rope take a wall up to this speed, in m/s.
    /// Faster, the bear tumbles.
    pub wall_speed: f32,
    /// The same for a bear whose player does not push the stick to the wall.
    pub slack_speed: f32,
    /// A rope that takes away at most this speed at once costs nothing, in
    /// m/s.
    pub soft_catch: f32,
    /// A rope that takes away this speed at once pulls out of the paws, in m/s.
    pub grip_speed: f32,
    /// The stamina for each m/s over `soft_catch` (1 is all of it).
    pub catch_stamina: f32,
    /// A leap off the rope adds a jump of this height.
    pub leap_height: f32,
    /// The gravity in m/s each second.
    pub gravity: f32,
    /// The push of the stick on a swing in m/s each second.
    pub push: f32,
    /// How fast a swing loses speed, in 1/s.
    pub drag: f32,
    /// The highest speed on the rope in m/s.
    pub max_speed: f32,
    /// The rope stays this far away from the rock at a bend.
    pub skin: f32,
    /// How stiff the rope is: a rope of 1 m swings on its stretch with this
    /// many radians each second, and a longer one slower. 0: it does not
    /// stretch.
    pub stiff: f32,
    /// How much of a bounce goes in the first one (1: there is no bounce).
    pub stretch_damping: f32,
    /// A bend slips along the rock if the pull to the side is more than this
    /// part of the push into the rock. 0: a bend stays where it is.
    pub bend_friction: f32,
}

impl Default for RopeParams {
    fn default() -> Self {
        Self {
            length: 15.0,
            shortest: 0.3,
            close: 0.6,
            replant_far: 2.0,
            pants_until: 0.5,
            hand_reach: 0.35,
            throw_speed: 40.0,
            return_speed: 60.0,
            yank: 0.0,
            spare: f32::INFINITY,
            aim_help: 15f32.to_radians(),
            swing_aim: 50f32.to_radians(),
            hold_to_aim: 0.18,
            water_throw_part: 0.5,
            no_hold_grip: 0.2,
            firm_hold_grip: 0.6,
            loose_hold_seconds: 20.0,
            catch_drop: 0.3,
            catch_clearance: 1.0,
            max_slope: 50f32.to_radians(),
            up_speed: 1.1,
            down_speed: 1.6,
            hurry_up: 1.6,
            hurry_down: 3.4,
            up_stamina_seconds: 40.0,
            rest_seconds: 8.0,
            reel_accel: 6.0,
            lift_speed: 5.0,
            lift_clear: 0.6,
            skim_part: 0.35,
            kick_speed: 2.6,
            wall_speed: 12.0,
            slack_speed: 8.0,
            soft_catch: 5.0,
            grip_speed: 17.0,
            catch_stamina: 0.06,
            leap_height: 0.35,
            gravity: 14.0,
            push: 3.0,
            drag: 0.03,
            max_speed: 16.0,
            skin: 0.03,
            stiff: 22.0,
            stretch_damping: 0.6,
            bend_friction: 0.3,
        }
    }
}

/// What a limb set can do with the rope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RopeProfile {
    /// The bear can plant the spike by hand and pull it back.
    pub can_plant: bool,
    /// The throw goes this part of the length. 0: no throw.
    pub throw_part: f32,
    /// The speed up the rope is multiplied by this value. 0: no way up.
    pub up_part: f32,
    /// The speed down the rope is multiplied by this value.
    pub down_part: f32,
    /// The stamina use on the way up is multiplied by this value.
    pub stamina_factor: f32,
    /// The push of a swing is multiplied by this value.
    pub push_part: f32,
}

/// Gives what a limb set can do with the rope. The arms plant, throw
/// and climb. The legs swing. The rope is tied around the belly, so a
/// bear with no limbs still hangs on it.
pub fn rope_profile(limbs: LimbSet) -> RopeProfile {
    let (throw_part, up_part, down_part, stamina_factor) = match limbs.arms() {
        2 => (1.0, 1.0, 1.0, 1.0),
        1 => (0.6, 0.5, 0.7, 1.6),
        _ => (0.0, 0.0, 0.5, 1.0),
    };
    RopeProfile {
        can_plant: limbs.arms() > 0,
        throw_part,
        up_part,
        down_part,
        stamina_factor,
        push_part: [0.4, 0.7, 1.0][limbs.legs()],
    }
}

/// Where the bear is when the player pushes the rope button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Ground,
    Wall,
    Air,
    /// The bear hangs on the rope.
    Rope,
    /// The bear floats on the water.
    Water,
    /// The bear is below the surface of the water.
    UnderWater,
}

/// What the rope button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Plant the spike by hand in the surface that the bear stands on
    /// or holds.
    Plant,
    /// Throw the spike at a place that is at most this far away
    /// (`throw_range`).
    Throw,
    /// The spike comes out and comes back to the bear. A bear that
    /// hangs on the rope falls, and keeps its speed.
    PullBack,
    /// Nothing happens.
    Nothing,
}

/// Gives what the rope button does. `aimed` is true if the player held
/// the button to aim, and false for a short press.
pub fn button(rope: &Rope, place: Place, aimed: bool, can: &RopeProfile) -> Act {
    match rope {
        Rope::Flying { .. } | Rope::Returning { .. } => Act::Nothing,
        // A bear with no arms can still pull back the rope on its belly.
        Rope::Planted { .. } => Act::PullBack,
        Rope::Coiled if !can.can_plant => Act::Nothing,
        Rope::Coiled => match (place, aimed) {
            // In the water, a throw needs air.
            (Place::UnderWater, true) => Act::Nothing,
            // In the air, nothing is near enough to plant by hand.
            (Place::Air | Place::Water, _) | (_, true) => Act::Throw,
            _ => Act::Plant,
        },
    }
}

/// Gives how far the bear can throw the spike, in metres.
pub fn throw_range(place: Place, can: &RopeProfile, p: &RopeParams) -> f32 {
    let part = match place {
        Place::Water => p.water_throw_part,
        Place::UnderWater => 0.0,
        _ => 1.0,
    };
    p.length * can.throw_part * part
}

/// How well a surface holds the spike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hold {
    /// The spike does not go in, or it comes out at once.
    None,
    /// The spike works loose. It holds a load for this many seconds.
    Loose(f32),
    /// The spike holds for ever.
    Firm,
}

/// Gives how well a surface with this grip holds the spike.
pub fn hold_of(grip: f32, p: &RopeParams) -> Hold {
    if grip >= p.firm_hold_grip {
        Hold::Firm
    } else if grip <= p.no_hold_grip {
        Hold::None
    } else {
        let part = (grip - p.no_hold_grip) / (p.firm_hold_grip - p.no_hold_grip);
        Hold::Loose(p.loose_hold_seconds * part)
    }
}

/// A place where the rope goes around a corner.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bend {
    at: Vec3,
    /// The way out of the rock there.
    out: Vec3,
    /// The way along the edge that the rope goes over. Zero on a round rock.
    edge: Vec3,
    /// The rope between this bend and the one before it.
    rope: f32,
}

/// The rope from the spike to a body.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The end of the rope at the spike, a little outside the rock.
    spike: Vec3,
    bends: Vec<Bend>,
    /// The rope between the spike and the body, with all bends.
    out: f32,
    /// How far the rope is stretched after it caught the body, in metres, and
    /// how fast that changes, in m/s.
    stretch: f32,
    stretches: f32,
    /// The time that is left of `BOUNCES_S`.
    bounces: f32,
}

/// A rope that takes away less speed than this does not stretch, in m/s.
const STRETCH_FROM: f32 = 1.5;
/// After a catch, the bear takes no rope in for this time: it bounces on the
/// stretch and does not end higher, in seconds.
const BOUNCES_S: f32 = 0.8;
/// The most that a rope stretches, as a part of its free length, and in metres.
const MOST_STRETCH: (f32, f32) = (0.1, 0.12);
/// A bend slips at most this fast, in m/s.
const SLIPS_MS: f32 = 2.0;
/// Bends nearer to each other than this slip as one, in metres.
const CLOSE_BENDS_M: f32 = 0.2;

/// How far above its spike a bear may let go of a wall and still hang from it,
/// in m. From higher up, it falls into the rope.
const REST_REACH: f32 = 0.6;

/// How much strength a bear that hangs from its rope wants before it takes the
/// wall again with the stick still held to the wall. A bear that let go because
/// the player said so waits for a new push of the stick.
pub fn rest_until(stamina: f32, players_wish: bool) -> f32 {
    if players_wish {
        f32::INFINITY
    } else {
        (stamina + 0.15).clamp(0.6, 1.0)
    }
}

/// Tells if a bear that comes off the rock with this much strength is too tired
/// to go on: it pants first.
pub fn needs_breath(stamina: f32, p: &RopeParams) -> bool {
    stamina < 0.7 * p.pants_until
}

/// How long the bear pulls at the end of its rope, in seconds. It counts on
/// through the short swings and leaps between two pulls.
pub fn strain(before: f32, pulls: bool, dt: f32) -> f32 {
    (before + if pulls { dt } else { -0.3 * dt }).max(0.0)
}

/// How fast a bear that hangs right at its spike loses the speed of a swing,
/// in 1/s.
const CLOSE_DRAG: f32 = 5.0;

/// How near to the spike the bear hangs: 1 at `close`, and 0 from two times
/// that on.
fn near_spike(long: f32, p: &RopeParams) -> f32 {
    (2.0 - long / p.close.max(0.1)).clamp(0.0, 1.0)
}

/// The result of one step on the rope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    /// The velocity that takes the body to its new place in this step.
    pub travel: Vec3,
    /// The velocity after the step, if the body hit nothing.
    pub after: Vec3,
    /// The rope pulls at the body.
    pub tight: bool,
    /// The speed that the rope took away when it got tight, in m/s.
    pub jerk: f32,
}

impl Line {
    /// A rope from a spike in `hit` to a body at `body`.
    pub fn new(hit: &Hit, body: Vec3, p: &RopeParams) -> Line {
        let mut line = Line {
            spike: hit.point + hit.normal * p.skin,
            bends: Vec::new(),
            out: 0.0,
            stretch: 0.0,
            stretches: 0.0,
            bounces: 0.0,
        };
        line.follow(body, p);
        line
    }

    /// The last fixed place of the rope: the last bend, or the spike.
    pub fn pin(&self) -> Vec3 {
        self.bends.last().map_or(self.spike, |b| b.at)
    }

    /// The rope between the spike and the last bend.
    fn used(&self) -> f32 {
        self.bends.iter().map(|b| b.rope).sum()
    }

    /// The rope between the last bend and the body.
    pub fn free(&self) -> f32 {
        self.out - self.used()
    }

    /// The rope that is out between the spike and the body.
    pub fn out(&self) -> f32 {
        self.out
    }

    /// The fixed places of the rope, from the spike to the last bend.
    pub fn pins(&self) -> impl Iterator<Item = Vec3> + '_ {
        std::iter::once(self.spike).chain(self.bends.iter().map(|b| b.at))
    }

    /// The way out of the rock at each bend, from the first one on.
    pub fn outs(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.bends.iter().map(|b| b.out)
    }

    /// The bear pays out the rope or takes it in, so that it is just
    /// tight. This occurs while the bear walks, climbs a wall or jumps.
    pub fn follow(&mut self, body: Vec3, p: &RopeParams) {
        let used = self.used();
        let free = self.pin().distance(body).max(p.shortest);
        self.out = (used + free).min(p.length.max(used + p.shortest));
        (self.stretch, self.stretches) = (0.0, 0.0);
    }

    /// Gives the velocity of a bear that walks, climbs or swims with the
    /// rope on it. At the end of the rope, the part that leads away is
    /// gone. The bear can still go around the pin.
    pub fn tether(&self, body: Vec3, velocity: Vec3, dt: f32, p: &RopeParams) -> Vec3 {
        let free = (p.length - self.used()).max(p.shortest);
        let next = body + velocity * dt;
        let away = next - self.pin();
        let far = away.length();
        if far <= free {
            return velocity;
        }
        let out = away / far;
        velocity - out * velocity.dot(out).max(0.0)
    }

    /// One step of a body that hangs on the rope. `reel` is the speed
    /// up the rope in m/s (negative is down). `push` is an acceleration,
    /// from the stick or from a waterfall. The gravity comes on top.
    ///
    /// The height of the swing sets its speed, thus a swing loses speed
    /// only through `drag`.
    pub fn swing(
        &mut self,
        body: Vec3,
        velocity: Vec3,
        reel: f32,
        push: Vec3,
        dt: f32,
        p: &RopeParams,
    ) -> Swing {
        let dt = dt.max(1e-4);
        let pin = self.pin();
        let used = self.used();
        let arm = body - pin;
        let far = arm.length();
        let dir = arm.normalize_or(-Vec3::Y);
        // A rock can hold the body back while the rope gets shorter.
        // Then the rope slips, so it does not shoot the body away later.
        let rope = self.free().max(far - self.stretch - SLIP);
        // More rope than there is does not come out.
        let most = (p.length - used).max(rope);
        let mut next = (rope - reel * dt).clamp(p.shortest.min(rope), most);
        if reel < 0.0 {
            // The rope runs out only as the bear pulls at it. Loose rope would let
            // the bear fall into it.
            let pulled = (far - self.stretch - reel * dt).max(rope);
            next = next.min(pulled);
        }
        self.out = used + next;
        let radial = velocity.dot(dir);
        let old = rope + self.stretch;
        // The rope guides the body if it is tight and the body does not
        // go toward the pin faster than the rope gets shorter.
        let mut jerk: f32 = 0.0;
        // The bend of a stretched rope can move a little under it.
        let near = if self.stretch > 0.0 {
            TIGHT_AT_A_BEND
        } else {
            TIGHT
        };
        let holds = far >= old - near;
        let reels = (next - rope) / dt;
        if holds && p.stiff > 0.0 && radial - reels - self.stretches > STRETCH_FROM {
            // The rope takes the speed over a short way, and not at once.
            jerk = radial - reels - self.stretches;
            self.stretches = radial - reels;
            self.bounces = BOUNCES_S;
        }
        self.bounces = (self.bounces - dt).max(0.0);
        self.relax(next, dt, p);
        let long = next + self.stretch;
        // How fast the end of the rope goes away from the pin.
        let pay_out = (long - old) / dt;
        let guided = holds && radial >= pay_out - 0.05;
        let (from, start) = if guided {
            jerk = jerk.max(radial - pay_out);
            // A shorter rope makes a swing faster, as with a skater who
            // pulls the arms in.
            // Near the spike, the arms cannot do that: the bear would whirl.
            let faster = if long > 1e-3 { far / long } else { 1.0 };
            let faster = faster.powf(1.0 - near_spike(long, p));
            (pin + dir * long, (velocity - dir * radial) * faster)
        } else {
            (body, velocity)
        };

        let pull = push - Vec3::Y * p.gravity;
        let mut place = from + start * dt + pull * (0.5 * dt * dt);
        let mut after = start + pull * dt;
        let arm = place - pin;
        let far = arm.length();
        let mut tight = false;
        if far > long {
            tight = true;
            let out = arm / far;
            place = pin + out * long;
            let away = after.dot(out).max(0.0);
            let mut gives = false;
            after -= out * away;
            if guided {
                let now = after.length_squared();
                let want = start.length_squared() + 2.0 * pull.dot(place - from);
                if now > 0.01 && want > 0.0 {
                    after *= (want / now).sqrt();
                }
            } else {
                jerk = away - pay_out.max(0.0);
                // Only a rope that was loose gives here. One that is stretched
                // already has this fall, and must stop it.
                let loose = self.stretch <= 0.01;
                if p.stiff > 0.0 && loose && jerk > STRETCH_FROM {
                    // From the next step on, the stretch takes this speed.
                    self.stretches = away;
                    self.bounces = BOUNCES_S;
                    gives = true;
                }
            }
            let drag = p.drag + CLOSE_DRAG * near_spike(long, p);
            after = after.clamp_length_max(p.max_speed) * (-drag * dt).exp();
            after += out * if gives { away } else { pay_out };
        } else {
            if guided {
                after += dir * pay_out;
            }
            // The bear takes in a loose rope. Thus it does not fall into
            // the rope later, and a run goes into a swing with no jerk.
            if reel > 0.0 || (reel == 0.0 && self.bounces <= 0.0) {
                self.out = used + far.clamp(p.shortest.min(next), next);
            }
        }
        Swing {
            travel: (place - body) / dt,
            after,
            tight,
            jerk: jerk.max(0.0),
        }
    }

    /// The stretch of the rope goes back, as a spring with a brake. A rope does
    /// not push, so it stops at its own length.
    fn relax(&mut self, long: f32, dt: f32, p: &RopeParams) {
        if p.stiff <= 0.0 || (self.stretch <= 0.0 && self.stretches <= 0.0) {
            (self.stretch, self.stretches) = (0.0, 0.0);
            return;
        }
        let rate = p.stiff / long.max(0.5).sqrt();
        let pull = rate * rate * self.stretch + 2.0 * p.stretch_damping * rate * self.stretches;
        self.stretches -= pull * dt;
        self.stretch += self.stretches * dt;
        let most = most_stretch(long);
        if self.stretch <= 0.0 {
            (self.stretch, self.stretches) = (0.0, 0.0);
        } else if self.stretch > most {
            (self.stretch, self.stretches) = (most, 0.0);
        }
    }

    /// How far the rope is stretched now, in metres.
    #[cfg(test)]
    pub fn stretch(&self) -> f32 {
        self.stretch
    }

    /// The last bend slips along the rock to where the rope is shorter, if the
    /// pull to the side is stronger than the friction. Thus a rope that goes
    /// sideways over an edge goes along with the bear. The bear takes the rope
    /// in that this frees. Bends that are close together, as
    /// at a sharp edge, slip as one. This uses 1 ray cast for each bend that
    /// slips, and 1 for each piece of rope beside them.
    pub fn slip(&mut self, surface: &mut impl Surface, body: Vec3, dt: f32, p: &RopeParams) {
        let end = self.bends.len();
        if p.bend_friction <= 0.0 || end == 0 {
            return;
        }
        let mut first = end - 1;
        while first > 0 && self.bends[first - 1].at.distance(self.bends[first].at) < CLOSE_BENDS_M {
            first -= 1;
        }
        let group = first..end;
        let before = if first > 0 {
            self.bends[first - 1].at
        } else {
            self.spike
        };
        let out: Vec3 = self.bends[group.clone()].iter().map(|b| b.out).sum();
        let out = out.normalize_or(Vec3::Y);
        let pull = (before - self.bends[first].at).normalize_or_zero()
            + (body - self.bends[end - 1].at).normalize_or_zero();
        let into = -pull.dot(out);
        // Only along the edge, or across the rope on a round rock. Over the edge,
        // `wrap` finds the place.
        let edges = self.bends[group.clone()].iter().map(|b| b.edge);
        let edge = edges.max_by(|a, b| a.length().total_cmp(&b.length()));
        let edge = edge
            .filter(|e| *e != Vec3::ZERO)
            .unwrap_or_else(|| out.cross(body - before).normalize_or_zero());
        let across = edge * pull.dot(edge);
        let over = across.length() - p.bend_friction * into.max(0.0);
        if over <= 0.0 {
            return;
        }
        let step = across.normalize_or_zero() * ((6.0 * over).min(SLIPS_MS) * dt);
        let mut places = Vec::with_capacity(group.len());
        for bend in &self.bends[group.clone()] {
            let to = bend.at + step;
            let Some(hit) = surface.cast(to + bend.out * 0.15, to - bend.out * 0.15) else {
                return;
            };
            let at = hit.point + bend.out * p.skin;
            // A step up or down in the rock stops it.
            if at.distance(to) > 0.08 {
                return;
            }
            places.push(at);
        }
        let line: Vec<Vec3> = std::iter::once(before)
            .chain(places.iter().copied())
            .chain([body])
            .collect();
        if line.windows(2).any(|w| surface.cast(w[0], w[1]).is_some()) {
            return;
        }
        let far = self.pin().distance(body);
        let tight = far > self.free() + self.stretch - TIGHT_AT_A_BEND;
        for (i, at) in group.zip(places) {
            self.bends[i].at = at;
            self.bends[i].rope = line[i - first].distance(at);
        }
        if tight {
            // The way got shorter. The paws take that rope in: loose rope here would
            // let the bear fall into it again and again.
            let free = self.pin().distance(body) - self.stretch;
            self.out = self.out.min(self.used() + free.max(p.shortest));
        }
    }

    /// Finds the bends again after the body moved from `from` to `to`.
    /// Do this once in each step. With no bend, a free rope uses 1 ray
    /// cast. Each new bend uses about 12.
    pub fn wrap(&mut self, surface: &mut impl Surface, from: Vec3, to: Vec3, p: &RopeParams) {
        let slack = (self.free() - self.pin().distance(from)).max(0.0);
        let bends = self.bends.len();
        // A bend goes when nothing is between the old and the new line.
        while let Some(bend) = self.bends.last().copied() {
            let n = self.bends.len();
            let before = if n > 1 {
                self.bends[n - 2].at
            } else {
                self.spike
            };
            let clear = [1.0, 0.66, 0.33]
                .iter()
                .all(|t| surface.cast(before, bend.at.lerp(to, *t)).is_none());
            if !clear {
                break;
            }
            self.bends.pop();
        }
        // A bend that goes makes the way shorter. The bear takes that
        // rope in, so it does not fall when the rope slips off a rock.
        if self.bends.len() < bends {
            let straight = self.used() + self.pin().distance(to);
            self.out = self.out.min(straight + slack);
        }
        let mut start = from;
        for _ in 0..4 {
            let pin = self.pin();
            if self.bends.len() >= MAX_BENDS || surface.cast(pin, to).is_none() {
                return;
            }
            // Find the first line that touches the rock. It touches the
            // corner only.
            let mut end = to;
            if surface.cast(pin, start).is_none() {
                for _ in 0..8 {
                    let mid = start.lerp(end, 0.5);
                    if surface.cast(pin, mid).is_none() {
                        start = mid;
                    } else {
                        end = mid;
                    }
                }
            }
            let Some(near) = surface.cast(pin, end) else {
                return;
            };
            let far = exit(surface, &near, end).unwrap_or(near);
            let at = on_rock(surface, pin, start, &near, &far, p.skin);
            let rope = at.distance(pin);
            if rope < p.skin {
                return;
            }
            let out = (near.normal + far.normal).normalize_or(near.normal);
            let edge = near.normal.cross(far.normal);
            let edge = if edge.length() > 0.2 {
                edge.normalize()
            } else {
                Vec3::ZERO
            };
            self.bends.push(Bend {
                at,
                out,
                edge,
                rope,
            });
            // The rope can be a little too short now. The next step of
            // the swing puts the body back on its length.
            self.out = self.out.max(self.used() + p.shortest.min(at.distance(to)));
        }
    }

    /// Looks for a place to stand at the top of the rope: beside a spike
    /// in a floor, or behind the edge that the rope goes over. Gives the
    /// place for the feet. The bear uses it when it is at the end of the
    /// way up (the same move as from a wall to a ledge). `at_wall`: rock
    /// holds the bear a little away from the end.
    pub fn top(
        &self,
        surface: &mut impl Surface,
        body: Vec3,
        at_wall: bool,
        p: &RopeParams,
    ) -> Option<Vec3> {
        if self.free() > p.shortest + if at_wall { 0.35 } else { 0.05 } {
            return None;
        }
        let pin = self.pin();
        let before = self.pins().nth(self.bends.len().saturating_sub(1))?;
        let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
        // The rope comes from the ground behind the edge.
        let behind = flat(before - pin).normalize_or(flat(pin - body).normalize_or_zero());
        for step in [0.12, 0.2, 0.3] {
            let above = pin + behind * step + Vec3::Y * 0.4;
            if let Some(hit) = surface.cast(above, above - Vec3::Y * 0.7) {
                if hit.normal.y >= p.max_slope.cos() {
                    return Some(hit.point);
                }
            }
        }
        None
    }

    /// Gives how fast the bear must pull itself up, so that the lowest place
    /// of its swing is over the ground. 0: the swing is free. A pin that is
    /// itself near the ground does not count (the bear hangs at an edge).
    pub fn lift(&self, surface: &mut impl Surface, p: &RopeParams) -> f32 {
        let pin = self.pin();
        let free = self.free();
        let low = pin - Vec3::Y * (free + p.lift_clear);
        let Some(hit) = surface.cast(pin, low) else {
            return 0.0;
        };
        let high = pin.y - hit.point.y;
        if hit.normal.y < p.max_slope.cos() || high < 3.0 * p.lift_clear {
            return 0.0;
        }
        ((free + p.lift_clear - high) * 4.0).clamp(0.0, p.lift_speed)
    }

    /// Gives how fast the bear must pull itself up, so that it does not touch
    /// the ground on its way just now. This matters on a slope, where the
    /// ground is not below the pin.
    pub fn skim(&self, surface: &mut impl Surface, body: Vec3, v: Vec3, p: &RopeParams) -> f32 {
        let along = (self.pin() - body).normalize_or(Vec3::Y);
        if along.y < 0.3 {
            return 0.0;
        }
        let ahead = v * 0.2 - Vec3::Y * p.lift_clear;
        let Some(hit) = surface.cast(body, body + ahead) else {
            return 0.0;
        };
        if hit.normal.y < p.max_slope.cos() {
            return 0.0;
        }
        let near = 1.0 - hit.point.distance(body) / ahead.length().max(0.01);
        (2.5 * near * p.lift_speed).min(p.lift_speed)
    }

    /// The part of the rope that hangs down after the bear let go: from
    /// the last bend down to the ground or to the end of the rope.
    pub fn loose_end(&self, surface: &mut impl Surface, p: &RopeParams) -> (Vec3, Vec3) {
        let pin = self.pin();
        let end = pin - Vec3::Y * (p.length - self.used()).max(0.0);
        let low = surface.cast(pin, end).map_or(end, |hit| hit.point);
        (pin, low)
    }

    /// The bear takes a loose rope again if it is near enough. Gives
    /// true if it holds the rope.
    pub fn take(&mut self, loose: (Vec3, Vec3), body: Vec3, p: &RopeParams) -> bool {
        let (top, low) = loose;
        let along = low - top;
        let t = (body - top).dot(along) / along.length_squared().max(1e-6);
        let near = top + along * t.clamp(0.0, 1.0);
        if near.distance(body) > p.hand_reach {
            return false;
        }
        self.follow(body, p);
        true
    }
}

/// Finds the place where the line from `near` to `end` comes out of the
/// rock that it goes into at `near`. A second rock behind the first one
/// does not count.
fn exit(surface: &mut impl Surface, near: &Hit, end: Vec3) -> Option<Hit> {
    let far = near.point.distance(end);
    let dir = (end - near.point).normalize_or_zero();
    let mut step: f32 = 0.1;
    loop {
        let back = surface.cast(near.point + dir * step.min(far), near.point);
        if back.is_some() || step >= far {
            return back;
        }
        step *= 1.6;
    }
}

/// Gives the place of a bend: on the rock, not at the corner that its two
/// faces would make in the air. On a round rock, that corner is far out.
/// `clear` is the last place of the body with a free line to `pin`.
fn on_rock(
    surface: &mut impl Surface,
    pin: Vec3,
    clear: Vec3,
    near: &Hit,
    far: &Hit,
    skin: f32,
) -> Vec3 {
    let out = corner(near, far, skin);
    let mid = near.point.lerp(far.point, 0.5);
    let Some(rock) = surface.cast(out, mid - (out - mid) * 0.2) else {
        return out;
    };
    let low = rock.point + rock.normal * skin;
    // The lowest place that the rope reaches from both sides.
    for part in [0.0, 0.15, 0.4] {
        let at = low.lerp(out, part);
        if surface.cast(pin, at).is_none() && surface.cast(at, clear).is_none() {
            return at;
        }
    }
    out
}

/// Gives the place of a bend from the two places where a line goes into
/// the rock and out of it: outside the surfaces at both places.
fn corner(near: &Hit, far: &Hit, skin: f32) -> Vec3 {
    let mid = near.point.lerp(far.point, 0.5);
    let out = (near.normal + far.normal).normalize_or(near.normal);
    let mut lift: f32 = 0.0;
    for hit in [near, far] {
        let slope = out.dot(hit.normal);
        if slope > 0.1 {
            lift = lift.max((hit.point - mid).dot(hit.normal) / slope);
        }
    }
    mid + out * (lift + skin)
}

/// The grip of a throw that has no place to go to.
pub const NOTHING: f32 = f32::NEG_INFINITY;

/// The spike and its rope.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Rope {
    /// The bear carries the rope and the spike.
    #[default]
    Coiled,
    /// The spike flies to a place.
    Flying { to: Hit, grip: f32, left: f32 },
    /// The spike is in a surface.
    Planted(Planted),
    /// The spike comes back to the bear.
    Returning { left: f32 },
}

/// A spike in a surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Planted {
    pub hit: Hit,
    pub line: Line,
    /// The seconds that the spike still holds a load, or `None` if it
    /// holds for ever.
    pub holds: Option<f32>,
    /// The rope is on the bear. False after the bear let go of it.
    pub on_bear: bool,
    /// The bear hangs on the rope: the rope does not pay out.
    pub hanging: bool,
    /// The part that hangs down after the bear let go: its top and its end.
    pub loose: Option<(Vec3, Vec3)>,
    /// The rope stays in the world (`rope_left.rs`). With `on_bear`, the bear holds
    /// it only with its paws.
    pub left: Option<LeftRope>,
    /// The height of the bear when it last stood or held a wall.
    last_step_y: f32,
    /// The height of the bear in the last step.
    last_y: f32,
}

/// A thing that occurred in a step, for the sound, the look and the
/// recorder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RopeEvent {
    /// The spike went into the surface.
    Planted,
    /// The spike hit a surface that does not hold it.
    DidNotHold,
    /// The spike hit nothing in reach of the rope.
    Missed,
    /// The rope caught the bear.
    Caught,
    /// The spike came out under the load.
    CameLoose,
    /// The bear has the spike again.
    Back,
}

impl Rope {
    /// Throws the spike at `hit`.
    pub fn throw(&mut self, hit: Hit, grip: f32, body: Vec3, p: &RopeParams) {
        *self = Rope::Flying {
            to: hit,
            grip,
            left: hit.point.distance(body) / p.throw_speed.max(1.0),
        };
    }

    /// Puts the spike in the surface at `hit`.
    pub fn plant(&mut self, hit: Hit, grip: f32, body: Vec3, p: &RopeParams) -> RopeEvent {
        if grip == NOTHING || hit.point.distance(body) > p.length + p.spare {
            *self = Rope::back_from(hit.point.distance(body).min(p.length), p);
            return RopeEvent::Missed;
        }
        let holds = match hold_of(grip, p) {
            Hold::None => {
                *self = Rope::back_from(hit.point.distance(body), p);
                return RopeEvent::DidNotHold;
            }
            Hold::Loose(seconds) => Some(seconds),
            Hold::Firm => None,
        };
        *self = Rope::Planted(Planted {
            hit,
            line: Line::new(&hit, body, p),
            holds,
            on_bear: true,
            hanging: false,
            loose: None,
            left: None,
            last_step_y: body.y,
            last_y: body.y,
        });
        RopeEvent::Planted
    }

    /// The spike comes out and comes back.
    pub fn pull_back(&mut self, p: &RopeParams) {
        if let Rope::Planted(planted) = self {
            *self = Rope::back_from(planted.line.out(), p);
            if let Rope::Returning { left } = self {
                *left += p.yank;
            }
        }
    }

    /// The let-go button (R21): the bear drops off the rope. The spike
    /// and the rope stay, and the end of the rope hangs down.
    pub fn let_go(&mut self, surface: &mut impl Surface, p: &RopeParams) {
        if let Rope::Planted(planted) = self {
            planted.on_bear = false;
            planted.hanging = false;
            planted.loose = Some(planted.line.loose_end(surface, p));
        }
    }

    /// The bear hangs on the rope.
    pub fn hangs(&self) -> bool {
        matches!(self, Rope::Planted(planted) if planted.hanging)
    }

    fn back_from(far: f32, p: &RopeParams) -> Rope {
        Rope::Returning {
            left: far / p.return_speed.max(1.0),
        }
    }

    /// Moves a spike that flies or comes back. `body` is the bear.
    pub fn fly(&mut self, body: Vec3, dt: f32, p: &RopeParams) -> Option<RopeEvent> {
        match self {
            Rope::Flying { to, grip, left } => {
                *left -= dt;
                if *left > 0.0 {
                    return None;
                }
                let (hit, grip) = (*to, *grip);
                Some(self.plant(hit, grip, body, p))
            }
            Rope::Returning { left } => {
                *left -= dt;
                if *left > 0.0 {
                    return None;
                }
                *self = Rope::Coiled;
                Some(RopeEvent::Back)
            }
            // A bear that went too far away gets its loose rope back.
            // The rope is never lost. One that the bear left on purpose stays.
            Rope::Planted(planted) => {
                let stays = planted.left.is_some();
                if !stays && !planted.on_bear && planted.hit.point.distance(body) > 1.5 * p.length {
                    self.pull_back(p);
                }
                None
            }
            Rope::Coiled => None,
        }
    }
}

impl Planted {
    /// One step of a bear that has the rope on it and does not hang.
    /// `firm` is true if the bear stands, holds a wall or floats. The
    /// rope pays out. When the bear falls, the rope stops, and the
    /// bear hangs. A normal jump on the ground does not stop the rope.
    ///
    /// With the spike above the bear, the rope stops at the top of a jump
    /// or a run over an edge. Thus the run goes into the swing.
    pub fn follow(
        &mut self,
        surface: &mut impl Surface,
        body: Vec3,
        firm: bool,
        p: &RopeParams,
    ) -> Option<RopeEvent> {
        let falls = body.y < self.last_y;
        self.last_y = body.y;
        if !self.on_bear || self.hanging {
            return None;
        }
        self.line.follow(body, p);
        if firm {
            self.last_step_y = body.y;
            return None;
        }
        let from_above = self.line.pin().y > body.y + 0.5;
        let fell = falls && (from_above || body.y < self.last_step_y - p.catch_drop);
        let low = body - Vec3::Y * p.catch_clearance;
        // The face of a cliff is not ground to land on.
        let lands = |hit: Hit| hit.normal.y >= p.max_slope.cos();
        if !fell || surface.cast(body, low).is_some_and(lands) {
            return None;
        }
        self.hanging = true;
        Some(RopeEvent::Caught)
    }

    /// The player pushes up or down the rope while the bear does not hang.
    /// The bear takes the rope if the spike is above it. Gives true if it
    /// hangs now.
    pub fn grab(&mut self, body: Vec3) -> bool {
        if self.on_bear && !self.hanging && self.line.pin().y > body.y + 0.3 {
            self.hanging = true;
            return true;
        }
        false
    }

    /// A bear that lets go of the wall below its spike hangs at once: it does
    /// not have to fall first, which it never does on rock that is steep but
    /// not a wall.
    pub fn rest(&mut self, body: Vec3) -> bool {
        if self.on_bear && !self.hanging && self.line.pin().y > body.y - REST_REACH {
            self.hanging = true;
            return true;
        }
        false
    }

    /// How far the spike is below a bear that does not hang on its rope, in
    /// metres. A bend on the way does not count: the rope comes off it in the
    /// fall. 0 if the rope comes from above.
    pub fn below(&self, body: Vec3) -> f32 {
        if self.on_bear && !self.hanging && self.line.pin().y < body.y {
            (body.y - self.hit.point.y).max(0.0)
        } else {
            0.0
        }
    }

    /// How far the bear on the rock is from its spike, in metres. 0 if the spike
    /// is well above it: then the rope still helps.
    pub fn left_behind(&self, body: Vec3) -> f32 {
        let way = self.hit.point - body;
        if self.on_bear && !self.hanging && way.y < 0.5 * way.length() {
            way.length()
        } else {
            0.0
        }
    }

    /// A bear that let go takes the loose rope again if it touches it.
    pub fn take_again(&mut self, body: Vec3, p: &RopeParams) -> bool {
        let Some(loose) = self.loose else {
            return false;
        };
        if self.on_bear || !self.line.take(loose, body, p) {
            return false;
        }
        self.on_bear = true;
        self.loose = None;
        self.last_step_y = body.y;
        true
    }

    /// The bear unties the rope, and it stays here with its spike.
    pub fn leave(&mut self, rope: LeftRope) {
        self.left = Some(rope);
        self.on_bear = false;
        self.hanging = false;
        self.loose = None;
    }

    /// The bear takes a rope that stays into its paws, if it is at most `reach`
    /// away. `hangs`: only if the rope comes from above it.
    pub fn take_left(
        &mut self,
        surface: &mut impl Surface,
        body: Vec3,
        reach: f32,
        hangs: bool,
        p: &RopeParams,
    ) -> bool {
        let Some(left) = self.left.as_ref().filter(|_| !self.on_bear) else {
            return false;
        };
        let Some(near) = left.hold_at(body, reach) else {
            return false;
        };
        let mut left = left.clone();
        let line = left.take(surface, &self.hit, near, body, p);
        if hangs && line.pin().y <= body.y + 0.3 {
            return false;
        }
        self.line = line;
        self.left = Some(left);
        self.on_bear = true;
        self.last_step_y = body.y;
        self.last_y = body.y;
        true
    }

    /// The bear lets go of a rope that stays. `way` goes from the spike to it.
    pub fn drop_left(&mut self, way: &[Vec3], p: &RopeParams) {
        self.on_bear = false;
        self.hanging = false;
        if let Some(left) = &mut self.left {
            left.let_go(way, p);
        }
    }

    /// The load on the spike in this step. In a soft or a slippery
    /// surface, the spike works loose while the rope pulls at it.
    pub fn load(&mut self, tight: bool, dt: f32) -> Option<RopeEvent> {
        let left = self.holds.as_mut()?;
        if !tight {
            return None;
        }
        *left -= dt;
        (*left <= 0.0).then_some(RopeEvent::CameLoose)
    }
}

/// Finds the place that a throw goes to. `aim` is the direction that the
/// player looks at. The place in the middle wins if the spike holds
/// there. If not, the game takes the best place near it. This uses 1 to
/// 17 ray casts, only while the player aims or throws.
pub fn find_target(
    surface: &mut impl Surface,
    from: Vec3,
    aim: Vec3,
    range: f32,
    p: &RopeParams,
) -> Option<Hit> {
    let aim = aim.normalize_or(Vec3::Y);
    let side = aim.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = side.cross(aim);
    let mut best: Option<(f32, Hit)> = None;
    for (ring, count) in [(0.0f32, 1), (0.5, 8), (1.0, 8)] {
        let angle = ring * p.aim_help;
        for i in 0..count {
            let turn = i as f32 * std::f32::consts::TAU / count as f32;
            let off = side * turn.cos() + up * turn.sin();
            let dir = aim * angle.cos() + off * angle.sin();
            let Some(hit) = surface.cast(from, from + dir * range) else {
                continue;
            };
            let hold = hold_of(surface.grip(&hit), p);
            if hold == Hold::None || hit.point.distance(from) < p.shortest {
                continue;
            }
            // A firm hold is better than a loose one. A higher place is
            // a little better, because it lets the bear swing.
            let mut score = ring + if hold == Hold::Firm { 0.0 } else { 0.75 };
            score -= 0.25 * (hit.point.y - from.y) / range.max(0.1);
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((score, hit));
            }
            if ring == 0.0 && hold == Hold::Firm {
                return Some(hit);
            }
        }
    }
    best.map(|(_, hit)| hit)
}

/// The direction of a throw with no aim, for a bear in the air: ahead on its
/// way and up.
pub fn swing_aim(way: Vec2, p: &RopeParams) -> Vec3 {
    let way = way.normalize_or_zero();
    let (up, ahead) = p.swing_aim.sin_cos();
    Vec3::new(way.x * ahead, up, way.y * ahead)
}

/// Finds a low place on the shore for a bear that floats: it is out of the
/// water, ahead on the way of the bear.
pub fn shore_target(
    surface: &mut impl Surface,
    from: Vec3,
    way: Vec2,
    range: f32,
    p: &RopeParams,
) -> Option<Hit> {
    let way = way.normalize_or_zero();
    [0.08f32, 0.2, 0.4].into_iter().find_map(|up| {
        let aim = Vec3::new(way.x, up, way.y);
        find_target(surface, from, aim, range, p).filter(|hit| hit.point.y > from.y + 0.1)
    })
}

/// Gives the place where the bear plants the spike by hand on the ground: a
/// little ahead of its feet, or straight below. `low` is the distance from
/// its middle to its feet.
pub fn ground_place(
    surface: &mut impl Surface,
    body: Vec3,
    facing: Vec2,
    low: f32,
    p: &RopeParams,
) -> Option<Hit> {
    let ahead = Vec3::new(facing.x, 0.0, facing.y).normalize_or_zero();
    let reach = 0.6 * p.hand_reach;
    [ahead * reach, Vec3::ZERO].into_iter().find_map(|to| {
        // Not through a wall that is just ahead.
        let from = match surface.cast(body, body + to) {
            Some(_) => return None,
            None => body + to,
        };
        surface.cast(from, from - Vec3::Y * (low + p.hand_reach))
    })
}

/// The most that a rope of this length stretches, in metres.
fn most_stretch(long: f32) -> f32 {
    MOST_STRETCH.0 * long + MOST_STRETCH.1
}

/// What a rope does that stops a fall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Catch {
    /// The velocity after it.
    pub velocity: Vec3,
    /// The stamina that it costs (0 to 1).
    pub stamina: f32,
    /// The paws do not hold the rope: the bear falls on.
    pub lost: bool,
}

/// The rope took the speed `jerk` away in one step, and `after` is left.
/// `along` is the way up the rope. A part of the fall goes into a swing: to
/// the side that the bear moves to, or to `ahead`. A fast fall costs stamina,
/// and a very fast one pulls the rope out of the paws.
pub fn catch(jerk: f32, after: Vec3, along: Vec3, ahead: Vec3, p: &RopeParams) -> Catch {
    let over = jerk - p.soft_catch;
    if over <= 0.0 {
        return Catch {
            velocity: after,
            stamina: 0.0,
            lost: false,
        };
    }
    if jerk >= p.grip_speed {
        return Catch {
            // The rope burns through the paws and takes half of the speed. The
            // stretch of the rope can still have a part of the fall.
            velocity: after - along * (after.dot(along).min(0.0) + 0.5 * jerk),
            stamina: 1.0,
            lost: true,
        };
    }
    let across = |v: Vec3| v - along * v.dot(along);
    let side = if across(after).length() > 1.0 {
        across(after)
    } else {
        across(ahead)
    };
    Catch {
        velocity: after + side.normalize_or_zero() * (0.45 * over),
        stamina: (over * p.catch_stamina).min(1.0),
        lost: false,
    }
}

/// The highest speed into the rock `normal` that a bear on the rope takes with
/// no tumble. The feet take more if the player pushes the stick to the wall
/// in time (`wish`), and a bear with no legs has no feet for it.
pub fn takes_hit(normal: Vec3, wish: Vec2, legs: usize, p: &RopeParams) -> f32 {
    let to_wall = -(wish.x * normal.x + wish.y * normal.z);
    if to_wall > 0.4 && legs > 0 && normal.y < 0.7 {
        p.wall_speed.max(p.slack_speed)
    } else {
        p.slack_speed
    }
}

/// Gives the new stamina (0 to 1) of a bear that hangs on the rope.
/// The way up uses stamina. A bear that hangs, swings or goes down gets
/// it back in `rest_seconds`.
pub fn stamina_on_rope(
    stamina: f32,
    going_up: bool,
    can: &RopeProfile,
    dt: f32,
    p: &RopeParams,
) -> f32 {
    let change = if going_up {
        -can.stamina_factor / p.up_stamina_seconds.max(0.1)
    } else if p.rest_seconds > 0.0 {
        1.0 / p.rest_seconds
    } else {
        0.0
    };
    (stamina + change * dt).clamp(0.0, 1.0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::climb::{Climb, ClimbParams, Step};

    const DT: f32 = 1.0 / 60.0;

    /// A test world: `depth` gives how deep a place is in the rock
    /// (negative in the air). The grip is the same at all places.
    pub(crate) struct Rock<F: Fn(Vec3) -> f32> {
        depth: F,
        grip: f32,
        casts: usize,
    }

    impl<F: Fn(Vec3) -> f32> Rock<F> {
        pub(crate) fn new(depth: F) -> Self {
            Rock {
                depth,
                grip: 1.0,
                casts: 0,
            }
        }
    }

    impl<F: Fn(Vec3) -> f32> Surface for Rock<F> {
        fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
            self.casts += 1;
            if (self.depth)(from) > 0.0 {
                return None;
            }
            let far = from.distance(to);
            let dir = (to - from).normalize_or_zero();
            let mut t = 0.0;
            // The depth is never more than the true distance, so a step
            // of that size does not go through the rock.
            while t < far {
                let place = from + dir * t;
                let room = -(self.depth)(place);
                if room < 1e-4 {
                    let e = 1e-3;
                    let d = |v: Vec3| (self.depth)(place + v * e) - (self.depth)(place - v * e);
                    let normal = -Vec3::new(d(Vec3::X), d(Vec3::Y), d(Vec3::Z)).normalize();
                    // A ray that leaves the surface does not hit it.
                    if normal.dot(dir) < 0.0 {
                        return Some(Hit {
                            point: place,
                            normal,
                            id: 0,
                        });
                    }
                }
                t += room.max(1e-3);
            }
            None
        }

        fn grip(&mut self, _hit: &Hit) -> f32 {
            self.grip
        }
    }

    fn air(_: Vec3) -> f32 {
        -1.0
    }

    /// Flat ground at y = 0 for x < 0, with an upright face down to
    /// `bottom`. The air is at x > 0.
    fn cliff(bottom: f32) -> impl Fn(Vec3) -> f32 {
        move |v: Vec3| (-v.x).min(-v.y).max(bottom - v.y)
    }

    fn roof_hit(at: Vec3) -> Hit {
        Hit {
            point: at,
            normal: -Vec3::Y,
            id: 0,
        }
    }

    /// Params with no slack at the pin, so that the numbers are exact.
    fn exact() -> RopeParams {
        RopeParams {
            skin: 0.0,
            drag: 0.0,
            stiff: 0.0,
            ..RopeParams::default()
        }
    }

    /// A bear on `long` metres of rope, `degrees` away from straight down.
    fn hanging(long: f32, degrees: f32, p: &RopeParams) -> (Line, Vec3) {
        let a = degrees.to_radians();
        let body = Vec3::new(a.sin(), -a.cos(), 0.0) * long;
        (Line::new(&roof_hit(Vec3::ZERO), body, p), body)
    }

    #[test]
    fn a_swing_keeps_its_length_and_its_height() {
        let p = exact();
        for long in [2.0, 6.0, 15.0] {
            let (mut line, mut body) = hanging(long, 60.0, &p);
            let mut v = Vec3::ZERO;
            let mut top = f32::MIN;
            for i in 0..14 * 60 {
                let s = line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
                body += s.travel * DT;
                v = s.after;
                assert!(body.length() < long * 1.001, "{long} m: {}", body.length());
                if i > 10 * 60 {
                    top = top.max(body.y + long);
                }
            }
            let part = top / (long * 0.5);
            assert!((0.95..1.02).contains(&part), "{long} m: {part}");
        }
    }

    #[test]
    fn drag_makes_a_swing_smaller() {
        let p = RopeParams {
            skin: 0.0,
            ..RopeParams::default()
        };
        let (mut line, mut body) = hanging(6.0, 60.0, &p);
        let mut v = Vec3::ZERO;
        let mut top = f32::MIN;
        for i in 0..14 * 60 {
            let s = line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
            body += s.travel * DT;
            v = s.after;
            if i > 10 * 60 {
                top = top.max(body.y + 6.0);
            }
        }
        assert!((0.6..0.85).contains(&(top / 3.0)), "{}", top / 3.0);
    }

    #[test]
    fn a_small_swing_has_the_time_of_a_pendulum() {
        let p = exact();
        let (mut line, mut body) = hanging(4.0, 5.0, &p);
        let mut v = Vec3::ZERO;
        let mut crossings = Vec::new();
        for i in 0..20 * 60 {
            let s = line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
            let next = body + s.travel * DT;
            if body.x > 0.0 && next.x <= 0.0 {
                crossings.push(i as f32 * DT);
            }
            body = next;
            v = s.after;
        }
        let n = crossings.len() - 1;
        let time = (crossings[n] - crossings[0]) / n as f32;
        let theory = std::f32::consts::TAU * (4.0f32 / 14.0).sqrt();
        assert!((time / theory - 1.0).abs() < 0.02, "{time} s, {theory} s");
    }

    #[test]
    fn a_bear_that_hangs_still_does_not_move() {
        let p = RopeParams::default();
        let (mut line, start) = hanging(5.0, 0.0, &p);
        let (mut body, mut v) = (start, Vec3::ZERO);
        for _ in 0..600 {
            let s = line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
            assert!(s.tight);
            body += s.travel * DT;
            v = s.after;
        }
        assert!(body.distance(start) < 0.05, "{body}");
        assert!(v.length() < 0.01, "{v}");
    }

    #[test]
    fn the_stick_makes_a_swing_from_rest() {
        let p = RopeParams::default();
        let (mut line, mut body) = hanging(6.0, 0.0, &p);
        let mut v = Vec3::new(0.05, 0.0, 0.0);
        let mut widest: f32 = 0.0;
        // The player pushes the way that the bear goes.
        for _ in 0..12 * 60 {
            let push = Vec3::X * p.push * v.x.signum();
            let s = line.swing(body, v, 0.0, push, DT, &p);
            body += s.travel * DT;
            v = s.after;
            widest = widest.max(body.x.atan2(-body.y).to_degrees());
        }
        assert!(widest > 50.0, "{widest} degrees");
    }

    #[test]
    fn a_shorter_rope_makes_a_wider_swing() {
        let p = exact();
        let (mut line, mut body) = hanging(6.0, 30.0, &p);
        let mut v = Vec3::ZERO;
        let mut widest: f32 = 0.0;
        for i in 0..900 {
            let reel = if line.free() > 3.0 { 0.7 } else { 0.0 };
            let s = line.swing(body, v, reel, Vec3::ZERO, DT, &p);
            body += s.travel * DT;
            v = s.after;
            if i > 400 {
                widest = widest.max(body.x.atan2(-body.y).to_degrees().abs());
            }
        }
        // Theory for a slow change: 30 x (6 / 3)^0.75 = 50 degrees.
        assert!((44.0..56.0).contains(&widest), "{widest} degrees");
    }

    #[test]
    fn the_bear_goes_up_and_down_the_rope_at_its_speed() {
        let p = RopeParams::default();
        let (mut line, mut body) = hanging(8.0, 0.0, &p);
        let (mut v, mut now) = (Vec3::ZERO, 0.0f32);
        let mut go = |line: &mut Line, body: &mut Vec3, wanted: f32, seconds: usize| {
            for _ in 0..seconds * 60 {
                let step = p.reel_accel * DT;
                now += (wanted - now).clamp(-step, step);
                let reel = now;
                let s = line.swing(*body, v, reel, Vec3::ZERO, DT, &p);
                assert!(s.travel.length() < 2.0, "a jump: {}", s.travel);
                *body += s.travel * DT;
                v = s.after;
            }
        };
        let start = body.y;
        go(&mut line, &mut body, p.up_speed, 4);
        assert!((body.y - start - 4.0 * p.up_speed).abs() < 0.2, "{body}");
        let high = body.y;
        go(&mut line, &mut body, -p.down_speed, 4);
        assert!((high - body.y - 4.0 * p.down_speed).abs() < 0.7, "{body}");
        // The rope ends.
        go(&mut line, &mut body, -p.down_speed, 10);
        assert!((line.out() - p.length).abs() < 1e-3);
        assert!(body.length() < p.length + 0.05, "{body}");
        // The way up ends below the spike.
        go(&mut line, &mut body, p.up_speed, 30);
        assert!((line.free() - p.shortest).abs() < 1e-3);
    }

    #[test]
    fn a_bear_that_fell_off_a_wall_rests_before_it_climbs_on() {
        assert!((rest_until(0.0, false) - 0.6).abs() < 1e-6);
        assert!(rest_until(0.8, false) > 0.9);
        // A full rest always ends.
        assert!(rest_until(1.0, false) <= 1.0);
        assert!(rest_until(1.0, true) > 1.0);
    }

    #[test]
    fn a_swimmer_that_leaps_at_the_end_of_its_rope_pulls_the_spike_out() {
        // It swims for 1.2 s, then a leap and the rope take 0.45 s.
        let mut pull = 0.0;
        let mut seconds = 0.0;
        while pull < 1.5 {
            let pulls = seconds % 1.65 < 1.2;
            pull = strain(pull, pulls, DT);
            seconds += DT;
            assert!(seconds < 4.0, "the rope holds the bear");
        }
        // Short pulls now and then do not take it out.
        let mut pull = 0.0;
        for i in 0..3600 {
            pull = strain(pull, i % 60 < 12, DT);
            assert!(pull < 0.5);
        }
    }

    #[test]
    fn a_bear_that_pulls_itself_up_in_a_swing_does_not_whirl() {
        let p = RopeParams::default();
        let hit = Hit {
            point: Vec3::ZERO,
            normal: Vec3::NEG_Y,
            id: 0,
        };
        let mut body = Vec3::new(2.0, -3.0, 0.0);
        let mut line = Line::new(&hit, body, &p);
        let mut v = Vec3::new(0.0, 0.0, 4.0);
        let mut fastest: f32 = 0.0;
        for i in 0..900 {
            let reel = if line.free() > p.close { 1.1 } else { 0.0 };
            let s = line.swing(body, v, reel, Vec3::ZERO, 1.0 / 60.0, &p);
            body += s.travel / 60.0;
            v = s.after;
            if line.free() < 0.9 {
                fastest = fastest.max(v.length());
            }
            if i > 700 {
                assert!(v.length() < 1.5, "{} m/s at step {i}", v.length());
            }
        }
        assert!(line.free() < 0.7 && fastest < 7.0, "{fastest} m/s");
    }

    #[test]
    fn a_body_that_a_rock_holds_back_does_not_shoot_away() {
        let p = RopeParams::default();
        let (mut line, body) = hanging(8.0, 0.0, &p);
        // The bear climbs for 5 s, but a rock above it stops it.
        for _ in 0..300 {
            let s = line.swing(body, Vec3::ZERO, p.up_speed, Vec3::ZERO, DT, &p);
            assert!(s.travel.length() < 5.0, "{}", s.travel);
        }
    }

    #[test]
    fn the_rope_stops_a_fall_with_no_bounce() {
        let p = RopeParams::default();
        let (mut line, mut body) = hanging(3.0, 0.0, &p);
        // The bear comes down at 7.5 m/s when the rope catches it.
        let mut v = Vec3::Y * -7.5;
        let mut jerk: f32 = 0.0;
        for _ in 0..120 {
            let s = line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
            jerk = jerk.max(s.jerk);
            body += s.travel * DT;
            v = s.after;
        }
        assert!((7.0..8.0).contains(&jerk), "{jerk}");
        assert!((line.pin().distance(body) - line.free()).abs() < 0.01);
        assert!(body.length() < 3.05 && v.length() < 0.05, "{body} {v}");
    }

    #[test]
    fn a_rope_that_gives_stops_a_fall_over_a_short_way() {
        for long in [3.0, 8.0] {
            let p = RopeParams::default();
            let (mut line, mut body) = hanging(long, 0.0, &p);
            let mut v = Vec3::Y * -7.0;
            let (mut low, mut last, mut hardest): (f32, f32, f32) = (0.0, v.y, 0.0);
            let mut high = f32::MIN;
            for i in 0..180 {
                let s = line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
                body += s.travel * DT;
                v = s.after;
                hardest = hardest.max(v.y - last);
                last = v.y;
                low = low.max(body.length() - long);
                if i > 30 {
                    high = high.max(body.y);
                }
            }
            assert!((0.12..0.95).contains(&low), "{long} m: {low} m of stretch");
            // No step takes all of the speed.
            assert!(hardest < 4.0, "{long} m: {hardest} m/s in one step");
            // The end is at rest, at the length of the rope, with no big bounce.
            assert!((body.length() - long).abs() < 0.02, "{body}");
            assert!(high < 0.3 - long, "{long} m: {high}");
            assert!(v.length() < 0.05 && line.stretch() < 0.02);
        }
    }

    #[test]
    fn a_rope_that_gives_does_not_change_a_soft_swing() {
        let stiff = RopeParams {
            stiff: 0.0,
            ..RopeParams::default()
        };
        let end = |p: RopeParams| {
            let (mut line, mut body) = hanging(6.0, 50.0, &p);
            let mut v = Vec3::ZERO;
            for _ in 0..400 {
                let s = line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
                body += s.travel * DT;
                v = s.after;
            }
            body
        };
        let (a, b) = (end(stiff), end(RopeParams::default()));
        assert!(a.distance(b) < 0.02, "{a} {b}");
    }

    #[test]
    fn a_bend_slips_along_an_edge_after_the_bear() {
        let p = RopeParams::default();
        let mut rock = Rock::new(cliff(-30.0));
        let hit = Hit {
            point: Vec3::new(-2.0, 0.0, 0.0),
            normal: Vec3::Y,
            id: 0,
        };
        let run = |rock: &mut Rock<_>, p: &RopeParams| {
            let mut body = Vec3::new(0.15, 0.2, 0.0);
            let mut line = Line::new(&hit, body, p);
            // Down for 5 m, then 6 m to the side.
            for i in 0..600 {
                let t = i as f32 / 300.0;
                let next = Vec3::new(0.15, 0.2 - 5.0 * t.min(1.0), 6.0 * (t - 1.0).max(0.0));
                line.wrap(rock, body, next, p);
                line.slip(rock, next, DT, p);
                body = next;
                line.follow(body, p);
            }
            for _ in 0..120 {
                line.slip(rock, body, DT, p);
                line.follow(body, p);
            }
            (line, body)
        };
        let (line, body) = run(&mut rock, &p);
        let at = line.pin();
        // The shortest way over the edge crosses it at 6 m * 2 / (2 + 5).
        assert!((0.7..2.6).contains(&at.z), "the bend is at {at}");
        assert!(line.bends.len() <= 2, "{} bends", line.bends.len());
        let (rough, _) = run(
            &mut rock,
            &RopeParams {
                bend_friction: 0.0,
                ..p
            },
        );
        assert!(
            line.out() < rough.out() + 0.01,
            "{} {}",
            line.out(),
            rough.out()
        );
        // No part of the rope is in the rock.
        let all: Vec<Vec3> = line.pins().chain([body]).collect();
        for w in all.windows(2) {
            for k in 0..=20 {
                let deep = (rock.depth)(w[0].lerp(w[1], k as f32 / 20.0));
                assert!(deep < 0.02, "{deep} m deep");
            }
        }
        // A bend right above the bear stays where it is.
        let before = line.clone();
        let mut still = line;
        still.slip(&mut rock, Vec3::new(0.15, -5.0, at.z), DT, &p);
        assert!(still.pin().distance(before.pin()) < 0.04);
    }

    #[test]
    fn a_rope_that_slips_and_gives_never_makes_the_bear_faster() {
        // The spike is in one face, and the bear falls on the other side of an
        // upright corner: the bend slips down the edge while the rope catches.
        let p = RopeParams::default();
        for lean in [0.0f32, 0.3, -0.3] {
            for (vx, vy, vz) in [(-2.0, -5.0, -1.0), (0.0, -8.0, 0.0), (1.5, -3.0, -2.5)] {
                let mut rock = Rock::new(move |v: Vec3| (-(v.x + lean * v.y)).min(-v.z));
                let hit = Hit {
                    point: Vec3::new(-1.8, 0.0, 0.0),
                    normal: Vec3::Z,
                    id: 0,
                };
                let mut body = Vec3::new(-1.8, 0.2, 0.3);
                let mut line = Line::new(&hit, body, &p);
                // Around the corner, and out into the air.
                for to in [Vec3::new(0.8, 0.8, 0.4), Vec3::new(1.4, 1.0, -1.3)] {
                    let from = body;
                    for i in 1..=60 {
                        let next = from.lerp(to, i as f32 / 60.0);
                        line.wrap(&mut rock, body, next, &p);
                        body = next;
                        line.follow(body, &p);
                    }
                }
                assert!(!line.bends.is_empty());
                let mut v = Vec3::new(vx, vy, vz);
                let mut most = 0.5 * v.length_squared() + p.gravity * body.y;
                let mut hard = 0;
                let mut n = 0;
                for i in 0..240 {
                    let s = line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
                    let next = body + s.travel * DT;
                    if (rock.depth)(next) > -0.1 {
                        break; // The rock is not a part of this test.
                    }
                    n = i;
                    line.wrap(&mut rock, body, next, &p);
                    line.slip(&mut rock, next, DT, &p);
                    (body, v) = (next, s.after);
                    let case = format!("lean {lean}, start {vx} {vy} {vz}, step {i}");
                    // One hard pull is a catch. A row of them is a fault.
                    hard = if s.jerk > 1.5 { hard + 1 } else { 0 };
                    assert!(hard < 4, "{case}: {hard} hard pulls, {} m/s", s.jerk);
                    let rate = p.stiff / line.free().max(0.5).sqrt();
                    let has = 0.5 * v.length_squared()
                        + p.gravity * body.y
                        + 0.5 * (rate * line.stretch()).powi(2);
                    assert!(has < most + 3.0, "{case}: {has} of {most}");
                    most = most.min(has + 0.2);
                }
                assert!(n > 10, "only {n} steps");
            }
        }
    }

    #[test]
    fn no_rope_on_a_rough_wall_throws_the_bear() {
        // Many falls and swings at a wall with bumps, with the reel going down
        // or still. The bear only loses energy, and the rope does not jerk it in
        // each step.
        let p = RopeParams::default();
        let mut seed = 7u32;
        let mut roll = move |from: f32, to: f32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            from + (to - from) * (seed >> 8) as f32 / 16_777_216.0
        };
        for case in 0..250 {
            let (a, b) = (roll(0.0, 6.0), roll(0.0, 6.0));
            let (high, wide) = (roll(0.1, 0.9), roll(0.8, 2.4));
            let mut rock = Rock::new(move |v: Vec3| {
                -(v.x + high * ((v.y * wide + a).sin() + (v.z * 1.3 * wide + b).sin()))
            });
            let mut body = Vec3::new(3.0, 0.0, 0.0);
            let Some(hit) = rock.cast(body, body - Vec3::X * 8.0) else {
                continue;
            };
            let mut line = Line::new(&hit, body, &p);
            let mut v = Vec3::ZERO;
            // It climbs around the spike first, then falls.
            let to = Vec3::new(roll(1.2, 3.0), roll(-2.0, 3.0), roll(-3.0, 3.0));
            for i in 1..=60 {
                let next = Vec3::new(3.0, 0.0, 0.0).lerp(to, i as f32 / 60.0);
                line.wrap(&mut rock, body, next, &p);
                body = next;
                line.follow(body, &p);
            }
            v += Vec3::new(roll(-3.0, 3.0), roll(-9.0, 1.0), roll(-5.0, 5.0));
            let mut most = 0.5 * v.length_squared() + p.gravity * body.y;
            let (mut hard, mut worst) = (0, 0.0f32);
            for i in 0..300 {
                let reel = if i % 120 > 80 { -1.6 } else { 0.0 };
                let s = line.swing(body, v, reel, Vec3::ZERO, DT, &p);
                let mut next = body + s.travel * DT;
                v = s.after;
                let ahead = |to: Vec3| to + (to - body).normalize_or_zero() * 0.1;
                if let Some(hit) = rock.cast(body, ahead(next)) {
                    // It slides along the rock, or stops there.
                    v -= hit.normal * v.dot(hit.normal).min(0.0);
                    next = body + v * DT;
                    if rock.cast(body, ahead(next)).is_some() {
                        (v, next) = (Vec3::ZERO, body);
                    }
                }
                line.wrap(&mut rock, body, next, &p);
                line.slip(&mut rock, next, DT, &p);
                body = next;
                hard = if s.jerk > 3.0 { hard + 1 } else { 0 };
                worst = worst.max(s.jerk);
                assert!(
                    hard < 5,
                    "case {case}, step {i}: {hard} pulls, {} m/s",
                    s.jerk
                );
                let rate = p.stiff / line.free().max(0.5).sqrt();
                let has = 0.5 * v.length_squared()
                    + p.gravity * body.y
                    + 0.5 * (rate * line.stretch()).powi(2);
                assert!(has < most + 6.0, "case {case}, step {i}: {has} of {most}");
                most = most.min(has + 0.5);
            }
            assert!(worst < 16.0, "case {case}: a pull of {worst} m/s");
        }
    }

    #[test]
    fn the_rope_bends_over_an_edge_and_gets_straight_again() {
        let p = RopeParams::default();
        let mut rock = Rock::new(cliff(-30.0));
        let hit = Hit {
            point: Vec3::new(-2.0, 0.0, 0.0),
            normal: Vec3::Y,
            id: 0,
        };
        // Up to the edge, over it, 8 m down with a sway, and back.
        let path = |t: f32| {
            if t < 0.0 {
                Vec3::new(t + 0.15, 0.2, 0.0)
            } else {
                Vec3::new(0.15, 0.2 - t, 0.8 * (t * 1.3).sin())
            }
        };
        let mut body = path(-1.8);
        let mut line = Line::new(&hit, body, &p);
        let steps = 600;
        let mut most = 0;
        for i in 0..=2 * steps {
            let part = 1.0 - (i as f32 / steps as f32 - 1.0).abs();
            let next = path(-1.8 + 9.8 * part);
            line.wrap(&mut rock, body, next, &p);
            body = next;
            line.follow(body, &p);
            most = most.max(line.bends.len());
            // The rope is outside the rock at each place.
            let mut pins: Vec<Vec3> = line.pins().collect();
            pins.push(body);
            for w in pins.windows(2) {
                for k in 0..=20 {
                    let place = w[0].lerp(w[1], k as f32 / 20.0);
                    let deep = (rock.depth)(place);
                    assert!(deep < 0.02, "step {i}: {deep} m deep at {place}");
                }
            }
            if i == steps {
                assert!(!line.bends.is_empty());
                // 2 m to the edge and 8 m down.
                assert!((line.out() - 10.0).abs() < 0.5, "{}", line.out());
            }
        }
        assert!(most <= 6, "{most} bends");
        assert!(line.bends.is_empty(), "{:?}", line.bends);
    }

    #[test]
    fn a_swing_around_an_edge_comes_back_to_its_height() {
        let p = RopeParams {
            drag: 0.0,
            skin: 0.01,
            ..RopeParams::default()
        };
        // A wall hangs from the roof. Its lowest edge is 3 m below the
        // spike, just beside it.
        let mut rock = Rock::new(|v: Vec3| (v.x + 0.5).min(0.5 - v.x).min(v.y + 3.0));
        let (_, mut body) = hanging(6.0, 40.0, &p);
        body.x += 0.55;
        let mut line = Line::new(&roof_hit(Vec3::X * 0.55), body, &p);
        let start = body.y;
        let mut v = Vec3::ZERO;
        let (mut bent, mut back, mut other) = (0, f32::MIN, f32::MIN);
        for i in 0..20 * 60 {
            let s = line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
            let next = body + s.travel * DT;
            v = s.after;
            line.wrap(&mut rock, body, next, &p);
            body = next;
            bent = bent.max(line.bends.len());
            if body.x < 0.0 {
                other = other.max(body.y);
            } else if i > 10 * 60 {
                back = back.max(body.y);
            }
        }
        assert!((1..=3).contains(&bent), "{bent} bends");
        assert!((other - start).abs() < 0.15, "{other}, {start}");
        assert!((back - start).abs() < 0.2, "{back}, {start}");
    }

    #[test]
    fn a_rope_that_slips_off_a_rock_does_not_drop_the_bear() {
        let p = RopeParams::default();
        let mut rock = Rock::new(air);
        let (mut line, body) = hanging(4.0, 0.0, &p);
        // The rope goes 2 m to the side, around a rock that is gone now.
        let at = Vec3::new(2.0, -2.0, 0.0);
        let rope = at.distance(line.spike);
        line.bends.push(Bend {
            at,
            out: Vec3::Y,
            edge: Vec3::ZERO,
            rope,
        });
        line.out = rope + at.distance(body);
        line.wrap(&mut rock, body, body, &p);
        assert!(line.bends.is_empty());
        let gap = line.free() - line.pin().distance(body);
        assert!(gap < 0.01, "{gap} m of fall");
    }

    #[test]
    fn the_rope_bends_around_a_round_rock() {
        let p = RopeParams::default();
        // A ball of 2 m. The bear walks around it with the rope.
        let ball = |v: Vec3| 2.0 - v.length();
        let mut rock = Rock::new(ball);
        let hit = Hit {
            point: Vec3::new(2.0, 0.0, 0.0),
            normal: Vec3::X,
            id: 0,
        };
        let at = |a: f32| Vec3::new(a.cos(), 0.0, a.sin()) * 2.3;
        let mut body = at(0.0);
        let mut line = Line::new(&hit, body, &p);
        for i in 1..=200 {
            let next = at(i as f32 * 0.01);
            line.wrap(&mut rock, body, next, &p);
            body = next;
            line.follow(body, &p);
        }
        // 2 radians on a circle of 2 m to 2.3 m.
        assert!((4.0..4.9).contains(&line.out()), "{}", line.out());
        assert!(line.bends.len() <= MAX_BENDS / 2, "{}", line.bends.len());
        let all: Vec<Vec3> = line.pins().chain([body]).collect();
        for w in all.windows(2) {
            let mid = w[0].lerp(w[1], 0.5);
            assert!(ball(mid) < 0.03, "{} m deep", ball(mid));
        }
    }

    #[test]
    fn a_rope_in_free_air_costs_one_ray() {
        let p = RopeParams::default();
        let mut rock = Rock::new(air);
        let (mut line, body) = hanging(8.0, 20.0, &p);
        line.wrap(&mut rock, body, body + Vec3::X * 0.1, &p);
        assert_eq!(rock.casts, 1);
    }

    #[test]
    fn a_swing_into_rock_hurts_a_bear_that_does_not_get_its_feet_up() {
        let p = RopeParams::default();
        let n = Vec3::NEG_Z;
        assert_eq!(takes_hit(n, Vec2::ZERO, 2, &p), p.slack_speed);
        assert_eq!(takes_hit(n, Vec2::NEG_Y, 2, &p), p.slack_speed);
        assert_eq!(takes_hit(n, Vec2::Y, 2, &p), p.wall_speed);
        assert_eq!(takes_hit(n, Vec2::Y, 0, &p), p.slack_speed);
        // The ground is not a wall.
        assert_eq!(takes_hit(Vec3::Y, Vec2::Y, 2, &p), p.slack_speed);
    }

    #[test]
    fn a_fast_catch_swings_and_costs_and_a_very_fast_one_is_lost() {
        let p = RopeParams::default();
        let down = |jerk| catch(jerk, Vec3::ZERO, Vec3::Y, Vec3::Z, &p);
        // A step over an edge costs nothing.
        assert_eq!(down(3.0).stamina, 0.0);
        assert_eq!(down(3.0).velocity, Vec3::ZERO);
        let fast = down(13.0);
        assert!(fast.velocity.z > 3.0 && fast.velocity.y == 0.0, "{fast:?}");
        assert!(fast.stamina > 0.3 && fast.stamina < 0.7, "{fast:?}");
        assert!(!fast.lost);
        // The swing gets no more speed than the rope took.
        assert!(fast.velocity.length() < 13.0);
        let lost = down(25.0);
        assert!(lost.lost && lost.velocity.y < -10.0 && lost.velocity.y > -25.0);
        // A bear that already swings goes on that way.
        let on = catch(10.0, Vec3::X * 4.0, Vec3::Y, Vec3::Z, &p).velocity;
        assert!(on.x > 5.0 && on.z == 0.0, "{on}");
    }

    #[test]
    fn a_bear_that_lets_go_below_its_spike_hangs_at_once() {
        let p = RopeParams::default();
        let mut rope = Rope::default();
        let hit = Hit {
            point: Vec3::Y * 5.0,
            normal: Vec3::new(0.0, 0.5, 0.866),
            id: 0,
        };
        let body = Vec3::new(0.0, 4.88, 0.2);
        rope.plant(hit, 1.0, body, &p);
        let Rope::Planted(planted) = &mut rope else {
            panic!("no spike");
        };
        // From over the spike, it falls first.
        assert!(!planted.rest(body + Vec3::Y));
        assert!((planted.below(body + Vec3::Y * 6.0) - 5.88).abs() < 1e-4);
        assert_eq!(planted.below(body - Vec3::Y), 0.0);
        // To the side counts as well, but not far below the spike.
        assert!((planted.left_behind(body + Vec3::X * 3.0) - 3.0).abs() < 0.1);
        assert!(planted.left_behind(body + Vec3::Y * 3.0) > 2.8);
        assert_eq!(planted.left_behind(body - Vec3::Y * 3.0), 0.0);
        assert!(needs_breath(0.2, &p) && !needs_breath(0.4, &p));
        assert!(planted.rest(body) && planted.hanging);
        assert!(!planted.rest(body));
        // On the rope, no fall waits.
        assert_eq!(planted.below(body + Vec3::Y * 6.0), 0.0);
    }

    #[test]
    fn a_floating_bear_throws_at_the_shore() {
        // The ground goes up slowly: under water at first, dry from x = 7.
        let mut lake = Rock::new(|v: Vec3| 0.3 * v.x - 2.1 - v.y);
        let p = RopeParams::default();
        let hit = shore_target(&mut lake, Vec3::ZERO, Vec2::X, 12.0, &p).unwrap();
        assert!(hit.point.y > 0.1 && hit.point.x > 7.0, "{hit:?}");
        assert!(shore_target(&mut lake, Vec3::ZERO, Vec2::NEG_X, 12.0, &p).is_none());
    }

    #[test]
    fn the_bear_goes_down_a_cliff_and_up_again_to_a_place_to_stand() {
        let p = RopeParams::default();
        let mut rock = Rock::new(cliff(-30.0));
        let hit = Hit {
            point: Vec3::new(-1.0, 0.0, 0.0),
            normal: Vec3::Y,
            id: 0,
        };
        let mut body = Vec3::new(-0.8, 0.2, 0.0);
        let mut rope = Rope::default();
        assert_eq!(rope.plant(hit, 1.0, body, &p), RopeEvent::Planted);
        let Rope::Planted(planted) = &mut rope else {
            panic!("not planted");
        };
        // The bear walks off the edge and falls.
        let mut v = Vec3::new(1.4, 0.0, 0.0);
        let mut caught = None;
        for _ in 0..120 {
            let firm = body.x < 0.0;
            v.y = if firm { 0.0 } else { v.y - 14.0 * DT };
            let next = body + v * DT;
            planted.line.wrap(&mut rock, body, next, &p);
            body = next;
            caught = planted.follow(&mut rock, body, firm, &p);
            if caught.is_some() {
                break;
            }
        }
        assert_eq!(caught, Some(RopeEvent::Caught));
        assert!(body.y > -0.6, "the rope stops the fall soon: {body}");
        // Down for 6 s, then up. The face stops the body at 0.12 m.
        let mut top = None;
        let mut low: f32 = 0.0;
        for i in 0..40 * 60 {
            let reel = if i < 360 { -p.down_speed } else { p.up_speed };
            let s = planted.line.swing(body, v, reel, Vec3::ZERO, DT, &p);
            let mut next = body + s.travel * DT;
            v = s.after;
            if next.x < 0.12 {
                next.x = 0.12;
                v.x = v.x.max(0.0);
            }
            planted.line.wrap(&mut rock, body, next, &p);
            body = next;
            low = low.min(body.y);
            top = planted.line.top(&mut rock, body, false, &p);
            if i > 360 && top.is_some() {
                break;
            }
        }
        assert!(low < -8.0, "{low}");
        let feet = top.expect("a place to stand at the top");
        assert!(feet.y.abs() < 0.02 && feet.x < 0.0, "{feet}");
    }

    #[test]
    fn a_normal_jump_does_not_stop_the_rope() {
        let p = RopeParams::default();
        let mut rock = Rock::new(|v: Vec3| -v.y);
        let hit = Hit {
            point: Vec3::ZERO,
            normal: Vec3::Y,
            id: 0,
        };
        let mut body = Vec3::new(1.0, 0.2, 0.0);
        let mut rope = Rope::default();
        rope.plant(hit, 1.0, body, &p);
        let Rope::Planted(planted) = &mut rope else {
            panic!("not planted");
        };
        planted.follow(&mut rock, body, true, &p);
        let mut v = Vec3::new(3.2, 3.9, 0.0);
        while body.y >= 0.2 {
            v.y -= 14.0 * DT;
            body += v * DT;
            assert_eq!(planted.follow(&mut rock, body, false, &p), None);
        }
        // Down a step of 0.8 m: ground is near, so the bear lands.
        body.y = -0.4;
        let mut step = Rock::new(|v: Vec3| -0.8 - v.y);
        assert_eq!(planted.follow(&mut step, body, false, &p), None);
        assert!(!planted.hanging);
    }

    #[test]
    fn a_swing_goes_over_the_ground() {
        // A roof at 6 m, and the spike 6 m ahead: the rope is longer than the
        // room is high.
        let mut rock = Rock::new(|at: Vec3| (-at.y).max(at.y - 6.0));
        let p = RopeParams::default();
        let pin = Hit {
            point: Vec3::new(0.0, 6.0, 0.0),
            normal: -Vec3::Y,
            id: 1,
        };
        let mut body = Vec3::new(-6.0, 0.6, 0.0);
        let mut v = Vec3::new(3.0, 0.0, 0.0);
        let mut line = Line::new(&pin, body, &p);
        let (mut low, mut far, mut fast): (f32, f32, f32) = (9.0, -9.0, 0.0);
        for _ in 0..180 {
            let lift = line.lift(&mut rock, &p);
            let s = line.swing(body, v, lift, Vec3::ZERO, DT, &p);
            body += s.travel * DT;
            v = s.after;
            low = low.min(body.y);
            far = far.max(body.x);
            fast = fast.max(v.length());
        }
        assert!(low > 0.3, "the lowest place is {low}");
        assert!(far > 3.0, "the swing goes to {far}");
        assert!(fast > 5.0 && fast < 14.0, "fastest {fast}");
        // Near the ground of a slope, the rope pulls. High over it, not.
        let line = Line::new(&pin, Vec3::new(-4.0, 0.5, 0.0), &p);
        let v = Vec3::new(4.0, -2.0, 0.0);
        assert!(line.skim(&mut rock, Vec3::new(-4.0, 0.5, 0.0), v, &p) > 1.0);
        assert_eq!(line.skim(&mut rock, Vec3::new(-4.0, 3.0, 0.0), v, &p), 0.0);
        // Beside a spike in the floor, nothing pulls the bear.
        let floor = Hit {
            point: Vec3::ZERO,
            normal: Vec3::Y,
            id: 1,
        };
        let line = Line::new(&floor, Vec3::new(0.5, -0.5, 0.0), &p);
        assert_eq!(line.lift(&mut rock, &p), 0.0);
    }

    #[test]
    fn a_run_over_an_edge_goes_into_a_swing() {
        // The spike is in a roof 5 m up and 4 m past the edge of a cliff.
        let p = RopeParams::default();
        let mut rock = Rock::new(|v: Vec3| cliff(-30.0)(v).max(v.y - 5.0));
        let mut body = Vec3::new(-1.0, 0.2, 0.0);
        let mut rope = Rope::default();
        rope.plant(roof_hit(Vec3::new(4.0, 5.0, 0.0)), 1.0, body, &p);
        let Rope::Planted(planted) = &mut rope else {
            panic!("not planted");
        };
        let mut v = Vec3::X * 3.2;
        for _ in 0..240 {
            let firm = body.x < 0.0;
            v.y = if firm { 0.0 } else { v.y - 14.0 * DT };
            body += v * DT;
            if planted.follow(&mut rock, body, firm, &p).is_some() {
                break;
            }
        }
        assert!(planted.hanging);
        assert!(body.y > 0.1, "no drop before the swing: {body}");
        // The first pull of the rope takes little of the speed.
        let mut jerk: f32 = 0.0;
        let mut fastest: f32 = 0.0;
        for _ in 0..60 {
            let s = planted.line.swing(body, v, 0.0, Vec3::ZERO, DT, &p);
            jerk = jerk.max(s.jerk);
            body += s.travel * DT;
            v = s.after;
            fastest = fastest.max(v.length());
        }
        assert!(jerk < 1.0, "{jerk} m/s");
        assert!(fastest > 4.5, "{fastest} m/s");
        assert!(body.x > 2.0, "{body}");
    }

    #[test]
    fn a_plant_by_hand_finds_the_ground_ahead() {
        let p = RopeParams::default();
        let mut flat = Rock::new(|v: Vec3| -v.y);
        let body = Vec3::Y * 0.2;
        let hit = ground_place(&mut flat, body, Vec2::X, 0.2, &p).expect("the ground");
        assert!(
            hit.point.x > 0.1 && hit.point.y.abs() < 0.01,
            "{}",
            hit.point
        );
        // A wall is just ahead: the spike goes in below the bear.
        let mut wall = Rock::new(|v: Vec3| (v.x - 0.15).max(-v.y));
        let hit = ground_place(&mut wall, body, Vec2::X, 0.2, &p).expect("the ground");
        assert!(hit.point.x.abs() < 0.01, "{}", hit.point);
        // In the air there is no ground.
        assert!(ground_place(&mut flat, Vec3::Y * 3.0, Vec2::X, 0.2, &p).is_none());
    }

    #[test]
    fn the_rope_holds_a_walking_bear_at_its_end() {
        let p = RopeParams::default();
        let hit = Hit {
            point: Vec3::ZERO,
            normal: Vec3::Y,
            id: 0,
        };
        let mut body = Vec3::new(14.0, 0.0, 0.0);
        let line = Line::new(&hit, body, &p);
        for _ in 0..300 {
            body += line.tether(body, Vec3::new(3.0, 0.0, 0.0), DT, &p) * DT;
        }
        assert!((14.9..15.02).contains(&body.length()), "{body}");
        // It can still go around the spike and back.
        let side = line.tether(body, Vec3::Z * 3.0, DT, &p);
        assert!(side.z > 2.9, "{side}");
        let back = Vec3::new(-3.0, 0.0, 0.0);
        assert_eq!(line.tether(body, back, DT, &p), back);
    }

    #[test]
    fn the_grip_sets_how_long_the_spike_holds() {
        let p = RopeParams::default();
        assert_eq!(hold_of(1.0, &p), Hold::Firm);
        assert_eq!(hold_of(0.85, &p), Hold::Firm);
        // The sand of a riverbed does not hold.
        assert_eq!(hold_of(0.1, &p), Hold::None);
        let seconds = |grip: f32| match hold_of(grip, &p) {
            Hold::Loose(s) => s,
            other => panic!("{grip}: {other:?}"),
        };
        // Ash rock (0.45) holds for some time.
        assert!((10.0..15.0).contains(&seconds(0.45)));
        assert!(seconds(0.3) < seconds(0.45));

        let mut rope = Rope::default();
        let hit = roof_hit(Vec3::ZERO);
        let body = Vec3::new(0.0, -3.0, 0.0);
        rope.plant(hit, 0.45, body, &p);
        let Rope::Planted(planted) = &mut rope else {
            panic!("not planted");
        };
        // A rope with no load does not work the spike loose.
        for _ in 0..3600 {
            assert_eq!(planted.load(false, DT), None);
        }
        let mut held = 0.0;
        while planted.load(true, DT).is_none() {
            held += DT;
        }
        assert!((held - seconds(0.45)).abs() < 0.1, "{held} s");
        assert_eq!(rope.plant(hit, 0.1, body, &p), RopeEvent::DidNotHold);
        assert!(matches!(rope, Rope::Returning { .. }));
    }

    #[test]
    fn a_throw_takes_the_middle_and_helps_near_it() {
        let p = RopeParams::default();
        let from = Vec3::ZERO;
        // A roof 6 m up, for x > 0 only.
        let mut roof = Rock::new(|v: Vec3| (v.y - 6.0).min(v.x));
        let aim = Vec3::new(0.5, 1.0, 0.0);
        let hit = find_target(&mut roof, from, aim, p.length, &p).expect("the roof");
        assert!((hit.point.y - 6.0).abs() < 0.01);
        assert!((hit.point.x - 3.0).abs() < 0.01, "{}", hit.point);
        assert_eq!(roof.casts, 1);
        // The aim goes past the edge of the roof: the game helps.
        let past = Vec3::new(-0.1, 1.0, 0.0);
        let hit = find_target(&mut roof, from, past, p.length, &p).expect("the edge");
        assert!(hit.point.x >= -0.01 && hit.point.x < 2.0, "{}", hit.point);
        // Too far away, or no grip: nothing.
        assert!(find_target(&mut roof, from, aim, 5.0, &p).is_none());
        roof.grip = 0.1;
        assert!(find_target(&mut roof, from, aim, p.length, &p).is_none());
    }

    #[test]
    fn a_thrown_spike_flies_holds_and_comes_back() {
        let p = RopeParams::default();
        let body = Vec3::ZERO;
        let mut rope = Rope::default();
        rope.throw(roof_hit(Vec3::Y * 10.0), 1.0, body, &p);
        let mut time = 0.0;
        while rope.fly(body, DT, &p).is_none() {
            time += DT;
        }
        assert!((time - 10.0 / p.throw_speed).abs() < 0.03, "{time} s");
        assert!(matches!(rope, Rope::Planted(_)));
        rope.pull_back(&p);
        let mut event = None;
        for _ in 0..60 {
            event = event.or(rope.fly(body, DT, &p));
        }
        assert_eq!(event, Some(RopeEvent::Back));
        assert_eq!(rope, Rope::Coiled);
    }

    #[test]
    fn the_bear_lets_go_and_takes_the_rope_again() {
        let p = RopeParams::default();
        // A roof 8 m up and a floor.
        let mut room = Rock::new(|v: Vec3| (v.y - 8.0).max(-v.y));
        let mut rope = Rope::default();
        let body = Vec3::new(0.0, 4.0, 0.0);
        rope.plant(roof_hit(Vec3::Y * 8.0), 1.0, body, &p);
        rope.let_go(&mut room, &p);
        let Rope::Planted(planted) = &mut rope else {
            panic!("not planted");
        };
        assert!(!planted.on_bear);
        assert_eq!(planted.follow(&mut room, body, false, &p), None);
        let loose = planted.loose.expect("a loose end");
        assert!(loose.1.y.abs() < 0.01, "{}", loose.1);
        let feet = Vec3::new(0.2, 0.2, 0.0);
        assert!(!planted.take_again(feet + Vec3::X, &p));
        assert!(planted.take_again(feet, &p));
        assert!((planted.line.out() - 7.8).abs() < 0.1);
        assert!(planted.on_bear && !planted.hanging);
        // The player pulls: the bear goes up.
        assert!(planted.grab(feet));
        rope.let_go(&mut room, &p);
        // A bear that goes far away gets the rope back.
        rope.fly(Vec3::X * 40.0, DT, &p);
        assert!(matches!(rope, Rope::Returning { .. }));
    }

    #[test]
    fn the_button_does_one_thing_in_each_place() {
        let p = RopeParams::default();
        let all = rope_profile(LimbSet::ALL);
        let coiled = Rope::Coiled;
        assert_eq!(button(&coiled, Place::Ground, false, &all), Act::Plant);
        assert_eq!(button(&coiled, Place::Wall, false, &all), Act::Plant);
        assert_eq!(button(&coiled, Place::Ground, true, &all), Act::Throw);
        assert_eq!(button(&coiled, Place::Air, false, &all), Act::Throw);
        assert_eq!(button(&coiled, Place::Water, false, &all), Act::Throw);
        assert_eq!(button(&coiled, Place::UnderWater, false, &all), Act::Plant);
        assert_eq!(button(&coiled, Place::UnderWater, true, &all), Act::Nothing);
        let mut out = Rope::default();
        out.plant(roof_hit(Vec3::ZERO), 1.0, -Vec3::Y, &p);
        for place in [Place::Ground, Place::Wall, Place::Air, Place::Rope] {
            assert_eq!(button(&out, place, false, &all), Act::PullBack);
        }
        let back = Rope::Returning { left: 0.2 };
        assert_eq!(button(&back, Place::Air, false, &all), Act::Nothing);
    }

    #[test]
    fn missing_limbs_change_the_rope() {
        let p = RopeParams::default();
        let all = rope_profile(LimbSet::ALL);
        let one_arm = rope_profile(LimbSet::ALL.with(0, false));
        let no_arms = rope_profile(LimbSet::ALL.with(0, false).with(1, false));
        let no_legs = rope_profile(LimbSet::ALL.with(2, false).with(3, false));
        assert!(one_arm.can_plant && one_arm.up_part < all.up_part);
        assert!(throw_range(Place::Ground, &one_arm, &p) < throw_range(Place::Ground, &all, &p));
        assert!(!no_arms.can_plant && no_arms.up_part == 0.0);
        assert!(no_arms.down_part > 0.0, "it can still go down");
        assert_eq!(throw_range(Place::Ground, &no_arms, &p), 0.0);
        assert_eq!(
            button(&Rope::Coiled, Place::Ground, false, &no_arms),
            Act::Nothing
        );
        assert!(no_legs.push_part < all.push_part && no_legs.can_plant);
        assert_eq!(throw_range(Place::UnderWater, &all, &p), 0.0);
        assert!(throw_range(Place::Water, &all, &p) < p.length);
    }

    /// The way out of a shaft: climb, plant, hang and rest, climb on.
    /// The height that the bear gets on a face of `high` metres.
    fn climb_out(high: f32, rest_seconds: f32) -> (f32, usize, f32) {
        let p = RopeParams {
            rest_seconds,
            ..RopeParams::default()
        };
        let climb_p = ClimbParams::default();
        let can = rope_profile(LimbSet::ALL);
        // The face looks to +x. The floor is at y = 0, the top at `high`.
        let mut rock = Rock::new(move |v: Vec3| (-v.x).min(high - v.y).max(-v.y));
        rock.grip = 0.85;
        let from = Vec3::new(1.0, 0.3, 0.0);
        let hit = rock.cast(from, from - Vec3::X * 2.0).expect("the face");
        let mut climb = Climb::start(&mut rock, hit, Vec3::ZERO, &climb_p);
        let (mut stamina, mut plants, mut time) = (1.0f32, 0, 0.0);
        let mut rope = Rope::default();
        while time < 600.0 {
            time += DT;
            if stamina < 0.1 {
                // Plant the spike in the face, hang from it and rest.
                let from = climb.centre;
                let Some(hit) = rock.cast(from, from - climb.normal * p.hand_reach) else {
                    break;
                };
                rope.pull_back(&p);
                assert_eq!(rope.plant(hit, 0.85, from, &p), RopeEvent::Planted);
                plants += 1;
                let mut left = 30.0;
                while stamina < 1.0 && left > 0.0 {
                    stamina = stamina_on_rope(stamina, false, &can, DT, &p);
                    left -= DT;
                    time += DT;
                }
                if stamina < 0.2 {
                    break;
                }
            }
            stamina -= climb_p.drain_per_second * DT;
            match climb.step(&mut rock, Vec2::Y, DT, &climb_p) {
                Step::Hold => {}
                Step::Ground { feet } => return (feet.y, plants, time),
                Step::LetGo { .. } => break,
            }
        }
        (climb.centre.y, plants, time)
    }

    #[test]
    fn a_rest_on_the_rope_gets_the_bear_out_of_a_deep_shaft() {
        // One full stamina climbs about 21 m. The deepest shafts of the
        // lab are 60 m (hub wiki, `Lab/A way back from each place`).
        for high in [27.0, 60.0] {
            let (got, plants, _) = climb_out(high, 8.0);
            assert!((got - high).abs() < 0.05, "{high} m: {got}");
            assert!(plants <= 3, "{high} m: {plants} plants");
        }
        // With no rest on the rope, the bear stays in the shaft.
        let (got, _, _) = climb_out(27.0, 0.0);
        assert!(got < 22.0, "{got}");
    }
}

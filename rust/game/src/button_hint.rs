//! The hint on the screen: a button, and what it does now. Over a lost limb: how
//! it goes back on (`bear/sew_glue.rs`). At the rope: how the bear leaves it, takes
//! it and gets it back (`bear/rope_glue/left.rs`).

use crate::bear::{BfBear, BEAR_GROUP};
use crate::rope_sign::on_screen;
use godot::classes::{
    Camera3D, Control, IControl, InputEvent, InputEventJoypadButton, InputEventJoypadMotion,
    InputEventKey, InputEventMouseButton, ThemeDb,
};
use godot::global::HorizontalAlignment;
use godot::prelude::*;

/// The hint comes and goes in this time, in seconds.
const FADE_S: f32 = 0.15;
/// The stick moves at least so far before the hint names the gamepad.
const PUSH: f32 = 0.4;

/// What the player can do now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hint {
    /// This limb goes back on.
    Limb(usize),
    /// The rope can stay here. How far the bear is with the knot (0 to 1).
    LeaveRope(f32),
    /// The bear is at a rope that it left. `hangs`: it comes from above.
    TakeRope { hangs: bool },
    /// The rope is far away. `part`: how long the player holds the button (0 to 1).
    RopeAway { far: f32, part: f32 },
}

/// A small sign with the button and what it does: "LB  Put the left arm back on".
#[derive(GodotClass)]
#[class(base = Control, init)]
pub struct BfButtonHint {
    /// The size of the letters in pixels.
    #[export]
    #[init(val = 20)]
    letters: i32,

    /// How high the sign is over the limb, in metres.
    #[export]
    #[init(val = 0.16)]
    over_m: f32,

    /// The player used the gamepad last.
    pad: bool,
    hint: Option<Hint>,
    strength: f32,
    at: Vector2,
    base: Base<Control>,
}

/// The text of the sign: each button, and what it does.
pub fn text(hint: Hint, pad: bool) -> Vec<(&'static str, String)> {
    let b = |on_pad, on_keys| if pad { on_pad } else { on_keys };
    match hint {
        Hint::Limb(limb) => {
            let what = format!("Put the {} back on", crate::sew::words(limb));
            vec![(b("LB", "F"), what)]
        }
        Hint::LeaveRope(_) => vec![(b("LB", "F"), "Hold: leave the rope here".into())],
        Hint::TakeRope { hangs } => {
            let mut all = vec![(b("LB", "F"), "Tie the rope on".into())];
            if hangs {
                all.insert(0, (b("Y", "E"), "Climb".into()));
            }
            all
        }
        Hint::RopeAway { far, .. } => {
            let what = format!("Your rope, {far:.0} m away. Hold: get it back");
            vec![(b("RT", "Left click"), what)]
        }
    }
}

/// How much of the sign is full, while the player holds the button (0 to 1).
fn part(hint: Hint) -> f32 {
    match hint {
        Hint::LeaveRope(part) | Hint::RopeAway { part, .. } => part,
        _ => 0.0,
    }
}

#[godot_api]
impl IControl for BfButtonHint {
    fn input(&mut self, event: Gd<InputEvent>) {
        if event.clone().try_cast::<InputEventJoypadButton>().is_ok() {
            self.pad = true;
        } else if let Ok(motion) = event.clone().try_cast::<InputEventJoypadMotion>() {
            self.pad |= motion.get_axis_value().abs() > PUSH;
        } else if event.clone().try_cast::<InputEventKey>().is_ok()
            || event.try_cast::<InputEventMouseButton>().is_ok()
        {
            self.pad = false;
        }
    }

    fn process(&mut self, delta: f64) {
        let bear = self
            .base()
            .get_tree()
            .get_first_node_in_group(BEAR_GROUP)
            .and_then(|n| n.try_cast::<BfBear>().ok());
        let hint = bear.and_then(|b| {
            let b = b.bind();
            let limb = b
                .sew_hint()
                .map(|(limb, at)| (Hint::Limb(limb), at + Vector3::new(0.0, self.over_m, 0.0)));
            limb.or_else(|| b.rope_hint())
        });
        let camera = self.base().get_viewport().and_then(|v| v.get_camera_3d());
        let mut shows = false;
        if let (Some((hint, place)), Some(camera)) = (hint, camera) {
            // The rope can be behind the camera: its sign is at the edge then.
            let far = matches!(hint, Hint::RopeAway { .. });
            let place = if far { in_view(&camera, place) } else { place };
            if !camera.is_position_behind(place) {
                self.hint = Some(hint);
                self.at = camera.unproject_position(place);
                shows = true;
            }
        }
        let step = delta as f32 / FADE_S;
        let was = self.strength;
        let to = if shows { was + step } else { was - step };
        self.strength = to.clamp(0.0, 1.0);
        if was > 0.0 || self.strength > 0.0 {
            self.base_mut().queue_redraw();
        }
    }

    fn draw(&mut self) {
        let Some(hint) = self.hint.filter(|_| self.strength > 0.0) else {
            return;
        };
        let Some(font) = ThemeDb::singleton().get_fallback_font() else {
            return;
        };
        let lines = text(hint, self.pad);
        let size = self.letters.clamp(8, 60);
        let wide = |t: &str| {
            font.get_string_size_ex(t)
                .alignment(HorizontalAlignment::LEFT)
                .font_size(size)
                .done()
                .x
        };
        let h = size as f32;
        let each: Vec<(f32, f32)> = lines
            .iter()
            .map(|(button, what)| (wide(button) + 0.8 * h, wide(what)))
            .collect();
        let all: f32 = each.iter().map(|(key, what)| key + what + 1.5 * h).sum();
        let room = self.base().get_viewport_rect().size;
        let full = Vector2::new(all, 1.7 * h);
        // It stays on the screen.
        let edge = Vector2::new(12.0, 12.0);
        let most = (room - full - edge).coord_max(edge);
        let corner = (self.at - Vector2::new(0.5 * full.x, full.y)).coord_max(edge);
        let corner = corner.coord_min(most);
        let a = self.strength;
        let dark = Color::from_rgba(0.06, 0.05, 0.04, 0.62 * a);
        let light = Color::from_rgba(0.95, 0.91, 0.82, a);
        let gold = Color::from_rgba(0.93, 0.68, 0.28, a);
        let mut base = self.base_mut();
        base.draw_rect(Rect2::new(corner, full), dark);
        let held = part(hint).clamp(0.0, 1.0);
        if held > 0.0 {
            let low = corner + Vector2::new(0.0, full.y);
            base.draw_rect(Rect2::new(low, Vector2::new(held * full.x, 0.2 * h)), gold);
        }
        let line = corner.y + 0.5 * full.y + 0.36 * h;
        let mut x = corner.x;
        for ((button, what), (key, long)) in lines.iter().zip(each) {
            let badge = Rect2::new(
                Vector2::new(x + 0.25 * h, corner.y + 0.22 * h),
                Vector2::new(key, full.y - 0.44 * h),
            );
            base.draw_rect(badge, light);
            let at = Vector2::new(badge.position.x + 0.4 * h, line);
            base.draw_string_ex(&font, at, *button)
                .font_size(size)
                .modulate(Color::from_rgba(0.10, 0.08, 0.06, a))
                .done();
            let at = Vector2::new(badge.position.x + key + 0.55 * h, line);
            base.draw_string_ex(&font, at, what)
                .font_size(size)
                .modulate(light)
                .done();
            x += key + long + 1.5 * h;
        }
    }
}

/// A place on the screen for a thing that is out of view: at the edge, on its side.
fn in_view(camera: &Gd<Camera3D>, place: Vector3) -> Vector3 {
    let Some(screen) = camera.get_viewport().map(|v| v.get_visible_rect().size) else {
        return place;
    };
    let eye = camera.get_global_transform().orthonormalized();
    let high = (0.5 * camera.get_fov().to_radians()).tan();
    let wide = high * screen.x / screen.y.max(1.0);
    let local = eye.affine_inverse() * place;
    let (at, _) = on_screen(glam::Vec3::new(local.x, local.y, local.z), (wide, high));
    eye * Vector3::new(at.x, at.y, at.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_names_the_button_and_what_it_does() {
        assert_eq!(text(Hint::Limb(0), true)[0].0, "LB");
        let limb = text(Hint::Limb(3), false);
        assert_eq!(limb, [("F", "Put the right leg back on".to_string())]);
        // A rope that hangs: up it, or on with it.
        let hangs = text(Hint::TakeRope { hangs: true }, true);
        assert_eq!((hangs.len(), hangs[0].0, hangs[1].0), (2, "Y", "LB"));
        assert_eq!(text(Hint::TakeRope { hangs: false }, false).len(), 1);
        let away = Hint::RopeAway {
            far: 33.6,
            part: 0.4,
        };
        assert!(text(away, true)[0].1.contains("34 m"));
        assert_eq!(part(away), 0.4);
    }
}

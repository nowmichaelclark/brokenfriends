//! The hint on the screen: which button puts a lost limb back on, over the limb
//! that goes on next (`bear/sew_glue.rs`).

use crate::bear::{BfBear, BEAR_GROUP};
use godot::classes::{
    Control, IControl, InputEvent, InputEventJoypadButton, InputEventJoypadMotion, InputEventKey,
    InputEventMouseButton, ThemeDb,
};
use godot::global::HorizontalAlignment;
use godot::prelude::*;

/// The hint comes and goes in this time, in seconds.
const FADE_S: f32 = 0.15;
/// The stick moves at least so far before the hint names the gamepad.
const PUSH: f32 = 0.4;

/// A small sign with the button and the limb: "LB  Put the left arm back on".
#[derive(GodotClass)]
#[class(base = Control, init)]
pub struct BfSewHint {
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
    limb: Option<usize>,
    strength: f32,
    at: Vector2,
    base: Base<Control>,
}

/// The text of the sign: the button, and what it does.
pub fn text(limb: usize, pad: bool) -> (&'static str, String) {
    let button = if pad { "LB" } else { "F" };
    let what = format!("Put the {} back on", crate::sew::words(limb));
    (button, what)
}

#[godot_api]
impl IControl for BfSewHint {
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
        let hint = bear.and_then(|b| b.bind().sew_hint());
        let camera = self.base().get_viewport().and_then(|v| v.get_camera_3d());
        let mut shows = false;
        if let (Some((limb, place)), Some(camera)) = (hint, camera) {
            let place = place + Vector3::new(0.0, self.over_m, 0.0);
            if !camera.is_position_behind(place) {
                self.limb = Some(limb);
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
        let Some(limb) = self.limb.filter(|_| self.strength > 0.0) else {
            return;
        };
        let Some(font) = ThemeDb::singleton().get_fallback_font() else {
            return;
        };
        let (button, what) = text(limb, self.pad);
        let size = self.letters.clamp(8, 60);
        let wide = |t: &str| {
            font.get_string_size_ex(t)
                .alignment(HorizontalAlignment::LEFT)
                .font_size(size)
                .done()
                .x
        };
        let h = size as f32;
        let (key, all) = (wide(button) + 0.8 * h, wide(&what));
        let room = self.base().get_viewport_rect().size;
        let full = Vector2::new(key + all + 1.5 * h, 1.7 * h);
        // It stays on the screen.
        let edge = Vector2::new(12.0, 12.0);
        let most = (room - full - edge).coord_max(edge);
        let corner = (self.at - Vector2::new(0.5 * full.x, full.y)).coord_max(edge);
        let corner = corner.coord_min(most);
        let a = self.strength;
        let dark = Color::from_rgba(0.06, 0.05, 0.04, 0.62 * a);
        let light = Color::from_rgba(0.95, 0.91, 0.82, a);
        let mut base = self.base_mut();
        base.draw_rect(Rect2::new(corner, full), dark);
        let badge = Rect2::new(
            corner + Vector2::new(0.25 * h, 0.22 * h),
            Vector2::new(key, full.y - 0.44 * h),
        );
        base.draw_rect(badge, light);
        let line = corner.y + 0.5 * full.y + 0.36 * h;
        base.draw_string_ex(
            &font,
            Vector2::new(badge.position.x + 0.4 * h, line),
            button,
        )
        .font_size(size)
        .modulate(Color::from_rgba(0.10, 0.08, 0.06, a))
        .done();
        base.draw_string_ex(
            &font,
            Vector2::new(badge.position.x + key + 0.55 * h, line),
            &what,
        )
        .font_size(size)
        .modulate(light)
        .done();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_names_the_button_and_the_limb() {
        assert_eq!(text(0, true).0, "LB");
        assert_eq!(text(3, false), ("F", "Put the right leg back on".into()));
    }
}

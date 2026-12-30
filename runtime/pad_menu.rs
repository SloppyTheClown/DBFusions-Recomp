//! The first window (setup_screen.rs) and the settings over it with a controller: its buttons become the keys that egui moves its focus
//! with. fix_zakuro.py puts this file beside lib.rs. The buttons for OK and back are the ones that do it in the game (Settings > Controls).
//!
//! egui moves the focus with the arrow keys once something has it, and gives it to the first button on Tab. Enter clicks what has it.

use std::time::{Duration, Instant};

use zakuro_core::services::hid::{InputState, PadState};

/// how far the stick has to lean
const LEANS: f32 = 0.5;
/// a direction that is held moves on after this long, and then each time after that long
const FIRST_REPEAT: Duration = Duration::from_millis(400);
const NEXT_REPEAT: Duration = Duration::from_millis(110);
const GOLD: egui::Color32 = egui::Color32::from_rgb(255, 200, 60);

#[derive(Default)]
pub struct PadMenu {
    /// the direction that is held and when it moves on
    held: Option<(egui::Key, Instant)>,
    /// the controller was used last, not the mouse
    pub in_use: bool,
    focus: Option<egui::Id>,
}

fn direction(state: &InputState) -> Option<egui::Key> {
    let is = |buttons: PadState| state.buttons.intersects(buttons);
    if is(PadState::UP) || state.circle_y > LEANS {
        Some(egui::Key::ArrowUp)
    } else if is(PadState::DOWN) || state.circle_y < -LEANS {
        Some(egui::Key::ArrowDown)
    } else if is(PadState::LEFT) || state.circle_x < -LEANS {
        Some(egui::Key::ArrowLeft)
    } else if is(PadState::RIGHT) || state.circle_x > LEANS {
        Some(egui::Key::ArrowRight)
    } else {
        None
    }
}

impl PadMenu {
    /// the direction to go now, if any. `state` is what the controllers hold
    pub fn moves(&mut self, state: &InputState, now: Instant) -> Option<egui::Key> {
        let Some(key) = direction(state) else {
            self.held = None;
            return None;
        };
        let wait = match self.held {
            Some((before, _)) if before != key => FIRST_REPEAT,
            Some((_, next)) if now < next => return None,
            Some(_) => NEXT_REPEAT,
            None => FIRST_REPEAT,
        };
        self.held = Some((key, now + wait));
        self.in_use = true;
        Some(key)
    }

    /// has nothing the focus, as after a page changed? Then the next press goes to the first button, so that A always has something
    pub fn lost(&self, ctx: &egui::Context) -> bool {
        self.in_use && ctx.memory(|memory| memory.focused()).is_none()
    }

    /// what has the focus gets a frame that can be seen from a sofa, and the list it is in scrolls to it. Called after the first window and
    /// before what is over it: egui lets the next list that ends do the scrolling
    pub fn follow(&mut self, ctx: &egui::Context) {
        let focus = ctx.memory(|memory| memory.focused());
        let changed = std::mem::replace(&mut self.focus, focus) != focus;
        if !self.in_use {
            return;
        }
        let Some(at) = focus.and_then(|id| ctx.read_response(id)) else { return };
        if changed {
            at.scroll_to_me(None);
        }
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("pad menu"));
        ctx.layer_painter(layer).rect_stroke(at.rect.expand(2.0), 4.0, egui::Stroke::new(2.0, GOLD), egui::StrokeKind::Outside);
    }
}

/// the presses for a key of the controller: the first one gives something the focus, so there is something to move from
pub fn presses(ctx: &egui::Context, key: egui::Key) -> Vec<egui::Event> {
    let key = if ctx.memory(|memory| memory.focused()).is_none() { egui::Key::Tab } else { key };
    [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE }).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_direction_goes_on_after_a_while() {
        let (mut menu, start) = (PadMenu::default(), Instant::now());
        let at = |milliseconds| start + Duration::from_millis(milliseconds);
        let down = InputState { buttons: PadState::DOWN, ..Default::default() };
        assert_eq!(menu.moves(&down, at(0)), Some(egui::Key::ArrowDown));
        assert_eq!(menu.moves(&down, at(390)), None);
        assert_eq!(menu.moves(&down, at(410)), Some(egui::Key::ArrowDown));
        assert_eq!(menu.moves(&down, at(500)), None);
        assert_eq!(menu.moves(&down, at(530)), Some(egui::Key::ArrowDown));
        // another direction, or the same one again, goes at once
        let stick = InputState { circle_y: 0.9, ..Default::default() };
        assert_eq!(menu.moves(&stick, at(540)), Some(egui::Key::ArrowUp));
        assert_eq!(menu.moves(&InputState::default(), at(550)), None);
        assert_eq!(menu.moves(&stick, at(560)), Some(egui::Key::ArrowUp));
    }

    /// three buttons, the lowest one pressed with the controller alone
    #[test]
    fn buttons_are_reached_and_pressed() {
        let ctx = egui::Context::default();
        let mut clicked = Vec::new();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                ui.label("some text");
                for name in ["one", "two", "three"] {
                    if ui.add_sized([260.0, 30.0], egui::Button::new(name)).clicked() {
                        clicked.push(name);
                    }
                }
            });
        };
        frame(Vec::new());
        for key in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::Enter] {
            frame(presses(&ctx, key));
            frame(Vec::new());
        }
        assert_eq!(clicked, ["three"]);
    }
}

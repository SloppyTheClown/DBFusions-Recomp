//! Questions and notes of ours that look like the game's own: a dark box with the red and orange corner, black answers, the chosen one red
//! with a star. The 3DS build draws the same with console/popup.c, both take the measures from runtime/popup/popup_style.h. Whatever else
//! comes up while the game runs has to come through here (user, 2026-12-28).
//! put into Zakuro by fix_zakuro.py

use egui::{pos2, vec2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

const STYLE: &str = include_str!("popup_style.h");
/// letters of runtime/fonts/Murecho-wght.ttf in one weight, made by runtime/popup/make_font.py
const LETTERS: &[u8] = include_bytes!("popup_letters.ttf");
const FAMILY: &str = "game popup";

/// a number of popup_style.h
fn style(name: &str) -> i64 {
    let found = STYLE.lines().find_map(|line| {
        let mut words = line.strip_prefix("#define ")?.split_whitespace();
        (words.next()? == name).then(|| words.next()).flatten()
    });
    let number = found.unwrap_or_else(|| panic!("popup_style.h has no {name}"));
    number.strip_prefix("0x").map_or_else(|| number.parse(), |hex| i64::from_str_radix(hex, 16)).expect("a number")
}

fn dots(name: &str) -> f32 {
    style(name) as f32
}

fn colour(name: &str) -> Color32 {
    let colour = style(name);
    Color32::from_rgb((colour >> 16) as u8, (colour >> 8) as u8, colour as u8)
}

/// gui.rs calls it with the program's fonts
pub fn add_font(fonts: &mut egui::FontDefinitions) {
    fonts.font_data.insert(FAMILY.to_owned(), std::sync::Arc::new(egui::FontData::from_static(LETTERS)));
    // what these letters lack comes from the others
    let mut names = vec![FAMILY.to_owned()];
    names.extend(fonts.families.get(&FontFamily::Proportional).into_iter().flatten().cloned());
    fonts.families.insert(FontFamily::Name(FAMILY.into()), names);
}

fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY.into()))
}

/// one of the game's screens in the window, in points
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub screen: Rect,
    /// it is the top screen: wider, the answers have room beside the text there
    pub top: bool,
}

impl Place {
    /// a dot of the game's screen
    fn dot(&self) -> f32 {
        self.screen.width() / if self.top { 400.0 } else { 320.0 }
    }

    /// without a screen to go by, as when it's turned: the game's size in the middle of the window's lower edge
    pub fn in_window(window: Rect) -> Place {
        let height = window.height().min(window.width() * 0.6);
        Place { screen: Rect::from_min_size(pos2(window.center().x - height / 0.6 / 2.0, window.bottom() - height), vec2(height / 0.6, height)), top: true }
    }
}

/// where everything of a question goes, the answers from the upper one down
struct Layout {
    text: Rect,
    answers: [Rect; 2],
}

fn layout(place: Place, text_height: f32) -> Layout {
    let (dot, screen) = (place.dot(), place.screen);
    let width = dots(if place.top { "POPUP_BOX_WIDTH_TOP" } else { "POPUP_BOX_WIDTH_BOTTOM" }) * dot;
    let height = (dots("POPUP_BOX_HEIGHT") * dot).max(text_height + 16.0 * dot);
    let text = Rect::from_min_max(pos2(screen.left(), screen.bottom() - height), pos2(screen.left() + width, screen.bottom()));
    let right = screen.right() - dots("POPUP_ANSWER_RIGHT") * dot;
    let lowest = if place.top { screen.bottom() } else { text.top() } - dots("POPUP_ANSWER_UP") * dot;
    let answer = |above: f32| {
        let bottom = lowest - above * dots("POPUP_ANSWER_STEP") * dot;
        Rect::from_min_max(pos2(right - dots("POPUP_ANSWER_WIDTH") * dot, bottom - dots("POPUP_ANSWER_HEIGHT") * dot), pos2(right, bottom))
    };
    Layout { text, answers: [answer(1.0), answer(0.0)] }
}

/// a five-pointed star, one triangle and one half of its middle for each point: a painter only fills what is convex
fn star(painter: &Painter, middle: Pos2, size: f32, colour: Color32) {
    let at = |step: usize, far: f32| middle + far * egui::Vec2::angled(std::f32::consts::PI * (step as f32 / 5.0 - 0.5));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(middle, colour);
    for step in 0..10 {
        mesh.colored_vertex(at(step, if step % 2 == 0 { size } else { size * 0.45 }), colour);
    }
    for step in 0..10 {
        mesh.add_triangle(0, 1 + step, 1 + (step + 1) % 10);
    }
    painter.add(Shape::mesh(mesh));
}

fn answer(painter: &Painter, area: Rect, dot: f32, text: &str, chosen: bool) {
    let round = CornerRadius::from(dots("POPUP_ANSWER_ROUND") * dot);
    let shadow = |shift: f32, colour: Color32| painter.rect_filled(area.translate(vec2(shift, shift)), round, colour);
    if chosen {
        let glow = colour("POPUP_CHOSEN_GLOW_COLOUR");
        for step in 0..3 {
            let around = area.expand((3.0 + step as f32) * dot);
            painter.rect_filled(around, CornerRadius::from((6.0 + step as f32) * dot), glow.gamma_multiply(0.3));
        }
        painter.rect_filled(area.expand(3.0 * dot), CornerRadius::from(6.5 * dot), glow);
        painter.rect_filled(area.expand(1.8 * dot), CornerRadius::from(5.5 * dot), colour("POPUP_CHOSEN_EDGE_COLOUR"));
        shadow(dot, colour("POPUP_CHOSEN_SHADOW_COLOUR"));
        painter.rect_filled(area, round, colour("POPUP_CHOSEN_COLOUR"));
        let middle = pos2(area.right() - dots("POPUP_STAR_X") * dot, area.center().y);
        let white = colour("POPUP_CHOSEN_TEXT_COLOUR");
        painter.circle_stroke(middle, dots("POPUP_STAR_RING") * dot, Stroke::new(1.3 * dot, white));
        star(painter, middle, dots("POPUP_STAR_SIZE") * dot, white);
    } else {
        shadow(dot, colour("POPUP_ANSWER_SHADOW_COLOUR"));
        painter.rect_filled(area, round, colour("POPUP_ANSWER_COLOUR"));
    }
    let ink = colour(if chosen { "POPUP_CHOSEN_TEXT_COLOUR" } else { "POPUP_ANSWER_TEXT_COLOUR" });
    let left = pos2(area.left() + dots("POPUP_ANSWER_TEXT_X") * dot, area.center().y);
    painter.text(left, egui::Align2::LEFT_CENTER, text, font(dots("POPUP_TEXT_SIZE") * dot), ink);
}

/// the question with its two answers, yes: that one is chosen. Gives the answer that was clicked
pub fn question(ctx: &egui::Context, place: Place, text: &str, yes: bool) -> Option<bool> {
    let dot = place.dot();
    let area = egui::Area::new(egui::Id::new("game question")).order(egui::Order::Foreground).fixed_pos(place.screen.min).constrain(false);
    area.show(ctx, |ui| {
        let width = dots(if place.top { "POPUP_BOX_WIDTH_TOP" } else { "POPUP_BOX_WIDTH_BOTTOM" });
        let mut job = egui::text::LayoutJob::simple(
            text.to_owned(),
            font(dots("POPUP_TEXT_SIZE") * dot),
            colour("POPUP_TEXT_COLOUR"),
            (width - dots("POPUP_TEXT_X") - 8.0) * dot,
        );
        for section in &mut job.sections {
            section.format.line_height = Some(dots("POPUP_LINE_HEIGHT") * dot);
        }
        let words = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
        let layout = layout(place, words.size().y);
        let painter = ui.painter().with_clip_rect(place.screen);
        let opacity = style("POPUP_BOX_OPACITY") as f32 / 255.0;
        let round = CornerRadius { ne: (dots("POPUP_BOX_ROUND") * dot) as u8, ..CornerRadius::ZERO };
        painter.rect_filled(layout.text, round, colour("POPUP_BOX_COLOUR").gamma_multiply(opacity));
        let corner = painter.with_clip_rect(layout.text);
        for part in ["DARK", "RED", "ORANGE"] {
            let of = |what: &str| dots(&format!("POPUP_{part}_{what}")) * dot;
            let middle = pos2(layout.text.left() + of("X"), layout.text.bottom() - of("UP"));
            corner.circle_filled(middle, of("RADIUS"), colour(&format!("POPUP_{part}_COLOUR")));
        }
        let at = pos2(layout.text.left() + dots("POPUP_TEXT_X") * dot, layout.text.center().y - words.size().y / 2.0);
        // the game's letters have a black edge, where they are on the red corner it is needed
        for edge in 0..8 {
            let shift = dot * egui::Vec2::angled(std::f32::consts::TAU * edge as f32 / 8.0);
            painter.galley_with_override_text_color(at + shift, words.clone(), Color32::BLACK);
        }
        painter.galley(at, words, Color32::WHITE);
        let mut clicked = None;
        // the chosen one comes last: its glow is over the other
        for (area, name, says) in [(layout.answers[0], "Yes", true), (layout.answers[1], "No", false)] {
            if says != yes {
                answer(&painter, area, dot, name, false);
            }
            if ui.interact(area, egui::Id::new(("game question", name)), egui::Sense::click()).clicked() {
                clicked = Some(says);
            }
        }
        let (area, name) = if yes { (layout.answers[0], "Yes") } else { (layout.answers[1], "No") };
        answer(&painter, area, dot, name, true);
        clicked
    })
    .inner
}

/// The frame of a small note or box over the game: black and rounded with a red shadow, like an answer that isn't chosen.
pub fn frame(scale: f32) -> egui::Frame {
    egui::Frame::NONE
        .fill(colour("POPUP_ANSWER_COLOUR"))
        .corner_radius(CornerRadius::from(6.0 * scale))
        .stroke(Stroke::new(scale, Color32::from_gray(40)))
        .shadow(egui::Shadow { offset: [(2.0 * scale) as i8, (2.0 * scale) as i8], blur: 0, spread: 0, color: colour("POPUP_ANSWER_SHADOW_COLOUR") })
        .inner_margin(egui::Margin::symmetric((9.0 * scale) as i8, (5.0 * scale) as i8))
}

/// a line in such a frame, that nobody can click
pub fn note(ctx: &egui::Context, id: &str, anchor: egui::Align2, shift: egui::Vec2, text: &str, size: f32) {
    egui::Area::new(egui::Id::new(id)).anchor(anchor, shift).interactable(false).show(ctx, |ui| {
        frame(size / 14.0).show(ui, |ui| {
            let text = egui::RichText::new(text).font(font(size)).color(colour("POPUP_ANSWER_TEXT_COLOUR"));
            ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
        });
    });
}

/// an edge around the box, for the search box while it has the keys
pub fn chosen_edge(painter: &Painter, area: Rect, scale: f32) {
    painter.rect_stroke(area, CornerRadius::from(6.0 * scale), Stroke::new(1.5 * scale, colour("POPUP_CHOSEN_GLOW_COLOUR")), StrokeKind::Outside);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(top: bool) -> Place {
        let size = if top { vec2(800.0, 480.0) } else { vec2(640.0, 480.0) };
        Place { screen: Rect::from_min_size(pos2(30.0, 10.0), size), top }
    }

    #[test]
    fn everything_of_a_question_is_on_the_screen_and_apart() {
        for top in [true, false] {
            for lines in 1..=5 {
                let place = place(top);
                let layout = layout(place, lines as f32 * 34.0);
                let all = [layout.text, layout.answers[0], layout.answers[1]];
                for (index, area) in all.iter().enumerate() {
                    assert!(place.screen.contains_rect(*area), "{top} {lines} {area:?}");
                    for other in &all[index + 1..] {
                        assert!(!area.shrink(0.5).intersects(*other), "{top} {lines}: {area:?} {other:?}");
                    }
                }
            }
        }
    }

    /// a click on an answer gives that one, and the text is laid out with the letters of our own font
    #[test]
    fn a_click_answers() {
        for (says, index) in [(true, 0), (false, 1)] {
            let ctx = egui::Context::default();
            let mut fonts = egui::FontDefinitions::default();
            add_font(&mut fonts);
            ctx.set_fonts(fonts);
            let place = place(true);
            let at = layout(place, 34.0).answers[index].center();
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let mut answer = None;
            for events in [vec![], vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 520.0))), events, ..Default::default() };
                let _ = ctx.run_ui(input, |ui| answer = answer.or(question(ui.ctx(), place, "Skip cutscene?", true)));
            }
            assert_eq!(answer, Some(says));
        }
    }
}

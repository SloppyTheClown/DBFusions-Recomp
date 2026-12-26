//! the little window of the character editor that shows the character in its pose, without the game
//! the drawing is loader/character_preview.rs, a thread does it so the editor stays quick; fix_zakuro.py puts this file into Zakuro

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use zakuro_core::mods::packages::character_editor::Draft;
use zakuro_core::mods::packages::character_preview::{Picture, Pose, Preview, Subject, View};

/// between two pictures: the motions have 30 a second
const PICTURE_TIME: Duration = Duration::from_millis(33);
/// the picture's side in the window, first and when it is dragged, and what is drawn at most
const FIRST_SIDE: f32 = 260.0;
const SMALLEST_SIDE: f32 = 140.0;
const LARGEST_SIDE: f32 = 640.0;
/// how far the character turns for a point the mouse is dragged
const TURN: f32 = 0.012;

/// what a picture is for: a row of a list, or the preview
type Key = egui::Id;

/// behind a character
pub const PICTURE_BACKGROUND: Color32 = Color32::from_rgb(70, 82, 104);

struct Wishes {
    rom: PathBuf,
    pictures: Vec<(Key, Subject, View)>,
}

type Drawn = Vec<(Key, Result<Picture, String>)>;

/// between a window and its thread
#[derive(Default)]
struct Desk {
    wishes: Option<Wishes>,
    /// the thread draws
    is_busy: bool,
    done: Option<Drawn>,
    is_closed: bool,
}

#[derive(Default)]
struct Shared {
    desk: Mutex<Desk>,
    changed: Condvar,
}

impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// draws in a thread of its own, which is there once there was something to draw
#[derive(Default)]
struct Artist(Option<Arc<Shared>>);

impl Artist {
    /// what was drawn since the last time
    fn take(&self) -> Drawn {
        self.0.as_ref().and_then(|shared| shared.desk().done.take()).unwrap_or_default()
    }

    /// these are drawn next, unless the thread still draws: then the next frame asks again, w/ the time it is then
    fn ask(&mut self, rom: &Path, pictures: Vec<(Key, Subject, View)>) {
        let shared = self.0.get_or_insert_with(|| {
            let shared = Arc::new(Shared::default());
            let own = shared.clone();
            std::thread::spawn(move || draw_wishes(&own));
            shared
        });
        let mut desk = shared.desk();
        if !desk.is_busy {
            desk.wishes = Some(Wishes { rom: rom.into(), pictures });
            shared.changed.notify_all();
        }
    }
}

impl Drop for Artist {
    fn drop(&mut self) {
        if let Some(shared) = &self.0 {
            shared.desk().is_closed = true;
            shared.changed.notify_all();
        }
    }
}

/// puts a picture where the one before it was
fn set_texture(ctx: &egui::Context, texture: &mut Option<TextureHandle>, picture: &Picture) {
    let image = ColorImage::from_rgba_premultiplied([picture.size; 2], &picture.rgba);
    match texture {
        Some(texture) => texture.set(image, TextureOptions::LINEAR),
        None => *texture = Some(ctx.load_texture("character preview", image, TextureOptions::LINEAR)),
    }
}

/// the moving pictures in a list of the character editor: the character as each row would make it. Only rows in view are drawn
#[derive(Default)]
pub struct ListPictures {
    artist: Artist,
    /// of the rows in view; without a texture: it can't be drawn, which isn't tried again while the list is open
    rows: HashMap<Key, Option<TextureHandle>>,
    /// this frame's rows
    wishes: Vec<(Key, Subject, View)>,
    seen: Vec<Key>,
    /// since the list opened, so all move together
    began: Option<Instant>,
}

impl ListPictures {
    /// the newest picture of a row in view, and has the next one drawn; size: the picture's side in pixels
    pub fn picture(&mut self, key: Key, subject: Subject, size: usize) -> Option<egui::TextureId> {
        let seconds = self.began.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
        self.seen.push(key);
        let known = self.rows.get(&key);
        if !matches!(known, Some(None)) {
            self.wishes.push((key, subject, View { seconds, turn: 0.0, size }));
        }
        known.and_then(|row| row.as_ref()).map(|texture| texture.id())
    }

    /// once a frame, after the lists
    pub fn finish(&mut self, ctx: &egui::Context, rom: &Path) {
        let (seen, wishes) = (std::mem::take(&mut self.seen), std::mem::take(&mut self.wishes));
        let drawn = self.artist.take();
        if seen.is_empty() {
            self.rows.clear();
            self.began = None;
            return;
        }
        for (key, picture) in drawn {
            match picture {
                Ok(picture) => set_texture(ctx, self.rows.entry(key).or_default(), &picture),
                Err(error) => {
                    log::warn!("a row's picture can't be drawn: {error}");
                    self.rows.insert(key, None);
                }
            }
        }
        self.rows.retain(|key, _| seen.contains(key));
        if !wishes.is_empty() {
            self.artist.ask(rom, wishes);
            ctx.request_repaint_after(PICTURE_TIME);
        }
    }
}

pub struct PreviewWindow {
    artist: Artist,
    texture: Option<TextureHandle>,
    notes: Vec<String>,
    error: Option<String>,
    /// who is shown, and since when
    subject: Option<Subject>,
    began: Instant,
    pose: Pose,
    turn: f32,
}

impl Default for PreviewWindow {
    fn default() -> PreviewWindow {
        PreviewWindow {
            artist: Artist::default(),
            texture: None,
            notes: Vec::new(),
            error: None,
            subject: None,
            began: Instant::now(),
            pose: Pose::Standing,
            turn: 0.0,
        }
    }
}

impl PreviewWindow {
    pub fn show(&mut self, ctx: &egui::Context, draft: &Draft, character: usize, rom: &Path, data_dir: &Path) {
        let Some(name) = draft.characters.get(character).map(|one| one.name.clone()) else { return };
        let screen = ctx.content_rect();
        let start = egui::pos2((screen.right() - FIRST_SIDE - 40.0).max(0.0), screen.top() + 90.0);
        egui::Window::new("Preview")
            .id(egui::Id::new("character preview"))
            .default_pos(start)
            .default_size([FIRST_SIDE, FIRST_SIDE + 60.0])
            .min_size([SMALLEST_SIDE, SMALLEST_SIDE + 60.0])
            .max_size([LARGEST_SIDE, LARGEST_SIDE + 60.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.pose, Pose::Standing, "Standing pose");
                    ui.selectable_value(&mut self.pose, Pose::Second, "Second pose");
                });
                self.follow(draft, character);
                let Some(subject) = draft.subject(character, self.pose, data_dir) else { return };
                let space = ui.available_size();
                // room for the line under it
                let side = space.x.min(space.y - 22.0).clamp(SMALLEST_SIDE, LARGEST_SIDE);
                let (place, response) = place_to_turn(ui, egui::vec2(space.x.max(side), side), &mut self.turn);
                let pixels = (side * ctx.pixels_per_point()).clamp(SMALLEST_SIDE, LARGEST_SIDE) as usize;
                self.ask(ctx, subject, rom, pixels);
                ui.painter().rect_filled(place, 4.0, PICTURE_BACKGROUND);
                let square = egui::Rect::from_center_size(place.center(), egui::Vec2::splat(side));
                match (&self.error, &self.texture) {
                    (Some(error), _) => {
                        let words = egui::Label::new(egui::RichText::new(error).color(Color32::WHITE)).wrap();
                        ui.put(square.shrink(8.0), words);
                    }
                    (None, Some(texture)) => {
                        let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                        ui.painter().image(texture.id(), square, whole, Color32::WHITE);
                    }
                    (None, None) => drop(ui.put(square, egui::Spinner::new())),
                }
                response.on_hover_text("Drag to turn, double-click for the front.");
                let words = if self.notes.is_empty() { egui::RichText::new(name).weak() } else { egui::RichText::new(self.notes.join(" ")).color(Color32::LIGHT_RED) };
                ui.add(egui::Label::new(words).truncate()).on_hover_text(
                    "Drawn from the game's files. The light is not quite the game's, and models that another installed mod replaces look as the game has them.",
                );
            });
    }

    /// a pose that was just picked is the one to show
    fn follow(&mut self, draft: &Draft, character: usize) {
        let (Some(before), Some(now)) = (&self.subject, draft.subject(character, self.pose, Path::new(""))) else { return };
        if before.look != now.look || before.parts != now.parts {
            return;
        }
        if before.poses[0] != now.poses[0] {
            self.pose = Pose::Standing;
        } else if before.poses[1] != now.poses[1] {
            self.pose = Pose::Second;
        }
    }

    /// takes what the thread has drawn and has the next picture made
    fn ask(&mut self, ctx: &egui::Context, subject: Subject, rom: &Path, size: usize) {
        if self.subject.as_ref() != Some(&subject) {
            self.subject = Some(subject.clone());
            self.began = Instant::now();
            // what was wrong may be right now
            self.error = None;
        }
        for (_, picture) in self.artist.take() {
            match picture {
                Ok(picture) => {
                    set_texture(ctx, &mut self.texture, &picture);
                    self.notes = picture.notes;
                }
                // it stays until something is changed, instead of being tried again and again
                Err(error) => self.error = Some(error),
            }
        }
        if self.error.is_some() {
            return;
        }
        let view = View { seconds: self.began.elapsed().as_secs_f32(), turn: self.turn, size };
        self.artist.ask(rom, vec![(Key::NULL, subject, view)]);
        ctx.request_repaint_after(PICTURE_TIME);
    }
}

/// the thread: draws the newest wishes until the window is gone
fn draw_wishes(shared: &Shared) {
    let mut opened: Option<(PathBuf, Result<Preview, String>)> = None;
    loop {
        let wishes = {
            let mut desk = shared.desk();
            loop {
                if desk.is_closed {
                    return;
                }
                if let Some(wishes) = desk.wishes.take() {
                    desk.is_busy = true;
                    break wishes;
                }
                desk = shared.changed.wait(desk).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let mut draw = |subject: &Subject, view: &View| {
            // a mod's file that isn't as it should be must not end the preview
            let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if opened.as_ref().is_none_or(|(rom, _)| *rom != wishes.rom) {
                    opened = Some((wishes.rom.clone(), Preview::open(&wishes.rom)));
                }
                match &mut opened {
                    Some((_, Ok(preview))) => preview.draw(subject, view),
                    Some((_, Err(error))) => Err(error.clone()),
                    None => Err("The game isn't open.".into()),
                }
            }));
            drawn.unwrap_or_else(|_| Err("This character can't be drawn.".into()))
        };
        let done = wishes.pictures.iter().map(|(key, subject, view)| (*key, draw(subject, view))).collect();
        let mut desk = shared.desk();
        desk.is_busy = false;
        desk.done = Some(done);
    }
}

/// room for the picture, dragging over it turns the character and a double click shows the front again
fn place_to_turn(ui: &mut egui::Ui, size: egui::Vec2, turn: &mut f32) -> (egui::Rect, egui::Response) {
    let (place, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    if response.dragged() {
        // what is nearest to the person goes where the mouse goes (user 2026-12-22: it was the other way round)
        *turn -= response.drag_delta().x * TURN;
    }
    if response.double_clicked() {
        *turn = 0.0;
    }
    (place, response)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a row that can't be drawn is tried once, and forgotten when the list closes
    #[test]
    fn a_list_asks_for_the_rows_in_view() {
        let ctx = egui::Context::default();
        let subject = Subject { look: Vec::new(), parts: Vec::new(), package: None, data_dir: PathBuf::new(), body_class: 0, poses: [0; 2], pose: Pose::Standing };
        let (mut pictures, row, rom) = (ListPictures::default(), Key::new("row"), Path::new("no such game.3ds"));
        let end = Instant::now() + Duration::from_secs(10);
        while !pictures.rows.contains_key(&row) {
            assert!(Instant::now() < end, "no answer");
            assert!(pictures.picture(row, subject.clone(), 8).is_none());
            pictures.finish(&ctx, rom);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(pictures.picture(row, subject, 8).is_none());
        assert!(pictures.wishes.is_empty(), "tried again");
        pictures.finish(&ctx, rom);
        pictures.finish(&ctx, rom);
        assert!(pictures.rows.is_empty() && pictures.began.is_none());
    }

    #[test]
    fn dragging_turns_and_a_double_click_shows_the_front() {
        let ctx = egui::Context::default();
        let mut turn = 0.0;
        let mut time = 0.0;
        let mut frame = |turn: &mut f32, wait: f64, events: Vec<egui::Event>| {
            time += wait;
            let input = egui::RawInput { time: Some(time), events, ..Default::default() };
            ctx.run_ui(input, |ui| drop(place_to_turn(ui, egui::vec2(200.0, 200.0), turn))).drop_without_applying_deltas();
        };
        let button = |x: f32, pressed| egui::Event::PointerButton {
            pos: egui::pos2(x, 100.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let to = |x: f32| egui::Event::PointerMoved(egui::pos2(x, 100.0));
        frame(&mut turn, 0.05, vec![to(50.0)]);
        frame(&mut turn, 0.05, vec![button(50.0, true)]);
        for x in [70.0, 90.0, 110.0] {
            frame(&mut turn, 0.05, vec![to(x)]);
        }
        frame(&mut turn, 0.05, vec![button(110.0, false)]);
        assert!((turn + 60.0 * TURN).abs() < 1e-3, "turned by {turn}");
        // the pointer alone turns nothing
        frame(&mut turn, 0.05, vec![to(60.0)]);
        assert!((turn + 60.0 * TURN).abs() < 1e-3);
        // long after the drag's own click, so they only count w/ each other
        for (wait, pressed) in [(1.0, true), (0.05, false), (0.05, true), (0.05, false)] {
            frame(&mut turn, wait, vec![button(60.0, pressed)]);
        }
        assert_eq!(turn, 0.0);
    }
}

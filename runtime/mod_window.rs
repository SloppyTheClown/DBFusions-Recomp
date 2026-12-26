//! the pages of the mod loader (mod_loader.rs) for the mod packages in <data>/mods: installs, orders, switches and removes them;
//! and for the game's features and the profiles. What is done w/ the files is in loader/mod_library.rs
//! fix_zakuro.py puts this file into the port's copy of Zakuro

use std::path::{Path, PathBuf};

use egui::{Color32, RichText};
use zakuro_core::mods::packages::library::{change, Change, Content, Library, Mod, Refusal};
use zakuro_core::mods::packages::{features, profiles, session, Place};

/// how many conflicts are listed, and things in a folder of the contents; texture packs can have thousands
const CONFLICTS_SHOWN: usize = 100;
const CONTENTS_SHOWN: usize = 200;
/// a mod w/ no more than this is shown w/ everything open
const FEW_CONTENTS: usize = 12;

/// what was clicked
#[derive(Debug, Clone, PartialEq)]
pub enum ModAction {
    /// ask for zips, then Install
    Choose,
    /// put these in; older: also in place of newer versions
    Install { zips: Vec<PathBuf>, older: bool },
    Change(Change),
    /// look at the folder again
    Read,
    /// show the folder
    Folder,
    /// the running game starts again
    Restart,
    /// ask where to, then write the mod w/o its files: its id and a name for the file
    SaveRecipe { id: String, name: String },
    /// ask where to, then write the mod with its models repaired: as above
    SaveRepaired { id: String, name: String },
    /// open it in the character editor
    Edit { id: String },
    Profile(ProfileAction),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ProfileAction {
    /// this one, None is the main one
    Use(Option<String>),
    Create(String),
    /// ask where to, then write the one in use; its name
    Export(String),
    /// ask for a zip
    Import,
}

/// what needs a second click
#[derive(Clone, PartialEq)]
enum Sure {
    Restart,
    Remove(String),
    Avatar(String, String),
}

pub struct ModWindow {
    data_dir: PathBuf,
    library: Result<Library, String>,
    /// the mods the running game was started with, None when it doesn't run
    in_use: Option<Vec<String>>,
    /// the mod whose details are shown
    chosen: Option<String>,
    sure: Option<Sure>,
    /// how the last clicks went: was it done, what to tell
    results: Vec<(bool, String)>,
    /// zips that were refused because a newer version is there
    older: Vec<PathBuf>,
    /// typed for a new profile
    new_profile: String,
}

const CAUTION: &str = "\u{26A0}";

/// is there something a player should know before using this mod
fn has_warning(one: &Mod) -> bool {
    !one.problems.is_empty() || one.on && (!one.missing.is_empty() || one.left_out.is_some())
}

fn red(text: impl Into<String>) -> RichText {
    RichText::new(text).color(Color32::LIGHT_RED)
}

impl ModWindow {
    pub fn new(data_dir: &Path) -> ModWindow {
        ModWindow {
            data_dir: data_dir.to_owned(),
            library: Library::open(data_dir),
            in_use: session::in_use(data_dir),
            chosen: None,
            sure: None,
            results: Vec::new(),
            older: Vec::new(),
            new_profile: String::new(),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn is_game_running(&self) -> bool {
        self.in_use.is_some()
    }

    /// in red when it went wrong
    pub fn tell(&mut self, result: Result<String, String>) {
        self.results = vec![match result {
            Ok(text) => (true, text),
            Err(text) => (false, text),
        }];
    }

    /// every second: the game may have been started or closed, then what is new has its numbers
    pub fn look_at_game(&mut self) {
        let in_use = session::in_use(&self.data_dir);
        if in_use != self.in_use {
            self.in_use = in_use;
            self.library = Library::open(&self.data_dir);
        }
    }

    /// a button whose second click counts
    fn sure_button(&mut self, ui: &mut egui::Ui, what: Sure, words: &str, again: &str) -> bool {
        let is_second = self.sure.as_ref() == Some(&what);
        let text = if is_second { red(again) } else { RichText::new(words) };
        if !ui.button(text).clicked() {
            return false;
        }
        self.sure = if is_second { None } else { Some(what) };
        is_second
    }

    /// what the sign beside the title is for. Of a mod that is off too: to know it before it is used (user, 2026-12-24)
    fn warnings(ui: &mut egui::Ui, one: &Mod, actions: &mut Vec<ModAction>) {
        if !has_warning(one) {
            return;
        }
        ui.label(RichText::new(format!("{CAUTION} What is wrong with this mod")).strong().color(Color32::YELLOW));
        ui.indent("warnings", |ui| {
            if one.on {
                for missing in &one.missing {
                    ui.label(format!("It {missing}"));
                }
                if let Some(reason) = &one.left_out {
                    ui.label(format!("Left out when the game last started: {reason}"));
                }
            }
            for problem in &one.problems {
                ui.label(format!("{}.", problem.text));
            }
            if one.problems.iter().any(|problem| problem.is_serious) {
                ui.label(red("The game may crash with it. Only its maker can help that, by saving the model again."));
            }
            if one.problems.iter().any(|problem| !problem.is_serious) {
                ui.label("The game could crash with that, so what is missing is added each time it starts. The zip stays as it is.");
                let words = "Writes this mod once more, with its models repaired. For its maker, or to use it elsewhere.";
                if ui.button("Save a repaired copy…").on_hover_text(words).clicked() {
                    actions.push(ModAction::SaveRepaired { id: one.id.clone(), name: one.file.trim_end_matches(".zip").to_string() });
                }
            }
        });
        ui.add_space(4.0);
    }

    fn details(&mut self, ui: &mut egui::Ui, one: &Mod, actions: &mut Vec<ModAction>) {
        Self::warnings(ui, one, actions);
        for (what, text) in &one.about {
            let line = if what.is_empty() { text.clone() } else { format!("{what}: {text}") };
            ui.label(line);
        }
        ui.add_space(4.0);
        ui.label("Contents");
        ui.indent("contents", |ui| {
            egui::CollapsingHeader::new(&one.file).default_open(true).show(ui, |ui| {
                let contents: Vec<&Content> = one.contents.iter().collect();
                tree(ui, &contents, 0, contents.len() <= FEW_CONTENTS);
            });
        });
        for file in &one.unused {
            ui.label(RichText::new(format!("Not used, the same mod: {file}")).weak());
        }
        for choice in &one.choices {
            ui.horizontal_wrapped(|ui| {
                ui.label(&choice.key);
                let places = [(Place::New, "New part".to_string()), (Place::Replace, format!("In place of {}", choice.replaces))];
                for (place, words) in places {
                    if ui.radio(choice.place == place, words).clicked() && choice.place != place {
                        actions.push(ModAction::Change(Change::Put { id: one.id.clone(), key: choice.key.clone(), place }));
                    }
                }
            });
        }
        for avatar in &one.avatars {
            if self.in_use.is_some() {
                ui.label(RichText::new(format!("Close the game to put {} into your save.", avatar.name)).weak());
                continue;
            }
            let words = format!("Put {} into your save", avatar.name);
            let again = format!("Click again to replace {}", avatar.replaces);
            if self.sure_button(ui, Sure::Avatar(one.id.clone(), avatar.key.clone()), &words, &again) {
                actions.push(ModAction::Change(Change::PutAvatar { id: one.id.clone(), key: avatar.key.clone() }));
            }
        }
        if ui.button("Edit characters…").on_hover_text("Change its characters, or add some.").clicked() {
            actions.push(ModAction::Edit { id: one.id.clone() });
        }
        let recipe = "For sharing. Most mods are somebody else's work, which you shouldn't upload yourself. A recipe is a small zip with only \
            the steps. Whoever installs it downloads the original from its author, and the loader makes the same mod from the two.";
        if ui.button("Save as recipe…").on_hover_text(recipe).clicked() {
            actions.push(ModAction::SaveRecipe { id: one.id.clone(), name: one.file.trim_end_matches(".zip").to_string() });
        }
        if self.sure_button(ui, Sure::Remove(one.id.clone()), "Remove", "Click again to delete the zip") {
            actions.push(ModAction::Change(Change::Remove { id: one.id.clone() }));
        }
        ui.add_space(6.0);
    }

    fn list(&mut self, ui: &mut egui::Ui, library: &Library, actions: &mut Vec<ModAction>) {
        let last = library.mods.len().saturating_sub(1);
        for (index, one) in library.mods.iter().enumerate() {
            ui.horizontal(|ui| {
                for (words, up, can) in [("⬆", true, index > 0), ("⬇", false, index < last)] {
                    if ui.add_enabled(can, egui::Button::new(words).small()).clicked() {
                        actions.push(ModAction::Change(Change::Move { id: one.id.clone(), up }));
                    }
                }
                let mut on = one.on;
                if ui.checkbox(&mut on, &one.title).changed() {
                    actions.push(ModAction::Change(Change::Switch { id: one.id.clone(), on }));
                }
                // no more than a sign here, lines below the title were small and could belong to either mod (user, 2026-12-25)
                if has_warning(one) {
                    let sign = egui::Label::new(RichText::new(CAUTION).size(18.0).color(Color32::YELLOW)).sense(egui::Sense::click());
                    if ui.add(sign).on_hover_text("Something is wrong with this mod, its Details say what.").clicked() {
                        self.chosen = Some(one.id.clone());
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_chosen = self.chosen.as_ref() == Some(&one.id);
                    if ui.selectable_label(is_chosen, "Details").clicked() {
                        self.chosen = if is_chosen { None } else { Some(one.id.clone()) };
                        self.sure = None;
                    }
                });
            });
            if self.chosen.as_ref() == Some(&one.id) {
                ui.indent(&one.id, |ui| self.details(ui, one, actions));
            }
        }
    }

    /// how the last clicks went, and the running game's restart when it has other mods; above every page
    pub fn news(&mut self, ui: &mut egui::Ui) -> Vec<ModAction> {
        let mut actions = Vec::new();
        for (is_done, text) in &self.results {
            ui.label(if *is_done { RichText::new(text) } else { red(text) });
        }
        if !self.older.is_empty() && ui.button("Install the older version anyway").clicked() {
            actions.push(ModAction::Install { zips: self.older.clone(), older: true });
        }
        let is_changed = match (&self.library, &self.in_use) {
            (Ok(library), Some(in_use)) => library.is_changed(in_use),
            _ => false,
        };
        if is_changed {
            ui.label(RichText::new("The game still has the mods and features it was started with.").color(Color32::YELLOW));
            // in a line of its own: w/ the longer words it would move away from under the pointer
            if self.sure_button(ui, Sure::Restart, "Restart the game", "Click again, what you haven't saved is lost") {
                actions.push(ModAction::Restart);
            }
        }
        actions
    }

    pub fn mods_page(&mut self, ui: &mut egui::Ui) -> Vec<ModAction> {
        let mut actions = Vec::new();
        ui.horizontal(|ui| {
            if ui.button("Install…").on_hover_text("Choose the zips of one or more mods. They are copied, you can delete the downloads.").clicked() {
                actions.push(ModAction::Choose);
            }
            if ui.button("Read again").on_hover_text("For zips you have put into the folder yourself.").clicked() {
                actions.push(ModAction::Read);
            }
            if ui.button("Open the folder").clicked() {
                actions.push(ModAction::Folder);
            }
        });
        // out of self while it is shown, put back below
        let library = match std::mem::replace(&mut self.library, Err(String::new())) {
            Ok(library) => library,
            Err(error) => {
                ui.label(red(format!("The mods can't be changed: {error}")));
                self.library = Err(error);
                return actions;
            }
        };
        ui.separator();
        if library.mods.is_empty() {
            ui.label("No mods are installed.");
        } else {
            ui.label(RichText::new("Where two mods change the same thing, the lower one wins.").weak());
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            self.list(ui, &library, &mut actions);
            for (file, error) in &library.refused {
                ui.label(red(format!("{file} can't be used: {error}")));
            }
            let count = library.conflicts.len();
            if count > 0 {
                ui.add_space(4.0);
                ui.collapsing(format!("In more than one mod ({count})"), |ui| {
                    for conflict in library.conflicts.iter().take(CONFLICTS_SHOWN) {
                        ui.label(RichText::new(&conflict.what).small());
                        ui.label(RichText::new(format!("    {} wins over {}", conflict.winner, conflict.loser)).small().weak());
                    }
                    if count > CONFLICTS_SHOWN {
                        ui.label(format!("and {} more", count - CONFLICTS_SHOWN));
                    }
                });
            }
        });
        self.library = Ok(library);
        actions
    }

    /// the port's own additions, and the profiles
    pub fn options_page(&mut self, ui: &mut egui::Ui) -> Vec<ModAction> {
        let mut actions = Vec::new();
        ui.strong("Game features");
        match features::off(&self.data_dir) {
            Ok(off) => {
                for (name, title) in features::FEATURES {
                    let mut on = !off.contains(name);
                    if ui.checkbox(&mut on, title).changed() {
                        actions.push(ModAction::Change(Change::Feature { name: name.to_string(), on }));
                    }
                }
                ui.label(RichText::new("A mod that needs one of them turns it on.").weak());
            }
            Err(error) => drop(ui.label(red(error))),
        }
        ui.add_space(10.0);
        ui.strong("Profiles");
        ui.label(RichText::new("Each profile has its own save and its own mods. \"Start the game\" uses the one chosen here.").weak());
        let (main, used) = profiles::of(&self.data_dir);
        for name in [None].into_iter().chain(profiles::list(&main).into_iter().map(Some)) {
            let is_used = name == used;
            if ui.radio(is_used, name.as_deref().unwrap_or(profiles::MAIN)).clicked() && !is_used {
                actions.push(ModAction::Profile(ProfileAction::Use(name)));
            }
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_profile).hint_text("Name").desired_width(160.0));
            if ui.add_enabled(!self.new_profile.trim().is_empty(), egui::Button::new("Add a profile")).clicked() {
                actions.push(ModAction::Profile(ProfileAction::Create(std::mem::take(&mut self.new_profile))));
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Export this profile…").on_hover_text("One zip with its mods, their order and the save, to take to another computer.").clicked() {
                actions.push(ModAction::Profile(ProfileAction::Export(used.unwrap_or_else(|| profiles::MAIN.into()))));
            }
            if ui.button("Import a profile…").on_hover_text("Comes in as a new one, yours stay as they are.").clicked() {
                actions.push(ModAction::Profile(ProfileAction::Import));
            }
        });
        actions
    }

    /// does it, one line for each in results
    fn apply(&mut self, changes: Vec<Change>) {
        self.results.clear();
        self.older.clear();
        for wanted in changes {
            match change(&self.data_dir, &wanted) {
                Ok(text) => self.results.push((true, text)),
                Err(Refusal::Older(text)) => {
                    self.results.push((false, text));
                    if let Change::Install { zip, .. } = wanted {
                        self.older.push(zip);
                    }
                }
                Err(Refusal::Other(text)) => self.results.push((false, text)),
            }
        }
    }

    /// all but what needs a file dialog, which the loader asks first
    pub fn act(&mut self, action: ModAction) {
        self.sure = None;
        match action {
            ModAction::Install { zips, older } => self.apply(zips.into_iter().map(|zip| Change::Install { zip, older }).collect()),
            ModAction::Change(change) => self.apply(vec![change]),
            ModAction::Restart => {
                let asked = session::ask_restart(&self.data_dir);
                self.tell(asked.map(|()| "The game starts again.".to_string()));
            }
            ModAction::Profile(ProfileAction::Use(name)) => {
                let (main, _) = profiles::of(&self.data_dir);
                *self = ModWindow::new(&profiles::folder(&main, name.as_deref()));
            }
            ModAction::Profile(ProfileAction::Create(name)) => {
                let (main, _) = profiles::of(&self.data_dir);
                match profiles::create(&main, &name) {
                    Ok(folder) => *self = ModWindow::new(&folder),
                    Err(error) => self.tell(Err(error)),
                }
            }
            _ => self.apply(Vec::new()),
        }
        self.library = Library::open(&self.data_dir);
    }
}

/// what is in a mod, w/ everything that has the same words at `depth` under them
fn tree(ui: &mut egui::Ui, contents: &[&Content], depth: usize, is_open: bool) {
    let mut groups: Vec<(&str, Vec<&Content>)> = Vec::new();
    let mut places = std::collections::HashMap::new();
    for &content in contents {
        let Some(words) = content.path.get(depth) else { continue };
        let index = *places.entry(words.as_str()).or_insert_with(|| {
            groups.push((words, Vec::new()));
            groups.len() - 1
        });
        groups[index].1.push(content);
    }
    let count = groups.len();
    for (words, inside) in groups.into_iter().take(CONTENTS_SHOWN) {
        if inside.iter().all(|content| content.path.len() == depth + 1) {
            for content in inside {
                let note = if content.note.is_empty() { String::new() } else { format!(": {}", content.note) };
                ui.label(format!("{words}{note}"));
            }
        } else {
            let title = if depth == 0 { format!("{words} ({})", inside.len()) } else { words.to_string() };
            let header = egui::CollapsingHeader::new(title).id_salt(words).default_open(is_open);
            header.show(ui, |ui| tree(ui, &inside, depth + 1, is_open));
        }
    }
    if count > CONTENTS_SHOWN {
        ui.label(format!("and {} more", count - CONTENTS_SHOWN));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, Rect, Shape, Vec2};

    /// the window w/ a player in front of it, who clicks on the words they see
    struct Player {
        ctx: egui::Context,
        window: ModWindow,
        data: PathBuf,
    }

    impl Player {
        fn frame(&mut self, events: Vec<Event>) -> Vec<(String, Rect)> {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 1000.0));
            let mut actions = Vec::new();
            let input = egui::RawInput { screen_rect: Some(screen), events, focused: true, ..Default::default() };
            let mut output = self.ctx.clone().run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    actions.extend(self.window.news(ui));
                    actions.extend(self.window.mods_page(ui));
                });
            });
            let shapes = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            for action in actions {
                self.window.act(action);
            }
            let texts = shapes.into_iter().filter_map(|shape| match shape.shape {
                Shape::Text(text) => Some((text.galley.text().to_owned(), text.visual_bounding_rect(), shape.clip_rect)),
                _ => None,
            });
            texts.filter(|(_, at, clip)| clip.intersects(*at)).map(|(text, at, _)| (text, at)).collect()
        }

        /// what's in sight once everything has stopped moving
        fn sees(&mut self) -> Vec<(String, Rect)> {
            (0..30).map(|_| self.frame(Vec::new())).last().unwrap()
        }

        fn reads(&mut self, words: &str) -> bool {
            self.sees().iter().any(|(text, _)| text.contains(words))
        }

        fn click_at(&mut self, at: Pos2) {
            let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.frame(vec![Event::PointerMoved(at)]);
            self.frame(vec![press(true)]);
            self.frame(vec![press(false)]);
        }

        fn find(&mut self, words: &str) -> Rect {
            let seen = self.sees();
            let found = seen.iter().find(|(text, _)| text.starts_with(words));
            found.unwrap_or_else(|| panic!("no {words:?} in {:?}", seen.iter().map(|(text, _)| text).collect::<Vec<_>>())).1
        }

        fn click(&mut self, words: &str) {
            let at = self.find(words).center();
            self.click_at(at);
        }

        /// the button in the row of this mod
        fn click_in_row(&mut self, words: &str, button: &str) {
            // not what was last done, which starts w/ the same words
            let row = self.sees().into_iter().find(|(text, _)| text == words).unwrap().1.center().y;
            let found = self.sees().into_iter().find(|(text, at)| text == button && (at.center().y - row).abs() < 8.0).unwrap().1;
            self.click_at(found.center());
        }

        fn install(&mut self, zip: &Path) {
            self.window.act(ModAction::Install { zips: vec![zip.to_owned()], older: false });
        }

        fn order(&self) -> String {
            std::fs::read_to_string(self.data.join("mods/mods.json")).unwrap()
        }
    }

    /// a stored zip w/ only a mod.json: a part is in there as an empty file
    fn package(folder: &Path, id: &str, name: &str, version: &str) -> PathBuf {
        let json = format!(
            r#"{{"format": 1, "id": "{id}", "name": "{name}", "version": "{version}", "game": "2.2.0", "author": "Somebody", "items": [
                {{"type": "part", "key": "hair", "kind": "hair", "file": "hair", "replace": "hair_001a", "place": "replace"}}]}}"#
        );
        let path = folder.join(format!("{name}-{version}-download.zip"));
        std::fs::write(&path, stored_zip(&[("mod.json", json.as_bytes()), ("hair", b"")])).unwrap();
        path
    }

    /// this crate has no zip writer
    fn stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut zip, mut list) = (Vec::new(), Vec::new());
        for (name, content) in files {
            let crc = content.iter().fold(!0u32, |crc, byte| {
                (0..8).fold(crc ^ *byte as u32, |crc, _| (crc >> 1) ^ if crc & 1 == 1 { 0xEDB8_8320 } else { 0 })
            });
            let mut entry = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]; // version 2.0, stored, 1980-01-01
            entry.extend((!crc).to_le_bytes());
            entry.extend([content.len() as u32, content.len() as u32].iter().flat_map(|size| size.to_le_bytes()));
            entry.extend([name.len() as u16, 0].iter().flat_map(|size| size.to_le_bytes()));
            let at = zip.len() as u32;
            zip.extend(b"PK\x03\x04");
            zip.extend(&entry);
            zip.extend(name.bytes().chain(content.iter().copied()));
            list.extend(b"PK\x01\x02\x14\x00");
            list.extend(&entry);
            list.extend([0; 10]); // no comment, first disk, no attributes
            list.extend(at.to_le_bytes());
            list.extend(name.bytes());
        }
        let (at, size, count) = (zip.len() as u32, list.len() as u32, files.len() as u16);
        zip.extend(list);
        zip.extend(b"PK\x05\x06\0\0\0\0");
        zip.extend([count, count].iter().flat_map(|count| count.to_le_bytes()));
        zip.extend([size, at].iter().flat_map(|number| number.to_le_bytes()));
        zip.extend([0, 0]);
        zip
    }

    /// all a player does in it
    #[test]
    fn the_window_installs_orders_and_removes_mods() {
        let data = std::env::temp_dir().join(format!("fusions-mod-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let (one, two) = ("11111111-1111-4111-8111-111111111111", "22222222-2222-4222-8222-222222222222");
        let mut player = Player { ctx: egui::Context::default(), window: ModWindow::new(&data), data: data.clone() };
        assert!(player.reads("No mods are installed."));
        assert!(!player.reads("Restart the game"));

        player.install(&package(&data, one, "One", "1.1.0"));
        player.install(&package(&data, two, "Two", "1.0.0"));
        assert!(player.reads("Two 1.0.0 is installed."));
        assert!(player.reads("In more than one mod (1)"));
        player.click("In more than one mod");
        assert!(player.reads("Two 1.0.0 wins over One 1.1.0"));
        player.click_in_row("One 1.1.0", "⬇");
        assert!(player.reads("One 1.1.0 wins over Two 1.0.0"));
        player.click_in_row("One 1.1.0", "⬆");
        assert!(player.reads("Two 1.0.0 wins over One 1.1.0"));

        // the running game has none of them, two clicks start it again
        player.window.in_use = Some(Vec::new());
        let button = player.find("Restart the game").center();
        player.click_at(button);
        assert!(!session::restart_wanted(&data));
        assert!(player.reads("Click again, what"));
        player.click_at(button);
        assert!(session::restart_wanted(&data));
        assert!(player.reads("The game starts again."));

        // an older one needs a second yes
        player.install(&package(&data, one, "One", "1.0.0"));
        assert!(player.reads("One 1.1.0 is installed, this is older: One 1.0.0."));
        player.click("Install the older version anyway");
        assert!(player.reads("One 1.0.0 is installed, in place of One 1.1.0."));
        assert!(!player.reads("Install the older"));

        player.click_in_row("One 1.0.0", "Details");
        assert!(player.reads("Author: Somebody"));
        player.click("New part");
        assert!(player.order().contains(r#""hair": "new""#));
        assert!(!player.reads("In more than one mod"));
        assert!(player.reads("Contents"));
        assert!(player.reads("One-1.0.0.zip"));
        assert!(player.reads("Parts (1)"));
        assert!(player.reads("hair: new hair, gets its number when the game starts"));
        assert!(!player.reads("Packed by"));

        player.click_in_row("Two 1.0.0", "Two 1.0.0");
        assert!(player.order().contains(r#""enabled": false"#));

        // what is wrong with a mod: a sign beside its title, the words in its details
        let Ok(library) = &mut player.window.library else { panic!() };
        library.mods.iter_mut().for_each(|one| one.problems.clear()); // the empty hair isn't a model
        assert!(!player.reads(CAUTION));
        let problem = |text: &str, is_serious| zakuro_core::mods::packages::model_repair::Problem { text: text.into(), is_serious };
        let Ok(library) = &mut player.window.library else { panic!() };
        library.mods[1].problems = vec![problem("legs.jmdl has only 1 of the 3 textures it says it has", false)];
        let row = player.sees().into_iter().find(|(text, _)| text == "Two 1.0.0").unwrap().1.center().y;
        assert!((player.find(CAUTION).center().y - row).abs() < 8.0);
        assert!(!player.reads("legs.jmdl"));
        player.click(CAUTION);
        assert!(player.reads("legs.jmdl has only 1 of the 3 textures it says it has.") && player.reads("Save a repaired copy"));
        let Ok(library) = &mut player.window.library else { panic!() };
        library.mods[1].problems = vec![problem("legs.jmdl is damaged", true)];
        assert!(player.reads("Only its maker can help that") && !player.reads("Save a repaired copy"));
        let Ok(library) = &mut player.window.library else { panic!() };
        library.mods[1].problems.clear();
        player.click_in_row("One 1.0.0", "Details");

        player.click("Remove");
        assert!(data.join("mods/One-1.0.0.zip").is_file());
        player.click("Click again to delete the zip");
        assert!(!data.join("mods/One-1.0.0.zip").exists());
        assert!(player.reads("One 1.0.0 is removed."));

        std::fs::write(data.join("mods/mods.json"), "{").unwrap();
        player.click("Read again");
        assert!(player.reads("The mods can't be changed"));
        std::fs::remove_dir_all(&data).unwrap();
    }
}

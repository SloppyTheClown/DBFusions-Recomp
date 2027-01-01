//! the cheats window for scripts.rs, its list and its editor. fix_zakuro.py puts this file into the port's copy of Zakuro as
//! a child of menus.rs

use egui::{Color32, RichText};
use zakuro_core::cheats::scripts::{file_name, Scripts};

use super::{Action, Menus};

/// what a new script starts as, works as it is
const TEMPLATE: &str = r#"-- Each cheat { ... } adds one entry to the list. "Folder / Name" puts it in a folder.
-- run is called every frame while the cheat is on. Give it every = 60 to run only once a second.
-- What else there is to call: open library.lua in "Script files".

cheat {
  name = "My cheats / 999 energies while L is held",
  notes = "Shown when the mouse is over the cheat",
  run = function()
    if pad.held("L") then
      for energy = 1, 5 do save.set_energy(energy, 999) end
    end
  end,
}
"#;

/// what was clicked in the cheats window
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptAction {
    /// turn the cheat at this index on or off
    Switch(usize, bool),
    /// open this file in the editor
    Edit(String),
    /// write what's in the editor
    Save,
    /// take the player's version of the file in the editor away
    Delete,
    /// read all files again
    Reload,
}

/// the script in the editor
pub struct Editor {
    /// the file's name, what the player types while it's new
    name: String,
    text: String,
    new: bool,
    /// Delete was clicked once
    sure: bool,
    /// why it couldn't be written
    problem: Option<String>,
}

/// one cheat in the list: its index, what's left of its name
type Entry<'a> = (usize, &'a str);

/// the list by folder, names are "Folder / Folder / Cheat"
fn folders(ui: &mut egui::Ui, scripts: &Scripts, cheats: &[Entry], actions: &mut Vec<ScriptAction>) {
    let mut shown: Vec<&str> = Vec::new();
    for &(index, name) in cheats {
        let Some((folder, _)) = name.split_once(" / ") else {
            entry(ui, scripts, index, name, actions);
            continue;
        };
        if shown.contains(&folder) {
            continue;
        }
        shown.push(folder);
        let inside: Vec<Entry> = cheats
            .iter()
            .filter_map(|&(index, name)| name.split_once(" / ").filter(|(of, _)| *of == folder).map(|(_, rest)| (index, rest)))
            .collect();
        let on = inside.iter().filter(|(index, _)| scripts.cheats[*index].on).count();
        let mut title = RichText::new(if on > 0 { format!("{folder} ({on} on)") } else { folder.to_owned() });
        if inside.iter().any(|(index, _)| scripts.cheats[*index].error.is_some()) {
            title = title.color(Color32::LIGHT_RED);
        }
        egui::CollapsingHeader::new(title).id_salt(folder).show(ui, |ui| folders(ui, scripts, &inside, actions));
    }
}

fn entry(ui: &mut egui::Ui, scripts: &Scripts, index: usize, name: &str, actions: &mut Vec<ScriptAction>) {
    let cheat = &scripts.cheats[index];
    ui.horizontal(|ui| {
        let mut on = cheat.on;
        let mut response = ui.checkbox(&mut on, name);
        if !cheat.notes.is_empty() {
            response = response.on_hover_text(&cheat.notes);
        }
        if response.changed() {
            actions.push(ScriptAction::Switch(index, on));
        }
        if ui.small_button("Edit").on_hover_text(format!("Open {}, the script it's in", cheat.file)).clicked() {
            actions.push(ScriptAction::Edit(cheat.file.clone()));
        }
    });
    if let Some(error) = &cheat.error {
        ui.indent(index, |ui| ui.colored_label(Color32::LIGHT_RED, format!("Stopped: {error}")));
    } else if let Some(waits) = cheat.waits.as_ref().filter(|_| cheat.on) {
        ui.indent(index, |ui| ui.label(RichText::new(format!("Waiting: {waits}")).weak().small()));
    }
}

impl Menus {
    /// the cheats window over a game, when open: Zakuro's enhancements (name, if it's on, notes) and the scripts' cheats
    pub fn cheats(&mut self, ctx: &egui::Context, enhancements: &[(usize, String, bool, String)], scripts: &Scripts) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut asked = Vec::new();
        let mut open = self.cheats_open;
        egui::Window::new("Cheats").open(&mut open).default_pos(self.below_bar()).default_width(420.0).show(ctx, |ui| {
            // Zakuro's own, tested on this build of the game
            if !enhancements.is_empty() {
                ui.label(RichText::new("Enhancements").strong());
                for (index, name, enabled, notes) in enhancements {
                    let mut on = *enabled;
                    if ui.checkbox(&mut on, name).changed() {
                        actions.push(Action::Cheat(*index, on));
                    }
                    // what it does to the game and who made it, in sight b4 it gets turned on
                    ui.indent(index, |ui| ui.label(RichText::new(notes).weak().small()));
                }
                ui.separator();
            }
            if scripts.in_room {
                ui.colored_label(Color32::LIGHT_YELLOW, "Cheats are off while you play with others. They come back when you leave the room.");
            }
            for file in &scripts.files {
                if let Some(error) = &file.error {
                    ui.colored_label(Color32::LIGHT_RED, format!("{} isn't loaded: {error}", file.name));
                }
            }
            if scripts.cheats.is_empty() {
                ui.label(RichText::new("No cheats yet. Write one with New cheat, or put Lua scripts in the cheats folder.").weak());
            }
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                let all: Vec<Entry> = scripts.cheats.iter().enumerate().map(|(index, cheat)| (index, cheat.name.as_str())).collect();
                folders(ui, scripts, &all, &mut asked);
                ui.separator();
                egui::CollapsingHeader::new("Script files").show(ui, |ui| {
                    for file in &scripts.files {
                        ui.horizontal(|ui| {
                            if ui.small_button("Edit").clicked() {
                                asked.push(ScriptAction::Edit(file.name.clone()));
                            }
                            ui.label(&file.name);
                            match (file.supplied, file.own) {
                                (true, true) => ui.label(RichText::new("changed by you").weak()),
                                (false, _) => ui.label(RichText::new("yours").weak()),
                                _ => ui.label(""),
                            };
                        });
                    }
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("New cheat").clicked() {
                    self.editor = Some(Editor { name: String::new(), text: TEMPLATE.into(), new: true, sure: false, problem: None });
                }
                if ui.button("Reload").on_hover_text("Read the scripts again, after changing them in another program.").clicked() {
                    asked.push(ScriptAction::Reload);
                }
                if ui.button("Open the cheats folder").clicked() {
                    actions.push(Action::CheatsFolder);
                }
            });
            if let Some(old) = &scripts.old_file {
                ui.label(RichText::new(format!("The codes in {old} aren't used any more, cheats are Lua scripts now.")).weak().small());
            }
        });
        self.cheats_open = open;
        self.edit_script(ctx, scripts, &mut asked);
        actions.extend(asked.into_iter().map(Action::Script));
        actions
    }

    fn edit_script(&mut self, ctx: &egui::Context, scripts: &Scripts, asked: &mut Vec<ScriptAction>) {
        let Some(editor) = &mut self.editor else { return };
        let file = scripts.file(&editor.name).filter(|_| !editor.new);
        let mut open = true;
        let mut close = false;
        let title = if editor.new { "New cheat".to_owned() } else { editor.name.clone() };
        egui::Window::new(title).id(egui::Id::new("cheat script")).open(&mut open).default_width(640.0).show(ctx, |ui| {
            if editor.new {
                ui.add(egui::TextEdit::singleline(&mut editor.name).hint_text("Name of the script file"));
            }
            let problem = editor.problem.as_ref().or(file.and_then(|file| file.error.as_ref()));
            if let Some(problem) = problem {
                ui.colored_label(Color32::LIGHT_RED, problem);
            }
            egui::ScrollArea::both().max_height(420.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut editor.text).code_editor().desired_rows(22).desired_width(f32::INFINITY));
            });
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    asked.push(ScriptAction::Save);
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
                if let Some(file) = file.filter(|file| file.own) {
                    let (label, hint) = if file.supplied {
                        ("Back to the original", "Delete your version, the one that came with the game is used again.")
                    } else {
                        ("Delete", "Delete this script and all cheats in it.")
                    };
                    let label = if editor.sure { "Click again to delete your version" } else { label };
                    if ui.button(label).on_hover_text(hint).clicked() {
                        if editor.sure {
                            asked.push(ScriptAction::Delete);
                        }
                        editor.sure = !editor.sure;
                    }
                }
            });
        });
        if close || !open {
            self.editor = None;
        }
    }

    /// does what was clicked in the window
    pub fn script_action(&mut self, scripts: &mut Scripts, action: ScriptAction) {
        match action {
            ScriptAction::Switch(index, on) => {
                if let Err(error) = scripts.set_on(index, on) {
                    self.message = Some(format!("Which cheats are on can't be saved: {error}"));
                }
            }
            ScriptAction::Reload => scripts.reload(),
            ScriptAction::Edit(name) => {
                if let Some(file) = scripts.file(&name) {
                    self.editor = Some(Editor { name: file.name.clone(), text: file.text.clone(), new: false, sure: false, problem: None });
                }
            }
            ScriptAction::Save => {
                let Some(editor) = &mut self.editor else { return };
                editor.problem = None;
                if editor.new {
                    let Some(name) = file_name(&editor.name) else {
                        editor.problem = Some("Give the script a name first.".into());
                        return;
                    };
                    if scripts.file(&name).is_some() {
                        editor.problem = Some(format!("There's already a script called {name}."));
                        return;
                    }
                    editor.name = name;
                }
                match scripts.save_file(&editor.name, &editor.text) {
                    // stays open w/ what's wrong in it
                    Ok(()) if scripts.file(&editor.name).is_some_and(|file| file.error.is_some()) => editor.new = false,
                    Ok(()) => self.editor = None,
                    Err(error) => editor.problem = Some(format!("It can't be saved: {error}")),
                }
            }
            ScriptAction::Delete => {
                let Some(editor) = &mut self.editor else { return };
                match scripts.delete_file(&editor.name) {
                    Ok(()) => self.editor = None,
                    Err(error) => editor.problem = Some(format!("It can't be deleted: {error}")),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Shape, Vec2};
    use std::path::Path;

    /// the window w/ a player in front of it, who clicks on the words they see
    struct Player {
        ctx: egui::Context,
        menus: Menus,
        scripts: Scripts,
    }

    impl Player {
        /// draws a frame and does what was clicked in it, gives every text in sight w/ where it is
        fn frame(&mut self, events: Vec<Event>) -> Vec<(String, Rect)> {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 1000.0));
            let mut actions = Vec::new();
            let input = egui::RawInput { screen_rect: Some(screen), events, focused: true, ..Default::default() };
            let mut output = self.ctx.clone().run_ui(input, |ui| actions.extend(self.menus.cheats(ui.ctx(), &[], &self.scripts)));
            let shapes = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            for action in actions {
                if let Action::Script(action) = action {
                    self.menus.script_action(&mut self.scripts, action);
                }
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
            let at = self.find(words).left_top() + Vec2::new(4.0, 6.0);
            self.click_at(at);
        }

        /// the Edit button in the same row as these words
        fn edit(&mut self, words: &str) {
            let row = self.find(words).center().y;
            let button = self.sees().into_iter().find(|(text, at)| text == "Edit" && (at.center().y - row).abs() < 6.0).unwrap().1;
            self.click_at(button.center());
        }

        /// puts other text into the field that starts w/ these words
        fn replace(&mut self, words: &str, text: &str) {
            self.click(words);
            let all = Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
            self.frame(vec![all, Event::Text(text.into())]);
        }
    }

    const MINE: &str = "cheat{name='Mine', run=function() end}";

    fn on_disk(folder: &Path, name: &str) -> Option<String> {
        std::fs::read_to_string(folder.join(name)).ok()
    }

    /// all a player does in it: switch, add, mend, delete, change a supplied script and go back to the original
    #[test]
    fn the_window_adds_edits_and_deletes_scripts() {
        let folder = std::env::temp_dir().join(format!("fusions-cheat-window-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut player = Player {
            ctx: egui::Context::default(),
            menus: Menus { cheats_open: true, ..Menus::default() },
            scripts: Scripts::load(folder.clone(), true),
        };

        player.click("Miscellaneous Codes");
        player.click("999 Energies");
        assert!(player.reads("Miscellaneous Codes (1 on)"));
        assert!(on_disk(&folder, "on.txt").unwrap().contains("999 Energies"));

        // a supplied script, changed and back
        player.edit("999 Energies");
        player.replace("-- Energies", MINE);
        player.click("Save");
        assert!(!player.reads("Cancel"));
        assert_eq!(on_disk(&folder, "1_miscellaneous.lua").as_deref(), Some(MINE));
        player.edit("Mine");
        player.click("Back to the original");
        player.click("Click again");
        assert_eq!(on_disk(&folder, "1_miscellaneous.lua"), None);
        assert_eq!(player.scripts.cheats.len(), 249);

        // a new one needs a name, and not one that's taken
        player.click("New cheat");
        player.click("Save");
        assert!(player.reads("Give the script a name first."));
        player.replace("Name of the script", "library");
        player.click("Save");
        assert!(player.reads("There's already a script called library.lua."));
        player.replace("library", "Held");
        player.click("Save");
        assert_eq!(on_disk(&folder, "Held.lua").as_deref(), Some(TEMPLATE));
        // folded, so the folders after it are in sight
        player.click("Miscellaneous Codes");
        assert!(player.reads("My cheats") && player.scripts.cheats.len() == 250);

        // one written in another program w/ a mistake in it
        std::fs::write(folder.join("broken.lua"), "cheat{").unwrap();
        player.click("Reload");
        assert!(player.reads("broken.lua isn't loaded"));
        player.click("Script files");
        let row = |player: &mut Player| {
            // to the end of the list, w/ the pointer over it
            let list = player.find("My cheats").center();
            let delta = Vec2::new(0.0, -2000.0);
            let wheel = Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE };
            player.frame(vec![Event::PointerMoved(list), wheel]);
            // the row in the list, not the red line about it
            let at = player.sees().into_iter().find(|(text, _)| text == "broken.lua").unwrap().1;
            let button = player.sees().into_iter().find(|(text, of)| text == "Edit" && (of.center().y - at.center().y).abs() < 6.0).unwrap().1;
            player.click_at(button.center());
        };
        row(&mut player);
        player.replace("cheat{", "cheat{name=");
        player.click("Save");
        // stays open to mend it
        assert!(player.reads("Cancel"));
        player.replace("cheat{name=", MINE);
        player.click("Save");
        assert!(!player.reads("isn't loaded") && player.scripts.cheats.len() == 251);
        row(&mut player);
        player.click("Delete");
        player.click("Click again");
        assert_eq!(on_disk(&folder, "broken.lua"), None);
        assert_eq!(player.scripts.cheats.len(), 250);
        std::fs::remove_dir_all(folder).unwrap();
    }
}

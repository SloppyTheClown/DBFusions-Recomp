//! the mod loader's page that turns a downloaded mod (zip, rar, 7z or folder) into a mod package and installs it
//! the work is loader/mod_converter.rs, in a thread so the window goes on; this only asks what a download doesn't tell
//! fix_zakuro.py puts this file into the port's copy of Zakuro

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

use zakuro_core::mods::packages::character_names::Character;
use zakuro_core::mods::packages::converter::{self, author_from_page, Choices, Converted, Details, Download, GameFiles, Missing, NewCharacter};

/// characters in the list at once, a word narrows it down
const CHARACTERS_SHOWN: usize = 100;
const NO_MODEL: &str = "Leave it out";

/// what a mod with a character in it becomes
#[derive(Clone, Copy, PartialEq)]
enum Use {
    /// one more character
    New,
    /// a character of the game gets its look
    Look,
    /// its files replace the game's, an avatar stays one for a save
    Files,
}

/// what the loader does after the frame, most of it asks for a file
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConvertAction {
    ChooseFile,
    ChooseFolder,
    ChooseTables,
    Install,
    Save,
}

struct Game {
    files: GameFiles,
    characters: Vec<Character>,
}

/// a download and the player's answers about it
struct Opened {
    download: Arc<Download>,
    details: Details,
    variant: usize,
    /// part of the name or number of the character to look for
    filter: String,
    /// whose look it becomes, or who the new character starts as
    character: Option<Character>,
    /// who wears what the mod changed, the first choice for `character`
    wearer: Option<Character>,
    use_as: Use,
    /// of a new character
    new_name: String,
    avatar: usize,
    parts: Vec<Missing>,
    tables: Option<PathBuf>,
    repair: bool,
}

/// what a thread brings back
enum Done {
    Opened(Arc<Game>, Result<Opened, String>),
    NoGame(String),
    Converted { result: Result<Converted, String>, install: bool },
}

#[derive(Default)]
pub struct ConvertPage {
    /// read once, it takes a moment
    game: Option<Arc<Game>>,
    work: Option<(&'static str, Receiver<Done>)>,
    opened: Option<Opened>,
    error: Option<String>,
    /// what was left out of the last one, and why
    remarks: Vec<String>,
}

impl ConvertPage {
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<ConvertAction> {
        let mut action = None;
        if let Some((words, _)) = &self.work {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(*words);
            });
            return None;
        }
        ui.label("Turns a mod you have downloaded into a mod package, which this loader can install.");
        ui.horizontal(|ui| {
            if ui.button("Choose a download…").on_hover_text("The zip, rar or 7z as it was downloaded.").clicked() {
                action = Some(ConvertAction::ChooseFile);
            }
            if ui.button("Choose a folder…").on_hover_text("For a mod that is already unpacked.").clicked() {
                action = Some(ConvertAction::ChooseFolder);
            }
        });
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
        if !self.remarks.is_empty() {
            egui::CollapsingHeader::new(format!("About the last one ({})", self.remarks.len())).default_open(true).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("remarks").max_height(160.0).show(ui, |ui| {
                    for remark in &self.remarks {
                        ui.label(remark);
                    }
                });
            });
        }
        if let (Some(opened), Some(game)) = (&mut self.opened, &self.game) {
            ui.separator();
            // always in view, however long the questions are
            egui::Panel::bottom("convert").show(ui, |ui| action = action.or(opened.buttons(ui)));
            egui::ScrollArea::vertical().id_salt("questions").auto_shrink([false, false]).show(ui, |ui| {
                action = action.or(opened.questions(ui, game));
            });
        }
        action
    }

    /// a download or folder was chosen
    pub fn open(&mut self, source: PathBuf, rom: PathBuf) {
        (self.opened, self.error) = (None, None);
        self.remarks.clear();
        let known = self.game.clone();
        self.start("Reading the mod…", move || {
            let game = match known.map_or_else(|| read_game(&rom).map(Arc::new), Ok) {
                Ok(game) => game,
                Err(error) => return Done::NoGame(error),
            };
            let opened = Download::open(&source, &game.files).map(|mut download| {
                // the download's page shortcut: its page names the author
                if download.details.author.is_empty() && !download.details.source.is_empty() {
                    download.details.author = author_from_page(&download.details.source).unwrap_or_default();
                }
                let character = download.likely(&game.files, &game.characters).cloned();
                let has_look = download.look.is_some() || !download.avatars.is_empty();
                let mut opened = Opened {
                    details: download.details.clone(),
                    variant: 0,
                    filter: String::new(),
                    use_as: if has_look || character.is_some() { Use::New } else { Use::Files },
                    wearer: character.clone(),
                    character,
                    new_name: download.details.name.clone(),
                    avatar: 0,
                    parts: Vec::new(),
                    tables: None,
                    repair: true,
                    download: Arc::new(download),
                };
                opened.find_parts(&game.files);
                opened
            });
            Done::Opened(game, opened)
        });
    }

    pub fn set_tables(&mut self, path: PathBuf) {
        if let Some(opened) = &mut self.opened {
            opened.tables = Some(path);
        }
    }

    /// a name for the file, when there is something to save
    pub fn file_name(&self) -> Option<String> {
        let details = &self.opened.as_ref()?.details;
        let plain: String = details.name.trim().chars().map(|letter| if letter.is_alphanumeric() { letter } else { '_' }).collect();
        Some(format!("{plain}-{}.zip", details.version))
    }

    /// makes the package; install: it goes into the loader's mods afterwards, see [ConvertPage::finished]
    pub fn convert(&mut self, out: PathBuf, install: bool) {
        let (Some(opened), Some(game)) = (&self.opened, self.game.clone()) else { return };
        let (download, details, choices) = (opened.download.clone(), opened.details.clone(), opened.choices());
        self.error = None;
        self.start("Making the package…", move || Done::Converted { result: download.convert(&game.files, &details, &choices, &out), install });
    }

    fn start(&mut self, words: &'static str, work: impl FnOnce() -> Done + Send + 'static) {
        let (sender, receiver) = channel();
        std::thread::spawn(move || drop(sender.send(work())));
        self.work = Some((words, receiver));
    }

    /// looks whether the thread is done; the package it made and whether to install it
    pub fn finished(&mut self) -> Option<(PathBuf, bool)> {
        let (_, receiver) = self.work.as_ref()?;
        let done = match receiver.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return None,
            // the thread panicked
            Err(TryRecvError::Disconnected) => {
                (self.work, self.error) = (None, Some("Something in this mod could not be handled, nothing was made.".into()));
                return None;
            }
        };
        self.work = None;
        match done {
            Done::NoGame(error) | Done::Converted { result: Err(error), .. } => self.error = Some(error),
            Done::Opened(game, result) => {
                self.game = Some(game);
                match result {
                    Ok(opened) => self.opened = Some(opened),
                    Err(error) => self.error = Some(error),
                }
            }
            Done::Converted { result: Ok(converted), install } => {
                self.remarks = converted.notes;
                self.remarks.extend(converted.left_out.into_iter().map(|what| format!("Left out: {what}")));
                self.opened = None;
                return Some((converted.zip, install));
            }
        }
        None
    }
}

fn read_game(rom: &Path) -> Result<Game, String> {
    let (files, characters, _) = converter::read_game(rom)?;
    Ok(Game { files, characters })
}

impl Opened {
    fn choices(&self) -> Choices {
        let new = self.new_character();
        let character = self.character.as_ref().filter(|_| self.use_as == Use::Look).map(|character| character.look.clone());
        Choices {
            variant: self.download.variants.get(self.variant).cloned(),
            // parts go with a look
            parts: if character.is_some() || new.is_some() { self.parts.clone() } else { Vec::new() },
            character,
            new,
            tables: self.tables.clone(),
            repair: self.repair,
        }
    }

    fn new_character(&self) -> Option<NewCharacter> {
        let like = self.character.clone().filter(|_| self.use_as == Use::New)?;
        Some(NewCharacter { like, wearer: self.wearer.clone(), name: self.new_name.clone(), avatar: self.download.avatars.get(self.avatar).cloned() })
    }

    /// the parts depend on the look, that on what was chosen
    fn find_parts(&mut self, files: &GameFiles) {
        self.parts = self.download.parts(files, self.new_character().as_ref());
    }

    fn questions(&mut self, ui: &mut egui::Ui, game: &Game) -> Option<ConvertAction> {
        let mut action = None;
        egui::Grid::new("details").num_columns(2).show(ui, |ui| {
            let details = &mut self.details;
            for (name, text) in [
                ("Name", &mut details.name),
                ("Author", &mut details.author),
                ("Version", &mut details.version),
                ("Source", &mut details.source),
                ("Credits", &mut details.credits),
            ] {
                ui.label(name);
                ui.add(egui::TextEdit::singleline(text).desired_width(560.0));
                ui.end_row();
            }
            ui.label("Description");
            ui.add(egui::TextEdit::multiline(&mut details.description).desired_rows(3).desired_width(560.0));
            ui.end_row();
        });
        self.repairs(ui);
        let variants = &self.download.variants;
        if !variants.is_empty() {
            ui.add_space(8.0);
            ui.strong("This download has more than one version of the mod. Which one?");
            for (index, name) in variants.iter().enumerate() {
                ui.radio_value(&mut self.variant, index, if name.is_empty() { "The one that is not in a folder" } else { name });
            }
        }
        ui.add_space(8.0);
        let before = (self.use_as, self.avatar, self.character.as_ref().map(|character| character.id));
        self.what_it_becomes(ui);
        if self.use_as != Use::Files {
            self.choose_character(ui, &game.characters);
        }
        if before != (self.use_as, self.avatar, self.character.as_ref().map(|character| character.id)) {
            self.find_parts(&game.files);
        }
        if self.use_as != Use::Files && self.character.is_some() && !self.parts.is_empty() {
            ui.add_space(8.0);
            action = self.models(ui);
        }
        action
    }

    /// what is wrong with the models of the download, and whether the package gets them repaired
    fn repairs(&mut self, ui: &mut egui::Ui) {
        let problems = &self.download.problems;
        if problems.is_empty() {
            return;
        }
        ui.add_space(8.0);
        ui.label(egui::RichText::new(format!("\u{26A0} Something is wrong with this mod's models ({})", problems.len())).strong().color(egui::Color32::YELLOW));
        egui::ScrollArea::vertical().id_salt("problems").max_height(110.0).show(ui, |ui| {
            for problem in problems {
                let words = format!("{}.", problem.text);
                if problem.is_serious {
                    ui.colored_label(egui::Color32::LIGHT_RED, format!("{words} This can't be repaired here, the model has to be saved again."));
                } else {
                    ui.label(words);
                }
            }
        });
        if problems.iter().any(|problem| !problem.is_serious) {
            let words = "Adds the textures the models say they have and don't: the game's own two for light and shadow, which are the same in almost every \
                model. Without them the game can crash.";
            ui.checkbox(&mut self.repair, "Repair them in the package").on_hover_text(words);
        }
    }

    fn buttons(&self, ui: &mut egui::Ui) -> Option<ConvertAction> {
        let mut action = None;
        ui.add_space(4.0);
        let is_named = self.use_as != Use::New || !self.new_name.trim().is_empty();
        let is_ready = self.use_as == Use::Files || self.character.is_some() && is_named;
        ui.add_enabled_ui(is_ready, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Convert and install").clicked() {
                    action = Some(ConvertAction::Install);
                }
                if ui.button("Convert and save as…").on_hover_text("Only makes the zip, to install later.").clicked() {
                    action = Some(ConvertAction::Save);
                }
            });
        });
        if !is_ready {
            ui.weak(if is_named { "Choose a character first." } else { "Give the new character a name first." });
        }
        action
    }

    fn what_it_becomes(&mut self, ui: &mut egui::Ui) {
        ui.strong("What should this mod do?");
        ui.radio_value(&mut self.use_as, Use::New, "Add a new character").on_hover_text("Nobody of the game changes. It gets its own place at the end of the Character List.");
        if self.download.look.is_some() {
            ui.radio_value(&mut self.use_as, Use::Look, "Give this look to a character of the game");
        } else if self.download.avatars.is_empty() {
            ui.radio_value(&mut self.use_as, Use::Files, "Replace the game's files, as the mod was made");
        } else {
            ui.radio_value(&mut self.use_as, Use::Files, "Keep its created character (.avt), to put in a save");
        }
        if self.use_as != Use::New {
            return;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Name of the character");
            ui.add(egui::TextEdit::singleline(&mut self.new_name).desired_width(260.0));
        });
        if self.download.avatars.len() > 1 {
            ui.label("Its look:");
            for (index, name) in self.download.avatars.iter().enumerate() {
                ui.radio_value(&mut self.avatar, index, name);
            }
        }
    }

    fn choose_character(&mut self, ui: &mut egui::Ui, characters: &[Character]) {
        ui.add_space(4.0);
        ui.strong(match self.use_as {
            Use::New => "It starts as a copy of (strength, skills, voice; you can change them afterwards):",
            _ => "Which character gets the look?",
        });
        if let Some(character) = &self.character {
            ui.label(format!("Chosen: {}", title(character)));
        }
        if let (Some(character), Use::Look) = (&self.character, self.use_as) {
            let same: Vec<String> = characters.iter().filter(|other| other.look == character.look && *other != character).map(title).collect();
            if !same.is_empty() {
                ui.weak(format!("Has the same look, so it changes too: {}", same.join(", ")));
            }
        }
        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Name or number in the Character List").desired_width(260.0));
        let wanted = self.filter.trim().to_lowercase();
        let fits = |character: &&Character| match wanted.parse::<u16>() {
            Ok(number) => character.number == Some(number),
            Err(_) => character.name.to_lowercase().contains(&wanted),
        };
        egui::ScrollArea::vertical().id_salt("characters").max_height(140.0).show(ui, |ui| {
            let mut found = characters.iter().filter(fits);
            for character in found.by_ref().take(CHARACTERS_SHOWN) {
                if ui.selectable_label(self.character.as_ref() == Some(character), title(character)).clicked() {
                    self.character = Some(character.clone());
                }
            }
            let more = found.count();
            if more > 0 {
                ui.weak(format!("and {more} more, type a part of the name"));
            }
        });
    }

    fn models(&mut self, ui: &mut egui::Ui) -> Option<ConvertAction> {
        ui.strong("The look has parts the game doesn't have. Their models in the download:");
        egui::Grid::new("parts").num_columns(2).show(ui, |ui| {
            for part in &mut self.parts {
                ui.label(&part.part);
                let chosen = part.file.clone().unwrap_or_else(|| NO_MODEL.into());
                egui::ComboBox::from_id_salt(&part.part).width(420.0).selected_text(chosen).show_ui(ui, |ui| {
                    ui.selectable_value(&mut part.file, None, NO_MODEL);
                    let kind = if part.part.starts_with("face") { ".jtex" } else { ".jmdl" };
                    for file in self.download.models.iter().filter(|file| file.to_ascii_lowercase().ends_with(kind)) {
                        ui.selectable_value(&mut part.file, Some(file.clone()), file);
                    }
                });
                ui.end_row();
            }
        });
        let mut action = None;
        ui.horizontal(|ui| {
            let words = "If the mod needs another mod that adds parts, such as the Model Parts Expansion, choose that one's zip: \
                         it has the settings of the parts. Without it they get the usual ones.";
            if ui.button("Settings of the parts…").on_hover_text(words).clicked() {
                action = Some(ConvertAction::ChooseTables);
            }
            match self.tables.as_ref().and_then(|path| path.file_name()) {
                Some(name) => ui.label(name.to_string_lossy()),
                None => ui.weak("the usual ones"),
            };
        });
        action
    }
}

/// the name w/ the number the Character List shows
fn title(character: &Character) -> String {
    match character.number {
        Some(number) => format!("No. {number}  {}", character.name),
        None => format!("{}  (not in the Character List)", character.name),
    }
}

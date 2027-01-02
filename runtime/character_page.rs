//! the mod loader's page that makes new characters and EX fusions, and changes those of a mod that is installed
//! the work is loader/character_editor.rs; reading the game and writing the mod run in a thread so the window goes on
//! the first tab is the overview of the characters that are installed, every mod that is opened has a tab of its own
//! fix_zakuro.py puts this file into the port's copy of Zakuro

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};

use egui::{ComboBox, RichText, Ui};
use zakuro_core::mods::packages::character_editor::{
    character_text, with_build, Asks, Condition, Draft, Edited, Fusion, GameData, Move, Other, Stale, BODY_CLASSES, COLOURS, CONDITIONS, GENDER, GENDERS,
    EX_BRACELET_SLOT, MOST_CONDITIONS, MOST_FUSIONS, MOST_MOVES, MOST_SIZE, NONE, RACE, RACES, RANK, RANKS, SKILLS, SLOTS, STRENGTH, TYPE, TYPES, VOICE,
};
use zakuro_core::mods::packages::character_preview::{Pose, Subject};
use zakuro_core::mods::packages::converter;

use crate::mod_loader::preview_window::{ListPictures, PreviewWindow, PICTURE_BACKGROUND};
use crate::mod_loader::voice_player::VoicePlayer;

/// things in a list at once, a word narrows it down
const SHOWN: usize = 60;
const WIDTH: f32 = 300.0;
/// the size of the lists that open (their window's inner size), first time and how small/big they can be dragged
const PICKER_SIZE: egui::Vec2 = egui::vec2(420.0, 520.0);
const PICKER_MIN: egui::Vec2 = egui::vec2(200.0, 120.0);
const PICKER_MAX: egui::Vec2 = egui::vec2(1600.0, 1200.0);
/// in the data folder: "width height" of the lists
const PICKER_FILE: &str = "loader_list_size.txt";
/// the loader's data folder, set by CharacterPage::new: the parts of other mods are in there
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
/// the side of the moving picture next to its line in a list (user 2026-12-20 about the photos before: 36x60 was far too small)
const PICTURE_SHOWN: f32 = 170.0;
/// the created character is not somebody others can be made from
const HERO: u32 = 0;
const ENERGIES: [&str; 5] = ["Red", "Blue", "Purple", "Yellow", "Green"];

/// what is edited
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    New,
    Zip(PathBuf),
    /// the package of an installed mod: its tab says when the installed mod is another or gone
    Installed(PathBuf),
}

/// what the loader does after the frame
#[derive(Debug, Clone, PartialEq)]
pub enum CharacterAction {
    New,
    /// ask for a package
    ChooseZip,
    /// the installed mod with this id
    Edit(String),
    Install,
    Save,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Basics,
    Strength,
    Look,
    Fusion,
}

/// what a tab is closed for
#[derive(Clone, Copy, PartialEq)]
enum Leave {
    Close,
    /// and the installed mod is opened in its place
    OpenInstalled,
}

/// a mod that is opened
struct EditTab {
    draft: Draft,
    /// it was opened from the installed mods, so it says when they changed
    watch: bool,
    /// Draft::state when it was opened or last saved: another one means there are changes
    clean: String,
    shown: usize,
    tab: Tab,
    start: Start,
    /// it has changes, and is asked whether to throw them away
    leaving: Option<Leave>,
}

/// what a thread brings back
enum Done {
    Opened { game: Arc<GameData>, draft: Result<Draft, String>, watch: bool },
    NoGame(String),
    Saved { tab: EditTab, at: usize, result: Result<PathBuf, String>, install: bool },
}

/// who a new character starts as
#[derive(Default)]
struct Start {
    name: String,
    like: Option<u32>,
}

#[derive(Default)]
pub struct CharacterPage {
    /// read once, it takes a moment
    game: Option<Arc<GameData>>,
    /// the game's file, for the sound of the voices
    rom: Option<PathBuf>,
    work: Option<(&'static str, Receiver<Done>)>,
    tabs: Vec<EditTab>,
    /// the tab in view, none is the overview
    selected: Option<usize>,
    /// the other installed mods, their characters and parts can be used
    others: Vec<Other>,
    error: Option<String>,
    voice: VoicePlayer,
    /// shows the character in its pose
    preview: PreviewWindow,
    /// in the lists of poses and bodies
    list_pictures: ListPictures,
    /// where the lists' size is kept between runs, and the size last written there
    picker_file: Option<PathBuf>,
    picker_saved: Option<egui::Vec2>,
    /// the game read in the background for the overview's names (read_game_soon), the page stays usable meanwhile
    reading: Option<Receiver<Result<GameData, String>>>,
}

/// "Tora (new), Goku (replaces), Krillin (new look), Towane (new model)": the characters of an installed mod, for the overview;
/// w/o the game (not read yet) the looks and models go by their files' names
pub fn cast_text(other: &Other, game: Option<&GameData>) -> String {
    let new = other.characters.iter().map(|(_, name)| format!("{name} (new)"));
    let changed = other.replaced.iter().map(|(who, name)| format!("{} (replaces)", if name.is_empty() { who } else { name }));
    let mut text: Vec<String> = new.chain(changed).collect();
    let (mut restyled, mut remodeled) = (Vec::new(), Vec::new());
    for look in &other.looks {
        let names: Vec<String> = game.map(|game| game.wearers_of_look(look).map(|one| one.name.clone()).collect()).unwrap_or_default();
        restyled.extend(if names.is_empty() { vec![look.clone()] } else { names });
    }
    // a face texture is shared by many (face_126a: Towa, Towane and 13 more), so only those who wear the most of the mod's models
    // count: Android 21 replaces 5 of Towane's and 1 of the others'
    let mut worn: Vec<(String, usize)> = Vec::new();
    for model in &other.models {
        let names: Vec<String> = game.map(|game| game.wearers_of_model(model).map(|one| one.name.clone()).collect()).unwrap_or_default();
        for name in if names.is_empty() { vec![model.clone()] } else { names } {
            match worn.iter_mut().find(|(known, _)| *known == name) {
                Some((_, count)) => *count += 1,
                None => worn.push((name, 1)),
            }
        }
    }
    let most = worn.iter().map(|(_, count)| *count).max().unwrap_or(0);
    remodeled.extend(worn.into_iter().filter(|(_, count)| *count == most).map(|(name, _)| name));
    text.extend(few_names(restyled).into_iter().map(|name| format!("{name} (new look)")));
    text.extend(few_names(remodeled).into_iter().map(|name| format!("{name} (new model)")));
    text.join(", ")
}

/// each name once, the first SHOWN of them, then "and 12 more"
fn few_names(names: Vec<String>) -> Vec<String> {
    const SHOWN: usize = 4;
    let mut unique: Vec<String> = Vec::new();
    for name in names {
        if !unique.contains(&name) {
            unique.push(name);
        }
    }
    if unique.len() > SHOWN + 1 {
        let more = unique.len() - SHOWN;
        unique.truncate(SHOWN);
        if let Some(last) = unique.last_mut() {
            *last = format!("{last} and {more} more");
        }
    }
    unique
}

/// the mods the overview lists: those w/ a whole character, new or changed, and those that change how characters of the game look
/// (a look, or their model files: Cellin, Android 21)
pub fn with_characters(others: &[Other]) -> impl Iterator<Item = &Other> {
    others.iter().filter(|other| other.has_characters() || other.changes_looks())
}

fn tab_name(draft: &Draft) -> String {
    let name = draft.details.name.trim();
    if name.is_empty() { "New mod".to_string() } else { name.to_string() }
}

impl CharacterPage {
    /// data_dir: the loader's data folder; the lists that open keep the size the person gave them there
    pub fn new(data_dir: &Path) -> CharacterPage {
        let picker_file = data_dir.join(PICKER_FILE);
        let _ = DATA_DIR.set(data_dir.to_path_buf());
        let picker_saved = std::fs::read_to_string(&picker_file).ok().and_then(|text| {
            let (width, height) = text.trim().split_once(' ')?;
            Some(egui::vec2(width.parse().ok()?, height.parse().ok()?))
        });
        CharacterPage { picker_file: Some(picker_file), picker_saved, ..CharacterPage::default() }
    }

    /// the lists' size: the saved one on the first frame, written back when the person is done dragging
    fn keep_picker_size(&mut self, ui: &Ui) {
        let now: Option<egui::Vec2> = ui.data(|data| data.get_temp(picker_size_id()));
        match now {
            None => {
                let start = self.picker_saved.unwrap_or(PICKER_SIZE).clamp(PICKER_MIN, PICKER_MAX);
                ui.data_mut(|data| data.insert_temp(picker_size_id(), start));
            }
            Some(size) if Some(size) != self.picker_saved && !ui.input(|input| input.pointer.any_down()) => {
                self.picker_saved = Some(size);
                if let Some(file) = &self.picker_file {
                    let _ = std::fs::write(file, format!("{} {}", size.x.round(), size.y.round()));
                }
            }
            Some(_) => {}
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<CharacterAction> {
        self.keep_picker_size(ui);
        self.take_read_game(ui.ctx());
        if let Some((words, _)) = &self.work {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(*words);
            });
            return None;
        }
        if let Some(message) = self.voice.take_error() {
            self.error = Some(message);
        }
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
        self.tab_bar(ui);
        match self.selected.filter(|index| *index < self.tabs.len()) {
            Some(index) => self.edit_tab(ui, index),
            None => {
                self.selected = None;
                self.overview(ui)
            }
        }
    }

    /// the overview and a tab for each mod, each w/ a way to close it
    fn tab_bar(&mut self, ui: &mut Ui) {
        let (mut selected, mut closing) = (self.selected, None);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut selected, None, "Added characters");
            for (index, tab) in self.tabs.iter().enumerate() {
                ui.selectable_value(&mut selected, Some(index), tab_name(&tab.draft));
                if ui.small_button("✖").on_hover_text("Close this tab").clicked() {
                    closing = Some(index);
                }
            }
        });
        if selected != self.selected {
            (self.selected, self.error) = (selected, None);
        }
        if let Some(index) = closing {
            self.close(index, Leave::Close);
        }
        ui.separator();
    }

    /// closes the tab, or asks first when it has changes
    fn close(&mut self, index: usize, leave: Leave) -> Option<CharacterAction> {
        let tab = self.tabs.get_mut(index)?;
        if tab.draft.state() != tab.clean {
            tab.leaving = Some(leave);
            self.selected = Some(index);
            return None;
        }
        self.remove_tab(index, leave)
    }

    /// takes the tab away; the action is what its leaving asks for
    fn remove_tab(&mut self, index: usize, leave: Leave) -> Option<CharacterAction> {
        let tab = self.tabs.remove(index);
        self.error = None;
        self.selected = match self.selected {
            Some(now) if now == index => None,
            Some(now) if now > index => Some(now - 1),
            other => other,
        };
        (leave == Leave::OpenInstalled).then(|| CharacterAction::Edit(tab.draft.id().to_owned()))
    }

    /// the installed mod's tab, if it is open: in view then
    pub fn show_tab_of(&mut self, id: &str) -> bool {
        let found = self.tabs.iter().position(|tab| tab.watch && tab.draft.id() == id);
        if found.is_some() {
            (self.selected, self.error) = (found, None);
        }
        found.is_some()
    }

    fn overview(&self, ui: &mut Ui) -> Option<CharacterAction> {
        let mut action = None;
        ui.label("Make characters of your own, or change those in a mod. Each one starts as a copy of a character of the game and gets its own place at the end of the Character List.");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Make a new mod").clicked() {
                action = Some(CharacterAction::New);
            }
            if ui.button("Open a mod's zip…").clicked() {
                action = Some(CharacterAction::ChooseZip);
            }
        });
        ui.add_space(8.0);
        ui.strong("Characters that are installed");
        let mut any = false;
        for mod_ in with_characters(&self.others) {
            any = true;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Edit").clicked() {
                    action = Some(CharacterAction::Edit(mod_.id.clone()));
                }
                ui.label(format!("{} {}", mod_.name, mod_.version));
                ui.weak(cast_text(mod_, self.game.as_deref()));
            });
        }
        if !any {
            ui.weak("No installed mod has a character yet.");
        } else if self.reading.is_some() {
            ui.weak("Reading the game for the characters' names…");
        }
        action
    }

    /// the tab of a mod that is opened
    fn edit_tab(&mut self, ui: &mut Ui, index: usize) -> Option<CharacterAction> {
        let Some(game) = self.game.clone() else { return None };
        let (mut action, mut next) = (None, None);
        let stale = if self.tabs[index].watch { self.tabs[index].draft.stale(&self.others) } else { Stale::No };
        let tab = &mut self.tabs[index];
        // always in view, however long the rest is
        egui::Panel::bottom("character buttons").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!tab.draft.characters.is_empty(), |ui| {
                    if ui.button("Save and install").on_hover_text("Puts this version into your mods. Start the game again to see it.").clicked() {
                        action = Some(CharacterAction::Install);
                    }
                    if ui.button("Save as…").on_hover_text("Only makes the zip, to share or install later.").clicked() {
                        action = Some(CharacterAction::Save);
                    }
                });
                if ui.button("Cancel").on_hover_text("Closes this tab and throws away what was changed.").clicked() {
                    next = Some(Next::Leave(Leave::Close));
                }
            });
        });
        egui::ScrollArea::vertical().id_salt("character").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(chosen) = stale_band(ui, &stale) {
                next = Some(Next::Leave(chosen));
            }
            if tab.leaving.is_some() {
                ui.horizontal(|ui| {
                    ui.colored_label(egui::Color32::LIGHT_RED, "Throw away the changes?");
                    if ui.button("Yes").clicked() {
                        next = Some(Next::Confirmed);
                    }
                    if ui.button("No").clicked() {
                        next = Some(Next::Kept);
                    }
                });
            }
            about_mod(ui, &mut tab.draft);
            tab.shown = tab.shown.min(tab.draft.characters.len().saturating_sub(1));
            if let Err(error) = cast(ui, &mut tab.draft, &game, &mut tab.shown, &mut tab.start) {
                self.error = Some(error);
            }
            let people = People { game: &game, others: &self.others, own: tab.draft.characters.iter().map(|one| (one.key.clone(), one.name.clone())).collect() };
            let own_parts: Vec<Vec<String>> = (0..SLOTS.len()).map(|slot| tab.draft.own_parts(slot)).collect();
            let subject = DATA_DIR.get().and_then(|data_dir| tab.draft.subject(tab.shown, Pose::Standing, data_dir));
            let Some(one) = tab.draft.characters.get_mut(tab.shown) else { return };
            ui.separator();
            ui.horizontal(|ui| {
                let fusion = if one.is_change { None } else { Some((Tab::Fusion, "Fusion")) };
                let tabs = [(Tab::Basics, "Basics"), (Tab::Strength, "Strength and moves"), (Tab::Look, "Look")];
                for (kind, name) in tabs.into_iter().chain(fusion) {
                    ui.selectable_value(&mut tab.tab, kind, name);
                }
            });
            ui.add_space(4.0);
            let error = &mut self.error;
            let mut fuse = false;
            ui.push_id(&one.key.clone(), |ui| match tab.tab {
                Tab::Strength => strength(ui, one, &game, error),
                Tab::Look => look(ui, one, &people, &own_parts, error),
                Tab::Fusion if !one.is_change => fuse = fusion(ui, one, &people, error),
                _ => basics(ui, one, &game, &mut self.voice, self.rom.as_deref(), subject.filter(|_| self.rom.is_some()).map(|subject| (&mut self.list_pictures, subject)), error),
            });
            if let (true, true, Some(data_dir)) = (fuse, tab.draft.has_pair(tab.shown), DATA_DIR.get()) {
                self.error = tab.draft.fuse(&game, tab.shown, data_dir).err();
            }
        });
        if let (Some(rom), Some(data_dir)) = (&self.rom, DATA_DIR.get()) {
            let tab = &self.tabs[index];
            self.preview.show(ui.ctx(), &tab.draft, tab.shown, rom, data_dir);
            self.list_pictures.finish(ui.ctx(), rom);
        }
        match next {
            Some(Next::Leave(leave)) => return self.close(index, leave),
            Some(Next::Confirmed) => {
                let leave = self.tabs[index].leaving.take().unwrap_or(Leave::Close);
                return self.remove_tab(index, leave);
            }
            Some(Next::Kept) => self.tabs[index].leaving = None,
            None => {}
        }
        action
    }

    /// reads the game in the background if it isn't known yet, so the overview can name who the look and model mods change
    pub fn read_game_soon(&mut self, rom: PathBuf) {
        if self.game.is_some() || self.reading.is_some() || self.work.is_some() {
            return;
        }
        let (sender, receiver) = channel();
        std::thread::spawn(move || drop(sender.send(read_game(&rom))));
        self.reading = Some(receiver);
    }

    /// the game read_game_soon read, once it's there; an error only means plainer names, opening a mod tells it
    fn take_read_game(&mut self, ctx: &egui::Context) {
        let Some(receiver) = &self.reading else { return };
        match receiver.try_recv() {
            Ok(read) => {
                self.reading = None;
                if let (Ok(game), None) = (read, &self.game) {
                    self.game = Some(Arc::new(game));
                }
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            Err(TryRecvError::Disconnected) => self.reading = None,
        }
    }

    /// what is installed, for the list and for what a character can use of other mods
    pub fn set_others(&mut self, others: Vec<Other>) {
        self.others = others;
    }

    pub fn open(&mut self, source: Source, rom: PathBuf) {
        self.error = None;
        self.rom = Some(rom.clone());
        let known = self.game.clone();
        self.start_work("Reading the game…", move || {
            let game = match known.map_or_else(|| read_game(&rom).map(Arc::new), Ok) {
                Ok(game) => game,
                Err(error) => return Done::NoGame(error),
            };
            let (draft, watch) = match &source {
                Source::New => (Ok(Draft::new()), false),
                Source::Zip(path) => (Draft::open(path, &game), false),
                Source::Installed(path) => (Draft::open(path, &game), true),
            };
            Done::Opened { game, draft, watch }
        });
    }

    /// a name for the file of the tab in view
    pub fn file_name(&self) -> Option<String> {
        let details = &self.tabs.get(self.selected?)?.draft.details;
        let plain: String = details.name.trim().chars().map(|letter| if letter.is_alphanumeric() { letter } else { '_' }).collect();
        Some(format!("{plain}-{}.zip", details.version))
    }

    /// makes the package of the tab in view; install: it goes into the loader's mods afterwards, see [CharacterPage::finished]
    pub fn save(&mut self, out: PathBuf, install: bool) {
        let (Some(at), Some(game)) = (self.selected.filter(|at| *at < self.tabs.len()), self.game.clone()) else { return };
        let mut tab = self.tabs.remove(at);
        (self.error, self.selected) = (None, None);
        let others: Vec<Other> = self.others.iter().filter(|other| other.id != tab.draft.id()).cloned().collect();
        self.start_work("Saving the mod…", move || {
            let result = tab.draft.save(&game, &others, &out).map(|()| out);
            Done::Saved { tab, at, result, install }
        });
    }

    fn start_work(&mut self, words: &'static str, work: impl FnOnce() -> Done + Send + 'static) {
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
            Done::NoGame(error) => self.error = Some(error),
            Done::Opened { game, draft, watch } => {
                self.game = Some(game);
                match draft {
                    Ok(draft) => {
                        let clean = draft.state();
                        self.tabs.push(EditTab { draft, watch, clean, shown: 0, tab: Tab::Basics, start: Start::default(), leaving: None });
                        self.selected = Some(self.tabs.len() - 1);
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            Done::Saved { tab, at, result, install } => match result {
                // the tab is gone, back to the overview
                Ok(zip) => return Some((zip, install)),
                // what was typed stays
                Err(error) => {
                    let at = at.min(self.tabs.len());
                    self.tabs.insert(at, tab);
                    (self.selected, self.error) = (Some(at), Some(error));
                }
            },
        }
        None
    }
}

/// what a click in a tab asks for, done after the frame
enum Next {
    Leave(Leave),
    /// "Yes" to throwing away the changes
    Confirmed,
    /// "No"
    Kept,
}

/// says the installed mod isn't what was opened; the way to leave the tab it asks for
fn stale_band(ui: &mut Ui, stale: &Stale) -> Option<Leave> {
    let (words, other_version) = match stale {
        Stale::No => return None,
        Stale::Removed => ("This mod was removed".to_string(), false),
        Stale::Another(version) => (format!("Another version of this mod is installed now ({version})"), true),
    };
    let mut chosen = None;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(egui::Color32::YELLOW, words);
            if ui.button("Close").clicked() {
                chosen = Some(Leave::Close);
            }
            if other_version && ui.button("Open the installed one").clicked() {
                chosen = Some(Leave::OpenInstalled);
            }
        });
    });
    chosen
}

pub(crate) fn read_game(rom: &Path) -> Result<GameData, String> {
    converter::read_game(rom).map(|(_, _, game)| game)
}

/// everybody who can be in a fusion or a requirement
struct People<'a> {
    game: &'a GameData,
    others: &'a [Other],
    /// key and name
    own: Vec<(String, String)>,
}

impl People<'_> {
    /// as mod.json has them, and for the player
    fn all(&self) -> impl Iterator<Item = (String, String)> + '_ {
        let own = self.own.iter().map(|(key, name)| (format!("@{key}"), format!("{name}  (this mod)")));
        let others = self.others.iter().flat_map(|other| {
            other.characters.iter().map(move |(key, name)| (format!("@{}/{key}", other.id), format!("{name}  ({})", other.name)))
        });
        let games = self.game.characters.iter().filter(|one| one.id != HERO).map(|one| (character_text(one.id), title(one.number, &one.name)));
        own.chain(others).chain(games)
    }

    fn name(&self, who: &str) -> String {
        if who.is_empty() {
            return "Choose…".into();
        }
        self.all().find(|(value, _)| value.eq_ignore_ascii_case(who)).map_or_else(|| who.to_string(), |(_, name)| name)
    }
}

/// the name w/ the number the Character List shows
fn title(number: Option<u16>, name: &str) -> String {
    number.map_or_else(|| format!("{name}  (not in the Character List)"), |number| format!("No. {number}  {name}"))
}

/// a list that opens, w/ a line to look for something in it; a number only finds that number of the Character List
fn pick<T>(ui: &mut Ui, id: &str, now: &str, choices: impl Iterator<Item = (T, String)>) -> Option<T> {
    pick_pictured(ui, id, now, choices, None)
}

/// where a list's moving pictures come from, and the character as a choice would make it; None: that one has no picture
type RowPictures<'a, T> = Option<(&'a mut ListPictures, &'a dyn Fn(&T) -> Option<Subject>)>;

/// the same, w/ a moving picture of what each choice makes of the character in front of it
fn pick_pictured<T>(
    ui: &mut Ui,
    id: &str,
    now: &str,
    choices: impl Iterator<Item = (T, String)>,
    mut pictures: RowPictures<T>,
) -> Option<T> {
    let mut picked = None;
    let list_id = ui.make_persistent_id(id);
    let filter_id = list_id.with("filter");
    let open_id = egui::Id::new("character page open list");
    let button = ui.add_sized([WIDTH, ui.spacing().interact_size.y], egui::Button::new(format!("{now}  ⏷")).truncate());
    let open = ui.data(|data| data.get_temp::<egui::Id>(open_id)) == Some(list_id);
    if button.clicked() {
        ui.data_mut(|data| if open { data.remove::<egui::Id>(open_id); } else { data.insert_temp(open_id, list_id); });
    }
    if ui.data(|data| data.get_temp::<egui::Id>(open_id)) != Some(list_id) {
        return None;
    }
    // a window of its own, not ComboBox's popup: its edge is what the person drags (user 2026-12-20: the Resize inside the
    // popup made "a box inside a box"). One window for every list, so they all keep the size it was given
    let start: egui::Vec2 = ui.data(|data| data.get_temp(picker_size_id())).unwrap_or(PICKER_SIZE);
    let list = egui::Window::new("list")
        .id(egui::Id::new("character page list"))
        .title_bar(false)
        .order(egui::Order::Foreground)
        .fixed_pos(button.rect.left_bottom())
        .resizable(true)
        .default_size(start)
        .min_size(PICKER_MIN)
        .max_size(PICKER_MAX)
        .show(ui.ctx(), |ui| {
            ui.data_mut(|data| data.insert_temp(picker_size_id(), ui.max_rect().size()));
            let mut filter: String = ui.data(|data| data.get_temp(filter_id)).unwrap_or_default();
            let typing = ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Type to look for it").desired_width(ui.available_width()));
            if button.clicked() {
                typing.request_focus();
            }
            let wanted = filter.trim().to_lowercase();
            let number = wanted.parse::<u32>().ok().map(|number| format!("No. {number}  "));
            let fits = |name: &str| number.as_ref().map_or_else(|| name.to_lowercase().contains(&wanted), |number| name.starts_with(number.as_str()));
            let mut found = choices.filter(|(_, name)| fits(name));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (row, (value, name)) in found.by_ref().take(SHOWN).enumerate() {
                    let subject = pictures.as_ref().and_then(|(_, subject_of)| subject_of(&value));
                    let mut next = |size| pictures.as_mut().zip(subject.clone()).and_then(|((pictures, _), subject)| pictures.picture(list_id.with(&name), subject, size));
                    let picture: Option<&mut dyn FnMut(usize) -> Option<egui::TextureId>> = if subject.is_some() { Some(&mut next) } else { None };
                    if picker_line(ui, list_id.with(row), &name, name == now, picture) {
                        picked = Some(value);
                    }
                }
                let more = found.count();
                if more > 0 {
                    ui.weak(format!("and {more} more, type a part of the name"));
                }
            });
            if picked.is_some() {
                filter.clear();
            }
            ui.data_mut(|data| data.insert_temp(filter_id, filter));
        });
    // closes w/ a pick, Escape, or a click that is neither in it nor on its button
    let inside = list.as_ref().map(|list| list.response.rect);
    let clicked_away = ui.input(|input| {
        input.pointer.any_click()
            && input.pointer.interact_pos().is_some_and(|at| !button.rect.contains(at) && !inside.is_some_and(|rect| rect.contains(at)))
    });
    if picked.is_some() || clicked_away || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        ui.data_mut(|data| data.remove::<egui::Id>(open_id));
    }
    picked
}

/// a line of a list: its picture, if any (asked for w/ its side in pixels, only when the line is in view), and its name; the whole line clicks (user 2026-12-20: only the name did)
fn picker_line(ui: &mut Ui, id: egui::Id, name: &str, chosen: bool, picture: Option<&mut dyn FnMut(usize) -> Option<egui::TextureId>>) -> bool {
    let background = ui.painter().add(egui::Shape::Noop);
    let content = ui
        .horizontal(|ui| {
            if let Some(picture) = picture {
                let (place, _) = ui.allocate_exact_size(egui::Vec2::splat(PICTURE_SHOWN), egui::Sense::hover());
                if ui.is_rect_visible(place) {
                    ui.painter().rect_filled(place, 4.0, PICTURE_BACKGROUND);
                    if let Some(texture) = picture((PICTURE_SHOWN * ui.ctx().pixels_per_point()) as usize) {
                        let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                        ui.painter().image(texture, place, whole, egui::Color32::WHITE);
                    }
                }
            }
            ui.add(egui::Label::new(name).selectable(false));
        })
        .response
        .rect;
    let rect = egui::Rect::from_min_size(content.min, egui::vec2(ui.max_rect().right() - content.left(), content.height()));
    let response = ui.interact(rect, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let visuals = ui.visuals();
    let fill = if chosen {
        Some(visuals.selection.bg_fill)
    } else if response.hovered() {
        Some(visuals.widgets.hovered.weak_bg_fill)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().set(background, egui::Shape::rect_filled(rect, visuals.widgets.hovered.corner_radius, fill));
    }
    response.clicked()
}

/// where the lists' size is, in egui's memory
fn picker_size_id() -> egui::Id {
    egui::Id::new("character page list size")
}

fn game_characters(game: &GameData) -> impl Iterator<Item = (u32, String)> + '_ {
    game.characters.iter().filter(|one| one.id != HERO).map(|one| (one.id, title(one.number, &one.name)))
}

fn name_of(game: &GameData, id: u32) -> String {
    game.character(id).map_or_else(|| "Choose…".into(), |one| title(one.number, &one.name))
}

/// one of a few words, its place is the value
fn choose(ui: &mut Ui, one: &mut Edited, at: usize, words: &[&str]) {
    let mut value = one.get(at);
    ui.horizontal(|ui| {
        for (index, word) in words.iter().enumerate() {
            ui.selectable_value(&mut value, index as u32, *word);
        }
    });
    if value != one.get(at) {
        one.set(at, value);
    }
}

fn row(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(name);
    add(ui);
    ui.end_row();
}

fn line(ui: &mut Ui, text: &mut String) -> egui::Response {
    ui.add(egui::TextEdit::singleline(text).desired_width(WIDTH))
}

fn about_mod(ui: &mut Ui, draft: &mut Draft) {
    let details = &mut draft.details;
    let name = if details.name.trim().is_empty() { "The mod (it needs a name)".to_string() } else { format!("The mod: {} {}", details.name, details.version) };
    egui::CollapsingHeader::new(name).id_salt("about the mod").default_open(details.name.is_empty()).show(ui, |ui| {
        egui::Grid::new("mod").num_columns(2).show(ui, |ui| {
            row(ui, "Name of the mod", |ui| drop(line(ui, &mut details.name)));
            row(ui, "Author", |ui| drop(line(ui, &mut details.author)));
            row(ui, "Version", |ui| drop(line(ui, &mut details.version)));
            row(ui, "Source", |ui| drop(line(ui, &mut details.source)));
            row(ui, "Credits", |ui| drop(line(ui, &mut details.credits)));
            row(ui, "Description", |ui| drop(ui.add(egui::TextEdit::multiline(&mut details.description).desired_rows(2).desired_width(WIDTH))));
        });
    });
}

/// the mod's characters, one more, and what could become one
fn cast(ui: &mut Ui, draft: &mut Draft, game: &GameData, shown: &mut usize, start: &mut Start) -> Result<(), String> {
    let mut gone = None;
    ui.horizontal_wrapped(|ui| {
        for (index, one) in draft.characters.iter().enumerate() {
            let name = if one.name.trim().is_empty() { "(no name)" } else { one.name.as_str() };
            ui.selectable_value(shown, index, RichText::new(name).strong());
        }
    });
    let mut result = Ok(());
    let more = if draft.characters.is_empty() { "Add a character" } else { "Add another character" };
    egui::CollapsingHeader::new(more).id_salt("add").default_open(draft.characters.is_empty()).show(ui, |ui| {
        egui::Grid::new("new").num_columns(2).show(ui, |ui| {
            row(ui, "Name", |ui| drop(line(ui, &mut start.name)));
            row(ui, "Starts as a copy of", |ui| {
                let now = start.like.map_or_else(|| "Choose…".into(), |like| name_of(game, like));
                start.like = pick(ui, "start", &now, game_characters(game)).or(start.like);
            });
        });
        let Some(like) = start.like.filter(|_| !start.name.trim().is_empty()) else {
            ui.weak("Give it a name and choose who it starts as.");
            return;
        };
        let mut added = None;
        if ui.button("Add it").clicked() {
            added = Some(draft.add(game, like, &start.name));
        }
        let words: Vec<String> = draft.candidates.iter().map(|candidate| candidate.words.clone()).collect();
        for (index, words) in words.iter().enumerate() {
            if added.is_none() && ui.button(format!("Add it with {words}")).on_hover_text("The mod has this look. It goes to the new character and changes nobody else any more.").clicked() {
                added = Some(draft.take(game, index, like, &start.name));
            }
        }
        match added {
            Some(Ok(())) => (*shown, *start) = (draft.characters.len() - 1, Start::default()),
            Some(Err(error)) => result = Err(error),
            None => {}
        }
    });
    if draft.characters.len() > 1 || !draft.candidates.is_empty() && !draft.characters.is_empty() {
        let name = &draft.characters[*shown].name;
        ui.menu_button(format!("Take {name} out of the mod"), |ui| {
            ui.label("Saves that have this character can't show it any more.");
            if ui.button("Take it out").clicked() {
                gone = Some(*shown);
                ui.close();
            }
        });
    }
    if let Some(index) = gone {
        draft.remove(index);
        *shown = 0;
    }
    result
}

/// the first row of a tab: another character of the game whose values for this tab are copied over this one's
fn load_from(ui: &mut Ui, id: &str, game: &GameData, error: &mut Option<String>, load: impl FnOnce(u32) -> Result<(), String>) {
    ui.horizontal(|ui| {
        ui.label("Load from…");
        if let Some(from) = pick(ui, id, "Choose a character", game_characters(game)) {
            if let Err(message) = load(from) {
                *error = Some(message);
            }
        }
    });
    ui.weak("Replaces what is on this tab with that character's values. Only this tab changes.");
    ui.add_space(6.0);
}

/// the name of the pose that has this value in one of the two bytes
fn pose_name(game: &GameData, value: u32) -> String {
    game.poses.iter().find(|pose| pose.value == value).map_or_else(|| format!("Pose {value}"), |pose| pose.name.clone())
}

fn basics(ui: &mut Ui, one: &mut Edited, game: &GameData, voice: &mut VoicePlayer, rom: Option<&Path>, mut pictured: Option<(&mut ListPictures, Subject)>, error: &mut Option<String>) {
    if one.is_change {
        ui.weak(format!("This changes {} of the game.", name_of(game, one.like)));
    }
    let pictured_subject = pictured.as_ref().map(|(_, subject)| subject.clone());
    load_from(ui, "load basics", game, error, |from| one.load_basics(game, from));
    egui::Grid::new("basics").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        row(ui, "Name", |ui| drop(line(ui, &mut one.name)));
        row(ui, "Full name", |ui| {
            let hint = egui::TextEdit::singleline(&mut one.full_name).hint_text("The same").desired_width(WIDTH);
            ui.add(hint).on_hover_text("Where the game has room for it, such as Super Saiyan Gogeta for Gogeta.");
        });
        row(ui, "Description", |ui| drop(ui.add(egui::TextEdit::multiline(&mut one.description).desired_rows(3).desired_width(WIDTH))));
        row(ui, "Race", |ui| choose(ui, one, RACE, &RACES));
        row(ui, "Gender", |ui| choose(ui, one, GENDER, &GENDERS));
        row(ui, "Type", |ui| choose(ui, one, TYPE, &TYPES));
        row(ui, "Rank", |ui| choose(ui, one, RANK, &RANKS));
        row(ui, "Body type", |ui| {
            let now = game.builds.iter().find(|build| build.value == one.build()).map_or("Its own", |build| build.name.as_str());
            let builds = game.builds.iter().map(|build| (build.value, build.name.clone()));
            let subject_of = |build: &u32| pictured_subject.as_ref().and_then(|subject| with_build(subject, *build));
            let pictures: RowPictures<u32> = pictured.as_mut().map(|(pictures, _)| (&mut **pictures, &subject_of as _));
            if let Some(build) = pick_pictured(ui, "build", now, builds, pictures) {
                one.set_build(build);
            }
        });
        // the two numbers a body type is made of
        row(ui, "Body class", |ui| {
            ui.horizontal(|ui| {
                let (mut class, mut size) = (one.build() & 0xFF, one.build() >> 8);
                let now = BODY_CLASSES.get(class as usize).map_or_else(|| format!("#{class}"), |name| (*name).to_owned());
                egui::ComboBox::from_id_salt("body class").selected_text(now).show_ui(ui, |ui| {
                    for (number, name) in BODY_CLASSES.iter().enumerate() {
                        ui.selectable_value(&mut class, number as u32, *name);
                    }
                }).response.on_hover_text("Changes the stance and the motions.");
                ui.label("Body size");
                // a character without a look of its own has 255 there, which stays until it's changed
                let most = if size > MOST_SIZE { size } else { MOST_SIZE };
                let changed = ui.add(egui::DragValue::new(&mut size).range(0..=most)).on_hover_text("0 to 21: how long the bones are.").changed();
                if changed {
                    size = size.min(MOST_SIZE);
                }
                let build = class | size << 8;
                if build != one.build() {
                    one.set_build(build);
                }
            });
        });
        // base_param +0xA and +0xB, through motion_change_param.bin (0x587720): the first is the stance a character stands in on the
        // field (motion 0), which is also the idle pose in flight and in battle; the second is motion 0x27
        row(ui, "Standing pose", |ui| {
            let now = pose_name(game, one.pose());
            let poses = game.poses.iter().map(|pose| (pose.value, pose.name.clone()));
            let subject_of = |pose: &u32| pictured_subject.as_ref().and_then(|subject| Some(Subject { poses: [*pose as u8, subject.poses[1]], pose: Pose::Standing, ..subject.clone() }));
            let pictures: RowPictures<u32> = pictured.as_mut().map(|(pictures, _)| (&mut **pictures, &subject_of as _));
            if let Some(pose) = pick_pictured(ui, "pose", &now, poses, pictures) {
                one.set_pose(pose);
            }
        });
        row(ui, "Second pose", |ui| {
            let now = pose_name(game, one.second_pose());
            let poses = game.poses.iter().map(|pose| (pose.value, pose.name.clone()));
            let subject_of = |pose: &u32| pictured_subject.as_ref().and_then(|subject| Some(Subject { poses: [subject.poses[0], *pose as u8], pose: Pose::Second, ..subject.clone() }));
            let pictures: RowPictures<u32> = pictured.as_mut().map(|(pictures, _)| (&mut **pictures, &subject_of as _));
            if let Some(pose) = pick_pictured(ui, "second pose", &now, poses, pictures) {
                one.set_second_pose(pose);
            }
        });
        row(ui, "Voice", |ui| {
            ui.horizontal(|ui| {
                let now = game.voices.iter().find(|voice| voice.value == one.get(VOICE)).map_or("Its own", |voice| voice.name.as_str());
                if let Some(chosen) = pick(ui, "voice", now, game.voices.iter().map(|voice| (voice.value, voice.name.clone()))) {
                    one.set(VOICE, chosen);
                }
                // one random line of the voice; another click plays another and stops the first
                let file = game.voice_file(one.get(VOICE));
                let can_play = file.is_some() && rom.is_some();
                let play = ui.add_enabled(can_play, egui::Button::new("Play")).on_hover_text("Plays a line of this voice.").on_disabled_hover_text("The game has no sound for this voice.");
                if let (true, Some(file), Some(rom)) = (play.clicked(), file, rom) {
                    voice.play(rom, file);
                }
            });
        });
        row(ui, "On the ship", |ui| {
            let hint = format!("Empty: what {} says", game.character(one.like).map_or("the character it is like", |like| like.name.as_str()));
            ui.add(egui::TextEdit::multiline(&mut one.ship_line).desired_rows(2).desired_width(WIDTH).hint_text(hint))
                .on_hover_text("What they say when the player meets them on the ship. Up to 4 lines of about 33 letters.");
        });
        if !one.is_change {
            row(ui, "Character List", |ui| drop(ui.checkbox(&mut one.listed, "It has a number in the list")));
            row(ui, "How they join", |ui| {
                ui.vertical(|ui| {
                    ui.radio_value(&mut one.join_automatic, false, "Only in the Character List").on_hover_text("The player gets them the way the game gives out characters from the list.");
                    ui.radio_value(&mut one.join_automatic, true, "Joins automatically").on_hover_text("They are in the party as soon as the game starts.");
                    // the other ways to get a character aren't in the game's code yet
                    for later in ["Reward of a quest", "Chance after a ring-out", "QR code"] {
                        ui.add_enabled(false, egui::RadioButton::new(false, format!("{later} (later)")));
                    }
                });
            });
        }
    });
}

fn strength(ui: &mut Ui, one: &mut Edited, game: &GameData, error: &mut Option<String>) {
    load_from(ui, "load strength", game, error, |from| one.load_strength(game, from));
    ui.weak("A character grows from its values at level 1 to those at level 99. Rank and race change how fast.");
    let mut number = |ui: &mut Ui, at: usize, most: u32| {
        let mut value = one.get(at);
        if ui.add(egui::DragValue::new(&mut value).range(0..=most)).changed() {
            one.set(at, value);
        }
    };
    egui::Grid::new("strength").num_columns(3).spacing([16.0, 6.0]).show(ui, |ui| {
        ui.label("");
        ui.strong("Level 1");
        ui.strong("Level 99");
        ui.end_row();
        for (name, first, last) in STRENGTH {
            // the health has four bytes, the others two
            let most = if name == "Health" { 999_999 } else { u16::MAX as u32 };
            ui.label(name);
            number(ui, first, most);
            match last {
                Some(last) => number(ui, last, most),
                None => drop(ui.weak("the same")),
            }
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    ui.strong("Skills");
    for (index, at) in SKILLS.into_iter().enumerate() {
        let now = game.skills.iter().find(|skill| skill.value == one.get(at)).map_or("None", |skill| skill.name.as_str());
        let skills = game.skills.iter().map(|skill| (skill.value, skill.name.clone()));
        if let Some(skill) = pick(ui, &format!("skill {index}"), now, std::iter::once((0, "None".to_string())).chain(skills)) {
            one.set(at, skill);
        }
    }
    ui.add_space(6.0);
    ui.strong("Moves it learns");
    if one.is_fusion() {
        ui.weak("In the game an EX fusion doesn't learn any, it has those of the two who fuse.");
    }
    let mut gone = None;
    for (index, learned) in one.moves.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label("Level");
            ui.add(egui::DragValue::new(&mut learned.level).range(1..=LAST_MOVE_LEVEL));
            let now = game.moves.iter().find(|known| known.value == learned.id).map_or("(no name)", |known| known.name.as_str());
            let moves = game.moves.iter().map(|known| (known.value, known.name.clone()));
            learned.id = pick(ui, &format!("move {index}"), now, moves).unwrap_or(learned.id);
            if ui.small_button("✖").clicked() {
                gone = Some(index);
            }
        });
    }
    if let Some(index) = gone {
        one.moves.remove(index);
    }
    if one.moves.len() < MOST_MOVES {
        if let (true, Some(first)) = (ui.button("Add a move").clicked(), game.moves.first()) {
            one.moves.push(Move { id: first.value, level: 1 });
        }
    }
}

/// the hero's last two are at 254 in the game, which nobody reaches
const LAST_MOVE_LEVEL: u32 = 254;

fn look(ui: &mut Ui, one: &mut Edited, people: &People, own_parts: &[Vec<String>], error: &mut Option<String>) {
    let game = people.game;
    load_from(ui, "load look", game, error, |from| one.look_like(game, from));
    egui::Grid::new("parts").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        for (slot, (kind, name)) in SLOTS.into_iter().enumerate() {
            if slot == EX_BRACELET_SLOT {
                // a toggle: which bracelet fits follows from the top's gender and body letter (Edited::set_ex_bracelet)
                row(ui, name, |ui| {
                    let mut on = one.ex_bracelet();
                    if ui.checkbox(&mut on, "").on_hover_text("The bracelet that fits the top's body shape").changed() {
                        let known: Vec<String> = game.parts[slot].iter().map(|part| part.part.clone()).collect();
                        one.set_ex_bracelet(on, &known);
                    }
                    // a mod like EX Fusion Ring Removal swaps every bracelet model for an empty one (user test 2026-12-21)
                    let bracelet = one.part(slot);
                    let hidden_by = people.others.iter().find(|other| other.models.iter().any(|model| *model == bracelet));
                    if let (true, Some(other)) = (on, hidden_by) {
                        ui.colored_label(ui.visuals().warn_fg_color, format!("Hidden while \"{}\" is on: it replaces this bracelet", other.name));
                    }
                });
                continue;
            }
            let own = own_parts[slot].iter().map(|part| (part.clone(), format!("{}  (this mod)", &part[1..])));
            let others = people.others.iter().flat_map(|other| {
                let of_kind = other.parts.iter().filter(move |(found, _)| found == kind);
                of_kind.map(move |(_, key)| (format!("@{}/{key}", other.id), format!("{key}  ({})", other.name)))
            });
            let games = game.parts[slot].iter().map(|part| (part.part.clone(), part.name.clone()));
            let mut all = std::iter::once((NONE.to_string(), "Nothing".to_string())).chain(own).chain(others).chain(games);
            let part = one.part(slot);
            let now = all.by_ref().find(|(value, _)| *value == part).map_or_else(|| part.clone(), |(_, name)| name);
            row(ui, name, |ui| {
                let own = own_parts[slot].iter().map(|part| (part.clone(), format!("{}  (this mod)", &part[1..])));
                let others = people.others.iter().flat_map(|other| {
                    let of_kind = other.parts.iter().filter(move |(found, _)| found == kind);
                    of_kind.map(move |(_, key)| (format!("@{}/{key}", other.id), format!("{key}  ({})", other.name)))
                });
                let games = game.parts[slot].iter().map(|part| (part.part.clone(), part.name.clone()));
                let all = std::iter::once((NONE.to_string(), "Nothing".to_string())).chain(own).chain(others).chain(games);
                if let Some(part) = pick(ui, kind, &now, all) {
                    one.set_part(slot, &part);
                }
            });
        }
    });
    ui.add_space(6.0);
    ui.strong("Colours");
    egui::Grid::new("colours").num_columns(8).spacing([12.0, 6.0]).show(ui, |ui| {
        for (index, name) in COLOURS.into_iter().enumerate() {
            let before = one.colour(index);
            // the game has them as the picture has them, without gamma
            let mut shown = before.map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8);
            ui.label(name);
            if ui.color_edit_button_srgb(&mut shown).changed() {
                one.set_colour(index, shown.map(|part| part as f32 / 255.0));
            }
            if index % 4 == 3 {
                ui.end_row();
            }
        }
    });
    ui.add_space(6.0);
    ui.weak("The game draws the small picture of the bottom screen itself the first time it starts with the character. Until then it shows the one of the character it is based on.");
}

/// true: it is to become what a freeform fusion of its pair is
fn fusion(ui: &mut Ui, one: &mut Edited, people: &People, error: &mut Option<String>) -> bool {
    let game = people.game;
    load_from(ui, "load fusion", game, error, |from| one.load_fusions(game, from));
    let mut is_fusion = one.is_fusion();
    ui.radio_value(&mut is_fusion, false, "An ordinary character");
    ui.radio_value(&mut is_fusion, true, "An EX fusion").on_hover_text("Two certain characters become this one, with their EX rings.");
    ui.weak("The other kind, the free fusion (KF), is put together by the game from any two characters, so it isn't a character of its own. To turn a free fusion into one, make it an EX fusion of the same two.");
    if is_fusion != one.is_fusion() {
        one.set_fusion(game, is_fusion);
    }
    let mut fuse = false;
    if one.is_fusion() {
        let who = |one: &Edited| one.fusions.first().map(|pair| (pair.first.clone(), pair.second.clone()));
        let before = who(one);
        fuse = pairs_of(ui, one, people);
        // a new character nobody worked on yet starts as what the game would make of the two (user 2026-12-28)
        fuse |= who(one) != before && one.is_untouched();
    }
    // the game doesn't fuse somebody who is fused already, not with the player either
    if !one.is_change && !one.is_fusion() {
        with_hero(ui, one, people);
    }
    fuse
}

/// what the created hero needs for an EX fusion with a new character
fn with_hero(ui: &mut Ui, one: &mut Edited, people: &People) {
    ui.add_space(10.0);
    ui.strong(format!("{} and the player's own character", one.name));
    ui.weak("The two can always do an EX fusion. Normally it needs nothing but the energy, as much as with the character this one is based on.");
    let mut own = one.with_hero.is_some();
    ui.checkbox(&mut own, "Choose what it needs");
    if own != one.with_hero.is_some() {
        one.set_with_hero(people.game, own);
    }
    if let Some(pair) = &mut one.with_hero {
        ui.push_id("with hero", |ui| egui::Frame::group(ui.style()).show(ui, |ui| this_pair(ui, pair, people, false)));
        ui.weak("In a requirement the first one is the player's character.");
    }
}

/// who becomes this one; true: it is to be filled in anew from the first pair
fn pairs_of(ui: &mut Ui, one: &mut Edited, people: &People) -> bool {
    let mut fuse = false;
    let game = people.game;
    let (mut gone, pairs) = (None, one.fusions.len());
    let who = one.name.clone();
    for (index, pair) in one.fusions.iter_mut().enumerate() {
        ui.add_space(8.0);
        ui.push_id(index, |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(if pairs > 1 { format!("Pair {} that becomes {who}", index + 1) } else { format!("Who becomes {who}") });
                    if pairs > 1 && ui.small_button("✖").clicked() {
                        gone = Some(index);
                    }
                });
                this_pair(ui, pair, people, true);
            });
        });
    }
    if let Some(index) = gone {
        one.fusions.remove(index);
    }
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        fuse = ui.button("Fill in from the first pair").on_hover_text("Strength, skills, moves, look and colours as a freeform fusion of the two has them. What you changed there is lost.").clicked();
        ui.weak("A new character gets this by itself when you choose the two.");
    });
    if pairs < MOST_FUSIONS && ui.button("Add another pair").on_hover_text("Other characters that become the same one.").clicked() {
        one.add_pair(game);
    }
    fuse
}

/// choose: who the two are can be chosen here
fn this_pair(ui: &mut Ui, pair: &mut Fusion, people: &People, choose: bool) {
    let game = people.game;
    egui::Grid::new("pair").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let two = [("First", &mut pair.first), ("Second", &mut pair.second)];
        for (name, who) in two.into_iter().filter(|_| choose) {
            row(ui, name, |ui| {
                if let Some(chosen) = pick(ui, name, &people.name(who), people.all()) {
                    *who = chosen;
                }
            });
        }
        row(ui, "Its special move", |ui| {
            const USUAL: &str = "The usual one";
            let known = pair.skill.map(|skill| game.fusion_skills.iter().find(|one| one.value == skill).map_or("(no name)", |one| one.name.as_str()));
            let skills = game.fusion_skills.iter().map(|skill| (skill.value, skill.name.clone()));
            pair.skill = pick(ui, "skill", known.unwrap_or(USUAL), skills).or(pair.skill);
        });
        if let Some(energy) = &mut pair.energy {
            row(ui, "Energy it takes", |ui| {
                ui.horizontal(|ui| {
                    for (name, amount) in ENERGIES.into_iter().zip(energy) {
                        ui.label(name);
                        ui.add(egui::DragValue::new(amount).range(0..=MOST_ENERGY));
                    }
                });
            });
        }
    });
    ui.add_space(4.0);
    ui.label("What has to be true before they can fuse:");
    let mut gone = None;
    for (index, condition) in pair.conditions.iter_mut().enumerate() {
        ui.push_id(index, |ui| {
            ui.horizontal_wrapped(|ui| {
                requirement(ui, condition, people);
                if ui.small_button("✖").clicked() {
                    gone = Some(index);
                }
            });
        });
    }
    if let Some(index) = gone {
        pair.conditions.remove(index);
    }
    if pair.conditions.is_empty() {
        ui.weak("Nothing but the two and the energy.");
    }
    if pair.conditions.len() < MOST_CONDITIONS && ui.button("Add a requirement").clicked() {
        pair.conditions.push(Condition { kind: 0, value: "10".into() });
    }
}

/// no fusion of the game takes more than three digits, the field has room for more
const MOST_ENERGY: u16 = 999;

fn requirement(ui: &mut Ui, condition: &mut Condition, people: &People) {
    let mut kind = condition.kind;
    ComboBox::from_id_salt("kind").width(WIDTH - 40.0).selected_text(CONDITIONS[kind].1).show_ui(ui, |ui| {
        for (index, (_, words, _)) in CONDITIONS.into_iter().enumerate() {
            ui.selectable_value(&mut kind, index, words);
        }
    });
    let choices = people.game.choices(kind);
    if kind != condition.kind {
        let value = match CONDITIONS[kind].2 {
            Asks::Number => "10".into(),
            Asks::Character => String::new(),
            _ => choices.first().map(|choice| number_text(choice.value)).unwrap_or_default(),
        };
        *condition = Condition { kind, value };
    }
    match CONDITIONS[kind].2 {
        Asks::Number => {
            let mut number: u32 = condition.value.parse().unwrap_or(1);
            if ui.add(egui::DragValue::new(&mut number).range(1..=999)).changed() {
                condition.value = number.to_string();
            }
        }
        Asks::Character => {
            if let Some(chosen) = pick(ui, "who", &people.name(&condition.value), people.all()) {
                condition.value = chosen;
            }
        }
        _ => {
            let is_this = |value: u32| number_of(&condition.value) == Some(value);
            let now = choices.iter().find(|choice| is_this(choice.value)).map_or(condition.value.clone(), |choice| choice.name.clone());
            let chosen = pick(ui, "what", &now, choices.iter().map(|choice| (choice.value, choice.name.clone())));
            if let Some(value) = chosen {
                condition.value = number_text(value);
            }
        }
    }
}

fn number_text(value: u32) -> String {
    zakuro_core::mods::packages::character_editor::hash_text(value)
}

/// "0x1F" or "31"
fn number_of(text: &str) -> Option<u32> {
    match text.strip_prefix("0x") {
        Some(digits) => u32::from_str_radix(digits, 16).ok(),
        None => text.parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, Shape, Vec2};

    /// all words on the page
    fn sees(page: &mut CharacterPage, ctx: &egui::Context) -> String {
        let mut words = Vec::new();
        for _ in 0..3 {
            let screen_rect = Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 3000.0)));
            let input = egui::RawInput { screen_rect, focused: true, ..Default::default() };
            let mut output = ctx.clone().run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| drop(page.show(ui)));
            });
            words = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
        }
        let texts = words.into_iter().filter_map(|shape| match shape.shape {
            Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        });
        texts.collect::<Vec<_>>().join("\n")
    }

    fn wait(page: &mut CharacterPage) -> Option<(PathBuf, bool)> {
        while page.work.is_some() {
            if let Some(done) = page.finished() {
                return Some(done);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        None
    }

    #[test]
    fn the_overview_lists_only_mods_w_a_whole_character() {
        let new = Other { id: "a".into(), name: "A".into(), version: "1.0.0".into(), characters: vec![("tora".into(), "Tora".into())], ..Other::default() };
        let both = Other { id: "b".into(), replaced: vec![("0x20".into(), "Goku".into())], ..new.clone() };
        let changes = Other { id: "c".into(), characters: vec![], replaced: vec![("0x20".into(), String::new())], ..new.clone() };
        let parts = Other { id: "d".into(), characters: vec![], parts: vec![("hair".into(), "h".into())], ..new.clone() };
        let models = Other { id: "e".into(), characters: vec![], models: vec!["hair_257a".into(), "face_126a".into()], ..new.clone() };
        let look = Other { id: "f".into(), characters: vec![], looks: vec!["074a".into()], ..new.clone() };
        let all = [new.clone(), both.clone(), changes.clone(), parts, models.clone(), look.clone()];
        let ids: Vec<&str> = with_characters(&all).map(|other| other.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "e", "f"]);
        assert_eq!(cast_text(&new, None), "Tora (new)");
        assert_eq!(cast_text(&both, None), "Tora (new), Goku (replaces)");
        assert_eq!(cast_text(&changes, None), "0x20 (replaces)");
        assert_eq!(cast_text(&models, None), "hair_257a (new model), face_126a (new model)");
        // w/ the game: who wears them, each once
        let mut game = GameData::default();
        let towane = |id| zakuro_core::mods::packages::character_names::Character { id, number: None, name: "Towane".into(), look: "126a".into(), look_file: Vec::new() };
        let towa = zakuro_core::mods::packages::character_names::Character { name: "Towa".into(), ..towane(0x12) };
        game.characters = vec![towane(0x10), towane(0x11), towa];
        game.add_wearer("hair_257a", 0x10);
        game.add_wearer("face_126a", 0x11);
        game.add_wearer("face_126a", 0x12);
        // Towa shares only the face: Towane wears more of them
        assert_eq!(cast_text(&models, Some(&game)), "Towane (new model)");
        let face = Other { models: vec!["face_126a".into()], ..models.clone() };
        assert_eq!(cast_text(&face, Some(&game)), "Towane (new model), Towa (new model)");
        assert_eq!(cast_text(&look, Some(&game)), "074a (new look)");
        assert_eq!(few_names((1..=7).map(|at| at.to_string()).collect()), ["1", "2", "3", "4 and 3 more"]);
    }

    /// w/ the real game: GAME_ROM=<game.3ds> MODELS=hair_257a,face_126a LOOKS=074a; prints who wears them, as the overview names them
    #[test]
    #[ignore]
    fn real_models_name_their_wearers() {
        let rom = PathBuf::from(std::env::var_os("GAME_ROM").unwrap());
        let list = |name| std::env::var(name).unwrap_or_default().split(',').filter(|one| !one.is_empty()).map(String::from).collect::<Vec<_>>();
        let game = read_game(&rom).unwrap();
        let other = Other { models: list("MODELS"), looks: list("LOOKS"), ..Other::default() };
        for model in &other.models {
            let wearers: Vec<String> = game.wearers_of_model(model).map(|one| format!("{} No.{:?}", one.name, one.number)).collect();
            println!("{model}: {}", wearers.join(", "));
        }
        println!("{}", cast_text(&other, Some(&game)));
        assert!(other.models.iter().all(|model| game.wearers_of_model(model).next().is_some()), "a model nobody wears");
    }

    /// w/ the real game: GAME_ROM=<game.3ds> DATA=<data folder with the mods> FUSIONS=<list.json> MADE=<new zip>: makes a package of
    /// freeform-like fusions. The list: {"name", "description", "fusions": [["Krillora", "0x250", "@<mod>/<key>"], ...]}
    #[test]
    #[ignore]
    fn real_fusions_of_mods_can_be_made() {
        let path = |name| PathBuf::from(std::env::var_os(name).unwrap());
        let game = read_game(&path("GAME_ROM")).unwrap();
        let list: serde_json::Value = serde_json::from_slice(&std::fs::read(path("FUSIONS")).unwrap()).unwrap();
        let mut draft = Draft::new();
        draft.details.name = list["name"].as_str().unwrap().into();
        draft.details.description = list["description"].as_str().unwrap().into();
        for (index, fusion) in list["fusions"].as_array().unwrap().iter().enumerate() {
            let [name, first, second] = [0, 1, 2].map(|at| fusion[at].as_str().unwrap());
            draft.add(&game, 0x250, name).unwrap();
            draft.characters[index].set_fusion(&game, true);
            let pair = &mut draft.characters[index].fusions[0];
            (pair.first, pair.second) = (first.into(), second.into());
            draft.fuse(&game, index, &path("DATA")).unwrap();
            let one = &draft.characters[index];
            println!("{name}: rank {}, {} moves, {:?}", one.get(5), one.moves.len(), (0..SLOTS.len()).map(|slot| one.part(slot)).collect::<Vec<_>>());
        }
        let mut others = Vec::new();
        for id in list["needs"].as_object().unwrap() {
            others.push(Other { id: id.0.clone(), name: id.1.as_str().unwrap().into(), ..Other::default() });
        }
        draft.save(&game, &others, &path("MADE")).unwrap();
    }

    /// w/ the real game: GAME_ROM=<game.3ds> MOD_PACKAGES=<folder of zips> MADE=<empty folder>; what it makes can be looked at there
    #[test]
    #[ignore]
    fn real_mods_can_be_changed() {
        let path = |name| PathBuf::from(std::env::var_os(name).unwrap());
        let (rom, made) = (path("GAME_ROM"), path("MADE"));
        let (mut page, ctx) = (CharacterPage::default(), egui::Context::default());
        page.open(Source::New, rom.clone());
        wait(&mut page);
        assert_eq!(page.error, None);
        let game = page.game.clone().unwrap();
        println!("{} skills, {} moves, {} fusion moves", game.skills.len(), game.moves.len(), game.fusion_skills.len());

        // a fusion of Krillin and Yamcha that looks like Gogeta
        let find = |name: &str| game.characters.iter().find(|one| one.name == name && one.number.is_some()).unwrap();
        let (krillin, yamcha, gogeta) = (find("Krillin"), find("Yamcha"), find("Gogeta"));
        let draft = &mut page.tabs[0].draft;
        draft.details.name = "Editor check".into();
        draft.add(&game, krillin.id, "Krigeta").unwrap();
        let one = &mut draft.characters[0];
        one.look_like(&game, gogeta.id).unwrap();
        one.set(RANK, 3);
        one.set(0x24, 777);
        one.moves.truncate(1);
        one.set_fusion(&game, true);
        one.fusions[0].first = character_text(krillin.id);
        one.fusions[0].second = character_text(yamcha.id);
        one.fusions[0].conditions = vec![Condition { kind: 0, value: "12".into() }, Condition { kind: 12, value: character_text(gogeta.id) }];
        for (tab, words) in [(Tab::Basics, "Krigeta"), (Tab::Strength, "Moves it learns"), (Tab::Look, "Colours"), (Tab::Fusion, "Yamcha")] {
            page.tabs[0].tab = tab;
            let seen = sees(&mut page, &ctx);
            println!("---\n{seen}");
            assert!(seen.contains(words), "{words}");
        }
        page.save(made.join("editor.zip"), false);
        assert!(wait(&mut page).is_some(), "{:?}", page.error);
        assert!(page.tabs.is_empty());
        page.open(Source::Zip(made.join("editor.zip")), rom.clone());
        wait(&mut page);
        assert_eq!(page.error, None);
        let one = &page.tabs[0].draft.characters[0];
        assert_eq!((one.get(RANK), one.get(0x24), one.moves.len(), one.is_fusion()), (3, 777, 1, true));
        assert_eq!(one.fusions[0].conditions.len(), 2);

        for zip in std::fs::read_dir(path("MOD_PACKAGES")).unwrap().flatten().map(|entry| entry.path()) {
            page.tabs.clear();
            page.open(Source::Zip(zip.clone()), rom.clone());
            wait(&mut page);
            let Some(draft) = page.tabs.last().map(|tab| &tab.draft) else {
                println!("{}: {:?}", zip.display(), page.error);
                continue;
            };
            let names: Vec<_> = draft.characters.iter().map(|one| (one.name.clone(), one.is_change)).collect();
            let candidates: Vec<_> = draft.candidates.iter().map(|one| one.words.clone()).collect();
            println!("{}: {names:?} {candidates:?}", zip.display());
            let out = made.join(zip.file_name().unwrap());
            if !draft.characters.is_empty() {
                page.save(out, false);
                println!("  saved: {}, {:?}", wait(&mut page).is_some(), page.error);
                page.tabs.clear();
            }
        }
    }
}

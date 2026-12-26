//! what the Save Editor window (side_window.rs) shows: the DBF Save Editor 1.5's features (the created character, the free
//! fusion, the characters, energies and dragon balls) over the running game's save, for testing. Opens next to Cheats. fix_zakuro.py puts this file into the port's copy
//! of Zakuro as a child of menus.rs. The save is read and written by cheats/lua/save_editor.lua, which scripts.rs serves
//! (EditorRequest / EditorAnswer); the window keeps the changes as a draft and sends them with Apply.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};

use egui::{Align, Color32, ComboBox, DragValue, Layout, RichText, Ui};
use zakuro_core::cheats::scripts::{Edit, EditValue, EditorRequest, FusionView, HeroView, LookView, Scripts, Snapshot};
use zakuro_core::mods::packages::character_editor::{GameData, Named, BODY_CLASSES, COLOURS, GENDERS, MOST_SIZE, POSE_NAMES, RACES, RANKS, TYPES};
use zakuro_core::mods::packages::names_of_mods;

/// the DBF Save Editor's Experience.Level.txt: row n = the experience that level n + 1 needs (row 0 = 0)
const LEVELS: &str = include_str!("save_editor_levels.txt");
/// level 100 isn't in the table: the experience the cheats give for it (library.lua LEVEL.HIGHEST)
const LEVEL_100_EXPERIENCE: u32 = 0x02FF_FFFF;
const HIGHEST_LEVEL: u32 = 100;
/// a name in the save has 7 characters (save_editor.lua NAME_UNITS)
const NAME_LENGTH: usize = 7;
/// a move that isn't there, in a character's list of moves
const NO_MOVE: u32 = 0xFFFF;
/// a body class is one byte
const CLASS_MASK: u32 = 0xFF;
/// the most that a list shows at once, a typed word narrows it down
const MOST_SHOWN: usize = 200;
const COMBO_WIDTH: f32 = 170.0;
/// the first part of a body's value: class | size << 8 (loader/character_editor.rs NORMAL_BUILD)
const SIZE_SHIFT: u32 = 8;
/// nobody / no part, in a team slot, a fused-with id or the EX bracelet (save_editor.lua NO_MEMBER; character_editor NO_PART)
const NOBODY: u32 = u32::MAX;
/// a team's name has 7 characters (save_editor.lua TEAM_NAME_UNITS)
const TEAM_NAME_LENGTH: usize = 7;
/// a team's members in the save: the hero is 0, the free fusion 1 (save-editor-pass2-plan.md)
const HERO_ID: u32 = 0;
const FREE_FUSION_ID: u32 = 1;
/// the table of the Characters tab: the width of each column to begin with (the name's is that of the game's longest name), the
/// least a column can be dragged to, the space between cells and the margin around the table
const NAME_COLUMN: f32 = 230.0;
const LEVEL_COLUMN: f32 = 70.0;
const RECRUITED_COLUMN: f32 = 80.0;
const LEAST_COLUMN: f32 = 40.0;
const CELL_SPACING: [f32; 2] = [8.0, 4.0];
const TABLE_MARGIN: i8 = 8;
const COLUMNS: [&str; 6] = ["No. / Name", "Level", "Move 1", "Move 2", "Move 3", "Recruited"];
/// a created character's record, which is what a .avt file is
const AVATAR_SIZE: usize = 0x228;
/// the names of the 6 parts of a look, in the save's order (top, bottom, head, hair, EX bracelet, face)
const LOOK_PARTS: [&str; 6] = ["Top", "Bottom", "Head", "Hair", "EX bracelet", "Face"];
const TOP: usize = 0;
const EX_BRACELET: usize = 4;
const CLOTHES_NOTE: &str = "Clothes and colours show after the model reloads (change area or open the Changing Room).";

fn level_rows() -> &'static [u32] {
    static ROWS: OnceLock<Vec<u32>> = OnceLock::new();
    ROWS.get_or_init(|| LEVELS.lines().filter_map(|line| line.trim().parse().ok()).collect())
}

/// the level an experience makes, as the game does
fn level_of(experience: u32) -> u32 {
    if experience >= LEVEL_100_EXPERIENCE {
        return HIGHEST_LEVEL;
    }
    level_rows().iter().take_while(|&&needed| needed <= experience).count().max(1) as u32
}

/// the experience a level starts at
fn experience_of(level: u32) -> u32 {
    if level >= HIGHEST_LEVEL {
        return LEVEL_100_EXPERIENCE;
    }
    level_rows().get(level.saturating_sub(1) as usize).copied().unwrap_or(0)
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Hero,
    Characters,
    Fusion,
    Teams,
    Energies,
}

/// the pages of a created character: My Character and each free fusion have the same ones
#[derive(Clone, Copy, Default, PartialEq)]
enum CreatedPage {
    #[default]
    Information,
    Appearance,
}

/// what the Characters tab's search box looks at
#[derive(Clone, Copy, Default, PartialEq)]
enum FindBy {
    #[default]
    Name,
    PassiveSkill,
    Move,
}

/// what the window keeps between frames
#[derive(Default)]
pub struct SaveEditor {
    tab: Tab,
    hero_page: CreatedPage,
    fusion_page: CreatedPage,
    find_by: FindBy,
    /// the id of the character whose inspector is open
    inspected: Option<u32>,
    /// the parts a look can have, from the game (GameData::look_part_choices)
    part_choices: [Vec<Named>; 6],
    /// the generation of the last answer taken
    seen: u64,
    /// the save as it was read, and what's been changed in it since
    base: Option<Snapshot>,
    draft: Option<Snapshot>,
    /// a first read was asked for since the window opened
    asked: bool,
    problem: Option<String>,
    /// names of things, once the game's files are read (in a thread: they're big)
    game: Option<Arc<GameData>>,
    reading: Option<Receiver<Result<GameData, String>>>,
    tried_reading: bool,
    /// id of a character: its Character List number, its name
    names: HashMap<u32, (Option<u16>, String)>,
    filter: String,
    show_bosses: bool,
    /// the widths of the Characters table's columns, once the names are known or one was dragged
    columns: Option<[f32; 6]>,
    /// every character by list number, for who a free fusion is made of
    people: Vec<Named>,
    /// the body types that a save can have
    builds: Vec<Named>,
    /// a file window that's open, in a thread so that the game goes on
    picking: Option<Receiver<Result<Option<Picked>, String>>>,
    /// what came out of it, waiting for the scripts
    picked: Option<Picked>,
    notice: Option<String>,
}

/// what a file window was for, done as far as it goes without the game
enum Picked {
    /// a record (0 the hero, 1 the free fusion) and the .avt for it as hex text
    Put(usize, String),
    Saved(PathBuf),
}

/// what a click on one of the .avt buttons asks for
enum AvatarFile {
    Import(usize),
    Export(String, String),
    /// a fusion made of two .avt files, for this record
    Fuse(usize),
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    (0..text.len() / 2).map(|at| u8::from_str_radix(text.get(at * 2..at * 2 + 2)?, 16).ok()).collect()
}

fn read_avatar(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() != AVATAR_SIZE {
        return Err(format!("{} is not an avatar: it has {} bytes, not {AVATAR_SIZE}.", path.display(), bytes.len()));
    }
    Ok(bytes)
}

/// the DBF Save Editor 1.5's "Make new fusion": the base with the other one's bottom, hair and some colours
fn fuse(base: &[u8], other: &[u8]) -> Vec<u8> {
    let mut fused = base.to_vec();
    // the second character fused is the first of the other file
    fused[8..12].copy_from_slice(&other[4..8]);
    // (place in the record, bytes): parts and colours of the first look, as its FreeFusionView.cs copies them
    for (at, count) in [(300, 3), (312, 3), (276, 4), (296, 3), (284, 4), (308, 3), (340, 3)] {
        fused[at..at + count].copy_from_slice(&other[at..at + count]);
    }
    fused[328..331].copy_from_slice(&other[332..335]);
    // the EX bracelet is shown
    fused[354] = 2;
    // initialised, a free fusion, and the first row and look (the ones changed here) are in use
    fused[0x20] = 0x11;
    fused
}

/// asks for the files and reads or writes them; none when it was cancelled
fn pick(what: AvatarFile) -> Result<Option<Picked>, String> {
    let dialog = |title: &str| rfd::FileDialog::new().set_title(title).add_filter("Avatar", &["avt"]);
    match what {
        AvatarFile::Import(record) => {
            let Some(path) = dialog("Import an avatar").pick_file() else { return Ok(None) };
            Ok(Some(Picked::Put(record, hex(&read_avatar(&path)?))))
        }
        AvatarFile::Export(name, record) => {
            let bytes = unhex(&record).filter(|bytes| bytes.len() == AVATAR_SIZE).ok_or("The save's character couldn't be read.")?;
            let name: String = name.chars().filter(|one| !r#"\/:*?"<>|"#.contains(*one) && !one.is_control()).collect();
            let Some(path) = dialog("Export as an avatar").set_file_name(format!("{name}.avt")).save_file() else { return Ok(None) };
            std::fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
            Ok(Some(Picked::Saved(path)))
        }
        AvatarFile::Fuse(record) => {
            let Some(base) = dialog("Fuse two avatars: the first, whose body it gets").pick_file() else { return Ok(None) };
            let base = read_avatar(&base)?;
            let Some(other) = dialog("Fuse two avatars: the second").pick_file() else { return Ok(None) };
            Ok(Some(Picked::Put(record, hex(&fuse(&base, &read_avatar(&other)?)))))
        }
    }
}

fn number_edit(edits: &mut Vec<Edit>, field: &str, index: usize, slot: usize, value: i64) {
    edits.push(Edit { field: field.into(), index: index as u32, slot: slot as u32, value: EditValue::Number(value) });
}

fn text_edit(edits: &mut Vec<Edit>, field: &str, index: usize, text: &str) {
    edits.push(Edit { field: field.into(), index: index as u32, slot: 0, value: EditValue::Text(text.to_owned()) });
}

/// a colour as save_editor.lua's avatar.colour takes it: 0xRRGGBB
fn colour_value([red, green, blue]: [u8; 3]) -> i64 {
    i64::from(red) << 16 | i64::from(green) << 8 | i64::from(blue)
}

/// the changes of the look a created character has on; record: 0 the hero, 1 the free fusion
fn look_changes(edits: &mut Vec<Edit>, record: usize, was: &LookView, now: &LookView) {
    for (slot, (old, new)) in was.parts.iter().zip(&now.parts).enumerate() {
        if old != new {
            number_edit(edits, "avatar.part", record, slot + 1, i64::from(*new));
        }
    }
    for (slot, (old, new)) in was.colours.iter().zip(&now.colours).enumerate() {
        if old != new {
            number_edit(edits, "avatar.colour", record, slot + 1, colour_value(*new));
        }
    }
    if was.bracelet != now.bracelet {
        // on: the part to use when the look has none
        number_edit(edits, "avatar.bracelet", record, 0, if now.bracelet { i64::from(now.parts[EX_BRACELET]) } else { 0 });
    }
    if was.tail != now.tail {
        number_edit(edits, "avatar.tail", record, 0, i64::from(now.tail));
    }
}

/// the changes of a created character; record: 0 the hero, 1 the free fusion, whose fields have other names
fn created_changes(texts: &mut Vec<Edit>, edits: &mut Vec<Edit>, record: usize, was: &HeroView, now: &HeroView) {
    let (row, rest) = if record == 0 { ("hero", "hero") } else { ("fusion", "avatar") };
    for (field, old, new) in [
        ("rank", was.rank, now.rank),
        ("race", was.race, now.race),
        ("gender", was.gender, now.gender),
        ("body_class", was.body_class, now.body_class),
        ("size", was.size, now.size),
        ("pose", was.pose, now.pose),
        ("second_pose", was.second_pose, now.second_pose),
        ("victory_pose", was.victory_pose, now.victory_pose),
        ("type", was.type_, now.type_),
    ] {
        if old != new {
            number_edit(edits, &format!("{row}.{field}"), record, 0, i64::from(new));
        }
    }
    for slot in 0..3 {
        if was.moves[slot] != now.moves[slot] {
            number_edit(edits, &format!("{rest}.move"), record, slot + 1, i64::from(now.moves[slot]));
        }
    }
    if was.experience != now.experience {
        number_edit(edits, "avatar.experience", record, 0, i64::from(now.experience));
    }
    look_changes(edits, record, &was.look, &now.look);
    if was.name != now.name {
        text_edit(texts, &format!("{rest}.name"), record, &now.name);
    }
}

/// the changes of a free fusion; record: its created-character record. Who is fused comes before it's made active, and that
/// before its values: a first fusion begins as a copy of the hero
fn fusion_changes(texts: &mut Vec<Edit>, edits: &mut Vec<Edit>, record: usize, was: &FusionView, now: &FusionView) {
    for (field, old, new) in [
        ("fusion.first", was.first, now.first),
        ("fusion.second", was.second, now.second),
        ("fusion.active", was.active.into(), now.active.into()),
    ] {
        if old != new {
            number_edit(edits, field, record, 0, i64::from(new));
        }
    }
    created_changes(texts, edits, record, &was.who, &now.who);
}

/// the changes between what was read and the draft, as save_editor.lua's fields; the texts (names) come first
fn changes(base: &Snapshot, draft: &Snapshot) -> Vec<Edit> {
    let (mut texts, mut edits) = (Vec::new(), Vec::new());
    // before the hero's other values: it decides which row, look and moves those go to
    if base.hero.fused_with != draft.hero.fused_with {
        number_edit(&mut edits, "hero.fused_with", HERO_ID as usize, 0, i64::from(draft.hero.fused_with.unwrap_or(NOBODY)));
    }
    created_changes(&mut texts, &mut edits, HERO_ID as usize, &base.hero, &draft.hero);
    fusion_changes(&mut texts, &mut edits, FREE_FUSION_ID as usize, &base.fusion, &draft.fusion);

    for (old, new) in base.characters.iter().zip(&draft.characters) {
        let index = old.index as usize;
        if old.experience != new.experience {
            number_edit(&mut edits, "character.experience", index, 0, i64::from(new.experience));
        }
        for slot in 0..3 {
            if old.moves[slot] != new.moves[slot] {
                number_edit(&mut edits, "character.move", index, slot + 1, i64::from(new.moves[slot]));
            }
        }
        if !old.recruited && new.recruited {
            number_edit(&mut edits, "character.recruit", index, 0, 1);
        }
    }
    for (number, (old, new)) in base.energies.iter().zip(&draft.energies).enumerate() {
        if old.0 != new.0 {
            number_edit(&mut edits, "energy.amount", number + 1, 0, i64::from(new.0));
        }
        if old.1 != new.1 {
            number_edit(&mut edits, "energy.cap", number + 1, 0, i64::from(new.1));
        }
    }
    for (number, (old, new)) in base.dragon_balls.iter().zip(&draft.dragon_balls).enumerate() {
        if old != new {
            number_edit(&mut edits, "dragon_ball", number + 1, 0, i64::from(*new));
        }
    }
    for (number, (old, new)) in base.teams.iter().zip(&draft.teams).enumerate() {
        if old.name != new.name {
            text_edit(&mut texts, "team.name", number + 1, &new.name);
        }
        for slot in 0..old.members.len() {
            if old.members[slot] != new.members[slot] {
                number_edit(&mut edits, "team.member", number + 1, slot + 1, i64::from(new.members[slot]));
            }
        }
    }
    texts.extend(edits);
    texts
}

/// a choice of words, the value is the place in the list
fn word_combo(ui: &mut Ui, id: &str, value: &mut u32, words: &[&str]) {
    let shown = words.get(*value as usize).map_or_else(|| format!("#{value}"), |word| (*word).to_owned());
    ComboBox::from_id_salt(id).width(COMBO_WIDTH).selected_text(shown).show_ui(ui, |ui| {
        for (number, word) in words.iter().enumerate() {
            ui.selectable_value(value, number as u32, *word);
        }
    });
}

/// a choice from what the game has, w/ a box to type a word that narrows it down; without the game's lists a number
fn named_combo(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, value: &mut u32, choices: Option<&[Named]>, none: Option<(u32, &str)>) {
    wide_combo(ui, id, COMBO_WIDTH, value, choices, none);
}

/// named_combo of a width, longer names are cut off
fn wide_combo(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, width: f32, value: &mut u32, choices: Option<&[Named]>, none: Option<(u32, &str)>) {
    let Some(choices) = choices.filter(|choices| !choices.is_empty()) else {
        ui.add(DragValue::new(value).range(0..=NO_MOVE));
        return;
    };
    let id = egui::Id::new(id);
    let current = choices
        .iter()
        .find(|choice| choice.value == *value)
        .map(|choice| choice.name.clone())
        .or_else(|| none.filter(|(number, _)| number == value).map(|(_, name)| name.to_owned()))
        .unwrap_or_else(|| format!("0x{value:X}"));
    let filter_id = id.with("filter");
    // by itself egui closes the list with every click, the one into the box to type in too (user 2026-12-22)
    let list = ComboBox::from_id_salt(id).width(width).truncate().selected_text(current).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let shown = list.show_ui(ui, |ui| {
        let kept: Option<String> = ui.data_mut(|data| data.get_temp(filter_id));
        let just_opened = kept.is_none();
        let mut filter = kept.unwrap_or_default();
        let typing = ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Type to look for it"));
        if just_opened {
            typing.request_focus();
        }
        let word = filter.to_lowercase();
        ui.data_mut(|data| data.insert_temp(filter_id, filter));
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            if let Some((number, name)) = none {
                if ui.selectable_value(value, number, name).clicked() {
                    ui.close();
                }
            }
            let matching = choices.iter().filter(|choice| word.is_empty() || choice.name.to_lowercase().contains(&word));
            let mut count = 0;
            for choice in matching {
                count += 1;
                if count > MOST_SHOWN {
                    ui.label(RichText::new("More: type a word to narrow it down.").weak());
                    break;
                }
                if ui.selectable_value(value, choice.value, &choice.name).clicked() {
                    ui.close();
                }
            }
        });
    });
    if shown.inner.is_none() {
        ui.data_mut(|data| data.remove::<String>(filter_id)); // closed: the next time it starts with everything
    }
}

impl SaveEditor {
    /// the answer of the scripts, once there is a new one
    fn take_answer(&mut self, scripts: &Scripts) {
        let Some(answer) = scripts.editor_answer().filter(|answer| answer.generation != self.seen) else { return };
        self.seen = answer.generation;
        match &answer.result {
            Ok(snapshot) => {
                self.problem = None;
                self.base = Some(snapshot.clone());
                self.draft = Some(snapshot.clone());
            }
            Err(error) => self.problem = Some(error.clone()),
        }
    }

    /// reads the game's files in a thread the first time, for the names of characters, moves, poses and bodies
    fn read_game_soon(&mut self, rom: &Path) {
        if self.tried_reading {
            return;
        }
        self.tried_reading = true;
        let (sender, receiver) = channel();
        let rom = rom.to_owned();
        std::thread::spawn(move || drop(sender.send(crate::character_page::read_game(&rom))));
        self.reading = Some(receiver);
    }

    fn take_game(&mut self, ctx: &egui::Context) {
        let Some(receiver) = &self.reading else { return };
        match receiver.try_recv() {
            Ok(read) => {
                self.reading = None;
                if let Err(error) = &read {
                    log::warn!("save editor: only numbers, no names: {error}");
                    self.problem = Some(format!("Only numbers can be shown, no names. {error}"));
                }
                if let Ok(game) = read {
                    self.names = game.characters.iter().map(|one| (one.id, (one.number, one.name.clone()))).collect();
                    // the files read here are those without mods (user 2026-12-23: Majin Kuu was only "Character 4590")
                    self.names.extend(names_of_mods());
                    self.part_choices = game.look_part_choices();
                    let mut people: Vec<_> = self.names.iter().map(|(id, (number, _))| (*number, *id)).collect();
                    people.sort_by_key(|(number, id)| (number.is_none(), *number, *id));
                    self.people = people.into_iter().map(|(_, id)| Named { value: id, name: character_text(&self.names, id).1 }).collect();
                    // a character without a look has a size that isn't one
                    self.builds = game.builds.iter().filter(|build| build.value >> SIZE_SHIFT <= MOST_SIZE).cloned().collect();
                    self.game = Some(Arc::new(game));
                }
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            Err(TryRecvError::Disconnected) => self.reading = None,
        }
    }

    /// the next time it's opened it reads the save again
    pub fn closed(&mut self) {
        (self.asked, self.base, self.draft, self.problem, self.notice, self.inspected) = (false, None, None, None, None, None);
        (self.picking, self.picked) = (None, None);
    }

    /// what came out of a file window, sent on once the scripts have time
    fn take_picked(&mut self, ctx: &egui::Context, busy: bool, asked: &mut Vec<EditorRequest>) {
        if let Some(receiver) = &self.picking {
            match receiver.try_recv() {
                Ok(answer) => {
                    self.picking = None;
                    match answer {
                        Ok(picked) => self.picked = picked,
                        Err(problem) => self.problem = Some(problem),
                    }
                }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
                Err(TryRecvError::Disconnected) => self.picking = None,
            }
        }
        if busy || self.base.is_none() {
            return;
        }
        match self.picked.take() {
            Some(Picked::Put(record, text)) => {
                let mut edits = self.changes();
                text_edit(&mut edits, "avatar.record", record, &text);
                asked.push(EditorRequest::Apply(edits));
            }
            Some(Picked::Saved(path)) => self.notice = Some(format!("Saved {}", path.display())),
            None => {}
        }
    }

    fn changes(&self) -> Vec<Edit> {
        match (&self.base, &self.draft) {
            (Some(base), Some(draft)) => changes(base, draft),
            _ => Vec::new(),
        }
    }

    /// the whole window; rom: the game, to read the names of things from. Returns the requests for the scripts
    pub fn show(&mut self, ui: &mut Ui, scripts: &Scripts, rom: &Path) -> Vec<EditorRequest> {
        let mut asked = Vec::new();
        self.take_answer(scripts);
        self.read_game_soon(rom);
        self.take_game(ui.ctx());
        let busy = scripts.editor_busy();
        self.take_picked(ui.ctx(), busy, &mut asked);
        if self.base.is_none() && !busy && !self.asked {
            self.asked = true;
            asked.push(EditorRequest::Snapshot);
        }
        egui::Panel::top("tabs").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Hero, "My Character");
                ui.selectable_value(&mut self.tab, Tab::Characters, "Characters");
                ui.selectable_value(&mut self.tab, Tab::Fusion, "Free Fusion");
                ui.selectable_value(&mut self.tab, Tab::Teams, "Teams");
                ui.selectable_value(&mut self.tab, Tab::Energies, "Energy and Dragon Balls");
            });
            ui.add_space(4.0);
        });
        egui::Panel::bottom("buttons").show(ui, |ui| {
            ui.add_space(4.0);
            if let Some(problem) = &self.problem {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
            if let Some(notice) = &self.notice {
                ui.label(notice);
            }
            self.buttons(ui, busy, &mut asked);
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().show(ui, |ui| self.page(ui, busy));
        if let (Some(id), Some(draft)) = (self.inspected, &self.draft) {
            if !inspector_window(ui.ctx(), id, draft, self.game.as_deref(), &self.names) {
                self.inspected = None;
            }
        }
        asked
    }

    /// the chosen tab
    fn page(&mut self, ui: &mut Ui, busy: bool) {
        if self.draft.is_none() {
            let text = if busy { "Reading the save, it has to be loaded in the game…" } else { "The save hasn't been read." };
            ui.label(RichText::new(text).weak());
        }
        let game = self.game.clone();
        let mut file = None;
        if let (Some(draft), Some(base)) = (&mut self.draft, &self.base) {
            let lists = Lists { game: game.as_deref(), builds: &self.builds, parts: &self.part_choices, names: &self.names, people: &self.people };
            if self.tab == Tab::Characters {
                let search = Search { filter: &mut self.filter, by: &mut self.find_by, show_bosses: &mut self.show_bosses };
                return characters_tab(ui, draft, base, &lists, search, &mut self.inspected, &mut self.columns);
            }
            egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| match self.tab {
                Tab::Hero => file = hero_tab(ui, draft, base, &lists, &mut self.hero_page),
                Tab::Fusion => file = fusion_tab(ui, draft, base, &lists, &mut self.fusion_page),
                Tab::Teams => teams_tab(ui, draft, &self.names),
                Tab::Energies => energies_tab(ui, draft),
                Tab::Characters => {}
            });
        }
        if let Some(what) = file.filter(|_| self.picking.is_none()) {
            (self.problem, self.notice) = (None, None);
            let (sender, receiver) = channel();
            std::thread::spawn(move || drop(sender.send(pick(what))));
            self.picking = Some(receiver);
        }
    }

    fn buttons(&mut self, ui: &mut Ui, busy: bool, asked: &mut Vec<EditorRequest>) {
        let edits = self.changes();
        ui.horizontal(|ui| {
            let apply = ui.add_enabled(!busy && !edits.is_empty(), egui::Button::new(format!("Apply ({})", edits.len())));
            if apply.on_hover_text("Write the changes into the game's save in memory.").clicked() {
                asked.push(EditorRequest::Apply(edits.clone()));
            }
            if ui.add_enabled(!busy, egui::Button::new("Refresh")).on_hover_text("Read the save again, the changes not applied are dropped.").clicked() {
                asked.push(EditorRequest::Snapshot);
            }
            let known = self.draft.is_some();
            let all = |field: &str| {
                let mut all = edits.clone();
                all.push(Edit { field: field.into(), index: 0, slot: 0, value: EditValue::Number(1) });
                EditorRequest::Apply(all)
            };
            if ui.add_enabled(!busy && known, egui::Button::new("Recruit All")).clicked() {
                asked.push(all("all.recruit"));
            }
            if ui.add_enabled(!busy && known, egui::Button::new("All Lv.100")).on_hover_text("Every recruited character to level 100.").clicked() {
                asked.push(all("all.level100"));
            }
        });
        if busy {
            ui.label(RichText::new("Working…").weak().small());
        }
        ui.label(RichText::new("The changes are in the game's memory. Save in the game to keep them.").weak().small());
    }
}

/// what the tabs choose from
struct Lists<'a> {
    /// none until the game's files are read
    game: Option<&'a GameData>,
    builds: &'a [Named],
    parts: &'a [Vec<Named>; 6],
    names: &'a HashMap<u32, (Option<u16>, String)>,
    people: &'a [Named],
}

/// the level of an experience as a number box; true when it was changed
fn level_box(ui: &mut Ui, experience: &mut u32) -> bool {
    let mut level = level_of(*experience);
    let changed = ui.add(DragValue::new(&mut level).range(1..=HIGHEST_LEVEL).prefix("Lv. ")).changed();
    if changed {
        *experience = experience_of(level);
    }
    changed
}

/// a name's text box that keeps to the most characters the save has room for
fn name_box(ui: &mut Ui, name: &mut String, most: usize) {
    if ui.add(egui::TextEdit::singleline(name).desired_width(COMBO_WIDTH)).changed() {
        *name = name.chars().take(most).collect();
    }
}

/// the three moves of a created character, by the names of a save's moves
fn move_rows(ui: &mut Ui, id: &str, moves: &mut [u32; 3], game: Option<&GameData>) {
    for slot in 0..3 {
        ui.label(format!("Move {}", slot + 1));
        named_combo(ui, (id, slot), &mut moves[slot], game.map(|game| game.save_moves.as_slice()), Some((NO_MOVE, "(none)")));
        ui.end_row();
    }
}

/// the look a created character has on: 5 parts, the EX bracelet and the tail as toggles, and the 14 colours
fn appearance(ui: &mut Ui, id: &str, who: &mut HeroView, lists: &Lists) {
    let (gender, look) = (who.gender, &mut who.look);
    egui::Grid::new((id, "parts")).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        for (slot, label) in LOOK_PARTS.iter().enumerate() {
            ui.label(*label);
            if slot == EX_BRACELET {
                let has_part = look.parts[slot] != NOBODY;
                let toggle = ui.add_enabled(has_part || lists.game.is_some(), egui::Checkbox::without_text(&mut look.bracelet));
                if let (true, true, false, Some(game)) = (toggle.changed(), look.bracelet, has_part, lists.game) {
                    look.parts[slot] = game.bracelet_for(look.parts[TOP], gender);
                }
            } else if lists.parts[slot].is_empty() {
                ui.add(DragValue::new(&mut look.parts[slot]).range(0..=u32::MAX).hexadecimal(1, false, true));
            } else {
                named_combo(ui, (id, "part", slot), &mut look.parts[slot], Some(&lists.parts[slot]), Some((NOBODY, "(none)")));
            }
            ui.end_row();
        }
        ui.label("Saiyan tail");
        ui.checkbox(&mut look.tail, "");
        ui.end_row();
    });
    ui.add_space(6.0);
    ui.label(RichText::new("Colours").strong());
    egui::Grid::new((id, "colours")).num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
        for (slot, name) in COLOURS.iter().enumerate() {
            ui.label(*name);
            ui.color_edit_button_srgb(&mut look.colours[slot]);
            if slot % 2 == 1 {
                ui.end_row();
            }
        }
    });
    ui.label(RichText::new(CLOTHES_NOTE).weak().small());
}

/// the main character's id of information()
const HERO: &str = "hero";
/// base_param +0xB, motion 0x27
const SECOND_POSE: &str = "Second pose";
const FUSED_NOTE: &str = "Everyone your character has an EX fusion with. Applying a change fuses as the game does, without using energy: the values, look and moves \
    become that fusion's, and the partner leaves your teams. The rank, type and moves below are the fused character's. The ones from before the fusion stay in the save as they are.";

/// the first choices of a victory pose, the others are the poses 1-48 (VICTORY_* of mods/pose_options)
const VICTORY_NAMES: [&str; 3] = ["Default", "Victory (male)", "Victory (female)"];

fn victory_poses() -> Vec<Named> {
    let names = VICTORY_NAMES.iter().chain(&POSE_NAMES[1..]);
    names.enumerate().map(|(value, name)| Named { value: value as u32, name: name.to_string() }).collect()
}

/// the rows of a created character's values in a grid of two columns
fn information(ui: &mut Ui, id: &str, who: &mut HeroView, lists: &Lists) {
    let game = lists.game;
    ui.label("Name");
    name_box(ui, &mut who.name, NAME_LENGTH);
    ui.end_row();
    ui.label("Level");
    level_box(ui, &mut who.experience);
    ui.end_row();
    for (label, value, words) in [
        ("Race", &mut who.race, &RACES[..]),
        ("Gender", &mut who.gender, &GENDERS[..]),
        ("Rank", &mut who.rank, &RANKS[..]),
        ("Type", &mut who.type_, &TYPES[..]),
    ] {
        ui.label(label);
        word_combo(ui, &format!("{id} {label}"), value, words);
        ui.end_row();
    }
    move_rows(ui, id, &mut who.moves, game);
    for (label, value) in [("Standing pose", &mut who.pose), (SECOND_POSE, &mut who.second_pose)] {
        ui.label(label);
        named_combo(ui, (id, label), value, game.map(|game| game.poses.as_slice()), None);
        ui.end_row();
    }
    // only the main character does one, the rest of the team stands in their second pose
    if id == HERO {
        ui.label("Victory pose").on_hover_text("What your character does after a won battle");
        named_combo(ui, (id, "victory"), &mut who.victory_pose, Some(&victory_poses()), None);
        ui.end_row();
    }
    // a body type is a class and a size together
    ui.label("Body type");
    let mut build = who.body_class | who.size << SIZE_SHIFT;
    let before = build;
    if lists.builds.is_empty() {
        ui.label(RichText::new("(the game's files are being read)").weak());
    } else {
        let known = lists.builds.iter().any(|one| one.value == build);
        named_combo(ui, (id, "body"), &mut build, Some(lists.builds), (!known).then_some((before, "Its own")));
    }
    if build != before {
        (who.body_class, who.size) = (build & CLASS_MASK, build >> SIZE_SHIFT);
    }
    ui.end_row();
    ui.label("Body class");
    ui.horizontal(|ui| {
        word_combo(ui, &format!("{id} class"), &mut who.body_class, &BODY_CLASSES);
        ui.label("Body size");
        ui.add(DragValue::new(&mut who.size).range(0..=MOST_SIZE)).on_hover_text(format!("0 to {MOST_SIZE}"));
    });
    ui.end_row();
}

/// Import and Export of a created character
fn avatar_buttons(ui: &mut Ui, record: usize, saved: &HeroView) -> Option<AvatarFile> {
    let mut file = None;
    let import = ui.button("Import .avt…").on_hover_text("Replaces all of this character with an avatar file's, together with the changes not applied yet.");
    if import.clicked() {
        file = Some(AvatarFile::Import(record));
    }
    let export = ui.add_enabled(!saved.record.is_empty(), egui::Button::new("Export .avt…"));
    if export.on_hover_text("Writes it as it is in the save, without the changes not applied yet.").clicked() {
        file = Some(AvatarFile::Export(saved.name.clone(), saved.record.clone()));
    }
    file
}

/// the line at the top of a created character: its pages, then the .avt buttons; more: what else goes beside them
fn created_header(
    ui: &mut Ui,
    page: &mut CreatedPage,
    record: usize,
    saved: &HeroView,
    more: impl FnOnce(&mut Ui) -> Option<AvatarFile>,
) -> Option<AvatarFile> {
    let file = ui.horizontal(|ui| {
        ui.selectable_value(page, CreatedPage::Information, "Information");
        ui.selectable_value(page, CreatedPage::Appearance, "Appearance");
        ui.separator();
        let file = avatar_buttons(ui, record, saved);
        more(ui).or(file)
    });
    ui.separator();
    file.inner
}

fn hero_tab(ui: &mut Ui, draft: &mut Snapshot, base: &Snapshot, lists: &Lists, page: &mut CreatedPage) -> Option<AvatarFile> {
    let file = created_header(ui, page, HERO_ID as usize, &base.hero, |_| None);
    let mut partners: Vec<_> = base.hero_partners.iter().map(|&id| (character_text(lists.names, id), id)).collect();
    partners.sort_by_key(|((number, _), id)| (number.is_none(), *number, *id));
    let partners: Vec<_> = partners.into_iter().map(|((_, name), value)| Named { value, name }).collect();
    let hero = &mut draft.hero;
    match page {
        CreatedPage::Information => {
            egui::Grid::new("hero grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Fused with");
                let mut partner = hero.fused_with.unwrap_or(NOBODY);
                ui.scope(|ui| named_combo(ui, "hero fused with", &mut partner, Some(&partners), Some((NOBODY, "(not fused)")))).response.on_hover_text(FUSED_NOTE);
                hero.fused_with = Some(partner).filter(|id| *id != NOBODY);
                ui.end_row();
                information(ui, HERO, hero, lists);
            });
        }
        CreatedPage::Appearance => appearance(ui, "hero look", hero, lists),
    }
    file
}

/// a fixed-width, left-aligned cell of the Characters table
fn cell<R>(ui: &mut Ui, width: f32, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_width(width);
        add_contents(ui)
    })
    .inner
}

/// a character's text in the table and the search: "No. 12  Goku", a boss, or the id when the game's files aren't read yet
fn character_text(names: &HashMap<u32, (Option<u16>, String)>, id: u32) -> (Option<u16>, String) {
    match names.get(&id) {
        Some((Some(number), name)) => (Some(*number), format!("No. {number}  {name}")),
        Some((None, name)) => (None, format!("{name}  (boss)")),
        None => (None, format!("Character {id:X}")),
    }
}

/// the name of a move of a save, or its number
fn save_move_name(game: Option<&GameData>, value: u32) -> String {
    if value == NO_MOVE {
        return "(none)".into();
    }
    let found = game.and_then(|game| game.save_moves.iter().find(|one| one.value == value));
    found.map_or_else(|| format!("0x{value:X}"), |one| one.name.clone())
}

/// the search box of the Characters tab
struct Search<'a> {
    filter: &'a mut String,
    by: &'a mut FindBy,
    show_bosses: &'a mut bool,
}

/// does a character match the typed word? (word is in lower case and not empty)
fn matches_search(by: FindBy, word: &str, text: &str, one: &zakuro_core::cheats::scripts::CharacterView, game: Option<&GameData>) -> bool {
    let has = |text: &str| text.to_lowercase().contains(word);
    let Some(game) = game else { return by == FindBy::Name && has(text) };
    match by {
        FindBy::Name => has(text),
        FindBy::PassiveSkill => game.character_skills(one.id).iter().any(|skill| has(skill)),
        FindBy::Move => {
            one.moves.iter().any(|value| has(&save_move_name(Some(game), *value))) || game.learn_list(one.id).iter().any(|(_, name)| has(name))
        }
    }
}

fn characters_tab(
    ui: &mut Ui,
    draft: &mut Snapshot,
    base: &Snapshot,
    lists: &Lists,
    search: Search,
    inspected: &mut Option<u32>,
    columns: &mut Option<[f32; 6]>,
) {
    let (game, names) = (lists.game, lists.names);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(search.filter).id(egui::Id::new("save editor character search")).hint_text("Look for a word or number").desired_width(220.0));
        ComboBox::from_id_salt("find by").width(130.0).selected_text(match *search.by {
            FindBy::Name => "Find by: Name",
            FindBy::PassiveSkill => "Find by: Passive skill",
            FindBy::Move => "Find by: Move",
        }).show_ui(ui, |ui| {
            ui.selectable_value(search.by, FindBy::Name, "Name");
            ui.selectable_value(search.by, FindBy::PassiveSkill, "Passive skill");
            ui.selectable_value(search.by, FindBy::Move, "Move");
        });
        ui.checkbox(search.show_bosses, "Show boss characters").on_hover_text("The characters that aren't in the game's Character List.");
    });
    // (place in the draft, list number or none, text), the Character List's order first
    let word = search.filter.to_lowercase();
    let mut shown: Vec<(usize, Option<u16>, String)> = draft
        .characters
        .iter()
        .enumerate()
        .filter_map(|(place, one)| {
            let (number, text) = character_text(names, one.id);
            let hidden_boss = !names.is_empty() && number.is_none() && !*search.show_bosses;
            (!hidden_boss && (word.is_empty() || matches_search(*search.by, &word, &text, one, game))).then_some((place, number, text))
        })
        .collect();
    shown.sort_by_key(|(place, number, _)| (number.is_none(), *number, *place));
    ui.label(RichText::new(format!("{} of {} characters", shown.len(), draft.characters.len())).weak().small());

    // the table: the header and the rows share the widths, which are changed by dragging the line right of a title
    let starting = starting_columns(ui, names);
    let mut widths = columns.unwrap_or(starting);
    egui::ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
        egui::Frame::NONE.inner_margin(TABLE_MARGIN).show(ui, |ui| {
            ui.spacing_mut().item_spacing = CELL_SPACING.into();
            if table_header(ui, &mut widths, &starting) {
                *columns = Some(widths);
            }
            let row_height = ui.spacing().interact_size.y;
            let table_width = widths.iter().sum::<f32>() + CELL_SPACING[0] * widths.len() as f32;
            ui.set_min_width(table_width);
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_height, shown.len(), |ui, range| {
                for at in range {
                    let (place, _, text) = &shown[at];
                    let one = &mut draft.characters[*place];
                    let was_recruited = base.characters.get(*place).is_some_and(|old| old.recruited);
                    if at % 2 == 1 {
                        let stripe = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(table_width, row_height));
                        ui.painter().rect_filled(stripe, 0.0, ui.visuals().faint_bg_color);
                    }
                    ui.horizontal(|ui| {
                        cell(ui, widths[0], |ui| {
                            let chosen = *inspected == Some(one.id);
                            if ui.add(egui::Button::selectable(chosen, text.as_str()).truncate()).on_hover_text(format!("{text}\nOpen the inspector")).clicked() {
                                *inspected = Some(one.id);
                            }
                        });
                        cell(ui, widths[1], |ui| level_box(ui, &mut one.experience));
                        for slot in 0..3 {
                            let width = widths[2 + slot];
                            cell(ui, width, |ui| {
                                let moves = game.map(|game| game.save_moves.as_slice());
                                wide_combo(ui, ("move", one.index, slot), width, &mut one.moves[slot], moves, Some((NO_MOVE, "(none)")));
                            });
                        }
                        cell(ui, widths[5], |ui| ui.add_enabled(!was_recruited, egui::Checkbox::without_text(&mut one.recruited)));
                    });
                }
            });
        });
    });
}

/// the titles of the Characters table with a line to drag right of each; true when a width changed
fn table_header(ui: &mut Ui, widths: &mut [f32; 6], starting: &[f32; 6]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        for (column, title) in COLUMNS.iter().enumerate() {
            cell(ui, widths[column], |ui| ui.add(egui::Label::new(RichText::new(*title).strong()).truncate()));
            let edge = ui.min_rect().right();
            let line = egui::Rect::from_x_y_ranges(edge..=edge + CELL_SPACING[0], ui.min_rect().y_range());
            let handle = ui.interact(line, ui.id().with(("column", column)), egui::Sense::click_and_drag());
            let handle = handle.on_hover_cursor(egui::CursorIcon::ResizeHorizontal).on_hover_text("Drag for another width, double-click for the first one");
            ui.painter().vline(line.center().x, line.y_range(), ui.style().interact(&handle).bg_stroke);
            if handle.dragged() {
                widths[column] = (widths[column] + handle.drag_delta().x).max(LEAST_COLUMN);
                changed = true;
            }
            if handle.double_clicked() {
                widths[column] = starting[column];
                changed = true;
            }
        }
    });
    changed
}

/// the widths of the Characters table to begin with: the names' is what the longest name of the Character List needs
fn starting_columns(ui: &Ui, names: &HashMap<u32, (Option<u16>, String)>) -> [f32; 6] {
    let font = egui::TextStyle::Button.resolve(ui.style());
    // laying out some hundred short texts is cheap, egui keeps them from frame to frame
    let listed = names.iter().filter(|(_, (number, _))| number.is_some());
    let widest = listed
        .map(|(id, _)| ui.painter().layout_no_wrap(character_text(names, *id).1, font.clone(), Color32::WHITE).size().x)
        .fold(0.0, f32::max);
    let name = if widest > 0.0 { (widest + ui.spacing().button_padding.x * 2.0).ceil() + 2.0 } else { NAME_COLUMN };
    [name, LEVEL_COLUMN, COMBO_WIDTH, COMBO_WIDTH, COMBO_WIDTH, RECRUITED_COLUMN]
}

/// the inspector of a character, as its own small window; true while it stays open
fn inspector_window(ctx: &egui::Context, id: u32, draft: &Snapshot, game: Option<&GameData>, names: &HashMap<u32, (Option<u16>, String)>) -> bool {
    let mut open = true;
    let (_, title) = character_text(names, id);
    egui::Window::new(format!("Character: {title}")).id(egui::Id::new("save editor inspector")).open(&mut open).default_width(380.0).show(ctx, |ui| {
        let Some(game) = game else {
            ui.label(RichText::new("The game's files are being read…").weak());
            return;
        };
        if let Some(description) = game.description(id) {
            ui.label(description);
            ui.separator();
        }
        let section = |ui: &mut Ui, title: &str, lines: Vec<String>| {
            ui.label(RichText::new(title).strong());
            if lines.is_empty() {
                ui.label(RichText::new("none").weak());
            }
            for line in lines {
                ui.label(line);
            }
        };
        section(ui, "Passive skills", game.character_skills(id));
        ui.add_space(4.0);
        ui.label(RichText::new("Learns").strong());
        egui::ScrollArea::vertical().id_salt("inspector learns").max_height(160.0).show(ui, |ui| {
            for (level, name) in game.learn_list(id) {
                ui.label(format!("Lv. {level}: {name}"));
            }
        });
        ui.add_space(4.0);
        section(ui, "EX fusions that make it", game.fusions_of(id));
        ui.add_space(4.0);
        let moves = draft.characters.iter().find(|one| one.id == id).map(|one| one.moves.map(|value| save_move_name(Some(game), value)));
        section(ui, "Moves in the save", moves.map(|moves| moves.to_vec()).unwrap_or_default());
    });
    open
}

/// a name for a character id of the save: the list's name, or the hero or the free fusion
fn member_name(names: &HashMap<u32, (Option<u16>, String)>, id: u32) -> String {
    match id {
        NOBODY => "(none)".into(),
        HERO_ID => "My Character".into(),
        FREE_FUSION_ID => "Free Fusion".into(),
        _ => character_text(names, id).1,
    }
}

/// one free fusion; record: its created-character record, which every id and edit of the page is made from, so that a
/// second fusion only needs a record of its own and a way to choose it in fusion_tab
fn fusion_page(ui: &mut Ui, record: usize, fusion: &mut FusionView, saved: &FusionView, lists: &Lists, page: &mut CreatedPage) -> Option<AvatarFile> {
    let id = format!("fusion {record}");
    let file = created_header(ui, page, record, &saved.who, |ui| {
        let fuse = ui.button("Fuse two .avt…").on_hover_text("Makes the free fusion from two avatar files: the first one's body with the second one's hair, bottom and colours.");
        fuse.clicked().then_some(AvatarFile::Fuse(record))
    });
    if *page == CreatedPage::Appearance {
        appearance(ui, &id, &mut fusion.who, lists);
        return file;
    }
    egui::Grid::new((&id, "grid")).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Active");
        ui.checkbox(&mut fusion.active, "").on_hover_text("Off releases the fusion: its place in the teams goes to the first character.");
        ui.end_row();
        for (label, value) in [("First character", &mut fusion.first), ("Second character", &mut fusion.second)] {
            ui.label(label);
            named_combo(ui, (&id, label), value, Some(lists.people), Some((NOBODY, "(none)")));
            ui.end_row();
        }
        information(ui, &id, &mut fusion.who, lists);
    });
    ui.label(RichText::new("Other characters above don't change the fusion's name, values and look by themselves, those are yours to set.").weak().small());
    file
}

/// the game has one free fusion. For more: a list in the Snapshot, and the choice of one above fusion_page
fn fusion_tab(ui: &mut Ui, draft: &mut Snapshot, base: &Snapshot, lists: &Lists, page: &mut CreatedPage) -> Option<AvatarFile> {
    let file = fusion_page(ui, FREE_FUSION_ID as usize, &mut draft.fusion, &base.fusion, lists, page);
    if *page == CreatedPage::Information {
        ex_fusions_done(ui, draft, lists.names);
    }
    file
}

/// the EX fusions of the save, which belong to no free fusion
fn ex_fusions_done(ui: &mut Ui, draft: &Snapshot, names: &HashMap<u32, (Option<u16>, String)>) {
    ui.separator();
    ui.label(RichText::new("EX fusions done").strong());
    let done: Vec<String> = draft.characters.iter().filter(|one| one.ex_done).map(|one| character_text(names, one.id).1).collect();
    if done.is_empty() {
        ui.label(RichText::new("none").weak());
    }
    for text in done {
        ui.label(text);
    }
}

fn teams_tab(ui: &mut Ui, draft: &mut Snapshot, names: &HashMap<u32, (Option<u16>, String)>) {
    // who can be on a team: the recruited ones (by list number), the hero and the free fusion
    let mut recruited: Vec<(Option<u16>, Named)> = draft
        .characters
        .iter()
        .filter(|one| one.recruited)
        .map(|one| {
            let (number, text) = character_text(names, one.id);
            (number, Named { value: one.id, name: text })
        })
        .collect();
    recruited.sort_by_key(|(number, named)| (number.is_none(), *number, named.value));
    let mut choices = vec![
        Named { value: HERO_ID, name: member_name(names, HERO_ID) },
        Named { value: FREE_FUSION_ID, name: member_name(names, FREE_FUSION_ID) },
    ];
    choices.extend(recruited.into_iter().map(|(_, named)| named));
    egui::Grid::new("teams grid").spacing([8.0, 6.0]).show(ui, |ui| {
        for (number, team) in draft.teams.iter_mut().enumerate() {
            name_box(ui, &mut team.name, TEAM_NAME_LENGTH);
            for slot in 0..team.members.len() {
                named_combo(ui, ("team", number, slot), &mut team.members[slot], Some(&choices), Some((NOBODY, "(empty)")));
            }
            ui.end_row();
        }
    });
}

fn energies_tab(ui: &mut Ui, draft: &mut Snapshot) {
    egui::Grid::new("energy grid").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("");
        ui.label(RichText::new("Amount").strong());
        ui.label(RichText::new("Most").strong());
        ui.end_row();
        for (number, (amount, most)) in draft.energies.iter_mut().enumerate() {
            ui.label(format!("Energy {}", number + 1));
            ui.add(DragValue::new(amount).range(0..=u32::MAX));
            ui.add(DragValue::new(most).range(0..=u32::MAX));
            ui.end_row();
        }
    });
    ui.separator();
    ui.label(RichText::new("Dragon Balls found").strong());
    ui.horizontal(|ui| {
        for (number, found) in draft.dragon_balls.iter_mut().enumerate() {
            ui.checkbox(found, format!("{}", number + 1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_core::cheats::scripts::CharacterView;

    fn of(edits: &[Edit]) -> Vec<(&str, u32, u32)> {
        edits.iter().map(|edit| (edit.field.as_str(), edit.index, edit.slot)).collect()
    }

    #[test]
    fn a_new_fusion_is_active_before_its_values_change() {
        let base = Snapshot::default();
        assert!(changes(&base, &base).is_empty());
        let mut draft = base.clone();
        (draft.fusion.first, draft.fusion.second, draft.fusion.active) = (0x3830, 0x3740, true);
        (draft.fusion.who.rank, draft.fusion.who.size, draft.hero.size) = (4, 3, 2);
        draft.hero.fused_with = Some(0x2170);
        draft.fusion.who.name = "Gogito".into();
        draft.fusion.who.look.bracelet = true;
        let edits = changes(&base, &draft);
        let expected = [
            ("avatar.name", 1, 0),
            ("hero.fused_with", 0, 0),
            ("hero.size", 0, 0),
            ("fusion.first", 1, 0),
            ("fusion.second", 1, 0),
            ("fusion.active", 1, 0),
            ("fusion.rank", 1, 0),
            ("fusion.size", 1, 0),
            ("avatar.bracelet", 1, 0),
        ];
        assert_eq!(of(&edits), expected);
    }

    /// the texts that the Free Fusion tab draws on a page
    fn fusion_texts(mut page: CreatedPage) -> Vec<String> {
        fn collect(shape: &egui::Shape, texts: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|one| collect(one, texts)),
                _ => {}
            }
        }
        let context = egui::Context::default();
        let (base, names, parts) = (Snapshot::default(), HashMap::new(), Default::default());
        let lists = Lists { game: None, builds: &[], parts: &parts, names: &names, people: &[] };
        let mut draft = base.clone();
        let mut texts = Vec::new();
        // a grid is laid out in its first frame and drawn in the second
        for _ in 0..2 {
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1080.0, 1500.0)));
            let mut output = context.run_ui(egui::RawInput { screen_rect, ..Default::default() }, |context| {
                egui::CentralPanel::default().show(context, |ui| drop(fusion_tab(ui, &mut draft, &base, &lists, &mut page)));
            });
            output.textures_delta.clear(); // nothing draws it, and egui's debug build insists
            texts.clear();
            output.shapes.iter().for_each(|one| collect(&one.shape, &mut texts));
        }
        assert!(changes(&base, &draft).is_empty(), "drawing the page changed the save");
        texts
    }

    #[test]
    fn the_free_fusion_has_the_pages_of_my_character() {
        let has = |texts: &[String], text: &str| texts.iter().any(|one| one == text);
        let (information, look) = (fusion_texts(CreatedPage::Information), fusion_texts(CreatedPage::Appearance));
        for header in ["Information", "Appearance", "Import .avt…", "Fuse two .avt…"] {
            assert!(has(&information, header) && has(&look, header), "{header}");
        }
        for (text, on_information) in [("First character", true), ("Level", true), ("EX fusions done", true), ("Saiyan tail", false), ("Colours", false)] {
            assert_eq!((has(&information, text), has(&look, text)), (on_information, !on_information), "{text}");
        }
    }

    #[test]
    fn a_column_is_dragged_and_put_back() {
        let context = egui::Context::default();
        let (base, names, parts) = (Snapshot::default(), HashMap::new(), Default::default());
        let lists = Lists { game: None, builds: &[], parts: &parts, names: &names, people: &[] };
        let (mut draft, mut columns, mut time) = (base.clone(), None, 0.0);
        // one frame of the whole tab with these events; gives the widths and the mouse pointer's shape
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.05;
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1080.0, 760.0)));
            let mut output = context.run_ui(egui::RawInput { screen_rect, events, time: Some(time), ..Default::default() }, |context| {
                egui::CentralPanel::default().show(context, |ui| {
                    let (mut filter, mut by, mut show_bosses) = (String::new(), FindBy::Name, false);
                    let search = Search { filter: &mut filter, by: &mut by, show_bosses: &mut show_bosses };
                    characters_tab(ui, &mut draft, &base, &lists, search, &mut None, &mut columns);
                });
            });
            output.textures_delta.clear(); // nothing draws it, and egui's debug build insists
            (columns, output.platform_output.cursor_icon)
        };
        let moved = |pos| vec![egui::Event::PointerMoved(pos)];
        let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        // look for the line right of the names: the pointer changes there
        frame(vec![]);
        let line = (0..100).map(|step| egui::pos2(8.0 + TABLE_MARGIN as f32 + NAME_COLUMN + CELL_SPACING[0] / 2.0, step as f32 * 2.0));
        let line = line.into_iter().find(|pos| { frame(moved(*pos)); frame(moved(*pos)).1 == egui::CursorIcon::ResizeHorizontal });
        let line = line.expect("no line to drag");
        frame(vec![press(line, true)]);
        for step in 1..=10 {
            frame(moved(line + egui::vec2(step as f32 * 10.0, 0.0)));
        }
        let end = line + egui::vec2(100.0, 0.0);
        let widths = frame(vec![press(end, false)]).0.expect("nothing was dragged");
        assert!((widths[0] - NAME_COLUMN - 100.0).abs() < 1.0, "{widths:?}");
        assert_eq!(widths[1..], [LEVEL_COLUMN, COMBO_WIDTH, COMBO_WIDTH, COMBO_WIDTH, RECRUITED_COLUMN]);
        time_passes(&mut frame, end);
        for pressed in [true, false, true, false] {
            frame(vec![press(end, pressed)]);
        }
        assert_eq!(frame(vec![]).0.unwrap()[0], NAME_COLUMN);
    }

    /// long enough without a press that the next one doesn't count as the second of a double-click
    fn time_passes<T>(frame: &mut impl FnMut(Vec<egui::Event>) -> T, pointer: egui::Pos2) {
        for _ in 0..20 {
            frame(vec![egui::Event::PointerMoved(pointer)]);
        }
    }

    /// the Characters tab with enough characters to scroll, drawn a frame at a time
    struct DrawnTab {
        context: egui::Context,
        draft: Snapshot,
        base: Snapshot,
        names: HashMap<u32, (Option<u16>, String)>,
        game: GameData,
        filter: String,
        time: f64,
    }

    impl DrawnTab {
        fn new() -> DrawnTab {
            let mut base = Snapshot::default();
            base.characters = (0..300).map(|index| CharacterView { index, id: 0x100 + index, ..Default::default() }).collect();
            let names = (0..300).map(|index| (0x100 + index, (Some(index as u16), format!("Fighter{index}")))).collect();
            let save_moves = (0..50).map(|value| Named { value, name: format!("Beam{value}") }).collect();
            let mut game = GameData::default(); // not all of its fields are public
            game.save_moves = save_moves;
            DrawnTab { context: egui::Context::default(), draft: base.clone(), base, names, game, filter: String::new(), time: 0.0 }
        }

        /// draws a frame with these events; gives the texts on it with their places
        fn frame(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
            fn collect(shape: &egui::Shape, texts: &mut Vec<(String, egui::Pos2)>) {
                match shape {
                    egui::Shape::Text(text) => texts.push((text.galley.text().to_owned(), text.visual_bounding_rect().center())),
                    egui::Shape::Vec(shapes) => shapes.iter().for_each(|one| collect(one, texts)),
                    _ => {}
                }
            }
            self.time += 0.05;
            let parts = Default::default();
            let lists = Lists { game: Some(&self.game), builds: &[], parts: &parts, names: &self.names, people: &[] };
            let (draft, base, filter) = (&mut self.draft, &self.base, &mut self.filter);
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1080.0, 760.0)));
            let input = egui::RawInput { screen_rect, events, time: Some(self.time), ..Default::default() };
            let mut output = self.context.run_ui(input, |context| {
                egui::CentralPanel::default().show(context, |ui| {
                    let search = Search { filter: &mut *filter, by: &mut FindBy::Name, show_bosses: &mut false };
                    characters_tab(ui, draft, base, &lists, search, &mut None, &mut None);
                });
            });
            output.textures_delta.clear(); // nothing draws it, and egui's debug build insists
            let mut texts = Vec::new();
            output.shapes.iter().for_each(|one| collect(&one.shape, &mut texts));
            texts
        }

        /// clicks the nth of these texts, and gives what is shown a little later
        fn click(&mut self, text: &str, nth: usize) -> Vec<(String, egui::Pos2)> {
            let pos = self.frame(vec![]).iter().filter(|(one, _)| one == text).nth(nth).unwrap_or_else(|| panic!("no {text} to click")).1;
            for pressed in [None, Some(true), Some(false), None, None] {
                let modifiers = Default::default();
                let button = pressed.map(|pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers });
                self.frame(vec![button.unwrap_or(egui::Event::PointerMoved(pos))]);
            }
            time_passes(&mut |events| self.frame(events), pos);
            self.frame(vec![])
        }

        fn type_slowly(&mut self, word: &str) {
            for letter in word.chars() {
                self.frame(vec![egui::Event::Text(letter.into())]);
                self.frame(vec![]);
                self.frame(vec![]);
            }
        }
    }

    fn shows(texts: &[(String, egui::Pos2)], text: &str) -> bool {
        texts.iter().any(|(one, _)| one == text)
    }

    #[test]
    fn the_search_keeps_the_keyboard_while_the_list_changes() {
        let mut tab = DrawnTab::new();
        tab.click("Look for a word or number", 0);
        tab.type_slowly("fighter29");
        assert_eq!(tab.filter, "fighter29");
        tab.type_slowly("nobody");
        assert_eq!(tab.filter, "fighter29nobody");
    }

    #[test]
    fn a_list_stays_open_while_a_word_is_typed_in_it() {
        const HINT: &str = "Type to look for it";
        let mut tab = DrawnTab::new();
        // the third character's third move
        assert!(shows(&tab.click("Beam0", 8), HINT), "the list didn't open");
        assert!(shows(&tab.click(HINT, 0), HINT), "a click in the search box closed the list");
        tab.type_slowly("beam42");
        let shown = tab.frame(vec![]);
        assert!(shows(&shown, "Beam42") && !shows(&shown, "Beam41"), "the list isn't narrowed down");
        assert!(!shows(&tab.click("Beam42", 0), "beam42"), "a choice left the list open");
        assert_eq!(tab.draft.characters[2].moves, [0, 0, 42]);
        assert!(shows(&tab.click("Beam0", 0), HINT), "the word of the last time is still there");
        assert!(!shows(&tab.click("Recruited", 0), HINT), "a click beside the list left it open");
    }

    #[test]
    fn two_avatars_make_a_fusion() {
        let (mut one, mut other) = (vec![1; AVATAR_SIZE], vec![2; AVATAR_SIZE]);
        one[4..8].copy_from_slice(&0x3830u32.to_le_bytes());
        other[4..8].copy_from_slice(&0x3740u32.to_le_bytes());
        let fused = fuse(&one, &other);
        assert_eq!((fused.len(), &fused[4..8], &fused[8..12]), (AVATAR_SIZE, &one[4..8], &other[4..8]));
        assert_eq!((fused[0x20], fused[0x110], fused[276], fused[354]), (0x11, 1, 2, 2));
        assert_eq!(unhex(&hex(&fused)), Some(fused));
        assert_eq!(unhex("0G"), None);
    }
}

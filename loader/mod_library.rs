//! the packages in <data>/mods and mods.json, for the mod loader (runtime/mod_window.rs): what is there, and what the player changes
//! packages.rs reads them when the game starts, a change here counts from the next start on
//! the same rules as modkit/modpack.py (install, list, move, place, remove)
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};

use super::character_editor::Other;
use super::parts::{write_json, Slots, Value};
use super::{avatars, character_limit, features, instructions, placed, read, read_order, textures, turns, zips, Entry, Instructions, Item, LastStart, Order, Package, Place, FORMAT};

/// the table the fields of a character item are in
const BASE_TABLE: &str = "chara/param/base_param.bin";

/// what is in <data>/mods, as of when it was read
pub struct Library {
    /// highest first in mods.json, where the lower one wins
    pub mods: Vec<Mod>,
    /// zips the game leaves out: name, why
    pub refused: Vec<(String, String)>,
    pub conflicts: Vec<Conflict>,
    /// what the game would be started with
    state: Vec<String>,
}

pub struct Mod {
    pub id: String,
    pub title: String,
    pub on: bool,
    pub file: String,
    /// zips of the same mod that aren't used
    pub unused: Vec<String>,
    /// (what, text) of what the package says about itself, w/o what it leaves empty
    pub about: Vec<(&'static str, String)>,
    /// the parts that can be new ones or take the place of the game's
    pub choices: Vec<Choice>,
    pub contents: Vec<Content>,
    pub avatars: Vec<Avatar>,
    /// "needs ..., which isn't installed": of the mods it needs
    pub missing: Vec<String>,
    /// why the game left it out when it last started
    pub left_out: Option<String>,
    /// models that could crash the game
    pub problems: Vec<super::model_repair::Problem>,
}

/// one thing in a mod
#[derive(Debug, PartialEq)]
pub struct Content {
    /// where it is in the tree of contents: its group, folders, its name
    pub path: Vec<String>,
    /// what it is or does in the game
    pub note: String,
}

/// a created character that can be put into the save
pub struct Avatar {
    pub key: String,
    pub name: String,
    /// what in the save it would change
    pub replaces: &'static str,
}

pub struct Choice {
    pub key: String,
    pub replaces: String,
    pub place: Place,
}

/// two mods change the same thing
#[derive(Debug, PartialEq)]
pub struct Conflict {
    pub what: String,
    pub loser: String,
    pub winner: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// a zip from anywhere; older: also in place of a newer version
    Install { zip: PathBuf, older: bool },
    Switch { id: String, on: bool },
    /// past the next one in the list
    Move { id: String, up: bool },
    Put { id: String, key: String, place: Place },
    /// an avatar into the save
    PutAvatar { id: String, key: String },
    /// one of the port's own additions
    Feature { name: String, on: bool },
    /// deletes the zips; the numbers in slots.json stay, saves may have them
    Remove { id: String },
}

#[derive(Debug, PartialEq)]
pub enum Refusal {
    /// a newer version is installed; the text says which
    Older(String),
    Other(String),
}

impl From<String> for Refusal {
    fn from(text: String) -> Refusal {
        Refusal::Other(text)
    }
}

/// one version of a mod
struct Version {
    package: Package,
    instructions: Instructions,
}

impl Version {
    fn open(path: &Path) -> Result<Version, String> {
        let package = read(path)?;
        let mut zip = open_zip(path)?;
        let (instructions, _) = instructions(&mut zip)?;
        Ok(Version { package, instructions })
    }
}

/// the zips, each mod's versions w/ the used one first, and mods.json w/ an entry for each of them
struct Folder {
    path: PathBuf,
    versions: HashMap<String, Vec<Version>>,
    entries: Vec<Entry>,
    refused: Vec<(String, String)>,
}

impl Folder {
    fn open(data_dir: &Path) -> Result<Folder, String> {
        let path = data_dir.join("mods");
        let mut versions: HashMap<String, Vec<Version>> = HashMap::new();
        let mut found = Vec::new();
        let mut refused = Vec::new();
        for zip in zips(&path) {
            match Version::open(&zip) {
                Ok(version) => {
                    let id = version.package.id.clone();
                    found.push(id.clone());
                    versions.entry(id).or_default().push(version);
                }
                Err(error) => refused.push((name_of(&zip), error)),
            }
        }
        for same in versions.values_mut() {
            // stable: the first file when there are two of a version, like packages.rs
            same.sort_by_key(|version| std::cmp::Reverse(version.package.version));
        }

        let mut entries: Vec<Entry> = Vec::new();
        for entry in read_order(&path.join("mods.json"))?.mods {
            match entries.iter_mut().find(|other| other.id == entry.id) {
                // the game takes the first one's place and leaves the mod out when any is off
                Some(first) => first.enabled &= entry.enabled,
                None => entries.push(entry),
            }
        }
        for id in found {
            if !entries.iter().any(|entry| entry.id == id) {
                entries.push(Entry { id, enabled: true, place: BTreeMap::new() });
            }
        }
        Ok(Folder { path, versions, entries, refused })
    }

    fn save(self) -> Result<(), String> {
        std::fs::create_dir_all(&self.path).map_err(|error| format!("{}: {error}", self.path.display()))?;
        write_json(&Order { format: FORMAT, mods: self.entries }, &self.path.join("mods.json"))
    }

    /// the version of it that is used, and its place in entries
    fn find(&self, id: &str) -> Result<(&Version, usize), String> {
        let place = self.entries.iter().position(|entry| entry.id == id);
        let version = self.versions.get(id).and_then(|same| same.first());
        version.zip(place).ok_or_else(|| "the mod's zip is gone, read the mods again".to_string())
    }
}

impl Library {
    pub fn open(data_dir: &Path) -> Result<Library, String> {
        let folder = Folder::open(data_dir)?;
        let mut library = Library { mods: Vec::new(), refused: folder.refused, conflicts: Vec::new(), state: Vec::new() };
        let slots = Slots::read(&data_dir.join("slots.json"))
            .map_err(|error| library.refused.push(("slots.json".to_string(), format!("{error}. Don't delete it, saves need its numbers"))))
            .ok();
        // features, then what each thing is changed by, the last one so far
        let mut needed: Vec<&String> = Vec::new();
        let mut winners: HashMap<String, (&str, &str)> = HashMap::new();
        let installed = |id: &str| {
            let on = folder.entries.iter().any(|entry| entry.id == id && entry.enabled);
            Some((folder.versions.get(id)?.first()?.package.version, on))
        };
        let mut used_ones = Vec::new();
        let last_start = LastStart::read(&data_dir.join("mods"));
        for entry in &folder.entries {
            let Some((used, unused)) = folder.versions.get(&entry.id).and_then(|same| same.split_first()) else { continue };
            let missing = used.package.missing(installed);
            let left_out = last_start.reason(&entry.id, &used.package.state(&entry.place)).map(str::to_string);
            let problems = super::model_repair::problems(&used.package);
            library.mods.push(Mod { missing, left_out, problems, ..describe(entry, used, unused, slots.as_ref()) });
            if entry.enabled {
                used_ones.push((entry, used));
            }
        }
        for turn in turns(&used_ones.iter().map(|(_, used)| &used.package).collect::<Vec<_>>()) {
            let (entry, used) = used_ones[turn];
            let title = used.package.title.as_str();
            library.state.push(used.package.state(&entry.place));
            needed.extend(&used.package.features);
            for item in &used.instructions.items {
                for what in claims(item, &entry.place) {
                    if let Some((other, loser)) = winners.get(&what) {
                        if *other != entry.id {
                            library.conflicts.push(Conflict { what: what.clone(), loser: loser.to_string(), winner: title.to_string() });
                        }
                    }
                    winners.insert(what, (&entry.id, title));
                }
            }
        }
        library.state.push(features::state(&features::off_in_game(data_dir, needed.into_iter())));
        Ok(library)
    }

    /// would the game start with other mods than these, what session::in_use says?
    pub fn is_changed(&self, in_use: &[String]) -> bool {
        in_use != self.state
    }
}

/// the installed mods, w/ what characters of other mods can use of theirs; the Characters page lists those w/ [Other::has_characters]
pub fn others(data_dir: &Path) -> Result<Vec<Other>, String> {
    let folder = Folder::open(data_dir)?;
    let used = folder.entries.iter().filter_map(|entry| folder.versions.get(&entry.id)?.first());
    Ok(used.map(|version| other_of(&version.instructions)).collect())
}

/// what a mod's mod.json says of its characters and parts
fn other_of(about: &Instructions) -> Other {
    let mut other = Other { id: about.id.clone(), name: about.name.clone(), source: about.source.clone(), version: about.version.clone(), ..Other::default() };
    for item in &about.items {
        match item {
            Item::Character { key, name, replace: None, .. } => {
                // a new one that has no name yet has the key for it
                other.characters.push((key.clone(), name.clone().unwrap_or_else(|| key.clone())));
            }
            Item::Character { name, replace: Some(who), .. } => {
                let who = match who {
                    Value::Whole(id) => format!("0x{id:X}"),
                    Value::Real(id) => format!("{id}"),
                    Value::Text(text) => text.clone(),
                };
                other.replaced.push((who, name.clone().unwrap_or_default()));
            }
            Item::Part { key, kind, .. } => other.parts.push((kind.name().to_string(), key.clone())),
            Item::Look { character, .. } => other.looks.push(character.clone()),
            // a game's model or face texture replaced: chara/hair_257a/hair_257a.jmdl, chara/face/face_126a.jtex
            Item::File { path, place: Place::Replace, .. } if path.to_ascii_lowercase().starts_with("chara/") => {
                let file = path.rsplit('/').next().unwrap_or(path);
                let model = file.split('.').next().unwrap_or(file).to_string();
                if !model.is_empty() && !other.models.contains(&model) {
                    other.models.push(model);
                }
            }
            _ => {}
        }
    }
    other
}

/// the zip that is used for a mod, and its title
pub fn zip_of(data_dir: &Path, id: &str) -> Result<(PathBuf, String), String> {
    let folder = Folder::open(data_dir)?;
    let (version, _) = folder.find(id)?;
    Ok((version.package.path.clone(), version.package.title.clone()))
}

/// does it and says what was done
pub fn change(data_dir: &Path, change: &Change) -> Result<String, Refusal> {
    let mut folder = Folder::open(data_dir)?;
    let done = match change {
        Change::Install { zip, older } => install(&mut folder, zip, *older)?,
        Change::Switch { id, on } => {
            let (version, place) = folder.find(id)?;
            let done = format!("{} is {}.", version.package.title, if *on { "on" } else { "off" });
            folder.entries[place].enabled = *on;
            done
        }
        Change::Move { id, up } => {
            let (version, place) = folder.find(id)?;
            let done = format!("{} moved {}.", version.package.title, if *up { "up" } else { "down" });
            // entries of mods that aren't there don't count
            let is_there = |entry: &Entry| folder.versions.contains_key(&entry.id);
            let to = if *up {
                folder.entries[..place].iter().rposition(is_there)
            } else {
                folder.entries[place + 1..].iter().position(is_there).map(|after| place + 1 + after)
            };
            if let Some(to) = to {
                let entry = folder.entries.remove(place);
                folder.entries.insert(to, entry);
            }
            done
        }
        Change::Put { id, key, place: choice } => {
            let (version, place) = folder.find(id)?;
            let title = version.package.title.clone();
            if !version.package.changes.parts.iter().any(|part| part.key == *key && part.replace.is_some()) {
                return Err(Refusal::Other(format!("{title} has no part {key} that can also replace one")));
            }
            folder.entries[place].place.insert(key.clone(), *choice);
            format!("{title}: {key} {}.", if *choice == Place::New { "is a new part" } else { "replaces the game's part" })
        }
        Change::PutAvatar { id, key } => {
            let (version, _) = folder.find(id)?;
            let avatar = version.package.avatars.iter().find(|(own, ..)| own == key);
            let (_, name, file) = avatar.ok_or_else(|| format!("{} has no avatar {key}", version.package.title))?;
            let content = file.unpacked().map_err(|error| format!("{name}: {error}"))?;
            // the list of mods stays as it is
            return avatars::put(data_dir, name, &content).map_err(|error| Refusal::Other(format!("{name}: {error}")));
        }
        Change::Feature { name, on } => {
            let title = features::title(name).ok_or_else(|| format!("there is no {name}"))?;
            features::switch(data_dir, name, *on)?;
            return Ok(format!("{title}: {}.", if *on { "on" } else { "off" }));
        }
        Change::Remove { id } => {
            let (version, place) = folder.find(id)?;
            let done = format!("{} is removed.", version.package.title);
            for version in folder.versions.remove(id).unwrap_or_default() {
                delete(version.package)?;
            }
            folder.entries.remove(place);
            done
        }
    };
    folder.save()?;
    Ok(done)
}

fn install(folder: &mut Folder, zip: &Path, older: bool) -> Result<String, Refusal> {
    let new = Version::open(zip).and_then(|version| check_contents(zip).map(|()| version)).map_err(|error| format!("{}: {error}", name_of(zip)))?;
    let (id, title) = (new.package.id.clone(), new.package.title.clone());
    let installed = folder.versions.remove(&id).unwrap_or_default();
    let done = match installed.first().map(|version| &version.package) {
        Some(newest) if new.package.version < newest.version && !older => {
            return Err(Refusal::Older(format!("{} is installed, this is older: {title}.", newest.title)));
        }
        Some(newest) if newest.version == new.package.version && newest.stamp != new.package.stamp => {
            format!("{title} is installed. It was there with other content under the same version.")
        }
        Some(newest) if newest.version == new.package.version => format!("{title} was already installed."),
        Some(newest) => format!("{title} is installed, in place of {}.", newest.title),
        None => format!("{title} is installed."),
    };
    drop(new.package);

    let stem = file_stem(&new.instructions);
    let mut target = folder.path.join(format!("{stem}.zip"));
    if target.exists() && !installed.iter().any(|version| is_same_file(&version.package.path, &target)) {
        target = folder.path.join(format!("{stem}-{}.zip", start(&id)));
    }
    let problem = |error: std::io::Error| format!("{}: {error}", target.display());
    std::fs::create_dir_all(&folder.path).map_err(problem)?;
    if !is_same_file(zip, &target) {
        // a running game may still read the old one, it keeps what it has open
        let temporary = target.with_extension("tmp");
        std::fs::copy(zip, &temporary).and_then(|_| std::fs::rename(&temporary, &target)).map_err(|error| {
            let _ = std::fs::remove_file(&temporary);
            problem(error)
        })?;
    }
    for version in installed {
        if !is_same_file(&version.package.path, &target) {
            delete(version.package)?;
        }
    }
    if !folder.entries.iter().any(|entry| entry.id == id) {
        folder.entries.push(Entry { id, enabled: true, place: BTreeMap::new() });
    }
    Ok(done)
}

fn delete(package: Package) -> Result<(), String> {
    let path = package.path.clone();
    drop(package);
    std::fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<File>, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    super::open_zip(file)
}

/// reads all of it, which compares the checksums
fn check_contents(path: &Path) -> Result<(), String> {
    let mut zip = open_zip(path)?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|error| error.to_string())?;
        let name = entry.name().map_err(|error| error.to_string())?.to_string();
        std::io::copy(&mut entry, &mut std::io::sink()).map_err(|error| format!("{name} is damaged ({error})"))?;
    }
    Ok(())
}

fn is_same_file(one: &Path, other: &Path) -> bool {
    matches!((one.canonicalize(), other.canonicalize()), (Ok(one), Ok(other)) if one == other)
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn start(id: &str) -> String {
    id.chars().filter(char::is_ascii_alphanumeric).take(8).collect()
}

/// the name and version w/ only letters and digits, as modpack.py names the zip
fn file_stem(instructions: &Instructions) -> String {
    let words: Vec<&str> = instructions.name.split(|letter: char| !letter.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let name = if words.is_empty() { start(&instructions.id) } else { words.join("_") };
    format!("{name}-{}", instructions.version)
}

fn describe(entry: &Entry, used: &Version, unused: &[Version], slots: Option<&Slots>) -> Mod {
    let says = &used.instructions;
    let about = [
        ("Author", &says.author),
        ("Source", &says.source),
        ("Credits", &says.credits),
        ("", &says.description),
    ];
    let choices = used.package.changes.parts.iter().filter_map(|part| {
        let place = placed(part.place, &part.replace, entry.place.get(&part.key));
        Some(Choice { key: part.key.clone(), replaces: part.replace.clone()?, place })
    });
    Mod {
        id: entry.id.clone(),
        title: used.package.title.clone(),
        on: entry.enabled,
        file: name_of(&used.package.path),
        unused: unused.iter().map(|version| name_of(&version.package.path)).collect(),
        about: about.into_iter().filter(|(_, text)| !text.trim().is_empty()).map(|(what, text)| (what, text.trim().to_string())).collect(),
        choices: choices.collect(),
        contents: says.items.iter().map(|item| describe_item(item, entry, slots)).collect(),
        avatars: used.package.avatars.iter().map(|(key, name, file)| avatar(key, name, &file.unpacked().unwrap_or_default())).collect(),
        missing: Vec::new(),
        left_out: None,
        problems: Vec::new(),
    }
}

fn avatar(key: &str, name: &str, content: &[u8]) -> Avatar {
    Avatar { key: key.to_string(), name: name.to_string(), replaces: avatars::replaces(content) }
}

fn describe_item(item: &Item, entry: &Entry, slots: Option<&Slots>) -> Content {
    let next_start = "gets its number when the game starts";
    let content = |group: &str, name: &str, note: String| Content { path: vec![group.to_string(), name.to_string()], note };
    match item {
        Item::File { path, place, .. } => Content {
            path: ["Game files"].into_iter().chain(path.split('/')).map(str::to_string).collect(),
            note: if *place == Place::New { "new" } else { "replaces the game's" }.to_string(),
        },
        Item::Part { key, kind, place, replace, .. } => {
            let given = slots.and_then(|slots| slots.parts.iter().find(|slot| slot.owner == entry.id && slot.key == *key));
            let note = match (placed(*place, replace, entry.place.get(key)), replace, given) {
                (Place::Replace, Some(part), _) => format!("replaces {part}"),
                (_, _, Some(slot)) => format!("new {}, {}", kind.name(), slot.part),
                _ => format!("new {}, {next_start}", kind.name()),
            };
            content("Parts", key, note)
        }
        Item::Look { key, character, .. } => content("Looks", key, format!("the look {character}")),
        Item::Rows { key, table, rows } => content("Table rows", key, format!("changes {} in {table}", count(rows.len(), "row"))),
        Item::Character { key, name, replace: Some(who), .. } => {
            content("Characters", name.as_ref().unwrap_or(key), format!("changes character {}", id_text(who)))
        }
        Item::Character { key, name, listed, .. } => {
            let given = slots.and_then(|slots| slots.characters.iter().find(|slot| slot.owner == entry.id && slot.key == *key));
            let note = match given {
                Some(slot) if *listed => match list_number(&slot.id) {
                    Some(number) => format!("new character {}, Character List No. {number}", slot.id),
                    None => format!("new character {}", slot.id),
                },
                Some(slot) => format!("new character {}, not in the Character List", slot.id),
                None => format!("new character, {next_start}"),
            };
            content("Characters", name.as_ref().unwrap_or(key), note)
        }
        Item::ShipLine { key, character, .. } => content("Lines on the ship", key, format!("of character {}", id_text(character))),
        Item::ExFusion { key, first, second, .. } => {
            content("EX fusions", key, format!("of {} and {}", id_text(first), id_text(second)))
        }
        Item::BattleFusion { key, first, second, .. } => {
            content("In-battle fusions", key, format!("of {} and {}", id_text(first), id_text(second)))
        }
        Item::Transformation { name, characters, .. } => {
            content("Transformations", name, format!("for {} in battles", count(characters.len(), "character")))
        }
        Item::Move { key, name, replace, characters, .. } => {
            let what = replace.as_ref().map_or_else(|| "new".to_string(), |who| format!("changes move {}", id_text(who)));
            let who = if characters.is_empty() { String::new() } else { format!(", for {} in battles", count(characters.len(), "character")) };
            content("Special moves", name.as_ref().unwrap_or(key), what + &who)
        }
        Item::MoveFusion { key, result, first, second } => {
            content("Moves from two others", key, format!("{} and {} make {}", id_text(first), id_text(second), id_text(result)))
        }
        Item::Avatar { name, .. } => content("Avatars", name, "can be put into your save".to_string()),
        Item::Texture { file, .. } => content("Textures", textures::name_of(file).unwrap_or(file), String::new()),
        Item::Feature { feature, .. } => content("Game features", features::title(feature).unwrap_or(feature), "on while this mod is".to_string()),
    }
}

fn count(number: usize, what: &str) -> String {
    format!("{number} {what}{}", if number == 1 { "" } else { "s" })
}

/// the Character List number of a new character, from the filler it got: the game's count in tens (their digits are decimal),
/// those of the raised character limit are in character_limit.rs
fn list_number(id: &str) -> Option<u32> {
    let digits = id.strip_prefix("0x")?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    match character_limit::number_of(number) {
        Some(number) => Some(1078 + number as u32),
        None => Some(digits.parse::<u32>().ok()? / 10 + 566),
    }
}

/// an id the same way however the package writes it
fn id_text(id: &Value) -> String {
    match id {
        Value::Whole(number) => format!("{number:#x}"),
        Value::Real(number) => number.to_string(),
        Value::Text(text) => match text.strip_prefix("0x").and_then(|digits| u32::from_str_radix(digits, 16).ok()) {
            Some(number) => format!("{number:#x}"),
            None => text.clone(),
        },
    }
}

/// what an item changes that another mod could change too
fn claims(item: &Item, choices: &BTreeMap<String, Place>) -> HashSet<String> {
    let field = |table: &str, row: &Value, at: usize| format!("{table}, row {}, field {at:#x}", id_text(row));
    match item {
        Item::File { path, .. } => HashSet::from([path.to_uppercase()]),
        Item::Part { key, place, replace, .. } => {
            let replaced = replace.iter().filter(|_| placed(*place, replace, choices.get(key)) == Place::Replace);
            replaced.map(|part| format!("the part {part}")).collect()
        }
        Item::Look { character, .. } => HashSet::from([format!("the look {character}")]),
        Item::ExFusion { first, second, .. } => {
            let mut pair = [id_text(first), id_text(second)];
            pair.sort();
            // w/ a new character of its own nobody else can have it
            let is_own = pair.iter().any(|who| who.starts_with('@'));
            Some(format!("the EX fusion of {} and {}", pair[0], pair[1])).filter(|_| !is_own).into_iter().collect()
        }
        Item::BattleFusion { first, second, .. } => {
            let mut pair = [id_text(first), id_text(second)];
            pair.sort();
            let is_own = pair.iter().any(|who| who.starts_with('@'));
            Some(format!("the in-battle fusion of {} and {}", pair[0], pair[1])).filter(|_| !is_own).into_iter().collect()
        }
        Item::MoveFusion { first, second, .. } => {
            let mut pair = [id_text(first), id_text(second)];
            pair.sort();
            // a key is this mod's own, "@<mod>/<key>" is the same for everybody
            let is_own = pair.iter().any(|which| which.starts_with('@') && !which.contains('/'));
            Some(format!("what the moves {} and {} make", pair[0], pair[1])).filter(|_| !is_own).into_iter().collect()
        }
        Item::Character { replace: Some(who), name, full_name, description, icon, look, fields, moves, recruit, ship_line, .. } => {
            // full_name goes w/ name, it is the same name where there is more room
            let has = [
                ("name", name.is_some()),
                ("full name", full_name.is_some()),
                ("description", description.is_some()),
                ("icon", icon.is_some()),
                ("look", look.is_some()),
                ("moves", moves.is_some()),
                ("ship line", ship_line.is_some()),
                ("recruiting", recruit.is_some()),
            ];
            let texts = has.into_iter().filter(|(_, is_there)| *is_there).map(|(what, _)| format!("the {what} of character {}", id_text(who)));
            texts.chain(fields.iter().map(|changed| field(BASE_TABLE, who, changed.at))).collect()
        }
        Item::Move { replace: Some(who), .. } => HashSet::from([format!("the move {}", id_text(who))]),
        Item::ShipLine { character, .. } => HashSet::from([format!("the ship line of character {}", id_text(character))]),
        Item::Texture { file, .. } => textures::name_of(file).map(|name| format!("the texture {name}")).into_iter().collect(),
        Item::Character { .. } | Item::Transformation { .. } | Item::Move { .. } | Item::Avatar { .. } | Item::Feature { .. } => HashSet::new(),
        Item::Rows { table, rows, .. } => {
            rows.iter().flat_map(|row| row.fields.iter().map(|changed| field(table, &row.id, changed.at))).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::super::{back_up_save, BACKUPS};
    use super::*;

    const ONE: &str = "11111111-1111-4111-8111-111111111111";
    const TWO: &str = "22222222-2222-4222-8222-222222222222";

    /// the first mod.json w/ these items: a new character, one that replaces a game's, and a part (not a character)
    #[test]
    fn only_mods_w_a_whole_character_are_on_the_characters_page() {
        let json = |items: &str| {
            let text = format!(r#"{{"format": 1, "id": "{ONE}", "name": "A", "version": "1.2.0", "game": "2.2.0", "author": "S", "items": {items}}}"#);
            other_of(&serde_json::from_str::<Instructions>(&text).unwrap())
        };
        let new = json(r#"[{"type": "character", "key": "tora", "name": "Tora"}]"#);
        let replacing = json(r#"[{"type": "character", "key": "goku", "replace": "Goku", "name": "Goku 2"}]"#);
        let part = json(r#"[{"type": "file", "key": "a", "path": "x", "file": "files/a", "place": "replace"}]"#);
        assert_eq!((new.has_characters(), replacing.has_characters(), part.has_characters()), (true, true, false));
        assert_eq!((new.version.as_str(), new.characters), ("1.2.0", vec![("tora".to_string(), "Tora".to_string())]));
        assert_eq!(replacing.replaced, vec![("Goku".to_string(), "Goku 2".to_string())]);
        // model and look mods change characters of the game too (Android 21's model files, Cellin's look)
        let models = json(r#"[{"type": "file", "key": "a", "path": "chara/hair_257a/hair_257a.jmdl", "file": "files/a", "place": "replace"},
            {"type": "file", "key": "b", "path": "chara/face/face_126a.jtex", "file": "files/b", "place": "replace"}]"#);
        let look = json(r#"[{"type": "look", "key": "l", "character": "074a"}]"#);
        assert_eq!((models.changes_looks(), look.changes_looks(), part.changes_looks()), (true, true, false));
        assert_eq!((models.models, look.looks), (vec!["hair_257a".to_string(), "face_126a".to_string()], vec!["074a".to_string()]));
    }

    struct Data(PathBuf);

    /// a game start locks the data folder for the whole process (mod_session.rs), so only one test at a time has one
    static GAME_STARTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    impl Data {
        fn new(name: &str) -> Data {
            let folder = std::env::temp_dir().join(format!("mod_library_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(folder.join("mods")).unwrap();
            Data(folder)
        }

        /// a package w/ one file, outside of mods
        fn package(&self, id: &str, name: &str, version: &str, path: &str, content: &str) -> PathBuf {
            let items = format!(r#"[{{"type": "file", "key": "a", "path": "{path}", "file": "files/a", "place": "replace"}}]"#);
            self.zip(id, name, version, &items, &[("files/a", content)])
        }

        fn zip(&self, id: &str, name: &str, version: &str, items: &str, files: &[(&str, &str)]) -> PathBuf {
            self.zip_with(id, name, version, "", items, files)
        }

        /// more: other fields of mod.json, each w/ a comma after it
        fn zip_with(&self, id: &str, name: &str, version: &str, more: &str, items: &str, files: &[(&str, &str)]) -> PathBuf {
            let folder = self.0.join("downloads");
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join(format!("{name} {version}.zip"));
            let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
            let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            let json = format!(
                r#"{{"format": 1, "id": "{id}", "name": "{name}", "version": "{version}", "game": "2.2.0", "author": "Somebody", {more} "items": {items}}}"#
            );
            for (name, content) in [("mod.json", json.as_str())].iter().chain(files) {
                zip.start_file(*name, stored).unwrap();
                zip.write_all(content.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
            path
        }

        fn install(&self, zip: PathBuf) -> Result<String, Refusal> {
            change(&self.0, &Change::Install { zip, older: false })
        }

        fn change(&self, what: Change) -> String {
            change(&self.0, &what).unwrap()
        }

        fn library(&self) -> Library {
            Library::open(&self.0).unwrap()
        }

        fn titles(&self) -> Vec<String> {
            self.library().mods.into_iter().map(|one| one.title).collect()
        }

        fn files(&self) -> Vec<String> {
            zips(&self.0.join("mods")).iter().map(|path| name_of(path)).collect()
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn installs_updates_and_removes() {
        let data = Data::new("install");
        assert!(data.library().mods.is_empty());
        assert_eq!(data.install(data.package(ONE, "My Mod!", "1.2.0", "a/b.bin", "one")).unwrap(), "My Mod! 1.2.0 is installed.");
        assert_eq!(data.files(), ["My_Mod-1.2.0.zip"]);
        let again = data.package(ONE, "My Mod!", "1.2.0", "a/b.bin", "one");
        assert_eq!(data.install(again).unwrap(), "My Mod! 1.2.0 was already installed.");
        let other = data.package(ONE, "My Mod!", "1.2.0", "a/b.bin", "two");
        assert!(data.install(other).unwrap().contains("other content"));
        data.change(Change::Switch { id: ONE.into(), on: false });

        let older = data.package(ONE, "My Mod!", "1.1.9", "a/b.bin", "old");
        assert!(matches!(data.install(older.clone()), Err(Refusal::Older(text)) if text.contains("1.2.0 is installed")));
        assert_eq!(data.files(), ["My_Mod-1.2.0.zip"]);
        data.change(Change::Install { zip: older, older: true });
        assert_eq!(data.files(), ["My_Mod-1.1.9.zip"]);

        assert_eq!(data.install(data.package(ONE, "My Mod!", "1.10.0", "a/b.bin", "new")).unwrap(), "My Mod! 1.10.0 is installed, in place of My Mod! 1.1.9.");
        let library = data.library();
        assert_eq!(data.files(), ["My_Mod-1.10.0.zip"]);
        assert!(!library.mods[0].on, "an update leaves it off");
        assert_eq!(library.mods[0].about, [("Author", "Somebody".to_string())]);

        // another mod w/ the same name doesn't overwrite it
        data.install(data.package(TWO, "My Mod", "1.10.0", "c.bin", "x")).unwrap();
        assert_eq!(data.files(), ["My_Mod-1.10.0-22222222.zip", "My_Mod-1.10.0.zip"]);
        assert_eq!(data.change(Change::Remove { id: ONE.into() }), "My Mod! 1.10.0 is removed.");
        assert_eq!(data.files(), ["My_Mod-1.10.0-22222222.zip"]);
        assert!(change(&data.0, &Change::Remove { id: ONE.into() }).is_err());
    }

    #[test]
    fn replaces_a_zip_the_game_reads() {
        let data = Data::new("open");
        data.install(data.package(ONE, "Mod", "1.0.0", "a.bin", "before")).unwrap();
        // as the running game has it
        let running = read(&data.0.join("mods/Mod-1.0.0.zip")).unwrap();
        data.install(data.package(ONE, "Mod", "1.0.0", "a.bin", "after!")).unwrap();
        let mut part = [0; 6];
        running.files[0].data.read(0, &mut part);
        assert_eq!(&part, b"before");
        data.change(Change::Remove { id: ONE.into() });
        assert!(data.files().is_empty());
    }

    #[test]
    fn refuses_what_is_no_package() {
        let data = Data::new("refuses");
        let zip = data.package(ONE, "Mod", "1.0.0", "a.bin", "some content");
        let mut bytes = std::fs::read(&zip).unwrap();
        let at = bytes.windows(12).position(|window| window == b"some content").unwrap();
        bytes[at] ^= 1;
        std::fs::write(&zip, bytes).unwrap();
        assert!(matches!(data.install(zip), Err(Refusal::Other(text)) if text.contains("files/a is damaged")));
        let text = data.0.join("no.zip");
        std::fs::write(&text, "no zip").unwrap();
        assert!(data.install(text.clone()).is_err());
        assert!(data.files().is_empty());

        std::fs::copy(&text, data.0.join("mods/no.zip")).unwrap();
        let library = data.library();
        assert!(library.mods.is_empty() && library.refused[0].0 == "no.zip");

        // a list that can't be read is not written over
        let order = data.0.join("mods/mods.json");
        std::fs::write(&order, "{").unwrap();
        assert!(Library::open(&data.0).is_err());
        assert!(data.install(data.package(ONE, "Mod", "1.0.0", "a.bin", "x")).is_err());
        assert_eq!(std::fs::read_to_string(&order).unwrap(), "{");
    }

    #[test]
    fn the_lower_mod_wins() {
        let data = Data::new("order");
        data.install(data.package(ONE, "One", "1.0.0", "a/B.bin", "x")).unwrap();
        data.install(data.package(TWO, "Two", "1.0.0", "A/b.bin", "y")).unwrap();
        let conflict = |loser: &str, winner: &str| Conflict { what: "A/B.BIN".into(), loser: loser.into(), winner: winner.into() };
        assert_eq!(data.library().conflicts, [conflict("One 1.0.0", "Two 1.0.0")]);

        // a mod that is gone keeps its place and isn't counted
        let path = data.0.join("mods/mods.json");
        let order = format!(r#"{{"format": 1, "mods": [{{"id": "{ONE}"}}, {{"id": "gone", "enabled": false}}, {{"id": "{TWO}"}}]}}"#);
        std::fs::write(&path, order).unwrap();
        data.change(Change::Move { id: TWO.into(), up: true });
        assert_eq!(data.titles(), ["Two 1.0.0", "One 1.0.0"]);
        assert_eq!(data.library().conflicts, [conflict("Two 1.0.0", "One 1.0.0")]);
        assert!(std::fs::read_to_string(&path).unwrap().contains("gone"));
        data.change(Change::Move { id: TWO.into(), up: true });
        assert_eq!(data.titles(), ["Two 1.0.0", "One 1.0.0"]);
        data.change(Change::Move { id: TWO.into(), up: false });
        assert_eq!(data.titles(), ["One 1.0.0", "Two 1.0.0"]);
        data.change(Change::Switch { id: ONE.into(), on: false });
        assert!(data.library().conflicts.is_empty());
    }

    #[test]
    fn chooses_a_parts_place() {
        let data = Data::new("place");
        let items = r#"[{"type": "part", "key": "hair", "kind": "hair", "file": "parts/hair", "replace": "hair_001a"},
                        {"type": "part", "key": "new", "kind": "hair", "file": "parts/hair"}]"#;
        data.install(data.zip(ONE, "Hair", "1.0.0", items, &[("parts/hair", "model")])).unwrap();
        let library = data.library();
        let choice = &library.mods[0].choices;
        assert_eq!((choice.len(), choice[0].place), (1, Place::New));
        let before = library.state;
        let put = |key: &str, place| Change::Put { id: ONE.into(), key: key.into(), place };
        data.change(put("hair", Place::Replace));
        let library = data.library();
        assert_eq!(library.mods[0].choices[0].place, Place::Replace);
        assert_eq!(library.mods[0].contents[0], Content { path: vec!["Parts".into(), "hair".into()], note: "replaces hair_001a".into() });
        assert_ne!(library.state, before);
        data.change(put("hair", Place::New));
        assert_eq!(data.library().state, before);
        assert!(change(&data.0, &put("new", Place::Replace)).is_err());
    }

    #[test]
    fn unpacks_textures_and_asks_for_features() {
        let data = Data::new("textures");
        let items = r#"[{"type": "texture", "key": "eye", "file": "files/textures/tex1_8x8_00_5.png"},
                        {"type": "feature", "key": "skip", "feature": "skip_cutscenes"}]"#;
        data.install(data.zip(ONE, "Eyes", "1.0.0", items, &[("files/textures/tex1_8x8_00_5.png", "picture")])).unwrap();
        data.change(Change::Feature { name: "skip_cutscenes".into(), on: false });
        data.change(Change::Feature { name: "character_search".into(), on: false });
        let library = data.library();
        assert_eq!(library.mods[0].contents[0].path, ["Textures", "tex1_8x8_00_5.png"]);
        assert_eq!(library.state[1], "features off: character_search", "the mod needs the other one");
        let _alone = GAME_STARTS.lock().unwrap_or_else(|error| error.into_inner());
        let start = || super::super::load(&data.0, super::super::game(), &|_| None);
        let picture = data.0.join(format!("mods/00040000001AA900/textures/packages/{ONE}/tex1_8x8_00_5.png"));
        start();
        assert_eq!(std::fs::read_to_string(&picture).unwrap(), "picture");
        let in_use = super::super::session::in_use(&data.0).unwrap();
        assert!(!library.is_changed(&in_use));
        data.change(Change::Switch { id: ONE.into(), on: false });
        assert!(data.library().is_changed(&in_use));
        start();
        assert!(!picture.exists());
        let unknown = r#"[{"type": "feature", "key": "a", "feature": "flying"}]"#;
        let refused = data.install(data.zip(TWO, "Bird", "1.0.0", unknown, &[]));
        assert!(matches!(refused, Err(Refusal::Other(text)) if text.contains("flying")));
    }

    #[test]
    fn tells_which_needed_mods_are_missing() {
        let data = Data::new("needs");
        let needs = format!(r#""needs": [{{"id": "{TWO}", "name": "Hair pack", "version": "1.2.0", "source": "example.org"}}],"#);
        let item = r#"[{"type": "file", "key": "a", "path": "a.bin", "file": "files/a", "place": "replace"}]"#;
        data.install(data.zip_with(ONE, "Krillcha", "1.0.0", &needs, item, &[("files/a", "x")])).unwrap();
        let missing = || data.library().mods.into_iter().find(|one| one.id == ONE).unwrap().missing;
        assert_eq!(missing(), ["needs Hair pack 1.2.0, which isn't installed. It is from example.org"]);
        data.install(data.package(TWO, "Hair pack", "1.1.0", "a.bin", "y")).unwrap();
        assert_eq!(missing(), ["needs Hair pack 1.2.0 or newer, 1.1.0 is installed. It is from example.org"]);
        data.install(data.package(TWO, "Hair pack", "1.2.1", "a.bin", "z")).unwrap();
        assert!(missing().is_empty());
        // the hair pack is the lower one, but comes before what needs it
        assert_eq!(data.titles(), ["Krillcha 1.0.0", "Hair pack 1.2.1"]);
        assert_eq!(data.library().conflicts[0].winner, "Krillcha 1.0.0");
        data.change(Change::Switch { id: TWO.to_string(), on: false });
        assert_eq!(missing(), ["needs Hair pack 1.2.0, which is off."]);
    }

    #[test]
    fn tells_why_the_game_left_a_mod_out() {
        let data = Data::new("left_out");
        let item = r#"[{"type": "rows", "key": "a", "table": "chara/param/none.bin", "rows": []}]"#;
        data.install(data.zip_with(ONE, "Krillcha", "1.0.0", "", item, &[("files/a", "x")])).unwrap();
        let left_out = || data.library().mods.into_iter().next().unwrap().left_out;
        assert_eq!(left_out(), None);
        // a game without files
        let _alone = GAME_STARTS.lock().unwrap_or_else(|error| error.into_inner());
        super::super::load(&data.0, super::super::game(), &|_| None);
        assert!(left_out().unwrap().ends_with("can't be read"));
        // another version of the mod wasn't there at the last start
        data.install(data.zip_with(ONE, "Krillcha", "1.0.1", "", item, &[("files/a", "y")])).unwrap();
        assert_eq!(left_out(), None);
    }

    #[test]
    fn numbers_new_characters_as_the_list_does() {
        // the same rule as character_number in modkit/modpack.py
        assert_eq!(list_number("0x5200"), Some(1078));
        assert_eq!((list_number("0x8FF0"), list_number("0x5208"), list_number("0x6BF8")), (Some(2069), Some(2070), Some(2485)));
        assert_eq!(list_number("0x5210"), Some(1079));
        assert_eq!(list_number("body"), None);
    }

    #[test]
    fn copies_the_save_before_other_new_things() {
        let data = Data::new("backup");
        let copies = || std::fs::read_dir(data.0.join(BACKUPS)).unwrap().flatten().filter(|entry| entry.path().is_dir()).count();
        back_up_save(&data.0, "one: hair\n").unwrap();
        assert_eq!(copies(), 0, "there is no save yet");
        let save = data.0.join("user/savedata/00040000001AA900");
        std::fs::create_dir_all(&save).unwrap();
        std::fs::write(save.join("system"), "save").unwrap();
        std::fs::write(data.0.join("slots.json"), "{}").unwrap();
        back_up_save(&data.0, "one: hair\n").unwrap();
        assert_eq!(copies(), 0, "the same mods");
        back_up_save(&data.0, "").unwrap();
        assert_eq!(copies(), 1);
        let copy = std::fs::read_dir(data.0.join(BACKUPS)).unwrap().flatten().find(|entry| entry.path().is_dir()).unwrap().path();
        assert_eq!(std::fs::read_to_string(copy.join("system")).unwrap(), "save");
        assert!(copy.join("slots.json").is_file());
        back_up_save(&data.0, "").unwrap();
        assert_eq!(copies(), 1);
    }
}

//! mod packages: zips w/ a mod.json, made by modkit/modpack.py, in the data folder's mods folder
//! nothing is unpacked (but textures, textures.rs), the game's CPKs are given their changed files straight from the zips (zakuro-fs/src/cpk_layer.rs)
//! new parts, characters and EX fusions and changed looks and rows go into pac/root.jarc, changed in memory (parts.rs, characters.rs),
//! in-battle fusions and transformations too (battle.rs), characters' and transformations' texts into pac/system.jarc (messages.rs); the numbers new things get are kept in slots.json
//! mods/mods.json has the order and what is off: a mod further down wins over those above it, one it doesn't name is on and comes last
//! mod_library.rs changes what is in there and mods.json, for the mod loader (runtime/mod_loader.rs), a program of its own
//! format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use zakuro_fs::cpk_layer::{CpkFile, FileData};

#[path = "artwork.rs"]
pub mod artwork;
#[path = "button_files.rs"]
pub mod button_files;
#[path = "avatars.rs"]
pub mod avatars;
#[path = "battle.rs"]
pub mod battle;
#[path = "characters.rs"]
pub mod characters;
#[path = "recruits.rs"]
pub mod recruits;
#[path = "character_editor.rs"]
pub mod character_editor;
#[path = "character_preview.rs"]
pub mod character_preview;
#[path = "character_limit.rs"]
pub mod character_limit;
#[path = "character_names.rs"]
pub mod character_names;
#[path = "features.rs"]
pub mod features;
#[path = "jarc.rs"]
pub mod jarc;
#[path = "messages.rs"]
pub mod messages;
#[path = "model_repair.rs"]
pub mod model_repair;
#[path = "mod_library.rs"]
pub mod library;
#[path = "original_files.rs"]
pub mod original_files;
#[path = "parts.rs"]
pub mod parts;
#[path = "fonts.rs"]
pub mod fonts;
#[path = "pictures.rs"]
mod pictures;
#[path = "portraits.rs"]
pub mod portraits;
#[path = "profiles.rs"]
pub mod profiles;
#[path = "moves.rs"]
mod moves;
#[path = "move_fusions.rs"]
pub mod move_fusions;
#[path = "recipes.rs"]
pub mod recipes;
#[path = "mod_converter.rs"]
pub mod converter;
#[path = "mod_session.rs"]
pub mod session;
#[path = "given_files.rs"]
pub mod given_files;
#[path = "shared_content.rs"]
pub mod shared_content;
#[path = "ship_lines.rs"]
pub mod ship_lines;
#[path = "textures.rs"]
mod textures;
#[path = "unlocks.rs"]
pub mod unlocks;

use battle::{BattleFusion, Form, Hair, Learner};
use character_editor::JOIN_AUTOMATIC;
pub use characters::names_of_mods;
use characters::{Character, Condition, Energy, Fusion, Learned, OwnLook, Rank};
use move_fusions::MoveFusion;
use moves::{Learning, Move, OwnScene};
use parts::{Changes, Creation, Field, Kind, Look, Part, Row, Rows, Tables, Value};
use ship_lines::ShipLine;
use unlocks::{needs_of, Unlock};

/// the title id of the game the packages are for: Dragon Ball Fusions, of the player's region
pub use crate::version::game;
/// the version of mod.json and mods.json this reads
const FORMAT: u32 = 1;
/// far more than any file of the game (the largest, sound/bgm.awb, has 142 MB), so a broken or hostile zip can't fill the memory
const MAX_FILE: u64 = 256 << 20;
const MAX_INSTRUCTIONS: u64 = 16 << 20;

/// where the save and slots.json are copied to before other mods with new things are used
pub(crate) const BACKUPS: &str = "save_backups";
/// in there: the new things of the mods as of the last start
const LAST_MODS: &str = "last_mods.txt";

static NEW_CHARACTERS: AtomicBool = AtomicBool::new(false);

/// do the packages in use have characters the unmodded game doesn't know? the save code (ex_save.rs) asks
pub fn bring_characters() -> bool {
    NEW_CHARACTERS.load(Ordering::Relaxed)
}

static LEARNED: Mutex<Vec<crate::ex_save::Version>> = Mutex::new(Vec::new());

/// the versions of moves that mods' characters learn into slots, as the tables of this start number them: the save code asks
pub fn learned_versions() -> Vec<crate::ex_save::Version> {
    LEARNED.lock().unwrap_or_else(|lost| lost.into_inner()).clone()
}

fn set_learned_versions(versions: Vec<crate::ex_save::Version>) {
    *LEARNED.lock().unwrap_or_else(|lost| lost.into_inner()) = versions;
}

/// mod.json, a field this version doesn't know means the package needs a newer one
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)] // author, source and the like are for people
struct Instructions {
    format: u32,
    id: String,
    name: String,
    version: String,
    game: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    packed_by: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    credits: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    needs: Vec<Need>,
    items: Vec<Item>,
}

/// another mod whose parts or characters this one uses, as "@<its id>/<key>"
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Need {
    id: String,
    /// for the player, who may not have it
    name: String,
    /// the oldest that is enough
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    source: String,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[allow(dead_code)]
enum Item {
    /// a whole file of the game's CPKs
    File {
        key: String,
        /// its path in the CPK
        path: String,
        /// its path in the zip
        file: String,
        /// "replace" a file the game has, or a "new" one
        place: Place,
    },
    /// a body, leg, head, hair or face: a model of its own, or instead of one of the game's
    Part {
        key: String,
        kind: Kind,
        file: String,
        /// a face's other two textures, _em and _mm
        em: Option<String>,
        mm: Option<String>,
        /// the part name it was made for, such as body_25_c0_m_c_0; it gets another number
        name: Option<String>,
        /// what its row has after the id, in hex
        fields: Option<String>,
        #[serde(default = "new")]
        place: Place,
        /// the game's part it can replace
        replace: Option<String>,
        creation: Option<Creation>,
    },
    /// a character's look
    Look {
        key: String,
        character: String,
        file: Option<String>,
        #[serde(default)]
        parts: BTreeMap<String, String>,
    },
    /// fields of a table's rows
    Rows { key: String, table: String, rows: Vec<Row> },
    /// a new character that starts as a copy of one of the game's ("like"), or changes to one ("replace")
    Character {
        key: String,
        like: Option<Value>,
        replace: Option<Value>,
        name: Option<String>,
        /// where the game has room for it, such as "Super Saiyan Gogeta" for Gogeta
        full_name: Option<String>,
        description: Option<String>,
        icon: Option<String>,
        look: Option<LookItem>,
        /// does a new one get a number in the Character List?
        #[serde(default = "on")]
        listed: bool,
        /// fields of its row in base_param
        #[serde(default)]
        fields: Vec<Field>,
        /// what it learns, in place of the moves of the one it is like
        moves: Option<Vec<Learned>>,
        /// how it joins the party: "automatic" = on the title screen, like an update's reward; missing = the Character List only
        join: Option<String>,
        /// with "join": what has to be done before it joins (unlocks.rs)
        needs: Option<Vec<Unlock>>,
        /// can it be recruited in battles, when and how likely; missing = as the one it is like (recruits.rs)
        recruit: Option<recruits::Recruit>,
        /// a mission that gives it
        reward: Option<Unlock>,
        /// in fights of the open world
        appears: Option<recruits::Appears>,
        /// what it says on the ship, missing = as the one it is like (ship_lines.rs)
        ship_line: Option<String>,
    },
    /// what one of the game's characters, or another mod's, says on the ship
    ShipLine { key: String, character: Value, text: String },
    /// what two characters become; instead of what the game has for the two, if it has something
    ExFusion {
        key: String,
        result: Value,
        first: Value,
        second: Value,
        skill: Option<Value>,
        rank: Option<Rank>,
        energy: Option<Energy>,
        conditions: Option<Vec<Condition>>,
    },
    /// what two characters can become for a few turns of a battle, when both are in the team
    BattleFusion {
        key: String,
        result: Value,
        first: Value,
        second: Value,
        /// the move that does it, missing = "Fusion"
        #[serde(rename = "move")]
        fusion_move: Option<Value>,
        /// the result's three moves at levels 1-10, 11-20 and so on, the last ones are for all levels after it
        moves: Vec<[Value; 3]>,
    },
    /// a move like Super Saiyan that some characters have in battles, on top of their own moves
    Transformation {
        key: String,
        name: String,
        /// of the move, missing = "Self" and the name
        description: Option<String>,
        /// over the fighter's head, like "SS2"; missing = the first letters of the name
        label: Option<String>,
        /// percent on top of the attacks and the guard; Super Saiyan has 100
        #[serde(default = "usual_boost")]
        boost: u32,
        /// percent on top of the speed
        #[serde(default)]
        speed: i32,
        #[serde(default = "usual_turns")]
        turns: u32,
        /// Ki it costs
        #[serde(default = "usual_energy")]
        energy: u32,
        #[serde(default)]
        hair: Hair,
        hair_color: Option<String>,
        hair_color_2: Option<String>,
        eyes: Option<String>,
        /// colours like "#FFCC00": of the aura, and of the shine on the body (missing = the aura's)
        aura: String,
        glow: Option<String>,
        /// the colours go through the rainbow
        #[serde(default)]
        rainbow: bool,
        /// or through these: {"stops": [{"at": 0, "color": "#FF2BC6"}, ...], "seconds": 3, "spread": 0, "aura": true, "body": 30}
        gradient: Option<battle::Gradient>,
        /// {"hair": {"vhair_001a": "hair_003a", "*": "@key"}}: what someone wears and what it becomes, "*" is everything else
        #[serde(default)]
        part_changes: BTreeMap<String, BTreeMap<String, String>>,
        /// of the rest of the look: {"skin": "#FFCC00"}
        #[serde(default)]
        colors: BTreeMap<String, String>,
        /// the game's effect that is the aura, or "none"
        aura_effect: Option<Value>,
        /// a film of its own for the move, and the scene of the game whose sounds it uses
        scene: Option<String>,
        sounds_of: Option<String>,
        characters: Vec<Learner>,
        /// what has to be done before they have it, all of it (unlocks.rs)
        needs: Option<Vec<Unlock>>,
    },
    /// a special move: a new one that starts as a copy of one of the game's ("like"), or changes to one ("replace")
    Move {
        key: String,
        like: Option<Value>,
        replace: Option<Value>,
        name: Option<String>,
        description: Option<String>,
        /// Ki it costs
        energy: Option<u32>,
        power: Option<u32>,
        /// what it does to who it hits, a row of ailment_param
        effect: Option<Value>,
        /// others of its row in ex_skill_param
        #[serde(default)]
        fields: Vec<Field>,
        scene: Option<String>,
        sounds_of: Option<String>,
        /// who has it in battles, on top of their own moves; with "learned": "slot" or "fusion" who can be taught it
        #[serde(default)]
        characters: Vec<Learner>,
        /// missing = "always"
        learned: Option<Learning>,
        /// percent that a ring out gives it, only with "slot" or "fusion"
        chance: Option<u32>,
        /// what has to be done before they have it, or can be taught it
        needs: Option<Vec<Unlock>>,
    },
    /// what two special moves make when each of two characters who do an EX fusion has one of them; instead of what the game makes of them
    /// result: a move, or "none" (move_fusions.rs)
    MoveFusion { key: String, result: Value, first: Value, second: Value },
    /// a created character that the mod loader can put into the save, nothing by itself
    Avatar { key: String, name: String, file: String },
    /// a picture of a texture pack, known by its name
    Texture { key: String, file: String },
    /// one of the port's own additions (features.rs) that the mod needs, on as long as the mod is
    Feature { key: String, feature: String },
}

/// as Super Saiyan
fn usual_boost() -> u32 {
    100
}

fn usual_turns() -> u32 {
    3
}

fn usual_energy() -> u32 {
    5
}

/// a look for one character only
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookItem {
    file: Option<String>,
    #[serde(default)]
    parts: BTreeMap<String, String>,
}

fn new() -> Place {
    Place::New
}

/// also what the player chooses in mods.json for a part that can be either
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Replace,
    New,
}

#[derive(Serialize, Deserialize, Default)]
struct Order {
    format: u32,
    mods: Vec<Entry>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Entry {
    id: String,
    #[serde(default = "on")]
    enabled: bool,
    /// for parts that can be new or a replacement: {key: which}
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    place: BTreeMap<String, Place>,
}

fn on() -> bool {
    true
}

struct Package {
    path: PathBuf,
    id: String,
    title: String,
    version: [u32; 3],
    /// differs when anything in the zip does
    stamp: u32,
    files: Vec<CpkFile>,
    changes: Changes,
    /// key, name, the file
    avatars: Vec<(String, String, Arc<Zipped>)>,
    /// name and content
    textures: Vec<(String, Arc<Zipped>)>,
    features: Vec<String>,
    needs: Vec<Need>,
}

impl Package {
    fn parts_at<'a>(&'a self, place: Place, choices: &BTreeMap<String, Place>) -> Vec<&'a str> {
        let parts = self.changes.parts.iter().filter(|part| placed(part.place, &part.replace, choices.get(&part.key)) == place);
        parts.map(|part| part.key.as_str()).collect()
    }

    /// what the game gets from it: the same text, the same mod w/ the same choices
    fn state(&self, choices: &BTreeMap<String, Place>) -> String {
        format!("{} {:08x} {}", self.id, self.stamp, self.parts_at(Place::Replace, choices).join(" "))
    }

    /// the keys of what gets a number in slots.json that the save may hold
    fn new_things<'a>(&'a self, choices: &BTreeMap<String, Place>) -> Vec<&'a str> {
        let characters = self.changes.characters.iter().filter(|character| character.like.is_some()).map(|character| character.key.as_str());
        let fusions = self.changes.fusions.iter().map(|fusion| fusion.key.as_str());
        self.parts_at(Place::New, choices).into_iter().chain(characters).chain(fusions).collect()
    }

    /// what is missing of the mods it needs; find: the version of an installed mod, and whether it is on
    fn missing(&self, find: impl Fn(&str) -> Option<([u32; 3], bool)>) -> Vec<String> {
        let words = |need: &Need| {
            let oldest = need.version.as_deref().and_then(version);
            let (title, from) = (
                need.version.as_ref().map_or(need.name.clone(), |version| format!("{} {version}", need.name)),
                if need.source.is_empty() { String::new() } else { format!(" It is from {}", need.source) },
            );
            match find(&need.id) {
                None => Some(format!("needs {title}, which isn't installed.{from}")),
                Some((installed, _)) if oldest.is_some_and(|oldest| installed < oldest) => {
                    let [one, two, three] = installed;
                    Some(format!("needs {title} or newer, {one}.{two}.{three} is installed.{from}"))
                }
                Some((_, false)) => Some(format!("needs {title}, which is off.")),
                Some((_, true)) => None,
            }
        };
        self.needs.iter().filter_map(words).collect()
    }
}

/// the order the mods are used in: the player's, but the mods one needs come before it. Returns places in the list
fn turns(packages: &[&Package]) -> Vec<usize> {
    fn visit(index: usize, packages: &[&Package], seen: &mut [bool], turns: &mut Vec<usize>) {
        // seen before its needs are looked at, so two that need each other end too
        if std::mem::replace(&mut seen[index], true) {
            return;
        }
        for need in &packages[index].needs {
            if let Some(needed) = packages.iter().position(|other| other.id == need.id) {
                visit(needed, packages, seen, turns);
            }
        }
        turns.push(index);
    }
    let (mut seen, mut turns) = (vec![false; packages.len()], Vec::new());
    for index in 0..packages.len() {
        visit(index, packages, &mut seen, &mut turns);
    }
    turns
}

/// where a part goes: the player's choice, else the package's; only one that names a part of the game can replace it
fn placed(own: Place, replace: &Option<String>, choice: Option<&Place>) -> Place {
    if replace.is_some() {
        choice.copied().unwrap_or(own)
    } else {
        Place::New
    }
}

/// a file made here
struct Made(Vec<u8>);

impl FileData for Made {
    fn size(&self) -> u32 {
        self.0.len() as u32
    }

    fn read(&self, at: u64, out: &mut [u8]) {
        read_part(&self.0, at, out);
    }
}

fn read_part(content: &[u8], at: u64, out: &mut [u8]) {
    let start = (at as usize).min(content.len());
    let count = out.len().min(content.len() - start);
    out[..count].copy_from_slice(&content[start..start + count]);
    out[count..].fill(0);
}

/// a file in a zip
struct Zipped {
    /// the zip, for messages, and the file's name in it
    name: String,
    zip: Arc<Mutex<File>>,
    /// where its bytes are in the zip, and how many
    at: u64,
    packed: u64,
    size: u32,
    crc: u32,
    deflated: bool,
    /// unpacked, from the first time the game reads it
    content: OnceLock<Vec<u8>>,
}

impl Zipped {
    fn stored(&self) -> std::io::Result<Vec<u8>> {
        let mut bytes = vec![0; self.packed as usize];
        let mut zip = self.zip.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        zip.seek(SeekFrom::Start(self.at))?;
        zip.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn unpacked(&self) -> std::io::Result<Vec<u8>> {
        let bytes = self.stored()?;
        let content = if self.deflated {
            let mut content = Vec::with_capacity(self.size as usize);
            flate2::read::DeflateDecoder::new(&bytes[..]).take(self.size as u64 + 1).read_to_end(&mut content)?;
            content
        } else {
            bytes
        };
        let mut crc = flate2::Crc::new();
        crc.update(&content);
        if content.len() != self.size as usize || crc.sum() != self.crc {
            return Err(std::io::Error::other("it is damaged"));
        }
        Ok(content)
    }
}

impl FileData for Zipped {
    fn size(&self) -> u32 {
        self.size
    }

    fn read(&self, at: u64, out: &mut [u8]) {
        let content = self.content.get_or_init(|| {
            self.unpacked().unwrap_or_else(|error| {
                log::error!("mods: {} can't be read: {error}", self.name);
                Vec::new()
            })
        });
        read_part(content, at, out);
    }
}

/// mods/last_start.json: why the game left mods out when it last started, for the mod loader's window
#[derive(Serialize, Deserialize, Default)]
struct LastStart {
    format: u32,
    /// by the mod's id
    left_out: BTreeMap<String, LeftOut>,
}
#[derive(Serialize, Deserialize)]
struct LeftOut {
    /// Package::state at that start: the reason only counts for the same mod with the same choices
    state: String,
    reason: String,
}

impl LastStart {
    fn path(folder: &Path) -> PathBuf {
        folder.join("last_start.json")
    }

    /// empty when there is none or it can't be read, it only explains
    fn read(folder: &Path) -> LastStart {
        std::fs::read(Self::path(folder)).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
    }

    /// no file when nothing was left out
    fn write(&self, folder: &Path) {
        let path = Self::path(folder);
        let done = match self.left_out.is_empty() {
            true if !path.exists() => Ok(()),
            true => std::fs::remove_file(&path).map_err(|error| error.to_string()),
            false => parts::write_json(self, &path),
        };
        if let Err(error) = done {
            log::warn!("mods: {}: {error}", path.display());
        }
    }

    fn add(&mut self, package: &str, state: &str, reason: &str) {
        self.left_out.insert(package.to_string(), LeftOut { state: state.to_string(), reason: reason.to_string() });
    }

    fn reason(&self, package: &str, state: &str) -> Option<&str> {
        self.left_out.get(package).filter(|left| left.state == state).map(|left| left.reason.as_str())
    }
}

/// what the mods that are on change in the game's CPKs, one file per path, empty for other games
/// read_game: a file of the game's CPKs before the packages
pub fn load(data_dir: &Path, program_id: u64, read_game: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<CpkFile> {
    NEW_CHARACTERS.store(false, Ordering::Relaxed);
    shared_content::set_forms(Vec::new(), Vec::new(), &[]);
    shared_content::set_names(Default::default());
    set_learned_versions(Vec::new());
    if program_id != game() {
        return Vec::new();
    }
    let folder = data_dir.join("mods");
    let zips = zips(&folder);
    let order = order(&folder.join("mods.json"));
    let off: HashSet<&str> = order.mods.iter().filter(|entry| !entry.enabled).map(|entry| entry.id.as_str()).collect();

    // the highest version of each mod
    let mut packages: Vec<Package> = Vec::new();
    for zip in zips {
        let package = match read(&zip) {
            Ok(package) => package,
            Err(error) => {
                log::warn!("mods: {} is left out: {error}", zip.display());
                continue;
            }
        };
        match packages.iter_mut().find(|other| other.id == package.id) {
            Some(other) => {
                let (used, left) = if package.version > other.version { (&package, &*other) } else { (&*other, &package) };
                log::warn!("mods: {} is left out, {} is the same mod", left.path.display(), used.path.display());
                if package.version > other.version {
                    *other = package;
                }
            }
            None => packages.push(package),
        }
    }
    let place = |package: &Package| order.mods.iter().position(|entry| entry.id == package.id).unwrap_or(usize::MAX);
    packages.sort_by_key(place);

    packages.retain(|package| {
        let is_on = !off.contains(package.id.as_str());
        if !is_on {
            log::info!("mods: {} is off", package.title);
        }
        is_on
    });
    for package in &packages {
        let find = |id: &str| packages.iter().find(|other| other.id == id).map(|other| (other.version, true));
        for missing in package.missing(find) {
            log::warn!("mods: {} {missing}", package.title);
        }
    }
    let turns = turns(&packages.iter().collect::<Vec<_>>());
    let mut unsorted: Vec<Option<Package>> = packages.into_iter().map(Some).collect();
    let packages: Vec<Package> = turns.into_iter().filter_map(|index| unsorted[index].take()).collect();

    let none = BTreeMap::new();
    let choices = |id: &str| order.mods.iter().find(|entry| entry.id == id).map_or(&none, |entry| &entry.place);
    let features_off = features::off_in_game(data_dir, packages.iter().flat_map(|package| &package.features));
    features::apply(data_dir, &features_off);
    let mut states: Vec<String> = packages.iter().map(|package| package.state(choices(&package.id))).collect();
    let pictures = pictures::Album::new(data_dir, states.join("\n"));
    states.push(features::state(&features_off));
    session::begin(data_dir, &states);
    textures::unpack(data_dir, &packages);
    let mut new_things: Vec<String> = packages
        .iter()
        .map(|package| (package, package.new_things(choices(&package.id))))
        .filter(|(_, keys)| !keys.is_empty())
        .map(|(package, keys)| format!("{}: {}\n", package.id, keys.join(" ")))
        .collect();
    new_things.sort();
    if let Err(error) = back_up_save(data_dir, &new_things.concat()) {
        log::warn!("mods: other mods are used, but the save can't be copied before that: {error}");
    }

    let changes_tables = packages.iter().any(|package| !package.changes.is_empty());
    let mut tables = if changes_tables {
        tables(&packages, data_dir, pictures, read_game)
    } else {
        // no new characters: none to take a photo of
        pictures.finish();
        None
    };
    let mut files = Files::default();
    let mut last_start = LastStart { format: 1, ..LastStart::default() };
    let mut in_tables = Vec::new();
    let mut who_is_who = shared_content::Names::new();
    for package in packages {
        let state = package.state(choices(&package.id));
        let new_parts: HashSet<String> = package.parts_at(Place::New, choices(&package.id)).into_iter().map(str::to_owned).collect();
        let mut own = package.files;
        if !package.changes.is_empty() {
            let made = match &mut tables {
                Some(tables) => tables.apply(&package.id, &package.title, &package.needs, &package.changes, choices(&package.id), read_game),
                None => Err(format!("the game's {} can't be read", parts::ROOT)),
            };
            match made {
                Ok(made) => {
                    own.extend(made);
                    in_tables.push((package.id.clone(), state));
                    if package.changes.characters.iter().any(|character| character.replace.is_none()) {
                        NEW_CHARACTERS.store(true, Ordering::Relaxed);
                    }
                    if let Some(Ok(slots)) = tables.as_ref().map(|tables| &tables.slots) {
                        let [one, two, three] = package.version;
                        let is_new = |key: &str| package.changes.characters.iter().any(|character| character.replace.is_none() && character.key == key);
                        let name = |key: &str| format!("{} {one}.{two}.{three} {key}", package.id);
                        let parts = slots.parts.iter().filter(|slot| slot.owner == package.id && new_parts.contains(&slot.key));
                        // the tables and heroes hold the shown part's id
                        who_is_who.extend(parts.filter_map(|slot| Some((parts::part_id(&slot.part)? + parts::SHOWN, name(&slot.key)))));
                        let new = slots.characters.iter().filter(|slot| slot.owner == package.id && is_new(&slot.key));
                        who_is_who.extend(new.filter_map(|slot| Some((slot.number()?, name(&slot.key)))));
                    }
                }
                Err(error) => {
                    log::error!("mods: {} is left out: {error}", package.title);
                    last_start.add(&package.id, &state, &error);
                    continue;
                }
            }
        }
        log::info!("mods: {}, {} files, from {}", package.title, own.len(), package.path.display());
        for file in own {
            files.put(file, &package.title);
        }
    }
    // the port gives them on the title screen (runtime/scripts.rs, joins.step of the cheat library)
    features::set_join(tables.as_ref().map_or(&[][..], |tables| &tables.joins));
    features::set_join_needs(tables.as_ref().map_or(&[][..], |tables| &tables.made.join_needs));
    characters::set_names_of_mods(tables.as_ref().map_or_else(Default::default, |tables| tables.made.names.clone()));
    // who gets which transformation, for mods/battle_forms
    let forms = tables.as_ref().map_or_else(Vec::new, |tables| tables.made.forms.clone());
    features::set_forms(&forms);
    let moves = tables.as_ref().map_or_else(Vec::new, |tables| tables.made.moves.clone());
    features::set_moves(&moves);
    let learned = tables.as_ref().map_or_else(Vec::new, |tables| tables.made.learned.clone());
    features::set_learned(&learned);
    let needs = tables.as_ref().map_or_else(Vec::new, |tables| tables.made.needs.clone());
    features::set_needs(&needs);
    features::set_mixed(&tables.as_ref().map_or_else(Vec::new, |tables| tables.changed_move_fusions()));
    set_learned_versions(tables.as_ref().map_or_else(Vec::new, |tables| tables.made.versions.clone()));
    // others in a room compare both kinds the same way
    shared_content::set_forms(forms, [moves, learned].concat(), &needs);
    shared_content::set_names(who_is_who);
    match tables.map_or(Ok(Vec::new()), |tables| tables.finish()) {
        // whatever a package had for them is in there
        Ok(archives) => {
            for (path, content) in archives {
                files.put(CpkFile { path: path.into(), add: false, data: Arc::new(Made(content)) }, "the changed tables");
            }
        }
        Err(error) => {
            NEW_CHARACTERS.store(false, Ordering::Relaxed);
            features::set_forms(&[]);
            features::set_moves(&[]);
            features::set_learned(&[]);
            features::set_needs(&[]);
            features::set_mixed(&[]);
            features::set_join_needs(&[]);
            set_learned_versions(Vec::new());
            shared_content::set_forms(Vec::new(), Vec::new(), &[]);
            shared_content::set_names(Default::default());
            log::error!("mods: no parts, looks, rows, characters, fusions, transformations and moves, they can't be put together: {error}");
            for (package, state) in in_tables {
                last_start.add(&package, &state, &format!("the changes of all mods together can't be made: {error}"));
            }
        }
    }
    last_start.write(&folder);
    model_repair::repair(&mut files.list, read_game);
    files.list
}

/// one file per path, the last one put there
#[derive(Default)]
struct Files {
    list: Vec<CpkFile>,
    /// by the path in capitals: where it is in the list and whose it is
    owners: HashMap<String, (usize, String)>,
}

impl Files {
    fn put(&mut self, file: CpkFile, title: &str) {
        match self.owners.get_mut(&file.path.to_ascii_uppercase()) {
            Some((index, owner)) => {
                log::info!("mods: {} of {owner} is overridden by {title}", file.path);
                self.list[*index] = file;
                *owner = title.to_owned();
            }
            None => {
                self.owners.insert(file.path.to_ascii_uppercase(), (self.list.len(), title.to_owned()));
                self.list.push(file);
            }
        }
    }
}

/// the tables to change: those of the last package that replaces all of root.jarc (or system.jarc), else the game's
fn tables(
    packages: &[Package],
    data_dir: &Path,
    pictures: pictures::Album,
    read_game: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<Tables> {
    let archive = |path: &str| {
        let whole = packages.iter().flat_map(|package| &package.files).rfind(|file| file.path.eq_ignore_ascii_case(path));
        match whole {
            Some(file) => {
                let mut content = vec![0; file.data.size() as usize];
                file.data.read(0, &mut content);
                Some(character_limit::fitting(path, content))
            }
            None => read_game(path),
        }
    };
    let has_speakers = packages.iter().any(|package| !package.changes.characters.is_empty() || !package.changes.ship_lines.is_empty());
    let has_texts = has_speakers || packages.iter().any(|package| !package.changes.forms.is_empty() || !package.changes.moves.is_empty());
    let system = if has_texts { archive(parts::SYSTEM) } else { None };
    let mut tables = Tables::new(archive(parts::ROOT)?, system, data_dir, pictures);
    if has_texts {
        tables.loose_texts = characters::loose_texts(&archive);
    }
    let others = parts::OTHER_ROOTS.into_iter();
    tables.other_roots = others.filter_map(|(language, path)| Some((language, (path, archive(path)?)))).collect();
    if packages.iter().flat_map(|package| &package.changes.characters).any(|character| character.ways.in_field()) {
        tables.field = recruits::ARCHIVES.into_iter().filter_map(|path| Some((path, archive(path)?))).collect();
    }
    if has_speakers {
        tables.ship_archives = ship_lines::ARCHIVES.into_iter().filter_map(|path| Some((path, archive(path)?))).collect();
    }
    Some(tables)
}

/// copies the save and slots.json when the mods' new things (parts, characters, fusions) are others than at the last start:
/// the save may hold what is gone now, and what is new now will be in it
fn back_up_save(data_dir: &Path, new_things: &str) -> std::io::Result<()> {
    let backups = data_dir.join(BACKUPS);
    let last = backups.join(LAST_MODS);
    if std::fs::read_to_string(&last).unwrap_or_default() == new_things {
        return Ok(());
    }
    if let Some(folder) = copy_save(data_dir)? {
        log::info!("mods: other mods than last time, the save is copied to {}", folder.display());
    }
    std::fs::create_dir_all(&backups)?;
    std::fs::write(&last, new_things)
}

/// the save and slots.json into a new folder in save_backups; None when there is no save
fn copy_save(data_dir: &Path) -> std::io::Result<Option<PathBuf>> {
    let save = data_dir.join(format!("user/savedata/{:016X}", game()));
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&save) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).filter(|path| path.is_file()).collect(),
        Err(_) => Vec::new(),
    };
    if files.is_empty() {
        return Ok(None);
    }
    files.extend(Some(data_dir.join("slots.json")).filter(|path| path.is_file()));
    let date = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let names = (1u32..).map(|number| if number == 1 { date.clone() } else { format!("{date}_{number}") });
    let folder = names.map(|name| data_dir.join(BACKUPS).join(name)).find(|folder| !folder.exists()).unwrap();
    std::fs::create_dir_all(&folder)?;
    for file in &files {
        std::fs::copy(file, folder.join(file.file_name().unwrap_or_default()))?;
    }
    Ok(Some(folder))
}

/// the zips in a folder, by name
fn zips(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut zips: Vec<PathBuf> = entries.map(|entry| entry.path()).filter(|path| is_zip(path)).collect();
    zips.sort();
    zips
}

fn is_zip(path: &Path) -> bool {
    path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("zip")) && path.is_file()
}

fn order(path: &Path) -> Order {
    read_order(path).unwrap_or_else(|error| {
        log::warn!("mods: {error}, all mods are on");
        Order::default()
    })
}

/// empty when there is none yet
fn read_order(path: &Path) -> Result<Order, String> {
    let problem = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Order::default()),
        Err(error) => return Err(problem(&error)),
    };
    let order: Order = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| problem(&error))?;
    if order.format != FORMAT {
        return Err(format!("{} has format {}, this program reads {FORMAT}", path.display(), order.format));
    }
    Ok(order)
}

/// three whole numbers w/ dots
fn version(text: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = text.split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// what mod.json says, and its version
fn instructions(zip: &mut zip::ZipArchive<File>) -> Result<(Instructions, [u32; 3]), String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let mut json = String::new();
    zip.by_name("mod.json")
        .map_err(|_| "it has no mod.json, so it isn't a mod package".to_owned())?
        .take(MAX_INSTRUCTIONS)
        .read_to_string(&mut json)
        .map_err(|e| text(&e))?;
    let json = json.trim_start_matches('\u{feff}');
    // the format first: a newer one may have fields this doesn't know
    let format = serde_json::from_str::<serde_json::Value>(json).map_err(|e| format!("mod.json: {e}"))?["format"].as_u64();
    if format != Some(FORMAT as u64) {
        return Err(format!("mod.json's format is not {FORMAT}, it needs another version of this program"));
    }
    let instructions: Instructions = serde_json::from_str(json).map_err(|e| format!("mod.json: {e}"))?;
    let number = version(&instructions.version).ok_or("mod.json: the version is not three numbers with dots")?;
    if instructions.game != "2.2.0" {
        return Err(format!("it is for version {} of the game, only mods for 2.2.0 can be used", instructions.game));
    }
    Ok((instructions, number))
}

/// the zip crate's own words for a file that isn't a zip ("Could not find EOCD") tell a player nothing
fn open_zip(file: File) -> Result<zip::ZipArchive<File>, String> {
    zip::ZipArchive::new(file).map_err(|error| match error {
        zip::result::ZipError::InvalidArchive(_) => "it isn't a zip, or the zip is damaged".to_string(),
        error => error.to_string(),
    })
}

fn read(path: &Path) -> Result<Package, String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let mut zip = open_zip(File::open(path).map_err(|e| text(&e))?)?;
    let (instructions, number) = instructions(&mut zip)?;
    let mut stamp = flate2::Crc::new();
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(|e| text(&e))?;
        stamp.update(entry.name().map_err(|e| text(&e))?.as_bytes());
        stamp.update(&entry.crc32().to_le_bytes());
    }
    if let Some(need) = instructions.needs.iter().find(|need| need.version.as_deref().is_some_and(|text| version(text).is_none())) {
        return Err(format!("mod.json: the version of {} is not three numbers with dots", need.name));
    }
    // a second handle: the game reads from it as long as it runs
    let shared = Arc::new(Mutex::new(File::open(path).map_err(|e| text(&e))?));
    let mut zipped = |file: &str| -> Result<Arc<Zipped>, String> {
        let entry = zip.by_name(file).map_err(|error| format!("{file}: {error}"))?;
        let deflated = match entry.compression() {
            zip::CompressionMethod::Stored => false,
            zip::CompressionMethod::Deflated => true,
            other => return Err(format!("{file} is compressed with {other}, only Deflate is supported")),
        };
        if entry.size() > MAX_FILE || entry.compressed_size() > MAX_FILE {
            return Err(format!("{file} is too large"));
        }
        Ok(Arc::new(Zipped {
            name: format!("{} in {}", file, path.display()),
            zip: shared.clone(),
            at: entry.data_start().ok_or_else(|| format!("{file} can't be found in the zip"))?,
            packed: entry.compressed_size(),
            size: entry.size() as u32,
            crc: entry.crc32(),
            deflated,
            content: OnceLock::new(),
        }))
    };
    let look_file = |data: Arc<Zipped>| -> Result<Vec<u8>, String> {
        if data.size as usize != parts::LOOK_SIZE {
            return Err(format!("{} is not a look, it has {} bytes", data.name, data.size));
        }
        data.unpacked().map_err(|error| format!("{}: {error}", data.name))
    };
    let own_scene = |key: &str, file: Option<Arc<Zipped>>, sounds_of: Option<String>| -> Result<Option<OwnScene>, String> {
        let Some(data) = file else {
            return if sounds_of.is_none() { Ok(None) } else { Err(format!("{key}: \"sounds_of\" is for a \"scene\" of its own")) };
        };
        Ok(Some(OwnScene { file: data.unpacked().map_err(|error| format!("{}: {error}", data.name))?, sounds_of }))
    };
    let mut files = Vec::new();
    let mut changes = Changes::default();
    let (mut avatars, mut pictures, mut needed) = (Vec::new(), Vec::new(), Vec::new());
    let (mut paths, mut keys) = (HashSet::new(), HashSet::new());
    for item in instructions.items {
        let (Item::File { key, .. }
        | Item::Part { key, .. }
        | Item::Look { key, .. }
        | Item::Rows { key, .. }
        | Item::Character { key, .. }
        | Item::ShipLine { key, .. }
        | Item::ExFusion { key, .. }
        | Item::BattleFusion { key, .. }
        | Item::Transformation { key, .. }
        | Item::Move { key, .. }
        | Item::MoveFusion { key, .. }
        | Item::Avatar { key, .. }
        | Item::Texture { key, .. }
        | Item::Feature { key, .. }) = &item;
        if !keys.insert(key.clone()) {
            return Err(format!("{key} is in mod.json twice"));
        }
        match item {
            Item::File { path: target, file, place, .. } => {
                if !is_game_path(&target) {
                    return Err(format!("{target:?} is not a path in the game's files"));
                }
                if !paths.insert(target.to_ascii_uppercase()) {
                    return Err(format!("{target} is in mod.json twice"));
                }
                files.push(CpkFile { path: target, add: place == Place::New, data: zipped(&file)? });
            }
            Item::Part { key, kind, file, em, mm, name, fields, place, replace, creation } => {
                // told when it's installed, not only when the game starts
                if let Some(bad) = [&name, &replace].into_iter().flatten().find(|name| !parts::is_part_of(kind, name)) {
                    return Err(format!("{key}: {bad:?} is not the name of a {}", kind.name()));
                }
                if place == Place::Replace && replace.is_none() {
                    return Err(format!("{key}: it says nothing to replace"));
                }
                let mut content: Vec<(&'static str, Arc<dyn FileData>)> = Vec::new();
                content.push((if kind == Kind::Face { ".jtex" } else { ".jmdl" }, zipped(&file)?));
                for (ending, file) in [("_em.jtex", em), ("_mm.jtex", mm)] {
                    match file {
                        Some(_) if kind != Kind::Face => return Err(format!("{key}: only a face has em and mm")),
                        Some(file) => content.push((ending, zipped(&file)?)),
                        None => {}
                    }
                }
                let fields = match fields {
                    Some(text) => Some(hex(&text).ok_or_else(|| format!("{key}: fields must be {} hex digits", parts::PART_FIELDS * 2))?),
                    None => None,
                };
                changes.parts.push(Part { key, kind, files: content, name, fields, place, replace, creation });
            }
            Item::Look { key, character, file, parts } => {
                let file = file.map(|file| look_file(zipped(&file)?)).transpose()?;
                changes.looks.push(Look { key, character, file, parts });
            }
            Item::Rows { key, table, rows } => changes.rows.push(Rows { key, table, rows }),
            Item::Character {
                key, like, replace, name, full_name, description, icon, look, listed, fields, moves, join, needs, recruit, reward, appears, ship_line,
            } => {
                let ways = recruits::Ways { recruit, reward, appears };
                recruits::check(&key, &ways)?;
                let join = match join.as_deref() {
                    None => false,
                    Some(JOIN_AUTOMATIC) => true,
                    Some(other) => return Err(format!("{key}: \"join\" can only be \"{JOIN_AUTOMATIC}\", not {other:?}")),
                };
                if needs.is_some() && !join {
                    return Err(format!("{key}: \"needs\" are for a character with \"join\": \"{JOIN_AUTOMATIC}\", an EX fusion has \"conditions\""));
                }
                let needs = needs_of(&key, needs)?;
                if let Some(text) = &ship_line {
                    ship_lines::fit(text).map_err(|error| format!("{key}: {error}"))?;
                }
                let icon = match icon {
                    Some(file) => Some(zipped(&file)? as Arc<dyn FileData>),
                    None => None,
                };
                let look = match look {
                    Some(LookItem { file, parts }) => {
                        let file = file.map(|file| look_file(zipped(&file)?)).transpose()?;
                        Some(OwnLook { file, parts })
                    }
                    None => None,
                };
                #[rustfmt::skip]
                changes.characters.push(Character { key, like, replace, name, full_name, description, icon, look, listed, fields, moves, join, needs, ship_line, ways });
            }
            Item::ShipLine { key, character, text } => {
                ship_lines::fit(&text).map_err(|error| format!("{key}: {error}"))?;
                changes.ship_lines.push(ShipLine { key, character, text });
            }
            Item::ExFusion { key, result, first, second, skill, rank, energy, conditions } => {
                changes.fusions.push(Fusion { key, result, first, second, skill, rank, energy, conditions });
            }
            Item::BattleFusion { key, result, first, second, fusion_move, moves } => {
                changes.battle_fusions.push(BattleFusion { key, result, first, second, fusion_move, moves });
            }
            #[rustfmt::skip]
            Item::Transformation {
                key, name, description, label, boost, speed, turns, energy, hair, hair_color, hair_color_2, eyes, aura, glow, rainbow,
                gradient, part_changes, colors, aura_effect, scene, sounds_of, characters: learners, needs,
            } => changes.forms.push(Form {
                needs: needs_of(&key, needs)?,
                scene: own_scene(&key, scene.map(|file| zipped(&file)).transpose()?, sounds_of)?,
                key, name, description, label, boost, speed, turns, energy, hair, hair_color, hair_color_2, eyes, aura, glow, rainbow,
                gradient, part_changes, colors, aura_effect, learners,
            }),
            #[rustfmt::skip]
            Item::Move {
                key, like, replace, name, description, energy, power, effect, fields, scene, sounds_of, characters: learners, learned, chance, needs,
            } => {
                let needs = needs_of(&key, needs)?;
                let scene = own_scene(&key, scene.map(|file| zipped(&file)).transpose()?, sounds_of)?;
                changes.moves.push(Move { key, like, replace, name, description, energy, power, effect, fields, scene, learners, learned, chance, needs });
            }
            Item::MoveFusion { key, result, first, second } => changes.move_fusions.push(MoveFusion { key, result, first, second }),
            Item::Avatar { key, name, file } => {
                let avatar = zipped(&file)?;
                if avatar.size as usize != avatars::AVATAR_SIZE {
                    return Err(format!("{key} is not an avatar, it has {} bytes", avatar.size));
                }
                avatars.push((key, name, avatar));
            }
            Item::Texture { key, file } => {
                let name = textures::name_of(&file).ok_or_else(|| format!("{key}: {file:?} is not named like a texture (tex1_….png)"))?;
                if !paths.insert(name.to_ascii_uppercase()) {
                    return Err(format!("{name} is in mod.json twice"));
                }
                pictures.push((name.to_string(), zipped(&file)?));
            }
            Item::Feature { feature, .. } => {
                if features::title(&feature).is_none() {
                    return Err(format!("it needs {feature:?}, which this version of the port doesn't have"));
                }
                needed.push(feature);
            }
        }
    }
    let title = format!("{} {}", instructions.name, instructions.version);
    Ok(Package {
        path: path.to_owned(),
        id: instructions.id,
        title,
        version: number,
        stamp: stamp.sum(),
        files,
        changes,
        avatars,
        textures: pictures,
        features: needed,
        needs: instructions.needs,
    })
}

fn hex(text: &str) -> Option<[u8; parts::PART_FIELDS]> {
    if text.len() != parts::PART_FIELDS * 2 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; parts::PART_FIELDS];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

/// a plain relative path w/ the characters the game's own have
fn is_game_path(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
        && path.bytes().all(|byte| byte.is_ascii_graphic() && !b"\\:*?\"<>|".contains(&byte))
}

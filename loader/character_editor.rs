//! the character editor of the mod loader: makes and changes the characters and EX fusions in a mod package
//! a draft holds what each character ends up with; saved is only what differs from the character it is like (docs/mod-packages.md)
//! what there is to choose from (skills, voices, poses, parts, ...) is read from the game, named by its texts or by who has it
//! errors are sentences for the person using the window
//! put into Zakuro by fix_zakuro.py as a module of packages.rs, its page is runtime/character_page.rs

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value as Json};

use super::character_names::Character;
use super::character_preview::{Pose, Subject};
use super::characters::{BASE, BASE_ROW, LEARNS, LEARN_PAIRS, LEARN_ROW, UNUSED_FILLER};
use super::converter::{check_details, look_of_avatar, new_id, Details, LOOK_COLOURS};
use super::parts::{part_id, part_name, put_word, set_fields, word, Field, LOOK_SIZE};
pub use super::characters::MOST_MOVES;
use super::{jarc, messages};

/// fields of a base_param row that can be edited
pub const RANK: usize = 5;
pub const RACE: usize = 6;
const IS_FUSION: usize = 7;
pub const GENDER: usize = 8;
const BODY_CLASS: usize = 9;
/// the pose is two bytes: this and the one after it (SECOND_POSE)
const POSE: usize = 0xA;
const SECOND_POSE: usize = POSE + 1;
pub const TYPE: usize = 0xC;
/// goes w/ the rank in all of the game's rows
const BY_RANK: usize = 0xD;
const BASE_DESCRIPTION: usize = 0x1C;
pub const VOICE: usize = 0x20;
/// name, at level 1, at level 99; the luck is the same at all levels
pub const STRENGTH: [(&str, usize, Option<usize>); 5] = [
    ("Health", 0x24, Some(0x30)),
    ("Melee", 0x28, Some(0x34)),
    ("Ki blast", 0x2A, Some(0x36)),
    ("Defence", 0x2C, Some(0x38)),
    ("Luck", 0x2E, None),
];
pub const SKILLS: [usize; 3] = [0x40, 0x44, 0x48];
/// ex_skill_equip_param +0x10 = 1..5 (checked 2026-12-21)
const MOVE_RANKS: [&str; 5] = ["C", "B", "A", "S", "G"];
/// all of them, w/ their size
const FIELDS: [(usize, usize); 22] = [
    (RANK, 1),
    (RACE, 1),
    (IS_FUSION, 1),
    (GENDER, 1),
    (BODY_CLASS, 1),
    (POSE, 1),
    (SECOND_POSE, 1),
    (TYPE, 1),
    (BY_RANK, 1),
    (VOICE, 4),
    (0x24, 4),
    (0x28, 2),
    (0x2A, 2),
    (0x2C, 2),
    (0x2E, 2),
    (0x30, 4),
    (0x34, 2),
    (0x36, 2),
    (0x38, 2),
    (0x40, 4),
    (0x44, 4),
    (0x48, 4),
];

pub const RANKS: [&str; 5] = ["C", "B", "A", "S", "G"];
const RANK_VALUES: [u8; 5] = [50, 100, 150, 150, 200];
pub const RACES: [&str; 5] = ["Saiyan", "Earthling", "Offworlder", "Alien", "Namekian"];
pub const GENDERS: [&str; 2] = ["Male", "Female"];
pub const TYPES: [&str; 3] = ["Power", "Technique", "Speed"];

/// what the game's poses are called, by their value in either byte of the pose
/// the values 0-48 are the ones of the DBF Save Editor's SpecialPose list, checked against the game's characters (Tools\analysis\pose_body_survey.py)
pub const POSE_NAMES: [&str; 49] = [
    "Default", "Chiaotzu", "Goku SSB", "Goku SS4", "Future Trunks", "Android 17", "Jagamo", "Goten SS", "Vegeta SS4", "Demon King Piccolo",
    "Supreme Kai", "Dabura", "Gogeta SS4", "Vegeta SSB", "Kutz", "Bulla", "Marmad", "Hoycoli", "Garatz", "Leganon", "Goten", "Goku", "Goku SS",
    "Teen Gohan", "Kid Gohan", "Mibatz", "Goku (GT)", "Pan", "Vegito", "Gotenks", "Yamcha", "Tien", "Great Saiyaman 1", "Great Saiyaman 2",
    "Hercule", "Vegeta", "Nappa", "Captain Ginyu", "Guldo", "Jeice", "Burter", "Recoome", "Frieza", "Majin Buu: Good", "Majin Buu: Pure", "Arale",
    "Jaco", "Whis", "Towa",
];

/// the look's size byte of a character that has no look at all, in a build's second byte
const NO_LOOK_SIZE: u8 = 0xFF;
/// the last size: chara/param/tall has 22 rows (0xD8 bytes each) of how long the bones are, the game doesn't check the number
pub const MOST_SIZE: u32 = 21;
/// what a body class makes of the stance and motions; 1 is Majin Buu's and Dodoria's, 2 Broly's, 3 a Great Ape's
pub const BODY_CLASSES: [&str; 4] = ["Normal", "Fat", "Huge", "Giant"];
/// the first of BODY_NAMES, the one most characters have
const NORMAL_BUILD: u32 = 2 << 8;

/// body class (+9 of a row), the look's size (+0x114 of a look), and what the combination looks like
/// the names are guesses from who has them until pictures confirm them
const BODY_NAMES: [(u8, u8, &str); 22] = [
    (0, 2, "Normal"),
    (0, 3, "Tall"),
    (0, 0, "Short"),
    (0, 15, "Child"),
    (0, 9, "Big And Muscular"),
    (1, 4, "Fat"),
    (0, 16, "Tiny"),
    (0, 1, "Slim"),
    (1, 7, "Very Fat"),
    (2, 3, "Huge"),
    (0, 4, "Fat Bottom"),
    (0, 6, "Small Girl"),
    (0, 10, "Small Creature"),
    (1, 8, "Short And Wide"),
    (0, 11, "Big Boned"),
    (1, 14, "Core Day"),
    (0, 18, "Giant"),
    (1, 17, "Gorilla"),
    (0, 5, "Small"),
    (0, 8, "Stocky"),
    (0, 7, "Chumbawumba"),
    (0, NO_LOOK_SIZE, "No look"),
];

/// <data>/PICTURES_FOLDER: the photos the game takes for the loader (loader/pictures.rs, mods/character_pictures), <name>.rgba each
pub const PICTURES_FOLDER: &str = "character_pictures";
/// the character with another build, for its picture in the list; None: that build is no size to draw
pub fn with_build(subject: &Subject, build: u32) -> Option<Subject> {
    let (class, size) = (build as u8, (build >> 8) as u8);
    let mut other = subject.clone();
    other.body_class = class;
    *other.look.get_mut(LOOK_SIZE_AT)? = size;
    (size != NO_LOOK_SIZE).then_some(other)
}

/// the descriptor of a build (body class, the look's size above it), when the table has it
pub fn body_name(build: u32) -> Option<&'static str> {
    let (class, size) = (build as u8, (build >> 8) as u8);
    BODY_NAMES.iter().find(|(known_class, known_size, _)| *known_class == class && *known_size == size).map(|(_, _, name)| *name)
}

/// a look has race and gender again, and the size that goes w/ the body class
const LOOK_SIZE_AT: usize = 0x114;
const LOOK_GENDER: usize = 0x119;
const LOOK_RACE: usize = 0x11A;
/// 1: clothes show their other plain part, where they have two
const LOOK_OTHER_PARTS: usize = 0x11B;
const LOOK_PARTS: usize = 0xF8;
/// as a look's parts are called in mod.json, and for the player
pub const SLOTS: [(&str, &str); 7] =
    [("body", "Top"), ("leg", "Bottom"), ("head", "Head"), ("hair", "Hair"), ("face", "Face"), ("exfp", "EX bracelet"), ("item", "Item")];
const HEAD_SLOT: usize = 2;
const HAIR_SLOT: usize = 3;
const FACE_SLOT: usize = 4;
const ITEM_SLOT: usize = 6;
/// two poses a freeform fusion doesn't take over
const WHIS_POSE: u8 = 0x2F;
const TOWA_POSE: u8 = 0x30;
const NO_PART: u32 = u32::MAX;
/// SLOTS index of "exfp", and the part kind 6 = exfp (bits 0-3 of a part id) with file 0, variant 0, digit 0
pub const EX_BRACELET_SLOT: usize = 5;
const EX_BRACELET_KIND: u32 = 6;
pub const NONE: &str = "none";
/// in the order of LOOK_COLOURS
pub const COLOURS: [&str; 14] =
    ["Skin", "Gloves", "Hair", "Hair 2", "Top", "Top 2", "Bottom", "Bottom 2", "Boots", "Boots 2", "Tail", "Eyes", "Aura", "Aura 2"];

/// pairs that become one character: what the page can still show well, the game has room for more
pub const MOST_FUSIONS: usize = 50;
pub const MOST_CONDITIONS: usize = 6;
const FUSIONS: &str = "battle/pac/ex_fusion_chara_no_param.bin";
const FUSION_ROW: usize = 0x4C;
/// a row of chara/param/part_v*.bin
const SHOWN_ROW: usize = 0xF4;
/// in it: the first plain part it shows, and which of two fused characters' clothes or hair is taken, the higher one's
const SHOWN_PART: usize = 0x18;
const SHOWN_PRIORITY: usize = 0x50;
/// from a plain part's id to the one of its part_v* row
const SHOWN: u32 = 7;
/// what a new part of a mod gets (shown_row in parts.rs)
const USUAL_PRIORITY: u32 = 1;
/// a row of chara/param/part_head.bin: nothing of the hair is seen under it, and it comes with its own face
const HEAD_ROW: usize = 0x1C;
const HEAD_HIDES_HAIR: usize = 0x13;
const HEAD_HAS_FACE: usize = 0x14;

/// the free fusion's look (428610), by the race of the look: b a h i c
const VEST_LETTERS: [char; 5] = ['b', 'a', 'h', 'i', 'c'];
/// whose skin it gets: that of the race with the higher number, the first's when they are the same (5E0F88)
const SKIN_PRIORITY: [u8; 5] = [1, 0, 2, 3, 4];
/// the size it gets from the first one's (5E0F70): the odd ones become normal
const FUSED_SIZE: [u8; 22] = [0, 1, 2, 3, 2, 0, 6, 2, 2, 9, 2, 2, 12, 13, 2, 0, 0, 3, 3, 19, 20, 21];
/// LOOK_COLOURS that come from the second one: gloves, hair 2, top, bottom 2, boots, eyes. The skin has a rule of its own, the others are the first's
const SECONDS_COLOURS: [usize; 6] = [1, 3, 4, 7, 8, 11];

/// what a condition's value is
#[derive(Clone, Copy, PartialEq)]
pub enum Asks {
    Number,
    Character,
    Move,
    Title,
    History,
    Event,
}

/// in the game's order, from 1 on: in mod.json, for the player, the value
pub const CONDITIONS: [(&str, &str, Asks); 13] = [
    ("first_level", "The first one's level is at least", Asks::Number),
    ("second_level", "The second one's level is at least", Asks::Number),
    ("story_event", "The story is past", Asks::Event),
    ("sub_event", "The sub-event is done", Asks::Event),
    ("defeated", "You have defeated", Asks::Character),
    ("first_fused_with", "The first one has fused with", Asks::Character),
    ("second_fused_with", "The second one has fused with", Asks::Character),
    ("first_knows", "The first one knows", Asks::Move),
    ("second_knows", "The second one knows", Asks::Move),
    ("allies_over", "Your allies are more than", Asks::Number),
    ("title", "You have the title", Asks::Title),
    ("history_seen", "You have seen in the Dragon Ball History", Asks::History),
    ("has_ally", "You have the ally", Asks::Character),
];

/// something to choose, w/ what the game has for it
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub value: u32,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PartChoice {
    /// as mod.json has it
    pub part: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub id: u32,
    pub level: u32,
}

/// what the editor needs to know about the game
#[derive(Default)]
pub struct GameData {
    pub characters: Vec<Character>,
    rows: HashMap<u32, Vec<u8>>,
    descriptions: HashMap<u32, String>,
    learns: HashMap<u32, Vec<Move>>,
    pub skills: Vec<Named>,
    pub moves: Vec<Named>,
    /// the moves as a save has them (value = the low u16 of word +0 of an ex_skill_equip_param row), "Barrier (B)"
    pub save_moves: Vec<Named>,
    /// a move's +8 (the learn table's id) and its name
    move_group_names: HashMap<u32, String>,
    pub voices: Vec<Named>,
    /// a value of either byte of the pose: those of POSE_NAMES first, then the others that characters have
    pub poses: Vec<Named>,
    /// body class, the look's size above it; "Normal" first, then the most used
    pub builds: Vec<Named>,
    /// in the order of SLOTS
    pub parts: [Vec<PartChoice>; 7],
    pub fusion_skills: Vec<Named>,
    /// what conditions of the game's fusions ask for
    asked: HashMap<usize, Vec<Named>>,
    /// the energy most fusions of a rank take
    energy: [[u16; 5]; 5],
    /// the game's EX fusions by the character they make, ready to be another character's
    ex_fusions: HashMap<u32, Vec<Fusion>>,
    /// the created hero's EX fusion with a character, by that character
    hero_fusions: HashMap<u32, Fusion>,
    /// a voice (base_param +0x20) and its file in sound/, without the .awb
    voice_files: HashMap<u32, String>,
    /// a part_v* id: its priority in a fusion
    part_priorities: HashMap<u32, u32>,
    /// a plain or part_v* head: does it hide the hair, does it come with a face?
    heads: HashMap<u32, (bool, bool)>,
    /// a model's name in lower case (hair_257a): the characters that wear it, from add_wearer
    model_wearers: HashMap<String, Vec<u32>>,
}

/// The game has one bracelet per gender and body letter (part_vexfp.bin: exfp_00_a0_m_a..h_0, exfp_00_a0_f_a/c_0, besides
/// f_a_1 and exfp_01); the letter is the one of the top (look +0xF8), as model shapes go (a standard, c Namekian, d Frieza race...).
/// A letter the table lacks gets letter a of that gender. The gender given counts when there is no top
fn fitting_bracelet(top: Option<u32>, gender: u32, known: impl Fn(u32) -> bool) -> u32 {
    // part id bits: 21-22 m/f, 23-26 letter a-i
    let gender = top.map_or(gender & 3, |id| id >> 21 & 3);
    let letter = top.map_or(0, |id| id >> 23 & 15);
    let bracelet = |letter: u32| EX_BRACELET_KIND | gender << 21 | letter << 23;
    if known(bracelet(letter)) { bracelet(letter) } else { bracelet(0) }
}

/// "Goku, Vegeta and 12 more"
fn users(names: &[&str]) -> String {
    const SHOWN: usize = 3;
    let mut seen = HashSet::new();
    let names: Vec<&str> = names.iter().copied().filter(|name| seen.insert(*name)).collect();
    match names.len() {
        0 => "nobody".into(),
        count if count > SHOWN => format!("{} and {} more", names[..SHOWN].join(", "), count - SHOWN),
        _ => names.join(", "),
    }
}

/// values w/ who has them, those of the first characters of the list first
fn grouped<'a>(having: impl Iterator<Item = (u32, &'a str)>) -> Vec<(u32, Vec<&'a str>)> {
    let (mut order, mut names) = (Vec::new(), HashMap::<u32, Vec<&str>>::new());
    for (value, name) in having {
        let same = names.entry(value).or_default();
        if same.is_empty() {
            order.push(value);
        }
        same.push(name);
    }
    order.into_iter().map(|value| (value, names.remove(&value).unwrap_or_default())).collect()
}

/// values by who has them
fn by_user<'a>(having: impl Iterator<Item = (u32, &'a str)>) -> Vec<Named> {
    grouped(having).into_iter().map(|(value, names)| Named { value, name: users(&names) }).collect()
}

/// every pose of POSE_NAMES, then the other values the characters have; having: (value of a pose byte, who has it)
fn named_poses<'a>(having: impl Iterator<Item = (u32, &'a str)>) -> Vec<Named> {
    let having: Vec<(u32, &str)> = having.collect();
    let known = POSE_NAMES.iter().enumerate().map(|(value, name)| Named { value: value as u32, name: name.to_string() });
    let others = grouped(having.into_iter().filter(|(value, _)| *value as usize >= POSE_NAMES.len()));
    known.chain(others.into_iter().map(|(value, names)| Named { value, name: format!("Pose {value} ({})", names[0]) })).collect()
}

/// builds by what they look like, the common one first and then by how many characters have it; those the table doesn't know by who has them
fn named_builds<'a>(having: impl Iterator<Item = (u32, &'a str)>) -> Vec<Named> {
    let mut builds = grouped(having);
    // stable, so those w/ as many characters stay in the order of the list
    builds.sort_by_key(|(value, names)| (*value != NORMAL_BUILD, std::cmp::Reverse(names.len())));
    let name = |value: u32, names: &[&str]| match body_name(value) {
        Some(body) => format!("{body}  (e.g. {})", names[0]),
        None => users(names),
    };
    builds.into_iter().map(|(value, names)| Named { value, name: name(value, &names) }).collect()
}

fn half(row: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([row[at], row[at + 1]])
}

impl GameData {
    /// root: the game's pac/root.jarc, texts: its file of texts (characters::main_texts); characters: as character_names read them
    pub fn read(root: &[u8], texts: &[u8], characters: Vec<Character>) -> Result<GameData, String> {
        let table = |path: &str| jarc::find(root, path)?.ok_or_else(|| format!("the game has no {path}"));
        let texts = messages::readable(texts)?;
        let text = |id: u32| texts.get(&id).map(|text| text.trim().replace('\n', " ")).filter(|text| !text.is_empty());
        let rows: HashMap<u32, Vec<u8>> = table(BASE)?.chunks_exact(BASE_ROW).map(|row| (word(row, 0), row.to_vec())).collect();
        let descriptions = rows.iter().filter_map(|(id, row)| Some((*id, texts.get(&word(row, BASE_DESCRIPTION))?.clone()))).collect();

        let moves_of = |row: &[u8]| -> Vec<Move> {
            let pairs = row[LEARN_PAIRS..].chunks_exact(8).map(|pair| Move { id: word(pair, 0), level: word(pair, 4) });
            pairs.filter(|learned| learned.id != 0).collect()
        };
        let learns: HashMap<u32, Vec<Move>> = table(LEARNS)?.chunks_exact(LEARN_ROW).map(|row| (word(row, 0), moves_of(row))).collect();

        // a move has a row for each way it looks, +8 is the same in those, +C their name
        let mut move_names: HashMap<u32, BTreeMap<String, usize>> = HashMap::new();
        for row in table("battle/pac/ex_skill_equip_param.bin")?.chunks_exact(0x3C) {
            if let Some(name) = text(word(row, 0xC)) {
                *move_names.entry(word(row, 8)).or_default().entry(name).or_default() += 1;
            }
        }
        let move_name = |id: u32| move_names.get(&id)?.iter().max_by_key(|(_, count)| **count).map(|(name, _)| name.clone());
        let move_group_names: HashMap<u32, String> = move_names.keys().filter_map(|id| Some((*id, move_name(*id)?))).collect();
        // the moves of a save: word +0 of a row is the id (not always the row's number), +0xC the name, +0x10 the rank 1..5 = C B A S G
        // (checked 2026-12-21: rows 0x0F-0x12 are "Barrier" of ranks 1, 2, 2, 2)
        let mut save_moves: Vec<Named> = Vec::new();
        for row in table("battle/pac/ex_skill_equip_param.bin")?.chunks_exact(0x3C) {
            let Some(name) = text(word(row, 0xC)) else { continue };
            let rank = (word(row, 0x10) as usize).checked_sub(1).and_then(|rank| MOVE_RANKS.get(rank));
            let name = rank.map_or(name.clone(), |rank| format!("{name} ({rank})"));
            save_moves.push(Named { value: half(row, 0) as u32, name });
        }
        save_moves.sort_by(|one, other| one.name.cmp(&other.name));
        let mut seen_save_moves = HashSet::new();
        save_moves.retain(|one| seen_save_moves.insert(one.value));
        let named_moves = |ids: BTreeSet<u32>| {
            let mut named: Vec<Named> = ids.into_iter().filter_map(|value| Some(Named { value, name: move_name(value)? })).collect();
            named.sort_by(|one, other| one.name.cmp(&other.name));
            named
        };
        // +4 the id, +8 the name
        let skill = |row: &[u8]| Some(Named { value: word(row, 4), name: text(word(row, 8))? }).filter(|skill| skill.value != 0);
        let mut skills: Vec<Named> = table("battle/pac/skill_param.bin")?.chunks_exact(0x40).filter_map(skill).collect();
        skills.sort_by(|one, other| one.name.cmp(&other.name));

        let listed: Vec<(&Character, &Vec<u8>)> = characters.iter().filter_map(|one| Some((one, rows.get(&one.id)?))).collect();
        let mut voices = by_user(listed.iter().map(|(one, row)| (word(row, VOICE), one.name.as_str())));
        // Goku has a voice per form (vce_gku_nml, _n1s, _god...): the users' Character List numbers tell those apart
        let mut numbers: HashMap<u32, Vec<u16>> = HashMap::new();
        for (one, row) in &listed {
            if let Some(number) = one.number {
                numbers.entry(word(row, VOICE)).or_default().push(number);
            }
        }
        let mut name_count: HashMap<String, usize> = HashMap::new();
        for voice in &voices {
            *name_count.entry(voice.name.clone()).or_default() += 1;
        }
        for voice in &mut voices {
            if let (true, Some(list)) = (name_count[&voice.name] > 1, numbers.get(&voice.value)) {
                let shown: Vec<String> = list.iter().take(3).map(|number| number.to_string()).collect();
                let more = if list.len() > 3 { ", ..." } else { "" };
                voice.name = format!("{} (No. {}{more})", voice.name, shown.join(", "));
            }
        }
        let either_pose = listed.iter().flat_map(|(one, row)| [row[POSE], row[SECOND_POSE]].map(|pose| (pose as u32, one.name.as_str())));
        let poses = named_poses(either_pose);
        let build = |one: &Character, row: &[u8]| row[BODY_CLASS] as u32 | (*one.look_file.get(LOOK_SIZE_AT).unwrap_or(&NO_LOOK_SIZE) as u32) << 8;
        let builds = named_builds(listed.iter().map(|(one, row)| (build(one, row), one.name.as_str())));
        let voice_files = voice_files(jarc::find(root, VOICE_TABLE).ok().flatten().unwrap_or_default());

        let parts = std::array::from_fn(|slot| {
            let with_look = characters.iter().filter(|one| one.look_file.len() == LOOK_SIZE);
            let mut worn = by_user(with_look.map(|one| (word(&one.look_file, LOOK_PARTS + slot * 4), one.name.as_str())));
            if let Ok(Some(table)) = jarc::find(root, &format!("chara/param/part_v{}.bin", SLOTS[slot].0)) {
                let known: HashSet<u32> = worn.iter().map(|part| part.value).collect();
                let others = table.chunks_exact(SHOWN_ROW).map(|row| word(row, 0)).filter(|id| *id != 0 && !known.contains(id));
                worn.extend(others.map(|value| Named { value, name: "nobody".into() }));
            }
            let worn = worn.into_iter().filter(|part| part.value != NO_PART);
            worn.map(|part| PartChoice { name: format!("{}  ({})", part_text(part.value), part.name), part: part_text(part.value) }).collect()
        });

        let fusions = table(FUSIONS)?;
        let fusion_rows = || fusions.chunks_exact(FUSION_ROW);
        let mut asked: HashMap<usize, Vec<Named>> = HashMap::new();
        for (index, (_, _, asks)) in CONDITIONS.iter().enumerate() {
            let conditions = fusion_rows().flat_map(|row| row[0x1C..].chunks_exact(8));
            let values: BTreeSet<u32> = conditions.filter(|pair| word(pair, 0) as usize == index + 1).map(|pair| word(pair, 4)).collect();
            let name = |(at, value): (usize, u32)| {
                let name = match asks {
                    Asks::Event => format!("Event {} of those the game's fusions ask for", at + 1),
                    _ => text(value).unwrap_or_else(|| format!("{value:08X}")),
                };
                Named { value, name }
            };
            if matches!(asks, Asks::Title | Asks::History | Asks::Event) {
                asked.insert(index, values.into_iter().enumerate().map(name).collect());
            }
        }
        let mut energy = [[0; 5]; 5];
        for (rank, usual) in energy.iter_mut().enumerate() {
            let mut counts: BTreeMap<[u16; 5], usize> = BTreeMap::new();
            // the hero's, w/ result 0, are all the same
            for row in fusion_rows().filter(|row| half(row, 0x1A) as usize == rank && word(row, 0) != 0) {
                *counts.entry(std::array::from_fn(|at| half(row, 0x10 + at * 2))).or_default() += 1;
            }
            *usual = counts.into_iter().max_by_key(|(_, count)| *count).map_or([0; 5], |(energy, _)| energy);
        }
        let fusion_skills = named_moves(fusion_rows().map(|row| word(row, 0xC)).collect());
        let moves = named_moves(learns.values().flatten().map(|learned| learned.id).collect());
        let ex_fusions = game_fusions(fusion_rows());
        let hero_fusions = game_hero_fusions(fusion_rows());
        let (mut part_priorities, mut heads) = (HashMap::new(), HashMap::new());
        if let Ok(Some(table)) = jarc::find(root, "chara/param/part_head.bin") {
            heads.extend(table.chunks_exact(HEAD_ROW).map(|row| (word(row, 0), (row[HEAD_HIDES_HAIR] != 0, row[HEAD_HAS_FACE] != 0))));
        }
        for (kind, _) in SLOTS {
            let Ok(Some(table)) = jarc::find(root, &format!("chara/param/part_v{kind}.bin")) else { continue };
            for row in table.chunks_exact(SHOWN_ROW) {
                part_priorities.insert(word(row, 0), word(row, SHOWN_PRIORITY));
                if let Some(head) = heads.get(&word(row, SHOWN_PART)).copied().filter(|_| kind == "head") {
                    heads.insert(word(row, 0), head);
                }
            }
        }
        Ok(GameData { part_priorities, heads, rows, descriptions, learns, skills, moves, save_moves, move_group_names, voices, poses, builds, parts, fusion_skills, asked, energy, ex_fusions, hero_fusions, voice_files, characters, model_wearers: HashMap::new() })
    }

    /// the file in sound/ (without .awb) that has the lines of a voice of the picker
    pub fn voice_file(&self, voice: u32) -> Option<&str> {
        self.voice_files.get(&voice).map(String::as_str)
    }

    pub fn character(&self, id: u32) -> Option<&Character> {
        self.characters.iter().find(|one| one.id == id)
    }

    /// the passive skills of a character (base_param words at SKILLS), by name; 0 = none
    pub fn character_skills(&self, id: u32) -> Vec<String> {
        let Some(row) = self.rows.get(&id) else { return Vec::new() };
        let skill_ids = SKILLS.iter().map(|at| word(row, *at)).filter(|skill| *skill != 0);
        skill_ids.map(|skill| self.skills.iter().find(|named| named.value == skill).map_or_else(|| format!("#{skill:X}"), |named| named.name.clone())).collect()
    }

    /// what a character learns: (level, move name), in the learn table's order
    pub fn learn_list(&self, id: u32) -> Vec<(u32, String)> {
        let Some(learned) = self.learns.get(&id) else { return Vec::new() };
        let name = |learned: &Move| self.move_group_names.get(&learned.id).cloned().unwrap_or_else(|| format!("#{:X}", learned.id));
        learned.iter().map(|learned| (learned.level, name(learned))).collect()
    }

    /// the EX fusions that make this character, "first + second"
    pub fn fusions_of(&self, id: u32) -> Vec<String> {
        let name = |text: &str| {
            let id = u32::from_str_radix(text.trim_start_matches("0x"), 16).ok();
            id.and_then(|id| self.character(id)).map_or_else(|| text.to_owned(), |one| one.name.clone())
        };
        let fusions = self.ex_fusions.get(&id).map(Vec::as_slice).unwrap_or_default();
        fusions.iter().map(|fusion| format!("{} + {}", name(&fusion.first), name(&fusion.second))).collect()
    }

    /// whom two characters of the game become, in either order
    pub fn fusion_of_two(&self, first: &str, second: &str) -> Option<u32> {
        let is_it = |pair: &Fusion| (pair.first == first && pair.second == second) || (pair.first == second && pair.second == first);
        self.ex_fusions.iter().find(|(_, pairs)| pairs.iter().any(is_it)).map(|(result, _)| *result)
    }

    /// the EX bracelet that fits a top, both as part ids
    pub fn bracelet_for(&self, top: u32, gender: u32) -> u32 {
        fitting_bracelet(Some(top).filter(|top| *top != u32::MAX), gender, |id| {
            self.parts[EX_BRACELET_SLOT].iter().any(|choice| part_id(&choice.part) == Some(id))
        })
    }

    /// the parts a save's look can have, in the save's order (top, bottom, head, hair, EX bracelet, face), value = the part id.
    /// The save's order has the EX bracelet before the face, SLOTS the other way round (save-editor-pass2-plan.md)
    pub fn look_part_choices(&self) -> [Vec<Named>; 6] {
        const SAVE_ORDER: [usize; 6] = [0, 1, 2, 3, EX_BRACELET_SLOT, 4];
        std::array::from_fn(|at| {
            let choices = self.parts[SAVE_ORDER[at]].iter();
            choices.filter_map(|choice| Some(Named { value: part_id(&choice.part)?, name: choice.name.clone() })).collect()
        })
    }

    /// the Character List description
    pub fn description(&self, id: u32) -> Option<&str> {
        self.descriptions.get(&id).map(String::as_str)
    }

    /// a model (a part's name like hair_257a) is worn by that character; converter::read_game tells
    pub fn add_wearer(&mut self, model: &str, id: u32) {
        let wearers = self.model_wearers.entry(model.to_ascii_lowercase()).or_default();
        if !wearers.contains(&id) {
            wearers.push(id);
        }
    }

    /// who wears a model, by its file's name (hair_257a, or face_126a of face_126a.jtex)
    pub fn wearers_of_model(&self, model: &str) -> impl Iterator<Item = &Character> {
        let ids = self.model_wearers.get(&model.to_ascii_lowercase()).cloned().unwrap_or_default();
        ids.into_iter().filter_map(|id| self.character(id))
    }

    /// who has a look, by its name like 074a
    pub fn wearers_of_look<'a>(&'a self, look: &'a str) -> impl Iterator<Item = &'a Character> {
        self.characters.iter().filter(move |one| one.look.eq_ignore_ascii_case(look))
    }

    /// what a condition can ask for, empty for numbers and characters
    /// which of two fused characters' parts is taken: the one with the higher number. part: as mod.json has it
    fn part_priority(&self, part: &str) -> u32 {
        if part == NONE {
            return 0;
        }
        let id = part_id(part).or_else(|| u32::from_str_radix(part.strip_prefix("0x")?, 16).ok());
        // the loader gives a character the part_v* row of a plain part (show_parts)
        let id = id.map(|id| if id & 15 < 8 { id + SHOWN } else { id });
        id.and_then(|id| self.part_priorities.get(&id).copied()).unwrap_or(USUAL_PRIORITY)
    }

    fn head(&self, part: &str) -> (bool, bool) {
        part_id(part).and_then(|id| self.heads.get(&id).copied()).unwrap_or_default()
    }

    pub fn choices(&self, condition: usize) -> &[Named] {
        match CONDITIONS[condition].2 {
            Asks::Move => &self.moves,
            _ => self.asked.get(&condition).map_or(&[], Vec::as_slice),
        }
    }
}

/// chara/param/chara_voice_param.bin: a row (VOICE_ROW bytes) has the voice at +0, its file's name at +4
/// (checked on the 2.2.0 table: 169 rows, the voice of all but one of base_param's equals a row's)
const VOICE_TABLE: &str = "chara/param/chara_voice_param.bin";
const VOICE_ROW: usize = 0x19C;
const VOICE_NAME_AT: usize = 4;
/// the room the name has in a row, it ends w/ a 0
const VOICE_NAME_SIZE: usize = 0x20;

/// voice -> the name of its file, from the table's bytes
fn voice_files(table: &[u8]) -> HashMap<u32, String> {
    let name = |row: &[u8]| {
        let bytes = &row[VOICE_NAME_AT..VOICE_NAME_AT + VOICE_NAME_SIZE];
        let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).into_owned()
    };
    let rows = table.chunks_exact(VOICE_ROW).map(|row| (word(row, 0), name(row)));
    rows.filter(|(voice, name)| *voice != 0 && !name.is_empty()).collect()
}

/// the game's EX fusions (rows of FUSIONS) by the character they make; the dead rows that only keep a place aren't any
fn game_fusions<'a>(rows: impl Iterator<Item = &'a [u8]>) -> HashMap<u32, Vec<Fusion>> {
    let mut by_result: HashMap<u32, Vec<Fusion>> = HashMap::new();
    for row in rows {
        let (result, first, second) = (word(row, 0), word(row, 4), word(row, 8));
        if result == 0 || [first, second].contains(&UNUSED_FILLER) || [first, second].contains(&0) {
            continue;
        }
        by_result.entry(result).or_default().push(game_fusion(row));
    }
    by_result
}

/// those of the created hero, who is the first and the result, by the other one
fn game_hero_fusions<'a>(rows: impl Iterator<Item = &'a [u8]>) -> HashMap<u32, Fusion> {
    let of_hero = rows.filter(|row| (word(row, 0), word(row, 4)) == (0, 0) && ![0, UNUSED_FILLER].contains(&word(row, 8)));
    of_hero.map(|row| (word(row, 8), game_fusion(row))).collect()
}

fn game_fusion(row: &[u8]) -> Fusion {
    let energy: [u16; 5] = std::array::from_fn(|at| half(row, 0x10 + at * 2));
    // the list of conditions ends w/ the first that has no kind
    let kinds = row[0x1C..].chunks_exact(8).take_while(|pair| word(pair, 0) != 0);
    let conditions = kinds.filter_map(|pair| {
        let kind = (word(pair, 0) as usize).checked_sub(1).filter(|kind| *kind < CONDITIONS.len())?;
        Some(Condition { kind, value: text_of(&json!(word(pair, 4)), CONDITIONS[kind].2) })
    });
    Fusion {
        key: String::new(),
        first: character_text(word(row, 4)),
        second: character_text(word(row, 8)),
        skill: Some(word(row, 0xC)),
        energy: Some(energy),
        conditions: conditions.collect(),
    }
}

/// a part as mod.json has it
fn part_text(id: u32) -> String {
    let name = part_name(id);
    match id {
        NO_PART => NONE.into(),
        _ if part_id(&name) == Some(id) => name,
        _ => format!("0x{id:X}"),
    }
}

/// a mod that is installed, whose characters and parts others can use
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Other {
    pub id: String,
    pub name: String,
    pub source: String,
    /// the installed version, as its mod.json has it
    pub version: String,
    /// key and name, of the new characters
    pub characters: Vec<(String, String)>,
    /// the game's characters it changes: the id as mod.json has it, and the name the mod gives (empty: the game's own)
    pub replaced: Vec<(String, String)>,
    /// which kind (the first name of a slot) and key
    pub parts: Vec<(String, String)>,
    /// the game's looks it changes, like 074a (a "look" item: a game's character gets other parts)
    pub looks: Vec<String>,
    /// the game's model files under chara/ it replaces, by name like hair_257a: those who wear them look different
    pub models: Vec<String>,
}

impl Other {
    /// the Characters page lists only mods that have a whole character, new or changed
    pub fn has_characters(&self) -> bool {
        !self.characters.is_empty() || !self.replaced.is_empty()
    }

    /// does it change how a game's character looks, w/o a character of its own (Cellin, Android 21 Transformed)?
    pub fn changes_looks(&self) -> bool {
        !self.looks.is_empty() || !self.models.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    /// in CONDITIONS
    pub kind: usize,
    /// a number, 0x..., @key or @mod/key
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fusion {
    /// of its item; empty as long as it has none
    pub key: String,
    /// 0x..., @key or @mod/key, empty as long as nobody was chosen
    pub first: String,
    pub second: String,
    /// None: as a fusion of the game that ends in a similar character
    pub skill: Option<u32>,
    /// red, blue, purple, yellow, green
    pub energy: Option<[u16; 5]>,
    /// none: whatever level the first one has
    pub conditions: Vec<Condition>,
}

/// a character of the package, as it will be
#[derive(Clone, Debug)]
pub struct Edited {
    pub key: String,
    /// who it starts as, or is
    pub like: u32,
    /// it changes one of the game's
    pub is_change: bool,
    pub name: String,
    pub full_name: String,
    pub description: String,
    pub listed: bool,
    /// is it in the party as soon as the game starts, and not only in the Character List? ("join": "automatic" in mod.json)
    pub join_automatic: bool,
    /// on the ship; empty: as the character it is like
    pub ship_line: String,
    row: Vec<u8>,
    look: Vec<u8>,
    /// slot: part, where they differ from the look
    parts: BTreeMap<String, String>,
    pub moves: Vec<Move>,
    /// the result of these is this character
    pub fusions: Vec<Fusion>,
    /// the created hero's EX fusion with this character. None: the one the loader gives every new character, which needs nothing
    pub with_hero: Option<Fusion>,
    /// the look's file in the package, and what was in it
    look_file: Option<(String, Vec<u8>)>,
    icon: Option<String>,
    /// fields the editor doesn't know
    kept: Vec<Json>,
    /// what the editor filled in by itself (filled), to tell whether the person has changed anything since
    untouched: Option<String>,
}

fn size_of(at: usize) -> usize {
    FIELDS.iter().find(|(field, _)| *field == at).map_or(1, |(_, size)| *size)
}

impl Edited {
    pub fn new(game: &GameData, like: u32, key: String, name: String) -> Result<Edited, String> {
        let (Some(character), Some(row)) = (game.character(like), game.rows.get(&like)) else {
            return Err(format!("The game has no character 0x{like:X} to start from."));
        };
        if character.look_file.len() != LOOK_SIZE {
            return Err(format!("{} has no look to start from.", character.name));
        }
        Ok(Edited {
            key,
            like,
            is_change: false,
            name,
            full_name: String::new(),
            description: game.descriptions.get(&like).cloned().unwrap_or_default(),
            listed: true,
            join_automatic: false,
            ship_line: String::new(),
            row: row.clone(),
            look: character.look_file.clone(),
            parts: BTreeMap::new(),
            moves: game.learns.get(&like).cloned().unwrap_or_default(),
            fusions: Vec::new(),
            with_hero: None,
            look_file: None,
            icon: None,
            kept: Vec::new(),
            untouched: None,
        })
    }

    /// what a freeform fusion fills in
    fn filled(&self) -> String {
        format!("{:?}|{:?}|{:?}|{:?}", &self.row[..IS_FUSION], &self.row[IS_FUSION + 1..], (&self.look, &self.parts), self.moves)
    }

    /// is everything still as the editor filled it in?
    pub fn is_untouched(&self) -> bool {
        self.untouched.as_ref().is_some_and(|before| *before == self.filled())
    }

    /// Values, look and moves of the game's freeform fusion of these two (Notes: 42835C the values, 428610 the look). Two things are as in
    /// the game's EX fusions instead: the rank is one above the better one's (651 of 731, freeform it is by chance), and the moves are
    /// those both learn. Name, texts, fusions and requirements stay
    pub fn fuse(&mut self, game: &GameData, first: &Edited, second: &Edited) {
        let fused = self.row[IS_FUSION];
        // the first one's: race, gender, body, poses, type, voice, skills
        for (at, size) in FIELDS {
            self.row[at..at + size].copy_from_slice(&first.row[at..at + size]);
        }
        self.row[IS_FUSION] = fused;
        for at in STRENGTH.iter().flat_map(|(_, low, high)| [Some(*low), *high]).flatten() {
            self.set(at, ((first.get(at) as u64 + second.get(at) as u64) / 2) as u32);
        }
        if [WHIS_POSE, TOWA_POSE].contains(&self.row[POSE]) {
            self.row[POSE] = 0;
        }
        self.set(RANK, (first.get(RANK).max(second.get(RANK)) + 1).min(RANKS.len() as u32 - 1));

        self.look.clone_from(&first.look);
        self.parts.clear();
        let gender = Some(first.look[LOOK_GENDER]).filter(|gender| *gender < 2).unwrap_or(0);
        let race = (first.look[LOOK_RACE] as usize).min(VEST_LETTERS.len() - 1);
        self.look[LOOK_GENDER] = gender;
        self.look[LOOK_OTHER_PARTS] = 1;        // the last thing 428610 writes; it changes 44 tops and 22 bottoms
        self.look[LOOK_SIZE_AT] = FUSED_SIZE.get(first.look[LOOK_SIZE_AT] as usize).copied().unwrap_or(first.look[LOOK_SIZE_AT]);
        // clothes with a name go before the Metamoran vest, which is for two without
        let sex = if gender == 0 { 'm' } else { 'f' };
        let vest_letter = if gender == 1 && race == 4 { 'a' } else { VEST_LETTERS[race] };
        let vests = [format!("vbody_52_a0_{sex}_{vest_letter}_0"), format!("vleg_52_a0_m_{}_0", VEST_LETTERS[race])];
        for (slot, vest) in vests.into_iter().enumerate() {
            let (of_first, of_second) = (first.part(slot), second.part(slot));
            let part = match (game.part_priority(&of_first), game.part_priority(&of_second)) {
                (0, 0) => vest,
                (one, other) if one > other => of_first,
                (one, other) if one < other => of_second,
                // the same: the first one's top and the second one's bottom
                _ => if slot == 0 { of_first } else { of_second },
            };
            self.set_part(slot, &part);
        }
        let headed = if game.head(&first.part(HEAD_SLOT)).1 { second } else { first };
        self.set_part(HEAD_SLOT, &headed.part(HEAD_SLOT));
        self.set_part(FACE_SLOT, &headed.part(FACE_SLOT));
        let (of_first, of_second) = (first.part(HAIR_SLOT), second.part(HAIR_SLOT));
        let hair = if game.head(&headed.part(HEAD_SLOT)).0 {
            NONE.into()
        } else if game.part_priority(&of_first) > game.part_priority(&of_second) {
            of_first
        } else {
            of_second
        };
        self.set_part(HAIR_SLOT, &hair);
        self.set_part(ITEM_SLOT, NONE);
        let known: Vec<String> = game.parts[EX_BRACELET_SLOT].iter().map(|choice| choice.part.clone()).collect();
        // a freeform fusion has none, the game's EX fusions wear it
        self.set_ex_bracelet(true, &known);
        for index in SECONDS_COLOURS {
            self.set_colour(index, second.colour(index));
        }
        let skin = |one: &Edited| SKIN_PRIORITY.get(one.look[LOOK_RACE] as usize).copied().unwrap_or(0);
        if skin(second) > skin(first) {
            self.set_colour(0, second.colour(0));
        }

        self.moves.clear();
        for learned in first.moves.iter().chain(&second.moves) {
            match self.moves.iter_mut().find(|known| known.id == learned.id) {
                Some(known) => known.level = known.level.min(learned.level),
                None => self.moves.push(learned.clone()),
            }
        }
        self.moves.sort_by_key(|learned| learned.level);
        self.moves.truncate(MOST_MOVES);
        if !self.is_change {
            self.like = first.like;
        }
        self.untouched = Some(self.filled());
    }

    /// values, moves and voice as another character has them; name, texts, look and fusions stay
    pub fn start_from(&mut self, game: &GameData, like: u32) -> Result<(), String> {
        let new = Edited::new(game, like, self.key.clone(), self.name.clone())?;
        let (race, gender, build, is_fusion) = (self.get(RACE), self.get(GENDER), self.build(), self.is_fusion());
        (self.like, self.row, self.moves) = (like, new.row, new.moves);
        self.set(RACE, race);
        self.set(GENDER, gender);
        self.set_build(build);
        self.row[IS_FUSION] = is_fusion as u8;
        Ok(())
    }

    /// clothes, hair, face and colours as another character has them
    pub fn look_like(&mut self, game: &GameData, like: u32) -> Result<(), String> {
        let new = Edited::new(game, like, String::new(), String::new())?;
        let (race, gender, build) = (new.get(RACE), new.get(GENDER), new.build());
        self.look = new.look;
        self.parts.clear();
        self.set(RACE, race);
        self.set(GENDER, gender);
        self.set_build(build);
        Ok(())
    }

    /// the fields of the Basics tab that another character gives; not the texts, and not IS_FUSION (the Fusion tab has it)
    const BASICS: [usize; 9] = [RANK, RACE, GENDER, BODY_CLASS, POSE, SECOND_POSE, TYPE, BY_RANK, VOICE];

    /// Basics tab: type, rank, race, gender, body, poses and voice as another character has them; a new character is like it from then on
    pub fn load_basics(&mut self, game: &GameData, from: u32) -> Result<(), String> {
        let source = Edited::new(game, from, String::new(), String::new())?;
        for at in Edited::BASICS {
            let size = size_of(at);
            self.row[at..at + size].copy_from_slice(&source.row[at..at + size]);
        }
        // race, gender and size are in the look too
        for at in [LOOK_RACE, LOOK_GENDER, LOOK_SIZE_AT] {
            self.look[at] = source.look[at];
        }
        if !self.is_change {
            self.like = from;
        }
        Ok(())
    }

    /// Strength tab: the values at both levels, the skills and the moves it learns as another character has them
    pub fn load_strength(&mut self, game: &GameData, from: u32) -> Result<(), String> {
        let source = Edited::new(game, from, String::new(), String::new())?;
        // everything of FIELDS from the health on
        for (at, size) in FIELDS.into_iter().filter(|(at, _)| *at >= STRENGTH[0].1) {
            self.row[at..at + size].copy_from_slice(&source.row[at..at + size]);
        }
        self.moves = source.moves;
        Ok(())
    }

    /// Fusion tab: the pairs that become another character in the game, now become this one; it is an EX fusion then
    pub fn load_fusions(&mut self, game: &GameData, from: u32) -> Result<(), String> {
        let name = game.character(from).map_or("That character", |one| one.name.as_str());
        let pairs = game.ex_fusions.get(&from).filter(|pairs| !pairs.is_empty());
        let pairs = pairs.ok_or_else(|| format!("{name} is not the result of an EX fusion of the game."))?;
        self.fusions = pairs.iter().take(MOST_FUSIONS).cloned().collect();
        self.row[IS_FUSION] = 1;
        Ok(())
    }

    /// Fusion tab: what the game's EX fusion of the created hero with another character gives and needs, all of it. False: that one has none
    pub fn load_with_hero(&mut self, game: &GameData, from: u32) -> bool {
        let Some(of_game) = game.hero_fusions.get(&from) else { return false };
        let key = self.with_hero.take().map(|own| own.key).unwrap_or_default();
        self.with_hero = Some(Fusion { key, first: HERO.into(), second: format!("@{}", self.key), ..of_game.clone() });
        true
    }

    pub fn get(&self, at: usize) -> u32 {
        self.row[at..at + size_of(at)].iter().rev().fold(0, |value, byte| value << 8 | *byte as u32)
    }

    /// race and gender are in the look too
    pub fn set(&mut self, at: usize, value: u32) {
        let size = size_of(at);
        self.row[at..at + size].copy_from_slice(&value.to_le_bytes()[..size]);
        match at {
            RANK => self.row[BY_RANK] = RANK_VALUES[(value as usize).min(RANK_VALUES.len() - 1)],
            RACE => self.look[LOOK_RACE] = value as u8,
            GENDER => self.look[LOOK_GENDER] = value as u8,
            _ => {}
        }
    }

    /// the first byte of the pose, a value of POSE_NAMES
    pub fn pose(&self) -> u32 {
        self.row[POSE] as u32
    }

    pub fn set_pose(&mut self, pose: u32) {
        self.row[POSE] = pose as u8;
    }

    /// the second byte of the pose
    pub fn second_pose(&self) -> u32 {
        self.row[SECOND_POSE] as u32
    }

    pub fn set_second_pose(&mut self, pose: u32) {
        self.row[SECOND_POSE] = pose as u8;
    }

    pub fn build(&self) -> u32 {
        self.row[BODY_CLASS] as u32 | (self.look[LOOK_SIZE_AT] as u32) << 8
    }

    pub fn set_build(&mut self, build: u32) {
        self.row[BODY_CLASS] = build as u8;
        self.look[LOOK_SIZE_AT] = (build >> 8) as u8;
    }

    /// its look's file, for the colours and the size; the parts in it are those of the one it is like
    pub fn look(&self) -> &[u8] {
        &self.look
    }

    /// what it wears in a slot of SLOTS, as mod.json has it
    pub fn part(&self, slot: usize) -> String {
        let own = self.parts.get(SLOTS[slot].0).cloned();
        own.unwrap_or_else(|| part_text(word(&self.look, LOOK_PARTS + slot * 4)))
    }

    pub fn set_part(&mut self, slot: usize, part: &str) {
        if part == part_text(word(&self.look, LOOK_PARTS + slot * 4)) {
            self.parts.remove(SLOTS[slot].0);
        } else {
            self.parts.insert(SLOTS[slot].0.into(), part.into());
        }
    }

    /// wears an EX bracelet (the exfp slot is not "none")
    pub fn ex_bracelet(&self) -> bool {
        self.part(EX_BRACELET_SLOT) != NONE
    }

    /// the bracelet that fits the top (fitting_bracelet). `known` = the bracelet ids the game's table has
    pub fn set_ex_bracelet(&mut self, on: bool, known: &[String]) {
        if !on {
            return self.set_part(EX_BRACELET_SLOT, NONE);
        }
        let chosen = fitting_bracelet(part_id(&self.part(0)), self.look[LOOK_GENDER] as u32, |id| known.contains(&part_text(id)));
        self.set_part(EX_BRACELET_SLOT, &part_text(chosen));
    }

    /// one of COLOURS
    pub fn colour(&self, index: usize) -> [f32; 3] {
        std::array::from_fn(|at| f32::from_bits(word(&self.look, LOOK_COLOURS[index] + at * 4)))
    }

    pub fn set_colour(&mut self, index: usize, colour: [f32; 3]) {
        for (at, part) in colour.into_iter().enumerate() {
            put_word(&mut self.look, LOOK_COLOURS[index] + at * 4, part.to_bits());
        }
    }

    pub fn is_fusion(&self) -> bool {
        self.row[IS_FUSION] != 0
    }

    /// as an EX fusion it starts w/ one pair, to be chosen
    pub fn set_fusion(&mut self, game: &GameData, is_fusion: bool) {
        self.row[IS_FUSION] = is_fusion as u8;
        if !is_fusion {
            self.fusions.clear();
        } else if self.fusions.is_empty() {
            self.add_pair(game);
        }
    }

    /// its own EX fusion with the created hero, starting from that of the character it is like, but without what that one needs
    pub fn set_with_hero(&mut self, game: &GameData, own: bool) {
        if !own {
            self.with_hero = None;
        } else if self.with_hero.is_none() {
            let rank = (self.row[RANK] as usize).min(RANKS.len() - 1);
            let of_like = game.hero_fusions.get(&self.like);
            self.with_hero = Some(Fusion {
                key: String::new(),
                first: HERO.into(),
                second: format!("@{}", self.key),
                skill: of_like.and_then(|fusion| fusion.skill).or(game.fusion_skills.first().map(|skill| skill.value)),
                energy: of_like.and_then(|fusion| fusion.energy).or(Some(game.energy[rank])),
                conditions: Vec::new(),
            });
        }
    }

    pub fn add_pair(&mut self, game: &GameData) {
        let rank = (self.row[RANK] as usize).min(RANKS.len() - 1);
        self.fusions.push(Fusion {
            key: String::new(),
            first: String::new(),
            second: String::new(),
            skill: game.fusion_skills.first().map(|skill| skill.value),
            energy: Some(game.energy[rank]),
            conditions: vec![Condition { kind: 0, value: "1".into() }],
        });
    }

    /// look_of: a file of the package. Its fusions are items of their own, see `Edited::read_fusions`
    pub fn read(item: &Map<String, Json>, game: &GameData, look_of: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>) -> Result<Edited, String> {
        let text = |name: &str| item.get(name).and_then(Json::as_str).map(str::to_string);
        let key = text("key").unwrap_or_default();
        let like = item.get("like").or(item.get("replace")).and_then(number).ok_or_else(|| format!("{key}: it doesn't say who it is like."))?;
        let mut one = Edited::new(game, like, key, String::new())?;
        one.is_change = item.contains_key("replace");
        let game_name = || game.character(like).filter(|_| item.contains_key("replace")).map(|one| one.name.clone());
        one.name = text("name").or_else(game_name).unwrap_or_default();
        one.full_name = text("full_name").unwrap_or_default();
        one.description = text("description").unwrap_or(one.description);
        one.listed = item.get("listed").and_then(Json::as_bool).unwrap_or(true);
        // anything else than "automatic" is the Character List only, which is what a missing "join" means
        one.join_automatic = text("join").as_deref() == Some(JOIN_AUTOMATIC);
        one.ship_line = text("ship_line").unwrap_or_default();
        one.icon = text("icon");
        if let Some(look) = item.get("look") {
            if let Some(file) = look.get("file").and_then(Json::as_str) {
                one.look = look_of(file)?;
                one.look_file = Some((file.to_string(), one.look.clone()));
            }
            let parts = look.get("parts").and_then(Json::as_object).into_iter().flatten();
            one.parts = parts.filter_map(|(slot, part)| Some((slot.clone(), part.as_str()?.to_string()))).collect();
        }
        for field in item.get("fields").and_then(Json::as_array).into_iter().flatten() {
            let read: Option<Field> = serde_json::from_value(field.clone()).ok();
            let at = read.as_ref().map_or(0, |field| field.at);
            let is_set = read.is_some_and(|field| set_fields(&mut one.row, &[field], &HashMap::new()).is_ok());
            if !is_set || !FIELDS.iter().any(|(known, _)| *known == at) {
                one.kept.push(field.clone());
            }
        }
        if let Some(moves) = item.get("moves").and_then(Json::as_array) {
            let learned = |entry: &Json| Some(Move { id: number(&entry["move"])?, level: number(&entry["level"])? });
            one.moves = moves.iter().filter_map(learned).collect();
        }
        Ok(one)
    }

    /// the ex_fusion items of the package that end in it, and its own with the created hero
    pub fn read_fusions<'a>(&mut self, items: impl Iterator<Item = &'a Map<String, Json>>) {
        let own = format!("@{}", self.key);
        for item in items.filter(|item| item.get("type").is_some_and(|kind| kind == "ex_fusion")) {
            if item.get("result").is_some_and(|who| *who == own) {
                self.fusions.push(Fusion::read(item));
                self.row[IS_FUSION] = 1;
            } else if !self.is_change && self.with_hero.is_none() && is_hero_and(item.get("first"), item.get("second"), &own) {
                self.with_hero = Some(Fusion::read(item));
            }
        }
    }

    /// the item of each of its fusions
    pub fn written_fusions(&self) -> Vec<Json> {
        self.fusions.iter().chain(&self.with_hero).map(|pair| pair.write(self)).collect()
    }

    /// what is wrong w/ it, for the player
    pub fn check(&self) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("A character has no name yet.".into());
        }
        if self.moves.len() > MOST_MOVES {
            return Err(format!("{name}: the game has room for {MOST_MOVES} moves."));
        }
        let unfinished = |pair: &Fusion| pair.conditions.iter().any(|condition| json_of(&condition.value).is_none());
        if self.with_hero.as_ref().is_some_and(unfinished) {
            return Err(format!("{name}: a requirement for the fusion with the player isn't filled in."));
        }
        if !self.is_fusion() {
            return Ok(());
        }
        if self.fusions.len() > MOST_FUSIONS {
            return Err(format!("{name}: at most {MOST_FUSIONS} pairs can become the same character."));
        }
        let own = format!("@{}", self.key);
        for pair in &self.fusions {
            if pair.first.is_empty() || pair.second.is_empty() {
                return Err(format!("{name}: choose the two characters that fuse."));
            }
            if pair.first == pair.second || pair.first == own || pair.second == own {
                return Err(format!("{name}: it takes two different characters, and not the fusion itself."));
            }
            if unfinished(pair) {
                return Err(format!("{name}: a requirement isn't filled in."));
            }
        }
        Ok(())
    }

    /// puts it into its item; returns the look's file when it has to be written
    pub fn write(&self, item: &mut Map<String, Json>, game: &GameData, look_path: &str) -> Option<(String, Vec<u8>)> {
        let mut put = |name: &str, value: Option<Json>| match value {
            Some(value) => drop(item.insert(name.into(), value)),
            None => drop(item.remove(name)),
        };
        let written = |text: &str| Some(json!(text.trim())).filter(|_| !text.trim().is_empty());
        let like = json!(format!("0x{:X}", self.like));
        put("type", Some(json!("character")));
        put("key", Some(json!(self.key)));
        put("like", (!self.is_change).then(|| like.clone()));
        put("replace", self.is_change.then_some(like));
        let game_name = game.character(self.like).map(|one| one.name.as_str());
        let same_name = self.is_change && game_name == Some(self.name.trim()) && self.full_name.trim().is_empty();
        put("name", written(&self.name).filter(|_| !same_name));
        put("full_name", written(&self.full_name));
        let same_text = game.descriptions.get(&self.like).is_some_and(|text| text.trim() == self.description.trim());
        put("description", written(&self.description).filter(|_| !same_text));
        put("listed", (!self.listed).then(|| json!(false)));
        put("join", self.join_automatic.then(|| json!(JOIN_AUTOMATIC)));
        if !self.join_automatic {
            put("needs", None); // what it waits for before it joins
        }
        put("ship_line", written(&self.ship_line));
        put("icon", self.icon.as_ref().map(|icon| json!(icon)));

        let is_games = game.character(self.like).is_some_and(|one| one.look_file == self.look);
        let (file, made) = match &self.look_file {
            Some((path, before)) => (Some(path.as_str()), *before != self.look),
            None if is_games => (None, false),
            None => (Some(look_path), true),
        };
        let mut look = Map::new();
        if let Some(file) = file {
            look.insert("file".into(), json!(file));
        }
        if !self.parts.is_empty() {
            look.insert("parts".into(), json!(self.parts));
        }
        put("look", (!look.is_empty()).then_some(Json::Object(look)));

        let start = &game.rows[&self.like];
        let changed = FIELDS.iter().filter(|(at, size)| self.row[*at..at + size] != start[*at..at + size]);
        let mut fields: Vec<Json> =
            changed.map(|(at, size)| json!({"at": at, "type": format!("u{}", size * 8), "value": self.get(*at)})).collect();
        fields.extend(self.kept.iter().cloned());
        put("fields", (!fields.is_empty()).then_some(Json::Array(fields)));

        let same_moves = game.learns.get(&self.like).map_or(&[][..], Vec::as_slice) == self.moves;
        let moves = self.moves.iter().map(|learned| json!({"move": hash_text(learned.id), "level": learned.level}));
        put("moves", (!same_moves).then(|| Json::Array(moves.collect())));
        file.filter(|_| made).map(|file| (file.to_string(), self.look.clone()))
    }
}

fn number(value: &Json) -> Option<u32> {
    match value {
        Json::Number(number) => number.as_u64().and_then(|number| u32::try_from(number).ok()),
        Json::String(text) => text.strip_prefix("0x").and_then(|digits| u32::from_str_radix(digits, 16).ok()),
        _ => None,
    }
}

/// a move, title or the like as the editor and mod.json have it
pub fn hash_text(value: u32) -> String {
    format!("0x{value:08X}")
}

pub fn character_text(id: u32) -> String {
    format!("0x{id:X}")
}

/// a condition's value or a character, the same way however the package writes it
fn text_of(value: &Json, asks: Asks) -> String {
    match (number(value), asks) {
        (Some(number), Asks::Number) => number.to_string(),
        (Some(number), Asks::Character) => character_text(number),
        (Some(number), _) => hash_text(number),
        (None, _) => value.as_str().map_or_else(|| value.to_string(), str::to_string),
    }
}

fn json_of(text: &str) -> Option<Json> {
    let text = text.trim();
    let is_hex = text.strip_prefix("0x").is_some_and(|digits| u32::from_str_radix(digits, 16).is_ok());
    if text.len() > 1 && text.starts_with('@') || is_hex {
        return Some(json!(text));
    }
    text.parse::<u32>().ok().map(|number| json!(number))
}

/// the value of "join" in a character item for one that is in the party from the start
pub const JOIN_AUTOMATIC: &str = "automatic";

const ENERGY: [&str; 5] = ["red", "blue", "purple", "yellow", "green"];

/// the created hero in a package
const HERO: &str = "0x0";

/// are these the two of an ex_fusion of the created hero with `who`?
pub fn is_hero_and(first: Option<&Json>, second: Option<&Json>, who: &str) -> bool {
    first.and_then(number) == Some(0) && second.is_some_and(|second| second == who)
}

impl Fusion {
    fn read(item: &Map<String, Json>) -> Fusion {
        let who = |name: &str| item.get(name).map_or(String::new(), |value| text_of(value, Asks::Character));
        let energy = item.get("energy").map(|energy| ENERGY.map(|colour| energy[colour].as_u64().unwrap_or(0) as u16));
        let condition = |entry: &Json| {
            let kind = CONDITIONS.iter().position(|(name, _, _)| entry["type"] == *name)?;
            Some(Condition { kind, value: text_of(&entry["value"], CONDITIONS[kind].2) })
        };
        Fusion {
            key: item.get("key").and_then(Json::as_str).unwrap_or_default().into(),
            first: who("first"),
            second: who("second"),
            skill: item.get("skill").and_then(number),
            energy,
            conditions: item.get("conditions").and_then(Json::as_array).into_iter().flatten().filter_map(condition).collect(),
        }
    }

    fn write(&self, result: &Edited) -> Json {
        // in all of the game's fusions the rank is that of the result
        let rank = RANKS[(result.row[RANK] as usize).min(RANKS.len() - 1)];
        // the created hero stays himself, his fusions are the only ones that have him as the first
        let who = if self.first == HERO { HERO.into() } else { format!("@{}", result.key) };
        let mut item = json!({"type": "ex_fusion", "key": self.key, "result": who, "first": self.first, "second": self.second, "rank": rank});
        if let Some(skill) = self.skill {
            item["skill"] = json!(hash_text(skill));
        }
        if let Some(energy) = self.energy {
            item["energy"] = ENERGY.into_iter().zip(energy).map(|(colour, amount)| (colour.to_string(), json!(amount))).collect();
        }
        if !self.conditions.is_empty() {
            let condition = |one: &Condition| json!({"type": CONDITIONS[one.kind].0, "value": json_of(&one.value)});
            item["conditions"] = self.conditions.iter().map(condition).collect();
        }
        item
    }
}

/// something in the package that could be a new character: a look for one of the game's, or a created character
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    key: String,
    /// whose look it changes
    pub like: Option<u32>,
    pub words: String,
}

/// what became of the installed mod a draft was opened from
#[derive(Clone, Debug, PartialEq)]
pub enum Stale {
    No,
    Removed,
    /// the version that is installed now
    Another(String),
}

/// a package that is being made or changed
pub struct Draft {
    pub details: Details,
    /// the version the package had when it was opened, empty for a new one
    pub opened_version: String,
    pub characters: Vec<Edited>,
    pub candidates: Vec<Candidate>,
    /// mod.json as it was
    json: Map<String, Json>,
    /// the zip it comes from
    source: Option<PathBuf>,
}

/// a version after this one
fn next_version(version: &str) -> String {
    let next = |(start, last): (&str, &str)| Some(format!("{start}.{}", last.parse::<u32>().ok()? + 1));
    version.rsplit_once('.').and_then(next).unwrap_or_else(|| version.into())
}

fn key_of(item: &Map<String, Json>) -> &str {
    item.get("key").and_then(Json::as_str).unwrap_or_default()
}

/// a file in a zip
pub(super) fn package_file(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let bad = |error: &dyn std::fmt::Display| format!("{name} in {} can't be read: {error}", path.display());
    let mut zip = zip::ZipArchive::new(File::open(path).map_err(|error| bad(&error))?).map_err(|error| bad(&error))?;
    let file = zip.by_name(name).map_err(|error| bad(&error))?;
    let mut bytes = Vec::new();
    file.take(super::MAX_INSTRUCTIONS).read_to_end(&mut bytes).map_err(|error| bad(&error))?;
    Ok(bytes)
}

/// the files of a part in a package: its model or texture, and where a face's eyes and brows are
pub(super) fn package_part(path: &Path, key: &str) -> Result<[Option<String>; 3], String> {
    let json: Json = serde_json::from_slice(&package_file(path, "mod.json")?).map_err(|error| format!("mod.json in {} can't be read: {error}", path.display()))?;
    let mut items = json["items"].as_array().into_iter().flatten();
    let part = items.find(|item| item["type"] == "part" && item["key"] == key);
    let part = part.ok_or_else(|| format!("{} has no part \"{key}\"", path.display()))?;
    Ok(["file", "em", "mm"].map(|name| part[name].as_str().map(String::from)))
}

/// a character of an installed mod. Its own parts are named so that others can wear them
pub fn of_other_mod(game: &GameData, data_dir: &Path, other: &str, key: &str) -> Result<Edited, String> {
    let (zip, title) = super::library::zip_of(data_dir, other)?;
    let bad = |error: &dyn std::fmt::Display| format!("{title} can't be read: {error}");
    let json: Json = serde_json::from_slice(&package_file(&zip, "mod.json")?).map_err(|error| bad(&error))?;
    let mut items = json["items"].as_array().into_iter().flatten().filter_map(Json::as_object);
    let item = items.find(|item| key_of(item) == key).ok_or_else(|| bad(&format!("it has no character {key}")))?;
    let mut one = Edited::read(item, game, &mut |file| package_file(&zip, file))?;
    for part in one.parts.values_mut() {
        if let Some(own) = part.strip_prefix('@').filter(|own| !own.contains('/')) {
            *part = format!("@{other}/{own}");
        }
    }
    Ok(one)
}

impl Draft {
    /// a package w/ nothing in it yet
    pub fn new() -> Draft {
        let start = [("format", json!(super::FORMAT)), ("id", json!(new_id())), ("game", json!("2.2.0")), ("items", json!([]))];
        Draft {
            details: Details { version: "1.0.0".into(), ..Details::default() },
            opened_version: String::new(),
            characters: Vec::new(),
            candidates: Vec::new(),
            json: start.into_iter().map(|(name, value)| (name.to_string(), value)).collect(),
            source: None,
        }
    }

    /// one that exists; saved it is the next version of it
    pub fn open(path: &Path, game: &GameData) -> Result<Draft, String> {
        let bad = |error: &dyn std::fmt::Display| format!("{} can't be read: {error}", path.display());
        super::read(path).map_err(|error| bad(&error))?;
        let text = package_file(path, "mod.json")?;
        let text = text.strip_prefix("\u{feff}".as_bytes()).unwrap_or(&text);
        let json: Map<String, Json> = serde_json::from_slice(text).map_err(|error| bad(&error))?;
        let says = |name: &str| json.get(name).and_then(Json::as_str).unwrap_or_default().to_string();
        let details = Details {
            name: says("name"),
            version: next_version(&says("version")),
            author: says("author"),
            source: says("source"),
            credits: says("credits"),
            description: says("description"),
        };
        let items: Vec<&Map<String, Json>> = json.get("items").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_object).collect();
        let of_kind = |kind: &'static str| items.iter().copied().filter(move |item| item.get("type").is_some_and(|found| found == kind));
        let mut characters = Vec::new();
        for item in of_kind("character") {
            let mut one = Edited::read(item, game, &mut |file| package_file(path, file))?;
            one.read_fusions(items.iter().copied());
            characters.push(one);
        }
        let look = |item: &Map<String, Json>| {
            let look = item.get("character").and_then(Json::as_str).unwrap_or_default();
            let wearer = game.characters.iter().find(|one| one.look == look);
            let words = wearer.map_or_else(|| format!("the look {look}"), |one| format!("the look of {}", one.name));
            Candidate { key: key_of(item).into(), like: wearer.map(|one| one.id), words }
        };
        let avatar = |item: &Map<String, Json>| {
            let name = item.get("name").and_then(Json::as_str).unwrap_or_default();
            Candidate { key: key_of(item).into(), like: None, words: format!("the created character {name}") }
        };
        let candidates = of_kind("look").map(look).chain(of_kind("avatar").map(avatar)).collect();
        Ok(Draft { details, opened_version: says("version"), characters, candidates, json, source: Some(path.to_owned()) })
    }

    /// everything that can be edited, as text: the same text as when it was opened means nothing was changed
    pub fn state(&self) -> String {
        format!("{:?}|{:?}|{:?}", self.details, self.characters, self.candidates)
    }

    /// is the installed mod the one that was opened? installed: the mods that are, as the loader found them
    pub fn stale(&self, installed: &[Other]) -> Stale {
        if self.opened_version.is_empty() {
            return Stale::No;
        }
        match installed.iter().find(|other| other.id == self.id()) {
            None => Stale::Removed,
            Some(other) if other.version != self.opened_version => Stale::Another(other.version.clone()),
            Some(_) => Stale::No,
        }
    }

    /// the mod's own id, not to be offered as another mod
    pub fn id(&self) -> &str {
        self.json.get("id").and_then(Json::as_str).unwrap_or_default()
    }

    fn items(&self) -> impl Iterator<Item = &Json> {
        self.json.get("items").and_then(Json::as_array).into_iter().flatten()
    }

    fn items_mut(&mut self) -> &mut Vec<Json> {
        let items = self.json.entry("items").or_insert_with(|| json!([]));
        items.as_array_mut().expect("packages::read made sure of it")
    }

    /// a key no item has
    fn free_key(&self, name: &str) -> String {
        let word: String = name.chars().map(|letter| if letter.is_ascii_alphanumeric() { letter.to_ascii_lowercase() } else { '_' }).collect();
        let word = Some(word.trim_matches('_')).filter(|word| !word.is_empty()).unwrap_or("character");
        let drafted = self.characters.iter().flat_map(|one| one.fusions.iter().chain(&one.with_hero).map(|pair| pair.key.as_str()).chain([one.key.as_str()]));
        let taken: HashSet<&str> = self.items().filter_map(|item| item["key"].as_str()).chain(drafted).collect();
        let mut keys = std::iter::once(word.to_string()).chain((2..).map(|number| format!("{word}_{number}")));
        keys.find(|key| !taken.contains(key.as_str())).expect("numbers don't end")
    }

    /// a new character that starts as a copy of one of the game's
    pub fn add(&mut self, game: &GameData, like: u32, name: &str) -> Result<(), String> {
        let key = self.free_key(name);
        let mut one = Edited::new(game, like, key, name.trim().to_string())?;
        one.untouched = Some(one.filled());
        self.characters.push(one);
        Ok(())
    }

    /// a character that is named as in mod.json: 0x..., @key or @mod/key. Its own parts are named so that others can wear them
    fn somebody(&self, game: &GameData, who: &str, data_dir: &Path) -> Result<Edited, String> {
        let Some(key) = who.strip_prefix('@') else {
            let id = number(&json!(who)).ok_or("Choose the two characters first.")?;
            return Edited::new(game, id, String::new(), String::new());
        };
        let Some((other, key)) = key.split_once('/') else {
            let one = self.characters.iter().find(|one| one.key == key);
            return one.cloned().ok_or_else(|| format!("{who} isn't in this mod."));
        };
        of_other_mod(game, data_dir, other, key)
    }

    /// is the pair complete that a character is made from?
    pub fn has_pair(&self, character: usize) -> bool {
        let pair = self.characters.get(character).and_then(|one| one.fusions.first());
        pair.is_some_and(|pair| !pair.first.is_empty() && !pair.second.is_empty() && pair.first != pair.second)
    }

    /// makes a character what a freeform fusion of its first pair would be (Edited::fuse); data_dir: the loader's, for other mods
    pub fn fuse(&mut self, game: &GameData, character: usize, data_dir: &Path) -> Result<(), String> {
        let pair = self.characters.get(character).and_then(|one| one.fusions.first()).ok_or("Choose the two characters first.")?;
        let (first, second) = (self.somebody(game, &pair.first, data_dir)?, self.somebody(game, &pair.second, data_dir)?);
        self.characters[character].fuse(game, &first, &second);
        Ok(())
    }

    /// Is a character of this mod needed to make himself, by way of others of it? Fusions of fusions are fine otherwise
    /// (mods/ex_fusion_release). A circle through another mod is left out by the loader (loader/characters.rs)
    fn needs_himself(&self, character: &Edited) -> bool {
        let of = |key: &str| self.characters.iter().find(|one| one.is_fusion() && key.strip_prefix('@') == Some(&one.key));
        let members = |one: &Edited| one.fusions.iter().flat_map(|pair| [pair.first.clone(), pair.second.clone()]).collect::<Vec<_>>();
        let (mut inside, mut seen) = (if character.is_fusion() { members(character) } else { Vec::new() }, HashSet::new());
        while let Some(who) = inside.pop() {
            if who.strip_prefix('@') == Some(&character.key) {
                return true;
            }
            if let Some(one) = of(&who).filter(|_| !seen.contains(&who)) {
                inside.extend(members(one));
            }
            seen.insert(who);
        }
        false
    }

    /// takes one out again, w/ its fusions
    pub fn remove(&mut self, index: usize) {
        let key = self.characters.remove(index).key;
        let result = format!("@{key}");
        let is_its = |item: &Json| item["result"] == *result || is_hero_and(item.get("first"), item.get("second"), &result);
        self.items_mut().retain(|item| item["key"] != *key && (item["type"] != "ex_fusion" || !is_its(item)));
    }

    /// turns a look for one of the game's, or a created character, into a character of its own
    pub fn take(&mut self, game: &GameData, candidate: usize, like: u32, name: &str) -> Result<(), String> {
        let wanted = self.candidates[candidate].key.clone();
        let item = self.items().find(|item| item["key"] == *wanted).cloned().ok_or("It isn't in the package any more.")?;
        let file = match (item["file"].as_str(), &self.source) {
            (Some(file), Some(source)) => Some(package_file(source, file)?),
            _ => None,
        };
        let mut one = Edited::new(game, like, self.free_key(name), name.trim().to_string())?;
        match file {
            Some(avatar) if item["type"] == "avatar" => one.look = look_of_avatar(&avatar, &one.look),
            Some(look) => one.look = look,
            None => {}
        }
        // what the list says goes w/ what is seen
        (one.row[RACE], one.row[GENDER]) = (one.look[LOOK_RACE].min(4), one.look[LOOK_GENDER].min(1));
        let parts = item["parts"].as_object().into_iter().flatten();
        one.parts = parts.filter_map(|(slot, part)| Some((slot.clone(), part.as_str()?.to_string()))).collect();
        self.items_mut().retain(|item| item["key"] != *wanted);
        self.candidates.remove(candidate);
        self.characters.push(one);
        Ok(())
    }

    /// what the preview has to know of a character, None when there is no such; data_dir: the loader's, for parts of other mods
    pub fn subject(&self, character: usize, pose: Pose, data_dir: &Path) -> Option<Subject> {
        let one = self.characters.get(character)?;
        Some(Subject {
            look: one.look.clone(),
            parts: (0..SLOTS.len()).map(|slot| one.part(slot)).collect(),
            package: self.source.clone(),
            data_dir: data_dir.into(),
            body_class: one.row[BODY_CLASS],
            poses: [one.row[POSE], one.row[SECOND_POSE]],
            pose,
        })
    }

    /// the package's own parts of a kind, as a look has them
    pub fn own_parts(&self, slot: usize) -> Vec<String> {
        let parts = self.items().filter(|item| item["type"] == "part" && item["kind"] == SLOTS[slot].0);
        parts.filter_map(|item| item["key"].as_str()).map(|key| format!("@{key}")).collect()
    }

    /// writes the package; others: the installed mods, those whose things are used go under what it needs
    pub fn save(&mut self, game: &GameData, others: &[Other], out: &Path) -> Result<(), String> {
        check_details(&self.details)?;
        for one in &self.characters {
            one.check()?;
            if self.needs_himself(one) {
                let name = one.name.trim();
                return Err(format!("{name}: {name} is needed to make one of the two characters of this fusion. Choose another one."));
            }
        }
        for place in 0..self.characters.len() {
            for pair in 0..self.characters[place].fusions.len() {
                if self.characters[place].fusions[pair].key.is_empty() {
                    let key = self.free_key(&format!("{}_fusion", self.characters[place].key));
                    self.characters[place].fusions[pair].key = key;
                }
            }
            if self.characters[place].with_hero.as_ref().is_some_and(|pair| pair.key.is_empty()) {
                let key = self.free_key(&format!("{}_with_hero", self.characters[place].key));
                self.characters[place].with_hero.iter_mut().for_each(|pair| pair.key.clone_from(&key));
            }
        }

        let characters = std::mem::take(&mut self.characters);
        // the fusions that end in these are written anew, and those of the hero with a new one
        let results: HashSet<String> = characters.iter().map(|one| format!("@{}", one.key)).collect();
        let new: Vec<String> = characters.iter().filter(|one| !one.is_change).map(|one| format!("@{}", one.key)).collect();
        self.items_mut().retain(|item| {
            let of_hero = || new.iter().any(|who| is_hero_and(item.get("first"), item.get("second"), who));
            item["type"] != "ex_fusion" || !(item["result"].as_str().is_some_and(|who| results.contains(who)) || of_hero())
        });
        let mut look_paths: HashSet<String> = characters.iter().filter_map(|one| Some(one.look_file.as_ref()?.0.clone())).collect();
        look_paths.extend(self.items().filter_map(|item| item["file"].as_str()).map(str::to_string));
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for one in &characters {
            let mut free = (1..).map(|number| format!("files/looks/character_{number}.bin"));
            let look_path = free.find(|path| !look_paths.contains(path)).expect("numbers don't end");
            let items = self.items_mut();
            let place = items.iter().position(|item| item["key"] == *one.key).unwrap_or_else(|| {
                items.push(json!({}));
                items.len() - 1
            });
            let look = items[place].as_object_mut().and_then(|item| one.write(item, game, &look_path));
            items.extend(one.written_fusions());
            if let Some((path, look)) = look {
                look_paths.insert(path.clone());
                files.insert(path, look);
            }
        }
        self.characters = characters;
        self.put_needs(others);
        let Details { name, version, author, source, credits, description } = &self.details;
        let words = [("name", name), ("version", version), ("author", author), ("source", source), ("credits", credits), ("description", description)];
        for (name, text) in words {
            self.json.insert(name.into(), json!(text.trim()));
        }
        self.write(&files, out)
    }

    /// the mods whose characters and parts are used
    fn put_needs(&mut self, others: &[Other]) {
        let items = Json::Array(self.items().cloned().collect()).to_string();
        let mut needs = self.json.get("needs").and_then(Json::as_array).cloned().unwrap_or_default();
        for other in others {
            if items.contains(&format!("\"@{}/", other.id)) && !needs.iter().any(|need| need["id"] == *other.id) {
                let mut need = json!({"id": other.id, "name": other.name});
                if !other.source.is_empty() {
                    need["source"] = json!(other.source);
                }
                needs.push(need);
            }
        }
        if !needs.is_empty() {
            self.json.insert("needs".into(), Json::Array(needs));
        }
    }

    /// the other files as they are in the zip it comes from, which can be out
    fn write(&self, files: &BTreeMap<String, Vec<u8>>, out: &Path) -> Result<(), String> {
        let bad = |error: &dyn std::fmt::Display| format!("{} can't be written: {error}", out.display());
        let mut partial = out.as_os_str().to_owned();
        partial.push(".partial");
        let partial = PathBuf::from(partial);
        let result = (|| {
            let mut zip = zip::ZipWriter::new(File::create(&partial).map_err(|error| bad(&error))?);
            let options = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
            let options = options.compression_method(zip::CompressionMethod::Deflated);
            let json = serde_json::to_string_pretty(&self.json).map_err(|error| bad(&error))? + "\n";
            let made = files.iter().map(|(name, content)| (name.as_str(), content.as_slice()));
            for (name, content) in std::iter::once(("mod.json", json.as_bytes())).chain(made) {
                zip.start_file(name, options).map_err(|error| bad(&error))?;
                zip.write_all(content).map_err(|error| bad(&error))?;
            }
            if let Some(source) = &self.source {
                let mut from = zip::ZipArchive::new(File::open(source).map_err(|error| bad(&error))?).map_err(|error| bad(&error))?;
                for index in 0..from.len() {
                    let entry = from.by_index_raw(index).map_err(|error| bad(&error))?;
                    let name = entry.name().map_err(|error| bad(&error))?.to_string();
                    if name != "mod.json" && !files.contains_key(&name) && !entry.is_dir() {
                        zip.raw_copy_file(entry).map_err(|error| bad(&error))?;
                    }
                }
            }
            zip.finish().map_err(|error| bad(&error))?;
            super::read(&partial).map_err(|error| format!("The package that was made can't be read back, this is a bug: {error}"))?;
            std::fs::rename(&partial, out).map_err(|error| bad(&error))
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&partial);
        }
        result
    }
}

impl Default for Draft {
    fn default() -> Draft {
        Draft::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let path = std::env::temp_dir().join(format!("character_editor_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Scratch(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Goku 0x20 and Krillin 0x40, w/ their id as health
    fn game() -> GameData {
        let mut game = GameData { energy: [[1, 2, 3, 4, 5]; 5], ..GameData::default() };
        game.fusion_skills.push(Named { value: 0x1234, name: "Taunt".into() });
        for (id, name, look) in [(0x20, "Goku", "000a"), (0x40, "Krillin", "001a")] {
            let mut row = vec![0; BASE_ROW];
            put_word(&mut row, 0, id);
            put_word(&mut row, 0x24, id);
            game.rows.insert(id, row);
            game.descriptions.insert(id, format!("{name} of the game"));
            game.learns.insert(id, vec![Move { id: 77, level: 1 }]);
            game.characters.push(Character { id, number: Some(4), name: name.into(), look: look.into(), look_file: vec![0; LOOK_SIZE] });
        }
        game
    }

    fn item<'a>(draft: &'a Draft, key: &str) -> &'a Json {
        draft.items().find(|item| item["key"] == *key).unwrap()
    }

    #[test]
    fn a_new_character_says_only_what_differs_and_comes_back_the_same() {
        let (folder, game) = (Scratch::new("new"), game());
        let mut draft = Draft::new();
        draft.details.name = "Krillcha".into();
        draft.add(&game, 0x40, "Krillcha").unwrap();
        let out = folder.0.join("a.zip");
        draft.save(&game, &[], &out).unwrap();
        assert_eq!(*item(&draft, "krillcha"), json!({"type": "character", "key": "krillcha", "like": "0x40", "name": "Krillcha"}));

        let one = &mut draft.characters[0];
        one.set(RANK, 3);
        one.set(0x24, 900);
        one.set(GENDER, 1);
        one.set(SKILLS[2], 0xFFFF_FFF0);
        one.set_pose(8);
        one.set_second_pose(13);
        one.set_part(3, "vhair_025a");
        one.set_colour(2, [0.5, 0.25, 0.0]);
        one.description = "Both at once".into();
        one.moves.push(Move { id: 99, level: 20 });
        draft.save(&game, &[], &out).unwrap();
        let mut again = Draft::open(&out, &game).unwrap();
        assert_eq!((again.details.version.as_str(), again.characters.len()), ("1.0.1", 1));
        let one = &again.characters[0];
        assert_eq!((one.get(RANK), one.get(BY_RANK), one.get(0x24), one.get(GENDER)), (3, 150, 900, 1));
        assert_eq!((one.get(SKILLS[2]), (one.pose(), one.second_pose()), one.part(3)), (0xFFFF_FFF0, (8, 13), "vhair_025a".to_string()));
        assert_eq!((one.colour(2), one.look[LOOK_GENDER], one.moves.len()), ([0.5, 0.25, 0.0], 1, 2));
        assert_eq!(one.description, "Both at once");
        assert_eq!(again.id(), draft.id());
        // saved once more there is still one of each
        again.save(&game, &[], &folder.0.join("b.zip")).unwrap();
        assert_eq!(again.json["items"], draft.json["items"]);
    }

    #[test]
    fn a_new_fusion_starts_as_a_freeform_fusion_of_the_two() {
        let mut game = game();
        let top = |part: &str| part_id(part).unwrap();
        for (part, priority) in [("vbody_01_a0_m_a_0", 0), ("vbody_02_a0_m_a_0", 3), ("vleg_01_a0_m_a_0", 2), ("vleg_02_a0_m_a_0", 2),
            ("vhair_001a", 1), ("vhair_002a", 1)] {
            game.part_priorities.insert(top(part), priority);
        }
        for (id, number, rank, health) in [(0x20, 1, 1, 100u32), (0x40, 2, 3, 301)] {
            let row = game.rows.get_mut(&id).unwrap();
            (row[RANK], row[POSE], row[RACE], row[TYPE]) = (rank, WHIS_POSE, 1, number as u8);
            put_word(row, 0x24, health);
            let look = &mut game.characters.iter_mut().find(|one| one.id == id).unwrap().look_file;
            (look[LOOK_RACE], look[LOOK_SIZE_AT]) = (if number == 1 { 1 } else { 0 }, 5);
            for slot in 0..SLOTS.len() {
                put_word(look, LOOK_PARTS + slot * 4, NO_PART);
            }
            for (slot, part) in [(0, format!("vbody_0{number}_a0_m_a_0")), (1, format!("vleg_0{number}_a0_m_a_0")), (HAIR_SLOT, format!("vhair_00{number}a")),
                (FACE_SLOT, format!("vface_00{number}a"))] {
                put_word(look, LOOK_PARTS + slot * 4, top(&part));
            }
            for at in LOOK_COLOURS {
                put_word(look, at, (number as f32).to_bits());
            }
        }
        game.learns.insert(0x40, vec![Move { id: 78, level: 9 }, Move { id: 79, level: 2 }]);
        let mut draft = Draft::new();
        draft.add(&game, 0x40, "Gokrillin").unwrap();
        draft.characters[0].set_fusion(&game, true);
        assert!(draft.characters[0].is_untouched() && !draft.has_pair(0));
        (draft.characters[0].fusions[0].first, draft.characters[0].fusions[0].second) = ("0x20".into(), "0x40".into());
        assert!(draft.has_pair(0));
        draft.fuse(&game, 0, Path::new("")).unwrap();
        let one = &draft.characters[0];
        assert_eq!((one.get(RANK), one.get(0x24), one.pose(), one.get(TYPE), one.is_fusion(), one.like), (4, 200, 0, 1, true, 0x20));
        let worn: Vec<String> = [0, 1, HAIR_SLOT, FACE_SLOT].map(|slot| one.part(slot)).into();
        // the better top, then of two as good the second one's bottom and hair, and always the first one's face
        assert_eq!(worn, ["vbody_02_a0_m_a_0", "vleg_02_a0_m_a_0", "vhair_002a", "vface_001a"]);
        // skin of the Saiyan (the second), then by the table
        let colours: Vec<f32> = (0..COLOURS.len()).map(|index| one.colour(index)[0]).collect();
        assert_eq!(colours, [2.0, 2.0, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0, 1.0, 1.0]);
        assert_eq!(one.look[LOOK_SIZE_AT], 0);
        assert_eq!(one.moves, [Move { id: 77, level: 1 }, Move { id: 79, level: 2 }, Move { id: 78, level: 9 }]);
        assert!(one.is_untouched());
        // two without a priority: the Metamoran vest of the first one's race
        game.part_priorities.insert(top("vbody_02_a0_m_a_0"), 0);
        draft.fuse(&game, 0, Path::new("")).unwrap();
        assert_eq!(draft.characters[0].part(0), "vbody_52_a0_m_a_0");
        // what the person changed isn't replaced by itself
        draft.characters[0].set(0x24, 9);
        assert!(!draft.characters[0].is_untouched());

        // a fusion of somebody who is one already is fine, but not in a circle
        draft.details.name = "Twice".into();
        draft.add(&game, 0x40, "Double").unwrap();
        draft.characters[1].set_fusion(&game, true);
        (draft.characters[1].fusions[0].first, draft.characters[1].fusions[0].second) = ("0x20".into(), "@gokrillin".into());
        assert!(!draft.characters.iter().any(|one| draft.needs_himself(one)));
        draft.characters[0].fusions[0].first = "@double".into();
        assert!(draft.characters.iter().all(|one| draft.needs_himself(one)));
        assert!(draft.save(&game, &[], Path::new("never")).unwrap_err().contains("is needed to make"));
    }

    #[test]
    fn an_ex_fusion_has_its_pairs_and_the_mods_they_are_from() {
        let (folder, game) = (Scratch::new("fusion"), game());
        let other = Other { id: "other".into(), name: "Hair".into(), source: "a page".into(), ..Other::default() };
        let mut draft = Draft::new();
        draft.details.name = "A fusion".into();
        draft.add(&game, 0x20, "Gokrillin").unwrap();
        draft.characters[0].set_fusion(&game, true);
        let out = folder.0.join("a.zip");
        assert!(draft.save(&game, &[], &out).unwrap_err().contains("choose the two"));
        let pair = &mut draft.characters[0].fusions[0];
        (pair.first, pair.second) = ("0x20".into(), "@other/krillcha".into());
        pair.conditions.push(Condition { kind: 10, value: hash_text(0xABC) });
        draft.save(&game, &[other], &out).unwrap();
        assert_eq!(draft.json["needs"], json!([{"id": "other", "name": "Hair", "source": "a page"}]));
        let again = Draft::open(&out, &game).unwrap();
        assert!(again.characters[0].is_fusion());
        assert_eq!(again.characters[0].fusions, draft.characters[0].fusions);
        assert_eq!(item(&again, "gokrillin_fusion")["rank"], "C");

        draft.characters[0].set_fusion(&game, false);
        draft.save(&game, &[], &out).unwrap();
        assert!(!draft.items().any(|item| item["type"] == "ex_fusion"));
    }

    #[test]
    fn the_fusion_with_the_player_can_need_something() {
        let (folder, mut game) = (Scratch::new("with_hero"), game());
        let needs = vec![Condition { kind: 1, value: "30".into() }];
        let like = Fusion { key: String::new(), first: HERO.into(), second: "0x40".into(), skill: Some(7), energy: Some([9; 5]), conditions: needs };
        game.hero_fusions.insert(0x40, like);
        let mut draft = Draft::new();
        draft.details.name = "Tora".into();
        draft.add(&game, 0x40, "Tora").unwrap();
        let out = folder.0.join("a.zip");
        draft.save(&game, &[], &out).unwrap();
        assert!(!draft.items().any(|item| item["type"] == "ex_fusion"), "the loader makes that one");

        draft.characters[0].set_with_hero(&game, true);
        draft.save(&game, &[], &out).unwrap();
        let own = item(&draft, "tora_with_hero");
        assert_eq!((&own["result"], &own["first"], &own["second"]), (&json!("0x0"), &json!("0x0"), &json!("@tora")));
        assert_eq!((&own["energy"]["red"], own.get("conditions")), (&json!(9), None), "not what the one it is like needs");

        let mut again = Draft::open(&out, &game).unwrap();
        again.characters[0].with_hero.as_mut().unwrap().conditions.push(Condition { kind: 0, value: "20".into() });
        again.save(&game, &[], &out).unwrap();
        let again = Draft::open(&out, &game).unwrap();
        assert_eq!(item(&again, "tora_with_hero")["conditions"], json!([{"type": "first_level", "value": 20}]));
        assert!(!again.characters[0].is_fusion());

        draft.characters[0].set_with_hero(&game, false);
        draft.save(&game, &[], &out).unwrap();
        assert!(!draft.items().any(|item| item["type"] == "ex_fusion"));
    }

    #[test]
    fn what_the_editor_does_not_know_stays() {
        let (folder, game) = (Scratch::new("kept"), game());
        let path = folder.0.join("a.zip");
        let mut look = vec![0; LOOK_SIZE];
        look[LOOK_RACE] = 4;
        let items = json!([
            {"type": "character", "key": "one", "like": 32, "name": "One", "fields": [{"at": 0x3A, "type": "u8", "value": 1}]},
            {"type": "look", "key": "001a", "character": "001a", "file": "files/look.bin"},
            {"type": "feature", "key": "f", "feature": "skip_cutscenes"}]);
        let json = json!({"format": 1, "id": "x", "name": "X", "version": "2.0.9", "game": "2.2.0", "items": items});
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        for (name, content) in [("mod.json", json.to_string().into_bytes()), ("files/look.bin", look)] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(&content).unwrap();
        }
        zip.finish().unwrap();
        let mut draft = Draft::open(&path, &game).unwrap();
        assert_eq!(draft.candidates, [Candidate { key: "001a".into(), like: Some(0x40), words: "the look of Krillin".into() }]);
        draft.take(&game, 0, 0x40, "Two").unwrap();
        // the zip it comes from can be written over
        draft.save(&game, &[], &path).unwrap();
        let again = Draft::open(&path, &game).unwrap();
        assert_eq!(item(&again, "one")["fields"], json!([{"at": 0x3A, "type": "u8", "value": 1}]));
        assert_eq!(item(&again, "f")["feature"], "skip_cutscenes");
        assert_eq!((again.candidates.len(), again.characters[1].get(RACE)), (0, 4));
        assert_eq!(again.details.version, "2.0.11");
    }

    #[test]
    fn how_a_character_joins_goes_into_mod_json_and_comes_back() {
        let game = game();
        let mut one = Edited::new(&game, 0x40, "krill".into(), "Krill".into()).unwrap();
        let mut item = Map::new();
        one.write(&mut item, &game, "files/krill.bin");
        // the character list only is what a missing "join" means
        assert!(!item.contains_key("join"));
        one.join_automatic = true;
        one.ship_line = "I like it here.".into();
        one.write(&mut item, &game, "files/krill.bin");
        assert_eq!(item["join"], "automatic");
        let back = Edited::read(&item, &game, &mut |_| Ok(vec![0; LOOK_SIZE])).unwrap();
        assert!(back.join_automatic && back.ship_line == "I like it here.");
        item.insert("join".into(), json!("quest"));
        assert!(!Edited::read(&item, &game, &mut |_| Ok(vec![0; LOOK_SIZE])).unwrap().join_automatic);
        one.join_automatic = false;
        one.write(&mut item, &game, "files/krill.bin");
        assert!(!item.contains_key("join"));
    }

    #[test]
    fn poses_have_names_and_the_unknown_ones_say_who_has_them() {
        assert_eq!((POSE_NAMES[0], POSE_NAMES[48], POSE_NAMES.len()), ("Default", "Towa", 49));
        let having = [(0u32, "Goku"), (7, "Vegeta"), (60, "Mira"), (60, "Other"), (61, "Zed")];
        let poses = named_poses(having.into_iter());
        // all the named, then the others by the first who has them
        assert_eq!(poses.len(), 51);
        assert_eq!((poses[7].value, poses[7].name.as_str()), (7, POSE_NAMES[7]));
        assert_eq!((poses[49].value, poses[49].name.as_str()), (60, "Pose 60 (Mira)"));
        assert_eq!(poses[50].name, "Pose 61 (Zed)");
    }

    #[test]
    fn bodies_have_names_and_normal_is_first() {
        let build = |class: u8, size: u8| class as u32 | (size as u32) << 8;
        assert_eq!(body_name(NORMAL_BUILD), Some("Normal"));
        assert_eq!(body_name(build(1, 4)), Some("Fat"));
        assert_eq!(body_name(build(2, 99)), None);
        let having = [(build(1, 4), "Buu"), (build(1, 4), "Buu2"), (build(2, 99), "Odd"), (NORMAL_BUILD, "Goku"), (build(0, 3), "Piccolo")];
        let builds = named_builds(having.into_iter());
        let names: Vec<&str> = builds.iter().map(|build| build.name.as_str()).collect();
        // Normal, then the one two have, then those of one in the order of the list; the unknown one by who has it
        assert_eq!(names, ["Normal  (e.g. Goku)", "Fat  (e.g. Buu)", "Odd", "Tall  (e.g. Piccolo)"]);
        // a look file that has no size is one of its own
        assert_eq!(body_name(build(0, NO_LOOK_SIZE)), Some("No look"));
    }

    #[test]
    fn a_tab_knows_when_the_installed_mod_is_gone_or_another_version() {
        let mut draft = Draft::new();
        draft.details.name = "Mine".into();
        let id = draft.id().to_owned();
        let installed = |version: &str| Other { id: id.clone(), version: version.into(), ..Other::default() };
        // not opened from an installed mod
        assert_eq!(draft.stale(&[]), Stale::No);
        draft.opened_version = "1.0.0".into();
        assert_eq!(draft.stale(&[installed("1.0.0")]), Stale::No);
        assert_eq!(draft.stale(&[]), Stale::Removed);
        assert_eq!(draft.stale(&[Other { id: "someone else".into(), ..Other::default() }]), Stale::Removed);
        assert_eq!(draft.stale(&[installed("1.0.3")]), Stale::Another("1.0.3".into()));
    }

    #[test]
    fn changes_are_seen_in_the_state() {
        let game = game();
        let mut draft = Draft::new();
        let clean = draft.state();
        assert_eq!(draft.state(), clean);
        draft.details.name = "Changed".into();
        assert_ne!(draft.state(), clean);
        draft.details.name.clear();
        assert_eq!(draft.state(), clean);
        draft.add(&game, 0x40, "Krill").unwrap();
        assert_ne!(draft.state(), clean);
    }

    #[test]
    fn what_another_character_gives_to_a_tab() {
        let mut game = game();
        // Goku has another voice, poses and rank, and is the result of an EX fusion of Krillin and himself
        let goku = game.rows.get_mut(&0x20).unwrap();
        goku[VOICE] = 9;
        goku[POSE] = 5;
        goku[SECOND_POSE] = 6;
        goku[RANK] = 4;
        game.ex_fusions.insert(0x20, vec![Fusion { key: String::new(), first: "0x40".into(), second: "0x20".into(), skill: None, energy: None, conditions: vec![] }]);
        let mut one = Edited::new(&game, 0x40, "k".into(), "Krill".into()).unwrap();
        one.load_basics(&game, 0x20).unwrap();
        assert_eq!((one.get(VOICE), one.pose(), one.second_pose(), one.get(RANK)), (9, 5, 6, 4));
        // the name and the strength stay
        assert_eq!((one.name.as_str(), one.get(0x24)), ("Krill", 0x40));
        assert_eq!(one.like, 0x20);
        one.load_strength(&game, 0x20).unwrap();
        assert_eq!(one.get(0x24), 0x20);
        assert!(!one.is_fusion());
        one.load_fusions(&game, 0x20).unwrap();
        assert!(one.is_fusion());
        assert_eq!(one.fusions.len(), 1);
        // Krillin is the result of none
        assert!(one.load_fusions(&game, 0x40).is_err());
    }

    #[test]
    fn the_voice_table_gives_the_files() {
        let mut table = vec![0u8; VOICE_ROW * 3];
        for (row, (voice, name)) in [(7u32, "vce_gku_nml"), (0, "empty"), (9, "vce_vgt_nml")].into_iter().enumerate() {
            put_word(&mut table[row * VOICE_ROW..], 0, voice);
            table[row * VOICE_ROW + VOICE_NAME_AT..][..name.len()].copy_from_slice(name.as_bytes());
        }
        let files = voice_files(&table);
        assert_eq!((files.len(), files[&7].as_str(), files[&9].as_str()), (2, "vce_gku_nml", "vce_vgt_nml"));
    }
}

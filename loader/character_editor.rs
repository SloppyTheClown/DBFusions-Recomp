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
    "Kaioshin", "Dabura", "Gogeta SS4", "Vegeta SSB", "Kutz", "Bulla", "Marmad", "Hoycoli", "Garatz", "Leganon", "Goten", "Goku", "Goku SS",
    "Teen Gohan", "Kid Gohan", "Mibatz", "Goku (GT)", "Pan", "Vegito", "Gotenks", "Yamcha", "Tien", "Great Saiyaman 1", "Great Saiyaman 2",
    "Hercule", "Vegeta", "Nappa", "Ginyu", "Guldo", "Jeice", "Burter", "Recoome", "Frieza", "Majin Buu: Good", "Majin Buu: Pure", "Arale",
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
/// the photos of what the poses and bodies look like are all of one character w/ nothing else changed: No. 74 Bardock (look 115a),
/// male, body class 0, poses 0 and 0, look size 2 (Tools\analysis\pose_reference_looks.py lists the others that would do)
pub const PICTURE_LOOK: &str = "115a";
/// the motion that the second pose changes (motion_change_param.bin, its B rows); a photo plays motion 0 otherwise
const SECOND_POSE_MOTION: i32 = 0x27;

/// the photo of a pose, in the list of the standing pose or that of the second pose
/// "idle", not the "pose" (2026-12-20) or "stance" (2026-12-21) of the earlier photos: those were taken at the start of the stance or
/// in its intro; these after SHOOT_HOLD (3 s), in the idle the stance ends in (user 2026-12-21). A new name makes the game take them
/// again (mods/character_pictures)
pub fn pose_picture(pose: u32, second: bool) -> Option<String> {
    ((pose as usize) < POSE_NAMES.len()).then(|| format!("{}_{pose:02}", if second { "idle2" } else { "idle" }))
}

/// the photo of a build
pub fn body_picture(build: u32) -> Option<String> {
    let (class, size) = (build as u8, (build >> 8) as u8);
    (size != NO_LOOK_SIZE && body_name(build).is_some()).then(|| format!("body_{class}_{size}"))
}

/// what the game is to photograph for the lists: (name, the numbers of a line of wanted.txt after it:
/// size body_class pose second_pose motion gender, -1 keeps; mods/character_pictures/character_pictures.c)
pub fn reference_pictures() -> Vec<(String, String)> {
    let poses = (0..POSE_NAMES.len() as u32).flat_map(|pose| {
        [(pose_picture(pose, false), format!("2 0 {pose} 0 -1 0")), (pose_picture(pose, true), format!("2 0 0 {pose} {SECOND_POSE_MOTION} 0"))]
    });
    let bodies = BODY_NAMES.iter().map(|&(class, size, _)| {
        (body_picture(u32::from(class) | u32::from(size) << 8), format!("{size} {class} 0 0 -1 0"))
    });
    poses.chain(bodies).filter_map(|(name, numbers)| Some((name?, numbers))).collect()
}

/// a photo in <data>/PICTURES_FOLDER, w/o the game's magenta background at its edge: (width and height, RGBA w/o premultiplied alpha)
pub fn read_photo(data_dir: &Path, name: &str) -> Option<([usize; 2], Vec<u8>)> {
    use super::pictures::{without_background, PHOTO};
    let photo = std::fs::read(data_dir.join(PICTURES_FOLDER).join(format!("{name}.rgba"))).ok()?;
    (photo.len() == PHOTO.0 * PHOTO.1 * 4).then(|| ([PHOTO.0, PHOTO.1], without_background(&photo)))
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
const LOOK_PARTS: usize = 0xF8;
/// as a look's parts are called in mod.json, and for the player
pub const SLOTS: [(&str, &str); 7] =
    [("body", "Top"), ("leg", "Bottom"), ("head", "Head"), ("hair", "Hair"), ("face", "Face"), ("exfp", "EX bracelet"), ("item", "Item")];
const NO_PART: u32 = u32::MAX;
/// SLOTS index of "exfp", and the part kind 6 = exfp (bits 0-3 of a part id) with file 0, variant 0, digit 0
pub const EX_BRACELET_SLOT: usize = 5;
const EX_BRACELET_KIND: u32 = 6;
pub const NONE: &str = "none";
/// in the order of LOOK_COLOURS
pub const COLOURS: [&str; 14] =
    ["Skin", "Gloves", "Hair", "Hair 2", "Top", "Top 2", "Bottom", "Bottom 2", "Boots", "Boots 2", "Tail", "Eyes", "Aura", "Aura 2"];

pub const MOST_FUSIONS: usize = 10;
pub const MOST_CONDITIONS: usize = 6;
const FUSIONS: &str = "battle/pac/ex_fusion_chara_no_param.bin";
const FUSION_ROW: usize = 0x4C;
/// a row of chara/param/part_v*.bin
const SHOWN_ROW: usize = 0xF4;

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
    /// a voice (base_param +0x20) and its file in sound/, without the .awb
    voice_files: HashMap<u32, String>,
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
        Ok(GameData { rows, descriptions, learns, skills, moves, save_moves, move_group_names, voices, poses, builds, parts, fusion_skills, asked, energy, ex_fusions, voice_files, characters, model_wearers: HashMap::new() })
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
        let energy: [u16; 5] = std::array::from_fn(|at| half(row, 0x10 + at * 2));
        // the list of conditions ends w/ the first that has no kind
        let kinds = row[0x1C..].chunks_exact(8).take_while(|pair| word(pair, 0) != 0);
        let conditions = kinds.filter_map(|pair| {
            let kind = (word(pair, 0) as usize).checked_sub(1).filter(|kind| *kind < CONDITIONS.len())?;
            Some(Condition { kind, value: text_of(&json!(word(pair, 4)), CONDITIONS[kind].2) })
        });
        by_result.entry(result).or_default().push(Fusion {
            key: String::new(),
            first: character_text(first),
            second: character_text(second),
            skill: Some(word(row, 0xC)),
            energy: Some(energy),
            conditions: conditions.collect(),
        });
    }
    by_result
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
    key: String,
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
    row: Vec<u8>,
    look: Vec<u8>,
    /// slot: part, where they differ from the look
    parts: BTreeMap<String, String>,
    pub moves: Vec<Move>,
    /// the result of these is this character
    pub fusions: Vec<Fusion>,
    /// the look's file in the package, and what was in it
    look_file: Option<(String, Vec<u8>)>,
    icon: Option<String>,
    /// fields the editor doesn't know
    kept: Vec<Json>,
}

fn size_of(at: usize) -> usize {
    FIELDS.iter().find(|(field, _)| *field == at).map_or(1, |(_, size)| *size)
}

impl Edited {
    fn new(game: &GameData, like: u32, key: String, name: String) -> Result<Edited, String> {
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
            row: row.clone(),
            look: character.look_file.clone(),
            parts: BTreeMap::new(),
            moves: game.learns.get(&like).cloned().unwrap_or_default(),
            fusions: Vec::new(),
            look_file: None,
            icon: None,
            kept: Vec::new(),
        })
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

    fn read(item: &Map<String, Json>, game: &GameData, look_of: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>) -> Result<Edited, String> {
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

    /// what is wrong w/ it, for the player
    fn check(&self) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("A character has no name yet.".into());
        }
        if self.moves.len() > MOST_MOVES {
            return Err(format!("{name}: the game has room for {MOST_MOVES} moves."));
        }
        if !self.is_fusion() {
            return Ok(());
        }
        if self.fusions.len() > MOST_FUSIONS {
            return Err(format!("{name}: the game has room for {MOST_FUSIONS} pairs that become the same character."));
        }
        let own = format!("@{}", self.key);
        for pair in &self.fusions {
            if pair.first.is_empty() || pair.second.is_empty() {
                return Err(format!("{name}: choose the two characters that fuse."));
            }
            if pair.first == pair.second || pair.first == own || pair.second == own {
                return Err(format!("{name}: it takes two different characters, and not the fusion itself."));
            }
            if pair.conditions.iter().any(|condition| json_of(&condition.value).is_none()) {
                return Err(format!("{name}: a requirement isn't filled in."));
            }
        }
        Ok(())
    }

    /// puts it into its item; returns the look's file when it has to be written
    fn write(&self, item: &mut Map<String, Json>, game: &GameData, look_path: &str) -> Option<(String, Vec<u8>)> {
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
        let who = format!("@{}", result.key);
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
fn content(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let bad = |error: &dyn std::fmt::Display| format!("{name} in {} can't be read: {error}", path.display());
    let mut zip = zip::ZipArchive::new(File::open(path).map_err(|error| bad(&error))?).map_err(|error| bad(&error))?;
    let file = zip.by_name(name).map_err(|error| bad(&error))?;
    let mut bytes = Vec::new();
    file.take(super::MAX_INSTRUCTIONS).read_to_end(&mut bytes).map_err(|error| bad(&error))?;
    Ok(bytes)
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
        let text = content(path, "mod.json")?;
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
            let mut one = Edited::read(item, game, &mut |file| content(path, file))?;
            let result = format!("@{}", one.key);
            one.fusions = of_kind("ex_fusion").filter(|item| item.get("result").is_some_and(|who| *who == result)).map(Fusion::read).collect();
            if !one.fusions.is_empty() {
                one.row[IS_FUSION] = 1;
            }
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
        let drafted = self.characters.iter().flat_map(|one| one.fusions.iter().map(|pair| pair.key.as_str()).chain([one.key.as_str()]));
        let taken: HashSet<&str> = self.items().filter_map(|item| item["key"].as_str()).chain(drafted).collect();
        let mut keys = std::iter::once(word.to_string()).chain((2..).map(|number| format!("{word}_{number}")));
        keys.find(|key| !taken.contains(key.as_str())).expect("numbers don't end")
    }

    /// a new character that starts as a copy of one of the game's
    pub fn add(&mut self, game: &GameData, like: u32, name: &str) -> Result<(), String> {
        let key = self.free_key(name);
        self.characters.push(Edited::new(game, like, key, name.trim().to_string())?);
        Ok(())
    }

    /// takes one out again, w/ its fusions
    pub fn remove(&mut self, index: usize) {
        let key = self.characters.remove(index).key;
        let result = format!("@{key}");
        self.items_mut().retain(|item| item["key"] != *key && (item["type"] != "ex_fusion" || item["result"] != *result));
    }

    /// turns a look for one of the game's, or a created character, into a character of its own
    pub fn take(&mut self, game: &GameData, candidate: usize, like: u32, name: &str) -> Result<(), String> {
        let wanted = self.candidates[candidate].key.clone();
        let item = self.items().find(|item| item["key"] == *wanted).cloned().ok_or("It isn't in the package any more.")?;
        let file = match (item["file"].as_str(), &self.source) {
            (Some(file), Some(source)) => Some(content(source, file)?),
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
        }
        for place in 0..self.characters.len() {
            for pair in 0..self.characters[place].fusions.len() {
                if self.characters[place].fusions[pair].key.is_empty() {
                    let key = self.free_key(&format!("{}_fusion", self.characters[place].key));
                    self.characters[place].fusions[pair].key = key;
                }
            }
        }

        let characters = std::mem::take(&mut self.characters);
        // the fusions that end in these are written anew
        let results: HashSet<String> = characters.iter().map(|one| format!("@{}", one.key)).collect();
        self.items_mut().retain(|item| item["type"] != "ex_fusion" || !item["result"].as_str().is_some_and(|who| results.contains(who)));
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
            items.extend(one.fusions.iter().map(|pair| pair.write(one)));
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
        one.write(&mut item, &game, "files/krill.bin");
        assert_eq!(item["join"], "automatic");
        let back = Edited::read(&item, &game, &mut |_| Ok(vec![0; LOOK_SIZE])).unwrap();
        assert!(back.join_automatic);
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

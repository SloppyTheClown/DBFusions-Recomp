//! the characters and EX fusions of mod packages: what they change in the game's tables (parts.rs has those and the slots)
//! a new character takes the place of one of the fillers base_param has after the game's own, for good, as saves hold its id
//! a new EX fusion is the n-th after the game's own, for good: the created hero's marks for "done" go by position
//! format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use zakuro_fs::cpk_layer::{CpkFile, FileData};

use super::parts::{crc32, put_word, set_fields, set_look_parts, whole, word, Field, Ids, Tables, Value, LOOKS, LOOK_SIZE, SYSTEM};
use super::pictures::OwnPicture;
use super::{character_limit, jarc, messages, Made};

pub const BASE: &str = "chara/param/base_param.bin";
pub const BASE_ROW: usize = 0x54;
/// in a base_param row: the CRC32 of the look's name, the name's and the description's message, the Character List number
pub const BASE_LOOK: usize = 0x10;
pub const BASE_NAME: usize = 0x18;
const BASE_DESCRIPTION: usize = 0x1C;
/// the look after transforming in a battle, 0 for nearly everyone (Goku and Vegeta have one)
const BASE_TRANSFORMED: usize = 0x14;
pub const BASE_NUMBER: usize = 0x4C;
/// not in the Character List
pub const NO_NUMBER: u16 = 0xFFFF;
/// the first filler; a character's list number is this much lower than its index, the game's go up to 1023
const FIRST_FILLER: usize = 1034;
const NUMBER_BELOW_INDEX: usize = 10;
/// the filler at 1087, never given out: the fusions of mods that are off name it
pub const UNUSED_FILLER: u32 = 0x5110;
/// after a name's message id, for the full name; the game goes on w/ the CRC
const FULL_NAME: &str = "_forEX";

/// tables w/ rows for characters that start w/ the id, and the size of a row
const MORE_ROWS: [(&str, usize); 2] = [("chara/param/chara_member_init_param.bin", 0x14), (LEARNS, LEARN_ROW)];
/// the moves a character learns: its id, 0xFFFF (other values only for the hero's rows), then pairs of a move and a level
pub const LEARNS: &str = "battle/pac/chara_ex_skill_learn_param.bin";
pub const LEARN_ROW: usize = 0x88;
pub const LEARN_PAIRS: usize = 8;
const ANY_HERO: u32 = 0xFFFF;
pub const MOST_MOVES: usize = (LEARN_ROW - LEARN_PAIRS) / 8;
pub const SCOUT: &str = "battle/pac/scout_param.bin";
pub const SCOUT_ROW: usize = 0x48;
/// the ranks of the names; the Japanese game without its update has none
const NAME_SORTS: [&str; 2] = ["ui/param/name_sort/name_sort_en.bin", "ui/param/name_sort/name_sort_jp.bin"];
pub const LOOK_ARCHIVE: &str = "chara/param/configure.jarc";
/// the texts of every region, the ones names are looked up in first: English, in the Japanese game its only ones. They are
/// in system.jarc in the American and Japanese game, files of their own in the European one (seen in all six versions)
const MESSAGES: [&str; 6] = [
    "message/msg_en.jmsg",
    "message/msg.jmsg",
    "message/msg_es.jmsg",
    "message/msg_fr.jmsg",
    "message/msg_de.jmsg",
    "message/msg_it.jmsg",
];

/// a file of the game: its path in the CPKs and its content
pub type GameFile = (&'static str, Vec<u8>);

/// by their ids: the number in the Character List and the name of characters
pub type CharacterNames = BTreeMap<u32, (Option<u16>, String)>;

static NAMES_OF_MODS: Mutex<CharacterNames> = Mutex::new(BTreeMap::new());

/// the characters the mods of the running game named, which the game's own files don't have (the Save Editor lists them)
pub fn names_of_mods() -> CharacterNames {
    NAMES_OF_MODS.lock().unwrap_or_else(|lost| lost.into_inner()).clone()
}

pub(super) fn set_names_of_mods(names: CharacterNames) {
    *NAMES_OF_MODS.lock().unwrap_or_else(|lost| lost.into_inner()) = names;
}

/// the text files that aren't in system.jarc; read_game: a file of the game's CPKs
pub fn loose_texts(read_game: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<GameFile> {
    MESSAGES.into_iter().filter_map(|path| Some((path, read_game(path)?))).collect()
}

/// the text file names are looked up in
pub fn main_texts<'a>(system: &'a [u8], loose: &'a [GameFile]) -> Result<&'a [u8], String> {
    for path in MESSAGES {
        if let Some((_, texts)) = loose.iter().find(|(name, _)| *name == path) {
            return Ok(texts);
        }
        if let Some(texts) = jarc::find(system, path)? {
            return Ok(texts);
        }
    }
    Err("the game has no texts".into())
}

const FUSIONS: &str = "battle/pac/ex_fusion_chara_no_param.bin";
const FUSION_ROW: usize = 0x4C;
const FUSION_SKILL: usize = 0xC;
/// five u16: red, blue, purple, yellow, green
const FUSION_ENERGY: usize = 0x10;
const FUSION_RANK: usize = 0x1A;
/// six pairs of u32: what and how much
const FUSION_CONDITIONS: usize = 0x1C;
const MOST_CONDITIONS: usize = 6;
/// the created hero
const HERO: u32 = 0;
/// before a character's key, for the hero's fusion the loader makes; no key of a package has a colon
const HERO_FUSION: &str = "hero:";

/// a new character, or changes to one of the game's
pub struct Character {
    pub key: String,
    /// a game character's id: the new one starts as a copy of it
    pub like: Option<Value>,
    /// or the one that is changed
    pub replace: Option<Value>,
    pub name: Option<String>,
    pub full_name: Option<String>,
    pub description: Option<String>,
    pub icon: Option<Arc<dyn FileData>>,
    pub look: Option<OwnLook>,
    pub listed: bool,
    pub fields: Vec<Field>,
    /// in place of all the moves it would learn
    pub moves: Option<Vec<Learned>>,
    /// joins the party on the title screen ("join": "automatic" in mod.json)
    pub join: bool,
    /// what has to be done before it joins
    pub needs: Vec<super::unlocks::Unlock>,
    /// what it says on the ship (ship_lines.rs)
    pub ship_line: Option<String>,
    /// how the game itself lets it join (recruits.rs)
    pub ways: super::recruits::Ways,
}

/// a move (ex_skill_equip_param +8) a character learns, and at which level
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Learned {
    #[serde(rename = "move")]
    pub id: Value,
    pub level: u32,
}

/// a look only this character has
pub struct OwnLook {
    /// without it, the look of the character it is like
    pub file: Option<Vec<u8>>,
    pub parts: BTreeMap<String, String>,
}

pub struct Fusion {
    pub key: String,
    pub result: Value,
    pub first: Value,
    pub second: Value,
    pub skill: Option<Value>,
    pub rank: Option<Rank>,
    pub energy: Option<Energy>,
    pub conditions: Option<Vec<Condition>>,
}

/// as numbered in the game
#[derive(Deserialize, Clone, Copy)]
pub enum Rank {
    C,
    B,
    A,
    S,
    G,
}

#[derive(Deserialize, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Energy {
    red: u16,
    blue: u16,
    purple: u16,
    yellow: u16,
    green: u16,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    #[serde(rename = "type")]
    kind: ConditionKind,
    value: Value,
}

/// as numbered in the game
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum ConditionKind {
    FirstLevel = 1,
    SecondLevel,
    StoryEvent,
    SubEvent,
    Defeated,
    FirstFusedWith,
    SecondFusedWith,
    FirstKnows,
    SecondKnows,
    AlliesOver,
    Title,
    HistorySeen,
    HasAlly,
}

/// a character's id, for good
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CharacterSlot {
    #[serde(rename = "mod")]
    pub owner: String,
    pub key: String,
    /// the mod's name, for people
    pub name: String,
    pub id: String,
}

impl CharacterSlot {
    pub fn number(&self) -> Option<u32> {
        u32::from_str_radix(self.id.strip_prefix("0x")?, 16).ok()
    }
}

/// an EX fusion's position after the game's own is its place in the list, for good
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FusionSlot {
    #[serde(rename = "mod")]
    pub owner: String,
    pub key: String,
    /// the mod's name, for people
    pub name: String,
    /// is the created hero in it? then it has a mark in the save, also when the mod is off
    pub hero: bool,
}

/// the row that has this word at `at`
pub(super) fn row_with(table: &[u8], size: usize, at: usize, value: u32) -> Option<&[u8]> {
    table.chunks_exact(size).find(|row| word(row, at) == value)
}

fn learn_row(id: u32, moves: &[Learned], ids: &Ids) -> Result<[u8; LEARN_ROW], String> {
    if moves.len() > MOST_MOVES {
        return Err(format!("it has {} moves, the game has room for {MOST_MOVES}", moves.len()));
    }
    let mut row = [0; LEARN_ROW];
    put_word(&mut row, 0, id);
    put_word(&mut row, 4, ANY_HERO);
    for (n, learned) in moves.iter().enumerate() {
        put_word(&mut row, LEARN_PAIRS + n * 8, whole(&learned.id, 4, ids)?);
        put_word(&mut row, LEARN_PAIRS + n * 8 + 4, learned.level);
    }
    Ok(row)
}

/// a place in the table that nothing can use, so that those after it keep theirs
fn dead_fusion(hero: bool) -> [u8; FUSION_ROW] {
    let mut row = [0; FUSION_ROW];
    put_word(&mut row, 0, if hero { HERO } else { UNUSED_FILLER });
    put_word(&mut row, 4, if hero { HERO } else { UNUSED_FILLER });
    put_word(&mut row, 8, UNUSED_FILLER);
    if hero {
        // the fusion screen (3D6494) shows it only under a fusion w/ the filler, which there is none of
        put_word(&mut row, FUSION_CONDITIONS, ConditionKind::FirstFusedWith as u32);
        put_word(&mut row, FUSION_CONDITIONS + 4, UNUSED_FILLER);
    }
    row
}

fn is_pair(row: &[u8], first: u32, second: u32) -> bool {
    let pair = (word(row, 4), word(row, 8));
    pair == (first, second) || pair == (second, first)
}

impl Tables {
    /// the id of a package's character, a new one gets its place here
    pub fn character_id(&mut self, owner: &str, title: &str, character: &Character) -> Result<u32, String> {
        let like = match (&character.like, &character.replace) {
            (Some(id), None) | (None, Some(id)) => whole(id, 4, &HashMap::new())?,
            _ => return Err("a character needs either \"like\" or \"replace\"".into()),
        };
        let base = self.rows(BASE, BASE_ROW)?.clone();
        let filler = row_with(&base, BASE_ROW, 0, UNUSED_FILLER).ok_or("the game has no places for new characters")?;
        // the game's own character 0x2270 has the fillers' name too, but a number in the list
        let is_filler = |row: &[u8]| word(row, BASE_NAME) == word(filler, BASE_NAME) && row[BASE_NUMBER..BASE_NUMBER + 2] == NO_NUMBER.to_le_bytes();
        // the first two are the created hero
        let mut own = base.chunks_exact(BASE_ROW).skip(2).filter(|row| !is_filler(row));
        if !own.any(|row| word(row, 0) == like) {
            return Err(format!("the game has no character {like:#X}, or not one to use here"));
        }
        if character.replace.is_some() {
            return Ok(like);
        }
        let slots = self.slots.as_mut().map_err(|error| format!("no number for it: {error}"))?;
        let given = slots.characters.iter().find(|slot| slot.owner == owner && slot.key == character.key);
        if let Some(id) = given.and_then(CharacterSlot::number) {
            let row = row_with(&base, BASE_ROW, 0, id);
            let row = row.ok_or_else(|| format!("it is character {id:#X}, which only the American game with its update has"))?;
            // a whole root.jarc or CPK from a mod may have a character of its own there
            return if is_filler(row) { Ok(id) } else { Err(format!("its place, character {id:#X}, is used by another mod")) };
        }
        let taken: HashSet<u32> = slots.characters.iter().filter_map(CharacterSlot::number).chain([UNUSED_FILLER]).collect();
        let mut places = base.chunks_exact(BASE_ROW).skip(FIRST_FILLER).filter(|row| is_filler(row)).map(|row| word(row, 0));
        let free = places.find(|id| !taken.contains(id));
        let id = free.ok_or("no place is left for a new character (the American game with its update has the most)")?;
        slots.characters.push(CharacterSlot { owner: owner.into(), key: character.key.clone(), name: title.into(), id: format!("{id:#X}") });
        Ok(id)
    }

    /// everything about a character but its id; returns its icon
    pub fn change_character(
        &mut self,
        owner: &str,
        title: &str,
        character: &Character,
        ids: &Ids,
        read_game: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<Option<CpkFile>, String> {
        let id = ids[character.key.as_str()];
        let is_new = character.replace.is_none();
        let like = match &character.like {
            Some(like) => whole(like, 4, &HashMap::new())?,
            None => id,
        };
        let base = self.rows(BASE, BASE_ROW)?;
        let index_of = |id: u32| base.chunks_exact(BASE_ROW).position(|row| word(row, 0) == id).ok_or("the character is gone");
        let (index, like_index) = (index_of(id)?, index_of(like)?);
        let mut row = base[like_index * BASE_ROW..][..BASE_ROW].to_vec();
        put_word(&mut row, 0, id);
        self.note_speaker(id, like, word(&row, BASE_LOOK));

        let text = format!("mod:{owner}:{}", character.key);
        if let Some(name) = &character.name {
            put_word(&mut row, BASE_NAME, crc32(text.as_bytes()));
            self.put_message(&text, name)?;
            self.put_message(&format!("{text}{FULL_NAME}"), character.full_name.as_ref().unwrap_or(name))?;
            if let Some(sorted) = self.name_sort()? {
                let rank = self.name_rank(name, sorted)?.to_le_bytes();
                self.put_row(sorted, &[id.to_le_bytes(), rank].concat(), usize::MAX)?;
            }
        } else if is_new || character.full_name.is_some() {
            return Err("it needs a name".into());
        }
        if let Some(description) = &character.description {
            let text = format!("{text}_description");
            put_word(&mut row, BASE_DESCRIPTION, crc32(text.as_bytes()));
            let fitted = fit_description(description);
            if fitted.cut {
                log::warn!("mods: {title}: the description of {} is longer than the Character List shows, its end is left out", character.key);
            }
            self.put_message(&text, &fitted.text)?;
        }
        let mut own_look = None;
        if let Some(look) = &character.look {
            let name = format!("mod_{:08x}", crc32(text.as_bytes()));
            let content = self.own_look(look, word(&row, BASE_LOOK), ids)?;
            put_word(&mut row, BASE_LOOK, crc32(name.as_bytes()));
            self.made.looks.insert(name.clone(), content.clone());
            own_look = Some((name, content));
            if is_new {
                // else a warrior based on Goku would turn into Super Saiyan Goku; "fields" can bring one back
                put_word(&mut row, BASE_TRANSFORMED, 0);
            }
        }
        if is_new {
            let number = if character.listed { (index - NUMBER_BELOW_INDEX) as u16 } else { NO_NUMBER };
            row[BASE_NUMBER..BASE_NUMBER + 2].copy_from_slice(&number.to_le_bytes());
            self.copy_rows(id, like)?;
            let place = if character.listed { format!("No. {number}") } else { "not in the list".into() };
            log::info!("mods: {title}: {} is character {id:#X}, {place}", character.key);
        }
        set_fields(&mut row, &character.fields, ids)?;
        self.put_row(BASE, &row, usize::MAX)?;
        self.set_ways(title, &character.key, id, like, &character.ways)?;
        if let Some(line) = &character.ship_line {
            self.set_ship_line(owner, title, &character.key, id, line)?;
        }
        if let Some(name) = &character.name {
            let number = u16::from_le_bytes([row[BASE_NUMBER], row[BASE_NUMBER + 1]]);
            self.made.names.insert(id, (Some(number).filter(|&number| number != NO_NUMBER), name.clone()));
        }
        if let Some(moves) = &character.moves {
            self.put_row(LEARNS, &learn_row(id, moves, ids)?, usize::MAX)?;
        }

        let path = |index: usize| format!("ui/picture/char_icon_{index:04}.jtex");
        let game_icon = || read_game(&path(like_index)).ok_or_else(|| format!("{like:#X} has no icon to use"));
        let data = match (&character.icon, own_look) {
            (Some(icon), _) => Arc::new(OwnPicture { file: icon.clone(), name: format!("char_icon_{index:04}") }),
            (None, Some((name, look))) => self.made.pictures.picture(&name, &look, game_icon()?),
            (None, None) if is_new => Arc::new(Made(game_icon()?)),
            (None, None) => return Ok(None),
        };
        Ok(Some(CpkFile { path: path(index), add: true, data }))
    }

    /// what other tables have about the character it is like
    fn copy_rows(&mut self, id: u32, like: u32) -> Result<(), String> {
        for (path, size) in MORE_ROWS {
            if let Some(row) = row_with(self.rows(path, size)?, size, 0, like) {
                let mut row = row.to_vec();
                put_word(&mut row, 0, id);
                self.put_row(path, &row, usize::MAX)?;
            }
        }
        // here the id is the second word, the first is a number of the row's own
        let scout = self.rows(SCOUT, SCOUT_ROW)?;
        if let Some(row) = row_with(scout, SCOUT_ROW, 4, like) {
            let number = match row_with(scout, SCOUT_ROW, 4, id) {
                Some(own) => word(own, 0),
                None => scout.chunks_exact(SCOUT_ROW).map(|row| word(row, 0)).max().unwrap_or(0) + 1,
            };
            let mut row = row.to_vec();
            put_word(&mut row, 0, number);
            put_word(&mut row, 4, id);
            self.put_row(SCOUT, &row, usize::MAX)?;
        }
        Ok(())
    }

    /// like: the CRC32 of the name of the look to start from
    pub(super) fn own_look(&mut self, look: &OwnLook, like: u32, ids: &Ids) -> Result<Vec<u8>, String> {
        let mut content = match &look.file {
            Some(file) => file.clone(),
            None => {
                let archive = jarc::find(&self.root, LOOK_ARCHIVE)?.ok_or("the game has no looks")?;
                let name = jarc::id_of(archive, like)?.ok_or("the character it is like has no look of the game's")?;
                self.table(&format!("{LOOKS}{name:08X}"))?.clone()
            }
        };
        if content.len() != LOOK_SIZE {
            return Err(format!("a look has {LOOK_SIZE:#X} bytes, not {:#X}", content.len()));
        }
        set_look_parts(&mut content, &look.parts, ids)?;
        self.show_parts(&mut content)?;
        Ok(content)
    }

    pub(super) fn put_message(&mut self, key: &str, text: &str) -> Result<(), String> {
        if text.contains('\0') {
            return Err("a text can't have a zero in it".into());
        }
        self.made.messages.insert(crc32(key.as_bytes()), text.to_owned());
        Ok(())
    }

    /// the table with the ranks of the names
    fn name_sort(&self) -> Result<Option<&'static str>, String> {
        for path in NAME_SORTS {
            if jarc::find(&self.root, path)?.is_some() {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    /// the changed tables for the root.jarc of another language, which has the same ones but for the ranks of the names:
    /// there the mods' names get the ranks they have in English
    pub fn changed_in(&self, language: &str, root: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
        let mut changed = self.made.changed.clone();
        let own_path = format!("ui/param/name_sort/name_sort_{language}.bin");
        for path in NAME_SORTS {
            let Some(content) = changed.remove(path) else { continue };
            let (Some(before), Some(own)) = (jarc::find(&self.root, path)?, jarc::find(root, &own_path)?) else { continue };
            let known: HashSet<&[u8]> = before.chunks_exact(8).collect();
            let new: Vec<&[u8]> = content.chunks_exact(8).filter(|row| !known.contains(row)).collect();
            let replaced: HashSet<u32> = new.iter().map(|row| word(row, 0)).collect();
            let kept = own.chunks_exact(8).filter(|row| !replaced.contains(&word(row, 0)));
            changed.insert(own_path.clone(), kept.chain(new.iter().copied()).collect::<Vec<_>>().concat());
        }
        Ok(changed)
    }

    /// where a name goes when characters are sorted by name: w/ the last one of the game's that isn't after it
    /// sorted: the table name_sort found
    fn name_rank(&mut self, name: &str, sorted: &str) -> Result<u32, String> {
        if self.names.is_empty() {
            let system = self.system.as_ref().ok_or("the game's texts can't be read")?;
            let texts = messages::all(main_texts(system, &self.loose_texts)?)?;
            let ranks: HashMap<u32, u32> = self.rows(sorted, 8)?.chunks_exact(8).map(|row| (word(row, 0), word(row, 4))).collect();
            let own = self.rows(BASE, BASE_ROW)?.chunks_exact(BASE_ROW).take(FIRST_FILLER);
            // from here on a mod's names don't count, so it doesn't matter which mod comes first
            let named = own.filter_map(|row| Some((texts.get(&word(row, BASE_NAME))?.to_lowercase(), *ranks.get(&word(row, 0))?)));
            self.names = named.collect();
        }
        let name = name.to_lowercase();
        Ok(self.names.iter().filter(|(other, _)| *other <= name).map(|(_, rank)| *rank).max().unwrap_or(0))
    }

    /// likes: the package's new characters and what they are like
    pub fn change_fusion(
        &mut self,
        owner: &str,
        title: &str,
        fusion: &Fusion,
        likes: &HashMap<u32, u32>,
        ids: &Ids,
    ) -> Result<(), String> {
        let (result, first, second) = (whole(&fusion.result, 4, ids)?, whole(&fusion.first, 4, ids)?, whole(&fusion.second, 4, ids)?);
        let base = self.rows(BASE, BASE_ROW)?;
        for id in [result, first, second] {
            if id == UNUSED_FILLER || row_with(base, BASE_ROW, 0, id).is_none() {
                return Err(format!("the game has no character {id:#X}"));
            }
        }
        let hero = first == HERO;
        if first == second || second == HERO || hero != (result == HERO) {
            return Err("it needs two different characters and a result; the created hero (0) has to be the first and is then the result too".into());
        }

        let table = self.rows(FUSIONS, FUSION_ROW)?;
        let in_game = table.chunks_exact(FUSION_ROW).position(|row| is_pair(row, first, second));
        let existing = in_game.map(|index| table[index * FUSION_ROW..][..FUSION_ROW].to_vec());
        // the one to take the rest from: w/ the same result, or w/ the character that is like; all the hero's have the same
        let same = |id: u32| row_with(table, FUSION_ROW, 0, id).filter(|_| !hero).map(<[u8]>::to_vec);
        let model = same(result).or_else(|| same(*likes.get(&result)?));
        let in_mods = self.made.fusions.iter().find(|(_, row)| is_pair(row, first, second)).map(|(place, _)| *place);
        let existing = existing.or_else(|| Some(self.made.fusions[&in_mods?].clone()));
        let complete = fusion.skill.is_some() && fusion.rank.is_some() && fusion.energy.is_some();
        let mut row = match existing {
            Some(row) => row,
            None => {
                let empty = || if complete { Some(vec![0; FUSION_ROW]) } else { None };
                let no_model = "no fusion of the game has this result, so it needs a skill, a rank and energy";
                let mut row = model.or_else(empty).ok_or(no_model)?;
                put_word(&mut row, 4, first);
                put_word(&mut row, 8, second);
                row[FUSION_CONDITIONS..].fill(0);
                // all of the game's have a condition, this one is always met
                put_word(&mut row, FUSION_CONDITIONS, ConditionKind::FirstLevel as u32);
                put_word(&mut row, FUSION_CONDITIONS + 4, 1);
                row
            }
        };
        put_word(&mut row, 0, result);
        if let Some(skill) = &fusion.skill {
            put_word(&mut row, FUSION_SKILL, whole(skill, 4, ids)?);
        }
        if let Some(rank) = fusion.rank {
            row[FUSION_RANK..FUSION_RANK + 2].copy_from_slice(&(rank as u16).to_le_bytes());
        }
        if let Some(Energy { red, blue, purple, yellow, green }) = &fusion.energy {
            for (index, energy) in [red, blue, purple, yellow, green].into_iter().enumerate() {
                row[FUSION_ENERGY + index * 2..][..2].copy_from_slice(&energy.to_le_bytes());
            }
        }
        if let Some(conditions) = &fusion.conditions {
            if !(1..=MOST_CONDITIONS).contains(&conditions.len()) {
                return Err(format!("a fusion has 1 to {MOST_CONDITIONS} conditions"));
            }
            row[FUSION_CONDITIONS..].fill(0);
            for (index, condition) in conditions.iter().enumerate() {
                put_word(&mut row, FUSION_CONDITIONS + index * 8, condition.kind as u32);
                put_word(&mut row, FUSION_CONDITIONS + index * 8 + 4, whole(&condition.value, 4, ids)?);
            }
        }

        if let Some(index) = in_game {
            self.rows(FUSIONS, FUSION_ROW)?[index * FUSION_ROW..][..FUSION_ROW].copy_from_slice(&row);
            log::info!("mods: {title}: {} changes a fusion the game has", fusion.key);
            return Ok(());
        }
        let place = match in_mods {
            Some(place) => {
                log::info!("mods: {title}: {} changes a fusion of a mod above it", fusion.key);
                place
            }
            None => {
                // a character that had the loader's fusion with the hero keeps its place, and w/ it the "done" mark in the save
                let made = match &fusion.second {
                    Value::Text(second) if hero => second.strip_prefix('@').map(|key| format!("{HERO_FUSION}{key}")),
                    _ => None,
                };
                let is_given = |key: &String| self.slots.as_ref().is_ok_and(|slots| slots.fusions.iter().any(|slot| slot.owner == owner && slot.key == *key));
                let key = made.filter(|made| !is_given(&fusion.key) && is_given(made)).unwrap_or_else(|| fusion.key.clone());
                self.fusion_place(owner, title, &key, hero)?
            }
        };
        self.made.fusions.insert(place, row);
        self.check_fusions_of(first)?;
        self.check_fusions_of(second)
    }

    /// an EX fusion of the created hero with a package's new character, unless the package has one: every character of the
    /// game's list has it, and without it neither the game nor the Save Editor can fuse the two (user 2026-12-23, Majin Kuu)
    /// skill, rank and energy are those of the character it is like. It needs no level or anything else: whoever makes a character
    /// didn't choose what the other one needs (user 2026-12-28), and can say what it does need in an ex_fusion of their own
    pub fn hero_fusion(&mut self, owner: &str, title: &str, character: &Character, id: u32, like: u32) -> Result<(), String> {
        let table = self.rows(FUSIONS, FUSION_ROW)?;
        let of_hero = |row: &&[u8]| word(row, 0) == HERO && word(row, 4) == HERO;
        if table.chunks_exact(FUSION_ROW).any(|row| is_pair(row, HERO, id)) || self.made.fusions.values().any(|row| is_pair(row, HERO, id)) {
            return Ok(());
        }
        let table = self.rows(FUSIONS, FUSION_ROW)?;
        let model = table.chunks_exact(FUSION_ROW).find(|row| of_hero(row) && word(row, 8) == like);
        let mut row = model.or_else(|| table.chunks_exact(FUSION_ROW).find(of_hero)).ok_or("the game has no fusion of the hero")?.to_vec();
        put_word(&mut row, 8, id);
        // always met, all of the game's have at least one
        row[FUSION_CONDITIONS..].fill(0);
        put_word(&mut row, FUSION_CONDITIONS, ConditionKind::FirstLevel as u32);
        put_word(&mut row, FUSION_CONDITIONS + 4, 1);
        let places = self.slots.as_ref().map_or(0, |slots| slots.fusions.len());
        let place = self.fusion_place(owner, title, &format!("{HERO_FUSION}{}", character.key), true)?;
        self.made.fusions.insert(place, row);
        let fits = self.check_fusions_of(HERO);
        if fits.is_err() {
            self.made.fusions.remove(&place);
            // a new place stays taken for good, so none is kept for what doesn't fit
            if let Ok(slots) = self.slots.as_mut() {
                slots.fusions.truncate(places.max(place));
            }
        }
        fits
    }

    fn fusion_place(&mut self, owner: &str, title: &str, key: &str, hero: bool) -> Result<usize, String> {
        let slots = self.slots.as_mut().map_err(|error| format!("no place for it: {error}"))?;
        // one that changed between hero and not is another fusion
        let given = slots.fusions.iter().position(|slot| slot.owner == owner && slot.key == key && slot.hero == hero);
        Ok(given.unwrap_or_else(|| {
            slots.fusions.push(FusionSlot { owner: owner.into(), key: key.into(), name: title.into(), hero });
            slots.fusions.len() - 1
        }))
    }

    /// the game's arrays have room for so many (mods/ex_fusion_capacity)
    fn check_fusions_of(&mut self, id: u32) -> Result<(), String> {
        let takes_part = |row: &[u8]| word(row, 4) == id || word(row, 8) == id;
        let in_game = self.rows(FUSIONS, FUSION_ROW)?.chunks_exact(FUSION_ROW).filter(|row| takes_part(row)).count();
        let (added, most) = if id == HERO {
            // the dead ones count too
            (self.slots.as_ref().map_or(0, |slots| slots.fusions.iter().filter(|slot| slot.hero).count()), character_limit::hero_fusions())
        } else {
            (self.made.fusions.values().filter(|row| takes_part(row)).count(), character_limit::FUSIONS)
        };
        if in_game + added > most {
            return Err(format!("the game has room for {most} fusions of character {id:#X}, this is one more"));
        }
        Ok(())
    }

    /// Fusions may have the result of another EX fusion as a member (mods/ex_fusion_release lets the game keep him while he is inside), but
    /// not in a circle: somebody who is made of himself could never be made
    fn leave_out_circles(&mut self) -> Result<(), String> {
        if self.made.fusions.is_empty() {
            return Ok(());
        }
        let table = self.rows(FUSIONS, FUSION_ROW)?;
        let members = |row: &[u8]| (word(row, 0), [word(row, 4), word(row, 8)]);
        let mut made_of: HashMap<u32, Vec<u32>> = HashMap::new();
        for (result, both) in table.chunks_exact(FUSION_ROW).map(members).filter(|(result, _)| *result != HERO) {
            made_of.entry(result).or_default().extend(both);
        }
        let names = &self.made.names;
        let name = |id: u32| names.get(&id).map_or_else(|| format!("character {id:#X}"), |(_, name)| name.clone());
        self.made.fusions.retain(|_, row| {
            let (result, both) = members(row);
            if result == HERO {
                return true;
            }
            let (mut inside, mut seen) = (both.to_vec(), HashSet::new());
            while let Some(id) = inside.pop() {
                if id == result {
                    let [first, second] = both.map(name);
                    log::warn!("mods: the EX fusion of {first} and {second} into {result} is left out: {result} is needed for it", result = name(result));
                    return false;
                }
                if seen.insert(id) {
                    inside.extend(made_of.get(&id).into_iter().flatten());
                }
            }
            made_of.entry(result).or_default().extend(both);
            true
        });
        Ok(())
    }

    /// the fusion table w/ the mods' fusions at the end; no row is needed after the last one in use
    pub fn finish_fusions(&mut self) -> Result<(), String> {
        self.leave_out_circles()?;
        let Some(last) = self.made.fusions.keys().next_back().copied() else { return Ok(()) };
        let slots = self.slots.as_ref().map_err(Clone::clone)?;
        let mut rows = Vec::new();
        for (place, slot) in slots.fusions.iter().enumerate().take(last + 1) {
            match self.made.fusions.get(&place) {
                Some(row) => rows.extend(row),
                None => rows.extend(dead_fusion(slot.hero)),
            }
        }
        self.rows(FUSIONS, FUSION_ROW)?.extend(rows);
        Ok(())
    }

    /// the looks of their own go into the archive of looks, w/ the changes the others have
    pub fn finish_looks(&mut self) -> Result<(), String> {
        if self.made.looks.is_empty() {
            return Ok(());
        }
        let mut changed = BTreeMap::new();
        self.made.changed.retain(|path, content| match path.strip_prefix(LOOKS) {
            Some(name) => {
                changed.insert(name.to_owned(), std::mem::take(content));
                false
            }
            None => true,
        });
        let archive = jarc::find(&self.root, LOOK_ARCHIVE)?.ok_or("the game has no looks")?;
        let archive = jarc::rebuild(archive, &changed)?;
        let nameless = |(name, content): (&String, &Vec<u8>)| jarc::Nameless {
            id: crc32(format!("{name}.bin").as_bytes()),
            order: crc32(name.as_bytes()),
            content: content.clone(),
        };
        let added: Vec<_> = self.made.looks.iter().map(nameless).collect();
        self.made.changed.insert(LOOK_ARCHIVE.into(), jarc::add(&archive, &added)?);
        Ok(())
    }

    /// system.jarc w/ the mods' texts and the files of texts outside it, those the game has; the same texts in all languages
    pub fn finish_messages(&self) -> Result<Vec<GameFile>, String> {
        if self.made.messages.is_empty() {
            return Ok(Vec::new());
        }
        let system = self.system.as_ref().ok_or("the game's texts can't be read")?;
        let mut files = BTreeMap::new();
        for path in MESSAGES {
            if let Some(texts) = jarc::find(system, path)? {
                files.insert(path.to_owned(), messages::add(texts, &self.made.messages)?);
            }
        }
        let mut done = Vec::new();
        if !files.is_empty() {
            done.push((SYSTEM, jarc::rebuild(system, &files)?));
        }
        for (path, texts) in &self.loose_texts {
            done.push((*path, messages::add(texts, &self.made.messages)?));
        }
        if done.is_empty() {
            return Err("the game has no texts".into());
        }
        Ok(done)
    }
}

/// A text as the game can show it. The game breaks no lines itself: its own texts have theirs written in, and
/// one without them is a single line that runs through the whole screen (Majin Kuu, user 2026-12-24).
struct Fitted {
    text: String,
    /// the end didn't fit
    cut: bool,
}

/// the longest line of the game's own English descriptions has 35 letters, few have more than 31, and all but one stay within
/// five lines, which fill the box (counted in the running game's texts, 2026-12-24)
const LONGEST_LINE: usize = 35;
const WRAPPED_LINE: usize = 30;
const MOST_LINES: usize = 5;

fn fit_description(description: &str) -> Fitted {
    fit_into(description, &Room { longest: LONGEST_LINE, wrapped: WRAPPED_LINE, lines: MOST_LINES, own_lines: MOST_LINES + 1 })
}

/// how much text fits somewhere, in letters and lines
pub(super) struct Room {
    /// a line that the author broke
    pub longest: usize,
    /// one that is broken here
    pub wrapped: usize,
    pub lines: usize,
    /// lines of the author's own
    pub own_lines: usize,
}

/// the text, and whether its end is left out
pub(super) fn fitted(text: &str, room: &Room) -> (String, bool) {
    let Fitted { text, cut } = fit_into(text, room);
    (text, cut)
}

fn fit_into(description: &str, room: &Room) -> Fitted {
    // Japanese letters and the like are twice as wide
    let wide = |letter: char| if letter >= '\u{2E80}' { 2 } else { 1 };
    let width = |text: &str| text.chars().map(wide).sum::<usize>();
    let text = description.replace("\r\n", "\n");
    let text = text.trim_end();
    if text.lines().count() <= room.own_lines && text.lines().all(|line| width(line) <= room.longest) {
        return Fitted { text: text.to_owned(), cut: false };
    }
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.lines().filter(|line| !line.trim().is_empty()) {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && width(&line) + 1 + width(word) > room.wrapped {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            // a word that is longer than a line, or a text without spaces
            for letter in word.chars() {
                if width(&line) + wide(letter) > room.wrapped {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(letter);
            }
        }
        lines.push(line);
    }
    if lines.len() <= room.lines {
        return Fitted { text: lines.join("\n"), cut: false };
    }
    lines.truncate(room.lines);
    let shown = lines.join("\n");
    // whole sentences, if they fill at least half of the box
    let sentence = shown.char_indices().filter(|(_, letter)| matches!(letter, '.' | '!' | '?' | '\u{3002}'))
        .map(|(at, letter)| at + letter.len_utf8())
        .filter(|&end| shown[end..].chars().next().is_none_or(|next| next.is_whitespace() || shown[..end].ends_with('\u{3002}')))
        .next_back();
    let text = match sentence {
        Some(end) if end * 2 >= shown.len() => shown[..end].to_owned(),
        _ => {
            let last = lines.last_mut().expect("it has lines");
            while width(last) + 3 > room.wrapped {
                last.pop();
            }
            let kept = last.trim_end_matches(|letter: char| letter.is_whitespace() || letter == ',').len();
            last.truncate(kept);
            last.push_str("...");
            lines.join("\n")
        }
    };
    Fitted { text, cut: true }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_fits_the_box() {
        // lines the author made stay as they are
        let own = "Goku after he was turned back\ninto a kid by the Black Star\nDragon Balls.";
        assert_eq!(fit_description(own).text, own);
        // one line that is a little too long
        let tora = fit_description("A Saiyan warrior who was part of Bardock's team.");
        assert_eq!((tora.text.as_str(), tora.cut), ("A Saiyan warrior who was part\nof Bardock's team.", false));
        // far too much: whole sentences where that fills the box, else as much as there is room for
        let kuu = "Kuu is fairly intelligent and an excellent judge of character, as well as being aware of any of his potential failings. \
                   Upon being crowned as Supreme Demon King, he immediately recruited all the capable people around him.";
        let fitted = fit_description(kuu);
        assert!(fitted.cut && fitted.text.ends_with("potential\nfailings."), "{}", fitted.text);
        let endless = fit_description(&"many words without an end ".repeat(20));
        assert!(endless.cut && endless.text.ends_with("..."), "{}", endless.text);
        // no spaces, and letters twice as wide
        let japanese = fit_description(&"\u{609F}\u{7A7A}".repeat(20));
        assert_eq!(japanese.text.lines().map(|line| line.chars().count()).collect::<Vec<_>>(), [15, 15, 10]);
        for text in [&tora, &fitted, &endless, &japanese] {
            assert!(text.text.lines().count() <= MOST_LINES && text.text.lines().all(|line| line.chars().count() <= WRAPPED_LINE));
        }
    }
}

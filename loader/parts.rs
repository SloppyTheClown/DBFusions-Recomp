//! what mod packages change in the game's tables: new or replaced parts, characters' looks, fields of rows; characters.rs has the
//! characters and EX fusions, battle.rs the in-battle fusions and transformations
//! all of it is in pac/root.jarc, which is changed in memory; the numbers given to new parts are kept in <data>/slots.json:
//! a part has the number it got first for good, whatever happens to the order or the mod's version, as saves hold it
//! format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use zakuro_fs::cpk_layer::{CpkFile, FileData};

use super::battle::{BattleFusion, Form};
use super::moves::Move;
use super::characters::{Character, CharacterSlot, Fusion, FusionSlot, GameFile};
use super::pictures::Album;
use super::move_fusions::{without_pair, MoveFusion};
use super::ship_lines::{ShipLine, Speaker};
use super::unlocks::{order_of_forms, text_of, Of, Unlock};
use super::{jarc, placed, Need, Place};

pub const ROOT: &str = "pac/root.jarc";
/// root.jarc for the other languages of the European game with its update, each a whole one
pub const OTHER_ROOTS: [(&str, &str); 4] =
    [("de", "pac/root_de.jarc"), ("es", "pac/root_es.jarc"), ("fr", "pac/root_fr.jarc"), ("it", "pac/root_it.jarc")];
/// has the texts
pub const SYSTEM: &str = "pac/system.jarc";
const PARAM: &str = "chara/param/";
/// the looks, entries are named by the CRC32 of the look's name and .bin
pub const LOOKS: &str = "chara/param/configure.jarc/";
pub const LOOK_SIZE: usize = 0x120;
/// where a look has its part ids: body, leg, head, hair, face, exfp, item, as numbered in ids
pub(super) const LOOK_PARTS: usize = 0xF8;
/// row sizes of part_*, part_v*, make_*
pub(super) const PART_ROW: usize = 0x1C;
pub(super) const SHOWN_ROW: usize = 0xF4;
const MAKE_ROW: usize = 0x30;
/// what comes after a part_* row's id
pub const PART_FIELDS: usize = PART_ROW - 4;
/// in a part_v* row: the part_* ids, one per body type (58A818)
pub(super) const SHOWN_PARTS: Range<usize> = 0x18..0x34;
/// in a part_v* row: 1 = it wins over a part w/ 0 when the created hero does an EX fusion (428610)
const SHOWN_PRIORITY: usize = 0x50;
/// from here to its end a row has colours, -1 = none of its own
const SHOWN_COLOURS: usize = 0x58;
/// in a make_* row: for which races and sexes it is listed (58CB2C)
const MAKE_FLAGS: Range<usize> = 0x26..0x2F;
/// rows the game has room for in a part table, and entries in a list of the creation screen
const MAX_PARTS: usize = 2048;
const MAX_CHOICES: usize = 200;
const SLOTS_FORMAT: u32 = 1;
pub(super) const NO_PART: u32 = u32::MAX;
/// a look has a part of each of these: body, leg, head, hair, face
const LOOK_KINDS: usize = 5;

/// the parts a package can have, as numbered in part ids
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Body = 1,
    Leg,
    Head,
    Hair,
    Face,
}

/// all kinds of part ids, the table at 6FC1DC
pub(super) const KINDS: [&str; 15] =
    ["", "body", "leg", "head", "hair", "face", "exfp", "item", "vbody", "vleg", "vhead", "vhair", "vface", "vexfp", "vitem"];
/// from a kind to the one of its part_v* ids
pub(super) const SHOWN: u32 = 7;
/// the tables at 6FC624 and 6FC634
const SEXES: [&str; 3] = ["m", "f", "mask"];
const LETTERS: [&str; 10] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "mask"];
/// the bits of kind, file number and variant: two of our parts never have the same
const NUMBER_BITS: u32 = 0x1F_FFFF;

impl Kind {
    pub fn name(self) -> &'static str {
        KINDS[self as usize]
    }

    /// the file numbers new parts get: the game's end at 70 (510 for hair and face), the Model Parts Expansion has 25 and 4xx below 450
    fn numbers(self) -> Range<u32> {
        if is_short(self.name()) {
            450..500
        } else {
            90..100
        }
    }

    /// the variants new parts get, a0 to y9; only the letter counts for hair and face
    fn variants(self) -> impl Iterator<Item = u32> + Clone {
        (0..250).step_by(if is_short(self.name()) { 10 } else { 1 })
    }

    /// what comes after the id in most of the game's rows for such a part
    fn usual_fields(self) -> [u8; PART_FIELDS] {
        let (ones, last) = match self {
            Kind::Body => (5..6, 6),
            Kind::Leg => (5..6, NO_PART),
            Kind::Head | Kind::Hair | Kind::Face => (5..15, NO_PART),
        };
        let mut fields = [0; PART_FIELDS];
        fields[ones].fill(1);
        put_word(&mut fields, PART_FIELDS - 4, last);
        fields
    }
}

/// names with only a number and a letter
fn is_short(kind: &str) -> bool {
    matches!(kind, "hair" | "face" | "vhair" | "vface")
}

/// a part's id from its name, the fields as in modkit/part_id.py
pub fn part_id(name: &str) -> Option<u32> {
    let index = |list: &[&str], text: &str| list.iter().position(|entry| *entry == text).map(|at| at as u32);
    let digits = |text: &str| -> Option<u32> {
        if text.bytes().all(|byte| byte.is_ascii_digit()) {
            text.parse().ok()
        } else {
            None
        }
    };
    let letter = |text: &str| -> Option<u32> {
        match text.as_bytes() {
            [byte @ b'a'..=b'z'] => Some((byte - b'a') as u32),
            _ => None,
        }
    };
    let parts: Vec<&str> = name.split('_').collect();
    let (kind, number, variant, rest) = match parts[..] {
        [kind, number] if is_short(kind) && number.len() == 4 => (kind, digits(number.get(..3)?)?, letter(number.get(3..)?)? * 10, 0),
        [kind, number, variant, sex, kin, digit] if !is_short(kind) && variant.len() == 2 && digit.len() == 1 => {
            let variant = letter(variant.get(..1)?)? * 10 + digits(variant.get(1..)?)?;
            (kind, digits(number)?, variant, index(&SEXES, sex)? << 21 | index(&LETTERS, kin)? << 23 | digits(digit)? << 27)
        }
        _ => return None,
    };
    // all bits set stand for any number and any variant
    let plain = !kind.is_empty() && number < 0x1FF && variant < 0xFF;
    Some(index(&KINDS, kind)? | number << 4 | variant << 13 | rest).filter(|_| plain)
}

/// is it the name of such a part?
pub fn is_part_of(kind: Kind, name: &str) -> bool {
    part_id(name).is_some_and(|id| id & 15 == kind as u32)
}

pub fn part_name(id: u32) -> String {
    let of = |list: &[&'static str], at: u32| list.get(at as usize).copied().unwrap_or("?");
    let kind = of(&KINDS, id & 15);
    let (number, variant) = (id >> 4 & 0x1FF, id >> 13 & 0xFF);
    let letter = (b'a' + (variant / 10) as u8) as char;
    if is_short(kind) {
        return format!("{kind}_{number:03}{letter}");
    }
    format!("{kind}_{number:02}_{letter}{}_{}_{}_{}", variant % 10, of(&SEXES, id >> 21 & 3), of(&LETTERS, id >> 23 & 15), id >> 27 & 15)
}

/// the tables whose rows can be changed: in root.jarc, each w/ the size of a row, which starts with an id no other row has
const TABLES: [(&str, usize); 20] = [
    ("chara/param/base_param.bin", 0x54),
    ("chara/param/base_param_system.bin", 0x54),
    ("chara/param/chara_voice_param.bin", 0x19C),
    ("chara/param/make_voice_param.bin", 0x14),
    ("chara/param/make_cloth_param.bin", MAKE_ROW),
    ("chara/param/make_face_param.bin", MAKE_ROW),
    ("chara/param/make_hair_param.bin", MAKE_ROW),
    ("chara/param/part_body.bin", PART_ROW),
    ("chara/param/part_leg.bin", PART_ROW),
    ("chara/param/part_head.bin", PART_ROW),
    ("chara/param/part_hair.bin", PART_ROW),
    ("chara/param/part_face.bin", PART_ROW),
    ("chara/param/part_vbody.bin", SHOWN_ROW),
    ("chara/param/part_vleg.bin", SHOWN_ROW),
    ("chara/param/part_vhead.bin", SHOWN_ROW),
    ("battle/pac/ex_skill_fusion_param.bin", 0xC),
    ("battle/pac/ex_skill_equip_param.bin", 0x3C),
    ("battle/pac/skill_param.bin", 0x40),
    ("battle/pac/ailment_param.bin", 0x70),
    ("battle/pac/scout_param.bin", 0x48),
];

/// a part of a package
pub struct Part {
    pub key: String,
    pub kind: Kind,
    /// its model, or a face's textures: what the part's name is followed by, and the content
    pub files: Vec<(&'static str, Arc<dyn FileData>)>,
    /// the name it had, for the fields of the id besides the number
    pub name: Option<String>,
    pub fields: Option<[u8; PART_FIELDS]>,
    pub place: Place,
    /// the game's part it can replace
    pub replace: Option<String>,
    pub creation: Option<Creation>,
}

/// lists a new hair or face in the creation screen
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Creation {
    /// a part of the game whose colours it starts with
    pub like: Option<String>,
}

/// changes a character's look
pub struct Look {
    pub key: String,
    /// the look's name, such as 074a
    pub character: String,
    /// the whole look, without it only the parts are changed
    pub file: Option<Vec<u8>>,
    pub parts: BTreeMap<String, String>,
}

/// changes fields of a table's rows
pub struct Rows {
    pub key: String,
    pub table: String,
    pub rows: Vec<Row>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub id: Value,
    pub fields: Vec<Field>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub at: usize,
    #[serde(rename = "type")]
    kind: FieldKind,
    value: Value,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum FieldKind {
    U8,
    U16,
    U32,
    F32,
}

/// a number, or a text: 0x..., a part's name, or @ and the key of one of the package's parts or characters
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Value {
    Whole(i64),
    Real(f64),
    Text(String),
}

#[derive(Default)]
pub struct Changes {
    pub parts: Vec<Part>,
    pub looks: Vec<Look>,
    pub rows: Vec<Rows>,
    pub characters: Vec<Character>,
    pub fusions: Vec<Fusion>,
    pub battle_fusions: Vec<BattleFusion>,
    pub forms: Vec<Form>,
    pub moves: Vec<Move>,
    pub move_fusions: Vec<MoveFusion>,
    pub ship_lines: Vec<ShipLine>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        let no_battle = self.battle_fusions.is_empty() && self.forms.is_empty() && self.moves.is_empty() && self.move_fusions.is_empty();
        let no_people = self.characters.is_empty() && self.fusions.is_empty() && self.ship_lines.is_empty();
        self.parts.is_empty() && self.looks.is_empty() && self.rows.is_empty() && no_people && no_battle
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Slots {
    format: u32,
    pub parts: Vec<Slot>,
    // left out while empty, so that a program from before them reads the file
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<CharacterSlot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fusions: Vec<FusionSlot>,
}

/// a number given to a part, for good
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    #[serde(rename = "mod")]
    pub owner: String,
    pub key: String,
    /// the mod's name, for people
    name: String,
    pub part: String,
}

impl Slots {
    pub fn read(path: &Path) -> Result<Slots, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Slots { format: SLOTS_FORMAT, parts: Vec::new(), characters: Vec::new(), fusions: Vec::new() })
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let slots: Slots = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| format!("{}: {error}", path.display()))?;
        if slots.format != SLOTS_FORMAT {
            return Err(format!("{} has format {}, this program reads {SLOTS_FORMAT}", path.display(), slots.format));
        }
        if let Some(slot) = slots.parts.iter().find(|slot| part_id(&slot.part).is_none()) {
            return Err(format!("{}: {:?} is not a part", path.display(), slot.part));
        }
        if let Some(slot) = slots.characters.iter().find(|slot| slot.number().is_none()) {
            return Err(format!("{}: {:?} is not a character", path.display(), slot.id));
        }
        Ok(slots)
    }

    /// all or nothing: without this file the numbers in saves mean nothing
    fn write(&self, path: &Path) -> Result<(), String> {
        write_json(self, path)
    }
}

/// through a second file, so that a crash can't leave half of it
pub fn write_json(content: &impl Serialize, path: &Path) -> Result<(), String> {
    let text = serde_json::to_string_pretty(content).map_err(|error| error.to_string())? + "\n";
    let temporary = path.with_extension("json.tmp");
    let written = std::fs::File::create(&temporary).and_then(|mut file| {
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        file.sync_all()
    });
    written.and_then(|()| std::fs::rename(&temporary, path)).map_err(|error| format!("{}: {error}", path.display()))
}

/// what the mods so far have made
#[derive(Clone, Default)]
pub struct Made {
    /// root.jarc's files, changed
    pub changed: BTreeMap<String, Vec<u8>>,
    /// looks to add, by name
    pub looks: BTreeMap<String, Vec<u8>>,
    /// for the characters w/o one
    pub pictures: Album,
    /// texts to add, by their hash
    pub messages: BTreeMap<u32, String>,
    /// rows of the EX fusion table after the game's own, by their place there
    pub fusions: BTreeMap<usize, Vec<u8>>,
    /// the characters the mods named
    pub names: super::characters::CharacterNames,
    /// the transformations for the game's code, each as the text it reads (battle.rs)
    pub forms: Vec<String>,
    /// the moves that characters have in battles, for the game's code (moves.rs)
    pub moves: Vec<String>,
    /// the new moves that are in no slot, by their general ids
    pub always: Vec<u32>,
    /// the moves that characters can be taught into a slot, the same way
    pub learned: Vec<String>,
    /// what has to be done before somebody has a form or move, for the game's code (unlocks.rs)
    pub needs: Vec<String>,
    /// and before a character joins on its own: its id and what joins.step reads
    pub join_needs: Vec<(u32, String)>,
    /// the characters whose line on the ship isn't the game's, by their ids (ship_lines.rs)
    pub speakers: BTreeMap<u32, Speaker>,
    /// their versions, for the save code (ex_save.rs)
    pub versions: Vec<crate::ex_save::Version>,
    /// files of the field's archive, changed (recruits.rs)
    pub field: BTreeMap<String, Vec<u8>>,
}

/// the numbers "@" stands for: a mod's own by their keys, those of the mods it needs by "<mod's id>/<key>"
pub type Ids = HashMap<String, u32>;

/// root.jarc as the mods so far have changed it
pub struct Tables {
    pub root: Vec<u8>,
    /// system.jarc, only there when a mod has texts
    pub system: Option<Vec<u8>>,
    /// the files of texts that aren't in system.jarc, when a mod has texts
    pub loose_texts: Vec<GameFile>,
    /// those of OTHER_ROOTS the game has, by their language
    pub other_roots: Vec<(&'static str, GameFile)>,
    /// those of ship_lines::ARCHIVES the game has, when a mod has a character or a line
    pub ship_archives: Vec<GameFile>,
    /// those of recruits::ARCHIVES the game has, when a mod's character is met in the field or is a mission's reward
    pub field: Vec<GameFile>,
    pub made: Made,
    /// the game's character names and their ranks in that order, from the first time they are needed
    pub names: Vec<(String, u32)>,
    /// an error when the file is there but can't be used, it is never written over then
    pub slots: Result<Slots, String>,
    slots_path: PathBuf,
    /// by the mod's id, for the mods that need it
    ids: HashMap<String, Ids>,
    /// the new characters that join the party on their own, for FUSIONS_JOIN
    pub joins: Vec<u32>,
}

impl Tables {
    pub fn new(root: Vec<u8>, system: Option<Vec<u8>>, data_dir: &Path, pictures: Album) -> Tables {
        let slots_path = data_dir.join("slots.json");
        let made = Made { pictures, ..Made::default() };
        Tables {
            root,
            system,
            loose_texts: Vec::new(),
            other_roots: Vec::new(),
            ship_archives: Vec::new(),
            field: Vec::new(),
            made,
            names: Vec::new(),
            slots: Slots::read(&slots_path),
            slots_path,
            ids: HashMap::new(),
            joins: Vec::new(),
        }
    }

    /// makes a mod's changes, all or none; returns the files its parts and characters need in the CPKs
    /// places: what the player chose for parts that can be new or a replacement; read_game: a file of the game's CPKs
    pub fn apply(
        &mut self,
        owner: &str,
        title: &str,
        needs: &[Need],
        changes: &Changes,
        places: &BTreeMap<String, Place>,
        read_game: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<Vec<CpkFile>, String> {
        let before = (self.made.clone(), self.slots.clone());
        let result = self.try_apply(owner, title, needs, changes, places, read_game).and_then(|files| {
            match &self.slots {
                Ok(_) if self.slots == before.1 => {}
                Ok(slots) => slots.write(&self.slots_path)?,
                _ => {}
            }
            Ok(files)
        });
        if result.is_err() {
            (self.made, self.slots) = before;
        }
        result
    }

    /// the archives with the changes: root.jarc and system.jarc, those that have any
    pub fn finish(mut self) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
        self.finish_fusions()?;
        self.part_looks_of_speakers()?;
        let mut archives = self.finish_ship_lines()?;
        self.finish_field(&mut archives)?;
        self.finish_looks()?;
        if !self.made.changed.is_empty() {
            archives.push((ROOT, jarc::rebuild(&self.root, &self.made.changed)?));
            for (language, (path, root)) in &self.other_roots {
                archives.push((*path, jarc::rebuild(root, &self.changed_in(language, root)?)?));
            }
        }
        archives.extend(self.finish_messages()?);
        self.made.pictures.finish();
        Ok(archives)
    }

    fn try_apply(
        &mut self,
        owner: &str,
        title: &str,
        needs: &[Need],
        changes: &Changes,
        places: &BTreeMap<String, Place>,
        read_game: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<Vec<CpkFile>, String> {
        let mut files = Vec::new();
        let mut ids = Ids::new();
        for need in needs {
            let others = self.ids.get(&need.id).into_iter().flatten();
            ids.extend(others.map(|(key, &id)| (format!("{}/{key}", need.id), id)));
        }
        for part in &changes.parts {
            let choice = places.get(&part.key);
            let place = placed(part.place, &part.replace, choice);
            if place != choice.copied().unwrap_or(part.place) {
                log::warn!("mods: {title}: {} replaces no part, it stays a new one", part.key);
            }
            let id = match (&part.replace, place) {
                (Some(replaced), Place::Replace) => self.existing_part(part.kind, replaced),
                _ => self.new_part(owner, title, part),
            };
            let id = id.map_err(|error| format!("{}: {error}", part.key))?;
            let name = part_name(id);
            log::info!("mods: {title}: {} is {name}", part.key);
            let folder = if part.kind == Kind::Face { "face" } else { &name };
            for (ending, data) in &part.files {
                files.push(CpkFile { path: format!("chara/{folder}/{name}{ending}"), add: true, data: data.clone() });
            }
            // the textures of a face that the mod leaves as they are in the face it was made from
            if let (Kind::Face, Place::New, Some(from)) = (part.kind, place, &part.replace) {
                for ending in ["_em.jtex", "_mm.jtex"].into_iter().filter(|ending| !part.files.iter().any(|(own, _)| own == ending)) {
                    if let Some(content) = read_game(&format!("chara/face/{from}{ending}")) {
                        files.push(CpkFile { path: format!("chara/face/{name}{ending}"), add: true, data: Arc::new(super::Made(content)) });
                    }
                }
            }
            ids.insert(part.key.clone(), id);
        }
        // all ids first, the characters' own fields may name each other
        for character in &changes.characters {
            let id = self.character_id(owner, title, character).map_err(|error| format!("{}: {error}", character.key))?;
            ids.insert(character.key.clone(), id);
            if character.join && character.replace.is_none() && !self.joins.contains(&id) {
                self.joins.push(id);
            }
        }
        let waiting: Vec<(&str, &[Unlock])> = changes.forms.iter().map(|form| (form.key.as_str(), &form.needs[..])).collect();
        let order = order_of_forms(&waiting)?;
        // its copy: the numbers of this package are all there now
        let named = ids.clone();
        let known = self.known_to_needs(owner, changes, &order, &named, read_game)?;
        for character in changes.characters.iter().filter(|character| !character.needs.is_empty()) {
            let text = text_of(&character.needs, Of::Character, &known).map_err(|error| format!("{}: {error}", character.key))?;
            self.made.join_needs.push((ids[character.key.as_str()], text));
        }
        let mut likes = HashMap::new();
        for character in &changes.characters {
            let icon = self.change_character(owner, title, character, &ids, read_game).map_err(|error| format!("{}: {error}", character.key))?;
            files.extend(icon);
            if let Some(like) = &character.like {
                likes.insert(ids[character.key.as_str()], whole(like, 4, &ids)?);
            }
        }
        for look in &changes.looks {
            self.change_look(look, &ids).map_err(|error| format!("{}: {error}", look.key))?;
        }
        for line in &changes.ship_lines {
            self.change_ship_line(owner, title, line, &ids).map_err(|error| format!("{}: {error}", line.key))?;
        }
        for fusion in &changes.fusions {
            self.change_fusion(owner, title, fusion, &likes, &ids).map_err(|error| format!("{}: {error}", fusion.key))?;
        }
        for character in changes.characters.iter().filter(|character| character.replace.is_none()) {
            let id = ids[character.key.as_str()];
            // the character is fine without it
            if let Err(error) = self.hero_fusion(owner, title, character, id, likes.get(&id).copied().unwrap_or(id)) {
                log::warn!("mods: {title}: {} gets no EX fusion with the created hero: {error}", character.key);
            }
        }
        for fusion in &changes.battle_fusions {
            self.change_battle_fusion(title, fusion, &ids).map_err(|error| format!("{}: {error}", fusion.key))?;
        }
        for form in order.iter().map(|index| &changes.forms[*index]) {
            files.extend(self.change_form(owner, title, form, &known).map_err(|error| format!("{}: {error}", form.key))?);
        }
        for change in &changes.moves {
            files.extend(self.change_move(owner, title, change, &known).map_err(|error| format!("{}: {error}", change.key))?);
        }
        // the pairs can name all moves of the package
        for fusion in &changes.move_fusions {
            self.change_move_fusion(title, fusion, &known).map_err(|error| format!("{}: {error}", fusion.key))?;
        }
        for key in without_pair(changes) {
            log::warn!("mods: {title}: {key} can only come from a fusion, and no two moves of this mod make it");
        }
        for rows in &changes.rows {
            self.change_rows(rows, &ids).map_err(|error| format!("{}: {error}", rows.key))?;
        }
        let own = changes.parts.iter().map(|part| &part.key).chain(changes.characters.iter().map(|character| &character.key));
        self.ids.insert(owner.to_string(), own.map(|key| (key.clone(), ids[key])).collect());
        Ok(files)
    }

    /// a file of root.jarc, to change
    pub fn table(&mut self, path: &str) -> Result<&mut Vec<u8>, String> {
        if !self.made.changed.contains_key(path) {
            let content = jarc::find(&self.root, path)?.ok_or_else(|| format!("the game has no {path}"))?.to_vec();
            self.made.changed.insert(path.to_owned(), content);
        }
        Ok(self.made.changed.get_mut(path).expect("it was just put there"))
    }

    pub fn rows(&mut self, path: &str, size: usize) -> Result<&mut Vec<u8>, String> {
        let table = self.table(path)?;
        if table.is_empty() || table.len() % size != 0 {
            return Err(format!("{path} has no rows of {size:#X} bytes"));
        }
        Ok(table)
    }

    /// puts a row in the place of the one with its id, or at the end
    pub fn put_row(&mut self, path: &str, row: &[u8], most: usize) -> Result<(), String> {
        let table = self.rows(path, row.len())?;
        if let Some(old) = table.chunks_exact_mut(row.len()).find(|old| old[..4] == row[..4]) {
            old.copy_from_slice(row);
        } else if table.len() / row.len() >= most {
            return Err(format!("{path} is full, it has {most} rows"));
        } else {
            table.extend(row);
        }
        Ok(())
    }

    fn existing_part(&mut self, kind: Kind, name: &str) -> Result<u32, String> {
        let id = part_id(name).filter(|id| id & 15 == kind as u32).ok_or_else(|| format!("{name:?} is not the name of a {}", kind.name()))?;
        let table = self.rows(&format!("{PARAM}part_{}.bin", kind.name()), PART_ROW)?;
        if !table.chunks_exact(PART_ROW).any(|row| word(row, 0) == id) {
            return Err(format!("the game has no {name} to replace"));
        }
        Ok(id)
    }

    fn new_part(&mut self, owner: &str, title: &str, part: &Part) -> Result<u32, String> {
        let path = format!("{PARAM}part_{}.bin", part.kind.name());
        let rows = self.rows(&path, PART_ROW)?;
        let in_game: HashSet<u32> = rows.chunks_exact(PART_ROW).map(|row| word(row, 0) & NUMBER_BITS).collect();
        // made from a part of the game: what that one's row has
        let from = part.replace.as_deref().and_then(part_id).and_then(|id| rows.chunks_exact(PART_ROW).find(|row| word(row, 0) == id));
        let from: Option<[u8; PART_FIELDS]> = from.map(|row| row[4..].try_into().expect("a row has PART_FIELDS after its id"));
        let slots = self.slots.as_mut().map_err(|error| format!("no number for it: {error}"))?;
        let kind = part.kind as u32;
        // a key that got another kind of part in an update is a new part
        let own = slots.parts.iter().filter(|slot| slot.owner == owner && slot.key == part.key);
        let given = own.filter_map(|slot| part_id(&slot.part)).find(|id| id & 15 == kind);
        let id = match given {
            Some(id) => id,
            None => {
                let mut taken = in_game;
                taken.extend(slots.parts.iter().filter_map(|slot| part_id(&slot.part)).map(|id| id & NUMBER_BITS));
                let variants = part.kind.variants();
                let mut numbers = part.kind.numbers().flat_map(|file| variants.clone().map(move |variant| kind | file << 4 | variant << 13));
                let number = numbers.find(|id| !taken.contains(id)).ok_or_else(|| format!("no number is left for a new {}", part.kind.name()))?;
                // what the rest of the name stands for isn't known, so it stays what the mod's author chose
                let rest = match &part.name {
                    Some(name) => {
                        let id = part_id(name).filter(|id| id & 15 == kind);
                        id.ok_or_else(|| format!("{name:?} is not the name of a {}", part.kind.name()))? & !NUMBER_BITS
                    }
                    None => 0,
                };
                let id = number | rest;
                slots.parts.push(Slot { owner: owner.into(), key: part.key.clone(), name: title.into(), part: part_name(id) });
                id
            }
        };
        let mut row = id.to_le_bytes().to_vec();
        row.extend(part.fields.or(from).unwrap_or(part.kind.usual_fields()));
        self.put_row(&path, &row, MAX_PARTS)?;
        if let Some(creation) = &part.creation {
            self.list_in_creation(part.kind, id, creation)?;
        }
        Ok(id)
    }

    /// the rows that list a new hair or face in the creation screen
    fn list_in_creation(&mut self, kind: Kind, id: u32, creation: &Creation) -> Result<(), String> {
        // where a make_* row has the part_v* id of this kind
        let shown_at = match kind {
            Kind::Hair => 0xC,
            Kind::Face => 0x10,
            // clothing is owned by its row's position in the save
            _ => return Err(format!("a {} can't be listed in the creation screen yet, only hair and faces", kind.name())),
        };
        let shown_path = format!("{PARAM}part_v{}.bin", kind.name());
        let shown = self.rows(&shown_path, SHOWN_ROW)?;
        let like = match &creation.like {
            Some(name) => {
                let like = part_id(name).ok_or_else(|| format!("{name:?} is not a part"))?;
                let shows = |row: &&[u8]| SHOWN_PARTS.step_by(4).any(|at| word(row, at) == like);
                shown.chunks_exact(SHOWN_ROW).find(shows).ok_or_else(|| format!("{name} is not in the creation screen"))?
            }
            // the first is the empty one
            None => shown.chunks_exact(SHOWN_ROW).nth(1).ok_or("the part table is empty")?,
        };
        let mut row = like.to_vec();
        let shown_id = id + SHOWN;
        put_word(&mut row, 0, shown_id);
        for at in SHOWN_PARTS.step_by(4) {
            put_word(&mut row, at, id);
        }
        self.put_row(&shown_path, &row, MAX_PARTS)?;

        let make_path = format!("{PARAM}make_{}_param.bin", kind.name());
        let mut row = self.rows(&make_path, MAKE_ROW)?[..MAKE_ROW].to_vec();
        // the game's ids are hashes too
        put_word(&mut row, 0, crc32(part_name(id).as_bytes()));
        put_word(&mut row, shown_at, shown_id);
        row[MAKE_FLAGS].fill(1);
        self.put_row(&make_path, &row, MAX_CHOICES)
    }

    /// a look's part_* ids as part_v* ids, as all of the game's looks have their body, legs, hair and face. A hero's EX fusion (428610)
    /// takes its clothes and hair from whoever has the higher priority, and only a part_v* row has one: with a part_* id the hero ended
    /// in the clothes for his race and kept his hair (user 2026-12-28)
    pub(super) fn show_parts(&mut self, look: &mut [u8]) -> Result<(), String> {
        for kind in 0..LOOK_KINDS {
            let at = LOOK_PARTS + kind * 4;
            let id = self.shown(kind, word(look, at))?;
            put_word(look, at, id);
        }
        Ok(())
    }

    /// the part_v* id for a part_* id in a look's slot (0 = body), with a row of its own when there is none; the same id where looks have
    /// the plain one
    pub(super) fn shown(&mut self, slot: usize, id: u32) -> Result<u32, String> {
        let kind = [Kind::Body, Kind::Leg, Kind::Hair, Kind::Face].into_iter().find(|kind| *kind as usize == slot + 1);
        let Some(kind) = kind.filter(|kind| id != NO_PART && id & 15 == *kind as u32) else { return Ok(id) };
        let path = format!("{PARAM}part_v{}.bin", kind.name());
        let table = self.rows(&path, SHOWN_ROW)?;
        let shown_id = id + SHOWN;
        match table.chunks_exact(SHOWN_ROW).find(|row| word(row, 0) == shown_id) {
            // one that shows another part to some body types would change the character
            Some(row) if SHOWN_PARTS.step_by(4).take(6).any(|at| word(row, at) != id) => return Ok(id),
            Some(_) => {}
            None if table.len() / SHOWN_ROW >= MAX_PARTS => return Ok(id),
            None => self.put_row(&path, &shown_row(kind, id), MAX_PARTS)?,
        }
        Ok(shown_id)
    }

    /// does the game (or a mod) have this part, as a part of looks or as a model's?
    pub(super) fn has_part(&mut self, id: u32) -> Result<bool, String> {
        let kind = id & 15;
        let size = if kind > SHOWN { SHOWN_ROW } else { PART_ROW };
        let Some(name) = KINDS.get(kind as usize).filter(|name| !name.is_empty()) else { return Ok(false) };
        Ok(self.rows(&format!("{PARAM}part_{name}.bin"), size)?.chunks_exact(size).any(|row| word(row, 0) == id))
    }

    fn change_look(&mut self, look: &Look, ids: &Ids) -> Result<(), String> {
        let path = format!("{LOOKS}{:08X}", crc32(format!("{}.bin", look.character).as_bytes()));
        let content = self.table(&path).map_err(|_| format!("the game has no look {:?}", look.character))?;
        if let Some(file) = &look.file {
            content.clone_from(file);
        }
        if content.len() != LOOK_SIZE {
            return Err(format!("a look has {LOOK_SIZE:#X} bytes, not {:#X}", content.len()));
        }
        let mut content = std::mem::take(content);
        set_look_parts(&mut content, &look.parts, ids)?;
        self.show_parts(&mut content)?;
        self.made.changed.insert(path, content);
        Ok(())
    }

    fn change_rows(&mut self, change: &Rows, ids: &Ids) -> Result<(), String> {
        let known = TABLES.iter().find(|(path, _)| *path == change.table);
        let (path, size) = *known.ok_or_else(|| format!("rows of {:?} can't be changed by this program", change.table))?;
        for row in &change.rows {
            let id = whole(&row.id, 4, ids)?.to_le_bytes();
            let table = self.rows(path, size)?;
            let mut found = table.chunks_exact_mut(size).filter(|row| row[..4] == id);
            let (Some(target), None) = (found.next(), found.next()) else {
                return Err(format!("{path} has no single row {:#X}", u32::from_le_bytes(id)));
            };
            set_fields(target, &row.fields, ids)?;
        }
        Ok(())
    }
}

/// a part_v* row that shows the same part to every body type, with what nearly all rows of the game's tables have
fn shown_row(kind: Kind, id: u32) -> Vec<u8> {
    let mut row = vec![0; SHOWN_ROW];
    put_word(&mut row, 0, id + SHOWN);
    // which body types it is for: all
    put_word(&mut row, 0x8, 0x0101_0100);
    put_word(&mut row, 0xC, 0x0101_0101);
    put_word(&mut row, 0x10, 0x0001_0101);
    for at in SHOWN_PARTS.step_by(4) {
        put_word(&mut row, at, id);
    }
    // the seventh belongs to no body type, only hair has one
    if !matches!(kind, Kind::Hair) {
        put_word(&mut row, SHOWN_PARTS.end - 4, NO_PART);
    }
    put_word(&mut row, 0x34, if let Kind::Body = kind { 6 } else { NO_PART });
    put_word(&mut row, SHOWN_PRIORITY, if let Kind::Face = kind { 0 } else { 1 });
    for at in (SHOWN_COLOURS..SHOWN_ROW).step_by(4) {
        put_word(&mut row, at, (-1.0f32).to_bits());
    }
    row
}

/// puts parts into a look: {"hair": "@key"}
pub fn set_look_parts(look: &mut [u8], parts: &BTreeMap<String, String>, ids: &Ids) -> Result<(), String> {
    for (kind, part) in parts {
        let index = KINDS[1..=SHOWN as usize].iter().position(|name| name == kind).ok_or_else(|| format!("a look has no {kind:?}"))?;
        if part.strip_prefix('@').is_some_and(|key| key.contains('/') && !ids.contains_key(key)) {
            // the player was told that a mod is missing, the character keeps what it wore until then
            log::warn!("mods: a look's {kind} is {part}, which isn't there: it stays as it was");
            continue;
        }
        let id = if part == "none" { NO_PART } else { resolve(part, ids)? };
        put_word(look, LOOK_PARTS + index * 4, id);
    }
    Ok(())
}

pub fn set_fields(row: &mut [u8], fields: &[Field], ids: &Ids) -> Result<(), String> {
    for field in fields {
        let (bytes, length) = match (field.kind, &field.value) {
            (FieldKind::U8, value) => (whole(value, 1, ids)?, 1),
            (FieldKind::U16, value) => (whole(value, 2, ids)?, 2),
            (FieldKind::U32, value) => (whole(value, 4, ids)?, 4),
            (FieldKind::F32, Value::Whole(value)) => ((*value as f32).to_bits(), 4),
            (FieldKind::F32, Value::Real(value)) => ((*value as f32).to_bits(), 4),
            (FieldKind::F32, Value::Text(_)) => return Err("an f32 needs a number".into()),
        };
        let size = row.len();
        let end = field.at.checked_add(length).filter(|&end| end <= size && field.at >= 4);
        let end = end.ok_or_else(|| format!("no field at {:#X}, a row has {size:#X} bytes and starts with its id", field.at))?;
        row[field.at..end].copy_from_slice(&bytes.to_le_bytes()[..length]);
    }
    Ok(())
}

/// an id from 0x..., a part's name, or @ and a key
pub(super) fn resolve(text: &str, ids: &Ids) -> Result<u32, String> {
    if let Some(key) = text.strip_prefix('@') {
        return ids.get(key).copied().ok_or_else(|| match key.split_once('/') {
            Some((other, key)) => format!("{key:?} of the mod {other} isn't there, or that mod isn't under needs"),
            None => format!("the package has no part or character {key:?}"),
        });
    }
    let number = match text.strip_prefix("0x") {
        Some(digits) => u32::from_str_radix(digits, 16).ok(),
        None => part_id(text),
    };
    number.ok_or_else(|| format!("{text:?} is neither a number nor a part"))
}

/// a whole number of size bytes, w/ or w/o a sign
pub fn whole(value: &Value, size: u32, ids: &Ids) -> Result<u32, String> {
    let number = match value {
        Value::Whole(number) => *number,
        Value::Real(number) => return Err(format!("{number} is not a whole number")),
        Value::Text(text) => resolve(text, ids)? as i64,
    };
    let values = 1i64 << (size * 8);
    if !(-values / 2..values).contains(&number) {
        return Err(format!("{number} doesn't fit in {size} bytes"));
    }
    Ok(number as u32)
}

pub fn word(row: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([row[at], row[at + 1], row[at + 2], row[at + 3]])
}

pub fn put_word(row: &mut [u8], at: usize, value: u32) {
    row[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    crc.sum()
}

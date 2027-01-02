//! what this player's mods add to or change in the game that others in a room would have to have too, and what of it
//! somebody there doesn't have. The players in a room tell each other their lists (room.rs), scripts.rs compares them and
//! mods/shared_content refuses the teams and special moves that aren't shared.
//! The list is made from the game's finished tables: two mods that do the same are the same, and new pictures, looks, voices and
//! names don't matter. Only a new character or part is told by its mod, the mod's version and its key there: its number is another
//! one in each install (slots.json). The game sends numbers, so mods/shared_content changes those of the others to ours. More: mods/shared_content/README.md; put into Zakuro by fix_zakuro.py

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use zakuro_fs::cpk_layer::CpkFile;

use super::moves::scene_of;
use super::battle::{
    EFFECTS, EFFECT_LABEL, EFFECT_ROW, EQUIPS, EQUIP_MOVE, EQUIP_NAME, EQUIP_ROW, MOVES, MOVE_DESCRIPTION, MOVE_IDS, MOVE_NAME, MOVE_ROW, PAIRS,
    PAIR_ROW, SUPER_SAIYAN_EFFECT, UNUSED_FORMS,
};
use super::characters::{BASE, BASE_LOOK, BASE_NAME, BASE_NUMBER, BASE_ROW};
use super::jarc;
use super::parts::{crc32, word, KINDS, ROOT, SHOWN, SHOWN_ROW};

/// for the game's code, see text_for_game
const VARIABLE: &str = "FUSIONS_NOT_SHARED";
/// for the game's code too: "their number=ours,..." in hex, of the new characters and parts whose numbers differ
const NUMBERS_VARIABLE: &str = "FUSIONS_THEIR_NUMBERS";
/// set in `same` for a new character or part, no id has it
const BY_NAME: u32 = 0x8000_0000;
/// ids only new characters have (Notes/systems/save-layout.md)
const NEW_CHARACTERS: std::ops::RangeInclusive<u32> = 0x4580..=0x8FFF;
/// the bytes of a character's row that only change what is seen: look, transformed look, name, description
const BASE_SEEN: Range<usize> = BASE_LOOK..BASE_NAME + 8;
/// a longer list is told as one hash: a message of a room has a limit
const MOST_ENTRIES: usize = 4000;
/// what mods/shared_content has room for (MOST_MOVES), and in a variable (features.rs). Another player's list can be made for more
const MOST_MOVES: usize = 4096;
const LONGEST_TEXT: usize = super::features::LONGEST_VALUE;
/// when nobody can tell what is the same: no team and no transformation is shared
const NOTHING_SHARED: Entry = Entry { kind: Kind::Rules, id: 0, other: 0, same: (0, 0), hash: 0 };
/// files that decide a battle as a whole: when one of these differs nothing can be shared
/// the pairs of moves that make a third one are left out: in a battle with others mods/move_fusions answers with the game's own
const RULES: [&str; 16] = [
    "battle/pac/act_battle_param.bin",
    "battle/pac/attack_blow_param.bin",
    "battle/pac/attack_param.bin",
    "battle/pac/base_param.bin",
    "battle/pac/big_boss_param.bin",
    "battle/pac/btl_rule_param.bin",
    "battle/pac/chara_param.bin",
    "battle/pac/ex_skill_locate_0.bin",
    "battle/pac/maxi_battle_param.bin",
    "battle/pac/shot_param.bin",
    "battle/pac/skill_param.bin",
    "chara/param/fusion_condition.bin",
    "chara/param/grow_level.bin",
    "chara/param/grow_rank.bin",
    "chara/param/grow_species.bin",
    "chara/param/level_param.bin",
];

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// something all battles depend on
    Rules,
    /// by its id
    Character,
    /// by its row in EQUIPS, which is what saves and characters hold
    Move,
    /// a new part of a created character's look, by its id
    Part,
    /// two that can fuse in a battle
    Pair,
    /// a transformation, by its level (battle.rs)
    Form,
}

/// something new or changed; other is the second of a pair, 0 for the rest
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub kind: Kind,
    pub id: u32,
    pub other: u32,
    /// id and other as they are in every install: for a new character or part of a mod BY_NAME and the hash of its name in Names
    pub same: (u32, u32),
    /// of what it is now
    pub hash: u32,
}

impl Entry {
    /// the same in two installs when this is
    fn key(&self) -> (Kind, (u32, u32), u32) {
        (self.kind, self.same, self.hash)
    }
}

pub type Content = BTreeSet<Entry>;
/// the new characters and parts of the mods by their number here: "<mod id> <version> <key>"
pub type Names = BTreeMap<u32, String>;

static NAMES: Mutex<Names> = Mutex::new(Names::new());

static OWN: Mutex<Content> = Mutex::new(Content::new());
/// the transformations of the mods that are on, as FUSIONS_FORMS has them
static FORMS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// the moves the mods give to characters, as FUSIONS_MOVES and FUSIONS_LEARNED have them, and behind a "?" what they need (unlocks.rs)
static GIVEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// the content of the game that runs
pub fn own() -> Content {
    OWN.lock().unwrap_or_else(|lost| lost.into_inner()).clone()
}

/// needs: as FUSIONS_NEEDS has them
pub(super) fn set_forms(forms: Vec<String>, given: Vec<String>, needs: &[String]) {
    // "<level>,<move>,..." and "<move>,<row>:..."
    let with = |text: String, place: usize| {
        let id = text.split([',', ':']).nth(place).unwrap_or_default();
        match needs.iter().find(|need| need.split_once(':').is_some_and(|(of, _)| of == id)) {
            Some(need) => format!("{text}?{}", super::unlocks::shared_text(need)),
            None => text,
        }
    };
    let (forms, given): (Vec<_>, Vec<_>) = (forms.into_iter().map(|text| with(text, 1)).collect(), given.into_iter().map(|text| with(text, 0)).collect());
    *GIVEN.lock().unwrap_or_else(|lost| lost.into_inner()) = given;
    *FORMS.lock().unwrap_or_else(|lost| lost.into_inner()) = forms;
}

pub(super) fn set_names(names: Names) {
    *NAMES.lock().unwrap_or_else(|lost| lost.into_inner()) = names;
}

/// an id as every install has it
fn everywhere(names: &Names, id: u32) -> u32 {
    names.get(&id).map_or(id, |name| BY_NAME | crc32(name.as_bytes()))
}

/// a game starts with these files in place of its own; read_game: a file of the game's CPKs before them
pub fn begin(files: &[CpkFile], read_game: &dyn Fn(&str) -> Option<Vec<u8>>) {
    let content = content_of(files, read_game).unwrap_or_else(|error| {
        log::warn!("mods: what others in a room need too can't be told, {ROOT}: {error}");
        Content::new()
    });
    if !content.is_empty() {
        log::info!("mods: others in a room need {} things too", content.len());
    }
    *OWN.lock().unwrap_or_else(|lost| lost.into_inner()) = content;
}

fn content_of(files: &[CpkFile], read_game: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Content, String> {
    let Some(root) = files.iter().rfind(|file| file.path.eq_ignore_ascii_case(ROOT)) else { return Ok(Content::new()) };
    let mut changed = vec![0; root.data.size() as usize];
    root.data.read(0, &mut changed);
    let original = read_game(ROOT).ok_or("the game's own can't be read")?;
    let forms = FORMS.lock().unwrap_or_else(|lost| lost.into_inner()).clone();
    let names = NAMES.lock().unwrap_or_else(|lost| lost.into_inner()).clone();
    let given = GIVEN.lock().unwrap_or_else(|lost| lost.into_inner()).clone();
    compare(&original, &changed, &forms, &given, &names)
}

/// entries that come together from several tables
#[derive(Default)]
struct Found(BTreeMap<(Kind, u32, u32), Vec<u8>>);

impl Found {
    fn add(&mut self, kind: Kind, id: u32, other: u32, content: &[u8]) {
        self.0.entry((kind, id, other)).or_default().extend_from_slice(content);
    }
}

/// the row w/o what is only seen
fn without(row: &[u8], seen: &[Range<usize>]) -> Vec<u8> {
    let mut row = row.to_vec();
    for range in seen {
        row[range.clone()].fill(0);
    }
    row
}

fn name_at(at: usize) -> Range<usize> {
    at..at + 4
}

/// what root.jarc has that the game's own doesn't; forms: the transformations of mods, as FUSIONS_FORMS has them, given: the moves in
/// FUSIONS_MOVES and FUSIONS_LEARNED
pub fn compare(original: &[u8], changed: &[u8], forms: &[String], given: &[String], names: &Names) -> Result<Content, String> {
    let both = |path: &str| -> Result<Option<(&[u8], &[u8])>, String> {
        let pair = (jarc::find(original, path)?.unwrap_or_default(), jarc::find(changed, path)?.unwrap_or_default());
        Ok(Some(pair).filter(|(before, after)| before != after))
    };
    let mut found = Found::default();

    if let Some((before, after)) = both(BASE)? {
        let old: HashMap<u32, &[u8]> = before.chunks_exact(BASE_ROW).map(|row| (word(row, 0), row)).collect();
        for row in after.chunks_exact(BASE_ROW) {
            let id = word(row, 0);
            if names.contains_key(&id) {
                // its name says it all, and its row has numbers of this install
                found.add(Kind::Character, id, 0, &[]);
                continue;
            }
            // the number in the Character List says nothing about the character
            let mut seen = vec![BASE_NUMBER..BASE_NUMBER + 2];
            if !NEW_CHARACTERS.contains(&id) {
                seen.push(BASE_SEEN);
            }
            let now = without(row, &seen);
            if old.get(&id).is_none_or(|row| without(row, &seen) != now) {
                found.add(Kind::Character, id, 0, &now);
            }
        }
    }

    // a move: what the characters hold (EQUIPS) and what it does (MOVES, several rows for one id)
    let mut changed_moves: HashMap<u32, Vec<u8>> = HashMap::new();
    let mut own_scenes: HashMap<u32, String> = HashMap::new();
    if let Some((before, after)) = both(MOVES)? {
        let by_id = |table: &[u8]| {
            let mut all: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
            for row in table.chunks_exact(MOVE_ROW) {
                for id in BTreeSet::from(MOVE_IDS.map(|at| word(row, at))) {
                    all.entry(id).or_default().extend(without(row, &[name_at(MOVE_NAME), name_at(MOVE_DESCRIPTION)]));
                }
            }
            all
        };
        let scenes = |table: &[u8]| -> HashMap<u32, String> { table.chunks_exact(MOVE_ROW).map(|row| (word(row, MOVE_IDS[0]), scene_of(row))).collect() };
        let old_scenes = scenes(before);
        own_scenes.extend(scenes(after).into_iter().filter(|(id, scene)| old_scenes.get(id) != Some(scene)));
        let old = by_id(before);
        changed_moves.extend(by_id(after).into_iter().filter(|(id, now)| old.get(id) != Some(now)));
    }
    let (before, after) = (jarc::find(original, EQUIPS)?.unwrap_or_default(), jarc::find(changed, EQUIPS)?.unwrap_or_default());
    let mut old = before.chunks_exact(EQUIP_ROW);
    for (index, row) in after.chunks_exact(EQUIP_ROW).enumerate() {
        let now = without(row, &[name_at(EQUIP_NAME)]);
        let same = old.next().is_some_and(|row| without(row, &[name_at(EQUIP_NAME)]) == now);
        let does = changed_moves.get(&word(row, EQUIP_MOVE));
        if !same || does.is_some() {
            found.add(Kind::Move, index as u32, 0, &now);
            found.add(Kind::Move, index as u32, 0, does.map_or(&[], |does| does));
        }
    }

    // who has it in battles, "<move>,<row>:<character>@<level>,...": the characters as every install has them
    for text in given {
        let Some((row, who)) = text.split_once(',').and_then(|(_, rest)| rest.split_once(':')) else { continue };
        let Ok(row) = row.parse() else { continue };
        let (who, needs) = who.split_once('?').unwrap_or((who, ""));
        if !needs.is_empty() {
            found.add(Kind::Move, row, 0, needs.as_bytes());
        }
        for (character, level) in who.split(',').filter_map(|one| one.split_once('@')) {
            let character = u32::from_str_radix(character, 16).map_or(0, |id| everywhere(names, id));
            found.add(Kind::Move, row, 0, format!("{character:X}@{level},").as_bytes());
        }
    }

    for kind in &KINDS[1..=SHOWN as usize] {
        if let Some((before, after)) = both(&format!("chara/param/part_v{kind}.bin"))? {
            let old: BTreeSet<u32> = before.chunks_exact(SHOWN_ROW).map(|row| word(row, 0)).collect();
            for id in after.chunks_exact(SHOWN_ROW).map(|row| word(row, 0)).filter(|id| !old.contains(id)) {
                found.add(Kind::Part, id, 0, &[]);
            }
        }
    }

    if let Some((before, after)) = both(PAIRS)? {
        let old: BTreeSet<&[u8]> = before.chunks_exact(PAIR_ROW).collect();
        let new: BTreeSet<&[u8]> = after.chunks_exact(PAIR_ROW).collect();
        for row in old.symmetric_difference(&new) {
            let (first, second) = (word(row, 0), word(row, 4));
            // of a pair that is gone only that it is
            let row = if new.contains(row) { *row } else { &[] };
            let row: Vec<u8> = row.chunks_exact(4).flat_map(|id| everywhere(names, word(id, 0)).to_le_bytes()).collect();
            found.add(Kind::Pair, first.min(second), first.max(second), &row);
        }
    }

    for path in RULES {
        if let Some((_, after)) = both(path)? {
            found.add(Kind::Rules, crc32(path.as_bytes()), 0, after);
        }
    }
    // a transformation of a mod and its own row of the effects: it can be left out of a battle, so it refuses no team
    let of_forms = SUPER_SAIYAN_EFFECT + 1..=SUPER_SAIYAN_EFFECT + UNUSED_FORMS.len() as u32;
    if let Some((before, after)) = both(EFFECTS)? {
        let rest = |table: &[u8]| -> Vec<u8> {
            let rows = table.chunks_exact(EFFECT_ROW).filter(|row| !of_forms.contains(&word(row, 0)));
            rows.flatten().copied().collect()
        };
        let now = rest(after);
        if rest(before) != now {
            found.add(Kind::Rules, crc32(EFFECTS.as_bytes()), 0, &now);
        }
        for (number, form) in of_forms.clone().zip(forms) {
            let effect = after.chunks_exact(EFFECT_ROW).find(|row| word(row, 0) == number);
            let effect = effect.map_or_else(Vec::new, |row| without(row, &[name_at(EFFECT_LABEL)]));
            found.add(Kind::Form, number - SUPER_SAIYAN_EFFECT, 0, form.as_bytes());
            found.add(Kind::Form, number - SUPER_SAIYAN_EFFECT, 0, &effect);
            // its film has the moments it takes effect, and is named by what is in it
            if let Some(scene) = own_scenes.get(&UNUSED_FORMS[(number - SUPER_SAIYAN_EFFECT - 1) as usize]) {
                found.add(Kind::Form, number - SUPER_SAIYAN_EFFECT, 0, scene.as_bytes());
            }
        }
    }
    let entry = |((kind, id, other), content): ((Kind, u32, u32), Vec<u8>)| {
        let same = match kind {
            Kind::Character | Kind::Part => (everywhere(names, id), 0),
            Kind::Pair => {
                let (one, two) = (everywhere(names, id), everywhere(names, other));
                (one.min(two), one.max(two))
            }
            _ => (id, other),
        };
        Entry { kind, id, other, same, hash: crc32(&content) }
    };
    Ok(found.0.into_iter().map(entry).collect())
}

/// for the others in the room, never empty
pub fn to_bytes(content: &Content) -> Vec<u8> {
    let write = |content: &Content| postcard::to_allocvec(content).unwrap_or_default();
    if content.len() <= MOST_ENTRIES {
        return write(content);
    }
    write(&Content::from([Entry { kind: Kind::Rules, id: 0, other: 0, same: (0, 0), hash: crc32(&write(content)) }]))
}

/// a thing of another player with the numbers it would have here. None when it is about something new that isn't here at all
fn as_here(own: &Content, theirs: &Entry) -> Option<Entry> {
    let here = |same: u32| match same & BY_NAME {
        0 => Some(same),
        _ => own.iter().find(|entry| matches!(entry.kind, Kind::Character | Kind::Part) && entry.same.0 == same).map(|entry| entry.id),
    };
    Some(Entry { id: here(theirs.same.0)?, other: here(theirs.same.1)?, ..*theirs })
}

/// what isn't the same for this player and one of the others: theirs too, a character only they changed is another one here
pub fn not_shared(own: &Content, others: &[Vec<u8>]) -> Content {
    let own_bytes = to_bytes(own);
    let mut different = Content::new();
    for other in others.iter().filter(|other| **other != own_bytes) {
        match postcard::from_bytes::<Content>(other) {
            Ok(other) => {
                let keys = |content: &Content| -> BTreeSet<_> { content.iter().map(Entry::key).collect() };
                let (ours, theirs) = (keys(own), keys(&other));
                different.extend(own.iter().filter(|entry| !theirs.contains(&entry.key())));
                different.extend(other.iter().filter(|entry| !ours.contains(&entry.key())).filter_map(|entry| as_here(own, entry)));
            }
            Err(error) => {
                log::warn!("room: another player's list of content can't be read, nothing is shared with them: {error}");
                different.insert(NOTHING_SHARED);
            }
        }
    }
    different
}

/// the others' numbers of new characters and parts that have another one here, theirs first. Battles are for two; with more in the room a number
/// that two of them use differently is left out
pub fn numbers(own: &Content, others: &[Vec<u8>]) -> Vec<(u32, u32)> {
    let mut all: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for other in others.iter().filter_map(|other| postcard::from_bytes::<Content>(other).ok()) {
        for theirs in other.iter().filter(|entry| matches!(entry.kind, Kind::Character | Kind::Part) && entry.same.0 & BY_NAME != 0) {
            if let Some(here) = as_here(own, theirs) {
                all.entry(theirs.id).or_default().insert(here.id);
            }
        }
    }
    let one = |(theirs, ours): (u32, BTreeSet<u32>)| ours.first().copied().filter(|&id| ours.len() == 1 && id != theirs).map(|id| (theirs, id));
    all.into_iter().filter_map(one).collect()
}

/// None when there are too many for the game's code
fn numbers_text(numbers: &[(u32, u32)]) -> Option<String> {
    let text: Vec<String> = numbers.iter().map(|(theirs, ours)| format!("{theirs:X}={ours:X}")).collect();
    Some(text.join(",")).filter(|text| text.len() <= LONGEST_TEXT)
}

/// tells mods/shared_content the numbers, like tell_game. When there are too many nothing is shared: without them it would take their
/// characters for others
pub fn tell_numbers(numbers: &[(u32, u32)], different: &mut Content) {
    let text = numbers_text(numbers).unwrap_or_else(|| {
        log::warn!("room: another player's list has too many new characters and parts, nothing is shared with them");
        different.insert(NOTHING_SHARED);
        String::new()
    });
    super::features::set_variable(NUMBERS_VARIABLE, &text);
}

/// "teams in hex;1 when the rules differ;transformations in hex, bit 1 is level 1;the moves' rows, comma between", empty when
/// everything is shared. More moves than the game's code has room for: "teams;1;FFFFFFFF;*", nothing is shared
fn text_for_game(teams: u32, different: &Content) -> String {
    if different.is_empty() {
        return String::new();
    }
    let rules = different.iter().any(|entry| entry.kind == Kind::Rules);
    let moves: BTreeSet<u32> = different.iter().filter(|entry| entry.kind == Kind::Move).map(|entry| entry.id).collect();
    let moves: Vec<String> = moves.iter().map(u32::to_string).collect();
    let forms = different.iter().filter(|entry| entry.kind == Kind::Form).fold(0, |forms, entry| forms | 1u32 << (entry.id & 31));
    let text = format!("{teams:X};{};{forms:X};{}", rules as u32, moves.join(","));
    if moves.len() > MOST_MOVES || text.len() > LONGEST_TEXT {
        return format!("{teams:X};1;{:X};*", u32::MAX);
    }
    text
}

/// tells mods/shared_content; teams: bit 0 is team A. Called between two frames, the game's code isn't running then
pub fn tell_game(teams: u32, different: &Content) {
    super::features::set_variable(VARIABLE, &text_for_game(teams, different));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: Kind, id: u32, hash: u32) -> Entry {
        Entry { kind, id, other: 0, same: (id, 0), hash }
    }

    #[test]
    fn a_new_character_is_its_mod_and_version_not_its_number() {
        let new = |id: u32, name: &str| {
            let names = Names::from([(id, name.to_owned())]);
            Entry { kind: Kind::Character, id, other: 0, same: (everywhere(&names, id), 0), hash: 0 }
        };
        // the same two of mods in another order, and one of another version
        let own = Content::from([new(0x4580, "a.b 1.0.0 one"), new(0x4590, "a.b 1.0.0 two"), new(0x45A0, "c 1.0.0 it")]);
        let other = Content::from([new(0x4590, "a.b 1.0.0 one"), new(0x4580, "a.b 1.0.0 two"), new(0x45A0, "c 1.0.1 it"), new(0x45B0, "d 1.0.0 x")]);
        let ids = |own: &Content, other: &Content| -> Vec<u32> { not_shared(own, &[to_bytes(other)]).iter().map(|entry| entry.id).collect() };
        assert_eq!(ids(&own, &other), [0x45A0]);
        assert_eq!(ids(&other, &own), [0x45A0, 0x45B0]);
        assert_eq!(numbers(&own, &[to_bytes(&other)]), [(0x4580, 0x4590), (0x4590, 0x4580)]);
        assert!(numbers(&own, &[to_bytes(&own)]).is_empty());
        // two others who don't agree about a number
        let third = Content::from([new(0x4580, "c 1.0.0 it")]);
        assert_eq!(numbers(&own, &[to_bytes(&other), to_bytes(&third)]), [(0x4590, 0x4580)]);
    }

    #[test]
    fn only_what_both_have_is_shared() {
        let own = Content::from([entry(Kind::Character, 0x4600, 1), entry(Kind::Character, 0x4610, 2), entry(Kind::Move, 7, 3)]);
        assert!(not_shared(&own, &[]).is_empty());
        assert!(not_shared(&own, &[to_bytes(&own)]).is_empty());
        // no mods at all
        assert_eq!(not_shared(&own, &[to_bytes(&Content::new())]), own);
        // the same number, but another character
        let other = Content::from([entry(Kind::Character, 0x4600, 9), entry(Kind::Character, 0x4610, 2), entry(Kind::Move, 7, 3)]);
        let ids: Vec<u32> = not_shared(&own, &[to_bytes(&own), to_bytes(&other)]).iter().map(|entry| entry.id).collect();
        assert_eq!(ids, [0x4600, 0x4600]);
        // a list nobody can read
        assert!(not_shared(&own, &[vec![0xFF; 3]]).iter().any(|entry| entry.kind == Kind::Rules));
    }

    #[test]
    fn a_long_list_becomes_one_hash() {
        let long: Content = (0..MOST_ENTRIES as u32 + 1).map(|id| entry(Kind::Part, id, 0)).collect();
        assert!(to_bytes(&long).len() < 32);
        assert!(not_shared(&long, &[to_bytes(&long)]).is_empty());
        assert!(!to_bytes(&Content::new()).is_empty());
    }

    /// a list somebody made to be as long as a message can be: its text ended the program
    #[test]
    fn a_list_made_to_be_too_long_shares_nothing() {
        let moves = |first: u32, count: u32| -> Content { (first..first + count).map(|id| entry(Kind::Move, id, 0)).collect() };
        for (first, count) in [(1_000_000, 6000), (0, 4097)] {
            let theirs = postcard::to_allocvec(&moves(first, count)).unwrap();
            assert!(theirs.len() < crate::wire::LARGEST);
            let different = not_shared(&Content::new(), &[theirs]);
            assert_eq!(different.len(), count as usize);
            assert_eq!(text_for_game(0x90, &different), "90;1;FFFFFFFF;*");
            tell_game(0x90, &different);
        }
        assert!(text_for_game(0, &moves(0, 4096)).ends_with(",4095"));
        tell_game(0, &Content::new());

        let numbers: Vec<(u32, u32)> = (0..5000).map(|id| (id + 0x10000, id + 0x20000)).collect();
        assert!(numbers_text(&numbers).is_none());
        let mut different = Content::new();
        tell_numbers(&numbers, &mut different);
        assert!(text_for_game(0, &different).starts_with("0;1;"));
        let mut different = Content::new();
        tell_numbers(&numbers[..1000], &mut different);
        assert!(different.is_empty());
        tell_numbers(&[], &mut different);
    }

    #[test]
    fn the_game_gets_teams_rules_and_moves() {
        assert_eq!(text_for_game(0, &Content::new()), "");
        let different = Content::from([entry(Kind::Move, 300, 1), entry(Kind::Move, 300, 2), entry(Kind::Move, 12, 1)]);
        assert_eq!(text_for_game(0x90, &different), "90;0;0;12,300");
        assert_eq!(text_for_game(0, &Content::from([entry(Kind::Rules, 1, 1)])), "0;1;0;");
        assert_eq!(text_for_game(0, &Content::from([entry(Kind::Form, 1, 1), entry(Kind::Form, 4, 1)])), "0;0;12;");
    }
}

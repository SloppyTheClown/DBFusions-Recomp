//! "needs" of a transformation, move or character in mod.json: what has to be done before somebody has it
//! The game has no such rules for forms and moves, so its code asks ours: mods/unlock_needs/unlock_needs.c reads FUSIONS_NEEDS. A
//! character that joins on its own waits for them in joins.step of cheats/lua/library.lua, which reads the same letters.
//! Nothing of it is saved: everything is asked of what the game saves anyway. Format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::battle::{MOVES, MOVE_IDS, MOVE_ROW, UNUSED_FORMS};
use super::jarc;
use super::moves::Learning;
use super::parts::{crc32, whole, word, Changes, Ids, Tables, Value};

/// for one thing; what unlock_needs.c has room for
pub const MOST_NEEDS: usize = 6;
/// the missions: +0 the id (0x17FE00 looks for it in the save)
const MISSION_ARCHIVE: &str = "pac/adv_comm.jarc";
const MISSIONS: &str = "adventure/comm/ev_mission.bin";
const MISSION_ROW: usize = 524;
/// still not done in saves that have finished the game: main missions 51, 53, 54 and 124 to 129, side missions 67 and 76
const NEVER_DONE: [u32; 11] = [
    0x7C47_7E21, 0xBB02_630A, 0xBAC0_093D, 0xEB32_F655, 0x9C35_C6C3, 0xE974_480C, 0x9E73_789A, 0xE8B6_223B, 0x9FB1_12AD, 0x7392_F5E7, 0x62A3_8E67,
];
/// lines of the Training List (reward/reward.bin) in v2.2.0
const TRAININGS: u32 = 118;
/// no save has more characters, whatever the character limit is
const MOST_ALLIES: u32 = 4096;
/// where the game counts stop (0x4F33FC)
const MOST_COUNTED: u32 = 999_999_999;
/// "Super Saiyan" as the form somebody has to be in
const SUPER_SAIYAN: &str = "super_saiyan";

/// what the game counts (0x4F33FC), by the number of the counter
pub const COUNTED: [(&str, u32); 16] = [
    ("wishes", 2),
    ("red_energy", 4),
    ("blue_energy", 5),
    ("purple_energy", 6),
    ("yellow_energy", 7),
    ("green_energy", 8),
    ("battles_won", 10),
    ("sub_missions", 11),
    ("ex_fusions", 16),
    ("allies_recruited", 17),
    ("ring_outs", 18),
    ("knockouts", 19),
    ("damage_dealt", 21),
    ("special_moves_used", 25),
    ("support_attacks", 38),
    ("ultra_fusions", 41),
];

/// one thing that has to be met; the names are those of an EX fusion's conditions where the game has the same
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case", deny_unknown_fields)]
pub enum Unlock {
    /// a main mission, by its id
    StoryEvent(Value),
    SubEvent(Value),
    HasAlly(Value),
    Defeated(Value),
    /// an EX fusion that has been made, by the character it gives
    Fused(Value),
    AlliesOver(u32),
    /// a line of the Training List, from 0
    Training(u32),
    Count(Count),
    /// of the character, this or a higher one
    Rank(UnlockRank),
    /// a move by its general id, or "@key" of a move or form of this mod
    Knows(Value),
    /// while the fighter is in it: "super_saiyan", or "@key" of a form of this mod
    InForm(String),
    /// while the fighter has less than so many percent of its health
    HpBelow(u32),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Count {
    pub of: String,
    pub at_least: u32,
}

/// as numbered in base_param (+5)
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub enum UnlockRank {
    C,
    B,
    A,
    S,
    G,
}

/// what the needs of a package can name
pub struct Known<'a> {
    pub ids: &'a Ids,
    /// the general move ids of its moves and forms by their keys
    pub moves: HashMap<String, u32>,
    /// the levels of its forms
    pub forms: HashMap<String, usize>,
    /// the ids of the game's missions, empty when its table can't be read
    pub missions: Vec<u32>,
}

impl<'a> Known<'a> {
    #[cfg(test)]
    pub fn nothing(ids: &'a Ids) -> Self {
        Known { ids, moves: HashMap::new(), forms: HashMap::new(), missions: Vec::new() }
    }
}

/// who has the needs: not everything can be asked for everybody
#[derive(Clone, Copy, PartialEq)]
pub enum Of {
    /// a form or a move they always have
    Battle,
    /// a move that is taught: it is the game's own from then on
    Slot,
    Character,
}

/// the forms of a package in the order they get their levels: the game only lets a fighter go from a lower one to a higher one, so the
/// form somebody has to be in goes first. An error when they wait for each other
pub fn order_of_forms(forms: &[(&str, &[Unlock])]) -> Result<Vec<usize>, String> {
    let before = |index: usize| {
        let named = forms[index].1.iter().filter_map(|need| match need {
            Unlock::InForm(form) => form.strip_prefix('@'),
            Unlock::Knows(Value::Text(form)) => form.strip_prefix('@'),
            _ => None,
        });
        named.filter_map(|key| forms.iter().position(|(other, _)| *other == key)).collect::<Vec<_>>()
    };
    let mut order: Vec<usize> = Vec::new();
    while order.len() < forms.len() {
        let next = (0..forms.len()).find(|index| !order.contains(index) && before(*index).iter().all(|other| order.contains(other)));
        order.push(next.ok_or("some of its transformations need each other, so nobody could ever have them")?);
    }
    Ok(order)
}

/// "MCD2B854,K358B3033,P50": a letter and a value for each, for unlock_needs.c and joins.step
pub fn text_of(needs: &[Unlock], of: Of, known: &Known) -> Result<String, String> {
    if !(1..=MOST_NEEDS).contains(&needs.len()) {
        return Err(format!("\"needs\" is a list of 1 to {MOST_NEEDS}, leave it out when there is nothing to do first"));
    }
    Ok(needs.iter().map(|need| letter_of(need, of, known)).collect::<Result<Vec<_>, _>>()?.join(","))
}

fn letter_of(need: &Unlock, of: Of, known: &Known) -> Result<String, String> {
    let mission = |value: &Value| {
        let id = whole(value, 4, known.ids)?;
        if NEVER_DONE.contains(&id) {
            return Err(format!("the mission {id:#010X} is never done, not even at the end of the game"));
        }
        if !known.missions.is_empty() && !known.missions.contains(&id) {
            return Err(format!("the game has no mission {id:#010X}"));
        }
        Ok(format!("M{id:X}"))
    };
    let character = |letter: char, value: &Value| match whole(value, 4, known.ids)? {
        0 => Err("the created hero is always there, a need can't name them".to_string()),
        id => Ok(format!("{letter}{id:X}")),
    };
    let upto = |letter: char, value: u32, from: u32, to: u32, what: &str| match value {
        value if (from..=to).contains(&value) => Ok(format!("{letter}{value}")),
        _ => Err(format!("{what} goes from {from} to {to}")),
    };
    if of == Of::Character && matches!(need, Unlock::Rank(_) | Unlock::Knows(_) | Unlock::InForm(_) | Unlock::HpBelow(_)) {
        return Err("a character that isn't there yet has no rank, moves, form or health to ask for".into());
    }
    if of == Of::Slot && matches!(need, Unlock::InForm(_) | Unlock::HpBelow(_)) {
        return Err("\"in_form\" and \"hp_below\" are not for a move that is taught into a slot".into());
    }
    match need {
        Unlock::StoryEvent(value) | Unlock::SubEvent(value) => mission(value),
        Unlock::HasAlly(value) => character('O', value),
        Unlock::Defeated(value) => character('D', value),
        Unlock::Fused(value) => character('F', value),
        Unlock::AlliesOver(value) => upto('A', *value, 1, MOST_ALLIES, "\"allies_over\""),
        Unlock::Training(value) => upto('T', *value, 0, TRAININGS - 1, "\"training\""),
        Unlock::Count(count) => {
            let counter = COUNTED.iter().find(|(name, _)| *name == count.of);
            let names = || COUNTED.map(|(name, _)| name).join(", ");
            let (_, counter) = counter.ok_or_else(|| format!("{:?} is nothing the game counts, there are {}", count.of, names()))?;
            upto('-', count.at_least, 1, MOST_COUNTED, "\"at_least\"").map(|least| format!("C{counter}{least}"))
        }
        Unlock::Rank(rank) => Ok(format!("R{}", *rank as u32)),
        Unlock::Knows(Value::Text(text)) if text.starts_with('@') => {
            let id = known.moves.get(&text[1..]).ok_or_else(|| format!("{text:?} is no move or transformation of this mod"))?;
            Ok(format!("K{id:X}"))
        }
        Unlock::Knows(value) => Ok(format!("K{:X}", whole(value, 4, known.ids)?)),
        Unlock::InForm(form) if form == SUPER_SAIYAN => Ok("I0".into()),
        Unlock::InForm(form) => {
            let level = form.strip_prefix('@').and_then(|key| known.forms.get(key));
            level.map(|level| format!("I{level}")).ok_or_else(|| format!("{form:?} is not \"{SUPER_SAIYAN}\" or \"@\" and a transformation of this mod"))
        }
        Unlock::HpBelow(value) => upto('P', *value, 1, 99, "\"hp_below\""),
    }
}

impl Tables {
    /// what the needs of this package can name; its forms in the order they will be made
    pub fn known_to_needs<'a>(
        &self,
        owner: &str,
        changes: &Changes,
        order: &[usize],
        ids: &'a Ids,
        read_game: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<Known<'a>, String> {
        let first = self.made.forms.len();
        let forms: HashMap<String, usize> = order.iter().enumerate().map(|(place, index)| (changes.forms[*index].key.clone(), first + place + 1)).collect();
        // one too many is refused when it is made
        let mut moves: HashMap<String, u32> =
            forms.iter().filter_map(|(key, level)| Some((key.clone(), *UNUSED_FORMS.get(level - 1)?))).collect();
        for change in &changes.moves {
            let id = match &change.replace {
                Some(replace) => whole(replace, 4, ids)?,
                None => super::moves::new_move_id(owner, &change.key),
            };
            moves.insert(change.key.clone(), id);
        }
        let asks_for_missions = |needs: &[Unlock]| needs.iter().any(|need| matches!(need, Unlock::StoryEvent(_) | Unlock::SubEvent(_)));
        let of_forms = changes.forms.iter().map(|form| &form.needs[..]);
        let of_moves = changes.moves.iter().map(|change| &change.needs[..]);
        let of_characters = changes.characters.iter().map(|character| &character.needs[..]);
        let missions = if of_forms.chain(of_moves).chain(of_characters).any(asks_for_missions) { missions_of(read_game) } else { Vec::new() };
        Ok(Known { ids, moves, forms, missions })
    }

    /// notes what a form or move needs for the game's code; id: its general move id
    pub fn note_needs(&mut self, id: u32, needs: &[Unlock], of: Of, known: &Known) -> Result<(), String> {
        if needs.is_empty() {
            return Ok(());
        }
        for need in needs {
            // in_form and hp_below are asked for the move, whoever uses it; the rest when it is given
            if let Unlock::Knows(value) = need {
                let wanted = match value {
                    Value::Text(text) if text.starts_with('@') => continue,
                    value => whole(value, 4, known.ids)?,
                };
                if !self.rows(MOVES, MOVE_ROW)?.chunks_exact(MOVE_ROW).any(|row| MOVE_IDS.iter().any(|at| word(row, *at) == wanted)) {
                    return Err(format!("the game has no move {wanted:#X} to know"));
                }
            }
            if let Unlock::HasAlly(value) | Unlock::Defeated(value) | Unlock::Fused(value) = need {
                self.check_character(whole(value, 4, known.ids)?)?;
            }
        }
        self.made.needs.push(format!("{id:X}:{}", text_of(needs, of, known)?));
        if self.made.needs.iter().map(|text| text.len() + 1).sum::<usize>() > super::features::LONGEST_VALUE {
            return Err("the mods have too many needs".into());
        }
        Ok(())
    }
}

/// refuses an empty list, which would look like a need and be none
pub fn needs_of(key: &str, needs: Option<Vec<Unlock>>) -> Result<Vec<Unlock>, String> {
    match needs {
        Some(needs) if !(1..=MOST_NEEDS).contains(&needs.len()) => Err(format!("{key}: \"needs\" is a list of 1 to {MOST_NEEDS}")),
        needs => Ok(needs.unwrap_or_default()),
    }
}

pub fn of_learning(learned: Option<Learning>) -> Of {
    if matches!(learned, Some(Learning::Slot | Learning::Fusion)) { Of::Slot } else { Of::Battle }
}

fn missions_of(read_game: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<u32> {
    let archive = read_game(MISSION_ARCHIVE).unwrap_or_default();
    let table = jarc::find(&archive, MISSIONS).ok().flatten().unwrap_or_default();
    table.chunks_exact(MISSION_ROW).map(|row| word(row, 0)).collect()
}

/// for what others in a room compare: the same in every install. The needs that name characters have their numbers there, which are this
/// install's for a mod's own; those of a save count as met in a room anyway, so they are left out
pub fn shared_text(text: &str) -> String {
    let (id, needs) = text.split_once(':').unwrap_or((text, ""));
    let same = needs.split(',').filter(|need| !need.starts_with(['M', 'O', 'D', 'F', 'A', 'T', 'C']));
    format!("{id}:{:08X}", crc32(same.collect::<Vec<_>>().join(",").as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<Unlock> {
        serde_json::from_str(text).unwrap()
    }

    fn known(ids: &Ids) -> Known<'_> {
        Known {
            ids,
            moves: HashMap::from([("ss2".to_string(), UNUSED_FORMS[0]), ("wave".to_string(), 0x1234)]),
            forms: HashMap::from([("ss2".to_string(), 1)]),
            missions: vec![0x0CD2_B854],
        }
    }

    #[test]
    fn every_need_has_its_letter() {
        let ids = Ids::from([("kuu".to_string(), 0x4580)]);
        let needs = read(
            r#"[{"type": "story_event", "value": "0x0CD2B854"}, {"type": "has_ally", "value": "@kuu"}, {"type": "knows", "value": "0x358B3033"},
                {"type": "count", "value": {"of": "ring_outs", "at_least": 100}}, {"type": "in_form", "value": "@ss2"}, {"type": "hp_below", "value": 50}]"#,
        );
        assert_eq!(text_of(&needs, Of::Battle, &known(&ids)).unwrap(), "MCD2B854,O4580,K358B3033,C18-100,I1,P50");
        let needs = read(
            r#"[{"type": "defeated", "value": 256}, {"type": "fused", "value": 256}, {"type": "allies_over", "value": 20}, {"type": "training", "value": 3},
                {"type": "rank", "value": "A"}, {"type": "in_form", "value": "super_saiyan"}]"#,
        );
        assert_eq!(text_of(&needs, Of::Battle, &known(&ids)).unwrap(), "D100,F100,A20,T3,R2,I0");
    }

    #[test]
    fn what_cant_be_met_is_refused() {
        let ids = Ids::new();
        let refused = |text: &str, of: Of| text_of(&read(text), of, &known(&ids)).err().unwrap();
        assert!(refused("[]", Of::Battle).contains("1 to 6"));
        assert!(refused(r#"[{"type": "story_event", "value": "0x7C477E21"}]"#, Of::Battle).contains("never done"));
        assert!(refused(r#"[{"type": "story_event", "value": 5}]"#, Of::Battle).contains("no mission"));
        assert!(refused(r#"[{"type": "has_ally", "value": 0}]"#, Of::Battle).contains("hero"));
        assert!(refused(r#"[{"type": "hp_below", "value": 50}]"#, Of::Slot).contains("slot"));
        assert!(refused(r#"[{"type": "rank", "value": "B"}]"#, Of::Character).contains("isn't there yet"));
        assert!(refused(r#"[{"type": "in_form", "value": "@other"}]"#, Of::Battle).contains("@other"));
        assert!(refused(r#"[{"type": "count", "value": {"of": "naps", "at_least": 1}}]"#, Of::Battle).contains("ring_outs"));
        assert!(refused(r#"[{"type": "training", "value": 118}]"#, Of::Battle).contains("117"));
        assert!(needs_of("x", Some(Vec::new())).is_err());
        assert!(serde_json::from_str::<Vec<Unlock>>(r#"[{"type": "moon", "value": 1}]"#).is_err());
    }

    #[test]
    fn the_form_to_be_in_gets_the_lower_level() {
        let (ss3, ss2) = (read(r#"[{"type": "in_form", "value": "@ss2"}]"#), read(r#"[{"type": "in_form", "value": "super_saiyan"}]"#));
        assert_eq!(order_of_forms(&[("ss3", &ss3), ("ss2", &ss2), ("other", &[])]).unwrap(), [1, 0, 2]);
        assert_eq!(order_of_forms(&[("one", &[]), ("two", &[])]).unwrap(), [0, 1]);
        let back = read(r#"[{"type": "knows", "value": "@ss3"}]"#);
        assert!(order_of_forms(&[("ss3", &ss3), ("ss2", &back)]).is_err());
    }

    #[test]
    fn a_room_compares_only_what_counts_there() {
        assert_eq!(shared_text("3C3B6FF1:MCD2B854,K1,P50"), shared_text("3C3B6FF1:K1,O4581,P50"));
        assert_ne!(shared_text("3C3B6FF1:K1,P50"), shared_text("3C3B6FF1:K1,P40"));
    }
}

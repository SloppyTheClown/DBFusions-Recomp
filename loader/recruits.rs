//! the game's own ways to new allies, for the characters of mods: "recruit" (who can be won over in a battle, which the Ziku-kan Radar
//! goes by too), "reward" (a mission gives them) and "appears" (they stand in fights of the open world) of a character in mod.json.
//! The first is in root.jarc, the others are in the field's archive. Format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::characters::{BASE, BASE_ROW, SCOUT, SCOUT_ROW};
use super::jarc;
use super::parts::{put_word, whole, word, Ids, Tables, Value};
use super::unlocks::Unlock;

pub const FIELD: &str = "pac/adv_comm.jarc";
/// Whoever has copies of these tables: the field, the ship, on which the player can be when they are read, and the battle. All have to
/// be the same. Which there are depends on the game's version, the first is in all
pub const ARCHIVES: [&str; 15] = [
    FIELD, "pac/adv_comm_de.jarc", "pac/adv_comm_es.jarc", "pac/adv_comm_fr.jarc", "pac/adv_comm_it.jarc",
    "pac/cap_comm.jarc", "pac/cap_comm_de.jarc", "pac/cap_comm_es.jarc", "pac/cap_comm_fr.jarc", "pac/cap_comm_it.jarc",
    "pac/batpac.jarc", "pac/batpac_de.jarc", "pac/batpac_es.jarc", "pac/batpac_fr.jarc", "pac/batpac_it.jarc",
];

/// 130 missions: +0 the id, +4 1 for a side mission
pub const MISSIONS: &str = "adventure/comm/ev_mission.bin";
pub const MISSION_ROW: usize = 524;
/// three rewards of twelve words each: what kind, the name of the kind, ..., the character, two words that are "None" in an ally's
const REWARDS: usize = 95 * 4;
const REWARD: usize = 12 * 4;
const REWARD_COUNT: usize = 3;
const REWARD_NAME: usize = 4;
const REWARD_ALLY: usize = 9 * 4;
const REWARD_NONES: [usize; 2] = [10 * 4, 11 * 4];
const KIND_ALLY: u32 = 1;
/// the texts "Allies" and "None"
const TEXT_ALLIES: u32 = 0x2873_A35B;
const TEXT_NONE: u32 = 0x8297_D6D4;

/// who fights together: rows of 24 words, a row with a first word starts a group, its leader
pub const GROUPS: &str = "adventure/comm/encount.bin";
const FIGHTER_ROW: usize = 24 * 4;
/// in such a row the row of FIGHTERS
const FIGHTER: usize = 9 * 4;
/// the character, then up to three special moves
pub const FIGHTERS: &str = "adventure/comm/batchara.bin";
const WHO_ROW: usize = 7 * 4;
/// where in the open world the groups stand: +8 the group
pub const PLACES: &str = "adventure/comm/open_info.bin";
const PLACE_ROW: usize = 5 * 4;
const PLACE_GROUP: usize = 8;

/// in SCOUT: three conditions of what, value and a word that isn't used; the first is always the recruiting attack (0x44595C)
const SCOUT_WHO: usize = 4;
const SCOUT_FIRST: usize = 0xC;
const SCOUT_LATER: [usize; 2] = [0x18, 0x24];
const SCOUT_CONDITION: usize = 12;
const HIT: u32 = 1;
const AFTER_STORY_EVENT: u32 = 0x18;
const AFTER_SUB_EVENT: u32 = 0x19;
const NEVER: u32 = 0x1A;
/// in BASE: how likely the recruiting attack works, in percent (0x47EEF0)
pub const CHANCE: usize = 0x3B;
const RANK: usize = 5;
/// by rank, C to G: what 238 of the 239 whom the game lets be recruited have
pub const USUAL_CHANCES: [u8; 5] = [100, 75, 50, 25, 12];
/// level and first moves of somebody who joins; without a row the game lets nobody join (0x423DC8)
const JOINING: &str = "chara/param/chara_member_init_param.bin";
const JOINING_ROW: usize = 0x14;
const JOINING_LEVEL: usize = 4;

/// "recruit" in mod.json: false, true, or when and how likely
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Recruit {
    Possible(bool),
    When(When),
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    /// up to two missions that have to be done first
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<Unlock>,
    /// in percent, missing = as the one it is like, and if that one has none, as usual for the rank
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chance: Option<u8>,
}

/// "appears" in mod.json
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Appears {
    /// a character of the game: wherever it fights in the open world, the new one does too, in place of somebody who stays elsewhere
    pub with: Value,
}

/// what a character has of these
#[derive(Clone, Debug, Default)]
pub struct Ways {
    pub recruit: Option<Recruit>,
    pub reward: Option<Unlock>,
    pub appears: Option<Appears>,
}

impl Ways {
    /// do they need the field's archive?
    pub fn in_field(&self) -> bool {
        let waits = matches!(&self.recruit, Some(Recruit::When(when)) if !when.after.is_empty());
        waits || self.reward.is_some() || self.appears.is_some()
    }
}

/// what the format alone can say; the ids are looked at with the game's tables
pub fn check(key: &str, ways: &Ways) -> Result<(), String> {
    let is_mission = |need: &Unlock| matches!(need, Unlock::StoryEvent(_) | Unlock::SubEvent(_));
    if let Some(Recruit::When(when)) = &ways.recruit {
        if when.after.len() > SCOUT_LATER.len() {
            return Err(format!("{key}: \"recruit\" can wait for at most {} missions", SCOUT_LATER.len()));
        }
        if !when.after.iter().all(is_mission) {
            return Err(format!("{key}: \"recruit\" can only wait for a \"story_event\" or a \"sub_event\""));
        }
        if when.chance.is_some_and(|chance| !(1..=100).contains(&chance)) {
            return Err(format!("{key}: the \"chance\" to recruit it is 1 to 100"));
        }
    }
    if ways.reward.as_ref().is_some_and(|mission| !is_mission(mission)) {
        return Err(format!("{key}: \"reward\" is a \"story_event\" or a \"sub_event\""));
    }
    Ok(())
}

fn mission_id(mission: &Unlock) -> Result<u32, String> {
    match mission {
        Unlock::StoryEvent(id) | Unlock::SubEvent(id) => whole(id, 4, &HashMap::new()),
        _ => Err("it is not a mission".into()),
    }
}

/// each mission, is it a side mission, and how many more rewards it has room for
pub fn missions(table: &[u8]) -> Vec<(u32, bool, usize)> {
    let free = |row: &[u8]| (0..REWARD_COUNT).filter(|index| word(row, REWARDS + index * REWARD) == 0).count();
    table.chunks_exact(MISSION_ROW).map(|row| (word(row, 0), word(row, 4) == 1, free(row))).collect()
}

/// the characters that missions give: the mission and who
pub fn rewarded(table: &[u8]) -> Vec<(u32, u32)> {
    let given = |row: &[u8]| -> Vec<(u32, u32)> {
        let allies = (0..REWARD_COUNT).map(|index| REWARDS + index * REWARD).filter(|at| word(row, *at) == KIND_ALLY);
        allies.map(|at| (word(row, 0), word(row, at + REWARD_ALLY))).collect()
    };
    table.chunks_exact(MISSION_ROW).flat_map(given).collect()
}

/// gives the mission one more reward
fn add_reward(table: &mut [u8], mission: u32, character: u32) -> Result<(), String> {
    let row = table.chunks_exact_mut(MISSION_ROW).find(|row| word(row, 0) == mission);
    let row = row.ok_or_else(|| format!("the game has no mission {mission:#X}"))?;
    let mut rewards = (0..REWARD_COUNT).map(|index| REWARDS + index * REWARD);
    if rewards.clone().any(|at| word(row, at) == KIND_ALLY && word(row, at + REWARD_ALLY) == character) {
        return Ok(());
    }
    let at = rewards.find(|at| word(row, *at) == 0);
    let at = at.ok_or_else(|| format!("mission {mission:#X} gives {REWARD_COUNT} things already, there is no room for a character"))?;
    row[at..at + REWARD].fill(0);
    put_word(row, at, KIND_ALLY);
    put_word(row, at + REWARD_NAME, TEXT_ALLIES);
    put_word(row, at + REWARD_ALLY, character);
    REWARD_NONES.iter().for_each(|none| put_word(row, at + none, TEXT_NONE));
    Ok(())
}

/// the groups of the open world, each as the places of its rows in the table of groups, the leader first
fn open_groups(groups: &[u8], places: &[u8]) -> Vec<Vec<usize>> {
    let used: HashSet<u32> = places.chunks_exact(PLACE_ROW).map(|row| word(row, PLACE_GROUP)).collect();
    let mut all: Vec<(u32, Vec<usize>)> = Vec::new();
    for (index, row) in groups.chunks_exact(FIGHTER_ROW).enumerate() {
        match (word(row, 0), all.last_mut()) {
            (0, Some((_, group))) => group.push(index),
            (id, _) => all.push((id, vec![index])),
        }
    }
    all.into_iter().filter(|(id, _)| used.contains(id)).map(|(_, group)| group).collect()
}

/// the rows of groups whose fighter can make room for somebody beside `with`; from the row `own` of fighters on they are of mods
fn room_beside(groups: &[u8], fighters: &[u8], open: &[Vec<usize>], with: u32, own: usize) -> Vec<usize> {
    let fighter = |index: usize| word(&groups[index * FIGHTER_ROW..], FIGHTER) as usize;
    let who = |index: usize| fighters.chunks_exact(WHO_ROW).nth(fighter(index)).map(|row| word(row, 0));
    // in how many groups everybody is
    let mut left: HashMap<u32, usize> = HashMap::new();
    for group in open {
        for id in group.iter().filter_map(|index| who(*index)).collect::<BTreeSet<u32>>() {
            *left.entry(id).or_default() += 1;
        }
    }
    let mut room = Vec::new();
    for group in open.iter().filter(|group| group.iter().any(|index| who(*index) == Some(with))) {
        // not the leader, whom the field shows, nobody of a mod, and nobody who is nowhere else
        let others = group.iter().skip(1).filter(|index| fighter(**index) < own).filter_map(|index| Some((who(*index)?, *index)));
        let can = others.filter(|(id, _)| *id != with && left[id] > 1);
        if let Some((id, index)) = can.max_by_key(|(id, index)| (left[id], std::cmp::Reverse(*index))) {
            *left.entry(id).or_default() -= 1;
            room.push(index);
        }
    }
    room
}

/// beside whom a character of a mod can appear, and in how many fights
pub fn companions(groups: &[u8], fighters: &[u8], places: &[u8]) -> BTreeMap<u32, usize> {
    let open = open_groups(groups, places);
    let all: BTreeSet<u32> = fighters.chunks_exact(WHO_ROW).map(|row| word(row, 0)).collect();
    let room = all.into_iter().map(|id| (id, room_beside(groups, fighters, &open, id, usize::MAX).len()));
    room.filter(|(_, count)| *count > 0).collect()
}

/// how the game lets somebody be recruited; None = it has nothing about them, so it doesn't
pub fn recruit_of(scout: &[u8], id: u32) -> Option<Recruit> {
    let row = scout.chunks_exact(SCOUT_ROW).find(|row| word(row, SCOUT_WHO) == id)?;
    if matches!(word(row, SCOUT_FIRST), 0 | NEVER) {
        return Some(Recruit::Possible(false));
    }
    let mission = |at: usize| {
        let id = Value::Text(format!("{:#X}", word(row, at + 4)));
        match word(row, at) {
            AFTER_STORY_EVENT => Some(Unlock::StoryEvent(id)),
            AFTER_SUB_EVENT => Some(Unlock::SubEvent(id)),
            _ => None,
        }
    };
    Some(Recruit::When(When { after: SCOUT_LATER.into_iter().filter_map(mission).collect(), chance: None }))
}

impl Tables {
    /// a file of the field's archive, to change
    fn field_table(&mut self, path: &str, row: usize) -> Result<&mut Vec<u8>, String> {
        if !self.made.field.contains_key(path) {
            let (_, archive) = self.field.first().ok_or_else(|| format!("the game has no {FIELD}"))?;
            let content = jarc::find(archive, path)?.ok_or_else(|| format!("the game has no {path}"))?.to_vec();
            if content.is_empty() || content.len() % row != 0 {
                return Err(format!("{path} has no rows of {row} bytes"));
            }
            self.made.field.insert(path.to_owned(), content);
        }
        Ok(self.made.field.get_mut(path).expect("it was just put there"))
    }

    pub(super) fn set_ways(&mut self, title: &str, key: &str, id: u32, like: u32, ways: &Ways) -> Result<(), String> {
        if let Some(recruit) = &ways.recruit {
            self.set_recruit(id, recruit)?;
        }
        let can_join = ways.recruit.as_ref().is_some_and(|recruit| *recruit != Recruit::Possible(false));
        if can_join || ways.reward.is_some() || ways.appears.is_some() {
            self.let_join(id)?;
        }
        if let Some(mission) = &ways.reward {
            add_reward(self.field_table(MISSIONS, MISSION_ROW)?, mission_id(mission)?, id)?;
        }
        if let Some(appears) = &ways.appears {
            let places = self.set_appears(id, like, whole(&appears.with, 4, &Ids::new())?)?;
            log::info!("mods: {title}: {key} is in {places} fights of the open world");
        }
        Ok(())
    }

    fn let_join(&mut self, id: u32) -> Result<(), String> {
        let rows = self.rows(JOINING, JOINING_ROW)?;
        if !rows.chunks_exact(JOINING_ROW).any(|row| word(row, 0) == id) {
            let mut row = [0; JOINING_ROW];
            put_word(&mut row, 0, id);
            row[JOINING_LEVEL] = 1;
            self.put_row(JOINING, &row, usize::MAX)?;
        }
        Ok(())
    }

    fn set_recruit(&mut self, id: u32, recruit: &Recruit) -> Result<(), String> {
        let at_once = When::default();
        let when = match recruit {
            Recruit::Possible(false) => None,
            Recruit::Possible(true) => Some(&at_once),
            Recruit::When(when) => Some(when),
        };
        let known: Vec<u32> = match when.filter(|when| !when.after.is_empty()) {
            Some(_) => self.field_table(MISSIONS, MISSION_ROW)?.chunks_exact(MISSION_ROW).map(|row| word(row, 0)).collect(),
            None => Vec::new(),
        };
        let scout = self.rows(SCOUT, SCOUT_ROW)?;
        let index = match scout.chunks_exact(SCOUT_ROW).position(|row| word(row, SCOUT_WHO) == id) {
            Some(index) => index,
            None => {
                let number = scout.chunks_exact(SCOUT_ROW).map(|row| word(row, 0)).max().unwrap_or(0) + 1;
                let usual = scout.chunks_exact(SCOUT_ROW).find(|row| word(row, SCOUT_FIRST) == HIT);
                let mut row = usual.ok_or("nobody can be recruited in this game")?.to_vec();
                put_word(&mut row, 0, number);
                put_word(&mut row, SCOUT_WHO, id);
                scout.extend(row);
                scout.len() / SCOUT_ROW - 1
            }
        };
        let row = &mut scout[index * SCOUT_ROW..][..SCOUT_ROW];
        row[SCOUT_FIRST..SCOUT_LATER[1] + SCOUT_CONDITION].fill(0);
        put_word(row, SCOUT_FIRST, if when.is_some() { HIT } else { NEVER });
        let Some(when) = when else { return Ok(()) };
        for (at, mission) in SCOUT_LATER.into_iter().zip(&when.after) {
            let wanted = mission_id(mission)?;
            if !known.contains(&wanted) {
                return Err(format!("the game has no mission {wanted:#X}"));
            }
            put_word(row, at, if matches!(mission, Unlock::SubEvent(_)) { AFTER_SUB_EVENT } else { AFTER_STORY_EVENT });
            put_word(row, at + 4, wanted);
        }
        let base = self.rows(BASE, BASE_ROW)?;
        let row = base.chunks_exact_mut(BASE_ROW).find(|row| word(row, 0) == id).ok_or("the character is gone")?;
        row[CHANCE] = match (when.chance, row[CHANCE]) {
            (Some(chance), _) => chance,
            // like somebody who can't be recruited in the game
            (None, 0) => USUAL_CHANCES[(row[RANK] as usize).min(USUAL_CHANCES.len() - 1)],
            (None, known) => known,
        };
        Ok(())
    }

    /// returns in how many fights
    fn set_appears(&mut self, id: u32, like: u32, with: u32) -> Result<usize, String> {
        let places = self.field_table(PLACES, PLACE_ROW)?.clone();
        let mut groups = self.field_table(GROUPS, FIGHTER_ROW)?.clone();
        let (_, archive) = self.field.first().ok_or("the game has no field")?;
        let own = jarc::find(archive, FIGHTERS)?.map_or(0, |table| table.len() / WHO_ROW);
        let fighters = self.field_table(FIGHTERS, WHO_ROW)?;
        let room = room_beside(&groups, fighters, &open_groups(&groups, &places), with, own);
        if room.is_empty() {
            return Err(format!("it can't appear with {with:#X}, who is in no fight of the open world where somebody could make room"));
        }
        // with the moves of the one it is like, where that one fights
        let like = fighters.chunks_exact(WHO_ROW).find(|row| word(row, 0) == like);
        let mut row = like.map_or_else(|| vec![0; WHO_ROW], <[u8]>::to_vec);
        put_word(&mut row, 0, id);
        let number = (fighters.len() / WHO_ROW) as u32;
        fighters.extend(row);
        room.iter().for_each(|index| put_word(&mut groups[index * FIGHTER_ROW..], FIGHTER, number));
        *self.field_table(GROUPS, FIGHTER_ROW)? = groups;
        Ok(room.len())
    }

    /// puts the changed tables into every archive that has them; done: those that are changed already, as the ship's for its lines
    pub(super) fn finish_field(&self, done: &mut Vec<(&'static str, Vec<u8>)>) -> Result<(), String> {
        if self.made.field.is_empty() {
            return Ok(());
        }
        for (path, archive) in &self.field {
            let place = done.iter().position(|(known, _)| known == path);
            let start = place.map_or(archive, |place| &done[place].1);
            let mut files = BTreeMap::new();
            for (name, content) in &self.made.field {
                if jarc::find(start, name)?.is_some() {
                    files.insert(name.clone(), content.clone());
                }
            }
            if files.is_empty() {
                continue;
            }
            let new = jarc::rebuild(start, &files)?;
            match place {
                Some(place) => done[place].1 = new,
                None => done.push((*path, new)),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    fn group(id: u32, fighters: &[u32]) -> Vec<u8> {
        let row = |(index, fighter): (usize, &u32)| {
            let mut row = vec![0; FIGHTER_ROW];
            put_word(&mut row, 0, if index == 0 { id } else { 0 });
            put_word(&mut row, FIGHTER, *fighter);
            row
        };
        fighters.iter().enumerate().flat_map(row).collect()
    }

    #[test]
    fn only_somebody_who_stays_elsewhere_makes_room() {
        // the characters 100 to 104 are the rows 0 to 4
        let fighters: Vec<u8> = (100..105).flat_map(|id| words(&[id, 0, 0, 0, 0, 0, 0])).collect();
        let groups = [group(1, &[0, 1, 2]), group(2, &[3, 2]), group(3, &[2, 4]), group(4, &[0, 1])].concat();
        // the last group stands nowhere
        let places: Vec<u8> = [1, 2, 3].iter().flat_map(|group| words(&[0, 2, *group, 1, 0])).collect();
        let open = open_groups(&groups, &places);
        assert_eq!(open, [vec![0, 1, 2], vec![3, 4], vec![5, 6]]);
        // beside 100: 101 is in no other group of the open world, 102 is
        assert_eq!(room_beside(&groups, &fighters, &open, 100, 5), [2]);
        assert!(room_beside(&groups, &fighters, &open, 104, 5).is_empty(), "the other one leads");
        assert!(room_beside(&groups, &fighters, &open, 100, 2).is_empty(), "102 is of a mod");
        assert_eq!(companions(&groups, &fighters, &places), BTreeMap::from([(100, 1), (101, 1), (103, 1)]));
    }

    #[test]
    fn a_mission_gives_three_things_at_most() {
        let mut table = vec![0; MISSION_ROW];
        put_word(&mut table, 0, 7);
        for id in [0x10, 0x20, 0x20, 0x30] {
            add_reward(&mut table, 7, id).unwrap();
        }
        assert_eq!(missions(&table), [(7, false, 0)]);
        assert!(add_reward(&mut table, 7, 0x40).is_err() && add_reward(&mut table, 8, 0x40).is_err());
    }

    #[test]
    fn what_mod_json_can_say() {
        let read = |text: &str| Ways { recruit: Some(serde_json::from_str(text).unwrap()), ..Ways::default() };
        assert_eq!(read("false").recruit, Some(Recruit::Possible(false)));
        assert!(check("a", &read(r#"{"after": [{"type": "sub_event", "value": "0x1"}], "chance": 50}"#)).is_ok());
        for wrong in [
            r#"{"chance": 0}"#,
            r#"{"chance": 101}"#,
            r#"{"after": [{"type": "allies_over", "value": 3}]}"#,
            r#"{"after": [{"type": "story_event", "value": 1}, {"type": "story_event", "value": 2}, {"type": "story_event", "value": 3}]}"#,
        ] {
            assert!(check("a", &read(wrong)).is_err(), "{wrong}");
        }
        assert!(serde_json::from_str::<Recruit>(r#"{"chanse": 5}"#).is_err());
        assert!(check("a", &Ways { reward: Some(Unlock::AlliesOver(3)), ..Ways::default() }).is_err());
    }
}

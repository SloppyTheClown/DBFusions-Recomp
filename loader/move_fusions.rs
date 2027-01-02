//! two special moves that make a third one in an EX fusion. The game has 30 such pairs in a table of its own: when each of the two who fuse has
//! one of a pair in a slot, the result is offered on the page "Acquired Special Moves", and later the fused character can be taught it
//! a mod changes what a pair makes, or adds a pair. mods/move_fusions keeps the game's lists from running over and the battles of a room alike
//! format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use super::battle::{EQUIPS, EQUIP_MOVE, EQUIP_ROW, MOVES, MOVE_IDS, MOVE_ROW, UNUSED_FORMS};
use super::characters::row_with;
use super::jarc;
use super::moves::{new_move_id, Learning};
use super::parts::{put_word, whole, word, Changes, Tables, Value};
use super::unlocks::Known;

/// a row is the result and the two, as general move ids. The game counts the rows by the file's size and takes the first one with both, in
/// either order; a result of 0 is none (0x58AFEC)
pub const TABLE: &str = "battle/pac/ex_skill_fusion_param.bin";
pub const ROW: usize = 0xC;
const RESULT: usize = 0;
const FIRST: usize = 4;
const SECOND: usize = 8;
/// what mods/move_fusions has room for
const MOST_CHANGED: usize = 512;
/// as the result: the two make nothing any more
pub const NOTHING: &str = "none";

/// what two moves make
pub struct MoveFusion {
    pub key: String,
    /// NOTHING or a move
    pub result: Value,
    pub first: Value,
    pub second: Value,
}

/// the row the game finds for the two
fn place_of(table: &[u8], one: u32, other: u32) -> Option<usize> {
    table.chunks_exact(ROW).position(|row| {
        let pair = (word(row, FIRST), word(row, SECOND));
        pair == (one, other) || pair == (other, one)
    })
}

fn result_of(table: &[u8], one: u32, other: u32) -> u32 {
    place_of(table, one, other).map_or(0, |place| word(&table[place * ROW..], RESULT))
}

/// puts in what the two make; 0 is nothing
fn mix(table: &mut Vec<u8>, result: u32, one: u32, other: u32) {
    match place_of(table, one, other) {
        Some(place) => put_word(&mut table[place * ROW..], RESULT, result),
        // it makes nothing already
        None if result == 0 => {}
        None => table.extend([result, one, other].iter().flat_map(|id| id.to_le_bytes())),
    }
}

/// "<one>,<other>,<what the game makes of them, 0 for nothing>" in hex, for each pair that isn't the game's: mods/move_fusions reads them
fn differences(before: &[u8], after: &[u8]) -> Vec<String> {
    let mut pairs: Vec<(u32, u32)> = before.chunks_exact(ROW).chain(after.chunks_exact(ROW))
        .map(|row| (word(row, FIRST), word(row, SECOND)))
        .map(|(one, other)| (one.min(other), one.max(other)))
        .collect();
    pairs.sort();
    pairs.dedup();
    let changed = pairs.into_iter().filter(|&(one, other)| result_of(before, one, other) != result_of(after, one, other));
    changed.map(|(one, other)| format!("{one:X},{other:X},{:X}", result_of(before, one, other))).collect()
}

/// not those the transformations of mods take the place of
pub fn can_be_in_a_slot(id: u32) -> bool {
    !UNUSED_FORMS.contains(&id)
}

/// what the game or its tables so far make of two moves: (result, one, other)
pub fn rows(table: &[u8]) -> Vec<(u32, u32, u32)> {
    table.chunks_exact(ROW).map(|row| (word(row, RESULT), word(row, FIRST), word(row, SECOND))).collect()
}

impl Tables {
    /// a move that can be in a slot
    fn slot_move(&mut self, value: &Value, known: &Known) -> Result<u32, String> {
        let (id, name) = match value {
            Value::Text(text) if text.starts_with('@') => {
                let id = match text[1..].split_once('/') {
                    Some((owner, key)) => new_move_id(owner, key),
                    None => *known.moves.get(&text[1..]).ok_or_else(|| format!("{text:?} is no move of this mod"))?,
                };
                (id, text.clone())
            }
            value => whole(value, 4, known.ids).map(|id| (id, format!("{id:#010x}")))?,
        };
        if !can_be_in_a_slot(id) {
            return Err(format!("{name} is a transformation, which is in no slot"));
        }
        if row_with(self.rows(MOVES, MOVE_ROW)?, MOVE_ROW, MOVE_IDS[0], id).is_none() {
            return Err(format!("there is no move {name}"));
        }
        if self.made.always.contains(&id) {
            return Err(format!("{name} is never in a slot, it needs \"learned\": \"slot\" or \"fusion\""));
        }
        if row_with(self.rows(EQUIPS, EQUIP_ROW)?, EQUIP_ROW, EQUIP_MOVE, id).is_none() {
            return Err(format!("nobody can have the move {name}, the game has no version of it"));
        }
        Ok(id)
    }

    pub(super) fn change_move_fusion(&mut self, title: &str, fusion: &MoveFusion, known: &Known) -> Result<(), String> {
        let (one, other) = (self.slot_move(&fusion.first, known)?, self.slot_move(&fusion.second, known)?);
        let result = match &fusion.result {
            Value::Text(text) if text == NOTHING => 0,
            result => self.slot_move(result, known)?,
        };
        let table = self.table(TABLE)?;
        if table.len() % ROW != 0 {
            return Err(format!("{TABLE} has no rows of {ROW:#X} bytes"));
        }
        mix(table, result, one, other);
        if self.changed_move_fusions().len() > MOST_CHANGED {
            return Err(format!("the mods change more than {MOST_CHANGED} pairs of moves"));
        }
        log::info!("mods: {title}: {}: the moves {one:08X} and {other:08X} make {result:08X}", fusion.key);
        Ok(())
    }

    /// for FUSIONS_MIXED
    pub(super) fn changed_move_fusions(&self) -> Vec<String> {
        let Some(after) = self.made.changed.get(TABLE) else { return Vec::new() };
        let before = jarc::find(&self.root, TABLE).ok().flatten().unwrap_or_default();
        differences(before, after)
    }
}

/// the moves that only a fusion gives, and that no pair of this package makes; another mod may have one
pub(super) fn without_pair(changes: &Changes) -> Vec<&str> {
    let only_by_fusion = changes.moves.iter().filter(|change| change.learned == Some(Learning::Fusion)).map(|change| change.key.as_str());
    let is_made = |key: &str| {
        changes.move_fusions.iter().any(|fusion| matches!(&fusion.result, Value::Text(text) if text.strip_prefix('@') == Some(key)))
    };
    only_by_fusion.filter(|key| !is_made(key)).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;

    use super::super::parts::Ids;
    use super::*;

    fn table(rows: &[[u32; 3]]) -> Vec<u8> {
        rows.iter().flatten().flat_map(|id| id.to_le_bytes()).collect()
    }

    #[test]
    fn a_pair_is_changed_added_or_makes_nothing() {
        let before = table(&[[9, 1, 2], [8, 3, 4]]);
        let mut after = before.clone();
        mix(&mut after, 7, 2, 1);
        mix(&mut after, 6, 5, 5);
        mix(&mut after, 0, 3, 4);
        mix(&mut after, 0, 1, 3);
        assert_eq!(after, table(&[[7, 1, 2], [0, 3, 4], [6, 5, 5]]));
        assert_eq!(differences(&before, &after), ["1,2,9", "3,4,8", "5,5,0"]);
        mix(&mut after, 9, 1, 2);
        mix(&mut after, 8, 4, 3);
        mix(&mut after, 0, 5, 5);
        // a row without a result is as good as none
        assert!(differences(&before, &after).is_empty());
    }

    #[test]
    fn only_moves_in_slots_are_mixed() {
        let mut tables = Tables::new(Vec::new(), None, Path::new(""), Default::default());
        let (mut moves, mut equips) = (Vec::new(), Vec::new());
        let of_other = new_move_id("other", "wave");
        for id in [1, 2, 3, 4, of_other, UNUSED_FORMS[0]] {
            let (mut row, mut version) = (vec![0; MOVE_ROW], vec![0; EQUIP_ROW]);
            put_word(&mut row, MOVE_IDS[0], id);
            put_word(&mut version, EQUIP_MOVE, id);
            moves.extend(row);
            if id != 3 {
                equips.extend(version);
            }
        }
        tables.made.changed.insert(MOVES.into(), moves);
        tables.made.changed.insert(EQUIPS.into(), equips);
        tables.made.changed.insert(TABLE.into(), Vec::new());
        tables.made.always.push(4);
        let ids = Ids::new();
        let known = Known { moves: HashMap::from([("own".to_string(), 2), ("always".to_string(), 4)]), ..Known::nothing(&ids) };
        let text = |text: &str| Value::Text(text.into());
        let fusion = |result: Value, first: Value, second: Value| MoveFusion { key: "f".into(), result, first, second };
        tables.change_move_fusion("x", &fusion(text("@other/wave"), Value::Whole(1), text("@own")), &known).unwrap();
        assert_eq!(rows(&tables.made.changed[TABLE]), [(of_other, 1, 2)]);
        let mut refused = |what: Value| tables.change_move_fusion("x", &fusion(what, Value::Whole(1), Value::Whole(1)), &known).err().unwrap();
        assert!(refused(text("@gone")).contains("of this mod"));
        assert!(refused(text("@gone/wave")).contains("no move"));
        assert!(refused(Value::Whole(77)).contains("no move"));
        assert!(refused(Value::Whole(3)).contains("no version"));
        assert!(refused(text("@always")).contains("slot"));
        assert!(refused(Value::Whole(UNUSED_FORMS[0] as i64)).contains("transformation"));
        tables.change_move_fusion("x", &fusion(text(NOTHING), text("@own"), Value::Whole(1)), &known).unwrap();
        assert_eq!(rows(&tables.made.changed[TABLE]), [(0, 1, 2)]);
    }
}

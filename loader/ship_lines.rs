//! what characters say on the ship. Everybody the player owns can roam there, a mod's characters too, but the game has one fixed line for each
//! look, in a table of its own. A look that isn't in there says the table's first line (Goku's "Heya!"), so each character of a mod that has a
//! look of its own gets a row: with the mod's own text, else with the line of the character it is like
//! format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use std::collections::{BTreeMap, HashMap};

use super::characters::{fitted, main_texts, OwnLook, Room, BASE, BASE_LOOK, BASE_ROW};
use super::parts::{crc32, put_word, whole, word, Ids, Tables, Value};
use super::{jarc, messages};

/// the European game has one for each language, the others only the first
pub const ARCHIVES: [&str; 5] = ["pac/cap_comm.jarc", "pac/cap_comm_de.jarc", "pac/cap_comm_es.jarc", "pac/cap_comm_fr.jarc", "pac/cap_comm_it.jarc"];
pub const TABLE: &str = "camp/comm/campchara.bin";
/// in a row: the CRC32 of the look's name as in base_param, the message, and things that are the same in all rows. The game looks from the
/// first row on, in no order, and takes the count from the size (0x404884)
pub const ROW: usize = 0x20;
const ROW_LOOK: usize = 0;
pub const ROW_MESSAGE: usize = 4;
/// the text "0"; anything else, here or in the word before it, means a talk event instead of a line
const ROW_EVENT: usize = 0xC;
const NO_EVENT: u32 = 0x30;

/// The game breaks no lines. 42 letters of its font fitted the screen with the character in the middle of it, 82 ran out on both sides, and its
/// own English lines have up to 33 but for a few (seen in the running game, 2027-01-02)
const BUBBLE: Room = Room { longest: 36, wrapped: 33, lines: 4, own_lines: 4 };

/// the line of one of the game's characters, or of a mod's
pub struct ShipLine {
    pub key: String,
    pub character: Value,
    pub text: String,
}

/// a character whose look may not be in the table
#[derive(Clone)]
pub struct Speaker {
    /// whose line it has without one of its own
    like_look: u32,
    /// its own message
    line: Option<u32>,
}

/// the text as the bubble can show it, and whether its end is left out
pub fn fit(text: &str) -> Result<(String, bool), String> {
    if text.trim().is_empty() {
        return Err("what somebody says on the ship can't be empty".into());
    }
    // the game's own marks, for readings and colours
    if text.contains('<') {
        return Err("what somebody says on the ship can't have a < in it".into());
    }
    Ok(fitted(text.trim(), &BUBBLE))
}

/// by the look: the message of its line
pub fn lines(archive: &[u8]) -> Result<HashMap<u32, u32>, String> {
    let table = jarc::find(archive, TABLE)?.ok_or_else(|| format!("the game has no {TABLE}"))?;
    let mut lines = HashMap::new();
    for row in table.chunks_exact(ROW) {
        // the first one counts
        lines.entry(word(row, ROW_LOOK)).or_insert(word(row, ROW_MESSAGE));
    }
    Ok(lines)
}

/// what the character with this look says now
pub fn line_of(archive: &[u8], system: &[u8], loose: &[super::characters::GameFile], look: u32) -> Result<Option<String>, String> {
    let Some(message) = lines(archive)?.get(&look).copied() else { return Ok(None) };
    Ok(messages::readable(main_texts(system, loose)?)?.get(&message).cloned())
}

/// the table with these lines: a look that is in there gets another message, the others a row at the end
fn with_lines(table: &[u8], new: &BTreeMap<u32, u32>) -> Result<Vec<u8>, String> {
    if table.is_empty() || table.len() % ROW != 0 {
        return Err(format!("{TABLE} has no rows of {ROW:#X} bytes"));
    }
    let mut table = table.to_vec();
    for (&look, &message) in new {
        if let Some(row) = table.chunks_exact_mut(ROW).find(|row| word(row, ROW_LOOK) == look) {
            put_word(row, ROW_MESSAGE, message);
            continue;
        }
        let mut row = [0; ROW];
        put_word(&mut row, ROW_LOOK, look);
        put_word(&mut row, ROW_MESSAGE, message);
        put_word(&mut row, ROW_EVENT, NO_EVENT);
        table.extend(row);
    }
    Ok(table)
}

impl Tables {
    /// notes a character of a mod; like_look: of the one it starts as, or of itself before the mod
    pub(super) fn note_speaker(&mut self, id: u32, like: u32, like_look: u32) {
        // that one may have a mod's look itself
        let like_look = self.made.speakers.get(&like).map_or(like_look, |speaker| speaker.like_look);
        self.made.speakers.entry(id).or_insert(Speaker { like_look, line: None });
    }

    /// key: of the item it is from
    pub(super) fn set_ship_line(&mut self, owner: &str, title: &str, key: &str, id: u32, text: &str) -> Result<(), String> {
        let base = self.rows(BASE, BASE_ROW)?;
        // the first two are the created hero, who never roams
        let row = base.chunks_exact(BASE_ROW).skip(2).find(|row| word(row, 0) == id);
        let look = word(row.ok_or_else(|| format!("nobody with the id {id:#X} roams on the ship"))?, BASE_LOOK);
        let (text, cut) = fit(text)?;
        if cut {
            log::warn!("mods: {title}: what {key} says on the ship is longer than the bubble, its end is left out");
        }
        // no key of a package has a colon
        let message = format!("mod:{owner}:{key}:ship");
        self.put_message(&message, &text)?;
        self.note_speaker(id, id, look);
        self.made.speakers.get_mut(&id).expect("it was just noted").line = Some(crc32(message.as_bytes()));
        Ok(())
    }

    pub(super) fn change_ship_line(&mut self, owner: &str, title: &str, line: &ShipLine, ids: &Ids) -> Result<(), String> {
        let id = whole(&line.character, 4, ids)?;
        self.set_ship_line(owner, title, &line.key, id, &line.text)
    }

    /// before the looks are put together: a line belongs to a look, so somebody with one of their own needs a look nobody else has
    pub(super) fn part_looks_of_speakers(&mut self) -> Result<(), String> {
        let with_line: Vec<u32> = self.made.speakers.iter().filter(|(_, speaker)| speaker.line.is_some()).map(|(id, _)| *id).collect();
        for id in with_line {
            let base = self.rows(BASE, BASE_ROW)?;
            let Some(row) = base.chunks_exact(BASE_ROW).find(|row| word(row, 0) == id) else { continue };
            let (mut row, look) = (row.to_vec(), word(row, BASE_LOOK));
            if !base.chunks_exact(BASE_ROW).any(|other| word(other, 0) != id && word(other, BASE_LOOK) == look) {
                continue;
            }
            let of_a_mod = self.made.looks.iter().find(|(name, _)| crc32(name.as_bytes()) == look).map(|(_, content)| content.clone());
            let content = match of_a_mod {
                Some(content) => content,
                None => self.own_look(&OwnLook { file: None, parts: BTreeMap::new() }, look, &Ids::new())?,
            };
            let name = format!("mod_ship_{id:08x}");
            put_word(&mut row, BASE_LOOK, crc32(name.as_bytes()));
            self.made.looks.insert(name, content);
            self.put_row(BASE, &row, usize::MAX)?;
        }
        Ok(())
    }

    /// the archives with the lines of the mods' characters, those of the game that it has
    pub(super) fn finish_ship_lines(&mut self) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
        if self.made.speakers.is_empty() || self.ship_archives.is_empty() {
            return Ok(Vec::new());
        }
        let looks: HashMap<u32, u32> = self.rows(BASE, BASE_ROW)?.chunks_exact(BASE_ROW).map(|row| (word(row, 0), word(row, BASE_LOOK))).collect();
        let mut done = Vec::new();
        for (path, archive) in &self.ship_archives {
            let known = lines(archive)?;
            let mut new = BTreeMap::new();
            for (id, speaker) in &self.made.speakers {
                let Some(look) = looks.get(id) else { continue };
                let message = speaker.line.or_else(|| known.get(&speaker.like_look).copied().filter(|_| !known.contains_key(look)));
                new.extend(message.map(|message| (*look, message)));
            }
            if new.is_empty() {
                continue;
            }
            let table = jarc::find(archive, TABLE)?.ok_or_else(|| format!("the game has no {TABLE}"))?;
            let files = BTreeMap::from([(TABLE.to_string(), with_lines(table, &new)?)]);
            done.push((*path, jarc::rebuild(archive, &files)?));
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(look: u32, message: u32) -> Vec<u8> {
        [look, message, 0, NO_EVENT, 0, 0, 0, 0].iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    #[test]
    fn known_looks_change_and_new_ones_come_last() {
        let table = [row(7, 70), row(5, 50)].concat();
        let new = with_lines(&table, &BTreeMap::from([(5, 51), (9, 90)])).unwrap();
        assert_eq!(new, [row(7, 70), row(5, 51), row(9, 90)].concat());
        assert!(with_lines(&table[1..], &BTreeMap::new()).is_err());
    }

    #[test]
    fn a_line_fits_the_bubble() {
        assert_eq!(fit("Two heads are\nbetter than one! ").unwrap(), ("Two heads are\nbetter than one!".into(), false));
        let (long, cut) = fit("I have been waiting here for a very long time, and nobody brought me anything to eat.").unwrap();
        assert!(!cut && long.lines().count() == 3 && long.lines().all(|line| line.len() <= BUBBLE.wrapped), "{long}");
        assert!(fit(&"many words ".repeat(40)).unwrap().1);
        assert!(fit(" \n").is_err() && fit("<1=a>").is_err());
    }
}

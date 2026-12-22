//! the game's characters by name, w/ the name of the look each wears: a mod's look is for one of them, and "025a" tells a player nothing
//! for the converter's page of the mod loader; put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::collections::HashMap;

use super::characters::{BASE, BASE_LOOK, BASE_NAME, BASE_NUMBER, BASE_ROW, LOOK_ARCHIVE, NO_NUMBER};
use super::parts::{crc32, word};
use super::{jarc, messages};

#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    pub id: u32,
    /// what the Character List shows, None for one that isn't in it
    pub number: Option<u16>,
    pub name: String,
    /// the look's name, like 025a
    pub look: String,
    /// that look's file
    pub look_file: Vec<u8>,
}

/// root: the game's pac/root.jarc, texts: its file of texts (characters::main_texts); in the Character List's order, those not in it at the end
pub fn read(root: &[u8], texts: &[u8]) -> Result<Vec<Character>, String> {
    let archive = jarc::find(root, LOOK_ARCHIVE)?.ok_or("the game has no looks")?;
    // a look file starts with its name; a base_param row has that name's CRC32
    let name_of = |look: &[u8]| {
        let name = look.split(|&byte| byte == 0).next().unwrap_or_default();
        (crc32(name), (String::from_utf8_lossy(name).into_owned(), look.to_vec()))
    };
    let looks: HashMap<u32, (String, Vec<u8>)> = jarc::files(archive)?.into_values().map(name_of).collect();
    let texts = messages::readable(texts)?;
    let rows = jarc::find(root, BASE)?.ok_or("the game has no characters")?;
    let character = |row: &[u8]| {
        let number = u16::from_le_bytes([row[BASE_NUMBER], row[BASE_NUMBER + 1]]);
        let name = texts.get(&word(row, BASE_NAME)).filter(|name| !name.trim().is_empty())?;
        let (look, look_file) = looks.get(&word(row, BASE_LOOK)).filter(|(look, _)| !look.is_empty())?;
        let number = (number != NO_NUMBER).then_some(number);
        Some(Character { id: word(row, 0), number, name: name.clone(), look: look.clone(), look_file: look_file.clone() })
    };
    let mut characters: Vec<Character> = rows.chunks_exact(BASE_ROW).filter_map(character).collect();
    characters.sort_by_key(|character| character.number.map_or(u32::MAX, u32::from));
    Ok(characters)
}

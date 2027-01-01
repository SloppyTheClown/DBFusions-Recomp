//! special moves of mod packages: a changed one of the game, or a new one that its characters have in battles, on top of their own
//! a new move is a row more in the game's two tables of moves (it counts them by the files' sizes, 0x429784 and 0x4297B4). Like a
//! transformation it is in no save, so it has no slot; who gets it is for the game's code, mods/battle_forms/battle_forms.c, which
//! reads FUSIONS_MOVES
//! a scene (the film of a move, special/<name>.jarc) of a mod gets a name of its own, no file of the game is replaced
//! format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use std::sync::Arc;

use super::battle::{Learner, EFFECTS, EFFECT_ROW, EQUIPS, EQUIP_MOVE, EQUIP_NAME, EQUIP_ROW, EQUIP_VERSION, MOST_ENERGY, MOST_LEARNERS};
use super::battle::{MOVES, MOVE_DESCRIPTION, MOVE_ENERGY, MOVE_IDS, MOVE_NAME, MOVE_ROW};
use super::characters::row_with;
use super::parts::{crc32, put_word, set_fields, whole, word, Field, Ids, Tables, Value};
use super::{jarc, CpkFile, Made};

/// a move's row starts with the file name of its scene; the names at 0x40 and 0x60 are those of whoever it hits
pub const MOVE_SCENE: usize = 0;
pub const SCENE_NAME: usize = 0x20;
const MOVE_POWER: usize = 0xE0;
/// what it does to who it hits, a row of EFFECTS
const MOVE_EFFECT: usize = 0x104;
/// the strongest of the game's have about 1000
const MOST_POWER: u32 = 9999;

/// a version of a move: the number saves know it by, and whether random picks leave it out (0x3C bytes, 0x58FECC)
const EQUIP_NUMBER: usize = 0;
const EQUIP_NOT_RANDOM: usize = 3;
/// means no move there
const NO_NUMBER: usize = 0xFFFF;

/// what the game knows about each scene (0x594504 looks for the row): the CRC-32 of its name without the ending, the name of the scene
/// whose sounds it uses, then the CRC-32 of the name of everyone in it
const SCENES: &str = "special/cut_scene_param.bin";
const SCENE_ROW: usize = 0x54;
const SCENE_SOUNDS: usize = 4;
const SCENE_CAST: usize = 0x28;
/// in the param.bin of a scene: how many cuts, then each with who is in it, a bit for each of ACTORS
const CUTS: usize = 8;
const CUT_SIZE: usize = 16;
const CUT_WHO: usize = 4;
const ACTORS: [&str; 10] = ["com", "party1", "party2", "party3", "party4", "enemy1", "enemy2", "enemy3", "enemy4", "enemy5"];

/// as many as mods/battle_forms has room for
const MOST_GIVEN: usize = 64;

/// "replace" changes one of the game's, "like" makes a new one that starts as a copy of it
pub struct Move {
    pub key: String,
    pub like: Option<Value>,
    pub replace: Option<Value>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub energy: Option<u32>,
    pub power: Option<u32>,
    pub effect: Option<Value>,
    pub fields: Vec<Field>,
    pub scene: Option<OwnScene>,
    /// who has it in battles, whatever moves they learned
    pub learners: Vec<Learner>,
}

/// the film of a move
pub struct OwnScene {
    pub file: Vec<u8>,
    /// the name of the scene whose sounds it uses, such as spc_as_0380; missing = those of the scene it takes the place of
    pub sounds_of: Option<String>,
}

pub fn scene_of(row: &[u8]) -> String {
    let name = &row[MOVE_SCENE..MOVE_SCENE + SCENE_NAME];
    let end = name.iter().position(|byte| *byte == 0).unwrap_or(SCENE_NAME);
    String::from_utf8_lossy(&name[..end]).into_owned()
}

fn without_ending(scene: &str) -> &str {
    scene.strip_suffix(".jarc").unwrap_or(scene)
}

/// everyone in the cuts of a scene, as the game's table has them
fn cast_of(scene: &[u8]) -> Result<Vec<u32>, String> {
    let broken = || "its scene is no scene of the game".to_string();
    let find = |name: &str| jarc::find(scene, name).ok().flatten();
    let cuts = find("param.bin").filter(|cuts| cuts.len() >= CUTS).ok_or_else(broken)?;
    find("timeline.jfmt").ok_or_else(broken)?;
    let size = (word(cuts, 4) as usize).checked_mul(CUT_SIZE).and_then(|size| size.checked_add(CUTS)).ok_or_else(broken)?;
    let rows = cuts.get(CUTS..size).ok_or_else(broken)?;
    let who = rows.chunks_exact(CUT_SIZE).fold(0, |who, cut| who | word(cut, CUT_WHO));
    Ok(ACTORS.iter().enumerate().filter(|(bit, _)| who >> bit & 1 != 0).map(|(_, name)| crc32(name.as_bytes())).collect())
}

/// "<move>,<its row in EQUIPS>:<character>@<level>,...", the numbers of moves and characters in hex, for mods/battle_forms
fn move_text(id: u32, row: usize, learners: &[(u32, u32)]) -> String {
    let who: Vec<String> = learners.iter().map(|(character, level)| format!("{character:X}@{level}")).collect();
    format!("{id:X},{row}:{}", who.join(","))
}

impl Tables {
    /// gives a move a scene: `row` is its place in MOVES. Returns the file to add to the game's
    pub fn give_scene(&mut self, row: usize, scene: &OwnScene) -> Result<CpkFile, String> {
        let old = scene_of(&self.rows(MOVES, MOVE_ROW)?[row * MOVE_ROW..][..MOVE_ROW]);
        // named by what is in it: players with the same row have the same film, and rows are what shared_content.rs compares
        let name = format!("ms_{:08x}", crc32(&scene.file));
        let cast = cast_of(&scene.file)?;

        let table = self.rows(SCENES, SCENE_ROW)?;
        let known = |name: &str| row_with(table, SCENE_ROW, 0, crc32(without_ending(name).as_bytes())).map(<[u8]>::to_vec);
        let mut own = known(&old).unwrap_or_else(|| vec![0; SCENE_ROW]);
        let sounds = match scene.sounds_of.as_deref().map(without_ending) {
            // a scene can use another one's sounds, so what it uses counts, not its name
            Some(wanted) => match known(wanted) {
                Some(row) if row[SCENE_SOUNDS] != 0 => Some(row[SCENE_SOUNDS..][..SCENE_NAME].to_vec()),
                Some(_) => Some(wanted.as_bytes().to_vec()),
                None => return Err(format!("the game has no scene {wanted:?} to take sounds from")),
            },
            None if own[SCENE_SOUNDS] == 0 => Some(without_ending(&old).as_bytes().to_vec()),
            None => None,
        };
        if let Some(sounds) = sounds {
            let place = &mut own[SCENE_SOUNDS..][..SCENE_NAME];
            if sounds.len() > place.len() {
                return Err("the name of the scene with the sounds is too long".into());
            }
            place.fill(0);
            place[..sounds.len()].copy_from_slice(&sounds);
        }
        put_word(&mut own, 0, crc32(name.as_bytes()));
        for actor in cast {
            let list = || (SCENE_CAST..SCENE_ROW).step_by(4);
            if list().any(|at| word(&own, at) == actor) {
                continue;
            }
            let free = list().find(|&at| word(&own, at) == 0).ok_or("too many are in its scene")?;
            put_word(&mut own, free, actor);
        }
        self.put_row(SCENES, &own, usize::MAX)?;

        let file = format!("{name}.jarc");
        let place = &mut self.rows(MOVES, MOVE_ROW)?[row * MOVE_ROW..][..SCENE_NAME];
        place.fill(0);
        place[..file.len()].copy_from_slice(file.as_bytes());
        Ok(CpkFile { path: format!("special/{file}"), add: true, data: Arc::new(Made(scene.file.clone())) })
    }

    pub fn change_move(&mut self, owner: &str, title: &str, change: &Move, ids: &Ids) -> Result<Vec<CpkFile>, String> {
        let (from, is_new) = match (&change.like, &change.replace) {
            (Some(like), None) => (whole(like, 4, ids)?, true),
            (None, Some(replace)) => (whole(replace, 4, ids)?, false),
            _ => return Err("it needs \"like\" or \"replace\", a move of the game".into()),
        };
        if change.energy.is_some_and(|energy| energy > MOST_ENERGY) || change.power.is_some_and(|power| power > MOST_POWER) {
            return Err(format!("it can cost 0 to {MOST_ENERGY} Ki and have a power of 0 to {MOST_POWER}"));
        }
        if change.learners.len() > MOST_LEARNERS || is_new && change.learners.is_empty() {
            return Err(format!("it needs 1 to {MOST_LEARNERS} characters that have it"));
        }
        if !change.learners.is_empty() && self.made.moves.len() >= MOST_GIVEN {
            return Err(format!("the mods above it have {MOST_GIVEN} moves already, there is no room for more"));
        }
        let mut learners = Vec::new();
        for learner in &change.learners {
            if !learner.parts.is_empty() {
                return Err("only a transformation has \"parts\" for a character".into());
            }
            let character = whole(&learner.character, 4, ids)?;
            self.check_character(character)?;
            learners.push((character, learner.level));
        }

        let own_key = format!("mod:{owner}:{}", change.key);
        let moves = self.rows(MOVES, MOVE_ROW)?;
        let old = moves.chunks_exact(MOVE_ROW).position(|row| word(row, MOVE_IDS[0]) == from);
        let old = old.ok_or_else(|| format!("the game has no move {from:#X}"))?;
        let (mut row, mut index, mut id) = (moves[old * MOVE_ROW..][..MOVE_ROW].to_vec(), old, from);
        if is_new {
            id = crc32(own_key.as_bytes());
            index = moves.len() / MOVE_ROW;
            if MOVE_IDS.iter().any(|&at| row_with(moves, MOVE_ROW, at, id).is_some()) {
                return Err("another move has its number, give it another key".into());
            }
            // the second is that of the move it is a kind of; most are their own
            for at in MOVE_IDS.into_iter().filter(|&at| word(&row, at) == from).collect::<Vec<_>>() {
                put_word(&mut row, at, id);
            }
        }
        if let Some(name) = &change.name {
            self.put_message(&own_key, name)?;
            put_word(&mut row, MOVE_NAME, crc32(own_key.as_bytes()));
        }
        if let Some(description) = &change.description {
            let key = format!("{own_key}_description");
            self.put_message(&key, description)?;
            put_word(&mut row, MOVE_DESCRIPTION, crc32(key.as_bytes()));
        }
        if let Some(effect) = &change.effect {
            let effect = whole(effect, 4, ids)?;
            if effect != 0 && row_with(self.rows(EFFECTS, EFFECT_ROW)?, EFFECT_ROW, 0, effect).is_none() {
                return Err(format!("the game has no effect {effect:#X}"));
            }
            put_word(&mut row, MOVE_EFFECT, effect);
        }
        for (at, value) in [(MOVE_ENERGY, change.energy), (MOVE_POWER, change.power)] {
            if let Some(value) = value {
                put_word(&mut row, at, value);
            }
        }
        if let Some(field) = change.fields.iter().find(|field| field.at < MOVE_NAME) {
            return Err(format!("the field at {:#X} is its scene or its number, those can't be set", field.at));
        }
        set_fields(&mut row, &change.fields, ids)?;
        let name = word(&row, MOVE_NAME);
        let moves = self.rows(MOVES, MOVE_ROW)?;
        if is_new {
            moves.extend(row);
        } else {
            moves[index * MOVE_ROW..][..MOVE_ROW].copy_from_slice(&row);
        }
        let files = change.scene.iter().map(|scene| self.give_scene(index, scene)).collect::<Result<Vec<_>, _>>()?;

        let version = is_new.then(|| (id, crc32(format!("{own_key}_version").as_bytes())));
        let equip = self.name_versions(from, version, name)?;
        if !learners.is_empty() {
            self.made.moves.push(move_text(id, equip, &learners));
            if self.made.moves.iter().map(|text| text.len() + 1).sum::<usize>() > super::features::LONGEST_VALUE {
                return Err("the mods have too many moves for too many characters".into());
            }
        }
        log::info!("mods: {title}: {} is {} move {id:08X}, row {equip}", change.key, if is_new { "a new" } else { "the game's" });
        Ok(files)
    }

    /// gives the versions of move `from` a name, or makes the only one of a new move, (move, version), from its first.
    /// Returns the row of the first version
    fn name_versions(&mut self, from: u32, new: Option<(u32, u32)>, name: u32) -> Result<usize, String> {
        let equips = self.rows(EQUIPS, EQUIP_ROW)?;
        let first = equips.chunks_exact(EQUIP_ROW).position(|row| word(row, EQUIP_MOVE) == from);
        let first = first.ok_or("nobody can have that move, the game has no version of it")?;
        let Some((id, version)) = new else {
            for row in equips.chunks_exact_mut(EQUIP_ROW).filter(|row| word(row, EQUIP_MOVE) == from) {
                put_word(row, EQUIP_NAME, name);
            }
            return Ok(first);
        };
        let number_of = |row: &[u8]| usize::from(u16::from_le_bytes([row[EQUIP_NUMBER], row[EQUIP_NUMBER + 1]]));
        let number = equips.chunks_exact(EQUIP_ROW).map(number_of).filter(|number| *number < NO_NUMBER).max().map_or(0, |most| most + 1);
        if number >= NO_NUMBER || row_with(equips, EQUIP_ROW, EQUIP_VERSION, version).is_some() {
            return Err("there is no number left for it".into());
        }
        let mut row = equips[first * EQUIP_ROW..][..EQUIP_ROW].to_vec();
        row[EQUIP_NUMBER..EQUIP_NUMBER + 2].copy_from_slice(&(number as u16).to_le_bytes());
        // nobody finds it by chance: in a save it would be nothing once the mod is gone
        row[EQUIP_NOT_RANDOM] = 1;
        put_word(&mut row, EQUIP_VERSION, version);
        put_word(&mut row, EQUIP_MOVE, id);
        put_word(&mut row, EQUIP_NAME, name);
        equips.extend(row);
        Ok(equips.len() / EQUIP_ROW - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_told_to_the_game_as_text() {
        assert_eq!(move_text(0xAB12, 3658, &[(0x100, 1), (0, 20)]), "AB12,3658:100@1,0@20");
    }

    #[test]
    fn a_scene_name_ends_at_the_zero() {
        let mut row = [0; MOVE_ROW];
        row[..16].copy_from_slice(b"spc_as_0380.jarc");
        assert_eq!(without_ending(&scene_of(&row)), "spc_as_0380");
    }

    #[test]
    fn what_is_no_scene_is_refused() {
        assert!(cast_of(b"").is_err());
        assert!(cast_of(&[0; 0x100]).is_err());
    }
}

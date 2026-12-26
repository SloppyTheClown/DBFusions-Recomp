//! gives models of mods the textures they lack
//! put into Zakuro by fix_zakuro.py as a module of packages.rs
//!
//! A jMDL says how many textures it has, and the game reads that many, one behind the other from +4 on (0x50FE48, the loop at 0x510268). Some
//! models in circulation were saved with the first one only: DBS Ranger 17's and Ultra Ego Vegeta's say three. The game then takes whatever is
//! in memory behind the file for a texture. If that has no "jIMG" in it, 0x13A81C makes room for none of them and still writes a 1 at +0x110:
//! into something of the Character List, which crashed when it was closed (user 2026-12-24, found with a watchpoint).
//! What is missing is the same in every whole model: textures 1 and 2 are the light's two ramps (23 models of 7 mods compared).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use super::{CpkFile, FileData, Made, Package};

/// a model of the game with both ramps, they are its textures 1 and 2
pub(super) const WHOLE_MODEL: &str = "chara/body_01_a0_m_a_0/body_01_a0_m_a_0.jmdl";
const RAMPS: usize = 2;
/// jMDL: where the textures begin, and where the materials do; a halfword at their +2 says how many textures there are
const TEXTURES: usize = 0x04;
const MATERIALS: usize = 0x14;
const TEXTURE_COUNT: usize = 2;
/// jIMG: its size with this header
const TEXTURE_SIZE: usize = 0x04;
const TEXTURE_HEADER: usize = 0x80;
/// more than any model has, a count above it is not one
const MOST_TEXTURES: usize = 64;

fn word(content: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(content.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

/// the textures that are there, how many it says there are, and where they end
fn textures(model: &[u8]) -> Option<(Vec<&[u8]>, usize, usize)> {
    if !model.starts_with(b"jMDL") {
        return None;
    }
    let count_at = word(model, MATERIALS)?.checked_add(TEXTURE_COUNT)?;
    let count = u16::from_le_bytes(model.get(count_at..count_at.checked_add(2)?)?.try_into().ok()?) as usize;
    let mut at = word(model, TEXTURES)?;
    let mut found = Vec::new();
    while found.len() < count && model.get(at..).is_some_and(|rest| rest.starts_with(b"jIMG")) {
        let size = word(model, at + TEXTURE_SIZE)?;
        if size < TEXTURE_HEADER {
            return None;
        }
        found.push(model.get(at..at.checked_add(size)?)?);
        at += size;
    }
    Some((found, count, at))
}

/// those two of WHOLE_MODEL, to give to whole()
pub(super) fn ramps_of(model: &[u8]) -> Vec<Vec<u8>> {
    textures(model).map_or(Vec::new(), |(found, ..)| found.iter().skip(1).take(RAMPS).map(|ramp| ramp.to_vec()).collect())
}

/// the model with all its textures; None if it lacks none, or isn't one that can be helped
pub(super) fn whole(model: &[u8], ramps: &[Vec<u8>]) -> Option<Vec<u8>> {
    let (found, count, end) = textures(model)?;
    if found.is_empty() || found.len() >= count || count > MOST_TEXTURES || ramps.len() < RAMPS {
        return None;
    }
    let mut made = model[..end].to_vec();
    // one after the ramps belongs to a part that was taken off, Tora's scouter: any texture will do
    for index in found.len()..count {
        made.extend_from_slice(&ramps[index.saturating_sub(1).min(RAMPS - 1)]);
    }
    Some(made)
}

/// Something wrong with a model of a mod, for the mod loader's window. The game may crash with any of them
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// without a full stop
    pub text: String,
    /// repair() can't help it, nor the converter
    pub is_serious: bool,
}

pub(super) fn problem(name: &str, model: &[u8]) -> Option<Problem> {
    let serious = |text: String| Some(Problem { text, is_serious: true });
    match textures(model) {
        None => serious(format!("{name} is damaged or isn't a model of this game")),
        Some((found, count, _)) if found.is_empty() || count > MOST_TEXTURES => {
            serious(format!("{name} has none of the {count} textures it says it has"))
        }
        Some((found, count, _)) if found.len() < count => {
            let text = format!("{name} has only {} of the {count} textures it says it has", found.len());
            Some(Problem { text, is_serious: false })
        }
        Some(_) => None,
    }
}

/// what is wrong with the models of a mod; reading them all takes a moment, so it is remembered as long as the program runs
pub(super) fn problems(package: &Package) -> Vec<Problem> {
    static KNOWN: Mutex<Option<HashMap<(String, u32), Vec<Problem>>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_default();
    let found = known.entry((package.id.clone(), package.stamp)).or_insert_with(|| {
        let whole_files = package.files.iter().filter(|file| is_character_model(&file.path)).map(|file| (file.path.as_str(), &file.data));
        let parts = package.changes.parts.iter().flat_map(|part| {
            part.files.iter().filter(|(ending, _)| *ending == ".jmdl").map(|(_, data)| (part.name.as_deref().unwrap_or(&part.key), data))
        });
        let read = |data: &Arc<dyn FileData>| {
            let mut content = vec![0; data.size() as usize];
            data.read(0, &mut content);
            content
        };
        let short = |name: &str| name.rsplit('/').next().unwrap_or(name).to_owned();
        whole_files.chain(parts).filter_map(|(name, data)| problem(&short(name), &read(data))).collect()
    });
    found.clone()
}

fn is_character_model(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.starts_with("chara/") && path.ends_with(".jmdl")
}

/// read_game: a file of the game's CPKs before the mods
pub(super) fn repair(files: &mut [CpkFile], read_game: &dyn Fn(&str) -> Option<Vec<u8>>) {
    let mut ramps: Option<Vec<Vec<u8>>> = None;
    for file in files.iter_mut().filter(|file| is_character_model(&file.path)) {
        let mut content = vec![0; file.data.size() as usize];
        file.data.read(0, &mut content);
        if textures(&content).is_none_or(|(found, count, _)| found.len() >= count) {
            continue;
        }
        let ramps = ramps.get_or_insert_with(|| {
            ramps_of(&read_game(WHOLE_MODEL).unwrap_or_default())
        });
        match whole(&content, ramps) {
            Some(made) => {
                log::info!("mods: {} lacks textures it says it has, the game's own were put in", file.path);
                file.data = Arc::new(Made(made)) as Arc<dyn FileData>;
            }
            None => log::warn!("mods: {} lacks textures it says it has, the game may crash with it", file.path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(fill: u8) -> Vec<u8> {
        let mut texture = vec![fill; 0x100];
        texture[..4].copy_from_slice(b"jIMG");
        texture[4..8].copy_from_slice(&0x100u32.to_le_bytes());
        texture
    }

    fn model(count: u16, textures: &[Vec<u8>]) -> Vec<u8> {
        let mut model = vec![0; 0x80];
        model[..4].copy_from_slice(b"jMDL");
        model[TEXTURES..TEXTURES + 4].copy_from_slice(&0x80u32.to_le_bytes());
        model[MATERIALS..MATERIALS + 4].copy_from_slice(&0x40u32.to_le_bytes());
        model[0x42..0x44].copy_from_slice(&count.to_le_bytes());
        model.extend(textures.concat());
        model
    }

    #[test]
    fn a_model_gets_the_textures_it_lacks() {
        let (own, first, second) = (texture(9), texture(1), texture(2));
        let ramps = [first.clone(), second.clone()];
        let all = model(3, &[own.clone(), first.clone(), second.clone()]);
        assert_eq!(whole(&model(3, &[own.clone()]), &ramps), Some(all.clone()));
        assert_eq!(whole(&model(3, &[own.clone(), first.clone()]), &ramps), Some(all.clone()));
        let scouter = model(4, &[own.clone(), first.clone(), second.clone()]);
        assert_eq!(whole(&scouter, &ramps), Some(model(4, &[own.clone(), first, second.clone(), second])));
        assert_eq!(whole(&all, &ramps), None, "a whole one stays");
        // what the mod loader says about them
        let serious = |model: &[u8]| problem("Tora", model).map(|found| found.is_serious);
        assert_eq!([serious(&all), serious(&scouter), serious(&model(3, &[])), serious(b"text")], [None, Some(false), Some(true), Some(true)]);
        assert_eq!(whole(&model(3, &[own]), &[]), None);
        assert_eq!(whole(&model(3, &[]), &ramps), None);
        for end in 0..all.len() {
            let _ = whole(&all[..end], &ramps); // cut short: no panic
        }
    }
}

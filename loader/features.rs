//! the port's own additions the player can switch off in the mod loader, kept in <data>/features.json
//! the game's code (mods/features/features.c) reads them from the environment as FUSIONS_OFF
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::parts::write_json;

/// the name in features.json, mod packages and the C mods; what the player reads
pub const FEATURES: [(&str, &str); 8] = [
    ("skip_cutscenes", "Skip cutscenes"),
    ("skip_notifications", "Skip notifications"),
    ("character_search", "Search box in the character lists"),
    ("added_characters", "Show characters from mods in the Character List before you own them"),
    ("custom_colours", "Colour wheel and custom colour slots on the game's colour screens"),
    ("body_types", "Every body on Character Creation's Body Type (Height) page"),
    ("pose_options", "Standing, second and victory pose choices in the Changing Room and Character Creation, hair in the Changing Room"),
    ("battle_speed", "Hold Start in a battle: everything runs faster"),
];
const FILE: &str = "features.json";
const FORMAT: u32 = 1;
const VARIABLE: &str = "FUSIONS_OFF";

#[derive(Serialize, Deserialize)]
struct Chosen {
    format: u32,
    off: BTreeSet<String>,
}

/// what the player reads for a feature, None when this build doesn't have it
pub fn title(name: &str) -> Option<&'static str> {
    FEATURES.iter().find(|(feature, _)| *feature == name).map(|(_, title)| *title)
}

/// what the player switched off
pub fn off(data_dir: &Path) -> Result<BTreeSet<String>, String> {
    let path = data_dir.join(FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let chosen: Chosen = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| format!("{}: {error}", path.display()))?;
    if chosen.format != FORMAT {
        return Err(format!("{} has format {}, this program reads {FORMAT}", path.display(), chosen.format));
    }
    Ok(chosen.off)
}

pub fn switch(data_dir: &Path, name: &str, on: bool) -> Result<(), String> {
    let mut off = off(data_dir)?;
    if on {
        off.remove(name);
    } else {
        off.insert(name.to_string());
    }
    write_json(&Chosen { format: FORMAT, off }, &data_dir.join(FILE))
}

/// what is off in the game, name;name: the player's choice w/o what a mod needs
pub(super) fn off_in_game<'a>(data_dir: &Path, needed: impl Iterator<Item = &'a String>) -> String {
    let mut off = off(data_dir).unwrap_or_else(|error| {
        log::warn!("mods: {error}, all features are on");
        BTreeSet::new()
    });
    for name in needed {
        off.remove(name);
    }
    off.into_iter().filter(|name| title(name).is_some()).collect::<Vec<_>>().join(";")
}

/// how Library::state and mods_in_use.json have it
pub(super) fn state(off: &str) -> String {
    format!("features off: {off}")
}

/// tells the game's code; a variable set by hand stays as long as nothing was ever switched off here
pub(super) fn apply(data_dir: &Path, off: &str) {
    if data_dir.join(FILE).is_file() {
        set_variable(VARIABLE, off);
    }
}

/// the game's code (mods/features/features.c) reads the characters that join at the start from this
const JOIN_VARIABLE: &str = "FUSIONS_JOIN";

/// the ids of the characters that join the party at the start, as the game's code reads them: hex w/o a prefix, separated by commas
pub fn join_variable(ids: &[u32]) -> String {
    ids.iter().map(|id| format!("{id:X}")).collect::<Vec<_>>().join(",")
}

/// tells the game's code which characters join at the start (an empty list: none)
pub fn set_join(ids: &[u32]) {
    set_variable(JOIN_VARIABLE, &join_variable(ids));
}

/// "4580:MB944DD53,C18-100;4581:..." for joins.step of the cheat library (runtime/scripts.rs)
pub const JOIN_NEEDS_VARIABLE: &str = "FUSIONS_JOIN_NEEDS";

pub(super) fn set_join_needs(needs: &[(u32, String)]) {
    set_variable(JOIN_NEEDS_VARIABLE, &needs.iter().map(|(id, text)| format!("{id:X}:{text}")).collect::<Vec<_>>().join(";"));
}

/// the game's code (mods/unlock_needs/unlock_needs.c) reads what has to be done before somebody has a form or move from this (unlocks.rs)
const NEEDS_VARIABLE: &str = "FUSIONS_NEEDS";

pub(super) fn set_needs(needs: &[String]) {
    set_variable(NEEDS_VARIABLE, &needs.join(";"));
}

/// the game's code (mods/battle_forms/battle_forms.c) reads the transformations of mods from this
const FORMS_VARIABLE: &str = "FUSIONS_FORMS";

/// tells the game's code which transformations there are, each as battle.rs writes it (an empty list: none)
pub(super) fn set_forms(forms: &[String]) {
    set_variable(FORMS_VARIABLE, &forms.join(";"));
}

/// and the moves that characters have in battles (moves.rs)
const MOVES_VARIABLE: &str = "FUSIONS_MOVES";

pub(super) fn set_moves(moves: &[String]) {
    set_variable(MOVES_VARIABLE, &moves.join(";"));
}

/// and those they can be taught, mods/learned_moves/learned_moves.c and mods/move_learners read them
const LEARNED_VARIABLE: &str = "FUSIONS_LEARNED";

pub(super) fn set_learned(moves: &[String]) {
    set_variable(LEARNED_VARIABLE, &moves.join(";"));
}

/// what the game makes of the pairs of moves that mods changed, mods/move_fusions reads it (move_fusions.rs)
const MIXED_VARIABLE: &str = "FUSIONS_MIXED";

pub(super) fn set_mixed(pairs: &[String]) {
    set_variable(MIXED_VARIABLE, &pairs.join(";"));
}

/// for the game's code
/// Windows' C runtime ends the whole program when a variable gets 32767 characters or more
pub(crate) const LONGEST_VALUE: usize = 32766;

/// a value that is too long leaves the variable empty; whoever can have such a one checks it first
#[cfg(windows)]
pub(crate) fn set_variable(name: &str, value: &str) {
    unsafe extern "C" {
        // the C runtime keeps its own copy of the environment, which std::env::set_var doesn't reach
        fn _putenv_s(name: *const std::ffi::c_char, value: *const std::ffi::c_char) -> i32;
    }
    let (Ok(name), Ok(value)) = (std::ffi::CString::new(name), std::ffi::CString::new(value)) else { return };
    let value = if value.as_bytes().len() <= LONGEST_VALUE { value } else {
        log::error!("{} is too long for the game's code, it's left out", name.to_string_lossy());
        std::ffi::CString::default()
    };
    // SAFETY: both are C strings that live during the call; the game, which reads the variable, isn't running now
    unsafe { _putenv_s(name.as_ptr(), value.as_ptr()) };
}

#[cfg(not(windows))]
pub(crate) fn set_variable(name: &str, value: &str) {
    // SAFETY: the game, which reads the variable, isn't running now
    unsafe { std::env::set_var(name, value) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// this ended the program once
    #[test]
    fn a_value_that_is_too_long_ends_nothing() {
        for (length, kept) in [(10, 10), (LONGEST_VALUE, LONGEST_VALUE), (LONGEST_VALUE + 1, 0), (100_000, 0)] {
            set_variable("FUSIONS_TEST_LONG", &"7".repeat(length));
            #[cfg(windows)]
            assert_eq!(std::env::var("FUSIONS_TEST_LONG").map_or(0, |value| value.len()), kept);
            let _ = kept;
        }
    }

    #[test]
    fn the_characters_that_join_are_listed_in_hex() {
        assert_eq!(join_variable(&[]), "");
        assert_eq!(join_variable(&[0x4580]), "4580");
        assert_eq!(join_variable(&[0x4580, 0x4581, 0x8FFF]), "4580,4581,8FFF");
    }

    #[test]
    fn a_mod_can_need_what_is_off() {
        let data = std::env::temp_dir().join(format!("zakuro-features-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let none: [String; 0] = [];
        assert_eq!(off_in_game(&data, none.iter()), "");
        switch(&data, "skip_cutscenes", false).unwrap();
        switch(&data, "character_search", false).unwrap();
        // from a newer version, kept in the file
        switch(&data, "flying", false).unwrap();
        assert_eq!(off_in_game(&data, none.iter()), "character_search;skip_cutscenes");
        assert_eq!(off_in_game(&data, ["character_search".to_string()].iter()), "skip_cutscenes");
        switch(&data, "skip_cutscenes", true).unwrap();
        assert!(off(&data).unwrap().contains("flying"));
        assert_eq!(off_in_game(&data, none.iter()), "character_search");
        std::fs::remove_dir_all(&data).unwrap();
    }
}

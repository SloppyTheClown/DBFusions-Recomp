//! Save slots, for testing: several saves of one data folder, the one to play is chosen in the settings. Only in our own builds
//! (DEVELOPER), a release players get doesn't have it.
//! The save being played stays where everything looks for it, user/savedata/<id>; the others wait in
//! save_slots/<id>/<name>, each with the slots.json (which mod character has which number) that fits it. A choice is only
//! written down, the folders change places when a game starts, when nothing has the save open.

use std::io::{Error, Result};
use std::path::{Path, PathBuf};

use crate::mods::packages::game;

/// is this our own build? scripts/update_release.sh sets the variable, its --public doesn't
pub const DEVELOPER: bool = option_env!("FUSIONS_DEVELOPER").is_some();
/// shown in the settings of our own build only: make_public_zip.py stops when the program has this text
pub const MARK: &str = "Fusions developer build";
/// what the save is called that was there first
pub const FIRST: &str = "Main";

const FOLDER: &str = "save_slots";
/// the name of the save in user/savedata
const CURRENT: &str = "current.txt";
/// the one to play from the next start on
const WANTED: &str = "wanted.txt";
const SAVE: &str = "save";
/// how the console had formatted the save, beside its folder in user/savedata too
const FORMAT: &str = "save.format";
const NUMBERS: &str = "slots.json";
const LONGEST_NAME: usize = 40;

pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join(FOLDER).join(format!("{:016X}", game()))
}

fn played(data_dir: &Path) -> PathBuf {
    data_dir.join(format!("user/savedata/{:016X}", game()))
}

fn note(data_dir: &Path, file: &str) -> Option<String> {
    let text = std::fs::read_to_string(folder(data_dir).join(file)).ok()?;
    Some(text.trim().to_owned()).filter(|name| is_name(name))
}

/// written beside and renamed, so it's never half there
fn write_note(data_dir: &Path, file: &str, name: &str) -> Result<()> {
    let folder = folder(data_dir);
    std::fs::create_dir_all(&folder)?;
    let unfinished = folder.join(format!("{file}.tmp"));
    std::fs::write(&unfinished, name)?;
    std::fs::rename(unfinished, folder.join(file))
}

/// the slot whose save is in user/savedata
pub fn current(data_dir: &Path) -> String {
    note(data_dir, CURRENT).unwrap_or_else(|| FIRST.to_owned())
}

/// the slot the next start plays
pub fn wanted(data_dir: &Path) -> String {
    note(data_dir, WANTED).unwrap_or_else(|| current(data_dir))
}

/// every slot, by name
pub fn names(data_dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder(data_dir)).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.path().is_dir());
    let mut names: Vec<String> = folders.filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| is_name(name)).collect();
    for name in [current(data_dir), wanted(data_dir)] {
        if !names.iter().any(|other| same(other, &name)) {
            names.push(name);
        }
    }
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// Windows doesn't tell folders apart by their case
fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// can it be a slot's name? It becomes a folder
pub fn is_name(name: &str) -> bool {
    let letters = name.chars().all(|char| char.is_alphanumeric() || " -_".contains(char));
    let device = name.to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|kind| device.strip_prefix(kind).is_some_and(|rest| rest.chars().count() == 1));
    let is_device = numbered || ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str());
    letters && !is_device && name.trim() == name && (1..=LONGEST_NAME).contains(&name.chars().count())
}

/// plays this slot from the next start on; one that isn't there yet starts without a save
pub fn want(data_dir: &Path, name: &str) -> std::result::Result<(), String> {
    if !is_name(name) {
        return Err(format!("A save's name has up to {LONGEST_NAME} letters, digits, spaces, - and _."));
    }
    let name = names(data_dir).into_iter().find(|other| same(other, name)).unwrap_or_else(|| name.to_owned());
    write_note(data_dir, WANTED, &name).map_err(|error| format!("The save can't be chosen: {error}"))
}

/// gives a slot another name, at any time: the save being played stays where it is
pub fn rename(data_dir: &Path, from: &str, to: &str) -> std::result::Result<(), String> {
    if !is_name(to) {
        return Err(format!("A save's name has up to {LONGEST_NAME} letters, digits, spaces, - and _."));
    }
    if !same(from, to) && names(data_dir).iter().any(|other| same(other, to)) {
        return Err(format!("There is a save called {to} already."));
    }
    let (is_played, is_wanted) = (same(&current(data_dir), from), same(&wanted(data_dir), from));
    let slot = folder(data_dir).join(from);
    let renamed = || -> Result<()> {
        if slot.is_dir() {
            std::fs::rename(&slot, folder(data_dir).join(to))?;
        }
        if is_played {
            write_note(data_dir, CURRENT, to)?;
        }
        if is_wanted {
            write_note(data_dir, WANTED, to)?;
        }
        Ok(())
    };
    renamed().map_err(|error| format!("The save can't be renamed: {error}"))
}

/// before a game starts, with nothing using the save: puts the wanted slot in place. Gives its name when it's another one
pub fn change(data_dir: &Path) -> Result<Option<String>> {
    if !folder(data_dir).is_dir() {
        return Ok(None);
    }
    let (from, to) = (current(data_dir), wanted(data_dir));
    // a change that was cut short: the save of the slot named as the current one hadn't come (back) yet
    bring(data_dir, &from)?;
    if same(&from, &to) {
        return Ok(None);
    }
    put_away(data_dir, &from)?;
    write_note(data_dir, CURRENT, &to)?;
    bring(data_dir, &to)?;
    Ok(Some(to))
}

/// the save in user/savedata goes to its slot
fn put_away(data_dir: &Path, name: &str) -> Result<()> {
    let (save, slot) = (played(data_dir), folder(data_dir).join(name));
    std::fs::create_dir_all(&slot)?;
    if slot.join(SAVE).exists() {
        return Err(Error::other(format!("{} has a save already, move one of the two away", slot.display())));
    }
    let numbers = data_dir.join(NUMBERS);
    if numbers.is_file() {
        std::fs::copy(numbers, slot.join(NUMBERS))?;
    }
    if save.is_dir() {
        let format = save.with_extension("format");
        if format.is_file() {
            std::fs::copy(&format, slot.join(FORMAT))?;
        }
        std::fs::rename(&save, slot.join(SAVE))?;
        // the game asks for this again when there is no save
        let _ = std::fs::remove_file(format);
    }
    Ok(())
}

/// a slot's save goes to user/savedata, when it has one and there is none
fn bring(data_dir: &Path, name: &str) -> Result<()> {
    let (save, slot) = (played(data_dir), folder(data_dir).join(name));
    if save.exists() || !slot.join(SAVE).is_dir() {
        return Ok(());
    }
    if slot.join(NUMBERS).is_file() {
        std::fs::copy(slot.join(NUMBERS), data_dir.join(NUMBERS))?;
    }
    if let Some(parent) = save.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if slot.join(FORMAT).is_file() {
        std::fs::copy(slot.join(FORMAT), save.with_extension("format"))?;
    }
    // last, it says that the change is complete
    std::fs::rename(slot.join(SAVE), &save)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Data(PathBuf);

    impl Data {
        fn new(name: &str) -> Data {
            let dir = std::env::temp_dir().join(format!("dbf_save_slots_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Data(dir)
        }

        /// the save, its format and the mods' numbers
        fn files(&self) -> [PathBuf; 3] {
            [played(&self.0).join("system.dat"), played(&self.0).with_extension("format"), self.0.join(NUMBERS)]
        }

        fn save(&self, text: &str) {
            std::fs::create_dir_all(played(&self.0)).unwrap();
            for file in self.files() {
                std::fs::write(file, text).unwrap();
            }
        }

        fn is(&self) -> [Option<String>; 3] {
            self.files().map(|file| std::fs::read_to_string(file).ok())
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn all(text: &str) -> [Option<String>; 3] {
        [0; 3].map(|_| Some(text.to_owned()))
    }

    #[test]
    fn a_new_slot_starts_without_a_save_and_the_old_one_comes_back() {
        let data = Data::new("back");
        data.save("first");
        assert_eq!(change(&data.0).unwrap(), None);
        assert!(!data.0.join(FOLDER).exists(), "nothing is made before a slot is chosen");
        want(&data.0, "Tutorial").unwrap();
        assert_eq!(data.is(), all("first"), "nothing moves while the game may run");
        assert_eq!(change(&data.0).unwrap().as_deref(), Some("Tutorial"));
        // the numbers stay, a new save can have any
        assert_eq!(data.is(), [None, None, Some("first".to_owned())]);
        data.save("second");
        want(&data.0, "main").unwrap();
        assert_eq!(change(&data.0).unwrap().as_deref(), Some(FIRST));
        assert_eq!(data.is(), all("first"));
        assert_eq!(names(&data.0), [FIRST, "Tutorial"]);
        want(&data.0, "tutorial").unwrap();
        change(&data.0).unwrap();
        assert_eq!(data.is(), all("second"));
        assert_eq!(change(&data.0).unwrap(), None);
    }

    #[test]
    fn a_change_that_was_cut_short_goes_on() {
        for named in [false, true] {
            let data = Data::new(if named { "named" } else { "unnamed" });
            data.save("first");
            want(&data.0, "Other").unwrap();
            change(&data.0).unwrap();
            data.save("second");
            want(&data.0, FIRST).unwrap();
            put_away(&data.0, "Other").unwrap();
            if named {
                write_note(&data.0, CURRENT, FIRST).unwrap();
            }
            change(&data.0).unwrap();
            assert_eq!((data.is(), current(&data.0)), (all("first"), FIRST.to_owned()));
        }
    }

    #[test]
    fn a_save_never_takes_the_place_of_another() {
        let data = Data::new("place");
        data.save("first");
        want(&data.0, "Other").unwrap();
        std::fs::create_dir_all(folder(&data.0).join(FIRST).join(SAVE)).unwrap();
        assert!(change(&data.0).is_err());
        assert_eq!((data.is(), current(&data.0)), (all("first"), FIRST.to_owned()));
    }

    #[test]
    fn a_renamed_slot_keeps_its_save() {
        let data = Data::new("rename");
        data.save("first");
        rename(&data.0, FIRST, "Story").unwrap();
        assert_eq!((data.is(), current(&data.0), wanted(&data.0)), (all("first"), "Story".to_owned(), "Story".to_owned()));
        want(&data.0, "Other").unwrap();
        change(&data.0).unwrap();
        data.save("second");
        // the one that waits, only its case too, and the one that is played while another is wanted
        rename(&data.0, "Story", "Before Bulma").unwrap();
        rename(&data.0, "Before Bulma", "before Bulma").unwrap();
        want(&data.0, "before Bulma").unwrap();
        rename(&data.0, "Other", "Second").unwrap();
        assert_eq!(names(&data.0), ["before Bulma", "Second"]);
        assert!(rename(&data.0, "Second", "Before bulma").is_err());
        assert!(rename(&data.0, "Second", "a/b").is_err());
        assert_eq!(change(&data.0).unwrap().as_deref(), Some("before Bulma"));
        assert_eq!(data.is(), all("first"));
        want(&data.0, "Second").unwrap();
        change(&data.0).unwrap();
        assert_eq!(data.is(), all("second"));
    }

    #[test]
    fn names_are_folder_names() {
        assert!(["Main", "Test 2", "a-b_c"].iter().all(|name| is_name(name)));
        assert!(["", " a", "..", "a/b", "a\\b", "C:", "nul", "com1"].iter().all(|name| !is_name(name)));
    }
}

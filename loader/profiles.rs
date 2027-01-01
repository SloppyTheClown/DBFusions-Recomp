//! profiles: data folders of their own in <data>/profiles/<name>, each w/ its save, mods and their numbers
//! one can be put into a single zip w/ a profile.json and brought to another computer
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{is_zip, session, game};

const FOLDER: &str = "profiles";
const ABOUT: &str = "profile.json";
const FORMAT: u32 = 1;
/// files of a data folder that belong to a profile, beside the mods and the save
const FILES: [&str; 3] = ["mods/mods.json", "slots.json", "features.json"];
const LONGEST_NAME: usize = 60;

#[derive(Serialize, Deserialize)]
struct About {
    format: u32,
    name: String,
}

/// the folder w/ the profiles and the name of the one this is; the main one has no name
pub fn of(data_dir: &Path) -> (PathBuf, Option<String>) {
    let is_profile = data_dir.parent().and_then(Path::file_name).is_some_and(|name| name == FOLDER);
    match (is_profile, data_dir.ancestors().nth(2), data_dir.file_name()) {
        (true, Some(main), Some(name)) => (main.to_owned(), Some(name.to_string_lossy().into_owned())),
        _ => (data_dir.to_owned(), None),
    }
}

pub fn folder(main: &Path, name: Option<&str>) -> PathBuf {
    match name {
        Some(name) => main.join(FOLDER).join(name),
        None => main.to_owned(),
    }
}

pub fn list(main: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(main.join(FOLDER)).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    let mut names: Vec<String> = folders.filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| is_name(name)).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// can it be a folder's name on Windows?
fn is_name(name: &str) -> bool {
    let device = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let is_numbered = |kind: &str| device.strip_prefix(kind).is_some_and(|number| number.chars().count() == 1);
    !name.is_empty()
        && name.chars().count() <= LONGEST_NAME
        && !name.chars().any(|char| char.is_control() || "\\/:*?\"<>|".contains(char))
        && !name.starts_with(['.', ' '])
        && !name.ends_with(['.', ' '])
        && !matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !is_numbered("COM")
        && !is_numbered("LPT")
}

fn new_folder(main: &Path, name: &str) -> Result<PathBuf, String> {
    if !is_name(name) {
        return Err(format!("{name:?} can't be the name of a profile"));
    }
    let folder = folder(main, Some(name));
    if folder.exists() || name.eq_ignore_ascii_case(MAIN) {
        return Err(format!("there is already a profile {name}"));
    }
    Ok(folder)
}

/// an empty one: no save, no mods
pub fn create(main: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    let folder = new_folder(main, name)?;
    std::fs::create_dir_all(folder.join("mods")).map_err(|error| format!("{}: {error}", folder.display()))?;
    Ok(folder)
}

fn save_folder() -> String {
    format!("user/savedata/{:016X}", game())
}

/// mods, their order and numbers, features and the save of a data folder into one zip
pub fn export(data_dir: &Path, name: &str, zip: &Path) -> Result<String, String> {
    if session::in_use(data_dir).is_some() {
        return Err("close the game first, its save is only complete then".into());
    }
    let mut names: Vec<String> = FILES.iter().map(|file| file.to_string()).filter(|file| data_dir.join(file).is_file()).collect();
    for (folder, wanted) in [("mods".to_string(), is_zip as fn(&Path) -> bool), (save_folder(), Path::is_file)] {
        let entries = std::fs::read_dir(data_dir.join(&folder)).into_iter().flatten().flatten();
        let mut files: Vec<String> = entries.filter(|entry| wanted(&entry.path())).filter_map(|entry| entry.file_name().into_string().ok()).collect();
        files.sort();
        names.extend(files.into_iter().map(|file| format!("{folder}/{file}")));
    }
    let unfinished = zip.with_extension("zip.tmp");
    let write = || -> Result<(), Box<dyn std::error::Error>> {
        let mut out = zip::ZipWriter::new(File::create(&unfinished)?);
        // the mods are packed already
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
        out.start_file(ABOUT, stored)?;
        out.write_all(serde_json::to_string_pretty(&About { format: FORMAT, name: name.to_string() })?.as_bytes())?;
        for name in &names {
            out.start_file(name.as_str(), stored)?;
            std::io::copy(&mut File::open(data_dir.join(name))?, &mut out)?;
        }
        out.finish()?.sync_all()?;
        std::fs::rename(&unfinished, zip)?;
        Ok(())
    };
    write().map_err(|error| {
        let _ = std::fs::remove_file(&unfinished);
        format!("{}: {error}", zip.display())
    })?;
    let mods = names.iter().filter(|name| name.starts_with("mods/") && !name.ends_with(".json")).count();
    let has_save = names.iter().any(|name| name.starts_with("user/"));
    Ok(format!("{name} is saved, {mods} mods and {}.", if has_save { "the save" } else { "no save" }))
}

/// may a profile's zip have this? nothing else is unpacked
fn belongs(name: &str) -> bool {
    let is_plain = |file: &str| is_name(file);
    FILES.contains(&name)
        || name.strip_prefix("mods/").is_some_and(|file| is_plain(file) && file.to_ascii_lowercase().ends_with(".zip"))
        || name.strip_prefix(&format!("{}/", save_folder())).is_some_and(|file| is_plain(file) && file.ends_with(".jprm"))
}

/// the player's first profile, which has no folder in FOLDER; no other one may look the same in the list
pub const MAIN: &str = "Main";

/// a zip of export as a new profile, gives its name
pub fn import(main: &Path, zip: &Path) -> Result<String, String> {
    let text = |error: &dyn std::fmt::Display| format!("{}: {error}", zip.display());
    let file = File::open(zip).map_err(|e| text(&e))?;
    // the mods in it are stored as they are, so it is as large as its zip; a broken or hostile one can't fill the disk
    let most = super::converter::most_unpacked(file.metadata().map_err(|e| text(&e))?.len());
    let mut zip = super::open_zip(file).map_err(|e| text(&e))?;
    let mut json = String::new();
    let about = zip.by_name(ABOUT).map_err(|_| "it has no profile.json, so it isn't a profile".to_string())?;
    about.take(1 << 16).read_to_string(&mut json).map_err(|e| text(&e))?;
    let about: About = serde_json::from_str(&json).map_err(|e| format!("{ABOUT}: {e}"))?;
    if about.format != FORMAT {
        return Err(format!("{ABOUT}'s format is not {FORMAT}, it needs another version of this program"));
    }
    if !is_name(&about.name) {
        return Err(format!("{:?} can't be the name of a profile", about.name));
    }
    // a second one w/ the same name gets a number, what is there stays
    let mut names = (1u32..).map(|number| if number == 1 { about.name.clone() } else { format!("{} {number}", about.name) });
    let name = names.find(|name| !name.eq_ignore_ascii_case(MAIN) && !folder(main, Some(name)).exists()).unwrap();
    let target = new_folder(main, &name)?;

    let unfinished = main.join(FOLDER).join(".unfinished");
    if unfinished.exists() {
        std::fs::remove_dir_all(&unfinished).map_err(|e| text(&e))?;
    }
    let mut unpack = || -> Result<(), String> {
        std::fs::create_dir_all(unfinished.join("mods")).map_err(|e| text(&e))?;
        let (mut left, mut seen) = (most, HashSet::new());
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index).map_err(|e| text(&e))?;
            let name = entry.name().map_err(|e| text(&e))?.to_string();
            if name == ABOUT {
                continue;
            }
            if !belongs(&name) || !seen.insert(name.to_lowercase()) {
                return Err(format!("{name:?} doesn't belong in a profile"));
            }
            let path = unfinished.join(&name);
            std::fs::create_dir_all(path.parent().unwrap_or(&unfinished)).map_err(|e| text(&e))?;
            let mut file = File::create(&path).map_err(|e| text(&e))?;
            let copied = std::io::copy(&mut (&mut entry).take(left.saturating_add(1)), &mut file).map_err(|e| text(&e))?;
            left = left.checked_sub(copied).ok_or("it is too large")?;
        }
        std::fs::rename(&unfinished, &target).map_err(|e| text(&e))
    };
    let unpacked = unpack();
    if unpacked.is_err() {
        let _ = std::fs::remove_dir_all(&unfinished);
    }
    unpacked.map(|()| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_goes_to_another_computer() {
        let data = std::env::temp_dir().join(format!("zakuro-profiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let (here, there) = (data.join("here"), data.join("there"));
        let save = format!("{}/game.jprm", save_folder());
        for (name, content) in [("mods/A-1.0.0.zip", "a mod"), ("mods/mods.json", "{}"), ("slots.json", "numbers"), (&save, "save"), ("mods/note.txt", "x")] {
            let path = here.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let zip = data.join("mine.zip");
        assert_eq!(export(&here, "Mine", &zip).unwrap(), "Mine is saved, 1 mods and the save.");
        assert_eq!(import(&there, &zip).unwrap(), "Mine");
        assert_eq!(import(&there, &zip).unwrap(), "Mine 2");
        assert_eq!(list(&there), ["Mine", "Mine 2"]);
        let copy = folder(&there, Some("Mine"));
        assert_eq!(std::fs::read_to_string(copy.join(&save)).unwrap(), "save");
        assert_eq!(std::fs::read_to_string(copy.join("mods/A-1.0.0.zip")).unwrap(), "a mod");
        assert!(!copy.join("mods/note.txt").exists());
        assert_eq!(of(&copy), (there.clone(), Some("Mine".to_string())));
        assert_eq!(of(&there), (there.clone(), None));
        assert!(create(&there, "mine").is_err() || !cfg!(windows));
        create(&there, "Empty").unwrap();
        assert!(create(&there, "main").is_err());
        export(&here, MAIN, &zip).unwrap();
        assert_eq!(import(&there, &zip).unwrap(), "Main 2");
        for bad in ["", "..", "a/b", "nul", "COM1", "a.", "a:b"] {
            assert!(create(&there, bad).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn only_a_profiles_files_are_unpacked() {
        for good in ["mods/a b.zip", "slots.json", "user/savedata/00040000001AA900/ex.jprm"] {
            assert!(belongs(good), "{good}");
        }
        for bad in ["../x.zip", "mods/../../x.zip", "mods/a/b.zip", "mods\\x.zip", "C:/x.zip", "game.exe", "mods/x.exe", "user/savedata/00040000001AA900/../x.jprm"] {
            assert!(!belongs(bad), "{bad}");
        }
    }
}

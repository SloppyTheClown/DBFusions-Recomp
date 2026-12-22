//! Automatic copies of the player's save, in save_backups\automatic\<date and time>: one each time the save changes, one
//! when the game starts with a save none of them has, one before the Save Editor changes something. The newest ones are
//! kept, as many as the settings say. The copies mods make (save_backups\<date>, see packages.rs) are other ones.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::mods::packages::{BACKUPS, game};

/// how many are kept unless the settings say otherwise
pub const DEFAULT_KEPT: u32 = 10;
/// the most the settings offer
pub const MOST_KEPT: u32 = 100;
/// the folder in save_backups, only what is in it is ever deleted
const FOLDER: &str = "automatic";
/// at the end of the name of a copy made for the Save Editor
const BEFORE_EDITOR: &str = "_before_save_editor";
/// a copy that isn't complete yet
const UNFINISHED: &str = ".unfinished";
/// which characters mods had in which slot, a save with characters of mods only fits with it
const SLOTS: &str = "slots.json";
/// how long the time in a copy's name is, 2026-12-21_18-05-09
const DATE_LENGTH: usize = 19;

/// the game writes its files one after another, what comes this soon after a copy still belongs to the same save
const SAME_SAVE: Duration = Duration::from_secs(5);

/// the copy made when the game last saved, and when
static LAST_SAVED: Mutex<Option<(PathBuf, Instant)>> = Mutex::new(None);
static KEPT: AtomicU32 = AtomicU32::new(DEFAULT_KEPT);

/// how many copies are kept from now on, 0 makes none and leaves those there are
pub fn keep(count: u32) {
    KEPT.store(count.min(MOST_KEPT), Ordering::Relaxed);
}

/// where the copies are
pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join(BACKUPS).join(FOLDER)
}

/// before the game opens the save: copies it when the newest copy is of another one
pub fn before_game(user_dir: &Path) {
    back_up(user_dir, "", None);
}

/// after the game wrote one of the save's files: a copy of it, one for all the files of a save
pub fn game_saved(user_dir: &Path) {
    let mut last = LAST_SAVED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let here = |copy: &Path| copy.is_dir() && user_dir.parent().is_some_and(|data_dir| copy.starts_with(data_dir));
    let same_save = last.take().filter(|(copy, made)| made.elapsed() < SAME_SAVE && here(copy));
    *last = match back_up(user_dir, "", same_save.as_ref().map(|(copy, _)| copy.as_path())) {
        Some(new) => Some((new, Instant::now())),
        None => same_save,
    };
}

/// before the Save Editor changes the running game, the copy says so in its name
pub fn before_editor(user_dir: &Path) {
    back_up(user_dir, BEFORE_EDITOR, None);
}

fn back_up(user_dir: &Path, note: &str, part_of_save: Option<&Path>) -> Option<PathBuf> {
    let kept = KEPT.load(Ordering::Relaxed) as usize;
    let Some(data_dir) = user_dir.parent().filter(|_| kept > 0) else { return None };
    match copy(data_dir, note, kept, part_of_save) {
        Ok(new) => new.inspect(|folder| log::info!("save: copied to {}", folder.display())),
        Err(error) => {
            log::error!("save: no copy could be made in {}: {error}", folder(data_dir).display());
            None
        }
    }
}

/// None when there is no save or the newest copy is the same. The new copy takes the place of `part_of_save`
fn copy(data_dir: &Path, note: &str, kept: usize, part_of_save: Option<&Path>) -> std::io::Result<Option<PathBuf>> {
    let files = save_files(data_dir)?;
    if files.is_empty() {
        return Ok(None);
    }
    let folder = folder(data_dir);
    let mut copies = copies(&folder)?;
    if let Some(newest) = copies.last() {
        let noted = note.is_empty() || newest.to_string_lossy().ends_with(note);
        if noted && read_folder(newest)? == files {
            return Ok(None);
        }
    }
    // the names sort by time, a second copy in the same second gets the next number between the time and the note
    let date = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let same_second = copies.iter().map(|copy| order(copy)).filter(|(time, _)| *time == date).map(|(_, number)| number).max();
    let name = same_second.map_or(date.clone(), |number| format!("{date}_{}", number + 1));
    let new = folder.join(format!("{name}{note}"));
    let unfinished = folder.join(format!("{name}{UNFINISHED}"));
    std::fs::create_dir_all(&unfinished)?;
    for (name, data) in &files {
        std::fs::write(unfinished.join(name), data)?;
    }
    std::fs::rename(&unfinished, &new)?;
    // the new one is there, so these can go
    if let Some(part) = part_of_save {
        std::fs::remove_dir_all(part)?;
        copies.retain(|copy| copy != part);
    }
    for old in copies.iter().take((copies.len() + 1).saturating_sub(kept)) {
        std::fs::remove_dir_all(old)?;
    }
    Ok(Some(new))
}

/// the save's files and slots.json, by name
fn save_files(data_dir: &Path) -> std::io::Result<Vec<(String, Vec<u8>)>> {
    let save = data_dir.join(format!("user/savedata/{:016X}", game()));
    if !save.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = read_folder(&save)?;
    let slots = data_dir.join(SLOTS);
    if !files.is_empty() && slots.is_file() {
        files.push((SLOTS.to_owned(), std::fs::read(slots)?));
        files.sort();
    }
    Ok(files)
}

fn read_folder(folder: &Path) -> std::io::Result<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            files.push((entry.file_name().to_string_lossy().into_owned(), std::fs::read(entry.path())?));
        }
    }
    files.sort();
    Ok(files)
}

/// the complete copies, the oldest first. Folders with names this doesn't give (a copy the player renamed to keep it)
/// aren't counted or deleted
fn copies(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut copies = Vec::new();
    if !folder.is_dir() {
        return Ok(copies);
    }
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && is_ours(&entry.file_name().to_string_lossy()) {
            copies.push(entry.path());
        }
    }
    copies.sort_by_key(|copy| order(copy));
    Ok(copies)
}

/// the first number of the save's files, 10004 in what v2.2.0 writes in all regions and 10003 or less in what the game
/// without its update does (measured, Notes/systems/save-layout.md)
const VERSION_AT: usize = 0x24;
const FIRST_UPDATED_VERSION: u32 = 10004;

/// was the player's save made with the game's update? The game without the update refuses it
pub fn is_from_update(data_dir: &Path) -> bool {
    let file = data_dir.join(format!("user/savedata/{:016X}/character.jprm", game()));
    let version = std::fs::read(file).ok().and_then(|data| Some(u32::from_le_bytes(data.get(VERSION_AT..VERSION_AT + 4)?.try_into().ok()?)));
    version.is_some_and(|version| version >= FIRST_UPDATED_VERSION)
}

/// moves the save to a folder of its own in save_backups, which is never deleted, so the game starts a new one.
/// gives that folder
pub fn put_away(data_dir: &Path) -> std::io::Result<PathBuf> {
    let save = data_dir.join(format!("user/savedata/{:016X}", game()));
    let backups = data_dir.join(BACKUPS);
    std::fs::create_dir_all(&backups)?;
    let date = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let names = (1u32..).map(|number| if number == 1 { format!("{date}_with_update") } else { format!("{date}_with_update_{number}") });
    let folder = names.map(|name| backups.join(name)).find(|folder| !folder.exists()).unwrap();
    let slots = data_dir.join(SLOTS);
    if slots.is_file() {
        // before the save moves: if this fails, nothing has changed
        std::fs::copy(&slots, save.join(SLOTS))?;
    }
    if let Err(error) = std::fs::rename(&save, &folder) {
        let _ = std::fs::remove_file(save.join(SLOTS));
        return Err(error);
    }
    // how the console had formatted it, the game asks for that again when there is no save
    let _ = std::fs::remove_file(save.with_extension("format"));
    Ok(folder)
}

/// 2026-12-21_18-05-09, with _2 for a second one in the same second and the note after it
fn is_ours(name: &str) -> bool {
    let name = name.strip_suffix(BEFORE_EDITOR).unwrap_or(name);
    let Some((date, rest)) = name.split_at_checked(DATE_LENGTH) else { return false };
    let is_date = date.bytes().zip(*b"0000-00-00_00-00-00").all(|(byte, like)| if like == b'0' { byte.is_ascii_digit() } else { byte == like });
    let number = rest.strip_prefix('_').is_some_and(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()));
    is_date && (rest.is_empty() || number)
}

/// a copy's time and its number in that second, _10 comes after _2
fn order(copy: &Path) -> (String, u32) {
    let name = copy.file_name().unwrap_or_default().to_string_lossy();
    let name = name.strip_suffix(BEFORE_EDITOR).unwrap_or(&name);
    let (date, rest) = name.split_at_checked(DATE_LENGTH).unwrap_or((name, ""));
    (date.to_owned(), rest.trim_start_matches('_').parse().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dbf_save_backups_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(format!("user/savedata/{:016X}", game()))).unwrap();
        dir
    }

    fn save(data_dir: &Path, text: &str) {
        std::fs::write(data_dir.join(format!("user/savedata/{:016X}/system.dat", game())), text).unwrap();
    }

    fn texts(data_dir: &Path) -> Vec<String> {
        copies(&folder(data_dir)).unwrap().iter().map(|copy| std::fs::read_to_string(copy.join("system.dat")).unwrap()).collect()
    }

    #[test]
    fn every_change_is_kept_once_and_the_oldest_go() {
        let dir = data_dir("rotate");
        assert_eq!(copy(&dir, "", 3, None).unwrap(), None, "there is no save yet");
        for number in 1..=12 {
            save(&dir, &number.to_string());
            assert!(copy(&dir, "", 3, None).unwrap().is_some());
            assert_eq!(copy(&dir, "", 3, None).unwrap(), None, "nothing changed");
        }
        assert_eq!(texts(&dir), ["10", "11", "12"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_save_editor_gets_a_copy_of_its_own() {
        let dir = data_dir("editor");
        save(&dir, "1");
        copy(&dir, "", 10, None).unwrap();
        let named = copy(&dir, BEFORE_EDITOR, 10, None).unwrap().unwrap();
        assert!(named.to_string_lossy().ends_with(BEFORE_EDITOR));
        assert_eq!(copy(&dir, BEFORE_EDITOR, 10, None).unwrap(), None);
        assert_eq!(copy(&dir, "", 10, None).unwrap(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_save_written_in_steps_is_one_copy() {
        let dir = data_dir("steps");
        save(&dir, "from before");
        before_game(&dir.join("user"));
        for text in ["first file", "second file", "all files"] {
            save(&dir, text);
            game_saved(&dir.join("user"));
        }
        assert_eq!(texts(&dir), ["from before", "all files"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_save_of_the_updated_game_is_moved_whole() {
        let dir = data_dir("put_away");
        let save = dir.join(format!("user/savedata/{:016X}", game()));
        assert!(!is_from_update(&dir));
        let with_version = |version: u32| [vec![0; VERSION_AT], version.to_le_bytes().to_vec(), vec![9; 8]].concat();
        std::fs::write(save.join("character.jprm"), with_version(10003)).unwrap();
        assert!(!is_from_update(&dir));
        std::fs::write(save.join("character.jprm"), with_version(10004)).unwrap();
        assert!(is_from_update(&dir));
        std::fs::write(dir.join(SLOTS), "slots").unwrap();
        std::fs::write(save.with_extension("format"), "format").unwrap();
        let folder = put_away(&dir).unwrap();
        assert!(!save.exists() && !save.with_extension("format").exists() && dir.join(SLOTS).is_file());
        assert_eq!(std::fs::read(folder.join("character.jprm")).unwrap(), with_version(10004));
        assert_eq!(std::fs::read(folder.join(SLOTS)).unwrap(), b"slots");
        assert!(put_away(&dir).is_err(), "there is no save any more");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_the_player_put_there_stays() {
        let dir = data_dir("renamed");
        let own = folder(&dir).join("before the last boss");
        std::fs::create_dir_all(&own).unwrap();
        for text in ["1", "2", "3"] {
            save(&dir, text);
            copy(&dir, "", 1, None).unwrap();
        }
        assert!(own.is_dir());
        assert_eq!(texts(&dir), ["3"]);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(is_ours("2026-12-21_18-05-09_2_before_save_editor"));
        assert!(!is_ours("2026-12-21_18-05-09.unfinished"));
        assert!(!is_ours("2026-12-21_18-05-09_keep"));
    }
}

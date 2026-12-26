//! Copies of the save that is on a 3DS, sent by DBFusions Updater there (console_sync.rs): save_backups\3ds\<3DS>\<date and time>, the
//! time as the 3DS says it. The newest ones are kept, as many as the window "Nintendo 3DS" says.
//! fix_zakuro.py puts this file into the port's copy of Zakuro; console_updater/sender uses it too.

use std::io::{Error, Result};
use std::path::{Path, PathBuf};

/// how many are kept on the 3DS and here unless the window says otherwise, and the most (console_updater/source/app.h)
pub const DEFAULT_KEPT: u32 = 10;
pub const MOST_KEPT: u32 = 100;
/// a copy that isn't complete yet
const UNFINISHED: &str = ".unfinished";
/// the most files a save can have (MOST_SAVE_FILES in console_updater/source/app.h)
pub const MOST_FILES: usize = 32;
/// how long the time in a copy's name is, 2026-12-26_18-05-09
const DATE_LENGTH: usize = 19;

/// a save's files by name
pub type Files = Vec<(String, Vec<u8>)>;

/// Keeps the files as the copy of that time in `folder`, and gives its place. One that is there already with the same content stays the
/// only one. The oldest go when there are more than `keep`, never this one
pub fn store(folder: &Path, time: &str, files: &Files, keep: u32) -> Result<PathBuf> {
    // both come over the network and become paths
    if !is_ours(time) || time.len() != DATE_LENGTH {
        return Err(Error::other("the 3DS gave its backup a wrong name"));
    }
    let mut names: Vec<_> = files.iter().map(|(name, _)| name.to_ascii_lowercase()).collect();
    names.sort();
    names.dedup();
    if files.is_empty() || files.len() > MOST_FILES || names.len() != files.len() || !files.iter().all(|(name, _)| is_file_name(name)) {
        return Err(Error::other("the 3DS sent a file with a wrong name"));
    }
    let mut files = files.clone();
    files.sort();
    let all = copies(folder)?;
    if let Some(copy) = all.iter().find(|copy| order(copy).0 == time && read_folder(copy).is_ok_and(|kept| kept == files)) {
        return Ok(copy.clone());
    }
    // The new one has to be the last by name, or it would be the first to go next time: the 3DS's clock can have been set back
    let name = match all.last().map(|newest| order(newest)) {
        Some((newest, number)) if newest.as_str() >= time => format!("{newest}_{}", number.saturating_add(1)),
        _ => time.to_owned(),
    };
    let (new, unfinished) = (folder.join(&name), folder.join(format!("{name}{UNFINISHED}")));
    if unfinished.is_dir() {
        std::fs::remove_dir_all(&unfinished)?; // left by a try that was interrupted
    }
    std::fs::create_dir_all(&unfinished)?;
    for (name, data) in &files {
        std::fs::write(unfinished.join(name), data)?;
    }
    if read_folder(&unfinished)? != files {
        return Err(Error::other("the copy is not what the 3DS sent"));
    }
    std::fs::rename(&unfinished, &new)?;
    // the new one is there, so these can go
    let too_many = (all.len() + 1).saturating_sub(keep.clamp(1, MOST_KEPT) as usize);
    for old in all.iter().take(too_many) {
        if let Err(error) = std::fs::remove_dir_all(old) {
            log::warn!("3DS: the old backup {} couldn't be deleted: {error}", old.display());
        }
    }
    Ok(new)
}

fn is_file_name(name: &str) -> bool {
    // Windows opens a device under these names, in any folder and with any ending
    let start = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let numbered = start.strip_prefix("COM").or(start.strip_prefix("LPT")).is_some_and(|number| number.len() == 1);
    if numbered || ["CON", "PRN", "AUX", "NUL"].contains(&start.as_str()) {
        return false;
    }
    name.len() < 64 && name.starts_with(|first: char| first.is_ascii_alphanumeric()) && !name.ends_with('.')
        && name.chars().all(|letter| letter.is_ascii_alphanumeric() || "._-".contains(letter))
}

fn read_folder(folder: &Path) -> Result<Files> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        files.push((entry.file_name().to_string_lossy().into_owned(), std::fs::read(entry.path())?));
    }
    files.sort();
    Ok(files)
}

/// the complete copies, the oldest first. Folders with other names (a copy the player renamed to keep it) are neither counted nor deleted
fn copies(folder: &Path) -> Result<Vec<PathBuf>> {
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

/// 2026-12-26_18-05-09, with _2 for another save of the same second
fn is_ours(name: &str) -> bool {
    let Some((date, rest)) = name.split_at_checked(DATE_LENGTH) else { return false };
    let is_date = date.bytes().zip(*b"0000-00-00_00-00-00").all(|(byte, like)| if like == b'0' { byte.is_ascii_digit() } else { byte == like });
    let number = rest.strip_prefix('_').is_some_and(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()));
    is_date && (rest.is_empty() || number)
}

/// a copy's time and its number in that second
fn order(copy: &Path) -> (String, u32) {
    let name = copy.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let (date, rest) = name.split_at_checked(DATE_LENGTH).unwrap_or((&name, ""));
    (date.to_owned(), rest.trim_start_matches('_').parse().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(text: &str) -> Files {
        vec![("system.jprm".into(), text.into()), ("game.jprm".into(), vec![1, 2, 3])]
    }

    #[test]
    fn copies_of_a_3ds_are_kept_once_and_the_oldest_go() {
        let folder = std::env::temp_dir().join(format!("dbf_kept_console_saves_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let own = folder.join("before the last boss");
        std::fs::create_dir_all(&own).unwrap();
        let time = |second: u32| format!("2026-12-26_18-05-{second:02}");
        for second in 1..=5 {
            let first = store(&folder, &time(second), &files(&second.to_string()), 3).unwrap();
            assert_eq!(store(&folder, &time(second), &files(&second.to_string()), 3).unwrap(), first, "the same again");
        }
        let names = |folder: &Path| copies(folder).unwrap().iter().map(|copy| copy.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(names(&folder), [time(3), time(4), time(5)]);
        // another save with the same time, and one from before (the 3DS clock was set back): the new one is always the last
        assert!(store(&folder, &time(5), &files("other"), 3).unwrap().ends_with(format!("{}_2", time(5))));
        store(&folder, &time(1), &files("before"), 3).unwrap();
        assert_eq!(names(&folder), [time(5), format!("{}_2", time(5)), format!("{}_3", time(5))]);
        let old = store(&folder, &time(1), &files("clock"), 1).unwrap();
        assert_eq!(names(&folder), [format!("{}_4", time(5))]);
        assert_eq!(std::fs::read(old.join("system.jprm")).unwrap(), b"clock");
        assert!(own.is_dir());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn names_from_the_network_stay_in_the_folder() {
        let folder = std::env::temp_dir().join(format!("dbf_kept_console_names_{}", std::process::id()));
        for time in ["..", "", "2026-12-26_18-05-09_2", "2026-12-26_18-05-0x", "2026-12-26_18-05-09/.."] {
            assert!(store(&folder, time, &files("a"), 3).is_err(), "{time}");
        }
        for name in ["../a", "a/b", "a\\b", "C:a", ".", "..", "", "a.", "a b", "NUL", "com1", "Lpt9.txt", "aux.a.b"] {
            assert!(store(&folder, "2026-12-26_18-05-09", &vec![(name.into(), vec![1])], 3).is_err(), "{name}");
        }
        let twice = vec![("a".into(), vec![1]), ("A".into(), vec![2])];
        let many = (0..=MOST_FILES).map(|number| (format!("f{number}"), vec![1])).collect();
        assert!(store(&folder, "2026-12-26_18-05-09", &twice, 3).is_err() && store(&folder, "2026-12-26_18-05-09", &many, 3).is_err());
        assert!(!folder.exists());
    }
}

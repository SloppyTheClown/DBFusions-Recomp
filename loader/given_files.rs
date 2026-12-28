//! Where the game's files are. Usually they lie together in one folder, roms\ of a release. A launcher that asks the player for them
//! names each one instead (--game, --update, --japan and --japan-update in zakuro's cli.rs), and then only those count.
//! fix_zakuro.py puts this file into the port's copy of Zakuro
use std::path::{Path, PathBuf};

/// the named files, as a list like PATH. A variable, so the mod loader and a game started from there know them too
const VARIABLE: &str = "FUSIONS_GAME_FILES";

/// at the start, before there are other threads
pub fn set(files: &[PathBuf]) {
    let files = files.iter().map(|file| std::path::absolute(file).unwrap_or_else(|_| file.clone()));
    match std::env::join_paths(files) {
        Ok(list) => std::env::set_var(VARIABLE, list),
        Err(error) => log::error!("the named game files can't be used: {error}"),
    }
}

/// None when the files weren't named
pub fn named() -> Option<Vec<PathBuf>> {
    let list = std::env::var_os(VARIABLE).filter(|list| !list.is_empty())?;
    Some(std::env::split_paths(&list).collect())
}

/// the files that may belong to a game: the named ones, else all in its folder, by name
pub fn beside(rom: &Path) -> Vec<PathBuf> {
    of(rom.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new(".")))
}

/// the same for a folder
pub fn of(folder: &Path) -> Vec<PathBuf> {
    named().unwrap_or_else(|| {
        let mut files: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        files.sort();
        files
    })
}

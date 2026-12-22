//! how the mod loader (runtime/mod_loader.rs) and the running game tell each other things, two programs w/ the same data folder
//! game_running.lock: locked by the game as long as it runs; mods_in_use.json: what the game was started with;
//! restart_game: made by the loader, the game starts again when it sees it
//! loader_open.lock and show_loader are the same for the loader's window: it is only open once
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use super::parts::write_json;

const LOCK: &str = "game_running.lock";
const IN_USE: &str = "mods_in_use.json";
const RESTART: &str = "restart_game";
const LOADER_LOCK: &str = "loader_open.lock";
const SHOW_LOADER: &str = "show_loader";

/// the lock of this run and its data folder, the system lets go of it when the program ends, also when it crashes
static LOCKED: Mutex<Option<(PathBuf, File)>> = Mutex::new(None);

/// the game starts (again) w/ these mods, as Library::state says it
pub(super) fn begin(data_dir: &Path, state: &[String]) {
    let mut locked = LOCKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !locked.as_ref().is_some_and(|(folder, _)| folder == data_dir) {
        *locked = lock(data_dir, LOCK).map(|file| (data_dir.to_path_buf(), file));
    }
    let _ = std::fs::remove_file(data_dir.join(RESTART));
    if let Err(error) = write_json(&state, &data_dir.join(IN_USE)) {
        log::warn!("mods: the mod loader can't be told which mods are used: {error}");
    }
}

fn lock(data_dir: &Path, name: &str) -> Option<File> {
    let file = std::fs::create_dir_all(data_dir)
        .and_then(|()| OpenOptions::new().create(true).truncate(false).read(true).write(true).open(data_dir.join(name)))
        .inspect_err(|error| log::warn!("mods: {name}: {error}"))
        .ok()?;
    // the loader has it for a moment whenever it looks
    for _ in 0..10 {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
            Err(TryLockError::Error(error)) => {
                log::warn!("mods: {name}: {error}");
                return None;
            }
        }
    }
    log::warn!("mods: {name}: another program with this data folder has it");
    None
}

/// for the game: did the loader ask for a restart since the last look?
pub fn restart_wanted(data_dir: &Path) -> bool {
    std::fs::remove_file(data_dir.join(RESTART)).is_ok()
}

/// does a program hold this lock?
fn is_locked(data_dir: &Path, name: &str) -> bool {
    // no file yet: it never ran; dropping the file lets go of it
    let file = OpenOptions::new().read(true).write(true).open(data_dir.join(name));
    file.is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

/// for the loader: its window counts as open as long as the file lives; None when there is one already
pub fn open_loader(data_dir: &Path) -> Option<File> {
    let file = lock(data_dir, LOADER_LOCK)?;
    let _ = std::fs::remove_file(data_dir.join(SHOW_LOADER));
    Some(file)
}

pub fn is_loader_open(data_dir: &Path) -> bool {
    is_locked(data_dir, LOADER_LOCK)
}

/// the open window comes to the front, and converts this download
pub fn show_loader(data_dir: &Path, download: Option<&Path>) -> Result<(), String> {
    let download = download.map(|path| path.to_string_lossy()).unwrap_or_default();
    let written = std::fs::write(data_dir.join(SHOW_LOADER), download.as_bytes());
    written.map_err(|error| format!("the mod loader's window is open, but can't be brought to the front: {error}"))
}

/// for the loader: is its window wanted, and for a download?
pub fn loader_wanted(data_dir: &Path) -> Option<Option<PathBuf>> {
    let file = data_dir.join(SHOW_LOADER);
    let download = std::fs::read_to_string(&file).ok()?;
    std::fs::remove_file(&file).ok()?;
    Some((!download.is_empty()).then(|| PathBuf::from(download)))
}

/// for the loader: the mods the running game was started with, None when it doesn't run
pub fn in_use(data_dir: &Path) -> Option<Vec<String>> {
    if !is_locked(data_dir, LOCK) {
        return None;
    }
    let text = std::fs::read_to_string(data_dir.join(IN_USE)).unwrap_or_default();
    Some(serde_json::from_str(&text).unwrap_or_default())
}

/// for the loader: the game sees it within a second
pub fn ask_restart(data_dir: &Path) -> Result<(), String> {
    std::fs::write(data_dir.join(RESTART), "").map_err(|error| format!("the game can't be told to restart: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loader_sees_the_game() {
        let data = std::env::temp_dir().join(format!("zakuro-session-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        assert_eq!(in_use(&data), None);
        // begin() keeps its lock for the whole program, so the test takes its own
        let game = lock(&data, LOCK);
        assert!(game.is_some());
        write_json(&["one"], &data.join(IN_USE)).unwrap();
        assert_eq!(in_use(&data), Some(vec!["one".to_string()]));
        assert!(!restart_wanted(&data));
        ask_restart(&data).unwrap();
        assert!(restart_wanted(&data) && !restart_wanted(&data));
        drop(game);
        assert_eq!(in_use(&data), None);

        let loader = open_loader(&data);
        assert!(loader.is_some() && is_loader_open(&data) && open_loader(&data).is_none());
        assert_eq!(loader_wanted(&data), None);
        show_loader(&data, None).unwrap();
        assert_eq!(loader_wanted(&data), Some(None));
        show_loader(&data, Some(Path::new("a.zip"))).unwrap();
        assert_eq!(loader_wanted(&data), Some(Some(PathBuf::from("a.zip"))));
        assert_eq!(loader_wanted(&data), None);
        drop(loader);
        assert!(!is_loader_open(&data));
        std::fs::remove_dir_all(&data).unwrap();
    }
}

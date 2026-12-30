//! A plain list of folders and files, for choosing the game's files with a controller: the system's own window for it doesn't listen to
//! one, and in the Steam Deck's Gaming Mode it may not come up at all. fix_zakuro.py puts this file beside setup_screen.rs, which shows it.

use std::path::{Path, PathBuf};

use egui::RichText;

/// folders of this many entries are cut off, egui lays all of them out in each frame
const MOST: usize = 500;

#[derive(Default)]
pub struct FileBrowser {
    /// None: the list of places to start from
    folder: Option<PathBuf>,
    entries: Vec<Entry>,
    /// why the folder can't be shown, or that there is more in it
    note: Option<String>,
    endings: Vec<&'static str>,
}

struct Entry {
    name: String,
    path: PathBuf,
    is_folder: bool,
}

impl Entry {
    fn folder(name: &str, path: PathBuf) -> Entry {
        Entry { name: name.into(), path, is_folder: true }
    }
}

/// what the player did in it
pub enum Chosen {
    File(PathBuf),
    Closed,
}

impl FileBrowser {
    /// files with these endings (small letters) are shown
    pub fn new(endings: Vec<&'static str>) -> FileBrowser {
        let mut browser = FileBrowser { endings, ..Default::default() };
        browser.open(None);
        browser
    }

    fn open(&mut self, folder: Option<PathBuf>) {
        self.note = None;
        self.entries = match &folder {
            None => places(),
            Some(folder) => match list(folder, &self.endings) {
                Ok(entries) => entries,
                Err(error) => {
                    self.note = Some(format!("This folder can't be opened: {error}"));
                    Vec::new()
                }
            },
        };
        if self.entries.len() > MOST {
            self.entries.truncate(MOST);
            self.note = Some(format!("Only the first {MOST} are shown."));
        } else if self.entries.is_empty() && self.note.is_none() {
            self.note = Some("No folders or game files here.".into());
        }
        self.folder = folder;
    }

    /// one folder up. False at the list of places, there it is closed
    pub fn back(&mut self) -> bool {
        let Some(folder) = &self.folder else { return false };
        let is_place = places().iter().any(|place| place.path == *folder);
        let up = folder.parent().filter(|_| !is_place).map(Path::to_owned);
        self.open(up);
        true
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, row: impl Fn(&mut egui::Ui, &str) -> bool) -> Option<Chosen> {
        match &self.folder {
            Some(folder) => ui.label(RichText::new(folder.display().to_string()).weak()),
            None => ui.label("Where are your files?"),
        };
        ui.add_space(8.0);
        if row(ui, if self.folder.is_some() { "Back" } else { "Cancel" }) && !self.back() {
            return Some(Chosen::Closed);
        }
        if let Some(note) = &self.note {
            ui.label(RichText::new(note).weak());
        }
        let mut chosen = None;
        for (index, entry) in self.entries.iter().enumerate() {
            let text = if entry.is_folder && self.folder.is_some() { format!("[ {} ]", entry.name) } else { entry.name.clone() };
            if ui.push_id(index, |ui| row(ui, &text)).inner {
                chosen = Some((entry.path.clone(), entry.is_folder));
            }
        }
        match chosen? {
            (folder, true) => {
                self.open(Some(folder));
                None
            }
            (file, false) => Some(Chosen::File(file)),
        }
    }
}

/// folders first, both by name. Hidden ones are left out
fn list(folder: &Path, endings: &[&str]) -> std::io::Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = std::fs::read_dir(folder)?
        .flatten()
        .filter_map(|entry| {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            // the path's, not the entry's: a link to a folder is one
            let is_folder = path.is_dir();
            let fits = is_folder || path.extension().is_some_and(|ending| endings.contains(&ending.to_string_lossy().to_lowercase().as_str()));
            (fits && !name.starts_with(['.', '$'])).then_some(Entry { name, path, is_folder })
        })
        .collect();
    entries.sort_by_key(|entry| (!entry.is_folder, entry.name.to_lowercase()));
    Ok(entries)
}

/// where to start: the player's own folders, then drives, sticks and memory cards
fn places() -> Vec<Entry> {
    let mut places = Vec::new();
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from) {
        places.push(Entry::folder("Downloads", home.join("Downloads")));
        places.push(Entry::folder("Documents", home.join("Documents")));
        places.push(Entry::folder("Desktop", home.join("Desktop")));
        places.push(Entry::folder("Home folder", home));
    }
    if cfg!(windows) {
        places.extend(('A'..='Z').map(|letter| Entry::folder(&format!("Drive {letter}:"), PathBuf::from(format!("{letter}:\\")))));
    } else {
        // a Steam Deck's card is in /run/media/<name> or /run/media/deck/<name>, others have theirs in /media/<user>
        for media in ["/run/media", "/media"] {
            let found = list(Path::new(media), &[]).unwrap_or_default();
            places.extend(found.into_iter().map(|entry| Entry::folder(&format!("Card or drive: {}", entry.name), entry.path)));
        }
        places.push(Entry::folder("Everything (/)", PathBuf::from("/")));
    }
    places.retain(|place| place.path.is_dir());
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folders_and_game_files_are_listed() {
        let folder = std::env::temp_dir().join(format!("fusions-browser-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("Zelda")).unwrap();
        for file in ["b.3DS", "a.cia", "notes.txt", ".hidden.cia"] {
            std::fs::write(folder.join(file), "").unwrap();
        }
        let names: Vec<String> = list(&folder, &["3ds", "cia"]).unwrap().into_iter().map(|entry| entry.name).collect();
        let mut browser = FileBrowser::new(vec!["3ds", "cia"]);
        browser.open(Some(folder.join("Zelda")));
        let empty = browser.note.is_some();
        assert!(browser.back());
        let up = browser.folder.clone();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(names, ["Zelda", "a.cia", "b.3DS"]);
        assert!(empty);
        assert_eq!(up, Some(folder));
        assert!(!FileBrowser::new(Vec::new()).back());
    }
}

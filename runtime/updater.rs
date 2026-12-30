//! Looks for a newer release of this program on GitHub and installs it when the player says so. Nothing is sent but the
//! request itself. The player's games, saves, mods and settings are never touched.
//! fix_zakuro.py puts this file into the port's copy of Zakuro

use std::cmp::Ordering;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use sha2::{Digest, Sha256};

use crate::menus::Action;
use crate::release;
use crate::zig::Fetcher;

/// this program's own version, the file VERSION at the top of the repository
pub const VERSION: &str = include_str!("version.txt");
/// the newest releases, the alphas too (GitHub's "latest" leaves those out)
const RELEASES: &str = "https://api.github.com/repos/SloppyTheClown/DBFusions-Recomp/releases?per_page=10";
/// where a player can get it by hand
pub const PAGE: &str = "https://github.com/SloppyTheClown/DBFusions-Recomp/releases";
/// another address to ask, for testing the updater
const OTHER_ADDRESS: &str = "FUSIONS_UPDATE_URL";
/// in the name of the release's file for this system
const SYSTEM: &str = if cfg!(windows) { "windows" } else { std::env::consts::OS };
/// how long the check and the download may take, in seconds
const CHECK_TIME: u32 = 30;
const DOWNLOAD_TIME: u32 = 1800;
/// in the release's folder: the download being unpacked, and what it replaced, deleted at the next start
/// (a running program can be moved on Windows but not deleted)
const NEW: &str = "update.new";
const OLD: &str = "update.old";
/// never written by an update, whatever is in its file
const KEPT: [&str; 6] = ["roms", "documents", "logs", "save_backups", NEW, OLD];
/// how much of a release's text is shown
const NOTES_LENGTH: usize = 1200;
/// how long the note about a new version stays over the game, the menu keeps its button
const SHOWN: std::time::Duration = std::time::Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    notes: String,
    url: String,
    /// what GitHub says the file's SHA256 is
    sha256: String,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    /// asked says the player pressed the button, who then wants to know when there's nothing new too
    Checking { asked: bool, found: Receiver<Result<Option<Release>, String>> },
    Available(Release),
    Downloading(Release, Receiver<Result<PathBuf, String>>),
    /// downloaded and checked
    Ready(Release, PathBuf),
}

#[derive(Default)]
pub struct Updater {
    state: State,
    /// the window about it is open, and since when it has been over the game without being asked for
    open: bool,
    since: Option<std::time::Instant>,
    /// what came of the last thing asked for
    note: Option<String>,
}

impl Updater {
    /// asks GitHub on a thread of its own
    pub fn check(&mut self, asked: bool) {
        if release::launcher() {
            return; // it installs new versions itself, and has to know what is in its folder
        }
        self.open |= asked;
        self.since = None;
        if !matches!(self.state, State::Idle) {
            return;
        }
        self.note = None;
        let (sender, found) = channel();
        std::thread::spawn(move || sender.send(newer_release(&address(), VERSION)));
        self.state = State::Checking { asked, found };
    }

    pub fn download(&mut self) {
        let State::Available(release) = &self.state else { return };
        let (release, (sender, done)) = (release.clone(), channel());
        let wanted = release.clone();
        std::thread::spawn(move || sender.send(download(&wanted)));
        self.note = None;
        self.since = None;
        self.state = State::Downloading(release, done);
    }

    /// what the threads found
    pub fn poll(&mut self) {
        match &self.state {
            State::Checking { asked, found } => {
                let (asked, result) = (*asked, match found.try_recv() {
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => Err("The check stopped.".into()),
                    Ok(result) => result,
                });
                self.state = State::Idle;
                match result {
                    Ok(Some(release)) => {
                        log::info!("update: {} is available", release.version);
                        self.state = State::Available(release);
                        self.since = (!asked).then(std::time::Instant::now);
                        self.open = true;
                    }
                    Ok(None) => self.note = Some("You have the newest version.".into()),
                    Err(error) => {
                        log::info!("update: not checked, {error}");
                        self.note = Some(format!("The check didn't work: {error}"));
                    }
                }
            }
            State::Downloading(release, done) => {
                let result = match done.try_recv() {
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => Err("The download stopped.".into()),
                    Ok(result) => result,
                };
                self.open = true;
                match result {
                    Ok(file) => self.state = State::Ready(release.clone(), file),
                    Err(error) => {
                        log::warn!("update: {error}");
                        self.note = Some(error);
                        self.state = State::Available(release.clone());
                    }
                }
            }
            _ => {}
        }
    }

    /// puts the downloaded release in place, the program has to be started again after it
    pub fn install(&mut self) -> bool {
        if release::launcher() {
            return false;
        }
        let State::Ready(release, file) = &self.state else { return false };
        let Some(root) = release::root() else { return false };
        let result = install(file, &root);
        let _ = std::fs::remove_file(file);
        match result {
            Ok(()) => {
                log::info!("update: {} is installed", release.version);
                true
            }
            Err(error) => {
                log::error!("update: not installed, {error}");
                self.note = Some(format!("The update couldn't be installed, nothing was changed: {error}"));
                self.state = State::Available(release.clone());
                false
            }
        }
    }

    /// the menu's button for a version that was found
    pub fn button(&mut self, ui: &mut egui::Ui) {
        if let State::Available(release) | State::Downloading(release, _) | State::Ready(release, _) = &self.state {
            if ui.add_sized([200.0, 28.0], egui::Button::new(format!("Update to {}", release.version))).clicked() {
                self.open = true;
                self.since = None;
            }
        }
    }

    pub fn window(&mut self, ctx: &egui::Context) -> Option<Action> {
        if self.since.is_some_and(|since| since.elapsed() > SHOWN) {
            self.open = false;
        }
        if !self.open {
            return None;
        }
        let (mut action, mut open) = (None, true);
        let response = egui::Window::new("Update")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .anchor(egui::Align2::RIGHT_TOP, egui::Vec2::new(-8.0, 8.0))
            .show(ctx, |ui| {
                match &self.state {
                    State::Idle => {}
                    State::Checking { .. } => {
                        ui.label("Looking for a new version…");
                    }
                    State::Available(release) => {
                        ui.label(format!("Version {} is available, you have {}.", release.version, VERSION.trim()));
                        if !release.notes.is_empty() {
                            egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| ui.weak(&release.notes));
                        }
                        if ui.button("Download").clicked() {
                            action = Some(Action::DownloadUpdate);
                        }
                    }
                    State::Downloading(release, _) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(format!("Downloading version {}, you can go on playing.", release.version));
                        });
                    }
                    State::Ready(release, _) => {
                        ui.label(format!("Version {} is ready. The game closes and starts again, so save first.", release.version));
                        if ui.button("Install and restart").clicked() {
                            action = Some(Action::InstallUpdate);
                        }
                    }
                }
                if let Some(note) = &self.note {
                    ui.label(note);
                }
                if ui.link("The releases on GitHub").clicked() {
                    action = Some(Action::ShowReleases);
                }
            });
        // it stays while the player is reading it
        if self.since.is_some() && response.is_some_and(|window| window.response.contains_pointer()) {
            self.since = Some(std::time::Instant::now());
        }
        self.open = open;
        action
    }
}

fn address() -> String {
    std::env::var(OTHER_ADDRESS).unwrap_or_else(|_| RELEASES.to_owned())
}

/// deletes what the last update replaced, at the start of the program
pub fn clean_up() {
    let Some(root) = release::root() else { return };
    for name in [OLD, NEW] {
        let folder = root.join(name);
        if folder.is_dir() {
            if let Err(error) = std::fs::remove_dir_all(&folder) {
                log::debug!("{} stays till the next start, {error}", folder.display());
            }
        }
    }
}

/// the newest release that is newer than ours and has a file for this system
fn newer_release(address: &str, ours: &str) -> Result<Option<Release>, String> {
    let fetcher = Fetcher::find().ok_or("curl or wget is needed to look for updates.")?;
    let output = fetcher.command(address, None, CHECK_TIME).stdin(Stdio::null()).output().map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let releases: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| "GitHub's answer couldn't be read.")?;
    Ok(newest(&releases, ours))
}

fn newest(releases: &serde_json::Value, ours: &str) -> Option<Release> {
    let found = releases.as_array()?.iter().filter(|release| release["draft"] != true).filter_map(|release| {
        let asset = release["assets"].as_array()?.iter().find(|asset| {
            let name = asset["name"].as_str().unwrap_or_default().to_ascii_lowercase();
            name.contains(SYSTEM) && name.ends_with(".zip")
        })?;
        Some(Release {
            version: release["tag_name"].as_str()?.trim_start_matches('v').to_owned(),
            notes: release["body"].as_str().unwrap_or_default().chars().take(NOTES_LENGTH).collect(),
            url: asset["browser_download_url"].as_str()?.to_owned(),
            sha256: asset["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase(),
        })
    });
    found.filter(|release| compare(&release.version, ours) == Ordering::Greater).max_by(|a, b| compare(&a.version, &b.version))
}

/// versions as semver orders them: 0.1.0-alpha.2 < 0.1.0-alpha.10 < 0.1.0-beta < 0.1.0. A fourth number is a build of ours to test,
/// made after that release: 0.1.0 < 0.1.0.1 < 0.1.1 (docs/releasing.md)
fn compare(one: &str, other: &str) -> Ordering {
    let parts = |version: &str| {
        let version = version.trim().trim_start_matches('v').split('+').next().unwrap_or_default().to_owned();
        let (numbers, stage) = version.split_once('-').map_or((version.as_str(), None), |(numbers, stage)| (numbers, Some(stage.to_owned())));
        let mut numbers: Vec<u64> = numbers.split('.').map(|number| number.parse().unwrap_or(0)).collect();
        numbers.resize(3, 0);
        (numbers, stage)
    };
    let ((numbers, stage), (other_numbers, other_stage)) = (parts(one), parts(other));
    numbers.cmp(&other_numbers).then_with(|| match (stage, other_stage) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(stage), Some(other)) => {
            let key = |stage: &str| -> Vec<(bool, u64, String)> {
                stage.split('.').map(|part| part.parse().map_or_else(|_| (true, 0, part.to_owned()), |number| (false, number, String::new()))).collect()
            };
            key(&stage).cmp(&key(&other))
        }
    })
}

/// downloads the release beside the program and compares its SHA256 with GitHub's
fn download(release: &Release) -> Result<PathBuf, String> {
    let fetcher = Fetcher::find().ok_or("curl or wget is needed to download the update.")?;
    let file = release::root().ok_or("There's no release folder to update.")?.join("update.zip");
    let output = fetcher.command(&release.url, Some(&file), DOWNLOAD_TIME).stdin(Stdio::null()).output().map_err(|error| error.to_string())?;
    let result = match output.status.success() {
        false => Err(format!("The download didn't work: {}", String::from_utf8_lossy(&output.stderr).trim())),
        true => sha256(&file).map_err(|error| error.to_string()).and_then(|found| match found == release.sha256 {
            true => Ok(()),
            false => Err("The download is damaged, try it again.".into()),
        }),
    };
    if result.is_err() {
        let _ = std::fs::remove_file(&file);
    }
    result.map(|()| file)
}

fn sha256(file: &Path) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    std::io::copy(&mut std::fs::File::open(file)?, &mut hasher)?;
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// the program's file name in a release
fn program() -> String {
    format!("DragonBallFusions{}", std::env::consts::EXE_SUFFIX)
}

/// unpacks the release beside the one in root, then swaps the files. On an error the old ones are put back
fn install(file: &Path, root: &Path) -> Result<(), String> {
    let (new, old) = (root.join(NEW), root.join(OLD));
    let text = |error: std::io::Error| error.to_string();
    for folder in [&new, &old] {
        if folder.exists() {
            std::fs::remove_dir_all(folder).map_err(text)?;
        }
    }
    let files = unpack(file, &new)?;
    let mut done: Vec<(PathBuf, bool)> = Vec::new();
    let swapped = files.iter().try_for_each(|name| {
        let (target, kept) = (root.join(name), old.join(name));
        let replaces = target.exists();
        for folder in [target.parent(), kept.parent()].into_iter().flatten() {
            std::fs::create_dir_all(folder)?;
        }
        if replaces {
            std::fs::rename(&target, &kept)?;
        }
        done.push((name.clone(), replaces));
        std::fs::rename(new.join(name), &target)
    });
    if let Err(error) = swapped {
        for (name, replaced) in done.iter().rev() {
            let target = root.join(name);
            let _ = std::fs::remove_file(&target);
            if *replaced {
                if let Err(error) = std::fs::rename(old.join(name), &target) {
                    log::error!("update: {} is left in {OLD}, {error}", name.display());
                }
            }
        }
        return Err(error.to_string());
    }
    let _ = std::fs::remove_dir_all(&new);
    Ok(())
}

/// unpacks a release into a folder, gives its files' names in the release's folder. The zip may have it all in one folder
fn unpack(file: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(file).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    let program = program();
    let names: Vec<PathBuf> = archive.file_names().flatten().map(|name| PathBuf::from(name.as_ref())).collect();
    let top = names
        .iter()
        .filter(|name| name.file_name().is_some_and(|name| name == program.as_str()))
        .min_by_key(|name| name.components().count())
        .and_then(|name| name.parent())
        .ok_or("it isn't a release of this program")?
        .to_owned();
    let mut files = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        // enclosed_name is None for a name that would leave the folder
        let name = entry.enclosed_name().ok_or("it has a file outside its folder")?;
        let Ok(name) = name.strip_prefix(&top).map(Path::to_owned) else { continue };
        let first = name.components().next().map(|part| match part {
            Component::Normal(part) => part.to_string_lossy().to_ascii_lowercase(),
            _ => String::new(),
        });
        if entry.is_dir() || first.is_none_or(|first| KEPT.contains(&first.as_str())) {
            continue;
        }
        let target = folder.join(&name);
        std::fs::create_dir_all(target.parent().unwrap_or(folder)).map_err(|error| error.to_string())?;
        let mut output = std::fs::File::create(&target).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
        files.push(name);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn versions_are_in_order() {
        let order = ["0.1.0-alpha.1", "v0.1.0-alpha.2", "0.1.0-alpha.10", "0.1.0-beta", "0.1.0", "0.1.0.1", "0.1.0.2", "0.1.0.10", "0.1.1-alpha", "0.2", "1.0.0"];
        for pair in order.windows(2) {
            assert_eq!(compare(pair[0], pair[1]), Ordering::Less, "{pair:?}");
        }
        assert_eq!(compare("v0.1.0", "0.1.0\n"), Ordering::Equal);
    }

    #[test]
    fn the_newest_release_with_a_file_for_this_system_is_found() {
        let release = |tag: &str, file: &str, draft: bool| {
            serde_json::json!({"tag_name": tag, "draft": draft, "body": "notes", "assets": [
                {"name": "source.txt", "browser_download_url": "x", "digest": "sha256:00"},
                {"name": file, "browser_download_url": format!("https://example.org/{tag}"), "digest": "sha256:AB"}]})
        };
        let ours = format!("game-{SYSTEM}.zip");
        let list = serde_json::json!([
            release("v0.4.0", &ours, true),
            release("v0.3.0", "game-other.zip", false),
            release("v0.1.0-alpha.2", &ours, false),
            release("v0.1.0-alpha.3", &ours, false),
        ]);
        let found = newest(&list, "0.1.0-alpha.1").unwrap();
        assert_eq!((found.version.as_str(), found.sha256.as_str()), ("0.1.0-alpha.3", "ab"));
        assert_eq!(newest(&list, "0.1.0-alpha.3"), None);
        assert_eq!(newest(&serde_json::json!({"message": "Not Found"}), "0.1.0"), None);
    }

    fn release_zip(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn an_update_replaces_the_program_and_nothing_of_the_players() {
        let root = std::env::temp_dir().join(format!("dbf_updater_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("roms")).unwrap();
        std::fs::create_dir_all(root.join("documents")).unwrap();
        let program = program();
        for (name, text) in [(program.as_str(), "old"), ("roms/game.3ds", "mine"), ("documents/settings.toml", "mine")] {
            std::fs::write(root.join(name), text).unwrap();
        }
        let zip = root.join("update.zip");
        let inside = format!("DragonBallFusions/{program}");
        release_zip(
            &zip,
            &[(&inside, "new"), ("DragonBallFusions/tools/new.txt", "new"), ("DragonBallFusions/roms/game.3ds", "theirs"), ("DragonBallFusions/Documents/settings.toml", "theirs")],
        );
        install(&zip, &root).unwrap();
        let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
        assert_eq!((read(&program), read("tools/new.txt")), ("new".into(), "new".into()));
        assert_eq!((read("roms/game.3ds"), read("documents/settings.toml")), ("mine".into(), "mine".into()));
        assert_eq!(read(&format!("{OLD}/{program}")), "old");

        release_zip(&zip, &[("something.exe", "else")]);
        assert!(install(&zip, &root).is_err());
        release_zip(&zip, &[(&program, "bad"), ("../outside.txt", "bad")]);
        assert!(install(&zip, &root).is_err());
        assert_eq!(read(&program), "new");
        std::fs::remove_dir_all(root).unwrap();
    }
}

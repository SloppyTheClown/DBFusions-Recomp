//! Looks for a newer release of this program on GitHub and installs it when the player says so. Nothing is sent but the
//! request itself. The player's games, saves, mods and settings are never touched. This is the window, update_files.rs does the work.
//! fix_zakuro.py puts this file into the port's copy of Zakuro

#[path = "update_files.rs"]
mod files;

use std::path::Path;
use std::process::Command;

pub use files::Channel;
use files::{News, Product, State, Updates};

use crate::menus::Action;
use crate::release;
use crate::zig::Fetcher;

/// this program's own version, the file VERSION at the top of the repository
pub const VERSION: &str = include_str!("version.txt");
/// where a player can get it by hand
pub const PAGE: &str = "https://github.com/SloppyTheClown/DBFusions-Recomp/releases";
/// another address to ask, for testing the updater
const OTHER_ADDRESS: &str = "FUSIONS_UPDATE_URL";
static GAME: Product = Product {
    name: "DragonBallFusions",
    // the newest, pre-releases too (GitHub's "latest" leaves those out)
    releases: "https://api.github.com/repos/SloppyTheClown/DBFusions-Recomp/releases?per_page=30",
    program: "DragonBallFusions",
    new: "update.new",
    old: "update.old",
    download: "update.zip",
    kept: &["roms", "documents", "logs", "save_backups"],
};
/// how long the note about a new version stays over the game, the menu keeps its button
const SHOWN: std::time::Duration = std::time::Duration::from_secs(20);

pub struct Updater {
    updates: Updates,
    /// the window about it is open, and since when it has been over the game without being asked for
    open: bool,
    since: Option<std::time::Instant>,
}

impl Default for Updater {
    fn default() -> Updater {
        Updater { updates: Updates::new(&GAME, VERSION, fetch), open: false, since: None }
    }
}

impl Updater {
    /// Asks GitHub on a thread of its own. channel: what the player chose
    pub fn check(&mut self, asked: bool, channel: Option<Channel>) {
        if release::launcher() {
            return; // it installs new versions itself, and has to know what is in its folder
        }
        self.open |= asked;
        self.since = None;
        self.updates.check(asked, channel.unwrap_or(Channel::usual(VERSION)), std::env::var(OTHER_ADDRESS).ok());
    }

    pub fn download(&mut self) {
        self.since = None;
        self.updates.download(download_file());
    }

    /// what the threads found
    pub fn poll(&mut self) {
        match self.updates.poll() {
            News::Nothing => {}
            News::Found { asked } => {
                self.since = (!asked).then(std::time::Instant::now);
                self.open = true;
            }
            News::Downloaded => self.open = true,
        }
    }

    /// puts the downloaded release in place, the program has to be started again after it
    pub fn install(&mut self) -> bool {
        if release::launcher() {
            return false;
        }
        let Some(root) = release::root() else { return false };
        self.updates.install(|file| put_in_place(file, &root))
    }

    /// which releases are offered, for the settings. true: the player chose another kind
    pub fn choose_channel(ui: &mut egui::Ui, channel: &mut Option<Channel>) -> bool {
        let mut now = channel.unwrap_or(Channel::usual(VERSION));
        let before = now;
        ui.horizontal(|ui| {
            ui.label("Offer");
            ui.radio_value(&mut now, Channel::Public, "public releases").on_hover_text("Only the releases for everybody, after the full tests.");
            ui.radio_value(&mut now, Channel::Dev, "dev builds too")
                .on_hover_text("Builds for testers, made between the releases and hardly tested. They can have faults: keep a copy of your saves.");
        });
        if now != before {
            *channel = Some(now);
        }
        now != before
    }

    /// the menu's button for a version that was found
    pub fn button(&mut self, ui: &mut egui::Ui) {
        if let State::Available(release) | State::Downloading(release, _) | State::Ready(release, _) = &self.updates.state {
            if ui.add_sized([200.0, 28.0], egui::Button::new(format!("{} {}", if release.back { "Go back to" } else { "Update to" }, release.version))).clicked() {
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
                match &self.updates.state {
                    State::Idle => {}
                    State::Checking { .. } => {
                        ui.label("Looking for a new version…");
                    }
                    State::Available(release) => {
                        if release.back {
                            ui.label(format!("The last public release is {}, you have the dev build {}.", release.version, VERSION.trim()));
                            ui.label("You can go back to it. Copy your save folder first: an older version may not understand all a newer one saved.");
                        } else {
                            ui.label(format!("Version {} is available, you have {}.", release.version, VERSION.trim()));
                        }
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
                if let Some(note) = &self.updates.note {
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

/// deletes what the last update replaced, at the start of the program
pub fn clean_up() {
    if let Some(root) = release::root() {
        files::clean_up(&GAME, &root);
    }
}

/// where the next release is downloaded to
fn download_file() -> Result<std::path::PathBuf, String> {
    Ok(release::root().ok_or("There's no release folder to update.")?.join(GAME.download))
}

fn put_in_place(file: &Path, root: &Path) -> Result<(), String> {
    files::install(&GAME, file, root, |_| true)
}

fn fetch(address: &str, file: Option<&Path>, seconds: u32) -> Result<Command, String> {
    Ok(Fetcher::find().ok_or("curl or wget is needed for updates.")?.command(address, file, seconds))
}

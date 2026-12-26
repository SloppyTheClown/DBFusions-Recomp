//! What the port shows of console_sync.rs: the window "Nintendo 3DS (experimental)", opened from the menu, a window of its own beside the
//! game's (side_window.rs). While it is minimized or closed and something is going on with the 3DS, a small bar in the game's window says
//! how far it is. Nothing goes over the network before the player presses a button there. fix_zakuro.py puts this file into the port's copy
//! of Zakuro

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Align2, Color32, RichText, Vec2};

use crate::console_saves::MOST_KEPT;
use crate::console_sync::{self, Backups, ConsoleSync, Purpose, Status, Step};
use crate::release;

/// how often the folder is looked at again while the window shows
const LOOK: Duration = Duration::from_secs(2);
/// the bar in the game's window, in points
const BAR_WIDTH: f32 = 220.0;
const ORANGE: Color32 = Color32::from_rgb(255, 170, 70);
const RED: Color32 = Color32::from_rgb(255, 122, 112);
const GREEN: Color32 = Color32::from_rgb(107, 214, 138);

/// how the window is made (side_window.rs): title, size and least size in points
pub const WINDOW: (&str, (f64, f64), (f64, f64)) = ("Dragon Ball Fusions - Nintendo 3DS (experimental)", (580.0, 690.0), (400.0, 300.0));

#[derive(Default)]
pub struct Console {
    /// the window should show, or come to the front
    wanted: bool,
    /// it is there and not minimized
    seen: bool,
    /// there from Connect till Stop, or till the 3DS has answered
    sync: Option<ConsoleSync>,
    /// what it said last, kept when it has ended
    status: Status,
    /// what became of the save before the last install
    backup: Option<String>,
    /// something ended while the window was away, the bar stays till the player has seen it
    news: bool,
    /// the game build and the updater's version in the folder, and when it was looked at
    ready: (Option<String>, Option<String>),
    looked: Option<Instant>,
}

/// what the window asks of the program
#[derive(Default)]
pub struct Wanted {
    pub show_folder: Option<PathBuf>,
    /// the settings were changed
    pub save: bool,
}

/// the folder in the release for the console build
pub fn folder() -> Option<PathBuf> {
    release::root().map(|root| root.join("3ds"))
}

/// where the backups of the 3DS's save are
fn saves(data_dir: &Path) -> PathBuf {
    data_dir.join("save_backups").join("3ds")
}

/// for the screen without a running game, which has no menu: true when clicked
pub fn corner_button(ctx: &egui::Context) -> bool {
    folder().is_some()
        && egui::Area::new(egui::Id::new("3ds button"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-12.0, -12.0))
            .show(ctx, |ui| ui.button("Nintendo 3DS…").clicked())
            .inner
}

impl Console {
    pub fn open(&mut self) {
        self.wanted = true;
    }

    /// should the window open or come to the front now? Asked once
    pub fn is_wanted(&mut self) -> bool {
        std::mem::take(&mut self.wanted)
    }

    /// To be called all the time, also without the window: takes over what the search says; an answer from the 3DS ends it.
    /// seen: the window is there and not minimized
    pub fn follow(&mut self, seen: bool) {
        self.seen = seen;
        self.news &= !seen;
        let Some(sync) = &self.sync else { return };
        let now = sync.status();
        self.backup = sync.backup().or(self.backup.take());
        if now != Status::Off {
            // a question has to be seen
            self.wanted |= matches!(now, Status::Ready { .. }) && self.status != now && !seen;
            self.status = now;
        }
        if matches!(self.status, Status::Installed(_) | Status::UpToDate(_) | Status::OldUpdater(_) | Status::Refused(_) | Status::BackedUp(_)) {
            self.sync = None;
            self.news = !seen;
        }
    }

    /// the player closed the window: that ends a search that only looks, what is being sent goes on
    pub fn closed(&mut self) {
        if matches!(self.status, Status::Off | Status::NoBuild | Status::BadBuild(_) | Status::Looking(_) | Status::Ready { .. } | Status::Failed(_)) {
            self.stop();
        }
    }

    fn stop(&mut self) {
        self.sync = None;
        self.status = Status::Off;
    }

    fn start(&mut self, folder: &Path, address: &str, keep: u32, data_dir: &Path, purpose: Purpose) {
        (self.status, self.backup) = (Status::Off, None);
        let backups = Backups { folder: saves(data_dir), keep };
        self.sync = Some(ConsoleSync::start(folder.to_owned(), data_dir.join("console_pairs.txt"), address.trim().to_owned(), backups, purpose));
    }

    /// In the game's window: how far it is, while the window is minimized or closed. It is in a corner until the player drags it, the rest is in
    /// its hover text
    pub fn bar(&mut self, ctx: &egui::Context) {
        if self.seen || (self.sync.is_none() && !self.news) {
            return;
        }
        let corner = ctx.content_rect().right_bottom() - Vec2::new(12.0, 12.0);
        egui::Window::new("Nintendo 3DS progress").title_bar(false).resizable(false).pivot(Align2::RIGHT_BOTTOM).default_pos(corner).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let (part, words) = self.short_status();
                ui.add(egui::ProgressBar::new(part).desired_width(BAR_WIDTH).text(words)).on_hover_text(self.status.text());
                if ui.button("+").on_hover_text("Show the Nintendo 3DS window").clicked() {
                    self.wanted = true;
                }
                if self.sync.is_none() && ui.button("×").on_hover_text("Close").clicked() {
                    self.news = false;
                }
            });
        });
    }

    fn short_status(&self) -> (f32, String) {
        let words = match &self.status {
            Status::Working { step, done, total, .. } => {
                let doing = match step {
                    Step::Preparing => return (0.0, "Making room".into()), // there is nothing to count yet
                    Step::Checking => "Checking",
                    Step::Sending => "Sending",
                    Step::Copying => "Copying",
                    Step::Installing => "Installing",
                    Step::Reconnecting => "Connecting again",
                };
                return (*done as f32 / (*total).max(1) as f32, format!("{doing} {}", console_sync::progress_text(*done, *total)));
            }
            Status::Installed(_) | Status::UpToDate(_) | Status::OldUpdater(_) => return (1.0, "3DS is up to date".into()),
            Status::BackedUp(_) => return (1.0, "Backup finished".into()),
            Status::Refused(_) | Status::Failed(_) | Status::BadBuild(_) | Status::NoBuild => "It did not work",
            Status::Asking(_) | Status::Offering(_) | Status::AskingWithout => "Answer on the 3DS",
            Status::BackingUp => "Backing up the save",
            Status::Restarting(_) => "3DS starts again",
            Status::Ready { .. } => "Install it now?",
            Status::Off | Status::Looking(_) => "Looking for the 3DS",
        };
        (0.0, words.into())
    }

    /// what the window shows
    pub fn page(&mut self, ui: &mut egui::Ui, address: &mut String, keep: &mut u32, data_dir: Option<&Path>) -> Wanted {
        let mut wanted = Wanted::default();
        let Some(folder) = folder() else { return wanted };
        if self.looked.is_none_or(|looked| looked.elapsed() >= LOOK) {
            self.ready = console_sync::ready(&folder);
            self.looked = Some(Instant::now());
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                self.about(ui);
                ui.add_space(10.0);
                self.connection(ui, &folder, address, *keep, data_dir, &mut wanted);
                ui.add_space(10.0);
                self.backups(ui, &folder, address, keep, data_dir, &mut wanted);
                ui.add_space(8.0);
                ui.weak("Minimize this window while it works and only a progress bar stays, in a corner of the game.");
            });
        });
        wanted
    }

    fn about(&self, ui: &mut egui::Ui) {
        ui.heading("Nintendo 3DS (experimental)");
        ui.label(
            "Puts the game's build for the console on your own 3DS. The port sends it over your network, and the program DBFusions Updater \
             installs it there. It needs a 3DS with custom firmware (Luma3DS) and the American version of the game.",
        );
        ui.add_space(6.0);
        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0, ORANGE)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("This could damage the game or your save on the 3DS.").strong().color(ORANGE));
            ui.label(
                "It is experimental and has been tested on few systems. Your save is backed up before every install, on the 3DS and on this PC. \
                 For a save you can't lose, keep another copy somewhere else.",
            );
        });
    }

    fn connection(&mut self, ui: &mut egui::Ui, folder: &Path, address: &mut String, keep: u32, data_dir: Option<&Path>, wanted: &mut Wanted) {
        ui.strong("Install or update");
        ui.label("1. Open DBFusions Updater on the 3DS.\n2. Press Connect. The first time, press A on the 3DS when both show the same number.");
        ui.add_space(4.0);
        let (game, updater) = &self.ready;
        ui.label(match game {
            Some(name) => format!("Ready to send: {name}"),
            None => "There is no game build (.cia) in the folder 3ds, so only the updater and the backup work.".into(),
        });
        ui.label(match updater {
            Some(version) => format!("DBFusions Updater for the 3DS: version {version}"),
            None => "There is no DBFusions Updater (.cia) in the folder 3ds.".into(),
        });
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(address).hint_text("found by itself").desired_width(120.0);
            wanted.save |= ui.add_enabled(self.sync.is_none(), field).lost_focus();
            ui.label("Address of the 3DS").on_hover_text("Only needed when it isn't found by itself. The updater shows it on the 3DS.");
        });
        ui.horizontal(|ui| {
            let failed = matches!(self.status, Status::Failed(_));
            if self.sync.is_some() && !failed {
                if ui.button("Stop").clicked() {
                    self.stop();
                }
            } else {
                let button = egui::Button::new(if failed { "Try again" } else { "Connect" });
                let clicked = ui.add_enabled(is_usable(address) && data_dir.is_some(), button).on_disabled_hover_text("That is not an address.").clicked();
                if let (true, Some(data_dir)) = (clicked, data_dir) {
                    self.start(folder, address, keep, data_dir, Purpose::Install);
                    wanted.save = true;
                }
            }
            if ui.button("Open the folder 3ds").clicked() {
                wanted.show_folder = Some(folder.to_owned());
            }
        });
        self.what_happens(ui);
    }

    /// the status, its question and its bar
    fn what_happens(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        match &self.status {
            Status::Off if self.sync.is_some() => drop(ui.label("Looking for the 3DS…")),
            Status::Off => {}
            Status::Failed(_) | Status::Refused(_) | Status::BadBuild(_) => drop(ui.colored_label(RED, self.status.text())),
            Status::Installed(_) | Status::BackedUp(_) => drop(ui.colored_label(GREEN, self.status.text())),
            status => drop(ui.label(status.text())),
        }
        if let Some(backup) = &self.backup {
            ui.label(backup);
        }
        if matches!(self.status, Status::Ready { .. }) {
            ui.colored_label(ORANGE, "Installing could damage the game or your save. Do not switch the 3DS off meanwhile.");
            let (mut send, mut not_now) = (false, false);
            ui.horizontal(|ui| {
                send = ui.button("Install it").clicked();
                not_now = ui.button("Not now").clicked();
            });
            match &self.sync {
                Some(sync) if send => sync.send(),
                _ if not_now => self.stop(),
                _ => {}
            }
        }
        if let Status::Working { done, total, .. } = &self.status {
            ui.add(egui::ProgressBar::new(*done as f32 / (*total).max(1) as f32));
        }
    }

    fn backups(&mut self, ui: &mut egui::Ui, folder: &Path, address: &str, keep: &mut u32, data_dir: Option<&Path>, wanted: &mut Wanted) {
        ui.separator();
        ui.strong("Backups of the save on the 3DS");
        ui.label("One is made before every install. A save that hasn't changed isn't copied again. The oldest ones go first.");
        ui.horizontal(|ui| {
            ui.label("Backups to keep");
            let field = ui.add(egui::DragValue::new(keep).range(1..=MOST_KEPT));
            wanted.save |= field.drag_stopped() || field.lost_focus();
            ui.weak("on the 3DS and on this PC");
        });
        ui.horizontal(|ui| {
            let idle = self.sync.is_none() || matches!(self.status, Status::Failed(_));
            let button = egui::Button::new("Back up the 3DS save now");
            let clicked = ui.add_enabled(idle && is_usable(address) && data_dir.is_some(), button).on_hover_text("Open DBFusions Updater on the 3DS first. Nothing is installed.").clicked();
            let Some(data_dir) = data_dir else { return };
            if clicked {
                self.start(folder, address, *keep, data_dir, Purpose::BackUp);
                wanted.save = true;
            }
            if ui.button("Open the backups").clicked() {
                wanted.show_folder = Some(saves(data_dir));
            }
        });
        ui.weak("On the SD card they are in 3ds/DBFusionsUpdater/saves. A save manager such as Checkpoint can put one back.");
    }
}

fn is_usable(address: &str) -> bool {
    let address = address.trim();
    address.is_empty() || address.parse::<std::net::Ipv4Addr>().is_ok()
}

//! makes the photos of the poses and bodies for the mod loader's lists: the game program runs hidden for some seconds, w/ no window,
//! sound or save, till each photo is taken (loader/pictures.rs asks for them, mods/character_pictures takes them).
//! Taking them only while the player plays needs minutes, the lists stayed almost empty (user 2026-12-21)
//! the mod loader starts it: <game> --take-pictures --data <the player's data folder> <rom>
//! fix_zakuro.py puts this file into the port's copy of Zakuro

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use zakuro_core::mods::packages::character_editor::{reference_pictures, PICTURES_FOLDER};
use zakuro_core::services::hid::{InputState, PadState};
use zakuro_core::{FrameOutcome, System};

pub const OPTION: &str = "--take-pictures";
/// in the system's folder for temporary files; only one maker runs at a time, so it can always start by emptying it
const WORK: &str = "dbfusions_pictures";
const LOCK: &str = "dbfusions_pictures.lock";
/// a photo: 96x160 pixels, RGBA (PHOTO in loader/pictures.rs)
const PHOTO_BYTES: u64 = 96 * 160 * 4;
/// it gives up then, the next start of the loader tries the rest
const MOST_FRAMES: u64 = 60_000;
const MOST_TIME: Duration = Duration::from_secs(300);
/// frames between two looks for new photos
const LOOK: u64 = 30;
/// no button is pressed for so long after a photo (one takes about 210 frames): the title and its menus take photos, the field that
/// comes after them doesn't, so the game is left where it is as long as photos come (2026-12-21: 16 of 119 without this)
const STAY: u64 = 900;

/// the photos that a data folder doesn't have yet
fn missing(data_dir: &Path) -> Vec<String> {
    let folder = data_dir.join(PICTURES_FOLDER);
    let is_missing = |name: &String| !folder.join(format!("{name}.rgba")).is_file();
    reference_pictures().into_iter().map(|(name, _)| name).filter(is_missing).collect()
}

/// for the loader: starts the hidden game when photos are missing
pub fn start(game: &Path, data_dir: &Path, rom: &Path) {
    if missing(data_dir).is_empty() {
        return;
    }
    let mut command = std::process::Command::new(game);
    if let Some(folder) = game.parent().filter(|folder| !folder.as_os_str().is_empty()) {
        command.current_dir(folder);
    }
    command.arg(OPTION).arg("--data").arg(data_dir).arg(rom);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000; // winbase.h
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    match command.spawn() {
        // waited for so it leaves nothing behind when it ends
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => log::warn!("the pictures of the poses can't be made, {}: {error}", game.display()),
    }
}

/// a run of the game that only takes photos
pub struct PhotoMaker {
    /// the player's folder of photos
    pictures: PathBuf,
    /// the data folder of this run, so the player's save, mods and locks are left alone
    work: PathBuf,
    missing: Vec<String>,
    _lock: File,
}

impl PhotoMaker {
    /// None: there is nothing to do, or another one is at it
    pub fn new(data_dir: &Path) -> Option<PhotoMaker> {
        let missing = missing(data_dir);
        if missing.is_empty() {
            return None;
        }
        let temporary = std::env::temp_dir();
        let lock = OpenOptions::new().create(true).truncate(false).write(true).open(temporary.join(LOCK)).ok()?;
        lock.try_lock().ok()?;
        let maker = PhotoMaker { pictures: data_dir.join(PICTURES_FOLDER), work: temporary.join(WORK), missing, _lock: lock };
        let _ = std::fs::remove_dir_all(&maker.work);
        maker.prepare().inspect_err(|error| log::warn!("pictures: {error}")).ok()?;
        Some(maker)
    }

    /// the game's code skips a photo that is there, so those the player has get an empty file in the work folder
    fn prepare(&self) -> std::io::Result<()> {
        let own = self.work.join(PICTURES_FOLDER);
        std::fs::create_dir_all(&own)?;
        std::fs::create_dir_all(&self.pictures)?;
        for (name, _) in reference_pictures() {
            if !self.missing.contains(&name) {
                std::fs::write(own.join(format!("{name}.rgba")), [])?;
            }
        }
        Ok(())
    }

    /// the data folder the game is to run with
    pub fn data_dir(&self) -> &Path {
        &self.work
    }

    /// presses buttons till the game is at a screen where photos get taken, then waits there
    pub fn run(&mut self, system: &mut System) {
        let start = Instant::now();
        let mut frames = 0;
        let mut stay_until = 0;
        for frame in 0..MOST_FRAMES {
            system.set_input(if frame < stay_until { InputState::default() } else { pressed(frame) });
            if system.run_frame() != FrameOutcome::Completed {
                break;
            }
            frames = frame + 1;
            drop(system.take_audio()); // nobody hears it, but it would pile up
            if let Some(last) = system.keyboard_request().map(|request| request.buttons.len().saturating_sub(1)) {
                system.answer_keyboard("Tekka", last);
            }
            if frame % LOOK == 0 {
                let before = self.missing.len();
                self.hand_over();
                if self.missing.len() < before {
                    stay_until = frame + STAY;
                }
                if self.missing.is_empty() || start.elapsed() > MOST_TIME {
                    break;
                }
            }
        }
        self.hand_over();
        println!("{} pictures missing after {frames} frames in {:.1?}", self.missing.len(), start.elapsed());
    }

    /// copies the finished photos to the player's folder: under another name first, the loader may be reading there
    fn hand_over(&mut self) {
        let (own, pictures) = (self.work.join(PICTURES_FOLDER), &self.pictures);
        self.missing.retain(|name| {
            let file = own.join(format!("{name}.rgba"));
            if !std::fs::metadata(&file).is_ok_and(|about| about.len() == PHOTO_BYTES) {
                return true;
            }
            let unfinished = pictures.join(format!("{name}.made"));
            let moved = std::fs::copy(&file, &unfinished).and_then(|_| std::fs::rename(&unfinished, pictures.join(format!("{name}.rgba"))));
            moved.is_err()
        });
    }
}

impl Drop for PhotoMaker {
    fn drop(&mut self) {
        // what the system still has open stays till the next run
        let _ = std::fs::remove_dir_all(&self.work);
    }
}

/// one button after the other, 4 frames of every 40, and a touch that wanders over the lower screen for what only wants a touch
fn pressed(frame: u64) -> InputState {
    const EVERY: u64 = 40;
    const HELD: u64 = 4;
    const BUTTONS: [PadState; 8] =
        [PadState::A, PadState::B, PadState::START, PadState::SELECT, PadState::X, PadState::Y, PadState::UP, PadState::DOWN];
    if frame % EVERY >= HELD {
        return InputState::default();
    }
    let turn = frame / EVERY;
    let touch = (40 + (turn % 5) as u16 * 60, 30 + (turn / 5 % 6) as u16 * 35);
    InputState { buttons: BUTTONS[turn as usize % BUTTONS.len()], touch: Some(touch), ..InputState::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_photos_are_handed_over() {
        let data = std::env::temp_dir().join(format!("zakuro-photos-{}", std::process::id()));
        std::fs::create_dir_all(data.join(PICTURES_FOLDER)).unwrap();
        std::fs::write(data.join(PICTURES_FOLDER).join("idle_00.rgba"), [1]).unwrap();
        let all = reference_pictures().len();
        assert_eq!(missing(&data).len(), all - 1);
        let mut maker = PhotoMaker::new(&data).unwrap();
        assert!(PhotoMaker::new(&data).is_none(), "one at a time");
        let own = maker.data_dir().join(PICTURES_FOLDER);
        assert!(own.join("idle_00.rgba").is_file());
        std::fs::write(own.join("idle_01.rgba"), vec![0; PHOTO_BYTES as usize]).unwrap();
        std::fs::write(own.join("idle_02.rgba"), [0]).unwrap();
        maker.hand_over();
        assert_eq!(maker.missing.len(), all - 2);
        assert_eq!(std::fs::read(data.join(PICTURES_FOLDER).join("idle_00.rgba")).unwrap(), [1]);
        assert_eq!(missing(&data).len(), all - 2);
        let work = maker.data_dir().to_path_buf();
        drop(maker);
        assert!(!work.exists());
        std::fs::remove_dir_all(&data).unwrap();
    }
}

//! StreetPass w/o anyone doing anything: leaves the game's newest pass at the relay (relay/) and fetches passes of others, a few at a time
//! mods/street_pass is the game's side, it writes and reads the files in the folder; what each is for stands there and in its README.md
//! put into Zakuro by fix_zakuro.py

use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::mods::packages::features::set_variable;
use crate::online;
use crate::wire::{Pass, MOST_MARKS};

/// a pass of this game, its only size (0x5065C0 in v2.2.0)
const PASS_SIZE: usize = 0x408;
/// the game reads five at once and keeps five
const MOST_WAITING: usize = 5;
/// how often the folder is looked at for a new pass of the player, the game writes one after a save
const LOOK: Duration = Duration::from_secs(20);
/// how often others' passes are asked for while nothing new is there to send
const FETCH: Duration = Duration::from_secs(60 * 60);
/// after an error, so that a relay that is off isn't asked all the time
const RETRY: Duration = Duration::from_secs(5 * 60);
/// the mods read this one
const FOLDER: &str = "FUSIONS_STREETPASS";

/// runs until dropped
pub struct StreetPass {
    _stop: Sender<()>,
}

impl StreetPass {
    /// before the game starts; data: the program's data folder, address: the relay. The game keeps the folder it saw first
    pub fn start(data: &Path, address: &str) -> std::io::Result<StreetPass> {
        let folder = data.join("streetpass").join(format!("{:016X}", crate::version::game()));
        std::fs::create_dir_all(folder.join("in"))?;
        set_variable(FOLDER, &folder.to_string_lossy());
        let mailbox = Mailbox { folder, address: address.to_owned(), game: online::game_key(), sent: None };
        let (stop, stopped) = channel::<()>();
        std::thread::Builder::new().name("street pass".into()).spawn(move || mailbox.run(|time| {
            // the sender only ever goes away
            matches!(stopped.recv_timeout(time), Err(RecvTimeoutError::Timeout))
        }))?;
        Ok(StreetPass { _stop: stop })
    }

    /// not wanted: the game finds no StreetPass, like on a console without it
    pub fn none() {
        set_variable(FOLDER, "");
    }
}

struct Mailbox {
    folder: PathBuf,
    address: String,
    game: String,
    /// the own pass the relay has from this run
    sent: Option<Vec<u8>>,
}

impl Mailbox {
    fn run(mut self, wait: impl Fn(Duration) -> bool) {
        let mut next_fetch = Instant::now();
        let mut said = String::new();
        loop {
            let own = std::fs::read(self.folder.join("own.pass")).ok().filter(|pass| pass.len() == PASS_SIZE);
            let news = own.is_some() && own != self.sent;
            let mut pause = LOOK;
            let result = if self.folder.join("off").exists() {
                self.forget()
            } else if news || Instant::now() >= next_fetch {
                next_fetch = Instant::now() + FETCH;
                self.swap(own.filter(|_| news))
            } else {
                Ok(())
            };
            if let Err(error) = result {
                // once each, not every five minutes
                if error != said {
                    log::info!("StreetPass: {error}");
                    said = error;
                }
                next_fetch = Instant::now();
                pause = RETRY;
            }
            if !wait(pause) {
                return;
            }
        }
    }

    /// leaves the newest pass and takes some of others
    fn swap(&mut self, newest: Option<Vec<u8>>) -> Result<(), String> {
        let player = self.player()?;
        let mut had = self.had();
        let recent = had[had.len().saturating_sub(MOST_MARKS)..].to_vec();
        if newest.is_some() {
            // before it goes, so that switching StreetPass off always takes it back
            self.write("sent", &[])?;
        }
        let passes = online::passes(&self.address, &self.game, player, newest.clone(), recent)?;
        if newest.is_some() {
            self.sent = newest;
        }
        let taken = self.keep(passes)?;
        if !taken.is_empty() {
            log::info!("StreetPass: met {} players", taken.len());
            had.extend(taken);
            let start = had.len().saturating_sub(MOST_MARKS);
            self.write("had", &had[start..].iter().flat_map(|mark| mark.to_le_bytes()).collect::<Vec<u8>>())?;
        }
        Ok(())
    }

    /// puts them where the game looks, as many as there is room for, and tells which
    fn keep(&self, passes: Vec<Pass>) -> Result<Vec<u64>, String> {
        let path = |number: usize| format!("in/{number}.pass");
        let mut free = (0..MOST_WAITING).filter(|&number| !self.folder.join(path(number)).exists());
        let mut taken = Vec::new();
        for pass in passes {
            // of another size: marked as had, so the relay doesn't offer it again. The rest is checked by the mod, which has the game's tables
            if pass.message.len() == PASS_SIZE {
                let Some(number) = free.next() else { break };
                self.write(&path(number), &pass.message)?;
            }
            taken.push(pass.mark);
        }
        Ok(taken)
    }

    /// StreetPass was switched off in the game: the relay deletes the pass it has
    fn forget(&mut self) -> Result<(), String> {
        let sent = self.folder.join("sent");
        if sent.exists() {
            online::forget_pass(&self.address, &self.game, self.player()?)?;
            std::fs::remove_file(sent).map_err(|error| error.to_string())?;
        }
        self.sent = None;
        Ok(())
    }

    /// the player's own secret at the relay, only good for replacing and deleting their pass
    fn player(&self) -> Result<[u8; 16], String> {
        if let Some(player) = std::fs::read(self.folder.join("player")).ok().and_then(|bytes| bytes.try_into().ok()) {
            return Ok(player);
        }
        // each RandomState has 128 bits of its own, seeded by the system
        let part = || RandomState::new().build_hasher().finish().to_le_bytes();
        let player: [u8; 16] = [part(), part()].concat().try_into().unwrap_or_default();
        self.write("player", &player)?;
        Ok(player)
    }

    fn had(&self) -> Vec<u64> {
        let bytes = std::fs::read(self.folder.join("had")).unwrap_or_default();
        bytes.chunks_exact(8).map(|mark| u64::from_le_bytes(mark.try_into().unwrap_or_default())).collect()
    }

    /// whole or not at all: the game may look at any time
    fn write(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.folder.join(name);
        let unfinished = path.with_extension("new");
        std::fs::write(&unfinished, bytes).and_then(|()| std::fs::rename(&unfinished, &path)).map_err(|error| format!("{}: {error}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mailbox(name: &str) -> Mailbox {
        let folder = std::env::temp_dir().join(format!("fusions_street_pass_{name}_{}", std::process::id()));
        std::fs::create_dir_all(folder.join("in")).unwrap();
        Mailbox { folder, address: String::new(), game: String::new(), sent: None }
    }

    #[test]
    fn five_wait_at_most_and_only_of_the_right_size() {
        let mailbox = mailbox("keep");
        let pass = |mark: u64, size: usize| Pass { mark, message: vec![mark as u8; size] };
        assert_eq!(mailbox.keep(vec![pass(1, PASS_SIZE), pass(2, 7), pass(3, PASS_SIZE)]).unwrap(), [1, 2, 3]);
        assert_eq!(std::fs::read(mailbox.folder.join("in/1.pass")).unwrap()[0], 3);
        // the game read the first one
        std::fs::remove_file(mailbox.folder.join("in/0.pass")).unwrap();
        assert_eq!(mailbox.keep((4..12).map(|mark| pass(mark, PASS_SIZE)).collect()).unwrap(), [4, 5, 6, 7]);
        assert_eq!(std::fs::read_dir(mailbox.folder.join("in")).unwrap().count(), MOST_WAITING);
        std::fs::remove_dir_all(&mailbox.folder).unwrap();
    }

    #[test]
    fn a_player_keeps_their_secret() {
        let mailbox = mailbox("player");
        let player = mailbox.player().unwrap();
        assert_ne!(player, [0; 16]);
        assert_ne!(player[..8], player[8..]);
        assert_eq!(player, mailbox.player().unwrap());
        std::fs::remove_dir_all(&mailbox.folder).unwrap();
    }
}

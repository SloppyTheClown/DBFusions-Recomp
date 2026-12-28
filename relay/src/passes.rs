//! the newest StreetPass message of each player, one file each: <folder>/<game>/<player, hashed>.pass
//! The relay doesn't look into them: whoever gets one checks it b4 the game sees it (runtime/street_pass.rs)

use std::collections::HashSet;
use std::io::Result;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sha1::{Digest, Sha1};

use crate::wire::{Pass, LARGEST_PASS, PASSES_AT_ONCE};

/// a player who hasn't been here for so long isn't met any more
const KEPT: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// players of one game. The one who hasn't come for the longest time goes first
const MOST_PLAYERS: usize = 5000;

struct Kept {
    path: PathBuf,
    when: SystemTime,
    pass: Pass,
}

pub struct Passes {
    folder: PathBuf,
    /// by the game
    games: Vec<(String, Vec<Kept>)>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn mark(message: &[u8]) -> u64 {
    u64::from_le_bytes(Sha1::digest(message)[..8].try_into().unwrap())
}

/// a game's name becomes a folder's: only letters, digits, - . _ and not a dot first
pub fn good_game(game: &str) -> bool {
    let good = |letter: u8| letter.is_ascii_alphanumeric() || b"-._".contains(&letter);
    (1..=64).contains(&game.len()) && !game.starts_with('.') && game.bytes().all(good)
}

impl Passes {
    pub fn open(folder: &Path) -> Result<Passes> {
        std::fs::create_dir_all(folder)?;
        let mut games = Vec::new();
        for game in std::fs::read_dir(folder)? {
            let game = game?;
            let name = game.file_name().to_string_lossy().into_owned();
            if !game.file_type()?.is_dir() || !good_game(&name) {
                continue;
            }
            let mut kept = Vec::new();
            for file in std::fs::read_dir(game.path())? {
                let file = file?;
                let about = file.metadata()?;
                if file.path().extension().is_some_and(|extension| extension == "pass") && about.len() <= LARGEST_PASS as u64 {
                    let message = std::fs::read(file.path())?;
                    kept.push(Kept { path: file.path(), when: about.modified()?, pass: Pass { mark: mark(&message), message } });
                }
            }
            games.push((name, kept));
        }
        Ok(Passes { folder: folder.to_owned(), games })
    }

    pub fn count(&self) -> usize {
        self.games.iter().map(|(_, kept)| kept.len()).sum()
    }

    /// the file tells nothing of the player's secret
    fn path(&self, game: &str, player: &[u8; 16]) -> PathBuf {
        self.folder.join(game).join(format!("{}.pass", hex(&Sha1::digest(player))))
    }

    pub fn forget(&mut self, game: &str, player: &[u8; 16]) -> Result<()> {
        let path = self.path(game, player);
        if let Some((_, kept)) = self.games.iter_mut().find(|(known, _)| known == game) {
            kept.retain(|kept| kept.path != path);
        }
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// keeps newest and gives some of others the player hasn't had, picked with random numbers
    pub fn exchange(
        &mut self,
        game: &str,
        player: &[u8; 16],
        newest: Option<Vec<u8>>,
        had: &[u64],
        now: SystemTime,
        random: &mut dyn FnMut(usize) -> usize,
    ) -> Result<Vec<Pass>> {
        let path = self.path(game, player);
        let index = self.games.iter().position(|(known, _)| known == game).unwrap_or_else(|| {
            self.games.push((game.to_owned(), Vec::new()));
            self.games.len() - 1
        });
        let kept = &mut self.games[index].1;
        let too_old = |kept: &Kept| now.duration_since(kept.when).is_ok_and(|age| age > KEPT);
        for old in kept.iter().filter(|kept| too_old(kept)) {
            let _ = std::fs::remove_file(&old.path);
        }
        kept.retain(|kept| !too_old(kept));
        if let Some(message) = newest {
            std::fs::create_dir_all(self.folder.join(game))?;
            // thru a second file: a crash leaves the old one
            let temporary = path.with_extension("new");
            std::fs::write(&temporary, &message)?;
            std::fs::rename(&temporary, &path)?;
            kept.retain(|kept| kept.path != path);
            kept.push(Kept { path: path.clone(), when: now, pass: Pass { mark: mark(&message), message } });
            if kept.len() > MOST_PLAYERS {
                let oldest = (0..kept.len()).min_by_key(|&index| kept[index].when).unwrap();
                let _ = std::fs::remove_file(&kept.remove(oldest).path);
            }
        }
        let had: HashSet<u64> = had.iter().copied().collect();
        let mut new: Vec<&Pass> = kept.iter().filter(|kept| kept.path != path && !had.contains(&kept.pass.mark)).map(|kept| &kept.pass).collect();
        let mut taken = Vec::new();
        while taken.len() < PASSES_AT_ONCE && !new.is_empty() {
            taken.push(new.swap_remove(random(new.len())).clone());
        }
        Ok(taken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_get_passes_of_others_once() {
        let folder = std::env::temp_dir().join(format!("fusions_relay_passes_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let now = SystemTime::now();
        let mut first = |_| 0;
        let mut passes = Passes::open(&folder).unwrap();
        let mut give = |passes: &mut Passes, player: u8, message: Option<&[u8]>, had: &[u64], now| {
            passes.exchange("a-1", &[player; 16], message.map(<[u8]>::to_vec), had, now, &mut first).unwrap()
        };
        assert!(give(&mut passes, 1, Some(b"one"), &[], now).is_empty(), "nobody else, and never the own one");
        let got = give(&mut passes, 2, Some(b"two"), &[], now);
        assert_eq!(got.iter().map(|pass| &pass.message[..]).collect::<Vec<_>>(), [b"one"]);
        assert!(give(&mut passes, 2, None, &[got[0].mark], now).is_empty());
        // a newer one of the same player is a new meeting, the old one is gone
        give(&mut passes, 1, Some(b"new"), &[], now);
        assert_eq!(give(&mut passes, 2, None, &[got[0].mark], now)[0].message, b"new");
        // another game's players don't meet
        assert!(passes.exchange("b-1", &[3; 16], None, &[], now, &mut |_| 0).unwrap().is_empty());

        let mut again = Passes::open(&folder).unwrap();
        assert_eq!(again.count(), 2);
        again.forget("a-1", &[1; 16]).unwrap();
        assert_eq!(Passes::open(&folder).unwrap().count(), 1);
        assert!(give(&mut again, 3, None, &[], now + KEPT * 2).is_empty(), "too old");
        assert_eq!(Passes::open(&folder).unwrap().count(), 0);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_game_is_no_path() {
        assert!(good_game("00040000001AA900-2.2.0"));
        for bad in ["", "..", "a/b", "a\\b", ".x", "C:"] {
            assert!(!good_game(bad), "{bad}");
        }
    }
}

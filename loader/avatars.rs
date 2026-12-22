//! puts a .avt file, a created character as the save editors export it, into the save
//! character.jprm has three of them (ex_save.rs, CREATED): the player, the result of the free fusion, and a default one
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::ops::Range;
use std::path::Path;

use super::{copy_save, session, game};
use crate::ex_save::{created_characters, put_created_characters, write_through, CREATED_SIZE};

pub const AVATAR_SIZE: usize = CREATED_SIZE;
const PLAYER: usize = 0;
const FREE_FUSION: usize = 1;
/// the two it was fused from, two ids of four bytes, FFFFFFFF for none (a hero in their EX fusion has only the second)
const PARENTS: Range<usize> = 4..12;
/// three times 0x54 bytes: what it looks like
const LOOKS: Range<usize> = 0x110..0x20C;

/// w/ both parents it is the result of a free fusion, else somebody's player character
fn is_fusion(avatar: &[u8]) -> bool {
    avatar[PARENTS].chunks(4).all(|parent| parent != [0xFF; 4])
}

/// what it would change, for the button
pub fn replaces(avatar: &[u8]) -> &'static str {
    if avatar.len() == AVATAR_SIZE && is_fusion(avatar) {
        "your free fusion"
    } else {
        "the look of your own character"
    }
}

/// a fusion takes the place of the save's free fusion; of a player character only the look is used, so that name, level and
/// skills stay. The game must not run, it would write its own over it
pub fn put(data_dir: &Path, name: &str, avatar: &[u8]) -> Result<String, String> {
    if avatar.len() != AVATAR_SIZE {
        return Err(format!("{name} is not an avatar, it has {} bytes", avatar.len()));
    }
    if session::in_use(data_dir).is_some() {
        return Err("close the game first, it would write its own save over it".into());
    }
    let path = data_dir.join(format!("user/savedata/{:016X}/character.jprm", game()));
    let file = std::fs::read(&path).map_err(|_| "there is no save yet, save once in the game first".to_string())?;
    let mut records = created_characters(&file)?;
    let record = |number: usize| number * CREATED_SIZE..(number + 1) * CREATED_SIZE;
    let done = if is_fusion(avatar) {
        let place = &mut records[record(FREE_FUSION)];
        if !is_fusion(place) {
            return Err("this save has no free fusion yet. Make one in the game and save, the avatar then takes its place".into());
        }
        place.copy_from_slice(avatar);
        format!("{name} is your free fusion now.")
    } else {
        records[record(PLAYER)][LOOKS].copy_from_slice(&avatar[LOOKS]);
        format!("Your character looks like {name} now.")
    };
    let changed = put_created_characters(&file, &records)?;
    let copy = copy_save(data_dir).map_err(|error| format!("the save can't be copied first: {error}"))?;
    write_through(&path, &changed).map_err(|error| format!("{}: {error}", path.display()))?;
    let folder = copy.and_then(|folder| Some(folder.file_name()?.to_string_lossy().into_owned())).unwrap_or_default();
    Ok(format!("{done} The save as it was is in save_backups, {folder}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KF: [u8; 8] = [0x30, 0x38, 0, 0, 0x40, 0x37, 0, 0];
    const NONE: [u8; 8] = [0xFF; 8];

    fn avatar(parents: [u8; 8], fill: u8) -> Vec<u8> {
        let mut avatar = vec![fill; AVATAR_SIZE];
        avatar[PARENTS].copy_from_slice(&parents);
        avatar
    }

    #[test]
    fn puts_avatars_into_a_save() {
        let data = std::env::temp_dir().join(format!("zakuro-avatars-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        assert!(put(&data, "x", &[0; 10]).unwrap_err().contains("not an avatar"));
        assert!(put(&data, "x", &avatar(NONE, 1)).unwrap_err().contains("no save yet"));
        let save = data.join(format!("user/savedata/{:016X}", game()));
        std::fs::create_dir_all(&save).unwrap();
        let write = |records: &[u8]| std::fs::write(save.join("character.jprm"), crate::ex_save::test_character_file(records)).unwrap();
        let read = || created_characters(&std::fs::read(save.join("character.jprm")).unwrap()).unwrap();
        write(&[avatar(NONE, 1), avatar(NONE, 2), avatar(NONE, 3)].concat());
        assert!(put(&data, "Gogito", &avatar(KF, 9)).unwrap_err().contains("no free fusion"));
        assert!(!data.join("save_backups").exists());

        write(&[avatar(NONE, 1), avatar(KF, 2), avatar(NONE, 3)].concat());
        assert!(put(&data, "Gogito", &avatar(KF, 9)).unwrap().contains("free fusion"));
        assert_eq!(read(), [avatar(NONE, 1), avatar(KF, 9), avatar(NONE, 3)].concat());
        put(&data, "Goku", &avatar(NONE, 7)).unwrap();
        let mut player = avatar(NONE, 1);
        player[LOOKS].fill(7);
        assert_eq!(read(), [player, avatar(KF, 9), avatar(NONE, 3)].concat());
        assert!(data.join("save_backups").is_dir());
        std::fs::remove_dir_all(&data).unwrap();
    }
}

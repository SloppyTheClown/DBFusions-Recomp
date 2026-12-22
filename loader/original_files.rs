//! the files the American version censored, read at each start from the Japanese game when that lies beside the American
//! one (roms\ of the release, user 2026-12-21). mods/uncensored/uncensored.c asks for them under original/, and is where
//! the list comes from. The mod package that mods/uncensored/package.py makes holds the same files and goes before these

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use zakuro_fs::cpk_layer::CpkFile;
use zakuro_fs::{Title, Update};

use super::Made;

/// the mod itself, put here by fix_zakuro.py
const MOD_SOURCE: &str = include_str!("uncensored.c");
/// Dragon Ball Fusions (Japan), CTR-P-BDLJ, and its update
const JAPANESE_GAME: u64 = 0x0004_0000_0019_6D00;
const JAPANESE_UPDATE: u64 = 0x0004_000E_0019_6D00;

/// (the folder the mod looks in, the files), as its source has them
fn wanted() -> Option<(&'static str, Vec<&'static str>)> {
    let folder = MOD_SOURCE.split_once("#define PACKAGE_FOLDER \"")?.1.split('"').next()?;
    let list = MOD_SOURCE.split_once("packaged_files[] = {")?.1.split_once("};")?.0;
    let files = list.lines().filter_map(|line| line.trim().strip_prefix('"')?.split('"').next()).collect();
    Some((folder, files))
}

/// where the files are from, for the settings window
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Originals {
    /// a mod package brought them
    Package,
    /// there's no Japanese game that can be used
    Missing,
    /// so many of so many are from the Japanese game
    Japanese(usize, usize),
}

impl std::fmt::Display for Originals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Originals::Package => write!(f, "all here, from a mod package."),
            Originals::Missing => write!(f, "not here. The swords are uncensored without them, but the sounds of three sword scenes and some \
                signs and pictures are only in the Japanese game. Put it and its update v2.2.0 in the roms folder too."),
            Originals::Japanese(found, all) if found == all => write!(f, "all here, from the Japanese game."),
            Originals::Japanese(found, all) => write!(f, "{found} of {all} are here, from the Japanese game. The others are in its update \
                v2.2.0, put that in the roms folder too."),
        }
    }
}

static STATE: RwLock<Option<Originals>> = RwLock::new(None);

/// None before a game that needs them was started
pub fn state() -> Option<Originals> {
    *STATE.read().unwrap_or_else(PoisonError::into_inner)
}

/// the ids in a file's header, w/o loading it: a .3ds or .cci has NCSD at 0x100 and its id at 0x108, a .cxi has NCCH
/// there and its id at 0x118
fn is_japanese_game(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0; 0x120];
    let read = std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut head));
    let id_at = match &head[0x100..0x104] {
        b"NCSD" => 0x108,
        b"NCCH" => 0x118,
        _ => return false,
    };
    read.is_ok() && head[id_at..id_at + 8] == JAPANESE_GAME.to_le_bytes()
}

/// the files for the mod, from the Japanese game in the folder of the game at rom; none when there is no such game or
/// a mod package has brought them (packaged)
pub fn beside(rom: &Path, packaged: &[CpkFile]) -> Vec<CpkFile> {
    let (files, state) = find(rom, packaged);
    *STATE.write().unwrap_or_else(PoisonError::into_inner) = Some(state);
    files
}

fn find(rom: &Path, packaged: &[CpkFile]) -> (Vec<CpkFile>, Originals) {
    let Some((folder, names)) = wanted() else {
        log::error!("mods: the list of censored files isn't in uncensored.c any more");
        return (Vec::new(), Originals::Missing);
    };
    let is_packaged = |file: &CpkFile| file.path.get(..folder.len()).is_some_and(|start| start.eq_ignore_ascii_case(folder));
    if packaged.iter().any(is_packaged) {
        return (Vec::new(), Originals::Package);
    }
    let folder_of_rom = rom.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut paths: Vec<PathBuf> = std::fs::read_dir(folder_of_rom).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    paths.sort();
    let with_ending = |ending: &'static str| {
        paths.iter().filter(move |path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case(ending)))
    };
    let games = ["3ds", "cci", "cxi"].into_iter().flat_map(with_ending).filter(|path| is_japanese_game(path));
    // of several copies the first that can be read and isn't encrypted
    let usable = games.filter_map(|path| match Title::load(path) {
        Ok(game) => Some((path, game)),
        Err(error) => {
            log::warn!("mods: the Japanese game {} can't be read: {error}", path.display());
            None
        }
    });
    let Some((game_path, game)) = usable.into_iter().next() else {
        return (Vec::new(), Originals::Missing);
    };
    let update = with_ending("cia").filter_map(|path| Update::load(path).ok()).filter(|update| update.title_id == JAPANESE_UPDATE)
        .max_by_key(|update| update.version);
    // no mods for the Japanese game: a folder that can't exist
    let no_mods = game_path.join("none");
    let titles = [update.as_ref().map(|update| &update.title), Some(&game)];
    let mut files = Vec::new();
    for name in &names {
        // the update's files go before the game's
        let content = titles.iter().flatten().find_map(|title| title.cpk_file(&no_mods, name).ok().flatten());
        match content {
            Some(content) => files.push(CpkFile { path: format!("{folder}{name}"), add: true, data: Arc::new(Made(content)) }),
            None => log::warn!("mods: the Japanese game has no {name}"),
        }
    }
    log::info!("mods: {} of {} uncensored files are from {}{}", files.len(), names.len(), game_path.display(),
        if update.is_some() { " and its update" } else { ", without its update" });
    let state = if files.is_empty() { Originals::Missing } else { Originals::Japanese(files.len(), names.len()) };
    (files, state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read_from_the_mods_source() {
        let (folder, files) = wanted().unwrap();
        assert_eq!(folder, "original/");
        assert_eq!(files.len(), 13);
        assert!(files.contains(&"sound/spc/spc_at_0020.acb") && files.contains(&"ui/picture/stage_back_stgbb.jtex"));
    }

    #[test]
    fn a_folder_without_the_japanese_game_gives_nothing() {
        let dir = std::env::temp_dir().join(format!("dbf_original_files_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut american = vec![0; 0x200];
        american[0x100..0x104].copy_from_slice(b"NCSD");
        american[0x108..0x110].copy_from_slice(&0x0004_0000_001A_A900u64.to_le_bytes());
        std::fs::write(dir.join("game.3ds"), &american).unwrap();
        assert!(!is_japanese_game(&dir.join("game.3ds")));
        assert!(beside(&dir.join("game.3ds"), &[]).is_empty());
        american[0x108..0x110].copy_from_slice(&JAPANESE_GAME.to_le_bytes());
        std::fs::write(dir.join("other.3ds"), &american).unwrap();
        assert!(is_japanese_game(&dir.join("other.3ds")));
        assert!(beside(&dir.join("game.3ds"), &[]).is_empty()); // not a whole game: a warning, no more
        assert_eq!(state(), Some(Originals::Missing));
        let mut plain = vec![0; 0x200];
        plain[0x100..0x104].copy_from_slice(b"NCCH");
        plain[0x118..0x120].copy_from_slice(&JAPANESE_GAME.to_le_bytes());
        std::fs::write(dir.join("other.cxi"), &plain).unwrap();
        assert!(is_japanese_game(&dir.join("other.cxi")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// against the package package.py made: DBF_ROMS=<folder with both games> DBF_PACKAGE=<Uncensored_content zip>
    #[test]
    fn the_real_games_give_what_the_package_has() {
        use std::io::Read;
        let (Ok(roms), Ok(package)) = (std::env::var("DBF_ROMS"), std::env::var("DBF_PACKAGE")) else { return };
        let started = std::time::Instant::now();
        let files = beside(&Path::new(&roms).join("any.3ds"), &[]);
        println!("read in {:?}", started.elapsed());
        assert_eq!(files.len(), 13);
        let mut zip = zip::ZipArchive::new(std::fs::File::open(package).unwrap()).unwrap();
        for file in files {
            // the package's mod.json maps files/ to original/
            let own = file.path.strip_prefix("original/").unwrap();
            let index = (0..zip.len()).find(|&index| zip.by_index(index).unwrap().name().unwrap().ends_with(own));
            let index = index.unwrap_or_else(|| panic!("no {}", file.path));
            let (mut expected, mut found) = (Vec::new(), vec![0; file.data.size() as usize]);
            zip.by_index(index).unwrap().read_to_end(&mut expected).unwrap();
            file.data.read(0, &mut found);
            assert!(expected == found, "{} differs", file.path);
        }
    }
}

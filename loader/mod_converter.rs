//! turns a mod as it is downloaded (a folder, zip, rar or 7z) into a mod package: the port of `convert` and `pack` in modkit/modpack.py
//! the mod loader's window asks what it needs to know (versions, parts the game lacks), then converts; nothing here writes outside `out`
//! errors are sentences for the person using the window, not for a programmer
//! put into Zakuro by fix_zakuro.py as a module of packages.rs (`super::` is packages.rs)

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;

use super::avatars::AVATAR_SIZE;
use super::character_editor::GameData;
use super::character_names::{self, Character};
use super::model_repair::{self, Problem};
use super::parts::{part_id, part_name, Kind, LOOK_SIZE, PART_FIELDS};
use super::{characters, jarc, parts, textures, MAX_FILE};

/// the CPKs the game reads, as mods on the web name the folder that stands for one
const CPK_FOLDERS: [&str; 2] = ["DOF", "DOF_patch"];
/// An archive may unpack to this many times its size. Pictures don't shrink (the 4K texture pack: 3.8 GB, unpacked 4.0), models to a
/// fourth or so; one that is made to fill the drive shrinks up to a thousand times
const MOST_TIMES: u64 = 10;
/// but a small one always to this much
const ALWAYS_UNPACKED: u64 = 2 << 30;
/// a folder with more is no mod but a wrong choice, like a whole drive
const LARGEST_FOLDER: u64 = 64 << 30;
/// bsdtar opens zip, rar and 7z
const ARCHIVES: [&str; 3] = ["zip", "rar", "7z"];
const IGNORED: [&str; 3] = ["thumbs.db", "desktop.ini", ".ds_store"];
/// what a mod's page text may be at most, so a long readme doesn't fill the window
const MAX_DESCRIPTION: usize = 2000;
/// a look's part ids start here, in the order of LOOK_KINDS (parts.rs LOOK_PARTS)
const LOOK_PARTS_AT: usize = 0xF8;
const LOOK_KINDS: [Kind; 5] = [Kind::Body, Kind::Leg, Kind::Head, Kind::Hair, Kind::Face];
/// the part_v* kinds of an id are the plain kinds + 7 (parts.rs KINDS); the game finds the files under the plain name
const SHOWN: u32 = 7;
/// a row of part_v*.bin, where it has the plain ids, and which bytes of a look say which of them it gets (58A818)
const SHOWN_ROW: usize = 0xF4;
const SHOWN_PARTS_AT: usize = 0x18;
const GENDER: usize = 0x119;
const RACE: usize = 0x11A;
const OTHER_PARTS: usize = 0x11B;
/// an avatar's character: its parents, then its look: part ids (body, leg, head, hair, EX bracelet (exfp), face), colours as bytes RGBA
const AVATAR_PARENTS: usize = 4;
const AVATAR_PARTS: usize = 0x110;
const AVATAR_COLOURS: usize = AVATAR_PARTS + 6 * 4;
/// where a look has an avatar's colours, as three floats each: skin, gloves, hair, top, bottom and boots (two each), tail, eyes, two more
pub(super) const LOOK_COLOURS: [usize; 14] = [0x20, 0x2C, 0x38, 0x44, 0x50, 0x5C, 0x68, 0x74, 0x80, 0x8C, 0x98, 0xD4, 0xE0, 0xEC];
const LOOK_SIZE_AT: usize = 0x114;
const LOOK_GENDER: usize = 0x119;
const LOOK_RACE: usize = 0x11A;
/// in a row of base_param (Notes of character_editor.rs)
const ROW_RACE: usize = 6;
const ROW_IS_FUSION: usize = 7;
const ROW_GENDER: usize = 8;
/// a row of part_*.bin: the id, then PART_FIELDS
const PART_ROW: usize = PART_FIELDS + 4;
/// CREATE_NO_WINDOW of CreateProcess: tar.exe must not flash a console in the window's app
const NO_WINDOW: u32 = 0x0800_0000;

/// every path in DOF.cpk and DOF_patch.cpk, how mods name them: capitals don't matter
pub struct GameFiles {
    /// upper case path: the path as the CPK spells it
    paths: HashMap<String, String>,
    /// upper case file name: its paths
    by_name: HashMap<String, Vec<String>>,
    /// a part_v* id, as looks and avatars have them: the plain ids it can stand for
    shown: HashMap<u32, [u32; 6]>,
    /// what models of mods lack most often, see model_repair.rs
    ramps: Vec<Vec<u8>>,
}

impl GameFiles {
    pub fn from_paths(paths: impl IntoIterator<Item = String>) -> GameFiles {
        let mut files = GameFiles { paths: HashMap::new(), by_name: HashMap::new(), shown: HashMap::new(), ramps: Vec::new() };
        for path in paths {
            let name = path.rsplit('/').next().unwrap_or(&path).to_ascii_uppercase();
            if files.paths.insert(path.to_ascii_uppercase(), path.clone()).is_none() {
                files.by_name.entry(name).or_default().push(path);
            }
        }
        files
    }

    /// with what the game's root.jarc says about the ids of parts
    fn with_parts(mut self, root: &[u8]) -> Result<GameFiles, String> {
        for kind in LOOK_KINDS {
            let path = format!("chara/param/part_v{}.bin", kind.name());
            let table = jarc::find(root, &path)?.ok_or_else(|| format!("the game has no {path}"))?;
            for row in table.chunks_exact(SHOWN_ROW) {
                self.shown.insert(word(row, 0), std::array::from_fn(|at| word(row, SHOWN_PARTS_AT + at * 4)));
            }
        }
        Ok(self)
    }

    fn get(&self, path: &str) -> Option<&String> {
        self.paths.get(&path.to_ascii_uppercase())
    }

    /// the plain ids of the part a look has in a slot, the one the game takes first
    fn parts_of(&self, look: &[u8], slot: usize) -> Vec<u32> {
        let (id, kind) = (word(look, LOOK_PARTS_AT + slot * 4), LOOK_KINDS[slot]);
        let Some(ids) = self.shown.get(&id) else { return plain_id(id, kind).into_iter().collect() };
        let column = match (look[RACE], look[GENDER]) {
            (4, _) => 2,
            (_, 1) => 1,
            _ => 0,
        };
        let first = ids[if look[OTHER_PARTS] == 0 { column } else { column + 3 }];
        let mut found: Vec<u32> = Vec::new();
        for id in std::iter::once(first).chain(*ids).filter_map(|id| plain_id(id, kind)) {
            if !found.contains(&id) {
                found.push(id);
            }
        }
        found
    }
}

fn not_the_game(rom: &Path, error: &dyn std::fmt::Display) -> String {
    format!("{} can't be read as the game ({error}). It has to be a decrypted dump of Dragon Ball Fusions.", rom.display())
}

/// the game with the update that is beside it (as the game finds it, zakuro's library.rs addons_beside)
pub struct OpenGame {
    rom: PathBuf,
    title: zakuro_fs::Title,
}

impl OpenGame {
    pub fn open(rom: &Path) -> Result<OpenGame, String> {
        let mut title = zakuro_fs::Title::load(rom).map_err(|error| not_the_game(rom, &error))?;
        if crate::version::known(title.program_id()).is_none() {
            return Err(format!("{} is not Dragon Ball Fusions.", rom.display()));
        }
        // the game runs without its update too: it has the same tables then, some with fewer rows
        if let Some(update_file) = update_beside(rom, title.program_id()) {
            let update = zakuro_fs::Update::load(&update_file).map_err(|error| format!("The update {} can't be read ({error}).", update_file.display()))?;
            title.attach_update(update);
        }
        Ok(OpenGame { rom: rom.into(), title })
    }

    fn update(&self) -> Option<&zakuro_fs::Title> {
        self.title.update().map(|update| &update.title)
    }

    /// a file of the CPKs as the game has it, None when it has none; the update's go before the game's own
    pub fn find(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        for title in self.update().into_iter().chain([&self.title]) {
            // no mods: the folder would be inside the rom, which is a file
            if let Some(content) = title.cpk_file(&self.rom, path).map_err(|error| not_the_game(&self.rom, &error))? {
                return Ok(Some(content));
            }
        }
        Ok(None)
    }

    pub fn file(&self, path: &str) -> Result<Vec<u8>, String> {
        self.find(path)?.ok_or_else(|| not_the_game(&self.rom, &format!("no {path}")))
    }
}

/// the paths of the game and its update, its characters, and what the character editor needs
pub fn read_game(rom: &Path) -> Result<(GameFiles, Vec<Character>, GameData), String> {
    let bad = |error: &dyn std::fmt::Display| not_the_game(rom, error);
    let game = OpenGame::open(rom)?;
    let mut paths = cpk_paths(&game.title, "DOF.cpk")?;
    if let Some(patch) = game.update() {
        paths.extend(cpk_paths(patch, "DOF_patch.cpk")?);
    }
    let root = game.file(parts::ROOT)?;
    let system = game.file(parts::SYSTEM)?;
    let loose_texts = characters::loose_texts(&|path| game.find(path).ok().flatten());
    let texts = characters::main_texts(&system, &loose_texts).map_err(|error| bad(&error))?;
    let characters = character_names::read(&root, texts).map_err(|error| bad(&error))?;
    let mut data = GameData::read(&root, texts, characters.clone()).map_err(|error| bad(&error))?;
    let mut files = GameFiles::from_paths(paths).with_parts(&root).map_err(|error| bad(&error))?;
    files.ramps = model_repair::ramps_of(&game.find(model_repair::WHOLE_MODEL)?.unwrap_or_default());
    // the model each character wears in each slot (the one the game takes first), so a mod that replaces model files
    // can be shown as changing those characters
    for one in characters.iter().filter(|one| one.look_file.len() == LOOK_SIZE) {
        for slot in 0..LOOK_KINDS.len() {
            if let Some(first) = files.parts_of(&one.look_file, slot).first() {
                data.add_wearer(&part_name(*first), one.id);
            }
        }
    }
    Ok((files, characters, data))
}

/// the update .cia of the game in the rom's folder, the newest one
fn update_beside(rom: &Path, program_id: u64) -> Option<PathBuf> {
    let mut newest: Option<(u16, PathBuf)> = None;
    for path in super::given_files::beside(rom) {
        if !has_extension(&path, "cia") {
            continue;
        }
        let Ok(image) = zakuro_fs::RomImage::open(&path) else { continue };
        let Ok(cia) = zakuro_fs::Cia::read(image.data()) else { continue };
        let same_game = cia.title_id & 0xFFFF_FFFF == program_id & 0xFFFF_FFFF;
        if same_game && cia.kind() == zakuro_fs::TitleKind::Update && newest.as_ref().is_none_or(|(version, _)| *version < cia.version) {
            newest = Some((cia.version, path));
        }
    }
    newest.map(|(_, path)| path)
}

/// the paths in a CPK of the title's RomFS, as it is on disk (no mods)
fn cpk_paths(title: &zakuro_fs::Title, name: &str) -> Result<Vec<String>, String> {
    let bad = |error: &dyn std::fmt::Display| format!("{name} of the game can't be read ({error}).");
    let romfs = title.romfs.as_ref().ok_or_else(|| bad(&"no RomFS"))?;
    let file = romfs.lookup(name).map_err(|error| bad(&error))?;
    let start = romfs.file_data_offset(&file);
    let image = title.image().data();
    let read = |at: u64, out: &mut [u8]| match image.get((start + at) as usize..).and_then(|bytes| bytes.get(..out.len())) {
        Some(bytes) => out.copy_from_slice(bytes),
        None => out.fill(0),
    };
    zakuro_fs::cpk_layer::paths(&read, file.data_size).map_err(|error| bad(&error))
}

/// what the mod's page says, filled in by the window and put into mod.json
#[derive(Clone, Debug, Default)]
pub struct Details {
    pub name: String,
    pub version: String,
    pub author: String,
    pub source: String,
    pub credits: String,
    pub description: String,
}

/// a download, unpacked
pub struct Download {
    pub details: Details,
    /// the folders (in the download) that hold the mod's DOF folders, when there are two or more: one has to be chosen
    pub variants: Vec<String>,
    /// the only 0x120-byte .bin outside a DOF folder: a character's look
    pub look: Option<String>,
    /// .avt files: created characters, most of them free fusions (KF)
    pub avatars: Vec<String>,
    /// .jmdl and .jtex outside a DOF folder
    pub models: Vec<String>,
    /// what is wrong with its models
    pub problems: Vec<Problem>,
    /// path in the download ('/' separated): the file
    files: BTreeMap<String, PathBuf>,
    _unpacked: Unpacked,
}

/// a part the look wants and the game lacks, and the model we guess is it
#[derive(Clone, Debug, PartialEq)]
pub struct Missing {
    pub part: String,
    /// a path of Download::models
    pub file: Option<String>,
}

/// a character the game doesn't have yet. What it looks like: the avatar, else the download's look, else the look of `wearer`;
/// then the parts in the download take their places in that look
#[derive(Clone, Debug)]
pub struct NewCharacter {
    /// it starts as a copy of this one
    pub like: Character,
    /// who wears the files that the mod changed (Download::likely); the mod's clothes were made for this one's colours
    pub wearer: Option<Character>,
    pub name: String,
    /// one of Download::avatars
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Choices {
    /// the folder of Download::variants
    pub variant: Option<String>,
    /// whose look the .bin is, like "025a": needed to make a look
    pub character: Option<String>,
    /// or the mod's character is added to the game
    pub new: Option<NewCharacter>,
    /// the parts to add; one without a file is left out
    pub parts: Vec<Missing>,
    /// the package gets the models with what they lack
    pub repair: bool,
    /// where the mod's parts have their rows (a root.jarc, or the zip that has it); without it they get the usual row
    pub tables: Option<PathBuf>,
}

pub struct Converted {
    pub zip: PathBuf,
    pub items: usize,
    pub notes: Vec<String>,
    pub left_out: Vec<String>,
}

static FOLDERS: AtomicU32 = AtomicU32::new(0);

/// a download opened for reading: a folder as it is, or an archive unpacked into a folder of its own that is gone when this is dropped
pub(super) struct Unpacked {
    root: PathBuf,
    /// the folder is ours (an archive was unpacked into it)
    temporary: bool,
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        if self.temporary {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

/// how much an archive of this size may unpack to
pub(super) fn most_unpacked(archive: u64) -> u64 {
    archive.saturating_mul(MOST_TIMES).max(ALWAYS_UNPACKED)
}

fn too_large(most: u64) -> String {
    format!("The download holds more than {:.1} GB, far more than a mod of its size should.", most as f64 / (1u64 << 30) as f64)
}

/// how much is in a folder by now. A file that is still being written has size 0 in its folder on Windows, only the file itself knows
fn size_so_far(folder: &Path) -> u64 {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| match entry.metadata() {
        Ok(about) if about.is_dir() => size_so_far(&entry.path()),
        Ok(about) if about.is_file() && about.len() == 0 => std::fs::metadata(entry.path()).map_or(0, |about| about.len()),
        Ok(about) => about.len(),
        Err(_) => 0,
    }).sum()
}

/// runs the program that unpacks, and ends it as soon as more than `most` bytes are there: a small archive can hold enough to fill the drive
fn finish_unpacking(mut command: std::process::Command, folder: &Path, most: u64) -> Result<std::process::Output, String> {
    let failed = |error: std::io::Error| format!("The download can't be unpacked: {error}");
    command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    let mut child = command.spawn().map_err(failed)?;
    let errors = child.stderr.take();
    // read meanwhile: a program that has a lot to complain about would wait for it
    let reader = std::thread::spawn(move || {
        let mut said = Vec::new();
        errors.map(|mut errors| std::io::Read::read_to_end(&mut errors, &mut said));
        said
    });
    let status = loop {
        if let Some(status) = child.try_wait().map_err(failed)? {
            break status;
        }
        if size_so_far(folder) > most {
            let _ = child.kill();
            let _ = child.wait();
            return Err(too_large(most));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    Ok(std::process::Output { status, stdout: Vec::new(), stderr: reader.join().unwrap_or_default() })
}

impl Unpacked {
    /// a folder is used as it is; a zip, rar or 7z is unpacked with Windows' own tar.exe (bsdtar) into a new empty folder
    /// in the temp folder: tar keeps paths inside it, and links are refused afterwards
    pub(super) fn open(source: &Path) -> Result<Unpacked, String> {
        let kind = std::fs::metadata(source).map_err(|_| format!("{} can't be found.", source.display()))?;
        if kind.is_dir() {
            return Ok(Unpacked { root: source.to_path_buf(), temporary: false });
        }
        if !is_archive(source) {
            return Err(format!("{} is not a folder, zip, rar or 7z.", source.display()));
        }
        let most = most_unpacked(kind.len());
        let tar = Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("tar.exe");
        if !tar.is_file() {
            return Err("This computer has no tar.exe to open the download with. Unpack it yourself and choose the folder.".into());
        }
        let target = std::env::temp_dir().join(format!("dbf_mod_{}_{}", std::process::id(), FOLDERS.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&target);
        std::fs::create_dir(&target).map_err(|error| format!("The download can't be unpacked: {error}"))?;
        let unpacked = Unpacked { root: target.clone(), temporary: true };
        let mut command = std::process::Command::new(tar);
        command.arg("-xf").arg(std::path::absolute(source).unwrap_or_else(|_| source.to_path_buf())).arg("-C").arg(&target);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW);
        let done = finish_unpacking(command, &target, most)?;
        if !done.status.success() {
            let why: String = String::from_utf8_lossy(&done.stderr).trim().chars().take(300).collect();
            return Err(format!("{} can't be unpacked: {why}", source.display()));
        }
        gather(&unpacked.root, most)?;
        Ok(unpacked)
    }

    /// every regular file below the folder, absolute paths; links are not followed
    pub(super) fn files(&self) -> Vec<PathBuf> {
        let root = std::path::absolute(&self.root).unwrap_or_else(|_| self.root.clone());
        let (mut files, mut pending) = (Vec::new(), vec![root]);
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(&directory).into_iter().flatten().flatten() {
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => pending.push(entry.path()),
                    Ok(kind) if kind.is_file() => files.push(entry.path()),
                    _ => {}
                }
            }
        }
        files.sort();
        files
    }
}

impl Download {
    /// `game` is not needed to read a download, it is here so the window passes the same one everywhere
    pub fn open(source: &Path, _game: &GameFiles) -> Result<Download, String> {
        let kind = std::fs::metadata(source).map_err(|_| format!("{} can't be found.", source.display()))?;
        let mut details = Details { version: "1.0.0".into(), ..Details::default() };
        let mut archive = source.to_path_buf();
        if kind.is_dir() {
            let beside = list_files(source)?;
            let archives: Vec<&PathBuf> = beside.iter().filter(|path| is_archive(path)).collect();
            if archives.len() > 1 {
                let names: Vec<String> = archives.iter().map(|path| name_of(path)).collect();
                return Err(format!("{} has more than one archive: {}. Choose the one you want.", source.display(), names.join(", ")));
            }
            details.name = name_of(source);
            // a folder of one archive with its page shortcut and readme; any other folder is the mod itself
            if let [only] = &archives[..] {
                archive = (*only).clone();
                let urls: Vec<&PathBuf> = beside.iter().filter(|path| has_extension(path, "url")).collect();
                if let [url] = &urls[..] {
                    details.source = url_of(url).unwrap_or_default();
                }
                let readme = beside.iter().find(|path| name_of(path).eq_ignore_ascii_case("readme.txt"));
                details.description = readme.map(|path| description_of(path)).unwrap_or_default();
            }
        } else {
            let stem = source.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
            details.name = without_number(&stem).to_string();
        }
        let unpacked = Unpacked::open(&archive)?;
        if unpacked.root.join("mod.json").is_file() {
            return Err(format!("{} is a mod package already, install it on the page \"Mods\". Its Details there tell what is wrong with it, and can repair it.", name_of(&archive)));
        }
        let files = gather(&unpacked.root, if unpacked.temporary { u64::MAX } else { LARGEST_FOLDER })?;
        if files.is_empty() {
            return Err(format!("{} has no files in it.", source.display()));
        }
        let found = roots(&files);
        let variants = if found.len() > 1 { found.into_keys().collect() } else { Vec::new() };
        let loose = |path: &&String| !in_cpk_folder(path);
        let mut looks = files.iter().filter(|(path, file)| {
            loose(path) && has_extension(Path::new(path), "bin") && std::fs::metadata(file).is_ok_and(|meta| meta.len() == LOOK_SIZE as u64)
        });
        let look = match (looks.next(), looks.next()) {
            (Some((path, _)), None) => Some(path.clone()),
            _ => None,
        };
        let is_avatar = |(path, file): &(&String, &PathBuf)| {
            has_extension(Path::new(path), "avt") && std::fs::metadata(file).is_ok_and(|meta| meta.len() == AVATAR_SIZE as u64)
        };
        let avatars = files.iter().filter(is_avatar).map(|(path, _)| path.clone()).collect();
        let models = files.keys().filter(loose).filter(|path| ["jmdl", "jtex"].iter().any(|ext| has_extension(Path::new(path), ext))).cloned().collect();
        let mut problems = Vec::new();
        for (path, file) in files.iter().filter(|(path, _)| is_character_model(path)) {
            let model = std::fs::read(file).map_err(|error| format!("{path} can't be read: {error}"))?;
            problems.extend(model_repair::problem(path, &model));
        }
        Ok(Download { details, variants, look, avatars, models, problems, files, _unpacked: unpacked })
    }

    /// who the mod's character is most like, as far as the download tells: whose look the .bin is, the first parent of an avatar,
    /// or who wears the most of the parts that the mod changes
    pub fn likely<'a>(&self, game: &GameFiles, characters: &'a [Character]) -> Option<&'a Character> {
        if let Some(look) = self.look_bytes() {
            let name = look.split(|&byte| byte == 0).next().unwrap_or_default();
            return characters.iter().find(|character| character.look.as_bytes() == name);
        }
        if let [avatar, ..] = &self.avatars[..] {
            let parent = word(&std::fs::read(self.files.get(avatar)?).ok()?, AVATAR_PARENTS);
            return characters.iter().find(|character| character.id == parent);
        }
        let changed: HashSet<u32> = self.files.keys().filter_map(|path| part_of_file(path)).collect();
        let worn = |character: &Character| {
            if character.look_file.len() != LOOK_SIZE {
                return 0;
            }
            let parts = (0..LOOK_KINDS.len()).filter_map(|slot| game.parts_of(&character.look_file, slot).first().copied());
            parts.filter(|id| changed.contains(id)).count()
        };
        // of those alike the first, characters come in the order of the Character List
        let best = characters.iter().map(worn).max().filter(|most| *most > 0)?;
        characters.iter().find(|character| worn(character) == best)
    }

    /// the look a new character starts with, before the download's parts are in it
    fn look_of(&self, new: &NewCharacter) -> Result<Vec<u8>, String> {
        let worn = new.wearer.as_ref().unwrap_or(&new.like);
        if let Some(without) = [worn, &new.like].into_iter().find(|one| one.look_file.len() != LOOK_SIZE) {
            return Err(format!("{} has no look to start from.", without.name));
        }
        let read = |path: &String| std::fs::read(self.file(path)?).map_err(|error| format!("{path} can't be read: {error}"));
        match (&new.avatar, &self.look) {
            (Some(path), _) => {
                let avatar = read(path)?;
                if avatar.len() != AVATAR_SIZE {
                    return Err(format!("{path} is not an avatar."));
                }
                Ok(look_of_avatar(&avatar, &worn.look_file))
            }
            (None, Some(path)) => read(path),
            (None, None) => Ok(worn.look_file.clone()),
        }
    }

    /// the parts the look has that the game doesn't, each with our guess of the model for it
    pub fn parts(&self, game: &GameFiles, new: Option<&NewCharacter>) -> Vec<Missing> {
        let look = match new {
            Some(new) => self.look_of(new).ok(),
            None => self.look_bytes(),
        };
        let Some(look) = look.filter(|look| look.len() == LOOK_SIZE) else { return Vec::new() };
        let placed: HashSet<String> = roots(&self.files).into_values().flat_map(|paths| paths.into_keys()).map(|path| path.to_ascii_uppercase()).collect();
        let mut missing = Vec::new();
        for (slot, kind) in LOOK_KINDS.iter().enumerate() {
            let ids = game.parts_of(&look, slot);
            let Some(id) = ids.first() else { continue };
            let name = part_name(*id);
            let is_there = |id: &u32| {
                let path = model_path(*kind, &part_name(*id), "");
                game.get(&path).is_some() || placed.contains(&path.to_ascii_uppercase())
            };
            if !ids.iter().any(is_there) {
                missing.push(Missing { file: self.guess(*kind, &name), part: name });
            }
        }
        missing
    }

    fn look_bytes(&self) -> Option<Vec<u8>> {
        std::fs::read(self.files.get(self.look.as_ref()?)?).ok()
    }

    /// a file with exactly the part's name, else the only one whose name has the kind's word, else of those the only one called like
    /// the look ("Majin Kuu.bin": "Majin Kuu body", not "King Kuu body"; "Tora.bin": "Tora hair", not "Tora hair no scouter")
    fn guess(&self, kind: Kind, name: &str) -> Option<String> {
        let candidates: Vec<&String> = self.models.iter().filter(|path| kind_of_model(path).is_some()).collect();
        let look = self.look.as_deref().map(stem).unwrap_or_default();
        let only = |found: Vec<&String>| if let [one] = found[..] { Some(one.clone()) } else { None };
        only(candidates.iter().copied().filter(|path| stem(path) == name.to_ascii_lowercase()).collect())
            .or_else(|| only(candidates.iter().copied().filter(|path| kind_of_model(path) == Some(kind)).collect()))
            .or_else(|| {
                let named = |path: &&String| stem(path).strip_prefix(&look).is_some_and(|rest| words_of(kind).contains(&rest.trim()));
                only(candidates.iter().copied().filter(named).collect())
            })
    }

    fn file(&self, path: &str) -> Result<&PathBuf, String> {
        self.files.get(path).ok_or_else(|| format!("{path} is not in the download."))
    }

    /// the file next to a face texture with the ending (_em, _mm) before its extension
    fn sibling(&self, path: &str, ending: &str) -> Option<&String> {
        let (stem, extension) = path.rsplit_once('.')?;
        let wanted = format!("{stem}{ending}.{extension}");
        self.files.keys().find(|other| other.eq_ignore_ascii_case(&wanted))
    }

    /// out: the zip to write
    pub fn convert(&self, game: &GameFiles, details: &Details, choices: &Choices, out: &Path) -> Result<Converted, String> {
        check_details(details)?;
        let (mut notes, mut left_out) = (Vec::new(), Vec::new());
        // name in the zip and the file that goes there
        let mut zipped: Vec<(String, Content)> = Vec::new();
        let mut made: Vec<Item> = Vec::new();
        // files of the download that parts, look, avatars and textures take
        let mut taken_files: HashSet<String> = HashSet::new();

        let rows = choices.tables.as_deref().map(part_rows).transpose()?;
        let wanted: Vec<(&Missing, &String)> = choices.parts.iter().filter_map(|part| Some((part, part.file.as_ref()?))).collect();
        let mut keys: HashMap<u32, String> = HashMap::new();
        if choices.character.is_some() && choices.new.is_some() {
            return Err("The look is for a character of the game or for a new one, not both.".into());
        }
        if !wanted.is_empty() && choices.character.is_none() && choices.new.is_none() {
            return Err("Parts only go with a look: say which character the look is for.".into());
        }
        for (missing, file) in wanted {
            let name = &missing.part;
            let id = part_id(name).ok_or_else(|| format!("{name} is not the name of a part, such as hair_424a or body_25_c0_m_c_0."))?;
            let kind = kind_of(id & 15).ok_or_else(|| format!("{name} is not a body, leg, head, hair or face."))?;
            if keys.contains_key(&id) {
                return Err(format!("{name} is in the list twice."));
            }
            let extension = Path::new(file).extension().map(|extension| extension.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let mut place = |path: &str, ending: &str| -> Result<String, String> {
                let target = format!("files/parts/{name}{ending}.{extension}");
                zipped.push((target.clone(), Content::File(self.file(path)?.clone())));
                Ok(target)
            };
            let main = place(file, "")?;
            taken_files.insert(file.clone());
            let mut ends = [None, None];
            if kind == Kind::Face {
                for (index, ending) in ["_em", "_mm"].into_iter().enumerate() {
                    if let Some(other) = self.sibling(file, ending) {
                        ends[index] = Some(place(other, ending)?);
                        taken_files.insert(other.clone());
                    }
                }
            }
            let fields = match &rows {
                Some(rows) => match rows.get(&id) {
                    Some(row) => (*row != usual_fields(kind)).then(|| hex(row)),
                    None => {
                        notes.push(format!("{name} is not in the table file, it gets the usual row."));
                        None
                    }
                },
                None => None,
            };
            let [em, mm] = ends;
            keys.insert(id, name.clone());
            made.push(Item::Part { key: name.clone(), kind: kind.name(), name: Some(name.clone()), file: main, em, mm, fields, replace: None });
        }
        for missing in choices.parts.iter().filter(|part| part.file.is_none()) {
            notes.push(format!("The look wants {}, which the game doesn't have, and no model was chosen for it.", missing.part));
        }

        if let Some(character) = &choices.character {
            if character.is_empty() || character.len() > 16 || !character.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
                return Err(format!("{character:?} can't be a character: use letters and digits, like 025a."));
            }
            let path = self.look.as_ref().ok_or("This download has no look (a .bin file of 288 bytes) to give to a character.")?;
            let look = std::fs::read(self.file(path)?).map_err(|error| format!("{path} can't be read: {error}"))?;
            let parts = own_parts(game, &look, &keys, &mut notes);
            let file = format!("files/looks/{character}.bin");
            zipped.push((file.clone(), Content::File(self.file(path)?.clone())));
            taken_files.insert(path.clone());
            made.push(Item::Look { key: format!("look_{character}"), character: character.clone(), file, parts });
        } else if let Some(new) = &choices.new {
            // the avatar's parts become new ones, so it can't be put in a save any more
            taken_files.extend(new.avatar.iter().chain(&self.look).cloned());
            // another body or hair that comes along is a part to choose later, in the editor
            for path in &self.models {
                let Some(kind) = kind_of_model(path).filter(|_| !taken_files.contains(path) && !game.by_name.contains_key(&name_of(Path::new(path)).to_ascii_uppercase()))
                else {
                    continue;
                };
                let key = key_for(path, &made.iter().map(|item| item.key().to_string()).collect())?;
                let mut place = |path: &String, ending: &str| -> Result<String, String> {
                    let target = format!("files/parts/{key}{ending}.{}", if kind == Kind::Face { "jtex" } else { "jmdl" });
                    zipped.push((target.clone(), Content::File(self.file(path)?.clone())));
                    taken_files.insert(path.clone());
                    Ok(target)
                };
                let file = place(path, "")?;
                let [em, mm] = ["_em", "_mm"].map(|ending| self.sibling(path, ending).filter(|_| kind == Kind::Face).map(|other| place(other, ending)));
                let (em, mm) = (em.transpose()?, mm.transpose()?);
                notes.push(format!("{} is also in the mod, as a part you can choose in the editor.", name_of(Path::new(path))));
                made.push(Item::Part { key, kind: kind.name(), name: None, file, em, mm, fields: None, replace: None });
            }
        } else if let Some(path) = &self.look {
            taken_files.insert(path.clone());
            left_out.push(format!("{path}: a look, but no character was chosen for it"));
        }

        // avatars and textures are not files of the game
        let mut taken_keys: HashSet<String> = made.iter().map(|item| item.key().to_string()).collect();
        let mut extras: Vec<Item> = Vec::new();
        let mut texture_files: HashMap<&str, &PathBuf> = HashMap::new();
        for (path, file) in &self.files {
            if taken_files.contains(path) {
                continue;
            }
            let name = path.rsplit('/').next().unwrap_or(path);
            if has_extension(Path::new(path), "avt") {
                taken_files.insert(path.clone());
                let size = std::fs::metadata(file).map_err(|error| format!("{path}: {error}"))?.len();
                if size != AVATAR_SIZE as u64 {
                    left_out.push(format!("{path}: not an avatar, it has {size} bytes instead of {AVATAR_SIZE}"));
                    continue;
                }
                let stem = Path::new(name).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
                let plain: String = stem.chars().map(|letter| if letter.is_ascii_alphanumeric() || "._-".contains(letter) { letter } else { '_' }).collect();
                let target = format!("files/avatars/{plain}.avt");
                if zipped.iter().any(|(name, _)| name.eq_ignore_ascii_case(&target)) {
                    return Err(format!("Two avatars would be called {plain}: rename one of them."));
                }
                zipped.push((target.clone(), Content::File(file.clone())));
                let key = key_for(path, &taken_keys)?;
                taken_keys.insert(key.clone());
                extras.push(Item::Avatar { key, name: stem, file: target });
            } else if let Some(texture) = textures::name_of(path) {
                taken_files.insert(path.clone());
                match texture_files.insert(texture, file) {
                    Some(other) if std::fs::read(other).ok() != std::fs::read(file).ok() => {
                        return Err(format!("Two textures are called {texture} and differ: the game reads only one."));
                    }
                    Some(_) => {}
                    None => {
                        let target = format!("files/textures/{texture}");
                        zipped.push((target.clone(), Content::File(file.clone())));
                        let key = key_for(path, &taken_keys)?;
                        taken_keys.insert(key.clone());
                        extras.push(Item::Texture { key, file: target });
                    }
                }
            }
        }

        let files: BTreeMap<String, PathBuf> = self.files.iter().filter(|(path, _)| !taken_files.contains(*path)).map(|(path, file)| (path.clone(), file.clone())).collect();
        let (placed, rest) = if files.is_empty() { Default::default() } else { choose(&files, choices.variant.as_deref())? };
        let mut result: BTreeMap<String, PathBuf> = BTreeMap::new();
        for (path, file) in &placed {
            match game.get(path) {
                Some(path) => {
                    result.insert(path.clone(), file.clone());
                }
                None => left_out.push(format!("{path}: not a file of the game")),
            }
        }
        // files without a folder: the game has most names once
        for (path, file) in &rest {
            let places = game.by_name.get(&name_of(file).to_ascii_uppercase()).map_or(&[][..], |places| &places[..]);
            let why = if !placed.is_empty() {
                "outside the mod's DOF folder".to_string()
            } else if places.len() > 1 {
                format!("the game has {} files of this name", places.len())
            } else if places.first().is_some_and(|place| result.contains_key(place)) {
                "in the download twice, choose a version".to_string()
            } else if places.is_empty() {
                "not a file of the game".to_string()
            } else {
                result.insert(places[0].clone(), file.clone());
                continue;
            };
            left_out.push(format!("{path}: {why}"));
        }
        if let Some(new) = &choices.new {
            let name = new.name.trim();
            if name.is_empty() {
                return Err("Give the new character a name.".into());
            }
            let look = self.look_of(new)?;
            if look.len() != LOOK_SIZE {
                return Err(format!("The look has to have {LOOK_SIZE} bytes, this one has {}.", look.len()));
            }
            let mut parts = own_parts(game, &look, &keys, &mut notes);
            let has_look = new.avatar.is_some() || self.look.is_some();
            for (slot, kind) in LOOK_KINDS.iter().enumerate() {
                if parts.contains_key(kind.name()) {
                    continue;
                }
                let changed: Vec<u32> = result.keys().filter_map(|path| part_of_file(path)).filter(|id| id & 15 == *kind as u32).collect();
                let worn = game.parts_of(&look, slot).into_iter().find(|id| changed.contains(id));
                // w/o a look in the download its only hair is the character's hair, whoever was chosen to start from
                let only = changed.first().copied().filter(|_| changed.len() == 1 && !has_look);
                let Some(id) = worn.or(only) else { continue };
                let part = part_name(id);
                let mut take = |ending: &str| -> Option<String> {
                    let file = result.remove(game.get(&model_path(*kind, &part, ending))?)?;
                    let target = format!("files/parts/{part}{ending}.{}", if *kind == Kind::Face { "jtex" } else { "jmdl" });
                    zipped.push((target.clone(), Content::File(file)));
                    Some(target)
                };
                let Some(file) = take("") else { continue };
                let (em, mm) = if *kind == Kind::Face { (take("_em"), take("_mm")) } else { (None, None) };
                let key = key_for(&part, &taken_keys)?;
                taken_keys.insert(key.clone());
                parts.insert(kind.name().to_string(), format!("@{key}"));
                made.push(Item::Part { key, kind: kind.name(), name: Some(part.clone()), file, em, mm, fields: None, replace: Some(part) });
            }
            // nobody of the game changes when a character is added
            let others: Vec<String> = result.keys().filter(|path| part_of_file(path).is_some() || part_of_file(&main_texture(path)).is_some()).cloned().collect();
            for path in others {
                result.remove(&path);
                left_out.push(format!("{path}: the new character doesn't wear it"));
            }
            let plain: String = name.chars().map(|letter| if letter.is_ascii_alphanumeric() { letter.to_ascii_lowercase() } else { '_' }).collect();
            let key = key_for(&format!("character_{plain}"), &taken_keys)?;
            taken_keys.insert(key.clone());
            if !has_look && parts.is_empty() {
                notes.push(format!("{name} looks just like {}: the download has nothing for the look of a new character.", new.like.name));
            }
            let is_dressed = has_look || new.wearer.as_ref().is_some_and(|wearer| wearer.look != new.like.look);
            let file = is_dressed.then(|| format!("files/looks/{key}.bin"));
            // race and gender are in the look and in the character's row; nobody fuses into it as long as no fusion is added
            let same = [(ROW_RACE, look[LOOK_RACE].min(4)), (ROW_GENDER, look[LOOK_GENDER].min(1)), (ROW_IS_FUSION, 0)];
            let fields = same.map(|(at, value)| Field { at, r#type: "u8", value }).into();
            zipped.extend(file.iter().map(|file| (file.clone(), Content::Made(look.clone()))));
            made.push(Item::Character { key, like: format!("0x{:X}", new.like.id), name: name.to_string(), look: LookItem { file, parts }, fields });
        }
        if result.is_empty() && made.is_empty() && extras.is_empty() {
            let listed = left_out.iter().take(20).map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n");
            return Err(format!("Nothing in this download is a file of the game:\n{listed}"));
        }

        let mut items = Vec::new();
        for (path, file) in &result {
            if std::fs::metadata(file).map_err(|error| format!("{path}: {error}"))?.len() > MAX_FILE {
                return Err(format!("{path} is larger than {} MB, the game can't take that from a package.", MAX_FILE >> 20));
            }
            let key = key_for(path, &taken_keys)?;
            taken_keys.insert(key.clone());
            let target = format!("files/{path}");
            zipped.push((target.clone(), Content::File(file.clone())));
            items.push(Item::File { key, path: path.clone(), file: target, place: "replace" });
        }
        items.extend(made);
        items.extend(extras);

        for (name, content) in zipped.iter_mut().filter(|(name, _)| is_character_model(name)) {
            let Content::File(file) = content else { continue };
            let model = std::fs::read(&*file).map_err(|error| format!("{name} can't be read: {error}"))?;
            let short = name.rsplit('/').next().unwrap_or(name);
            let Some(problem) = model_repair::problem(short, &model) else { continue };
            match model_repair::whole(&model, &game.ramps).filter(|_| choices.repair) {
                Some(whole) => {
                    notes.push(format!("Repaired: {}. The package has it with all of them.", problem.text));
                    *content = Content::Made(whole);
                }
                None => notes.push(format!("Not repaired: {}. The game may crash with it.", problem.text)),
            }
        }

        let count = items.len();
        let manifest = Manifest {
            format: 1,
            id: new_id(),
            name: &details.name,
            version: &details.version,
            game: "2.2.0",
            author: &details.author,
            source: &details.source,
            credits: &details.credits,
            description: &details.description,
            items,
        };
        write_package(&manifest, &zipped, out)?;
        let zip = out.to_owned();
        Ok(Converted { zip, items: count, notes, left_out })
    }
}

fn empty(text: &&str) -> bool {
    text.is_empty()
}

/// what a mod.json has, the empty texts left out as modpack.py does
#[derive(Serialize)]
struct Manifest<'a> {
    format: u32,
    id: String,
    name: &'a str,
    version: &'a str,
    game: &'static str,
    #[serde(skip_serializing_if = "empty")]
    author: &'a str,
    #[serde(skip_serializing_if = "empty")]
    source: &'a str,
    #[serde(skip_serializing_if = "empty")]
    credits: &'a str,
    #[serde(skip_serializing_if = "empty")]
    description: &'a str,
    items: Vec<Item>,
}

/// an item of mod.json, fields in the order modpack.py writes them
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Item {
    File {
        key: String,
        path: String,
        file: String,
        place: &'static str,
    },
    Part {
        key: String,
        kind: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        file: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        em: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        mm: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        fields: Option<String>,
        /// the game's part it was made from; it's a new one unless the player wants it to replace that
        #[serde(skip_serializing_if = "Option::is_none")]
        replace: Option<String>,
    },
    Character {
        key: String,
        like: String,
        name: String,
        look: LookItem,
        fields: Vec<Field>,
    },
    Look {
        key: String,
        character: String,
        file: String,
        parts: BTreeMap<String, String>,
    },
    Avatar {
        key: String,
        name: String,
        file: String,
    },
    Texture {
        key: String,
        file: String,
    },
}

#[derive(Serialize)]
struct LookItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    parts: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct Field {
    at: usize,
    r#type: &'static str,
    value: u8,
}

/// what a file in the package has
enum Content {
    File(PathBuf),
    Made(Vec<u8>),
}

impl Item {
    fn key(&self) -> &str {
        match self {
            Item::File { key, .. }
            | Item::Part { key, .. }
            | Item::Character { key, .. }
            | Item::Look { key, .. }
            | Item::Avatar { key, .. }
            | Item::Texture { key, .. } => key,
        }
    }
}

/// the id of the part whose model or main texture this file is, by its name
fn part_of_file(path: &str) -> Option<u32> {
    let path = Path::new(path);
    let id = part_id(&path.file_stem()?.to_str()?.to_ascii_lowercase())?;
    let kind = kind_of(id & 15)?;
    has_extension(path, if kind == Kind::Face { "jtex" } else { "jmdl" }).then_some(id)
}

/// what the files of each kind are called in downloads
const KIND_WORDS: [(Kind, &[&str]); 5] = [
    (Kind::Body, &["body", "jacket", "suit"]),
    (Kind::Leg, &["leg", "legs", "pants"]),
    (Kind::Hair, &["hair", "hat"]),
    (Kind::Head, &["head"]),
    (Kind::Face, &["face"]),
];

fn words_of(kind: Kind) -> &'static [&'static str] {
    KIND_WORDS.iter().find(|(one, _)| *one == kind).map_or(&[], |(_, words)| words)
}

fn stem(path: &str) -> String {
    Path::new(path).file_stem().map(|stem| stem.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// what a loose model or texture is, by its name; _em and _mm textures are nothing on their own, they go with their face
fn kind_of_model(path: &str) -> Option<Kind> {
    let stem = stem(path);
    if stem.ends_with("_em") || stem.ends_with("_mm") {
        return None;
    }
    let is_model = has_extension(Path::new(path), "jmdl");
    if !is_model && !has_extension(Path::new(path), "jtex") {
        return None;
    }
    KIND_WORDS.into_iter().filter(|(kind, _)| is_model == (*kind != Kind::Face)).find(|(_, words)| words.iter().any(|word| stem.contains(word))).map(|(kind, _)| kind)
}

/// face_126a_em.jtex goes with face_126a.jtex
fn main_texture(path: &str) -> String {
    path.to_ascii_lowercase().replace("_em.jtex", ".jtex").replace("_mm.jtex", ".jtex")
}

/// {kind: @key} of the package's parts (keys: by plain id) that the look has
fn own_parts(game: &GameFiles, look: &[u8], keys: &HashMap<u32, String>, notes: &mut Vec<String>) -> BTreeMap<String, String> {
    let (mut parts, mut used) = (BTreeMap::new(), HashSet::new());
    for (slot, kind) in LOOK_KINDS.iter().enumerate() {
        if let Some(id) = game.parts_of(look, slot).into_iter().find(|id| keys.contains_key(id)) {
            parts.insert(kind.name().to_string(), format!("@{}", keys[&id]));
            used.insert(id);
        }
    }
    notes.extend(keys.iter().filter(|(id, _)| !used.contains(id)).map(|(_, key)| format!("No part of the look is {key}.")));
    parts
}

/// an avatar has the parts and colours of a look; what it doesn't have (or isn't known) stays as the character it is like has it
pub(super) fn look_of_avatar(avatar: &[u8], like: &[u8]) -> Vec<u8> {
    let mut look = like.to_vec();
    // the EX bracelet (exfp) of a fusion is before the face in an avatar and after it in a look
    for (slot, from) in [0, 1, 2, 3, 5, 4].into_iter().enumerate() {
        look[LOOK_PARTS_AT + slot * 4..][..4].copy_from_slice(&avatar[AVATAR_PARTS + from * 4..][..4]);
    }
    for (index, at) in LOOK_COLOURS.into_iter().enumerate() {
        for (channel, value) in avatar[AVATAR_COLOURS + index * 4..][..3].iter().enumerate() {
            look[at + channel * 4..][..4].copy_from_slice(&(f32::from(*value) / 255.0).to_le_bytes());
        }
    }
    look[LOOK_SIZE_AT] = avatar[AVATAR_COLOURS + LOOK_COLOURS.len() * 4];
    look
}

pub(super) fn check_details(details: &Details) -> Result<(), String> {
    if details.name.trim().is_empty() {
        return Err("Give the mod a name.".into());
    }
    let numbers: Vec<&str> = details.version.split('.').collect();
    let whole = |text: &&str| !text.is_empty() && text.len() <= 9 && text.bytes().all(|byte| byte.is_ascii_digit());
    if numbers.len() != 3 || !numbers.iter().all(whole) {
        return Err(format!("The version {:?} must be three whole numbers with dots, like 1.0.0.", details.version));
    }
    Ok(())
}

/// 128 random bits from what std gives (each RandomState has its own keys) and the clock and process, as a UUID version 4
pub(super) fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
    let mut bytes = [0u8; 16];
    for (half, chunk) in bytes.chunks_mut(8).enumerate() {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(nanos);
        hasher.write_u32(std::process::id());
        hasher.write_usize(half);
        chunk.copy_from_slice(&hasher.finish().to_le_bytes());
    }
    // RFC 4122: version 4 in the top nibble of byte 6, variant 10 in the top bits of byte 8
    bytes[6] = bytes[6] & 0x0F | 0x40;
    bytes[8] = bytes[8] & 0x3F | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

// ---- reading a download -----------------------------------------------------------------------------------------------

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

fn is_archive(path: &Path) -> bool {
    ARCHIVES.iter().any(|extension| has_extension(path, extension))
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// "1757400480_Cellin" is the name "Cellin": the page's number comes first
fn without_number(stem: &str) -> &str {
    match stem.split_once('_') {
        Some((number, rest)) if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) && !rest.is_empty() => rest,
        _ => stem,
    }
}

/// the files directly in a folder
fn list_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(folder).map_err(|error| format!("{} can't be read: {error}", folder.display()))?;
    let mut files: Vec<PathBuf> = entries.flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file())).map(|entry| entry.path()).collect();
    files.sort();
    Ok(files)
}

/// the address in an internet shortcut, http or https only
fn url_of(path: &Path) -> Option<String> {
    let text = String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned();
    let line = text.lines().find_map(|line| line.trim().strip_prefix("URL=").map(|url| url.trim().to_string()))?;
    let lower = line.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")).then_some(line)
}

/// the author the mod's web page names, read with the system's curl (Windows 10 has System32\curl.exe);
/// none when the page can't be read. Only the page the download's own shortcut points at is asked for.
pub fn author_from_page(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    // The address comes with a download, so it could be one in the player's own network. Those have no certificate curl takes
    let url = match lower.split_once("://") {
        Some(("http" | "https", _)) => format!("https{}", &url[url.find("://")?..]),
        _ => return None,
    };
    let system_curl = Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("curl.exe");
    let mut command = std::process::Command::new(if system_curl.is_file() { system_curl } else { PathBuf::from("curl") });
    // 15 s and 4 MB at most: a mod page is ~100 KB (videogamemods.com, 2026-12)
    command.args(["-sL", "--max-time", "15", "--max-filesize", "4000000", "--proto", "=https", "-A", "Mozilla/5.0", "--"]).arg(url);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW);
    let done = command.output().ok()?;
    done.status.success().then(|| author_in_page(&String::from_utf8_lossy(&done.stdout))).flatten()
}

/// `<meta name="author" content="…">` (videogamemods.com and most sites), else the first JSON-LD `"author":{…"name":"…"}`
fn author_in_page(page: &str) -> Option<String> {
    let meta = page.split("<meta").skip(1).find_map(|tag| {
        let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
        attribute(tag, "name").filter(|name| name.eq_ignore_ascii_case("author")).and(attribute(tag, "content"))
    });
    let linked = || {
        let after = &page[page.find("\"author\":{")? + 10..];
        let object = &after[..after.find('}')?];
        let name = &object[object.find("\"name\":\"")? + 8..];
        Some(name[..name.find('"')?].to_string())
    };
    let found = unescape_html(meta.or_else(linked)?.trim());
    (!found.is_empty() && found.len() <= 200).then_some(found)
}

/// the value of name="…" or name='…' in a tag's text
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name).map(|at| at + from) {
        from = at + name.len();
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = tag[from..].trim_start();
        if let (true, Some(rest)) = (before_ok, rest.strip_prefix('=')) {
            let rest = rest.trim_start();
            let quote = rest.chars().next().filter(|first| *first == '"' || *first == '\'')?;
            let value = &rest[1..];
            return Some(value[..value.find(quote)?].to_string());
        }
    }
    None
}

fn unescape_html(text: &str) -> String {
    let named = [("&quot;", "\""), ("&#39;", "'"), ("&#x27;", "'"), ("&apos;", "'"), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")];
    named.iter().fold(text.to_string(), |text, (escaped, plain)| text.replace(escaped, plain))
}

fn description_of(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    text.trim_start_matches('\u{feff}').trim().chars().take(MAX_DESCRIPTION).collect::<String>().trim_end().to_string()
}

/// {path below folder, '/' separated: file}; links and more than `most` bytes are refused
fn gather(folder: &Path, most: u64) -> Result<BTreeMap<String, PathBuf>, String> {
    let bad = |path: &Path, error: &dyn std::fmt::Display| format!("{} can't be read: {error}", path.display());
    let root = folder.canonicalize().map_err(|error| bad(folder, &error))?;
    let (mut files, mut total, mut pending) = (BTreeMap::new(), 0u64, vec![folder.to_path_buf()]);
    while let Some(directory) = pending.pop() {
        if !directory.canonicalize().is_ok_and(|real| real.starts_with(&root)) {
            return Err(format!("{} is a link out of the download.", directory.display()));
        }
        for entry in std::fs::read_dir(&directory).map_err(|error| bad(&directory, &error))?.flatten() {
            let (path, kind) = (entry.path(), entry.file_type().map_err(|error| bad(&entry.path(), &error))?);
            if kind.is_symlink() {
                return Err(format!("{} is a link: downloads with links are not taken.", path.display()));
            } else if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() && !IGNORED.contains(&name_of(&path).to_ascii_lowercase().as_str()) {
                total += entry.metadata().map_err(|error| bad(&path, &error))?.len();
                if total > most {
                    return Err(too_large(most));
                }
                let relative = path.strip_prefix(folder).map_err(|error| bad(&path, &error))?;
                files.insert(relative.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"), path);
            }
        }
    }
    Ok(files)
}

fn is_cpk_folder(part: &str) -> bool {
    CPK_FOLDERS.iter().any(|folder| folder.eq_ignore_ascii_case(part))
}

fn in_cpk_folder(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    parts[..parts.len() - 1].iter().any(|part| is_cpk_folder(part))
}

/// {folder the mod's DOF folders are in ("." for the top): {path in the game's files: the files}}
fn roots(files: &BTreeMap<String, PathBuf>) -> BTreeMap<String, BTreeMap<String, Vec<PathBuf>>> {
    let mut found: BTreeMap<String, BTreeMap<String, Vec<PathBuf>>> = BTreeMap::new();
    for (path, file) in files {
        let parts: Vec<&str> = path.split('/').collect();
        if let Some(at) = parts[..parts.len() - 1].iter().position(|part| is_cpk_folder(part)) {
            let root = if at == 0 { ".".to_string() } else { parts[..at].join("/") };
            found.entry(root).or_default().entry(parts[at + 1..].join("/")).or_default().push(file.clone());
        }
    }
    found
}

fn inside(folder: &str, path: &str) -> bool {
    folder == "." || path.to_ascii_uppercase().starts_with(&format!("{}/", folder.to_ascii_uppercase()))
}

type Files = BTreeMap<String, PathBuf>;

/// (the files with a path in the game, the rest); a download with several versions of the mod needs a choice
fn choose(files: &Files, variant: Option<&str>) -> Result<(Files, Files), String> {
    let mut files = files.clone();
    if let Some(variant) = variant {
        let variant = variant.replace('\\', "/");
        let variant = if variant.trim_matches('/').is_empty() { "." } else { variant.trim_matches('/') };
        files.retain(|path, _| inside(variant, path));
        if files.is_empty() {
            return Err(format!("There is no folder {variant} in the download."));
        }
    }
    let found = roots(&files);
    if found.len() > 1 {
        let listed: Vec<&str> = found.keys().map(String::as_str).collect();
        return Err(format!("This download has several versions of the mod, choose one: {}.", listed.join(", ")));
    }
    let Some((_, placed)) = found.into_iter().next() else { return Ok((Files::new(), files)) };
    let mut used = Files::new();
    let mut taken: HashSet<PathBuf> = HashSet::new();
    for (path, sources) in placed {
        let first = std::fs::read(&sources[0]).map_err(|error| format!("{path}: {error}"))?;
        for other in &sources[1..] {
            if std::fs::read(other).map_err(|error| format!("{path}: {error}"))? != first {
                return Err(format!("{path} is in both DOF and DOF_patch with different content."));
            }
        }
        taken.extend(sources.iter().cloned());
        used.insert(path, sources[0].clone());
    }
    let rest = files.into_iter().filter(|(_, file)| !taken.contains(file)).collect();
    Ok((used, rest))
}

/// a key from the file's name, the whole path when another item has that name
fn key_for(path: &str, taken: &HashSet<String>) -> Result<String, String> {
    let short = Path::new(path).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let key = if taken.contains(&short) { path.to_string() } else { short };
    if taken.contains(&key) {
        return Err(format!("{path}: no name is left for it in the package."));
    }
    Ok(key)
}

// ---- parts and looks ----------------------------------------------------------------------------------------------------

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn kind_of(number: u32) -> Option<Kind> {
    LOOK_KINDS.into_iter().find(|kind| *kind as u32 == number)
}

/// has a field of the id the value that stands for any (parts.rs part_id: kind 15, number 0x1FF, variant 0xFF, sex 3, letter 15, digit 15)
fn is_wildcard(id: u32) -> bool {
    id & 15 == 15 || id >> 4 & 0x1FF == 0x1FF || id >> 13 & 0xFF == 0xFF || id >> 21 & 3 == 3 || id >> 23 & 15 == 15 || id >> 27 & 15 == 15
}

/// the plain id of a look's id for a slot, none for empty or any ids and those of another kind; part_v* ids count as the plain ones
fn plain_id(id: u32, kind: Kind) -> Option<u32> {
    if id == 0 || id == u32::MAX || is_wildcard(id) {
        return None;
    }
    let plain = if (1 + SHOWN..=5 + SHOWN).contains(&(id & 15)) { id - SHOWN } else { id };
    (plain & 15 == kind as u32).then_some(plain)
}

/// where the game has a part's model: chara/hair_424a/hair_424a.jmdl, but faces are textures in one folder
fn model_path(kind: Kind, name: &str, ending: &str) -> String {
    if kind == Kind::Face {
        format!("chara/face/{name}{ending}.jtex")
    } else {
        format!("chara/{name}/{name}{ending}.jmdl")
    }
}

/// the fields most of the game's rows have, as usual_fields in parts.rs
fn usual_fields(kind: Kind) -> [u8; PART_FIELDS] {
    let mut fields = [0; PART_FIELDS];
    let (ones, last) = match kind {
        Kind::Body => (5..6, 6),
        Kind::Leg => (5..6, u32::MAX),
        _ => (5..15, u32::MAX),
    };
    fields[ones].fill(1);
    fields[PART_FIELDS - 4..].copy_from_slice(&last.to_le_bytes());
    fields
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// {part id: its fields} in the part tables of a root.jarc, or of the only one in a zip
fn part_rows(source: &Path) -> Result<HashMap<u32, [u8; PART_FIELDS]>, String> {
    let shown = source.display();
    let root = if has_extension(source, "zip") {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(source).map_err(|error| format!("{shown}: {error}"))?).map_err(|error| format!("{shown}: {error}"))?;
        let names: Vec<String> = (0..zip.len())
            .filter_map(|index| zip.by_index_raw(index).ok().and_then(|entry| entry.name().ok().map(|name| name.to_string())))
            .filter(|name| name.rsplit('/').next().is_some_and(|last| last.eq_ignore_ascii_case("root.jarc")))
            .collect();
        let [name] = &names[..] else { return Err(format!("{shown} has {} files called root.jarc, not one: unpack the right one.", names.len())) };
        let mut bytes = Vec::new();
        zip.by_name(name).map_err(|error| format!("{shown}: {error}"))?.take(MAX_FILE).read_to_end(&mut bytes).map_err(|error| format!("{shown}: {error}"))?;
        bytes
    } else {
        std::fs::read(source).map_err(|error| format!("{shown}: {error}"))?
    };
    let mut rows = HashMap::new();
    for kind in LOOK_KINDS {
        let path = format!("chara/param/part_{}.bin", kind.name());
        let table = jarc::find(&root, &path).map_err(|error| format!("{shown}: {error}"))?.ok_or_else(|| format!("{shown} is not the game's root.jarc: it has no {path}."))?;
        for row in table.chunks_exact(PART_ROW) {
            rows.insert(word(row, 0), row[4..].try_into().expect("a row has PART_FIELDS after its id"));
        }
    }
    Ok(rows)
}

// ---- repairs ----------------------------------------------------------------------------------------------------------------

/// a model of a character's part, in a download or a package: those are what model_repair.rs knows
fn is_character_model(path: &str) -> bool {
    let is_inside = |folder: &str| path.to_ascii_lowercase().split('/').any(|part| part == folder);
    has_extension(Path::new(path), "jmdl") && (is_inside("chara") || is_inside("parts") || kind_of_model(path).is_some())
}

/// An installed mod once more, with the models as they should be, for its maker or whoever asks. It stays the same mod and version, everything
/// else in the zip is copied as it is. What was done
pub fn save_repaired(rom: &Path, data_dir: &Path, id: &str, target: &Path) -> Result<String, String> {
    let game = OpenGame::open(rom)?;
    let ramps = model_repair::ramps_of(&game.file(model_repair::WHOLE_MODEL)?);
    let (package, title) = super::library::zip_of(data_dir, id)?;
    if std::fs::canonicalize(&package).ok().is_some_and(|own| std::fs::canonicalize(target).is_ok_and(|other| own == other)) {
        return Err("Choose another name: this is the zip the loader uses.".into());
    }
    let count = repair_zip(&package, target, &ramps)?;
    Ok(format!("{} of {title} {} repaired. The copy is {}.", if count == 1 { "1 model".into() } else { format!("{count} models") },
        if count == 1 { "is" } else { "are" }, target.display()))
}

/// how many models were repaired; writes nothing when there was none
fn repair_zip(package: &Path, target: &Path, ramps: &[Vec<u8>]) -> Result<usize, String> {
    let bad = |error: &dyn std::fmt::Display| format!("{} can't be written: {error}", target.display());
    let mut name = target.file_name().unwrap_or_default().to_owned();
    name.push(".partial");
    let partial = target.with_file_name(name);
    let result = (|| {
        let mut zip = super::open_zip(std::fs::File::open(package).map_err(|error| format!("{}: {error}", package.display()))?)?;
        let mut repaired = zip::ZipWriter::new(std::fs::File::create(&partial).map_err(|error| bad(&error))?);
        let mut count = 0;
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index).map_err(|error| error.to_string())?;
            let name = entry.name().map_err(|error| error.to_string())?.to_string();
            let whole = if is_character_model(&name) && entry.size() <= MAX_FILE {
                let mut model = Vec::new();
                std::io::Read::read_to_end(&mut entry, &mut model).map_err(|error| format!("{name}: {error}"))?;
                model_repair::whole(&model, ramps)
            } else {
                None
            };
            drop(entry);
            match whole {
                Some(model) => {
                    let options = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
                    repaired.start_file(name, options.compression_method(zip::CompressionMethod::Deflated)).map_err(|error| bad(&error))?;
                    std::io::Write::write_all(&mut repaired, &model).map_err(|error| bad(&error))?;
                    count += 1;
                }
                None => {
                    let entry = zip.by_index_raw(index).map_err(|error| error.to_string())?;
                    repaired.raw_copy_file(entry).map_err(|error| bad(&error))?;
                }
            }
        }
        repaired.finish().map_err(|error| bad(&error))?;
        if count == 0 {
            return Err("Nothing in this mod can be repaired.".to_string());
        }
        super::read(&partial).map_err(|error| format!("The repaired copy can't be read back, this is a bug: {error}"))?;
        std::fs::rename(&partial, target).map_err(|error| bad(&error))?;
        Ok(count)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

// ---- the package --------------------------------------------------------------------------------------------------------

/// mod.json first, 1980 dates, deflate. The file gets its name when the reader has read it back, so a package that can't be read
/// never replaces one
fn write_package(manifest: &Manifest, files: &[(String, Content)], out: &Path) -> Result<(), String> {
    let mut partial = out.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    let result = (|| {
        write_zip(manifest, files, &partial)?;
        let text = |error: &dyn std::fmt::Display| format!("The package that was made can't be read back, this is a bug: {error}");
        super::read(&partial).map_err(|error| text(&error))?;
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&partial).map_err(|error| text(&error))?).map_err(|error| text(&error))?;
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index).map_err(|error| text(&error))?;
            std::io::copy(&mut entry, &mut std::io::sink()).map_err(|error| text(&error))?;
        }
        drop(zip);
        std::fs::rename(&partial, out).map_err(|error| format!("{} can't be written: {error}", out.display()))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

fn write_zip(manifest: &Manifest, files: &[(String, Content)], path: &Path) -> Result<(), String> {
    let bad = |error: &dyn std::fmt::Display| format!("{} can't be written: {error}", path.display());
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).map_err(|error| bad(&error))?);
    let options = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    let deflated = options.compression_method(zip::CompressionMethod::Deflated).compression_level(Some(9));
    // pictures are already compressed
    let stored = options.compression_method(zip::CompressionMethod::Stored);
    let json = serde_json::to_string_pretty(manifest).map_err(|error| bad(&error))? + "\n";
    zip.start_file("mod.json", deflated).map_err(|error| bad(&error))?;
    std::io::Write::write_all(&mut zip, json.as_bytes()).map_err(|error| bad(&error))?;
    let mut written = HashSet::new();
    for (name, file) in files {
        if !written.insert(name.as_str()) {
            continue;
        }
        zip.start_file(name, if name.ends_with(".png") { stored } else { deflated }).map_err(|error| bad(&error))?;
        let file = match file {
            Content::File(file) => file,
            Content::Made(bytes) => {
                std::io::Write::write_all(&mut zip, bytes).map_err(|error| bad(&error))?;
                continue;
            }
        };
        let mut source = std::fs::File::open(file).map_err(|error| format!("{} can't be read: {error}", file.display()))?;
        std::io::copy(&mut source, &mut zip).map_err(|error| format!("{} can't be added: {error}", file.display()))?;
    }
    zip.finish().map_err(|error| bad(&error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// a folder of made-up files that is gone with the test
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let folder = std::env::temp_dir().join(format!("zakuro-converter-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Scratch(folder)
        }

        fn put(&self, path: &str, content: &[u8]) -> PathBuf {
            let target = self.0.join(path);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(&target, content).unwrap();
            target
        }

        fn out(&self) -> PathBuf {
            self.0.with_extension("zip") // not in the folder: that is read as the mod
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
            let _ = std::fs::remove_file(self.out());
        }
    }

    fn game() -> GameFiles {
        GameFiles::from_paths(
            [
                "chara/body_23_l0_f_a_0/body_23_l0_f_a_0.jmdl",
                "chara/face/face_126a.jtex",
                "chara/hair_257a/hair_257a.jmdl",
                "chara/leg_08_b0_m_a_0/leg_08_b0_m_a_0.jmdl",
                "sound/voice/Same.awb",
                "battle/a/unique.bin",
                "battle/b/twice.bin",
                "battle/c/twice.bin",
            ]
            .map(String::from),
        )
    }

    fn details(name: &str) -> Details {
        Details { name: name.into(), version: "1.0.0".into(), ..Details::default() }
    }

    fn manifest(zip: &Path) -> serde_json::Value {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
        assert_eq!(archive.by_index(0).unwrap().name().unwrap(), "mod.json");
        serde_json::from_reader(archive.by_name("mod.json").unwrap()).unwrap()
    }

    fn item<'a>(manifest: &'a serde_json::Value, key: &str) -> &'a serde_json::Value {
        manifest["items"].as_array().unwrap().iter().find(|item| item["key"] == key).unwrap_or_else(|| panic!("no item {key}: {manifest}"))
    }

    fn content(zip: &Path, name: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap().by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
        bytes
    }

    fn open(folder: &Scratch) -> Download {
        Download::open(&folder.0, &game()).unwrap()
    }

    /// a look with the parts' names in their places
    fn look(names: [&str; 5]) -> Vec<u8> {
        let mut look = vec![0u8; LOOK_SIZE];
        for (slot, name) in names.iter().enumerate() {
            let id = part_id(name).unwrap_or(0);
            look[LOOK_PARTS_AT + slot * 4..][..4].copy_from_slice(&id.to_le_bytes());
        }
        look
    }

    #[test]
    fn game_folder_tree_replaces_files_and_reads_back() {
        let folder = Scratch::new("tree");
        folder.put("Mod/DOF/chara/face/FACE_126A.jtex", b"face");
        folder.put("Mod/DOF_patch/chara/body_23_l0_f_a_0/body_23_l0_f_a_0.jmdl", b"body");
        folder.put("Mod/DOF/chara/hair_999a/hair_999a.jmdl", b"not the game's");
        folder.put("Mod/Thumbs.db", b"junk");
        let download = open(&folder);
        assert_eq!(download.details.name, folder.0.file_name().unwrap().to_string_lossy());
        assert!(download.variants.is_empty());
        let done = download.convert(&game(), &details("Android 21"), &Choices::default(), &folder.out()).unwrap();
        assert_eq!(done.items, 2);
        assert_eq!(done.left_out, ["chara/hair_999a/hair_999a.jmdl: not a file of the game"]);
        let made = manifest(&done.zip);
        assert_eq!(made["game"], "2.2.0");
        assert_eq!(made["id"].as_str().unwrap().len(), 36);
        let face = item(&made, "face_126a");
        assert_eq!((face["path"].as_str(), face["place"].as_str()), (Some("chara/face/face_126a.jtex"), Some("replace")));
        assert_eq!(content(&done.zip, "files/chara/face/face_126a.jtex"), b"face");
        // the finished package is what the loader reads
        assert!(super::super::read(&done.zip).is_ok());
    }

    /// a model with one of the three textures it says it has goes into the package whole, or as it was if the maker wants that; the copy of
    /// an installed mod is repaired too
    #[test]
    fn models_are_repaired() {
        let texture = |fill: u8| [&b"jIMG"[..], &0x100u32.to_le_bytes(), &[fill; 0xF8]].concat();
        let model = |count: u16, textures: &[Vec<u8>]| {
            let mut model = vec![0; 0x80];
            model[..4].copy_from_slice(b"jMDL");
            model[4..8].copy_from_slice(&0x80u32.to_le_bytes());
            model[0x14..0x18].copy_from_slice(&0x40u32.to_le_bytes());
            model[0x42..0x44].copy_from_slice(&count.to_le_bytes());
            [model, textures.concat()].concat()
        };
        let (damaged, whole) = (model(3, &[texture(9)]), model(3, &[texture(9), texture(1), texture(2)]));
        let game = GameFiles { ramps: model_repair::ramps_of(&model(3, &[texture(7), texture(1), texture(2)])), ..game() };
        let folder = Scratch::new("repair");
        let name = "files/chara/body_23_l0_f_a_0/body_23_l0_f_a_0.jmdl";
        folder.put("Mod/DOF/chara/body_23_l0_f_a_0/body_23_l0_f_a_0.jmdl", &damaged);
        folder.put("Mod/DOF/chara/face/face_126a.jtex", b"face");
        let download = open(&folder);
        assert_eq!(download.problems.iter().map(|problem| problem.is_serious).collect::<Vec<_>>(), [false]);
        let done = download.convert(&game, &details("21"), &Choices { repair: true, ..Choices::default() }, &folder.out()).unwrap();
        assert_eq!(content(&done.zip, name), whole);
        assert!(done.notes.iter().any(|note| note.starts_with("Repaired: body_23_l0_f_a_0.jmdl has only 1 of the 3 textures")), "{:?}", done.notes);
        assert!(repair_zip(&done.zip, &folder.0.join("none.zip"), &game.ramps).is_err() && !folder.0.join("none.zip").exists());

        let as_it_was = download.convert(&game, &details("21"), &Choices::default(), &folder.out()).unwrap();
        assert_eq!(content(&as_it_was.zip, name), damaged);
        assert!(as_it_was.notes.iter().any(|note| note.starts_with("Not repaired")));
        let copy = folder.0.join("copy.zip");
        assert_eq!(repair_zip(&as_it_was.zip, &copy, &game.ramps), Ok(1));
        assert_eq!((content(&copy, name), content(&copy, "files/chara/face/face_126a.jtex")), (whole, b"face".to_vec()));
        assert_eq!(manifest(&copy), manifest(&as_it_was.zip));
        // a package isn't converted once more
        assert!(Download::open(&copy, &game).is_err_and(|error| error.contains("mod package already")));
    }

    /// a new one that starts as a character with these parts
    fn new_character(look: Vec<u8>) -> NewCharacter {
        let like = Character { id: 0x520, number: Some(64), name: "Goku".into(), look: "025a".into(), look_file: look };
        NewCharacter { wearer: Some(like.clone()), like, name: "Android 21".into(), avatar: None }
    }

    #[test]
    fn changed_models_make_a_new_character() {
        let folder = Scratch::new("new");
        folder.put("Mod/DOF/chara/face/face_126a.jtex", b"face");
        folder.put("Mod/DOF/chara/body_23_l0_f_a_0/body_23_l0_f_a_0.jmdl", b"body");
        let download = open(&folder);
        let new = new_character(look(["body_23_l0_f_a_0", "", "", "", ""]));
        assert_eq!(download.likely(&game(), &[new.like.clone()]).map(|character| character.id), Some(0x520));
        assert!(download.parts(&game(), Some(&new)).is_empty());
        let choices = Choices { new: Some(new), ..Choices::default() };
        let done = download.convert(&game(), &details("21"), &choices, &folder.out()).unwrap();
        let made = manifest(&done.zip);
        let character = item(&made, "character_android_21");
        assert_eq!((character["like"].as_str(), character["name"].as_str()), (Some("0x520"), Some("Android 21")));
        // the base's own look, w/ the mod's parts
        assert!(character["look"]["file"].is_null());
        assert_eq!(character["look"]["parts"], serde_json::json!({ "body": "@body_23_l0_f_a_0", "face": "@face_126a" }));
        let body = item(&made, "body_23_l0_f_a_0");
        assert_eq!((body["type"].as_str(), body["replace"].as_str(), body["place"].as_str()), (Some("part"), Some("body_23_l0_f_a_0"), None));
        // nothing replaces a file of the game
        assert!(made["items"].as_array().unwrap().iter().all(|item| item["type"] != "file"));
    }

    #[test]
    fn it_can_start_as_one_and_dress_as_another() {
        let folder = Scratch::new("dressed");
        folder.put("Mod/DOF/chara/body_23_l0_f_a_0/body_23_l0_f_a_0.jmdl", b"body");
        let mut worn = look(["body_23_l0_f_a_0", "", "", "", ""]);
        (worn[LOOK_GENDER], worn[LOOK_RACE]) = (1, 2);
        let mut new = new_character(worn.clone());
        new.like = Character { id: 0x20, number: Some(4), name: "Goku".into(), look: "002a".into(), look_file: look(["", "", "", "", ""]) };
        let done = open(&folder).convert(&game(), &details("21"), &Choices { new: Some(new), ..Choices::default() }, &folder.out()).unwrap();
        let made = manifest(&done.zip);
        let character = item(&made, "character_android_21");
        assert_eq!(character["like"], "0x20");
        assert_eq!(content(&done.zip, character["look"]["file"].as_str().unwrap()), worn);
        assert_eq!(character["fields"], serde_json::json!([
            { "at": 6, "type": "u8", "value": 2 }, { "at": 8, "type": "u8", "value": 1 }, { "at": 7, "type": "u8", "value": 0 }
        ]));
    }

    #[test]
    fn a_second_body_comes_along() {
        let folder = Scratch::new("spare");
        folder.put("Kuu/Majin Kuu.bin", &look(["body_25_a1_m_c_0", "", "", "hair_426a", ""]));
        for name in ["King Kuu body", "Majin Kuu body", "Kuu hair"] {
            folder.put(&format!("Kuu/{name}.jmdl"), name.as_bytes());
        }
        let download = open(&folder);
        let new = new_character(look(["", "", "", "", ""]));
        let parts = download.parts(&game(), Some(&new));
        let guesses: Vec<_> = parts.iter().map(|part| part.file.as_deref()).collect();
        assert_eq!(guesses, [Some("Kuu/Majin Kuu body.jmdl"), Some("Kuu/Kuu hair.jmdl")]);
        let choices = Choices { new: Some(new), parts, ..Choices::default() };
        let done = download.convert(&game(), &details("Kuu"), &choices, &folder.out()).unwrap();
        let made = manifest(&done.zip);
        let spare: Vec<_> = made["items"].as_array().unwrap().iter().filter(|item| item["type"] == "part" && item["name"].is_null()).collect();
        let [spare] = spare[..] else { panic!("{spare:?}") };
        assert_eq!(spare["kind"], "body");
        assert_eq!(content(&done.zip, spare["file"].as_str().unwrap()), b"King Kuu body");
    }

    #[test]
    fn an_avatar_makes_a_new_character() {
        let folder = Scratch::new("avatar");
        let mut avatar = vec![0xFF; AVATAR_SIZE];
        let body = part_id("body_23_l0_f_a_0").unwrap() + SHOWN;
        avatar[AVATAR_PARENTS..][..4].copy_from_slice(&0x520u32.to_le_bytes());
        avatar[AVATAR_PARTS..][..4].copy_from_slice(&body.to_le_bytes());
        avatar[AVATAR_COLOURS..][..4].copy_from_slice(&[0, 255, 51, 255]);
        avatar[AVATAR_COLOURS + 14 * 4] = 2;
        folder.put("KF.avt", &avatar);
        folder.put("body_23_l0_f_a_0.jmdl", b"body");
        let download = open(&folder);
        let mut new = new_character(look(["", "", "", "", ""]));
        assert_eq!(download.likely(&game(), &[new.like.clone()]).map(|character| character.id), Some(0x520));
        new.avatar = Some(download.avatars[0].clone());
        let choices = Choices { new: Some(new), ..Choices::default() };
        let done = download.convert(&game(), &details("KF"), &choices, &folder.out()).unwrap();
        let made = manifest(&done.zip);
        assert_eq!(made["items"].as_array().unwrap().len(), 2);
        let character = item(&made, "character_android_21");
        assert_eq!(character["look"]["parts"]["body"], "@body_23_l0_f_a_0");
        let look = content(&done.zip, character["look"]["file"].as_str().unwrap());
        assert_eq!((look.len(), word(&look, LOOK_PARTS_AT), look[LOOK_SIZE_AT]), (LOOK_SIZE, body, 2));
        assert_eq!([0x20, 0x24, 0x28].map(|at| f32::from_bits(word(&look, at))), [0.0, 1.0, 0.2]);
    }

    #[test]
    fn a_shown_part_has_several_plain_ones() {
        let shown = part_id("body_23_l0_f_a_0").unwrap() + SHOWN;
        let mut files = game();
        files.shown.insert(shown, [0x11, 0x21, 0x31, 0x41, 0x51, 0x61]);
        let mut look = vec![0; LOOK_SIZE];
        look[LOOK_PARTS_AT..][..4].copy_from_slice(&shown.to_le_bytes());
        let mut first = |gender, race, other| {
            (look[GENDER], look[RACE], look[OTHER_PARTS]) = (gender, race, other);
            let found = files.parts_of(&look, 0);
            assert_eq!(found.len(), 6);
            found[0]
        };
        // (gender, race, other): a Namekian, women, men; a male Saiyan (0, 0) got the Namekian's until 2026-12-31
        assert_eq!([first(0, 4, 0), first(1, 4, 0), first(1, 1, 0), first(1, 0, 0)], [0x31, 0x31, 0x21, 0x21]);
        assert_eq!([first(0, 0, 0), first(0, 1, 0), first(0, 3, 0)], [0x11; 3]);
        assert_eq!([first(0, 0, 1), first(1, 1, 1), first(0, 4, 1)], [0x41, 0x51, 0x61]);
    }

    #[test]
    fn two_versions_need_a_choice() {
        let folder = Scratch::new("variants");
        folder.put("A/DOF/chara/face/face_126a.jtex", b"a");
        folder.put("B/DOF/chara/face/face_126a.jtex", b"b");
        let download = open(&folder);
        assert_eq!(download.variants, ["A", "B"]);
        let error = download.convert(&game(), &details("X"), &Choices::default(), &folder.out()).err().unwrap();
        assert!(error.contains("several versions") && error.contains("A, B"), "{error}");
        let choices = Choices { variant: Some("B".into()), ..Choices::default() };
        let done = download.convert(&game(), &details("X"), &choices, &folder.out()).unwrap();
        assert_eq!(content(&done.zip, "files/chara/face/face_126a.jtex"), b"b");
        let wrong = Choices { variant: Some("C".into()), ..Choices::default() };
        assert!(download.convert(&game(), &details("X"), &wrong, &folder.out()).err().unwrap().contains("no folder C"));
    }

    #[test]
    fn loose_files_go_by_name_when_the_game_has_it_once() {
        let folder = Scratch::new("loose");
        folder.put("same.AWB", b"voice");
        folder.put("sub/unique.bin", b"u");
        folder.put("twice.bin", b"t");
        folder.put("nothing.txt", b"n");
        let done = open(&folder).convert(&game(), &details("Loose"), &Choices::default(), &folder.out()).unwrap();
        let made = manifest(&done.zip);
        assert_eq!(item(&made, "Same")["path"], "sound/voice/Same.awb");
        assert_eq!(item(&made, "unique")["path"], "battle/a/unique.bin");
        assert_eq!(done.left_out, ["nothing.txt: not a file of the game", "twice.bin: the game has 2 files of this name"]);
    }

    #[test]
    fn same_path_with_other_content_in_both_cpks_is_refused() {
        let folder = Scratch::new("both");
        folder.put("DOF/chara/face/face_126a.jtex", b"one");
        folder.put("DOF_patch/chara/face/face_126a.jtex", b"two");
        let error = open(&folder).convert(&game(), &details("X"), &Choices::default(), &folder.out()).err().unwrap();
        assert!(error.contains("both DOF and DOF_patch"), "{error}");
        // the same content is one file
        folder.put("DOF_patch/chara/face/face_126a.jtex", b"one");
        assert_eq!(open(&folder).convert(&game(), &details("X"), &Choices::default(), &folder.out()).unwrap().items, 1);
    }

    #[test]
    fn nothing_for_the_game_is_an_error_and_leaves_no_zip() {
        let folder = Scratch::new("nothing");
        folder.put("readme.txt", b"hello");
        let error = open(&folder).convert(&game(), &details("X"), &Choices::default(), &folder.out()).err().unwrap();
        assert!(error.contains("Nothing in this download"), "{error}");
        assert!(!folder.out().exists());
        let nameless = open(&folder).convert(&game(), &details(" "), &Choices::default(), &folder.out()).err().unwrap();
        assert!(nameless.contains("name"));
        let mut odd = details("X");
        odd.version = "1.0".into();
        assert!(open(&folder).convert(&game(), &odd, &Choices::default(), &folder.out()).err().unwrap().contains("version"));
    }

    #[test]
    fn a_look_with_parts_guesses_and_converts() {
        let folder = Scratch::new("look");
        // the leg is a v id of a leg the game has, the others are new
        let wanted = ["body_25_c0_m_c_0", "leg_08_b0_m_a_0", "head_25_a1_m_c_0", "hair_438a", "face_410a"];
        let mut bytes = look(wanted);
        let shown = word(&bytes, LOOK_PARTS_AT + 4) + SHOWN;
        bytes[LOOK_PARTS_AT + 4..][..4].copy_from_slice(&shown.to_le_bytes());
        folder.put("Cellin.bin", &bytes);
        folder.put("models/Cell body.jmdl", b"b");
        folder.put("models/cell head.jmdl", b"h");
        folder.put("models/hair_438a.jmdl", b"hair");
        folder.put("models/hat.jmdl", b"decoy");
        folder.put("models/face_410a.jtex", b"f");
        folder.put("models/face_410a_em.jtex", b"e");
        folder.put("models/other.jtex", b"o");
        let download = open(&folder);
        assert_eq!(download.look.as_deref(), Some("Cellin.bin"));
        let guesses = download.parts(&game(), None);
        let named: Vec<(&str, Option<&str>)> = guesses.iter().map(|part| (part.part.as_str(), part.file.as_deref())).collect();
        // the exact name beats the word "hat"; _em is never offered; two models for one word would be no guess
        assert_eq!(
            named,
            [
                ("body_25_c0_m_c_0", Some("models/Cell body.jmdl")),
                ("head_25_a1_m_c_0", Some("models/cell head.jmdl")),
                ("hair_438a", Some("models/hair_438a.jmdl")),
                ("face_410a", Some("models/face_410a.jtex"))
            ]
        );
    }

    #[test]
    fn parts_and_look_are_made_into_items() {
        let folder = Scratch::new("parts");
        let wanted = ["body_25_c0_m_c_0", "leg_08_b0_m_a_0", "head_25_a1_m_c_0", "hair_438a", "face_410a"];
        folder.put("Cellin.bin", &look(wanted));
        folder.put("models/Cell body.jmdl", b"b");
        folder.put("models/hair_438a.jmdl", b"hair");
        folder.put("models/face_410a.jtex", b"f");
        folder.put("models/face_410a_em.jtex", b"e");
        folder.put("models/face_410a_mm.jtex", b"m");
        let download = open(&folder);
        let guesses = download.parts(&game(), None);
        assert_eq!(guesses.iter().map(|part| part.part.as_str()).collect::<Vec<_>>(), ["body_25_c0_m_c_0", "head_25_a1_m_c_0", "hair_438a", "face_410a"]);
        let mut choices = Choices { character: Some("074a".into()), parts: guesses, ..Choices::default() };
        assert_eq!(choices.parts[1].file, None);
        let done = download.convert(&game(), &details("Cellin"), &choices, &folder.out()).unwrap();
        let made = manifest(&done.zip);
        assert_eq!(made["items"].as_array().unwrap().len(), 4);
        assert_eq!(item(&made, "face_410a")["em"], "files/parts/face_410a_em.jtex");
        assert_eq!(item(&made, "face_410a")["mm"], "files/parts/face_410a_mm.jtex");
        assert_eq!(item(&made, "hair_438a")["kind"], "hair");
        // no table file: the usual row, so no fields
        assert!(item(&made, "body_25_c0_m_c_0").get("fields").is_none());
        let look_item = item(&made, "look_074a");
        assert_eq!(look_item["parts"]["body"], "@body_25_c0_m_c_0");
        assert_eq!(look_item["parts"]["hair"], "@hair_438a");
        assert!(look_item["parts"].get("head").is_none() && look_item["parts"].get("leg").is_none());
        assert!(done.notes.iter().any(|note| note.contains("head_25_a1_m_c_0") && note.contains("no model was chosen")), "{:?}", done.notes);
        assert_eq!(content(&done.zip, "files/looks/074a.bin"), look(wanted));
        assert!(super::super::read(&done.zip).is_ok());
        // a look needs a character, parts need a look
        let bad = Choices { character: Some("12 3".into()), ..Choices::default() };
        assert!(download.convert(&game(), &details("Cellin"), &bad, &folder.out()).err().unwrap().contains("can't be a character"));
        choices.character = None;
        assert!(download.convert(&game(), &details("Cellin"), &choices, &folder.out()).err().unwrap().contains("which character"));
    }

    #[test]
    fn avatars_and_textures_become_items() {
        let folder = Scratch::new("extras");
        folder.put("Gogito KF.avt", &vec![7; AVATAR_SIZE]);
        folder.put("short.avt", &[1; 10]);
        folder.put("tex/tex1_64x64_0123456789ABCDEF_5.png", b"png");
        folder.put("tex2/tex1_64x64_0123456789ABCDEF_5.png", b"png");
        folder.put("tex2/tex1_32x32_FEDCBA9876543210_5.png", b"png2");
        let done = open(&folder).convert(&game(), &details("Extras"), &Choices::default(), &folder.out()).unwrap();
        assert_eq!(done.items, 3);
        assert_eq!(done.left_out, [format!("short.avt: not an avatar, it has 10 bytes instead of {AVATAR_SIZE}")]);
        let made = manifest(&done.zip);
        let avatar = item(&made, "Gogito KF");
        assert_eq!((avatar["type"].as_str(), avatar["name"].as_str(), avatar["file"].as_str()), (Some("avatar"), Some("Gogito KF"), Some("files/avatars/Gogito_KF.avt")));
        assert_eq!(item(&made, "tex1_32x32_FEDCBA9876543210_5")["file"], "files/textures/tex1_32x32_FEDCBA9876543210_5.png");
        assert!(super::super::read(&done.zip).is_ok());
        // the same name with other content is refused
        folder.put("tex2/tex1_64x64_0123456789ABCDEF_5.png", b"other");
        assert!(open(&folder).convert(&game(), &details("Extras"), &Choices::default(), &folder.out()).err().unwrap().contains("Two textures"));
    }

    #[test]
    fn a_folder_with_an_archive_takes_its_texts() {
        let folder = Scratch::new("archive");
        let zip = folder.put("1757400480_Some-Mod.zip", b"");
        {
            let mut writer = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
            let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            writer.start_file("Some Mod/DOF/chara/face/face_126a.jtex", stored).unwrap();
            writer.write_all(b"face").unwrap();
            writer.finish().unwrap();
        }
        folder.put("Some Mod - page.url", b"[InternetShortcut]\r\nURL=https://example.com/mods/some\r\n");
        folder.put("Readme.TXT", "\u{feff}  Does things.\r\n".as_bytes());
        let download = open(&folder);
        assert_eq!(download.details.source, "https://example.com/mods/some");
        assert_eq!(download.details.description, "Does things.");
        assert_eq!(download.details.version, "1.0.0");
        let done = download.convert(&game(), &download.details.clone(), &Choices::default(), &folder.out()).unwrap();
        let made = manifest(&done.zip);
        assert_eq!(made["source"], "https://example.com/mods/some");
        assert_eq!(made["description"], "Does things.");
        assert!(made.get("author").is_none());
        // the archive alone: the page number comes off its name, and the unpacked folder is gone with the download
        let alone = Download::open(&zip, &game()).unwrap();
        assert_eq!(alone.details.name, "Some-Mod");
        assert_eq!(alone.details.source, "");
        let unpacked = alone._unpacked.root.clone();
        assert!(unpacked.is_dir());
        drop(alone);
        assert!(!unpacked.exists());
        // two archives: say which
        folder.put("other.rar", b"x");
        let error = Download::open(&folder.0, &game()).err().unwrap();
        assert!(error.contains("more than one archive") && error.contains("other.rar") && error.contains("Some-Mod.zip"), "{error}");
        // a bad url scheme is not taken
        folder.put("Some Mod - page.url", b"URL=javascript:alert(1)\r\n");
        std::fs::remove_file(folder.0.join("other.rar")).unwrap();
        assert_eq!(open(&folder).details.source, "");
    }

    #[test]
    fn author_is_read_from_the_page() {
        // as videogamemods.com has it (2026-12): the meta tag, and JSON-LD further down
        let page = r#"<meta name="description" content="x"/><meta name="author" content="gobekli_pepe"/><script>{"author":{"@type":"Person","name":"other"}}</script>"#;
        assert_eq!(author_in_page(page).as_deref(), Some("gobekli_pepe"));
        assert_eq!(author_in_page(r#"<meta content='Jack &amp; Co' name='Author'>"#).as_deref(), Some("Jack & Co"));
        assert_eq!(author_in_page(r#"{"author":{"@type":"Person","name":"Jack TheHacka","url":"u"}}"#).as_deref(), Some("Jack TheHacka"));
        assert_eq!(author_in_page(r#"<meta name="author" content=""><p>nothing</p>"#), None);
        assert_eq!(author_from_page("javascript:alert(1)"), None);
    }

    #[test]
    fn unpacked_lists_every_file() {
        let folder = Scratch::new("files");
        folder.put("a/b/one.txt", b"1");
        folder.put("two.txt", b"2");
        let files = Unpacked::open(&folder.0).unwrap().files();
        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|path| path.is_absolute() && path.is_file()));
        assert!(folder.0.is_dir());
    }

    #[test]
    #[cfg(windows)]
    fn unpacking_ends_at_the_limit() {
        let folder = Scratch::new("limit");
        let (archive, target) = (folder.0.join("large.zip"), folder.0.join("out"));
        std::fs::create_dir(&target).unwrap();
        // a gigabyte of zeros is a megabyte in a zip
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        zip.start_file("zeros.bin", zip::write::SimpleFileOptions::default()).unwrap();
        let zeros = vec![0u8; 1 << 24];
        (0..64).for_each(|_| std::io::Write::write_all(&mut zip, &zeros).unwrap());
        zip.finish().unwrap();
        let tar = Path::new(&std::env::var_os("SystemRoot").unwrap_or_default()).join("System32").join("tar.exe");
        let mut command = std::process::Command::new(tar);
        command.arg("-xf").arg(&archive).arg("-C").arg(&target);
        let error = finish_unpacking(command, &target, 20 << 20).err().unwrap();
        assert!(error.contains("holds more than"), "{error}");
        let left = size_so_far(&target);
        assert!(left < 900 << 20, "{left} bytes were unpacked before it stopped");
    }

    #[test]
    fn a_large_archive_may_hold_more() {
        assert_eq!(most_unpacked(4 << 20), 2 << 30);
        assert_eq!(most_unpacked(4 << 30), 40 << 30);
        assert_eq!(most_unpacked(u64::MAX), u64::MAX);
    }

    /// a texture pack from the web through all steps up to the pictures the game reads: FUSIONS_LARGE_PACK=<the archive>, needs three times its size
    #[test]
    #[ignore = "needs a texture pack"]
    fn a_large_pack_from_the_web() {
        goes_through(Path::new(&std::env::var_os("FUSIONS_LARGE_PACK").expect("FUSIONS_LARGE_PACK is the archive")), "web", 0);
    }

    /// more than 4 GB, where a zip needs other fields (zip64)
    #[test]
    #[ignore = "writes 14 GB"]
    fn a_pack_of_more_than_4_gb() {
        let folder = Scratch::new("more-than-4-gb");
        let mut picture = vec![0u8; 4 << 20];
        for number in 0..1200u64 {
            picture[..8].copy_from_slice(&number.to_le_bytes());
            folder.put(&format!("00040000001AA900/tex1_1024x1024_{number:016X}_5.png"), &picture);
        }
        goes_through(&folder.0, "4gb", 4 << 30);
    }

    /// converts it, reads the package and writes its pictures as for the game; each one's checksum is looked at
    fn goes_through(source: &Path, name: &str, more_than: u64) {
        let work = Scratch::new(&format!("through-{name}"));
        let (package, data) = (work.0.join("pack.zip"), work.0.join("data"));
        let download = Download::open(source, &game()).unwrap();
        let pictures = download.files.keys().filter(|path| textures::name_of(path).is_some()).count();
        assert!(pictures > 0);
        download.convert(&game(), &details("Large pack"), &Choices::default(), &package).unwrap();
        drop(download);
        assert!(std::fs::metadata(&package).unwrap().len() > more_than);
        let read = super::super::read(&package).unwrap();
        assert_eq!(read.textures.len(), pictures);
        let id = read.id.clone();
        textures::unpack(&data, &[read]);
        let written = crate::mods::dir(&data, super::super::game()).join("textures/packages").join(id);
        assert!(written.join("package.txt").is_file(), "not all pictures were written");
        assert_eq!(std::fs::read_dir(&written).unwrap().count(), pictures + 1);
    }

    #[test]
    fn a_broken_archive_is_a_sentence() {
        let folder = Scratch::new("broken");
        let broken = folder.put("broken.zip", b"this is not a zip");
        let error = Download::open(&broken, &game()).err().unwrap();
        assert!(error.contains("can't be unpacked"), "{error}");
        let text = folder.put("notes.txt", b"x");
        assert!(Download::open(&text, &game()).err().unwrap().contains("not a folder, zip, rar or 7z"));
    }

    #[test]
    fn ids_are_uuid_version_4_and_differ() {
        let (one, two) = (new_id(), new_id());
        assert_ne!(one, two);
        assert!(one.as_bytes()[14] == b'4' && "89ab".contains(one.as_bytes()[19] as char), "{one}");
    }

    #[test]
    fn part_ids_of_a_look() {
        let id = part_id("leg_08_b0_m_a_0").unwrap();
        assert_eq!(plain_id(id + SHOWN, Kind::Leg), Some(id));
        assert_eq!(plain_id(id, Kind::Body), None);
        assert_eq!(plain_id(0, Kind::Leg), None);
        assert_eq!(plain_id(u32::MAX, Kind::Leg), None);
        assert_eq!(plain_id(id | 0x1FF << 4, Kind::Leg), None);
        assert_eq!(usual_fields(Kind::Body)[5], 1);
        assert_eq!(&usual_fields(Kind::Leg)[PART_FIELDS - 4..], &[0xFF; 4]);
    }

    /// the player's own games, DBF_GAMES=<rom>;<rom>..., of any region, with or without an update beside them
    #[test]
    fn real_games_have_names() {
        let Ok(games) = std::env::var("DBF_GAMES") else { return };
        for rom in games.split(';').map(Path::new) {
            let (files, characters, _) = read_game(rom).unwrap();
            let named = characters.iter().filter(|one| !one.name.is_empty()).count();
            println!("{}: {named} of {} characters have a name, the first is {}", rom.display(), characters.len(), characters[0].name);
            assert!(named > 900 && files.paths.len() > 1000);
            let mut title = zakuro_fs::Title::load(rom).unwrap();
            if let Some(update) = update_beside(rom, title.program_id()) {
                title.attach_update(zakuro_fs::Update::load(&update).unwrap());
            }
            let find = |path: &str| {
                let titles = title.update().map(|update| &update.title).into_iter().chain([&title]);
                titles.into_iter().find_map(|title| title.cpk_file(rom, path).unwrap())
            };
            let root = find(parts::ROOT).unwrap();
            let tables = jarc::files(&root).unwrap();
            // a mod's changed tables go into the other languages' archives as they are (Tables::changed_in)
            for (_, path) in parts::OTHER_ROOTS {
                let Some(other) = find(path) else { continue };
                let other = jarc::files(&other).unwrap();
                let differ = |(name, content): &(&String, &&[u8])| other.get(*name) != Some(*content);
                let differ: Vec<_> = tables.iter().filter(differ).map(|(name, _)| name.as_str()).collect();
                println!("{path}: {differ:?} differ");
            }
        }
    }
}

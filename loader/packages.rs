//! mod packages: zips w/ a mod.json, made by modkit/modpack.py, in the data folder's mods folder
//! nothing is unpacked or written, the game's CPKs are given their changed files straight from the zips (zakuro-fs/src/cpk_layer.rs)
//! mods/mods.json has the order and what is off: a mod further down wins over those above it, one it doesn't name is on and comes last
//! format: docs/mod-packages.md; put into Zakuro by fix_zakuro.py

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Deserialize;
use zakuro_fs::cpk_layer::{CpkFile, FileData};

/// the game the packages are for, Dragon Ball Fusions (USA)
pub const GAME: u64 = 0x0004_0000_001A_A900;
/// the version of mod.json and mods.json this reads
const FORMAT: u32 = 1;
/// far more than any file of the game (the largest, sound/bgm.awb, has 142 MB), so a broken or hostile zip can't fill the memory
const MAX_FILE: u64 = 256 << 20;
const MAX_INSTRUCTIONS: u64 = 16 << 20;

/// mod.json, a field this version doesn't know means the package needs a newer one
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)] // author, source and the like are for people
struct Instructions {
    format: u32,
    id: String,
    name: String,
    version: String,
    game: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    packed_by: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    credits: String,
    #[serde(default)]
    description: String,
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[allow(dead_code)]
enum Item {
    /// a whole file of the game's CPKs
    File {
        key: String,
        /// its path in the CPK
        path: String,
        /// its path in the zip
        file: String,
        /// "replace" a file the game has, or a "new" one
        place: Place,
    },
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Place {
    Replace,
    New,
}

#[derive(Deserialize, Default)]
struct Order {
    format: u32,
    mods: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    #[serde(default = "on")]
    enabled: bool,
}

fn on() -> bool {
    true
}

struct Package {
    path: PathBuf,
    id: String,
    title: String,
    version: [u32; 3],
    files: Vec<CpkFile>,
}

/// a file in a zip
struct Zipped {
    /// the zip, for messages, and the file's name in it
    name: String,
    zip: Arc<Mutex<File>>,
    /// where its bytes are in the zip, and how many
    at: u64,
    packed: u64,
    size: u32,
    crc: u32,
    deflated: bool,
    /// unpacked, from the first time the game reads it
    content: OnceLock<Vec<u8>>,
}

impl Zipped {
    fn stored(&self) -> std::io::Result<Vec<u8>> {
        let mut bytes = vec![0; self.packed as usize];
        let mut zip = self.zip.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        zip.seek(SeekFrom::Start(self.at))?;
        zip.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn unpacked(&self) -> std::io::Result<Vec<u8>> {
        let bytes = self.stored()?;
        let content = if self.deflated {
            let mut content = Vec::with_capacity(self.size as usize);
            flate2::read::DeflateDecoder::new(&bytes[..]).take(self.size as u64 + 1).read_to_end(&mut content)?;
            content
        } else {
            bytes
        };
        let mut crc = flate2::Crc::new();
        crc.update(&content);
        if content.len() != self.size as usize || crc.sum() != self.crc {
            return Err(std::io::Error::other("it is damaged"));
        }
        Ok(content)
    }
}

impl FileData for Zipped {
    fn size(&self) -> u32 {
        self.size
    }

    fn read(&self, at: u64, out: &mut [u8]) {
        let content = self.content.get_or_init(|| {
            self.unpacked().unwrap_or_else(|error| {
                log::error!("mods: {} can't be read: {error}", self.name);
                Vec::new()
            })
        });
        let start = (at as usize).min(content.len());
        let count = out.len().min(content.len() - start);
        out[..count].copy_from_slice(&content[start..start + count]);
        out[count..].fill(0);
    }
}

/// what the mods that are on change in the game's CPKs, one file per path, empty for other games
pub fn load(data_dir: &Path, program_id: u64) -> Vec<CpkFile> {
    let folder = data_dir.join("mods");
    let mut zips: Vec<PathBuf> = match std::fs::read_dir(&folder) {
        Ok(entries) if program_id == GAME => entries.flatten().map(|entry| entry.path()).filter(|path| is_zip(path)).collect(),
        _ => return Vec::new(),
    };
    zips.sort();
    let order = order(&folder.join("mods.json"));
    let off: HashSet<&str> = order.mods.iter().filter(|entry| !entry.enabled).map(|entry| entry.id.as_str()).collect();

    // the highest version of each mod
    let mut packages: Vec<Package> = Vec::new();
    for zip in zips {
        let package = match read(&zip) {
            Ok(package) => package,
            Err(error) => {
                log::warn!("mods: {} is left out: {error}", zip.display());
                continue;
            }
        };
        match packages.iter_mut().find(|other| other.id == package.id) {
            Some(other) => {
                let (used, left) = if package.version > other.version { (&package, &*other) } else { (&*other, &package) };
                log::warn!("mods: {} is left out, {} is the same mod", left.path.display(), used.path.display());
                if package.version > other.version {
                    *other = package;
                }
            }
            None => packages.push(package),
        }
    }
    let place = |package: &Package| order.mods.iter().position(|entry| entry.id == package.id).unwrap_or(usize::MAX);
    packages.sort_by_key(place);

    let mut files: Vec<CpkFile> = Vec::new();
    let mut owners: HashMap<String, (usize, String)> = HashMap::new();
    for package in packages {
        if off.contains(package.id.as_str()) {
            log::info!("mods: {} is off", package.title);
            continue;
        }
        log::info!("mods: {}, {} files, from {}", package.title, package.files.len(), package.path.display());
        for file in package.files {
            match owners.get_mut(&file.path.to_ascii_uppercase()) {
                Some((index, owner)) => {
                    log::info!("mods: {} of {owner} is overridden by {}", file.path, package.title);
                    files[*index] = file;
                    *owner = package.title.clone();
                }
                None => {
                    owners.insert(file.path.to_ascii_uppercase(), (files.len(), package.title.clone()));
                    files.push(file);
                }
            }
        }
    }
    files
}

fn is_zip(path: &Path) -> bool {
    path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("zip")) && path.is_file()
}

fn order(path: &Path) -> Order {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::warn!("mods: {}: {error}, all mods are on", path.display());
            }
            return Order::default();
        }
    };
    match serde_json::from_str::<Order>(&text) {
        Ok(order) if order.format == FORMAT => order,
        Ok(order) => {
            log::warn!("mods: {} has format {}, this program reads {FORMAT}, all mods are on", path.display(), order.format);
            Order::default()
        }
        Err(error) => {
            log::warn!("mods: {}: {error}, all mods are on", path.display());
            Order::default()
        }
    }
}

/// three whole numbers w/ dots
fn version(text: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = text.split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

fn read(path: &Path) -> Result<Package, String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let mut zip = zip::ZipArchive::new(File::open(path).map_err(|e| text(&e))?).map_err(|e| text(&e))?;
    let mut json = String::new();
    zip.by_name("mod.json")
        .map_err(|_| "it has no mod.json, so it isn't a mod package".to_owned())?
        .take(MAX_INSTRUCTIONS)
        .read_to_string(&mut json)
        .map_err(|e| text(&e))?;
    let json = json.trim_start_matches('\u{feff}');
    // the format first: a newer one may have fields this doesn't know
    let format = serde_json::from_str::<serde_json::Value>(json).map_err(|e| format!("mod.json: {e}"))?["format"].as_u64();
    if format != Some(FORMAT as u64) {
        return Err(format!("mod.json's format is not {FORMAT}, it needs another version of this program"));
    }
    let instructions: Instructions = serde_json::from_str(json).map_err(|e| format!("mod.json: {e}"))?;
    let number = version(&instructions.version).ok_or("mod.json: the version is not three numbers with dots")?;
    if instructions.game != "2.2.0" {
        return Err(format!("it is for version {} of the game, this is 2.2.0", instructions.game));
    }
    // a second handle: the game reads from it as long as it runs
    let shared = Arc::new(Mutex::new(File::open(path).map_err(|e| text(&e))?));
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for item in instructions.items {
        let Item::File { path: target, file, place, .. } = item;
        if !is_game_path(&target) {
            return Err(format!("{target:?} is not a path in the game's files"));
        }
        if !seen.insert(target.to_ascii_uppercase()) {
            return Err(format!("{target} is in mod.json twice"));
        }
        let entry = zip.by_name(&file).map_err(|error| format!("{file}: {error}"))?;
        let deflated = match entry.compression() {
            zip::CompressionMethod::Stored => false,
            zip::CompressionMethod::Deflated => true,
            other => return Err(format!("{file} is compressed with {other}, only Deflate is supported")),
        };
        if entry.size() > MAX_FILE || entry.compressed_size() > MAX_FILE {
            return Err(format!("{file} is too large"));
        }
        let zipped = Zipped {
            name: format!("{} in {}", file, path.display()),
            zip: shared.clone(),
            at: entry.data_start().ok_or_else(|| format!("{file} can't be found in the zip"))?,
            packed: entry.compressed_size(),
            size: entry.size() as u32,
            crc: entry.crc32(),
            deflated,
            content: OnceLock::new(),
        };
        files.push(CpkFile { path: target, add: place == Place::New, data: Arc::new(zipped) });
    }
    let title = format!("{} {}", instructions.name, instructions.version);
    Ok(Package { path: path.to_owned(), id: instructions.id, title, version: number, files })
}

/// a plain relative path w/ the characters the game's own have
fn is_game_path(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
        && path.bytes().all(|byte| byte.is_ascii_graphic() && !b"\\:*?\"<>|".contains(&byte))
}

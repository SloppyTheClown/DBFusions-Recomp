//! recipes: a mod package w/o the mod's own files, to share how somebody else's mod is packed but not the mod
//! recipe.json lists the missing files by size and SHA-1; they come from the original download of whoever installs it
//! looks (the list of a character's parts) are in the recipe itself: the converter often takes one out of a table, no download has it as a file
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use super::converter::Unpacked;
use super::parts::LOOK_SIZE;
use super::{instructions, library, Item};

const RECIPE: &str = "recipe.json";
const INSTRUCTIONS: &str = "mod.json";
const FORMAT: u32 = 1;
/// recipe.json of a pack w/ tens of thousands of textures has a few MB
const MAX_RECIPE: u64 = 64 << 20;

#[derive(Serialize, Deserialize)]
struct Recipe {
    format: u32,
    files: BTreeMap<String, Original>,
}

#[derive(Serialize, Deserialize)]
struct Original {
    sha1: String,
    size: u64,
    /// a look's bytes in hex
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content: Option<String>,
}

/// can a package have a file w/ this name? it is only ever the name of an entry in a zip
fn is_entry(name: &str) -> bool {
    name != INSTRUCTIONS && !name.contains(['\\', ':']) && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn to_hex(content: &[u8]) -> String {
    content.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// None when it isn't a look
fn look_from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() != 2 * LOOK_SIZE || !text.is_ascii() {
        return None;
    }
    (0..LOOK_SIZE).map(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).ok()).collect()
}

/// what the player is told when the download is asked for
pub struct About {
    pub name: String,
    pub source: String,
}

fn hash(mut content: impl Read) -> Result<String, String> {
    let (mut sha, mut block) = (Sha1::new(), vec![0; 1 << 16]);
    loop {
        match content.read(&mut block).map_err(|error| error.to_string())? {
            0 => return Ok(to_hex(&sha.finalize())),
            size => sha.update(&block[..size]),
        }
    }
}

fn open(path: &Path) -> Result<zip::ZipArchive<File>, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    super::open_zip(file)
}

pub fn is_recipe(path: &Path) -> bool {
    open(path).is_ok_and(|zip| zip.index_for_name(RECIPE).is_some())
}

pub fn about(path: &Path) -> Result<About, String> {
    let (says, _) = instructions(&mut open(path)?)?;
    Ok(About { name: says.name, source: says.source })
}

/// a zip that only gets its name when it is complete
fn write_zip(target: &Path, write: impl FnOnce(&mut zip::ZipWriter<File>) -> Result<(), String>) -> Result<(), String> {
    let mut name = target.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    let unfinished = target.with_file_name(name);
    let text = |error: &dyn std::fmt::Display| format!("{}: {error}", target.display());
    let result = File::create(&unfinished).map_err(|e| text(&e)).and_then(|file| {
        let mut zip = zip::ZipWriter::new(file);
        write(&mut zip)?;
        zip.finish().map_err(|e| text(&e))?.sync_all().map_err(|e| text(&e))?;
        std::fs::rename(&unfinished, target).map_err(|e| text(&e))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&unfinished);
    }
    result
}

fn add(zip: &mut zip::ZipWriter<File>, name: &str, mut content: impl Read) -> Result<(), String> {
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file(name, options).map_err(|error| error.to_string())?;
    std::io::copy(&mut content, zip).map(drop).map_err(|error| format!("{name}: {error}"))
}

/// an installed mod as a recipe
pub fn save(data_dir: &Path, id: &str, target: &Path) -> Result<String, String> {
    let (package, title) = library::zip_of(data_dir, id)?;
    let mut package = open(&package)?;
    let (says, _) = instructions(&mut package)?;
    let looks: Vec<&String> = says
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Look { file, .. } => file.as_ref(),
            Item::Character { look: Some(look), .. } => look.file.as_ref(),
            _ => None,
        })
        .collect();
    let mut recipe = Recipe { format: FORMAT, files: BTreeMap::new() };
    let mut json = Vec::new();
    for index in 0..package.len() {
        let mut entry = package.by_index(index).map_err(|error| error.to_string())?;
        let name = entry.name().map_err(|error| error.to_string())?.to_string();
        if name == INSTRUCTIONS {
            entry.read_to_end(&mut json).map_err(|error| error.to_string())?;
        } else if !entry.is_dir() {
            let size = entry.size();
            let original = if size == LOOK_SIZE as u64 && looks.contains(&&name) {
                let mut look = Vec::new();
                entry.read_to_end(&mut look).map_err(|error| error.to_string())?;
                Original { sha1: hash(look.as_slice())?, size, content: Some(to_hex(&look)) }
            } else {
                Original { sha1: hash(entry)?, size, content: None }
            };
            recipe.files.insert(name, original);
        }
    }
    let missing = recipe.files.values().filter(|file| file.content.is_none()).count();
    if missing == 0 {
        return Err(format!("{title} has no files of its own, share its zip instead"));
    }
    write_zip(target, |zip| {
        add(zip, INSTRUCTIONS, json.as_slice())?;
        add(zip, RECIPE, serde_json::to_string_pretty(&recipe).map_err(|error| error.to_string())?.as_bytes())
    })?;
    Ok(format!("The recipe of {title} is saved, {} files have to come from the original download.", missing))
}

/// the finished package, w/ the files found in the download, whatever they are called there
pub fn complete(recipe: &Path, download: &Path, target: &Path) -> Result<(), String> {
    let mut zip = open(recipe)?;
    let (says, _) = instructions(&mut zip)?;
    let read = |zip: &mut zip::ZipArchive<File>, name: &str| -> Result<Vec<u8>, String> {
        let mut content = Vec::new();
        let entry = zip.by_name(name).map_err(|error| format!("{name}: {error}"))?;
        entry.take(MAX_RECIPE).read_to_end(&mut content).map_err(|error| format!("{name}: {error}"))?;
        Ok(content)
    };
    let json = read(&mut zip, INSTRUCTIONS)?;
    let recipe: Recipe = serde_json::from_slice(&read(&mut zip, RECIPE)?).map_err(|error| format!("{RECIPE}: {error}"))?;
    if recipe.format != FORMAT {
        return Err(format!("{RECIPE}'s format is not {FORMAT}, it needs another version of this program"));
    }
    if let Some(bad) = recipe.files.keys().find(|name| !is_entry(name)) {
        return Err(format!("{RECIPE}: {bad:?} can't be the name of a file"));
    }

    let mut looks: HashMap<&String, Vec<u8>> = HashMap::new();
    for (name, file) in &recipe.files {
        if let Some(text) = &file.content {
            let look = look_from_hex(text).filter(|look| hash(look.as_slice()).is_ok_and(|sha1| sha1 == file.sha1));
            looks.insert(name, look.ok_or_else(|| format!("{RECIPE}: the look {name} is damaged"))?);
        }
    }
    let wanted = || recipe.files.iter().filter(|(_, file)| file.content.is_none());

    let unpacked = Unpacked::open(download)?;
    // only files w/ a size that is looked for are read
    let sizes: std::collections::HashSet<u64> = wanted().map(|(_, file)| file.size).collect();
    let mut found: HashMap<String, PathBuf> = HashMap::new();
    for path in unpacked.files() {
        if std::fs::metadata(&path).is_ok_and(|about| sizes.contains(&about.len())) {
            let sha1 = hash(File::open(&path).map_err(|error| error.to_string())?)?;
            found.entry(sha1).or_insert(path);
        }
    }
    let missing: Vec<&String> = wanted().filter(|(_, file)| !found.contains_key(&file.sha1)).map(|(name, _)| name).collect();
    if let Some(first) = missing.first() {
        return Err(format!(
            "this is not the download {} {} was made from, {} of {} files are not in it, such as {first}",
            says.name,
            says.version,
            missing.len(),
            wanted().count()
        ));
    }
    write_zip(target, |zip| {
        add(zip, INSTRUCTIONS, json.as_slice())?;
        for (name, file) in &recipe.files {
            if let Some(look) = looks.get(name) {
                add(zip, name, look.as_slice())?;
                continue;
            }
            let mut content = File::open(&found[&file.sha1]).map_err(|error| format!("{name}: {error}"))?;
            add(zip, name, &mut content)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_looks_are_checked() {
        assert!(is_entry("files/parts/Tora hair no scouter.jmdl"));
        for bad in ["../x", "/x", "a//b", "c:/x", "a\\..\\b", "mod.json", "a/./b", ""] {
            assert!(!is_entry(bad), "{bad}");
        }
        assert_eq!(look_from_hex(&"a5".repeat(LOOK_SIZE)).unwrap(), [0xA5; LOOK_SIZE]);
        assert!(look_from_hex(&"a5".repeat(LOOK_SIZE - 1)).is_none());
        assert!(look_from_hex(&"g5".repeat(LOOK_SIZE)).is_none());
    }

    #[test]
    fn a_recipe_gets_its_files_back() {
        let data = std::env::temp_dir().join(format!("zakuro-recipes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("mods")).unwrap();
        let id = "11111111-1111-4111-8111-111111111111";
        let json = format!(
            r#"{{"format": 1, "id": "{id}", "name": "One", "version": "1.0.0", "game": "2.2.0", "source": "here", "items": [
                {{"type": "part", "key": "hair", "kind": "hair", "file": "files/odd hair", "replace": "hair_001a", "place": "replace"}},
                {{"type": "look", "key": "look", "character": "025a", "file": "files/look"}}]}}"#
        );
        let package = data.join("mods/One-1.0.0.zip");
        write_zip(&package, |zip| {
            add(zip, INSTRUCTIONS, json.as_bytes())?;
            add(zip, "files/odd hair", &b"a model"[..])?;
            add(zip, "files/look", &[0xA5; LOOK_SIZE][..])
        })
        .unwrap();

        let recipe = data.join("recipe.zip");
        save(&data, id, &recipe).unwrap();
        assert!(is_recipe(&recipe) && !is_recipe(&package));
        assert_eq!(about(&recipe).unwrap().source, "here");
        assert!(open(&recipe).unwrap().by_name("files/odd hair").is_err());

        let (download, finished) = (data.join("download"), data.join("finished.zip"));
        std::fs::create_dir_all(download.join("some folder")).unwrap();
        std::fs::write(download.join("some folder/x.bin"), "b model").unwrap();
        assert!(complete(&recipe, &download, &finished).unwrap_err().contains("not the download"));
        assert!(!finished.exists());
        std::fs::write(download.join("some folder/y.bin"), "a model").unwrap();
        complete(&recipe, &download, &finished).unwrap();
        let mut content = String::new();
        open(&finished).unwrap().by_name("files/odd hair").unwrap().read_to_string(&mut content).unwrap();
        assert_eq!(content, "a model");
        let mut look = Vec::new();
        open(&finished).unwrap().by_name("files/look").unwrap().read_to_end(&mut look).unwrap();
        assert_eq!(look, [0xA5; LOOK_SIZE]);
        std::fs::remove_dir_all(&data).unwrap();
    }
}

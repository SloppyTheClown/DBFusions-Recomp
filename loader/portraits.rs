//! sharp portraits: the game's character icons are 48x70 pixels, photos its developers took of the models. The game still has their
//! camera, so while a menu is open it takes the same photos again, one character after the other (mods/character_pictures), Zakuro
//! keeps them as large as it draws (zakuro-gpu's photo.rs), and here they become the pictures that stand in for the icons
//! they are made on the player's PC from the player's game, and kept in <data>/portraits
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use zakuro_fs::cpk_layer::CpkFile;
use zakuro_gpu::photo::{self, Photo};

use super::characters::{BASE, BASE_LOOK, BASE_NUMBER, BASE_ROW, LOOK_ARCHIVE, NO_NUMBER};
use super::parts::{self, crc32, word, ROOT};
use super::pictures::{on_card, without_background};
use super::jarc;

const FOLDER: &str = "portraits";
/// in a base_param row, both a byte: 0 male, 1 female; and the build, 0 normal, 1 stout, 2 huge. The icons show the standing pose for
/// them: with that all 1,034 characters' photos match their icon (Tools/analysis/menu_pictures/portrait_compare.py, 2026-12-25)
const BASE_SEX: usize = 8;
const BASE_BUILD: usize = 9;
/// the icon's file: a header, then 64x128 pixels as ETC1A4, of which the game shows the top left 48x70
const HEADER: usize = 0x80;
const ICON_SIZE: usize = HEADER + 64 * 128;
const ICON: (usize, usize) = (64, 128);
const SHOWN: (usize, usize) = (48, 70);
/// where the icon's top left corner is in the photo of 96x160, in which it is twice as large; measured in the same comparison
const CORNER: (usize, usize) = (2, 12);
const PHOTO_PER_ICON: usize = 2;
/// how many times the icon's size a picture has: as many as Zakuro draws, at least the lower one if the photo has it
const TIMES: std::ops::RangeInclusive<usize> = 4..=8;
/// a character whose photo doesn't come out is left alone after so many
const MOST_TRIES: u8 = 3;
/// pictures of a character as other mods make it that are kept besides the present one: switching a mod off and on again takes no photo
const KEPT: usize = 3;
/// in motion_change_param.bin: u32 motion, then for whom and which clip. The photos show motion 0
const MOTION_ROW: usize = 16;
const MOTION: u32 = 0;

/// what the game's code needs to know for a photo
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    /// the CRC32 of the look's name
    pub look: u32,
    pub sex: u8,
    pub build: u8,
}

struct Portrait {
    wish: Wish,
    /// the file's name up to the size: the look's name and what the picture depends on
    name: String,
    /// how many times the icon's size the picture there is has, 0: none yet
    times: usize,
    tries: u8,
}

#[derive(Default)]
struct Studio {
    folder: PathBuf,
    /// in the Character List's order
    portraits: Vec<Portrait>,
    /// the portrait for an icon, by photo::icon_hash
    icons: HashMap<u64, usize>,
    /// the player wants them
    on: bool,
    /// the game goes on from a state saved with other mods
    paused: bool,
    /// how many times the console's size Zakuro draws
    scale: usize,
    /// the photo the game takes now, by its place in portraits
    now: Option<usize>,
    /// the pictures being written; the next photo waits for the last one's
    writing: Option<std::sync::mpsc::Receiver<(usize, usize)>>,
    /// where to look for the next one, all before it are done
    first: usize,
    /// the icons on the screen without a picture go first
    asked: Vec<usize>,
}

static STUDIO: Mutex<Option<Studio>> = Mutex::new(None);
/// the looks whose icon is a photo of ours too, see pictures.rs. A mod's own drawing stays as it is
/// by the CRC32 of the look's name: that name
static PHOTOGRAPHED: Mutex<BTreeMap<u32, String>> = Mutex::new(BTreeMap::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// the names of the looks of new characters that come without a picture
pub(super) fn set_photographed(looks: impl Iterator<Item = String>) {
    *lock(&PHOTOGRAPHED) = looks.map(|name| (crc32(name.as_bytes()), name)).collect();
}

/// the looks' files with their names, by the CRC32 of that; archive: configure.jarc, which has them by id
/// a file starts with the look's name, but a new character's look is a copy that still starts with the other one's: that one is known
/// by its id. (Until 2026-12-25 no new character got a sharp portrait because of that.)
fn looks_by_name<'a>(archive: &'a [u8], new: &BTreeMap<u32, String>) -> Result<HashMap<u32, (String, &'a [u8])>, String> {
    let new: HashMap<String, &String> = new.values().map(|name| (format!("{:08X}", crc32(format!("{name}.bin").as_bytes())), name)).collect();
    let named = |(id, look): (String, &'a [u8])| {
        let name = match new.get(&id) {
            Some(name) => (*name).clone(),
            None => String::from_utf8_lossy(look.split(|&byte| byte == 0).next().unwrap_or_default()).into_owned(),
        };
        (crc32(name.as_bytes()), (name, look))
    };
    Ok(jarc::files(archive)?.into_iter().map(named).collect())
}

fn icon_path(index: usize) -> String {
    format!("ui/picture/char_icon_{index:04}.jtex")
}

fn content(file: &CpkFile) -> Vec<u8> {
    let mut content = vec![0; file.data.size() as usize];
    file.data.read(0, &mut content);
    content
}

/// the game starts w/ these files of mods; read: files of the game before them
pub fn begin(data_dir: &Path, files: &[CpkFile], read: &dyn Fn(&[String]) -> Vec<Option<Vec<u8>>>) {
    let start = std::time::Instant::now();
    let studio = Studio::open(data_dir.join(FOLDER), files, read);
    match &studio {
        Ok(studio) => {
            let done = studio.portraits.iter().filter(|portrait| portrait.times > 0).count();
            log::info!("portraits: {done} of {} are there, looked up in {} ms", studio.portraits.len(), start.elapsed().as_millis());
        }
        Err(error) => log::warn!("portraits: the game's icons stay, {error}"),
    }
    photo::show_none();
    *lock(&STUDIO) = studio.ok();
}

/// called whenever the settings may have changed; scale: how many times the console's size Zakuro draws, 0 without the host's GPU
pub fn set(on: bool, scale: u32) {
    let mut studio = lock(&STUDIO);
    let Some(studio) = studio.as_mut() else { return };
    let on = on && scale > 0;
    if studio.on != on {
        photo::keep(on);
        if on {
            studio.show_all();
        } else {
            photo::show_none();
            studio.now = None;
        }
    }
    if (studio.on, studio.scale) != (on, scale as usize) {
        (studio.on, studio.scale) = (on, scale as usize);
        studio.first = 0;
    }
}

/// the game goes on from a saved state. One saved with other mods still has their files' sizes in its memory, and a model that has
/// another size now crashes the game when it loads (No.43 Krillin with a mod's model, 2026-12-25). So no photos then that nobody asked for
pub fn state_loaded(from_other_mods: bool) {
    if let Some(studio) = lock(&STUDIO).as_mut() {
        studio.paused = from_other_mods;
    }
}

/// how many of the portraits there are, and how many there can be
pub fn progress() -> Option<(usize, usize)> {
    let studio = lock(&STUDIO);
    let studio = studio.as_ref()?;
    Some((studio.portraits.iter().filter(|portrait| portrait.times > 0).count(), studio.portraits.len()))
}

/// called after each frame of the game; finished: the look whose photo it is done with, whether it came out or not
/// returns the photo to take next, or that is still being taken
pub fn step(finished: Option<u32>) -> Option<Wish> {
    let mut studio = lock(&STUDIO);
    let studio = studio.as_mut()?;
    // one that wanted.txt asked for is of no use here
    let taken = photo::take();
    if let Some(look) = finished {
        studio.finish(look, taken);
    }
    if studio.paused { None } else { studio.next() }
}

/// the icon of a new character is another picture from now on, pixels: the whole file
pub(super) fn icon_changed(look: u32, file: &[u8]) {
    let mut studio = lock(&STUDIO);
    let Some(studio) = studio.as_mut().filter(|_| file.len() == ICON_SIZE) else { return };
    let Some(at) = studio.portraits.iter().position(|portrait| portrait.wish.look == look) else { return };
    if studio.icons.insert(photo::icon_hash(&file[HEADER..]), at) != Some(at) {
        studio.show(at);
    }
}

impl Studio {
    fn open(folder: PathBuf, files: &[CpkFile], read: &dyn Fn(&[String]) -> Vec<Option<Vec<u8>>>) -> Result<Studio, String> {
        let of_mods: HashMap<String, &CpkFile> = files.iter().map(|file| (file.path.to_ascii_lowercase(), file)).collect();
        let root = match of_mods.get(&ROOT.to_ascii_lowercase()) {
            Some(file) => Some(content(file)),
            None => read(&[ROOT.to_owned()]).pop().flatten(),
        };
        let root = root.ok_or("its tables can't be read")?;
        let photographed = lock(&PHOTOGRAPHED).clone();
        let looks = looks_by_name(jarc::find(&root, LOOK_ARCHIVE)?.ok_or("it has no looks")?, &photographed)?;
        let rows = jarc::find(&root, BASE)?.ok_or("it has no characters")?;

        let models = Models::new(&root, files)?;
        let mut characters: Vec<(u16, usize, Portrait)> = rows
            .chunks_exact(BASE_ROW)
            .enumerate()
            .filter_map(|(index, row)| {
                let number = u16::from_le_bytes([row[BASE_NUMBER], row[BASE_NUMBER + 1]]);
                let look = word(row, BASE_LOOK);
                // the hero's row names a look that isn't there, the game photographs the hero itself
                let (name, file) = looks.get(&look).filter(|(name, _)| number != NO_NUMBER && is_file_name(name))?;
                let (sex, build) = (row[BASE_SEX], row[BASE_BUILD]);
                let state = models.state(file, sex, build);
                let portrait = Portrait { wish: Wish { look, sex, build }, name: format!("{name}_{state:08x}"), times: 0, tries: 0 };
                Some((number, index, portrait))
            })
            .collect();
        characters.sort_by_key(|&(number, index, _)| (number, index));

        let paths: Vec<String> = characters.iter().map(|&(_, index, _)| icon_path(index)).collect();
        let of_game: Vec<String> = paths.iter().filter(|path| !of_mods.contains_key(*path)).cloned().collect();
        let mut of_game: HashMap<&String, Vec<u8>> = of_game.iter().zip(read(&of_game)).filter_map(|(path, file)| Some((path, file?))).collect();

        let mut studio = Studio { folder, ..Studio::default() };
        // the same icon for two looks doesn't tell which one is meant: a new character that shows another's until its photo is there
        // comes after that one, and the early version's fillers get none
        let mut unclear = BTreeSet::new();
        characters.sort_by_key(|&(number, index, _)| (of_mods.contains_key(&icon_path(index)), number));
        for (_, index, portrait) in characters {
            let path = icon_path(index);
            let (icon, is_new) = match of_mods.get(&path) {
                Some(file) if photographed.contains_key(&portrait.wish.look) => (content(file), true),
                Some(_) => continue,
                None => match of_game.remove(&path) {
                    Some(icon) => (icon, false),
                    None => continue,
                },
            };
            if icon.len() != ICON_SIZE {
                continue;
            }
            let hash = photo::icon_hash(&icon[HEADER..]);
            let at = studio.portraits.len();
            match studio.icons.get(&hash).map(|&other| studio.portraits[other].wish.look == portrait.wish.look) {
                Some(true) => continue,
                Some(false) if is_new => {}
                Some(false) => {
                    unclear.insert(hash);
                    continue;
                }
                None => {
                    studio.icons.insert(hash, at);
                }
            }
            studio.portraits.push(portrait);
        }
        for hash in unclear {
            studio.icons.remove(&hash);
        }
        // photos for pictures that would never be shown aren't taken
        let shown: BTreeSet<usize> = studio.icons.values().copied().collect();
        for (at, portrait) in studio.portraits.iter_mut().enumerate() {
            if !shown.contains(&at) && !photographed.contains_key(&portrait.wish.look) {
                portrait.tries = MOST_TRIES;
            }
        }
        studio.find_made();
        Ok(studio)
    }

    fn file(&self, at: usize, times: usize) -> PathBuf {
        self.folder.join(format!("{}_{times}.png", self.portraits[at].name))
    }

    /// the pictures of earlier runs
    fn find_made(&mut self) {
        let by_name: HashMap<String, usize> = self.portraits.iter().enumerate().map(|(at, portrait)| (portrait.name.clone(), at)).collect();
        for entry in std::fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Some((name, times)) = name.to_str().and_then(|name| name.strip_suffix(".png")).and_then(|name| name.rsplit_once('_')) else {
                continue;
            };
            if let (Some(&at), Ok(times)) = (by_name.get(name), times.parse()) {
                self.portraits[at].times = self.portraits[at].times.max(times);
            }
        }
    }

    fn show(&self, at: usize) {
        let times = self.portraits[at].times;
        if times > 0 {
            for (&icon, _) in self.icons.iter().filter(|&(_, &of)| of == at) {
                photo::show(icon, self.file(at, times));
            }
        }
    }

    fn show_all(&self) {
        for (&icon, &at) in &self.icons {
            let times = self.portraits[at].times;
            if times > 0 {
                photo::show(icon, self.file(at, times));
            }
        }
    }

    fn is_wanted(&self, at: usize) -> bool {
        let portrait = &self.portraits[at];
        portrait.tries < MOST_TRIES && portrait.times < times_for(self.scale)
    }

    fn next(&mut self) -> Option<Wish> {
        if !self.on {
            return None;
        }
        if let Some(writing) = &self.writing {
            use std::sync::mpsc::TryRecvError;
            match writing.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => self.writing = None,
                Ok((at, times)) => {
                    self.writing = None;
                    let old = std::mem::replace(&mut self.portraits[at].times, times);
                    self.show(at);
                    if old > 0 {
                        let _ = std::fs::remove_file(self.file(at, old));
                    }
                }
            }
        }
        if let Some(at) = self.now {
            return Some(self.portraits[at].wish);
        }
        let asked: Vec<usize> = photo::asked().iter().filter_map(|icon| self.icons.get(icon).copied()).collect();
        if !asked.is_empty() {
            self.asked.retain(|at| !asked.contains(at));
            self.asked.splice(0..0, asked);
        }
        while let Some(&at) = self.asked.first() {
            if self.is_wanted(at) {
                break;
            }
            self.asked.remove(0);
        }
        while self.first < self.portraits.len() && !self.is_wanted(self.first) {
            self.first += 1;
        }
        self.now = self.asked.first().copied().or((self.first < self.portraits.len()).then_some(self.first));
        self.now.map(|at| self.portraits[at].wish)
    }

    fn finish(&mut self, look: u32, taken: Option<Photo>) {
        let Some(at) = self.now.take_if(|at| self.portraits[*at].wish.look == look) else { return };
        self.portraits[at].tries += 1;
        let Some(taken) = taken else { return };
        let times = times_for(taken.width / photo::SIZE.0 as usize);
        let (path, folder) = (self.file(at, times), self.folder.clone());
        let (sender, receiver) = std::sync::mpsc::channel();
        self.writing = Some(receiver);
        std::thread::spawn(move || {
            let (width, height) = (ICON.0 * times, ICON.1 * times);
            let Some(picture) = picture(&taken, times) else {
                log::warn!("portraits: the photo for {} is empty", path.display());
                return;
            };
            let unfinished = path.with_extension("part");
            let written = std::fs::create_dir_all(&folder)
                .and_then(|()| photo::write_png(&unfinished, width as u32, height as u32, &picture))
                .and_then(|()| std::fs::rename(&unfinished, &path));
            match written {
                Ok(()) => {
                    delete_old(&path);
                    let _ = sender.send((at, times));
                }
                Err(error) => log::warn!("portraits: {} can't be written: {error}", path.display()),
            }
        });
    }
}

/// a look's name goes into a file's name, and mods name looks as they like
fn is_file_name(name: &str) -> bool {
    !name.is_empty() && name.len() < 60 && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
}

/// the photo has twice the icon's pixels at the console's size already
fn times_for(scale: usize) -> usize {
    scale.clamp(*TIMES.start(), *TIMES.end()).min(PHOTO_PER_ICON * scale)
}

/// What a character's photo is made of besides the look, to know whose portrait a mod changes (user, 2026-12-25): only those of
/// characters that wear one of its parts are taken again. A file that is of no part, like the common motions, counts for everybody
struct Models<'a> {
    /// the rows of the part_v* and part_* tables, by their ids
    shown: HashMap<u32, &'a [u8]>,
    plain: HashMap<u32, &'a [u8]>,
    /// a part's name: the state of the files that mods have for it
    of_parts: HashMap<String, u32>,
    of_all: u32,
}

/// the part a file is of: chara/<part>/<any file>, or chara/face/<part>.jtex, w/ _em and _mm for eyes and brows
fn part_of(path: &str) -> Option<&str> {
    let (folder, file) = path.strip_prefix("chara/")?.split_once('/')?;
    let name = if folder == "face" {
        let stem = file.split('.').next()?;
        stem.strip_suffix("_em").or_else(|| stem.strip_suffix("_mm")).unwrap_or(stem)
    } else {
        folder
    };
    parts::part_id(name).map(|_| name)
}

impl<'a> Models<'a> {
    fn new(root: &'a [u8], files: &[CpkFile]) -> Result<Models<'a>, String> {
        let table = |name: &str| jarc::find(root, &format!("chara/param/{name}.bin")).map(Option::unwrap_or_default);
        let (mut shown, mut plain) = (HashMap::new(), HashMap::new());
        for kind in parts::KINDS.iter().filter(|kind| !kind.is_empty()) {
            let (rows, size) = if kind.starts_with('v') { (&mut shown, parts::SHOWN_ROW) } else { (&mut plain, parts::PART_ROW) };
            rows.extend(table(&format!("part_{kind}"))?.chunks_exact(size).map(|row| (word(row, 0), row)));
        }
        let mut all = vec![table("tall")?.to_vec(), jarc::find(root, "chara/common/anim.jmot")?.unwrap_or_default().to_vec()];
        all.extend(table("motion_change_param")?.chunks_exact(MOTION_ROW).filter(|row| word(row, 0) == MOTION).map(<[u8]>::to_vec));

        // by path, so the order of the mods only matters where they have the same file
        let mut own: Vec<(String, &CpkFile)> = files.iter().map(|file| (file.path.to_ascii_lowercase(), file)).collect();
        own.retain(|(path, _)| path.starts_with("chara/"));
        own.sort_by(|a, b| a.0.cmp(&b.0));
        let mut of_parts: HashMap<String, u32> = HashMap::new();
        for (path, file) in own {
            let of_file = |before: u32| crc32(&[&before.to_le_bytes()[..], path.as_bytes(), &crc32(&content(file)).to_le_bytes()].concat());
            match part_of(&path) {
                Some(part) => {
                    let state = of_parts.entry(part.to_owned()).or_default();
                    *state = of_file(*state);
                }
                // nothing of the game asks for a new one
                None if file.add => {}
                None => all.push(of_file(0).to_le_bytes().to_vec()),
            }
        }
        Ok(Models { shown, plain, of_parts, of_all: crc32(&all.concat()) })
    }

    /// another one for each photo that can come out of a look
    fn state(&self, look: &[u8], sex: u8, build: u8) -> u32 {
        let mut state = [look, &[sex, build], &self.of_all.to_le_bytes()].concat();
        // which of a row's parts is worn depends on race and sex; any of them counts, at worst that is a photo too many
        let worn = look.get(parts::LOOK_PARTS..).unwrap_or_default().chunks_exact(4).take(parts::SHOWN as usize).map(|id| word(id, 0));
        for id in worn {
            let row = self.shown.get(&id).copied().unwrap_or_default();
            state.extend_from_slice(row);
            let of_row = row.get(parts::SHOWN_PARTS).unwrap_or_default().chunks_exact(4).map(|id| word(id, 0));
            for id in std::iter::once(id).chain(of_row).filter(|&id| id != parts::NO_PART && id & 15 != 0) {
                let id = if id & 15 > parts::SHOWN { id - parts::SHOWN } else { id };
                state.extend_from_slice(self.plain.get(&id).copied().unwrap_or_default());
                if let Some(files) = self.of_parts.get(&parts::part_name(id)) {
                    state.extend_from_slice(&files.to_le_bytes());
                }
            }
        }
        crc32(&state)
    }
}

/// a picture's look, from "<look>_<state>_<times>.png"
fn look_of(path: &Path) -> Option<&str> {
    let (rest, times) = path.file_name()?.to_str()?.strip_suffix(".png")?.rsplit_once('_')?;
    let (look, state) = rest.rsplit_once('_')?;
    let is_one = times.bytes().all(|byte| byte.is_ascii_digit()) && state.len() == 8 && state.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_one.then_some(look)
}

/// deletes the oldest pictures of the look this new one is of
fn delete_old(new: &Path) {
    let (Some(look), Some(folder)) = (look_of(new), new.parent()) else { return };
    let paths = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut old: Vec<_> = paths
        .filter(|path| path != new && look_of(path) == Some(look))
        .map(|path| (std::fs::metadata(&path).and_then(|data| data.modified()).ok(), path))
        .collect();
    old.sort();
    for (_, path) in old.iter().rev().skip(KEPT) {
        let _ = std::fs::remove_file(path);
    }
}

/// the icon at so many times its size, RGBA, None when there is nobody in the photo
fn picture(photo: &Photo, times: usize) -> Option<Vec<u8>> {
    let mut clean = photo.texels.clone();
    let mut seen = false;
    for pixel in clean.chunks_exact_mut(4) {
        // the background that character_pictures.c sets
        let empty = pixel[..3] == [255, 0, 255];
        pixel[3] = if empty { 0 } else { 255 };
        seen |= !empty;
    }
    if !seen {
        return None;
    }
    let clean = without_background(&clean, (photo.width, photo.height));
    let scale = photo.width as f32 / photo::SIZE.0 as f32;
    let step = PHOTO_PER_ICON as f32 * scale / times as f32;
    let corner = (CORNER.0 as f32 * scale, CORNER.1 as f32 * scale);
    let width = ICON.0 * times;
    let mut picture = vec![0; width * ICON.1 * times * 4];
    for y in 0..SHOWN.1 * times {
        for x in 0..SHOWN.0 * times {
            let (mut sum, mut weights) = ([0.0f32; 4], 0.0);
            let (left, top) = (corner.0 + x as f32 * step, corner.1 + y as f32 * step);
            for from_y in top as usize..(top + step).ceil() as usize {
                for from_x in left as usize..(left + step).ceil() as usize {
                    let covered = |from: usize, start: f32| (from as f32 + 1.0).min(start + step) - (from as f32).max(start);
                    let weight = covered(from_x, left) * covered(from_y, top);
                    weights += weight;
                    // the icon reaches a little past the photo
                    if from_x >= photo.width || from_y >= photo.height {
                        continue;
                    }
                    let pixel = &clean[(from_y * photo.width + from_x) * 4..][..4];
                    let alpha = pixel[3] as f32 * weight;
                    for (sum, value) in sum.iter_mut().zip(&pixel[..3]) {
                        *sum += *value as f32 * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            if sum[3] > 0.0 {
                let colour = |channel: usize| (sum[channel] / sum[3]).round() as u8;
                let pixel = [colour(0), colour(1), colour(2), (sum[3] / weights * on_card(x, y, times)).round() as u8];
                picture[(y * width + x) * 4..][..4].copy_from_slice(&pixel);
            }
        }
    }
    Some(picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portrait(look: u32) -> Portrait {
        Portrait { wish: Wish { look, sex: 0, build: 0 }, name: format!("{look}a_0"), times: 0, tries: 0 }
    }

    #[test]
    fn a_new_look_is_known_by_its_id() {
        // the archive's own name, its size and no files yet
        let mut empty = vec![0; jarc::HEADER];
        empty[..4].copy_from_slice(b"jARC");
        empty[4..8].copy_from_slice(&(jarc::HEADER as u32).to_le_bytes());
        let file = |name: &str, content: &[u8]| jarc::Nameless {
            id: crc32(format!("{name}.bin").as_bytes()),
            order: crc32(name.as_bytes()),
            content: content.to_vec(),
        };
        // the new one is a copy of 025a with other parts
        let archive = jarc::add(&empty, &[file("025a", b"025a\0 old"), file("mod_1", b"025a\0 new")]).unwrap();
        let new = BTreeMap::from([(crc32(b"mod_1"), "mod_1".to_owned())]);
        let looks = looks_by_name(&archive, &new).unwrap();
        assert_eq!(looks.len(), 2);
        assert_eq!(looks[&crc32(b"mod_1")], ("mod_1".to_owned(), &b"025a\0 new"[..]));
        assert_eq!(looks[&crc32(b"025a")], ("025a".to_owned(), &b"025a\0 old"[..]));
    }

    #[test]
    fn a_file_is_of_a_part() {
        assert_eq!(part_of("chara/hair_115a/hair_115a.jmdl"), Some("hair_115a"));
        assert_eq!(part_of("chara/body_01_a0_m_a_0/any.jtex"), Some("body_01_a0_m_a_0"));
        assert_eq!(part_of("chara/face/face_406a_em.jtex"), Some("face_406a"));
        assert_eq!(part_of("chara/face/face_406a.jtex"), Some("face_406a"));
        for other in ["chara/common/dummy_black.jtex", "chara/face/dummy_face_mask.jtex", "chara/gigant/hlg/anim.jmot", "ui/hair_115a/a"] {
            assert_eq!(part_of(other), None, "{other}");
        }
    }

    #[test]
    fn a_mod_changes_only_who_wears_its_part() {
        let id = |name| parts::part_id(name).unwrap();
        // one wears the hair, one a row of hair that stands for it, one another hair
        let mut row = vec![0; parts::SHOWN_ROW];
        let shown = id("hair_300a") + parts::SHOWN;
        parts::put_word(&mut row, 0, shown);
        parts::put_word(&mut row, parts::SHOWN_PARTS.start + 4, id("hair_115a"));
        let look = |hair: u32| {
            let mut look = vec![0; parts::LOOK_SIZE];
            parts::put_word(&mut look, parts::LOOK_PARTS + 12, hair);
            look
        };
        let looks = [look(id("hair_115a")), look(shown), look(id("hair_116a"))];
        let states = |of_parts: &[(&str, u32)], of_all: u32| {
            let of_parts = of_parts.iter().map(|(name, state)| (name.to_string(), *state)).collect();
            let models = Models { shown: HashMap::from([(shown, &row[..])]), plain: HashMap::new(), of_parts, of_all };
            looks.each_ref().map(|look| models.state(look, 0, 0))
        };
        let changed = |a: [u32; 3], b: [u32; 3]| std::array::from_fn::<bool, 3, _>(|at| a[at] != b[at]);
        let before = states(&[], 1);
        assert_eq!(changed(before, states(&[("hair_115a", 5)], 1)), [true, true, false]);
        assert_eq!(changed(states(&[("hair_115a", 6)], 1), states(&[("hair_115a", 5)], 1)), [true, true, false]);
        assert_eq!(changed(before, states(&[("hair_200a", 5)], 1)), [false; 3]);
        assert_eq!(changed(before, states(&[], 2)), [true; 3]);
        assert_eq!(before, states(&[], 1));
    }

    #[test]
    fn a_few_old_pictures_stay() {
        let folder = std::env::temp_dir().join(format!("zakuro-portraits-old-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let names = ["a_00000001_4", "a_00000002_4", "a_00000003_4", "a_00000004_4", "a_00000005_4", "a_b_00000001_4"];
        for (age, name) in names.iter().enumerate() {
            let file = std::fs::File::create(folder.join(format!("{name}.png"))).unwrap();
            file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + age as u64)).unwrap();
        }
        delete_old(&folder.join("a_00000005_4.png"));
        let there: Vec<bool> = names.iter().map(|name| folder.join(format!("{name}.png")).exists()).collect();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(there, [false, true, true, true, true, true]);
    }

    #[test]
    fn a_picture_is_where_the_icon_is() {
        assert_eq!([1, 2, 3, 5, 8].map(times_for), [2, 4, 4, 5, 8]);
        // twice the console's size, somebody in the icon's top left corner only
        let (width, height) = (192, 320);
        let mut photo = Photo { width, height, texels: [255, 0, 255, 255].repeat(width * height) };
        assert!(picture(&photo, 4).is_none());
        // that corner is cut off, so the middle of the top edge: icon pixel 20 of 48
        for (x, y) in [(84, 24), (85, 24), (84, 25), (85, 25)] {
            photo.texels[(y * width + x) * 4..][..3].copy_from_slice(&[10, 200, 30]);
        }
        let picture = picture(&photo, 4).unwrap();
        assert_eq!(picture.len(), 256 * 512 * 4);
        let picture = &picture[80 * 4..];
        assert_eq!(picture[..8], [10, 200, 30, 255, 10, 200, 30, 255]);
        assert_eq!(picture[8..12], [0; 4]);
        assert_eq!(picture[256 * 4 * 2..][..4], [0; 4]);
    }

    #[test]
    fn a_state_of_other_mods_stops_the_photos() {
        let mut studio = Studio { portraits: vec![portrait(1)], on: true, scale: 5, ..Studio::default() };
        assert!(studio.next().is_some());
        *lock(&STUDIO) = Some(studio);
        state_loaded(true);
        assert!(step(None).is_none());
        state_loaded(false);
        assert!(step(None).is_some());
        *lock(&STUDIO) = None;
    }

    #[test]
    fn what_is_on_the_screen_goes_first() {
        let folder = std::env::temp_dir().join(format!("zakuro-portraits-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("1a_0_4.png"), "").unwrap();
        let mut studio =
            Studio { folder: folder.clone(), portraits: (1..=4).map(portrait).collect(), on: true, scale: 5, ..Studio::default() };
        studio.icons = (0..4).map(|at| (at as u64, at)).collect();
        studio.find_made();
        assert_eq!(studio.portraits[0].times, 4);
        // drawn at five times the size now, so also that one again
        assert_eq!(studio.next().unwrap().look, 1);
        // one that isn't on its way changes nothing
        studio.finish(3, None);
        assert_eq!(studio.next().unwrap().look, 1);
        let size = (480, 800);
        studio.finish(1, Some(Photo { width: size.0, height: size.1, texels: vec![9; size.0 * size.1 * 4] }));
        studio.asked = vec![0, 2];
        let next = loop {
            match studio.next() {
                Some(next) => break next,
                None => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        };
        assert_eq!(next.look, 3);
        assert!(folder.join("1a_0_5.png").is_file() && !folder.join("1a_0_4.png").exists());
        for _ in 0..MOST_TRIES {
            assert_eq!(studio.next().unwrap().look, 3);
            studio.finish(3, None);
        }
        assert_eq!(studio.next().unwrap().look, 2);
        studio.on = false;
        assert!(studio.next().is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

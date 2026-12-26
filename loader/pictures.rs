//! the pictures of new characters that come without one: the game takes a photo of the look itself (mods/character_pictures),
//! in <data>/character_pictures as <name>.rgba; here it becomes the picture file the game reads
//! until there is a photo the character has the picture of the one it is like
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use zakuro_fs::cpk_layer::FileData;

use super::parts::crc32;
use super::{character_editor, features, portraits, read_part};

const FOLDER: &str = character_editor::PICTURES_FOLDER;
/// in there, for the game's code: the CRC32 of a look and the name for its photo per line
const WANTED: &str = "wanted.txt";
const VARIABLE: &str = "FUSIONS_PICTURES";

/// a photo: RGBA, 8 bits each, the top line first
const PHOTO: (usize, usize) = (96, 160);
/// ui/picture/char_icon_*.jtex: a jIMG header, then 64x128 pixels as ETC1A4, of which the game shows the top left 48x70
const HEADER: usize = 0x80;
/// in the header: three numbers of the picture's own (the last two are the CRC32 of "char_icon_<number>"). The game doesn't switch
/// textures between two drawings with the same ones, so a copied header would show one card's picture on the next card too
const OWN_NUMBERS: std::ops::Range<usize> = 0x20..0x2C;
const PICTURE: (usize, usize) = (64, 128);
const SHOWN: (usize, usize) = (48, 70);
/// ETC1A4: 4x4 pixels in 16 bytes
const PICTURE_SIZE: usize = HEADER + PICTURE.0 * PICTURE.1;

/// the card around an icon: the game's 1,023 icons show nothing outside of it (measured 2026-12-25), so nobody's feet stick out below
const CARD: (f32, f32) = (47.0, 69.0);
const CARD_CORNER: f32 = 6.8;

type Pixel = [f32; 4];

/// the pictures wanted this time
#[derive(Default, Clone)]
pub struct Album {
    folder: PathBuf,
    /// what the photos depend on besides the looks
    mods: String,
    /// by name: the look's CRC32
    wanted: BTreeMap<String, u32>,
    /// the names of those looks
    looks: Vec<String>,
}

impl Album {
    /// mods: the state of those in use, as they can change the models
    pub fn new(data_dir: &Path, mods: String) -> Album {
        Album { folder: data_dir.join(FOLDER), mods, wanted: BTreeMap::new(), looks: Vec::new() }
    }

    /// the picture file of a character; meanwhile: the one to show as long as there is no photo
    pub fn picture(&mut self, look_name: &str, look: &[u8], meanwhile: Vec<u8>) -> Arc<dyn FileData> {
        let name = format!("{look_name}_{:08x}", crc32(&[look, self.mods.as_bytes()].concat()));
        self.wanted.insert(name.clone(), crc32(look_name.as_bytes()));
        self.looks.push(look_name.to_owned());
        let photo = self.folder.join(format!("{name}.rgba"));
        Arc::new(Picture { photo, look_name: look_name.to_owned(), meanwhile: Arc::new(meanwhile), now: Mutex::default() })
    }

    /// tells the game's code which photos to take
    pub fn finish(&self) {
        portraits::set_photographed(self.looks.iter().cloned());
        let lines: String = self.wanted.iter().map(|(name, look)| format!("{look:08x} {name}\n")).collect();
        let written = if lines.is_empty() && !self.folder.exists() {
            Ok(())
        } else {
            std::fs::create_dir_all(&self.folder).and_then(|()| std::fs::write(self.folder.join(WANTED), lines))
        };
        match written {
            Ok(()) => features::set_variable(VARIABLE, &self.folder.to_string_lossy()),
            Err(error) => log::warn!("mods: new characters get no pictures of their own, {}: {error}", self.folder.display()),
        }
    }
}

struct Picture {
    photo: PathBuf,
    look_name: String,
    meanwhile: Arc<Vec<u8>>,
    /// what the game reads now, it may read in several steps
    now: Mutex<Option<Arc<Vec<u8>>>>,
}

impl Picture {
    fn content(&self) -> Arc<Vec<u8>> {
        let own = std::fs::read(&self.photo).ok();
        if own.is_some() {
            self.delete_old();
        }
        // one from before the mods changed is closer than another character's
        let photo = own.or_else(|| std::fs::read(self.old().pop()?).ok());
        let made = photo.and_then(|photo| picture_file(&photo, &self.meanwhile, &self.look_name));
        if let Some(made) = &made {
            portraits::icon_changed(crc32(self.look_name.as_bytes()), made);
        }
        made.map_or_else(|| self.meanwhile.clone(), Arc::new)
    }

    /// photos of this character's earlier looks
    fn old(&self) -> Vec<PathBuf> {
        let entries = self.photo.parent().and_then(|folder| std::fs::read_dir(folder).ok());
        let paths = entries.into_iter().flatten().flatten().map(|entry| entry.path());
        let is_old = |path: &PathBuf| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            *path != self.photo && name.starts_with(&self.look_name) && name.ends_with(".rgba")
        };
        paths.filter(is_old).collect()
    }

    fn delete_old(&self) {
        for path in self.old() {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl FileData for Picture {
    fn size(&self) -> u32 {
        self.meanwhile.len() as u32
    }

    fn read(&self, at: u64, out: &mut [u8]) {
        let mut now = self.now.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if at == 0 || now.is_none() {
            *now = Some(self.content());
        }
        read_part(now.as_ref().unwrap(), at, out);
    }
}

/// a picture file that came with a mod: often a changed copy of another character's, with that one's numbers still in it
pub struct OwnPicture {
    pub file: Arc<dyn FileData>,
    /// whose it is, no other picture has this name
    pub name: String,
}

impl FileData for OwnPicture {
    fn size(&self) -> u32 {
        self.file.size()
    }

    fn read(&self, at: u64, out: &mut [u8]) {
        self.file.read(at, out);
        let mut kind = [0; 4];
        self.file.read(0, &mut kind);
        if kind != *b"jIMG" {
            return;
        }
        for (place, number) in OWN_NUMBERS.zip(own_numbers(&self.name)) {
            if let Some(byte) = (place as u64).checked_sub(at).and_then(|place| out.get_mut(place as usize)) {
                *byte = number;
            }
        }
    }
}

fn own_numbers(name: &str) -> Vec<u8> {
    crc32(name.as_bytes()).to_le_bytes().repeat(3)
}

/// None when it isn't a photo, or like isn't a picture file; that gives the header
fn picture_file(photo: &[u8], like: &[u8], look_name: &str) -> Option<Vec<u8>> {
    if photo.len() != PHOTO.0 * PHOTO.1 * 4 || like.len() != PICTURE_SIZE || !like.starts_with(b"jIMG") {
        return None;
    }
    let mut file = like[..HEADER].to_vec();
    file[OWN_NUMBERS].copy_from_slice(&own_numbers(look_name));
    file.extend(etc1a4(&shrink(&without_background(photo, PHOTO))));
    Some(file)
}

/// the game smooths the edge of the figure into the photo's background, which is pure magenta (character_pictures.c): takes that out
/// again, only next to see-through pixels, so a pink character keeps its colour
pub(super) fn without_background(photo: &[u8], (width, height): (usize, usize)) -> Vec<u8> {
    let mut clean = photo.to_vec();
    let is_empty = |x: usize, y: usize| photo[(y * width + x) * 4 + 3] == 0;
    for y in 0..height {
        for x in 0..width {
            let mut rows = y.saturating_sub(1)..(y + 2).min(height);
            let at_edge = rows.any(|y| (x.saturating_sub(1)..(x + 2).min(width)).any(|x| is_empty(x, y)));
            if is_empty(x, y) || !at_edge {
                continue;
            }
            let pixel = &mut clean[(y * width + x) * 4..][..4];
            // the share of magenta, as much as there can be: it has no green
            let share = pixel[0].min(pixel[2]).saturating_sub(pixel[1]);
            let kept = 255 - share;
            let own = |value: u8| (u32::from(value) * 255 / u32::from(kept.max(1))).min(255) as u8;
            pixel.copy_from_slice(&[own(pixel[0] - share), own(pixel[1]), own(pixel[2] - share), kept]);
        }
    }
    clean
}

/// how much of a pixel is on the card, 0 to 1, in a picture so many times the icon's size
pub(super) fn on_card(x: usize, y: usize, times: usize) -> f32 {
    let past = |at: usize, size: f32| {
        let at = (at as f32 + 0.5) / times as f32;
        (CARD_CORNER - at).max(at - (size - CARD_CORNER)).max(0.0)
    };
    let outside = past(x, CARD.0).hypot(past(y, CARD.1)) - CARD_CORNER;
    (0.5 - outside * times as f32).clamp(0.0, 1.0)
}

/// to the size the game shows, colours count as much as they can be seen
fn shrink(photo: &[u8]) -> Vec<Pixel> {
    let mut picture = vec![[0.0; 4]; PICTURE.0 * PICTURE.1];
    // both ways by the same factor, so top and bottom of the photo are left out
    let step = PHOTO.0 as f32 / SHOWN.0 as f32;
    let top = (PHOTO.1 as f32 - SHOWN.1 as f32 * step) / 2.0;
    for y in 0..SHOWN.1 {
        for x in 0..SHOWN.0 {
            let (mut sum, mut weights) = ([0.0; 4], 0.0);
            let (left, upper) = (x as f32 * step, top + y as f32 * step);
            for from_y in upper as usize..((upper + step).ceil() as usize).min(PHOTO.1) {
                for from_x in left as usize..((left + step).ceil() as usize).min(PHOTO.0) {
                    let covered = |from: usize, start: f32| (from as f32 + 1.0).min(start + step) - (from as f32).max(start);
                    let weight = covered(from_x, left) * covered(from_y, upper);
                    let pixel = &photo[(from_y * PHOTO.0 + from_x) * 4..][..4];
                    let alpha = pixel[3] as f32 * weight;
                    for (sum, value) in sum.iter_mut().zip(&pixel[..3]) {
                        *sum += *value as f32 * alpha;
                    }
                    sum[3] += alpha;
                    weights += weight;
                }
            }
            let seen = sum[3].max(f32::MIN_POSITIVE);
            picture[y * PICTURE.0 + x] = [sum[0] / seen, sum[1] / seen, sum[2] / seen, sum[3] / weights * on_card(x, y, 1)];
        }
    }
    picture
}

/// in tiles of 8x8 w/ four blocks of 4x4 each, as the 3DS has them
fn etc1a4(picture: &[Pixel]) -> Vec<u8> {
    let mut data = Vec::with_capacity(PICTURE.0 * PICTURE.1);
    for tile_y in (0..PICTURE.1).step_by(8) {
        for tile_x in (0..PICTURE.0).step_by(8) {
            for (y, x) in [(0, 0), (0, 4), (4, 0), (4, 4)] {
                // ETC1 goes down the columns
                let block = std::array::from_fn(|at| picture[(tile_y + y + at % 4) * PICTURE.0 + tile_x + x + at / 4]);
                let alpha = (0..16).fold(0, |bits, at| bits | ((block[at][3] / 17.0).round() as u64) << (4 * at));
                data.extend(alpha.to_le_bytes());
                data.extend(etc1(&block).to_le_bytes());
            }
        }
    }
    data
}

/// how much lighter or darker than its half's colour a pixel can be, from the ETC1 standard
const LIGHTER: [[f32; 2]; 8] =
    [[2.0, 8.0], [5.0, 17.0], [9.0, 29.0], [13.0, 42.0], [18.0, 60.0], [24.0, 80.0], [33.0, 106.0], [47.0, 183.0]];

/// one half of a block w/ a colour: how far off it is, the row of LIGHTER, the pixels' bits
fn half(block: &[Pixel; 16], pixels: &[usize; 8], colour: [f32; 3]) -> (f32, u64, u64) {
    let mut best = (f32::MAX, 0, 0);
    for (table, steps) in LIGHTER.iter().enumerate() {
        let (mut error, mut bits) = (0.0, 0);
        for &at in pixels {
            let choices = [(steps[0], 0u64), (steps[1], 1), (-steps[0], 1 << 16), (-steps[1], 1 << 16 | 1)];
            let off = |step: f32| -> f32 { (0..3).map(|c| ((colour[c] + step).clamp(0.0, 255.0) - block[at][c]).powi(2)).sum() };
            let (step, bit) = choices.into_iter().min_by(|a, b| off(a.0).total_cmp(&off(b.0))).unwrap();
            error += off(step) * block[at][3];
            bits |= bit << at;
        }
        if error < best.0 {
            best = (error, table as u64, bits);
        }
    }
    best
}

fn etc1(block: &[Pixel; 16]) -> u64 {
    let mut best = (f32::MAX, 0);
    for flip in [0u64, 1] {
        // the halves are left and right, flipped: top and bottom
        let second = |at: usize| if flip == 1 { at % 4 >= 2 } else { at / 4 >= 2 };
        let pixels = [false, true].map(|which| {
            let mut own = (0..16).filter(|at| second(*at) == which);
            std::array::from_fn::<usize, 8, _>(|_| own.next().unwrap())
        });
        let average = pixels.map(|pixels| {
            let seen = pixels.iter().map(|at| block[*at][3]).sum::<f32>().max(f32::MIN_POSITIVE);
            std::array::from_fn::<f32, 3, _>(|c| pixels.iter().map(|at| block[*at][c] * block[*at][3]).sum::<f32>() / seen)
        });
        // each colour w/ 4 bits a channel, or the first w/ 5 and the second as the difference from it
        let coarse = average.map(|colour| colour.map(|c| (c / 17.0).round() as i32));
        let fine = average.map(|colour| colour.map(|c| (c * 31.0 / 255.0).round() as i32));
        let near = (0..3).all(|c| (-4..4).contains(&(fine[1][c] - fine[0][c])));
        for difference in [false, true] {
            if difference && !near {
                continue;
            }
            let mut bits = flip << 32 | (difference as u64) << 33;
            for c in 0..3 {
                let byte = if difference {
                    fine[0][c] << 3 | (fine[1][c] - fine[0][c]) & 7
                } else {
                    coarse[0][c] << 4 | coarse[1][c]
                };
                bits |= (byte as u64) << (56 - 8 * c);
            }
            let mut error = 0.0;
            for which in 0..2 {
                let colour = if difference { fine[which].map(|c| (c << 3 | c >> 2) as f32) } else { coarse[which].map(|c| (c * 17) as f32) };
                let (off, table, own) = half(block, &pixels[which], colour);
                error += off;
                bits |= own | table << if which == 0 { 37 } else { 34 };
            }
            if error < best.0 {
                best = (error, bits);
            }
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_has_round_corners() {
        for times in [1, 4, 5] {
            let at = |x: usize, y: usize| on_card(x * times + times / 2, y * times + times / 2, times);
            assert!([at(0, 0), at(46, 0), at(0, 68), at(46, 68), at(47, 30), at(20, 69)].iter().all(|seen| *seen < 1e-5));
            assert!([at(0, 30), at(46, 30), at(20, 0), at(20, 68), at(6, 6)].iter().all(|seen| *seen > 1.0 - 1e-5));
        }
        // the most any of the game's icons shows there (corners differ a little: 0.07 to 0.2, 0.47 to 0.6, 0.87 to 0.93)
        for (x, y, shown) in [(2, 0, 0.0), (3, 0, 0.13), (4, 0, 0.55), (5, 0, 0.9), (6, 0, 1.0), (1, 1, 0.0), (2, 1, 0.47)] {
            assert!((on_card(x, y, 1) - shown).abs() < 0.1, "{x} {y}: {}", on_card(x, y, 1));
        }
    }

    /// a block's colours, from the ETC1 standard
    fn decode(bits: u64) -> [[f32; 3]; 16] {
        let byte = |c: usize| (bits >> (56 - 8 * c) & 255) as i32;
        let colours: [[i32; 3]; 2] = if bits >> 33 & 1 == 1 {
            let first = std::array::from_fn(|c| byte(c) >> 3);
            let second = std::array::from_fn(|c| first[c] + ((byte(c) & 7) ^ 4) - 4);
            [first, second].map(|colour: [i32; 3]| colour.map(|c| c << 3 | c >> 2))
        } else {
            [std::array::from_fn(|c| (byte(c) >> 4) * 17), std::array::from_fn(|c| (byte(c) & 15) * 17)]
        };
        std::array::from_fn(|at| {
            let second = if bits >> 32 & 1 == 1 { at % 4 >= 2 } else { at / 4 >= 2 };
            let step = LIGHTER[(bits >> if second { 34 } else { 37 } & 7) as usize][(bits >> at & 1) as usize];
            let step = if bits >> (16 + at) & 1 == 1 { -step } else { step };
            colours[second as usize].map(|c| (c as f32 + step).clamp(0.0, 255.0))
        })
    }

    #[test]
    fn colours_stay_close() {
        // left red, right blue, one half gets darker; also the other way round
        for turned in [false, true] {
            let block: [Pixel; 16] = std::array::from_fn(|at| {
                let (along, across) = if turned { (at % 4, at / 4) } else { (at / 4, at % 4) };
                let shade = 20.0 * across as f32;
                if along < 2 { [230.0 - shade, 30.0, 20.0, 255.0] } else { [20.0, 30.0, 230.0 - shade, 255.0] }
            });
            let decoded = decode(etc1(&block));
            for (pixel, own) in decoded.iter().zip(&block) {
                assert!((0..3).all(|c| (pixel[c] - own[c]).abs() < 32.0), "{pixel:?} {own:?}");
            }
        }
    }

    #[test]
    fn the_edge_loses_the_background() {
        let pink = [200, 100, 200, 255];
        let mut photo = pink.repeat(PHOTO.0 * PHOTO.1);
        photo[..4].fill(0);
        // beside the see-through one: grey with half magenta, and grey alone
        photo[4..8].copy_from_slice(&[180, 53, 180, 255]);
        photo[PHOTO.0 * 4..][..4].copy_from_slice(&[127, 127, 127, 255]);
        let clean = without_background(&photo, PHOTO);
        assert_eq!(clean[4..8], [105, 105, 105, 128]);
        assert_eq!(clean[PHOTO.0 * 4..][..4], [127, 127, 127, 255]);
        assert_eq!(clean[8..12], pink);
        assert_eq!(clean[..4], [0; 4]);
    }

    #[test]
    fn a_mods_picture_gets_numbers_of_its_own() {
        let mut copied = [b"jIMG".as_slice(), &[7; 0x40]].concat();
        let read = |content: &[u8], step: usize| {
            let file = OwnPicture { file: Arc::new(super::super::Made(content.to_vec())), name: "char_icon_1034".into() };
            let mut read = vec![0; content.len()];
            for (at, part) in read.chunks_mut(step).enumerate() {
                file.read((at * step) as u64, part);
            }
            read
        };
        let expected = [&copied[..OWN_NUMBERS.start], &own_numbers("char_icon_1034"), &copied[OWN_NUMBERS.end..]].concat();
        for step in [1, 0x22, 0x44] {
            assert_eq!(read(&copied, step), expected);
        }
        copied[0] = 0;
        assert_eq!(read(&copied, 0x44), copied);
    }

    #[test]
    fn takes_the_photo_when_there_is_one() {
        let data = std::env::temp_dir().join(format!("zakuro-pictures-{}", std::process::id()));
        let folder = data.join(FOLDER);
        std::fs::create_dir_all(&folder).unwrap();
        let mut like = vec![7; PICTURE_SIZE];
        like[..4].copy_from_slice(b"jIMG");
        let mut album = Album::new(&data, "a mod".into());
        let file = album.picture("mod_1", b"look", like.clone());
        let name = album.wanted.keys().next().unwrap().clone();
        let content = || {
            let mut content = vec![0; file.size() as usize];
            let (first, rest) = content.split_at_mut(HEADER);
            file.read(0, first);
            file.read(HEADER as u64, rest);
            content
        };
        assert!(content() == like);

        // one from before, then its own, which is white and see-through in the upper half
        let mut photo = vec![255; PHOTO.0 * PHOTO.1 * 4];
        std::fs::write(folder.join("mod_1_old.rgba"), &photo).unwrap();
        std::fs::write(folder.join("mod_2_old.rgba"), &photo).unwrap();
        assert!(content() != like);
        photo[..PHOTO.0 * PHOTO.1 * 2].fill(0);
        std::fs::write(folder.join(format!("{name}.rgba")), &photo).unwrap();
        let own = content();
        assert!(own[..OWN_NUMBERS.start] == like[..OWN_NUMBERS.start] && own[OWN_NUMBERS.end..HEADER] == like[OWN_NUMBERS.end..HEADER]);
        assert_eq!(own[OWN_NUMBERS], crc32(b"mod_1").to_le_bytes().repeat(3));
        assert_eq!(own[HEADER..HEADER + 8], [0; 8]);
        // the first block of the line of tiles at 56 is in the lower half
        let below = HEADER + PICTURE.0 * 56;
        assert_eq!(own[below..below + 8], [255; 8]);
        assert!(!folder.join("mod_1_old.rgba").exists() && folder.join("mod_2_old.rgba").exists());

        // other mods can have other models
        assert!(!{
            let mut other = Album::new(&data, "another mod".into());
            other.picture("mod_1", b"look", like);
            other.wanted.contains_key(&name)
        });
        std::fs::remove_dir_all(&data).unwrap();
    }
}

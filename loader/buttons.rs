//! other pictures of buttons in place of the game's: an Xbox or PlayStation controller's, or the keyboard's keys. The game has each of
//! its button pictures as a texture of its own, known here by its pixels, so the new one is drawn wherever the game draws the old one:
//! in texts, on menus and in battles. Two more are in the sheet of the field's signs (in_sheet). Nothing is shown in place of a mod's own button pictures.
//! The signs come from runtime/buttons (Kenney's "Input Prompts", CC0, and our own for PlayStation), the colors from here
//! put into Zakuro by fix_zakuro.py as a module of zakuro-gpu, loader/button_files.rs finds the game's textures

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use crate::pack::{Level, Material, Picture};
use crate::smooth::{Method, Texture};

/// what the game's picture is of
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    A,
    B,
    X,
    Y,
    L,
    R,
    Start,
    CirclePad,
    DPad,
}

/// one for each button: the name of a sign (glyphs.txt), or four for up, down, left and right
pub type Signs = HashMap<Button, Vec<String>>;

/// how the game's picture looks
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    Normal,
    /// the button does nothing at the moment
    Disabled,
}

static GLYPHS: &[u8] = include_bytes!("glyphs.png");
static NAMES: &str = include_str!("glyphs.txt");
/// a sign's side in the sheet, as make_glyphs.py has it
const CELL: usize = 128;
/// so many pixels for one of the game's. Its smallest have 16, and four keys may have to fit in one
const TIMES: usize = 8;
/// the largest of the game's button pictures is icon_button_a02 with 64x64
const LARGEST: u32 = 64;
/// a texel is a part of the button from here on
const SEEN: u8 = 128;
/// a picture point is the mean of so many by so many
const POINTS: usize = 4;

type Color = [u8; 3];
const WHITE: Color = [255, 255, 255];
const OUTLINE: Color = [20, 20, 20];
const DARK: Color = [58, 58, 64];

/// width and height of the picture in a texture. The rest of the texture is filled up with the picture's last colors and never shown: a
/// sign that went into it was cut off (user 2026-12-28, L and R: 24x22 in 32x32)
pub type Size = (usize, usize);

/// the game's button textures by photo::icon_hash of their pixels
static TEXTURES: RwLock<Option<HashMap<u64, (Button, Look, Size)>>> = RwLock::new(None);
/// where a button is in a sheet with many signs, in texels from its top left corner
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub button: Button,
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
}

/// the game's sheets with buttons in them, by raster::fingerprint of their pixels
static SHEETS: RwLock<Option<HashMap<u64, Vec<Place>>>> = RwLock::new(None);
/// the size of those sheets
pub const SHEET_SIZE: (u32, u32) = (512, 256);
static SHOWN: RwLock<Option<Signs>> = RwLock::new(None);
static CHANGES: AtomicU64 = AtomicU64::new(0);

fn read<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// these are the game's button pictures: how much of the texture they are, and the pixels without a header; returns how many
pub fn set_textures<'a>(textures: impl Iterator<Item = (Button, Look, Size, &'a [u8])>) -> usize {
    let found: HashMap<_, _> = textures.map(|(button, look, size, pixels)| (crate::photo::icon_hash(pixels), (button, look, size))).collect();
    let count = found.len();
    *write(&TEXTURES) = Some(found);
    CHANGES.fetch_add(1, Ordering::Release);
    count
}

/// these are the game's sheets, their pixels without a header; returns how many buttons are in them
pub fn set_sheets<'a>(sheets: impl Iterator<Item = (Vec<Place>, &'a [u8])>) -> usize {
    let found: HashMap<_, _> = sheets.map(|(places, pixels)| (crate::raster::fingerprint(pixels), places)).collect();
    let count = found.values().map(Vec::len).sum();
    *write(&SHEETS) = Some(found);
    CHANGES.fetch_add(1, Ordering::Release);
    count
}

/// shows these from now on, None = the game's own
pub fn show(signs: Option<Signs>) {
    let mut shown = write(&SHOWN);
    if *shown != signs {
        *shown = signs;
        CHANGES.fetch_add(1, Ordering::Release);
    }
}

pub fn has_sign(name: &str) -> bool {
    sheet().places.contains_key(name)
}

pub(crate) fn changes() -> u64 {
    CHANGES.load(Ordering::Acquire)
}

fn is_small(width: u32, height: u32) -> bool {
    width <= LARGEST && height <= LARGEST
}

/// can this be one of them, or a sheet with some in it
pub(crate) fn may_show(width: u32, height: u32) -> bool {
    is_small(width, height) || (width, height) == SHEET_SIZE
}

/// the smooth picture of a sheet with the buttons in it drawn anew, None for any other texture or while the game's are shown.
/// fingerprint: of the texture's bytes
pub(crate) fn in_sheet(fingerprint: u64, texels: &Arc<[[u8; 4]]>, width: u32, height: u32, method: Method) -> Option<Material> {
    if (width, height) != SHEET_SIZE {
        return None;
    }
    let shown = read(&SHOWN);
    let signs = shown.as_ref()?;
    let places = read(&SHEETS).as_ref()?.get(&fingerprint)?.clone();
    let drawn: Vec<(Place, Vec<String>)> = places.into_iter().filter_map(|place| Some((place, signs.get(&place.button)?.clone()))).collect();
    // the rest of the sheet needs a picture as well, the softest is closest to none
    let method = if method == Method::None { Method::Soft } else { method };
    let texture = Texture { texels: texels.clone(), width: width as usize, height: height as usize, letters: None };
    let hash = crate::photo::icon_hash(format!("{fingerprint:X} {method:?} {drawn:?}").as_bytes());
    Some(Material::drawn(hash, Box::new(move || draw_sheet(&texture, method, &drawn))))
}

fn draw_sheet(texture: &Texture, method: Method, drawn: &[(Place, Vec<String>)]) -> Picture {
    let look = crate::smooth::Look { method: method.of(texture), gray: crate::smooth::is_gray(&texture.texels) };
    let mut picture = crate::smooth::picture(texture, look);
    let (wide, times) = (picture.width as usize, crate::smooth::TIMES);
    for (place, names) in drawn {
        let rows = place.top..place.top + place.height;
        let texels: Vec<[u8; 4]> = rows.flat_map(|y| &texture.texels[y * texture.width + place.left..][..place.width]).copied().collect();
        let Some(area) = Area::seen(&texels, place.width) else { continue };
        let button = draw(names, Look::Normal, area, place.width, place.height);
        let Some(level) = button.levels.iter().find(|level| level.width as usize == place.width * times) else { continue };
        let row = level.width as usize * 4;
        for y in 0..level.height as usize {
            let at = ((place.top * times + y) * wide + place.left * times) * 4;
            picture.texels[at..at + row].copy_from_slice(&button.texels[level.offset + y * row..][..row]);
        }
    }
    // its smaller sizes again
    let count = picture.levels.len();
    picture.levels.truncate(1);
    picture.texels.truncate(wide * picture.height as usize * 4);
    while picture.levels.len() < count {
        let last = picture.levels[picture.levels.len() - 1];
        let smaller = halve(&mut picture.texels, last);
        picture.levels.push(smaller);
    }
    picture
}

/// the picture for a button's texture, None for any other or while the game's are shown. The texels go row by row from the top
pub(crate) fn find(data: &[u8], texels: &[[u8; 4]], width: u32, height: u32) -> Option<Arc<Material>> {
    if !is_small(width, height) {
        return None;
    }
    let shown = read(&SHOWN);
    let signs = shown.as_ref()?;
    let hash = crate::photo::icon_hash(data);
    let (button, look, size) = *read(&TEXTURES).as_ref()?.get(&hash)?;
    let names = signs.get(&button)?.clone();
    let place = Area::seen_in(texels, width as usize, size)?;
    // the sign is a part of the hash, by which the GPU knows its pictures
    let hash = crate::photo::icon_hash(format!("{hash:X} {names:?}").as_bytes());
    Some(Arc::new(Material::drawn(hash, Box::new(move || draw(&names, look, place, width as usize, height as usize)))))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Area {
    /// what isn't clear
    fn seen(texels: &[[u8; 4]], width: usize) -> Option<Area> {
        Area::seen_in(texels, width, (width, texels.len() / width))
    }

    /// the same for a picture of this size in the texture's top left corner
    fn seen_in(texels: &[[u8; 4]], width: usize, size: Size) -> Option<Area> {
        let places = texels.iter().enumerate().filter(|(_, texel)| texel[3] >= SEEN).map(|(at, _)| (at % width, at / width));
        let mut seen = places.filter(|(x, y)| *x < size.0 && *y < size.1);
        let (x, y) = seen.next()?;
        let (mut left, mut top, mut right, mut bottom) = (x, y, x, y);
        for (x, y) in seen {
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
        }
        Some(Area { left: left as f32, top: top as f32, right: right as f32 + 1.0, bottom: bottom as f32 + 1.0 })
    }

    fn size(self) -> (f32, f32) {
        (self.right - self.left, self.bottom - self.top)
    }

    /// one of four keys as they lie on a keyboard: up, down, left, right
    fn key(self, index: usize) -> Area {
        let (width, height) = self.size();
        let side = (width / 3.0).min(height / 2.0);
        let (column, row) = [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (2.0, 1.0)][index];
        let left = self.left + (width - side * 3.0) / 2.0 + column * side;
        let top = self.top + (height - side * 2.0) / 2.0 + row * side;
        Area { left, top, right: left + side, bottom: top + side }
    }
}

struct Sheet {
    width: usize,
    /// RGB: the sign, the button, the button with its outline
    texels: Vec<u8>,
    /// where each cell is, and what of it has something
    places: HashMap<&'static str, (usize, usize, Area)>,
}

fn sheet() -> &'static Sheet {
    static SHEET: OnceLock<Sheet> = OnceLock::new();
    SHEET.get_or_init(|| {
        let mut reader = png::Decoder::new(std::io::Cursor::new(GLYPHS)).read_info().expect("glyphs.png is a PNG");
        let mut texels = vec![0; reader.output_buffer_size().expect("glyphs.png has a size")];
        let info = reader.next_frame(&mut texels).expect("glyphs.png can be read");
        assert_eq!((info.color_type, info.bit_depth), (png::ColorType::Rgb, png::BitDepth::Eight), "glyphs.png");
        let width = info.width as usize;
        let places = NAMES
            .lines()
            .enumerate()
            .map(|(at, name)| {
                let (left, top) = (at % (width / CELL) * CELL, at / (width / CELL) * CELL);
                let cell: Vec<[u8; 4]> = (0..CELL * CELL).map(|at| [0, 0, 0, texels[((top + at / CELL) * width + left + at % CELL) * 3 + 2]]).collect();
                (name, (left, top, Area::seen(&cell, CELL).expect("no sign is empty")))
            })
            .collect();
        Sheet { width, texels, places }
    })
}

/// the button and the sign on it
fn colors(name: &str, look: Look) -> (Color, Color) {
    if look == Look::Disabled {
        return ([70, 70, 70], [165, 165, 165]);
    }
    match name {
        "xbox_south" => ([62, 142, 38], WHITE),
        "xbox_east" => ([198, 40, 34], WHITE),
        "xbox_west" => ([24, 92, 188], WHITE),
        "xbox_north" => ([214, 150, 6], WHITE),
        "ps_south" => (DARK, [138, 178, 240]),
        "ps_east" => (DARK, [246, 104, 108]),
        "ps_west" => (DARK, [232, 148, 206]),
        "ps_north" => (DARK, [96, 212, 170]),
        _ if name.starts_with("key_") => ([242, 242, 242], [28, 28, 28]),
        _ => (DARK, WHITE),
    }
}

fn draw(names: &[String], look: Look, place: Area, width: usize, height: usize) -> Picture {
    let (wide, high) = (width * TIMES, height * TIMES);
    // what is clear has the outline's color too, or edges get another when the picture is made smaller
    let mut texels: Vec<u8> = [OUTLINE[0], OUTLINE[1], OUTLINE[2], 0].repeat(wide * high);
    for (index, name) in names.iter().enumerate() {
        let place = if names.len() == 1 { place } else { place.key(index) };
        put(&mut texels, wide, name, look, place);
    }
    let mut levels = vec![Level { offset: 0, width: wide as u32, height: high as u32 }];
    for _ in 0..TIMES.ilog2() {
        let last = levels[levels.len() - 1];
        levels.push(halve(&mut texels, last));
    }
    Picture { width: wide as u32, height: high as u32, texels, levels }
}

/// as large as it fits, in the middle
fn put(texels: &mut [u8], wide: usize, name: &str, look: Look, place: Area) {
    let sheet = sheet();
    let Some(&(left, top, area)) = sheet.places.get(name) else { return };
    let ((width, height), (room_x, room_y)) = (area.size(), place.size());
    let scale = (room_x / width).min(room_y / height) * TIMES as f32;
    let corner_x = (place.left + place.right) / 2.0 * TIMES as f32 - width * scale / 2.0;
    let corner_y = (place.top + place.bottom) / 2.0 * TIMES as f32 - height * scale / 2.0;
    let (button, sign) = colors(name, look);
    // between the four sheet's points around this one
    let sample = |x: f32, y: f32, layer: usize| {
        let (x, y) = ((x - 0.5).clamp(0.0, CELL as f32 - 1.001), (y - 0.5).clamp(0.0, CELL as f32 - 1.001));
        let (column, row) = (x as usize, y as usize);
        let (right, down) = (x - column as f32, y - row as f32);
        let point = |x: usize, y: usize| sheet.texels[((top + y) * sheet.width + left + x) * 3 + layer] as f32 / 255.0;
        (point(column, row) * (1.0 - right) + point(column + 1, row) * right) * (1.0 - down)
            + (point(column, row + 1) * (1.0 - right) + point(column + 1, row + 1) * right) * down
    };
    let rows = corner_y.max(0.0) as usize..((corner_y + height * scale).ceil() as usize).min(texels.len() / 4 / wide);
    for y in rows {
        for x in corner_x.max(0.0) as usize..((corner_x + width * scale).ceil() as usize).min(wide) {
            let mut layers = [0.0f32; 3];
            for part in 0..POINTS * POINTS {
                let along = |at: usize, part: usize| at as f32 + (part as f32 + 0.5) / POINTS as f32;
                let at_x = (along(x, part % POINTS) - corner_x) / scale + area.left;
                let at_y = (along(y, part / POINTS) - corner_y) / scale + area.top;
                if at_x >= area.left && at_x < area.right && at_y >= area.top && at_y < area.bottom {
                    for (layer, sum) in layers.iter_mut().enumerate() {
                        *sum += sample(at_x, at_y, layer) / (POINTS * POINTS) as f32;
                    }
                }
            }
            let texel = &mut texels[(y * wide + x) * 4..][..4];
            for channel in 0..3 {
                let mix = |from: f32, to: u8, share: f32| from + (to as f32 - from) * share;
                texel[channel] = mix(mix(OUTLINE[channel] as f32, button[channel], layers[1]), sign[channel], layers[0]).round() as u8;
            }
            texel[3] = texel[3].max((layers[2] * 255.0).round() as u8);
        }
    }
}

/// adds the picture at half its size behind it
fn halve(texels: &mut Vec<u8>, level: Level) -> Level {
    let (width, height) = (level.width as usize, level.height as usize);
    let half = Level { offset: texels.len(), width: level.width / 2, height: level.height / 2 };
    for y in 0..height / 2 {
        for x in 0..width / 2 {
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(right, down)| {
                let at = level.offset + ((y * 2 + down) * width + x * 2 + right) * 4;
                [texels[at], texels[at + 1], texels[at + 2], texels[at + 3]].map(u32::from)
            });
            let alpha: u32 = four.iter().map(|texel| texel[3]).sum();
            for channel in 0..3 {
                let color = match alpha {
                    0 => OUTLINE[channel] as u32,
                    _ => four.iter().map(|texel| texel[channel] * texel[3]).sum::<u32>() / alpha,
                };
                texels.push(color as u8);
            }
            texels.push((alpha / 4) as u8);
        }
    }
    half
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a texture of 16x16 with something in a square of 14
    fn texture() -> Vec<[u8; 4]> {
        (0..256).map(|at| [200, 0, 0, if (1..15).contains(&(at % 16)) && (1..15).contains(&(at / 16)) { 255 } else { 0 }]).collect()
    }

    #[test]
    fn every_sign_fills_its_place() {
        let place = Area::seen(&texture(), 16).unwrap();
        assert_eq!(place, Area { left: 1.0, top: 1.0, right: 15.0, bottom: 15.0 });
        assert!(NAMES.lines().count() > 100);
        for name in NAMES.lines() {
            let picture = draw(&[name.to_owned()], Look::Normal, place, 16, 16);
            assert_eq!((picture.width, picture.height, picture.levels.len()), (128, 128, 4));
            let last = picture.levels[3];
            assert_eq!((last.width, last.height, picture.texels.len()), (16, 16, last.offset + 16 * 16 * 4), "{name}");
            let texels: Vec<[u8; 4]> = picture.texels[..128 * 128 * 4].as_chunks::<4>().0.to_vec();
            let (width, height) = Area::seen(&texels, 128).unwrap().size();
            assert!((106.0..=112.0).contains(&width.max(height)), "{name} is {width}x{height}");
        }
    }

    #[test]
    fn a_sheet_changes_only_where_its_buttons_are() {
        let (width, height) = (SHEET_SIZE.0 as usize, SHEET_SIZE.1 as usize);
        let texels: Vec<[u8; 4]> = (0..width * height).map(|at| [(at % width / 2) as u8, (at / width) as u8, 90, 255]).collect();
        let texture = Texture { texels: texels.into(), width, height, letters: None };
        let place = Place { button: Button::A, left: 100, top: 40, width: 28, height: 24 };
        let before = draw_sheet(&texture, Method::Soft, &[]);
        let after = draw_sheet(&texture, Method::Soft, &[(place, vec!["key_x".to_owned()])]);
        assert_eq!((before.width, before.height, before.levels.len()), (2048, 1024, 3));
        assert_eq!((&before.levels, before.texels.len()), (&after.levels, after.texels.len()));
        let changed: Vec<usize> = (0..2048 * 1024).filter(|at| before.texels[at * 4..][..4] != after.texels[at * 4..][..4]).collect();
        assert!(changed.len() > 5000, "{}", changed.len());
        assert!(changed.iter().all(|at| (400..512).contains(&(at % 2048)) && (160..256).contains(&(at / 2048))));
    }

    #[test]
    fn a_sign_stays_in_the_part_the_game_shows() {
        // the game's L: 24x22 in a texture that is full to the edge
        let place = Area::seen_in(&[[9, 9, 9, 255]; 32 * 32], 32, (24, 22)).unwrap();
        assert_eq!(place, Area { left: 0.0, top: 0.0, right: 24.0, bottom: 22.0 });
        for name in ["key_q", "xbox_l1", "ps_l1"] {
            let picture = draw(&[name.to_owned()], Look::Normal, place, 32, 32);
            let texels: Vec<[u8; 4]> = picture.texels[..256 * 256 * 4].as_chunks::<4>().0.to_vec();
            let area = Area::seen(&texels, 256).unwrap();
            assert!(area.right <= 24.0 * 8.0 && area.bottom <= 22.0 * 8.0, "{name} {area:?}");
        }
    }

    #[test]
    fn four_keys_lie_side_by_side() {
        let place = Area { left: 0.0, top: 0.0, right: 30.0, bottom: 20.0 };
        let keys: Vec<Area> = (0..4).map(|index| place.key(index)).collect();
        assert_eq!(keys[0], Area { left: 10.0, top: 0.0, right: 20.0, bottom: 10.0 });
        assert_eq!(keys[2], Area { left: 0.0, top: 10.0, right: 10.0, bottom: 20.0 });
        assert_eq!(keys[3], Area { left: 20.0, top: 10.0, right: 30.0, bottom: 20.0 });
    }

    #[test]
    fn a_picture_is_only_there_for_the_games_buttons() {
        let (pixels, texels) = (vec![7u8; 256], texture());
        let look = |pixels: &[u8]| find(pixels, &texels, 16, 16);
        assert_eq!(set_textures([(Button::A, Look::Normal, (16, 16), &pixels[..])].into_iter()), 1);
        assert!(look(&pixels).is_none(), "the game's are shown");
        let before = changes();
        show(Some(Signs::from([(Button::A, vec!["xbox_east".to_owned()])])));
        assert_ne!(changes(), before);
        let xbox = look(&pixels).unwrap().hash();
        assert!(look(&[8u8; 256]).is_none(), "another texture");
        show(Some(Signs::from([(Button::A, vec!["key_x".to_owned()])])));
        assert_ne!(look(&pixels).unwrap().hash(), xbox);
        show(None);
        assert!(look(&pixels).is_none());
    }
}

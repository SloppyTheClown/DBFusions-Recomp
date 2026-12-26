//! the game's letters drawn again from a scalable font. The game has its letters as small pictures in its fonts (jFNT); here each one is
//! drawn from Murecho instead (runtime/fonts, SIL OFL 1.1), in the same place, height, width and weight and with an outline as wide,
//! so no text gets longer. They go into the large pictures that menus are drawn with, see smooth.rs. A letter that Murecho doesn't
//! have (some fifty rare kanji) stays the game's
//! put into Zakuro by fix_zakuro.py as a module of zakuro-gpu
//!
//! a jFNT, seen in all versions of the game (Notes/port/sharper-portraits-and-font.md): "jFNT", a size, 00, the kind, two bytes; the
//! letters' width, height, a byte, the outline's room; how many ranges of letters (u16), each a first and last letter and the number of
//! the first one's picture; how many letters, four bytes for each about its width; then at the next 0x80 the pictures:
//! 2C: one jIMG with all of them in cells, LA4. The letter is the color, the letter with its outline the alpha
//! 2F: the game copies the letters it needs into a sheet of its own (RGBA8, red and alpha). Where each one starts (u32), then its
//!     pixels, the outline in the high half of a byte: after two equal ones comes how often that one is there, less one

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use ab_glyph::{Font as _, FontRef, OutlineCurve, VariableFont};

use crate::smooth::{Part, TIMES};
use crate::texture::{TextureFormat, sample_texel};

static MURECHO: &[u8] = include_bytes!("murecho.ttf");

const ALIGNMENT: usize = 0x80;
const IN_CELLS: u8 = 0x2C;
const LOOSE: u8 = 0x2F;
/// the one font with more room (special04_l, the numbers of photo fusions) has slanted digits with a look of their own, it stays
const MOST_ROOM: usize = 4;
/// the weights tried, the one that has as much ink as the game's letters is taken
const WEIGHTS: [f32; 6] = [400.0, 500.0, 600.0, 700.0, 800.0, 900.0];
/// a letter further than this from where the others of its kind have it, in the game's pixels, gets the exact height the game has
const TOO_FAR: f32 = 1.2;
/// how many lines through each row of pixels tell how much of them a letter covers
const LINES: usize = 8;
/// how many straight lines a curve is drawn with, a letter is some hundred pixels high at most
const STEPS: usize = 8;

static ON: AtomicBool = AtomicBool::new(false);
static FONTS: RwLock<Vec<Arc<Font>>> = RwLock::new(Vec::new());
/// counts the changes to both, so the textures decoded already look again
static CHANGES: AtomicU64 = AtomicU64::new(0);

/// where something is, in the game's pixels from its cell's corner, or in parts of the scale for Murecho's (the baseline is 0 then)
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extent {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

/// a pixel of a letter: the letter, the letter with its outline
type Pixel = (u8, u8);

/// a letter as the game has it, 0 to 15 per pixel
struct Glyph {
    letter: char,
    pixels: Vec<Pixel>,
    ink: Option<Extent>,
}

/// where Murecho's letter goes: its scale and the place of its origin
#[derive(Clone, Copy, Debug)]
struct Place {
    scale: (f32, f32),
    origin: (f32, f32),
}

struct Fit {
    weight: f32,
    outline: f32,
    places: Vec<Option<Place>>,
}

pub struct Font {
    /// the size of a letter's picture
    size: (usize, usize),
    /// how far apart they are in a sheet
    cell: (usize, usize),
    glyphs: Vec<Glyph>,
    sheet: Sheet,
    fit: OnceLock<Fit>,
    /// the large letters made so far
    drawn: Vec<OnceLock<Option<Vec<Pixel>>>>,
}

enum Sheet {
    /// one texture has them all, known by its bytes
    Whole { hash: u64, width: usize, height: usize },
    /// the game writes them into sheets, known by the letters' pixels
    Loose(HashMap<u64, usize>),
}

/// the letters a texture has
pub struct Found {
    /// in the game's own sheets only red counts
    red: bool,
    /// the corner of the cell, the font and the number of the letter in it
    letters: Vec<(usize, usize, Arc<Font>, usize)>,
}

/// draw them from now on, or no longer
pub fn set_on(on: bool) {
    if ON.swap(on, Ordering::Relaxed) != on {
        CHANGES.fetch_add(1, Ordering::Release);
    }
}

/// the fonts of the game that starts, whole files. Returns how many of them are used
pub fn set_fonts<'a>(files: impl Iterator<Item = &'a [u8]>) -> usize {
    let fonts: Vec<Arc<Font>> = files.filter_map(Font::read).map(Arc::new).collect();
    let count = fonts.len();
    *FONTS.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = fonts;
    CHANGES.fetch_add(1, Ordering::Release);
    count
}

pub(crate) fn changes() -> u64 {
    CHANGES.load(Ordering::Acquire)
}

/// the letters in a texture, none for most textures. hash: raster::fingerprint of its bytes
pub(crate) fn find(hash: u64, format: TextureFormat, width: usize, height: usize, texels: &[[u8; 4]]) -> Option<Arc<Found>> {
    if !ON.load(Ordering::Relaxed) || !matches!(format, TextureFormat::La4 | TextureFormat::Rgba8) {
        return None;
    }
    let fonts = FONTS.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut letters = Vec::new();
    for font in fonts.iter() {
        match &font.sheet {
            Sheet::Whole { hash: own, width: wide, height: high } => {
                if format == TextureFormat::La4 && (*own, *wide, *high) == (hash, width, height) {
                    letters.extend((0..font.glyphs.len()).map(|number| {
                        let (x, y) = font.corner(number, width);
                        (x, y, font.clone(), number)
                    }));
                }
            }
            Sheet::Loose(numbers) if format == TextureFormat::Rgba8 && width >= font.cell.0 && height >= font.cell.1 => {
                for y in (0..=height - font.cell.1).step_by(font.cell.1) {
                    for x in (0..=width - font.cell.0).step_by(font.cell.0) {
                        let pixels = (0..font.size.1).flat_map(|row| &texels[(y + row) * width + x..][..font.size.0]);
                        if let Some(&number) = letter_hash(pixels.map(|texel| texel[0] >> 4)).and_then(|hash| numbers.get(&hash)) {
                            letters.push((x, y, font.clone(), number));
                        }
                    }
                }
            }
            Sheet::Loose(_) => {}
        }
    }
    (!letters.is_empty()).then(|| Arc::new(Found { red: format == TextureFormat::Rgba8, letters }))
}

/// tells a letter from the others, None for an empty cell
fn letter_hash(pixels: impl Iterator<Item = u8>) -> Option<u64> {
    let (mut hash, mut any) = (0u64, 0);
    for pixel in pixels {
        any |= pixel;
        hash = (hash.rotate_left(5) ^ pixel as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
    }
    (any > 0).then_some(hash)
}

impl Found {
    /// draws the letters that a part of the texture has into its large picture, row: how many bytes a row of that has
    pub(crate) fn draw(&self, out: &mut [u8], row: usize, part: Part) {
        use rayon::prelude::*;
        let inside = |(x, y, font, _): &&(usize, usize, Arc<Font>, usize)| {
            *x < part.right && x + font.cell.0 > part.left && *y < part.bottom && y + font.cell.1 > part.top
        };
        let wanted: Vec<_> = self.letters.iter().filter(inside).collect();
        // made on all threads there are, then only copied
        wanted.par_iter().for_each(|(_, _, font, number)| {
            font.large(*number);
        });
        for (x, y, font, number) in wanted {
            let Some(letter) = font.large(*number) else { continue };
            for (line, pixels) in letter.chunks_exact(font.cell.0 * TIMES).enumerate() {
                let start = (y * TIMES + line) * row + x * TIMES * 4;
                for (texel, &(ink, all)) in out[start..][..pixels.len() * 4].chunks_exact_mut(4).zip(pixels) {
                    let other = if self.red { 0 } else { ink };
                    texel.copy_from_slice(&[ink, other, other, all]);
                }
            }
        }
    }
}

fn half(file: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn word(file: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?) as usize)
}

impl Font {
    fn read(file: &[u8]) -> Option<Font> {
        if file.get(..4)? != b"jFNT" || file.len() < 0x20 {
            return None;
        }
        let room = file[15] as usize;
        let size = (file[12] as usize + room, file[13] as usize + room);
        if room > MOST_ROOM || size.0 < 8 || size.1 < 8 {
            return None;
        }
        let cell = (size.0 + 1, size.1 + 1);
        let ranges = half(file, 16)?;
        let counted = 18 + ranges * 6;
        let count = half(file, counted)?;
        let mut letters = vec!['\0'; count];
        for range in 0..ranges {
            let at = 18 + range * 6;
            let (first, last, number) = (half(file, at)?, half(file, at + 2)?, half(file, at + 4)?);
            for letter in first..=last {
                *letters.get_mut(number + letter - first)? = char::from_u32(letter as u32)?;
            }
        }
        let pictures = file.get((counted + 2 + count * 4).next_multiple_of(ALIGNMENT)..)?;
        let (pixels, sheet) = match file[9] {
            IN_CELLS => Font::in_cells(pictures, count, size, cell)?,
            LOOSE => Font::loose(pictures, count, size)?,
            _ => return None,
        };
        let glyph = |(letter, pixels): (char, Vec<Pixel>)| Glyph { letter, ink: extent(&pixels, size.0), pixels };
        let glyphs: Vec<Glyph> = letters.into_iter().zip(pixels).map(glyph).collect();
        let drawn = glyphs.iter().map(|_| OnceLock::new()).collect();
        Some(Font { size, cell, glyphs, sheet, fit: OnceLock::new(), drawn })
    }

    fn in_cells(file: &[u8], count: usize, size: (usize, usize), cell: (usize, usize)) -> Option<(Vec<Vec<Pixel>>, Sheet)> {
        if file.get(..4)? != b"jIMG" {
            return None;
        }
        let (width, height) = (half(file, 8)?, half(file, 10)?);
        let texels = file.get(ALIGNMENT..ALIGNMENT + width * height)?;
        let columns = width / cell.0;
        if columns == 0 || count.div_ceil(columns) * cell.1 > height {
            return None;
        }
        let pixel = |x: usize, y: usize| {
            let [ink, _, _, all] = sample_texel(texels, TextureFormat::La4, width as u32, x as u32, y as u32);
            (ink >> 4, all >> 4)
        };
        let letter = |number: usize| {
            let (left, top) = (number % columns * cell.0, number / columns * cell.1);
            (0..size.0 * size.1).map(|at| pixel(left + at % size.0, top + at / size.0)).collect()
        };
        Some(((0..count).map(letter).collect(), Sheet::Whole { hash: crate::raster::fingerprint(texels), width, height }))
    }

    fn loose(file: &[u8], count: usize, size: (usize, usize)) -> Option<(Vec<Vec<Pixel>>, Sheet)> {
        let mut letters = Vec::with_capacity(count);
        for number in 0..count {
            letters.push(unpack(file.get(word(file, number * 4)?..)?, size.0 * size.1)?);
        }
        let hash = |(number, pixels): (usize, &Vec<Pixel>)| Some((letter_hash(pixels.iter().map(|pixel| pixel.0))?, number));
        // the same picture for two letters: the first is as good
        let numbers = letters.iter().enumerate().rev().filter_map(hash).collect();
        Some((letters, Sheet::Loose(numbers)))
    }

    fn corner(&self, number: usize, width: usize) -> (usize, usize) {
        let columns = width / self.cell.0;
        (number % columns * self.cell.0, number / columns * self.cell.1)
    }

    /// a letter as large as in the picture, a whole cell; None: it stays the game's
    fn large(&self, number: usize) -> Option<&[Pixel]> {
        let make = || {
            let fit = self.fit.get_or_init(|| self.fitted());
            let ink = draw(&murecho(fit.weight), self.glyphs[number].letter, fit.places[number]?, self.cell);
            let all = outlined(&ink, self.cell.0 * TIMES, fit.outline * TIMES as f32);
            let byte = |value: f32| (value * 255.0 + 0.5) as u8;
            Some(ink.iter().zip(all).map(|(&ink, all)| (byte(ink), byte(all))).collect())
        };
        self.drawn[number].get_or_init(make).as_deref()
    }

    /// Murecho's weight, the letters' places and the outline that come nearest to the game's letters
    fn fitted(&self) -> Fit {
        // signs differ too much to tell the weight
        let plain = |&number: &usize| !matches!(Kind::of(self.glyphs[number].letter), Kind::Sign | Kind::Large | Kind::Small);
        let telling: Vec<usize> = (0..self.glyphs.len()).filter(plain).step_by((self.glyphs.len() / 100).max(1)).collect();
        let off = |weight: f32| {
            let font = murecho(weight);
            let places = self.places(&font);
            let (mut own, mut game) = (0.0, 0.0);
            for &number in &telling {
                let Some(place) = places[number] else { continue };
                own += draw(&font, self.glyphs[number].letter, place, self.cell).iter().sum::<f32>() / (TIMES * TIMES) as f32;
                game += self.glyphs[number].pixels.iter().map(|pixel| pixel.0 as f32 / 15.0).sum::<f32>();
            }
            ((own - game).abs(), weight, places)
        };
        let (_, weight, places) = WEIGHTS.into_iter().map(off).min_by(|a, b| a.0.total_cmp(&b.0)).expect("a weight");

        let font = murecho(weight);
        let samples: Vec<(usize, Vec<f32>)> = telling
            .iter()
            .step_by((telling.len() / 12).max(1))
            .filter_map(|&number| Some((number, draw(&font, self.glyphs[number].letter, places[number]?, self.cell))))
            .collect();
        let difference = |outline: f32| -> f32 { samples.iter().map(|(number, ink)| self.outline_off(*number, ink, outline)).sum() };
        let steps = (0..=16).map(|step| step as f32 * 0.25);
        let outline = steps.map(|outline| (difference(outline), outline)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |best| best.1);
        Fit { weight, outline, places }
    }

    /// how far a letter with this outline is from the game's
    fn outline_off(&self, number: usize, ink: &[f32], outline: f32) -> f32 {
        let wide = self.cell.0 * TIMES;
        let all = outlined(ink, wide, outline * TIMES as f32);
        let mut off = 0.0;
        for (at, pixel) in self.glyphs[number].pixels.iter().enumerate() {
            let (x, y) = (at % self.size.0 * TIMES, at / self.size.0 * TIMES);
            let sum: f32 = (0..TIMES).map(|line| all[(y + line) * wide + x..][..TIMES].iter().sum::<f32>()).sum();
            off += (sum / (TIMES * TIMES) as f32 - pixel.1 as f32 / 15.0).abs();
        }
        off
    }

    /// letters of a kind keep their heights to each other as Murecho has them, on the game's lines; how wide each is comes from the game's
    fn places(&self, font: &FontRef) -> Vec<Option<Place>> {
        let own: Vec<Option<Extent>> = self.glyphs.iter().map(|glyph| measured(font, glyph.letter)).collect();
        let lines = |kinds: &[Kind]| {
            let of_kinds = self.glyphs.iter().zip(&own).filter(|(glyph, _)| kinds.contains(&Kind::of(glyph.letter)));
            let points = of_kinds.filter_map(|(glyph, own)| Some((glyph.ink?, (*own)?)));
            line_through(points.flat_map(|(game, own)| [(own.top, game.top), (own.bottom, game.bottom)]))
        };
        let of_text = lines(&[Kind::Digit, Kind::Capital]);
        let of_kind: HashMap<Kind, Option<(f32, f32)>> = Kind::ALL.into_iter().map(|kind| (kind, lines(&[kind]))).collect();
        let place = |(glyph, own): (&Glyph, &Option<Extent>)| {
            let (game, own) = (glyph.ink?, (*own)?);
            let kind = Kind::of(glyph.letter);
            let (mut scale, mut line) = if kind == Kind::Sign { None } else { of_kind[&kind] }.or(of_text)?;
            let off = |own: f32, game: f32| (own * scale + line - game).abs();
            if off(own.top, game.top).max(off(own.bottom, game.bottom)) > TOO_FAR {
                scale = (game.bottom - game.top) / (own.bottom - own.top);
                line = game.top - own.top * scale;
            }
            let (width, wide) = (own.right - own.left, game.right - game.left);
            // never wider than the game's; a narrower one (J) is only widened a little, that makes it bolder too
            let across = scale * (wide * 0.92 / (width * scale)).clamp(1.0, 1.08).min((wide + 0.3) / (width * scale));
            let middle = (game.left + game.right) / 2.0;
            Some(Place { scale: (across, scale), origin: (middle - (own.left + own.right) / 2.0 * across, line) })
        };
        self.glyphs.iter().zip(&own).map(place).collect()
    }
}

/// letters whose heights go together
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    Digit,
    Capital,
    Lower,
    /// with an accent, which the game squeezes a little
    Large,
    Small,
    Kana,
    Kanji,
    Sign,
}

impl Kind {
    const ALL: [Kind; 8] = [Kind::Digit, Kind::Capital, Kind::Lower, Kind::Large, Kind::Small, Kind::Kana, Kind::Kanji, Kind::Sign];

    fn of(letter: char) -> Kind {
        match letter {
            '0'..='9' => Kind::Digit,
            'A'..='Z' => Kind::Capital,
            'a'..='z' => Kind::Lower,
            '\u{C0}'..='\u{24F}' if letter.is_uppercase() => Kind::Large,
            '\u{C0}'..='\u{24F}' if letter.is_lowercase() => Kind::Small,
            '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}' => Kind::Kana,
            '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' => Kind::Kanji,
            _ => Kind::Sign,
        }
    }
}

/// the pixels of a loose letter
fn unpack(packed: &[u8], count: usize) -> Option<Vec<Pixel>> {
    let mut pixels = Vec::with_capacity(count);
    let mut packed = packed.iter();
    let mut last = None;
    while pixels.len() < count {
        let byte = *packed.next()?;
        let pixel = (byte & 15, byte >> 4);
        pixels.push(pixel);
        if last == Some(byte) {
            let more = (*packed.next()? as usize).checked_sub(1)?;
            pixels.extend(std::iter::repeat_n(pixel, more));
            last = None;
        } else {
            last = Some(byte);
        }
    }
    (pixels.len() == count).then_some(pixels)
}

/// where a letter's ink is; a pixel at its edge that is half as strong is half covered
fn extent(pixels: &[Pixel], width: usize) -> Option<Extent> {
    let height = pixels.len() / width;
    let strongest = |inks: &mut dyn Iterator<Item = u8>| inks.max().unwrap_or(0) as f32 / 15.0;
    let rows: Vec<f32> = (0..height).map(|y| strongest(&mut (0..width).map(|x| pixels[y * width + x].0))).collect();
    let columns: Vec<f32> = (0..width).map(|x| strongest(&mut (0..height).map(|y| pixels[y * width + x].0))).collect();
    let ends = |strengths: &[f32]| {
        let first = strengths.iter().position(|&strength| strength > 0.1)?;
        let last = strengths.iter().rposition(|&strength| strength > 0.1)?;
        Some((first as f32 + 1.0 - strengths[first], last as f32 + strengths[last])).filter(|ends| ends.1 > ends.0)
    };
    let ((top, bottom), (left, right)) = (ends(&rows)?, ends(&columns)?);
    Some(Extent { left, top, right, bottom })
}

/// the scale and the start of the straight line nearest to these points
fn line_through(points: impl Iterator<Item = (f32, f32)>) -> Option<(f32, f32)> {
    let points: Vec<(f32, f32)> = points.collect();
    let count = points.len() as f32;
    let (x, y) = points.iter().fold((0.0, 0.0), |sum, point| (sum.0 + point.0 / count, sum.1 + point.1 / count));
    let (mut both, mut own) = (0.0, 0.0);
    for point in &points {
        both += (point.0 - x) * (point.1 - y);
        own += (point.0 - x) * (point.0 - x);
    }
    let scale = both / own;
    (points.len() >= 4 && scale.is_finite() && scale > 0.0).then_some((scale, y - x * scale))
}

fn murecho(weight: f32) -> FontRef<'static> {
    let mut font = FontRef::try_from_slice(MURECHO).expect("the font that comes with the port");
    font.set_variation(b"wght", weight);
    font
}

type Point = (f32, f32);

/// a letter's edges as straight lines, in parts of its scale from its origin, down is positive
/// the Latin letters as wide as a kanji are the plain ones here
fn edges(font: &FontRef, letter: char) -> Option<Vec<(Point, Point)>> {
    let plain = match letter {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(letter as u32 - 0xFEE0),
        _ => None,
    };
    let id = [Some(letter), plain].into_iter().flatten().map(|letter| font.glyph_id(letter)).find(|id| id.0 != 0)?;
    let height = font.height_unscaled();
    let mut edges = Vec::new();
    for curve in font.outline(id)?.curves {
        let points: Vec<Point> = match curve {
            OutlineCurve::Line(a, b) => vec![a, b],
            OutlineCurve::Quad(a, b, c) => vec![a, b, c],
            OutlineCurve::Cubic(a, b, c, d) => vec![a, b, c, d],
        }
        .into_iter()
        .map(|point| (point.x / height, -point.y / height))
        .collect();
        // de Casteljau
        let at = |t: f32| {
            let mut points = points.clone();
            while points.len() > 1 {
                points = points.windows(2).map(|pair| (pair[0].0 + (pair[1].0 - pair[0].0) * t, pair[0].1 + (pair[1].1 - pair[0].1) * t)).collect();
            }
            points[0]
        };
        let steps = if points.len() == 2 { 1 } else { STEPS };
        let ends: Vec<Point> = (0..=steps).map(|step| at(step as f32 / steps as f32)).collect();
        edges.extend(ends.windows(2).map(|pair| (pair[0], pair[1])));
    }
    Some(edges)
}

fn measured(font: &FontRef, letter: char) -> Option<Extent> {
    let none = Extent { left: f32::MAX, top: f32::MAX, right: f32::MIN, bottom: f32::MIN };
    let extent = edges(font, letter)?.iter().flat_map(|edge| [edge.0, edge.1]).fold(none, |sum, (x, y)| Extent {
        left: sum.left.min(x),
        top: sum.top.min(y),
        right: sum.right.max(x),
        bottom: sum.bottom.max(y),
    });
    Some(extent).filter(|own| own.right > own.left && own.bottom > own.top)
}

/// Murecho's letter in a cell, TIMES as large: how much of each pixel it covers. ab_glyph's own drawing isn't used: at some sizes it fills
/// what is beside a letter too (Y at 27x33 became a gray box). A letter's parts overlap in this font, so what counts is how often
/// the edges go around a place (nonzero), not how many there are
fn draw(font: &FontRef, letter: char, place: Place, cell: (usize, usize)) -> Vec<f32> {
    let (width, height) = (cell.0 * TIMES, cell.1 * TIMES);
    let mut ink = vec![0.0; width * height];
    let put = |(x, y): Point| ((x * place.scale.0 + place.origin.0) * TIMES as f32, (y * place.scale.1 + place.origin.1) * TIMES as f32);
    let edges: Vec<(Point, Point)> = edges(font, letter).unwrap_or_default().into_iter().map(|(a, b)| (put(a), put(b))).collect();
    let mut crossings: Vec<(f32, i32)> = Vec::new();
    for line in 0..height * LINES {
        let y = (line as f32 + 0.5) / LINES as f32;
        crossings.clear();
        crossings.extend(edges.iter().filter(|(a, b)| (a.1 <= y) != (b.1 <= y)).map(|(a, b)| {
            let x = a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1);
            (x.clamp(0.0, width as f32), if a.1 < b.1 { 1 } else { -1 })
        }));
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut around = 0;
        let row = &mut ink[line / LINES * width..][..width];
        for pair in crossings.windows(2) {
            around += pair[0].1;
            let (from, to) = (pair[0].0, pair[1].0);
            if around != 0 {
                for x in from as usize..(to.ceil() as usize).min(width) {
                    row[x] += (to.min(x as f32 + 1.0) - from.max(x as f32)).max(0.0) / LINES as f32;
                }
            }
        }
    }
    ink.iter_mut().for_each(|ink| *ink = ink.min(1.0));
    ink
}

/// the letter with an outline around it, this many pixels wide
fn outlined(ink: &[f32], width: usize, outline: f32) -> Vec<f32> {
    let height = ink.len() / width;
    let inside = |x: i64, y: i64| (0..width as i64).contains(&x) && (0..height as i64).contains(&y);
    let mut all = ink.to_vec();
    let reach = (outline + 1.0).ceil() as i64;
    for at in (0..ink.len()).filter(|&at| ink[at] > 0.0) {
        let (x, y) = ((at % width) as i64, (at / width) as i64);
        // the outline starts at the letter's edge, the pixels further in add nothing
        let around = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)];
        if around.iter().all(|&(x, y)| inside(x, y) && ink[y as usize * width + x as usize] >= 1.0) {
            continue;
        }
        for (down, across) in (-reach..=reach).flat_map(|down| (-reach..=reach).map(move |across| (down, across))) {
            let (x, y) = (x + across, y + down);
            if inside(x, y) {
                // from this pixel's middle to the edge in the letter's pixel
                let distance = ((across * across + down * down) as f32).sqrt() + 0.5 - ink[at];
                let place = &mut all[y as usize * width + x as usize];
                *place = place.max((outline - distance + 0.5).clamp(0.0, 1.0));
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (19, 22);

    /// a loose font with 0 to 9 and A to Z as Murecho has them, 15x18 pixels and an outline
    fn font() -> Vec<u8> {
        let letters: Vec<char> = ('0'..='9').chain('A'..='Z').collect();
        let own = murecho(800.0);
        let mut file = b"jFNT\0\0\0\0\0\x2F\0\x04\x0F\x12\x33\x04\x02\0".to_vec();
        for (first, last, number) in [('0', '9', 0u16), ('A', 'Z', 10)] {
            for value in [first as u16, last as u16, number] {
                file.extend(value.to_le_bytes());
            }
        }
        file.extend((letters.len() as u16).to_le_bytes());
        file.resize((file.len() + letters.len() * 4).next_multiple_of(ALIGNMENT), 0);
        let mut starts = Vec::new();
        let mut packed: Vec<u8> = Vec::new();
        for letter in &letters {
            starts.extend(((letters.len() * 4 + packed.len()) as u32).to_le_bytes());
            let ink = draw(&own, *letter, Place { scale: (18.0, 18.0), origin: (3.0, 17.0) }, SIZE);
            let all = outlined(&ink, SIZE.0 * TIMES, 2.0 * TIMES as f32);
            let small = |large: &[f32], x: usize, y: usize| {
                let sum: f32 = (0..TIMES * TIMES).map(|at| large[(y * TIMES + at / TIMES) * SIZE.0 * TIMES + x * TIMES + at % TIMES]).sum();
                (sum / (TIMES * TIMES) as f32 * 15.0 + 0.5) as u8
            };
            let pixel = |at: usize| small(&all, at % SIZE.0, at / SIZE.0) << 4 | small(&ink, at % SIZE.0, at / SIZE.0);
            let bytes: Vec<u8> = (0..SIZE.0 * SIZE.1).map(pixel).collect();
            for run in bytes.chunk_by(|a, b| a == b) {
                packed.push(run[0]);
                if run.len() > 1 {
                    packed.extend([run[0], run.len() as u8 - 1]);
                }
            }
        }
        file.extend(starts);
        file.extend(packed);
        file
    }

    #[test]
    fn letters_are_unpacked() {
        assert_eq!(unpack(&[0x10, 0xF3, 0xF3, 3, 0x20], 6).unwrap(), [(0, 1), (3, 15), (3, 15), (3, 15), (3, 15), (0, 2)]);
        assert!(unpack(&[0x10, 0x10], 6).is_none());
    }

    #[test]
    fn a_letter_goes_where_the_game_has_it() {
        let font = Font::read(&font()).unwrap();
        let fit = font.fitted();
        assert_eq!((fit.weight, fit.outline), (800.0, 2.0));
        for (number, glyph) in font.glyphs.iter().enumerate() {
            let large = font.large(number).unwrap();
            for (at, &(ink, all)) in glyph.pixels.iter().enumerate() {
                let (x, y) = (at % font.size.0, at / font.size.0);
                let average = |value: &dyn Fn(&Pixel) -> u8| {
                    let texel = |at: usize| value(&large[(y * TIMES + at / TIMES) * font.cell.0 * TIMES + x * TIMES + at % TIMES]) as f32 / 255.0;
                    (0..TIMES * TIMES).map(texel).sum::<f32>() / (TIMES * TIMES) as f32
                };
                // about half a pixel off at most
                assert!((average(&|pixel| pixel.0) - ink as f32 / 15.0).abs() < 0.6, "{} at {x}, {y}", glyph.letter);
                assert!((average(&|pixel| pixel.1) - all as f32 / 15.0).abs() < 0.6, "around {} at {x}, {y}", glyph.letter);
            }
        }
    }

    #[test]
    fn letters_are_found_in_the_games_sheet() {
        let font = Arc::new(Font::read(&font()).unwrap());
        let (width, height) = (64, 64);
        let mut texels = vec![[0u8; 4]; width * height];
        for (at, &(ink, all)) in font.glyphs[12].pixels.iter().enumerate() {
            texels[(23 + at / SIZE.0) * width + 20 + at % SIZE.0] = [ink * 17, 0, 0, all * 17];
        }
        let look = |format| find(1, format, width, height, &texels);
        FONTS.write().unwrap().push(font);
        assert!(look(TextureFormat::Rgba8).is_none());
        set_on(true);
        let found = look(TextureFormat::Rgba8).unwrap();
        assert!(look(TextureFormat::La4).is_none());
        assert_eq!(found.letters.iter().map(|letter| (letter.0, letter.1, letter.3)).collect::<Vec<_>>(), [(20, 23, 12)]);
        let row = width * TIMES * 4;
        let mut out = vec![9u8; row * height * TIMES];
        found.draw(&mut out, row, Part { left: 0, top: 0, right: 16, bottom: 16 });
        assert!(out.iter().all(|&byte| byte == 9));
        found.draw(&mut out, row, Part { left: 32, top: 24, right: 40, bottom: 32 });
        let texel = |x: usize, y: usize| &out[y * TIMES * row + x * TIMES * 4..][..4];
        assert_eq!((texel(20, 23), texel(19, 23)), (&[0u8; 4][..], &[9u8; 4][..]));
        assert!(out.chunks_exact(4).any(|texel| texel == [255, 0, 0, 255]));
        set_on(false);
    }

    #[test]
    fn nothing_beside_a_letter_is_filled() {
        let font = murecho(800.0);
        for (letter, step) in ('!'..='~').flat_map(|letter| (0..40).map(move |step| (letter, step))) {
            let scale = 12.0 + step as f32 * 0.45;
            let place = Place { scale: (scale, scale), origin: (3.3, scale) };
            let (Some(own), cell) = (measured(&font, letter), (40, 48)) else { continue };
            let ink = draw(&font, letter, place, cell);
            let covered: f32 = ink.iter().sum();
            // the area that the edges enclose, parts that overlap count twice there
            let around: f32 = edges(&font, letter).unwrap().iter().map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f32>().abs() / 2.0;
            let around = around * (scale * TIMES as f32).powi(2);
            assert!(covered < around * 1.03 + 2.0 && covered > around * 0.8 - 2.0, "{letter} at {scale}: {covered}, not {around}");
            let faint = ink.iter().filter(|&&ink| ink > 0.0 && ink < 1.0).count() as f32;
            let edge = ((own.right - own.left) + (own.bottom - own.top)) * scale * TIMES as f32;
            assert!(faint < edge * 8.0, "{letter} at {scale}: {faint} pixels at its edge, it is {edge} long");
        }
    }

    /// FUSIONS_FONTS=<folder with jFNT files>: writes each font's letters as the game has them and as drawn here beside them
    #[test]
    #[ignore = "needs the game's files"]
    fn sheets_of_the_games_fonts() {
        use rayon::prelude::*;
        let entries: Vec<_> = std::fs::read_dir(std::env::var("FUSIONS_FONTS").unwrap()).unwrap().flatten().collect();
        entries.par_iter().for_each(|entry| {
            let Some(font) = std::fs::read(entry.path()).ok().and_then(|file| Font::read(&file)) else {
                return println!("{:?} is not used", entry.file_name());
            };
            let start = std::time::Instant::now();
            let columns = 32;
            let shown = font.glyphs.len().min(columns * 20);
            let missing: String = (0..font.glyphs.len()).filter(|&number| font.large(number).is_none()).map(|number| font.glyphs[number].letter).collect();
            let took = start.elapsed().as_millis();
            let (width, height) = (columns * font.cell.0 * TIMES, shown.div_ceil(columns) * font.cell.1 * TIMES);
            let mut pictures = [vec![0u8; width * height * 4], vec![0u8; width * height * 4]];
            for (number, glyph) in font.glyphs[..shown].iter().enumerate() {
                let (left, top) = (number % columns * font.cell.0 * TIMES, number / columns * font.cell.1 * TIMES);
                let large = font.large(number);
                for (x, y) in (0..font.cell.1 * TIMES).flat_map(|y| (0..font.cell.0 * TIMES).map(move |x| (x, y))) {
                    let small = match x / TIMES < font.size.0 && y / TIMES < font.size.1 {
                        true => glyph.pixels[y / TIMES * font.size.0 + x / TIMES],
                        false => (0, 0),
                    };
                    let small = (small.0 * 17, small.1 * 17);
                    let at = ((top + y) * width + left + x) * 4;
                    let own = large.map_or(small, |large| large[y * font.cell.0 * TIMES + x]);
                    for (picture, (ink, all)) in pictures.iter_mut().zip([small, own]) {
                        // white letters with black outlines on orange
                        let mix = |back: u32| (back * (255 - all as u32) / 255 + ink as u32).min(255) as u8;
                        picture[at..at + 4].copy_from_slice(&[mix(250), mix(170), mix(20), 255]);
                    }
                }
            }
            let fit = font.fit.get().unwrap();
            let count = font.glyphs.len();
            println!("{:?} {count} letters, weight {}, outline {}, {took} ms, missing {missing:?}", entry.file_name(), fit.weight, fit.outline);
            for (picture, name) in pictures.iter().zip(["game", "murecho"]) {
                crate::photo::write_png(&entry.path().with_extension(format!("{name}.png")), width as u32, height as u32, picture).unwrap();
            }
        });
    }
}

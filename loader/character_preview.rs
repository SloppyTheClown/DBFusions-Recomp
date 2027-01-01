//! draws a character from the game's files, without the game: the preview of the mod loader's character editor
//! formats: jMDL (a model and its textures), jMOT (motions), jIMG (a texture); addresses are those of code.bin 2.2.0
//! a mod's models come through here too, so every read is checked and a bad file is an error, never a panic
//! put into Zakuro by fix_zakuro.py as a module of packages.rs, its window is runtime/preview_window.rs

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use super::character_editor::{package_file, package_part, NONE, SLOTS};
use super::converter::{OpenGame, LOOK_COLOURS};
use super::parts::{crc32, part_id, part_name, word, LOOK_SIZE, ROOT};
use super::{jarc, library};

type Vec3 = [f32; 3];
type Matrix = [Vec3; 3];

/// the clips run at 30 frames a second (assumed, not measured in the game)
const FRAMES_PER_SECOND: f32 = 30.0;
/// a pose starts with a move into it of so many frames and repeats what follows: such clips end as they are at this frame
const INTO_POSE: f32 = 20.0;
/// drawn this much larger in both directions, then made smaller, for smooth edges
const SMOOTHING: usize = 2;
/// files kept decoded; all of them are forgotten when there are more
const MOST_KEPT: usize = 64;
/// the largest texture of the game is 1024 wide
const MOST_PIXELS: usize = 2048;

/// slots of SLOTS that aren't models of their own kind
const FACE_SLOT: usize = 4;
/// in a look
const BODY_SIZE: usize = 0x114;
const MOTION_SET: usize = 0x116;
const HAS_TAIL: usize = 0x118;
const GENDER: usize = 0x119;
const RACE: usize = 0x11A;
const OTHER_PARTS: usize = 0x11B;
/// the first 11 of LOOK_COLOURS colour vertices: a vertex says which with its alpha, 0x0F + 0x10 * index
const VERTEX_COLOURS: usize = 11;
const HAIR_COLOUR: usize = 2;
const EYE_COLOUR: usize = 11;

/// a part_v* id has the plain kind + 7; a row has the plain ids at +0x18: three, and three for looks with OTHER_PARTS (58A818)
const SHOWN: u32 = 7;
const SHOWN_ROW: usize = 0xF4;
const SHOWN_IDS: usize = 0x18;

/// motion_change_param.bin, read by 587720: u32 motion, then body class, gender, standing pose and second pose (0xFF: any), and the
/// clip at +12; the first row that fits counts
const CHANGE_ROW: usize = 16;
/// the motions of the character screens that the poses change
const STANDING: u32 = 0;
const SECOND: u32 = 0x27; // the second pose

/// tall.bin has the scale of these bones for each body size; a bone goes by the CRC-32 of its name, one row is of no bone
const TALL_BONES: [&str; 18] = [
    "Head_Face", "hang", "Body_Pelvis", "R_Leg_Thigh", "R_Leg_Calf", "R_Foot_Heel", "L_Leg_Thigh", "L_Leg_Calf", "L_Foot_Heel",
    "Body_Chest", "R_Arm_Upper", "R_Arm_Fore", "R_Hand_Palm", "L_Arm_Upper", "L_Arm_Fore", "L_Hand_Palm", "", "origin",
];
const TALL_ROW: usize = TALL_BONES.len() * 12;

/// the bones the shapes of a hand hang on, the plain one first; a clip says which is seen
const HANDS: [[u32; 7]; 2] = [
    [0xAB14_DFE9, 0x321D_8E53, 0x451A_BEC5, 0xDB7E_2B66, 0xAC79_1BF0, 0x3570_4A4A, 0x4277_7ADC],
    [0x9CF5_387A, 0x05FC_69C0, 0x72FB_5956, 0xEC9F_CCF5, 0x9B98_FC63, 0x0291_ADD9, 0x7596_9D4F],
];
/// the bones of a tail, seen when the look has one
const TAIL: [u32; 3] = [0xFCE9_4A09, 0x407F_918B, 0x77C1_73E3];

/// where the light comes from, and how bright the two bands are (chosen by eye, the game's values aren't known)
const LIGHT: Vec3 = [-0.3, 0.55, 0.78];
const LIT_FROM: f32 = 0.35;
const LIT: (f32, f32) = (0.6, 1.0);
const SHADED: (f32, f32) = (0.2, 0.8);
/// the face lies on the head, it may be so much behind it
const FACE_DEPTH: f32 = 0.004;
/// what the picture shows at least, in the models' units: an adult is about 1.4 high, so small characters look small
const LEAST_VIEW: (f32, f32) = (-0.06, 1.5);

/// which of a character's poses
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    Standing,
    Second,
}

/// who is to be drawn
#[derive(Clone, Debug, PartialEq)]
pub struct Subject {
    /// 0x120 bytes, for the colours and the size
    pub look: Vec<u8>,
    /// what it wears in each of SLOTS, as mod.json has it
    pub parts: Vec<String>,
    /// the zip that parts with @key are in
    pub package: Option<PathBuf>,
    /// the loader's, for parts of other mods
    pub data_dir: PathBuf,
    pub body_class: u8,
    /// the first and the second one's number
    pub poses: [u8; 2],
    pub pose: Pose,
}

/// how
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// since the pose began
    pub seconds: f32,
    /// radians, how far the character is turned
    pub turn: f32,
    /// width and height of the picture
    pub size: usize,
}

pub struct Picture {
    pub size: usize,
    /// premultiplied, nothing behind the character
    pub rgba: Vec<u8>,
    /// what couldn't be shown
    pub notes: Vec<String>,
}

// --- numbers ---

const IDENTITY: Matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn product(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|row| std::array::from_fn(|column| (0..3).map(|at| a[row][at] * b[at][column]).sum()))
}

fn apply(a: &Matrix, v: Vec3) -> Vec3 {
    std::array::from_fn(|row| a[row][0] * v[0] + a[row][1] * v[1] + a[row][2] * v[2])
}

fn each(a: Vec3, b: Vec3, with: impl Fn(f32, f32) -> f32) -> Vec3 {
    std::array::from_fn(|at| with(a[at], b[at]))
}

/// around x first, then y, then z
fn euler(angles: Vec3) -> Matrix {
    let [(sx, cx), (sy, cy), (sz, cz)] = angles.map(f32::sin_cos);
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
}

fn inverse(a: &Matrix) -> Option<Matrix> {
    let cofactor = |row: usize, column: usize| {
        let (r1, r2, c1, c2) = ((row + 1) % 3, (row + 2) % 3, (column + 1) % 3, (column + 2) % 3);
        a[r1][c1] * a[r2][c2] - a[r1][c2] * a[r2][c1]
    };
    let determinant: f32 = (0..3).map(|column| a[0][column] * cofactor(0, column)).sum();
    (determinant.abs() > 1e-12).then(|| std::array::from_fn(|row| std::array::from_fn(|column| cofactor(column, row) / determinant)))
}

/// a file whose reads are checked
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn cut(&self, at: usize, size: usize) -> Result<&'a [u8], String> {
        at.checked_add(size).and_then(|end| self.0.get(at..end)).ok_or_else(|| format!("it has nothing at 0x{at:X}"))
    }

    fn u8(&self, at: usize) -> Result<u8, String> {
        Ok(self.cut(at, 1)?[0])
    }

    fn u16(&self, at: usize) -> Result<usize, String> {
        self.cut(at, 2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]) as usize)
    }

    fn u32(&self, at: usize) -> Result<u32, String> {
        self.cut(at, 4).map(|bytes| word(bytes, 0))
    }

    /// a u32 that is a place or a count
    fn place(&self, at: usize) -> Result<usize, String> {
        self.u32(at).map(|value| value as usize)
    }

    fn f32(&self, at: usize) -> Result<f32, String> {
        self.u32(at).map(f32::from_bits).map(|value| if value.is_finite() { value } else { 0.0 })
    }

    fn vec3(&self, at: usize) -> Result<Vec3, String> {
        Ok([self.f32(at)?, self.f32(at + 4)?, self.f32(at + 8)?])
    }
}

// --- textures: jIMG ---

/// the header: size with the pixels at +4, width +8, height +10, format +12
const IMAGE_HEADER: usize = 128;
/// the formats the character files have, all 819 models and 57 faces (2026-12-22)
const RGBA4: u8 = 5;
const ETC1: u8 = 8;
const ETC1A4: u8 = 11;

#[derive(Clone)]
struct Image {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
}

impl Image {
    fn read(file: Bytes, at: usize) -> Result<Image, String> {
        if file.cut(at, 4)? != b"jIMG" {
            return Err("it isn't a texture".into());
        }
        let (width, height, format) = (file.u16(at + 8)?, file.u16(at + 10)?, file.u8(at + 12)?);
        let fits = |size: usize| size > 0 && size % 8 == 0 && size <= MOST_PIXELS;
        if !fits(width) || !fits(height) {
            return Err(format!("a texture is {width} x {height}"));
        }
        let bits = match format {
            RGBA4 => 16,
            ETC1 => 4,
            ETC1A4 => 8,
            _ => return Err(format!("a texture has the format {format}, which the preview doesn't know")),
        };
        let data = file.cut(at + IMAGE_HEADER, width * height * bits / 8)?;
        let mut pixels = vec![[0u8; 4]; width * height];
        // tiles of 8x8 pixels; in a tile the pixels, or the blocks of 4x4, go in a Z
        for (tile, content) in data.chunks_exact(bits * 8).enumerate() {
            let (left, top) = (tile % (width / 8) * 8, tile / (width / 8) * 8);
            if format == RGBA4 {
                for (index, pixel) in content.chunks_exact(2).enumerate() {
                    let x = index & 1 | index >> 1 & 2 | index >> 2 & 4;
                    let y = index >> 1 & 1 | index >> 2 & 2 | index >> 3 & 4;
                    let value = u16::from_le_bytes([pixel[0], pixel[1]]);
                    pixels[(top + y) * width + left + x] = [12, 8, 4, 0].map(|shift| (value >> shift & 15) as u8 * 17);
                }
                continue;
            }
            for (index, block) in content.chunks_exact(bits * 2).enumerate() {
                let long = |at: usize| (word(block, at) as u64) | (word(block, at + 4) as u64) << 32;
                let (alpha, colours) = if format == ETC1A4 { (long(0), long(8)) } else { (u64::MAX, long(0)) };
                etc1(colours, alpha, &mut pixels, width, left + index % 2 * 4, top + index / 2 * 4);
            }
        }
        Ok(Image { width, height, pixels })
    }

    /// repeated outside of 0..1; v counts from the bottom
    fn colour(&self, u: f32, v: f32) -> [f32; 4] {
        let place = |part: f32, size: usize| (((part - part.floor()) * size as f32) as usize).min(size - 1);
        self.pixels[place(1.0 - v, self.height) * self.width + place(u, self.width)].map(|part| part as f32 / 255.0)
    }
}

/// a block of 4x4 pixels: ETC1 as in OpenGL ES, its bytes the other way round, and four bits of alpha a pixel
fn etc1(bits: u64, alpha: u64, pixels: &mut [[u8; 4]], width: usize, left: usize, top: usize) {
    const STEPS: [[i32; 2]; 8] = [[2, 8], [5, 17], [9, 29], [13, 42], [18, 60], [24, 80], [33, 106], [47, 183]];
    let field = |at: usize, count: usize| (bits >> at) as i32 & ((1 << count) - 1);
    let (flipped, by_difference) = (field(32, 1) != 0, field(33, 1) != 0);
    let mut colours = [[0i32; 3]; 2];
    for channel in 0..3 {
        let shift = channel * 8;
        let (first, second) = if by_difference {
            let (first, step) = (field(59 - shift, 5), field(56 - shift, 3));
            let second = (first + if step > 3 { step - 8 } else { step }) & 31;
            (first << 3 | first >> 2, second << 3 | second >> 2)
        } else {
            (field(60 - shift, 4) * 17, field(56 - shift, 4) * 17)
        };
        (colours[0][channel], colours[1][channel]) = (first, second);
    }
    let steps = [STEPS[field(37, 3) as usize], STEPS[field(34, 3) as usize]];
    for index in 0..16 {
        let (x, y) = (index / 4, index % 4);
        let half = usize::from(if flipped { y >= 2 } else { x >= 2 });
        let step = steps[half][field(index, 1) as usize];
        let step = if field(index + 16, 1) != 0 { -step } else { step };
        let [r, g, b] = colours[half].map(|part| (part + step).clamp(0, 255) as u8);
        pixels[(top + y) * width + left + x] = [r, g, b, (alpha >> (index * 4) & 15) as u8 * 17];
    }
}

/// a face with its eyes and brows in the look's colours: textures of their own say where they are
fn coloured_face(face: &Image, coloured: [(Option<Arc<Image>>, Option<Vec3>); 2]) -> Image {
    let mut pixels = face.pixels.clone();
    for (mask, colour) in &coloured {
        let (Some(mask), Some(colour)) = (mask, colour) else { continue };
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let (x, y) = (index % face.width * mask.width / face.width, index / face.width * mask.height / face.height);
            let strength = mask.pixels[y * mask.width + x][0] as f32 / 255.0;
            for channel in 0..3 {
                let target = colour[channel].clamp(0.0, 1.0) * 255.0;
                pixel[channel] = (pixel[channel] as f32 * (1.0 - strength) + target * strength) as u8;
            }
        }
    }
    Image { width: face.width, height: face.height, pixels }
}

// --- models: jMDL ---

#[derive(Clone)]
struct Bone {
    hash: u32,
    /// a number from 1, 0: none
    parent: usize,
    at: Vec3,
    turn: Vec3,
    scale: Vec3,
}

#[derive(Clone)]
struct Material {
    texture: usize,
    colour: Vec3,
}

#[derive(Clone)]
struct Vertex {
    at: Vec3,
    normal: Vec3,
    colour: [u8; 4],
    uv: [f32; 2],
    /// in the draw's palette
    bones: [u8; 4],
    /// all 0 when the draw's first bone moves it
    weights: [f32; 4],
}

#[derive(Clone)]
struct Stream {
    vertices: Vec<Vertex>,
    /// all of them are in vertices
    indices: Vec<usize>,
}

#[derive(Clone)]
struct Draw {
    /// the bone it hangs on, which a clip can hide
    group: u32,
    first: usize,
    count: usize,
    material: usize,
    stream: usize,
    /// numbers of bones, 0: none
    palette: [usize; 16],
    /// lies over the rest, with the face's texture
    is_face: bool,
}

/// where a bone is: turn and scale, place
type Placed = (Matrix, Vec3);

#[derive(Clone)]
struct Model {
    bones: Vec<Bone>,
    /// numbers of the bones, parents before their children
    order: Vec<usize>,
    /// per number: takes a vertex back to its bone
    unbind: Vec<Placed>,
    materials: Vec<Material>,
    images: Vec<Image>,
    streams: Vec<Stream>,
    draws: Vec<Draw>,
}

const BONE_SIZE: usize = 48;
const DRAW_SIZE: usize = 68;
const STREAM_SIZE: usize = 24;
const INDEX_SIZE: usize = 16;

impl Model {
    fn read(content: &[u8]) -> Result<Model, String> {
        let file = Bytes(content);
        if content.get(..4) != Some(b"jMDL") {
            return Err("it isn't a model".into());
        }
        let header = |index: usize| file.place(4 + index * 4);
        let (mut image, bone, group, material, geometry, order) = (header(0)?, header(2)?, header(3)?, header(4)?, header(6)?, header(7)?);
        let mut images = Vec::new();
        while file.cut(image, 4).is_ok_and(|magic| magic == b"jIMG") {
            images.push(Image::read(file, image)?);
            image += file.place(image + 4)?.max(IMAGE_HEADER);
        }
        let mut bones = Vec::new();
        for index in 0..file.u16(bone)? {
            let at = bone + 4 + index * BONE_SIZE;
            let parent = file.u16(at + 0x2C)? & 0x7FFF;
            bones.push(Bone { hash: file.u32(at)?, parent, at: file.vec3(at + 8)?, turn: file.vec3(at + 0x14)?, scale: file.vec3(at + 0x20)? });
        }
        let mut materials = Vec::new();
        for index in 0..file.u16(material)? {
            let at = material + file.place(material + 4 + index * 4)?;
            // a word more is before the colours when it has over two textures
            let textures = file.u32(at + 24)? >> 8 & 255;
            let colour = at + (12 + usize::from(textures > 2)) * 4;
            materials.push(Material { texture: file.u16(at + 28)?, colour: file.vec3(colour)? });
        }
        let streams = Self::streams(file, geometry)?;
        let mut draws = Vec::new();
        for index in 0..file.place(group)? {
            let at = group + file.place(group + 4 + index * 4)?;
            let hangs_on = file.u16(at + 2)?.checked_sub(1).and_then(|bone| bones.get(bone)).map_or(0, |bone: &Bone| bone.hash);
            for number in 0..file.place(at + 36)? {
                let at = at + 40 + number * DRAW_SIZE;
                let mut palette = [0; 16];
                for (index, bone) in palette.iter_mut().enumerate() {
                    let number = file.u16(at + 12 + index * 2)?;
                    *bone = if number <= bones.len() { number } else { 0 };
                }
                let (first, count, material, stream) = (file.place(at)?, file.place(at + 4)?, file.u16(at + 8)?, file.u16(at + 10)?);
                let fits = streams.get(stream).is_some_and(|stream| {
                    // the shapes of a model can share a list of indices, so only the part that is drawn has to fit the corners
                    let used = first.checked_add(count).and_then(|end| stream.indices.get(first..end));
                    used.is_some_and(|used| used.iter().all(|index| *index < stream.vertices.len()))
                });
                if !fits || material >= materials.len() {
                    return Err("it draws something it doesn't have".into());
                }
                draws.push(Draw { group: hangs_on, first, count, material, stream, palette, is_face: false });
            }
        }
        // how many draws are solid and how many go over them, then their numbers in that order
        let (solid, over) = (file.u16(order)?, file.u16(order + 2)?);
        for index in solid..solid + over {
            if let Some(draw) = draws.get_mut(file.u16(order + 4 + index * 4)?) {
                draw.is_face = true;
            }
        }
        let order = parents_first(&bones)?;
        let mut model = Model { bones, order, unbind: Vec::new(), materials, images, streams, draws };
        model.bind();
        Ok(model)
    }

    fn bind(&mut self) {
        let bound = self.places(&HashMap::new(), &HashMap::new());
        self.unbind = bound
            .into_iter()
            .map(|(matrix, at)| {
                let back = inverse(&matrix).unwrap_or(IDENTITY);
                (back, apply(&back, at).map(|part| -part))
            })
            .collect();
    }

    /// the furthest a bone is from the body's of the same name, while nothing moves
    fn off_from(&self, body: &Model) -> f32 {
        let (still, plain) = (HashMap::new(), HashMap::new());
        let (places, of_body) = (self.places(&still, &plain), body.places(&still, &plain));
        let of_body: HashMap<u32, Vec3> = body.bones.iter().zip(&of_body[1..]).map(|(bone, (_, at))| (bone.hash, *at)).collect();
        let shared = self.bones.iter().zip(&places[1..]).filter_map(|(bone, (_, at))| Some(each(*at, *of_body.get(&bone.hash)?, |a, b| a - b)));
        shared.flatten().map(f32::abs).fold(0.0, f32::max)
    }

    /// This part with the bones of the body where both have them; None: its own are fine.
    /// A mod's part can have a skeleton of another size than its shape (the hair of "Tora" 1.0.3: ten times), it floated far above the head.
    /// How the game deals with that isn't known, only that such a mod was made to look right in it
    fn on_the_bones_of(&self, body: &Model) -> Option<Model> {
        // the game's own parts are up to 0.402 off (test real_parts_share_their_bones), a figure is about 1.4 high
        const TOO_FAR: f32 = 1.0;
        if self.off_from(body) < TOO_FAR {
            return None;
        }
        let of_body: HashMap<u32, &Bone> = body.bones.iter().map(|bone| (bone.hash, bone)).collect();
        let mut model = self.clone();
        for bone in &mut model.bones {
            if let Some(own) = of_body.get(&bone.hash) {
                (bone.at, bone.turn, bone.scale) = (own.at, own.turn, own.scale);
            }
        }
        model.bind();
        Some(model)
    }

    fn streams(file: Bytes, geometry: usize) -> Result<Vec<Stream>, String> {
        // what an attribute is: floats, signed bytes, bytes, bytes, bytes, i16
        const AT: usize = 1;
        const NORMAL: usize = 2;
        const WEIGHTS: usize = 5;
        const BONES: usize = 6;
        const COLOUR: usize = 7;
        const UV: usize = 8;
        let (at_scale, normal_scale, uv_scale) = (file.f32(0x30)?, file.f32(0x34)?, file.f32(0x38)?);
        let (count, table, index_table) = (file.place(geometry)?, geometry + file.place(geometry + 4)?, geometry + file.place(geometry + 12)?);
        let mut streams = Vec::new();
        for number in 0..count {
            let entry = table + number * STREAM_SIZE;
            let (start, size) = (geometry + file.place(entry)?, file.place(entry + 4)?);
            let (attributes, attributes_at, index_entry) = (file.place(entry + 8)?, geometry + file.place(entry + 12)?, file.place(entry + 16)?);
            let (mut places, mut stride) = ([None; 9], 0);
            for index in 0..attributes {
                let (offset, kind) = (file.place(attributes_at + index * 8)?, file.place(attributes_at + index * 8 + 4)?);
                stride = kind >> 24;
                if let Some(place) = places.get_mut(kind & 255) {
                    *place = Some(offset);
                }
            }
            let Some(at) = places[AT].filter(|_| stride > 0) else { return Err("a shape has no places".into()) };
            file.cut(start, size)?;
            // the rest of the division is padding
            let mut vertices = Vec::with_capacity(size / stride);
            for vertex in (0..size / stride).map(|index| start + index * stride) {
                let four = |kind: usize| -> Result<Option<[u8; 4]>, String> {
                    places[kind].map(|offset| file.cut(vertex + offset, 4).map(|bytes| [bytes[0], bytes[1], bytes[2], bytes[3]])).transpose()
                };
                let weights = four(WEIGHTS)?.unwrap_or_default().map(f32::from);
                let sum: f32 = weights.iter().sum();
                let normal = match places[NORMAL] {
                    Some(offset) => file.cut(vertex + offset, 3)?.iter().map(|part| *part as i8 as f32 * normal_scale).collect(),
                    None => vec![0.0; 3],
                };
                let uv = match places[UV] {
                    Some(offset) => [file.u16(vertex + offset)?, file.u16(vertex + offset + 2)?].map(|part| part as u16 as i16 as f32 * uv_scale),
                    None => [0.0; 2],
                };
                vertices.push(Vertex {
                    at: file.vec3(vertex + at)?.map(|part| part * at_scale),
                    normal: [normal[0], normal[1], normal[2]],
                    colour: four(COLOUR)?.unwrap_or([255; 4]),
                    uv,
                    bones: four(BONES)?.unwrap_or_default().map(|bone| bone & 15),
                    weights: if sum > 0.0 { weights.map(|weight| weight / sum) } else { [0.0; 4] },
                });
            }
            let entry = index_table + index_entry * INDEX_SIZE;
            let (start, count, are_long) = (entry + file.place(entry)?, file.place(entry + 8)?, file.u32(entry + 12)? != 0);
            let indices: Vec<usize> = if are_long {
                file.cut(start, count * 2)?.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]]) as usize).collect()
            } else {
                file.cut(start, count)?.iter().map(|index| *index as usize).collect()
            };
            streams.push(Stream { vertices, indices });
        }
        Ok(streams)
    }

    /// where each bone is, by number; what a clip adds and how long the bones are. A bone passes on where it is and how it is turned; its
    /// scale only moves its children
    fn places(&self, moved: &HashMap<u32, Moved>, lengths: &HashMap<u32, Vec3>) -> Vec<Placed> {
        let mut turned = vec![(IDENTITY, [0.0; 3], [1.0; 3]); self.bones.len() + 1];
        for number in &self.order {
            let bone = &self.bones[number - 1];
            let clip = moved.get(&bone.hash).copied().unwrap_or_default();
            let (parent, parent_at, parent_scale) = turned[bone.parent];
            let at = each(bone.at, clip.at, |place, more| place + more);
            let angles = std::array::from_fn(|axis| clip.turn[axis].unwrap_or(bone.turn[axis]));
            let scale = each(bone.scale, clip.scale.map(|part| part.unwrap_or(1.0)), |a, b| a * b);
            let scale = each(scale, lengths.get(&bone.hash).copied().unwrap_or([1.0; 3]), |a, b| a * b);
            let at = each(parent_at, apply(&parent, each(parent_scale, at, |a, b| a * b)), |a, b| a + b);
            turned[*number] = (product(&parent, &euler(angles)), at, scale);
        }
        turned.into_iter().map(|(matrix, at, scale)| (matrix.map(|row| each(row, scale, |a, b| a * b)), at)).collect()
    }
}

/// numbers of the bones, each after its parent
fn parents_first(bones: &[Bone]) -> Result<Vec<usize>, String> {
    let mut placed = vec![false; bones.len() + 1];
    placed[0] = true;
    let mut order = Vec::with_capacity(bones.len());
    while order.len() < bones.len() {
        let before = order.len();
        for (index, bone) in bones.iter().enumerate() {
            if !placed[index + 1] && placed.get(bone.parent).copied().unwrap_or(false) {
                placed[index + 1] = true;
                order.push(index + 1);
            }
        }
        if order.len() == before {
            return Err("its bones hang on each other".into());
        }
    }
    Ok(order)
}

// --- motions: jMOT ---

/// what a clip does with a bone at one moment
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Moved {
    /// is it seen?
    seen: Option<bool>,
    /// added to where the bone is
    at: Vec3,
    /// instead of the bone's
    turn: [Option<f32>; 3],
    /// times the bone's
    scale: [Option<f32>; 3],
}

struct Motion(Vec<u8>);

/// the size of a key, by the track's mode
const KEY_SIZES: [usize; 24] = [8, 8, 8, 16, 4, 4, 4, 6, 4, 4, 4, 6, 4, 4, 4, 8, 4, 4, 4, 6, 4, 4, 4, 6];
const CLIP_SIZE: usize = 20;
const TRACK_SIZE: usize = 12;
/// what a track is of; the three axes follow
const SEEN: usize = 1;
const PLACE: usize = 2;
const TURN: usize = 5;
const SCALE: usize = 8;

/// frame, value and the slopes before and after it
type Key = (f32, f32, f32, f32);

impl Motion {
    /// 0 bones, 1 clips, 2 which tracks, 3 tracks, 4 keys
    fn table(&self, index: usize) -> Result<usize, String> {
        Bytes(&self.0).place(0x14 + index * 4)
    }

    /// the last frame of a clip, 0 when there is none
    fn length(&self, clip: usize) -> usize {
        let file = Bytes(&self.0);
        let count = file.u16(12).unwrap_or(0);
        if clip >= count {
            return 0;
        }
        self.table(1).and_then(|table| file.u16(table + clip * CLIP_SIZE)).unwrap_or(0)
    }

    fn at(&self, clip: usize, frame: f32) -> Result<HashMap<u32, Moved>, String> {
        let file = Bytes(&self.0);
        let (bones, lists, tracks, keys) = (self.table(0)?, self.table(2)?, self.table(3)?, self.table(4)?);
        let entry = self.table(1)? + clip * CLIP_SIZE;
        let (properties, offset) = (file.place(entry + 8)?, file.u16(entry + 16)?);
        let mut moved = HashMap::new();
        for bone in 0..file.u16(14)? {
            let bone = bones + bone * 12;
            let list = file.place(lists + (file.place(bone + 8)? + offset) * 8)?;
            let mut one = Moved::default();
            for track in 0..list >> 24 {
                let track = tracks + ((list & 0xFF_FFFF) + track) * TRACK_SIZE;
                let (what, mode) = (file.u8(track + 2)? as usize, file.u8(track + 5)? as usize);
                if !(SEEN..SCALE + 3).contains(&what) {
                    continue;
                }
                let factor = file.f32(properties + file.u8(track + 3)? as usize * 12 + 8)?;
                let value = Self::value(file, keys + file.place(track + 8)?, file.u16(track)?, mode, what == SEEN, factor, frame)?;
                match what {
                    SEEN => one.seen = Some(value != 0.0),
                    PLACE..TURN => one.at[what - PLACE] = value,
                    TURN..SCALE => one.turn[what - TURN] = Some(value),
                    _ => one.scale[what - SCALE] = Some(value),
                }
            }
            moved.insert(file.u32(bone)?, one);
        }
        Ok(moved)
    }

    fn key(file: Bytes, at: usize, mode: usize, is_seen: bool, factor: f32) -> Result<Key, String> {
        let is_curve = mode & 3 == 3;
        if is_seen {
            return Ok((file.u16(at)? as f32, file.u8(at + 2)? as f32, 0.0, 0.0));
        }
        if mode < 4 {
            let (before, after) = if is_curve { (file.f32(at + 8)?, file.f32(at + 12)?) } else { (0.0, 0.0) };
            return Ok(((file.u32(at)? & 0x7FFF_FFFF) as f32, file.f32(at + 4)?, before, after));
        }
        let number = |index: usize| -> Result<f32, String> {
            let value = match mode {
                8..12 => file.u8(at + 2 + index)? as f32,
                12..16 => file.u16(at + 2 + index * 2)? as u16 as i16 as f32,
                _ => file.u8(at + 2 + index)? as i8 as f32,
            };
            Ok(value * factor)
        };
        let (before, after) = if is_curve { (number(1)?, number(2)?) } else { (0.0, 0.0) };
        Ok(((file.u16(at)? & 0x7FFF) as f32, number(0)?, before, after))
    }

    fn value(file: Bytes, at: usize, count: usize, mode: usize, is_seen: bool, factor: f32, frame: f32) -> Result<f32, String> {
        let size = *KEY_SIZES.get(mode).ok_or("a motion is of a kind the preview doesn't know")?;
        let key = |index: usize| Self::key(file, at + index * size, mode, is_seen, factor);
        // the last key that isn't after the frame, they are in order
        let (mut low, mut high) = (0, count);
        while high - low > 1 {
            let middle = (low + high) / 2;
            if key(middle)?.0 <= frame {
                low = middle;
            } else {
                high = middle;
            }
        }
        let first = key(low)?;
        if frame <= first.0 || low + 1 >= count || is_seen || mode & 3 <= 1 {
            return Ok(first.1);
        }
        let second = key(low + 1)?;
        let t = (frame - first.0) / (second.0 - first.0).max(1e-6);
        if mode & 3 == 2 {
            return Ok(first.1 + (second.1 - first.1) * t);
        }
        let (t2, t3) = (t * t, t * t * t);
        Ok((2.0 * t3 - 3.0 * t2 + 1.0) * first.1 + (t3 - 2.0 * t2 + t) * first.3 + (3.0 * t2 - 2.0 * t3) * second.1 + (t3 - t2) * second.2)
    }

    /// the frame a clip goes on from after its end: 0, or where the move into the pose is over
    fn repeats_from(&self, clip: usize) -> Result<f32, String> {
        let length = self.length(clip) as f32;
        if length <= INTO_POSE {
            return Ok(0.0);
        }
        let end = self.at(clip, length)?;
        let mut differences = [0.0f32; 2];
        for (difference, frame) in differences.iter_mut().zip([0.0, INTO_POSE]) {
            for (bone, moved) in self.at(clip, frame)? {
                let ends = end.get(&bone).map_or([None; 3], |moved| moved.turn);
                for (a, b) in moved.turn.into_iter().zip(ends) {
                    *difference = difference.max((a.unwrap_or(0.0) - b.unwrap_or(0.0)).abs());
                }
            }
        }
        Ok(if differences[0] <= differences[1] { 0.0 } else { INTO_POSE })
    }
}

/// which clip a motion is for somebody (587720): the first row that fits, or the motion's own
fn clip_of(table: &[u8], motion: u32, body_class: u8, gender: u8, poses: [u8; 2]) -> usize {
    let who = [body_class, gender, poses[0], poses[1]];
    let fits = |row: &&[u8]| word(row, 0) == motion && row[4..8].iter().zip(who).all(|(wanted, has)| *wanted == 0xFF || *wanted == has);
    table.chunks_exact(CHANGE_ROW).find(fits).map_or(motion, |row| word(row, 12)) as usize
}

/// the motions of the looks with a MOTION_SET of their own (58B554); the game has no file for "las"
fn motion_file(set: u8) -> Option<&'static str> {
    Some(match set {
        1 => "chara/gigant/bro_ooz/anim.jmot",
        2 => "chara/gigant/pil_mac/anim.jmot",
        3 => "chara/gigant/hlg/anim.jmot",
        4 => "chara/gigant/pcl_kyo/anim.jmot",
        5 => "chara/gigant/jnb/anim.jmot",
        8 => "chara/gigant/mxi/anim.jmot",
        _ => return None,
    })
}

const COMMON_MOTIONS: &str = "chara/common/anim.jmot";

// --- somebody, ready to be drawn ---

struct Scene {
    subject: Subject,
    /// of the zip the parts are in: it is read again when it was written
    written: Option<SystemTime>,
    models: Vec<Arc<Model>>,
    face: Option<Image>,
    motion: Arc<Motion>,
    clip: usize,
    repeats_from: f32,
    lengths: HashMap<u32, Vec3>,
    /// what is seen: the lowest and highest place, and how far from the middle
    bottom: f32,
    top: f32,
    notes: Vec<String>,
}

/// a corner as it is on the picture: x, y, depth; normal; colour; place in the texture
#[derive(Clone, Copy)]
struct Corner {
    at: Vec3,
    normal: Vec3,
    colour: Vec3,
    uv: [f32; 2],
}

fn colour_of(look: &[u8], index: usize) -> Option<Vec3> {
    let colour: Vec3 = std::array::from_fn(|at| f32::from_bits(word(look, LOOK_COLOURS[index] + at * 4)));
    // -1: as the model has it
    (colour.iter().all(|part| part.is_finite()) && colour[0] >= 0.0).then_some(colour)
}

impl Scene {
    fn frame(&self, seconds: f32) -> f32 {
        let (frame, length) = (seconds.max(0.0) * FRAMES_PER_SECOND, self.motion.length(self.clip) as f32);
        if frame <= length {
            return frame;
        }
        let repeated = length - self.repeats_from;
        if repeated > 0.0 { self.repeats_from + (frame - self.repeats_from) % repeated } else { length }
    }

    /// is what hangs on this bone seen? A clip that says it of one shape of a hand says it of all
    fn is_seen(&self, bone: u32, moved: &HashMap<u32, Moved>) -> bool {
        let says = |bone: &u32| moved.get(bone).and_then(|moved| moved.seen);
        if TAIL.contains(&bone) && self.subject.look[HAS_TAIL] == 0 {
            return false;
        }
        says(&bone).unwrap_or_else(|| {
            let hand = HANDS.iter().find(|hand| hand.contains(&bone));
            hand.is_none_or(|hand| bone == hand[0] || hand.iter().any(|shape| says(shape).is_some()))
        })
    }

    /// hands every triangle to be drawn to `with`: its corners in the models' units, turned, and its texture; faces come last
    fn triangles(&self, frame: f32, turned: f32, with: &mut dyn FnMut([Corner; 3], &Image, bool)) -> Result<(), String> {
        let moved = self.motion.at(self.clip, frame)?;
        let (sin, cos) = turned.sin_cos();
        let view = |v: Vec3| [cos * v[0] - sin * v[2], v[1], sin * v[0] + cos * v[2]];
        let colours: [Option<Vec3>; VERTEX_COLOURS] = std::array::from_fn(|index| colour_of(&self.subject.look, index));
        for is_face in [false, true] {
            for model in &self.models {
                let places = model.places(&moved, &self.lengths);
                let skin: Vec<Placed> = places
                    .iter()
                    .zip(&model.unbind)
                    .map(|((matrix, at), (back, back_at))| (product(matrix, back), each(apply(matrix, *back_at), *at, |a, b| a + b)))
                    .collect();
                for draw in model.draws.iter().filter(|draw| draw.is_face == is_face && self.is_seen(draw.group, &moved)) {
                    let stream = &model.streams[draw.stream];
                    let material = &model.materials[draw.material];
                    let image = if is_face { self.face.as_ref() } else { model.images.get(material.texture) };
                    let Some(image) = image else { continue };
                    let only = draw.palette.iter().copied().find(|bone| *bone > 0).unwrap_or(0);
                    let mut corners: Vec<Option<Corner>> = vec![None; stream.vertices.len()];
                    let mut corner = |index: usize| {
                        *corners[index].get_or_insert_with(|| {
                            let vertex = &stream.vertices[index];
                            let (mut at, mut normal) = ([0.0; 3], [0.0; 3]);
                            let mut follow = |bone: usize, weight: f32| {
                                let (matrix, place) = &skin[bone];
                                at = each(at, each(apply(matrix, vertex.at), *place, |a, b| a + b), |sum, part| sum + part * weight);
                                normal = each(normal, apply(matrix, vertex.normal), |sum, part| sum + part * weight);
                            };
                            if vertex.weights == [0.0; 4] {
                                follow(only, 1.0);
                            } else {
                                for (bone, weight) in vertex.bones.into_iter().zip(vertex.weights).filter(|(_, weight)| *weight > 0.0) {
                                    follow(draw.palette[bone as usize], weight);
                                }
                            }
                            let [r, g, b, slot] = vertex.colour;
                            let own = if slot & 15 == 15 { colours.get(slot as usize >> 4).copied().flatten() } else { None };
                            let tint = each(own.unwrap_or([1.0; 3]), material.colour, |a, b| a * b);
                            let colour = each([r, g, b].map(|part| part as f32 / 255.0), tint, |a, b| (a * b).clamp(0.0, 1.0));
                            Corner { at: view(at), normal: view(normal), colour, uv: vertex.uv }
                        })
                    };
                    for three in stream.indices[draw.first..draw.first + draw.count].chunks_exact(3) {
                        with([corner(three[0]), corner(three[1]), corner(three[2])], image, is_face);
                    }
                }
            }
        }
        Ok(())
    }

    /// so much is seen that the whole clip fits, however it is turned
    fn fit(&mut self) -> Result<(), String> {
        let (mut bottom, mut top) = LEAST_VIEW;
        let mut far = 0.0f32;
        let length = self.motion.length(self.clip) as f32;
        for frame in [0.0, length.min(INTO_POSE), length / 2.0, length] {
            self.triangles(frame, 0.0, &mut |corners, _, _| {
                for [x, y, z] in corners.map(|corner| corner.at) {
                    (bottom, top, far) = (bottom.min(y), top.max(y), far.max(x.hypot(z)));
                }
            })?;
        }
        // a square picture: when somebody is wider than high there is as much air above as below
        let more = (far * 2.0 - (top - bottom)).max(0.0) / 2.0;
        let edge = (top - bottom + more * 2.0) * 0.02;
        (self.bottom, self.top) = (bottom - more - edge, top + more + edge);
        Ok(())
    }

    fn draw(&self, view: &View) -> Result<Vec<u8>, String> {
        let size = view.size * SMOOTHING;
        let scale = size as f32 / (self.top - self.bottom).max(1e-3);
        let mut pixels = vec![[0.0f32; 4]; size * size];
        let mut depths = vec![f32::NEG_INFINITY; size * size];
        self.triangles(self.frame(view.seconds), view.turn, &mut |corners, image, is_face| {
            let screen = corners.map(|corner| [size as f32 / 2.0 + corner.at[0] * scale, (self.top - corner.at[1]) * scale, corner.at[2]]);
            fill(size, &mut pixels, &mut depths, screen, &corners, image, is_face);
        })?;
        let mut rgba = Vec::with_capacity(view.size * view.size * 4);
        for y in 0..view.size {
            for x in 0..view.size {
                let mut sum = [0.0f32; 4];
                for index in 0..SMOOTHING * SMOOTHING {
                    let pixel = pixels[(y * SMOOTHING + index / SMOOTHING) * size + x * SMOOTHING + index % SMOOTHING];
                    sum = std::array::from_fn(|part| sum[part] + pixel[part]);
                }
                rgba.extend(sum.map(|part| (part / (SMOOTHING * SMOOTHING) as f32 * 255.0 + 0.5) as u8));
            }
        }
        Ok(rgba)
    }
}

/// a triangle; one that is turned away isn't drawn
fn fill(size: usize, pixels: &mut [[f32; 4]], depths: &mut [f32], [a, b, c]: [Vec3; 3], corners: &[Corner; 3], image: &Image, is_face: bool) {
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    // also none that isn't a number
    if !(area < 0.0) {
        return;
    }
    let range = |axis: usize| {
        let (low, high) = (a[axis].min(b[axis]).min(c[axis]), a[axis].max(b[axis]).max(c[axis]));
        (low.max(0.0) as usize)..((high.max(0.0) as usize).saturating_add(1).min(size))
    };
    let mix = |parts: [Vec3; 3], [u, v, w]: Vec3| -> Vec3 { std::array::from_fn(|at| parts[0][at] * u + parts[1][at] * v + parts[2][at] * w) };
    for y in range(1) {
        for x in range(0) {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let u = ((b[0] - px) * (c[1] - py) - (c[0] - px) * (b[1] - py)) / area;
            let v = ((c[0] - px) * (a[1] - py) - (a[0] - px) * (c[1] - py)) / area;
            let w = 1.0 - u - v;
            if u < 0.0 || v < 0.0 || w < 0.0 {
                continue;
            }
            let (at, depth) = (y * size + x, a[2] * u + b[2] * v + c[2] * w);
            if depth + if is_face { FACE_DEPTH } else { 0.0 } < depths[at] {
                continue;
            }
            let uv: [f32; 2] = std::array::from_fn(|axis| corners[0].uv[axis] * u + corners[1].uv[axis] * v + corners[2].uv[axis] * w);
            let [r, g, b, alpha] = image.colour(uv[0], uv[1]);
            if is_face {
                let under = pixels[at];
                pixels[at] = std::array::from_fn(|part| under[part] * (1.0 - alpha) + [r, g, b, 1.0][part] * alpha);
                continue;
            }
            let colour = mix(corners.map(|corner| corner.colour), [u, v, w]);
            let normal = mix(corners.map(|corner| corner.normal), [u, v, w]);
            let length = normal.iter().map(|part| part * part).sum::<f32>().sqrt().max(1e-9);
            let light = normal.iter().zip(LIGHT).map(|(a, b)| a * b).sum::<f32>() / length;
            let (more, times) = if light > LIT_FROM { LIT } else { SHADED };
            // the texture lies on the colour, then the two bands of light
            let lit = each([r, g, b], colour, |texture, colour| {
                let mixed = texture * alpha + colour * (1.0 - alpha);
                mixed * (mixed + more).min(1.0) * times
            });
            pixels[at] = [lit[0], lit[1], lit[2], 1.0];
            depths[at] = depth;
        }
    }
}

// --- the files ---

/// where a part's files are
enum Files {
    /// by name
    Game(String),
    /// in this zip: the model or texture, and where a face's eyes and brows are
    Package(PathBuf, [Option<String>; 3]),
}

/// how many characters stay ready to be drawn, more than a list has in view
const MOST_SCENES: usize = 24;

/// the game's files, and who was drawn last
pub struct Preview {
    game: OpenGame,
    /// root.jarc
    root: Vec<u8>,
    /// part_v* id: plain ids
    shown: HashMap<u32, [u32; 6]>,
    /// decoded, by name; None: there is no such file
    models: HashMap<String, Arc<Model>>,
    images: HashMap<String, Option<Arc<Image>>>,
    motions: HashMap<&'static str, Arc<Motion>>,
    /// ready to be drawn, the newest last: a list shows several at once
    scenes: Vec<Scene>,
}

fn written(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|data| data.modified()).ok()
}

impl Preview {
    /// takes a moment: the game is opened
    pub fn open(rom: &Path) -> Result<Preview, String> {
        let game = OpenGame::open(rom)?;
        let root = game.file(ROOT)?;
        let mut shown = HashMap::new();
        for (kind, _) in SLOTS {
            let Some(table) = jarc::find(&root, &format!("chara/param/part_v{kind}.bin"))? else { continue };
            for row in table.chunks_exact(SHOWN_ROW) {
                shown.insert(word(row, 0), std::array::from_fn(|at| word(row, SHOWN_IDS + at * 4)));
            }
        }
        Ok(Preview { game, root, shown, models: HashMap::new(), images: HashMap::new(), motions: HashMap::new(), scenes: Vec::new() })
    }

    pub fn draw(&mut self, subject: &Subject, view: &View) -> Result<Picture, String> {
        let is_drawn = |scene: &Scene| scene.subject == *subject && scene.written == subject.package.as_deref().and_then(written);
        let scene = match self.scenes.iter().position(is_drawn) {
            Some(place) => self.scenes.remove(place),
            None => {
                // also the one of a zip that was written since
                self.scenes.retain(|scene| scene.subject != *subject);
                if self.scenes.len() >= MOST_SCENES {
                    self.scenes.remove(0);
                }
                self.scene(subject)?
            }
        };
        self.scenes.push(scene);
        let scene = self.scenes.last().ok_or("nobody to draw")?;
        Ok(Picture { size: view.size, rgba: scene.draw(view)?, notes: scene.notes.clone() })
    }

    fn table(&self, name: &str) -> Result<&[u8], String> {
        let path = format!("chara/param/{name}.bin");
        jarc::find(&self.root, &path)?.ok_or_else(|| format!("The game has no {path}."))
    }

    fn scene(&mut self, subject: &Subject) -> Result<Scene, String> {
        if subject.look.len() != LOOK_SIZE {
            return Err("This character has no look.".into());
        }
        let look = &subject.look;
        if self.models.len() + self.images.len() > MOST_KEPT {
            self.models.clear();
            self.images.clear();
        }
        let (mut models, mut face, mut notes) = (Vec::new(), None, Vec::new());
        for (slot, text) in subject.parts.iter().enumerate().filter(|(_, text)| *text != NONE) {
            let files = match self.files_of(subject, text) {
                Ok(Some(files)) => files,
                Ok(None) => continue,
                Err(error) => {
                    notes.push(error);
                    continue;
                }
            };
            let read = if slot == FACE_SLOT {
                self.face(&files, [colour_of(look, EYE_COLOUR), colour_of(look, HAIR_COLOUR)]).map(|image| face = Some(image))
            } else {
                self.model(&files).map(|model| {
                    let moved = models.first().and_then(|body: &Arc<Model>| model.on_the_bones_of(body));
                    models.push(moved.map_or(model, Arc::new));
                })
            };
            if let Err(error) = read {
                notes.push(format!("{text} can't be shown: {error}"));
            }
        }
        let sizes = self.table("tall")?;
        let row = sizes.get(look[BODY_SIZE] as usize * TALL_ROW..).and_then(|rows| rows.get(..TALL_ROW)).unwrap_or_default();
        let bones = TALL_BONES.iter().zip(row.chunks_exact(12)).filter(|(name, _)| !name.is_empty());
        let lengths = bones.map(|(name, scale)| Ok((crc32(name.as_bytes()), Bytes(scale).vec3(0)?))).collect::<Result<_, String>>()?;

        let (motion, clip) = match motion_file(look[MOTION_SET]) {
            // a file of a giant has its standing clips first, whatever the pose is
            Some(path) => {
                let motion = self.motion(path)?;
                let clip = usize::from(subject.pose == Pose::Second);
                (motion.clone(), if motion.length(clip) > 0 { clip } else { 0 })
            }
            None => {
                let number = if subject.pose == Pose::Standing { STANDING } else { SECOND };
                let clip = clip_of(self.table("motion_change_param")?, number, subject.body_class, look[GENDER], subject.poses);
                (self.motion(COMMON_MOTIONS)?, clip)
            }
        };
        let repeats_from = motion.repeats_from(clip)?;
        let written = subject.package.as_deref().and_then(written);
        let mut scene = Scene { subject: subject.clone(), written, models, face, motion, clip, repeats_from, lengths, bottom: 0.0, top: 1.0, notes };
        scene.fit()?;
        Ok(scene)
    }

    /// None: an id that is of nothing
    fn files_of(&self, subject: &Subject, text: &str) -> Result<Option<Files>, String> {
        if let Some(own) = text.strip_prefix('@') {
            let (zip, key) = match own.split_once('/') {
                Some((other, key)) => (library::zip_of(&subject.data_dir, other)?.0, key),
                None => (subject.package.clone().ok_or_else(|| format!("{text} can be shown when the mod is saved."))?, own),
            };
            let files = package_part(&zip, key)?;
            return Ok(Some(Files::Package(zip, files)));
        }
        let hex = || text.strip_prefix("0x").and_then(|digits| u32::from_str_radix(digits, 16).ok());
        let id = hex().or_else(|| part_id(text)).ok_or_else(|| format!("{text} isn't a part of the game."))?;
        let look = &subject.look;
        // as 58A818 chooses: Namekians (race 4) the third, else women (gender 1) the second, else the first; the other half with
        // OTHER_PARTS. An empty one means the first that isn't
        let plain = match self.shown.get(&id) {
            Some(ids) => {
                let column = match (look[RACE], look[GENDER]) {
                    (4, _) => 2,
                    (_, 1) => 1,
                    _ => 0,
                };
                let first = ids[if look[OTHER_PARTS] == 0 { column } else { column + 3 }];
                std::iter::once(first).chain(*ids).find(|id| *id != 0 && *id != u32::MAX)
            }
            None => Some(id),
        };
        let kind = |id: u32| id & 15;
        Ok(plain.filter(|id| kind(*id) != 0 && *id != u32::MAX).map(|id| if kind(id) > SHOWN { id - SHOWN } else { id }).map(|id| Files::Game(part_name(id))))
    }

    fn model(&mut self, files: &Files) -> Result<Arc<Model>, String> {
        let name = match files {
            Files::Game(name) => format!("chara/{name}/{name}.jmdl"),
            Files::Package(zip, [Some(file), ..]) => kept_name(zip, file),
            Files::Package(..) => return Err("the mod has no model for it".into()),
        };
        if let Some(model) = self.models.get(&name) {
            return Ok(model.clone());
        }
        let content = match files {
            Files::Package(zip, [Some(file), ..]) => package_file(zip, file)?,
            _ => self.game.find(&name)?.ok_or_else(|| format!("the game has no {name}"))?,
        };
        let model = Arc::new(Model::read(&content)?);
        self.models.insert(name, model.clone());
        Ok(model)
    }

    fn face(&mut self, files: &Files, colours: [Option<Vec3>; 2]) -> Result<Image, String> {
        let mut images = [None, None, None];
        for (index, ending) in ["", "_em", "_mm"].into_iter().enumerate() {
            let name = match files {
                Files::Game(name) => format!("chara/face/{name}{ending}.jtex"),
                Files::Package(zip, paths) => match &paths[index] {
                    Some(file) => kept_name(zip, file),
                    None => continue,
                },
            };
            if let Some(kept) = self.images.get(&name) {
                images[index] = kept.clone();
                continue;
            }
            let content = match files {
                Files::Package(zip, paths) => paths[index].as_deref().map(|file| package_file(zip, file)).transpose()?,
                Files::Game(_) => self.game.find(&name)?,
            };
            let image = content.map(|content| Image::read(Bytes(&content), 0)).transpose()?.map(Arc::new);
            self.images.insert(name, image.clone());
            images[index] = image;
        }
        let [face, eyes, brows] = images;
        let face = face.ok_or("there is no texture")?;
        Ok(coloured_face(&face, [(eyes, colours[0]), (brows, colours[1])]))
    }

    fn motion(&mut self, path: &'static str) -> Result<Arc<Motion>, String> {
        if let Some(motion) = self.motions.get(path) {
            return Ok(motion.clone());
        }
        let content = match jarc::find(&self.root, path)? {
            Some(content) => content.to_vec(),
            None => self.game.file(path)?,
        };
        if content.get(..4) != Some(b"jMOT") {
            return Err(format!("{path} has no motions."));
        }
        let motion = Arc::new(Motion(content));
        self.motions.insert(path, motion.clone());
        Ok(motion)
    }
}

/// a file of a mod among the decoded ones: another once the mod is written again
fn kept_name(zip: &Path, file: &str) -> String {
    format!("{}|{:?}|{file}", zip.display(), written(zip))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::packages::converter::read_game;

    #[test]
    fn turning_and_back_is_nothing() {
        let turned = euler([0.3, -1.2, 2.0]);
        let both = product(&turned, &inverse(&turned).unwrap());
        for (row, expected) in both.iter().zip(IDENTITY) {
            assert!(row.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-5), "{both:?}");
        }
        // around z: x becomes y
        let quarter = apply(&euler([0.0, 0.0, std::f32::consts::FRAC_PI_2]), [1.0, 0.0, 0.0]);
        assert!((quarter[1] - 1.0).abs() < 1e-6 && quarter[0].abs() < 1e-6);
        assert!(inverse(&[[0.0; 3]; 3]).is_none());
    }

    #[test]
    fn a_block_has_its_colours_and_alpha() {
        // both halves by themselves (no difference): 0xF, 0x8, 0x0 and 0x1, 0x2, 0x3; the smallest steps, all +2
        let bits = 0xF1_82_03_00_0000_0000u64;
        let mut pixels = vec![[0; 4]; 16];
        etc1(bits, 0x0F, &mut pixels, 4, 0, 0);
        assert_eq!(pixels[0], [255, 138, 2, 255]);
        assert_eq!(pixels[3], [19, 36, 53, 0]);
    }

    #[test]
    fn the_first_row_that_fits_is_the_clip() {
        let row = |motion: u32, who: [u8; 4], clip: u32| [&motion.to_le_bytes()[..], &who, &[0xFF, 0, 0, 0], &clip.to_le_bytes()].concat();
        let any = 0xFF;
        let table = [row(0, [any, any, 1, any], 0xAC), row(0, [2, 1, any, any], 10), row(0x27, [any, any, any, 3], 7)].concat();
        assert_eq!(clip_of(&table, 0, 2, 1, [1, 0]), 0xAC);
        assert_eq!(clip_of(&table, 0, 2, 1, [0, 0]), 10);
        assert_eq!(clip_of(&table, 0x27, 0, 0, [1, 3]), 7);
        assert_eq!(clip_of(&table, 0x27, 0, 0, [1, 4]), 0x27);
    }

    #[test]
    fn a_triangle_turned_away_is_not_drawn() {
        let image = Image { width: 8, height: 8, pixels: vec![[255, 0, 0, 255]; 64] };
        let corner = Corner { at: [0.0; 3], normal: LIGHT, colour: [1.0; 3], uv: [0.5; 2] };
        let (a, b, c) = ([0.0, 0.0, 0.0], [0.0, 8.0, 0.0], [8.0, 0.0, 0.0]);
        let mut pixels = vec![[0.0; 4]; 64];
        let mut depths = vec![f32::NEG_INFINITY; 64];
        fill(8, &mut pixels, &mut depths, [a, c, b], &[corner; 3], &image, false);
        assert!(pixels.iter().all(|pixel| pixel[3] == 0.0));
        fill(8, &mut pixels, &mut depths, [a, b, c], &[corner; 3], &image, false);
        assert_eq!((pixels[0], pixels[63]), ([1.0, 0.0, 0.0, 1.0], [0.0; 4]));
        fill(8, &mut pixels, &mut depths, [[f32::NAN; 3], b, c], &[corner; 3], &image, false);
    }

    fn subject(look: &[u8], body_class: u8, poses: [u8; 2], pose: Pose) -> Subject {
        let parts = (0..SLOTS.len()).map(|slot| word(look, 0xF8 + slot * 4)).map(|id| if id == u32::MAX || id == 0 { NONE.into() } else { format!("0x{id:08X}") });
        Subject { look: look.to_vec(), parts: parts.collect(), package: None, data_dir: PathBuf::new(), body_class, poses, pose }
    }

    /// w/ the real game: GAME_ROM=<game.3ds> LOOKS=115a,001a:3 (look:pose) MADE=<folder>; a row of pictures each, on grey
    #[test]
    #[ignore]
    fn real_characters_are_drawn() {
        let path = |name| PathBuf::from(std::env::var_os(name).unwrap());
        let (_, characters, _) = read_game(&path("GAME_ROM")).unwrap();
        let mut preview = Preview::open(&path("GAME_ROM")).unwrap();
        const SIZE: usize = 320;
        for wanted in std::env::var("LOOKS").unwrap().split(',') {
            let (name, pose) = wanted.split_once(':').unwrap_or((wanted, "0"));
            let one = characters.iter().find(|one| one.look == name).unwrap();
            let views = [(0.0, 0.0), (1.0, 0.5), (2.0, 1.6), (3.0, 3.1)];
            let mut rows = vec![Vec::new(); SIZE];
            let subject = subject(&one.look_file, 0, [pose.parse().unwrap(), 0], Pose::Standing);
            for (index, (seconds, turn)) in views.into_iter().enumerate() {
                let started = std::time::Instant::now();
                let picture = preview.draw(&subject, &View { seconds, turn, size: SIZE }).unwrap();
                println!("{name} {} {index}: {:?} {:?}", one.name, started.elapsed(), picture.notes);
                for (row, line) in rows.iter_mut().zip(picture.rgba.chunks_exact(SIZE * 4)) {
                    row.extend(line.chunks_exact(4).flat_map(|pixel| [0, 1, 2].map(|part| pixel[part].saturating_add(((255 - pixel[3] as u32) * 90 / 255) as u8))));
                }
            }
            let header = format!("P6\n{} {SIZE}\n255\n", SIZE * views.len());
            std::fs::write(path("MADE").join(format!("{name}_{pose}.ppm")), [header.as_bytes(), &rows.concat()].concat()).unwrap();
        }
    }

    /// w/ the real game: GAME_ROM=<game.3ds>; what a list has in view is quick enough to move, and the rows differ
    #[test]
    #[ignore]
    fn real_rows_of_a_list_move() {
        let rom = PathBuf::from(std::env::var_os("GAME_ROM").unwrap());
        let (_, characters, _) = read_game(&rom).unwrap();
        let look = characters.iter().find(|one| one.look == "115a").expect("No. 74 Bardock").look_file.clone();
        let mut preview = Preview::open(&rom).unwrap();
        let rows: Vec<Subject> = [1, 7, 21, 40].map(|pose| subject(&look, 0, [pose, 0], Pose::Standing)).into();
        let mut last = Vec::new();
        let began = std::time::Instant::now();
        for frame in 0..30 {
            last = rows.iter().map(|row| preview.draw(row, &View { seconds: frame as f32 / 30.0, turn: 0.0, size: 170 }).unwrap().rgba).collect();
        }
        println!("four rows: {} ms a frame", began.elapsed().as_millis() / 30);
        assert!((1..rows.len()).all(|row| last[row] != last[0]));
        assert_eq!(preview.scenes.len(), rows.len());
    }

    /// w/ the real game: GAME_ROM=<game.3ds>; everybody can be drawn, and says what is missing
    #[test]
    #[ignore]
    fn real_characters_are_all_there() {
        let rom = PathBuf::from(std::env::var_os("GAME_ROM").unwrap());
        let (_, characters, _) = read_game(&rom).unwrap();
        let mut preview = Preview::open(&rom).unwrap();
        let mut bad = Vec::new();
        for one in characters.iter().filter(|one| one.look_file.len() == LOOK_SIZE) {
            for pose in [Pose::Standing, Pose::Second] {
                match preview.draw(&subject(&one.look_file, 0, [0, 0], pose), &View { seconds: 1.0, turn: 0.0, size: 32 }) {
                    Ok(picture) if picture.notes.is_empty() && picture.rgba.iter().any(|part| *part != 0) => {}
                    Ok(picture) => bad.push(format!("{} {:?} {}: {:?}", one.name, one.number, one.look, picture.notes)),
                    Err(error) => bad.push(format!("{} {:?} {}: {error}", one.name, one.number, one.look)),
                }
            }
        }
        assert!(bad.is_empty(), "{} are bad:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn a_part_with_too_large_bones_takes_the_bodys() {
        let model = |size: f32| {
            let bone = |hash, parent, at: Vec3| Bone { hash, parent, at: at.map(|part| part * size), turn: [0.0; 3], scale: [1.0; 3] };
            let bones = vec![bone(1, 0, [0.0, 0.5, 0.0]), bone(2, 1, [0.0, 0.3, 0.1])];
            let mut model = Model { order: parents_first(&bones).unwrap(), bones, unbind: vec![], materials: vec![], images: vec![], streams: vec![], draws: vec![] };
            model.bind();
            model
        };
        let (body, hair) = (model(1.0), model(10.0));
        assert!(body.on_the_bones_of(&body).is_none());
        let lengths = HashMap::from([(1, [1.2; 3])]);
        let fitted = hair.on_the_bones_of(&body).unwrap();
        assert_eq!(fitted.places(&HashMap::new(), &lengths), body.places(&HashMap::new(), &lengths));
        assert_eq!(fitted.unbind, body.unbind);
    }

    /// w/ the real game: GAME_ROM=<game.3ds>, and with MOD=<zip> PARTS=<file,file,...> (the body first) those of a mod; no part of the game
    /// is so far off that it gets the body's bones
    #[test]
    #[ignore]
    fn real_parts_share_their_bones() {
        let rom = PathBuf::from(std::env::var_os("GAME_ROM").unwrap());
        let (_, characters, _) = read_game(&rom).unwrap();
        let mut preview = Preview::open(&rom).unwrap();
        let mut furthest = (0.0, String::new());
        for one in characters.iter().filter(|one| one.look_file.len() == LOOK_SIZE) {
            let subject = subject(&one.look_file, 0, [0, 0], Pose::Standing);
            let mut body: Option<Arc<Model>> = None;
            for (_, text) in subject.parts.iter().enumerate().filter(|(slot, text)| *slot != FACE_SLOT && *text != NONE) {
                let Some(files) = preview.files_of(&subject, text).unwrap() else { continue };
                let model = preview.model(&files).unwrap();
                let body = body.get_or_insert_with(|| model.clone());
                assert!(model.on_the_bones_of(body).is_none(), "{} {text}", one.name);
                let off = model.off_from(body);
                if off > furthest.0 {
                    furthest = (off, format!("{} {:?} {text}", one.name, one.number));
                }
            }
        }
        println!("the furthest of the game: {furthest:?}");
        if let (Some(zip), Ok(parts)) = (std::env::var_os("MOD"), std::env::var("PARTS")) {
            let models: Vec<Model> = parts.split(',').map(|part| Model::read(&package_file(Path::new(&zip), part).unwrap()).unwrap()).collect();
            println!("the mod's: {:?}", models.iter().map(|model| model.off_from(&models[0])).collect::<Vec<_>>());
        }
    }

    /// w/ the real game: GAME_ROM=<game.3ds>; a file that is cut off or changed is an error or another picture, never a panic
    #[test]
    #[ignore]
    fn broken_files_dont_stop_it() {
        let game = OpenGame::open(&PathBuf::from(std::env::var_os("GAME_ROM").unwrap())).unwrap();
        let good = game.file("chara/hair_115a/hair_115a.jmdl").unwrap();
        let mut random = 1u32;
        let mut next = || {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 8) as usize
        };
        let mut errors = 0;
        for round in 0..4000 {
            let mut content = good.clone();
            if round % 4 == 0 {
                content.truncate(next() % good.len());
            } else {
                // most of what counts is outside of the textures
                for _ in 0..3 {
                    let at = if round % 2 == 0 { next() % 0x44 } else { next() % good.len() };
                    content[at] = next() as u8;
                }
            }
            errors += usize::from(Model::read(&content).is_err());
        }
        println!("{errors} of 4000 are refused");
    }
}

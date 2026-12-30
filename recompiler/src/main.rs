//! recomp_fusions analyze  <rom> <code.bin> <exheader.bin> <functions_out.csv>
//! recomp_fusions measure  <versions.tsv> <out.tsv>   how much code the versions have in common
//! recomp_fusions generate <versions.tsv> <out dir>   C only, no compiler needed
//! recomp_fusions build    <versions.tsv> <out dir>   a DLL, needs a C compiler (CC)
//! recomp_fusions port     <versions.tsv> <out dir>   Cargo project of the standalone program (port.sh builds it);
//!     needs ZIG=<zig.exe> and ZAKURO_CHECKOUT=<zakuro clone>
//! recomp_fusions verify   <versions.tsv> <built .dll> [version]   every function of every version (or that one) vs Zakuro's interpreter
//! versions.tsv: the versions of the game that go into the one program, see read_list in all_versions.rs.
//! code.bin is the decompressed ExeFS .code of the update (v2.2.0), or the game's own for v1.0.0.
use recomp3ds::{discover, rom::Title, Mods};
use std::path::Path;

mod all_versions;
mod one_program;

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [verb, list, out] = &args[..] {
        return match verb.as_str() {
            "measure" => all_versions::measure(Path::new(list), Path::new(out)),
            "generate" => generate_all(Path::new(list), Path::new(out)).map(|_| ()),
            "build" => build_all(Path::new(list), Path::new(out)),
            "port" => port(Path::new(list), Path::new(out)),
            "verify" => verify(Path::new(list), Path::new(out), None),
            other => Err(format!("unknown verb {other}")),
        };
    }
    if let [verb, list, dll, version] = &args[..] {
        if verb == "verify" {
            return verify(Path::new(list), Path::new(dll), Some(version));
        }
    }
    let [verb, rom, code, exheader, out] = &args[..] else {
        return Err("usage: recomp_fusions analyze <rom> <code.bin> <exheader.bin> <out>, or measure|generate|build|port|verify <versions.tsv> <out>".into());
    };
    let read = |path: &String| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    let (code, exheader) = (read(code)?, read(exheader)?);
    let mods = Mods { code: Some(&code), exheader: Some(&exheader), romfs: None };
    let (rom, out) = (Path::new(rom), Path::new(out));
    match verb.as_str() {
        "analyze" => {
            let title = Title::load(rom).map_err(|e| e.to_string())?;
            let programs = recomp3ds::programs(&title, mods).map_err(|e| e.to_string())?;
            println!("programs {} (the executable plus CRO modules)", programs.len());
            let program = &programs[0].1;
            let analysis = discover::analyze(program);
            let unknown = analysis.count(discover::Byte::Unknown);
            println!("text 0x{:08X}, {} bytes, {} unreached ({:.2}%)", program.text.base, analysis.map.len(), unknown,
                100.0 * unknown as f64 / analysis.map.len() as f64);
            println!("functions {}, indirect sites {}, jump tables {}, svc {}, dead ends {}", analysis.functions.len(),
                analysis.indirect_sites, analysis.jump_tables, analysis.svc_sites, analysis.dead_ends);
            for (start, size) in analysis.largest_gaps(program.text.base, 8) {
                println!("  gap 0x{start:08X} {size}");
            }
            let mut csv = String::from("address,mode,instructions\n");
            for (address, f) in &analysis.functions {
                let mode = if f.mode == discover::Mode::Thumb { "thumb" } else { "arm" };
                csv += &format!("0x{address:08X},{mode},{}\n", f.instructions.len());
            }
            std::fs::write(out, csv).map_err(|e| e.to_string())
        }
        other => Err(format!("unknown verb {other}")),
    }
}

/// the C of one program for every version in the list, in out/code: the versions, the files to compile, the title ids
fn generate_all(list: &Path, out: &Path) -> Result<(Vec<all_versions::Version>, Vec<String>, Vec<u64>), String> {
    let versions = all_versions::read_list(list)?;
    let code = out.join("code");
    if code.exists() {
        std::fs::remove_dir_all(&code).map_err(|e| format!("{}: {e}", code.display()))?;
    }
    std::fs::create_dir_all(&code).map_err(|e| e.to_string())?;
    // the mods' functions the window calls are those main.rs of the program declares
    let wanted: Vec<String> = CUTSCENES.lines().filter_map(|line| line.trim().strip_prefix("fn fusions_"))
        .filter_map(|line| Some(format!("fusions_{}", line.split_once('(')?.0))).collect();
    let (files, titles) = all_versions::generate(&versions, &wanted, &code)?;
    Ok((versions, files, titles))
}

/// that program as a DLL, for verify and Zakuro's `boot`
fn build_all(list: &Path, out: &Path) -> Result<(), String> {
    use recomp3ds::compile;
    let (_, files, _) = generate_all(list, out)?;
    let compiler = compile::check(None)?;
    compile::compile(&compiler, &out.join("code"), &files, &out.join("all.dll"), &compiled, false)
}

fn compiled(done: usize, total: usize) -> bool {
    if done % 25 == 0 || done == total { println!("compiled {done} of {total}"); }
    true
}

/// the program as a Cargo project, the way 3dsrecomp's own `port` makes one
fn port(list: &Path, out: &Path) -> Result<(), String> {
    use recomp3ds::{compile, port};
    let variable = |name: &str| std::env::var(name).map_err(|_| format!("set {name}"));
    let (zig, zakuro) = (variable("ZIG")?, variable("ZAKURO_CHECKOUT")?);
    let (versions, files, titles) = generate_all(list, out)?;
    let code = out.join("code");
    // Rust links with MSVC's linker here, so the objects must be for MSVC too (Zig's default is MinGW)
    let compiler = compile::Compiler::new(&zig, &["cc", "-target", "x86_64-windows-msvc"]);
    let compiler = compile::check(Some(&compiler))?;
    let objects = compile::objects(&compiler, &code, &files, &compiled, false)?;
    // 3dsrecomp's own archive() can't name a tool with a leading argument (`zig ar`)
    let absolute = |path: &Path| std::path::absolute(path).map_err(|e| e.to_string());
    let (library, list) = (absolute(&code.join("librecomp.a"))?, absolute(&code.join("objects.rsp"))?);
    let mut names = String::new();
    for object in &objects {
        names += &format!("\"{}\"\n", absolute(object)?.display().to_string().replace('\\', "/"));
    }
    std::fs::write(&list, names).map_err(|e| e.to_string())?;
    if library.exists() {
        std::fs::remove_file(&library).map_err(|e| e.to_string())?; // ar only adds to an old one
    }
    let status = std::process::Command::new(&zig).arg("ar").arg("rcs").arg(&library)
        .arg(format!("@{}", list.display())).status().map_err(|e| format!("{zig}: {e}"))?;
    if !status.success() {
        return Err(format!("zig ar failed, {status}"));
    }
    port::write_project(out, "dragon-ball-fusions", "DOF", titles[0], None)?;
    // write_project puts a raw Windows path in the TOML, whose backslashes don't parse: name our clone ourselves
    let manifest = out.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).map_err(|e| e.to_string())?;
    let github = "{ git = \"https://github.com/fearkov/zakuro\" }";
    if !text.contains(github) {
        return Err("3dsrecomp's project template changed, see port() in recomp_fusions".into());
    }
    let local = format!("{{ path = \"{}/crates/zakuro\" }}", zakuro.replace('\\', "/"));
    std::fs::write(&manifest, text.replace(github, &local)).map_err(|e| e.to_string())?;
    // the program's icon, a resource fix_zakuro.py puts in our clone (runtime/icon)
    let build = out.join("build.rs");
    let text = std::fs::read_to_string(&build).map_err(|e| e.to_string())?;
    let stack = "println!(\"cargo:rustc-link-arg-bins=/STACK:{stack}\"),";
    if text.matches(stack).count() != 1 {
        return Err("3dsrecomp's build.rs template changed, see port() in recomp_fusions".into());
    }
    let icon = format!("{}/crates/zakuro/dbfusions.res", zakuro.replace('\\', "/"));
    let with_icon = format!("{{ {}; println!(\"cargo:rustc-link-arg-bins={icon}\"); }}", stack.trim_end_matches(','));
    std::fs::write(&build, text.replace(stack, &with_icon)).map_err(|e| e.to_string())?;
    let mut table = String::new();
    for (i, version) in versions.iter().enumerate() {
        let map = match &version.map_file {
            None => "\"\"".to_owned(),
            Some(map) => {
                let name = format!("version_map_{i}.tsv");
                std::fs::copy(map, out.join("src").join(&name)).map_err(|e| format!("{}: {e}", map.display()))?;
                format!("include_str!({name:?})")
            }
        };
        table += &format!("    ({:?}, 0x{:016X}, {map}),\n", version.name, titles[i]);
    }
    std::fs::write(out.join("src/main.rs"), PROGRAM.replace("    // VERSIONS\n", &table) + CUTSCENES).map_err(|e| e.to_string())
}

/// main.rs of the program, the one 3dsrecomp's write_project writes knows one version only
const PROGRAM: &str = r##"//! Dragon Ball Fusions, recompiled ahead of time by 3dsrecomp and run by Zakuro. It still reads the player's copy of
//! the game for everything but the code. Written by recompiler/src/main.rs
#![windows_subsystem = "windows"]
use std::ffi::c_void;
use std::ptr::{addr_of, addr_of_mut};

extern "C" {
    static recomp_abi: u32;
    static recomp_generation: u32;
    static mut recomp_entry_count: u32;
    static mut recomp_entries: u8;
    static recomp_module_count: u32;
    static recomp_modules: u8;
    static mut recomp_origins: u8;
    fn recomp_select(version: u32);
}

/// the versions of the game the code has, as recomp_select numbers them: name, title id, the map to their addresses
const VERSIONS: &[(&str, u64, &str)] = &[
    // VERSIONS
];

/// makes the code that of a version
fn for_version(name: &str) -> Option<zakuro::Linked> {
    let number = VERSIONS.iter().position(|version| version.0 == name)?;
    let (name, title, map) = VERSIONS[number];
    zakuro::version::set_own(name, map);
    // SAFETY: the tables recompiler/src/one_program.rs wrote beside the code build.rs links in; Zakuro asks before the
    // game starts, on the thread that will run it
    Some(unsafe {
        recomp_select(number as u32);
        zakuro::Linked::new(
            title,
            recomp_abi,
            addr_of_mut!(recomp_entries) as *const c_void,
            recomp_entry_count,
            addr_of!(recomp_modules) as *const c_void,
            recomp_module_count,
        )
        // so that functions a mod or an update changed run in the interpreter
        .with_origins(recomp_generation, addr_of_mut!(recomp_origins) as *const c_void)
    })
}

fn main() {
    let overlay = Cutscenes { censored_file: None, colour_slots: Vec::new(), colour_file: None, colour_sets: Vec::new(), colour_sets_file: None, colour_category: 0 };
    zakuro::run_with(for_version(VERSIONS[0].0), Some(for_version), Some(Box::new(overlay)));
}
"##;

/// Also in that program: the player's side of mods/skip_cutscene.c, skip_notifications.c, mods/character_search and
/// mods/uncensored, mods/custom_colours, which port.sh always puts in. The question, the search box and the colour panel are in Zakuro's
/// window (runtime/zakuro_patches, 0003-Ask-to-skip-cutscenes.patch, 0007-Search-box.patch and 0010-Colour-panel.patch).
/// mods/pose_options needs nothing here: its pose lists are the game's own menu pages.
const CUTSCENES: &str = r##"
extern "C" {
    // mods/skip_cutscene.c
    fn fusions_cutscene_frame(pressed: i32) -> i32;
    fn fusions_cutscene_skip();
    // mods/skip_notifications.c
    fn fusions_notifications_hurry() -> i32;
    // mods/one_screen
    fn fusions_one_screen_frame(top_only: i32) -> i32;
    fn fusions_one_screen_map() -> i32;
    fn fusions_one_screen_map_seen() -> f32;
    fn fusions_one_screen_message() -> i32;
    fn fusions_one_screen_search_place(of_moves: i32, at: *mut f32) -> i32;
    // mods/character_pictures
    fn fusions_portrait_finished() -> u32;
    fn fusions_portrait_want(look: u32, sex: i32, build: i32);
    // mods/title_version
    fn fusions_version_set(text: *const std::ffi::c_char);
    // mods/character_search
    fn fusions_search_frame(found: *mut i32, total: *mut i32) -> u32;
    fn fusions_search_moves(found: *mut i32, total: *mut i32) -> i32;
    fn fusions_search_set(of_moves: i32, text: *const std::ffi::c_char);
    // mods/uncensored
    fn fusions_censored_set(value: i32);
    fn fusions_censored_changed() -> i32;
    // mods/custom_colours
    fn fusions_colours_frame(channel_count: *mut i32, channels: *mut f32, swatch_count: *mut i32, swatches: *mut f32, most: i32, picked: *mut i32) -> u32;
    fn fusions_colours_set(channel: i32, red: f32, green: f32, blue: f32);
    fn fusions_colours_pick(row: i32);
    fn fusions_colours_page(on: i32);
    fn fusions_colours_back() -> i32;
    fn fusions_colours_sound(kind: i32);
    fn fusions_colours_release();
}

/// the player's custom colours, one "#RRGGBB" a line and an empty line for an empty slot, in the data folder
const COLOUR_FILE: &str = "custom_colours.txt";
const COLOUR_SLOTS: usize = 24;
/// the player's own colour sets, one a line: the page's category (hex, the low byte of its id), ':', then "#RRGGBB" for each
/// channel, comma-separated. COLOUR_SETS_MOST a category: more than a row of the page has room for (colour_panel.rs)
const COLOUR_SETS_FILE: &str = "custom_colour_sets.txt";
const COLOUR_SETS_MOST: usize = 12;
/// mods/custom_colours.c CHANNELS_MOST, and more swatches than any of the game's colour lists has (cloth has 72)
const COLOUR_CHANNELS_MOST: usize = 7;
const COLOUR_SWATCHES_MOST: usize = 200;

/// what the colours of a page are called, by the category in the low byte of the id (mods/custom_colours.c)
fn colour_names(category: u32) -> (&'static str, &'static [&'static str]) {
    match category {
        0xC => ("Skin color", &["Skin"]),
        0xD => ("Hair color", &["Hair", "Hair 2"]),
        0xE => ("Eye color", &["Eyes"]),
        10 => ("Top color", &["Gloves", "Top", "Top 2"]),
        0xB => ("Bottom color", &["Bottom", "Bottom 2", "Boots", "Boots 2"]),
        _ => ("Outfit color", &["Gloves", "Top", "Top 2", "Bottom", "Bottom 2", "Boots", "Boots 2"]),
    }
}

fn colour_hex(rgb: [f32; 3]) -> String {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", byte(rgb[0]), byte(rgb[1]), byte(rgb[2]))
}

fn colour_from_hex(text: &str) -> Option<[f32; 3]> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let part = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok().map(|value| value as f32 / 255.0);
    Some([part(0)?, part(2)?, part(4)?])
}

/// what the player chose in the row mods/uncensored adds to the game's settings, "0" or "1", in the data folder
const CENSORED_FILE: &str = "censored.txt";

struct Cutscenes {
    censored_file: Option<std::path::PathBuf>,
    colour_slots: Vec<Option<[f32; 3]>>,
    colour_file: Option<std::path::PathBuf>,
    /// (category, a colour a channel)
    colour_sets: Vec<(u32, Vec<[f32; 3]>)>,
    colour_sets_file: Option<std::path::PathBuf>,
    /// the category of the page open now
    colour_category: u32,
}

impl Cutscenes {
    /// keeps a colour in a slot, or empties it, and writes them all to the data folder
    fn set_colour_slot(&mut self, slot: usize, colour: Option<[f32; 3]>) {
        let Some(kept) = self.colour_slots.get_mut(slot) else { return };
        *kept = colour;
        let text: String = self.colour_slots.iter().map(|slot| slot.map(colour_hex).unwrap_or_default() + "\n").collect();
        if !self.colour_file.as_ref().is_some_and(|file| std::fs::write(file, text).is_ok()) {
            eprintln!("custom colours: {COLOUR_FILE} could not be written");
        }
    }

    /// the player's sets for a category
    fn colour_sets_of(&self, category: u32) -> Vec<Vec<[f32; 3]>> {
        self.colour_sets.iter().filter(|set| set.0 == category).map(|set| set.1.clone()).collect()
    }

    /// keeps a set for the page open now, or removes its index-th one, and writes them all to the data folder
    fn change_colour_sets(&mut self, add: Option<Vec<[f32; 3]>>, remove: Option<usize>) {
        let category = self.colour_category;
        if let Some(colours) = add {
            if self.colour_sets.iter().filter(|set| set.0 == category).count() >= COLOUR_SETS_MOST {
                return;
            }
            self.colour_sets.push((category, colours));
        }
        if let Some(index) = remove {
            let Some(at) = self.colour_sets.iter().enumerate().filter(|(_, set)| set.0 == category).nth(index).map(|(at, _)| at) else { return };
            self.colour_sets.remove(at);
        }
        let text: String = self
            .colour_sets
            .iter()
            .map(|(category, colours)| format!("{category:02X}:{}\n", colours.iter().map(|colour| colour_hex(*colour)).collect::<Vec<_>>().join(",")))
            .collect();
        if !self.colour_sets_file.as_ref().is_some_and(|file| std::fs::write(file, text).is_ok()) {
            eprintln!("custom colours: {COLOUR_SETS_FILE} could not be written");
        }
    }
}

impl zakuro::GameOverlay for Cutscenes {
    fn data_folder(&mut self, folder: &std::path::Path) {
        if let Ok(version) = std::ffi::CString::new(zakuro::VERSION.trim()) {
            // SAFETY: the game doesn't run yet, and the text is copied
            unsafe { fusions_version_set(version.as_ptr()) }
        }
        let file = folder.join(CENSORED_FILE);
        if let Ok(kept) = std::fs::read_to_string(&file) {
            // SAFETY: the game doesn't run yet
            unsafe { fusions_censored_set((kept.trim() == "1") as i32) }
        }
        self.censored_file = Some(file);
        let file = folder.join(COLOUR_FILE);
        let kept = std::fs::read_to_string(&file).unwrap_or_default();
        self.colour_slots = kept.lines().map(colour_from_hex).chain(std::iter::repeat(None)).take(COLOUR_SLOTS).collect();
        self.colour_file = Some(file);
        let file = folder.join(COLOUR_SETS_FILE);
        let kept = std::fs::read_to_string(&file).unwrap_or_default();
        self.colour_sets = kept
            .lines()
            .filter_map(|line| {
                let (category, colours) = line.split_once(':')?;
                let colours: Option<Vec<_>> = colours.split(',').take(COLOUR_CHANNELS_MOST).map(colour_from_hex).collect();
                Some((u32::from_str_radix(category.trim(), 16).ok()?, colours.filter(|colours| !colours.is_empty())?))
            })
            .collect();
        self.colour_sets_file = Some(file);
    }

    fn frame(&mut self, _memory: &mut zakuro::Memory) -> zakuro::OverlayText {
        // SAFETY: called between frames on the thread that runs the game, as the C side expects
        let finished = unsafe { fusions_portrait_finished() };
        let next = zakuro::portraits::step((finished != 0).then_some(finished));
        let (look, sex, build) = next.map_or((0, 0, 0), |wish| (wish.look, wish.sex, wish.build));
        // SAFETY: as above
        unsafe { fusions_portrait_want(look, sex.into(), build.into()) };
        // SAFETY: called between frames on the thread that runs the game, as the C side expects
        let censored = unsafe { fusions_censored_changed() };
        let mut text = zakuro::OverlayText::default();
        if censored >= 0 {
            let kept = self.censored_file.as_ref().is_some_and(|file| std::fs::write(file, censored.to_string()).is_ok());
            if !kept {
                text.notice = Some("The Content setting could not be kept for the next start".into());
            }
        }
        text
    }

    fn cutscene(&mut self, pressed: bool) -> Option<&'static str> {
        // SAFETY: called between frames on the thread that runs the game, as the C side expects
        match unsafe { fusions_cutscene_frame(pressed as i32) } {
            0 => None,
            2 => Some("Skip notifications?"),
            _ => Some("Skip cutscene?"),
        }
    }

    fn skip_cutscene(&mut self) {
        // SAFETY: as above
        unsafe { fusions_cutscene_skip() }
    }

    fn hurries(&mut self) -> bool {
        // SAFETY: as above
        unsafe { fusions_notifications_hurry() != 0 }
    }

    fn touches_top(&mut self, top_only: bool) -> bool {
        // SAFETY: as above
        unsafe { fusions_one_screen_frame(top_only as i32) != 0 }
    }

    fn shows_map(&mut self) -> Option<zakuro::ShownMap> {
        // SAFETY: as above
        match unsafe { fusions_one_screen_map() } {
            0 => None,
            2 => Some(zakuro::ShownMap::Battle),
            3 => Some(zakuro::ShownMap::Warp),
            _ => Some(zakuro::ShownMap::Field),
        }
    }

    fn shows_message(&mut self) -> bool {
        // SAFETY: as above
        unsafe { fusions_one_screen_message() != 0 }
    }

    fn map_seen(&mut self) -> f32 {
        // SAFETY: as above
        unsafe { fusions_one_screen_map_seen() }
    }

    /// Special Move Storage has two lists: its moves, box 0, and the characters who can learn one, box 1 as on every other page
    fn searches(&mut self) -> [Option<zakuro::SearchBox>; zakuro::SEARCHES] {
        let (mut found, mut total, mut moves_found, mut moves_total) = (0, 0, 0, 0);
        // SAFETY: as above, and it writes the two numbers only
        let id = unsafe { fusions_search_frame(&mut found, &mut total) };
        // SAFETY: as above
        let has_moves = unsafe { fusions_search_moves(&mut moves_found, &mut moves_total) != 0 };
        if id == 0 {
            return [None, None];
        }
        let search = |of_moves: bool, hint, found: i32, total: i32| {
            let mut at = [0.0; 3];
            // SAFETY: as above, and it writes the three numbers only
            let place = match unsafe { fusions_one_screen_search_place(of_moves as i32, at.as_mut_ptr()) } {
                0 => None,
                // the page has no list at the moment
                8 => return None,
                // 1 its upper edge is there, 2 its lower one, and 4 more while it waits
                edge => Some(zakuro::SearchPlace { x: at[0], y: at[1], width: at[2], above: edge & 2 != 0, waits: edge & 4 != 0 }),
            };
            Some(zakuro::SearchBox { id, hint, found: found as u32, total: total as u32, place })
        };
        let moves = has_moves.then(|| search(true, "Search moves (Ctrl+F / L-Stick Press)", moves_found, moves_total)).flatten();
        [moves, search(false, "Search name, No. or fusion (Ctrl+F / L-Stick Press)", found, total)]
    }

    fn set_search(&mut self, index: usize, text: &str) {
        let text = std::ffi::CString::new(text).unwrap_or_default();
        // SAFETY: as above, the text is only read during the call
        unsafe { fusions_search_set((index == 0) as i32, text.as_ptr()) }
    }

    fn colours(&mut self) -> Option<zakuro::ColourPanel> {
        let (mut channel_count, mut swatch_count, mut picked) = (0, 0, -1);
        let mut channels = [0.0f32; COLOUR_CHANNELS_MOST * 3];
        // each set: COLOUR_CHANNELS_MOST colours, the first channel_count used
        let mut swatches = vec![0.0f32; COLOUR_SWATCHES_MOST * COLOUR_CHANNELS_MOST * 3];
        // SAFETY: as above, and it writes into the arrays only, no more than their sizes
        let id = unsafe {
            fusions_colours_frame(&mut channel_count, channels.as_mut_ptr(), &mut swatch_count, swatches.as_mut_ptr(), COLOUR_SWATCHES_MOST as i32, &mut picked)
        };
        if id == 0 {
            return None;
        }
        if self.colour_slots.len() < COLOUR_SLOTS {
            // no data folder (shouldn't happen): slots for this run only
            self.colour_slots.resize(COLOUR_SLOTS, None);
        }
        self.colour_category = id & 0xFF;
        let (title, names) = colour_names(id & 0xFF);
        let triple = |values: &[f32], at: usize| [values[at * 3], values[at * 3 + 1], values[at * 3 + 2]];
        let channel_count = (channel_count.max(0) as usize).min(COLOUR_CHANNELS_MOST);
        let swatch_count = (swatch_count.max(0) as usize).min(COLOUR_SWATCHES_MOST);
        Some(zakuro::ColourPanel {
            id,
            title: title.into(),
            channels: (0..channel_count).map(|at| (names.get(at).copied().unwrap_or("Color").to_owned(), triple(&channels, at))).collect(),
            swatches: (0..swatch_count).map(|set| (0..channel_count).map(|at| triple(&swatches, set * COLOUR_CHANNELS_MOST + at)).collect()).collect(),
            picked: usize::try_from(picked).ok().filter(|&at| at < swatch_count),
            slots: self.colour_slots.clone(),
            sets: self.colour_sets_of(id & 0xFF),
            // SAFETY: as above
            back: unsafe { fusions_colours_back() } != 0,
        })
    }

    fn set_colour(&mut self, choice: zakuro::ColourChoice) {
        match choice {
            // SAFETY: as above
            zakuro::ColourChoice::Swatch(row) => unsafe { fusions_colours_pick(row as i32) },
            zakuro::ColourChoice::Channel(channel, [red, green, blue]) => unsafe { fusions_colours_set(channel as i32, red, green, blue) },
            zakuro::ColourChoice::SaveSlot(slot, rgb) => self.set_colour_slot(slot, Some(rgb)),
            zakuro::ColourChoice::ClearSlot(slot) => self.set_colour_slot(slot, None),
            // SAFETY: as above
            zakuro::ColourChoice::Page(on) => unsafe { fusions_colours_page(on as i32) },
            zakuro::ColourChoice::SaveSet(colours) => self.change_colour_sets(Some(colours), None),
            zakuro::ColourChoice::ClearSet(index) => self.change_colour_sets(None, Some(index)),
            // SAFETY: as above
            zakuro::ColourChoice::GameCursor => unsafe { fusions_colours_release() },
        }
    }

    fn colour_sound(&mut self, back: bool) {
        // SAFETY: as above
        unsafe { fusions_colours_sound(back as i32) }
    }
}
"##;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
    fn GetProcAddress(module: *mut std::ffi::c_void, name: *const u8) -> *const std::ffi::c_void;
}

/// makes a built DLL that of version number
fn select(library: &Path, number: usize) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let path = std::path::absolute(library).map_err(|e| e.to_string())?;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a DLL build_all made; it stays loaded, so Library::open in verify gets the same tables
    unsafe {
        let module = LoadLibraryW(name.as_ptr());
        let function = if module.is_null() { std::ptr::null() } else { GetProcAddress(module, c"recomp_select".as_ptr().cast()) };
        if function.is_null() {
            return Err(format!("{}: no recomp_select, {}", path.display(), std::io::Error::last_os_error()));
        }
        std::mem::transmute::<*const std::ffi::c_void, extern "C" fn(u32)>(function)(number as u32);
    }
    Ok(())
}

/// same steps as 3dsrecomp's own `verify`, for each version. Functions that run a mod's code instead of the game's differ
fn verify(list: &Path, dll: &Path, only: Option<&str>) -> Result<(), String> {
    use recomp3ds::{abi::Library, image::Image, rom::ExHeader, verify};
    for (number, version) in all_versions::read_list(list)?.iter().enumerate() {
        if only.is_some_and(|only| only != version.name) {
            continue;
        }
        let (code, exheader) = (&version.code, &version.exheader);
        let title = Title::load(&version.rom).map_err(|e| e.to_string())?;
        let mods = Mods { code: Some(code), exheader: Some(exheader), romfs: None };
        let programs = recomp3ds::programs(&title, mods).map_err(|e| e.to_string())?;
        select(dll, number)?;
        let mut library = Library::open(dll).map_err(|e| e.to_string())?;
        let header = ExHeader::read(exheader);
        let image = Image::from_code(&header, code);
        let regions = verify::regions(
            (image.text.base, &image.text.bytes),
            (image.rodata.base, &image.rodata.bytes),
            (image.data.base, &image.data.bytes),
            header.bss_size,
        );
        library.set_natives(false); // compare the generated code, not the host divisions
        // odd address = Thumb, as 3dsrecomp's sample() passes them
        let mut functions: Vec<u32> = discover::analyze(&programs[0].1).functions.iter()
            .filter(|&(&address, f)| recomp3ds::codegen::recompiles(address, f))
            .map(|(&address, f)| address | (f.mode == discover::Mode::Thumb) as u32).collect();
        // FUSIONS_VERIFY=<hex address> tests one function and tells all about it, <first>:<end>:<block> a part of the list
        let part = std::env::var("FUSIONS_VERIFY").unwrap_or_default();
        let numbers: Vec<usize> = part.split(':').filter_map(|text| text.parse().ok()).collect();
        let mut block_size = 200;
        if let [first, end, size] = numbers[..] {
            functions = functions[first.min(functions.len())..end.min(functions.len())].to_vec();
            block_size = size.max(1);
        } else if let Ok(one) = u32::from_str_radix(&part, 16) {
            functions.retain(|&address| address & !1 == one);
        }
        let memory = verify::Memory::new(regions);
        let mut total = verify::Report::default();
        for block in functions.chunks(block_size) {
            // said before it runs: a function that never comes back is in the last block named
            eprintln!("{} from {:08X}", version.name, block[0]);
            let report = verify::verify("executable", &memory, &library, block);
            total.tested += report.tested;
            total.mismatched += report.mismatched;
            total.returned += report.returned;
            total.svc += report.svc;
            total.stuck += report.stuck;
            total.other += report.other;
            total.native += report.native;
            total.fallbacks += report.fallbacks;
        }
        println!("{}: {} functions given, {} tested, {} mismatched", version.name, functions.len(), total.tested, total.mismatched);
        println!("  ended: {} returned, {} at an svc, {} stuck, {} other", total.returned, total.svc, total.stuck, total.other);
        println!("  instructions: {} native, {} through the fallback", total.native, total.fallbacks);
    }
    Ok(())
}

fn main() {
    // verify starts functions with random registers: some of ours then call the game's code to a great depth, which 1 MB does not hold
    let worker = std::thread::Builder::new().stack_size(512 << 20).spawn(run).expect("a thread");
    if let Err(error) = worker.join().unwrap_or_else(|_| Err("it stopped, see above".into())) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

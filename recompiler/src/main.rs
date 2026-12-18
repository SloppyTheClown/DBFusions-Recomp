//! recomp_fusions analyze  <rom> <code.bin> <exheader.bin> <functions_out.csv>
//! recomp_fusions generate <rom> <code.bin> <exheader.bin> <out dir>     C only, no compiler needed
//! recomp_fusions build    <rom> <code.bin> <exheader.bin> <out dir>     needs a C compiler (CC)
//! recomp_fusions verify   <rom> <code.bin> <exheader.bin> <built .dll>  every function vs Zakuro's interpreter
//! recomp_fusions port     <rom> <code.bin> <exheader.bin> <out dir>     Cargo project of a standalone program (port.sh builds it);
//!     needs ZIG=<zig.exe> and ZAKURO_CHECKOUT=<zakuro clone>
//! RECOMP_OVERRIDES=<.c file or folder> adds hand-written overrides to generate/build.
//! code.bin is the decompressed ExeFS .code of the update (v2.2.0).
use recomp3ds::{build, discover, rom::Title, Mods};
use std::path::Path;

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [verb, rom, code, exheader, out] = &args[..] else {
        return Err("usage: recomp_fusions analyze|generate|build|port|verify <rom> <code.bin> <exheader.bin> <out>".into());
    };
    let read = |path: &String| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    let (code, exheader) = (read(code)?, read(exheader)?);
    let mods = Mods { code: Some(&code), exheader: Some(&exheader), romfs: None };
    let (rom, out) = (Path::new(rom), Path::new(out));
    // RECOMP_OVERRIDES=<.c file or folder>: hand-written functions compiled in place of the generated ones
    let overrides = std::env::var_os("RECOMP_OVERRIDES").map(std::path::PathBuf::from);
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
        "generate" => build::generate(rom, |_| out.to_owned(), overrides.as_deref(), mods, &|e| println!("{e:?}")).map(|_| ()),
        "build" => {
            let options = build::Options { dir: Some(out), overrides: overrides.as_deref(), mods, ..Default::default() };
            build::build(rom, &options, &|e| println!("{e:?}")).map(|_| ())
        }
        "port" => port(rom, mods, overrides.as_deref(), out),
        "verify" => verify(rom, &code, &exheader, out),
        other => Err(format!("unknown verb {other}")),
    }
}

/// same steps as 3dsrecomp's own `port`, on the update's code instead of the base game's
fn port(rom: &Path, mods: Mods, overrides: Option<&Path>, out: &Path) -> Result<(), String> {
    use recomp3ds::{compile, port};
    let variable = |name: &str| std::env::var(name).map_err(|_| format!("set {name}"));
    let (zig, zakuro) = (variable("ZIG")?, variable("ZAKURO_CHECKOUT")?);
    let generated = build::generate(rom, |_| out.join("code"), overrides, mods, &|e| println!("{e:?}"))?;
    // Rust links with MSVC's linker here, so the objects must be for MSVC too (Zig's default is MinGW)
    let compiler = compile::Compiler::new(&zig, &["cc", "-target", "x86_64-windows-msvc"]);
    let compiler = compile::check(Some(&compiler))?;
    let progress = |done, total| {
        if done % 25 == 0 || done == total { println!("compiled {done} of {total}"); }
        true
    };
    let objects = compile::objects(&compiler, &generated.dir, &generated.sources, &progress, false)?;
    // 3dsrecomp's own archive() can't name a tool with a leading argument (`zig ar`)
    let absolute = |path: &Path| std::path::absolute(path).map_err(|e| e.to_string());
    let (library, list) = (absolute(&generated.dir.join("librecomp.a"))?, absolute(&generated.dir.join("objects.rsp"))?);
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
    let title = &generated.title;
    port::write_project(out, "dragon-ball-fusions", &title.exheader.title, title.program_id(), None)?;
    // write_project puts a raw Windows path in the TOML, whose backslashes don't parse: name our clone ourselves
    let manifest = out.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).map_err(|e| e.to_string())?;
    let github = "{ git = \"https://github.com/fearkov/zakuro\" }";
    if !text.contains(github) {
        return Err("3dsrecomp's project template changed, see port() in recomp_fusions".into());
    }
    let local = format!("{{ path = \"{}/crates/zakuro\" }}", zakuro.replace('\\', "/"));
    std::fs::write(&manifest, text.replace(github, &local)).map_err(|e| e.to_string())?;
    let program = out.join("src/main.rs");
    let text = std::fs::read_to_string(&program).map_err(|e| e.to_string())?;
    if text.matches("fn main() {\n").count() != 1 || !text.contains("use std::ffi::c_void;\n") {
        return Err("3dsrecomp's program template changed, see port() in recomp_fusions".into());
    }
    let text = text.replace("use std::ffi::c_void;\n", "#![windows_subsystem = \"windows\"]\nuse std::ffi::c_void;\n")
        .replace("fn main() {\n", &format!("{CHOOSE_CODE}fn main() {{\n    choose_code();\n"));
    let run = "zakuro::run(Some(code));";
    if text.matches(run).count() != 1 {
        return Err("3dsrecomp's program template no longer calls zakuro::run, see port() in recomp_fusions".into());
    }
    let text = text.replace(run, "zakuro::run_with(Some(code), Some(Box::new(Cutscenes)));") + CUTSCENES;
    std::fs::write(&program, text).map_err(|e| e.to_string())
}

/// Also in that program: the player's side of mods/skip_cutscene.c and skip_notifications.c, which port.sh always puts in. The question itself is in
/// Zakuro's window (fix_zakuro.py).
const CUTSCENES: &str = r#"
extern "C" {
    // mods/skip_cutscene.c
    fn fusions_cutscene_frame(pressed: i32) -> i32;
    fn fusions_cutscene_skip();
    // mods/skip_notifications.c
    fn fusions_notifications_hurry() -> i32;
}

struct Cutscenes;

impl zakuro::GameOverlay for Cutscenes {
    fn frame(&mut self, _memory: &mut zakuro::Memory) -> zakuro::OverlayText {
        zakuro::OverlayText::default()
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
}
"#;

/// Put into the program port() writes. The overrides read FUSIONS_OVERRIDE (glue/glue_runtime.h); a Steam shortcut can't
/// set it and Steam Input wants the game itself rather than a .bat, so a copy of the program with "Original" in its name
/// runs the game's own code only.
const CHOOSE_CODE: &str = r#"extern "C" {
    // the C runtime keeps its own copy of the environment, which std::env::set_var doesn't reach
    fn _putenv_s(name: *const std::ffi::c_char, value: *const std::ffi::c_char) -> i32;
}

fn choose_code() {
    let original = std::env::current_exe().ok()
        .and_then(|path| Some(path.file_stem()?.to_string_lossy().contains("Original"))).unwrap_or(false);
    if original && std::env::var_os("FUSIONS_OVERRIDE").is_none() {
        // SAFETY: both strings are constants, and nothing else runs yet
        unsafe { _putenv_s(c"FUSIONS_OVERRIDE".as_ptr(), c"original".as_ptr()) };
    }
}

"#;

/// same steps as 3dsrecomp's own `verify`, on the update's code instead of the base game's
fn verify(rom: &Path, code: &[u8], exheader: &[u8], library: &Path) -> Result<(), String> {
    use recomp3ds::{abi::Library, image::Image, rom::ExHeader, verify};
    let title = Title::load(rom).map_err(|e| e.to_string())?;
    let mods = Mods { code: Some(code), exheader: Some(exheader), romfs: None };
    let programs = recomp3ds::programs(&title, mods).map_err(|e| e.to_string())?;
    let mut library = Library::open(library).map_err(|e| e.to_string())?;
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
    let functions: Vec<u32> = discover::analyze(&programs[0].1).functions.iter()
        .filter(|&(&address, f)| recomp3ds::codegen::recompiles(address, f))
        .map(|(&address, f)| address | (f.mode == discover::Mode::Thumb) as u32).collect();
    let report = verify::verify("executable", &verify::Memory::new(regions), &library, &functions);
    println!("{} functions given, {} tested, {} mismatched", functions.len(), report.tested, report.mismatched);
    println!("ended: {} returned, {} at an svc, {} stuck, {} other", report.returned, report.svc, report.stuck, report.other);
    println!("instructions: {} native, {} through the fallback", report.native, report.fallbacks);
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

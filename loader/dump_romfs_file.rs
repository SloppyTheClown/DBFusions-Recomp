//! writes the game's two CPKs as the game reads them with its mods, to compare with what they should be (tests/modpack_test.py)
//! dump_romfs_file <game> <update, or - for none> <data folder> <output folder>; put into Zakuro's examples by fix_zakuro.py

use std::io::Write;
use std::path::Path;

use zakuro_fs::romfs::RomFs;
use zakuro_fs::Title;

/// an odd number, so the reads start and end anywhere in the files
const PIECE: usize = 1_000_003;
/// more than the header and metadata of the game's RomFS (a few hundred files)
const METADATA: usize = 1 << 20;

fn dump(title: &Title, name: &str, out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let Some(romfs) = &title.romfs else { return Ok(()) };
    let image = title.image().data();
    let layered = title.layered.as_ref();
    let mut metadata = vec![0; METADATA];
    let parsed = match layered {
        Some(layered) => {
            layered.read(image, 0, &mut metadata);
            Some(RomFs::parse_level3(&metadata, 0)?)
        }
        None => None,
    };
    let tree = parsed.as_ref().unwrap_or(romfs);
    let file = tree.lookup(name)?;
    let start = tree.file_data_offset(&file);
    let mut written = std::io::BufWriter::new(std::fs::File::create(out.join(name))?);
    let mut piece = vec![0; PIECE];
    let mut at = 0;
    while at < file.data_size {
        let count = (file.data_size - at).min(PIECE as u64) as usize;
        match layered {
            Some(layered) => assert_eq!(layered.read(image, start + at, &mut piece[..count]), count),
            None => piece[..count].copy_from_slice(&image[(start + at) as usize..][..count]),
        }
        written.write_all(&piece[..count])?;
        at += count as u64;
    }
    written.flush()?;
    println!("{name}: {} bytes, {}", file.data_size, if layered.is_some() { "changed" } else { "as the game has it" });
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [game, update, data, out] = &arguments[..] else {
        return Err("dump_romfs_file <game> <update> <data folder> <output folder>".into());
    };
    let mut title = Title::load(game)?;
    if update != "-" && !zakuro_core::loader::attach_update(&mut title, Path::new(update)) {
        return Err("the update can't be used".into());
    }
    zakuro_core::mods::lay(&mut title, Some(Path::new(data)));
    for (id, (_, name)) in zakuro_core::mods::packages::names_of_mods() {
        println!("name {id:#x} {name}");
    }
    // for a console build: console/build_code.py --content
    let shared = zakuro_core::mods::packages::shared_content::own();
    for entry in &shared {
        println!("shared {} {} {} {} {} {}", entry.kind as u32, entry.id, entry.other, entry.same.0, entry.same.1, entry.hash);
    }
    println!("shared_count {}", shared.len());
    dump(&title, "DOF.cpk", Path::new(out))?;
    match title.update() {
        Some(update) => dump(&update.title, "DOF_patch.cpk", Path::new(out)),
        None => Ok(()),
    }
}

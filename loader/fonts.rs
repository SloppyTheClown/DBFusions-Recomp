//! finds the game's fonts for zakuro_gpu::letters, which draws their letters again from a scalable font
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use zakuro_fs::cpk_layer::CpkFile;

use super::jarc;

/// has the fonts of all pages, in all versions of the game (the Japanese one has others in it)
const ARCHIVE: &str = "pac/system.jarc";
const ENDING: &str = ".jfnt";

/// for tests, which have no settings page: any value draws the letters from the font
const VARIABLE: &str = "FUSIONS_LETTERS";

/// the game starts w/ these files of mods; read: files of the game before them
pub fn begin(files: &[CpkFile], read: &dyn Fn(&[String]) -> Vec<Option<Vec<u8>>>) {
    let archive = match files.iter().rev().find(|file| file.path.eq_ignore_ascii_case(ARCHIVE)) {
        Some(file) => {
            let mut content = vec![0; file.data.size() as usize];
            file.data.read(0, &mut content);
            Some(content)
        }
        None => read(&[ARCHIVE.to_owned()]).pop().flatten(),
    };
    if std::env::var_os(VARIABLE).is_some() {
        zakuro_gpu::letters::set_on(true);
    }
    let start = std::time::Instant::now();
    let found = archive.as_deref().map_or(Err("its archive can't be read".to_owned()), jarc::files);
    match found {
        Ok(found) => {
            let fonts = found.iter().filter(|(name, _)| name.ends_with(ENDING)).map(|(_, file)| *file);
            let count = zakuro_gpu::letters::set_fonts(fonts);
            log::info!("letters: {count} of the game's fonts can be drawn from Murecho, looked up in {} ms", start.elapsed().as_millis());
        }
        Err(error) => {
            zakuro_gpu::letters::set_fonts(std::iter::empty());
            log::warn!("letters: the game's stay, {error}");
        }
    }
}

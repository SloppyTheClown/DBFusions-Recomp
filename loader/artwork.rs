//! the pictures of the page "Dragon Ball History" are frames of the anime: people drew them, so they stay as they are, whatever
//! "Menu pictures" makes of the rest (user, 2026-12-25). Zakuro knows them by their pixels (zakuro-gpu's smooth.rs, leave_alone)
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use zakuro_fs::cpk_layer::CpkFile;

/// the game has 001 to 041 without 019, all 512x256 in ETC1; a mod may add some
const NUMBERS: std::ops::RangeInclusive<usize> = 1..=99;
/// a jIMG's header, the pixels follow
const HEADER: usize = 0x80;

fn path(number: usize) -> String {
    format!("ui/picture/location_pic{number:03}.jtex")
}

/// the game starts w/ these files of mods; read: files of the game before them
pub fn begin(files: &[CpkFile], read: &dyn Fn(&[String]) -> Vec<Option<Vec<u8>>>) {
    let paths: Vec<String> = NUMBERS.map(path).collect();
    let mut pictures: Vec<Vec<u8>> = read(&paths).into_iter().flatten().collect();
    // a mod's stands in for the game's, whose pixels do no harm in the list
    for file in files.iter().filter(|file| paths.iter().any(|path| path.eq_ignore_ascii_case(&file.path))) {
        let mut content = vec![0; file.data.size() as usize];
        file.data.read(0, &mut content);
        pictures.push(content);
    }
    let count = zakuro_gpu::smooth::leave_alone(pictures.iter().filter_map(|picture| picture.get(HEADER..)));
    log::info!("artwork: {count} pictures of Dragon Ball History stay as they were drawn");
}

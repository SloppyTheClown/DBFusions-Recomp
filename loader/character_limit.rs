//! room for more characters than the 1088 the game has filled: its code gets a higher limit and its files grow to match
//! only the American v2.2.0, the code the program was built with has the same change (mods/character_limit/README.md); the
//! other versions stay as they are
//! put into Zakuro by fix_zakuro.py, with the patch build_code.py makes

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use zakuro_fs::cpk_layer::CpkFile;
use zakuro_fs::patch;

use super::characters::{BASE, BASE_ROW};
use crate::ex_save::{MOVES, RAISED_MOVES_SIZE, RETAIL_MOVES_SIZE};

use super::parts::{put_word, word, OTHER_ROOTS, ROOT, SYSTEM};
use super::{jarc, Made};

const RETAIL: usize = 0x440;
/// the last value that works: the save's "seen" marks have 8192 bits, three for each character and 676 more
/// build_code.py's DEFAULT_LIMIT
pub const RAISED: usize = 0x9C0;
/// changes v2.2.0's code.bin to one with RAISED
static CODE: &[u8] = include_bytes!("character_limit.ips");

/// 58FE3C: cmp r1, #limit
const LIMIT_INSTRUCTION: usize = 0x58_FE3C - 0x10_0000;
const CMP_R1: u32 = 0xE3510;

/// a filler that is copied, the game's last character
const FILLER: usize = 1087;
/// ids of the new fillers: above the game's normal ones (up to 5110), below the giant (9000) and clear of what 58FFF4 rejects.
/// In sixteens like the game's; the 992 there is room for that way, then the same again 8 higher
const FIRST_IDS: u32 = 0x5200;
const SECOND_IDS: u32 = 0x5208;
const IDS_END: u32 = 0x9000;
const ID_STEP: u32 = 0x10;
const FIRST_IDS_COUNT: usize = ((IDS_END - FIRST_IDS) / ID_STEP) as usize;

const CHARACTER_SAVE: &str = "savedata/character.jprm";
/// one entry for each character number
const OWNED: u32 = 0x622B_6251;
const OWNED_ENTRY: usize = 0x10;
const JPRM_HEADER: usize = 12;
const JPRM_ROW: usize = 16;
const JPRM_BLOCK: u16 = 5;

/// the numbers from the limit on are no characters but race cards and the like: their icons, 1088 to 1124, move up with it
const SPECIAL_ICONS: usize = 0x25;

/// the arrays of 592590 and the fusion screen, as mods/ex_fusion_capacity leaves them: the screen gets the hero's list in
/// what follows +18 of an object of AD8 bytes, in the raised game of 4 more for each character
const HERO_FUSIONS: usize = (0xAD8 - 0x18) / 4;
/// everybody else's in the screen's own array
pub const FUSIONS: usize = 344;

static RUNNING: AtomicUsize = AtomicUsize::new(RETAIL);

/// EX fusions of the created hero the game that starts has room for
pub fn hero_fusions() -> usize {
    if RUNNING.load(Ordering::Relaxed) == RAISED { RAISED } else { HERO_FUSIONS }
}

/// the limit a v2.2.0 code.bin has, None for another version's
fn limit_of(code: &[u8]) -> Option<usize> {
    let instruction = word(code.get(LIMIT_INSTRUCTION..LIMIT_INSTRUCTION + 4)?, 0);
    let limit = (instruction & 0xFF).rotate_right((instruction >> 8 & 0xF) * 2);
    (instruction >> 12 == CMP_R1).then_some(limit as usize)
}

/// the American v2.2.0's code with the higher limit, None for any other
pub fn raised_code(program_id: u64, original: &[u8]) -> Option<Vec<u8>> {
    if program_id != crate::version::AMERICAN || limit_of(original) != Some(RETAIL) {
        return None;
    }
    match patch::ips(CODE, original) {
        Ok(code) if limit_of(&code) == Some(RAISED) && code.len() == original.len() => Some(code),
        _ => {
            log::error!("the patch for more characters doesn't fit the game's code, it keeps its limit");
            None
        }
    }
}

/// what a mod changed in the game's code, on top of the raised one. None when both changed the same place or the mod has a limit of
/// its own: then the mod's stays as it is
pub fn with_changes(original: &[u8], raised: &[u8], modded: &[u8]) -> Option<Vec<u8>> {
    if modded.len() < original.len() || limit_of(modded) != Some(RETAIL) {
        return None;
    }
    let mut code = raised.to_vec();
    for (((new, original), raised), modded) in code.chunks_mut(4).zip(original.chunks(4)).zip(raised.chunks(4)).zip(modded.chunks(4)) {
        if modded == original {
            continue;
        }
        if raised != original && raised != modded {
            return None;
        }
        new.copy_from_slice(&modded[..new.len()]);
    }
    code.extend_from_slice(&modded[original.len()..]);
    Some(code)
}

/// the code the game that starts runs: its files have to fit
pub fn set_running(code: &[u8]) {
    let raised = limit_of(code) == Some(RAISED);
    RUNNING.store(if raised { RAISED } else { RETAIL }, Ordering::Relaxed);
}

fn is_raised() -> bool {
    RUNNING.load(Ordering::Relaxed) == RAISED
}

fn new_id(number: usize) -> u32 {
    match number.checked_sub(FIRST_IDS_COUNT) {
        None => FIRST_IDS + number as u32 * ID_STEP,
        Some(number) => SECOND_IDS + number as u32 * ID_STEP,
    }
}

/// the number of a new filler's index above the game's limit, from its id
pub fn number_of(id: u32) -> Option<usize> {
    let number = (id.checked_sub(FIRST_IDS)? / ID_STEP) as usize;
    match id & 0xF {
        _ if id >= IDS_END => None,
        0 => Some(number),
        8 => Some(FIRST_IDS_COUNT + number),
        _ => None,
    }
}

/// base_param with copies of a filler up to the raised limit
fn grow_characters(table: &[u8]) -> Result<Vec<u8>, String> {
    let filler = &table[FILLER * BASE_ROW..][..BASE_ROW];
    let mut grown = table.to_vec();
    for number in 0..RAISED - RETAIL {
        let id = new_id(number);
        if table.chunks_exact(BASE_ROW).any(|row| word(row, 0) == id) {
            return Err(format!("{BASE} has a character {id:#X} already"));
        }
        let mut row = filler.to_vec();
        put_word(&mut row, 0, id);
        grown.extend(row);
    }
    Ok(grown)
}

/// the file a new save starts from, with an entry for each character and room for more moves. None when it isn't the game's own
fn grow_save(file: &[u8]) -> Option<Vec<u8>> {
    let file = grow_field(file, OWNED, RETAIL * OWNED_ENTRY, RAISED * OWNED_ENTRY)?;
    grow_field(&file, MOVES, RETAIL_MOVES_SIZE, RAISED_MOVES_SIZE)
}

/// a save file with zeros behind the content of a field that has the size `before`
fn grow_field(file: &[u8], field: u32, before: usize, after: usize) -> Option<Vec<u8>> {
    let half = |at: usize| Some(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    if !file.starts_with(b"jPRM") || long(4)? as usize != file.len() {
        return None;
    }
    let rows: Vec<usize> = (0..half(10)? as usize).map(|row| JPRM_HEADER + row * JPRM_ROW).collect();
    let blocks = JPRM_HEADER + rows.len() * JPRM_ROW;
    let grown_row = *rows.iter().find(|&&at| long(at) == Some(field) && half(at + 4) == Some(JPRM_BLOCK))?;
    if half(grown_row + 6)? as usize != before {
        return None;
    }
    let start = long(grown_row + 8)?;
    let end = blocks + start as usize + before;
    let more = after - before;
    let mut grown = [file.get(..end)?, &vec![0; more], &file[end..]].concat();
    let total = grown.len() as u32;
    put_word(&mut grown, 4, total);
    grown[grown_row + 6..grown_row + 8].copy_from_slice(&u16::try_from(after).ok()?.to_le_bytes());
    for at in rows {
        // the blocks behind it move
        if half(at + 4)? == JPRM_BLOCK && long(at + 8)? > start {
            put_word(&mut grown, at + 8, long(at + 8)? + more as u32);
        }
    }
    Some(grown)
}

fn is_archive(path: &str) -> bool {
    [ROOT, SYSTEM].into_iter().chain(OTHER_ROOTS.iter().map(|(_, path)| *path)).any(|archive| path.eq_ignore_ascii_case(archive))
}

fn try_grow(content: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let mut files = BTreeMap::new();
    if let Some(table) = jarc::find(content, BASE)?.filter(|table| table.len() == RETAIL * BASE_ROW) {
        files.insert(BASE.to_owned(), grow_characters(table)?);
    }
    if let Some(grown) = jarc::find(content, CHARACTER_SAVE)?.and_then(grow_save) {
        files.insert(CHARACTER_SAVE.to_owned(), grown);
    }
    if files.is_empty() { Ok(None) } else { jarc::rebuild(content, &files).map(Some) }
}

/// one of the game's files as the game that starts needs it: root.jarc and system.jarc grow, the others and those that did stay
pub fn fitting(path: &str, content: Vec<u8>) -> Vec<u8> {
    if !is_raised() || !is_archive(path) {
        return content;
    }
    match try_grow(&content) {
        Ok(Some(grown)) => grown,
        Ok(None) => content,
        Err(error) => {
            log::error!("mods: {path} can't get room for more characters: {error}");
            content
        }
    }
}

/// reads the game's files as fitting makes them, the archives once
pub fn reader<'a>(read: &'a dyn Fn(&str) -> Option<Vec<u8>>) -> impl Fn(&str) -> Option<Vec<u8>> + 'a {
    let archives: RefCell<HashMap<String, Option<Vec<u8>>>> = RefCell::default();
    move |path| {
        if !is_archive(path) {
            return read(path);
        }
        archives.borrow_mut().entry(path.to_ascii_lowercase()).or_insert_with(|| Some(fitting(path, read(path)?))).clone()
    }
}

/// puts the grown files in, below the mods' changes to them; read_game: reader's
pub fn add_files(files: &mut Vec<CpkFile>, read_game: &dyn Fn(&str) -> Option<Vec<u8>>) {
    if !is_raised() {
        return;
    }
    let content_of = |file: &CpkFile| {
        let mut content = vec![0; file.data.size() as usize];
        file.data.read(0, &mut content);
        content
    };
    for path in [ROOT, SYSTEM].into_iter().chain(OTHER_ROOTS.iter().map(|(_, path)| *path)) {
        match files.iter_mut().rfind(|file| file.path.eq_ignore_ascii_case(path)) {
            // a mod's whole one that no other mod changed
            Some(file) => file.data = Arc::new(Made(fitting(path, content_of(file)))),
            None => {
                if let Some(content) = read_game(path) {
                    files.push(CpkFile { path: path.to_owned(), add: false, data: Arc::new(Made(content)) });
                }
            }
        }
    }
    let icon = |number: usize| format!("ui/picture/char_icon_{number:04}.jtex");
    for number in 0..SPECIAL_ICONS {
        let (before, now) = (icon(RETAIL + number), icon(RAISED + number));
        // a mod's own picture for it; those that are added are new characters', who have these numbers now
        let replaced = files.iter_mut().find(|file| !file.add && file.path.eq_ignore_ascii_case(&before));
        if let Some(file) = replaced {
            (file.path, file.add) = (now, true);
        } else if let Some(content) = read_game(&before) {
            files.push(CpkFile { path: now, add: true, data: Arc::new(Made(content)) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(limit_word: u32) -> Vec<u8> {
        let mut code = vec![0; LIMIT_INSTRUCTION + 64];
        put_word(&mut code, LIMIT_INSTRUCTION, limit_word);
        code
    }

    #[test]
    fn ids_and_numbers_belong_together() {
        let ids: Vec<u32> = (0..RAISED - RETAIL).map(new_id).collect();
        assert_eq!((ids[0], ids[991], ids[992], ids[1407]), (0x5200, 0x8FF0, 0x5208, 0x6BF8));
        assert!(ids.iter().enumerate().all(|(number, &id)| number_of(id) == Some(number) && (0x4580..0x9000).contains(&id)));
        assert_eq!((number_of(0x5110), number_of(0x5204), number_of(0x9000)), (None, None, None));
    }

    #[test]
    fn a_mods_changes_go_on_top() {
        let (original, raised) = (code(0xE351_0E44), code(0xE351_0E9C));
        assert_eq!((limit_of(&original), limit_of(&raised)), (Some(RETAIL), Some(RAISED)));
        let mut modded = original.clone();
        put_word(&mut modded, 0x100, 7);
        modded.extend([1, 2, 3, 4]);
        let both = with_changes(&original, &raised, &modded).unwrap();
        assert_eq!((limit_of(&both), word(&both, 0x100), both.len()), (Some(RAISED), 7, original.len() + 4));
        // its own limit, and the same place changed
        assert!(with_changes(&original, &raised, &code(0xE351_0B02)).is_none());
        let mut raised = raised;
        put_word(&mut raised, 0x100, 8);
        assert!(with_changes(&original, &raised, &modded).is_none());
    }

    #[test]
    fn a_new_save_has_an_entry_for_each_character() {
        // the owned entries, a block behind them and the moves
        let mut file = b"jPRM".to_vec();
        file.extend(0u32.to_le_bytes());
        file.extend([0, 0, 3, 0]);
        for (field, size, at) in [(OWNED, RETAIL * OWNED_ENTRY, 0), (7, 4, RETAIL * OWNED_ENTRY), (MOVES, RETAIL_MOVES_SIZE, RETAIL * OWNED_ENTRY + 4)] {
            file.extend(field.to_le_bytes());
            file.extend(JPRM_BLOCK.to_le_bytes());
            file.extend((size as u16).to_le_bytes());
            file.extend((at as u32).to_le_bytes());
            file.extend([0; 4]);
        }
        file.extend(vec![1; RETAIL * OWNED_ENTRY]);
        file.extend([9; 4]);
        file.extend([5; RETAIL_MOVES_SIZE]);
        let total = file.len() as u32;
        put_word(&mut file, 4, total);
        let grown = grow_save(&file).unwrap();
        let more_moves = RAISED_MOVES_SIZE - RETAIL_MOVES_SIZE;
        assert_eq!(grown.len(), file.len() + (RAISED - RETAIL) * OWNED_ENTRY + more_moves);
        assert_eq!((word(&grown, 4) as usize, word(&grown, JPRM_HEADER + JPRM_ROW + 8) as usize), (grown.len(), RAISED * OWNED_ENTRY));
        assert!(grown[..grown.len() - RAISED_MOVES_SIZE].ends_with(&[0, 0, 9, 9, 9, 9]));
        assert!(grown.ends_with(&[&[5; 8][..], &vec![0; more_moves]].concat()));
        assert!(grow_save(&grown).is_none(), "it grows once");
    }
}

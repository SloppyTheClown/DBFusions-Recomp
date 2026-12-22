//! which Dragon Ball Fusions this is: the region of the player's game, and the version of the game's code the program
//! runs. Our own sources name the addresses of the American v2.2.0; for the others the program has maps to their
//! addresses (versions/map_addresses.py), which address() reads the way versions/address_map.py does
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock, RwLockReadGuard};

/// one region's release
pub struct Game {
    pub id: u64,
    pub region: &'static str,
    /// what the names of its versions start with, as in versions/make_maps.sh
    prefix: &'static str,
}

pub const AMERICAN: u64 = 0x0004_0000_001A_A900;
pub const EUROPEAN: u64 = 0x0004_0000_001A_AA00;
pub const JAPANESE: u64 = 0x0004_0000_0019_6D00;
pub const GAMES: [Game; 3] = [
    Game { id: AMERICAN, region: "American", prefix: "" },
    Game { id: EUROPEAN, region: "European", prefix: "eu-" },
    Game { id: JAPANESE, region: "Japanese", prefix: "jp-" },
];

/// the version whose addresses our sources name
pub const MAIN: &str = "2.2.0";

/// the region's release with this title id, None for any other game
pub fn known(id: u64) -> Option<&'static Game> {
    GAMES.iter().find(|game| game.id == id)
}

static PLAYED: AtomicU64 = AtomicU64::new(AMERICAN);

/// the title id of the player's Dragon Ball Fusions: it names the folders of the save, the mods and the cheats
pub fn game() -> u64 {
    PLAYED.load(Ordering::Relaxed)
}

/// the player's game was found; other games change nothing
pub fn set_game(id: u64) {
    if known(id).is_some() {
        PLAYED.store(id, Ordering::Relaxed);
    }
}

/// the version's name for a game with its update or without it. Every update is taken for v2.2.0, the newest one:
/// the version numbers in the update files don't tell which it is
pub fn name_of(id: u64, updated: bool) -> Option<String> {
    known(id).map(|game| format!("{}{}", game.prefix, if updated { "2.2.0" } else { "1.0.0" }))
}

struct Own {
    name: &'static str,
    map: Map,
}
/// None for the American v2.2.0
static OWN: RwLock<Option<Own>> = RwLock::new(None);

fn chosen() -> RwLockReadGuard<'static, Option<Own>> {
    OWN.read().unwrap_or_else(PoisonError::into_inner)
}

/// called when the program takes the code of a version, before its game starts (recompiler/src/main.rs writes the call).
/// The map is empty for the American v2.2.0
pub fn set_own(name: &'static str, map: &str) {
    let own = (name != MAIN).then(|| Own { name, map: Map::read(map) });
    *OWN.write().unwrap_or_else(PoisonError::into_inner) = own;
}

/// the version whose code the program runs
pub fn own() -> &'static str {
    chosen().as_ref().map_or(MAIN, |own| own.name)
}

/// where that version has what the American v2.2.0 has at an address. None when it has no such place
pub fn address(american: u32) -> Option<u32> {
    match &*chosen() {
        Some(own) => own.map.look_up(american),
        None => Some(american),
    }
}

/// a cheat script with that version's addresses: the scripts name those of the American v2.2.0. A number the version
/// has no place for becomes `missing`, or stays when that is None
pub fn script(text: &str, missing: Option<u32>) -> String {
    match &*chosen() {
        Some(own) => own.map.rewrite(text, missing),
        None => text.to_owned(),
    }
}

/// (address in the American v2.2.0, address in the other version, how many bytes are the same from there), sorted
struct Map(Vec<(u32, u32, u32)>);

/// between two addresses that moved by the same distance, this far apart at most, everything moved by it
const NEAR: u32 = 0x1000;
/// all the versions' code and data; bigger and smaller numbers are other things
const GAME_ADDRESSES: std::ops::RangeInclusive<u32> = 0x10_0000..=0x7F_FFFF;
/// 6_character_swaps.lua has characters with these ids. The game's entry point is there, which no script needs
const CHARACTER_IDS: std::ops::RangeInclusive<u32> = 0x10_0000..=0x10_0007;

impl Map {
    fn read(text: &str) -> Self {
        let hex = |column: Option<&str>| u32::from_str_radix(column?, 16).ok();
        let row = |line: &str| {
            let mut columns = line.split('\t');
            Some((hex(columns.next())?, hex(columns.next())?, columns.next()?.parse().ok()?))
        };
        let mut rows: Vec<_> = text.lines().skip(1).filter_map(row).collect();
        rows.sort_unstable();
        Self(rows)
    }

    fn look_up(&self, address: u32) -> Option<u32> {
        let after = self.0.partition_point(|row| row.0 <= address);
        let (american, other, length) = *self.0.get(after.checked_sub(1)?)?;
        if address == american || address < american + length {
            return Some(address - american + other);
        }
        let (next, next_other, _) = *self.0.get(after)?;
        let moved = other.wrapping_sub(american);
        (moved == next_other.wrapping_sub(next) && next - american <= NEAR).then(|| address.wrapping_add(moved))
    }

    fn rewrite(&self, text: &str, missing: Option<u32>) -> String {
        let mut new = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find("0x") {
            let (before, number) = rest.split_at(at);
            new.push_str(before);
            let digits = number[2..].bytes().take_while(u8::is_ascii_hexdigit).count();
            let (number, after) = number.split_at(2 + digits);
            let in_a_name = before.ends_with(|last: char| last.is_ascii_alphanumeric() || last == '_');
            let address = u32::from_str_radix(&number[2..], 16).ok().filter(|address| {
                !in_a_name && GAME_ADDRESSES.contains(address) && !CHARACTER_IDS.contains(address)
            });
            match address.and_then(|address| self.look_up(address).or(missing)) {
                Some(other) => new.push_str(&format!("0x{other:X}")),
                None => new.push_str(number),
            }
            rest = after;
        }
        new.push_str(rest);
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "v2.2.0\tother\tbytes\tkind\thow sure\n200000\t1FF000\t16\tcode\t1/1\n200100\t1FF100\t4\tcode\t1/1\n200200\t1FF300\t4\tdata\t2/2\n";

    #[test]
    fn addresses_are_found_as_address_map_py_does() {
        let map = Map::read(MAP);
        assert_eq!(map.look_up(0x200000), Some(0x1FF000));
        assert_eq!(map.look_up(0x20000F), Some(0x1FF00F)); // in the first piece
        assert_eq!(map.look_up(0x200080), Some(0x1FF080)); // between two that moved alike
        assert_eq!(map.look_up(0x200180), None); // the next one moved otherwise
        assert_eq!(map.look_up(0x1FFFFF), None);
        assert_eq!(map.look_up(0x200204), None);
    }

    #[test]
    fn only_addresses_are_rewritten_in_scripts() {
        let map = Map::read(MAP);
        let script = "a = 0x200000 + 0x10 -- é 0x100003 0x200180";
        assert_eq!(map.rewrite(script, Some(0)), "a = 0x1FF000 + 0x10 -- é 0x100003 0x0");
        assert_eq!(map.rewrite(script, None), "a = 0x1FF000 + 0x10 -- é 0x100003 0x200180");
        assert_eq!(map.rewrite("0x", None), "0x");
    }

    #[test]
    fn versions_are_named_by_region_and_update() {
        assert_eq!(name_of(AMERICAN, true).as_deref(), Some(MAIN));
        assert_eq!(name_of(EUROPEAN, true).as_deref(), Some("eu-2.2.0"));
        assert_eq!(name_of(JAPANESE, false).as_deref(), Some("jp-1.0.0"));
        assert_eq!(name_of(1, true), None);
    }
}

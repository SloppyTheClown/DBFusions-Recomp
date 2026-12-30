//! keeps the save in a form the unmodded game can read: system, game, character and network.jprm only ever hold values it
//! knows, and what only a modded game understands goes to ex.jprm next to them
//!
//! the game never sees that: it works on its own copy in user/savedata_work, joined from those files when it first opens its
//! save, and split back into user/savedata each time it has saved
//!
//! split, join and the format of ex.jprm are those of modkit/ex_save.py, tests/ex_save_port_test.py compares the two;
//! put into Zakuro by fix_zakuro.py

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use zakuro_fs::layered::Layered;

use crate::mods::packages::game;
use crate::services::fs::ARCHIVE_SAVEDATA;
use crate::services::host_archive::HostArchive;
use crate::System;

type Result<T> = std::result::Result<T, String>;

/// the game's files and their sizes in the unmodded game (update v2.2.0), the last 4 bytes are the CRC32 of the rest
pub const NAMES: [&str; 4] = ["system.jprm", "game.jprm", "character.jprm", "network.jprm"];
const RETAIL_SIZES: [usize; 4] = [0x200, 0x5008, 0x5800, 0x1800];
const SYSTEM: usize = 0;
const GAME_FILE: usize = 1;
const CHARACTER: usize = 2;
pub const EX_NAME: &str = "ex.jprm";

const JPRM_HEADER: usize = 12;
const JPRM_ROW: usize = 16;
/// the type of a row that is a block of bytes, its value is the offset in the data
const JPRM_BLOCK: u16 = 5;
/// the game starts every block at a multiple of this when it writes a file
const JPRM_ALIGNMENT: usize = 8;

// fields, the CRC32 of their unknown names
/// system: milliseconds played, only grows
const PLAYTIME: u32 = 0x72EC_1764;
/// game: one character id, written by 3E4CC0
const PARTNER: u32 = 0x9C82_D866;
/// character: 3 created characters
const CREATED: u32 = 0x04B8_EA06;
/// character: one entry per character number
const OWNED: u32 = 0x622B_6251;
/// character: 8 teams
const TEAMS: u32 = 0xAA0B_F71B;
/// character: the stored special moves: a bit for each move ever owned, then how many are stored (u32) and their ids (u16)
pub const MOVES: u32 = 0x792C_770E;
/// game: one bit per thing seen, see SEEN_OTHERS
const SEEN: u32 = 0x1C39_FE82;

pub const RETAIL_LIMIT: usize = 0x440;
/// the size of a block of that many characters has to fit in a u16
const HIGHEST_LIMIT: usize = 0xFFF;
/// retail's characters 1034..1087 are fillers nobody uses, mods put their characters there and, w/ a raised limit, behind them
/// their ids are 0x4580..0x5110 and, by character_limit.rs, 0x5200..0x9000, no other id in base_param.bin is between 0x4580 and 0x9000
const FIRST_FILLER: usize = 1034;
const MOD_IDS: std::ops::Range<u32> = 0x4580..0x9000;
/// 58FFF4 drops the other four bits before it looks an id up
const ID_MASK: u32 = 0xF0FF_FFFF;
const NO_ID: u32 = 0xFFFF_FFFF;

/// an owned entry: u32, 3 x u16, u16 order in which it was obtained, u32 flags (bit 0 = owned)
type Entry = [u8; 0x10];
/// as 42DB28 writes it
const BLANK: Entry = [0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0];
const ORDER_AT: usize = 0xA;
const FLAGS_AT: usize = 0xC;
/// always 0 in the unmodded game: which created characters fused with this one, those fusions its own marks have no room for
/// (mods/ex_fusion_capacity)
const FUSED_AT: usize = 0xD;
const NO_ORDER: u16 = 0xFFFF;

const TEAM_COUNT: usize = 8;
const TEAM_SIZE: usize = 5;
const TEAM_ROW: usize = TEAM_SIZE * 4;
/// members: 42D3D4, the second table is not understood
const TEAM_COUNTS_AT: usize = 0xA4;
const TEAM_MEMBERS_AT: usize = 0xAC;
const TEAM_SECOND_AT: usize = 0x14C;

const MOVES_COUNT_AT: usize = 0x40;
const MOVES_AT: usize = 0x44;
const RETAIL_MOVES: usize = 30;
pub const RETAIL_MOVES_SIZE: usize = MOVES_AT + RETAIL_MOVES * 2;
/// with room for more characters there is room for that many moves too (mods/move_storage)
const RAISED_MOVES: usize = 4000;
pub const RAISED_MOVES_SIZE: usize = MOVES_AT + RAISED_MOVES * 2;

fn moves_size(limit: usize) -> usize {
    if limit == RETAIL_LIMIT { RETAIL_MOVES_SIZE } else { RAISED_MOVES_SIZE }
}

const CREATED_COUNT: usize = 3;
pub const CREATED_SIZE: usize = 0x228;
/// two ids, NO_ID = none (42CF94 writes that for a new one)
const PARENTS_AT: usize = 4;

/// the seen marks are sections of bits w/o gaps: three w/ one bit per character, then these (table at 5E46F0, read by 3EC97C and 3ECA94)
/// a raised limit makes the first three longer, so all marks behind them move
const SEEN_CHARACTERS: usize = 3;
const SEEN_OTHERS: [usize; 7] = [0x10, 0x40, 0x28, 0x82, 0x96, 0x96, 0x40];
/// the sizes of those three in the running game's code (American v2.2.0), which is how many characters its save has room for
const LIMIT_TABLE: u32 = 0x005E_46F4;

// ex.jprm: magic, u16 version, u16 limit, u64 playtime, u32 orders, u32 records, then (u16 number, u16 order in the four files,
// u16 real order) of every obtained character, the records, CRC32
// a record: u16 unit, u16 position, u16 bytes in the four files, u16 real bytes, then both values
const EX_MAGIC: &[u8; 4] = b"exSV";
const EX_VERSION: u16 = 1;
const EX_HEADER: usize = 24;
const UNIT_ADDED: u16 = 1;
const UNIT_TEAM: u16 = 2;
const UNIT_CREATED: u16 = 3;
const UNIT_PARTNER: u16 = 4;
const UNIT_SEEN: u16 = 5;
const UNIT_FUSED: u16 = 6;
/// the ids of the stored moves behind the 30 the four files have room for
const UNIT_MOVES: u16 = 7;

fn unit_name(kind: u16) -> &'static str {
    match kind {
        UNIT_ADDED => "character",
        UNIT_TEAM => "team",
        UNIT_CREATED => "created character",
        UNIT_PARTNER => "partner",
        UNIT_SEEN => "seen marks",
        UNIT_FUSED => "fusion marks",
        UNIT_MOVES => "stored moves",
        _ => "unknown",
    }
}

fn known_unit(kind: u16) -> bool {
    (UNIT_ADDED..=UNIT_MOVES).contains(&kind)
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(data[at..at + 2].try_into().unwrap())
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

fn with_crc(mut data: Vec<u8>) -> Vec<u8> {
    let mut crc = flate2::Crc::new();
    crc.update(&data);
    data.extend_from_slice(&crc.sum().to_le_bytes());
    data
}

fn crc_fits(data: &[u8]) -> bool {
    let mut crc = flate2::Crc::new();
    crc.update(&data[..data.len() - 4]);
    crc.sum() == u32_at(data, data.len() - 4)
}

#[derive(Clone, Copy)]
struct Row {
    at: usize,
    kind: u16,
    size: usize,
    value: u32,
    extra: u32,
}

/// one save file, rows and blocks by field
#[derive(Clone)]
struct Jprm {
    name: &'static str,
    /// the file w/o its checksum
    data: Vec<u8>,
    /// where the blocks start
    base: usize,
    rows: BTreeMap<u32, Row>,
}

impl Jprm {
    fn parse(name: &'static str, file: &[u8]) -> Result<Jprm> {
        if file.len() < JPRM_HEADER + 4 || !file.starts_with(b"jPRM") {
            return Err(format!("{name} is not a save file"));
        }
        if !crc_fits(file) {
            return Err(format!("{name} is damaged: its checksum is wrong"));
        }
        let data = file[..file.len() - 4].to_vec();
        let count = u16_at(&data, 10) as usize;
        let base = JPRM_HEADER + count * JPRM_ROW;
        if u32_at(&data, 4) as usize != data.len() || base > data.len() {
            return Err(format!("{name} is damaged: its size is wrong"));
        }
        let mut rows = BTreeMap::new();
        for at in (JPRM_HEADER..base).step_by(JPRM_ROW) {
            let row = Row {
                at,
                kind: u16_at(&data, at + 4),
                size: u16_at(&data, at + 6) as usize,
                value: u32_at(&data, at + 8),
                extra: u32_at(&data, at + 12),
            };
            let field = u32_at(&data, at);
            if row.kind == JPRM_BLOCK && row.size > 0 && base as u64 + row.value as u64 + row.size as u64 > data.len() as u64 {
                return Err(format!("{name} is damaged: field {field:08X} ends outside the file"));
            }
            rows.insert(field, row);
        }
        Ok(Jprm { name, data, base, rows })
    }

    fn row(&self, field: u32) -> Result<Row> {
        self.rows.get(&field).copied().ok_or_else(|| format!("{} has no field {field:08X}", self.name))
    }

    fn block(&self, field: u32) -> Result<&[u8]> {
        let row = self.row(field)?;
        if row.kind != JPRM_BLOCK {
            return Err(format!("{}: field {field:08X} is not a block", self.name));
        }
        if row.size == 0 {
            return Ok(&[]);
        }
        let start = self.base + row.value as usize;
        Ok(&self.data[start..start + row.size])
    }

    /// puts `content` in, if the size changes the blocks behind it move, to where the game puts them
    fn set_block(&mut self, field: u32, content: &[u8]) -> Result<()> {
        let row = self.row(field)?;
        self.block(field)?;
        let size = u16::try_from(content.len()).map_err(|_| format!("{}: field {field:08X} gets too large", self.name))?;
        let start = self.base + row.value as usize;
        let blocks = || self.rows.values().filter(|other| other.kind == JPRM_BLOCK && other.value > row.value);
        // up to the next block: with what the game left free behind this one
        let next = blocks().map(|other| self.base + other.value as usize).min().unwrap_or(self.data.len());
        let (room, needed) = if content.len() == row.size {
            (row.size, row.size)
        } else {
            (next.max(start + row.size) - start, content.len().next_multiple_of(JPRM_ALIGNMENT))
        };
        let moved: Vec<(usize, u32)> = blocks().map(|other| (other.at, (other.value as usize + needed - room) as u32)).collect();
        let padding = std::iter::repeat_n(0, needed - content.len());
        self.data.splice(start..start + room, content.iter().copied().chain(padding));
        self.data[row.at + 6..row.at + 8].copy_from_slice(&size.to_le_bytes());
        if content.len() != row.size {
            for (at, value) in moved {
                self.data[at + 8..at + 12].copy_from_slice(&value.to_le_bytes());
            }
            let total = self.data.len() as u32;
            self.data[4..8].copy_from_slice(&total.to_le_bytes());
        }
        *self = Jprm::parse(self.name, &self.bytes())?;
        Ok(())
    }

    fn value(&self, field: u32) -> Result<u64> {
        self.row(field).map(|row| row.value as u64 | (row.extra as u64) << 32)
    }

    fn set_value(&mut self, field: u32, value: u64) -> Result<()> {
        let at = self.row(field)?.at;
        self.data[at + 8..at + 16].copy_from_slice(&value.to_le_bytes());
        *self = Jprm::parse(self.name, &self.bytes())?;
        Ok(())
    }

    fn bytes(&self) -> Vec<u8> {
        with_crc(self.data.clone())
    }
}

/// the records of the created characters in a character.jprm, CREATED_SIZE bytes each
pub fn created_characters(file: &[u8]) -> Result<Vec<u8>> {
    let records = Jprm::parse(NAMES[CHARACTER], file)?.block(CREATED)?.to_vec();
    if records.len() != CREATED_COUNT * CREATED_SIZE {
        return Err(format!("{} has {} bytes of created characters", NAMES[CHARACTER], records.len()));
    }
    Ok(records)
}

/// the file w/ these records instead
pub fn put_created_characters(file: &[u8], records: &[u8]) -> Result<Vec<u8>> {
    let mut file = Jprm::parse(NAMES[CHARACTER], file)?;
    file.set_block(CREATED, records)?;
    Ok(file.bytes())
}

/// a character.jprm w/ nothing but these
#[cfg(test)]
pub fn test_character_file(records: &[u8]) -> Vec<u8> {
    let mut data = b"jPRM".to_vec();
    data.extend_from_slice(&((JPRM_HEADER + JPRM_ROW + records.len()) as u32).to_le_bytes());
    data.extend_from_slice(&[0, 0, 1, 0]);
    data.extend_from_slice(&CREATED.to_le_bytes());
    data.extend_from_slice(&JPRM_BLOCK.to_le_bytes());
    data.extend_from_slice(&(records.len() as u16).to_le_bytes());
    data.extend_from_slice(&[0; 8]);
    data.extend_from_slice(records);
    with_crc(data)
}

/// the four files, in the order of NAMES
pub type Files = [Vec<u8>; 4];

#[derive(Clone)]
pub struct Save {
    files: [Jprm; 4],
    entries: Vec<Entry>,
    /// the seen marks, one list of bits per section
    seen: Vec<Vec<bool>>,
    playtime: u64,
}

impl Save {
    pub fn parse(files: &Files) -> Result<Save> {
        let [a, b, c, d] = [0, 1, 2, 3].map(|i| Jprm::parse(NAMES[i], &files[i]));
        let files = [a?, b?, c?, d?];
        let owned = files[CHARACTER].block(OWNED)?;
        let entries: Vec<Entry> = owned.chunks_exact(0x10).map(|entry| entry.try_into().unwrap()).collect();
        if owned.len() % 0x10 != 0 || entries.len() < RETAIL_LIMIT {
            return Err(format!("character.jprm has room for {} characters, expected at least {RETAIL_LIMIT}", entries.len()));
        }
        let seen = seen_sections(files[GAME_FILE].block(SEEN)?, entries.len())?;
        for (field, least) in [(TEAMS, TEAM_SECOND_AT + TEAM_COUNT * TEAM_ROW), (CREATED, CREATED_COUNT * CREATED_SIZE)] {
            if files[CHARACTER].block(field)?.len() < least {
                return Err(format!("character.jprm: field {field:08X} is too small"));
            }
        }
        if files[CHARACTER].block(MOVES)?.len() < RETAIL_MOVES_SIZE {
            return Err(format!("character.jprm: field {MOVES:08X} is too small"));
        }
        files[GAME_FILE].value(PARTNER)?;
        let playtime = files[SYSTEM].value(PLAYTIME)?;
        Ok(Save { files, entries, seen, playtime })
    }

    pub fn files(&self) -> Files {
        [0, 1, 2, 3].map(|i| self.files[i].bytes())
    }

    /// puts the entries and the seen marks in their files, in the layout for the number of entries there is now
    fn store(&mut self) -> Result<()> {
        self.files[CHARACTER].set_block(OWNED, &self.entries.concat())?;
        let length = self.files[GAME_FILE].block(SEEN)?.len();
        let marks = seen_block(&self.seen, self.entries.len(), length)?;
        self.files[GAME_FILE].set_block(SEEN, &marks)
    }

    /// takes the stored moves out that the unmodded game has no room for, and the room for them
    fn take_moves(&mut self) -> Result<Vec<u8>> {
        let mut block = self.files[CHARACTER].block(MOVES)?.to_vec();
        if block.len() == RETAIL_MOVES_SIZE {
            return Ok(Vec::new());
        }
        let count = u32_at(&block, MOVES_COUNT_AT) as usize;
        let behind = block[RETAIL_MOVES_SIZE..].to_vec();
        block.truncate(RETAIL_MOVES_SIZE);
        block[MOVES_COUNT_AT..MOVES_AT].copy_from_slice(&(count.min(RETAIL_MOVES) as u32).to_le_bytes());
        self.files[CHARACTER].set_block(MOVES, &block)?;
        Ok(behind[..(count.saturating_sub(RETAIL_MOVES) * 2).min(behind.len())].to_vec())
    }

    /// room for as many moves as a game with that limit has, and those that were taken out behind the others
    fn put_moves(&mut self, limit: usize, more: &[u8]) -> Result<()> {
        let mut block = self.files[CHARACTER].block(MOVES)?.to_vec();
        if moves_size(limit) == RETAIL_MOVES_SIZE {
            return Ok(());
        }
        let count = (u32_at(&block, MOVES_COUNT_AT) as usize).min(RETAIL_MOVES);
        let more = &more[..more.len().min((RAISED_MOVES - count) * 2)];
        block[MOVES_COUNT_AT..MOVES_AT].copy_from_slice(&((count + more.len() / 2) as u32).to_le_bytes());
        // what the game left behind the last one stays, for the same file again
        block.resize(moves_size(limit), 0);
        block[MOVES_AT + count * 2..][..more.len()].copy_from_slice(more);
        self.files[CHARACTER].set_block(MOVES, &block)
    }

    /// character number: order in which it was obtained
    fn orders(&self) -> BTreeMap<usize, u16> {
        let entries = self.entries.iter().enumerate().filter(|(_, entry)| entry.iter().any(|&byte| byte != 0));
        entries.map(|(number, entry)| (number, u16_at(entry, ORDER_AT))).filter(|&(_, order)| order != NO_ORDER).collect()
    }

    fn set_order(&mut self, number: usize, order: u16) {
        self.entries[number][ORDER_AT..ORDER_AT + 2].copy_from_slice(&order.to_le_bytes());
    }

    /// the bytes that belong together, so no mix of old and new is ever stored
    fn unit(&self, kind: u16, position: usize) -> Result<Vec<u8>> {
        if kind == UNIT_PARTNER {
            return Ok((self.files[GAME_FILE].value(PARTNER)? as u32).to_le_bytes().to_vec());
        }
        let (field, pieces) = unit_pieces(kind, position);
        let block = self.files[CHARACTER].block(field)?;
        Ok(pieces.into_iter().flat_map(|(at, size)| block[at..at + size].iter().copied()).collect())
    }

    fn set_unit(&mut self, kind: u16, position: usize, content: &[u8]) -> Result<()> {
        if content.len() != self.unit(kind, position)?.len() {
            return Err(format!("{EX_NAME}: {} {} has the wrong size", unit_name(kind), position + 1));
        }
        if kind == UNIT_PARTNER {
            return self.files[GAME_FILE].set_value(PARTNER, u32_at(content, 0) as u64);
        }
        let (field, pieces) = unit_pieces(kind, position);
        let mut block = self.files[CHARACTER].block(field)?.to_vec();
        let mut rest = content;
        for (at, size) in pieces {
            block[at..at + size].copy_from_slice(&rest[..size]);
            rest = &rest[size..];
        }
        self.files[CHARACTER].set_block(field, &block)
    }

    /// why the unmodded game must not get this save
    pub fn problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        for (file, size) in self.files.iter().zip(RETAIL_SIZES) {
            if file.data.len() + 4 != size {
                found.push(format!("{} has {} bytes instead of {size}", file.name, file.data.len() + 4));
            }
        }
        for number in (0..self.entries.len()).filter(|&number| is_added(number, &self.entries[number])) {
            found.push(format!("character {number} is not in the unmodded game"));
        }
        for number in 0..self.entries.len().min(RETAIL_LIMIT) {
            if self.entries[number][FUSED_AT] != 0 && !is_added(number, &self.entries[number]) {
                found.push(format!("character {number} has marks of mods' fusions"));
            }
        }
        for (kind, position) in all_units() {
            if self.unit(kind, position).is_ok_and(|content| uses_mod(kind, &content)) {
                found.push(format!("{} {} uses a character from a mod", unit_name(kind), position + 1));
            }
        }
        if self.seen[..SEEN_CHARACTERS].iter().any(|section| section[FIRST_FILLER..].contains(&true)) {
            found.push("characters from mods are marked as seen".into());
        }
        found
    }
}

/// (offset, size) of the parts of a team or created character in their field
/// a team's name is not one of them, that is safe in the unmodded game
fn unit_pieces(kind: u16, position: usize) -> (u32, Vec<(usize, usize)>) {
    if kind == UNIT_CREATED {
        return (CREATED, vec![(position * CREATED_SIZE, CREATED_SIZE)]);
    }
    let row = position * TEAM_ROW;
    (TEAMS, vec![(TEAM_COUNTS_AT + position, 1), (TEAM_MEMBERS_AT + row, TEAM_ROW), (TEAM_SECOND_AT + row, TEAM_ROW)])
}

fn all_units() -> impl Iterator<Item = (u16, usize)> {
    let teams = (0..TEAM_COUNT).map(|n| (UNIT_TEAM, n));
    teams.chain((0..CREATED_COUNT).map(|n| (UNIT_CREATED, n))).chain([(UNIT_PARTNER, 0)])
}

fn seen_sizes(limit: usize) -> impl Iterator<Item = usize> {
    [limit; SEEN_CHARACTERS].into_iter().chain(SEEN_OTHERS)
}

fn seen_sections(block: &[u8], limit: usize) -> Result<Vec<Vec<bool>>> {
    let mut bits = block.iter().flat_map(|byte| (0..8).map(move |bit| byte >> bit & 1 == 1));
    let sections = seen_sizes(limit).map(|size| (0..size).map(|_| bits.next().unwrap_or(false)).collect()).collect();
    if bits.any(|bit| bit) {
        return Err(format!("game.jprm: field {SEEN:08X} has marks behind its last known section"));
    }
    Ok(sections)
}

fn seen_block(sections: &[Vec<bool>], limit: usize, length: usize) -> Result<Vec<u8>> {
    let mut bits = Vec::new();
    for (section, size) in sections.iter().zip(seen_sizes(limit)) {
        if section.iter().skip(size).any(|&bit| bit) {
            return Err(format!("a character from {limit} on is marked as seen; that needs a higher limit"));
        }
        bits.extend((0..size).map(|i| section.get(i).copied().unwrap_or(false)));
    }
    if bits.len() > length * 8 {
        return Err(format!("the seen marks of {limit} characters do not fit in the save"));
    }
    bits.resize(length * 8, false);
    Ok(pack_bits(&bits))
}

fn pack_bits(bits: &[bool]) -> Vec<u8> {
    bits.chunks(8).map(|byte| byte.iter().enumerate().map(|(i, &bit)| (bit as u8) << i).sum()).collect()
}

/// the numbers of the characters marked in a record
fn marked(marks: &[u8]) -> impl Iterator<Item = usize> + '_ {
    (0..marks.len() * 8).filter(|&number| marks[number / 8] >> (number % 8) & 1 == 1)
}

fn is_mod_id(id: u32) -> bool {
    id != NO_ID && MOD_IDS.contains(&(id & ID_MASK))
}

/// does this team, created character or partner name a character that retail doesn't have?
fn uses_mod(kind: u16, content: &[u8]) -> bool {
    let (at, count) = match kind {
        UNIT_TEAM => (1, TEAM_SIZE * 2),
        UNIT_CREATED => (PARENTS_AT, 2),
        _ => (0, 1),
    };
    (0..count).any(|i| is_mod_id(u32_at(content, at + i * 4)))
}

/// the value used when no earlier unmodded one is known
fn without_mod(kind: u16, content: &[u8]) -> Vec<u8> {
    match kind {
        // the hero (id 0) alone, what a new save has in every team
        UNIT_TEAM => {
            let mut team = vec![1];
            for id in [0, NO_ID, NO_ID, NO_ID, NO_ID, NO_ID, 0, 0, 0, 0] {
                team.extend_from_slice(&u32::to_le_bytes(id));
            }
            team
        }
        UNIT_PARTNER => NO_ID.to_le_bytes().to_vec(),
        _ => {
            let mut created = content.to_vec();
            created[PARENTS_AT..PARENTS_AT + 8].fill(0xFF);
            created
        }
    }
}

/// is this a character the unmodded game doesn't have? (entries nobody obtained may carry flag 2)
fn is_added(number: usize, entry: &Entry) -> bool {
    let used = entry.iter().any(|&byte| byte != 0);
    if number >= RETAIL_LIMIT {
        return *entry != BLANK && used;
    }
    number >= FIRST_FILLER && used && (entry[..FLAGS_AT] != BLANK[..FLAGS_AT] || entry[FLAGS_AT] & 1 == 1)
}

/// why `now` can't be a later state of the save noted earlier, None when it can
/// the four files get no tag of ours, so this compares what only grows: playtime, and who came before whom
fn other_save(then_playtime: u64, then_orders: &BTreeMap<usize, u16>, now: &Save) -> Option<&'static str> {
    if now.playtime < then_playtime {
        return Some("it has less playtime");
    }
    let orders = now.orders();
    let mut then: Vec<(u16, usize)> = then_orders.iter().map(|(&number, &order)| (order, number)).collect();
    then.sort_unstable();
    let still: Vec<u16> = then.iter().filter_map(|(_, number)| orders.get(number).copied()).collect();
    if still.len() * 2 < then_orders.len() {
        return Some("it has other characters");
    }
    if still.windows(2).any(|pair| pair[0] > pair[1]) {
        return Some("its characters were obtained in another order");
    }
    None
}

/// the same for an earlier split save
fn other_than_previous(previous: &Save, playtime: u64, now: &Save) -> Option<&'static str> {
    let orders = previous.orders().into_iter().filter(|&(number, _)| number < FIRST_FILLER).collect();
    other_save(playtime, &orders, now)
}

#[derive(Clone)]
struct Record {
    kind: u16,
    position: usize,
    retail: Vec<u8>,
    real: Vec<u8>,
}

/// ex.jprm
pub struct Extra {
    limit: usize,
    playtime: u64,
    /// character number, its order in the four files, its real order
    orders: Vec<(usize, u16, u16)>,
    records: Vec<Record>,
}

impl Extra {
    pub fn parse(data: &[u8]) -> Result<Extra> {
        let damaged = || format!("{EX_NAME} is damaged");
        if data.len() < EX_HEADER + 4 || !data.starts_with(EX_MAGIC) || !crc_fits(data) {
            return Err(damaged());
        }
        let version = u16_at(data, 4);
        if version != EX_VERSION {
            return Err(format!("{EX_NAME} has version {version}, this game knows version {EX_VERSION}"));
        }
        let limit = u16_at(data, 6) as usize;
        let playtime = u64::from_le_bytes(data[8..16].try_into().unwrap());
        let (order_count, record_count) = (u32_at(data, 16), u32_at(data, 20));
        let mut rest = &data[EX_HEADER..data.len() - 4];
        let mut take = |size: usize| {
            let (taken, behind) = rest.split_at_checked(size)?;
            rest = behind;
            Some(taken)
        };
        let mut orders = Vec::new();
        for _ in 0..order_count {
            let order = take(6).ok_or_else(damaged)?;
            orders.push((u16_at(order, 0) as usize, u16_at(order, 2), u16_at(order, 4)));
        }
        let mut records = Vec::new();
        for _ in 0..record_count {
            let header = take(8).ok_or_else(damaged)?;
            let retail = take(u16_at(header, 4) as usize).ok_or_else(damaged)?.to_vec();
            let real = take(u16_at(header, 6) as usize).ok_or_else(damaged)?.to_vec();
            records.push(Record { kind: u16_at(header, 0), position: u16_at(header, 2) as usize, retail, real });
        }
        if !rest.is_empty() {
            return Err(damaged());
        }
        if !(RETAIL_LIMIT..=HIGHEST_LIMIT).contains(&limit) {
            return Err(format!("{EX_NAME} has an impossible character limit, {limit}"));
        }
        Ok(Extra { limit, playtime, orders, records })
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut data = EX_MAGIC.to_vec();
        data.extend_from_slice(&EX_VERSION.to_le_bytes());
        data.extend_from_slice(&(self.limit as u16).to_le_bytes());
        data.extend_from_slice(&self.playtime.to_le_bytes());
        data.extend_from_slice(&(self.orders.len() as u32).to_le_bytes());
        data.extend_from_slice(&(self.records.len() as u32).to_le_bytes());
        for &(number, retail, real) in &self.orders {
            for value in [number as u16, retail, real] {
                data.extend_from_slice(&value.to_le_bytes());
            }
        }
        for record in &self.records {
            for value in [record.kind, record.position as u16, record.retail.len() as u16, record.real.len() as u16] {
                data.extend_from_slice(&value.to_le_bytes());
            }
            data.extend_from_slice(&record.retail);
            data.extend_from_slice(&record.real);
        }
        with_crc(data)
    }

    /// the character limit a game needs to take all of it
    fn needed_limit(&self) -> usize {
        let last = |record: &Record| match record.kind {
            UNIT_ADDED => record.position + 1,
            UNIT_SEEN => marked(&record.real).last().map_or(0, |number| number + 1),
            UNIT_MOVES => RETAIL_LIMIT + 1,
            _ => 0,
        };
        self.records.iter().map(last).max().unwrap_or(0)
    }

    /// the ids of the stored moves the four files have no room for
    fn moves(&self) -> &[u8] {
        self.records.iter().find(|record| record.kind == UNIT_MOVES && record.real.len() % 2 == 0).map_or(&[], |record| &record.real)
    }

    /// only what a game without characters from mods can use too
    fn without_mods(&self) -> Extra {
        let records = self.records.iter().filter(|record| record.kind == UNIT_MOVES).cloned().collect();
        Extra { limit: self.limit, playtime: self.playtime, orders: self.orders.clone(), records }
    }

    /// everything a game without characters from mods left alone, with what that game has now
    fn with_moves_of(mut self, now: Option<&Extra>) -> Option<Extra> {
        self.records.retain(|record| record.kind != UNIT_MOVES);
        self.records.extend(now.into_iter().flat_map(|now| &now.records).filter(|record| record.kind == UNIT_MOVES).cloned());
        (!self.records.is_empty()).then_some(self)
    }

    fn is_of(&self, save: &Save) -> Option<&'static str> {
        other_save(self.playtime, &self.orders.iter().map(|&(number, retail, _)| (number, retail)).collect(), save)
    }
}

/// turns `save` into what the unmodded game may see and gives back the rest, None when there is none
/// `previous` is the last split state of this same save: what uses a mod keeps its last unmodded value from there
pub fn split(save: &mut Save, previous: Option<&Save>, previous_extra: Option<&Extra>) -> Result<Option<Extra>> {
    let limit = save.entries.len();
    let real_orders = save.orders();
    let lost = previous.is_some_and(|previous| previous.orders().keys().any(|number| !real_orders.contains_key(number)));
    let mut records = Vec::new();
    let added: Vec<usize> = (0..limit).filter(|&number| is_added(number, &save.entries[number])).collect();
    for &number in &added {
        records.push(Record { kind: UNIT_ADDED, position: number, retail: Vec::new(), real: save.entries[number].to_vec() });
    }

    for (kind, position) in all_units() {
        let real = save.unit(kind, position)?;
        if !uses_mod(kind, &real) {
            continue;
        }
        let mut retail = previous.map(|previous| previous.unit(kind, position)).transpose()?;
        // a team from before a character was given away could name somebody who is gone
        if retail.as_ref().is_some_and(|retail| uses_mod(kind, retail)) || (kind != UNIT_CREATED && lost) {
            retail = None;
        }
        let retail = retail.unwrap_or_else(|| without_mod(kind, &real));
        save.set_unit(kind, position, &retail)?;
        records.push(Record { kind, position, retail, real });
    }

    for (position, section) in save.seen[..SEEN_CHARACTERS].iter_mut().enumerate() {
        if section[FIRST_FILLER..].contains(&true) {
            let mut marks = section.clone();
            marks[..FIRST_FILLER].fill(false);
            section[FIRST_FILLER..].fill(false);
            records.push(Record { kind: UNIT_SEEN, position, retail: Vec::new(), real: pack_bits(&marks) });
        }
    }

    for number in (0..RETAIL_LIMIT).filter(|number| !added.contains(number)) {
        let marks = std::mem::take(&mut save.entries[number][FUSED_AT]);
        if marks != 0 {
            records.push(Record { kind: UNIT_FUSED, position: number, retail: vec![0], real: vec![marks] });
        }
    }

    let moves = save.take_moves()?;
    if !moves.is_empty() {
        records.push(Record { kind: UNIT_MOVES, position: 0, retail: Vec::new(), real: moves });
    }

    // 42D678 gives a new character the number of characters as its order, so a gap would lead to the same order twice
    let added_orders: Vec<u16> = added.iter().filter_map(|number| real_orders.get(number).copied()).collect();
    for &number in &added {
        save.entries[number] = BLANK;
    }
    for number in save.orders().into_keys() {
        let order = real_orders[&number];
        save.set_order(number, order - added_orders.iter().filter(|&&other| other < order).count() as u16);
    }
    save.entries.truncate(RETAIL_LIMIT);
    save.store()?;

    // written by a newer version: not ours to drop
    let unknown = previous_extra.into_iter().flat_map(|extra| &extra.records).filter(|record| !known_unit(record.kind));
    records.extend(unknown.cloned());
    if records.is_empty() {
        return Ok(None);
    }
    let orders = save.orders().into_iter().map(|(number, order)| (number, order, real_orders[&number])).collect();
    Ok(Some(Extra { limit, playtime: save.playtime, orders, records }))
}

/// lays ex.jprm over the four files, in the layout for `limit` characters, and says if it was of this save
pub fn join(save: &mut Save, extra: Option<&Extra>, limit: usize) -> Result<bool> {
    if save.entries.len() != RETAIL_LIMIT || save.entries.iter().enumerate().any(|(number, entry)| is_added(number, entry)) {
        return Err("this save is not split: its character.jprm holds characters from mods or has another size".into());
    }
    let extra = extra.filter(|extra| match extra.is_of(save) {
        Some(reason) => {
            log::warn!("save: {EX_NAME} belongs to another save ({reason}), not used");
            false
        }
        None => true,
    });
    save.entries.resize(limit, BLANK);
    save.put_moves(limit, extra.map_or(&[], Extra::moves))?;
    if let Some(extra) = extra {
        lay_over(save, extra, limit)?;
    }
    save.store()?;
    Ok(extra.is_some())
}

fn lay_over(save: &mut Save, extra: &Extra, limit: usize) -> Result<()> {
    let now = save.orders();
    let lost = extra.orders.iter().any(|(number, _, _)| !now.contains_key(number));
    let mut real_orders: BTreeMap<usize, u16> =
        extra.orders.iter().filter(|(number, _, _)| now.contains_key(number)).map(|&(number, _, real)| (number, real)).collect();
    for Record { kind, position, retail, real } in &extra.records {
        let (kind, position) = (*kind, *position);
        let name = unit_name(kind);
        if !known_unit(kind) {
            log::warn!("save: {EX_NAME} has a record of unknown kind {kind}, not used");
        } else if kind == UNIT_ADDED {
            if position >= limit {
                return Err(format!("{EX_NAME} has character {position}, which needs a limit above {limit}"));
            }
            let entry = Entry::try_from(real.as_slice()).ok().filter(|_| position >= FIRST_FILLER);
            save.entries[position] = entry.ok_or_else(|| format!("{EX_NAME}: character {position} is not valid"))?;
        } else if kind == UNIT_SEEN {
            if position >= SEEN_CHARACTERS || marked(real).any(|number| number < FIRST_FILLER) {
                return Err(format!("{EX_NAME}: the seen marks are not valid"));
            }
            // on top of what was seen in the unmodded game
            let section = &mut save.seen[position];
            for number in marked(real) {
                section.resize(section.len().max(number + 1), false);
                section[number] = true;
            }
        } else if kind == UNIT_FUSED {
            let [marks] = real[..] else { return Err(format!("{EX_NAME}: the fusion marks are not valid")) };
            let entry = save.entries.get_mut(position).filter(|_| position < RETAIL_LIMIT);
            let entry = entry.ok_or_else(|| format!("{EX_NAME}: the fusion marks are not valid"))?;
            // one that is all zeros stays so, see orders
            if entry.iter().any(|&byte| byte != 0) {
                entry[FUSED_AT] |= marks;
            }
        } else if kind == UNIT_MOVES {
            // join has put them behind those of the four files, whatever the unmodded game did with these
        } else if !all_units().any(|unit| unit == (kind, position)) {
            return Err(format!("{EX_NAME}: there is no {name} {}", position + 1));
        } else if save.unit(kind, position)? != *retail {
            log::info!("save: {name} {} was changed in the unmodded game, that one is kept", position + 1);
        } else if kind != UNIT_CREATED && lost {
            log::info!("save: {name} {} keeps its unmodded value, because a character was given away", position + 1);
        } else {
            save.set_unit(kind, position, real)?;
        }
    }

    let added: Vec<(usize, u16)> = save.orders().into_iter().filter(|&(number, _)| number >= FIRST_FILLER).collect();
    if added.is_empty() {
        return Ok(());
    }
    let by_order = |orders: &BTreeMap<usize, u16>| {
        let mut sorted: Vec<(u16, usize)> = orders.iter().map(|(&number, &order)| (order, number)).collect();
        sorted.sort_unstable();
        sorted.into_iter().map(|(_, number)| number).collect::<Vec<usize>>()
    };
    real_orders.extend(added);
    if lost {
        // closes the gaps they left, as split did for the characters from mods
        real_orders = by_order(&real_orders).into_iter().enumerate().map(|(i, number)| (number, i as u16)).collect();
    }
    let mut newest = real_orders.values().copied().max().unwrap_or(0);
    for number in by_order(&now) {
        if let std::collections::btree_map::Entry::Vacant(entry) = real_orders.entry(number) {
            newest = newest.checked_add(1).ok_or_else(|| format!("{EX_NAME}: its character orders are not valid"))?;
            entry.insert(newest);
        }
    }
    for (number, order) in real_orders {
        save.set_order(number, order);
    }
    Ok(())
}

/// the save of this run, see [Active]
#[derive(Default)]
pub struct Session {
    active: Option<Active>,
}

/// a save in use: the folder everybody sees and the one the game works on
pub struct Active {
    visible: PathBuf,
    pub work: PathBuf,
    limit: usize,
    /// the game runs w/ changed character data, only then can it know the characters in ex.jprm
    modded: bool,
    /// the visible ex.jprm is in what the game works on, or came from there
    joined: bool,
    /// what the work folder held when both were last the same
    published: [Option<Vec<u8>>; 4],
}

fn failed(what: &'static str) -> impl Fn(std::io::Error) -> String {
    move |error| format!("{what}: {error}")
}

fn read_files(folder: &Path) -> Result<[Option<Vec<u8>>; 4]> {
    let mut files = [None, None, None, None];
    for (file, name) in files.iter_mut().zip(NAMES) {
        *file = match std::fs::read(folder.join(name)) {
            Ok(data) => Some(data),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("{name} can't be read: {error}")),
        };
    }
    Ok(files)
}

fn complete(files: &[Option<Vec<u8>>; 4]) -> Option<Files> {
    match files {
        [Some(a), Some(b), Some(c), Some(d)] => Some([a.clone(), b.clone(), c.clone(), d.clone()]),
        _ => None,
    }
}

/// `path` w/ `ending` on its name
fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// the first of name, name_2, name_3... that doesn't exist
fn unused(name: impl Fn(&str) -> PathBuf) -> PathBuf {
    (1u32..).map(|n| name(&if n == 1 { String::new() } else { format!("_{n}") })).find(|path| !path.exists()).unwrap()
}

pub fn write_through(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(data)?;
    file.sync_all()
}

/// what to do w/ the visible ex.jprm
enum NewExtra {
    /// not in use, it stays as it is
    Leave,
    Replace(Vec<u8>),
    /// everything that was in it is gone
    Delete,
}

impl Active {
    /// gets the work folder ready for the game, the visible one is what counts
    pub fn open(user_dir: &Path, limit: usize, modded: bool) -> Result<Active> {
        let id = format!("{:016X}", game());
        let visible = user_dir.join("savedata").join(&id);
        let work = user_dir.join("savedata_work").join(&id);
        let mut active = Active { visible, work, limit, modded, joined: false, published: [None, None, None, None] };
        if !active.visible.is_dir() {
            // the game has to find no save, and makes one
            if active.work.is_dir() {
                std::fs::remove_dir_all(&active.work).map_err(failed("the old work folder can't be removed"))?;
            }
            return Ok(active);
        }
        std::fs::create_dir_all(&active.work).map_err(failed("the work folder can't be made"))?;
        let _ = std::fs::remove_file(beside(&active.work, ".format"));
        copy_format(&active.visible, &active.work)?;
        let mut files = read_files(&active.visible)?;
        if let Some(complete) = complete(&files) {
            match active.join_visible(&complete) {
                Ok(joined) => files = joined.map(Some),
                Err(reason) => log::error!("save: the game gets its files as they are, {reason}"),
            }
        }
        for (name, file) in NAMES.iter().zip(&files) {
            let path = active.work.join(name);
            match file {
                Some(data) => std::fs::write(path, data).map_err(failed("the work folder can't be written"))?,
                None if path.exists() => std::fs::remove_file(path).map_err(failed("the work folder can't be cleaned"))?,
                None => {}
            }
        }
        active.published = files;
        Ok(active)
    }

    /// the files for the game: the visible ones w/ ex.jprm over them
    fn join_visible(&mut self, files: &Files) -> Result<Files> {
        let mut save = Save::parse(files)?;
        let problems = save.problems();
        if !problems.is_empty() {
            let real = save.clone();
            let extra = split(&mut save, None, None)?;
            check(&save)?;
            let backup = self.back_up()?;
            log::warn!("save: not one for the unmodded game ({}), it is split now, as it was: {}", problems[0], backup.display());
            let new = extra.map_or(NewExtra::Leave, |extra| NewExtra::Replace(extra.bytes()));
            self.joined = false;
            self.write_visible(&save.files(), new, false)?;
            let has_room = real.entries.len() == self.limit && real.files[CHARACTER].block(MOVES)?.len() == moves_size(self.limit);
            if self.modded && has_room {
                // that is what join would give, but for records it would have to check
                self.joined = self.visible.join(EX_NAME).is_file();
                return Ok(real.files());
            }
        }
        let extra = match std::fs::read(self.visible.join(EX_NAME)) {
            Ok(data) => Extra::parse(&data).map_err(|reason| log::warn!("save: {reason}, not used")).ok(),
            Err(_) => None,
        };
        let extra = extra.and_then(|extra| {
            let extra = if self.modded {
                extra
            } else {
                log::info!("save: the game runs without characters from mods, those in {EX_NAME} are left alone");
                extra.without_mods()
            };
            if extra.needed_limit() > self.limit {
                log::warn!("save: {EX_NAME} needs room for {} characters, this game has {}, it is left alone", extra.needed_limit(), self.limit);
            }
            (extra.needed_limit() <= self.limit).then_some(extra)
        });
        let mut joined = save.clone();
        match join(&mut joined, extra.as_ref(), self.limit) {
            Ok(used) => self.joined = used,
            Err(reason) if extra.is_some() => {
                log::warn!("save: {reason}, {EX_NAME} is not used");
                joined = save;
                join(&mut joined, None, self.limit)?;
            }
            Err(reason) => return Err(reason),
        }
        log::info!("save: opened with room for {} characters, {EX_NAME} {}", self.limit, if self.joined { "used" } else { "not used" });
        Ok(joined.files())
    }

    /// after the game saved: splits what it wrote into the visible folder
    pub fn publish(&mut self) -> Result<()> {
        let files = read_files(&self.work)?;
        if files == self.published || files.iter().all(Option::is_none) {
            return Ok(());
        }
        let before = read_files(&self.visible)?;
        let before = complete(&before);
        let result = match complete(&files) {
            Some(now) => Save::parse(&now).map(|save| (now, save)),
            None => Err("the game hasn't written all of its files".to_string()),
        };
        let (now, mut save) = match result {
            Ok(parsed) => parsed,
            Err(reason) if before.is_some() => return Err(format!("{reason}, the save from before stays")),
            Err(reason) => {
                // nothing there that could get lost
                log::warn!("save: {reason}, its files are copied as they are");
                for (name, data) in NAMES.iter().zip(&files) {
                    if let Some(data) = data {
                        self.put(name, data)?;
                    }
                }
                copy_format(&self.work, &self.visible)?;
                self.published = files;
                return Ok(());
            }
        };

        let previous = before.and_then(|before| Save::parse(&before).ok()).filter(|previous| previous.problems().is_empty());
        // a save state may have taken the game back, its playtime then is less and nothing else
        let other = previous.as_ref().is_some_and(|previous| other_than_previous(previous, 0, &save).is_some());
        let previous = previous.filter(|_| !other);
        let old_extra = match std::fs::read(self.visible.join(EX_NAME)) {
            Ok(data) if self.joined && !other => Extra::parse(&data).ok(),
            _ => None,
        };
        let mut fits = true;
        let parted = split(&mut save, previous.as_ref(), old_extra.as_ref()).and_then(|extra| check(&save).map(|()| extra));
        match parted {
            Ok(mut extra) => {
                if !self.modded {
                    // what it didn't use stays as it was, with the orders that belong to it
                    extra = match old_extra {
                        Some(old) => old.with_moves_of(extra.as_ref()),
                        None => extra,
                    };
                }
                let new = match extra {
                    Some(extra) => NewExtra::Replace(extra.bytes()),
                    None if self.joined && !other => NewExtra::Delete,
                    None => NewExtra::Leave,
                };
                self.write_visible(&save.files(), new, other)?;
            }
            Err(reason) => {
                log::error!("save: it can't be split ({reason}), so the unmodded game may not be able to read it");
                self.write_visible(&now, NewExtra::Leave, true)?;
                fits = false;
            }
        }
        self.published = files;
        let how = match (fits, self.joined) {
            (false, _) => "as the modded game has it",
            (true, true) => "with ex.jprm",
            (true, false) => "all of it fits the unmodded game",
        };
        log::info!("save: written, {how}");
        Ok(())
    }

    /// `stale`: the ex.jprm there is not of this save and must not be found next to it
    fn write_visible(&mut self, files: &Files, extra: NewExtra, stale: bool) -> Result<()> {
        for (name, data) in NAMES.iter().zip(files) {
            self.put(name, data)?;
        }
        copy_format(&self.work, &self.visible)?;
        // last, for a crash in between: an older ex.jprm still goes w/ newer files, not the other way round
        let path = self.visible.join(EX_NAME);
        if path.exists() && (stale || (!self.joined && matches!(extra, NewExtra::Replace(_)))) {
            let aside = unused(|number| self.visible.join(format!("ex_unused{number}.jprm")));
            std::fs::rename(&path, &aside).map_err(failed("ex.jprm can't be renamed"))?;
            log::warn!("save: the {EX_NAME} there was is not of this save, it is now {}", aside.display());
        }
        match extra {
            NewExtra::Replace(data) => {
                self.put(EX_NAME, &data)?;
                self.joined = true;
            }
            NewExtra::Delete if path.exists() => {
                std::fs::remove_file(&path).map_err(failed("ex.jprm can't be removed"))?;
                self.joined = false;
            }
            NewExtra::Delete => self.joined = false,
            NewExtra::Leave => {
                if stale {
                    self.joined = false;
                }
            }
        }
        Ok(())
    }

    /// writes a visible file so that there is always the old or the new one
    fn put(&self, name: &str, data: &[u8]) -> Result<()> {
        let path = self.visible.join(name);
        if std::fs::read(&path).is_ok_and(|old| old == data) {
            return Ok(());
        }
        let new = beside(&self.work, ".new");
        std::fs::create_dir_all(&new).map_err(failed("the work folder can't be made"))?;
        std::fs::create_dir_all(&self.visible).map_err(failed("the save folder can't be made"))?;
        write_through(&new.join(name), data).map_err(failed("the save can't be written"))?;
        std::fs::rename(new.join(name), path).map_err(|error| format!("{name} can't be replaced: {error}"))
    }

    /// a copy of the visible folder next to it
    fn back_up(&self) -> Result<PathBuf> {
        let backup = unused(|number| beside(&self.visible, &format!(".before_split{number}")));
        let copy = || {
            std::fs::create_dir(&backup)?;
            for entry in std::fs::read_dir(&self.visible)? {
                let entry = entry?;
                if entry.file_type()?.is_file() {
                    std::fs::copy(entry.path(), backup.join(entry.file_name()))?;
                }
            }
            Ok(())
        };
        copy().map_err(failed("the save can't be backed up, so it isn't changed"))?;
        Ok(backup)
    }
}

fn check(save: &Save) -> Result<()> {
    save.problems().first().map_or(Ok(()), |problem| Err(problem.clone()))
}

/// how the save was formatted is in a file next to its folder
fn copy_format(from: &Path, to: &Path) -> Result<()> {
    match std::fs::read(beside(from, ".format")) {
        Ok(data) if std::fs::read(beside(to, ".format")).map_or(true, |old| old != data) => {
            std::fs::write(beside(to, ".format"), data).map_err(failed("the save's format can't be written"))
        }
        _ => Ok(()),
    }
}

/// how many characters the save of the running game has room for, None when it isn't a version this knows
fn running_limit(system: &mut System) -> Option<usize> {
    let mut table = [0u8; SEEN_CHARACTERS * 4];
    system.memory.read_bytes(crate::version::address(LIMIT_TABLE)?, &mut table);
    let sizes: BTreeSet<u32> = table.chunks_exact(4).map(|size| u32_at(size, 0)).collect();
    let limit = *sizes.first()? as usize;
    (sizes.len() == 1 && (RETAIL_LIMIT..=HIGHEST_LIMIT).contains(&limit)).then_some(limit)
}

/// may the mods bring characters of their own? those are in base_param.bin, which is in a CPK, so also when they have a whole one
/// new characters of packages are only in the root.jarc made from them, so the loader has to say it
fn mods_bring_characters(system: &System) -> bool {
    if crate::mods::packages::bring_characters() {
        return true;
    }
    let Some(title) = &system.title else { return false };
    let update = title.update().and_then(|update| update.title.layered.as_deref());
    let layers: Vec<&Layered> = title.layered.as_deref().into_iter().chain(update).collect();
    let whole_cpk = || {
        let data_dir = system.services.fs.user_dir.parent().unwrap_or(Path::new(""));
        has_cpk(&crate::mods::dir(data_dir, game()), 0)
    };
    let named = |layered: &&Layered| layered.packaged_files().any(|path| path.to_ascii_lowercase().contains("base_param"));
    layers.iter().any(named) || (!layers.is_empty() && whole_cpk())
}

/// a CPK or a patch for one in `folder`, the game has its own in the first level of romfs
fn has_cpk(folder: &Path, depth: usize) -> bool {
    std::fs::read_dir(folder).into_iter().flatten().flatten().any(|entry| {
        let cpk = entry.file_name().to_string_lossy().to_ascii_lowercase().contains(".cpk");
        cpk || (depth < 2 && has_cpk(&entry.path(), depth + 1))
    })
}

/// before the game looks at its save
pub fn prepare(system: &mut System) {
    if system.kernel.program_id != game() {
        return;
    }
    if system.other_version {
        // the game without its update has other addresses, it uses its save folder directly
        crate::save_backups::before_game(&system.services.fs.user_dir);
        return;
    }
    let limit = running_limit(system);
    let session = &system.services.fs.ex_save;
    if session.active.as_ref().map(|active| active.limit) == limit {
        return;
    }
    publish(system, None);
    let modded = mods_bring_characters(system);
    let user_dir = system.services.fs.user_dir.clone();
    crate::save_backups::before_game(&user_dir);
    system.services.fs.ex_save.active = limit.and_then(|limit| match Active::open(&user_dir, limit, modded) {
        Ok(active) => Some(active),
        Err(reason) => {
            log::error!("save: the game uses its save folder directly, {reason}");
            None
        }
    });
}

/// the running title's save data, for this game the work folder
pub fn archive(system: &System) -> HostArchive {
    match &system.services.fs.ex_save.active {
        Some(active) if system.kernel.program_id == game() => HostArchive::at(&active.work),
        _ => HostArchive::save_data(&system.services.fs.user_dir, system.kernel.program_id),
    }
}

/// when the game commits or closes an archive, None = any, does nothing when it isn't the save or nothing changed
pub fn publish(system: &mut System, archive: Option<u64>) {
    let fs = &mut system.services.fs;
    if archive.is_some_and(|handle| fs.archives.get(&handle).is_none_or(|open| open.id != ARCHIVE_SAVEDATA)) {
        return;
    }
    if let Some(active) = &mut fs.ex_save.active {
        if let Err(reason) = active.publish() {
            log::error!("save: not written, {reason}");
        }
    }
    if system.kernel.program_id == game() {
        crate::save_backups::game_saved(&fs.user_dir);
    }
}

/// a save state names the folder of the run it was made in
pub fn after_state_load(system: &mut System) {
    if system.kernel.program_id != game() || !system.services.fs.archives.values().any(|open| open.id == ARCHIVE_SAVEDATA) {
        return;
    }
    prepare(system);
    let save = archive(system);
    for open in system.services.fs.archives.values_mut().filter(|open| open.id == ARCHIVE_SAVEDATA) {
        open.host = Some(save.clone());
    }
}

//! a CRIWARE CPK w/ some of its files replaced and new ones added, without writing a CPK anywhere:
//! its header and table of contents are kept changed in memory, the files it had are read from where they are
//! and the new ones from wherever they come from (a mod's zip)
//! the same changes modkit/cpk_pack.py makes to a file, its output and this must be byte for byte the same
//! put into Zakuro by fix_zakuro.py

use std::collections::HashMap;
use std::sync::Arc;

use crate::FsError;

/// a file's content, read when the game asks for it
pub trait FileData: Send + Sync {
    fn size(&self) -> u32;
    /// fills out with the content from at
    fn read(&self, at: u64, out: &mut [u8]);
}

/// a file for a CPK
#[derive(Clone)]
pub struct CpkFile {
    /// its path in the CPK, / separated
    pub path: String,
    /// goes into the CPK that takes new files when that doesn't have it
    pub add: bool,
    pub data: Arc<dyn FileData>,
}

/// where a stretch of the changed CPK comes from
enum Data {
    Memory(Vec<u8>),
    /// the CPK as it was, from this offset
    Original(u64),
    File(Arc<dyn FileData>),
}

struct Segment {
    start: u64,
    size: u64,
    data: Data,
}

/// a CPK w/ its changes, read like the file it stands in for
pub struct ChangedCpk {
    segments: Vec<Segment>,
    pub size: u64,
    /// the paths replaced and added
    pub replaced: Vec<String>,
    pub added: Vec<String>,
}

/// reads the original CPK from an offset
pub type ReadOriginal<'a> = &'a dyn Fn(u64, &mut [u8]);

const BAD: FsError = FsError::BadRomFs("a CPK is not laid out as expected");
/// 'CPK ' or 'TOC ', flags and the table's size (u64), the @UTF table follows
const CHUNK_HEADER: usize = 16;
/// no table of this game's comes near it (DOF.cpk: 377120 bytes)
const MAX_TABLE: u64 = 64 << 20;

impl ChangedCpk {
    /// the CPK w/ the files it has replaced by those of the same path, and the new ones added when it takes new files
    /// None when that changes nothing
    pub fn new(original: ReadOriginal, size: u64, files: &[CpkFile], takes_new: bool) -> Result<Option<ChangedCpk>, FsError> {
        let mut header = Table::read(original, 0)?;
        let toc_at = header.number(0, "TocOffset")?;
        let mut content_at = header.number(0, "ContentOffset")?;
        let align = header.number(0, "Align")?.max(1);
        let optional = |table: &Table, name: &str| table.number(0, name).unwrap_or(0);
        if optional(&header, "EnableFileCrc") != 0 || optional(&header, "EnableTocCrc") != 0 {
            return Err(FsError::BadRomFs("a CPK with checksums can't be changed"));
        }
        let mut toc = Table::read(original, toc_at)?;
        // what FileOffset counts from, the same rule as cpk.py
        let base = toc_at.min(content_at);

        let mut rows: HashMap<String, usize> = toc.paths()?.into_iter().enumerate().map(|(row, path)| (sort_key(&path), row)).collect();
        let is_new = |file: &&CpkFile| !rows.contains_key(&sort_key(&file.path));
        let new: Vec<&CpkFile> = if takes_new { files.iter().filter(|file| file.add).filter(is_new).collect() } else { Vec::new() };
        let replacing: Vec<&CpkFile> = files.iter().filter(|file| !is_new(file)).collect();
        if new.is_empty() && replacing.is_empty() {
            return Ok(None);
        }

        // a longer table of contents moves the content back
        let mut moved = 0;
        if !new.is_empty() {
            if optional(&header, "ItocOffset") != 0 || content_at < toc_at {
                return Err(FsError::BadRomFs("files can only be added to a CPK with nothing but its TOC before its content"));
            }
            // DOF.cpk has a table of the files' dates by row number, which the game never reads; its bytes stay unused
            if optional(&header, "EtocOffset") != 0 {
                header.set(0, "EtocOffset", 0)?;
                header.set(0, "EtocSize", 0)?;
            }
            toc.add_rows(&new)?;
            rows = toc.paths()?.into_iter().enumerate().map(|(row, path)| (sort_key(&path), row)).collect();
            let toc_size = (CHUNK_HEADER + toc.bytes.len()) as u64;
            moved = (toc_at + toc_size).next_multiple_of(align).saturating_sub(content_at);
            for row in 0..toc.count {
                let offset = toc.number(row, "FileOffset")?;
                toc.set(row, "FileOffset", offset + moved)?;
            }
            let count = header.number(0, "Files")? + new.len() as u64;
            header.set(0, "ContentOffset", content_at + moved)?;
            header.set(0, "TocSize", toc_size)?;
            header.set(0, "Files", count)?;
        }

        let mut end = size + moved;
        let mut appended = Vec::new();
        for file in replacing.iter().chain(&new) {
            end = end.next_multiple_of(align);
            let row = *rows.get(&sort_key(&file.path)).ok_or(BAD)?;
            let length = file.data.size() as u64;
            toc.set(row, "FileOffset", end - base)?;
            toc.set(row, "FileSize", length)?;
            // the same size twice: stored as it is, not CRILAYLA
            toc.set(row, "ExtractSize", length)?;
            appended.push(Segment { start: end, size: length, data: Data::File(file.data.clone()) });
            end += length;
        }
        let old_content_at = content_at;
        content_at += moved;
        // only covers the new files when the content is the CPK's last part
        if content_at > toc_at && optional(&header, "EtocOffset") == 0 {
            end = end.next_multiple_of(align);
            header.set(0, "ContentSize", end - content_at)?;
        }

        let header_chunk = header.chunk();
        let toc_chunk = toc.chunk();
        let mut segments = Vec::new();
        let mut original_part = |start: u64, from: u64, to: u64| {
            if to > from {
                segments.push(Segment { start, size: to - from, data: Data::Original(from) });
            }
        };
        let (header_end, toc_end) = (header_chunk.len() as u64, toc_at + toc_chunk.len() as u64);
        if toc_at < header_end {
            return Err(BAD);
        }
        original_part(header_end, header_end, toc_at);
        if new.is_empty() {
            original_part(toc_end, toc_end, size);
        } else {
            // from the table to the content is padding, left to read() to fill
            original_part(content_at, old_content_at, size);
        }
        segments.push(Segment { start: 0, size: header_end, data: Data::Memory(header_chunk) });
        segments.push(Segment { start: toc_at, size: toc_end - toc_at, data: Data::Memory(toc_chunk) });
        segments.extend(appended);
        segments.sort_by_key(|segment| segment.start);
        let paths = |files: &[&CpkFile]| files.iter().map(|file| file.path.clone()).collect();
        Ok(Some(ChangedCpk { segments, size: end, replaced: paths(&replacing), added: paths(&new) }))
    }

    /// reads the changed CPK from offset into out
    pub fn read(&self, original: ReadOriginal, offset: u64, out: &mut [u8]) {
        out.fill(0);
        let end = offset + out.len() as u64;
        let first = self.segments.partition_point(|segment| segment.start + segment.size <= offset);
        for segment in self.segments[first..].iter().take_while(|segment| segment.start < end) {
            let (from, to) = (segment.start.max(offset), (segment.start + segment.size).min(end));
            if from >= to {
                continue;
            }
            let dest = &mut out[(from - offset) as usize..(to - offset) as usize];
            let within = from - segment.start;
            match &segment.data {
                Data::Memory(bytes) => dest.copy_from_slice(&bytes[within as usize..within as usize + dest.len()]),
                Data::Original(at) => original(at + within, dest),
                Data::File(file) => file.read(within, dest),
            }
        }
    }
}

/// the path of every file of a CPK, from its table of contents
pub fn paths(original: ReadOriginal, _size: u64) -> Result<Vec<String>, FsError> {
    let header = Table::read(original, 0)?;
    Table::read(original, header.number(0, "TocOffset")?)?.paths()
}

/// a file of a CPK, unpacked; None when the CPK doesn't have it
pub fn read_file(original: ReadOriginal, size: u64, path: &str) -> Result<Option<Vec<u8>>, FsError> {
    let mut found = [None];
    read_files(original, size, &[path], &mut found)?;
    let [file] = found;
    Ok(file)
}

/// the files of a CPK, unpacked, put into found where that has none yet
pub fn read_files(original: ReadOriginal, size: u64, paths: &[&str], found: &mut [Option<Vec<u8>>]) -> Result<(), FsError> {
    let header = Table::read(original, 0)?;
    let toc_at = header.number(0, "TocOffset")?;
    let toc = Table::read(original, toc_at)?;
    let content_at = toc_at.min(header.number(0, "ContentOffset")?);
    let mut rows = HashMap::new();
    for (row, path) in toc.paths()?.iter().enumerate() {
        rows.entry(sort_key(path)).or_insert(row);
    }
    for (path, found) in paths.iter().zip(found).filter(|(_, found)| found.is_none()) {
        let Some(&row) = rows.get(&sort_key(path)) else { continue };
        let at = toc.number(row, "FileOffset")? + content_at;
        let length = toc.number(row, "FileSize")?;
        if at.checked_add(length).is_none_or(|end| end > size) {
            return Err(BAD);
        }
        let mut data = vec![0; length as usize];
        original(at, &mut data);
        if data.starts_with(b"CRILAYLA") {
            data = unlayla(&data).ok_or(FsError::BadRomFs("a file of a CPK can't be unpacked"))?;
        }
        *found = Some(data);
    }
    Ok(())
}

/// unpacks CRILAYLA: LZ read from the end to the start, the first 0x100 bytes are stored after it; the same as in modkit/cpk.py
fn unlayla(data: &[u8]) -> Option<Vec<u8>> {
    const HEAD: usize = 0x100;
    let word = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    let (size, packed) = (word(8)?, word(12)?);
    if size as u64 > MAX_TABLE {
        return None;
    }
    let stream = data.get(16..16usize.checked_add(packed)?)?;
    let mut out = data.get(16 + packed..16 + packed + HEAD)?.to_vec();
    out.resize(HEAD + size, 0);
    let content = &mut out[HEAD..];
    let (mut bits, mut count, mut left) = (0u32, 0u32, stream.len());
    let mut take = |wanted: u32| -> Option<usize> {
        while count < wanted {
            left = left.checked_sub(1)?;
            bits = bits << 8 | stream[left] as u32;
            count += 8;
        }
        count -= wanted;
        let value = bits >> count;
        bits &= (1 << count) - 1;
        Some(value as usize)
    };
    // how many bytes are still to come
    let mut to_do = size;
    while to_do > 0 {
        if take(1)? == 0 {
            to_do -= 1;
            content[to_do] = take(8)? as u8;
            continue;
        }
        let distance = take(13)? + 3;
        let mut length = 3;
        let mut widths = [2, 3, 5, 8].into_iter();
        let mut width = 2;
        loop {
            // the last width repeats
            width = widths.next().unwrap_or(width);
            let more = take(width)?;
            length += more;
            if more != (1 << width) - 1 {
                break;
            }
        }
        for _ in 0..length {
            to_do = to_do.checked_sub(1)?;
            content[to_do] = *content.get(to_do + distance)?;
        }
    }
    Some(out)
}

/// the order of the rows in the game's CPKs, the whole path as if in capitals; also how paths are compared
fn sort_key(path: &str) -> String {
    path.to_ascii_uppercase()
}

/// a column w/ a value in each row
#[derive(Clone, Copy)]
struct Column {
    at: usize,
    kind: u8,
}

/// a plain @UTF table, big endian, offsets in it count from its byte 8
struct Table {
    chunk_header: [u8; CHUNK_HEADER],
    bytes: Vec<u8>,
    columns: HashMap<String, Column>,
    rows_at: usize,
    strings_at: usize,
    row_size: usize,
    count: usize,
}

/// the size of a value by its @UTF type
fn value_size(kind: u8) -> Result<usize, FsError> {
    Ok(match kind {
        0 | 1 => 1,
        2 | 3 => 2,
        4 | 5 | 8 | 10 => 4,
        6 | 7 | 11 => 8,
        _ => return Err(BAD),
    })
}

/// a big endian number of size bytes
fn number_at(bytes: &[u8], at: usize, size: usize) -> Result<u64, FsError> {
    let bytes = at.checked_add(size).and_then(|end| bytes.get(at..end)).ok_or(BAD)?;
    Ok(bytes.iter().fold(0, |value, &byte| value << 8 | byte as u64))
}

fn put_number(bytes: &mut [u8], at: usize, size: usize, value: u64) -> Result<(), FsError> {
    if size < 8 && value >> (size * 8) != 0 {
        return Err(FsError::BadRomFs("a CPK grew past what its table can say"));
    }
    let place = at.checked_add(size).and_then(|end| bytes.get_mut(at..end)).ok_or(BAD)?;
    place.copy_from_slice(&value.to_be_bytes()[8 - size..]);
    Ok(())
}

impl Table {
    /// the table of the chunk at an offset of the CPK
    fn read(original: ReadOriginal, at: u64) -> Result<Table, FsError> {
        let mut chunk_header = [0; CHUNK_HEADER];
        original(at, &mut chunk_header);
        let size = u64::from_le_bytes(chunk_header[8..].try_into().map_err(|_| BAD)?);
        if !(32..=MAX_TABLE).contains(&size) {
            return Err(BAD);
        }
        let mut bytes = vec![0; size as usize];
        original(at + CHUNK_HEADER as u64, &mut bytes);
        if !bytes.starts_with(b"@UTF") {
            return Err(FsError::BadRomFs("a CPK's table is encrypted or damaged"));
        }
        let mut table = Table {
            chunk_header,
            columns: HashMap::new(),
            rows_at: 8 + number_at(&bytes, 10, 2)? as usize,
            strings_at: 8 + number_at(&bytes, 12, 4)? as usize,
            row_size: number_at(&bytes, 26, 2)? as usize,
            count: number_at(&bytes, 28, 4)? as usize,
            bytes,
        };
        let (mut at, mut in_row) = (32, 0);
        for _ in 0..number_at(&table.bytes, 24, 2)? {
            let flags = number_at(&table.bytes, at, 1)? as u8;
            let name = table.text(number_at(&table.bytes, at + 1, 4)? as usize)?;
            at += 5;
            let kind = flags & 0xF;
            match flags & 0xF0 {
                // one value for all rows, kept in the column list
                0x30 => at += value_size(kind)?,
                // one value per row
                0x50 => {
                    table.columns.insert(name, Column { at: in_row, kind });
                    in_row += value_size(kind)?;
                }
                _ => {}
            }
        }
        let rows_end = table.count.checked_mul(table.row_size).and_then(|size| size.checked_add(table.rows_at)).ok_or(BAD)?;
        if in_row != table.row_size || rows_end > table.bytes.len() {
            return Err(BAD);
        }
        Ok(table)
    }

    fn text(&self, at: usize) -> Result<String, FsError> {
        let bytes = self.strings_at.checked_add(at).and_then(|start| self.bytes.get(start..)).ok_or(BAD)?;
        let length = bytes.iter().position(|&byte| byte == 0).ok_or(BAD)?;
        Ok(String::from_utf8_lossy(&bytes[..length]).into_owned())
    }

    fn cell(&self, row: usize, column: &str) -> Result<(usize, usize), FsError> {
        let column = self.columns.get(column).ok_or(BAD)?;
        Ok((self.rows_at + row * self.row_size + column.at, value_size(column.kind)?))
    }

    fn number(&self, row: usize, column: &str) -> Result<u64, FsError> {
        let (at, size) = self.cell(row, column)?;
        number_at(&self.bytes, at, size)
    }

    fn set(&mut self, row: usize, column: &str, value: u64) -> Result<(), FsError> {
        let (at, size) = self.cell(row, column)?;
        put_number(&mut self.bytes, at, size, value)
    }

    /// each row's path, for a table of contents
    fn paths(&self) -> Result<Vec<String>, FsError> {
        (0..self.count)
            .map(|row| {
                let folder = self.text(self.number(row, "DirName")? as usize)?;
                let name = self.text(self.number(row, "FileName")? as usize)?;
                Ok(if folder.is_empty() { name } else { format!("{folder}/{name}") })
            })
            .collect()
    }

    /// a row for each of the files in its sorted place, ids are row numbers as in the game's
    /// offsets and sizes are those of the row it was copied from, the caller sets them
    fn add_rows(&mut self, files: &[&CpkFile]) -> Result<(), FsError> {
        let data_at = 8 + number_at(&self.bytes, 16, 4)? as usize;
        let rows_end = self.rows_at + self.count * self.row_size;
        if self.columns.values().any(|column| column.kind == 11) || self.bytes.get(data_at..).is_some_and(|data| data.iter().any(|&byte| byte != 0)) {
            return Err(FsError::BadRomFs("a CPK's TOC has binary data"));
        }
        if self.strings_at < rows_end || self.count == 0 {
            return Err(BAD);
        }
        let mut strings = self.bytes.get(self.strings_at..data_at).ok_or(BAD)?.to_vec();
        let names = self.paths()?;
        if !names.is_sorted_by_key(|name| sort_key(name)) {
            return Err(FsError::BadRomFs("a CPK's TOC is not in the expected order"));
        }
        let mut rows: Vec<(String, Vec<u8>)> = names
            .iter()
            .enumerate()
            .map(|(row, name)| (sort_key(name), self.bytes[self.rows_at + row * self.row_size..][..self.row_size].to_vec()))
            .collect();
        let mut folders: HashMap<&str, u64> = HashMap::new();
        for (row, name) in names.iter().enumerate() {
            folders.entry(name.rsplit_once('/').map_or("", |(folder, _)| folder)).or_insert(self.number(row, "DirName")?);
        }
        let (folder_cell, name_cell) = (self.cell(0, "DirName")?.0 - self.rows_at, self.cell(0, "FileName")?.0 - self.rows_at);
        let mut add_text = |text: &str| {
            let at = strings.len() as u64;
            strings.extend(text.as_bytes());
            strings.push(0);
            at
        };
        for file in files {
            let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
            let mut row = rows[0].1.clone();
            let folder_text = *folders.entry(folder).or_insert_with(|| add_text(folder));
            put_number(&mut row, folder_cell, 4, folder_text)?;
            put_number(&mut row, name_cell, 4, add_text(name))?;
            rows.push((sort_key(&file.path), row));
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        if rows.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err(FsError::BadRomFs("a path is added to a CPK twice"));
        }
        self.bytes.truncate(self.rows_at);
        self.bytes.extend(rows.iter().flat_map(|(_, row)| row));
        self.strings_at = self.bytes.len();
        self.bytes.extend(strings);
        // table sizes are multiples of 8 in the game's
        self.bytes.resize(self.bytes.len().next_multiple_of(8), 0);
        self.count = rows.len();
        let end = self.bytes.len() as u64 - 8;
        put_number(&mut self.bytes, 4, 4, end)?;
        put_number(&mut self.bytes, 12, 4, self.strings_at as u64 - 8)?;
        put_number(&mut self.bytes, 16, 4, end)?;
        put_number(&mut self.bytes, 28, 4, self.count as u64)?;
        for row in 0..self.count {
            self.set(row, "ID", row as u64)?;
        }
        self.chunk_header[8..].copy_from_slice(&(self.bytes.len() as u64).to_le_bytes());
        Ok(())
    }

    /// the chunk as it goes into the CPK
    fn chunk(&self) -> Vec<u8> {
        [&self.chunk_header[..], &self.bytes].concat()
    }
}

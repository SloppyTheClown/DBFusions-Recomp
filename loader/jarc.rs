//! the game's jARC archives: reads a file of one and rebuilds one with files replaced, or added when it keeps no names
//! the same as modkit/jarc_pack.py, whose docs have the layout; put into Zakuro by fix_zakuro.py

use std::collections::BTreeMap;
use std::ops::Range;

pub const HEADER: usize = 16;
const ROW: usize = 20;
/// the largest in the game's, root.jarc has it; configure.jarc uses 4
const MAX_ALIGNMENT: usize = 0x80;
/// in configure.jarc, the only one files are added to
const NAMELESS_ALIGNMENT: usize = 4;
/// the game's go one archive deep
const MAX_DEPTH: usize = 4;

struct Entry {
    /// its name, or its id in hex when the archive keeps no names (configure.jarc)
    name: String,
    at: Range<usize>,
}

fn word(data: &[u8], at: usize) -> Result<usize, String> {
    let bytes = data.get(at..at + 4).ok_or("the archive's table runs past its end")?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize)
}

fn is_archive(data: &[u8]) -> bool {
    data.starts_with(b"jARC")
}

fn entries(data: &[u8]) -> Result<Vec<Entry>, String> {
    if !is_archive(data) || word(data, 4)? != data.len() {
        return Err("not a whole jARC archive".into());
    }
    let count = word(data, 12)?;
    if count.checked_mul(ROW).is_none_or(|size| size > data.len() - HEADER) {
        return Err("the archive's table runs past its end".into());
    }
    (0..count)
        .map(|index| {
            let row = HEADER + index * ROW;
            let (start, size, name_at) = (word(data, row)?, word(data, row + 4)?, word(data, row + 8)?);
            let end = start.checked_add(size).filter(|&end| end <= data.len()).ok_or("a file runs past the archive's end")?;
            let name = if name_at == 0 {
                format!("{:08X}", word(data, row + 12)?)
            } else {
                let text = data.get(name_at..).ok_or("a name is past the archive's end")?;
                let length = text.iter().position(|&byte| byte == 0).ok_or("a name has no end")?;
                String::from_utf8_lossy(&text[..length]).into_owned()
            };
            Ok(Entry { name, at: start..end })
        })
        .collect()
}

/// the files of one archive by name, or by id in hex when it keeps no names
pub fn files(data: &[u8]) -> Result<BTreeMap<String, &[u8]>, String> {
    Ok(entries(data)?.into_iter().map(|entry| (entry.name, &data[entry.at])).collect())
}

/// a file of the archive, / also steps into an archive in it
pub fn find<'a>(data: &'a [u8], path: &str) -> Result<Option<&'a [u8]>, String> {
    for entry in entries(data)? {
        let content = &data[entry.at];
        if entry.name == path {
            return Ok(Some(content));
        }
        if let Some(rest) = path.strip_prefix(entry.name.as_str()).and_then(|rest| rest.strip_prefix('/')) {
            if is_archive(content) {
                return find(content, rest);
            }
        }
    }
    Ok(None)
}

/// the archive with files ({path: content}) replaced, each has to be in it
pub fn rebuild(data: &[u8], files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    let wanted = files.iter().map(|(path, content)| (path.as_str(), content.as_slice())).collect();
    build(data, wanted, 0)
}

fn build(data: &[u8], mut wanted: BTreeMap<&str, &[u8]>, depth: usize) -> Result<Vec<u8>, String> {
    if wanted.is_empty() {
        return Ok(data.to_vec());
    }
    if depth == MAX_DEPTH {
        return Err("archives in archives in archives".into());
    }
    let entries = entries(data)?;
    let first = entries.first().ok_or("the archive is empty")?.at.start;
    let mut alignment = MAX_ALIGNMENT;
    while entries.iter().any(|entry| entry.at.start % alignment != 0) {
        alignment /= 2;
    }
    if first < HEADER + entries.len() * ROW {
        return Err("a file is inside the archive's table".into());
    }
    let mut out = data[..first].to_vec();
    let mut previous_end = first;
    for (index, entry) in entries.iter().enumerate() {
        if entry.at.start < previous_end {
            return Err(format!("{}: files overlap or are out of order", entry.name));
        }
        previous_end = entry.at.end;
        let original = &data[entry.at.clone()];
        let folder = format!("{}/", entry.name);
        let inner: Vec<(&str, &[u8])> =
            wanted.iter().filter_map(|(path, content)| Some((path.strip_prefix(folder.as_str())?, *content))).collect();
        let nested;
        let content = match wanted.remove(entry.name.as_str()) {
            Some(content) => content,
            None if !inner.is_empty() && is_archive(original) => {
                wanted.retain(|path, _| !path.starts_with(folder.as_str()));
                nested = build(original, inner.into_iter().collect(), depth + 1)?;
                &nested
            }
            None => original,
        };
        out.resize(out.len().next_multiple_of(alignment), 0);
        let row = HEADER + index * ROW;
        let start = out.len() as u32;
        out[row..row + 4].copy_from_slice(&start.to_le_bytes());
        out[row + 4..row + 8].copy_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend(content);
    }
    if let Some(path) = wanted.keys().next() {
        return Err(format!("{path} is not in the archive"));
    }
    // the original pads its end or it doesn't
    if previous_end < data.len() {
        out.resize(out.len().next_multiple_of(alignment), 0);
    }
    let size = out.len() as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(out)
}

/// a file to put into an archive that keeps no names
pub struct Nameless {
    /// the row's 4th and 5th word: in configure.jarc the CRC32 of the look's name w/ and w/o .bin
    pub id: u32,
    pub order: u32,
    pub content: Vec<u8>,
}

/// the id ([Nameless]) of the file w/ this order
pub fn id_of(data: &[u8], order: u32) -> Result<Option<u32>, String> {
    for index in 0..entries(data)?.len() {
        let row = HEADER + index * ROW;
        if word(data, row + 16)? == order as usize {
            return Ok(Some(word(data, row + 12)? as u32));
        }
    }
    Ok(None)
}

/// a nameless archive w/ more files; the game finds one by halves (596BC4), so the rows stay in order
pub fn add(data: &[u8], files: &[Nameless]) -> Result<Vec<u8>, String> {
    let mut rows: Vec<(u32, u32, &[u8])> = Vec::new();
    for (index, entry) in entries(data)?.into_iter().enumerate() {
        let row = HEADER + index * ROW;
        if word(data, row + 8)? != 0 {
            return Err("files can only be added to an archive without names".into());
        }
        rows.push((word(data, row + 16)? as u32, word(data, row + 12)? as u32, &data[entry.at]));
    }
    if !rows.is_sorted_by_key(|row| row.0) {
        return Err("the archive's files are not in order".into());
    }
    rows.extend(files.iter().map(|file| (file.order, file.id, file.content.as_slice())));
    rows.sort_by_key(|row| row.0);
    if rows.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err("a file is in the archive twice".into());
    }
    let mut out = data[..HEADER].to_vec();
    out[12..16].copy_from_slice(&(rows.len() as u32).to_le_bytes());
    out.resize(HEADER + rows.len() * ROW, 0);
    for (index, (order, id, content)) in rows.iter().enumerate() {
        out.resize(out.len().next_multiple_of(NAMELESS_ALIGNMENT), 0);
        let words = [out.len() as u32, content.len() as u32, 0, *id, *order];
        for (position, value) in words.iter().enumerate() {
            let at = HEADER + index * ROW + position * 4;
            out[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        out.extend(*content);
    }
    let size = out.len() as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(out)
}

//! the game's texts, message/msg_*.jmsg in pac/system.jarc: reads one and puts new ones in
//! a file is "jMSG", its size at +4, how many at +8, the language at +C, and from +18 a (hash, offset from +18) pair for each,
//! in the hashes' order, then the texts in UTF-16 w/ a zero at the end; put into Zakuro by fix_zakuro.py

use std::collections::BTreeMap;

const PAIRS: usize = 0x18;

fn word(data: &[u8], at: usize) -> Result<usize, String> {
    let bytes = data.get(at..at + 4).ok_or("the message table runs past its end")?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize)
}

/// how many pairs, checked
fn count(data: &[u8]) -> Result<usize, String> {
    if !data.starts_with(b"jMSG") || data.len() < PAIRS || word(data, 4)? != data.len() {
        return Err("not a whole message file".into());
    }
    let count = word(data, 8)?;
    if count.checked_mul(8).is_none_or(|size| size > data.len() - PAIRS) {
        return Err("the message table runs past its end".into());
    }
    Ok(count)
}

/// all texts by their hash
pub fn all(data: &[u8]) -> Result<BTreeMap<u32, String>, String> {
    let text = |pair: usize| -> Result<(u32, String), String> {
        let start = PAIRS + word(data, PAIRS + pair * 8 + 4)?;
        let bytes = data.get(start..).ok_or("a message is past the end")?;
        let units = bytes.chunks_exact(2).map(|unit| u16::from_le_bytes([unit[0], unit[1]]));
        let units: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
        Ok((word(data, PAIRS + pair * 8)? as u32, String::from_utf16_lossy(&units)))
    };
    (0..count(data)?).map(text).collect()
}

/// a text of the Japanese game w/o the small readings above its kanji: they are written <6=kanji,reading>, the only use of 6 in v2.2.0's
/// 18697 texts. The other marks (<8>, <10=1>...) stay
fn without_readings(text: &str) -> String {
    const START: &str = "<6=";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, marked)) = rest.split_once(START) {
        out.push_str(before);
        let Some((inside, after)) = marked.split_once('>') else {
            out.push_str(START);
            rest = marked;
            continue;
        };
        out.push_str(inside.split_once(',').map_or(inside, |(kanji, _)| kanji));
        rest = after;
    }
    out + rest
}

/// all texts by their hash, as people read them in our windows
pub fn readable(data: &[u8]) -> Result<BTreeMap<u32, String>, String> {
    Ok(all(data)?.into_iter().map(|(hash, text)| (hash, without_readings(&text))).collect())
}

/// the file w/ more texts, by their hash; the game's own stay as they are
pub fn add(data: &[u8], texts: &BTreeMap<u32, String>) -> Result<Vec<u8>, String> {
    let old = count(data)?;
    let grown = texts.len() * 8;
    let mut pairs = Vec::with_capacity(old + texts.len());
    for pair in 0..old {
        let at = PAIRS + pair * 8;
        pairs.push((word(data, at)? as u32, (word(data, at + 4)? + grown) as u32));
    }
    let mut out = data[..PAIRS].to_vec();
    out.resize(PAIRS + old * 8 + grown, 0);
    out.extend(&data[PAIRS + old * 8..]);
    for (hash, text) in texts {
        pairs.push((*hash, (out.len() - PAIRS) as u32));
        out.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    }
    out.resize(out.len().next_multiple_of(4), 0);
    pairs.sort_by_key(|pair| pair.0);
    if pairs.windows(2).any(|two| two[0].0 == two[1].0) {
        return Err("a message is there twice".into());
    }
    for (index, (hash, at)) in pairs.iter().enumerate() {
        let pair = PAIRS + index * 8;
        out[pair..pair + 4].copy_from_slice(&hash.to_le_bytes());
        out[pair + 4..pair + 8].copy_from_slice(&at.to_le_bytes());
    }
    let size = out.len() as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out[8..12].copy_from_slice(&(pairs.len() as u32).to_le_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_go_and_other_marks_stay() {
        assert_eq!(without_readings("<6=孫悟空,そんごくう>（<6=超,スーパー>サイヤ<6=人,じん>）"), "孫悟空（超サイヤ人）");
        assert_eq!(without_readings("<6=Dr,ドクター>.ゲロ <10=1> <8>x</8>"), "Dr.ゲロ <10=1> <8>x</8>");
        assert_eq!(without_readings("Goku <<Player free> <6=broken"), "Goku <<Player free> <6=broken");
        assert_eq!(without_readings("<6=無,><6=字>"), "無字");
    }
}

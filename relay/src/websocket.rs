//! the server's side of a WebSocket (RFC 6455), as much of it as the relay needs: whole binary messages, pings, closing

use std::io::{Error, Read, Result, Write};

use sha1::{Digest, Sha1};

/// section 1.3: added to the client's key b4 hashing
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const LARGEST_HEAD: usize = 8 * 1024;

const CONTINUED: u8 = 0;
pub const BINARY: u8 = 2;
pub const CLOSE: u8 = 8;
pub const PING: u8 = 9;
pub const PONG: u8 = 10;
const FINAL: u8 = 0x80;
const MASKED: u8 = 0x80;

fn wrong(text: &'static str) -> Error {
    Error::other(text)
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let three = chunk.iter().chain([0, 0].iter()).take(3).fold(0u32, |all, byte| all << 8 | *byte as u32);
        for place in 0..4 {
            text.push(if place <= chunk.len() { LETTERS[(three >> (18 - 6 * place) & 63) as usize] as char } else { '=' });
        }
    }
    text
}

pub fn accept_key(key: &str) -> String {
    base64(&Sha1::digest(format!("{key}{GUID}").as_bytes()))
}

/// what a client asked for
pub struct Head {
    pub path: String,
    headers: Vec<(String, String)>,
}

impl Head {
    /// reads up to the empty line. One byte at a time: what follows belongs to the WebSocket, and it's once a connection
    pub fn read(stream: &mut impl Read) -> Result<Head> {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n\r\n") {
            if bytes.len() >= LARGEST_HEAD {
                return Err(wrong("the request is too long"));
            }
            let mut byte = [0];
            stream.read_exact(&mut byte)?;
            bytes.push(byte[0]);
        }
        let text = String::from_utf8(bytes).map_err(|_| wrong("the request is no text"))?;
        let mut lines = text.split("\r\n");
        let mut first = lines.next().unwrap_or_default().split(' ');
        if first.next() != Some("GET") {
            return Err(wrong("not a GET"));
        }
        let path = first.next().unwrap_or_default().to_owned();
        let headers = lines.filter_map(|line| line.split_once(':')).map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()));
        Ok(Head { path, headers: headers.collect() })
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
    }

    /// the client's key, none when it doesn't want a WebSocket
    pub fn key(&self) -> Option<&str> {
        let upgrade = self.header("upgrade")?.eq_ignore_ascii_case("websocket");
        self.header("sec-websocket-key").filter(|_| upgrade && self.header("sec-websocket-version") == Some("13"))
    }
}

pub fn write_accept(stream: &mut impl Write, key: &str) -> Result<()> {
    let accept = accept_key(key);
    stream.write_all(
        format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n").as_bytes(),
    )
}

/// a server doesn't mask what it sends
pub fn write_frame(stream: &mut impl Write, kind: u8, body: &[u8]) -> Result<()> {
    let mut frame = Vec::with_capacity(body.len() + 10);
    frame.push(FINAL | kind);
    match body.len() {
        0..=125 => frame.push(body.len() as u8),
        126..=0xFFFF => {
            frame.push(126);
            frame.extend((body.len() as u16).to_be_bytes());
        }
        _ => {
            frame.push(127);
            frame.extend((body.len() as u64).to_be_bytes());
        }
    }
    frame.extend(body);
    stream.write_all(&frame)
}

pub enum Incoming {
    Message(Vec<u8>),
    /// to be answered with a pong of the same content
    Ping(Vec<u8>),
    Pong,
    Closed,
}

/// one frame -> (final, kind, body)
fn read_frame(stream: &mut impl Read, most: usize) -> Result<(bool, u8, Vec<u8>)> {
    let mut start = [0; 2];
    stream.read_exact(&mut start)?;
    if start[0] & 0x70 != 0 {
        return Err(wrong("an extension nobody agreed on"));
    }
    if start[1] & MASKED == 0 {
        return Err(wrong("a client has to mask"));
    }
    let length = match start[1] & 0x7F {
        126 => {
            let mut length = [0; 2];
            stream.read_exact(&mut length)?;
            u16::from_be_bytes(length) as u64
        }
        127 => {
            let mut length = [0; 8];
            stream.read_exact(&mut length)?;
            u64::from_be_bytes(length)
        }
        length => length as u64,
    };
    if length > most as u64 {
        return Err(wrong("a message too large"));
    }
    let mut mask = [0; 4];
    stream.read_exact(&mut mask)?;
    let mut body = vec![0; length as usize];
    stream.read_exact(&mut body)?;
    for (index, byte) in body.iter_mut().enumerate() {
        *byte ^= mask[index % 4];
    }
    Ok((start[0] & FINAL != 0, start[0] & 0x0F, body))
}

/// parts: of a message that came in several frames so far, control frames may come between them
pub fn read_message(stream: &mut impl Read, parts: &mut Option<Vec<u8>>, most: usize) -> Result<Incoming> {
    loop {
        let (last, kind, body) = read_frame(stream, most)?;
        if kind >= CLOSE && (!last || body.len() > 125) {
            return Err(wrong("a control frame that isn't one"));
        }
        match (kind, parts.as_mut()) {
            (CLOSE, _) => return Ok(Incoming::Closed),
            (PING, _) => return Ok(Incoming::Ping(body)),
            (PONG, _) => return Ok(Incoming::Pong),
            (BINARY, None) => *parts = Some(body),
            (CONTINUED, Some(whole)) => {
                if whole.len() + body.len() > most {
                    return Err(wrong("a message too large"));
                }
                whole.extend(body);
            }
            _ => return Err(wrong("a frame out of place")),
        }
        if last {
            return Ok(Incoming::Message(parts.take().unwrap_or_default()));
        }
    }
}

/// a client's frame, for tests
#[cfg(test)]
pub fn masked(kind: u8, last: bool, body: &[u8]) -> Vec<u8> {
    let mask = [1, 2, 3, 4];
    let mut frame = vec![kind | if last { FINAL } else { 0 }, MASKED | 126];
    frame.extend((body.len() as u16).to_be_bytes());
    frame.extend(mask);
    frame.extend(body.iter().enumerate().map(|(index, byte)| byte ^ mask[index % 4]));
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the example of RFC 6455, section 1.3
    #[test]
    fn answers_the_key_of_the_rfc() {
        assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn puts_parts_together_around_a_ping() {
        let bytes = [masked(BINARY, false, b"one "), masked(PING, true, b"?"), masked(CONTINUED, true, b"two")].concat();
        let (mut stream, mut parts) = (bytes.as_slice(), None);
        assert!(matches!(read_message(&mut stream, &mut parts, 100).unwrap(), Incoming::Ping(body) if body == b"?"));
        assert!(matches!(read_message(&mut stream, &mut parts, 100).unwrap(), Incoming::Message(body) if body == b"one two"));
    }

    #[test]
    fn refuses_what_is_too_large_or_not_masked() {
        let bytes = [masked(BINARY, false, &[0; 60]), masked(CONTINUED, true, &[0; 60])].concat();
        assert!(read_message(&mut bytes.as_slice(), &mut None, 100).is_err());
        assert!(read_message(&mut masked(BINARY, true, &[0; 101]).as_slice(), &mut None, 100).is_err());
        assert!(read_message(&mut [FINAL | BINARY, 1, 0].as_slice(), &mut None, 100).is_err());
        assert!(read_message(&mut masked(CONTINUED, true, b"x").as_slice(), &mut None, 100).is_err());
        // a length nobody has the memory for
        let huge = [&[FINAL | BINARY, MASKED | 127][..], &[0xFF; 8], &[0; 4]].concat();
        assert!(read_message(&mut huge.as_slice(), &mut None, 100).is_err());
    }
}

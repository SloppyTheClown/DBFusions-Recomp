//! the client's side of a WebSocket (RFC 6455) for systems without WinHTTP, encrypted by rustls. The module `socket` of online.rs there
//! put into the Linux copy of Zakuro by scripts/linux/build.py, tested by scripts/linux/online_test

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{Error, ErrorKind, Read, Result as IoResult, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore};
use sha1::{Digest, Sha1};

use super::{Address, PATIENCE};
use crate::room::Carrier;
use crate::wire::LARGEST;

/// section 1.3: added to our key b4 hashing
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const LARGEST_HEAD: usize = 8 * 1024;

// section 5.2
const FINAL: u8 = 0x80;
const RESERVED: u8 = 0x70;
const MASKED: u8 = 0x80;
const CONTINUED: u8 = 0;
const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;
/// status 1000, a normal end (section 7.4.1)
const NORMAL_END: [u8; 2] = 1000u16.to_be_bytes();

/// what came and isn't a whole message yet
#[derive(Default)]
struct Incoming {
    bytes: Vec<u8>,
    /// the message so far, when it comes in several frames
    message: Option<Vec<u8>>,
}

pub struct Socket {
    tcp: TcpStream,
    /// held for sending also without encryption: a pong must not land inside another frame
    tls: Mutex<Option<ClientConnection>>,
    incoming: Mutex<Incoming>,
    closed: AtomicBool,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// in the words WinHTTP's errors have in online.rs
fn plain(error: Error) -> Error {
    match error.kind() {
        // a read that waited for its time says WouldBlock on Linux
        ErrorKind::TimedOut | ErrorKind::WouldBlock => Error::new(ErrorKind::TimedOut, "no answer in time"),
        ErrorKind::ConnectionRefused | ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => Error::other("no connection"),
        _ => error,
    }
}

/// for the masks and the key, which only have to differ (section 10.3): std's seed for hash maps is random
fn random() -> [u8; 8] {
    RandomState::new().build_hasher().finish().to_le_bytes()
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let three = chunk.iter().chain([0, 0].iter()).take(3).fold(0u32, |all, byte| all << 8 | u32::from(*byte));
        for place in 0..4 {
            text.push(if place <= chunk.len() { LETTERS[(three >> (18 - 6 * place) & 63) as usize] as char } else { '=' });
        }
    }
    text
}

fn encryption(host: &str) -> Result<ClientConnection, String> {
    // the program's own list: where a system keeps its certificates differs, and Steam's container may have none
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().cloned());
    let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_owned()).map_err(|error| error.to_string())?;
    let mut connection = ClientConnection::new(Arc::new(config), name).map_err(|error| error.to_string())?;
    // the largest message is as large as the usual limit, and send() empties it every time
    connection.set_buffer_limit(None);
    Ok(connection)
}

/// one frame, masked as a client has to
fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(body.len() + 14);
    frame.push(FINAL | kind);
    match body.len() {
        0..=125 => frame.push(MASKED | body.len() as u8),
        126..=0xFFFF => {
            frame.push(MASKED | 126);
            frame.extend((body.len() as u16).to_be_bytes());
        }
        _ => {
            frame.push(MASKED | 127);
            frame.extend((body.len() as u64).to_be_bytes());
        }
    }
    let mask = &random()[..4];
    frame.extend(mask);
    frame.extend(body.iter().zip(mask.iter().cycle()).map(|(byte, mask)| byte ^ mask));
    frame
}

impl Socket {
    pub fn open(address: &Address) -> IoResult<Socket> {
        let tcp = Self::connect(address)?;
        tcp.set_nodelay(true)?;
        tcp.set_read_timeout(Some(PATIENCE))?;
        tcp.set_write_timeout(Some(PATIENCE))?;
        let mut tls = None;
        if address.secure {
            let mut connection = encryption(&address.host).map_err(|error| Error::other(format!("the secure connection failed: {error}")))?;
            while connection.is_handshaking() {
                connection.complete_io(&mut &tcp).map_err(|error| match plain(error) {
                    error if error.kind() == ErrorKind::TimedOut => error,
                    error => Error::other(format!("the secure connection failed: {error}")),
                })?;
            }
            tls = Some(connection);
        }
        let socket = Socket { tcp, tls: Mutex::new(tls), incoming: Mutex::default(), closed: AtomicBool::new(false) };
        socket.upgrade(address)?;
        Ok(socket)
    }

    fn connect(address: &Address) -> IoResult<TcpStream> {
        let places = (address.host.as_str(), address.port).to_socket_addrs().map_err(|_| Error::other("there is no such address"))?;
        let mut why = Error::other("there is no such address");
        for place in places {
            match TcpStream::connect_timeout(&place, PATIENCE) {
                Ok(tcp) => return Ok(tcp),
                Err(error) => why = plain(error),
            }
        }
        Err(why)
    }

    /// asks for a WebSocket (section 4.1)
    fn upgrade(&self, address: &Address) -> IoResult<()> {
        let nobody = || Error::other("it isn't running, or something else answers there");
        let key = base64(&[random(), random()].concat());
        let usual = if address.secure { 443 } else { 80 };
        let port = if address.port == usual { String::new() } else { format!(":{}", address.port) };
        // the agent names no version and no player
        self.write(
            format!(
                "GET {} HTTP/1.1\r\nHost: {}{port}\r\nUser-Agent: fusions\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n",
                address.path, address.host
            )
            .as_bytes(),
        )?;
        let mut incoming = lock(&self.incoming);
        let end = loop {
            if let Some(end) = incoming.bytes.windows(4).position(|four| four == b"\r\n\r\n") {
                break end;
            }
            if incoming.bytes.len() > LARGEST_HEAD {
                return Err(nobody());
            }
            self.read_more(&mut incoming.bytes)?;
        };
        let head: Vec<u8> = incoming.bytes.drain(..end + 4).collect();
        let head = String::from_utf8_lossy(&head);
        let mut lines = head.split("\r\n");
        let accepted = lines.next().is_some_and(|first| first.split(' ').nth(1) == Some("101"));
        let expected = base64(&Sha1::digest(format!("{key}{GUID}").as_bytes()));
        let answered = lines.filter_map(|line| line.split_once(':'));
        let proved = answered.into_iter().any(|(name, value)| name.eq_ignore_ascii_case("sec-websocket-accept") && value.trim() == expected);
        if accepted && proved { Ok(()) } else { Err(nobody()) }
    }

    fn write(&self, bytes: &[u8]) -> IoResult<()> {
        let mut tls = lock(&self.tls);
        match &mut *tls {
            None => (&self.tcp).write_all(bytes).map_err(plain),
            Some(connection) => {
                connection.writer().write_all(bytes)?;
                self.flush(connection)
            }
        }
    }

    fn flush(&self, connection: &mut ClientConnection) -> IoResult<()> {
        while connection.wants_write() {
            connection.write_tls(&mut &self.tcp).map_err(plain)?;
        }
        Ok(())
    }

    /// waits for bytes and adds them. The wait itself holds up nobody who sends
    fn read_more(&self, bytes: &mut Vec<u8>) -> IoResult<()> {
        let ended = || Error::other("the server ended the connection");
        let mut part = [0; 16 * 1024];
        let count = loop {
            match (&self.tcp).read(&mut part) {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                other => break other.map_err(plain)?,
            }
        };
        if count == 0 {
            return Err(ended());
        }
        let mut tls = lock(&self.tls);
        let Some(connection) = &mut *tls else {
            bytes.extend_from_slice(&part[..count]);
            return Ok(());
        };
        let mut rest = &part[..count];
        while !rest.is_empty() {
            if connection.read_tls(&mut rest)? == 0 {
                return Err(ended());
            }
            let state = connection.process_new_packets().map_err(|error| Error::other(format!("the secure connection failed: {error}")))?;
            let start = bytes.len();
            bytes.resize(start + state.plaintext_bytes_to_read(), 0);
            connection.reader().read_exact(&mut bytes[start..])?;
            if state.peer_has_closed() && bytes.len() == start {
                return Err(ended());
            }
        }
        // the encryption has messages of its own to answer
        self.flush(connection)
    }

    /// the next whole frame -> (final, kind, body). Nothing is taken out b4 it's whole: a wait that ends too early loses nothing
    fn read_frame(&self, bytes: &mut Vec<u8>) -> IoResult<(bool, u8, Vec<u8>)> {
        let upto = |bytes: &mut Vec<u8>, count: usize| -> IoResult<()> {
            while bytes.len() < count {
                self.read_more(bytes)?;
            }
            Ok(())
        };
        upto(bytes, 2)?;
        if bytes[0] & RESERVED != 0 || bytes[1] & MASKED != 0 {
            return Err(Error::other("the server answered something else"));
        }
        let (start, length) = match bytes[1] {
            126 => {
                upto(bytes, 4)?;
                (4, u64::from(u16::from_be_bytes([bytes[2], bytes[3]])))
            }
            127 => {
                upto(bytes, 10)?;
                (10, bytes[2..10].iter().fold(0, |all, byte| all << 8 | u64::from(*byte)))
            }
            length => (2, u64::from(length)),
        };
        if length > LARGEST as u64 {
            return Err(Error::other("a message too large"));
        }
        let end = start + length as usize;
        upto(bytes, end)?;
        let (last, kind) = (bytes[0] & FINAL != 0, bytes[0] & 0x0F);
        let body = bytes[start..end].to_vec();
        bytes.drain(..end);
        Ok((last, kind, body))
    }
}

impl Carrier for Socket {
    fn send(&self, message: &[u8]) -> IoResult<()> {
        if self.closed.load(Ordering::Relaxed) {
            return Err(Error::other("closed"));
        }
        self.write(&frame(BINARY, message))
    }

    fn receive(&self) -> IoResult<Vec<u8>> {
        let mut incoming = lock(&self.incoming);
        let Incoming { bytes, message } = &mut *incoming;
        loop {
            let (last, kind, body) = self.read_frame(bytes)?;
            match kind {
                BINARY if message.is_none() => *message = Some(body),
                CONTINUED if message.is_some() => message.get_or_insert_default().extend(body),
                PING => {
                    self.write(&frame(PONG, &body))?;
                    continue;
                }
                PONG => continue,
                CLOSE => return Err(Error::other("the server ended the connection")),
                _ => return Err(Error::other("the server answered something else")),
            }
            if message.as_ref().is_some_and(|message| message.len() > LARGEST) {
                return Err(Error::other("a message too large"));
            }
            if last {
                return Ok(message.take().unwrap_or_default());
            }
        }
    }

    fn patience(&self, time: Option<Duration>) -> IoResult<()> {
        self.tcp.set_read_timeout(time)
    }

    /// says goodbye. The relay ends its side then, which ends a receive that waits
    fn close(&self) {
        if !self.closed.swap(true, Ordering::Relaxed) {
            let _ = self.write(&frame(CLOSE, &NORMAL_END));
            let _ = self.tcp.shutdown(Shutdown::Write);
        }
    }
}

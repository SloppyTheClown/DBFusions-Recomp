//! the way to the relay (relay/ in the port's repo): a WebSocket this program opens, so no player needs an open port
//! Windows' own WinHTTP does the WebSocket and its encryption, Wine and Proton have it too
//! put into Zakuro by fix_zakuro.py

use std::io::{Error, Result as IoResult};
use std::sync::Arc;
use std::time::Duration;

use crate::version;
use crate::room::{Carrier, Connection};
use crate::wire::{decode, encode, Answer, Ask, Pass, RoomId, Want, RELAY_VERSION};

/// how long a connection may take to open, and an answer
const PATIENCE: Duration = Duration::from_secs(8);

/// the relay of the people who make this program (relay/README.md). The settings can name another
const RELAY: &str = "wss://sloppy.foosty.net";

/// the relay to use: the one in the settings, else the usual one. None when there is none
pub fn relay(chosen: &str) -> Option<&str> {
    [chosen.trim(), RELAY].into_iter().find(|address| !address.is_empty())
}

/// is it a relay's address and not a room's `host:port`
pub fn is_relay(address: &str) -> bool {
    address.starts_with("wss://") || address.starts_with("ws://")
}

/// who can meet: the same game in the same version. Its code decides what goes between two games
pub fn game_key() -> String {
    format!("{:016X}-{}", version::game(), version::own())
}

struct Address {
    secure: bool,
    host: String,
    port: u16,
    path: String,
}

/// `wss://host[:port][/path]`; without a path the relay's usual one
fn parse(address: &str) -> Result<Address, String> {
    let wrong = || format!("{address} is not a relay's address, it should look like wss://example.com");
    let (secure, rest) = match address.trim().split_once("://") {
        Some(("wss", rest)) => (true, rest),
        Some(("ws", rest)) => (false, rest),
        _ => return Err(wrong()),
    };
    let (host, path) = rest.split_once('/').map_or((rest, ""), |(host, path)| (host, path));
    let (host, port) = match host.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().map_err(|_| wrong())?),
        None => (host, if secure { 443 } else { 80 }),
    };
    if host.is_empty() || host.contains(|letter: char| letter.is_whitespace() || letter == '@') {
        return Err(wrong());
    }
    let path = if path.is_empty() { crate::wire::PATH.to_owned() } else { format!("/{path}") };
    Ok(Address { secure, host: host.to_owned(), port, path })
}

/// asks the relay, the connection stays for a room
fn ask(address: &str, game: String, want: Want) -> Result<(Arc<dyn Carrier>, Answer), String> {
    let address = parse(address)?;
    let failed = |error: Error| format!("the server can't be reached: {error}");
    let socket: Arc<dyn Carrier> = Arc::new(socket::Socket::open(&address).map_err(failed)?);
    socket.patience(Some(PATIENCE)).map_err(failed)?;
    socket.send(&encode(&Ask { version: RELAY_VERSION, game, want })).map_err(failed)?;
    let answer = socket.receive().map_err(failed)?;
    match decode(&answer) {
        Some(Answer::Refused(why)) => Err(why),
        Some(answer) => Ok((socket, answer)),
        None => Err("the server answered something else".into()),
    }
}

/// a place in a room of the relay
pub struct Found {
    pub connection: Connection,
    /// for the Steam lobby, so that others get here
    pub id: RoomId,
    /// nobody was there yet
    pub waits: bool,
}

/// goes where somebody waits for a match, or waits; id: into that room. It takes a moment, not for the window's thread
pub fn find(address: &str, game: &str, id: Option<RoomId>, nickname: &str) -> Result<Found, String> {
    let want = id.map_or(Want::Match, Want::Room);
    let (carrier, answer) = ask(address, game.to_owned(), want)?;
    let Answer::Room { id, waits } = answer else { return Err("the server answered something else".into()) };
    Ok(Found { connection: Connection::begin(carrier, nickname, "")?, id, waits })
}

/// leaves the own StreetPass message (none: the last one stays) and gets some of others
pub fn passes(address: &str, game: &str, player: [u8; 16], newest: Option<Vec<u8>>, had: Vec<u64>) -> Result<Vec<Pass>, String> {
    match ask(address, game.to_owned(), Want::Passes { player, newest, had })?.1 {
        Answer::Passes(passes) => Ok(passes),
        _ => Err("the server answered something else".into()),
    }
}

/// takes the own StreetPass message back from the relay
pub fn forget_pass(address: &str, game: &str, player: [u8; 16]) -> Result<(), String> {
    ask(address, game.to_owned(), Want::Forget { player }).map(|_| ())
}

#[cfg(windows)]
mod socket {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::wire::LARGEST;

    type Handle = *mut c_void;

    // winhttp.h of the Windows SDK
    const AUTOMATIC_PROXY: u32 = 4;
    const FLAG_SECURE: u32 = 0x0080_0000;
    const OPTION_UPGRADE_TO_WEB_SOCKET: u32 = 114;
    const BINARY_MESSAGE: u32 = 0;
    const BINARY_FRAGMENT: u32 = 1;
    const CLOSED: u32 = 4;
    const NORMAL_END: u16 = 1000;

    #[link(name = "winhttp")]
    extern "system" {
        fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> Handle;
        fn WinHttpSetTimeouts(handle: Handle, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
        fn WinHttpConnect(session: Handle, host: *const u16, port: u16, reserved: u32) -> Handle;
        fn WinHttpOpenRequest(
            connection: Handle, verb: *const u16, path: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32,
        ) -> Handle;
        fn WinHttpSetOption(handle: Handle, option: u32, value: *const c_void, length: u32) -> i32;
        fn WinHttpSendRequest(
            request: Handle, headers: *const u16, length: u32, body: *const c_void, body_length: u32, total: u32, context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
        fn WinHttpWebSocketCompleteUpgrade(request: Handle, context: usize) -> Handle;
        fn WinHttpWebSocketSend(socket: Handle, kind: u32, body: *const c_void, length: u32) -> u32;
        fn WinHttpWebSocketReceive(socket: Handle, body: *mut c_void, length: u32, read: *mut u32, kind: *mut u32) -> u32;
        fn WinHttpWebSocketShutdown(socket: Handle, status: u16, reason: *const c_void, length: u32) -> u32;
        fn WinHttpCloseHandle(handle: Handle) -> i32;
    }

    struct Owned(Handle);

    impl Owned {
        fn new(handle: Handle) -> IoResult<Owned> {
            if handle.is_null() { Err(last_error()) } else { Ok(Owned(handle)) }
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    /// closed in this order: the socket b4 what it was made from
    pub struct Socket {
        socket: Owned,
        _connection: Owned,
        _session: Owned,
        closed: AtomicBool,
    }

    // WinHTTP allows one send and one receive at the same time from different threads; Connection has one thread for each
    unsafe impl Send for Socket {}
    unsafe impl Sync for Socket {}

    /// WinHTTP's own errors have no text in the system's list
    fn error_of(code: u32) -> Error {
        let text = match code {
            12002 => "no answer in time",
            12007 => "there is no such address",
            12029 | 12030 => "no connection",
            12152 | 4317 => "it isn't running, or something else answers there",
            12175 => "the secure connection failed",
            _ => return Error::from_raw_os_error(code as i32),
        };
        Error::other(text)
    }

    fn last_error() -> Error {
        error_of(Error::last_os_error().raw_os_error().unwrap_or(0) as u32)
    }

    fn done(result: i32) -> IoResult<()> {
        if result == 0 { Err(last_error()) } else { Ok(()) }
    }

    fn succeeded(code: u32) -> IoResult<()> {
        if code == 0 { Ok(()) } else { Err(error_of(code)) }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    impl Socket {
        pub fn open(address: &Address) -> IoResult<Socket> {
            let patience = PATIENCE.as_millis() as i32;
            unsafe {
                // the agent names no version and no player
                let session = Owned::new(WinHttpOpen(wide("fusions").as_ptr(), AUTOMATIC_PROXY, null(), null(), 0))?;
                done(WinHttpSetTimeouts(session.0, patience, patience, patience, patience))?;
                let connection = Owned::new(WinHttpConnect(session.0, wide(&address.host).as_ptr(), address.port, 0))?;
                let (verb, path) = (wide("GET"), wide(&address.path));
                let flags = if address.secure { FLAG_SECURE } else { 0 };
                let request = Owned::new(WinHttpOpenRequest(connection.0, verb.as_ptr(), path.as_ptr(), null(), null(), null(), flags))?;
                done(WinHttpSetOption(request.0, OPTION_UPGRADE_TO_WEB_SOCKET, null(), 0))?;
                done(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
                done(WinHttpReceiveResponse(request.0, null_mut()))?;
                let socket = Owned::new(WinHttpWebSocketCompleteUpgrade(request.0, 0))?;
                Ok(Socket { socket, _connection: connection, _session: session, closed: AtomicBool::new(false) })
            }
        }
    }

    impl Carrier for Socket {
        fn send(&self, message: &[u8]) -> IoResult<()> {
            if self.closed.load(Ordering::Relaxed) {
                return Err(Error::other("closed"));
            }
            succeeded(unsafe { WinHttpWebSocketSend(self.socket.0, BINARY_MESSAGE, message.as_ptr().cast(), message.len() as u32) })
        }

        fn receive(&self) -> IoResult<Vec<u8>> {
            let mut message = Vec::new();
            loop {
                let start = message.len();
                // one more than allowed: a full message of that size still ends
                message.resize(LARGEST + 1, 0);
                let (mut read, mut kind) = (0u32, 0u32);
                let rest = &mut message[start..];
                succeeded(unsafe { WinHttpWebSocketReceive(self.socket.0, rest.as_mut_ptr().cast(), rest.len() as u32, &mut read, &mut kind) })?;
                message.truncate(start + read as usize);
                match kind {
                    BINARY_MESSAGE => return Ok(message),
                    BINARY_FRAGMENT if message.len() <= LARGEST => {}
                    CLOSED => return Err(Error::other("the server ended the connection")),
                    _ => return Err(Error::other("a message too large")),
                }
            }
        }

        /// WinHTTP has no such option for an open WebSocket (error 12018). Opening it had its own limits, and the relay ends a
        /// connection that is silent, so a receive doesn't wait for ever while the relay is there
        fn patience(&self, _: Option<Duration>) -> IoResult<()> {
            Ok(())
        }

        /// says goodbye. The relay ends its side then, which ends a receive that waits; the handle is closed when nobody uses it
        fn close(&self) {
            if !self.closed.swap(true, Ordering::Relaxed) {
                unsafe { WinHttpWebSocketShutdown(self.socket.0, NORMAL_END, null(), 0) };
            }
        }
    }
}

#[cfg(not(windows))]
mod socket {
    use super::*;

    /// the port is a Windows program, on Linux it runs in Proton
    pub struct Socket;

    impl Socket {
        pub fn open(_: &Address) -> IoResult<Socket> {
            Err(Error::other("only the Windows program can play online"))
        }
    }

    impl Carrier for Socket {
        fn send(&self, _: &[u8]) -> IoResult<()> {
            Err(Error::other("closed"))
        }
        fn receive(&self) -> IoResult<Vec<u8>> {
            Err(Error::other("closed"))
        }
        fn patience(&self, _: Option<Duration>) -> IoResult<()> {
            Ok(())
        }
        fn close(&self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relays_address() {
        let one = parse("wss://play.example.com").ok().unwrap();
        assert!(one.secure && one.host == "play.example.com" && one.port == 443 && one.path == crate::wire::PATH);
        let other = parse("ws://127.0.0.1:24874/x").ok().unwrap();
        assert!(!other.secure && other.host == "127.0.0.1" && other.port == 24874 && other.path == "/x");
        for bad in ["example.com", "https://example.com", "wss://", "wss://a b", "wss://me@example.com", "wss://a:b"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}

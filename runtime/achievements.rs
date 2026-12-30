//! Recomp Achievements: tells RecompLauncher what the player did. fix_zakuro.py puts this file beside scripts.rs, which is its
//! parent. cheats/lua/achievements.lua decides when something is done, through game.achievement and the like.
//!
//! The launcher starts the game with RL_SESSION, the name of a pipe (Windows) or a socket (Linux). One JSON object a line goes each way.
//! It keeps, shows and counts the achievements; the game only names events. Which event is which achievement is in the list on the
//! launcher's website, docs/recomplauncher-achievements.json is ours.
//! Written from the documentation of the channel: github.com/elripalda/RecompAchievements, docs/SPEC.md, version 1 (2026-12-29).
//!
//! Without the launcher nothing here runs. RL_ACH_TEST=1 writes the lines to the log instead.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const SESSION: &str = "RL_SESSION";
const TEST: &str = "RL_ACH_TEST";
/// the version of the channel this is written for
const SDK: u32 = 1;
/// how the launcher's catalog calls the port
const GAME: &str = "dbfusions-recomp";
/// lines kept while the launcher can't be reached, as many as its own library keeps
const MOST_KEPT: usize = 4096;
/// how often the launcher is looked for again
const RETRY: Duration = Duration::from_secs(2);
/// how often what the launcher sent is read
const LISTEN: Duration = Duration::from_millis(100);
/// a line of the launcher's, the whole list comes as one
const LONGEST_LINE: usize = 1 << 20;

static FRAME: AtomicU64 = AtomicU64::new(0);
/// this session was said to be Casual already
static CASUAL: AtomicBool = AtomicBool::new(false);

/// where lines go, None without the launcher
fn lines() -> Option<&'static Sender<Value>> {
    static LINES: OnceLock<Option<Sender<Value>>> = OnceLock::new();
    LINES
        .get_or_init(|| {
            let session = std::env::var(SESSION).ok().filter(|session| !session.is_empty());
            if session.is_none() && std::env::var_os(TEST).is_none() {
                return None;
            }
            let (sender, receiver) = channel();
            std::thread::Builder::new()
                .name("achievements".into())
                .spawn(move || match session {
                    Some(session) => talk(&session, &receiver),
                    None => receiver.iter().for_each(|line| log::info!("achievements: {line}")),
                })
                .map_err(|error| log::warn!("no achievements: {error}"))
                .ok()?;
            Some(sender)
        })
        .as_ref()
}

fn send(line: Value) {
    if let Some(lines) = lines() {
        let _ = lines.send(line);
    }
}

/// does anybody want to know about achievements
pub fn wanted() -> bool {
    lines().is_some()
}

/// once a frame while the scripts run, the messages say when something happened
pub fn frame() {
    FRAME.fetch_add(1, Ordering::Relaxed);
}

/// something was done. `earlier`: the save that was just loaded had it already
pub fn event(name: &str, earlier: bool) {
    let mut line = json!({"t": "event", "name": name, "frame": FRAME.load(Ordering::Relaxed)});
    if earlier {
        line["earlier"] = true.into();
    }
    send(line);
}

pub fn save_loaded() {
    send(json!({"t": "save_loaded", "frame": FRAME.load(Ordering::Relaxed)}));
}

/// what is unlocked from now on doesn't count for rankings: "cheats", "save_editor", "save_state". Once a session is enough
pub fn casual(reason: &str) {
    if wanted() && !CASUAL.swap(true, Ordering::Relaxed) {
        send(json!({"t": "casual", "reason": reason}));
    }
}

/// what the player is doing, in a few words
pub fn presence(text: &str) {
    send(json!({"t": "presence", "text": text}));
}

/// lines that only mean something right now aren't kept for a launcher that is away
fn is_kept(line: &Value) -> bool {
    !matches!(line["t"].as_str(), Some("presence" | "list_ok"))
}

/// the connection: opens it, and again when it breaks
fn talk(session: &str, lines: &Receiver<Value>) {
    let mut waiting: VecDeque<Value> = VecDeque::new();
    let mut presence = None;
    let mut told = false;
    loop {
        match Channel::open(session) {
            Ok(mut channel) => {
                log::info!("achievements: connected to RecompLauncher");
                told = false;
                let error = serve(&mut channel, lines, &mut waiting, &mut presence);
                let Some(error) = error else { return };
                log::info!("achievements: the connection ended, {error}");
            }
            Err(error) if !told => {
                told = true;
                log::info!("achievements: RecompLauncher isn't there, {error}");
            }
            Err(_) => {}
        }
        let again = Instant::now() + RETRY;
        while let Some(left) = again.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) {
            match lines.recv_timeout(left) {
                Ok(line) => keep(line, false, &mut waiting, &mut presence),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn keep(line: Value, connected: bool, waiting: &mut VecDeque<Value>, presence: &mut Option<Value>) {
    if line["t"] == "presence" {
        *presence = Some(line.clone());
    }
    if (connected || is_kept(&line)) && waiting.len() < MOST_KEPT {
        waiting.push_back(line);
    }
}

/// one connection till it breaks: why it did, None when the game ends
fn serve(channel: &mut Channel, lines: &Receiver<Value>, waiting: &mut VecDeque<Value>, presence: &mut Option<Value>) -> Option<std::io::Error> {
    let hello = json!({"t": "hello", "sdk": SDK, "console": "", "memory": false, "game": GAME, "version": include_str!("port_version.txt").trim()});
    if let Err(error) = channel.write(&hello) {
        return Some(error);
    }
    // it's told again what the player is doing
    waiting.extend(presence.clone());
    let mut heard = Vec::new();
    loop {
        while let Some(line) = waiting.front() {
            // a line that broke off goes again as a whole
            if let Err(error) = channel.write(line) {
                return Some(error);
            }
            waiting.pop_front();
        }
        match channel.read(&mut heard) {
            Ok(()) => waiting.extend(answers(&mut heard)),
            Err(error) => return Some(error),
        }
        match lines.recv_timeout(LISTEN) {
            Ok(line) => keep(line, true, waiting, presence),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

/// what the lines the launcher sent are answered with; the rest of a line that isn't whole yet stays
fn answers(heard: &mut Vec<u8>) -> Vec<Value> {
    let mut answers = Vec::new();
    while let Some(end) = heard.iter().position(|&byte| byte == b'\n') {
        let line: Vec<u8> = heard.drain(..=end).collect();
        // the list has no rules on the console's memory for us to check, the events are all of it
        if serde_json::from_slice::<Value>(&line).is_ok_and(|line| line["t"] == "list") {
            answers.push(json!({"t": "list_ok", "rules": 0, "boards": 0, "presence": false}));
        }
    }
    if heard.len() > LONGEST_LINE {
        heard.clear();
    }
    answers
}

#[cfg(windows)]
struct Channel(std::fs::File);

#[cfg(windows)]
impl Channel {
    fn open(session: &str) -> std::io::Result<Channel> {
        const PIPES: &str = r"\\.\pipe\";
        let path = if session.starts_with(PIPES) { session.to_owned() } else { format!("{PIPES}{session}") };
        Ok(Channel(std::fs::OpenOptions::new().read(true).write(true).open(path)?))
    }

    /// what has arrived; doesn't wait, as nothing can be written to the pipe while a read waits
    fn read(&mut self, heard: &mut Vec<u8>) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn PeekNamedPipe(pipe: *mut std::ffi::c_void, buffer: *mut u8, size: u32, read: *mut u32, there: *mut u32, left: *mut u32) -> i32;
        }
        let mut there = 0;
        // SAFETY: the pipe is open, and the places that aren't asked for may be null
        if unsafe { PeekNamedPipe(self.0.as_raw_handle(), std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut there, std::ptr::null_mut()) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let before = heard.len();
        heard.resize(before + there as usize, 0);
        self.0.read_exact(&mut heard[before..])
    }
}

#[cfg(unix)]
struct Channel(std::os::unix::net::UnixStream);

#[cfg(unix)]
impl Channel {
    fn open(session: &str) -> std::io::Result<Channel> {
        Ok(Channel(std::os::unix::net::UnixStream::connect(session)?))
    }

    /// what has arrived; doesn't wait
    fn read(&mut self, heard: &mut Vec<u8>) -> std::io::Result<()> {
        self.0.set_nonblocking(true)?;
        let mut some = [0; 4096];
        let result = loop {
            match self.0.read(&mut some) {
                Ok(0) => break Err(std::io::ErrorKind::UnexpectedEof.into()),
                Ok(count) => heard.extend_from_slice(&some[..count]),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => break Err(error),
            }
        };
        self.0.set_nonblocking(false)?;
        result
    }
}

impl Channel {
    fn write(&mut self, line: &Value) -> std::io::Result<()> {
        self.0.write_all(format!("{line}\n").as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_answered_and_the_rest_ignored() {
        let mut heard = b"{\"t\":\"quiet\"}\n{\"t\":\"list\",\"achievements\":[]}\nnot json\n{\"t\":\"li".to_vec();
        let answers = answers(&mut heard);
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0]["t"], "list_ok");
        assert_eq!(heard, b"{\"t\":\"li");
    }

    #[test]
    fn only_what_matters_waits_for_the_launcher() {
        let (mut waiting, mut presence) = (VecDeque::new(), None);
        keep(json!({"t": "presence", "text": "a"}), false, &mut waiting, &mut presence);
        keep(json!({"t": "event", "name": "b"}), false, &mut waiting, &mut presence);
        assert_eq!(waiting.len(), 1);
        assert_eq!(presence.unwrap()["text"], "a");
    }
}

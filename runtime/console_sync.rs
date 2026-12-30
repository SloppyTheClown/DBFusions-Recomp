//! Sends the console build (a .cia in the folder 3ds\ of the release) to the updater program on a 3DS in the local network,
//! which installs it (console_updater/, the protocol is in its README). A newer .cia of that program in the same folder is
//! offered to it first. This side only calls and never listens, so Windows' firewall has nothing to ask. Without a .cia in the
//! folder nothing is sent at all. Before a build is installed the 3DS makes a backup of the game's save and sends it here as well
//! (console_saves.rs); that can also be asked for alone.
//! fix_zakuro.py puts this file into the port's copy of Zakuro; console_updater/sender is a command line program with it.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};

use crate::console_saves;

const PORT: u16 = 5790;
const PROTOCOL: u8 = 2;
/// the first program on the 3DS (1.0): the same messages for the game's build, but it can't replace itself and hangs up on
/// any other number. From 2 on everything up to UPDATER and ANSWER stays as it is, so that the newer side can always bring the
/// older one up to date
const FIRST_PROTOCOL: u8 = 1;
/// the US version's update, the only title the 3DS program takes
const UPDATE_TITLE: u64 = 0x0004_000E_001A_A900;
/// the updater itself (console_updater/app.rsf: UniqueId 0xDBF05), and the largest .cia of it the 3DS takes (app.h)
const UPDATER_TITLE: u64 = 0x0004_0000_0DBF_0500;
const LARGEST_UPDATER: u64 = 16 << 20;
/// what HELLO says after the player did not want a newer updater: nothing is newer than that
const NOT_WANTED: u16 = 0xFFFF;
/// HELLO of the 3DS, and that of the first protocol, without the updater's version at the end
const HELLO_LENGTH: usize = 69;
const FIRST_HELLO_LENGTH: usize = 67;
/// behind it since the updater 1.2.0, a byte of what it can do; this bit: SAVES
const FEATURE_SAVES: u8 = 1;
/// the most a save may have, the game's has 0.05 MB
const LARGEST_SAVE: usize = 16 << 20;
/// pieces: not shorter, on average this much longer, and not longer than the 3DS takes (app.h)
const SHORTEST: usize = 0x8000;
const CUT_BITS: u32 = 16;
const LONGEST: usize = 0x40000;
const MOST: usize = 8192;
const NAME: usize = 64;
/// the longest message the 3DS sends is SAVE_FILE (net.c, saves)
const LONGEST_ANSWER: usize = LONGEST;

const HELLO_PC: u8 = 1;
const HELLO_3DS: u8 = 2;
const AUTH_PC: u8 = 3;
const AUTH_3DS: u8 = 4;
const ASK: u8 = 5;
const KEY: u8 = 6;
const OFFER: u8 = 7;
const NEED: u8 = 8;
const DATA: u8 = 9;
const STATUS: u8 = 10;
const RESULT: u8 = 11;
const UPDATER: u8 = 12;
const ANSWER: u8 = 13;
const SAVES: u8 = 14;
const SAVE_FILE: u8 = 15;
const SAVES_DONE: u8 = 16;

/// how long the 3DS may be silent. Its program up to 1.1.1 says nothing while it makes room for a build (the size of the file, the card's
/// free space, which can take a minute on a large card) and while the system deletes the old update and finishes the new one
const SILENCE: Duration = Duration::from_secs(120);
const SILENCE_INSTALLING: Duration = Duration::from_secs(600);
/// from this version on (1.1.2) it says something every second, whatever it is doing
const SPEAKS_ALWAYS: u16 = 1 << 10 | 1 << 4 | 2;
const SILENCE_SPEAKING: Duration = Duration::from_secs(40);
/// a 3DS that did not answer for this long was closed, so it is asked again when it is back
const GONE: Duration = Duration::from_secs(15);
/// connections in a row that brought nothing further; one that did starts the count again
const TRIES: u32 = 6;
/// The updater replaced itself: its "installed" is lost when it closes its network too soon after it (up to 1.1.2). With everything sent
/// and nothing said for this long it is taken as installed; if it wasn't, the next connection offers it again. (Until 2026-12-26 the bar
/// stood at 100 % for up to ten minutes then, and the player had to press Stop.)
const SILENCE_RESTARTING: Duration = Duration::from_secs(12);

type Sum = [u8; 32];
type Id = [u8; 16];

/// what only the player can do about the first program
const BY_HAND: &str = "DBFusions Updater there is still version 1.0, which can't update itself: copy DBFusions_Updater.cia from the \
    folder 3ds to its SD card and install it with FBI, once.";

/// what the two are doing at the moment
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// the 3DS makes room on its card
    Preparing,
    /// after an interruption: is what arrived before still right
    Checking,
    Sending,
    /// these parts are the same as in the build before, the 3DS takes them from its own copy
    Copying,
    Installing,
    /// the connection ended, the 3DS is looked for again and it goes on from there
    Reconnecting,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Off,
    /// no .cia in the folder
    NoBuild,
    /// the .cia can't be sent, and why
    BadBuild(String),
    Looking(String),
    /// the player has to allow this PC on the 3DS, which shows the same number
    Asking(u16),
    /// connected, and the 3DS doesn't have this build: nothing is sent before the player says so here (ConsoleSync::send)
    /// backs_up: its updater is new enough to make a backup of the save first
    Ready { build: String, size: u64, backs_up: bool },
    /// the 3DS copies its save and sends it
    BackingUp,
    /// that failed, and the 3DS asks whether to install all the same
    AskingWithout,
    /// what was asked for alone is done, and where the backup is
    BackedUp(String),
    Working { step: Step, build: String, done: u64, total: u64 },
    /// the 3DS asks whether to install a newer updater
    Offering(String),
    /// a newer updater is installed and starts again; the game's build follows when it is back
    Restarting(String),
    Installed(String),
    UpToDate(String),
    /// the 3DS has the build, but its program is the first one, which can't replace itself
    OldUpdater(String),
    /// the 3DS said no, asking again changes nothing
    Refused(String),
    Failed(String),
}

impl Status {
    pub fn text(&self) -> String {
        match self {
            Self::Off => "Off.".into(),
            Self::NoBuild => "There is no console build (.cia) in the folder 3ds.".into(),
            Self::BadBuild(why) => format!("The console build can't be sent: {why}"),
            Self::Looking(build) if build.is_empty() => "Looking for the 3DS. Open DBFusions Updater there.".into(),
            Self::Looking(build) => format!("{build} is ready. Open DBFusions Updater on the 3DS."),
            Self::Asking(code) => format!("Press A on the 3DS if it shows the number {code:04}."),
            Self::Ready { build, size, backs_up } => {
                let save = if *backs_up { "The save on the 3DS is backed up first." } else { "The updater on the 3DS is too old to back up the save first." };
                format!("Connected. {build} is not on the 3DS yet. Install it now? It is {}, but only what changed is sent. {save}", amount(*size, *size))
            }
            Self::BackingUp => "The 3DS backs up its save.".into(),
            Self::AskingWithout => "The 3DS could not back up its save. It asks whether to install without a backup.".into(),
            Self::BackedUp(place) => place.clone(),
            Self::Working { step, build, done, total } => {
                let far = progress_text(*done, *total);
                match step {
                    Step::Preparing => format!("The 3DS makes room for {build}"),
                    Step::Checking => format!("The 3DS checks what it has of {build}: {far}"),
                    Step::Sending => format!("Sending {build} to the 3DS: {far}"),
                    Step::Copying => format!("The 3DS copies parts of {build} it has already: {far}"),
                    Step::Installing => format!("The 3DS installs {build}: {far}"),
                    Step::Reconnecting => format!("The connection to the 3DS ended at {far}, connecting again. It goes on from there."),
                }
            }
            Self::Offering(build) => format!("Answer on the 3DS whether to install {build}."),
            Self::Restarting(build) => format!("{build} is installed on the 3DS, which starts it again."),
            Self::Installed(build) => format!("{build} is installed on the 3DS."),
            Self::UpToDate(build) => format!("The 3DS has {build} already."),
            Self::OldUpdater(build) => format!("The 3DS has {build}. {BY_HAND}"),
            Self::Refused(why) | Self::Failed(why) => format!("The 3DS was not updated: {why}"),
        }
    }
}

/// "3 of 87 MB", or KB for the updater itself, which is smaller than a MB
fn amount(done: u64, total: u64) -> String {
    let (shift, unit) = if total >> 20 > 0 { (20, "MB") } else { (10, "KB") };
    if done == total {
        format!("{} {unit}", total >> shift)
    } else {
        format!("{} of {} {unit}", done >> shift, total >> shift)
    }
}

/// how far it is, in the same words and numbers as on the 3DS (console_updater/source/main.c): one side said "3 %" and the other "3 of 87 MB",
/// which looked like two different things (user, 2026-12-26)
pub fn progress_text(done: u64, total: u64) -> String {
    // without a size yet, as at the start of an install
    if total <= 1 {
        return "0 %".into();
    }
    format!("{} %, {}", done * 100 / total, amount(done, total))
}

/// where the backups of the 3DS's save go, and how many are kept there and on the 3DS
#[derive(Clone)]
pub struct Backups {
    pub folder: PathBuf,
    pub keep: u32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Purpose {
    Install,
    /// only a backup of the save
    BackUp,
}

/// the thread that looks for a 3DS; it ends when this is dropped
pub struct ConsoleSync {
    /// what became of the save before an install
    backup: Arc<Mutex<Option<String>>>,
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    /// the player wants the build that Status::Ready names
    wanted: Arc<AtomicBool>,
}

impl ConsoleSync {
    /// builds: the folder with the .cia. pairs: the file with the keys of the 3DS systems that know this PC.
    /// address: where to look besides the local network, may be empty
    pub fn start(builds: PathBuf, pairs: PathBuf, address: String, backups: Backups, purpose: Purpose) -> Self {
        let backup = Arc::new(Mutex::new(None));
        let backup_of = backup.clone();
        let (status, stop, wanted) = (Arc::new(Mutex::new(Status::Off)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (status_of, stop_of, wanted_of) = (status.clone(), stop.clone(), wanted.clone());
        let worker = Worker { builds, pairs, address, status: status_of, stop: stop_of, wanted: wanted_of, build: None, updater: None, finished: HashMap::new(), last: Mutex::default(), backups, purpose, backup: backup_of };
        std::thread::spawn(move || worker.run());
        Self { status, stop, wanted, backup }
    }

    /// the answer to Status::Ready; also counts when it is given before
    pub fn send(&self) {
        self.wanted.store(true, Ordering::Relaxed);
    }

    /// where the save's backup is, or why there is none; None while nothing was backed up
    pub fn backup(&self) -> Option<String> {
        self.backup.lock().ok().and_then(|backup| backup.clone())
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|status| status.clone()).unwrap_or_default()
    }
}

impl Drop for ConsoleSync {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Piece {
    at: u64,
    length: u32,
    sum: Sum,
}

struct Build {
    path: PathBuf,
    made: SystemTime,
    size: u64,
    name: String,
    /// filled when a 3DS is there: reading the whole file takes a moment
    pieces: Vec<Piece>,
    id: Sum,
}

/// a newer version of the program on the 3DS
#[derive(Clone)]
struct Updater {
    path: PathBuf,
    made: SystemTime,
    size: u64,
    version: u16,
    name: String,
}

/// the files a finished session was about: when either changes, the 3DS is asked again
type Files = [Option<(PathBuf, SystemTime, u64)>; 2];

struct Finished {
    build: Files,
    seen: Instant,
    tries: u32,
    done: bool,
}

struct Worker {
    builds: PathBuf,
    pairs: PathBuf,
    address: String,
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    wanted: Arc<AtomicBool>,
    build: Option<Build>,
    updater: Option<Updater>,
    finished: HashMap<Id, Finished>,
    last: Mutex<Last>,
    backups: Backups,
    purpose: Purpose,
    backup: Arc<Mutex<Option<String>>>,
}

/// how far this and the sessions before it came
#[derive(Default)]
struct Last {
    step: Option<Step>,
    done: u64,
    total: u64,
    /// this session brought it further than it was
    further: bool,
}

enum End {
    /// the 3DS doesn't have the build and the player wasn't asked yet; whether it makes a backup first
    Ask(bool),
    /// the backup that was asked for alone
    BackedUp(String),
    Installed,
    /// the updater replaced itself
    Restarting,
    UpToDate,
    /// installed or there already, by the first program
    OldUpdater,
    Refused(String),
    /// the 3DS said so
    Failed(String),
    /// the connection ended, or something else on the way there
    Lost(String),
}

impl Worker {
    fn tell(&self, status: Status) {
        if let Ok(mut now) = self.status.lock() {
            if *now != status {
                // of a long step only its beginning
                let sends = |step: &Step| matches!(step, Step::Sending | Step::Copying); // they take turns
                let same = matches!((&*now, &status), (Status::Working { step: old, .. }, Status::Working { step: new, .. })
                    if old == new || (sends(old) && sends(new)));
                if !same {
                    log::info!("3DS: {}", status.text());
                }
                *now = status;
            }
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn pause(&self, time: Duration) {
        let end = Instant::now() + time;
        while !self.stopped() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn run(mut self) {
        while !self.stopped() {
            let backs_up = self.purpose == Purpose::BackUp;
            if let (Err(status), false) = (self.find_build(), backs_up) {
                self.tell(status);
                self.pause(Duration::from_secs(5));
                continue;
            }
            // the game's build is what is named; with only the updater's .cia in the folder, that
            let updater = self.updater.as_ref().map(|updater| updater.name.clone());
            let named = self.build.as_ref().map(|build| build.name.clone()).or(updater.clone());
            // for a backup alone nothing is sent, so nothing is named
            let Some(name) = named.or_else(|| backs_up.then(String::new)) else { continue };
            let name = if backs_up { String::new() } else { name };
            let key: Files = [
                self.build.as_ref().map(|build| (build.path.clone(), build.made, build.size)),
                self.updater.as_ref().map(|updater| (updater.path.clone(), updater.made, updater.size)),
            ];
            let answers = self.look();
            self.finished.retain(|_, finished| finished.build == key && finished.seen.elapsed() < GONE);
            for (_, id) in &answers {
                if let Some(finished) = self.finished.get_mut(id) {
                    finished.seen = Instant::now();
                }
            }
            let open = |id: &Id| self.finished.get(id).is_none_or(|finished| !finished.done && finished.tries < TRIES);
            let Some(&(address, id)) = answers.iter().find(|(_, id)| open(id)) else {
                // one that was interrupted keeps its bar until the 3DS is back
                let interrupted = self.status.lock().is_ok_and(|status| matches!(*status, Status::Working { .. }));
                if self.finished.is_empty() && !interrupted {
                    self.tell(Status::Looking(name));
                }
                self.pause(Duration::from_secs(2));
                continue;
            };
            if let Err(why) = if backs_up { Ok(()) } else { self.prepare_build() } {
                self.tell(Status::BadBuild(why));
                self.pause(Duration::from_secs(5));
                continue;
            }
            if let Ok(mut last) = self.last.lock() {
                last.further = false;
            }
            let begun = Instant::now();
            let end = self.session(address, PROTOCOL).unwrap_or_else(End::Lost);
            if let End::Ask(backs_up) = end {
                // the connection is closed meanwhile: the 3DS hangs up after 45 s without a word
                self.tell(Status::Ready { build: name, size: self.build.as_ref().map_or(0, |build| build.size), backs_up });
                while !self.stopped() && !self.wanted.load(Ordering::Relaxed) {
                    self.pause(Duration::from_millis(100));
                }
                continue;
            }
            let (further, done, total) = self.last.lock().map_or((false, 0, 0), |last| (last.further, last.done, last.total));
            let entry = self.finished.entry(id).or_insert(Finished { build: key, seen: Instant::now(), tries: 0, done: false });
            entry.seen = Instant::now();
            entry.tries = if further { 1 } else { entry.tries + 1 };
            // after its own update the 3DS program comes back for the game's build
            entry.done = !matches!(end, End::Failed(_) | End::Lost(_) | End::Restarting);
            if let End::Failed(why) | End::Lost(why) = &end {
                log::info!("3DS: {why}, after {} s, try {} of {TRIES}", begun.elapsed().as_secs(), entry.tries);
                // what the 3DS says itself is for the player to read, but for a piece it wants again
                if entry.tries < TRIES && (matches!(end, End::Lost(_)) || why.contains("trying again")) {
                    let status = self.status.lock().map(|status| status.clone()).unwrap_or_default();
                    if let Status::Working { build, .. } = status {
                        self.tell(Status::Working { step: Step::Reconnecting, build, done, total });
                    }
                    self.pause(Duration::from_secs(2));
                    continue;
                }
            } else if let Ok(mut last) = self.last.lock() {
                *last = Last::default();
            }
            self.tell(match end {
                End::Ask(_) => continue,
                End::BackedUp(place) => Status::BackedUp(place),
                End::Installed => Status::Installed(name),
                End::Restarting => Status::Restarting(updater.unwrap_or_default()),
                End::UpToDate => Status::UpToDate(name),
                End::OldUpdater => Status::OldUpdater(name),
                End::Refused(why) => Status::Refused(why),
                End::Failed(why) | End::Lost(why) => Status::Failed(why),
            });
            self.pause(Duration::from_secs(3));
        }
    }

    /// the newest .cia of each kind in the folder
    fn find_build(&mut self) -> Result<(), Status> {
        let found = scan(&self.builds);
        if found.game.is_none() && found.updater.is_none() {
            (self.build, self.updater) = (None, None);
            return Err(found.wrong.map_or(Status::NoBuild, Status::BadBuild));
        }
        self.updater = found.updater;
        let Some((made, size, path)) = found.game else {
            self.build = None;
            return Ok(());
        };
        if self.build.as_ref().is_some_and(|build| build.path == path && build.made == made && build.size == size) {
            return Ok(());
        }
        let name = build_name(&path);
        self.build = Some(Build { path, made, size, name, pieces: Vec::new(), id: [0; 32] });
        Ok(())
    }

    /// cuts the game's build into its pieces, before the 3DS is called: it hangs up when it has to wait
    fn prepare_build(&mut self) -> Result<(), String> {
        let Some(build) = &mut self.build else { return Ok(()) };
        if !build.pieces.is_empty() {
            return Ok(());
        }
        let mut file = std::fs::File::open(&build.path).map_err(|error| error.to_string())?;
        build.pieces = cut(&mut file).map_err(|error| error.to_string())?;
        if build.pieces.len() > MOST || build.pieces.iter().map(|piece| u64::from(piece.length)).sum::<u64>() != build.size {
            build.pieces.clear();
            return Err("it is too large, or it is being written just now".into());
        }
        build.id = Sha256::digest(list(&build.pieces)).into();
        Ok(())
    }

    /// asks the network who is there. The answers come to the port the question left from, which a firewall lets in
    fn look(&self) -> Vec<(Ipv4Addr, Id)> {
        let mut known: Vec<Ipv4Addr> = read_pairs(&self.pairs).1.iter().filter_map(|pair| pair.address).collect();
        known.extend(self.address.trim().parse::<Ipv4Addr>());
        let only_here = !known.is_empty() && known.iter().all(Ipv4Addr::is_loopback); // tests with an emulator
        let mut sockets = Vec::new();
        for own in if only_here { vec![Ipv4Addr::LOCALHOST] } else { own_addresses() } {
            let Ok(socket) = UdpSocket::bind((own, 0)) else { continue };
            let _ = socket.set_broadcast(true);
            let _ = socket.set_nonblocking(true);
            let question = [b'D', b'B', b'F', b'U', b'?', PROTOCOL];
            let [a, b, c, _] = own.octets();
            let everyone = [Ipv4Addr::BROADCAST, Ipv4Addr::new(a, b, c, 255)];
            for to in known.iter().chain(everyone.iter().filter(|_| !only_here)) {
                let _ = socket.send_to(&question, (*to, PORT));
            }
            sockets.push(socket);
        }
        let (mut found, end) = (Vec::new(), Instant::now() + Duration::from_millis(1000));
        while !self.stopped() && Instant::now() < end {
            for socket in &sockets {
                let mut answer = [0; 64];
                while let Ok((length, from)) = socket.recv_from(&mut answer) {
                    if let (22, b"DBFU!", IpAddr::V4(address)) = (length, &answer[..5], from.ip()) {
                        let id: Id = answer[6..22].try_into().unwrap_or_default();
                        if !found.iter().any(|(_, other)| *other == id) {
                            found.push((address, id));
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        found
    }

    fn session(&self, address: Ipv4Addr, protocol: u8) -> Result<End, String> {
        let lost = |error: std::io::Error| format!("the connection ended ({error})");
        let stream = TcpStream::connect_timeout(&SocketAddr::from((address, PORT)), Duration::from_secs(5)).map_err(lost)?;
        stream.set_write_timeout(Some(SILENCE)).map_err(lost)?; // for the short messages, see transfer
        let _ = stream.set_nodelay(true);
        let answers = listen(stream.try_clone().map_err(lost)?);
        // closes the socket at the end, which ends the thread that listens
        let mut line = Line { stream, answers, silence: SILENCE };

        let (own, mut pairs) = read_pairs(&self.pairs);
        let nonce = random();
        let mut hello = vec![protocol, 0];
        hello.extend(own);
        hello.extend(nonce);
        let mut name = computer_name().into_bytes();
        name.resize(32, 0);
        name[31] = 0;
        hello.extend(name);
        line.send(HELLO_PC, &hello)?;
        let answer = line.wait(HELLO_3DS, SILENCE)?;
        // the version first: another version's answer has another length
        let theirs = answer.first().copied().unwrap_or_default();
        if theirs == FIRST_PROTOCOL && protocol != FIRST_PROTOCOL {
            log::info!("3DS: its updater is version 1.0, speaking the first protocol");
            drop(line);
            // it closes this connection 0.2 s after its last word and only then takes the next one
            self.pause(Duration::from_millis(1500));
            let end = self.session(address, FIRST_PROTOCOL)?;
            return Ok(if matches!(end, End::Installed | End::UpToDate) { End::OldUpdater } else { end });
        }
        if theirs < protocol {
            return Err("the 3DS program answered in another form".into());
        }
        if answer.len() < if protocol == FIRST_PROTOCOL { FIRST_HELLO_LENGTH } else { HELLO_LENGTH } {
            return Err("the 3DS program answered in another form".into());
        }
        let (id, their_nonce, known, installed) = (&answer[2..18], &answer[18..34], answer[34] == 1, &answer[35..67]);
        // the version of the updater that is installed there, 0: none
        let their_updater = answer.get(67..69).map_or(0, |version| u16::from_le_bytes([version[0], version[1]]));
        let both = [&nonce[..], their_nonce].concat();
        line.silence = if (SPEAKS_ALWAYS..NOT_WANTED).contains(&their_updater) { SILENCE_SPEAKING } else { SILENCE };

        let old = pairs.iter().position(|pair| pair.id == id);
        let key: Sum = match old {
            Some(old) if known => pairs[old].key,
            // it knows this PC but the file with the key is gone: the 3DS says what to do
            None if known => [0; 32],
            _ => {
                let code = Sha256::new().chain_update(own).chain_update(id).chain_update(&both).finalize();
                self.tell(Status::Asking(u16::from_be_bytes([code[0], code[1]]) % 10000));
                loop {
                    match line.next(line.silence)? {
                        (KEY, key) => break key.try_into().map_err(|_| "the 3DS sent a wrong key")?,
                        (RESULT, words) => return Ok(end_of(&words)),
                        (ASK | STATUS, _) => {}
                        _ => return Err("the 3DS answered something unexpected".into()),
                    }
                }
            }
        };
        line.send(AUTH_PC, &hmac(&key, &[b"pc", &both]))?;
        match line.next(line.silence)? {
            (AUTH_3DS, proof) if proof == hmac(&key, &[b"3ds", &both]) => {}
            (RESULT, words) => return Ok(end_of(&words)),
            _ => return Err("the 3DS could not prove who it is".into()),
        }
        if old.is_none_or(|old| pairs[old].key != key || pairs[old].address != Some(address)) {
            pairs.retain(|pair| pair.id != id);
            pairs.insert(0, Pair { id: id.try_into().unwrap_or_default(), key, address: Some(address) });
            write_pairs(&self.pairs, &own, &pairs).map_err(|error| format!("{} couldn't be written: {error}", self.pairs.display()))?;
        }

        if let Some(updater) = self.updater.clone().filter(|updater| their_updater != 0 && updater.version > their_updater) {
            if let Some(end) = self.offer_updater(&mut line, &key, &both, &updater)? {
                return Ok(end);
            }
        }

        if theirs > PROTOCOL {
            return Ok(End::Refused("DBFusions Updater on the 3DS is newer than this port. Update the port".into()));
        }

        let can_save = answer.get(69).is_some_and(|features| features & FEATURE_SAVES != 0);
        if self.purpose == Purpose::BackUp {
            if !can_save {
                return Ok(End::Refused("its DBFusions Updater is too old to back up the save, version 1.2.0 or newer is needed there".into()));
            }
            return Ok(match self.back_up(&line, &key, &both, id, false)? {
                Ok(place) => End::BackedUp(place),
                Err(end) => end,
            });
        }

        let Some(build) = &self.build else {
            if protocol == FIRST_PROTOCOL {
                return Ok(End::Refused(BY_HAND.into()));
            }
            let newest = their_updater != NOT_WANTED && self.updater.as_ref().is_some_and(|updater| their_updater >= updater.version);
            return Ok(if newest { End::UpToDate } else { End::Refused("there is no game build in the folder 3ds".into()) });
        };
        if installed != build.id && !self.wanted.load(Ordering::Relaxed) {
            return Ok(End::Ask(can_save));
        }
        if installed != build.id && can_save {
            match self.back_up(&line, &key, &both, id, true)? {
                Ok(place) => {
                    if let Ok(mut backup) = self.backup.lock() {
                        *backup = Some(place);
                    }
                }
                Err(end) => return Ok(end),
            }
        }
        let unreadable = |error: std::io::Error| format!("the console build couldn't be read: {error}");
        let mut file = std::fs::File::open(&build.path).map_err(unreadable)?;
        let mut name = build.name.clone().into_bytes();
        name.resize(NAME, 0);
        let count = build.pieces.len() as u32;
        let offer = [name, build.size.to_le_bytes().to_vec(), count.to_le_bytes().to_vec(), list(&build.pieces)].concat();
        line.send(OFFER, &[hmac(&key, &[b"offer", &both, &offer]).to_vec(), offer].concat())?;
        if installed == build.id {
            return Ok(end_of(&line.wait(RESULT, line.silence)?));
        }

        let checks = |_: u64| Step::Checking;
        let needed = loop {
            match line.next(line.silence)? {
                (NEED, needed) if needed.len() == build.pieces.len().div_ceil(8) => break needed,
                (RESULT, words) => return Ok(end_of(&words)),
                (STATUS, words) => self.progress(&build.name, &words, &checks, false),
                _ => return Err("the 3DS answered something unexpected".into()),
            }
        };
        let is_needed = |number: usize| needed[number / 8] >> (number % 8) & 1 == 1;
        let to_send: Vec<(usize, &Piece)> = build.pieces.iter().enumerate().filter(|(number, _)| is_needed(*number)).collect();
        let megabytes = to_send.iter().map(|(_, piece)| u64::from(piece.length)).sum::<u64>() >> 20;
        log::info!("3DS: {} of {} pieces are sent, {megabytes} MB", to_send.len(), build.pieces.len());
        // what the 3DS does at a place of the build: it goes through the pieces in their order
        let step_at = |done: u64| {
            let number = build.pieces.partition_point(|piece| piece.at <= done).saturating_sub(1);
            if is_needed(number) { Step::Sending } else { Step::Copying }
        };
        let messages = to_send.into_iter().map(|(number, piece)| {
            let mut data = vec![0; 4 + piece.length as usize];
            data[..4].copy_from_slice(&(number as u32).to_le_bytes());
            file.seek(SeekFrom::Start(piece.at)).and_then(|_| file.read_exact(&mut data[4..])).map_err(unreadable)?;
            if Sha256::digest(&data[4..])[..] != piece.sum {
                return Err("the console build changed while it was sent".into());
            }
            Ok(data)
        });
        self.transfer(&line, &build.name, messages, &step_at, false)
    }

    /// Sends the pieces and follows what the 3DS says until it is done. The two have a thread each: the 3DS takes no piece while it copies
    /// others from its card, for minutes sometimes, and says all the while how far it is. (Until 2026-12-26 both were one: a piece that wasn't
    /// taken within 25 s ended the connection, and nothing was shown until then.)
    fn transfer(&self, line: &Line, build: &str, messages: impl Iterator<Item = Result<Vec<u8>, String>> + Send, step_at: &dyn Fn(u64) -> Step, restarts: bool) -> Result<End, String> {
        line.stream.set_write_timeout(None).map_err(|error| error.to_string())?;
        let (failed, failures) = channel();
        std::thread::scope(|scope| {
            let mut stream = &line.stream;
            scope.spawn(move || {
                for data in messages {
                    let sent = data.and_then(|data| stream.write_all(&message(DATA, &data)).map_err(|error| format!("the connection ended ({error})")));
                    if let Err(error) = sent {
                        let _ = failed.send(error);
                        return;
                    }
                }
            });
            let end = self.follow(line, build, step_at, &failures, restarts);
            if !matches!(end, Ok(End::Installed)) {
                // a piece may still wait to be taken, and the scope for its thread
                let _ = line.stream.shutdown(std::net::Shutdown::Both);
            }
            end
        })
    }

    /// restarts: this is the updater itself, which ends after it was installed (SILENCE_RESTARTING)
    fn follow(&self, line: &Line, build: &str, step_at: &dyn Fn(u64) -> Step, failures: &Receiver<String>, restarts: bool) -> Result<End, String> {
        const LOOK: Duration = Duration::from_millis(250);
        let (mut heard, mut silence, mut failure) = (Instant::now(), line.silence, None);
        let mut installs = false; // everything arrived there
        loop {
            match line.answers.recv_timeout(LOOK) {
                Ok(Err(_)) if restarts && installs => return Ok(End::Installed),
                Ok(message) => match message? {
                    (STATUS, words) => {
                        if words.first() == Some(&3) && line.silence == SILENCE {
                            silence = SILENCE_INSTALLING;
                        }
                        installs |= words.first() == Some(&3);
                        self.progress(build, &words, step_at, true);
                        heard = Instant::now();
                    }
                    (RESULT, words) => return Ok(end_of(&words)),
                    _ => return Err("the 3DS answered something unexpected".into()),
                },
                Err(RecvTimeoutError::Disconnected) => return Err("the connection ended".into()),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.stopped() {
                return Err("the program was closed".into());
            }
            if restarts && installs && heard.elapsed() > SILENCE_RESTARTING {
                return Ok(End::Installed);
            }
            if heard.elapsed() > silence {
                return Err(format!("the 3DS said nothing for {} s", silence.as_secs()));
            }
            if failure.is_none() {
                failure = failures.try_recv().ok().map(|why| (Instant::now(), why));
            }
            // why the 3DS hung up says more than that it did, so its last words get a moment
            if let Some((since, why)) = &failure {
                if since.elapsed() > Duration::from_secs(2) {
                    return Err(why.clone());
                }
            }
        }
    }

    /// Has the 3DS back up its save and keeps what it sends. Gives the words about it for the player, or how the session ended
    fn back_up(&self, line: &Line, key: &Sum, both: &[u8], id: &[u8], for_install: bool) -> Result<Result<String, End>, String> {
        let about = [self.backups.keep.clamp(1, console_saves::MOST_KEPT) as u8, u8::from(for_install)];
        let mut stream = &line.stream;
        stream.write_all(&message(SAVES, &[&hmac(key, &[b"saves", both, &about])[..], &about].concat())).map_err(|error| format!("the connection ended ({error})"))?;
        self.tell(Status::BackingUp);
        let (mut files, mut sum, mut size): (console_saves::Files, _, _) = (Vec::new(), Sha256::new(), 0);
        let (kind, words) = loop {
            if self.stopped() {
                return Err("the program was closed".into());
            }
            match line.next(line.silence)? {
                (SAVE_FILE, part) if part.len() >= NAME => {
                    size += part.len();
                    if size > LARGEST_SAVE {
                        return Err("the save on the 3DS is too large".into());
                    }
                    sum.update(&part);
                    let (name, data) = part.split_at(NAME);
                    let name = text_of(name);
                    match files.last_mut() {
                        Some((last, whole)) if *last == name => whole.extend(data),
                        _ => files.push((name, data.to_vec())),
                    }
                    if files.len() > console_saves::MOST_FILES {
                        return Err("the save on the 3DS has too many files".into());
                    }
                }
                (SAVES_DONE, done) if done.len() > 33 => {
                    if done[1..33] != sum.finalize()[..] {
                        return Err("the save arrived damaged".into());
                    }
                    break (done[0], text_of(&done[33..]));
                }
                (STATUS, words) if words.first() == Some(&1) => self.tell(Status::AskingWithout),
                (STATUS, _) => {}
                (RESULT, words) => return Ok(Err(end_of(&words))),
                _ => return Err("the 3DS answered something unexpected".into()),
            }
        };
        let place = match kind {
            0 => {
                // One folder for each 3DS: the copies of one don't push out those of another. The key is in its name because a 3DS says its
                // number to anyone: another device that uses that number gets a folder of its own
                let folder = self.backups.folder.join(hex(&hmac(key, &[b"folder", id])[..4]));
                match console_saves::store(&folder, &words, &files, self.backups.keep) {
                    Ok(copy) => format!("The save is backed up on the 3DS ({words}) and on this PC: {}", copy.display()),
                    Err(error) => format!("The save is backed up on the 3DS ({words}), but not on this PC: {error}"),
                }
            }
            1 => "The game has no save on the 3DS yet, so there is nothing to back up.".into(),
            2 => return Ok(Err(End::Refused(format!("the save could not be backed up. {words}")))),
            _ => format!("There is NO backup of the save: {words}. It was installed all the same, as chosen on the 3DS."),
        };
        log::info!("3DS: {place}");
        Ok(Ok(place))
    }

    /// asks the 3DS to replace its program with the newer one of the folder. None: it doesn't want it, the session goes on
    fn offer_updater(&self, line: &mut Line, key: &Sum, both: &[u8], updater: &Updater) -> Result<Option<End>, String> {
        let file = std::fs::read(&updater.path).map_err(|error| format!("the new updater couldn't be read: {error}"))?;
        if file.len() as u64 != updater.size {
            return Err("the new updater changed while it was read".into());
        }
        let mut name = updater.name.clone().into_bytes();
        name.resize(NAME, 0);
        let sum: Sum = Sha256::digest(&file).into();
        let about = [updater.version.to_le_bytes().to_vec(), name, (file.len() as u32).to_le_bytes().to_vec(), sum.to_vec()].concat();
        line.send(UPDATER, &[hmac(key, &[b"updater", both, &about]).to_vec(), about].concat())?;
        self.tell(Status::Offering(updater.name.clone()));
        loop {
            match line.next(line.silence)? {
                (ANSWER, answer) if answer == [1] => break,
                (ANSWER, answer) if answer == [0] => return Ok(None),
                (STATUS, _) if !self.stopped() => {}
                (STATUS, _) => return Err("the program was closed".into()),
                (RESULT, words) => return Ok(Some(end_of(&words))),
                _ => return Err("the 3DS answered something unexpected".into()),
            }
        }
        let messages = file.chunks(LONGEST).enumerate().map(|(number, piece)| Ok([&(number as u32).to_le_bytes(), piece].concat()));
        Ok(Some(match self.transfer(line, &updater.name, messages, &|_| Step::Sending, true)? {
            End::Installed => End::Restarting,
            end => end,
        }))
    }

    /// STATUS of the 3DS: 1 it asks the player, 2 it puts the build together, 3 it installs, 4 (since 1.1.2) it makes room
    fn progress(&self, build: &str, words: &[u8], step_at: &dyn Fn(u64) -> Step, counts: bool) {
        let number = |at: usize| words.get(at..at + 8).and_then(|bytes| bytes.try_into().ok()).map_or(0, u64::from_le_bytes);
        let (done, total) = (number(1), number(9));
        let step = match words.first() {
            Some(2) => step_at(done),
            Some(3) => Step::Installing,
            Some(4) => Step::Preparing,
            _ => return,
        };
        if let (true, Ok(mut last)) = (counts && step != Step::Preparing, self.last.lock()) {
            let installs = |step: Option<Step>| step == Some(Step::Installing);
            last.further |= done > last.done || last.total != total || installs(Some(step)) != installs(last.step);
            (last.step, last.done, last.total) = (Some(step), done, total);
        }
        self.tell(Status::Working { step, build: build.to_owned(), done, total });
    }
}

/// a text that ends at its first 0
fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes.split(|byte| *byte == 0).next().unwrap_or_default()).into_owned()
}

fn end_of(words: &[u8]) -> End {
    let text = String::from_utf8_lossy(words.get(1..).unwrap_or_default()).into_owned();
    match words.first() {
        Some(0) => {
            // from the updater 1.3.0 on: how long the parts took there, the ones before say the build's name
            if text.starts_with("SD card") {
                log::info!("3DS: {text}");
            }
            End::Installed
        }
        Some(1) => End::UpToDate,
        Some(2) => End::Refused(text),
        _ => End::Failed(text),
    }
}

// ---- messages

type Message = (u8, Vec<u8>);

struct Line {
    stream: TcpStream,
    answers: Receiver<Result<Message, String>>,
    /// how long nothing may come from this 3DS
    silence: Duration,
}

fn message(kind: u8, content: &[u8]) -> Vec<u8> {
    [&(content.len() as u32).to_le_bytes()[..], &[kind], content].concat()
}

impl Line {
    fn send(&mut self, kind: u8, content: &[u8]) -> Result<(), String> {
        self.stream.write_all(&message(kind, content)).map_err(|error| match self.last_words() {
            Some(words) => words, // why the 3DS hung up says more than that it did
            None => format!("the connection ended ({error})"),
        })
    }

    fn last_words(&self) -> Option<String> {
        while let Ok(Ok((kind, words))) = self.answers.recv_timeout(Duration::from_secs(1)) {
            if kind == RESULT {
                return Some(String::from_utf8_lossy(words.get(1..)?).into_owned());
            }
        }
        None
    }

    fn next(&self, silence: Duration) -> Result<Message, String> {
        self.answers.recv_timeout(silence).map_err(|error| match error {
            RecvTimeoutError::Timeout => "the 3DS does not answer any more".to_owned(),
            RecvTimeoutError::Disconnected => "the connection ended".to_owned(),
        })?
    }

    fn wait(&self, wanted: u8, silence: Duration) -> Result<Vec<u8>, String> {
        match self.next(silence)? {
            (kind, content) if kind == wanted => Ok(content),
            _ => Err("the 3DS answered something unexpected".into()),
        }
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

/// reads on a thread of its own: the 3DS reports while it is being sent to
fn listen(mut stream: TcpStream) -> Receiver<Result<Message, String>> {
    let (sender, answers) = channel();
    std::thread::spawn(move || loop {
        let mut head = [0; 5];
        let message = stream.read_exact(&mut head).map_err(|error| format!("the connection ended ({error})")).and_then(|()| {
            let length = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
            if length > LONGEST_ANSWER {
                return Err("the 3DS answered something unexpected".into());
            }
            let mut content = vec![0; length];
            stream.read_exact(&mut content).map_err(|error| format!("the connection ended ({error})"))?;
            Ok((head[4], content))
        });
        let ended = message.is_err();
        if sender.send(message).is_err() || ended {
            break;
        }
    });
    answers
}

// ---- the build

/// the title a .cia installs, and its version
fn cia_title(path: &Path) -> std::io::Result<(u64, u16)> {
    let mut file = std::fs::File::open(path)?;
    let mut head = [0; 0x20];
    file.read_exact(&mut head)?;
    let number = |at: usize| u64::from(u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]));
    let align = |value: u64| value.next_multiple_of(64);
    if number(0) != 0x2020 {
        return Err(std::io::Error::other("it is not a .cia file"));
    }
    // header, certificates, ticket, title metadata: its signature takes 0x140 bytes, behind it the title id is at 0x4C and
    // the title version at 0x9C (3dbrew, Title metadata)
    let metadata = align(align(align(number(0)) + number(8)) + number(12));
    let mut title = [0; 8];
    file.seek(SeekFrom::Start(metadata + 0x140 + 0x4C))?;
    file.read_exact(&mut title)?;
    let mut version = [0; 2];
    file.seek(SeekFrom::Start(metadata + 0x140 + 0x9C))?;
    file.read_exact(&mut version)?;
    Ok((u64::from_be_bytes(title), u16::from_be_bytes(version)))
}

/// a title version as the updater's is made (console_updater/build.py): major, minor, micro in 6, 6 and 4 bits
fn version_text(version: u16) -> String {
    format!("{}.{}.{}", version >> 10, version >> 4 & 63, version & 15)
}

/// the file's name as the 3DS shows it
fn build_name(path: &Path) -> String {
    let mut name = path.file_stem().unwrap_or_default().to_string_lossy().replace('_', " ");
    name.retain(|letter| (' '..='~').contains(&letter)); // the 3DS program has no other letters
    name.truncate(NAME - 1);
    name
}

struct Scan {
    game: Option<(SystemTime, u64, PathBuf)>,
    updater: Option<Updater>,
    /// why there is a .cia but neither of the two
    wrong: Option<String>,
}

fn scan(folder: &Path) -> Scan {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let (path, about) = (entry.path(), entry.metadata().ok()?);
            let is_cia = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("cia"));
            (is_cia && about.is_file()).then_some((about.modified().ok()?, about.len(), path))
        })
        .collect();
    files.sort();
    let mut found = Scan { game: None, updater: None, wrong: None };
    // the newest first
    for (made, size, path) in files.into_iter().rev() {
        let why = match cia_title(&path) {
            Ok((UPDATE_TITLE, _)) => {
                found.game.get_or_insert((made, size, path));
                continue;
            }
            Ok((UPDATER_TITLE, version)) if size <= LARGEST_UPDATER => {
                let name = format!("DBFusions Updater {}", version_text(version));
                found.updater.get_or_insert(Updater { path, made, size, version, name });
                continue;
            }
            Ok(_) => format!("{} is not the American game's update.", path.display()),
            Err(error) => error.to_string(),
        };
        found.wrong.get_or_insert(why);
    }
    found
}

/// for the port's window: the game build that would be sent and the updater's version, as far as the folder has them
#[allow(dead_code)] // the command line sender has no window
pub fn ready(folder: &Path) -> (Option<String>, Option<String>) {
    let found = scan(folder);
    (found.game.map(|(_, _, path)| build_name(&path)), found.updater.map(|updater| version_text(updater.version)))
}

/// cuts the file where the last bytes say so and not at fixed places: after an insertion the cuts are the same again
fn cut(file: &mut std::fs::File) -> std::io::Result<Vec<Piece>> {
    let mix: Vec<u64> = (0..=255u8).map(|byte| u64::from_le_bytes(Sha256::digest([byte])[..8].try_into().unwrap_or_default())).collect();
    file.seek(SeekFrom::Start(0))?;
    let (mut pieces, mut rest, mut at, mut ended) = (Vec::new(), Vec::new(), 0, false);
    while !ended || !rest.is_empty() {
        while !ended && rest.len() < 16 * LONGEST {
            ended = Read::take(&mut *file, 16 * LONGEST as u64).read_to_end(&mut rest)? == 0;
        }
        let mut start = 0;
        while rest.len() - start >= LONGEST || (ended && start < rest.len()) {
            let window = &rest[start..rest.len().min(start + LONGEST)];
            let mut sum = 0u64;
            let length = window.iter().enumerate().position(|(number, byte)| {
                sum = (sum << 1).wrapping_add(mix[*byte as usize]);
                number + 1 >= SHORTEST && sum >> (64 - CUT_BITS) == 0
            });
            let length = length.map_or(window.len(), |last| last + 1);
            pieces.push(Piece { at, length: length as u32, sum: Sha256::digest(&window[..length]).into() });
            at += length as u64;
            start += length;
        }
        rest.drain(..start);
    }
    Ok(pieces)
}

fn list(pieces: &[Piece]) -> Vec<u8> {
    pieces.iter().flat_map(|piece| piece.length.to_le_bytes().into_iter().chain(piece.sum)).collect()
}

// ---- keys

struct Pair {
    id: Id,
    key: Sum,
    address: Option<Ipv4Addr>,
}

fn hmac(key: &Sum, parts: &[&[u8]]) -> Sum {
    let pad = |byte: u8| -> Vec<u8> { (0..64).map(|i| key.get(i).unwrap_or(&0) ^ byte).collect() };
    let inner = parts.iter().fold(Sha256::new().chain_update(pad(0x36)), |sum, part| sum.chain_update(part)).finalize();
    Sha256::new().chain_update(pad(0x5C)).chain_update(inner).finalize().into()
}

/// the standard library has no random numbers, but its hash maps start from the system's
fn random() -> Id {
    use std::hash::{BuildHasher, RandomState};
    let mut sum = Sha256::new();
    for round in 0..4u32 {
        sum.update(RandomState::new().hash_one((round, SystemTime::now())).to_le_bytes());
    }
    sum.finalize()[..16].try_into().unwrap_or_default()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let bytes: Option<Vec<u8>> = (0..text.len() / 2).map(|i| u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()).collect();
    bytes?.try_into().ok()
}

/// this PC's own id, made the first time, and the 3DS systems that allowed it
fn read_pairs(path: &Path) -> (Id, Vec<Pair>) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines = text.lines();
    if let Some(own) = lines.next().and_then(|line| from_hex(line.trim().strip_prefix("pc ")?)) {
        let pairs = lines.filter_map(|line| {
            let mut words = line.split_whitespace();
            Some(Pair { id: from_hex(words.next()?)?, key: from_hex(words.next()?)?, address: words.next().and_then(|word| word.parse().ok()) })
        });
        return (own, pairs.collect());
    }
    let own = random();
    if let Err(error) = write_pairs(path, &own, &[]) {
        log::warn!("3DS: {} couldn't be written: {error}", path.display());
    }
    (own, Vec::new())
}

fn write_pairs(path: &Path, own: &Id, pairs: &[Pair]) -> std::io::Result<()> {
    let mut text = format!("pc {}\n", hex(own));
    for pair in pairs {
        text += &format!("{} {} {}\n", hex(&pair.id), hex(&pair.key), pair.address.map_or("-".into(), |address| address.to_string()));
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(new, path)
}

fn computer_name() -> String {
    let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "PC".into());
    name.chars().filter(|letter| (' '..='~').contains(letter)).take(31).collect()
}

/// this PC's addresses in its networks. A broadcast leaves only through the network its socket belongs to
fn own_addresses() -> Vec<Ipv4Addr> {
    let mut found: Vec<Ipv4Addr> = (computer_name().as_str(), 0)
        .to_socket_addrs()
        .into_iter()
        .flatten()
        .filter_map(|address| match address.ip() {
            IpAddr::V4(address) if !address.is_loopback() => Some(address),
            _ => None,
        })
        .collect();
    // the one the way out goes through; connecting a UDP socket sends nothing (192.0.2.1 is an address for examples)
    let way_out = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|socket| socket.connect(("192.0.2.1", 9)).and_then(|()| socket.local_addr()));
    if let Ok(SocketAddr::V4(address)) = way_out {
        found.push(*address.ip());
    }
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("dbf_console_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn hmac_is_the_one_of_rfc_4231() {
        let mut key = [0; 32]; // test case 2, a shorter key is filled with zeros
        key[..4].copy_from_slice(b"Jefe");
        assert_eq!(hex(&hmac(&key, &[b"what do ya want ", b"for nothing?"])), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn an_insertion_changes_only_the_pieces_around_it() {
        let folder = folder("cut");
        let mut state = 1u64;
        let mut data: Vec<u8> = (0..6_000_000)
            .map(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (state >> 56) as u8
            })
            .collect();
        let path = folder.join("a");
        let pieces = |data: &[u8]| {
            std::fs::write(&path, data).unwrap();
            cut(&mut std::fs::File::open(&path).unwrap()).unwrap()
        };
        let old = pieces(&data);
        assert_eq!(old.iter().map(|piece| piece.length as usize).sum::<usize>(), data.len());
        assert!(old.iter().all(|piece| piece.length as usize <= LONGEST) && old.len() > 30);
        data.splice(3_000_000..3_000_000, [7; 1000]);
        let new = pieces(&data);
        let fresh = new.iter().filter(|piece| !old.iter().any(|other| other.sum == piece.sum)).count();
        assert!((1..=3).contains(&fresh), "{fresh} of {} pieces are new", new.len());
        assert!(pieces(&[]).is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn pairs_come_back_as_written() {
        let folder = folder("pairs");
        let path = folder.join("sub/pairs.txt");
        let (own, none) = read_pairs(&path);
        assert!(none.is_empty() && own != [0; 16]);
        let pair = |byte: u8, address| Pair { id: [byte; 16], key: [byte + 1; 32], address };
        write_pairs(&path, &own, &[pair(3, Some(Ipv4Addr::new(192, 168, 0, 7))), pair(9, None)]).unwrap();
        let (same, pairs) = read_pairs(&path);
        assert_eq!((same, pairs.len(), pairs[0].key, pairs[0].address, pairs[1].address), (own, 2, [4; 32], Some(Ipv4Addr::new(192, 168, 0, 7)), None));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// the start of a .cia as far as cia_title reads it, without certificates and ticket
    fn made_cia(title: u64, version: u16) -> Vec<u8> {
        let mut cia = vec![0; 0x3000];
        cia[..4].copy_from_slice(&0x2020u32.to_le_bytes());
        cia[0x2040 + 0x18C..0x2040 + 0x194].copy_from_slice(&title.to_be_bytes());
        cia[0x2040 + 0x1DC..0x2040 + 0x1DE].copy_from_slice(&version.to_be_bytes());
        cia
    }

    fn worker(folder: &Path) -> Worker {
        Worker {
            builds: folder.into(),
            pairs: folder.join("pairs"),
            address: String::new(),
            status: Arc::default(),
            stop: Arc::default(),
            wanted: Arc::default(),
            build: None,
            updater: None,
            finished: HashMap::new(),
            last: Mutex::default(),
            backups: Backups { folder: folder.join("saves"), keep: 10 },
            purpose: Purpose::Install,
            backup: Arc::default(),
        }
    }

    /// a 3DS copies what it has for a long time and takes nothing meanwhile: the bar goes on and so does the connection
    #[test]
    fn a_piece_may_wait_while_the_3ds_works() {
        let folder = folder("transfer");
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        const PIECES: usize = 40;
        let console = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let status = |phase: u8, done: u64| message(STATUS, &[&[phase][..], &done.to_le_bytes(), &100u64.to_le_bytes()].concat());
            for done in 1..=20 {
                stream.write_all(&status(2, done)).unwrap();
                std::thread::sleep(Duration::from_millis(50));
            }
            let mut all = vec![0; PIECES * (5 + LONGEST)];
            stream.read_exact(&mut all).unwrap();
            stream.write_all(&status(3, 50)).unwrap();
            stream.write_all(&message(RESULT, b"\0done")).unwrap();
        });
        let stream = TcpStream::connect(address).unwrap();
        let answers = listen(stream.try_clone().unwrap());
        let line = Line { stream, answers, silence: SILENCE };
        let worker = worker(&folder);
        let seen = Mutex::new(Vec::new());
        let step_at = |done: u64| {
            seen.lock().unwrap().push(done);
            Step::Copying
        };
        let end = worker.transfer(&line, "a build", (0..PIECES).map(|_| Ok(vec![0; LONGEST])), &step_at, false).unwrap();
        assert!(matches!(end, End::Installed));
        console.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), (1..=20).collect::<Vec<u64>>());
        assert!(worker.last.lock().unwrap().further);
        assert_eq!(*worker.status.lock().unwrap(), Status::Working { step: Step::Installing, build: "a build".into(), done: 50, total: 100 });
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// a save in three messages, one file of them in two, then one that arrives damaged, and a 3DS that has none
    #[test]
    fn the_save_of_a_3ds_is_kept() {
        let folder = folder("saves");
        let part = |name: &str, data: &[u8]| [&[name.as_bytes(), &[0; NAME][name.len()..]].concat(), data].concat();
        let parts = [part("game.jprm", b"first "), part("game.jprm", b"second"), part("system.jprm", b"x")];
        let run = |parts: &[Vec<u8>], kind: u8, words: &str, damaged: bool| {
            let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let address = listener.local_addr().unwrap();
            let sum: Sum = Sha256::digest(parts.concat()).into();
            let mut done = [&[kind][..], &sum, words.as_bytes(), &[0; 20]].concat();
            done[5] ^= u8::from(damaged);
            let messages: Vec<u8> = parts.iter().flat_map(|part| message(SAVE_FILE, part)).chain(message(SAVES_DONE, &done)).collect();
            let console = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut asked = [0; 5 + 34];
                stream.read_exact(&mut asked).unwrap();
                stream.write_all(&messages).unwrap();
                asked
            });
            let stream = TcpStream::connect(address).unwrap();
            let answers = listen(stream.try_clone().unwrap());
            let line = Line { stream, answers, silence: SILENCE };
            let end = worker(&folder).back_up(&line, &[7; 32], &[1; 32], &[0xAB; 16], true);
            let asked = console.join().unwrap();
            assert_eq!((asked[4], &asked[5..37], &asked[37..]), (SAVES, &hmac(&[7; 32], &[b"saves", &[1; 32], &[10, 1]])[..], &[10, 1][..]));
            end
        };
        let Ok(Ok(place)) = run(&parts, 0, "2026-12-26_18-05-09", false) else { panic!() };
        let own = folder.join("saves").join(hex(&hmac(&[7; 32], &[b"folder", &[0xAB; 16]])[..4]));
        let copy = own.join("2026-12-26_18-05-09");
        assert!(place.contains("on this PC: "), "{place}");
        assert_eq!(std::fs::read(copy.join("game.jprm")).unwrap(), b"first second");
        assert_eq!(std::fs::read(copy.join("system.jprm")).unwrap(), b"x");
        assert!(run(&parts, 0, "2026-12-26_18-05-10", true).is_err());
        assert!(!own.join("2026-12-26_18-05-10").exists());
        assert!(matches!(run(&[], 1, "", false), Ok(Ok(place)) if place.contains("no save")));
        assert!(matches!(run(&[], 2, "why", false), Ok(Err(End::Refused(why))) if why.contains("why")));
        assert!(matches!(run(&[], 3, "why", false), Ok(Ok(place)) if place.contains("NO backup")));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_connection_that_ends_frees_the_waiting_piece() {
        let folder = folder("ended");
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let console = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            std::thread::sleep(Duration::from_millis(500));
            drop(stream);
        });
        let stream = TcpStream::connect(address).unwrap();
        let answers = listen(stream.try_clone().unwrap());
        let line = Line { stream, answers, silence: SILENCE };
        let end = worker(&folder).transfer(&line, "a build", (0..99).map(|_| Ok(vec![0; LONGEST])), &|_| Step::Sending, false);
        assert!(end.is_err());
        console.join().unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// the updater installs itself and is gone without its last word: that is no reason to wait (user, 2026-12-26: stuck at 100 %)
    #[test]
    fn an_updater_that_restarts_may_go_without_a_word() {
        let folder = folder("restarts");
        for closes in [true, false] {
            let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let address = listener.local_addr().unwrap();
            let (done, wait) = channel::<()>();
            let console = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut all = vec![0; 5 + LONGEST];
                stream.read_exact(&mut all).unwrap();
                stream.write_all(&message(STATUS, &[&[3][..], &1u64.to_le_bytes(), &1u64.to_le_bytes()].concat())).unwrap();
                if !closes {
                    let _ = wait.recv(); // silent, and the connection stays as it is
                }
            });
            let stream = TcpStream::connect(address).unwrap();
            let answers = listen(stream.try_clone().unwrap());
            let line = Line { stream, answers, silence: SILENCE };
            let begun = Instant::now();
            let end = worker(&folder).transfer(&line, "updater", (0..1).map(|_| Ok(vec![0; LONGEST])), &|_| Step::Sending, true).unwrap();
            assert!(matches!(end, End::Installed) && begun.elapsed() < SILENCE_RESTARTING * 2);
            let _ = done.send(());
            console.join().unwrap();
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn progress_is_said_as_on_the_3ds() {
        assert_eq!(progress_text(3 << 20, 87 << 20), "3 %, 3 of 87 MB");
        assert_eq!(progress_text(87 << 20, 87 << 20), "100 %, 87 MB");
        assert_eq!(progress_text(50 << 10, 145 << 10), "34 %, 50 of 145 KB");
        assert_eq!(progress_text(0, 1), "0 %");
    }

    #[test]
    fn another_title_is_not_sent() {
        let folder = folder("title");
        std::fs::write(folder.join("game.cia"), made_cia(0x0004_0000_001A_A900, 0)).unwrap();
        assert_eq!(cia_title(&folder.join("game.cia")).unwrap(), (0x0004_0000_001A_A900, 0));
        let mut worker = worker(&folder);
        assert!(matches!(worker.find_build(), Err(Status::BadBuild(_))));
        std::fs::remove_file(folder.join("game.cia")).unwrap();
        assert_eq!(worker.find_build(), Err(Status::NoBuild));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_newest_of_each_kind_is_taken() {
        let folder = folder("kinds");
        let start = SystemTime::now() - Duration::from_secs(1000);
        // by age, the oldest first; the updater's .cia is newer than the game's build and must not be taken for it
        for (age, name, title, version) in [
            (1, "Old_game", UPDATE_TITLE, 0),
            (2, "old_updater", UPDATER_TITLE, 1040),
            (3, "New_game", UPDATE_TITLE, 0),
            (4, "new_updater", UPDATER_TITLE, 1041),
            (5, "other", 0x0004_0000_001A_A900, 0),
        ] {
            let path = folder.join(format!("{name}.cia"));
            std::fs::write(&path, made_cia(title, version)).unwrap();
            std::fs::File::options().write(true).open(path).unwrap().set_modified(start + Duration::from_secs(age)).unwrap();
        }
        let mut worker = worker(&folder);
        worker.find_build().unwrap();
        assert_eq!(worker.build.as_ref().map(|build| build.name.as_str()), Some("New game"));
        let updater = worker.updater.as_ref().unwrap();
        assert_eq!((updater.version, updater.name.as_str()), (1041, "DBFusions Updater 1.1.1"));
        assert_eq!(ready(&folder), (Some("New game".into()), Some("1.1.1".into())));
        std::fs::remove_file(folder.join("New_game.cia")).unwrap();
        std::fs::remove_file(folder.join("Old_game.cia")).unwrap();
        worker.find_build().unwrap();
        assert!(worker.build.is_none() && worker.updater.is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_version_comes_from_the_title_metadata() {
        let folder = folder("version");
        std::fs::write(folder.join("updater.cia"), made_cia(UPDATER_TITLE, 1 << 10 | 2 << 4 | 3)).unwrap();
        let (title, version) = cia_title(&folder.join("updater.cia")).unwrap();
        assert_eq!((title, version_text(version)), (UPDATER_TITLE, "1.2.3".to_owned()));
        std::fs::remove_dir_all(folder).unwrap();
    }
}

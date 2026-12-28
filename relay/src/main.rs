//! the relay: players connect out to it, it puts them together in rooms and passes on what they send, and it keeps their
//! StreetPass messages. It runs no game and reads nothing of what goes thru. README.md says how to put it on the internet
//!
//! It writes no addresses and no names anywhere, only numbers of players.

mod passes;
mod websocket;
mod wire;

use std::collections::HashMap;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use passes::Passes;
use websocket::Incoming;
use wire::*;

/// what a connection has to say within this
const PATIENCE: Duration = Duration::from_secs(10);
/// Cloudflare closes a WebSocket nobody uses for 100 s, so each is pinged sooner
const PING_EVERY: Duration = Duration::from_secs(20);
/// someone who answers no ping is gone
const SILENT: Duration = Duration::from_secs(65);
const MOST_CONNECTIONS: usize = 500;
const MOST_FROM_ONE_ADDRESS: usize = 12;
const MOST_SEATS: usize = 8;
/// a battle needs far less than 10 KB/s. More than this for longer isn't the game
const BYTES_A_SECOND: f64 = 200_000.0;
const BYTES_AT_ONCE: f64 = 2_000_000.0;
/// messages that wait for one member. Someone this far behind is let go instead of holding up the others
const QUEUE: usize = 2048;
/// a member's list of content is told to everyone who joins
const LARGEST_NAME: usize = 24;

type Outgoing = SyncSender<(Instant, u8, Vec<u8>)>;

struct Seat {
    member: Member,
    out: Outgoing,
    stream: TcpStream,
    content: Vec<u8>,
}

struct Room {
    game: String,
    /// others are sent here by Match
    open: bool,
    seats: Vec<Seat>,
    /// asked for a seat and haven't said Hello yet
    coming: usize,
    next: u32,
}

impl Room {
    fn send(&self, message: &FromRoom, to: impl Fn(&Seat) -> bool) {
        let message = encode(message);
        for seat in self.seats.iter().filter(|seat| to(seat)) {
            if seat.out.try_send((Instant::now(), websocket::BINARY, message.clone())).is_err() {
                let _ = seat.stream.shutdown(Shutdown::Both);
            }
        }
    }

    fn announce(&self) {
        self.send(&FromRoom::Members(self.seats.iter().map(|seat| seat.member.clone()).collect()), |_| true);
    }

    fn say_content(&mut self, from: Mac, content: Vec<u8>) {
        let Some(seat) = self.seats.iter_mut().find(|seat| seat.member.mac == from) else { return };
        if seat.content.is_empty() && content.is_empty() {
            return;
        }
        seat.content = content.clone();
        self.send(&FromRoom::Content { from, content }, |seat| seat.member.mac != from);
    }

    /// two players w/ the same name (most are "Player") get different ones
    fn free_name(&self, wanted: &str) -> String {
        let wanted: String = wanted.chars().filter(|letter| !letter.is_control()).take(LARGEST_NAME).collect();
        let wanted = if wanted.trim().is_empty() { "Player".to_owned() } else { wanted };
        let taken = |name: &str| self.seats.iter().any(|seat| seat.member.nickname == name);
        if !taken(&wanted) {
            return wanted;
        }
        (2..).map(|number| format!("{wanted} {number}")).find(|name| !taken(name)).unwrap()
    }
}

/// a network like 172.16.0.0/12
#[derive(Clone, Copy)]
struct Network(u32, u32);

impl Network {
    fn parse(text: &str) -> Option<Network> {
        let (address, bits) = text.split_once('/').unwrap_or((text, "32"));
        let bits: u32 = bits.parse().ok().filter(|bits| (1..=32).contains(bits))?;
        let mask = u32::MAX << (32 - bits);
        Some(Network(u32::from(address.parse::<Ipv4Addr>().ok()?) & mask, mask))
    }

    fn has(self, address: IpAddr) -> bool {
        matches!(address.to_canonical(), IpAddr::V4(address) if u32::from(address) & self.1 == self.0)
    }
}

struct Relay {
    rooms: Mutex<HashMap<RoomId, Room>>,
    passes: Mutex<Passes>,
    /// connections by where they come from
    from: Mutex<HashMap<String, usize>>,
    /// besides this computer, where the proxy is that says who a player is
    proxy: Option<Network>,
    /// for tests: everything to players waits this long
    delay: Duration,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system has no random numbers");
    bytes
}

/// counts a connection of an address for as long as it's there
struct Counted<'a>(&'a Relay, String);

impl<'a> Counted<'a> {
    fn new(relay: &'a Relay, address: String) -> Option<Counted<'a>> {
        let mut from = lock(&relay.from);
        let all: usize = from.values().sum();
        let own = from.entry(address.clone()).or_default();
        if all >= MOST_CONNECTIONS || *own >= MOST_FROM_ONE_ADDRESS {
            return None;
        }
        *own += 1;
        Some(Counted(relay, address))
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        let mut from = lock(&self.0.from);
        if let Some(count) = from.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                from.remove(&self.1);
            }
        }
    }
}

/// a place kept in a room between the answer to Ask and Hello; given back when that never comes
struct Place<'a> {
    relay: &'a Relay,
    id: RoomId,
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut rooms = lock(&self.relay.rooms);
        if let Some(room) = rooms.get_mut(&self.id) {
            room.coming -= 1;
            if room.coming == 0 && room.seats.is_empty() {
                rooms.remove(&self.id);
            }
        }
    }
}

/// the thread that writes to one member: messages, a ping when there are none, and the end
fn write_all(mut stream: TcpStream, messages: Receiver<(Instant, u8, Vec<u8>)>, delay: Duration) {
    loop {
        let result = match messages.recv_timeout(PING_EVERY) {
            Ok((since, kind, message)) => {
                if !delay.is_zero() {
                    std::thread::sleep((since + delay).saturating_duration_since(Instant::now()));
                }
                websocket::write_frame(&mut stream, kind, &message)
            }
            Err(RecvTimeoutError::Timeout) => websocket::write_frame(&mut stream, websocket::PING, b""),
            Err(RecvTimeoutError::Disconnected) => {
                let _ = websocket::write_frame(&mut stream, websocket::CLOSE, &1000u16.to_be_bytes());
                break;
            }
        };
        if result.is_err() {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
}

/// what a player sends, no faster than the game would
struct Reader {
    stream: TcpStream,
    parts: Option<Vec<u8>>,
    out: Outgoing,
    left: f64,
    since: Instant,
}

impl Reader {
    fn next(&mut self) -> Option<Vec<u8>> {
        loop {
            match websocket::read_message(&mut self.stream, &mut self.parts, LARGEST).ok()? {
                Incoming::Message(body) => {
                    let now = Instant::now();
                    self.left = (self.left + (now - self.since).as_secs_f64() * BYTES_A_SECOND).min(BYTES_AT_ONCE) - body.len() as f64 - 32.0;
                    self.since = now;
                    return (self.left >= 0.0).then_some(body);
                }
                // the same content back; a proxy on the way can ping too
                Incoming::Ping(body) => self.out.try_send((Instant::now(), websocket::PONG, body)).ok()?,
                Incoming::Pong => {}
                Incoming::Closed => return None,
            }
        }
    }

    fn read<T: serde::de::DeserializeOwned>(&mut self) -> Option<T> {
        let body = self.next()?;
        decode(&body)
    }
}

impl Relay {
    /// where to sit: the room and whether nobody is there yet
    fn find(&self, game: &str, id: Option<RoomId>) -> Result<(Place<'_>, bool), &'static str> {
        let mut rooms = lock(&self.rooms);
        let taken = |room: &Room| room.seats.len() + room.coming;
        if let Some(id) = id {
            let room = rooms.get_mut(&id).filter(|room| room.game == game).ok_or("the match is over")?;
            if taken(room) >= if room.open { MATCH_SEATS } else { MOST_SEATS } {
                return Err("the match is full");
            }
            room.coming += 1;
            return Ok((Place { relay: self, id }, false));
        }
        // also one whose first player is still on the way: two who look at the same moment would each wait in a room of their own
        let waiting = rooms.iter_mut().find(|(_, room)| room.open && room.game == game && taken(room) < MATCH_SEATS);
        if let Some((id, room)) = waiting {
            room.coming += 1;
            return Ok((Place { relay: self, id: *id }, false));
        }
        let id = random_bytes();
        rooms.insert(id, Room { game: game.to_owned(), open: true, seats: Vec::new(), coming: 1, next: 1 });
        Ok((Place { relay: self, id }, true))
    }

    /// a member's stay in a room, Hello to leaving
    fn seat(&self, place: Place<'_>, reader: &mut Reader) {
        let id = place.id;
        let Some(ToRoom::Hello { version, nickname, .. }) = reader.read() else { return };
        if version != ROOM_VERSION {
            let _ = reader.out.try_send((Instant::now(), websocket::BINARY, encode(&FromRoom::Refused("it needs the same version of the game's program".into()))));
            return;
        }
        let Ok(stream) = reader.stream.try_clone() else { return };
        let mac = {
            let mut rooms = lock(&self.rooms);
            let Some(room) = rooms.get_mut(&id) else { return };
            let number = room.next;
            room.next += 1;
            // locally administered addrs like those of room.rs, Z and K, then the member's number
            let mac = [0x02, 0x5A, 0x4B, (number >> 16) as u8, (number >> 8) as u8, number as u8];
            let mut first = vec![encode(&FromRoom::Welcome { mac, name: "online".into() })];
            let contents = room.seats.iter().filter(|seat| !seat.content.is_empty());
            first.extend(contents.map(|seat| encode(&FromRoom::Content { from: seat.member.mac, content: seat.content.clone() })));
            for message in first {
                let _ = reader.out.try_send((Instant::now(), websocket::BINARY, message));
            }
            let member = Member { nickname: room.free_name(&nickname), mac, game: String::new() };
            room.seats.push(Seat { member, out: reader.out.clone(), stream, content: Vec::new() });
            room.announce();
            mac
        };
        drop(place);
        while let Some(message) = reader.read::<ToRoom>() {
            let mut rooms = lock(&self.rooms);
            let Some(room) = rooms.get_mut(&id) else { break };
            match message {
                ToRoom::Packet { to, body } => {
                    room.send(&FromRoom::Packet { from: mac, body }, |seat| seat.member.mac != mac && (to == BROADCAST || seat.member.mac == to));
                }
                ToRoom::Playing(game) => {
                    if let Some(seat) = room.seats.iter_mut().find(|seat| seat.member.mac == mac) {
                        seat.member.game = game.chars().take(64).collect();
                    }
                    // the mods were those of the game before
                    room.say_content(mac, Vec::new());
                    room.announce();
                }
                ToRoom::Content(content) => room.say_content(mac, content),
                ToRoom::Hello { .. } => {}
            }
        }
        let mut rooms = lock(&self.rooms);
        if let Some(room) = rooms.get_mut(&id) {
            room.say_content(mac, Vec::new());
            room.seats.retain(|seat| seat.member.mac != mac);
            room.announce();
            if room.seats.is_empty() && room.coming == 0 {
                rooms.remove(&id);
            }
        }
    }

    fn answer(&self, reader: &mut Reader) -> Option<()> {
        let ask: Ask = reader.read()?;
        let say = |reader: &Reader, answer: Answer| reader.out.try_send((Instant::now(), websocket::BINARY, encode(&answer))).ok();
        if ask.version != RELAY_VERSION {
            return say(reader, Answer::Refused("the game's program is too old or too new for the server".into()));
        }
        if !passes::good_game(&ask.game) {
            return say(reader, Answer::Refused("the server doesn't know that game".into()));
        }
        let id = match ask.want {
            Want::Match => None,
            Want::Room(id) => Some(id),
            Want::Passes { player, newest, had } => {
                if newest.as_ref().is_some_and(|pass| pass.len() > LARGEST_PASS) || had.len() > MOST_MARKS {
                    return say(reader, Answer::Refused("the StreetPass message is too large".into()));
                }
                let mut random = |below: usize| u64::from_le_bytes(random_bytes()) as usize % below;
                let answer = lock(&self.passes).exchange(&ask.game, &player, newest, &had, SystemTime::now(), &mut random);
                return say(reader, answer.map_or_else(|_| Answer::Refused("the server can't keep StreetPass messages now".into()), Answer::Passes));
            }
            Want::Forget { player } => {
                let answer = lock(&self.passes).forget(&ask.game, &player);
                let refused = |_| Answer::Refused("the server can't delete the message now".into());
                return say(reader, answer.map_or_else(refused, |()| Answer::Passes(Vec::new())));
            }
        };
        match self.find(&ask.game, id) {
            Ok((place, waits)) => {
                say(reader, Answer::Room { id: place.id, waits })?;
                self.seat(place, reader);
                Some(())
            }
            Err(why) => say(reader, Answer::Refused(why.into())),
        }
    }

    fn serve(&self, mut stream: TcpStream) -> std::io::Result<()> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let head = websocket::Head::read(&mut stream)?;
        let plain = |status: &str, text: &str| {
            format!("HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len())
        };
        let Some(key) = head.key().filter(|_| head.path == PATH) else {
            // for looking whether the tunnel works, w/ a browser
            let answer = if head.path == "/" { plain("200 OK", "The relay is running.\n") } else { plain("404 Not Found", "") };
            return stream.write_all(answer.as_bytes());
        };
        // behind a tunnel or a proxy everyone comes from there, and Cloudflare says from where. Others could write anything there
        let peer = stream.peer_addr()?.ip();
        let told = head.header("cf-connecting-ip").filter(|_| peer.is_loopback() || self.proxy.is_some_and(|proxy| proxy.has(peer)));
        let Some(_counted) = Counted::new(self, told.map_or_else(|| peer.to_string(), str::to_owned)) else {
            return stream.write_all(plain("503 Service Unavailable", "").as_bytes());
        };
        websocket::write_accept(&mut stream, key)?;
        stream.set_read_timeout(Some(SILENT))?;
        let (out, messages) = sync_channel(QUEUE);
        let (writer, delay) = (stream.try_clone()?, self.delay);
        let writer = std::thread::Builder::new().name("writer".into()).spawn(move || write_all(writer, messages, delay))?;
        let mut reader = Reader { stream, parts: None, out, left: BYTES_AT_ONCE, since: Instant::now() };
        self.answer(&mut reader);
        drop(reader);
        let _ = writer.join();
        Ok(())
    }
}

fn run(listener: TcpListener, relay: Arc<Relay>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let relay = relay.clone();
        let _ = std::thread::Builder::new().name("player".into()).stack_size(256 * 1024).spawn(move || relay.serve(stream));
    }
}

const USAGE: &str = "fusions-relay [--listen 127.0.0.1:24874] [--data <folder>] [--proxy <network>] [--delay <ms>]
  --listen  where it takes connections. Leave it on 127.0.0.1 behind a tunnel: then nothing is open to the network
  --data    folder for the StreetPass messages, relay_data beside the program unless told otherwise
  --proxy   where a proxy in front of it connects from, like 172.16.0.0/12 for Docker's networks. It's believed when it says
            who a player is, so name nothing players could connect from themselves. This computer is always believed
  --delay   only for tests: everything to players waits this long";

fn main() {
    let fail = |text: String| -> ! {
        eprintln!("fusions-relay: {text}");
        std::process::exit(2)
    };
    let beside = std::env::current_exe().ok().and_then(|path| path.parent().map(PathBuf::from)).unwrap_or_default();
    let (mut listen, mut data, mut proxy, mut delay) = ("127.0.0.1:24874".to_owned(), beside.join("relay_data"), None, 0);
    let mut arguments = std::env::args().skip(1);
    while let Some(name) = arguments.next() {
        let mut value = || arguments.next().unwrap_or_else(|| fail(format!("{name} needs a value\n{USAGE}")));
        match name.as_str() {
            "--listen" => listen = value(),
            "--data" => data = value().into(),
            "--proxy" => proxy = Some(Network::parse(&value()).unwrap_or_else(|| fail(USAGE.into()))),
            "--delay" => delay = value().parse().unwrap_or_else(|_| fail(USAGE.into())),
            _ => fail(USAGE.into()),
        }
    }
    let passes = Passes::open(&data).unwrap_or_else(|error| fail(format!("{}: {error}", data.display())));
    let listener = TcpListener::bind(&listen).unwrap_or_else(|error| fail(format!("{listen}: {error}")));
    println!("listening on {}, {} StreetPass messages", listener.local_addr().map_or(listen, |address| address.to_string()), passes.count());
    let relay = Arc::new(Relay {
        rooms: Mutex::default(),
        passes: Mutex::new(passes),
        from: Mutex::default(),
        proxy,
        delay: Duration::from_millis(delay),
    });
    let watched = relay.clone();
    std::thread::spawn(move || {
        let mut last = (0, 0);
        loop {
            std::thread::sleep(Duration::from_secs(60));
            let rooms = lock(&watched.rooms);
            let now = (rooms.len(), rooms.values().map(|room| room.seats.len()).sum());
            drop(rooms);
            if now != last {
                println!("{} rooms, {} players", now.0, now.1);
                last = now;
            }
        }
    });
    run(listener, relay);
}

#[cfg(test)]
mod tests;

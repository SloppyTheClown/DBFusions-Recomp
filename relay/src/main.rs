//! the relay: players connect out to it, it puts them together in rooms and passes on what they send, and it keeps their
//! StreetPass messages. It runs no game and reads nothing of what goes thru. README.md says how to put it on the internet
//!
//! It writes no addresses and no names anywhere, only numbers of players.

mod passes;
mod websocket;
mod wire;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use passes::Passes;
use websocket::Incoming;
use wire::*;

/// a connection's whole request has to be there within this, and a write to it has to go on
const PATIENCE: Duration = Duration::from_secs(10);
/// what a player wants, and then their Hello, each have to be there within this. The program sends both at once
const FIRST_WORDS: Duration = Duration::from_secs(20);
/// Cloudflare closes a WebSocket nobody uses for 100 s, so each is pinged sooner
const PING_EVERY: Duration = Duration::from_secs(20);
/// someone who answers no ping is gone
const SILENT: Duration = Duration::from_secs(65);
const MOST_CONNECTIONS: usize = 500;
const MOST_FROM_ONE_ADDRESS: usize = 12;
/// an IPv6 home has a network of 64 bits at least, many get a larger one: so many times as much is for all in the same 48 bits
const LARGER_NETWORK: usize = 5;
/// connections that haven't finished their request. A proxy in front sends each at once
const MOST_UNFINISHED: usize = 200;
/// players with a first StreetPass message from one address in a day. Replacing the own one isn't counted
const NEW_PLAYERS_A_DAY: usize = 20;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// addresses the day's count is kept for
const MOST_COUNTED: usize = 20_000;
const MOST_SEATS: usize = 8;
/// a battle needs far less than 10 KB/s. More than this for longer isn't the game
const BYTES_A_SECOND: f64 = 200_000.0;
const BYTES_AT_ONCE: f64 = 2_000_000.0;
/// messages that wait for one member. Someone this far behind is let go instead of holding up the others
const QUEUE: usize = 2048;
/// and what they may have together, in bytes
const MOST_WAITING: usize = 512 * 1024;
/// a member's list of content is told to everyone who joins
const LARGEST_NAME: usize = 24;

/// the way to a member's writer
#[derive(Clone)]
struct Outgoing {
    messages: SyncSender<(Instant, u8, Vec<u8>)>,
    /// bytes that aren't written yet
    waiting: Arc<AtomicUsize>,
}

/// what a waiting message takes besides its content, about
const EACH_MESSAGE: usize = 64;

impl Outgoing {
    /// None when too much waits already, or nobody writes any more
    fn send(&self, kind: u8, message: Vec<u8>) -> Option<()> {
        let size = message.len() + EACH_MESSAGE;
        let waiting = self.waiting.fetch_add(size, Ordering::Relaxed) + size;
        if waiting > MOST_WAITING || self.messages.try_send((Instant::now(), kind, message)).is_err() {
            self.waiting.fetch_sub(size, Ordering::Relaxed);
            return None;
        }
        Some(())
    }
}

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
            if seat.out.send(websocket::BINARY, message.clone()).is_none() {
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
    /// connections by where they come from, see Counted
    from: Mutex<HashMap<String, usize>>,
    /// new players with StreetPass messages by where they come from, since when. Only in memory, like `from`
    new_players: Mutex<HashMap<String, (Instant, usize)>>,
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

/// what counts together, and how many times what one address may have is for it
fn networks(address: IpAddr) -> Vec<(String, usize)> {
    match address.to_canonical() {
        IpAddr::V4(address) => vec![(address.to_string(), 1)],
        IpAddr::V6(address) => {
            let bits = u128::from(address);
            vec![(format!("{:x}/64", bits >> 64), 1), (format!("{:x}/48", bits >> 80), LARGER_NETWORK)]
        }
    }
}

/// counts a connection under some names for as long as it's there
struct Counted<'a>(&'a Relay, Vec<String>);

impl<'a> Counted<'a> {
    /// None when one of the names has as many as it may
    fn new(relay: &'a Relay, names: Vec<(String, usize)>) -> Option<Counted<'a>> {
        let mut from = lock(&relay.from);
        if names.iter().any(|(name, most)| from.get(name).is_some_and(|count| count >= most)) {
            return None;
        }
        for (name, _) in &names {
            *from.entry(name.clone()).or_default() += 1;
        }
        Some(Counted(relay, names.into_iter().map(|(name, _)| name).collect()))
    }

    /// a connection that hasn't finished its request; address: of whom, unless it's a proxy
    fn unfinished(relay: &'a Relay, address: Option<IpAddr>) -> Option<Counted<'a>> {
        let own = address.into_iter().flat_map(networks).map(|(name, times)| (format!("unfinished {name}"), times * MOST_FROM_ONE_ADDRESS));
        Counted::new(relay, own.chain([("unfinished".to_owned(), MOST_UNFINISHED)]).collect())
    }

    fn player(relay: &'a Relay, address: IpAddr) -> Option<Counted<'a>> {
        let own = networks(address).into_iter().map(|(name, times)| (name, times * MOST_FROM_ONE_ADDRESS));
        Counted::new(relay, own.chain([("all".to_owned(), MOST_CONNECTIONS)]).collect())
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        let mut from = lock(&self.0.from);
        for name in &self.1 {
            if let Some(count) = from.get_mut(name) {
                *count -= 1;
                if *count == 0 {
                    from.remove(name);
                }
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
fn write_all(mut stream: TcpStream, messages: Receiver<(Instant, u8, Vec<u8>)>, waiting: &AtomicUsize, delay: Duration) {
    loop {
        let result = match messages.recv_timeout(PING_EVERY) {
            Ok((since, kind, message)) => {
                if !delay.is_zero() {
                    std::thread::sleep((since + delay).saturating_duration_since(Instant::now()));
                }
                let result = websocket::write_frame(&mut stream, kind, &message);
                waiting.fetch_sub(message.len() + EACH_MESSAGE, Ordering::Relaxed);
                result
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

/// a stream whose reads end at a moment, however slowly something still comes
struct Timed {
    stream: TcpStream,
    until: Option<Instant>,
}

impl Read for Timed {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        if let Some(until) = self.until {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(Some(left))?;
        }
        self.stream.read(bytes)
    }
}

/// what a player sends, no faster than the game would
struct Reader {
    stream: Timed,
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
                Incoming::Ping(body) => self.out.send(websocket::PONG, body)?,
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
        reader.stream.until = Some(Instant::now() + FIRST_WORDS);
        let Some(ToRoom::Hello { version, nickname, .. }) = reader.read() else { return };
        reader.stream.until = None;
        if reader.stream.stream.set_read_timeout(Some(SILENT)).is_err() {
            return;
        }
        if version != ROOM_VERSION {
            let _ = reader.out.send(websocket::BINARY, encode(&FromRoom::Refused("it needs the same version of the game's program".into())));
            return;
        }
        let Ok(stream) = reader.stream.stream.try_clone() else { return };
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
                let _ = reader.out.send(websocket::BINARY, message);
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

    /// may somebody new from there leave a StreetPass message
    fn new_player(&self, address: IpAddr) -> bool {
        let (names, now) = (networks(address), Instant::now());
        let mut known = lock(&self.new_players);
        if known.len() + names.len() > MOST_COUNTED {
            known.retain(|_, (since, _)| now - *since < DAY);
            if known.len() + names.len() > MOST_COUNTED {
                return false;
            }
        }
        for (name, _) in &names {
            let entry = known.entry(name.clone()).or_insert((now, 0));
            if now - entry.0 >= DAY {
                *entry = (now, 0);
            }
        }
        if names.iter().any(|(name, times)| known[name].1 >= times * NEW_PLAYERS_A_DAY) {
            return false;
        }
        for (name, _) in &names {
            known.entry(name.clone()).and_modify(|entry| entry.1 += 1);
        }
        true
    }

    fn answer(&self, reader: &mut Reader, address: IpAddr) -> Option<()> {
        let ask: Ask = reader.read()?;
        let say = |reader: &Reader, answer: Answer| reader.out.send(websocket::BINARY, encode(&answer));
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
                if !passes::KNOWN_GAMES.contains(&ask.game.as_str()) {
                    return say(reader, Answer::Refused("the server keeps no StreetPass messages for that game".into()));
                }
                if newest.is_some() && !lock(&self.passes).has(&ask.game, &player) && !self.new_player(address) {
                    return say(reader, Answer::Refused("the server takes no more new players from your network today".into()));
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
        stream.set_write_timeout(Some(PATIENCE))?;
        let peer = stream.peer_addr()?.ip();
        // behind a tunnel or a proxy everyone comes from there, and Cloudflare says from where. Others could write anything there
        let believed = peer.is_loopback() || self.proxy.is_some_and(|proxy| proxy.has(peer));
        let Some(unfinished) = Counted::unfinished(self, (!believed).then_some(peer)) else { return Ok(()) };
        let head = websocket::Head::read(&mut Timed { stream: stream.try_clone()?, until: Some(Instant::now() + PATIENCE) })?;
        drop(unfinished);
        let plain = |status: &str, text: &str| {
            format!("HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len())
        };
        let Some(key) = head.key().filter(|_| head.path == PATH) else {
            // for looking whether the tunnel works, w/ a browser
            let answer = if head.path == "/" { plain("200 OK", "The relay is running.\n") } else { plain("404 Not Found", "") };
            return stream.write_all(answer.as_bytes());
        };
        let address = head.header("cf-connecting-ip").filter(|_| believed).and_then(|address| address.parse().ok()).unwrap_or(peer);
        let Some(_counted) = Counted::player(self, address) else {
            return stream.write_all(plain("503 Service Unavailable", "").as_bytes());
        };
        websocket::write_accept(&mut stream, key)?;
        let (sender, messages) = sync_channel(QUEUE);
        let waiting = Arc::new(AtomicUsize::new(0));
        let out = Outgoing { messages: sender, waiting: waiting.clone() };
        let (writer, delay) = (stream.try_clone()?, self.delay);
        let writer = std::thread::Builder::new().name("writer".into()).spawn(move || write_all(writer, messages, &waiting, delay))?;
        let stream = Timed { stream, until: Some(Instant::now() + FIRST_WORDS) };
        let mut reader = Reader { stream, parts: None, out, left: BYTES_AT_ONCE, since: Instant::now() };
        self.answer(&mut reader, address);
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
        new_players: Mutex::default(),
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

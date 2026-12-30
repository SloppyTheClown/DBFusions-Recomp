//! the whole relay on 127.0.0.1, with a small WebSocket client

use std::io::Read;

use super::*;

const GAME: &str = "00040000001AA900-2.2.0";

struct Client(TcpStream);

impl Client {
    fn connect(address: &str, path: &str, more: &str) -> Client {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let head = format!("GET {path} HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n{more}\r\n");
        stream.write_all(head.as_bytes()).unwrap();
        Client(stream)
    }

    fn head(&mut self) -> String {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            self.0.read_exact(&mut byte).unwrap();
            bytes.push(byte[0]);
        }
        String::from_utf8(bytes).unwrap()
    }

    fn send<T: serde::Serialize>(&mut self, message: &T) {
        self.0.write_all(&websocket::masked(websocket::BINARY, true, &encode(message))).unwrap();
    }

    fn next(&mut self) -> Option<Vec<u8>> {
        let mut start = [0; 2];
        self.0.read_exact(&mut start).ok()?;
        assert_eq!(start[1] & 0x80, 0, "a server doesn't mask");
        let mut length = start[1] as usize;
        if length == 126 {
            let mut long = [0; 2];
            self.0.read_exact(&mut long).unwrap();
            length = u16::from_be_bytes(long) as usize;
        }
        let mut body = vec![0; length];
        self.0.read_exact(&mut body).unwrap();
        (start[0] & 0x0F == websocket::BINARY).then_some(body)
    }

    fn read<T: serde::de::DeserializeOwned>(&mut self) -> T {
        decode(&self.next().expect("closed")).expect("something else")
    }

    fn ask(address: &str, want: Want) -> (Client, Answer) {
        let mut client = Client::connect(address, PATH, "");
        assert!(client.head().contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
        client.send(&Ask { version: RELAY_VERSION, game: GAME.into(), want });
        let answer = client.read();
        (client, answer)
    }

    /// into a room -> (its id, waits, the own MAC)
    fn sit(address: &str, want: Want, name: &str) -> (Client, RoomId, bool, Mac) {
        let (mut client, answer) = Client::ask(address, want);
        let Answer::Room { id, waits } = answer else { panic!("{answer:?}") };
        client.send(&ToRoom::Hello { version: ROOM_VERSION, nickname: name.into(), password: String::new() });
        let FromRoom::Welcome { mac, .. } = client.read() else { panic!("no welcome") };
        (client, id, waits, mac)
    }

    fn members(&mut self) -> Vec<String> {
        loop {
            if let FromRoom::Members(members) = self.read() {
                return members.into_iter().map(|member| member.nickname).collect();
            }
        }
    }
}

fn start(name: &str) -> (String, Arc<Relay>, PathBuf) {
    let folder = std::env::temp_dir().join(format!("fusions_relay_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let relay = Arc::new(Relay {
        rooms: Mutex::default(),
        passes: Mutex::new(Passes::open(&folder).unwrap()),
        from: Mutex::default(),
        new_players: Mutex::default(),
        proxy: None,
        delay: Duration::ZERO,
    });
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let runs = relay.clone();
    std::thread::spawn(move || run(listener, runs));
    (address, relay, folder)
}

#[test]
fn two_who_look_for_a_match_meet_and_a_third_waits() {
    let (address, relay, folder) = start("match");
    let (mut first, id, waits, first_mac) = Client::sit(&address, Want::Match, "Player");
    assert!(waits);
    assert_eq!(first.members(), ["Player"]);
    first.send(&ToRoom::Content(b"mods".to_vec()));
    std::thread::sleep(Duration::from_millis(100));
    let (mut second, same, waits, second_mac) = Client::sit(&address, Want::Match, "Player");
    assert!(same == id && !waits && second_mac != first_mac);
    let FromRoom::Content { from, content } = second.read() else { panic!("not told of the mods") };
    assert!(from == first_mac && content == b"mods");
    assert_eq!(first.members(), ["Player", "Player 2"]);
    assert_eq!(second.members(), ["Player", "Player 2"]);

    let (third, other, waits, _) = Client::sit(&address, Want::Match, "Third");
    assert!(other != id && waits);
    assert!(matches!(Client::ask(&address, Want::Room(id)).1, Answer::Refused(_)), "full");

    first.send(&ToRoom::Packet { to: second_mac, body: vec![7; 5000] });
    let FromRoom::Packet { from, body } = second.read() else { panic!("no packet") };
    assert!(from == first_mac && body == vec![7; 5000]);

    drop(second);
    let FromRoom::Members(left) = first.read() else { panic!("not told who left") };
    assert_eq!(left.len(), 1);
    // the first waits again: whoever looks next comes here
    drop(third);
    std::thread::sleep(Duration::from_millis(200));
    let (fourth, back, waits, _) = Client::sit(&address, Want::Match, "Fourth");
    assert!(back == id && !waits);
    drop((first, fourth));
    std::thread::sleep(Duration::from_millis(300));
    assert!(lock(&relay.rooms).is_empty() && lock(&relay.from).is_empty(), "nothing is left behind");
    assert!(matches!(Client::ask(&address, Want::Room(id)).1, Answer::Refused(_)), "over");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn two_who_look_at_the_same_moment_meet() {
    let (address, relay, folder) = start("same_moment");
    // both are answered before either of them is in the room
    let (mut first, one) = Client::ask(&address, Want::Match);
    let (mut second, other) = Client::ask(&address, Want::Match);
    let (Answer::Room { id, waits: true }, Answer::Room { id: same, waits: false }) = (one, other) else { panic!("no rooms") };
    assert!(id == same);
    for client in [&mut first, &mut second] {
        client.send(&ToRoom::Hello { version: ROOM_VERSION, nickname: "Player".into(), password: String::new() });
        assert!(matches!(client.read(), FromRoom::Welcome { .. }));
    }
    assert_eq!(second.members().len(), 2);
    drop((first, second));
    std::thread::sleep(Duration::from_millis(300));

    // the first one never comes: the other waits there, and the next one finds the room
    let (first, _) = Client::ask(&address, Want::Match);
    let (second, id, waits, _) = Client::sit(&address, Want::Match, "Second");
    assert!(!waits);
    drop(first);
    std::thread::sleep(Duration::from_millis(200));
    let (third, same, waits, _) = Client::sit(&address, Want::Match, "Third");
    assert!(same == id && !waits);
    drop((second, third));
    std::thread::sleep(Duration::from_millis(300));
    assert!(lock(&relay.rooms).is_empty(), "nothing is left behind");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_friends_room_is_found_by_its_id() {
    let (address, _relay, folder) = start("room");
    let (_first, id, ..) = Client::sit(&address, Want::Match, "a");
    let (_second, same, waits, _) = Client::sit(&address, Want::Room(id), "b");
    assert!(same == id && !waits);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn passes_go_to_others() {
    let (address, _relay, folder) = start("exchange");
    let ask = |player: u8, newest: Option<&[u8]>| {
        let want = Want::Passes { player: [player; 16], newest: newest.map(<[u8]>::to_vec), had: Vec::new() };
        match Client::ask(&address, want).1 {
            Answer::Passes(passes) => passes.into_iter().map(|pass| pass.message).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        }
    };
    assert!(ask(1, Some(b"one")).is_empty());
    assert_eq!(ask(2, None), [b"one"]);
    assert!(matches!(Client::ask(&address, Want::Forget { player: [1; 16] }).1, Answer::Passes(_)));
    assert!(ask(2, None).is_empty());
    let large = Want::Passes { player: [1; 16], newest: Some(vec![0; LARGEST_PASS + 1]), had: Vec::new() };
    assert!(matches!(Client::ask(&address, large).1, Answer::Refused(_)));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn strangers_get_nothing() {
    let (address, relay, folder) = start("strangers");
    assert!(Client::connect(&address, "/", "").head().starts_with("HTTP/1.1 200"));
    assert!(Client::connect(&address, "/else", "").head().starts_with("HTTP/1.1 404"));
    // a game that would be a path, another version, no message of ours
    for (version, game) in [(RELAY_VERSION, "../x"), (RELAY_VERSION + 1, GAME)] {
        let mut client = Client::connect(&address, PATH, "");
        client.head();
        client.send(&Ask { version, game: game.into(), want: Want::Match });
        assert!(matches!(client.read(), Answer::Refused(_)));
    }
    let mut client = Client::connect(&address, PATH, "");
    client.head();
    client.send(&vec![0xFFu8; 40]);
    assert!(client.next().is_none());
    // too many from one address, as Cloudflare names it
    let mut many: Vec<Client> = (0..MOST_FROM_ONE_ADDRESS).map(|_| Client::connect(&address, PATH, "CF-Connecting-IP: 192.0.2.1\r\n")).collect();
    assert!(many.iter_mut().all(|client| client.head().contains("101")));
    assert!(Client::connect(&address, PATH, "CF-Connecting-IP: 192.0.2.1\r\n").head().contains("503"));
    assert!(Client::connect(&address, PATH, "CF-Connecting-IP: 192.0.2.2\r\n").head().contains("101"));
    drop(many);
    std::thread::sleep(Duration::from_millis(300));
    assert!(lock(&relay.rooms).is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn only_the_proxys_network_is_believed() {
    let docker = Network::parse("172.16.0.0/12").unwrap();
    for (address, inside) in [("172.17.0.2", true), ("172.31.255.255", true), ("::ffff:172.18.0.1", true), ("172.32.0.1", false), ("192.168.1.20", false), ("::1", false)] {
        assert_eq!(docker.has(address.parse().unwrap()), inside, "{address}");
    }
    assert!(Network::parse("10.0.0.5").unwrap().has("10.0.0.5".parse().unwrap()));
    assert!(["", "172.16.0.0/0", "172.16.0.0/33", "relay/8"].iter().all(|wrong| Network::parse(wrong).is_none()));
}

/// somebody has a whole IPv6 network, not one address
#[test]
fn an_ipv6_network_counts_as_one_player() {
    let (address, relay, folder) = start("ipv6");
    let connect = |from: String| Client::connect(&address, PATH, &format!("CF-Connecting-IP: {from}\r\n"));
    let mut many: Vec<Client> = (0..MOST_FROM_ONE_ADDRESS).map(|n| connect(format!("2001:db8:1:1::{n:x}"))).collect();
    assert!(many.iter_mut().all(|client| client.head().contains("101")));
    assert!(connect("2001:db8:1:1::ffff".into()).head().contains("503"));
    // their other networks go on until the larger one has its share, and somebody else isn't touched
    let mut taken = 0;
    for (network, n) in (2..20).flat_map(|network| (0..MOST_FROM_ONE_ADDRESS).map(move |n| (network, n))) {
        let mut client = connect(format!("2001:db8:1:{network:x}::{n:x}"));
        taken += client.head().contains("101") as usize;
        many.push(client);
    }
    assert_eq!(taken, MOST_FROM_ONE_ADDRESS * (LARGER_NETWORK - 1));
    assert!(connect("2001:db8:2:1::1".into()).head().contains("101"));
    // no address at all: the one it comes from counts
    assert!(connect("nonsense".into()).head().contains("101"));
    drop(many);
    std::thread::sleep(Duration::from_millis(500));
    assert!(lock(&relay.from).is_empty(), "nothing is left behind");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn one_network_cannot_crowd_out_the_others_passes() {
    let (address, relay, folder) = start("crowd");
    let leave = |from: &str, player: u8, game: &str| {
        let mut client = Client::connect(&address, PATH, &format!("CF-Connecting-IP: {from}\r\n"));
        client.head();
        let want = Want::Passes { player: [player; 16], newest: Some(vec![player; 9]), had: Vec::new() };
        client.send(&Ask { version: RELAY_VERSION, game: game.into(), want });
        matches!(client.read(), Answer::Passes(_))
    };
    let taken = (0..100).filter(|&player| leave("192.0.2.1", player, GAME)).count();
    assert_eq!(taken, NEW_PLAYERS_A_DAY);
    assert!(leave("192.0.2.1", 0, GAME), "the own one can always be replaced");
    assert!(leave("192.0.2.2", 200, GAME));
    assert!(!leave("192.0.2.3", 1, "made-up"));
    assert_eq!(lock(&relay.passes).count(), NEW_PLAYERS_A_DAY + 1);
    std::fs::remove_dir_all(folder).unwrap();
}

/// one byte now and then doesn't keep a connection
#[test]
fn a_slow_request_ends() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut slow = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let begin = Instant::now();
    let mut stream = Timed { stream: listener.accept().unwrap().0, until: Some(begin + Duration::from_millis(400)) };
    std::thread::spawn(move || {
        while slow.write_all(b"a").is_ok() {
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    assert!(websocket::Head::read(&mut stream).is_err());
    assert!((390..3000).contains(&begin.elapsed().as_millis()));
}

#[test]
fn unfinished_requests_have_a_limit() {
    let (address, relay, folder) = start("unfinished");
    let mut held: Vec<TcpStream> = (0..MOST_UNFINISHED + 20).map(|_| TcpStream::connect(&address).unwrap()).collect();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(lock(&relay.from)["unfinished"], MOST_UNFINISHED);
    let last = held.last_mut().unwrap();
    last.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    assert!(!matches!(last.read(&mut [0]), Ok(1..)), "closed");
    drop(held);
    std::thread::sleep(Duration::from_millis(500));
    assert!(lock(&relay.from).is_empty(), "nothing is left behind");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn only_so_much_waits_for_a_slow_member() {
    let (sender, messages) = sync_channel(QUEUE);
    let out = Outgoing { messages: sender, waiting: Arc::default() };
    let sent = (0..100).take_while(|_| out.send(websocket::BINARY, vec![0; 60_000]).is_some()).count();
    assert_eq!(sent, MOST_WAITING / (60_000 + EACH_MESSAGE));
    // a refused one isn't counted, and what was written makes room again
    let waiting = out.waiting.clone();
    assert_eq!(waiting.load(Ordering::Relaxed), sent * (60_000 + EACH_MESSAGE));
    drop(out);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut reader = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let writer = listener.accept().unwrap().0;
    let counted = waiting.clone();
    let writes = std::thread::spawn(move || write_all(writer, messages, &counted, Duration::ZERO));
    std::io::copy(&mut reader, &mut std::io::sink()).unwrap();
    writes.join().unwrap();
    assert_eq!(waiting.load(Ordering::Relaxed), 0);
}

/// more than any game sends ends the connection
#[test]
fn a_flood_ends() {
    let (address, _relay, folder) = start("flood");
    let (mut client, ..) = Client::sit(&address, Want::Match, "a");
    client.members();
    let frame = websocket::masked(websocket::BINARY, true, &encode(&ToRoom::Packet { to: BROADCAST, body: vec![0; 60_000] }));
    let sent = (0..200).take_while(|_| client.0.write_all(&frame).is_ok()).count();
    assert!(sent < 200 || client.next().is_none());
    std::fs::remove_dir_all(folder).unwrap();
}

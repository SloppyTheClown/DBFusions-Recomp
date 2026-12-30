//! online_test <host:port of a relay on this PC> [host of a web server]
//! Two players meet in a room of the relay, say hello and send each other packets; then the same connection waits and closes.
//! With a web server's host: its certificate has to pass, and its answer has to be turned down, because it is no relay.
//! Never give it the players' relay: it would meet real players.
#![allow(dead_code)]
use std::sync::Arc;
use std::time::{Duration, Instant};

/// what online_linux.rs has around it in Zakuro
mod room {
    pub trait Carrier: Send + Sync {
        fn send(&self, message: &[u8]) -> std::io::Result<()>;
        fn receive(&self) -> std::io::Result<Vec<u8>>;
        fn patience(&self, time: Option<std::time::Duration>) -> std::io::Result<()>;
        fn close(&self);
    }
}
#[path = "../../../../relay/src/wire.rs"]
mod wire;

const PATIENCE: Duration = Duration::from_secs(8);
struct Address {
    secure: bool,
    host: String,
    port: u16,
    path: String,
}
#[path = "../../../../runtime/online_linux.rs"]
mod socket;

use room::Carrier;
use socket::Socket;
use wire::{Answer, Ask, FromRoom, ToRoom, Want, RELAY_VERSION};

fn text<T: serde::Serialize>(value: &T) -> Vec<u8> {
    wire::encode(value)
}

fn read<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> T {
    wire::decode(bytes).expect("the relay's own words")
}

fn meet(address: &Address, name: &str) -> (Arc<Socket>, wire::Mac) {
    let socket = Arc::new(Socket::open(address).expect("the relay answers"));
    socket.send(&text(&Ask { version: RELAY_VERSION, game: "online_test".into(), want: Want::Match })).unwrap();
    match read(&socket.receive().unwrap()) {
        Answer::Room { waits, .. } => println!("{name}: in a room, first one there: {waits}"),
        _ => panic!("{name}: no room"),
    }
    socket.send(&text(&ToRoom::Hello { version: wire::ROOM_VERSION, nickname: name.into(), password: String::new() })).unwrap();
    loop {
        match read(&socket.receive().unwrap()) {
            FromRoom::Welcome { mac, .. } => return (socket, mac),
            FromRoom::Refused(why) => panic!("{name}: {why}"),
            _ => {}
        }
    }
}

/// the next packet, whatever else the room says meanwhile
fn packet(socket: &Socket) -> Vec<u8> {
    loop {
        if let FromRoom::Packet { body, .. } = read(&socket.receive().unwrap()) {
            return body;
        }
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (host, port) = arguments.first().and_then(|relay| relay.split_once(':')).expect("host:port of a relay on this PC");
    assert!(["127.0.0.1", "localhost"].contains(&host), "only a relay on this PC");
    let address = Address { secure: false, host: host.into(), port: port.parse().unwrap(), path: wire::PATH.into() };

    let (one, one_mac) = meet(&address, "one");
    let (two, two_mac) = meet(&address, "two");
    // the three ways a frame writes its length, both directions at once
    let sizes = [1, 100, 126, 5000, 60_000];
    let pattern = |size: usize| (0..size).map(|at| (at * 7 % 251) as u8).collect::<Vec<u8>>();
    let threads: Vec<_> = [(one.clone(), two_mac), (two.clone(), one_mac)]
        .into_iter()
        .map(|(socket, other)| {
            std::thread::spawn(move || {
                let writer = socket.clone();
                let sending = std::thread::spawn(move || {
                    for size in sizes {
                        writer.send(&text(&ToRoom::Packet { to: other, body: pattern(size) })).unwrap();
                    }
                });
                for size in sizes {
                    assert!(packet(&socket) == pattern(size), "a packet of {size} bytes arrived changed");
                }
                sending.join().unwrap();
            })
        })
        .collect();
    threads.into_iter().for_each(|thread| thread.join().expect("packets"));
    println!("packets of {sizes:?} bytes went both ways");

    // a wait that ends too early says so and breaks nothing
    one.patience(Some(Duration::from_millis(300))).unwrap();
    let start = Instant::now();
    let late = loop {
        if let Err(error) = one.receive() { break error }
    };
    assert!(late.kind() == std::io::ErrorKind::TimedOut && start.elapsed() < Duration::from_secs(3), "{late}");
    one.patience(None).unwrap();
    two.send(&text(&ToRoom::Packet { to: one_mac, body: pattern(300) })).unwrap();
    assert!(packet(&one) == pattern(300));
    println!("waiting too long: \"{late}\", and it goes on afterwards");

    // close() ends a receive that waits in another thread
    let waiting = { let one = one.clone(); std::thread::spawn(move || loop { if let Err(error) = one.receive() { break error } }) };
    std::thread::sleep(Duration::from_millis(200));
    let start = Instant::now();
    one.close();
    let end = waiting.join().unwrap();
    assert!(start.elapsed() < Duration::from_secs(5) && one.send(b"x").is_err());
    println!("closing ends the wait: \"{end}\"");

    let nobody = Socket::open(&Address { port: 1, host: "127.0.0.1".into(), path: String::new(), secure: false }).err().unwrap();
    println!("nobody there: \"{nobody}\"");
    if let Some(host) = arguments.get(1) {
        let web = |host: &str, port| Socket::open(&Address { secure: true, host: host.into(), port, path: "/".into() }).err().unwrap().to_string();
        let answer = web(host, 443);
        println!("{host}: \"{answer}\"");
        assert!(answer.contains("something else answers there"), "the certificate has to pass and the answer to be refused");
    }
    println!("all passed");
}

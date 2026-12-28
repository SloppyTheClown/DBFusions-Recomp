//! measures the way thru the relay, w/ two players in this one program:
//!     online_probe <wss://address or ws://address> [round trips, 200] [seconds of silence, 0]
//! There and back is four times over the internet: player - relay - player - relay - player. What one player's move needs to get
//! to the other is half of it.

use std::time::{Duration, Instant};

use zakuro_core::online;
use zakuro_core::room::Link;

/// as the relay's own rooms are for one game each: nobody who plays meets this
const GAME: &str = "probe";
/// what the game sent most in the battles recorded, a usual command, and its largest message (Notes/systems/multiplayer-plan.md)
const SIZES: [usize; 3] = [84, 337, 653];
/// as fast as it sends its beacons in real time
const PAUSE: Duration = Duration::from_millis(10);

fn wait(link: &Link, until: Duration) -> Option<Vec<u8>> {
    let start = Instant::now();
    while start.elapsed() < until {
        if let Some((_, body)) = link.receive().into_iter().next() {
            return Some(body);
        }
        if !link.open() {
            return None;
        }
        // the inbox has no way to wait for it; a sleep would be measured too
        std::thread::yield_now();
    }
    None
}

fn main() {
    let fail = |text: String| -> ! {
        eprintln!("online_probe: {text}");
        std::process::exit(1)
    };
    let mut arguments = std::env::args().skip(1);
    let address = arguments.next().unwrap_or_else(|| fail("the relay's address is missing".into()));
    let trips: usize = arguments.next().and_then(|value| value.parse().ok()).unwrap_or(200);
    let silence: u64 = arguments.next().and_then(|value| value.parse().ok()).unwrap_or(0);
    let start = Instant::now();
    let first = online::find(&address, GAME, None, "first").unwrap_or_else(|error| fail(error));
    println!("connected after {:.0} ms", start.elapsed().as_secs_f64() * 1000.0);
    let second = online::find(&address, GAME, Some(first.id), "second").unwrap_or_else(|error| fail(error));
    let (here, there) = (first.connection.link(), second.connection.link());
    let target = there.mac();
    let back = here.mac();
    let echo = std::thread::spawn(move || {
        while there.open() {
            if let Some(body) = wait(&there, Duration::from_millis(500)) {
                there.send(back, body);
            }
        }
    });
    if silence > 0 {
        std::thread::sleep(Duration::from_secs(silence));
        println!("{silence} s of silence, {}", if here.open() { "still connected" } else { "the connection is gone" });
    }
    for size in SIZES {
        let mut times = Vec::new();
        let mut lost = 0;
        for _ in 0..trips {
            let start = Instant::now();
            here.send(target, vec![7; size]);
            match wait(&here, Duration::from_secs(3)) {
                Some(body) if body.len() == size => times.push(start.elapsed().as_secs_f64() * 1000.0),
                _ => lost += 1,
            }
            std::thread::sleep(PAUSE);
        }
        if times.is_empty() {
            fail("nothing came back".into());
        }
        times.sort_by(f64::total_cmp);
        let at = |part: f64| times[((times.len() - 1) as f64 * part) as usize] / 2.0;
        println!(
            "{size:4} bytes, player to player: middle {:.2} ms, 95 of 100 below {:.2} ms, slowest {:.2} ms, lost {lost} of {trips}",
            at(0.5), at(0.95), at(1.0)
        );
    }
    drop(first);
    drop(second);
    let _ = echo.join();
}

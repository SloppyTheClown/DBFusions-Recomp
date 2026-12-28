//! what the relay, a room and the players in it say to each other. The port has this file too (runtime/fix_zakuro.py puts it into
//! Zakuro), so both always speak the same. Each message is one WebSocket message, or framed with its length over plain TCP (room.rs)

use serde::{Deserialize, Serialize};

pub type Mac = [u8; 6];
/// every member of the room
pub const BROADCAST: Mac = [0xFF; 6];
/// rooms and members on another version don't meet; 3: content by the mods' ids
pub const ROOM_VERSION: u32 = 3;
/// the relay and players on another version don't talk
pub const RELAY_VERSION: u32 = 1;
/// biggest message, a beacon or packet w/ room to spare
pub const LARGEST: usize = 64 * 1024;
/// where on the relay's address it answers
pub const PATH: &str = "/fusions";
/// who plays a match found by the relay: battles and trades are for two
pub const MATCH_SEATS: usize = 2;
/// biggest StreetPass message kept
pub const LARGEST_PASS: usize = 16 * 1024;
/// most passes in one answer
pub const PASSES_AT_ONCE: usize = 3;
/// how many marks of passes a player may name
pub const MOST_MARKS: usize = 512;

/// a room of the relay. Made by it at random, long enough that nobody guesses one; players never see it
pub type RoomId = [u8; 16];

/// someone in a room and the game they play
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub nickname: String,
    pub mac: Mac,
    pub game: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum ToRoom {
    Hello { version: u32, nickname: String, password: String },
    /// the game the member plays now, none when nothing
    Playing(String),
    Packet { to: Mac, body: Vec<u8> },
    /// what the member's mods changed in the game, for the others to compare (packages/shared_content.rs), empty for nothing said
    Content(Vec<u8>),
}

#[derive(Debug, Serialize, Deserialize)]
pub enum FromRoom {
    Welcome { mac: Mac, name: String },
    Refused(String),
    Members(Vec<Member>),
    Packet { from: Mac, body: Vec<u8> },
    /// the last one of a member counts
    Content { from: Mac, content: Vec<u8> },
}

/// the first message to the relay
#[derive(Debug, Serialize, Deserialize)]
pub struct Ask {
    pub version: u32,
    /// who can play together: the game's title id and version
    pub game: String,
    pub want: Want,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Want {
    /// a room where somebody waits, or a new one to wait in
    Match,
    /// the room somebody else has, from their Steam lobby
    Room(RoomId),
    /// leaves the own StreetPass message, when there is a new one, and takes some of others. The connection ends with the answer
    Passes {
        /// the player's own secret, only to replace their last message and not to get it back
        player: [u8; 16],
        /// none keeps the last one
        newest: Option<Vec<u8>>,
        /// marks of those the player has had
        had: Vec<u64>,
    },
    /// takes back the own StreetPass message
    Forget { player: [u8; 16] },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Answer {
    /// what follows are ToRoom and FromRoom messages, the player's Hello first. waits: nobody was there yet
    Room { id: RoomId, waits: bool },
    Passes(Vec<Pass>),
    Refused(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pass {
    /// tells it from others, changes with its content
    pub mark: u64,
    pub message: Vec<u8>,
}

pub fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_allocvec(message).unwrap_or_default()
}

pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Option<T> {
    postcard::from_bytes(bytes).ok()
}

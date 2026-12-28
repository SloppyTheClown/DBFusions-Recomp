//! finds another player w/o an address or a code: rooms that Steam's lobbies tell of first, else the relay (relay/) puts the next two together
//! Steam only helps finding: a lobby holds the relay's room id, the game's messages go thru the relay either way
//! put into Zakuro by fix_zakuro.py

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::Duration;

use crate::online;
use crate::room::Connection;
use crate::wire::RoomId;

/// how often Steam is looked after while a lobby is open
const PUMP: Duration = Duration::from_millis(200);
/// Valve's file, which this program doesn't come with. Next to the program it turns Steam on
pub const STEAM_FILE: &str = if cfg!(windows) { "steam_api64.dll" } else { "libsteam_api.so" };

/// where lobbies are kept: Steam, or a test's own
trait Lobbies {
    /// the relay rooms that others of this game wait in
    fn rooms(&mut self, game: &str) -> Result<Vec<RoomId>, String>;
    fn open(&mut self, game: &str, room: &RoomId) -> Result<(), String>;
    fn pump(&mut self);
}

/// a room, w/ somebody in it or not yet
pub struct Matched {
    pub connection: Connection,
    /// the Steam lobby that tells others of it, open until this is dropped
    pub lobby: Option<Lobby>,
}

pub struct Lobby {
    _close: Sender<()>,
}

/// a search on a thread of its own, dropping it ends it
pub struct Search {
    answer: Receiver<Result<Matched, String>>,
}

impl Search {
    /// steam: the file that turns it on
    pub fn start(relay: &str, nickname: &str, steam: Option<PathBuf>) -> Result<Search, String> {
        let (relay, nickname) = (relay.to_owned(), nickname.to_owned());
        let (tell, answer) = channel();
        let search = move || {
            let mut lobbies = steam.and_then(|file| steam::Steam::start(&file).map_err(|error| log::info!("matchmaking: without Steam, {error}")).ok());
            let game = online::game_key();
            let found = find(&game, lobbies.as_mut().map(|steam| steam as &mut dyn Lobbies), |room| {
                let found = online::find(&relay, &game, room, &nickname)?;
                Ok(Place { room: found.connection, id: found.id, waits: found.waits })
            });
            let (found, offered) = match found {
                Ok(found) => found,
                Err(error) => {
                    let _ = tell.send(Err(error));
                    return;
                }
            };
            let (close, closed) = channel();
            let lobby = offered.then_some(Lobby { _close: close });
            // nobody takes it when the search was given up, which leaves the room again
            if tell.send(Ok(Matched { connection: found.room, lobby })).is_err() || !offered {
                return;
            }
            while matches!(closed.recv_timeout(PUMP), Err(RecvTimeoutError::Timeout)) {
                if let Some(lobbies) = &mut lobbies {
                    lobbies.pump();
                }
            }
        };
        std::thread::Builder::new().name("matchmaking".into()).spawn(search).map_err(|error| error.to_string())?;
        Ok(Search { answer })
    }

    /// None while it goes on
    pub fn poll(&self) -> Option<Result<Matched, String>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the search stopped".into())),
        }
    }
}

/// the file in the program's folder, when the player put it there
pub fn steam_file() -> Option<PathBuf> {
    let file = std::env::current_exe().ok()?.parent()?.join(STEAM_FILE);
    file.is_file().then_some(file)
}

struct Place<Room> {
    room: Room,
    id: RoomId,
    /// nobody was there yet
    waits: bool,
}

/// a room, and whether a lobby tells of it. Whatever goes wrong with Steam, the relay alone finds players too
fn find<Room>(
    game: &str,
    mut lobbies: Option<&mut dyn Lobbies>,
    mut join: impl FnMut(Option<RoomId>) -> Result<Place<Room>, String>,
) -> Result<(Place<Room>, bool), String> {
    if let Some(lobbies) = &mut lobbies {
        let rooms = lobbies.rooms(game).unwrap_or_else(|error| {
            log::info!("matchmaking: Steam's lobbies can't be read, {error}");
            Vec::new()
        });
        for room in rooms {
            // refused: full or closed since
            if let Ok(found) = join(Some(room)) {
                if !found.waits {
                    log::info!("matchmaking: found a player over Steam");
                    return Ok((found, false));
                }
            }
        }
    }
    let found = join(None)?;
    let mut offered = false;
    if let Some(lobbies) = lobbies.filter(|_| found.waits) {
        match lobbies.open(game, &found.id) {
            Ok(()) => offered = true,
            Err(error) => log::info!("matchmaking: no Steam lobby, {error}"),
        }
    }
    log::info!("matchmaking: {}", if found.waits { "waits for a player" } else { "found a player" });
    Ok((found, offered))
}

fn to_text(room: &RoomId) -> String {
    room.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// strangers write the lobbies: anything but a room's id is nothing
fn from_text(text: &str) -> Option<RoomId> {
    let digits = text.as_bytes();
    if digits.len() != 2 * size_of::<RoomId>() || !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut room = RoomId::default();
    for (byte, pair) in room.iter_mut().zip(digits.chunks_exact(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(room)
}

/// the few functions of Valve's Steamworks that lobbies need, by their names in its C interface (steam_api_flat.h, ISteamMatchmaking 009)
mod steam {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::time::Instant;

    use super::*;

    type Handle = *mut c_void;

    /// "Spacewar", Valve's own example, which every account has. The game has no number of its own at Steam
    const APP: &str = "480";
    const GAME_KEY: &CStr = c"dbfusions_game";
    const ROOM_KEY: &CStr = c"dbfusions_room";
    // steam_api_common.h and isteammatchmaking.h
    const CALL_COMPLETED: c_int = 703;
    const LOBBY_LIST: c_int = 510;
    const LOBBY_CREATED: c_int = 513;
    const EQUAL: c_int = 0;
    const WORLDWIDE: c_int = 3;
    const PUBLIC: c_int = 2;
    const RESULT_OK: u32 = 1;
    /// for an answer of Steam's servers
    const PATIENCE: Duration = Duration::from_secs(5);
    const MOST_LOBBIES: c_int = 20;

    /// CallbackMsg_t
    #[repr(C)]
    struct Message {
        user: i32,
        kind: c_int,
        content: *const u8,
        size: c_int,
    }

    macro_rules! functions {
        ($($name:ident = $symbol:literal: fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
            struct Functions { $($name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)* }
            impl Functions {
                fn load(library: &Library) -> Result<Functions, String> {
                    Ok(Functions { $($name: {
                        let address = library.find($symbol).ok_or_else(|| format!("the file has no {}", $symbol.to_string_lossy()))?;
                        // SAFETY: the types are those of steam_api_flat.h for this name
                        unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn($($argument),*) $(-> $result)?>(address) }
                    },)* })
                }
            }
        };
    }

    functions! {
        start = c"SteamAPI_InitFlat": fn(*mut c_char) -> c_int;
        stop = c"SteamAPI_Shutdown": fn();
        by_hand = c"SteamAPI_ManualDispatch_Init": fn();
        run = c"SteamAPI_ManualDispatch_RunFrame": fn(i32);
        next = c"SteamAPI_ManualDispatch_GetNextCallback": fn(i32, *mut Message) -> bool;
        done = c"SteamAPI_ManualDispatch_FreeLastCallback": fn(i32);
        result = c"SteamAPI_ManualDispatch_GetAPICallResult": fn(i32, u64, *mut c_void, c_int, c_int, *mut bool) -> bool;
        pipe = c"SteamAPI_GetHSteamPipe": fn() -> i32;
        matchmaking = c"SteamAPI_SteamMatchmaking_v009": fn() -> Handle;
        filter = c"SteamAPI_ISteamMatchmaking_AddRequestLobbyListStringFilter": fn(Handle, *const c_char, *const c_char, c_int);
        distance = c"SteamAPI_ISteamMatchmaking_AddRequestLobbyListDistanceFilter": fn(Handle, c_int);
        most = c"SteamAPI_ISteamMatchmaking_AddRequestLobbyListResultCountFilter": fn(Handle, c_int);
        list = c"SteamAPI_ISteamMatchmaking_RequestLobbyList": fn(Handle) -> u64;
        lobby = c"SteamAPI_ISteamMatchmaking_GetLobbyByIndex": fn(Handle, c_int) -> u64;
        data = c"SteamAPI_ISteamMatchmaking_GetLobbyData": fn(Handle, u64, *const c_char) -> *const c_char;
        create = c"SteamAPI_ISteamMatchmaking_CreateLobby": fn(Handle, c_int, c_int) -> u64;
        set_data = c"SteamAPI_ISteamMatchmaking_SetLobbyData": fn(Handle, u64, *const c_char, *const c_char) -> bool;
        leave = c"SteamAPI_ISteamMatchmaking_LeaveLobby": fn(Handle, u64);
    }

    pub struct Steam {
        functions: Functions,
        pipe: i32,
        matchmaking: Handle,
        lobby: Option<u64>,
    }

    impl Steam {
        pub fn start(file: &Path) -> Result<Steam, String> {
            // before the file is loaded: a C runtime of its own copies the variables then
            crate::mods::packages::features::set_variable("SteamAppId", APP);
            let library = Library::open(file)?;
            let functions = Functions::load(&library)?;
            let mut why = [0u8; 1024]; // SteamErrMsg
            // SAFETY: the library stays loaded, `why` has the size its type has there, and all calls come from this thread
            unsafe {
                if (functions.start)(why.as_mut_ptr().cast()) != 0 {
                    let end = why.iter().position(|&byte| byte == 0).unwrap_or(why.len());
                    return Err(String::from_utf8_lossy(&why[..end]).into_owned());
                }
                (functions.by_hand)();
                let (pipe, matchmaking) = ((functions.pipe)(), (functions.matchmaking)());
                let steam = Steam { functions, pipe, matchmaking, lobby: None };
                if matchmaking.is_null() {
                    return Err("it has no matchmaking".into());
                }
                Ok(steam)
            }
        }

        /// the content of a call's answer
        fn wait(&mut self, call: u64, kind: c_int, size: usize) -> Result<Vec<u8>, String> {
            let until = Instant::now() + PATIENCE;
            while Instant::now() < until {
                if let Some(answer) = self.messages(Some((call, kind, size))) {
                    return answer;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err("Steam doesn't answer".into())
        }

        /// takes all that Steam has to say, and gives the answer of the call that is waited for
        fn messages(&mut self, waited: Option<(u64, c_int, usize)>) -> Option<Result<Vec<u8>, String>> {
            let mut found = None;
            // SAFETY: the content of a message is there until `done`, and `answer` is as large as the size that is told
            unsafe {
                (self.functions.run)(self.pipe);
                let mut message = Message { user: 0, kind: 0, content: std::ptr::null(), size: 0 };
                while (self.functions.next)(self.pipe, &mut message) {
                    // SteamAPICallCompleted_t starts with the call
                    if message.kind == CALL_COMPLETED && message.size >= 8 && !message.content.is_null() {
                        let call = message.content.cast::<u64>().read_unaligned();
                        if let Some((_, kind, size)) = waited.filter(|waited| waited.0 == call) {
                            let (mut answer, mut failed) = (vec![0u8; size], false);
                            let there = (self.functions.result)(self.pipe, call, answer.as_mut_ptr().cast(), size as c_int, kind, &mut failed);
                            found = Some(if there && !failed { Ok(answer) } else { Err("Steam refused".to_owned()) });
                        }
                    }
                    (self.functions.done)(self.pipe);
                }
            }
            found
        }
    }

    impl Lobbies for Steam {
        fn rooms(&mut self, game: &str) -> Result<Vec<RoomId>, String> {
            let game = CString::new(game).map_err(|error| error.to_string())?;
            // SAFETY: the strings live during the calls, and those Steam gives are read before the next one
            unsafe {
                (self.functions.filter)(self.matchmaking, GAME_KEY.as_ptr(), game.as_ptr(), EQUAL);
                (self.functions.distance)(self.matchmaking, WORLDWIDE);
                (self.functions.most)(self.matchmaking, MOST_LOBBIES);
                let call = (self.functions.list)(self.matchmaking);
                // LobbyMatchList_t: how many
                let answer = self.wait(call, LOBBY_LIST, 4)?;
                let count = u32::from_ne_bytes(answer.try_into().unwrap_or_default()).min(MOST_LOBBIES as u32);
                let mut rooms = Vec::new();
                for index in 0..count {
                    let lobby = (self.functions.lobby)(self.matchmaking, index as c_int);
                    let text = (self.functions.data)(self.matchmaking, lobby, ROOM_KEY.as_ptr());
                    if !text.is_null() {
                        rooms.extend(CStr::from_ptr(text).to_str().ok().and_then(from_text));
                    }
                }
                Ok(rooms)
            }
        }

        fn open(&mut self, game: &str, room: &RoomId) -> Result<(), String> {
            let [game, room] = [game.to_owned(), to_text(room)].map(|text| CString::new(text).unwrap_or_default());
            // SAFETY: the strings live during the calls
            unsafe {
                let call = (self.functions.create)(self.matchmaking, PUBLIC, 2);
                // LobbyCreated_t: the result, and the lobby at 8 (4 where structs are packed to 4, outside Windows)
                let at = if cfg!(windows) { 8 } else { 4 };
                let answer = self.wait(call, LOBBY_CREATED, at + 8)?;
                if u32::from_ne_bytes(answer[..4].try_into().unwrap_or_default()) != RESULT_OK {
                    return Err("Steam made none".into());
                }
                let lobby = u64::from_ne_bytes(answer[at..].try_into().unwrap_or_default());
                self.lobby = Some(lobby);
                (self.functions.set_data)(self.matchmaking, lobby, ROOM_KEY.as_ptr(), room.as_ptr());
                (self.functions.set_data)(self.matchmaking, lobby, GAME_KEY.as_ptr(), game.as_ptr());
            }
            Ok(())
        }

        fn pump(&mut self) {
            self.messages(None);
        }
    }

    impl Drop for Steam {
        fn drop(&mut self) {
            // SAFETY: started in `start`, and nothing of it is used after this
            unsafe {
                if let Some(lobby) = self.lobby {
                    (self.functions.leave)(self.matchmaking, lobby);
                    // so that it goes out before the end
                    (self.functions.run)(self.pipe);
                }
                (self.functions.stop)();
            }
        }
    }

    /// stays loaded until the program ends, Steam's threads may still be in it
    struct Library(Handle);

    #[cfg(windows)]
    impl Library {
        fn open(file: &Path) -> Result<Library, String> {
            use std::os::windows::ffi::OsStrExt;
            unsafe extern "system" {
                fn LoadLibraryW(name: *const u16) -> Handle;
            }
            let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: a whole path that ends with 0
            let handle = unsafe { LoadLibraryW(name.as_ptr()) };
            if handle.is_null() { Err(format!("{}: {}", file.display(), std::io::Error::last_os_error())) } else { Ok(Library(handle)) }
        }

        fn find(&self, name: &CStr) -> Option<*const c_void> {
            unsafe extern "system" {
                fn GetProcAddress(library: Handle, name: *const c_char) -> *const c_void;
            }
            // SAFETY: the library is loaded
            Some(unsafe { GetProcAddress(self.0, name.as_ptr()) }).filter(|address| !address.is_null())
        }
    }

    #[cfg(not(windows))]
    impl Library {
        fn open(_: &Path) -> Result<Library, String> {
            Err("Steam is only used on Windows and in Proton".into())
        }

        fn find(&self, _: &CStr) -> Option<*const c_void> {
            let Library(_) = self;
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Board {
        there: Vec<RoomId>,
        opened: Vec<RoomId>,
        broken: bool,
    }

    impl Lobbies for Board {
        fn rooms(&mut self, _: &str) -> Result<Vec<RoomId>, String> {
            if self.broken { Err("no".into()) } else { Ok(self.there.clone()) }
        }

        fn open(&mut self, _: &str, room: &RoomId) -> Result<(), String> {
            self.opened.push(*room);
            if self.broken { Err("no".into()) } else { Ok(()) }
        }

        fn pump(&mut self) {}
    }

    /// a relay with a player in `taken`; `busy`: Match finds somebody
    fn relay(taken: RoomId, busy: bool) -> impl FnMut(Option<RoomId>) -> Result<Place<()>, String> {
        move |room| match room {
            Some(room) if room == taken => Ok(Place { room: (), id: room, waits: false }),
            Some(_) => Err("that room is closed".into()),
            None => Ok(Place { room: (), id: [9; 16], waits: !busy }),
        }
    }

    #[test]
    fn a_room_goes_thru_a_lobby_as_text() {
        let room: RoomId = std::array::from_fn(|index| (index * 17) as u8);
        assert_eq!(from_text(&to_text(&room)), Some(room));
        for wrong in ["", "12", &"g".repeat(32), &"é".repeat(16), &"0".repeat(33)] {
            assert_eq!(from_text(wrong), None);
        }
    }

    #[test]
    fn a_player_on_steam_comes_first_and_closed_rooms_are_passed_over() {
        let mut board = Board { there: vec![[1; 16], [2; 16]], ..Board::default() };
        let (found, offered) = find("game", Some(&mut board), relay([2; 16], true)).unwrap();
        assert_eq!((found.id, offered), ([2; 16], false));
        assert!(board.opened.is_empty());
    }

    #[test]
    fn who_waits_opens_a_lobby_and_who_finds_somebody_does_not() {
        let mut board = Board::default();
        let (found, offered) = find("game", Some(&mut board), relay([2; 16], false)).unwrap();
        assert!(found.waits && offered);
        assert_eq!(board.opened, [[9; 16]]);
        let mut board = Board::default();
        assert!(!find("game", Some(&mut board), relay([2; 16], true)).unwrap().1);
        assert!(board.opened.is_empty());
    }

    #[test]
    fn without_steam_or_with_a_broken_one_the_relay_does_it() {
        assert!(!find("game", None, relay([2; 16], false)).unwrap().1);
        let mut board = Board { broken: true, ..Board::default() };
        let (found, offered) = find("game", Some(&mut board), relay([2; 16], false)).unwrap();
        assert_eq!((found.id, offered), ([9; 16], false));
    }

    /// against a stand-in for Valve's file, which tests/steam_stand_in.c makes: FUSIONS_STEAM_FILE=<dll> cargo test -- --ignored stand_in
    #[test]
    #[ignore]
    fn the_steam_calls_work_with_a_stand_in() {
        let file = PathBuf::from(std::env::var_os("FUSIONS_STEAM_FILE").expect("FUSIONS_STEAM_FILE"));
        let room = [0xA5; 16];
        let mut steam = steam::Steam::start(&file).unwrap();
        assert!(steam.rooms("game").unwrap().is_empty());
        steam.open("game", &room).unwrap();
        steam.pump();
        assert_eq!(steam.rooms("game").unwrap(), [room]);
        assert!(steam.rooms("another").unwrap().is_empty());
        drop(steam);
        assert!(steam::Steam::start(&file).unwrap().rooms("game").unwrap().is_empty(), "the lobby is left at the end");
    }
}

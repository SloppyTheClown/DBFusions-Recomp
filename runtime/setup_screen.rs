//! What the window shows while no game runs: which of the player's own files are missing or wrong and what to do about it.
//! It takes the place of Zakuro's library. fix_zakuro.py puts this file into the port's copy of Zakuro

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

use egui::{Color32, RichText, Vec2};
use zakuro_fs::{Cia, FsError, NcchHeader, Ncsd, RomImage, Title, TitleKind, Update};

use crate::file_browser::{Chosen, FileBrowser};
use crate::menus::Action;
use crate::release;
use zakuro_core::mods::packages::given_files;
use zakuro_core::version::{self, Game, JAPANESE};

/// the endings of the files that go in roms\: the game's, and the update's
const GAME_ENDINGS: [&str; 3] = ["3ds", "cci", "cxi"];
const UPDATE_ENDING: &str = "cia";
/// the end of a file's name while it's being copied
const UNFINISHED: &str = ".unfinished";

/// archives players may put there as they are
const ARCHIVES: [&str; 3] = ["zip", "7z", "rar"];
/// the version number of v2.2.0 in the Japanese update's file, its older ones have 1 (v2.0.0) and 2 (v2.1.0). The other
/// regions only got v2.2.0, whose number isn't the same in every file
const NEWEST_JAPANESE_UPDATE: u16 = 3;

/// why no game is running
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// none: the files are right, and the game waits for the player to start it
    Ready,
    /// there's no game file
    NoGame,
    /// several games, none of them Dragon Ball Fusions
    Several,
    /// Dragon Ball Fusions of several regions, and the player hasn't said yet which one to play
    Choose,
    /// a file that can't be read, and why
    Unreadable(String, String),
    /// another game's file
    OtherGame(String),
    /// the game is right but its update isn't there or can't be used, and what was found instead of it
    NoUpdate(Option<String>),
    /// there's no update, but the save was made with it
    UpdatedSave,
    /// the folder for the saves can't be written to, and why
    ReadOnly(PathBuf, String),
    /// anything else that kept the game from starting
    Failed(String),
    /// the game was running and ended, and the error if it was one
    Stopped(Option<String>),
}

impl Problem {
    fn heading(&self) -> &'static str {
        match self {
            Problem::Ready => "Ready to play",
            Problem::NoGame => "Add your copy of the game",
            Problem::Several => "None of these is the right game",
            Problem::Choose => "Which game do you want to play?",
            Problem::Unreadable(..) => "This game file can't be used",
            Problem::OtherGame(_) => "This is another game",
            Problem::NoUpdate(_) => "The game's update is missing",
            Problem::UpdatedSave => "Your save needs the game's update",
            Problem::ReadOnly(..) => "The game can't save here",
            Problem::Failed(_) => "The game couldn't be started",
            Problem::Stopped(None) => "The game has ended",
            Problem::Stopped(Some(_)) => "The game stopped on an error",
        }
    }

    fn explanation(&self) -> String {
        match self {
            Problem::Ready => "The game and its files were found. Add more files first if you like, the game only starts when you press Play.".into(),
            Problem::NoGame => "This program doesn't come with the game. It needs the files from your own copy of Dragon Ball Fusions.".into(),
            Problem::Several => "There are several games in the roms folder and none of them is Dragon Ball Fusions.".into(),
            Problem::Choose => "The roms folder has Dragon Ball Fusions of more than one region. Each has a save, mods and cheats of its own. \
                You can change this later in Settings."
                .into(),
            Problem::Unreadable(file, why) => format!("{file}: {why}"),
            Problem::OtherGame(file) => format!("{file} is a different game. This program only plays Dragon Ball Fusions."),
            Problem::NoUpdate(None) => "The game was found, but not its update v2.2.0.".into(),
            Problem::NoUpdate(Some(found)) => format!("The game was found, but not a usable copy of its update v2.2.0. {found}"),
            Problem::UpdatedSave => "Your save was made with the update v2.2.0, and the game can't load it without that update. Add the update \
                to go on with this save, or start a new one: your old save is then moved to the save_backups folder, where it's never deleted."
                .into(),
            Problem::ReadOnly(folder, why) => format!(
                "Nothing can be written to {}, so your progress would be lost ({why}). Move the game to a folder of your own, not under Program Files, \
                 or allow writing to this one, then press Try again.",
                folder.display()
            ),
            Problem::Failed(why) | Problem::Stopped(Some(why)) => why.clone(),
            Problem::Stopped(None) => "Your save is kept.".into(),
        }
    }

    /// is it about files the player has to add
    fn about_files(&self) -> bool {
        !matches!(self, Problem::Stopped(_))
    }
}

/// the same text for the terminal, for runs without a window
impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}. {}", self.heading(), self.explanation())
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn ending(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}

/// where the game ends in a .3ds, .cci or .cxi file, and whether it says it's decrypted. Trimmed dumps end right there,
/// so the size the card had (Ncsd::image_size) says nothing
fn header(data: &[u8]) -> Option<(u64, bool)> {
    let start = if Ncsd::detect(data) { Ncsd::parse(data).ok()?.executable_partition().ok()?.offset } else { 0 };
    let game = NcchHeader::parse(data.get(start as usize..)?).ok()?;
    let end = (game.exefs_offset + game.exefs_size).max(game.romfs_offset + game.romfs_size);
    Some((start + end, game.is_decrypted()))
}

/// can the game keep its saves in this folder? It stops on an error of its own when it can't, somewhere in the middle
pub fn can_save(data: &Path) -> Result<(), Problem> {
    // a file really written, as Windows' read-only mark on a folder means nothing and rights are only known by trying
    let try_out = |folder: &Path| {
        let file = folder.join(format!("can_write_{}.tmp", std::process::id()));
        std::fs::create_dir_all(folder)?;
        std::fs::write(&file, b"test")?;
        std::fs::remove_file(&file)
    };
    [data.to_owned(), data.join("user")].iter().try_for_each(|folder| try_out(folder).map_err(|error| Problem::ReadOnly(folder.clone(), error.to_string())))
}

/// what is wrong with a game file, before the game is loaded from it, or which region's Dragon Ball Fusions it is
pub fn check(rom: &Path) -> Result<&'static Game, Problem> {
    let unreadable = |why: &str| Problem::Unreadable(file_name(rom), why.to_owned());
    match std::fs::metadata(rom) {
        Err(error) => return Err(unreadable(&error.to_string())),
        Ok(metadata) if metadata.len() == 0 => return Err(unreadable("The file is empty, copying it may have been cut short.")),
        Ok(_) => {}
    }
    let cut_short = || unreadable("The file is cut short, a part of the game is missing.");
    let encrypted = || unreadable("The file is encrypted, it has to be a decrypted one.");
    let image = RomImage::open(rom).map_err(|error| unreadable(&format!("The file can't be read ({error}).")))?;
    let header = header(image.data());
    // before anything reads further, w/ a part missing the game would start to a black screen
    if header.as_ref().is_some_and(|(end, _)| *end > image.len() as u64) {
        return Err(cut_short());
    }
    let decrypted = header.is_none_or(|(_, decrypted)| decrypted);
    let title = Title::load(rom).map_err(|error| match error {
        FsError::Encrypted(_) | FsError::EncryptedCia => encrypted(),
        // w/ the console's oldest encryption Zakuro goes on, and finds rubbish
        _ if !decrypted => encrypted(),
        FsError::UnreadableRomFs(_) => unreadable("The file is partly encrypted or damaged."),
        FsError::NotAGame(_) => unreadable("The file isn't a game."),
        error => unreadable(&format!("The file can't be read ({error}). It may be damaged or cut short.")),
    })?;
    match version::known(title.program_id()) {
        _ if title.code().is_err() && !decrypted => Err(encrypted()),
        _ if title.code().is_err() => Err(unreadable("The game's code can't be read from it, the file is damaged.")),
        Some(game) => Ok(game),
        None => Err(Problem::OtherGame(file_name(rom))),
    }
}

/// which region's update a .cia is and its version number, or what is wrong with it
fn check_update(path: &Path) -> Result<(&'static Game, u16), String> {
    let image = RomImage::open(path).map_err(|error| format!("it can't be read ({error})"))?;
    let cia = Cia::read(image.data()).map_err(|_| "it is damaged or cut short")?;
    if cia.kind() != TitleKind::Update {
        return Err("it isn't an update".into());
    }
    // an update has its game's lower half of the id
    let game = version::GAMES.iter().find(|game| game.id & 0xFFFF_FFFF == cia.title_id & 0xFFFF_FFFF);
    let game = game.ok_or("it is the update of a different game")?;
    let end = cia.contents.iter().filter_map(|content| Some(content.offset? + content.size)).max().unwrap_or(0);
    if end > image.len() as u64 {
        return Err("it is cut short, a part of it is missing".into());
    }
    if cia.contents.iter().any(|content| content.offset.is_some() && content.encrypted()) {
        return Err("it is encrypted, it has to be a decrypted one".into());
    }
    let update = Update::load(path).map_err(|error| format!("it can't be used ({error})"))?;
    if game.id == JAPANESE && update.version < NEWEST_JAPANESE_UPDATE {
        return Err("it is an older update, the game needs v2.2.0".into());
    }
    Ok((game, update.version))
}

/// the files with an update's ending in a folder, by name
fn updates_in(folder: &Path) -> Vec<PathBuf> {
    given_files::of(folder).into_iter().filter(|path| ending(path) == UPDATE_ENDING).collect()
}

fn folder_of(rom: &Path) -> &Path {
    rom.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// the game's update in the folder it's in, or why there is none (None when no file could be meant), for Problem::NoUpdate
pub fn update_beside(rom: &Path, game: &Game) -> Result<PathBuf, Option<String>> {
    let (mut newest, mut trouble): (Option<(u16, PathBuf)>, _) = (None, None);
    for path in updates_in(folder_of(rom)) {
        match check_update(&path) {
            Ok((of, number)) if of.id == game.id => {
                if newest.as_ref().is_none_or(|(known, _)| *known < number) {
                    newest = Some((number, path));
                }
            }
            Ok((of, _)) => trouble = trouble.or(Some(format!("{} is the update of the {} game.", file_name(&path), of.region))),
            Err(why) => trouble = Some(format!("{} can't be used: {why}.", file_name(&path))),
        }
    }
    newest.map(|(_, path)| path).ok_or(trouble)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    Good,
    Bad,
}
use Mark::{Bad, Good};

/// one line of the list of the player's files
#[derive(Debug, Clone, PartialEq)]
struct Checked {
    mark: Mark,
    /// it's in the list of the optional files: the game runs without it
    optional: bool,
    name: String,
    what: String,
}

/// US, EU or JP, as players write them
fn short(game: &Game) -> &'static str {
    match game.id {
        JAPANESE => "JP",
        version::EUROPEAN => "EU",
        _ => "US",
    }
}

/// a file's name and what check() or check_update() says about it
type CheckedGame = (String, Result<&'static Game, Problem>);
type CheckedUpdate = (String, Result<(&'static Game, u16), String>);

/// every file in the folder that could be meant for the game, whether it can be used and what it is, and what is missing.
/// rom is the game that would be played, None when there is none or the player has to choose
fn checklist(folder: &Path, rom: Option<&Path>) -> Vec<Checked> {
    let paths = given_files::of(folder);
    let archives: Vec<String> = paths.iter().filter(|path| ARCHIVES.contains(&ending(path).as_str())).map(|path| file_name(path)).collect();
    let games: Vec<CheckedGame> =
        paths.iter().filter(|path| GAME_ENDINGS.contains(&ending(path).as_str())).map(|path| (file_name(path), check(path))).collect();
    let updates: Vec<CheckedUpdate> = updates_in(folder).iter().map(|path| (file_name(path), check_update(path))).collect();
    let played = rom.and_then(|rom| Some((file_name(rom), check(rom).ok()?)));
    list(&archives, &games, &updates, played)
}

/// the lines for files that were checked, first those of the needed files, then those of the optional ones. The Japanese
/// files can be in both: they are the game when there's no other, and the uncensoring takes its files from them
fn list(archives: &[String], games: &[CheckedGame], updates: &[CheckedUpdate], played: Option<(String, &'static Game)>) -> Vec<Checked> {
    let mut rows = Vec::new();
    let mut row = |mark: Mark, optional: bool, name: String, what: String| rows.push(Checked { mark, optional, name, what });
    let game_line = |game: &Game| format!("The game ({})", short(game));
    let update_line = |game: &Game| format!("The update v2.2.0 ({})", short(game));
    let has_game = |id: u64| games.iter().any(|(_, game)| game.as_ref().is_ok_and(|game| game.id == id));
    let has_update = |id: u64| updates.iter().any(|(_, update)| update.as_ref().is_ok_and(|(of, _)| of.id == id));
    let no_game = !version::GAMES.iter().any(|game| has_game(game.id));
    let of_another_region = |has: &dyn Fn(u64) -> bool| version::GAMES.iter().any(|game| game.id != JAPANESE && has(game.id));
    // beside an American or European game the Japanese files aren't the needed ones, unless the Japanese game is played
    let for_originals = match &played {
        Some((_, played)) => played.id != JAPANESE,
        None if no_game => of_another_region(&has_update),
        None => of_another_region(&has_game),
    };
    let only_optional = |game: &Game| game.id == JAPANESE && for_originals;

    for name in archives {
        row(Bad, false, name.clone(), "unpack it first".into());
    }
    let mut listed: Vec<u64> = Vec::new();
    for (name, game) in games {
        match game {
            Ok(game) if only_optional(game) => {}
            Ok(game) => {
                let is_played = played.as_ref().is_some_and(|(played, _)| played == name);
                let another = !is_played && (listed.contains(&game.id) || played.as_ref().is_some_and(|(_, played)| played.id == game.id));
                listed.push(game.id);
                let note = match &played {
                    _ if another => ", another copy, not used",
                    Some(_) if !is_played => ", not played",
                    _ => "",
                };
                row(Good, false, game_line(game), format!("{name}{note}"));
            }
            Err(Problem::Unreadable(_, why)) => row(Bad, false, name.clone(), why.clone()),
            Err(_) => row(Bad, false, name.clone(), "a different game".into()),
        }
    }
    for (name, update) in updates {
        match update {
            Ok((of, _)) if only_optional(of) => {}
            // without a game yet, any region's update is as good as another
            Ok((of, _)) if no_game || has_game(of.id) => row(Good, false, update_line(of), name.clone()),
            Ok((of, _)) => row(Bad, false, update_line(of), format!("{name}, but the {} game isn't here", of.region)),
            Err(why) => row(Bad, false, name.clone(), why.clone()),
        }
    }
    if no_game {
        row(Bad, false, "The game".into(), "missing".into());
        if !version::GAMES.iter().any(|game| has_update(game.id)) {
            row(Bad, false, "The update v2.2.0".into(), "missing".into());
        }
    }
    for game in version::GAMES.iter().filter(|game| has_game(game.id) && !has_update(game.id) && !only_optional(game)) {
        if played.as_ref().is_none_or(|(_, played)| played.id == game.id) {
            row(Bad, false, update_line(game), "missing".into());
        }
    }

    // always listed, so it's never a question whether these files were found
    let japanese_game = games.iter().find(|(_, game)| game.as_ref().is_ok_and(|game| game.id == JAPANESE));
    let japanese_update = updates.iter().find(|(_, update)| update.as_ref().is_ok_and(|(of, _)| of.id == JAPANESE));
    for (what, file) in [("game", japanese_game.map(|(name, _)| name)), ("update v2.2.0", japanese_update.map(|(name, _)| name))] {
        match file {
            Some(name) => row(Good, true, format!("The Japanese {what} (JP)"), name.clone()),
            None => row(Bad, true, format!("The Japanese {what}"), "missing".into()),
        }
    }
    rows
}

/// files being copied into roms\ on a thread of its own
struct Adding {
    done: Receiver<Result<(), String>>,
    copied: Arc<AtomicU64>,
    total: u64,
}

#[derive(Default)]
pub struct SetupScreen {
    pub problem: Option<Problem>,
    /// the player's files as they were when the problem came up
    files: Vec<Checked>,
    /// the region of the game that would be played
    own: Option<&'static str>,
    /// the regions the player can play instead
    regions: Vec<&'static str>,
    adding: Option<Adding>,
    /// why the last files weren't added
    note: Option<String>,
    steam: ToSteam,
    /// the window about it over a running game, from the menu
    steam_asked: bool,
    /// the list for choosing files with a controller, while it's open
    browser: Option<FileBrowser>,
}

/// the Add to Steam button
#[derive(Default)]
enum ToSteam {
    #[default]
    Offered,
    /// the player is asked first, as Steam has to close for it
    Asked,
    /// tools\Add_To_Steam.bat is at work
    Running(Receiver<Result<String, String>>),
    Done(Result<String, String>),
}

/// the script that adds the game to Steam. None outside a release
fn steam_script() -> Option<PathBuf> {
    release::root().map(|root| root.join("tools").join("Add_To_Steam.bat")).filter(|script| cfg!(windows) && script.is_file())
}

/// does the game's menu offer it: not from a launcher, nor when Steam started the game, as closing Steam would end it
pub fn can_add_to_steam() -> bool {
    static CAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CAN.get_or_init(|| !release::launcher() && !on_linux() && std::env::var_os("SteamGameId").is_none() && steam_script().is_some())
}

/// does this Windows program run on Linux, in Wine or Steam's Proton? The script needs Windows' PowerShell
#[cfg(windows)]
fn on_linux() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(name: *const u8) -> isize;
        fn GetProcAddress(module: isize, name: *const u8) -> *const u8;
    }
    // only Wine's own ntdll has this function, it is how programs are meant to ask
    static WINE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WINE.get_or_init(|| unsafe { !GetProcAddress(GetModuleHandleA(c"ntdll.dll".as_ptr().cast()), c"wine_get_version".as_ptr().cast()).is_null() })
}

#[cfg(not(windows))]
fn on_linux() -> bool {
    false
}

/// runs the script without its window and says how it went
fn add_to_steam(script: &Path) -> Result<String, String> {
    let failed = |error: std::io::Error| format!("The game couldn't be added to Steam: {error}");
    // a file, not a pipe: the Steam that the script starts again could keep a pipe open for as long as it runs
    let output = std::env::temp_dir().join(format!("dbfusions_add_to_steam_{}.txt", std::process::id()));
    let file = std::fs::File::create(&output).map_err(failed)?;
    let mut command = std::process::Command::new(script);
    command.env("NOPAUSE", "1").env("DBF_CLOSE_STEAM", "1").stdin(std::process::Stdio::null());
    command.stdout(file).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000; // winbase.h
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let status = command.status();
    let said = std::fs::read(&output).map(|said| String::from_utf8_lossy(&said).into_owned()).unwrap_or_default();
    let _ = std::fs::remove_file(&output);
    steam_result(status.map_err(failed)?.success(), &said)
}

/// what the player is told about what the script said
fn steam_result(success: bool, said: &str) -> Result<String, String> {
    if success {
        let pictures = if said.contains("No art downloaded") { " Its library pictures couldn't be downloaded, add it again later to get them." } else { "" };
        return Ok(format!("Dragon Ball Fusions is in your Steam library now.{pictures}"));
    }
    let why = said.lines().map(str::trim).filter(|line| !line.is_empty()).next_back().unwrap_or("the script said nothing.");
    Err(format!("The game couldn't be added to Steam: {why}"))
}

impl SetupScreen {
    /// rom is the game that would be played, regions are those in roms\ that can be
    pub fn show(&mut self, problem: Problem, rom: Option<&Path>, regions: &[&'static str]) {
        let folder = rom.map(folder_of).filter(|folder| folder.is_dir()).map(Path::to_owned).or_else(release::roms_dir);
        let played = rom.filter(|_| problem != Problem::Choose);
        self.files = folder.filter(|_| problem.about_files()).map(|folder| checklist(&folder, played)).unwrap_or_default();
        self.own = played.and_then(release::title_id).and_then(version::known).map(|game| game.region);
        self.regions = regions.iter().copied().filter(|region| problem.about_files() && Some(*region) != self.own).collect();
        self.problem = Some(problem);
    }

    /// Add files with a controller: a list of our own, as the system's window doesn't take one
    pub fn browse(&mut self) {
        self.browser = Some(FileBrowser::new(GAME_ENDINGS.iter().copied().chain([UPDATE_ENDING]).collect()));
    }

    /// the controller's back button: false when there was nothing to go back from
    pub fn back(&mut self) -> bool {
        match &mut self.browser {
            Some(browser) => {
                if !browser.back() {
                    self.browser = None;
                }
                true
            }
            None => false,
        }
    }

    /// copies the player's files into roms\, they stay where they were
    pub fn add(&mut self, files: Vec<PathBuf>) {
        if self.adding.is_some() || files.is_empty() {
            return;
        }
        self.note = None;
        if given_files::named().is_some() {
            self.note = Some("The game's files are chosen in your launcher.".into());
            return;
        }
        let Some(folder) = release::roms_dir() else {
            self.note = Some("There's no roms folder and it couldn't be made.".into());
            return;
        };
        let files = match to_add(&files, &folder) {
            Ok(files) => files,
            Err(why) => {
                self.note = Some(why);
                return;
            }
        };
        let total = files.iter().filter_map(|(from, _)| Some(std::fs::metadata(from).ok()?.len())).sum();
        let (sender, done) = channel();
        let copied = Arc::new(AtomicU64::new(0));
        let counter = copied.clone();
        std::thread::spawn(move || {
            let result = files.iter().try_for_each(|(from, to)| copy(from, to, &counter).map_err(|error| format!("{} couldn't be copied: {error}", file_name(from))));
            let _ = sender.send(result);
        });
        self.adding = Some(Adding { done, copied, total });
    }

    /// true once when files were added, to check them all again
    pub fn added(&mut self) -> bool {
        let Some(adding) = &self.adding else { return false };
        let result = match adding.done.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("The files couldn't be copied.".into()),
            Ok(result) => result,
        };
        self.adding = None;
        match result {
            Ok(()) => true,
            Err(why) => {
                self.note = Some(why);
                false
            }
        }
    }

    pub fn ask_about_steam(&mut self) {
        self.steam_asked = true;
        // the click in the menu was the first one already. What runs goes on
        if !matches!(self.steam, ToSteam::Running(_)) {
            self.steam = ToSteam::Asked;
        }
    }

    /// the same over a running game: the first window doesn't come again after the first Play, and on a Steam Deck in Desktop Mode
    /// the controls only reach a game that Steam started (user 2026-12-29)
    pub fn steam_window(&mut self, ctx: &egui::Context) {
        if !self.steam_asked {
            return;
        }
        let mut open = true;
        egui::Window::new("Add to Steam").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).default_width(300.0).show(ctx, |ui| {
            ui.vertical_centered(|ui| self.steam_ui(ui));
            if matches!(self.steam, ToSteam::Done(Ok(_))) {
                ui.label("Save, quit, and start the game from Steam to play with its controller settings.");
            }
        });
        // "Don't add it" closes it too
        self.steam_asked = open && !matches!(self.steam, ToSteam::Offered);
    }

    /// the button that adds the game to Steam, the question before it and what came of it
    fn steam_ui(&mut self, ui: &mut egui::Ui) {
        if release::launcher() {
            return; // Steam wouldn't start it with the launcher's folder, where the saves are
        }
        if on_linux() {
            // started by Steam it's there already
            if std::env::var_os("SteamGameId").is_none() {
                ui.label(RichText::new("To add the game to Steam, run tools/Add_To_Steam.sh (on a Steam Deck in Desktop Mode).").weak());
            }
            return;
        }
        let Some(script) = steam_script() else { return };
        if let ToSteam::Running(done) = &self.steam {
            match done.try_recv() {
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.steam = ToSteam::Done(Err("The game couldn't be added to Steam.".into())),
                Ok(result) => self.steam = ToSteam::Done(result),
            }
        }
        match &self.steam {
            ToSteam::Offered | ToSteam::Done(_) => {
                if wide_button(ui, "Add to Steam") {
                    self.steam = ToSteam::Asked;
                }
                if let ToSteam::Done(result) = &self.steam {
                    let (text, color) = match result {
                        Ok(text) => (text, GREEN),
                        Err(text) => (text, ORANGE),
                    };
                    ui.label(RichText::new(text).color(color));
                }
            }
            ToSteam::Asked => {
                ui.label("If Steam is running, it is closed and started again for this. Close games you started from it first.");
                if wide_button(ui, "Yes, add the game to Steam") {
                    let (sender, done) = channel();
                    std::thread::spawn(move || sender.send(add_to_steam(&script)));
                    self.steam = ToSteam::Running(done);
                } else if wide_button(ui, "Don't add it") {
                    self.steam = ToSteam::Offered;
                }
            }
            ToSteam::Running(_) => {
                ui.label("Adding the game to Steam…");
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
    }

    /// covered: something else is open over it, which has the controller. hint: which of its buttons do what, when one is used
    pub fn ui(&mut self, ui: &mut egui::Ui, covered: bool, hint: Option<String>) -> Vec<Action> {
        let mut actions = Vec::new();
        let problem = self.problem.clone().unwrap_or(Problem::NoGame);
        if let Some(hint) = hint {
            egui::Panel::bottom("controller").show(ui, |ui| ui.label(RichText::new(hint).weak()));
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if covered {
                ui.disable();
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.set_max_width(560.0);
                    ui.add_space(24.0);
                    ui.label(RichText::new(release::NAME).weak());
                    ui.add_space(4.0);
                    if let Some(browser) = &mut self.browser {
                        ui.label(RichText::new("Add files").size(24.0).strong());
                        ui.add_space(8.0);
                        let chosen = browser.ui(ui, |ui, text| scrolled_to(ui.add_sized([520.0, 28.0], egui::Button::new(text).truncate())).clicked());
                        if chosen.is_some() {
                            self.browser = None;
                        }
                        if let Some(Chosen::File(file)) = chosen {
                            self.add(vec![file]);
                        }
                        ui.add_space(24.0);
                        return;
                    }
                    ui.label(RichText::new(problem.heading()).size(24.0).strong());
                    ui.add_space(8.0);
                    ui.label(problem.explanation());
                    if problem.about_files() {
                        instructions(ui, &self.files);
                    }
                    ui.add_space(14.0);
                    if let Some(adding) = &self.adding {
                        let part = adding.copied.load(Ordering::Relaxed) as f32 / adding.total.max(1) as f32;
                        ui.label("Copying your files into the roms folder…");
                        ui.add(egui::ProgressBar::new(part).show_percentage());
                        ui.ctx().request_repaint();
                    } else {
                        buttons(ui, &problem, self.own, &self.regions, &mut actions);
                        if problem.about_files() {
                            self.steam_ui(ui);
                        }
                        // it was alone in the window's corner (user 2026-12-30)
                        if crate::console_window::folder().is_some() && wide_button(ui, "Nintendo 3DS…") {
                            actions.push(Action::Console);
                        }
                        for (text, action) in [("Settings", Action::OpenSettings), ("Quit", Action::Quit)] {
                            if wide_button(ui, text) {
                                actions.push(action);
                            }
                        }
                    }
                    if let Some(note) = &self.note {
                        ui.add_space(10.0);
                        ui.label(RichText::new(note).color(ORANGE));
                    }
                    ui.add_space(24.0);
                });
            });
        });
        actions
    }
}

const GREEN: Color32 = Color32::from_rgb(100, 200, 110);
const RED: Color32 = Color32::from_rgb(235, 95, 85);
const GREY: Color32 = Color32::from_rgb(165, 165, 165);
const ORANGE: Color32 = Color32::from_rgb(240, 150, 90);

fn wide_button(ui: &mut egui::Ui, text: &str) -> bool {
    scrolled_to(ui.add_sized([260.0, 30.0], egui::Button::new(text))).clicked()
}

/// the window scrolls to a button that a controller or the arrow keys come to
fn scrolled_to(button: egui::Response) -> egui::Response {
    if button.gained_focus() {
        button.scroll_to_me(Some(egui::Align::Center));
    }
    button
}

fn instructions(ui: &mut egui::Ui, files: &[Checked]) {
    ui.add_space(14.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new("What it needs").strong());
            ui.label("The game: Dragon Ball Fusions, American, European or Japanese. A decrypted .3ds, .cci or .cxi file.");
            ui.label("Its update v2.2.0, of the same region. A decrypted .cia file.");
            ui.add_space(10.0);
            ui.label(RichText::new("Your files").strong());
            file_list(ui, files.iter().filter(|file| !file.optional));
            ui.add_space(10.0);
            ui.label("Optional, for the complete uncensoring of the American or European game: the Japanese game and its update v2.2.0 as well.");
            ui.add_space(10.0);
            ui.label(RichText::new("Optional").strong());
            file_list(ui, files.iter().filter(|file| file.optional));
            ui.add_space(10.0);
            ui.label(if given_files::named().is_some() {
                "These files were chosen in your launcher. Close the game and choose others there."
            } else {
                "Press Add files, drop them on this window, or put them in the roms folder yourself. The names don't matter."
            });
        });
    });
}

fn file_list<'a>(ui: &mut egui::Ui, files: impl Iterator<Item = &'a Checked>) {
    for file in files {
        // a word besides the colour, for those who can't tell them apart
        let (color, mark) = match file.mark {
            Good => (GREEN, "OK"),
            Bad if file.optional => (GREY, "X"),
            Bad => (RED, "X"),
        };
        ui.horizontal_wrapped(|ui| {
            ui.add_sized([24.0, 18.0], egui::Label::new(RichText::new(mark).color(color).strong()));
            ui.label(RichText::new(format!("{}: {}", file.name, file.what)).color(color));
        });
    }
}

fn buttons(ui: &mut egui::Ui, problem: &Problem, own: Option<&str>, regions: &[&'static str], actions: &mut Vec<Action>) {
    let mut wide = |ui: &mut egui::Ui, text: &str, action: Action| {
        if wide_button(ui, text) {
            actions.push(action);
        }
    };
    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
    if *problem == Problem::Ready {
        wide(ui, &own.map_or("Play".into(), |region| format!("Play the {region} game")), Action::Start);
    }
    for &region in regions.iter().filter(|_| problem.about_files()) {
        let instead = if *problem == Problem::Choose { "" } else { " instead" };
        wide(ui, &format!("Play the {region} game{instead}"), Action::PlayRegion(region));
    }
    if problem.about_files() {
        // files that were named are chosen where they were named
        if given_files::named().is_none() {
            wide(ui, "Add files…", Action::AddFiles);
            wide(ui, "Open the roms folder", Action::ShowRoms);
        }
        wide(ui, if *problem == Problem::Ready { "Check again" } else { "Try again" }, Action::CheckFiles);
    } else {
        wide(ui, "Start the game again", Action::Start);
    }
    if *problem == Problem::UpdatedSave {
        wide(ui, "Back up the save and start a new one", Action::NewSave);
    }
    if matches!(problem, Problem::NoUpdate(_)) {
        wide(ui, "Play without the update", Action::PlayWithoutUpdate);
        ui.label(RichText::new("The game then has less in it, and it can't load a save made with the update.").weak());
    }
}

/// which files go where, or why they can't be added. Those in the folder already are left out
fn to_add(files: &[PathBuf], folder: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let mut found = Vec::new();
    for file in files {
        let kind = ending(file);
        if !GAME_ENDINGS.contains(&kind.as_str()) && kind != UPDATE_ENDING {
            let unpack = if ARCHIVES.contains(&kind.as_str()) { " Unpack it first." } else { "" };
            return Err(format!("{} isn't a .3ds, .cci, .cxi or .cia file.{unpack}", file_name(file)));
        }
        let to = folder.join(file_name(file));
        if to.exists() {
            let same = |one: &Path, other: &Path| Some(std::fs::canonicalize(one).ok()? == std::fs::canonicalize(other).ok()?);
            if same(file, &to) == Some(true) {
                continue;
            }
            return Err(format!("There's already a {} in the roms folder. Delete that one first if it should be replaced.", file_name(file)));
        }
        found.push((file.clone(), to));
    }
    Ok(found)
}

/// copies under another name first, so a copy cut short is never taken for a game
fn copy(from: &Path, to: &Path, copied: &AtomicU64) -> std::io::Result<()> {
    use std::io::{Read, Write};
    let mut partial = to.as_os_str().to_owned();
    partial.push(UNFINISHED);
    let partial = PathBuf::from(partial);
    let result = (|| {
        let (mut input, mut output) = (std::fs::File::open(from)?, std::fs::File::create(&partial)?);
        let mut buffer = vec![0; 4 << 20];
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            output.write_all(&buffer[..read])?;
            copied.fetch_add(read as u64, Ordering::Relaxed);
        }
        output.sync_all()?;
        drop(output);
        std::fs::rename(&partial, to)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dbf_setup_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("roms")).unwrap();
        dir
    }

    #[test]
    fn a_folder_that_cant_be_written_to_is_named() {
        let folder = folder("can_save");
        assert_eq!(can_save(&folder), Ok(()));
        for place in [folder.clone(), folder.join("user")] {
            assert!(std::fs::read_dir(place).unwrap().flatten().all(|entry| entry.path().is_dir()), "the test file is still there");
        }
        // a file where the folder has to be can't be written into in any system
        std::fs::remove_dir_all(folder.join("user")).unwrap();
        std::fs::write(folder.join("user"), "a file").unwrap();
        let problem = can_save(&folder).unwrap_err();
        assert!(matches!(&problem, Problem::ReadOnly(named, _) if *named == folder.join("user")), "{problem:?}");
        assert!(problem.to_string().starts_with("The game can't save here. "));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn files_that_are_no_game_are_told_apart() {
        let dir = folder("check");
        assert!(matches!(check(&dir.join("none.3ds")), Err(Problem::Unreadable(..))));
        // a .cxi whose RomFS would start at 0x4000 and is 0x200 long; offsets are in units of 0x200
        let mut cut = vec![0; 0x4000];
        cut[0x100..0x104].copy_from_slice(b"NCCH");
        cut[0x1B0] = 0x20;
        cut[0x1B4] = 1;
        assert_eq!(header(&cut), Some((0x4200, false)));
        for (name, data) in [("empty.3ds", vec![]), ("junk.3ds", vec![7; 0x4000]), ("cut.cxi", cut)] {
            std::fs::write(dir.join(name), data).unwrap();
            let Err(Problem::Unreadable(file, _)) = check(&dir.join(name)) else { panic!("{name} was taken for a game") };
            assert_eq!(file, name);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_update_that_cant_be_used_is_named() {
        let dir = folder("update");
        let (rom, game) = (dir.join("game.3ds"), &version::GAMES[0]);
        assert_eq!(update_beside(&rom, game), Err(None));
        std::fs::write(dir.join("update.cia"), [7; 0x4000]).unwrap();
        assert!(update_beside(&rom, game).unwrap_err().unwrap().starts_with("update.cia"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_list_has_every_file_and_what_is_missing() {
        let dir = folder("list");
        let names = |rows: &[Checked], optional: bool| rows.iter().filter(|row| row.optional == optional).map(|row| row.name.clone()).collect::<Vec<_>>();
        let rows = checklist(&dir, None);
        assert_eq!(names(&rows, false), ["The game", "The update v2.2.0"]);
        assert_eq!(names(&rows, true), ["The Japanese game", "The Japanese update v2.2.0"]);
        for name in ["b.3ds", "a.zip", "c.cia", "notes.txt"] {
            std::fs::write(dir.join(name), [7; 0x4000]).unwrap();
        }
        let rows = checklist(&dir, Some(&dir.join("b.3ds")));
        assert_eq!(names(&rows, false), ["a.zip", "b.3ds", "c.cia", "The game", "The update v2.2.0"]);
        assert!(rows.iter().all(|row| row.mark == Bad));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_the_steam_script_said_is_told() {
        assert_eq!(steam_result(true, "someone: added Dragon Ball Fusions\r\nDone.").unwrap(), "Dragon Ball Fusions is in your Steam library now.");
        assert!(steam_result(true, "  No art downloaded. The shortcut works").unwrap().contains("pictures couldn't be downloaded"));
        let why = steam_result(false, "Getting the art\r\nCould not find Steam. Start Steam and log in once first.\r\n\r\n").unwrap_err();
        assert_eq!(why, "The game couldn't be added to Steam: Could not find Steam. Start Steam and log in once first.");
        assert!(steam_result(false, "").is_err());
    }

    #[test]
    fn japanese_files_count_in_both_lists() {
        let of = |id: u64| version::GAMES.iter().find(|game| game.id == id).unwrap();
        let (us, jp) = (of(version::AMERICAN), of(JAPANESE));
        let game = |name: &str, game: &'static Game| -> CheckedGame { (name.to_owned(), Ok(game)) };
        let update = |name: &str, game: &'static Game| -> CheckedUpdate { (name.to_owned(), Ok((game, NEWEST_JAPANESE_UPDATE))) };
        let lines = |rows: &[Checked], optional: bool| {
            let line = |row: &Checked| format!("{} {}: {}", if row.mark == Good { "OK" } else { "X" }, row.name, row.what);
            rows.iter().filter(|row| row.optional == optional).map(line).collect::<Vec<_>>()
        };
        let optional = ["OK The Japanese game (JP): j.3ds", "OK The Japanese update v2.2.0 (JP): j.cia"];
        // only the Japanese files, added first
        let rows = list(&[], &[game("j.3ds", jp)], &[update("j.cia", jp)], Some(("j.3ds".into(), jp)));
        assert_eq!(lines(&rows, false), ["OK The game (JP): j.3ds", "OK The update v2.2.0 (JP): j.cia"]);
        assert_eq!(lines(&rows, true), optional);
        // the American game with them: still to choose, and chosen
        let (games, updates) = ([game("j.3ds", jp), game("u.3ds", us)], [update("j.cia", jp), update("u.cia", us)]);
        for played in [None, Some(("u.3ds".to_owned(), us))] {
            let rows = list(&[], &games, &updates, played);
            assert_eq!(lines(&rows, false), ["OK The game (US): u.3ds", "OK The update v2.2.0 (US): u.cia"]);
            assert_eq!(lines(&rows, true), optional);
        }
        // the Japanese game chosen beside the American one
        let rows = list(&[], &games, &updates, Some(("j.3ds".into(), jp)));
        assert_eq!(lines(&rows, false)[..2], ["OK The game (JP): j.3ds", "OK The game (US): u.3ds, not played"]);
        assert_eq!(lines(&rows, true), optional);
        // the American game alone
        let rows = list(&[], &games[1..], &[], Some(("u.3ds".into(), us)));
        assert_eq!(lines(&rows, false), ["OK The game (US): u.3ds", "X The update v2.2.0 (US): missing"]);
        assert_eq!(lines(&rows, true), ["X The Japanese game: missing", "X The Japanese update v2.2.0: missing"]);
    }

    /// against the player's real files: DBF_ROMS=<folder with a game and its update>
    #[test]
    #[ignore]
    fn real_files_are_all_green() {
        let dir = PathBuf::from(std::env::var("DBF_ROMS").unwrap());
        for found in release::regions(&dir) {
            assert!(found.usable);
            let rows = checklist(&dir, Some(&found.path));
            println!("{}: {rows:#?}", found.game.region);
            assert!(rows.len() >= 2 && rows.iter().all(|row| row.mark != Bad || row.optional));
            let of_the_game = format!("The game ({})", short(found.game));
            assert!(rows.iter().any(|row| !row.optional && row.name == of_the_game && row.what == file_name(&found.path)));
        }
        println!("to choose: {:#?}", checklist(&dir, None));
    }

    #[test]
    fn files_are_copied_and_never_replaced() {
        let dir = folder("add");
        let (roms, game) = (dir.join("roms"), dir.join("game.3ds"));
        std::fs::write(&game, "game").unwrap();
        assert!(to_add(&[dir.join("game.zip")], &roms).unwrap_err().contains("Unpack"));
        let files = to_add(std::slice::from_ref(&game), &roms).unwrap();
        let copied = AtomicU64::new(0);
        copy(&files[0].0, &files[0].1, &copied).unwrap();
        assert_eq!((std::fs::read(roms.join("game.3ds")).unwrap(), copied.into_inner()), (b"game".to_vec(), 4));
        assert!(to_add(&[game], &roms).unwrap_err().contains("already"));
        assert_eq!(to_add(&[roms.join("game.3ds")], &roms), Ok(Vec::new()));
        assert_eq!(std::fs::read_dir(&roms).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

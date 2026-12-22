//! the mod loader: a program and window of its own for mod_window.rs, started by a double click or from the game's menu
//! it and the running game know of each other through loader/mod_session.rs
//! fix_zakuro.py puts this file into the port's copy of Zakuro, the program is src/bin/mod_loader.rs

mod steam;
pub(crate) mod voice_player;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};
use zakuro_common::Screen;
use zakuro_core::mods::packages::{library, profiles, recipes, session, game};
use zakuro_gpu::{Overlay, PresentError, RendererKind, ScreenImage};

use crate::character_page::{CharacterAction, CharacterPage, Source};
use crate::convert_page::{ConvertAction, ConvertPage};
use crate::gui::Gui;
use crate::mod_window::{ModAction, ModWindow, ProfileAction};
use crate::present::Backend;

const TITLE: &str = "DBFusions Mod Loader";
const PROGRAM: &str = "DBFusions Mod Loader.exe";
const GAME_PROGRAM: &str = "DragonBallFusions.exe";
/// in the mods folder while a converted mod is installed; not a .zip, so it is never taken for a mod
const CONVERTED: &str = "converted.tmp";
/// how often it looks whether the game runs, or another start of it wants this window
const LOOK: Duration = Duration::from_millis(500);

/// where everything is, from the command line or the folders the release has
struct Places {
    data_dir: PathBuf,
    game: Option<PathBuf>,
    rom: Option<PathBuf>,
    /// a mod's download to convert: it was dropped on the program
    download: Option<PathBuf>,
}

/// the folder this program is in, and those the release has beside it
fn folders() -> Vec<PathBuf> {
    let own = std::env::current_exe().ok().and_then(|path| path.parent().map(Path::to_owned));
    // tools\: the loader's place in the release beside the game (release.rs);
    // game\: the older layout
    own.into_iter().flat_map(|own| [own.clone(), own.join("tools"), own.join("game"), own.parent().unwrap_or(&own).to_owned()]).collect()
}

// the release's folders (roms\, a portable documents\) are in release.rs, the game uses the same
use crate::release::{documents_data_dir as usual_data_dir, rom_in};

impl Places {
    fn find() -> Result<Places, String> {
        let (mut data, mut game, mut rom, mut download) = (None, None, None, None);
        let mut words = std::env::args_os().skip(1);
        while let Some(word) = words.next() {
            let place = match word.to_str() {
                Some("--data") => &mut data,
                Some("--game") => &mut game,
                Some("--rom") => &mut rom,
                _ if Path::new(&word).exists() => {
                    download = Some(PathBuf::from(word));
                    continue;
                }
                _ => return Err(format!("unknown option {word:?}; there are --data <folder>, --game <program>, --rom <game> and a mod to convert")),
            };
            *place = Some(PathBuf::from(words.next().ok_or_else(|| format!("{word:?} needs a path"))?));
        }
        let game = game.or_else(|| folders().into_iter().map(|folder| folder.join(GAME_PROGRAM)).find(|path| path.is_file()));
        // the region the player chose in the game, when there are several
        let region = crate::settings::Settings::load().region;
        let rom = rom.or_else(|| rom_in(game.as_ref()?.parent()?, region.as_deref())).or_else(|| crate::release::rom(region.as_deref()));
        if let Some(id) = rom.as_deref().and_then(crate::release::title_id) {
            crate::version::set_game(id);
        }
        let data_dir = data.map(crate::release::or_portable).or_else(crate::release::data_dir).or_else(usual_data_dir).ok_or("the Documents folder can't be found, start with --data <folder>")?;
        Ok(Places { data_dir, game, rom, download })
    }

    fn start_game(&self, data_dir: &Path) -> Result<String, String> {
        let (Some(game), Some(rom)) = (&self.game, &self.rom) else {
            return Err(format!("{GAME_PROGRAM} and the game's .3ds must be beside this program or in its game folder"));
        };
        if steam::start(game, data_dir) {
            return Ok("Steam is starting the game.".to_string());
        }
        let folder = game.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let started = std::process::Command::new(game).current_dir(folder).arg("--data").arg(data_dir).arg(rom).spawn();
        started.map(|_| "The game is starting.".to_string()).map_err(|error| format!("{}: {error}", game.display()))
    }
}

/// Windows only lets the program in front give the front away, the open loader can't take it by itself
#[cfg(windows)]
fn let_others_come_to_front() {
    #[link(name = "user32")]
    extern "system" {
        fn AllowSetForegroundWindow(process: u32) -> i32;
    }
    const ASFW_ANY: u32 = u32::MAX; // winuser.h
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

#[cfg(not(windows))]
fn let_others_come_to_front() {}

/// for the game's menu: opens the loader for this game, or brings the open one to the front
pub fn open(data_dir: &Path, rom: Option<&Path>) -> Result<(), String> {
    if session::is_loader_open(data_dir) {
        let_others_come_to_front();
        return session::show_loader(data_dir, None);
    }
    let Some(program) = folders().into_iter().map(|folder| folder.join(PROGRAM)).find(|path| path.is_file()) else {
        return Err(format!("{PROGRAM} is missing, it belongs beside the game's program."));
    };
    let mut command = std::process::Command::new(&program);
    command.arg("--data").arg(data_dir);
    // the program takes the code of the player's version of the game itself
    if let Some(game) = crate::release::main_program().or_else(|| std::env::current_exe().ok()) {
        command.arg("--game").arg(game);
    }
    if let Some(rom) = rom {
        // it may be relative to the folder the game was started in
        command.arg("--rom").arg(std::path::absolute(rom).unwrap_or_else(|_| rom.to_owned()));
    }
    command.spawn().map(drop).map_err(|error| format!("{}: {error}", program.display()))
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Mods,
    Convert,
    Characters,
    Options,
}

struct Loader {
    places: Places,
    window_content: ModWindow,
    converter: ConvertPage,
    characters: CharacterPage,
    page: Page,
    last_look: Instant,
    /// the hidden game that takes the photos for the lists was started, once per run (photo_maker.rs)
    asked_photos: bool,
    gui: Option<Gui>,
    // before window: its surface has to go first
    backend: Option<Backend>,
    window: Option<Window>,
    error: Option<String>,
}

/// the program
pub fn run() {
    let result = Places::find().and_then(|places| {
        let own_lock = session::open_loader(&places.data_dir);
        if own_lock.is_none() && session::is_loader_open(&places.data_dir) {
            let_others_come_to_front();
            let download = places.download.as_deref().map(|path| std::path::absolute(path).unwrap_or_else(|_| path.to_owned()));
            return session::show_loader(&places.data_dir, download.as_deref());
        }
        let event_loop = EventLoop::new().map_err(|error| error.to_string())?;
        let mut loader = Loader {
            window_content: ModWindow::new(&places.data_dir),
            converter: ConvertPage::default(),
            characters: CharacterPage::new(&places.data_dir),
            places,
            page: Page::Mods,
            last_look: Instant::now(),
            asked_photos: false,
            gui: None,
            backend: None,
            window: None,
            error: None,
        };
        if let Some(download) = loader.places.download.take() {
            loader.page = Page::Convert;
            loader.open_download(download);
        }
        event_loop.run_app(&mut loader).map_err(|error| error.to_string())?;
        loader.error.map_or(Ok(()), Err)
    });
    if let Err(error) = result {
        // there is no console
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(TITLE).set_description(error).show();
        std::process::exit(1);
    }
}

fn zips(title: &str) -> rfd::FileDialog {
    rfd::FileDialog::new().set_title(title).add_filter("Zip", &["zip"])
}

/// what was clicked in a frame
#[derive(Default)]
struct Clicked {
    actions: Vec<ModAction>,
    convert: Option<ConvertAction>,
    character: Option<CharacterAction>,
    start: bool,
}

impl Loader {
    fn pages(&mut self, ui: &mut egui::Ui) -> Clicked {
        let Clicked { mut actions, mut convert, mut character, mut start } = Clicked::default();
        let before = self.page;
        egui::Panel::top("pages").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (page, name) in [(Page::Mods, "Mods"), (Page::Convert, "Convert a mod"), (Page::Characters, "Characters"), (Page::Options, "Features and profiles")] {
                    ui.selectable_value(&mut self.page, page, name);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.window_content.is_game_running() {
                        ui.weak("The game is running.");
                    } else {
                        start = ui.button("Start the game").clicked();
                    }
                    if let (_, Some(profile)) = profiles::of(self.window_content.data_dir()) {
                        ui.label(format!("Profile: {profile}"));
                    }
                });
            });
            actions.extend(self.window_content.news(ui));
            ui.add_space(4.0);
        });
        if self.page == Page::Characters && before != self.page {
            self.look_at_others();
            // names for the look and model mods; only a game that is known, the page doesn't ask for one by itself
            if let Some(rom) = self.places.rom.clone() {
                self.characters.read_game_soon(rom);
            }
        }
        egui::CentralPanel::default().show(ui, |ui| {
            match self.page {
                Page::Mods => actions.extend(self.window_content.mods_page(ui)),
                Page::Convert => convert = self.converter.show(ui),
                Page::Characters => character = self.characters.show(ui),
                Page::Options => actions.extend(self.window_content.options_page(ui)),
            }
        });
        Clicked { actions, convert, character, start }
    }

    /// the game, asked for when it isn't known
    fn rom(&mut self) -> Option<PathBuf> {
        if self.places.rom.is_none() {
            let picker = rfd::FileDialog::new().set_title("The game, its update has to be beside it");
            self.places.rom = picker.add_filter("Game", &["3ds", "cci", "cxi"]).pick_file();
        }
        self.places.rom.clone()
    }

    fn open_download(&mut self, source: PathBuf) {
        if let Some(rom) = self.rom() {
            self.converter.open(source, rom);
        }
    }

    fn edit(&mut self, source: Source) {
        self.page = Page::Characters;
        self.look_at_others();
        if let Some(rom) = self.rom() {
            self.characters.open(source, rom);
        }
    }

    /// the installed mods, for the character editor
    fn look_at_others(&mut self) {
        match library::others(self.window_content.data_dir()) {
            Ok(others) => self.characters.set_others(others),
            Err(error) => self.window_content.tell(Err(error)),
        }
    }

    /// the character editor's page asks for files here, after the frame
    fn character(&mut self, action: CharacterAction) {
        match action {
            CharacterAction::New => self.edit(Source::New),
            CharacterAction::ChooseZip => {
                if let Some(zip) = zips("The mod to change").pick_file() {
                    self.edit(Source::Zip(zip));
                }
            }
            CharacterAction::Edit(id) => {
                // a mod that is open already has its tab
                if self.characters.show_tab_of(&id) {
                    self.page = Page::Characters;
                    return;
                }
                match library::zip_of(self.window_content.data_dir(), &id) {
                    Ok((zip, _)) => self.edit(Source::Installed(zip)),
                    Err(error) => self.window_content.tell(Err(error)),
                }
            }
            CharacterAction::Save => {
                let Some(name) = self.characters.file_name() else { return };
                if let Some(out) = zips("Save the mod package").set_file_name(name).save_file() {
                    self.characters.save(out, false);
                }
            }
            CharacterAction::Install => {
                let folder = self.window_content.data_dir().join("mods");
                match std::fs::create_dir_all(&folder) {
                    Ok(()) => self.characters.save(folder.join(CONVERTED), true),
                    Err(error) => self.window_content.tell(Err(format!("The mods folder can't be made: {error}"))),
                }
            }
        }
    }

    /// the converter's page asks for files here, after the frame
    fn convert(&mut self, action: ConvertAction) {
        match action {
            ConvertAction::ChooseFile | ConvertAction::ChooseFolder => {
                let chosen = if action == ConvertAction::ChooseFile {
                    rfd::FileDialog::new().set_title("The mod's download").add_filter("Downloads", &["zip", "rar", "7z"]).pick_file()
                } else {
                    rfd::FileDialog::new().set_title("The mod's folder").pick_folder()
                };
                let Some(source) = chosen else { return };
                self.open_download(source);
            }
            ConvertAction::ChooseTables => {
                let picker = rfd::FileDialog::new().set_title("The mod with the parts").add_filter("Mod or root.jarc", &["zip", "jarc"]);
                if let Some(path) = picker.pick_file() {
                    self.converter.set_tables(path);
                }
            }
            ConvertAction::Save => {
                let Some(name) = self.converter.file_name() else { return };
                if let Some(out) = zips("Save the mod package").set_file_name(name).save_file() {
                    self.converter.convert(out, false);
                }
            }
            ConvertAction::Install => {
                let folder = self.window_content.data_dir().join("mods");
                match std::fs::create_dir_all(&folder) {
                    Ok(()) => self.converter.convert(folder.join(CONVERTED), true),
                    Err(error) => self.window_content.tell(Err(format!("The mods folder can't be made: {error}"))),
                }
            }
        }
    }

    /// a package is done: into the mods with it, or a word about where it is
    fn take_converted(&mut self) {
        let Some((zip, install)) = self.converter.finished().or_else(|| self.characters.finished()) else { return };
        if install {
            self.window_content.act(ModAction::Install { zips: vec![zip.clone()], older: false });
            let _ = std::fs::remove_file(&zip);
            self.look_at_others();
        } else {
            self.window_content.tell(Ok(format!("The package is {}.", zip.display())));
        }
    }

    /// asks for files where one is needed, the rest is done by the window's content
    fn act(&mut self, action: ModAction) {
        let data_dir = self.window_content.data_dir().to_owned();
        match action {
            ModAction::Choose => {
                let Some(zips) = zips("Mods to install").pick_files() else { return };
                let (recipes, packages): (Vec<_>, Vec<_>) = zips.into_iter().partition(|zip| recipes::is_recipe(zip));
                let mut failed = None;
                if !packages.is_empty() || recipes.is_empty() {
                    self.window_content.act(ModAction::Install { zips: packages, older: false });
                }
                for recipe in recipes {
                    if let Err(error) = self.install_recipe(&recipe, &data_dir) {
                        failed = Some(error);
                    }
                }
                if let Some(error) = failed {
                    self.window_content.tell(Err(error));
                }
            }
            ModAction::Folder => {
                // loose files go in the game's own folder in there
                let game = zakuro_core::mods::dir(&data_dir, game());
                match std::fs::create_dir_all(game.join("romfs")) {
                    Ok(()) => crate::show_folder(&data_dir.join("mods")),
                    Err(error) => self.window_content.tell(Err(format!("The mods folder can't be made: {error}"))),
                }
            }
            ModAction::SaveRecipe { id, name } => {
                let Some(target) = zips("Save the recipe").set_file_name(format!("{name}-recipe.zip")).save_file() else { return };
                self.window_content.tell(recipes::save(&data_dir, &id, &target));
            }
            ModAction::Edit { id } => self.character(CharacterAction::Edit(id)),
            ModAction::Profile(ProfileAction::Export(name)) => {
                let Some(target) = zips("Export the profile").set_file_name(format!("{name}-profile.zip")).save_file() else { return };
                self.window_content.tell(profiles::export(&data_dir, &name, &target));
            }
            ModAction::Profile(ProfileAction::Import) => {
                let Some(zip) = zips("A profile's zip").pick_file() else { return };
                match profiles::import(&profiles::of(&data_dir).0, &zip) {
                    Ok(name) => {
                        self.window_content.act(ModAction::Profile(ProfileAction::Use(Some(name.clone()))));
                        self.window_content.tell(Ok(format!("{name} is imported and chosen.")));
                    }
                    Err(error) => self.window_content.tell(Err(error)),
                }
            }
            action => self.window_content.act(action),
        }
    }

    /// a recipe has none of the mod's files, they come from the download the player has
    fn install_recipe(&mut self, recipe: &Path, data_dir: &Path) -> Result<(), String> {
        let about = recipes::about(recipe)?;
        let title = format!("{}: choose the original download", about.name);
        let picker = rfd::FileDialog::new().set_title(title).add_filter("Downloads", &["zip", "rar", "7z"]);
        let Some(download) = picker.pick_file() else {
            let source = if about.source.is_empty() { String::new() } else { format!(", from {}", about.source) };
            return Err(format!("{} is a recipe, it needs the mod's original download{source}.", about.name));
        };
        let finished = data_dir.join("mods").join("recipe.tmp");
        std::fs::create_dir_all(data_dir.join("mods")).map_err(|error| error.to_string())?;
        let result = recipes::complete(recipe, &download, &finished);
        if result.is_ok() {
            self.window_content.act(ModAction::Install { zips: vec![finished.clone()], older: false });
        }
        let _ = std::fs::remove_file(&finished);
        result
    }

    /// the player started it again, maybe with a download to convert
    fn come_to_front(&mut self, download: Option<PathBuf>) {
        if let Some(window) = &self.window {
            crate::present::bring_to_front(window);
        }
        if let Some(download) = download {
            self.page = Page::Convert;
            self.open_download(download);
        }
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        if self.last_look.elapsed() >= LOOK {
            self.last_look = Instant::now();
            self.window_content.look_at_game();
            // a running game takes them itself
            if let (false, false, Some(game), Some(rom)) =
                (self.asked_photos, self.window_content.is_game_running(), &self.places.game, &self.places.rom)
            {
                self.asked_photos = true;
                crate::photo_maker::start(game, self.window_content.data_dir(), rom);
            }
        }
        self.take_converted();
        // gui and window go out of self for the frame, the pages need the rest
        let Some(mut gui) = self.gui.take() else { return };
        // a frame can be laid out more than once
        let mut clicked = Clicked::default();
        let window = self.window.take();
        let overlay = window.as_ref().map(|window| {
            gui.frame(window, |ui| {
                let now = self.pages(ui);
                clicked.actions.extend(now.actions);
                clicked.convert = clicked.convert.take().or(now.convert);
                clicked.character = clicked.character.take().or(now.character);
                clicked.start |= now.start;
            })
        });
        self.window = window;
        self.gui = Some(gui);
        if let Some(overlay) = overlay {
            if let Err(error) = self.present(&overlay) {
                self.error = Some(error);
                event_loop.exit();
                return;
            }
        }
        for action in clicked.actions {
            self.act(action);
        }
        if let Some(action) = clicked.convert {
            self.convert(action);
        }
        if let Some(action) = clicked.character {
            self.character(action);
        }
        if clicked.start {
            let started = self.places.start_game(self.window_content.data_dir());
            self.window_content.tell(started);
        }
    }

    /// the presenters draw the interface over the console's screens, which stay black here
    fn present(&mut self, overlay: &Overlay) -> Result<(), String> {
        let Some(backend) = &mut self.backend else { return Ok(()) };
        let pixels = Arc::new(Vec::new());
        let blank = |screen: Screen| ScreenImage { width: screen.width(), height: screen.height(), pixels: &pixels, gpu: None };
        match backend.present(blank(Screen::Top), blank(Screen::Bottom), blank(Screen::Top), overlay) {
            Ok(()) | Err(PresentError::OutOfDate) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

impl ApplicationHandler for Loader {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(TITLE)
            .with_window_icon(crate::window_icon::window_icon())
            .with_inner_size(LogicalSize::new(760.0, 640.0))
            .with_min_inner_size(LogicalSize::new(480.0, 320.0));
        let created = Backend::create(event_loop, attributes.clone(), RendererKind::OpenGl)
            .or_else(|_| Backend::create(event_loop, attributes, RendererKind::Vulkan));
        match created {
            Ok((window, backend)) => {
                self.gui = Some(Gui::new(&window));
                window.request_redraw();
                self.window = Some(window);
                self.backend = Some(backend);
            }
            Err(error) => {
                self.error = Some(format!("the window can't be opened: {error}"));
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let (Some(gui), Some(window), Some(backend)) = (&mut self.gui, &self.window, &mut self.backend) else { return };
        gui.event(window, &event);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.draw(event_loop),
            WindowEvent::Resized(size) => {
                backend.resize(size.width, size.height);
                window.request_redraw();
            }
            _ => window.request_redraw(),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // not in draw(): a minimized window isn't drawn
        if let Some(download) = session::loader_wanted(self.window_content.data_dir()) {
            self.come_to_front(download);
        }
        let (Some(gui), Some(window)) = (&self.gui, &self.window) else { return };
        let is_moving = gui.ctx.has_requested_repaint();
        if is_moving || self.last_look.elapsed() >= LOOK {
            window.request_redraw();
        }
        let wait = if is_moving { Duration::from_millis(16) } else { LOOK };
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + wait));
    }
}

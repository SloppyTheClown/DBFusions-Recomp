"""What the Linux copy of Zakuro has in another way than the Windows one. build.py uses it when it copies.

Kept apart from runtime/ until the Linux program is tested; then these belong into runtime/ and the Zakuro patches.
"""
import re
import sys
from pathlib import Path

RUNTIME = Path(__file__).resolve().parents[2] / 'runtime'
CORE, WINDOW = Path('crates/zakuro-core'), Path('crates/zakuro')

# file: [(text there, what it becomes)]; a text that isn't there exactly once stops the build
EDITS = {
    # the camera crate's Linux half needs libclang to build (v4l2-sys-mit runs bindgen), which isn't there: runtime/camera_linux.rs instead
    WINDOW / 'Cargo.toml': [('''[target.'cfg(target_os = "linux")'.dependencies]
nokhwa = { version = "0.10.11", default-features = false, features = ["input-v4l"] }
''', '''[target.'cfg(target_os = "linux")'.dependencies]
libc = "0.2"
''')],
    WINDOW / 'src/camera.rs': [
        ('use zakuro_core::camera::{Camera, Fit, Picture, Still};\n', '''use zakuro_core::camera::{Camera, Fit, Picture, Still};

#[cfg(target_os = "linux")]
#[path = "camera_linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
use linux::FrameFormat;
#[cfg(any(windows, target_os = "macos"))]
use nokhwa::utils::FrameFormat;
'''),
        ('format: nokhwa::utils::FrameFormat, width', 'format: FrameFormat, width'),
        ('    use nokhwa::utils::FrameFormat;\n    let pixels', '    let pixels'),
        ('decode(&frame, nokhwa::utils::FrameFormat::YUYV', 'decode(&frame, FrameFormat::YUYV'),
        ('use nokhwa::utils::{CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType};', 'use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType};'),
        ('''#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
fn read(''', '''#[cfg(target_os = "linux")]
fn read(latest: &Mutex<Option<Arc<Picture>>>, running: &AtomicBool) {
    let result = linux::stream(running, |bytes, format, width, height| match decode(bytes, format, width, height) {
        Some(picture) => {
            if let Ok(mut latest) = latest.lock() {
                *latest = Some(Arc::new(picture));
            }
        }
        None => log::debug!("a frame of the camera could not be read"),
    });
    match result {
        Ok(()) => log::info!("the camera is off"),
        Err(error) => log::warn!("no camera to see with, {error}"),
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn read(''')],
    # an AppImage is one file, which a new one takes the place of
    WINDOW / 'src/updater.rs': [
        ('''/// how long the check and the download may take, in seconds
''', '''/// how that file's name ends
const PACKAGE: &str = ".appimage";
/// how long the check and the download may take, in seconds
'''),
        ('name.ends_with(".zip")\n', 'name.ends_with(PACKAGE)\n'),
        ('''        let result = install(file, &root);
''', '''        let result = match release::app_image() {
            Some(image) => replace_image(file, &image),
            None => install(file, &root),
        };
'''),
        ('''release::root().ok_or("There's no release folder to update.")?.join("update.zip")''',
         '''download_place(&release::app_image().ok_or("This copy is unpacked, get the new version from the releases on GitHub.")?)'''),
        ('''/// the program's file name in a release
''', '''/// beside the AppImage, so that it can take its place in one step
fn download_place(image: &Path) -> PathBuf {
    let mut name = image.file_name().unwrap_or_default().to_owned();
    name.push(".update");
    image.with_file_name(name)
}

/// The new AppImage under the old one's name, which Steam and the player's menus know. The program that runs now keeps the old file
fn replace_image(file: &Path, image: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let text = |error: std::io::Error| error.to_string();
    let mut start = [0u8; 11];
    std::io::Read::read_exact(&mut std::fs::File::open(file).map_err(text)?, &mut start).map_err(text)?;
    if &start[..4] != b"\\x7fELF" || &start[8..] != b"AI\\x02" {
        return Err("it isn't an AppImage".into());
    }
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).map_err(text)?;
    std::fs::rename(file, image).map_err(text)
}

/// the program's file name in a release
'''),
        ('format!("game-{SYSTEM}.zip")', 'format!("game-{SYSTEM}.AppImage")'),
        ('release("v0.3.0", "game-other.zip", false)', 'release("v0.3.0", "game-other.AppImage", false)'),
        ('''    fn release_zip(path''', '''    #[test]
    fn a_new_appimage_takes_the_place_of_the_old_one() {
        let folder = std::env::temp_dir().join(format!("dbf_image_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let image = folder.join("DragonBallFusions-0.4.0-Linux-x86_64.AppImage");
        let file = download_place(&image);
        std::fs::write(&image, "old").unwrap();
        std::fs::write(&file, b"<html>not found</html>").unwrap();
        assert!(replace_image(&file, &image).is_err());
        assert_eq!(std::fs::read(&image).unwrap(), b"old");
        std::fs::write(&file, b"\\x7fELF\\x02\\x01\\x01\\0AI\\x02 new").unwrap();
        replace_image(&file, &image).unwrap();
        assert!(std::fs::read(&image).unwrap().ends_with(b"new") && !file.exists());
        assert_ne!(std::os::unix::fs::PermissionsExt::mode(&image.metadata().unwrap().permissions()) & 0o100, 0);
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn release_zip(path''')],
    # Valve's file: beside the AppImage or in the launcher's folder, the program's own folder is read-only
    CORE / 'src/matchmaking.rs': [('''    let file = std::env::current_exe().ok()?.parent()?.join(STEAM_FILE);
    file.is_file().then_some(file)
''', '''    let named = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let folders = [named("APPIMAGE"), std::env::current_exe().ok()].map(|file| Some(file?.parent()?.to_owned()));
    let files = folders.into_iter().chain([named("RECOMPLAUNCHER_DATA")]).flatten().map(|folder| folder.join(STEAM_FILE));
    files.into_iter().find(|file| file.is_file())
'''), ('''        fn open(_: &Path) -> Result<Library, String> {
            Err("Steam is only used on Windows and in Proton".into())
        }

        fn find(&self, _: &CStr) -> Option<*const c_void> {
            let Library(_) = self;
            None
        }
''', '''        fn open(file: &Path) -> Result<Library, String> {
            use std::os::unix::ffi::OsStrExt;
            #[link(name = "dl")]
            unsafe extern "C" {
                fn dlopen(name: *const c_char, flags: c_int) -> Handle;
                fn dlerror() -> *const c_char;
            }
            const RTLD_NOW: c_int = 2; // dlfcn.h
            let name = CString::new(file.as_os_str().as_bytes()).map_err(|error| error.to_string())?;
            // SAFETY: a whole path that ends with 0; what dlerror gives is read before the next call
            unsafe {
                let handle = dlopen(name.as_ptr(), RTLD_NOW);
                if !handle.is_null() {
                    return Ok(Library(handle));
                }
                let why = dlerror();
                Err(if why.is_null() { "it can't be loaded".into() } else { CStr::from_ptr(why).to_string_lossy().into_owned() })
            }
        }

        fn find(&self, name: &CStr) -> Option<*const c_void> {
            #[link(name = "dl")]
            unsafe extern "C" {
                fn dlsym(library: Handle, name: *const c_char) -> *const c_void;
            }
            // SAFETY: the library is loaded
            Some(unsafe { dlsym(self.0, name.as_ptr()) }).filter(|address| !address.is_null())
        }
''')],
    WINDOW / 'src/console_window.rs': [('    release::root().map(|root| root.join("3ds"))\n', '    release::console_folder()\n')],
    WINDOW / 'src/setup_screen.rs': [
        ('''release::root().map(|root| root.join("tools").join("Add_To_Steam.bat")).filter(|script| cfg!(windows) && script.is_file())''',
         '''release::shared("tools/Add_To_Steam.sh").filter(|_| std::env::var_os("SteamGameId").is_none())'''),
        ('''    let mut command = std::process::Command::new(script);
''', '''    let mut command = release::outside_command("bash");
    command.arg(script);
    if let (Some(program), Some(data)) = (release::main_program(), release::data_dir()) {
        command.env("DBF_PROGRAM", program).env("DBF_DATA", data);
    }
''')],
    WINDOW / 'src/mod_loader/steam.rs': [
        ('''#[cfg(not(windows))]
fn steam() -> Option<(PathBuf, Option<String>)> {
    None
}
''', '''/// Steam's own package, its Flatpak or its Snap, as in Add_To_Steam.sh. Who is signed in isn't looked up
#[cfg(not(windows))]
fn steam() -> Option<(PathBuf, Option<String>)> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    [".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam", "snap/steam/common/.local/share/Steam"]
        .iter()
        .map(|place| home.join(place))
        .find(|folder| folder.join("userdata").is_dir())
        .map(|folder| (folder.join("steam.sh"), None))
}

/// how that Steam is started
fn steam_command(program: &Path) -> std::process::Command {
    let place = program.to_string_lossy();
    let words: &[&str] = if place.contains("/com.valvesoftware.Steam/") {
        &["flatpak", "run", "com.valvesoftware.Steam"]
    } else if place.contains("/snap/steam/") {
        &["snap", "run", "steam"]
    } else {
        &["steam"]
    };
    let mut command = crate::release::outside_command(words[0]);
    command.args(&words[1..]);
    command
}
'''),
        ('std::process::Command::new(program).arg(format!', 'steam_command(&program).arg(format!')],
    # online play: runtime/online_linux.rs instead of WinHTTP
    CORE / 'Cargo.toml': [('''[dev-dependencies]
''', '''[target.'cfg(not(windows))'.dependencies]
rustls = { version = "0.23", default-features = false, features = ["ring", "std", "tls12"] }
webpki-root-certs = "1"

[dev-dependencies]
''')],
    # Windows' tar.exe opens zip, rar and 7z. Here zips are read by us, the others by what is installed (tar.exe is called bsdtar there)
    CORE / 'src/mod_converter.rs': [
        ('''        let tar = Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\\\Windows".into())).join("System32").join("tar.exe");
        if !tar.is_file() {
            return Err("This computer has no tar.exe to open the download with. Unpack it yourself and choose the folder.".into());
        }
''', ''),
        ('''        let mut command = std::process::Command::new(tar);
        command.arg("-xf").arg(std::path::absolute(source).unwrap_or_else(|_| source.to_path_buf())).arg("-C").arg(&target);
''', '''        let whole = std::path::absolute(source).unwrap_or_else(|_| source.to_path_buf());
        if has_extension(source, "zip") {
            unzip(&whole, &target).map_err(|why| format!("{} can't be unpacked: {why}", source.display()))?;
            gather(&unpacked.root)?;
            return Ok(unpacked);
        }
        let mut command = unpacker(&whole, &target)
            .ok_or("A rar or 7z needs bsdtar (libarchive) or 7z on this computer. Install one of them, or unpack the download yourself and choose the folder.")?;
'''),
        ('''impl Unpacked {
''', '''/// the files of a zip into an empty folder, links are left out
fn unzip(file: &Path, folder: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(file).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        // some programs on Windows write its own separators
        let name = PathBuf::from(entry.name().map_err(|error| error.to_string())?.replace('\\\\', "/"));
        if name.components().any(|part| !matches!(part, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
            return Err("it has a file outside its folder".into());
        }
        let target = folder.join(&name);
        if entry.is_dir() || entry.is_symlink() || entry.name().is_ok_and(|name| name.ends_with('\\\\')) {
            continue;
        }
        std::fs::create_dir_all(target.parent().unwrap_or(folder)).map_err(|error| error.to_string())?;
        let mut output = std::fs::File::create(&target).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// what unpacks a rar or 7z into a folder, None when nothing for it is installed
fn unpacker(file: &Path, folder: &Path) -> Option<std::process::Command> {
    let places: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    let program = ["bsdtar", "7zz", "7z", "7za"].iter().flat_map(|name| places.iter().map(move |place| place.join(name))).find(|program| program.is_file())?;
    let mut command = std::process::Command::new(&program);
    if program.ends_with("bsdtar") {
        command.arg("-xf").arg(file).arg("-C").arg(folder);
    } else {
        let mut output = std::ffi::OsString::from("-o");
        output.push(folder);
        command.args(["x", "-y"]).arg(output).arg(file);
    }
    Some(command)
}

impl Unpacked {
'''),
        ('''    #[test]
    fn a_broken_archive_is_a_sentence() {
''', '''    #[test]
    fn a_zip_is_read_without_another_program() {
        let folder = Scratch::new("zip");
        let pack = |file: &str, names: &[&str]| {
            let path = folder.0.join(file);
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            for name in names {
                zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                std::io::Write::write_all(&mut zip, name.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
            path
        };
        let unpacked = Unpacked::open(&pack("good.zip", &["Mod/a/one.txt", "Mod\\\\b\\\\two.txt"])).unwrap();
        let names: Vec<_> = unpacked.files().iter().map(|file| file.strip_prefix(std::path::absolute(&unpacked.root).unwrap()).unwrap().to_owned()).collect();
        assert!(names.len() == 2 && names[0].ends_with("a/one.txt") && names[1].ends_with("b/two.txt"), "{names:?}");
        assert!(Unpacked::open(&pack("bad.zip", &["../outside.txt"])).is_err_and(|error| error.contains("outside its folder")));
        assert!(!folder.0.parent().unwrap().join("outside.txt").exists());
    }

    #[test]
    fn a_broken_archive_is_a_sentence() {
''')],
    WINDOW / 'src/mod_loader.rs': [('"DBFusions Mod Loader.exe"', '"DBFusions Mod Loader"'), ('"DragonBallFusions.exe"', '"DragonBallFusions"')],
    # inside an AppImage nothing can be written beside the program
    WINDOW / 'src/release.rs': [('''fn top() -> Option<PathBuf> {
''', '''fn top() -> Option<PathBuf> {
    if let Some(image) = image() {
        return image_place(&image);
    }
'''), ('''/// the game's program, the one the player starts
pub fn main_program() -> Option<PathBuf> {
''', '''/// the folder an AppImage has its files in, mounted or unpacked (RecompLauncher unpacks it): the program is in usr/bin of it
fn image() -> Option<PathBuf> {
    let own = std::env::current_exe().ok()?;
    let folder = own.parent().filter(|folder| folder.ends_with("usr/bin"))?.parent()?.parent()?.to_owned();
    Some(folder).filter(|folder| folder.join("AppRun").exists())
}

/// what is beside the program in other releases (roms, logs, documents) is here for an AppImage: in a launcher's folder, beside the
/// AppImage when a roms or documents folder was put there, else in Documents/DbFusions with the saves
fn image_place(image: &Path) -> Option<PathBuf> {
    static PLACE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    PLACE
        .get_or_init(|| {
            let named = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
            let unpacked = Some(image.join("recompdata")).filter(|folder| folder.is_dir());
            let beside = named("APPIMAGE").and_then(|file| Some(file.parent()?.to_owned()));
            let beside = beside.filter(|folder| folder.join("roms").is_dir() || folder.join("documents").is_dir());
            let place = named("RECOMPLAUNCHER_DATA").or(unpacked).or(beside).or_else(documents_data_dir)?;
            // roms is what tells a release's folder, see root()
            let _ = std::fs::create_dir_all(place.join("roms"));
            Some(place)
        })
        .clone()
}

/// a file the image brings along
pub fn shared(name: &str) -> Option<PathBuf> {
    Some(image()?.join("usr/share/DragonBallFusions").join(name)).filter(|file| file.is_file())
}

/// the AppImage's own file, None when it was unpacked
pub fn app_image() -> Option<PathBuf> {
    image()?;
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|file| file.is_file())
}

/// the folder 3ds, where the player puts the game's 3DS build. The updater's .cia is brought there from the image
pub fn console_folder() -> Option<PathBuf> {
    static FOLDER: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let folder = root()?.join("3ds");
            if let Some(ours) = shared("3ds/DBFusions_Updater.cia") {
                let there = folder.join("DBFusions_Updater.cia");
                let same = matches!((std::fs::read(&ours), std::fs::read(&there)), (Ok(ours), Ok(there)) if ours == there);
                if !same {
                    if let Err(error) = std::fs::create_dir_all(&folder).and_then(|()| std::fs::copy(&ours, &there)) {
                        log::warn!("could not bring {}: {error}", there.display());
                    }
                }
            }
            Some(folder)
        })
        .clone()
}

/// a command for a program that isn't ours, without what the AppImage's start program told us: a Steam started with it would tell others
pub fn outside_command(program: &str) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    for name in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        command.env_remove(name);
    }
    command
}

/// the game's program, the one the player starts
pub fn main_program() -> Option<PathBuf> {
    if let Some(image) = image() {
        // the AppImage itself: the folder it is mounted in goes away with the program that runs now
        return app_image().or(Some(image.join("usr/bin/DragonBallFusions")));
    }
'''), ('''        return root().map(|root| root.join("recompdata")).filter(|folder| folder.is_dir());
''', '''        return image().or_else(root).map(|root| root.join("recompdata")).filter(|folder| folder.is_dir());
''')],
}

# new files: place in Zakuro -> ours
ADDED = {CORE / 'src/online_linux.rs': RUNTIME / 'online_linux.rs', WINDOW / 'src/camera_linux.rs': RUNTIME / 'camera_linux.rs'}


def plain(data):
    return data.decode().replace('\r\n', '\n')


def edit(inside, data):
    """The content of a file of Zakuro for Linux."""
    text = None
    if inside == CORE / 'src/online.rs':
        text, count = re.subn(r'#\[cfg\(not\(windows\)\)\]\nmod socket \{\n.*?\n\}\n', '#[cfg(not(windows))]\n#[path = "online_linux.rs"]\nmod socket;\n',
                              plain(data), flags=re.S)
        if count != 1:
            sys.exit(f'edits.py: {inside} changed')
    for old, new in EDITS.get(inside, ()):
        text = plain(data) if text is None else text
        if text.count(old) != 1:
            sys.exit(f'edits.py: {inside} changed, not exactly once there: {old[:80]}')
        text = text.replace(old, new)
    return data if text is None else text.encode()

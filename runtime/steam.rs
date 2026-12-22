//! starts the game through Steam when Add_To_Steam.bat put it there: Steam's overlay, controller layouts and play time
//! only work for games it started itself
//! fix_zakuro.py puts this file into the port's copy of Zakuro as a module of mod_loader.rs

use std::path::{Path, PathBuf};

/// what steam://rungameid/ wants for a shortcut: its id in the upper half, this type in the lower one
const SHORTCUT_TYPE: u64 = 0x0200_0000;

/// one value of Steam's shortcuts.vdf
enum Value {
    Map(Vec<(String, Value)>),
    Text(String),
    Number(u32),
}

fn text(data: &mut &[u8]) -> Option<String> {
    let end = data.iter().position(|&byte| byte == 0)?;
    let text = String::from_utf8_lossy(&data[..end]).into_owned();
    *data = &data[end + 1..];
    Some(text)
}

/// the file is nested maps: a type byte (0 map, 1 text, 2 number), the name, the value; 8 ends a map
fn map(data: &mut &[u8], depth: usize) -> Option<Vec<(String, Value)>> {
    const DEEPEST: usize = 8; // the file has 3
    let mut values = Vec::new();
    while depth < DEEPEST {
        let (&kind, rest) = data.split_first()?;
        *data = rest;
        if kind == 8 {
            return Some(values);
        }
        let name = text(data)?.to_ascii_lowercase();
        let value = match kind {
            0 => Value::Map(map(data, depth + 1)?),
            1 => Value::Text(text(data)?),
            2 => {
                let (number, rest) = data.split_first_chunk::<4>()?;
                *data = rest;
                Value::Number(u32::from_le_bytes(*number))
            }
            _ => return None,
        };
        values.push((name, value));
    }
    None
}

fn lower(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

/// Steam's id of the shortcut which starts this program with this data folder
fn shortcut(mut file: &[u8], game: &Path, data_dir: &Path) -> Option<u64> {
    let (game, data_dir) = (lower(&game.to_string_lossy()), lower(&data_dir.to_string_lossy()));
    let root = map(&mut file, 0)?;
    let (_, Value::Map(shortcuts)) = root.into_iter().find(|(name, _)| name == "shortcuts")? else { return None };
    shortcuts.into_iter().find_map(|(_, entry)| {
        let Value::Map(fields) = entry else { return None };
        let words = |wanted: &str| {
            fields.iter().find_map(|(name, value)| match value {
                Value::Text(text) if name == wanted => Some(text.as_str()),
                _ => None,
            })
        };
        // with another data folder it would start without the mods this window shows
        let fits = lower(words("exe")?).trim().trim_matches('"') == game
            && lower(words("launchoptions")?).contains(&format!("--data \"{data_dir}\""));
        let id = fields.iter().find_map(|(name, value)| match value {
            Value::Number(id) if name == "appid" => Some(*id),
            _ => None,
        })?;
        (fits && id != 0).then_some(u64::from(id) << 32 | SHORTCUT_TYPE)
    })
}

/// a value of Steam's under HKEY_CURRENT_USER, its length in u16
#[cfg(windows)]
fn registry(key: &str, name: &str, kind: u32, value: &mut [u16]) -> Option<usize> {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            root: isize,
            key: *const u16,
            name: *const u16,
            flags: u32,
            kind: *mut u32,
            value: *mut u16,
            bytes: *mut u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize; // winreg.h
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let mut bytes = std::mem::size_of_val(value) as u32;
    let (key, name) = (wide(key), wide(name));
    let no_kind = std::ptr::null_mut();
    let result =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), kind, no_kind, value.as_mut_ptr(), &mut bytes) };
    (result == 0).then_some(bytes as usize / 2)
}

/// the Steam program, and the folder in userdata of who is signed in (None when Steam doesn't run)
#[cfg(windows)]
fn steam() -> Option<(PathBuf, Option<String>)> {
    const TEXT: u32 = 2; // RRF_RT_REG_SZ, winreg.h
    const NUMBER: u32 = 0x10; // RRF_RT_REG_DWORD
    let mut path = [0u16; 1024];
    let length = registry(r"Software\Valve\Steam", "SteamExe", TEXT, &mut path)?;
    let program = PathBuf::from(String::from_utf16_lossy(&path[..length]).trim_end_matches('\0'));
    let mut user = [0u16; 2];
    registry(r"Software\Valve\Steam\ActiveProcess", "ActiveUser", NUMBER, &mut user);
    let user = u32::from(user[0]) | u32::from(user[1]) << 16;
    program.is_file().then(|| (program, (user != 0).then(|| user.to_string())))
}

#[cfg(not(windows))]
fn steam() -> Option<(PathBuf, Option<String>)> {
    None
}

/// the Steam program and the game's id there, None when it has no shortcut for it with this data folder
fn find(game: &Path, data_dir: &Path) -> Option<(PathBuf, u64)> {
    let (program, user) = steam()?;
    let mut files: Vec<_> = std::fs::read_dir(program.parent()?.join("userdata"))
        .ok()?
        .flatten()
        .filter(|entry| user.as_ref().is_none_or(|user| *user == entry.file_name().to_string_lossy()))
        .map(|entry| entry.path().join("config/shortcuts.vdf"))
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file)))
        .collect();
    // without Steam running: the newest file, of who used it last
    files.sort();
    let game = std::path::absolute(game).unwrap_or_else(|_| game.to_owned());
    let id = files.iter().rev().find_map(|(_, file)| shortcut(&std::fs::read(file).ok()?, &game, data_dir))?;
    Some((program, id))
}

/// true when Steam was told to start the game
pub fn start(game: &Path, data_dir: &Path) -> bool {
    find(game, data_dir)
        .is_some_and(|(program, id)| std::process::Command::new(program).arg(format!("steam://rungameid/{id}")).spawn().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_with_the_same_data_folder_is_found() {
        let entry = |number: &str, exe: &str, options: &str, id: u32| {
            let mut entry = [b"\0", number.as_bytes(), b"\0\x02appid\0"].concat();
            entry.extend(id.to_le_bytes());
            for part in ["\x01Exe\0", exe, "\0\x01LaunchOptions\0", options, "\0\0tags\0\x08\x08"] {
                entry.extend(part.as_bytes());
            }
            entry
        };
        let options = "--data \"C:\\Docs\\DbFusions\" \"C:\\a.3ds\"";
        let file = [
            b"\0shortcuts\0".to_vec(),
            entry("0", "\"C:\\other.exe\"", "", 0x8000_0001),
            entry("1", "\"C:\\Games\\DragonBallFusions.exe\"", options, 0x8000_0002),
            b"\x08\x08".to_vec(),
        ]
        .concat();
        let game = Path::new("c:/games/DragonBallFusions.exe");
        assert_eq!(shortcut(&file, game, Path::new("C:\\Docs\\DbFusions")), Some(0x8000_0002_0200_0000));
        assert_eq!(shortcut(&file, game, Path::new("C:\\Docs\\Other")), None);
        assert_eq!(shortcut(&file[..40], game, Path::new("C:\\Docs\\DbFusions")), None);
    }

    /// looks at this computer's Steam and starts nothing: STEAM_GAME=<DragonBallFusions.exe> STEAM_DATA=<folder>
    #[test]
    #[ignore]
    fn this_computer() {
        let path = |name| PathBuf::from(std::env::var_os(name).unwrap());
        println!("{:?}", find(&path("STEAM_GAME"), &path("STEAM_DATA")));
    }
}

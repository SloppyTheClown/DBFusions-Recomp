//! cheats written in Lua. fix_zakuro.py puts this file into the port's copy of Zakuro as a child of cheats.rs, whose
//! memory access it uses. How a script looks and what it can call: cheats/lua/library.lua.
//!
//! The port brings its scripts along (SUPPLIED). A file of the same name in the player's folder replaces one of them,
//! other .lua files there are the player's own. Which cheats are on is in on.txt there, by name.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use mlua::{Function, HookTriggers, Lua, LuaOptions, StdLib, Table, Value, VmState};

use super::{mapped, read, write, CodeRanges};
use crate::System;

// SUPPLIED: &[(file name, text)], written by fix_zakuro.py from cheats/lua
include!("supplied_scripts.rs");

/// the file that runs first and whose globals every other file sees
pub const LIBRARY: &str = "library.lua";
/// names of the cheats that are on, one per line
const ON_FILE: &str = "on.txt";
/// what one cheat may do in one frame b4 it counts as stuck, in Lua instrs; the biggest supplied one needs under 200 000
const MOST_INSTRUCTIONS: u32 = 5_000_000;
const HOOK_EVERY: u32 = 10_000;
/// Lua's memory for all the scripts together
const MOST_MEMORY: usize = 64 << 20;
/// instrs a game function called by a script may run b4 it counts as stuck
const MOST_GAME_INSTRUCTIONS: u32 = 1_000_000;
/// where a called game function returns to; nothing's ever mapped there, kernel/thread.rs uses 0xFFFF_FFF0 the same way
const RETURN_HERE: u32 = 0xFFFF_FFE0;
/// left free under the stack pointer of the thread whose stack a called game function borrows
const STACK_GAP: u32 = 0x400;
/// how much stack below that has to be there
const STACK_ROOM: u32 = 0x800;
/// lines print() may log till the scripts are loaded again
const MOST_PRINTED: u32 = 200;

/// one script file
pub struct File {
    pub name: String,
    pub text: String,
    /// the port brings one of this name
    pub supplied: bool,
    /// it's in the player's folder
    pub own: bool,
    /// why it couldn't be loaded
    pub error: Option<String>,
}

/// one cheat a file registered
pub struct ScriptCheat {
    pub name: String,
    pub notes: String,
    /// its file's name
    pub file: String,
    pub on: bool,
    /// it runs in every frame that divides by this
    every: u64,
    run: Function,
    /// what went wrong, it doesn't run again till it's switched or the scripts are loaded again
    pub error: Option<String>,
    /// what it waited for when it last ran, like the save being loaded
    pub waits: Option<String>,
}

#[derive(Default)]
pub struct Scripts {
    lua: Option<Lua>,
    pub folder: PathBuf,
    pub files: Vec<File>,
    pub cheats: Vec<ScriptCheat>,
    /// a file of codes from b4 the scripts, which nothing reads any more
    pub old_file: Option<String>,
    /// names of all that are on, also ones whose file is broken or gone right now
    on: BTreeSet<String>,
    frame: u64,
}

/// what the running script's functions work on, only set while Scripts::run calls it
#[derive(Clone, Copy)]
struct Running {
    system: *mut System,
    ranges: *mut CodeRanges,
}

struct Registered {
    name: String,
    notes: String,
    every: u64,
    run: Function,
}

thread_local! {
    static RUNNING: Cell<Option<Running>> = const { Cell::new(None) };
    /// why the script gave up for this frame, when it did
    static WAITS: RefCell<Option<String>> = const { RefCell::new(None) };
    static INSTRUCTIONS: Cell<u32> = const { Cell::new(0) };
    static PRINTED: Cell<u32> = const { Cell::new(0) };
    static REGISTERED: RefCell<Vec<Registered>> = const { RefCell::new(Vec::new()) };
}

/// the folder of a title's scripts
pub fn folder(data_dir: &Path, program_id: u64) -> PathBuf {
    data_dir.join("cheats").join(format!("{program_id:016X}"))
}

/// a file name for what the player called a new script: its letters, digits, spaces, - and _, nothing that leaves the folder
pub fn file_name(name: &str) -> Option<String> {
    let name = name.trim();
    let name = name.strip_suffix(".lua").unwrap_or(name);
    let name: String = name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| format!("{name}.lua"))
}

fn message(error: &mlua::Error) -> String {
    let text = error.to_string();
    let text = text.split("\nstack traceback:").next().unwrap_or_default();
    text.strip_prefix("runtime error: ").or(text.strip_prefix("syntax error: ")).unwrap_or(text).trim().to_owned()
}

fn failed<T>(text: String) -> mlua::Result<T> {
    Err(mlua::Error::runtime(text))
}

/// ends the script for this frame, it's tried again
fn wait<T>(reason: String) -> mlua::Result<T> {
    WAITS.with_borrow_mut(|waits| *waits = Some(reason.clone()));
    failed(reason)
}

fn with_game<T>(work: impl FnOnce(&mut System, &mut CodeRanges) -> mlua::Result<T>) -> mlua::Result<T> {
    let Some(running) = RUNNING.get() else {
        return failed("the game can only be used inside a cheat's run function".into());
    };
    // SAFETY: Scripts::run sets it from two exclusive references it doesn't touch till the script is back, and clears it then.
    // Lua runs on this thread only and none of the functions below call back into it, so there's one user at a time
    let (system, ranges) = unsafe { (&mut *running.system, &mut *running.ranges) };
    work(system, ranges)
}

/// runs a function of the game in the interpreter, as if the game itself had called it at this point, and gives back its r0
/// for small ones only: one that needs the kernel (svc) or waits for another thread can't work here
fn call_game(system: &mut System, address: u32, arguments: &[u32]) -> mlua::Result<u32> {
    // the stack of the thread that's on, when all of them sleep that of the first one that has one
    let sp = match system.kernel.current_thread {
        Some(_) => Some(system.cpu.regs[13]),
        None => system.kernel.threads.iter().map(|thread| thread.context.regs[13]).find(|&sp| sp > STACK_GAP + STACK_ROOM && mapped(system, sp - 4, 4)),
    };
    let Some(sp) = sp.map(|sp| (sp.wrapping_sub(STACK_GAP)) & !7).filter(|&sp| mapped(system, sp.wrapping_sub(STACK_ROOM), STACK_ROOM)) else {
        return wait("no thread of the game has a stack to call a function on".into());
    };
    if !mapped(system, address & !3, 4) {
        return wait(format!("there's no game function at {address:08X}"));
    }
    let before = system.cpu.clone();
    system.cpu.regs[..4].fill(0);
    system.cpu.regs[..arguments.len()].copy_from_slice(arguments);
    system.cpu.regs[13] = sp;
    system.cpu.regs[14] = RETURN_HERE;
    system.cpu.regs[15] = address & !1;
    system.cpu.cpsr.thumb = address & 1 != 0;
    let mut result = failed(format!("the game function at {address:08X} didn't return"));
    for _ in 0..MOST_GAME_INSTRUCTIONS {
        if system.cpu.regs[15] == RETURN_HERE {
            result = Ok(system.cpu.regs[0]);
            break;
        }
        if let Some(exit) = system.cpu.step(&mut system.memory) {
            result = failed(format!("the game function at {address:08X} can't be called from a script, it stopped at {:08X} with {exit:?}", system.cpu.regs[15]));
            break;
        }
    }
    system.cpu = before;
    result
}

/// the numbers scripts may write: whole ones, negative ones as the game would hold them
fn whole(value: &Value) -> mlua::Result<u32> {
    let number = match value {
        Value::Integer(number) => *number,
        Value::Number(number) if number.fract() == 0.0 && number.abs() < 1e15 => *number as i64,
        Value::Boolean(yes) => *yes as i64,
        other => return failed(format!("a whole number is needed, not a {}", other.type_name())),
    };
    if (-(1 << 31)..1 << 32).contains(&number) {
        Ok(number as u32)
    } else {
        failed(format!("{number} doesn't fit in 32 bits"))
    }
}

/// mem, game, pad and cheat, what library.lua builds on
fn functions(lua: &Lua) -> mlua::Result<()> {
    let globals = lua.globals();
    for name in ["dofile", "loadfile", "load", "collectgarbage"] {
        globals.set(name, Value::Nil)?;
    }
    globals.set(
        "print",
        lua.create_function(|lua, values: mlua::Variadic<Value>| {
            PRINTED.set(PRINTED.get() + 1);
            if PRINTED.get() <= MOST_PRINTED {
                let text: Vec<String> = values.into_iter().map(|value| lua.coerce_string(value.clone()).ok().flatten().map_or_else(|| format!("{value:?}"), |text| text.to_string_lossy())).collect();
                log::info!("script: {}", text.join(" "));
            }
            Ok(())
        })?,
    )?;

    let mem = lua.create_table()?;
    for (size, bits) in [(1, 8), (2, 16), (4, 32)] {
        mem.set(
            format!("read{bits}"),
            lua.create_function(move |_, address: u32| {
                with_game(|system, _| if mapped(system, address, size) { Ok(read(system, address, size)) } else { wait(format!("nothing is at {address:08X}")) })
            })?,
        )?;
        mem.set(
            format!("write{bits}"),
            lua.create_function(move |_, (address, value): (u32, Value)| {
                let value = whole(&value)?;
                with_game(|system, ranges| {
                    if !mapped(system, address, size) {
                        return wait(format!("nothing is at {address:08X}"));
                    }
                    write(system, ranges, address, size, value);
                    Ok(())
                })
            })?,
        )?;
    }
    mem.set(
        "readfloat",
        lua.create_function(|_, address: u32| {
            with_game(|system, _| if mapped(system, address, 4) { Ok(f32::from_bits(read(system, address, 4))) } else { wait(format!("nothing is at {address:08X}")) })
        })?,
    )?;
    mem.set(
        "writefloat",
        lua.create_function(|_, (address, value): (u32, f32)| {
            with_game(|system, ranges| {
                if !mapped(system, address, 4) {
                    return wait(format!("nothing is at {address:08X}"));
                }
                write(system, ranges, address, 4, value.to_bits());
                Ok(())
            })
        })?,
    )?;
    mem.set("mapped", lua.create_function(|_, (address, size): (u32, Option<u32>)| with_game(|system, _| Ok(mapped(system, address, size.unwrap_or(1).max(1)))))?)?;
    globals.set("mem", mem)?;

    let game = lua.create_table()?;
    game.set(
        "call",
        lua.create_function(|_, (address, values): (u32, mlua::Variadic<Value>)| {
            if values.len() > 4 {
                return failed("a game function can get 4 values at most".into());
            }
            let values = values.iter().map(whole).collect::<mlua::Result<Vec<u32>>>()?;
            with_game(|system, _| call_game(system, address, &values))
        })?,
    )?;
    game.set("wait", lua.create_function(|_, reason: Option<String>| wait::<()>(reason.unwrap_or_else(|| "the game isn't there yet".into())))?)?;
    globals.set("game", game)?;

    let pad = lua.create_table()?;
    pad.set("bits", lua.create_function(|_, ()| with_game(|system, _| Ok(system.services.hid.previous.bits())))?)?;
    globals.set("pad", pad)?;

    globals.set(
        "cheat",
        lua.create_function(|_, cheat: Table| {
            let name: String = cheat.get::<Option<String>>("name")?.unwrap_or_default().trim().to_owned();
            if name.is_empty() || name.contains(['\n', '\r']) {
                return failed("a cheat needs a name in one line".into());
            }
            let Some(run) = cheat.get::<Option<Function>>("run")? else {
                return failed(format!("the cheat {name} needs a function called run"));
            };
            let every = cheat.get::<Option<u64>>("every")?.unwrap_or(1).max(1);
            let notes = cheat.get::<Option<String>>("notes")?.unwrap_or_default();
            REGISTERED.with_borrow_mut(|registered| registered.push(Registered { name, notes, every, run }));
            Ok(())
        })?,
    )?;
    Ok(())
}

fn new_lua() -> mlua::Result<Lua> {
    let lua = Lua::new_with(StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8, LuaOptions::default())?;
    lua.set_memory_limit(MOST_MEMORY)?;
    lua.set_hook(HookTriggers::new().every_nth_instruction(HOOK_EVERY), |_, _| {
        INSTRUCTIONS.set(INSTRUCTIONS.get() + HOOK_EVERY);
        if INSTRUCTIONS.get() > MOST_INSTRUCTIONS {
            return failed("it takes too long, is there a loop that never ends?".into());
        }
        Ok(VmState::Continue)
    })?;
    functions(&lua)?;
    Ok(lua)
}

/// runs a file, what it registered is in REGISTERED after
fn run_file(lua: &Lua, file: &File) -> mlua::Result<()> {
    REGISTERED.with_borrow_mut(Vec::clear);
    INSTRUCTIONS.set(0);
    let chunk = lua.load(&file.text).set_name(format!("={}", file.name)).set_mode(mlua::ChunkMode::Text);
    if file.name == LIBRARY {
        return chunk.exec();
    }
    // its own globals, so two files can't get in each other's way
    let (own, seen) = (lua.create_table()?, lua.create_table()?);
    seen.set("__index", lua.globals())?;
    own.set_metatable(Some(seen))?;
    chunk.set_environment(own).exec()
}

impl Scripts {
    /// reads and runs the script files, for a title the port has none for just the player's
    pub fn load(folder: PathBuf, supplied: bool) -> Scripts {
        let mut files: Vec<File> = SUPPLIED
            .iter()
            .filter(|_| supplied)
            .map(|(name, text)| File { name: (*name).into(), text: text.replace("\r\n", "\n"), supplied: true, own: false, error: None })
            .collect();
        let mut names: Vec<String> = std::fs::read_dir(&folder)
            .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| name.to_lowercase().ends_with(".lua")).collect())
            .unwrap_or_default();
        names.sort();
        for name in names {
            let (text, error) = match std::fs::read(folder.join(&name)) {
                Ok(bytes) => (String::from_utf8_lossy(&bytes).trim_start_matches('\u{FEFF}').replace("\r\n", "\n"), None),
                Err(error) => (String::new(), Some(format!("it can't be read: {error}"))),
            };
            match files.iter_mut().find(|file| file.name.eq_ignore_ascii_case(&name)) {
                Some(file) => (file.text, file.own, file.error) = (text, true, error),
                None => files.push(File { name, text, supplied: false, own: true, error }),
            }
        }
        // the library first, the rest in the order it's in
        files.sort_by_key(|file| file.name != LIBRARY);
        let on = std::fs::read_to_string(folder.join(ON_FILE)).unwrap_or_default().lines().map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
        let old = folder.with_extension("txt");
        let old_file = old.is_file().then(|| old.file_name().unwrap_or_default().to_string_lossy().into_owned());
        if let Some(old) = &old_file {
            log::info!("the codes in {old} aren't used, cheats are Lua scripts now");
        }
        let mut scripts = Scripts { folder, files, on, old_file, ..Scripts::default() };
        scripts.start();
        scripts
    }

    fn start(&mut self) {
        PRINTED.set(0);
        let lua = match new_lua() {
            Ok(lua) => lua,
            Err(error) => {
                log::error!("no Lua, no cheats: {error}");
                return;
            }
        };
        for file in self.files.iter_mut().filter(|file| file.error.is_none()) {
            let result = run_file(&lua, file);
            let registered = REGISTERED.take();
            let twice = registered.iter().enumerate().find_map(|(index, cheat)| {
                let other = self.cheats.iter().find(|other| other.name == cheat.name).map(|other| other.file.clone());
                let other = other.or_else(|| registered[..index].iter().any(|other| other.name == cheat.name).then(|| file.name.clone()));
                other.map(|other| format!("there's already a cheat called {} in {other}", cheat.name))
            });
            file.error = result.err().map(|error| message(&error)).or(twice);
            if let Some(error) = &file.error {
                log::warn!("cheat script {}: {error}", file.name);
                continue;
            }
            for Registered { name, notes, every, run } in registered {
                let on = self.on.contains(&name);
                self.cheats.push(ScriptCheat { name, notes, file: file.name.clone(), on, every, run, error: None, waits: None });
            }
        }
        self.lua = Some(lua);
        let on = self.cheats.iter().filter(|cheat| cheat.on).count();
        log::info!("{} cheats from {} scripts, {on} of them on, the player's are in {}", self.cheats.len(), self.files.len(), self.folder.display());
    }

    /// after files changed
    pub fn reload(&mut self) {
        *self = Scripts::load(std::mem::take(&mut self.folder), self.files.iter().any(|file| file.supplied));
    }

    pub fn set_on(&mut self, index: usize, on: bool) -> std::io::Result<()> {
        let Some(cheat) = self.cheats.get_mut(index) else { return Ok(()) };
        (cheat.on, cheat.error, cheat.waits) = (on, None, None);
        log::info!("cheat {} {}", cheat.name, if on { "on" } else { "off" });
        if on {
            self.on.insert(cheat.name.clone());
        } else {
            self.on.remove(&cheat.name);
        }
        std::fs::create_dir_all(&self.folder)?;
        let names: String = self.on.iter().map(|name| format!("{name}\n")).collect();
        std::fs::write(self.folder.join(ON_FILE), names)
    }

    pub fn file(&self, name: &str) -> Option<&File> {
        self.files.iter().find(|file| file.name.eq_ignore_ascii_case(name))
    }

    /// writes a script to the player's folder and loads them all again, a broken one gets written too so nothing typed is lost
    pub fn save_file(&mut self, name: &str, text: &str) -> std::io::Result<()> {
        if file_name(name).as_deref() != Some(name) && self.file(name).is_none() {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "that name can't be a file's"));
        }
        std::fs::create_dir_all(&self.folder)?;
        std::fs::write(self.folder.join(name), text)?;
        self.reload();
        Ok(())
    }

    /// takes the player's file away, the port's of that name is back then
    pub fn delete_file(&mut self, name: &str) -> std::io::Result<()> {
        if !self.file(name).is_some_and(|file| file.own) {
            return Ok(());
        }
        std::fs::remove_file(self.folder.join(name))?;
        self.reload();
        Ok(())
    }

    pub(super) fn any_on(&self) -> bool {
        self.cheats.iter().any(|cheat| cheat.on)
    }

    /// runs the cheats that are on, once a frame
    pub(super) fn run(&mut self, system: &mut System, ranges: &mut CodeRanges) {
        self.frame += 1;
        let frame = self.frame;
        for cheat in self.cheats.iter_mut().filter(|cheat| cheat.on && cheat.error.is_none() && frame % cheat.every == 0) {
            INSTRUCTIONS.set(0);
            WAITS.take();
            RUNNING.set(Some(Running { system, ranges }));
            let result = cheat.run.call::<()>(());
            RUNNING.set(None);
            let waits = WAITS.take();
            match result {
                Ok(()) => cheat.waits = None,
                Err(_) if waits.is_some() => cheat.waits = waits,
                Err(error) => {
                    let error = message(&error);
                    log::warn!("cheat {} stopped: {error}", cheat.name);
                    cheat.error = Some(error);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::tests::system_with_thread;

    fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("fusions-scripts-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn run(system: &mut System, scripts: &mut Scripts) {
        let mut ranges = CodeRanges::of(system);
        scripts.run(system, &mut ranges);
    }

    /// every supplied file loads, by itself and w/ a game that isn't there yet nothing breaks
    #[test]
    fn supplied_scripts_load_and_wait() {
        let folder = temporary("supplied");
        let mut scripts = Scripts::load(folder.clone(), true);
        for file in &scripts.files {
            assert_eq!(file.error, None, "{}", file.name);
        }
        assert_eq!(scripts.cheats.len(), 252);
        for cheat in &mut scripts.cheats {
            cheat.on = true;
            cheat.every = 1;
        }
        let (mut system, _) = system_with_thread();
        run(&mut system, &mut scripts);
        for cheat in &scripts.cheats {
            assert_eq!(cheat.error, None, "{}", cheat.name);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn players_files_replace_and_come_back() {
        let folder = temporary("own");
        let mut scripts = Scripts::load(folder.clone(), true);
        let supplied = scripts.files.iter().find(|file| file.name != LIBRARY).unwrap().name.clone();
        scripts.save_file(&supplied, "cheat{name='Mine', run=function() end}").unwrap();
        assert!(scripts.cheats.iter().any(|cheat| cheat.name == "Mine") && scripts.cheats.len() < 252);
        let index = scripts.cheats.iter().position(|cheat| cheat.name == "Mine").unwrap();
        scripts.set_on(index, true).unwrap();
        scripts.save_file(&supplied, "cheat{").unwrap();
        assert!(scripts.file(&supplied).unwrap().error.is_some());
        // still on once its file works again
        scripts.save_file(&supplied, "cheat{name='Mine', run=function() end}").unwrap();
        assert!(scripts.cheats.iter().any(|cheat| cheat.name == "Mine" && cheat.on));
        scripts.delete_file(&supplied).unwrap();
        assert_eq!(scripts.cheats.len(), 252);
        assert!(scripts.save_file("../out.lua", "").is_err());
        assert_eq!(file_name("../My cheat.lua").as_deref(), Some("My cheat.lua"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_bad_cheat_stops_alone() {
        let folder = temporary("bad");
        std::fs::write(
            folder.join("a.lua"),
            "cheat{name='loop', run=function() while true do end end}\ncheat{name='error', run=function() nothing() end}\n\
             cheat{name='wait', run=function() mem.read32(0) end}\ncheat{name='fine', run=function() counted = (counted or 0) + 1 end}",
        )
        .unwrap();
        let mut scripts = Scripts::load(folder.clone(), false);
        assert_eq!(scripts.cheats.len(), 4);
        scripts.cheats.iter_mut().for_each(|cheat| cheat.on = true);
        let (mut system, _) = system_with_thread();
        run(&mut system, &mut scripts);
        let failed: Vec<_> = scripts.cheats.iter().map(|cheat| (cheat.error.is_some(), cheat.waits.is_some())).collect();
        assert_eq!(failed, [(true, false), (true, false), (false, true), (false, false)]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}

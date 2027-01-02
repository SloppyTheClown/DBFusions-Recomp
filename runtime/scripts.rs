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
use crate::mods::packages::shared_content;
use crate::System;

#[path = "achievements.rs"]
pub mod achievements;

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
/// frames the Save Editor window's request may wait for a save before the answer is "load a save first" (5 s at 60 fps)
const EDITOR_WAIT_FRAMES: u32 = 300;
/// ids of the characters that join on their own, hex, comma between: set by the mod loader (loader/features.rs)
const JOIN_VARIABLE: &str = "FUSIONS_JOIN";
const JOIN_NEEDS_VARIABLE: &str = "FUSIONS_JOIN_NEEDS";
/// how often joins.step (library.lua) looks for the title screen, in frames
const JOIN_EVERY: u64 = 15;
/// how often qr.step (library.lua) looks whether the game that runs has what the QR codes gave, in frames
const QR_EVERY: u64 = 60;
/// how often fusion.step (fusion.lua) looks at the open menu, in frames: some pages are there for a few only
const FUSION_EVERY: u64 = 1;
/// how often the teams are compared w/ what the others in the room have, in frames
const SHARED_EVERY: u64 = 30;
/// how often achievements.step (achievements.lua) looks at the save, in frames: it counts the characters bit by bit, all of them in 8 steps
const ACHIEVEMENTS_EVERY: u64 = 15;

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
    /// characters that join on their own and may still have to be given, from FUSIONS_JOIN
    joins: Vec<u32>,
    /// joins.step has given all there is: the characters of FUSIONS_JOIN and those of the game's QR codes (library.lua)
    joins_done: bool,
    /// the library has no qr.step (another game's, or a player's own), or it stopped
    qr_done: bool,
    /// there's no fusion.step, or it stopped
    fusion_done: bool,
    /// there's no achievements.step, or it stopped
    achievements_done: bool,
    /// the player is in a room: cheats and the Save Editor do nothing there
    pub in_room: bool,
    /// what isn't the same for everyone in the room, and which state of the room that is from (Link::contents_changed)
    not_shared: shared_content::Content,
    shared_at: Option<u64>,
    /// what mods/shared_content was told last: the teams, bit 0 is team A
    refused_teams: Option<u32>,
    /// FUSIONS_JOIN is read in the first frame: the mods (loader/packages.rs) set it when the game's files are loaded
    joins_read: bool,
    /// what the Save Editor window asked for and the scripts haven't done yet (a save may not be loaded)
    editor_request: Option<EditorRequest>,
    /// frames the request has waited
    editor_waited: u32,
    /// what it waited for last
    editor_waits: Option<String>,
    /// the latest answer
    editor_answer: Option<EditorAnswer>,
    editor_generation: u64,
}

/// a change the Save Editor window asks for, as save_editor.apply of cheats/lua/save_editor.lua takes it
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    /// "hero.pose", "character.move", "energy.amount", ... (the list is at save_editor.apply)
    pub field: String,
    /// the character's number in the save, or the energy 1 to 5 or dragon ball 1 to 7; 0 for the others
    pub index: u32,
    /// the move slot 1 to 3 of the moves, 0 for the others
    pub slot: u32,
    pub value: EditValue,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EditValue {
    Number(i64),
    /// a name, or a whole .avt as hex text
    Text(String),
}

/// what the Save Editor window asks the scripts for
#[derive(Clone, Debug, PartialEq)]
pub enum EditorRequest {
    /// read the save
    Snapshot,
    /// write these, then read the save again
    Apply(Vec<Edit>),
}

/// the save's id for no character
const NOBODY: u32 = 0xFFFF_FFFF;

/// a created character as the save has it: the main character, or what the free fusion has like them
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeroView {
    pub name: String,
    pub rank: u32,
    pub race: u32,
    pub gender: u32,
    pub body_class: u32,
    pub size: u32,
    pub pose: u32,
    pub second_pose: u32,
    /// what the main character does after a won battle: a value of VICTORY_NAMES or of a pose + 2 (mods/pose_options)
    pub victory_pose: u32,
    pub type_: u32,
    pub moves: [u32; 3],
    /// record +0 (the level is made from it, as a character's)
    pub experience: u32,
    /// the look the game shows
    pub look: LookView,
    /// the whole record as hex text, what a .avt file is
    pub record: String,
    /// the id of the character the hero is in an EX fusion with; None = not fused (a free fusion's two are in FusionView)
    pub fused_with: Option<u32>,
}

/// a created character's look (save_editor.lua look_view): 0x54 bytes in the save
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LookView {
    /// part_v* ids: top, bottom, head, hair, EX bracelet (FFFFFFFF = none), face
    pub parts: [u32; 6],
    /// the 14 colours of character_editor::COLOURS as R G B
    pub colours: [[u8; 3]; 14],
    pub tail: bool,
    /// the EX bracelet is shown
    pub bracelet: bool,
}

/// the free fusion, the created characters' record 1
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FusionView {
    /// the owned-character entry 1's flags say it is in use
    pub active: bool,
    /// the ids of the two characters fused, FFFFFFFF = none
    pub first: u32,
    pub second: u32,
    pub who: HeroView,
}

/// one of the 8 teams
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TeamView {
    /// 7 characters
    pub name: String,
    /// character ids, FFFFFFFF = empty; 0 = the hero, 1 = the free fusion
    pub members: [u32; 5],
}

/// one character of the save's list
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterView {
    /// the number in the save, what an Edit's index is
    pub index: u32,
    /// the character's id in the game's tables
    pub id: u32,
    pub experience: u32,
    pub moves: [u32; 3],
    pub met: bool,
    pub recruited: bool,
    /// the EX fusion is done (flags bit 5)
    pub ex_done: bool,
}

/// what save_editor.snapshot read
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub hero: HeroView,
    /// ids of who the hero can be in an EX fusion with, from the running game's table, so the mods' too
    pub hero_partners: Vec<u32>,
    pub fusion: FusionView,
    pub teams: [TeamView; 8],
    pub characters: Vec<CharacterView>,
    /// (amount, most) of the 5 energies
    pub energies: [(u32, u32); 5],
    /// the 7 dragon balls, found or not
    pub dragon_balls: [bool; 7],
}

/// the answer to a request; a new one has a higher generation
#[derive(Clone, Debug, PartialEq)]
pub struct EditorAnswer {
    pub generation: u64,
    pub result: Result<Snapshot, String>,
}

fn words<const N: usize>(table: &Table) -> mlua::Result<[u32; N]> {
    let mut all = [0; N];
    for (slot, word) in all.iter_mut().enumerate() {
        *word = table.get::<Option<u32>>(slot + 1)?.unwrap_or_default();
    }
    Ok(all)
}

fn read_look(table: &Table) -> mlua::Result<LookView> {
    let mut look = LookView {
        parts: words(&table.get("parts")?)?,
        tail: table.get::<Option<bool>>("tail")?.unwrap_or_default(),
        bracelet: table.get::<Option<bool>>("bracelet")?.unwrap_or_default(),
        ..LookView::default()
    };
    let colours: Table = table.get("colours")?;
    for (slot, colour) in look.colours.iter_mut().enumerate() {
        let one: Table = colours.get(slot + 1)?;
        *colour = [0, 1, 2].map(|channel| one.get::<Option<u8>>(channel + 1).ok().flatten().unwrap_or_default());
    }
    Ok(look)
}

fn read_created(table: &Table) -> mlua::Result<HeroView> {
    let number = |name: &str| table.get::<Option<u32>>(name).map(Option::unwrap_or_default);
    Ok(HeroView {
        name: table.get::<Option<String>>("name")?.unwrap_or_default(),
        rank: number("rank")?,
        race: number("race")?,
        gender: number("gender")?,
        body_class: number("body_class")?,
        size: number("size")?,
        pose: number("pose")?,
        second_pose: number("second_pose")?,
        victory_pose: number("victory_pose")?,
        type_: number("type")?,
        moves: words(&table.get("moves")?)?,
        experience: number("experience")?,
        look: read_look(&table.get("look")?)?,
        record: table.get::<Option<String>>("record")?.unwrap_or_default(),
        fused_with: table.get::<Option<u32>>("fused_with")?.filter(|id| *id != NOBODY),
    })
}

fn read_fusion(table: &Table) -> mlua::Result<FusionView> {
    let number = |name: &str| table.get::<Option<u32>>(name).map(Option::unwrap_or_default);
    Ok(FusionView {
        active: table.get::<Option<bool>>("active")?.unwrap_or_default(),
        first: number("first")?,
        second: number("second")?,
        who: read_created(table)?,
    })
}

fn read_teams(table: &Table) -> mlua::Result<[TeamView; 8]> {
    let mut teams: [TeamView; 8] = Default::default();
    let list: Table = table.get("teams")?;
    for (slot, team) in teams.iter_mut().enumerate() {
        let one: Table = list.get(slot + 1)?;
        *team = TeamView { name: one.get::<Option<String>>("name")?.unwrap_or_default(), members: words(&one.get("members")?)? };
    }
    Ok(teams)
}

fn read_snapshot(table: &Table) -> mlua::Result<Snapshot> {
    let mut characters = Vec::new();
    for one in table.get::<Table>("characters")?.sequence_values::<Table>() {
        let one = one?;
        characters.push(CharacterView {
            index: one.get("index")?,
            id: one.get("id")?,
            experience: one.get("experience")?,
            moves: words(&one.get("moves")?)?,
            met: one.get("met")?,
            recruited: one.get("recruited")?,
            ex_done: one.get::<Option<bool>>("ex_done")?.unwrap_or_default(),
        });
    }
    let mut energies = [(0, 0); 5];
    let list: Table = table.get("energies")?;
    for (slot, energy) in energies.iter_mut().enumerate() {
        let one: Table = list.get(slot + 1)?;
        *energy = (one.get("amount")?, one.get("cap")?);
    }
    let mut dragon_balls = [false; 7];
    let list: Table = table.get("dragon_balls")?;
    for (slot, found) in dragon_balls.iter_mut().enumerate() {
        *found = list.get(slot + 1)?;
    }
    let hero_partners = table.get::<Option<Vec<u32>>>("hero_partners")?.unwrap_or_default();
    Ok(Snapshot { hero: read_created(&table.get("hero")?)?, hero_partners, fusion: read_fusion(&table.get("fusion")?)?, teams: read_teams(table)?, characters, energies, dragon_balls })
}

fn write_edits(lua: &Lua, edits: &[Edit]) -> mlua::Result<Table> {
    let list = lua.create_table()?;
    for edit in edits {
        let one = lua.create_table()?;
        one.set("field", edit.field.as_str())?;
        one.set("index", edit.index)?;
        one.set("slot", edit.slot)?;
        match &edit.value {
            EditValue::Number(number) => one.set("value", *number)?,
            EditValue::Text(text) => one.set("value", text.as_str())?,
        }
        list.push(one)?;
    }
    Ok(list)
}

/// FUSIONS_JOIN=4580,4581: the ids, what isn't a hex number is left out
fn join_ids(value: &str) -> Vec<u32> {
    value.split(',').filter_map(|id| u32::from_str_radix(id.trim().trim_start_matches("0x"), 16).ok()).filter(|&id| id != 0).collect()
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
    /// the question a script asks the player (game.ask), and the answer once there is one
    static QUESTION: RefCell<Option<(String, Option<bool>)>> = const { RefCell::new(None) };
}

/// for tests without a window, which answer a script's questions at once: "yes" or "no"
const ANSWER_VARIABLE: &str = "FUSIONS_ANSWER";

/// the question to show the player, the game waits meanwhile. The first line is the question, the others explain it
pub fn question() -> Option<String> {
    QUESTION.with_borrow(|question| question.as_ref().filter(|(_, answer)| answer.is_none()).map(|(text, _)| text.clone()))
}

/// what the player answered
pub fn answer(yes: bool) {
    QUESTION.with_borrow_mut(|question| {
        if let Some((_, answer)) = question {
            *answer = Some(yes);
        }
    });
}

/// game.ask: nil until the player has answered, then yes or no, once. Another question takes the place of one nobody answered
fn ask(text: String) -> Option<bool> {
    if let Ok(answer) = std::env::var(ANSWER_VARIABLE) {
        log::info!("script asks: {text:?}, the test says {answer}");
        return Some(answer == "yes");
    }
    QUESTION.with_borrow_mut(|question| match question {
        Some((asked, Some(answer))) if *asked == text => {
            let answer = *answer;
            *question = None;
            Some(answer)
        }
        Some((asked, None)) if *asked == text => None,
        _ => {
            *question = Some((text, None));
            None
        }
    })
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
/// with_changes: with what the port and the mods change in the game's functions (RECOMP_OVERRIDE). Those changes are only in the recompiled code;
/// the interpreter runs the game's own. Without recompiled code it is the game's own too
fn call_game(system: &mut System, address: u32, arguments: &[u32], with_changes: bool) -> mlua::Result<u32> {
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
        if with_changes && run_recompiled(system) {
            continue;
        }
        if let Some(exit) = system.cpu.step(&mut system.memory) {
            result = failed(format!("the game function at {address:08X} can't be called from a script, it stopped at {:08X} with {exit:?}", system.cpu.regs[15]));
            break;
        }
    }
    system.cpu = before;
    result
}

/// goes on in the recompiled code; false: it has none for here, or stopped at something that the interpreter's step has to say
fn run_recompiled(system: &mut System) -> bool {
    if !system.recompiled.as_ref().is_some_and(|library| library.has_code(system.cpu.regs[15] | system.cpu.cpsr.thumb as u32)) {
        return false;
    }
    // it has the system to itself while it runs
    let Some(library) = system.recompiled.take() else { return false };
    let from = system.cpu.regs[15];
    let budget = u64::from(MOST_GAME_INSTRUCTIONS);
    let limit = system.cpu.cycles + budget;
    let (ran, stop, _) = library.run(system, budget, None, None, limit);
    system.recompiled = Some(library);
    match stop {
        // back to the call itself, so that the interpreter stops there and says so
        crate::recompiled::Stop::Svc(_) | crate::recompiled::Stop::Exit(_) => {
            system.cpu.regs[15] = system.cpu.regs[15].wrapping_sub(if system.cpu.cpsr.thumb { 2 } else { 4 });
            false
        }
        _ => ran > 0 || system.cpu.regs[15] != from,
    }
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
    // call_changed: the same with what mods and the port change in the function, for what only reads or works out something
    for (name, with_changes) in [("call", false), ("call_changed", true)] {
        game.set(
            name,
            lua.create_function(move |_, (address, values): (u32, mlua::Variadic<Value>)| {
                if values.len() > 4 {
                    return failed("a game function can get 4 values at most".into());
                }
                let values = values.iter().map(whole).collect::<mlua::Result<Vec<u32>>>()?;
                with_game(|system, _| call_game(system, address, &values, with_changes))
            })?,
        )?;
    }
    game.set("wait", lua.create_function(|_, reason: Option<String>| wait::<()>(reason.unwrap_or_else(|| "the game isn't there yet".into())))?)?;
    game.set("ask", lua.create_function(|_, text: String| Ok(ask(text)))?)?;
    game.set("version", crate::version::own())?;
    game.set(
        "achievement",
        lua.create_function(|_, (name, earlier): (String, bool)| {
            achievements::event(&name, earlier);
            Ok(())
        })?,
    )?;
    game.set(
        "save_loaded",
        lua.create_function(|_, ()| {
            achievements::save_loaded();
            Ok(())
        })?,
    )?;
    game.set(
        "presence",
        lua.create_function(|_, text: String| {
            achievements::presence(&text);
            Ok(())
        })?,
    )?;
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
    // the scripts name the addresses of the American v2.2.0. In the player's own a number that isn't one of them stays
    let text = crate::version::script(&file.text, (!file.own).then_some(0));
    let chunk = lua.load(&text).set_name(format!("={}", file.name)).set_mode(mlua::ChunkMode::Text);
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
        self.cheats.iter().any(|cheat| cheat.on) || !self.joins_done || !self.qr_done || self.editor_request.is_some() || achievements::wanted()
    }

    /// the Save Editor window asks for something; it's done in the next frame, or when the save is there, and answered
    /// with editor_answer
    pub fn editor_request(&mut self, request: EditorRequest) {
        self.editor_request = Some(request);
        self.editor_waited = 0;
        self.editor_waits = None;
    }

    /// the answer to the latest request, its generation grows with every answer
    pub fn editor_answer(&self) -> Option<&EditorAnswer> {
        self.editor_answer.as_ref()
    }

    /// a request is still waiting for its answer
    pub fn editor_busy(&self) -> bool {
        self.editor_request.is_some()
    }

    fn answer_editor(&mut self, result: Result<Snapshot, String>) {
        self.editor_generation += 1;
        self.editor_answer = Some(EditorAnswer { generation: self.editor_generation, result });
        self.editor_request = None;
    }

    /// does the Save Editor window's request in the same set-up as a cheat: save_editor.apply (for an Apply), then
    /// save_editor.snapshot. A wait (no save yet) keeps the request for the next frame, writing is repeatable
    fn serve_editor(&mut self, system: &mut System, ranges: &mut CodeRanges) {
        let Some(request) = self.editor_request.clone() else { return };
        let Some(lua) = &self.lua else {
            self.answer_editor(Err("There's no Lua, so no Save Editor.".into()));
            return;
        };
        if matches!(request, EditorRequest::Apply(_)) {
            if system.room.as_ref().is_some_and(|room| room.open()) {
                self.answer_editor(Err("Saves can't be changed while you play with others. Leave the room first.".into()));
                return;
            }
            crate::save_backups::before_editor(&system.services.fs.user_dir);
            achievements::casual("save_editor");
        }
        INSTRUCTIONS.set(0);
        WAITS.take();
        RUNNING.set(Some(Running { system, ranges }));
        let result = (|| {
            let Ok(editor) = lua.globals().get::<Table>("save_editor") else {
                return failed("save_editor.lua isn't loaded".into());
            };
            if let EditorRequest::Apply(edits) = &request {
                editor.get::<Function>("apply")?.call::<()>(write_edits(lua, edits)?)?;
            }
            read_snapshot(&editor.get::<Function>("snapshot")?.call::<Table>(())?)
        })();
        RUNNING.set(None);
        let waits = WAITS.take();
        match result {
            Ok(snapshot) => self.answer_editor(Ok(snapshot)),
            Err(_) if waits.is_some() => {
                self.editor_waited += 1;
                self.editor_waits = waits;
                if self.editor_waited >= EDITOR_WAIT_FRAMES {
                    let why = self.editor_waits.take().unwrap_or_default();
                    self.answer_editor(Err(format!("Load a save first ({why}).")));
                }
            }
            Err(error) => {
                let error = message(&error);
                log::warn!("the Save Editor stopped: {error}");
                self.answer_editor(Err(error));
            }
        }
    }
}

/// serves the Save Editor window's request right away, between two frames. The window is opened from the overlay's menu,
/// which pauses the game (no frames, so Scripts::run never comes): without this the read waited till the menu was closed
/// (user 2026-12-21). A wait for the save keeps the request, the frames serve it once the game runs again
pub fn serve_editor_now(system: &mut System) {
    if !system.scripts.editor_busy() {
        return;
    }
    let mut ranges = CodeRanges::of(system);
    let mut scripts = std::mem::take(&mut system.scripts);
    scripts.serve_editor(system, &mut ranges);
    system.scripts = scripts;
}

impl Scripts {
    /// calls <table>.step of library.lua: true when it has nothing left to do, or can't do it. It may wait for the game
    /// joins.needs[id] = "MB944DD53,C18-100": what has to be done before a character joins (loader/unlocks.rs)
    fn tell_join_needs(&self, value: &str) {
        let Some(table) = self.lua.as_ref().and_then(|lua| lua.globals().get::<Table>("joins").ok()?.get::<Table>("needs").ok()) else { return };
        for (id, text) in value.split(';').filter_map(|one| one.split_once(':')) {
            if let Ok(id) = u32::from_str_radix(id, 16) {
                let _ = table.set(id, text);
            }
        }
    }

    fn library_step(&mut self, system: &mut System, ranges: &mut CodeRanges, table: &str, ids: Vec<u32>) -> bool {
        let step = self.lua.as_ref().and_then(|lua| lua.globals().get::<Table>(table).ok()).and_then(|table| table.get::<Function>("step").ok());
        let Some(step) = step else {
            if !ids.is_empty() {
                log::warn!("the cheat library has no {table}.step, characters can't join on their own");
            }
            return true;
        };
        INSTRUCTIONS.set(0);
        WAITS.take();
        RUNNING.set(Some(Running { system, ranges }));
        let result = step.call::<bool>(ids);
        RUNNING.set(None);
        let waits = WAITS.take();
        match result {
            Ok(done) => done,
            Err(_) if waits.is_some() => false,
            Err(error) => {
                log::warn!("{table}.step stopped: {}", message(&error));
                true
            }
        }
    }

    /// tells the room what this game's mods changed, and the game (mods/shared_content) which teams and moves the others lack
    fn compare_with_room(&mut self, system: &mut System, ranges: &mut CodeRanges) {
        let library = self.lua.as_ref().and_then(|lua| lua.globals().get::<Table>("shared").ok());
        let Some(step) = library.and_then(|table| table.get::<Function>("teams").ok()) else { return };
        let Some(room) = system.room.as_ref().filter(|room| room.open()) else {
            if self.shared_at.take().is_some() {
                self.not_shared.clear();
                self.refused_teams = None;
                shared_content::tell_game(0, &self.not_shared);
                shared_content::tell_numbers(&[], &mut self.not_shared);
            }
            return;
        };
        room.tell_content(|| shared_content::to_bytes(&shared_content::own()));
        let changed = room.contents_changed();
        if self.shared_at != Some(changed) {
            let (own, others) = (shared_content::own(), room.contents());
            self.not_shared = shared_content::not_shared(&own, &others);
            let numbers = shared_content::numbers(&own, &others);
            shared_content::tell_numbers(&numbers, &mut self.not_shared);
            if !numbers.is_empty() {
                log::info!("room: {} characters and parts of mods have another number there: {numbers:X?}", numbers.len());
            }
            self.shared_at = Some(changed);
            self.refused_teams = None;
            log::info!("room: {} things aren't the same for everyone", self.not_shared.len());
            log::debug!("room: {:X?}", self.not_shared);
        }
        let teams = if self.not_shared.is_empty() { 0 } else { self.teams_not_shared(&step, system, ranges) };
        if self.refused_teams != Some(teams) {
            self.refused_teams = Some(teams);
            shared_content::tell_game(teams, &self.not_shared);
            log::info!("room: the teams somebody can't have: {teams:08b}");
        }
    }

    /// asks shared.teams of library.lua, 0 while no save is loaded
    fn teams_not_shared(&self, step: &Function, system: &mut System, ranges: &mut CodeRanges) -> u32 {
        // a list of ids for each Kind; the pairs' as one after the other
        let mut lists: [Vec<u32>; 6] = Default::default();
        for entry in &self.not_shared {
            lists[entry.kind as usize].push(entry.id);
            if entry.kind == shared_content::Kind::Pair {
                lists[entry.kind as usize].push(entry.other);
            }
        }
        let [_, characters, moves, parts, pairs, _] = lists;
        INSTRUCTIONS.set(0);
        WAITS.take();
        RUNNING.set(Some(Running { system, ranges }));
        let result = step.call::<u32>((characters, moves, parts, pairs));
        RUNNING.set(None);
        let waits = WAITS.take();
        result.unwrap_or_else(|error| {
            if waits.is_none() {
                log::warn!("shared.teams stopped: {}", message(&error));
            }
            0
        })
    }

    /// runs the cheats that are on, once a frame
    pub(super) fn run(&mut self, system: &mut System, ranges: &mut CodeRanges) {
        self.frame += 1;
        let frame = self.frame;
        if !self.joins_read {
            self.joins_read = true;
            self.joins = std::env::var(JOIN_VARIABLE).map(|value| join_ids(&value)).unwrap_or_default();
            self.tell_join_needs(&std::env::var(JOIN_NEEDS_VARIABLE).unwrap_or_default());
            if !self.joins.is_empty() {
                log::info!("{} characters join on their own: {:X?}", self.joins.len(), self.joins);
            }
        }
        if !self.joins_done && frame % JOIN_EVERY == 0 {
            self.joins_done = self.library_step(system, ranges, "joins", self.joins.clone());
        }
        if !self.qr_done && frame % QR_EVERY == 0 {
            self.qr_done = self.library_step(system, ranges, "qr", Vec::new());
        }
        if !self.fusion_done && frame % FUSION_EVERY == 0 {
            self.fusion_done = self.library_step(system, ranges, "fusion", Vec::new());
        }
        if achievements::wanted() {
            achievements::frame();
            if self.cheats.iter().any(|cheat| cheat.on) || system.cheats.iter().any(|cheat| cheat.enabled && !cheat.builtin) {
                achievements::casual("cheats");
            }
            if !self.achievements_done && frame % ACHIEVEMENTS_EVERY == 0 {
                self.achievements_done = self.library_step(system, ranges, "achievements", Vec::new());
            }
        }
        if frame % SHARED_EVERY == 0 {
            self.compare_with_room(system, ranges);
        }
        self.serve_editor(system, ranges);
        let in_room = system.room.as_ref().is_some_and(|room| room.open());
        if in_room != self.in_room {
            self.in_room = in_room;
            log::info!("cheats {}", if in_room { "rest while in a room" } else { "run again" });
        }
        if in_room {
            return;
        }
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

    #[test]
    fn join_ids_are_hex_with_commas() {
        assert_eq!(join_ids("4580, 0x4581,,zz,0"), vec![0x4580, 0x4581]);
        assert!(join_ids("").is_empty());
    }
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
        assert_eq!(scripts.cheats.len(), 249);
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

    /// a question stays until it is answered, gives its answer once, and makes room for the next one
    #[test]
    fn questions_are_asked_and_answered() {
        let ask = |text: &str| ask(text.to_owned());
        assert_eq!(question(), None);
        assert_eq!(ask("Clothes?"), None);
        assert_eq!((ask("Clothes?"), question().as_deref()), (None, Some("Clothes?")));
        answer(true);
        assert_eq!(question(), None);
        assert_eq!(ask("Clothes?"), Some(true));
        assert_eq!(ask("Clothes?"), None, "asked anew");
        assert_eq!((ask("Moves?"), question().as_deref()), (None, Some("Moves?")));
        answer(false);
        assert_eq!(ask("Moves?"), Some(false));
        assert_eq!(question(), None);
    }

    #[test]
    fn players_files_replace_and_come_back() {
        let folder = temporary("own");
        let mut scripts = Scripts::load(folder.clone(), true);
        let supplied = scripts.files.iter().find(|file| file.name != LIBRARY).unwrap().name.clone();
        scripts.save_file(&supplied, "cheat{name='Mine', run=function() end}").unwrap();
        assert!(scripts.cheats.iter().any(|cheat| cheat.name == "Mine") && scripts.cheats.len() < 249);
        let index = scripts.cheats.iter().position(|cheat| cheat.name == "Mine").unwrap();
        scripts.set_on(index, true).unwrap();
        scripts.save_file(&supplied, "cheat{").unwrap();
        assert!(scripts.file(&supplied).unwrap().error.is_some());
        // still on once its file works again
        scripts.save_file(&supplied, "cheat{name='Mine', run=function() end}").unwrap();
        assert!(scripts.cheats.iter().any(|cheat| cheat.name == "Mine" && cheat.on));
        scripts.delete_file(&supplied).unwrap();
        assert_eq!(scripts.cheats.len(), 249);
        assert!(scripts.save_file("../out.lua", "").is_err());
        assert_eq!(file_name("../My cheat.lua").as_deref(), Some("My cheat.lua"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// save_editor.lua loads, registers no cheat, and a snapshot with no game keeps waiting, then says to load a save
    #[test]
    fn the_save_editor_waits_for_a_save() {
        let folder = temporary("editor");
        let mut scripts = Scripts::load(folder.clone(), true);
        assert_eq!(scripts.file("save_editor.lua").unwrap().error, None);
        assert!(!scripts.cheats.iter().any(|cheat| cheat.file == "save_editor.lua"));
        let (mut system, _) = system_with_thread();
        scripts.editor_request(EditorRequest::Snapshot);
        assert!(scripts.any_on());
        for _ in 0..EDITOR_WAIT_FRAMES - 1 {
            run(&mut system, &mut scripts);
            assert!(scripts.editor_busy() && scripts.editor_answer().is_none());
        }
        run(&mut system, &mut scripts);
        let answer = scripts.editor_answer().unwrap();
        assert_eq!(answer.generation, 1);
        assert!(answer.result.as_ref().unwrap_err().starts_with("Load a save first"), "{:?}", answer.result);
        // an unknown field is an error at once, not a wait
        scripts.editor_request(EditorRequest::Apply(vec![Edit { field: "nothing".into(), index: 0, slot: 0, value: EditValue::Number(1) }]));
        run(&mut system, &mut scripts);
        assert_eq!(scripts.editor_answer().unwrap().generation, 2);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// a hero in an EX fusion has a second set of moves, rank and type: that is what's shown and written, and what the
    /// character had before stays. mem is a Lua table here, one byte each
    #[test]
    fn the_save_editor_uses_the_moves_of_a_fused_hero() {
        let folder = temporary("fused");
        let scripts = Scripts::load(folder.clone(), true);
        let source = scripts.file("save_editor.lua").unwrap().text.clone();
        std::fs::remove_dir_all(folder).unwrap();
        let lua = Lua::new();
        lua.load(
            r#"
            bytes, game = {}, { version = "", wait = error, call = error }
            mem = {
              read8 = function(at) return bytes[at] or 0 end,
              write8 = function(at, value) bytes[at] = value & 0xFF end,
            }
            function mem.read16(at) return mem.read8(at) | mem.read8(at + 1) << 8 end
            function mem.read32(at) return mem.read16(at) | mem.read16(at + 2) << 16 end
            function mem.write16(at, value) mem.write8(at, value) mem.write8(at + 1, value >> 8) end
            function mem.write32(at, value) mem.write16(at, value) mem.write16(at + 2, value >> 16) end
            hero = { ORIGINAL = 0x110, SECOND = 0x164, PRESENT = 0x1B8, record = function() return 0x1000 end }
            looks, characters = {}, { index = function() return 5 end, entry = function() return 0x4000 end, all = function() return pairs {} end }
            EVENT = { energies = 0, energy_caps = 0x20, dragon_balls = 0x40 }
            save = { data = function() return 0x5000 end, events = function() return 0x6000 end }
            for slot, move in ipairs { 0x3D2, 0x649, 0xFFFF } do mem.write16(0x1000 + 0xA2 + slot * 2, move) end
            for slot, move in ipairs { 0x172, 0x3AE, 0x479 } do mem.write16(0x1000 + 0x102 + slot * 2, move) end
            mem.write8(0x1000 + 0x55, 1)
            mem.write8(0x1000 + 0xB5, 4)
            mem.write32(0x1000 + 8, 0x2170)
            "#,
        )
        .exec()
        .unwrap();
        lua.load(source).exec().unwrap();
        // the parameters() of save_editor.lua is only for the list of characters, which is empty here
        lua.load("mem.write32(0x6FC1D0, 0x8000)").exec().unwrap();
        let hero = |flags: u8| {
            lua.load(format!("mem.write8(0x1020, {flags})")).exec().unwrap();
            read_created(&lua.load("return save_editor.snapshot().hero").eval::<Table>().unwrap()).unwrap()
        };
        let (alone, fused) = (hero(5), hero(7));
        assert_eq!((alone.moves, alone.rank, alone.fused_with), ([0x3D2, 0x649, 0xFFFF], 1, None));
        assert_eq!((fused.moves, fused.rank, fused.fused_with), ([0x172, 0x3AE, 0x479], 4, Some(0x2170)));
        lua.load("save_editor.apply { { field = 'hero.move', slot = 3, value = 0x111 }, { field = 'hero.rank', value = 6 } }").exec().unwrap();
        let (alone, fused) = (hero(5), hero(7));
        assert_eq!((alone.moves, alone.rank), ([0x3D2, 0x649, 0xFFFF], 1));
        assert_eq!((fused.moves, fused.rank), ([0x172, 0x3AE, 0x111], 6));

        // another partner: released, made, marked as done before it's kept (that is what makes it free), for the hero's record
        lua.load(
            r#"
            local function put(at, words) for number, word in ipairs(words) do mem.write32(at + number * 4 - 4, word) end end
            put(0x82FC, { 0xA000 }) put(0xA004, { 0xB000, 4 })
            put(0xB000, { 0, 0, 0x2170 }) put(0xB04C, { 0x3830, 0, 0x3740 }) put(0xB098, { 0, 0, 0x2200 }) put(0xB0E4, { 0, 0, 0x5110 })
            put(0x8328, { 0xC000 }) put(0x8330, { 1 }) put(0xC000, { 0xC100 }) put(0xC104, { 0x40000 })
            put(0x8C2C, { 0xD000 }) put(0xDF20, { 1 })
            mem.write8(0x400C, 0x01)
            calls = {}
            game.call = function(address, first, second, third)
              calls[#calls + 1] = ("%X"):format(address)
              if address ~= 0x590A70 then assert(mem.read32(0xDF20) == 0, "not the hero's record") end
              if address == 0x592164 then return third == 0x2200 and 0xC100 or 0 end
              if address == 0x42B060 then mem.write32(0x1008, second) mem.write8(0x1020, 7) end
              if address == 0x4249B4 then mem.write8(0x400C, 0x11) end
              if address == 0x425598 then mem.write8(0x1020, 5) mem.write32(0x1008, 0xFFFFFFFF) end
              return 0
            end
            "#,
        )
        .exec()
        .unwrap();
        let fuse = |partner: u32| {
            lua.load(format!("calls = {{}} save_editor.apply {{ {{ field = 'hero.fused_with', value = {partner} }} }} return table.concat(calls, ' ')")).eval::<String>()
        };
        let state = || lua.load("return mem.read32(0x1008), mem.read8(0x400C), mem.read32(0xDF20)").eval::<(u32, u32, u32)>().unwrap();
        assert_eq!(lua.load("return save_editor.snapshot().hero_partners").eval::<Vec<u32>>().unwrap(), [0x2170, 0x2200]);
        assert_eq!(fuse(0x2200).unwrap(), "590A70 408980 4089A8 40D460 425598 422F0C 592164 408980 4089A8 40D460 42B060 4249B4");
        assert_eq!(state(), (0x2200, 1, 1), "partner, flags of one who hasn't joined, the chosen record");
        assert_eq!(fuse(0x2200).unwrap(), "", "it's already so");
        assert!(fuse(0x3740).is_err() && fuse(0x5110).is_err());
        assert_eq!(fuse(NOBODY).unwrap(), "590A70 408980 4089A8 40D460 425598 422F0C");
        assert_eq!(state(), (NOBODY, 1, 1));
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

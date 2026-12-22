//! C for the funcs several versions of a game have in common (Fusions patch, design: Notes/port/one-program-plan.md)
//!
//! a func gets written as if it started at HOME whatever its real addr is, w/ every addr as a distance from there and
//! numbered placeholders for what it calls. two versions whose funcs come out as the same text share one C func
//! literals come from the guest's memory at run time, so those may differ

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use super::{containers, hoist, key, locals, recompiles, spans, write_body, Scope, OWN_FUNCTION};
use crate::discover::{Analysis, Function, Mode, Program};
use crate::image::Segment;

/// where every func seems to start while it's written, far from both ends of the addr space so no distance wraps
/// a Thumb func 2 bytes off a word keeps that, its literals are found from the word
const HOME: u32 = 0x4000_0000;

/// placeholders: what a func calls (the C func, then the addr for r15) and its own number
pub const CALLEE: &str = "CALLEE_";
pub const CALLEE_AT: &str = "CALLEEAT_";
pub const NUMBER: &str = "FUNCTIONNUMBER_";
/// what goes after every func's C, undoes the names its locals went by
pub const RESET: &str = locals::RESET;

/// the pieces spans cut the code into, for the hashes
pub fn code_pieces(spans: impl Iterator<Item = (u32, u32)>) -> Vec<(u32, u32)> {
    super::pieces(spans)
}

macro_rules! emit {
    ($out:expr, $($arg:tt)*) => {
        writeln!($out, $($arg)*).unwrap()
    };
}

/// an addr of the func being written as C
pub(super) fn at(address: u32) -> String {
    format!("(code_base + 0x{:X}u)", address.wrapping_sub(HOME))
}

/// notes a callee (its addr, bit 0 for Thumb) and returns its number in this func, one for each place that calls
fn callee(callees: &RefCell<Vec<u32>>, target: u32, thumb: bool) -> usize {
    let mut callees = callees.borrow_mut();
    callees.push(target | thumb as u32);
    callees.len() - 1
}

pub(super) fn call(out: &mut String, callees: &RefCell<Vec<u32>>, lr: &str, target: u32, thumb: bool, caller_thumb: bool) -> bool {
    let number = callee(callees, target, thumb);
    emit!(out, "    ctx->r[14] = {lr}; ctx->r[15] = {CALLEE_AT}{number}_;");
    if thumb != caller_thumb {
        emit!(out, "    ctx->thumb = {};", thumb as u8);
    }
    emit!(out, "    CALL_RETURNING({CALLEE}{number}_, {lr});");
    true
}

pub(super) fn jump(out: &mut String, callees: &RefCell<Vec<u32>>, target: u32, thumb: bool) {
    let number = callee(callees, target, thumb);
    emit!(out, "    ctx->r[15] = {CALLEE_AT}{number}_; TAIL_CALL({CALLEE}{number}_);");
}

/// from the func's start to the switch over its labels
/// entered at its start, which is nearly always, the addr it was entered at is its base and nothing gets looked up
pub(super) fn way_in(out: &mut String, entry: u32, state: &str, labels: &BTreeSet<u32>) {
    let skew = entry - HOME;
    emit!(out, "    uint32_t target = ctx->r[15], resume = 0;");
    emit!(out, "    uint32_t code_base = target - {skew}u;");
    emit!(out, "    if (LIKELY(target == recomp_starts[{NUMBER}])) goto L_{entry:08X};");
    emit!(out, "    code_base = recomp_bases[{NUMBER}] - {skew}u;");
    emit!(out, "    STALE_CHECK(recomp_stale[{NUMBER}])");
    emit!(out, "dispatch:");
    emit!(out, "    if ({state}) switch (target - code_base) {{");
    for label in labels {
        emit!(out, "    case 0x{:08X}u: goto L_{label:08X};", label.wrapping_sub(HOME));
    }
    emit!(out, "    }}");
}

/// one version's func
pub struct Body {
    pub entry: u32,
    pub mode: Mode,
    /// its C between the braces, w/ placeholders
    pub text: String,
    /// what the placeholders stand for in this version, addrs w/ bit 0 for Thumb
    pub callees: Vec<u32>,
    /// every addr the host may come in at
    pub labels: BTreeSet<u32>,
    /// the code it was made from
    pub spans: Vec<(u32, u32)>,
    pub instructions: usize,
}

/// a version's funcs, and which func runs each of the ones that only exist inside a bigger one
pub fn functions(analysis: &Analysis) -> (BTreeMap<u32, &Function>, BTreeMap<u32, u32>) {
    let mut functions: BTreeMap<u32, &Function> =
        analysis.functions.iter().filter(|&(&entry, f)| recompiles(entry, f)).map(|(&e, f)| (e, f)).collect();
    let mut containers = containers(&functions);
    containers.retain(|entry, _| functions[entry].instructions.len() > OWN_FUNCTION);
    let homes = functions
        .iter()
        .map(|(&entry, f)| (key(entry, f.mode), containers.get(&entry).copied().unwrap_or(entry)))
        .collect();
    functions.retain(|entry, _| !containers.contains_key(entry));
    (functions, homes)
}

pub fn body(program: &Program, entry: u32, function: &Function) -> Body {
    let home = HOME | (entry & 2);
    let moved = |address: u32| address.wrapping_sub(entry).wrapping_add(home);
    let back = |address: u32| address.wrapping_sub(home).wrapping_add(entry);
    // the func's code moved to HOME, plus a second Thumb half
    let first = function.instructions.first().copied().unwrap_or(entry);
    let end = function.instructions.last().map_or(entry, |last| last + 8).min(program.text.end());
    let bytes = program.text.bytes[(first - program.text.base) as usize..(end - program.text.base) as usize].to_vec();
    let there = Program { text: Segment { base: moved(first), bytes }, seeds: Vec::new(), slots: None };
    let mut function_there = function.clone();
    function_there.instructions = function.instructions.iter().map(|&address| moved(address)).collect();
    function_there.labels = function.labels.iter().map(|&address| moved(address)).collect();

    // twice, for the same reasons as in generate
    let names = BTreeMap::new();
    let (interpreted, accesses, callees) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()), RefCell::new(Vec::new()));
    let scope = |labels, plan| Scope {
        labels,
        functions: &names,
        prefix: "",
        relative: false,
        interpreted: &interpreted,
        accesses: &accesses,
        plan,
        shared: Some(&callees),
    };
    let (mut once, mut pieces) = (String::new(), Vec::new());
    write_body(&mut once, &there, &scope(&function_there.labels, None), home, &function_there, 0, Some(&mut pieces));
    let mut resumable = function_there.clone();
    for address in interpreted.take() {
        let at = function_there.instructions.iter().position(|&a| a == address);
        if let Some(&next) = at.and_then(|i| function_there.instructions.get(i + 1)) {
            resumable.labels.insert(next);
        }
    }
    let lowered: Vec<(u32, &str)> = pieces.iter().map(|(at, range)| (*at, &once[range.clone()])).collect();
    let plan = hoist::plan(&resumable.labels, &lowered, &accesses.take());
    callees.take();
    let mut twice = String::new();
    write_body(&mut twice, &there, &scope(&resumable.labels, Some(&plan)), home, &resumable, 0, None);
    // w/o each instr's addr and bytes, a call's differ from version to version
    let kept = locals::keep(&twice);
    let mut text = String::with_capacity(kept.len());
    for line in kept.lines().filter(|line| !(line.starts_with("    /* ") && line.ends_with(" */"))) {
        text.push_str(line);
        text.push('\n');
    }
    Body {
        entry,
        mode: function.mode,
        text,
        callees: callees.take().into_iter().map(|target| back(target & !1) | (target & 1)).collect(),
        labels: resumable.labels.iter().map(|&label| back(label)).collect(),
        spans: spans(program, function),
        instructions: function.instructions.len(),
    }
}

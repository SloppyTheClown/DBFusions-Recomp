//! writes the C of one program that has every version of the game in it (design: Notes/port/one-program-plan.md)
//!
//! code*.c       the functions, those several versions have only once
//! hand/<v>/     the hand-written functions of version number v
//! natives.c     the C library's divisions, run on the host
//! version<v>.c  where version v has all of that; entries.c copies one version's into the tables the host reads
use crate::all_versions::{Cut, Shared, Version};
use recomp3ds::abi::{CodeHash, GENERATION, NO_START};
use recomp3ds::codegen::{shared, shared::Body, HEADER};
use recomp3ds::discover::Mode;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::path::Path;

macro_rules! emit {
    ($out:expr, $($arg:tt)*) => { writeln!($out, $($arg)*).unwrap() };
}

/// instructions per C file, as in 3dsrecomp's codegen
const FILE_SIZE: usize = 5_000;

const TYPES: &str = r#"#ifndef ONE_PROGRAM_H
#define ONE_PROGRAM_H
#include "recomp.h"
/* what a call place runs where the versions differ, and the address for r15 */
typedef struct { Code code; uint32_t at; } Slot;
extern RECOMP_HIDDEN uint8_t recomp_stale[];
extern RECOMP_HIDDEN uint32_t recomp_starts[];
/* like recomp_starts, but not changed when a function goes stale */
extern RECOMP_HIDDEN uint32_t recomp_bases[];
extern RECOMP_HIDDEN Slot recomp_slots[];

/* an address of a version, and a function as its place in recomp_codes */
typedef struct { uint32_t address; uint32_t code; } Place;
typedef struct {
    uint32_t entry_count, piece_count;
    const Place *entries, *slots;
    const Piece *pieces;
    const Origin *functions;
    const Run *runs;
    void (*const *mods)(void);
} Version;
#endif
"#;

/// where a call leads in one version: a place in recomp_codes and the address for r15
type Target = (usize, u32);

struct Program<'a> {
    versions: &'a [Version],
    cuts: &'a [Cut],
    bodies: &'a [Vec<Body>],
    shared: &'a [Shared],
    /// per version: address (bit 0 for Thumb) of a function to the entry of the one that has it
    homes: Vec<BTreeMap<u32, u32>>,
    /// per version: a body's number among the shared functions
    numbers: Vec<Vec<usize>>,
    /// per version: address of a hand-written function to its place in recomp_codes
    hand: Vec<BTreeMap<u32, usize>>,
    /// recomp_codes: the shared functions, the hand-written ones, last the one that asks the host
    codes: Vec<String>,
}

impl Program<'_> {
    fn body(&self, number: usize, v: usize) -> Option<&Body> {
        Some(&self.bodies[v][self.shared[number].of[v]?])
    }

    /// the generated function that runs address (bit 0 for Thumb) in version v
    fn generated(&self, v: usize, key: u32) -> Option<usize> {
        let home = self.homes[v].get(&key)?;
        let i = self.bodies[v].binary_search_by_key(home, |body| body.entry).ok()?;
        Some(self.numbers[v][i])
    }

    fn target(&self, v: usize, key: u32) -> Target {
        let code = self.hand[v].get(&key).copied().or_else(|| self.generated(v, key));
        (code.unwrap_or(self.codes.len() - 1), key & !1)
    }
}

fn function_name(v: usize, body: &Body) -> String {
    let letter = if body.mode == Mode::Thumb { 't' } else { 'f' };
    let version = if v == 0 { String::new() } else { v.to_string() };
    format!("{letter}{version}_{:08X}", body.entry)
}

/// Some if all are the same
fn agree<T: PartialEq>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.all(|item| item == first).then_some(first)
}

/// a shared function's C with the placeholders filled in
fn function(p: &Program, number: usize, slots: &mut Slots) -> Result<String, String> {
    let of: Vec<(usize, &Body)> = (0..p.versions.len()).filter_map(|v| Some((v, p.body(number, v)?))).collect();
    let mut text = of[0].1.text.clone();
    // at the same address in every version that has it: the addresses are constants again
    let fixed = agree(of.iter().map(|(_, body)| body.entry));
    if let Some(entry) = fixed {
        let skew = entry & 2;
        let from_r15 = format!("    uint32_t code_base = target - {skew}u;\n");
        let from_table = format!("    code_base = recomp_bases[{}] - {skew}u;\n", shared::NUMBER);
        if !text.contains(&from_r15) || !text.contains(&from_table) {
            return Err(format!("{}: no way in found, see way_in in added/shared.rs", p.codes[number]));
        }
        text = text.replacen(&from_r15, &format!("    const uint32_t code_base = 0x{:08X}u;\n", entry - skew), 1).replacen(&from_table, "", 1);
    }
    let callees: Vec<(String, String)> = (0..of[0].1.callees.len())
        .map(|i| {
            let targets: Vec<(usize, &Body, Target)> = of.iter().map(|&(v, body)| (v, body, p.target(v, body.callees[i]))).collect();
            let code = agree(targets.iter().map(|(_, _, target)| target.0));
            let at = if let Some(at) = agree(targets.iter().map(|(_, _, target)| target.1)) {
                Some(format!("0x{at:08X}u"))
            } else if let Some(distance) = agree(targets.iter().map(|(_, body, target)| target.1.wrapping_sub(body.entry & !2))) {
                Some(format!("code_base + 0x{distance:X}u"))
            } else {
                // from where the function it calls is
                code.filter(|&code| code < p.shared.len()).and_then(|code| {
                    let inside = agree(targets.iter().map(|&(v, _, target)| p.body(code, v).map(|body| target.1.wrapping_sub(body.entry))))??;
                    Some(if inside == 0 { format!("recomp_bases[{code}]") } else { format!("recomp_bases[{code}] + 0x{inside:X}u") })
                })
            };
            if let (Some(code), Some(at)) = (code, &at) {
                let code = if code == p.codes.len() - 1 { "recomp_call".to_owned() } else { p.codes[code].clone() };
                return (code, at.clone());
            }
            let mut row = vec![(p.codes.len() - 1, 0); p.versions.len()];
            for (v, _, target) in targets {
                row[v] = target;
            }
            let slot = slots.number(row);
            let code = match code {
                Some(code) if code == p.codes.len() - 1 => "recomp_call".to_owned(),
                Some(code) => p.codes[code].clone(),
                None => format!("recomp_slots[{slot}].code"),
            };
            (code, at.unwrap_or_else(|| format!("recomp_slots[{slot}].at")))
        })
        .collect();

    let mut out = format!("uint32_t {}(Context *ctx) {{\n    STACK_CHECK();\n", p.codes[number]);
    let mut rest = text.as_str();
    // CALLEE_3_, CALLEEAT_3_ or FUNCTIONNUMBER_
    while let Some(at) = [rest.find("CALLEE"), rest.find(shared::NUMBER)].into_iter().flatten().min() {
        out += &rest[..at];
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix(shared::NUMBER) {
            write!(out, "{number}").unwrap();
            rest = after;
            continue;
        }
        let (after, address) = match rest.strip_prefix(shared::CALLEE_AT) {
            Some(after) => (after, true),
            None => (rest.strip_prefix(shared::CALLEE).ok_or("a placeholder that is none")?, false),
        };
        let (digits, after) = after.split_once('_').ok_or("a placeholder without an end")?;
        let (code, at) = &callees[digits.parse::<usize>().map_err(|e| e.to_string())?];
        out += if address { at } else { code };
        rest = after;
    }
    out += rest;
    out += "}\n";
    out += shared::RESET;
    out.push('\n');
    Ok(out)
}

/// the call places that differ between versions, each row of targets once
#[derive(Default)]
struct Slots {
    rows: Vec<Vec<Target>>,
    of: HashMap<Vec<Target>, usize>,
}

impl Slots {
    fn number(&mut self, row: Vec<Target>) -> usize {
        *self.of.entry(row).or_insert_with_key(|row| {
            self.rows.push(row.clone());
            self.rows.len() - 1
        })
    }
}

/// every identifier in source that starts with fusions_
fn exported(source: &str) -> BTreeSet<&str> {
    source.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|word| word.starts_with("fusions_")).collect()
}

/// the C files, and what mods the host may call (wanted) lead to in the version that runs.
/// Returns the names of those to compile
pub fn write(dir: &Path, versions: &[Version], cuts: &[Cut], bodies: &[Vec<Body>], all: &[Shared], wanted: &[String]) -> Result<Vec<String>, String> {
    let mut files: Vec<(String, String)> = vec![("recomp.h".into(), HEADER.into()), ("one_program.h".into(), TYPES.into())];
    let mut p = Program {
        versions, cuts, bodies, shared: all,
        homes: cuts.iter().map(|cut| shared::functions(&cut.analysis).1).collect(),
        numbers: bodies.iter().map(|bodies| vec![usize::MAX; bodies.len()]).collect(),
        hand: vec![BTreeMap::new(); versions.len()],
        codes: Vec::new(),
    };
    for (number, s) in all.iter().enumerate() {
        for (v, i) in s.of.iter().enumerate().filter_map(|(v, i)| Some((v, (*i)?))) {
            p.numbers[v][i] = number;
        }
        let first = s.of.iter().position(Option::is_some).ok_or("a function no version has")?;
        p.codes.push(function_name(first, p.body(number, first).unwrap()));
    }
    hand_written(&mut p, &mut files, wanted)?;
    p.codes.push("ask_host".into());

    let (mut slots, mut source, mut size, mut count) = (Slots::default(), String::new(), 0, 0);
    let start = "#include \"functions.h\"\n\n";
    for number in 0..all.len() {
        source += &function(&p, number, &mut slots)?;
        size += (0..versions.len()).find_map(|v| p.body(number, v)).unwrap().instructions;
        if size >= FILE_SIZE || number + 1 == all.len() {
            files.push((format!("code{count:03}.c"), start.to_owned() + &source));
            (size, count) = (0, count + 1);
            source.clear();
        }
    }
    let mut functions = String::from("#include \"one_program.h\"\n");
    for name in &p.codes[..p.codes.len() - 1] {
        emit!(functions, "uint32_t {name}(Context *ctx);");
    }
    files.push(("functions.h".into(), functions));
    let mut most = (1, 0);
    for v in 0..versions.len() {
        let (text, entries) = version_tables(&p, v, &slots);
        most.0 = most.0.max(entries);
        files.push((format!("version{v}.c"), text));
    }
    most.1 = slots.rows.len();
    files.push(("entries.c".into(), entries(&p, most, wanted)));
    println!("{} functions in {count} files, {} call places that differ, {} hand-written functions", all.len(), most.1, p.codes.len() - 1 - all.len());

    // only what changed, the rest keeps its time
    for (name, text) in &files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(files.into_iter().map(|(name, _)| name).filter(|name| name.ends_with(".c")).collect())
}

/// each version's mods and our own functions in a folder of their own, their names with the version's number, and the divisions
fn hand_written(p: &mut Program, files: &mut Vec<(String, String)>, wanted: &[String]) -> Result<(), String> {
    let mut natives: BTreeMap<(&str, usize), usize> = BTreeMap::new();
    let mut native_source = String::from(
        "/* the C library's divisions, run on the host (3dsrecomp's src/natives.rs) */\n#include \"functions.h\"\n\n\
         /* a host sets this to 0 to have the library's own code run instead */\nRECOMP_EXPORT uint8_t recomp_natives = 1;\n");
    for v in 0..p.versions.len() {
        for native in &p.cuts[v].natives {
            let original = p.generated(v, native.address).ok_or_else(|| format!("{}: no function at 0x{:08X}", p.versions[v].name, native.address))?;
            let kind = native.kind.name();
            let next = p.codes.len();
            let code = *natives.entry((kind, original)).or_insert(next);
            if code == next {
                let name = format!("native_{kind}_{original}");
                // entered at its start, so r15 is the address in every version
                emit!(native_source, "\nuint32_t {name}(Context *ctx) {{\n    RECOMP_NATIVE(ctx->r[15], {kind}, {});\n}}", p.codes[original]);
                p.codes.push(name);
            }
            p.hand[v].insert(native.address, code);
        }
        let mut names = BTreeSet::new();
        let mut originals = String::new();
        for file in &p.cuts[v].files {
            names.extend(exported(&file.source));
            for item in &file.overrides {
                // none where our function replaces something that isn't one of the game's, unless it calls it
                let number = p.generated(v, item.address);
                if number.is_none() && file.source.contains(&format!("RECOMP_ORIGINAL(0x{:08X})", item.address)) {
                    return Err(format!("{}: the function at 0x{:08X}, which is replaced, was not found", p.versions[v].name, item.address));
                }
                if let Some(number) = number {
                    emit!(originals, "static inline uint32_t v{v}_{}(Context *ctx) {{", item.original);
                    emit!(originals, "    ctx->r[15] = 0x{:08X}u;\n    ctx->thumb = {};\n    return {}(ctx);\n}}", item.address & !1, item.address & 1, p.codes[number]);
                }
                if p.hand[v].insert(item.address, p.codes.len()).is_some() {
                    return Err(format!("{}: 0x{:08X} is replaced twice", p.versions[v].name, item.address));
                }
                p.codes.push(format!("v{v}_{}", item.name));
            }
            let name = file.path.file_name().unwrap().to_string_lossy();
            // a file without functions of the game's (features.c) needs its names changed too
            let names_changed = if file.source.contains("overrides.h") { "" } else { "#include \"overrides.h\"\n#line 1\n" };
            files.push((format!("hand/{v}/{name}"), names_changed.to_owned() + &file.source));
        }
        if let Some(missing) = wanted.iter().find(|name| !names.contains(name.as_str())) {
            return Err(format!("{}: the mods have no {missing}", p.versions[v].name));
        }
        let mut header = format!(
            "/* what the hand-written functions of {} include */\n#include \"functions.h\"\n\
             #undef RECOMP_OVERRIDE\n#define RECOMP_OVERRIDE(address) uint32_t v{v}_override_##address(Context *ctx)\n\
             #undef RECOMP_ORIGINAL\n#define RECOMP_ORIGINAL(address) v{v}_original_##address\n", p.versions[v].name);
        for name in names {
            emit!(header, "#define {name} v{v}_{name}");
        }
        files.push((format!("hand/{v}/overrides.h"), header + &originals));
    }
    files.push(("natives.c".into(), native_source));
    Ok(())
}

/// the constant tables of one version, and how many entries it has
fn version_tables(p: &Program, v: usize, slots: &Slots) -> (String, usize) {
    let bodies = &p.bodies[v];
    // every address the host can come in at, a function that starts there goes first
    let mut entries: BTreeMap<u32, usize> = BTreeMap::new();
    for (body, &number) in bodies.iter().zip(&p.numbers[v]) {
        let thumb = (body.mode == Mode::Thumb) as u32;
        for &label in &body.labels {
            let code = entries.entry(label | thumb).or_insert(number);
            if label == body.entry {
                *code = number;
            }
        }
    }
    entries.extend(p.hand[v].iter().map(|(&address, &code)| (address, code)));

    let mut out = String::from("#include \"one_program.h\"\n");
    let place = |out: &mut String, address: u32, code: usize| emit!(out, "{{0x{address:X}u,{code}u}},");
    emit!(out, "static const Place entries[] = {{");
    entries.iter().for_each(|(&address, &code)| place(&mut out, address, code));
    emit!(out, "}};\nstatic const Place slots[] = {{");
    slots.rows.iter().for_each(|row| place(&mut out, row[v].1, row[v].0));
    emit!(out, "{{0,0}}}};\nstatic const Piece pieces[] = {{");
    let text = &p.cuts[v].program.text;
    let at = |address: u32| address.wrapping_sub(text.base) as usize;
    let pieces = shared::code_pieces(bodies.iter().flat_map(|body| body.spans.iter().copied()));
    for &(start, end) in &pieces {
        let mut hash = CodeHash::default();
        hash.add(text.bytes.get(at(start)..at(end)).unwrap_or_default());
        emit!(out, "{{0x{start:X}u,0x{end:X}u,0x{:X}ull}},", hash.value());
    }
    let (mut functions, mut runs, mut run_count) = (String::new(), String::new(), 0);
    for number in 0..p.shared.len() {
        let Some(body) = p.body(number, v) else {
            emit!(functions, "{{0,0,0x{NO_START:X}u}},"); // not in this version
            continue;
        };
        emit!(functions, "{{{run_count},{},0x{:X}u}},", body.spans.len(), body.entry);
        for &(start, end) in &body.spans {
            emit!(runs, "{{{},{}}},", pieces.partition_point(|piece| piece.0 < start), pieces.partition_point(|piece| piece.0 < end));
        }
        run_count += body.spans.len();
    }
    emit!(out, "}};\nstatic const Origin functions[] = {{\n{functions}}};\nstatic const Run runs[] = {{\n{runs}}};");
    emit!(out, "extern void (*const recomp_mods_{v}[])(void);");
    emit!(out, "const Version recomp_version_{v} = {{{}, {}, entries, slots, pieces, functions, runs, recomp_mods_{v}}};", entries.len(), pieces.len());
    (out, entries.len())
}

/// the tables the host reads and what fills them in; most: entries of the version with the most, slots
fn entries(p: &Program, most: (usize, usize), wanted: &[String]) -> String {
    let functions = p.shared.len();
    let versions = p.versions.len();
    let mut out = String::from("#include \"functions.h\"\n\nstatic uint32_t ask_host(Context *ctx) { return recomp_call(ctx); }\n");
    emit!(out, "static const Code recomp_codes[] = {{");
    p.codes.iter().for_each(|name| emit!(out, "    {name},"));
    emit!(out, "}};\n");
    // the host calls a mod's function by its plain name, that jumps to the running version's
    emit!(out, "#ifndef __x86_64__\n#error the jumps to the mods are x86-64 code\n#endif");
    for name in wanted {
        (0..versions).for_each(|v| emit!(out, "extern void v{v}_{name}(void);"));
        emit!(out, "void (*recomp_mod_{name})(void) = v0_{name};");
        emit!(out, "__asm__(\".text\\n.globl {name}\\n{name}:\\n    jmp *recomp_mod_{name}(%rip)\\n\");");
    }
    for v in 0..versions {
        emit!(out, "void (*const recomp_mods_{v}[])(void) = {{{}0}};", wanted.iter().map(|name| format!("v{v}_{name}, ")).collect::<String>());
        emit!(out, "extern const Version recomp_version_{v};");
    }
    emit!(out, "static const Version *const versions[] = {{{}}};", (0..versions).map(|v| format!("&recomp_version_{v}, ")).collect::<String>());
    emit!(out, "static uint32_t owners[{}];", most.0);
    emit!(out, "RECOMP_HIDDEN uint8_t recomp_stale[{functions}];\nRECOMP_HIDDEN uint32_t recomp_starts[{functions}], recomp_bases[{functions}];");
    emit!(out, "RECOMP_HIDDEN Slot recomp_slots[{}];", most.1.max(1));
    emit!(out, "RECOMP_EXPORT const uint32_t recomp_abi = RECOMP_ABI;\nRECOMP_EXPORT const uint32_t recomp_generation = {GENERATION}u;");
    emit!(out, "RECOMP_EXPORT const uint32_t recomp_module_count = 0;\nRECOMP_EXPORT const Module recomp_modules[1];");
    emit!(out, "RECOMP_EXPORT uint32_t recomp_entry_count;\nRECOMP_EXPORT Entry recomp_entries[{}];\nRECOMP_EXPORT Origins recomp_origins[1];", most.0);
    emit!(out, "RECOMP_EXPORT const uint32_t recomp_version_count = {versions};\n");
    emit!(out, "/* makes the program that of one version of the game, before any of its code runs */\nRECOMP_EXPORT void recomp_select(uint32_t number) {{");
    emit!(out, "    const Version *v = versions[number];");
    emit!(out, "    for (uint32_t i = 0; i < v->entry_count; i++) {{\n        uint32_t code = v->entries[i].code;");
    emit!(out, "        recomp_entries[i] = (Entry){{v->entries[i].address, recomp_codes[code]}};\n        owners[i] = code < {functions} ? code : NO_ORIGIN;\n    }}");
    emit!(out, "    recomp_entry_count = v->entry_count;");
    emit!(out, "    for (uint32_t i = 0; i < {functions}; i++) {{\n        recomp_starts[i] = recomp_bases[i] = v->functions[i].start;\n        recomp_stale[i] = 0;\n    }}");
    emit!(out, "    for (uint32_t i = 0; i < {}; i++) recomp_slots[i] = (Slot){{recomp_codes[v->slots[i].code], v->slots[i].address}};", most.1);
    emit!(out, "    recomp_origins[0] = (Origins){{{functions}, v->piece_count, v->pieces, v->functions, v->runs, owners, recomp_stale, recomp_starts}};");
    wanted.iter().enumerate().for_each(|(i, name)| emit!(out, "    recomp_mod_{name} = v->mods[{i}];"));
    emit!(out, "}}");
    out
}

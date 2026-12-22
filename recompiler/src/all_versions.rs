//! the code of every version of the game as one program, each function they share only once
//! (design: Notes/port/one-program-plan.md; the C itself: ../added/shared.rs)
use recomp3ds::codegen::shared::{self, Body};
use recomp3ds::discover::{self, Analysis, Byte, Known, Mode, Program, Source};
use recomp3ds::{natives, overrides, rom::Title, Mods};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// one line of the list of versions, the American v2.2.0 first: name, rom, code.bin, exheader.bin, folder of
/// overrides, address map; tabs between them, "-" for none
pub struct Version {
    pub name: String,
    pub rom: PathBuf,
    pub code: Vec<u8>,
    pub exheader: Vec<u8>,
    pub overrides: Option<PathBuf>,
    pub map: Map,
    /// the file it was read from
    pub map_file: Option<PathBuf>,
}

pub fn read_list(path: &Path) -> Result<Vec<Version>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let read = |path: &str| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let [name, rom, code, exheader, overrides, map] = line.split('\t').collect::<Vec<_>>()[..] else {
                return Err(format!("not a version: {line}"));
            };
            Ok(Version {
                name: name.to_owned(),
                rom: rom.into(),
                code: read(code)?,
                exheader: read(exheader)?,
                overrides: (overrides != "-").then(|| overrides.into()),
                map: if map == "-" { Map::default() } else { Map::read(map)? },
                map_file: (map != "-").then(|| map.into()),
            })
        })
        .collect()
}

/// where a version has what the American v2.2.0 has. Same rule as versions/address_map.py and loader/version.rs:
/// inside a piece, or between two pieces that moved alike and are at most GAP apart
#[derive(Default)]
pub struct Map {
    /// (from, to, bytes) sorted, American to the version's own and back
    there: Vec<(u32, u32, u32)>,
    back: Vec<(u32, u32, u32)>,
}
const GAP: u32 = 0x1000;

impl Map {
    fn read(path: &str) -> Result<Map, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let mut there = Vec::new();
        for line in text.lines().skip(1) {
            let fields: Vec<&str> = line.split('\t').collect();
            let hex = |i: usize| fields.get(i).and_then(|field| u32::from_str_radix(field, 16).ok());
            let bytes = fields.get(2).and_then(|field| field.parse().ok());
            let (Some(american), Some(other), Some(bytes)) = (hex(0), hex(1), bytes) else {
                return Err(format!("{path}: not a piece: {line}"));
            };
            there.push((american, other, bytes));
        }
        there.sort_unstable();
        let mut back: Vec<_> = there.iter().map(|&(american, other, bytes)| (other, american, bytes)).collect();
        back.sort_unstable();
        Ok(Map { there, back })
    }

    fn look_up(pieces: &[(u32, u32, u32)], address: u32) -> Option<u32> {
        if pieces.is_empty() {
            return Some(address); // the American v2.2.0 itself
        }
        let next = pieces.partition_point(|piece| piece.0 <= address);
        let &(from, to, bytes) = pieces.get(next.checked_sub(1)?)?;
        let moved = to.wrapping_add(address - from);
        if address - from < bytes {
            return Some(moved);
        }
        let &(after, after_to, _) = pieces.get(next)?;
        (after - (from + bytes) <= GAP && after_to.wrapping_sub(after) == to.wrapping_sub(from)).then_some(moved)
    }

    pub fn from_american(&self, address: u32) -> Option<u32> {
        Self::look_up(&self.there, address)
    }

    pub fn to_american(&self, address: u32) -> Option<u32> {
        Self::look_up(&self.back, address)
    }
}

type Places = BTreeSet<(u32, Mode)>;

/// a version's code, cut into functions the same way as every other version's
pub struct Cut {
    pub program: Program,
    pub analysis: Analysis,
    /// what hand-written functions replace, the divisions run on the host included
    pub overrides: Vec<overrides::Override>,
    pub files: Vec<overrides::File>,
    pub natives: Vec<natives::Native>,
    pub title: u64,
}

/// runs work on every item at once: at most six versions, far below 75% of the cores
fn at_once<T: Sync, R: Send>(items: &[T], work: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    std::thread::scope(|scope| {
        let threads: Vec<_> = items.iter().enumerate().map(|(i, item)| scope.spawn({ let work = &work; move || work(i, item) })).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    })
}

fn load(version: &Version) -> Result<Cut, String> {
    let title = Title::load(&version.rom).map_err(|e| format!("{}: {e}", version.rom.display()))?;
    let mods = Mods { code: Some(&version.code), exheader: Some(&version.exheader), romfs: None };
    let mut programs = recomp3ds::programs(&title, mods).map_err(|e| format!("{}: {e}", version.name))?;
    if programs.len() != 1 {
        return Err(format!("{} has modules, which are not handled", version.name));
    }
    let mut program = programs.remove(0).1;
    let files = version.overrides.as_deref().map(overrides::load).transpose()?.unwrap_or_default();
    let mut replaced: Vec<overrides::Override> = files.iter().flat_map(|file| file.overrides.iter().cloned()).collect();
    // same as 3dsrecomp's build::generate: the C library's divisions run on the host
    let found: Vec<_> = natives::find(&program.text).into_iter()
        .filter(|native| !replaced.iter().any(|item| item.address == native.address)).collect();
    if !found.is_empty() {
        replaced.extend(overrides::parse(&natives::source(&found))?);
    }
    for item in &replaced {
        program.seeds.insert(0, (item.address, Source::Override));
    }
    let analysis = discover::analyze(&program);
    Ok(Cut { program, analysis, overrides: replaced, files, natives: found, title: title.program_id() })
}

/// loads the versions and finds their functions: each on its own first, then again with what was found in any of them
pub fn cut(versions: &[Version]) -> Result<Vec<Cut>, String> {
    let mut cuts = at_once(versions, |_, version| load(version)).into_iter().collect::<Result<Vec<_>, _>>()?;
    if std::env::var_os("RECOMP_CUTS").is_some() {
        for cut in &cuts {
            let kept = shared::functions(&cut.analysis).0;
            let sum = |f: &dyn Fn(&&discover::Function) -> bool| kept.values().filter(|x| f(x)).map(|f| f.instructions.len()).sum::<usize>();
            let distinct: BTreeSet<u32> = kept.values().flat_map(|f| f.instructions.iter().copied()).collect();
            println!("first cut: {} found, {} kept, {} instructions, {} distinct, thumb {}, called {}, pointers {}", cut.analysis.functions.len(), kept.len(),
                sum(&|_| true), distinct.len(), sum(&|f| f.mode == Mode::Thumb), sum(&|f| f.source == Source::Call), kept.values().filter(|f| f.source == Source::Pointer).count());
        }
    }
    let known = at_once(&cuts, |_, cut| {
        let mut ends = discover::called(&cut.program, &cut.analysis);
        ends.retain(|&(address, _)| cut.program.text.contains(address)); // data taken for code calls anywhere
        ends.extend(cut.overrides.iter().map(|item| (item.address & !1, if item.address & 1 != 0 { Mode::Thumb } else { Mode::Arm })));
        let starts: Places = cut.analysis.functions.iter().map(|(&entry, f)| (entry, f.mode)).chain(ends.iter().copied()).collect();
        Known { starts, ends, joins: cut.analysis.joins.clone() }
    });
    let everywhere = |pick: &dyn Fn(usize) -> Places| -> Places {
        (0..versions.len())
            .flat_map(|v| pick(v).into_iter().filter_map(|(address, mode)| Some((versions[v].map.to_american(address)?, mode))).collect::<Vec<_>>())
            .collect()
    };
    // guesses go differently in each version: what starts a function in one can be a place inside another function in the
    // next, a jump table's case for example. Such a place is one to come in at in all of them, unless something calls it
    let inside = at_once(&cuts, |_, cut| {
        let starts = &cut.analysis.functions;
        starts.values().flat_map(|f| f.instructions.iter().map(|&address| (address, f.mode)))
            .filter(|(address, _)| !starts.contains_key(address)).collect::<Places>()
    });
    let ends = everywhere(&|v| known[v].ends.clone());
    let starts = everywhere(&|v| known[v].starts.clone());
    let mut joins = everywhere(&|v| known[v].joins.clone());
    let american = &cuts[0].program;
    // only where the version has the same kind of instruction there, a map's piece can be a changed function
    let own = |v: usize, places: &Places| -> Places {
        let (cut, map) = (&cuts[v], &versions[v].map);
        places.iter()
            .filter_map(|&(address, mode)| {
                let there = map.from_american(address)?;
                let offset = there.checked_sub(cut.program.text.base)? as usize;
                let literal = *cut.analysis.map.get(offset)? == Byte::Literal;
                let same = american.text.read16(address + 2).map(|half| half >> 8) == cut.program.text.read16(there + 2).map(|half| half >> 8);
                (!literal && (same || mode == Mode::Thumb)).then_some((there, mode))
            })
            .collect()
    };
    let order: Vec<usize> = (0..versions.len()).collect();
    // a word of data that happens to look like the address of Thumb code leads into the middle of ARM code, somewhere else in
    // every version. Such a guess goes when more versions run the place in the other mode; a wrongly dropped one would only
    // be left to the interpreter
    let held = at_once(&cuts, |_, cut| {
        cut.analysis.functions.values().flat_map(|f| f.instructions.iter().map(|&address| (address, f.mode))).collect::<Places>()
    });
    let votes = at_once(&order, |_, &v| -> Vec<((u32, Mode), i32)> {
        starts.iter().filter(|&place| !ends.contains(place)).filter_map(|&(address, mode)| {
            let there = versions[v].map.from_american(address)?;
            let other = match mode {
                Mode::Thumb => held[v].contains(&(there & !3, Mode::Arm)),
                Mode::Arm => held[v].contains(&(there, Mode::Thumb)) || held[v].contains(&(there + 2, Mode::Thumb)),
            };
            Some(((address, mode), if held[v].contains(&(there, mode)) { 1 } else { -(other as i32) }))
        }).collect()
    });
    let mut score: BTreeMap<(u32, Mode), i32> = BTreeMap::new();
    for (place, vote) in votes.into_iter().flatten() {
        *score.entry(place).or_default() += vote;
    }
    let dropped: Places = score.into_iter().filter(|&(_, score)| score < 0).map(|(place, _)| place).collect();
    let mut demoted: Places = at_once(&order, |_, &v| -> Places {
        starts.iter().copied().filter(|&(address, mode)| {
            versions[v].map.from_american(address).is_some_and(|there| inside[v].contains(&(there, mode)))
        }).collect()
    }).into_iter().flatten().filter(|place| !ends.contains(place) && !dropped.contains(place)).collect();
    joins.extend(demoted.iter().copied());
    let mut again = Vec::new();
    for round in 0..4 {
        again = at_once(&cuts, |v, cut| {
            let mut own_ends = own(v, &ends);
            own_ends.extend(known[v].ends.iter().copied());
            let mut gone = own(v, &demoted);
            gone.extend(own(v, &dropped));
            let mut own_starts = own(v, &starts);
            own_starts.extend(known[v].starts.iter().copied());
            own_starts.retain(|place| !gone.contains(place) || own_ends.contains(place));
            let mut own_joins = own(v, &joins);
            own_joins.extend(known[v].joins.iter().copied());
            discover::analyze_known(&cut.program, &cut.analysis, &Known { starts: own_starts, ends: own_ends, joins: own_joins })
        });
        // a place nothing holds any more in some version starts a function after all
        let lost: Places = at_once(&again, |v, analysis| -> Places {
            let held: Places = analysis.functions.values().flat_map(|f| f.instructions.iter().map(|&address| (address, f.mode))).collect();
            demoted.iter().copied().filter(|&place| own(v, &BTreeSet::from([place])).iter().any(|there| !held.contains(there))).collect()
        }).into_iter().flatten().collect();
        if std::env::var_os("RECOMP_CUTS").is_some() {
            println!("round {round}: {} wrong guesses, {} places inside other functions, {} of them held by none", dropped.len(), demoted.len(), lost.len());
        }
        if lost.is_empty() {
            break;
        }
        demoted.retain(|place| !lost.contains(place));
    }
    for (cut, analysis) in cuts.iter_mut().zip(again) {
        cut.analysis = analysis;
    }
    Ok(cuts)
}

/// a function in the one program: which of each version's functions it is
pub struct Shared {
    /// index into the version's bodies
    pub of: Vec<Option<usize>>,
}

/// each version's functions as C, sorted by address
pub fn bodies(cuts: &[Cut]) -> Vec<Vec<Body>> {
    at_once(cuts, |_, cut| {
        let functions: Vec<_> = shared::functions(&cut.analysis).0.into_iter().collect();
        let chunk = functions.len().div_ceil(4).max(1); // six versions * 4 = 24 of 32 threads
        std::thread::scope(|scope| {
            let parts: Vec<_> = functions.chunks(chunk)
                .map(|part| scope.spawn(|| part.iter().map(|&(entry, function)| shared::body(&cut.program, entry, function)).collect::<Vec<_>>()))
                .collect();
            parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
        })
    })
}

/// puts the versions' functions with the same C together. Of several equal ones (thunks) the one at the matching
/// address is taken first, so that what calls them stays the same too
pub fn share(versions: &[Version], bodies: &[Vec<Body>]) -> Vec<Shared> {
    let mut all: Vec<Shared> = Vec::new();
    let mut by_text: HashMap<&str, Vec<usize>> = HashMap::new();
    for (v, functions) in bodies.iter().enumerate() {
        let mut left = Vec::new();
        let place = |all: &[Shared], number: usize| {
            all[number].of.iter().enumerate().find_map(|(w, of)| versions[w].map.to_american(bodies[w][(*of)?].entry))
        };
        for (i, body) in functions.iter().enumerate() {
            let american = versions[v].map.to_american(body.entry);
            let same = by_text.get(body.text.as_str()).into_iter().flatten().copied()
                .find(|&number| all[number].of[v].is_none() && american.is_some() && place(&all, number) == american);
            match same {
                Some(number) => all[number].of[v] = Some(i),
                None => left.push(i),
            }
        }
        for i in left {
            let numbers = by_text.entry(functions[i].text.as_str()).or_default();
            match numbers.iter().copied().find(|&number| all[number].of[v].is_none()) {
                Some(number) => all[number].of[v] = Some(i),
                None => {
                    numbers.push(all.len());
                    let mut of = vec![None; bodies.len()];
                    of[v] = Some(i);
                    all.push(Shared { of });
                }
            }
        }
    }
    all
}

/// writes the C of one program for all the versions in the list; the host calls the mods' functions named in wanted.
/// Returns the names of the files to compile and each version's title id
pub fn generate(versions: &[Version], wanted: &[String], out: &Path) -> Result<(Vec<String>, Vec<u64>), String> {
    let cuts = cut(versions)?;
    let bodies = bodies(&cuts);
    let shared = share(versions, &bodies);
    let files = crate::one_program::write(out, versions, &cuts, &bodies, &shared, wanted)?;
    Ok((files, cuts.iter().map(|cut| cut.title).collect()))
}

/// how much code one program for all versions has, by the instructions its functions are made from
pub fn measure(list: &Path, out: &Path) -> Result<(), String> {
    let versions = read_list(list)?;
    let cuts = cut(&versions)?;
    let bodies = bodies(&cuts);
    let shared = share(&versions, &bodies);
    let mut sum = 0;
    let mut first = 0;
    for (v, version) in versions.iter().enumerate() {
        let own: usize = bodies[v].iter().map(|body| body.instructions).sum();
        let new: Vec<&Body> = shared.iter().filter(|s| s.of[..v].iter().all(Option::is_none)).filter_map(|s| s.of[v]).map(|i| &bodies[v][i]).collect();
        let added: usize = new.iter().map(|body| body.instructions).sum();
        sum += added;
        first = if v == 0 { own } else { first };
        println!("{:10} {:6} functions {:8} instructions, new {:6} functions {:8} instructions, together {:.3}x", version.name,
            bodies[v].len(), own, new.len(), added, sum as f64 / first as f64);
    }
    // the ones another version has at the matching address, but with other C: what to look at to share more
    let mut lines = String::from("version\taddress\tamerican\tinstructions\tamerican instructions\n");
    let american: BTreeMap<u32, &Body> = bodies[0].iter().map(|body| (body.entry, body)).collect();
    for s in shared.iter().filter(|s| s.of[0].is_none()) {
        for (v, i) in s.of.iter().enumerate().filter_map(|(v, i)| Some((v, (*i)?))) {
            let body = &bodies[v][i];
            let place = versions[v].map.to_american(body.entry);
            let there = place.and_then(|place| american.get(&place));
            if let (Some(folder), Some(there)) = (std::env::var_os("RECOMP_CUTS"), there) {
                let folder = PathBuf::from(folder);
                if folder.is_dir() && there.instructions == body.instructions {
                    let _ = std::fs::write(folder.join(format!("{}_{:08X}_a.txt", versions[v].name, body.entry)), &there.text);
                    let _ = std::fs::write(folder.join(format!("{}_{:08X}_b.txt", versions[v].name, body.entry)), &body.text);
                }
            }
            lines += &format!("{}\t{:08X}\t{}\t{}\t{}\n", versions[v].name, body.entry, place.map_or("-".into(), |p| format!("{p:08X}")),
                body.instructions, there.map_or("-".into(), |b| b.instructions.to_string()));
        }
    }
    std::fs::write(out, lines).map_err(|e| e.to_string())
}

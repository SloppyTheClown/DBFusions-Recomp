/// what is known about a program's code before it gets cut into funcs, see analyze_known
/// all of it as (addr, mode)
#[derive(Default)]
pub struct Known {
    /// every func start
    pub starts: BTreeSet<(u32, Mode)>,
    /// the starts where every other func ends too, what calls lead to
    pub ends: BTreeSet<(u32, Mode)>,
    /// more places to come in
    pub joins: BTreeSet<(u32, Mode)>,
}

/// where the calls in the funcs found lead, tail calls too
/// compilers write a func in one piece, so a branch across the start of a called func leaves its own func
pub fn called(program: &Program, analysis: &Analysis) -> BTreeSet<(u32, Mode)> {
    let mut targets = BTreeSet::new();
    let mut branches = BTreeSet::new();
    for function in analysis.functions.values() {
        for &address in &function.instructions {
            let flow = match function.mode {
                Mode::Arm => program.text.read32(address).map(|word| arm::decode(word, address).flow),
                Mode::Thumb => {
                    program.text.read16(address).map(|half| thumb::decode(half, program.text.read16(address + 2), address).0.flow)
                }
            };
            match flow {
                Some(Flow::Branch { target, link: true }) => targets.insert((target, function.mode)),
                Some(Flow::CallOtherMode { target }) => targets.insert((target, function.mode.other())),
                Some(Flow::Branch { target, link: false }) => branches.insert((address, target, function.mode)),
                _ => false,
            };
        }
    }
    let starts: BTreeSet<u32> = targets.iter().map(|&(address, _)| address).collect();
    for (from, to, mode) in branches {
        if from != to && starts.range(from.min(to) + 1..=from.max(to)).next().is_some() {
            targets.insert((to, mode));
        }
    }
    targets
}

/// cuts a program into funcs again from starts that are all known
/// what a func holds then only depends on its code and on known, so two versions of a game w/ the same code
/// and the same known places get the same funcs. first is what analyze found
pub fn analyze_known(program: &Program, first: &Analysis, known: &Known) -> Analysis {
    let mut before = BTreeSet::new();
    loop {
        let analysis = analyze_from(program, first, known, &before);
        // data taken for code marked these as its literals (text in front of a function did): they go before it
        let empty = |functions: &BTreeMap<u32, Function>, address: &u32| functions.get(address).is_none_or(|f| f.instructions.is_empty());
        let lost: BTreeSet<(u32, Mode)> = known.ends.iter().copied()
            .filter(|place| !before.contains(place) && empty(&analysis.functions, &place.0) && !empty(&first.functions, &place.0)).collect();
        if lost.is_empty() {
            return analysis;
        }
        before.extend(lost);
    }
}

fn analyze_from(program: &Program, first: &Analysis, known: &Known, before: &BTreeSet<(u32, Mode)>) -> Analysis {
    let mut discovery = Discovery {
        text: &program.text,
        slots: program.slots.as_ref(),
        analysis: Analysis {
            functions: BTreeMap::new(),
            // the literals stay, so where a func stops doesn't depend on the order
            map: first.map.iter().map(|&byte| if byte == Byte::Literal { byte } else { Byte::Unknown }).collect(),
            indirect_sites: 0,
            jump_tables: 0,
            svc_sites: 0,
            dead_ends: 0,
            joins: BTreeSet::new(),
        },
        entries: None,
        // what is called for certain first: data taken for code would mark parts of it as its literals
        queue: before.iter().chain(known.starts.intersection(&known.ends)).chain(known.starts.difference(&known.ends))
            .map(|&(address, mode)| (address, mode, Source::Call, true)).collect(),
        overridden: known.ends.clone(),
        guesses: VecDeque::new(),
        guessing: false,
        trial: None,
        rejected: BTreeSet::new(),
        guessed: BTreeSet::new(),
        modes: vec![0; program.text.bytes.len()],
        joins: known.joins.clone(),
        cuts: BTreeMap::new(),
        all_known: true,
    };
    discovery.run();
    discovery.split_huge();
    discovery.label_joins();
    discovery.analysis
}

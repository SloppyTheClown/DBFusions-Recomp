//! splits and joins a save like the port does, to compare with modkit/ex_save.py (tests/ex_save_port_test.py)
//! ex_save_tool [--versions <file>] split <save folder> <output folder> [<previous split save>] | join <save folder> <output folder> <limit>
//!              session <user folder> <limit> <modded: 0|1> [<folder of what the game writes> | -]...
//! session is a run of the game: what it finds goes to <user folder>/opened, then it saves once per folder, - = it formats its save
//! --versions: the moves of mods that go into slots, one "<id in hex> <number> <position> <first: 0|1>" each line
//! put into Zakuro's examples by fix_zakuro.py

use std::path::Path;

use zakuro_core::ex_save::{join, left_out, parse_versions, split, Active, Extra, Save, Version, EX_NAME, NAMES};

fn read(folder: &str) -> Result<(Save, Option<Extra>), String> {
    let file = |name: &str| std::fs::read(Path::new(folder).join(name));
    let mut files: [Vec<u8>; 4] = Default::default();
    for (data, name) in files.iter_mut().zip(NAMES) {
        *data = file(name).map_err(|error| format!("{name}: {error}"))?;
    }
    let extra = file(EX_NAME).ok().map(|data| Extra::parse(&data)).transpose()?;
    Ok((Save::parse(&files)?, extra))
}

fn session(user_dir: &Path, limit: &str, modded: &str, writes: &[&str], versions: Vec<Version>) -> Result<(), String> {
    let text = |error: std::io::Error| error.to_string();
    let mut active = Active::open(user_dir, limit.parse().map_err(|_| "no limit")?, modded == "1", versions)?;
    let copy = |from: &Path, to: &Path| -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for name in NAMES.into_iter().filter(|name| from.join(name).is_file()) {
            std::fs::copy(from.join(name), to.join(name))?;
        }
        Ok(())
    };
    if active.work.is_dir() {
        copy(&active.work, &user_dir.join("opened")).map_err(text)?;
    }
    for &folder in writes {
        if folder == "-" {
            let _ = std::fs::remove_dir_all(&active.work);
            std::fs::create_dir_all(&active.work).map_err(text)?;
        } else {
            copy(Path::new(folder), &active.work).map_err(text)?;
        }
        if let Err(reason) = active.publish() {
            println!("not written: {reason}");
        }
    }
    Ok(())
}

fn run(mut arguments: &[&str]) -> Result<(), String> {
    let mut versions = Vec::new();
    if let ["--versions", file, rest @ ..] = arguments {
        versions = parse_versions(&std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?);
        arguments = rest;
    }
    if let ["session", user_dir, limit, modded, writes @ ..] = arguments {
        return session(Path::new(user_dir), limit, modded, writes, versions);
    }
    let (command, folder, output) = match arguments {
        [command, folder, output, ..] => (*command, *folder, Path::new(output)),
        _ => return Err("wrong arguments".into()),
    };
    let (mut save, mut extra) = read(folder)?;
    if command == "split" {
        let (previous, previous_extra) = arguments.get(3).map(|folder| read(folder)).transpose()?.unzip();
        let previous_extra = previous_extra.flatten();
        let kept = match &previous {
            Some(previous) => left_out(previous, previous_extra.as_ref(), save.limit(), &versions)?,
            None => Default::default(),
        };
        extra = split(&mut save, previous.as_ref(), previous_extra.as_ref(), &versions, &kept)?;
        if let Some(problem) = save.problems(&versions).first() {
            return Err(problem.clone());
        }
    } else {
        let limit = arguments.get(3).and_then(|limit| limit.parse().ok()).ok_or("no limit")?;
        join(&mut save, extra.as_ref(), limit, &versions)?;
        extra = None;
    }
    std::fs::create_dir_all(output).map_err(|error| error.to_string())?;
    let extra = extra.map(|extra| (EX_NAME, extra.bytes()));
    for (name, data) in NAMES.into_iter().zip(save.files()).chain(extra) {
        std::fs::write(output.join(name), data).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let Err(reason) = run(&arguments.iter().map(String::as_str).collect::<Vec<_>>()) {
        eprintln!("error: {reason}");
        std::process::exit(1);
    }
}

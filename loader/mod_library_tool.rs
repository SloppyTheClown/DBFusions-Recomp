//! does what the Mods window does, to compare with modkit/modpack.py (tests/mod_library_test.py)
//! mod_library_tool <data folder> list | install <zip> | older <zip> | enable <id> | disable <id> | up <id> | down <id>
//!                  | new <id> <key> | replace <id> <key> | remove <id> | avatar <id> <key>
//!                  | recipe <id> <new zip> | complete <recipe> <download> <new zip>
//!                  | profile <name> | export <name> <new zip> | import <zip>
//! put into Zakuro's examples by fix_zakuro.py

use std::path::Path;

use zakuro_core::mods::packages::library::{change, Change, Library, Refusal};
use zakuro_core::mods::packages::{profiles, recipes, Place};

fn run(arguments: &[&str]) -> Result<(), String> {
    let [data, what, rest @ ..] = arguments else { return Err("see the top of mod_library_tool.rs".into()) };
    let data = Path::new(data);
    let done = match (*what, rest) {
        ("recipe", [id, target]) => Some(recipes::save(data, id, Path::new(target))?),
        ("complete", [recipe, download, target]) => {
            recipes::complete(Path::new(recipe), Path::new(download), Path::new(target))?;
            Some(format!("{target} is complete."))
        }
        ("profile", [name]) => Some(profiles::create(data, name)?.display().to_string()),
        ("export", [name, target]) => Some(profiles::export(data, name, Path::new(target))?),
        ("import", [zip]) => Some(profiles::import(data, Path::new(zip))?),
        _ => None,
    };
    if let Some(done) = done {
        println!("{done}");
        return Ok(());
    }
    let wanted = match (*what, rest) {
        ("list", []) => None,
        ("install" | "older", [zip]) => Some(Change::Install { zip: zip.into(), older: *what == "older" }),
        ("enable" | "disable", [id]) => Some(Change::Switch { id: id.to_string(), on: *what == "enable" }),
        ("up" | "down", [id]) => Some(Change::Move { id: id.to_string(), up: *what == "up" }),
        ("new", [id, key]) => Some(Change::Put { id: id.to_string(), key: key.to_string(), place: Place::New }),
        ("replace", [id, key]) => Some(Change::Put { id: id.to_string(), key: key.to_string(), place: Place::Replace }),
        ("avatar", [id, key]) => Some(Change::PutAvatar { id: id.to_string(), key: key.to_string() }),
        ("remove", [id]) => Some(Change::Remove { id: id.to_string() }),
        _ => return Err("see the top of mod_library_tool.rs".into()),
    };
    if let Some(wanted) = wanted {
        let done = change(data, &wanted).map_err(|refusal| match refusal {
            Refusal::Older(text) | Refusal::Other(text) => text,
        })?;
        println!("{done}");
    }
    let library = Library::open(data)?;
    for one in &library.mods {
        println!("{} {} {}", if one.on { "on" } else { "off" }, one.file, one.title);
        for problem in &one.problems {
            println!("    {}: {}", if problem.is_serious { "PROBLEM" } else { "repaired" }, problem.text);
        }
        for content in &one.contents {
            println!("    {}: {}", content.path.join("/"), content.note);
        }
    }
    for (file, error) in &library.refused {
        println!("refused: {file}: {error}");
    }
    for conflict in &library.conflicts {
        println!("conflict: {} wins over {}", conflict.winner, conflict.loser);
    }
    Ok(())
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let Err(error) = run(&arguments.iter().map(String::as_str).collect::<Vec<_>>()) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

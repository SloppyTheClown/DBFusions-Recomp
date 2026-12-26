//! the mod loader's converter from a command line, for checks: what it finds in a download, and the package it makes
//! cargo run --release -p zakuro-core --example mod_converter_tool -- <game.3ds> <download or folder> <package.zip> [name=value]...
//!   names: character (its look, 025a), new (add a character with this name), like (who it starts as, an id such as 0x64A, else the
//!   likely one), avatar (its look), tables (a mod's zip or root.jarc), variant, name, author, repair=no;
//!   find=<word> lists characters
//! parts take the models it guesses, part.<name>=<file of the download> chooses one

use std::path::{Path, PathBuf};

use zakuro_core::mods::packages::converter::{self, Choices, Download, NewCharacter};

fn run() -> Result<(), String> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [rom, source, out, options @ ..] = &words[..] else { return Err("needs the game, a download and the package to write".into()) };
    let option = |name: &str| options.iter().find_map(|word| word.strip_prefix(name)?.strip_prefix('=')).map(str::to_string);
    let (game, characters, _) = converter::read_game(Path::new(rom))?;
    println!("{} characters", characters.len());
    if let Some(word) = option("find") {
        for character in characters.iter().filter(|character| character.name.contains(&word)) {
            println!("  {:?} {} {}", character.number, character.name, character.look);
        }
    }
    let download = Download::open(Path::new(source), &game)?;
    let mut details = download.details.clone();
    details.name = option("name").unwrap_or(details.name);
    details.author = option("author").unwrap_or(details.author);
    for problem in &download.problems {
        println!("{}: {}", if problem.is_serious { "can't be repaired" } else { "wrong" }, problem.text);
    }
    println!("{details:?}\nvariants {:?}\nlook {:?}, {} models", download.variants, download.look, download.models.len());
    let character = option("character");
    let likely = download.likely(&game, &characters);
    println!("likely {:?}", likely.map(|character| (character.number, &character.name)));
    let new = match option("new") {
        Some(name) => {
            let wearer = likely.cloned();
            let like = match option("like") {
                Some(id) => characters.iter().find(|character| format!("0x{:X}", character.id).eq_ignore_ascii_case(&id)),
                None => likely,
            };
            let like = like.ok_or("say who it is like: like=0x<id>")?.clone();
            Some(NewCharacter { like, wearer, name, avatar: option("avatar").or_else(|| download.avatars.first().cloned()) })
        }
        None => None,
    };
    let mut parts = if character.is_some() || new.is_some() { download.parts(&game, new.as_ref()) } else { Vec::new() };
    for part in &mut parts {
        part.file = option(&format!("part.{}", part.part)).or(part.file.take());
    }
    println!("parts {parts:?}");
    let choices = Choices { variant: option("variant"), character, new, parts, tables: option("tables").map(PathBuf::from), repair: option("repair").as_deref() != Some("no") };
    let made = download.convert(&game, &details, &choices, Path::new(out))?;
    println!("{} items in {}\nnotes {:?}\nleft out {:?}", made.items, made.zip.display(), made.notes, made.left_out);
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("mod_converter_tool: {error}");
        std::process::exit(1);
    }
}

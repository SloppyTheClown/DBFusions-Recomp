//! unpacks the texture packs of the mods that are on into <data>/mods/<game>/textures/packages/<mod id>, where Zakuro finds them
//! w/ the player's own; folders of other mods there are deleted
//! put into Zakuro by fix_zakuro.py as a module of packages.rs

use std::collections::HashSet;
use std::path::Path;

use super::{is_game_path, Package, game};

const FOLDER: &str = "packages";
/// in a mod's folder: the stamp of the package it is from
const FROM: &str = "package.txt";

/// the name Zakuro knows the texture by, the last part of its path in the zip
pub(super) fn name_of(file: &str) -> Option<&str> {
    let name = file.rsplit('/').next()?;
    (is_game_path(name) && name.starts_with("tex1_") && name.ends_with(".png")).then_some(name)
}

pub(super) fn unpack(data_dir: &Path, packages: &[Package]) {
    let folder = crate::mods::dir(data_dir, game()).join("textures").join(FOLDER);
    let with_textures: Vec<&Package> = packages.iter().filter(|package| !package.textures.is_empty()).collect();
    let wanted: HashSet<&str> = with_textures.iter().map(|package| package.id.as_str()).collect();
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let is_wanted = entry.file_name().to_str().is_some_and(|name| wanted.contains(name));
        if !is_wanted && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            if let Err(error) = std::fs::remove_dir_all(entry.path()) {
                log::warn!("mods: {}: {error}", entry.path().display());
            }
        }
    }
    for package in with_textures {
        if let Err(error) = unpack_one(&folder, package) {
            log::error!("mods: the textures of {} are left out: {error}", package.title);
        }
    }
}

fn unpack_one(folder: &Path, package: &Package) -> Result<(), String> {
    // the id becomes the name of a folder that is deleted later
    if !package.id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') || package.id.is_empty() {
        return Err(format!("{:?} can't be the name of a folder", package.id));
    }
    let target = folder.join(&package.id);
    let stamp = format!("{:08x}", package.stamp);
    if std::fs::read_to_string(target.join(FROM)).is_ok_and(|from| from == stamp) {
        return Ok(());
    }
    let problem = |error: std::io::Error| error.to_string();
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(problem)?;
    }
    std::fs::create_dir_all(&target).map_err(problem)?;
    for (name, texture) in &package.textures {
        let content = texture.unpacked().map_err(|error| format!("{name}: {error}"))?;
        std::fs::write(target.join(name), content).map_err(|error| format!("{name}: {error}"))?;
    }
    // last, so that a folder w/o it is one that was not finished
    std::fs::write(target.join(FROM), stamp).map_err(problem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_textures_by_name() {
        assert_eq!(name_of("files/textures/tex1_64x64_0123456789ABCDEF_5.png"), Some("tex1_64x64_0123456789ABCDEF_5.png"));
        for bad in ["readme.png", "tex1_.jpg", "tex1_a\\..\\b.png", "tex1_a:b.png", ""] {
            assert_eq!(name_of(bad), None, "{bad}");
        }
    }
}

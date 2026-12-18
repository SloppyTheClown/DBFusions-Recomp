"""fix_zakuro.py's changes for mod packages: zips in <data>/mods whose files are put into the game's CPKs as it reads them.

packages.rs reads the packages, cpk_layer.rs makes up a changed CPK; these are the places in Zakuro that use them.
"""

# a CPK with a mod's files is one more source of the layered RomFS's bytes, with another source under it
READ_SOURCE = '''/// the game's CPKs, files the game doesn't have go into the second, the update's
const CPKS: [(&str, bool); 2] = [("DOF.cpk", false), ("DOF_patch.cpk", true)];

/// reads a source from an offset of it
fn read_source(source: &Source, image: &[u8], within: u64, dest: &mut [u8]) {
    match source {
        Source::Image(at) => {
            let start = (at + within) as usize;
            if let Some(bytes) = image.get(start..start + dest.len()) {
                dest.copy_from_slice(bytes);
            }
        }
        Source::Memory(data) => dest.copy_from_slice(&data[within as usize..within as usize + dest.len()]),
        Source::Host(path) => read_host(path, within, dest),
        Source::Cpk(cpk, original) => cpk.read(&|at, out| read_source(original, image, at, out), within, dest),
    }
}

'''

CHANGE_CPKS = '''    /// puts files into the CPKs in the dir at, returns the paths of those that went in
    fn change_cpks(&mut self, at: usize, files: &[CpkFile], (romfs, image): (&RomFs, &[u8]), changes: &mut Changes) -> Vec<String> {
        let mut paths = Vec::new();
        if files.is_empty() {
            return paths;
        }
        for (name, takes_new) in CPKS {
            let Some(index) = self.find_file(at, name) else { continue };
            let leaf = &mut self.leaves[index];
            let game = leaf.game.map(|at| Source::Image(romfs.base + romfs.header.file_data_offset as u64 + at));
            let from_mod = leaf.modded.is_some();
            let Some(original) = leaf.modded.take().or(game) else { continue };
            match ChangedCpk::new(&|at, out| read_source(&original, image, at, out), leaf.size, files, takes_new) {
                Ok(Some(cpk)) => {
                    log::info!("mods: {name}: {} files replaced, {} added", cpk.replaced.len(), cpk.added.len());
                    paths.extend(cpk.replaced.iter().chain(&cpk.added).cloned());
                    leaf.size = cpk.size;
                    leaf.modded = Some(Source::Cpk(Box::new(cpk), Box::new(original)));
                    changes.replaced += !from_mod as usize;
                    continue;
                }
                Ok(None) => {}
                Err(error) => log::warn!("mods: {name} stays as it is: {error}"),
            }
            if from_mod {
                leaf.modded = Some(original);
            }
        }
        paths
    }

'''

# which files went nowhere is only known once both the game's and the update's CPKs are done
REPORT_MISSING = '''    if !files.is_empty() {
        let layers = [title.layered.as_ref(), title.update().and_then(|update| update.title.layered.as_ref())];
        let used: Vec<&str> = layers.into_iter().flatten().flat_map(|layered| layered.packaged_files()).collect();
        for file in files.iter().filter(|file| !used.contains(&file.path.as_str())) {
            log::warn!("mods: the game has no {} to replace, it is left out", file.path);
        }
    }
'''

UPDATE_FAILED = '''            Err(error) => log::warn!("mods: {} can't be laid over the update: {error}", dir.display()),
        }
    }
'''

CHANGES = {
    "crates/zakuro-core/src/mods.rs": [
        ("use zakuro_fs::{lz77, patch, FsError, Title};\n",
         'use zakuro_fs::{lz77, patch, FsError, Title};\n\n#[path = "packages.rs"]\npub mod packages;\n'),
        ("    if !dir.is_dir() {\n        return;\n    }\n    if let Some((_, exheader))",
         "    let files = packages::load(data_dir, title.program_id());\n"
         "    if !dir.is_dir() && files.is_empty() {\n        return;\n    }\n    if let Some((_, exheader))"),
        ("    match title.lay_mods(&dir) {\n", "    match title.lay_mods(&dir, &files) {\n"),
        ("        match update.title.lay_mods(&dir) {\n", "        match update.title.lay_mods(&dir, &files) {\n"),
        (UPDATE_FAILED, UPDATE_FAILED + REPORT_MISSING),
    ],
    "crates/zakuro-fs/src/lib.rs": [
        ("pub mod cia;\n", "pub mod cia;\npub mod cpk_layer;\n"),
        ("    /// lays the mod in dir over the RomFS, returns",
         "    /// lays the mod in dir over the RomFS and puts files into its CPKs, returns"),
        ("    pub fn lay_mods(&mut self, dir: &Path) ", "    pub fn lay_mods(&mut self, dir: &Path, files: &[cpk_layer::CpkFile]) "),
        ("layered::Layered::new(romfs, self.image.data(), dir)?", "layered::Layered::with_files(romfs, self.image.data(), dir, files)?"),
    ],
    "crates/zakuro-fs/src/layered.rs": [
        ("use crate::romfs::RomFs;\nuse crate::romfs_build", "use crate::cpk_layer::{ChangedCpk, CpkFile};\nuse crate::romfs::RomFs;\nuse crate::romfs_build"),
        ("    /// a patched file, kept whole\n    Memory(Vec<u8>),\n",
         "    /// a patched file, kept whole\n    Memory(Vec<u8>),\n"
         "    /// a CPK with mods' files in it, and where the rest of it comes from\n    Cpk(Box<ChangedCpk>, Box<Source>),\n"),
        ("/// a stretch of the layered image after the metadata\n", READ_SOURCE + "/// a stretch of the layered image after the metadata\n"),
        ("    size: u64,\n    pub changes: Changes,\n",
         "    size: u64,\n    pub changes: Changes,\n    /// the paths in the CPKs that mods' files were put at\n    packaged: Vec<String>,\n"),
        ("    pub fn new(romfs: &RomFs, image: &[u8], dir: &Path) -> Result<Option<Layered>, FsError> {\n",
         "    pub fn new(romfs: &RomFs, image: &[u8], dir: &Path) -> Result<Option<Layered>, FsError> {\n"
         "        Layered::with_files(romfs, image, dir, &[])\n    }\n\n"
         "    /// the paths in the CPKs that mods' files were put at\n"
         "    pub fn packaged_files(&self) -> impl Iterator<Item = &str> {\n"
         "        self.packaged.iter().map(String::as_str)\n    }\n\n"
         "    /// as new, w/ files put into the CPKs too\n"
         "    pub fn with_files(romfs: &RomFs, image: &[u8], dir: &Path, packaged: &[CpkFile]) -> Result<Option<Layered>, FsError> {\n"),
        ("        if !changes.any() {\n            return Ok(None);\n        }\n        Ok(Some(tree.layout(romfs, changes)))\n",
         "        let packaged = tree.change_cpks(content, packaged, (romfs, image), &mut changes);\n"
         "        if !changes.any() {\n            return Ok(None);\n        }\n"
         "        Ok(Some(Layered { packaged, ..tree.layout(romfs, changes) }))\n"),
        ("            match &piece.source {\n                Source::Image(at) => {\n", "        }\n        count\n",
         "            read_source(&piece.source, image, within, dest);\n"),
        ("            Source::Host(path) => read_host(path, 0, &mut bytes),\n",
         "            Source::Host(path) => read_host(path, 0, &mut bytes),\n"
         "            // only small files are asked for, the game's modules\n            Source::Cpk(..) => return None,\n"),
        ("    /// a leaf's bytes as they are now,", CHANGE_CPKS + "    /// a leaf's bytes as they are now,"),
        ("        Layered { meta, pieces, size: base + end, changes }\n",
         "        Layered { meta, pieces, size: base + end, changes, packaged: Vec::new() }\n"),
    ],
}

# after mlua's line in zakuro-core/Cargo.toml; serde_json and flate2 are in Zakuro's lock file's reach already
DEPENDENCIES = ('zip = { version = "=9.7.0", default-features = false, features = ["deflate-flate2"] }\n'
                'flate2 = "1"\nserde_json = "1"\n')
OWN_FILES = {
    "crates/zakuro-core/src/packages.rs": "packages.rs",
    "crates/zakuro-core/examples/dump_romfs_file.rs": "dump_romfs_file.rs",
    "crates/zakuro-fs/src/cpk_layer.rs": "cpk_layer.rs",
}

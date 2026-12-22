//! the mod loader's program, see mod_loader.rs; fix_zakuro.py puts it into the port's copy of Zakuro as src/bin/mod_loader.rs
#![windows_subsystem = "windows"]

fn main() {
    zakuro::mod_loader::run();
}

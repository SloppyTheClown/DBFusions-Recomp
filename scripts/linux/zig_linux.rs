//! The C compiler and linker for the Linux build on a Windows PC: hands everything to `zig cc` for Linux.
//! Made by build.py (rustc -O). Environment: ZIG = zig.exe, ZIG_LINUX_TARGET = x86_64-linux-gnu.<oldest glibc>.
//! rustc and the cc crate name the target their own way, which Zig doesn't take, and ask for gcc's unwinder, which
//! Zig has as libunwind (built in, so that the player needs no libgcc_s). ZIG_LINUX_LIBRARIES = folder with the stand-ins for
//! libasound and libudev: found through -L, Zig 0.17 on Windows gives the linker a name it can't find, a whole path works.
use std::process::{exit, Command};

/// the argument Zig gets for one of the caller's, None = leave it out
fn changed(argument: &str) -> Option<String> {
    match argument {
        "--target=x86_64-unknown-linux-gnu" => None,
        "-lgcc_s" | "-lgcc_eh" => Some("-lunwind".into()),
        "-lasound" | "-ludev" => Some(format!("{}/lib{}.so", std::env::var("ZIG_LINUX_LIBRARIES").unwrap_or_default(), &argument[2..])),
        "-lgcc" => None,
        other => Some(other.into()),
    }
}

fn main() {
    let variable = |name: &str| std::env::var(name).unwrap_or_else(|_| { eprintln!("zig_linux: set {name}"); exit(2) });
    let mut command = Command::new(variable("ZIG"));
    // a copy of this program named zig_ar.exe is the archiver
    let archiver = std::env::current_exe().is_ok_and(|path| path.file_stem().is_some_and(|name| name == "zig_ar"));
    if archiver {
        command.arg("ar");
    } else {
        command.args(["cc", "-target", &variable("ZIG_LINUX_TARGET")]);
    }
    for argument in std::env::args().skip(1) {
        if let Some(file) = argument.strip_prefix('@') {
            // rustc's list of arguments, one a line, for command lines that are too long
            let text = std::fs::read_to_string(file).unwrap_or_else(|error| { eprintln!("zig_linux: {file}: {error}"); exit(2) });
            let lines: Vec<String> = text.lines().filter_map(changed).collect();
            let new = format!("{file}.zig");
            if let Err(error) = std::fs::write(&new, lines.join("\n")) { eprintln!("zig_linux: {new}: {error}"); exit(2) }
            command.arg(format!("@{new}"));
        } else if let Some(argument) = changed(&argument) {
            command.arg(argument);
        }
    }
    match command.status() {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(error) => { eprintln!("zig_linux: {error}"); exit(2) }
    }
}

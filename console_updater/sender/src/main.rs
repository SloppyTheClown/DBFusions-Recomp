//! send_console_build <folder with the .cia> <file for the keys> [<address of the 3DS> [<folder for the save's backups> [backup]]]
//! With "backup" at the end only the save is backed up.
//! The port's own sender (runtime/console_sync.rs) without the port: sends to one 3DS, prints what happens, ends with 0 when
//! the build is installed there. After the 3DS program updated itself it goes on until that program is back.
#[path = "../../../runtime/console_sync.rs"]
mod console_sync;
#[path = "../../../runtime/console_saves.rs"]
mod console_saves;

use console_sync::{Backups, ConsoleSync, Purpose, Status};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, pairs, address @ ..] = arguments.as_slice() else {
        eprintln!("send_console_build <folder with the .cia> <file for the keys> [<address of the 3DS> [<folder for the save's backups> [backup]]]");
        std::process::exit(2);
    };
    let saves = address.get(1).map_or_else(|| std::path::Path::new(pairs).with_file_name("save_backups_3ds"), Into::into);
    let backups = Backups { folder: saves, keep: console_saves::DEFAULT_KEPT };
    let purpose = if address.get(2).is_some_and(|word| word == "backup") { Purpose::BackUp } else { Purpose::Install };
    let sync = ConsoleSync::start(folder.into(), pairs.into(), address.first().cloned().unwrap_or_default(), backups, purpose);
    let mut last = String::new();
    loop {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let status = sync.status();
        let text = status.text();
        if text != last {
            println!("{text}");
            last = text;
        }
        match status {
            Status::Ready { .. } => sync.send(), // whoever starts this wants it
            Status::Installed(_) | Status::UpToDate(_) | Status::OldUpdater(_) | Status::BackedUp(_) => {
                if let Some(backup) = sync.backup() {
                    println!("{backup}");
                }
                return;
            }
            Status::Failed(_) | Status::Refused(_) | Status::BadBuild(_) | Status::NoBuild => std::process::exit(1),
            _ => {}
        }
    }
}

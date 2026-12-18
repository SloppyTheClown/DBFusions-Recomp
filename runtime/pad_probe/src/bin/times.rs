// Timestamps of Steam's emulated pad: several reads per poll, one poll per 8 ms
use windows::core::HSTRING;
use windows::Gaming::Input::{Gamepad, RawGameController};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
fn main() {
    let dll = std::env::args().nth(1).unwrap();
    unsafe { LoadLibraryW(&HSTRING::from(dll)).unwrap() };
    let pad = RawGameController::RawGameControllers().unwrap().GetAt(0).unwrap();
    let start = std::time::Instant::now();
    let mut line = String::new();
    for _ in 0..40 {
        let g = Gamepad::FromGameController(&pad).unwrap();
        let t: Vec<u64> = (0..3).map(|_| g.GetCurrentReading().unwrap().Timestamp).collect();
        line += &format!("{}us:{t:?} ", start.elapsed().as_micros());
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    println!("{line}");
}

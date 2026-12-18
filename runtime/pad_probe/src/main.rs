// Logs what Windows.Gaming.Input and XInput report under Steam's hook: pad_probe <steam hook dll or -> <seconds>
// "LOST" = the reading changed while its timestamp did not, which gilrs-core 0.6.8 throws away.
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Gaming::Input::{Gamepad, GamepadReading, RawGameController};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
fn values(r: &GamepadReading) -> (u32, [f64; 6]) {
    (r.Buttons.0, [r.LeftTrigger, r.RightTrigger, r.LeftThumbstickX, r.LeftThumbstickY, r.RightThumbstickX, r.RightThumbstickY])
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args[1] != "-" { println!("hook {:?}", unsafe { LoadLibraryW(&HSTRING::from(&args[1])) }); }
    let seconds: u64 = args[2].parse().unwrap();
    let start = Instant::now();
    let (mut polls, mut same_time, mut changed, mut lost, mut lines) = (0, 0, 0, 0, 0);
    let mut old: Vec<Option<GamepadReading>> = vec![None; 8];
    let mut packets = [u32::MAX; 4];
    let mut count = 99;
    while start.elapsed() < Duration::from_secs(seconds) {
        let at = start.elapsed().as_millis();
        let pads = RawGameController::RawGameControllers().unwrap();
        let n = pads.Size().unwrap();
        if n != count { count = n; println!("{at} ms: {n} controllers, {} gamepads", Gamepad::Gamepads().and_then(|g| g.Size()).unwrap_or(0)); }
        for i in 0..n.min(8) {
            let Ok(pad) = pads.GetAt(i) else { continue };
            let Ok(gamepad) = Gamepad::FromGameController(&pad) else { continue };
            let Ok(now) = gamepad.GetCurrentReading() else { continue };
            polls += 1;
            if let Some(before) = &old[i as usize] {
                let (t, v) = (before.Timestamp == now.Timestamp, values(before) != values(&now));
                same_time += t as u32; changed += v as u32; lost += (t && v) as u32;
                if v && lines < 200 { lines += 1; println!("{at} ms pad {i} t={} {:?}{}", now.Timestamp, values(&now), if t { " LOST" } else { "" }); }
            } else { println!("{at} ms pad {i} {:?} first t={} {:?}", pad.DisplayName(), now.Timestamp, values(&now)); }
            old[i as usize] = Some(now);
        }
        for slot in 0..4 {
            let mut s = XINPUT_STATE::default();
            if unsafe { XInputGetState(slot, &mut s) } == 0 && s.dwPacketNumber != packets[slot as usize] && lines < 400 {
                lines += 1; packets[slot as usize] = s.dwPacketNumber;
                println!("{at} ms xinput {slot} packet {} {:?}", s.dwPacketNumber, s.Gamepad);
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    println!("polls {polls}, same timestamp {same_time}, changed {changed}, changed but same timestamp (LOST) {lost}");
}

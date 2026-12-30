"""Makes the port use a copy of gilrs-core (controller library) that doesn't lose input under Steam Input and doesn't crash with a new controller.

    python fix_gilrs.py <port project dir> <dir for the copy>

1. gilrs-core 0.6.8 skips a reading whose timestamp equals the last one's, and forgets what changed in it. Steam's emulated
   pad is stamped with Windows' tick count, which moves every 15.6 ms, while gilrs reads every 8 ms: nearly half the readings
   are skipped, and a lost release leaves a direction held (measured 2026-12-17).
   The copy compares the values every time instead.
2. Its Windows half reads the controllers on one thread and hears of new ones on another. A button of a new controller can come
   before "connected": gilrs-core then has the controller, gilrs has no data for it and stops with "index out of bounds" in
   gamepad.rs:474 (0.3.1 under Proton on a Steam Deck, 2026-12-29). The copy says "connected" first, whatever comes first.
3. Proton has no NonRoamableId for some controllers ("Not implemented"). One of them there at the start, and no controller worked at all;
   one that came later was left out (seen on the Deck with a plain Xbox 360 pad, 2026-12-29). The copy tells those apart by their object
   (COM gives one object one IUnknown), and a controller that can't be read doesn't take the others with it.
"""
import json
import shutil
import subprocess
import sys
from pathlib import Path

SOURCE = "src/platform/windows_wgi/gamepad.rs"
CHANGES = [
    ("""                        // Skip if this is the same reading as the last one.
                        if old_reading.time() == new_reading.time() {
                            continue;
                        }
""", """                        // No skipping on an equal timestamp: Steam's emulated pad repeats them while its values change.
"""),
    ("""    gamepads: Vec<Gamepad>,
    rx: Receiver<WgiEvent>,
""", """    gamepads: Vec<Gamepad>,
    /// what a new controller did before it was announced, comes right after its Connected
    after_connected: Option<Event>,
    rx: Receiver<WgiEvent>,
"""),
    ("""        Ok(Gilrs {
            gamepads,
            rx,
""", """        Ok(Gilrs {
            gamepads,
            after_connected: None,
            rx,
"""),
    ("""    pub(crate) fn next_event(&mut self) -> Option<Event> {
""", """    pub(crate) fn next_event(&mut self) -> Option<Event> {
        if let Some(event) = self.after_connected.take() {
            return Some(event);
        }
"""),
    ("""    pub(crate) fn next_event_blocking(&mut self, timeout: Option<Duration>) -> Option<Event> {
""", """    pub(crate) fn next_event_blocking(&mut self, timeout: Option<Duration>) -> Option<Event> {
        if let Some(event) = self.after_connected.take() {
            return Some(event);
        }
"""),
    ("""            Some(id) => id,
            None => match Gamepad::new(self.gamepads.len() as u32, wgi_event.raw_game_controller) {
                Ok(gamepad) => {
                    self.gamepads.push(gamepad);
                    self.gamepads.len() - 1
                }
""", """            Some(id) => id,
            // gone before it was ever announced
            None if wgi_event.event == EventType::Disconnected => return None,
            None => match Gamepad::new(self.gamepads.len() as u32, wgi_event.raw_game_controller) {
                Ok(gamepad) => {
                    self.gamepads.push(gamepad);
                    let id = self.gamepads.len() - 1;
                    // gilrs makes its data of a controller with Connected, any other event before it is an index out of bounds there
                    if wgi_event.event != EventType::Connected {
                        self.gamepads[id].is_connected = true;
                        self.after_connected = Some(Event { id, event: wgi_event.event, time: wgi_event.time });
                        return Some(Event { id, event: EventType::Connected, time: wgi_event.time });
                    }
                    id
                }
"""),
    ("""        let gamepads = (0..count)
            .map(|i| {
                let controller = raw_game_controllers
                    .GetAt(i)
                    .map_err(|e| PlatformError::Other(Box::new(e)))?;
                Gamepad::new(i, controller)
            })
            .collect::<Result<Vec<_>, _>>()?;
""", """        // one that can't be read doesn't take the others with it
        let mut gamepads: Vec<Gamepad> = Vec::new();
        for controller in (0..count).filter_map(|i| raw_game_controllers.GetAt(i).ok()) {
            match Gamepad::new(gamepads.len() as u32, controller) {
                Ok(gamepad) => gamepads.push(gamepad),
                Err(e) => error!("a controller is left out: {e}"),
            }
        }
"""),
    ("""                        let id: HSTRING = match controller.NonRoamableId() {
""", """                        let id: HSTRING = match controller_id(controller) {
"""),
    # the thread must not end with one controller that can't be read
    ("""                                    Ok(wgi_gamepad) => {
                                        Reading::Gamepad(wgi_gamepad.GetCurrentReading().unwrap())
                                    }
                                    _ => Reading::Raw(RawGamepadReading::new(controller).unwrap()),
                                };
""", """                                    Ok(wgi_gamepad) => wgi_gamepad.GetCurrentReading().map(Reading::Gamepad),
                                    _ => RawGamepadReading::new(controller).map(Reading::Raw),
                                };
                                let Ok(reading) = reading else { continue };
"""),
    ("""                            if e.code().is_err() {
                                error!("Reading::update() function failed with {e}");
                            }
""", """                            // at most one line a minute, this comes every 8 ms
                            if e.code().is_err() && last_failed_get_id.map_or(true, |x| x.elapsed().as_secs() > 59) {
                                error!("Reading::update() function failed with {e}");
                                last_failed_get_id = Some(Instant::now());
                            }
"""),
    ("""            match wgi_event.raw_game_controller.NonRoamableId() {
""", """            match controller_id(&wgi_event.raw_game_controller) {
"""),
    ("""        let non_roamable_id = raw_game_controller
            .NonRoamableId()
            .map_err(""", """        let non_roamable_id = controller_id(&raw_game_controller)
            .map_err("""),
    ("""/// This is similar to `gilrs_core::Event` but has""", """/// What tells controllers apart. Proton answers "not implemented" for some, those go by their object: COM gives one object one IUnknown.
fn controller_id(controller: &RawGameController) -> windows::core::Result<HSTRING> {
    use windows::core::Interface;
    controller.NonRoamableId().or_else(|_| {
        let object: windows::core::IUnknown = controller.cast()?;
        Ok(HSTRING::from(format!("object {:p}", object.as_raw())))
    })
}

/// This is similar to `gilrs_core::Event` but has"""),
]


def main():
    port, copy = Path(sys.argv[1]), Path(sys.argv[2])
    manifest = port / "Cargo.toml"
    metadata = subprocess.run(["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc", "--manifest-path", str(manifest)],
                              stdout=subprocess.PIPE, check=True).stdout
    found = [p for p in json.loads(metadata)["packages"] if p["name"] == "gilrs-core"]
    if len(found) != 1:
        sys.exit(f"fix_gilrs: expected one gilrs-core, found {len(found)}")
    original = Path(found[0]["manifest_path"]).parent
    if original.resolve() != copy.resolve():
        shutil.copytree(original, copy, dirs_exist_ok=True)
    # the copy may be an older one of ours: only the changes it lacks are made
    before = text = (copy / SOURCE).read_text(encoding="utf-8").replace("\r\n", "\n")
    for old, new in CHANGES:
        if new in text:
            continue
        if text.count(old) != 1:
            sys.exit(f"fix_gilrs: gilrs-core {found[0]['version']} changed, this is not there once any more:\n{old}")
        text = text.replace(old, new)
    if text != before:
        (copy / SOURCE).write_text(text, encoding="utf-8", newline="\n")
    text = manifest.read_text(encoding="utf-8")
    if "[patch.crates-io]" not in text:
        manifest.write_text(f'{text.rstrip()}\n\n[patch.crates-io]\ngilrs-core = {{ path = "{copy.as_posix()}" }}\n',
                            encoding="utf-8", newline="\n")
    print(f"gilrs-core {found[0]['version']} with our {len(CHANGES)} changes: {copy}")


main()

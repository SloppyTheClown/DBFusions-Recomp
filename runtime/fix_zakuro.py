"""Makes the copy of Zakuro the port is built from, with our changes (the clone in References stays as it is).

    python fix_zakuro.py <zakuro clone> <dir for the copy> <folder of the cheat scripts>

 - the controller's triggers press L and R like the bumpers: the game has no use for ZL and ZR
 - cheats are Lua scripts (scripts.rs, cheat_window.rs) instead of codes for fixed addresses. Those of cheats/lua are built
   in, all off; the player can change them and add more. Zakuro's code engine only runs its own enhancements now
 - Start during a cutscene asks whether to skip it; what a cutscene is, the question's text and how to skip it are up to the
   program built on it (src/main.rs), which asks mods/skip_cutscene.c
 - mod packages (zips made by modkit/modpack.py) in <data>/mods change files in the game's CPKs, read straight from the zips:
   package_changes.py
 - that program can ask for fast forward too, without its cap: skipping the notifications of a new save does
Stops when Zakuro's code isn't what it expects. Files that didn't change aren't written, so Cargo doesn't rebuild them.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths  # noqa: E402,F401  (finds loader/)
import package_changes  # noqa: E402

# file: [(what's there, what goes there)] or [(from here, up to here, what goes there)], each found exactly once
SKIP_WINDOW = '''    /// asks whether to skip the cutscene that's on, the game waits; App::ask_to_skip has the buttons' side of it
    pub fn skip_question(&mut self, ctx: &egui::Context) {
        let Some(yes) = self.skip_prompt else { return };
        egui::Window::new("Cutscene")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(self.skip_text).size(26.0).strong());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    for (text, answer) in [("Yes", true), ("No", false)] {
                        let button = egui::Button::new(egui::RichText::new(text).size(20.0)).selected(yes == answer).min_size(egui::vec2(84.0, 34.0));
                        if ui.add(button).clicked() {
                            self.skip_answer = Some(answer);
                        }
                    }
                });
                ui.add_space(4.0);
            });
    }

'''

ASK_TO_SKIP = '''    /// Start during a cutscene asks whether to skip it, w/ whatever the player has bound to the console's buttons:
    /// left and right choose, A takes the choice, B or Start go on watching
    fn ask_to_skip(&mut self) {
        let keys = self.keyboard.state();
        let input = if self.options.focus_pad && !self.focused { keys } else { self.gamepads.apply(keys) };
        let mut held = input.buttons;
        // the stick chooses too, its directions only become buttons in the console's driver
        held.set(PadState::CIRCLE_LEFT, input.circle_x < -0.5);
        held.set(PadState::CIRCLE_RIGHT, input.circle_x > 0.5);
        let pressed = held & !self.held_before;
        self.held_before = held;
        if self.game.is_none() {
            self.menus.skip_prompt = None;
            self.cutscene = None;
            self.hurrying = false;
            return;
        }
        if self.menus.over_game() {
            return;
        }
        let Some(yes) = self.menus.skip_prompt else {
            if let (Some(text), false, true) = (self.cutscene, self.paused, pressed.contains(PadState::START)) {
                self.menus.skip_prompt = Some(true);
                self.menus.skip_text = text;
                self.menus.skip_answer = None;
            }
            return;
        };
        if pressed.intersects(PadState::LEFT | PadState::CIRCLE_LEFT) {
            self.menus.skip_prompt = Some(true);
        } else if pressed.intersects(PadState::RIGHT | PadState::CIRCLE_RIGHT) {
            self.menus.skip_prompt = Some(false);
        }
        let answer = self.menus.skip_answer.take().or(if pressed.intersects(PadState::B | PadState::START) {
            Some(false)
        } else {
            pressed.contains(PadState::A).then_some(yes)
        });
        if let Some(skip) = answer {
            self.menus.skip_prompt = None;
            // the press that answered isn't one for the game
            self.withheld = held;
            if let (true, Some(overlay)) = (skip, &mut self.overlay) {
                overlay.skip_cutscene();
            }
        }
    }

'''

CHANGES = {
    "crates/zakuro/src/settings.rs": [
        ("            (PadState::ZL, self.zl),\n            (PadState::ZR, self.zr),\n",
         "            (PadState::L, self.zl),\n            (PadState::R, self.zr),\n"),
        ('            ("D-pad right", &mut self.right),\n            ("ZL", &mut self.zl),\n            ("ZR", &mut self.zr),\n',
         '            ("D-pad right", &mut self.right),\n            ("L (second)", &mut self.zl),\n            ("R (second)", &mut self.zr),\n'),
    ],
    "crates/zakuro-core/Cargo.toml": [
        ('ab_glyph = "0.2"\n', 'ab_glyph = "0.2"\nmlua = { version = "=0.11.6", features = ["lua54", "vendored"] }\n' + package_changes.DEPENDENCIES),
    ],
    "crates/zakuro-core/src/cheats.rs": [
        ("use crate::System;\n", 'use crate::System;\n\n#[path = "scripts.rs"]\npub mod scripts;\n'),
        ("    if !system.cheats.iter().any(|cheat| cheat.enabled || !cheat.overwrote.is_empty()) {\n",
         "    if !system.scripts.any_on() && !system.cheats.iter().any(|cheat| cheat.enabled || !cheat.overwrote.is_empty()) {\n"),
        ("    if let Some(library) = system.recompiled.as_mut() {\n",
         "    let mut scripts = std::mem::take(&mut system.scripts);\n    scripts.run(system, &mut ranges);\n    system.scripts = scripts;\n"
         "    if let Some(library) = system.recompiled.as_mut() {\n"),
    ],
    "crates/zakuro-core/src/lib.rs": [
        ("    /// the title's cheats, from its file in the data folder\n    pub cheats: Vec<cheats::Cheat>,\n",
         "    /// Zakuro's enhancements for the title\n    pub cheats: Vec<cheats::Cheat>,\n"
         "    /// the title's cheats\n    pub scripts: cheats::scripts::Scripts,\n"),
        ("            cheats: Vec::new(),\n", "            cheats: Vec::new(),\n            scripts: Default::default(),\n"),
    ],
    "crates/zakuro-core/src/loader.rs": [
        ("        let path = crate::cheats::path(data_dir, title.program_id());\n", "    }\n    let build = crate::enhancements::build(&title);\n",
         "        let folder = crate::cheats::scripts::folder(data_dir, title.program_id());\n"
         "        // the scripts built in are for Dragon Ball Fusions (USA)\n"
         "        system.scripts = crate::cheats::scripts::Scripts::load(folder, title.program_id() == 0x0004_0000_001A_A900);\n"),
    ],
    "crates/zakuro/src/menus.rs": [
        ("use crate::library::{Game, Library, ICON_SIZE};\n",
         '#[path = "cheat_window.rs"]\npub mod cheat_window;\n\nuse crate::library::{Game, Library, ICON_SIZE};\n'),
        ("    /// turn the running game's cheat at this index on or off\n", "    /// turn the running game's enhancement at this index on or off\n"),
        ("    /// add a cheat, its name and its code, to the running game\n", "    /// show the cheats folder (no judgment)\n",
         "    /// what was clicked about the running game's cheats\n    Script(cheat_window::ScriptAction),\n"),
        ("    /// the cheats window, and the cheat being written in it\n", "    /// the cheats window, and the script being written in it\n"),
        ("    cheat_name: String,\n    cheat_code: String,\n", "    editor: Option<cheat_window::Editor>,\n"),
        # in cheat_window.rs now
        ("    /// the cheats window over a game, when open, its cheats by name", "    /// the multiplayer window, when open, the room", ""),
        ("    /// the slot states get saved to and loaded from, 1 to 9\n",
         "    /// the question whether to skip a cutscene while it's open, and if Yes is the choice\n"
         "    pub skip_prompt: Option<bool>,\n    /// what it says\n    pub skip_text: &'static str,\n    /// what was clicked in it\n    pub skip_answer: Option<bool>,\n"
         "    /// the slot states get saved to and loaded from, 1 to 9\n"),
        ("    /// is something open that stops the game while it is\n",
         SKIP_WINDOW + "    /// is something open that stops the game while it is\n"),
    ],
    "crates/zakuro/src/lib.rs": [
        ("                if cheat.builtin {\n                    // an enhancement", "            Action::CheatsFolder => {\n",
         "                // an enhancement stays on for the game in the settings\n"
         "                let names = self.settings.enhancements.entry(format!(\"{program_id:016X}\")).or_default();\n"
         "                names.retain(|name| *name != cheat.name);\n"
         "                if on {\n                    names.push(cheat.name.clone());\n                }\n"
         "                self.settings.save();\n            }\n"
         "            Action::Script(action) => {\n                if let Some(game) = &mut self.game {\n"
         "                    self.menus.script_action(&mut game.system.scripts, action);\n                }\n            }\n"),
        ("                if let Some(folder) = self.cheats_path().and_then(|path| path.parent().map(Path::to_owned)) {\n",
         "                if let Some(folder) = self.game.as_ref().map(|game| game.system.scripts.folder.clone()) {\n"),
        ("    /// the file of the running game's cheats\n", "    /// the menus, and the actions they asked for, done\n", ""),
        ("            game.system.cheats.iter().map(|cheat| (cheat.name.clone(), cheat.enabled, cheat.notes.join(\"\\n\"), cheat.builtin)).collect::<Vec<_>>()\n",
         "            let enhancements = game.system.cheats.iter().enumerate().map(|(index, cheat)| (index, cheat.name.clone(), cheat.enabled, cheat.notes.join(\"\\n\")));\n"
         "            (enhancements.collect::<Vec<_>>(), &game.system.scripts)\n"),
        ("            if let Some(cheats) = &cheats {\n                actions.extend(menus.cheats(ui.ctx(), cheats));\n",
         "            if let Some((enhancements, scripts)) = &cheats {\n                actions.extend(menus.cheats(ui.ctx(), enhancements, scripts));\n"),
        ("use zakuro_core::{loader, Config, FrameOutcome, System};\n",
         "use zakuro_core::services::hid::PadState;\nuse zakuro_core::{loader, Config, FrameOutcome, System};\n"),
        ("    fn frame(&mut self, memory: &mut Memory) -> OverlayText;\n",
         "    fn frame(&mut self, memory: &mut Memory) -> OverlayText;\n\n"
         "    /// called after frame: what to ask when skip_cutscene can skip something, w/ whether the player pressed anything in the frame\n"
         "    fn cutscene(&mut self, _pressed: bool) -> Option<&'static str> {\n        None\n    }\n\n"
         "    /// the player agreed to skip it\n    fn skip_cutscene(&mut self) {}\n\n"
         "    /// called after frame: should the game run as fast as it can, to get something skipped over with\n"
         "    fn hurries(&mut self) -> bool {\n        false\n    }\n"),
        ("        overlay_corner: None,\n",
         "        overlay_corner: None,\n        cutscene: None,\n        hurrying: false,\n"
         "        held_before: PadState::empty(),\n        withheld: PadState::empty(),\n"),
        ("    fast_forward_key: bool,\n",
         "    /// the question when something is on that the overlay can skip\n    cutscene: Option<&'static str>,\n"
         "    /// the overlay wants the game to run as fast as it can\n    hurrying: bool,\n"
         "    /// the buttons held when ask_to_skip last looked\n    held_before: PadState,\n"
         "    /// buttons still held from answering its question, kept from the game till they're let go\n    withheld: PadState,\n"
         "    fast_forward_key: bool,\n"),
        ("                KeyCode::Escape if self.game.is_some() => {\n",
         "                KeyCode::Escape if self.menus.skip_prompt.is_some() && !self.menus.over_game() => {\n"
         "                    self.menus.skip_answer = Some(false);\n                    return;\n                }\n"
         "                KeyCode::Escape if self.game.is_some() => {\n"),
        ("    fn step(&mut self, event_loop: &ActiveEventLoop) {\n",
         ASK_TO_SKIP + "    fn step(&mut self, event_loop: &ActiveEventLoop) {\n"),
        ("        self.poll_gamepads();\n", "        self.poll_gamepads();\n        self.ask_to_skip();\n"),
        ("        let playing = self.game.is_some() && !self.paused && !self.menus.over_game() && !typing;\n",
         "        let playing = self.game.is_some() && !self.paused && !self.menus.over_game() && self.menus.skip_prompt.is_none() && !typing;\n"),
        ("        let input = match &mut game.replay {\n", "        let mut input = match &mut game.replay {\n"),
        ("        game.frame += 1;\n        if let Some(recorder)",
         "        self.withheld &= input.buttons;\n        input.buttons &= !self.withheld;\n"
         "        game.frame += 1;\n        if let Some(recorder)"),
        ("            self.overlay_corner = text.corner;\n",
         "            self.overlay_corner = text.corner;\n"
         "            let pressed = !input.buttons.is_empty() || input.touch.is_some() || input.circle_x.hypot(input.circle_y) > 0.3;\n"
         "            // a replay plays recorded input, and the answer wouldn't be in it\n"
         "            self.cutscene = overlay.cutscene(pressed).filter(|_| game.replay.is_none());\n"
         "            self.hurrying = overlay.hurries();\n"),
        ("        let fast = playing && (self.fast_forward_key ||", "        let fast = playing && (self.hurrying || self.fast_forward_key ||"),
        ("            self.next_frame = match self.options.fast_forward {\n",
         "            self.next_frame = match self.options.fast_forward.filter(|_| !self.hurrying) {\n"),
        ("            menus.message(ui.ctx());\n        });\n",
         "            menus.skip_question(ui.ctx());\n            menus.message(ui.ctx());\n        });\n"),
    ],
}


def main():
    source, copy, scripts = (Path(argument) for argument in sys.argv[1:4])
    if not (source / "crates/zakuro/Cargo.toml").is_file() or not (scripts / "library.lua").is_file():
        sys.exit(f"fix_zakuro: no Zakuro in {source}, or no library.lua in {scripts}")
    if copy.resolve() == source.resolve():
        sys.exit("fix_zakuro: the copy can't be the clone itself")
    files = {}
    for path in source.rglob("*"):
        name = path.relative_to(source).as_posix()
        if path.is_file() and not name.startswith((".git/", "target/")):
            files[name] = path.read_bytes()
    for name, changes in (CHANGES | package_changes.CHANGES).items():
        text = files[name].decode("utf-8").replace("\r\n", "\n")
        for start, *end, new in changes:
            old = start
            if end and text.count(start) == 1:
                stop = text.find(end[0], text.index(start))
                old = text[text.index(start):stop] if stop >= 0 else ""
            if not old or text.count(old) != 1:
                sys.exit(f"fix_zakuro: {name} changed, not found exactly once:\n{start}")
            text = text.replace(old, new)
        files[name] = text.encode("utf-8")
    tools = Path(__file__).resolve().parent
    files["crates/zakuro-core/src/scripts.rs"] = (tools / "scripts.rs").read_bytes()
    for name, own in package_changes.OWN_FILES.items():
        files[name] = (port_paths.PORT / "loader" / own).read_bytes()
    files["crates/zakuro/src/cheat_window.rs"] = (tools / "cheat_window.rs").read_bytes()
    supplied = "/// the cheat scripts that come with the Dragon Ball Fusions port, for its update v2.2.0\nconst SUPPLIED: &[(&str, &str)] = &[\n"
    for script in sorted(scripts.glob("*.lua")):
        files["crates/zakuro-core/src/lua/" + script.name] = script.read_bytes()
        supplied += f'    ("{script.name}", include_str!("lua/{script.name}")),\n'
    files["crates/zakuro-core/src/supplied_scripts.rs"] = (supplied + "];\n").encode("utf-8")
    written = 0
    for name, data in files.items():
        path = copy / name
        if not path.is_file() or path.read_bytes() != data:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            written += 1
    print(f"Zakuro with the port's changes: {copy} ({written} of {len(files)} files written)")


main()

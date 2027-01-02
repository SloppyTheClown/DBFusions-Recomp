"""Makes the copy of Zakuro the port is built from, with our changes (the clone in References stays as it is).

    python fix_zakuro.py <zakuro clone> <dir for the copy> <folder of the cheat scripts>

The changes to Zakuro's own files are the patches in zakuro_patches/, one per feature, applied in the order of their
numbers; edit_zakuro_patches.py is for changing them. Whole files of ours (OWN_FILES and the cheat scripts) are put in
next to them.
Stops when a patch doesn't fit Zakuro's code. Files that didn't change aren't written, so Cargo doesn't rebuild them.
"""
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

PORT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(PORT))
import port_paths  # noqa: E402

PATCHES = PORT / "runtime/zakuro_patches"
# where it goes in Zakuro: our file
OWN_FILES = {
    "crates/zakuro-core/src/scripts.rs": "runtime/scripts.rs",
    "crates/zakuro-core/src/achievements.rs": "runtime/achievements.rs",
    "crates/zakuro-core/src/port_version.txt": "VERSION",
    "crates/zakuro/src/cheat_window.rs": "runtime/cheat_window.rs",
    "crates/zakuro/src/save_editor_window.rs": "runtime/save_editor_window.rs",
    "crates/zakuro/src/side_window.rs": "runtime/side_window.rs",
    "crates/zakuro/src/game_popup.rs": "runtime/game_popup.rs",
    "crates/zakuro/src/popup_style.h": "runtime/popup/popup_style.h",
    "crates/zakuro/src/popup_letters.ttf": "runtime/popup/popup_letters.ttf",
    "crates/zakuro/src/save_editor_levels.txt": "runtime/save_editor_levels.txt",
    "crates/zakuro/src/mod_window.rs": "runtime/mod_window.rs",
    "crates/zakuro/src/mod_loader.rs": "runtime/mod_loader.rs",
    "crates/zakuro/src/mod_loader/steam.rs": "runtime/steam.rs",
    "crates/zakuro/src/mod_loader/voice_player.rs": "loader/voice_player.rs",
    "crates/zakuro/src/convert_page.rs": "runtime/convert_page.rs",
    "crates/zakuro/src/character_page.rs": "runtime/character_page.rs",
    "crates/zakuro/src/bin/mod_loader.rs": "runtime/mod_loader_main.rs",
    "crates/zakuro/src/window_icon.rs": "runtime/window_icon.rs",
    "crates/zakuro/src/dbfusions_64.png": "runtime/icon/dbfusions_64.png",
    "crates/zakuro/dbfusions.res": "runtime/icon/dbfusions.res",
    "crates/zakuro-core/src/packages.rs": "loader/packages.rs",
    "crates/zakuro-core/src/original_files.rs": "loader/original_files.rs",
    "crates/zakuro-core/src/uncensored.c": "mods/uncensored/uncensored.c",
    "crates/zakuro-core/src/mod_library.rs": "loader/mod_library.rs",
    "crates/zakuro-core/src/parts.rs": "loader/parts.rs",
    "crates/zakuro-core/src/battle.rs": "loader/battle.rs",
    "crates/zakuro-core/src/moves.rs": "loader/moves.rs",
    "crates/zakuro-core/src/unlocks.rs": "loader/unlocks.rs",
    "crates/zakuro-core/src/ship_lines.rs": "loader/ship_lines.rs",
    "crates/zakuro-core/src/move_fusions.rs": "loader/move_fusions.rs",
    "crates/zakuro-core/src/recruits.rs": "loader/recruits.rs",
    "crates/zakuro-core/src/characters.rs": "loader/characters.rs",
    "crates/zakuro-core/src/messages.rs": "loader/messages.rs",
    "crates/zakuro-core/src/jarc.rs": "loader/jarc.rs",
    "crates/zakuro-core/src/ex_save.rs": "loader/ex_save.rs",
    "crates/zakuro-core/src/save_backups.rs": "loader/save_backups.rs",
    "crates/zakuro-core/src/save_slots.rs": "loader/save_slots.rs",
    "crates/zakuro-core/src/version.rs": "loader/version.rs",
    "crates/zakuro/src/setup_screen.rs": "runtime/setup_screen.rs",
    "crates/zakuro/src/file_browser.rs": "runtime/file_browser.rs",
    "crates/zakuro/src/pad_menu.rs": "runtime/pad_menu.rs",
    "crates/zakuro/src/updater.rs": "runtime/updater.rs",
    "crates/zakuro/src/update_files.rs": "runtime/update_files.rs",
    "crates/zakuro/src/version.txt": "VERSION",
    "crates/zakuro/src/update_signature.rs": "runtime/update_signature.rs",
    "crates/zakuro/src/update_keys.txt": "runtime/update_keys.txt",
    "crates/zakuro/src/update_signature_test/key.pub": "runtime/update_signature_test/key.pub",
    "crates/zakuro/src/update_signature_test/message.txt.sig": "runtime/update_signature_test/message.txt.sig",
    "crates/zakuro/src/update_signature_test/other_purpose.sig": "runtime/update_signature_test/other_purpose.sig",
    "crates/zakuro/src/console_sync.rs": "runtime/console_sync.rs",
    "crates/zakuro/src/console_saves.rs": "runtime/console_saves.rs",
    "crates/zakuro/src/console_window.rs": "runtime/console_window.rs",
    "crates/zakuro-core/src/mod_session.rs": "loader/mod_session.rs",
    "crates/zakuro-core/src/features.rs": "loader/features.rs",
    "crates/zakuro-core/src/shared_content.rs": "loader/shared_content.rs",
    "crates/zakuro-core/src/given_files.rs": "loader/given_files.rs",
    "crates/zakuro-core/src/wire.rs": "relay/src/wire.rs",
    "crates/zakuro-core/src/online.rs": "runtime/online.rs",
    "crates/zakuro-core/src/matchmaking.rs": "runtime/matchmaking.rs",
    "crates/zakuro-core/src/street_pass.rs": "runtime/street_pass.rs",
    "crates/zakuro-core/src/radar_networks.rs": "runtime/radar_networks.rs",
    "crates/zakuro-core/examples/online_probe.rs": "runtime/online_probe.rs",
    "crates/zakuro-core/src/avatars.rs": "loader/avatars.rs",
    "crates/zakuro-core/src/textures.rs": "loader/textures.rs",
    "crates/zakuro-core/src/model_repair.rs": "loader/model_repair.rs",
    "crates/zakuro-core/src/pictures.rs": "loader/pictures.rs",
    "crates/zakuro-core/src/portraits.rs": "loader/portraits.rs",
    "crates/zakuro-core/src/fonts.rs": "loader/fonts.rs",
    "crates/zakuro-core/src/artwork.rs": "loader/artwork.rs",
    "crates/zakuro-core/src/button_files.rs": "loader/button_files.rs",
    "crates/zakuro-gpu/src/buttons.rs": "loader/buttons.rs",
    "crates/zakuro-gpu/src/glyphs.png": "runtime/buttons/glyphs.png",
    "crates/zakuro-gpu/src/glyphs.txt": "runtime/buttons/glyphs.txt",
    "crates/zakuro/src/button_pictures.rs": "runtime/button_pictures.rs",
    "crates/zakuro-gpu/src/letters.rs": "loader/letters.rs",
    "crates/zakuro-gpu/src/murecho.ttf": "runtime/fonts/Murecho-wght.ttf",
    "crates/zakuro-core/src/profiles.rs": "loader/profiles.rs",
    "crates/zakuro-core/src/recipes.rs": "loader/recipes.rs",
    "crates/zakuro-core/src/character_limit.rs": "loader/character_limit.rs",
    "crates/zakuro-core/src/character_names.rs": "loader/character_names.rs",
    "crates/zakuro-core/src/character_editor.rs": "loader/character_editor.rs",
    "crates/zakuro-core/src/character_preview.rs": "loader/character_preview.rs",
    "crates/zakuro/src/mod_loader/preview_window.rs": "runtime/preview_window.rs",
    "crates/zakuro-core/src/mod_converter.rs": "loader/mod_converter.rs",
    "crates/zakuro-core/examples/ex_save_tool.rs": "loader/ex_save_tool.rs",
    "crates/zakuro-core/examples/mod_library_tool.rs": "loader/mod_library_tool.rs",
    "crates/zakuro-core/examples/mod_converter_tool.rs": "loader/mod_converter_tool.rs",
    "crates/zakuro-core/examples/dump_romfs_file.rs": "loader/dump_romfs_file.rs",
    "crates/zakuro-fs/src/cpk_layer.rs": "loader/cpk_layer.rs",
}


def apply_patches(files):
    """changes files ({path in Zakuro: bytes}) as the patches say"""
    patches = [(path.name, path.read_bytes().replace(b"\r\n", b"\n")) for path in sorted(PATCHES.glob("*.patch"))]
    if not patches:
        sys.exit(f"fix_zakuro: no patches in {PATCHES}")
    touched = {name for _, patch in patches
               for pair in re.findall(r"^diff --git a/(\S+) b/(\S+)$", patch.decode("utf-8"), re.M) for name in pair}
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder).resolve()
        for name in touched & files.keys():
            (work / name).parent.mkdir(parents=True, exist_ok=True)
            (work / name).write_bytes(files.pop(name).replace(b"\r\n", b"\n"))
        # git apply skips files without a word when it thinks it is inside some other repository
        environment = {**os.environ, "GIT_CEILING_DIRECTORIES": str(work.parent)}
        for name, patch in patches:
            result = subprocess.run(["git", "-c", "core.autocrlf=false", "apply", "--whitespace=nowarn", "-"],
                                    cwd=work, env=environment, input=patch, stderr=subprocess.PIPE)
            if result.returncode:
                sys.exit(f"fix_zakuro: {name} doesn't fit this Zakuro (README.md names the commit it is for):\n"
                         + result.stderr.decode("utf-8", "replace"))
        for path in work.rglob("*"):
            if path.is_file():
                files[path.relative_to(work).as_posix()] = path.read_bytes()


def main():
    if len(sys.argv) != 4:
        sys.exit(__doc__)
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
    apply_patches(files)
    for name, own in OWN_FILES.items():
        files[name] = (PORT / own).read_bytes()
    # made by mods/character_limit/build_code.py: the code the American v2.2.0 is compiled from, as a patch for the player's
    limit = port_paths.WORK / "limit/code/code.ips"
    if not limit.is_file():
        sys.exit(f"fix_zakuro: {limit} is missing, make it with mods/character_limit/build_code.py")
    files["crates/zakuro-core/src/character_limit.ips"] = limit.read_bytes()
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

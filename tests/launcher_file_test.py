"""recomplauncher.json against the program: python tests/launcher_file_test.py [recomplauncher.schema.json]

Every option it passes must be in the program's command line, every setting's key and value in its settings, and the zip of a release must
have the file. With the schema (docs/ of github.com/elripalda/RecompLauncher, needs the package jsonschema) its form is checked too.
The program's sources are read from the port's copy of Zakuro (scripts/port.sh makes it, port_paths.WORK).
"""
import json
import re
import sys
from pathlib import Path

PORT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PORT))
import port_paths  # noqa: E402

wrong = []


def check(right, message):
    if not right:
        wrong.append(message)


file = json.loads((PORT / "recomplauncher.json").read_text("utf-8"))
if len(sys.argv) > 1:
    import jsonschema
    schema = json.loads(Path(sys.argv[1]).read_text("utf-8"))
    wrong += [f"schema: {'/'.join(map(str, error.path))}: {error.message[:200]}" for error in jsonschema.Draft7Validator(schema).iter_errors(file)]
source = port_paths.WORK / "zakuro/crates/zakuro/src"
options, settings = (source / "cli.rs").read_text("utf-8"), (source / "settings.rs").read_text("utf-8")
version = (source.parent.parent / "zakuro-core/src/version.rs").read_text("utf-8") + (source / "setup_screen.rs").read_text("utf-8")

passed = list(file["start"]["args"])
for setting in file["settings"]:
    passed += [word for choice in setting.get("choices", []) for word in choice.get("args", [])]
for word in passed:
    name = re.match(r"--[a-z-]+=?", word)[0]
    check(f'"{name}"' in options, f"the program has no option {name}")
inputs = {one["id"] for one in file["inputs"]}
check(set(re.findall(r"\{input:([^}]+)\}", " ".join(passed))) == inputs, "an input isn't passed, or one is passed that isn't there")
for one in file["inputs"][0]["check"]["ids"]:
    check(re.search(one.lstrip("0"), version.replace("_", ""), re.I), f"the program doesn't know the title {one}")

# a game's update has the game's number with 0004000E in front
updates = {one["id"]: one for one in file["inputs"]}["update"]["check"]["ids"]
check(updates == [one.replace("00040000", "0004000E", 1) for one in file["inputs"][0]["check"]["ids"]], "the updates aren't those of the games")
# the decrypted cartridges in No-Intro's list, Notes/port/recomplauncher.md says where they were compared
dumps = {one["name"]: (one["size"], one["crc32"]) for one in file["inputs"][0]["dumps"]}
check(dumps == {"USA": (1 << 30, "F8262239"), "Europe": (1 << 30, "E45B5FBC"), "Japan": (1 << 30, "ACC68803")}, "a checksum was changed")
groups = {setting["group"] for setting in file["settings"]}
check({one["id"] for one in file["groups"]} <= groups, "a group has no settings")

BUTTON_PICTURES = (PORT / "runtime/button_pictures.rs").read_text("utf-8")     # an enum of the settings is there
struct = settings.split("pub struct Settings {")[1].split("\n}")[0]
kinds = dict(re.findall(r"pub (\w+): ([\w:<>, ]+),", struct))
kinds |= {new: kinds[old] for new, old in re.findall(r'rename = "(\w+)"\)\]\s+pub (\w+):', struct)}
keys = [(setting["id"], pair) for setting in file["settings"] if "bindings" not in setting for part in [setting.get("defaults", {}), *(c.get("set", {}) for c in setting.get("choices", []))] for pair in part.items()]
keys += [(setting["id"], (setting["slider"]["key"], str(setting["slider"][end]))) for setting in file["settings"] if "slider" in setting for end in ("min", "max")]
keys += [("config", pair) for config in file["config"] for pair in config.get("ensure", {}).items()]
# the keys: every one of the program's, with its label and what it is on without changes (key_names in settings.rs)
SHORT_NAMES = {"Enter": "Return", **{f"Arrow{way}": way for way in ("Up", "Down", "Left", "Right")}}
for setting in file["settings"]:
    if "bindings" not in setting:
        continue
    table = setting["id"]
    struct_name = {"keys": "Keys", "hotkeys": "Hotkeys"}[table]
    labels = {field: label for label, field in re.findall(r'\("([^"]+)", &mut self\.(\w+)\)', settings.split(f"impl {struct_name} {{")[1].split("\n}\n")[0])}
    preset = re.findall(r"(\w+): KeyCode::(\w+),", settings.split(f"impl Default for {struct_name} {{")[1].split("\n}\n")[0])
    check({one["key"]: one["label"] for one in setting["bindings"]["actions"]} == {f"{table}/{field}": label for field, label in labels.items()}, f"{table}: not the program's keys or labels")
    check(setting["defaults"] == {f"{table}/{field}": f'"{SHORT_NAMES.get(key) or re.sub("^(Key|Digit)(.)$", chr(92) + "2", key)}"' for field, key in preset}, f"{table}: not the program's defaults")
for where, (key, value) in keys:
    kind = kinds.get(key)
    if kind is None:
        wrong.append(f"{where}: the program has no setting {key}")
    elif kind == "bool":
        check(value in ("true", "false"), f"{where}: {value} for {key}")
    elif kind == "f32":
        check(re.fullmatch(r"\d+(\.\d+)?", value), f"{where}: {value} for {key}")
    elif kind == "u32":
        check(value.isdigit(), f"{where}: {value} for {key}")
    else:
        names = re.findall(r"^    (\w+),$", (settings + BUTTON_PICTURES).split(f"pub enum {kind} {{")[1].split("\n}")[0], re.M)
        names = [re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower() for name in names]
        check(value.strip('"') in names and value[0] == value[-1] == '"', f"{where}: {kind} has no {value}, only {names}")
check("'recomplauncher.json'" in (PORT / "scripts/release/make_public_zip.py").read_text("utf-8"), "the zip of a release doesn't have the file")
print("\n".join(wrong) or f"recomplauncher.json: {len(passed)} options, {len(keys)} settings' values, {len(inputs)} files: OK")
sys.exit(bool(wrong))

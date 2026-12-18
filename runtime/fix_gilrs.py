"""Makes the port use a copy of gilrs-core (controller library) that doesn't lose input under Steam Input.

    python fix_gilrs.py <port project dir> <dir for the copy>

gilrs-core 0.6.8 skips a reading whose timestamp equals the last one's, and forgets what changed in it. Steam's emulated
pad is stamped with Windows' tick count, which moves every 15.6 ms, while gilrs reads every 8 ms: nearly half the readings
are skipped, and a lost release leaves a direction held (measured 2026-12-17).
The copy compares the values every time instead.
"""
import json
import shutil
import subprocess
import sys
from pathlib import Path

SOURCE = "src/platform/windows_wgi/gamepad.rs"
SKIP = """                        // Skip if this is the same reading as the last one.
                        if old_reading.time() == new_reading.time() {
                            continue;
                        }
"""
WHY = """                        // No skipping on an equal timestamp: Steam's emulated pad repeats them while its values change.
"""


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
        text = (original / SOURCE).read_text(encoding="utf-8").replace("\r\n", "\n")
        if text.count(SKIP) != 1:
            sys.exit(f"fix_gilrs: gilrs-core {found[0]['version']} changed, check whether it still skips equal timestamps")
        shutil.copytree(original, copy, dirs_exist_ok=True)
        (copy / SOURCE).write_text(text.replace(SKIP, WHY), encoding="utf-8", newline="\n")
    text = manifest.read_text(encoding="utf-8")
    if "[patch.crates-io]" not in text:
        manifest.write_text(f'{text.rstrip()}\n\n[patch.crates-io]\ngilrs-core = {{ path = "{copy.as_posix()}" }}\n',
                            encoding="utf-8", newline="\n")
    print(f"gilrs-core {found[0]['version']} without the timestamp check: {copy}")


main()

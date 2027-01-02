"""The mods' addresses for the other versions of the game (versions/retarget.py): python tests/retarget_test.py [folder of the maps]

Every number of a mod that is an address must change, however C writes it: 0x0059D17Cu once kept v2.2.0 (USA)'s place and the
European game crashed after its first photo (2026-12-22). With the maps' folder ($VERSION_MAPS) the real mods are checked too.
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE / "versions"))
from address_map import AddressMap  # noqa: E402
from retarget import COMMENT, ONLY_HERE, retarget  # noqa: E402

# not address_map.ADDRESS on purpose: what that one overlooks must show here
NUMBER = re.compile(r"(?<![0-9A-Za-z_])0[xX]0{0,2}([1-7][0-9A-Fa-f]{5})(?![0-9A-Fa-f])")


def numbers(text):
    return [int(number, 16) for number in NUMBER.findall(COMMENT.sub("", text))]


def check_rewriting(folder):
    path = folder / "small.tsv"
    path.write_text("v2.2.0\tother\tbytes\tkind\thow sure\n00200000\t00200100\t256\tcode\tsame\n", encoding="utf-8")
    text, lost = retarget("a(0x00200004u, 0x200008, 0x0020000CUL); /* 0x00200004u */ b(0x00300000u);", AddressMap(path))
    assert text == "a(0x00200104u, 0x00200108, 0x0020010CUL); /* 0x00200004u */ b(0x00300000u);", text
    assert lost == [0x300000], lost
    print("the rewriting: OK")


def check_mods(folder, path):
    out = folder / path.stem
    mods = sorted((HERE / "mods").glob("*/*.c"))
    subprocess.run([sys.executable, "-X", "utf8", HERE / "versions/retarget.py", path, out, *mods], check=True)
    addresses, checked = AddressMap(path), 0
    for mod in mods:
        if ONLY_HERE in mod.read_text(encoding="utf-8").splitlines():
            assert not (out / mod.name).exists(), f"{mod.name} is only for v2.2.0 (USA)"
            continue
        before = numbers(mod.read_text(encoding="utf-8"))
        after = numbers((out / mod.name).read_text(encoding="utf-8"))
        assert after == [addresses.look_up(address)[0] for address in before], f"{path.name}: {mod.name}"
        checked += len(before)
    assert checked > 100, "the mods' addresses weren't found"
    print(f"{path.name}: {checked} addresses of {len(mods)} files: OK")


def main():
    with tempfile.TemporaryDirectory() as folder:
        check_rewriting(Path(folder))
        for path in sorted(Path(sys.argv[1]).glob("map_*.tsv")) if len(sys.argv) > 1 else []:
            check_mods(Path(folder), path)


if __name__ == "__main__":
    main()

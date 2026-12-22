"""For changing zakuro_patches/: opens them as a git clone of Zakuro with one commit per patch, and saves them back.

    python edit_zakuro_patches.py open <zakuro clone> <new dir>
    python edit_zakuro_patches.py save <that dir>

Between the two, work in the dir as in any repository. A commit more is a patch more; to change an existing patch:
    git commit -a --fixup <its commit>
    git rebase -i --autosquash zakuro
The tag `zakuro` is the unchanged Zakuro. Our whole files (OWN_FILES in fix_zakuro.py) aren't in there, so it doesn't
compile by itself: save, then build with scripts/port.sh.
For a newer Zakuro, open with a clone of that version: a patch that doesn't fit stops at a conflict to solve in the dir
(then `git am --continue`), and save takes the result.
"""
import subprocess
import sys
import tempfile
from pathlib import Path

PATCHES = Path(__file__).resolve().parent / "zakuro_patches"


def git(folder, *arguments):
    result = subprocess.run(["git", *arguments], cwd=folder, stdout=subprocess.PIPE)
    if result.returncode:
        sys.exit(f"edit_zakuro_patches: git {arguments[0]} failed in {folder or Path.cwd()}")
    return result.stdout.decode("utf-8").strip()


def open_patches(source, folder):
    if not (source / "crates/zakuro/Cargo.toml").is_file():
        sys.exit(f"edit_zakuro_patches: no Zakuro in {source}")
    if folder.exists():
        sys.exit(f"edit_zakuro_patches: {folder} exists already")
    # the patches have LF line ends
    git(None, "clone", "-q", "-c", "core.autocrlf=false", str(source.resolve()), str(folder))
    # format-patch writes the author into the patches: not the name and address of whoever edits them
    git(folder, "config", "user.name", "DBFusions-Recomp")
    git(folder, "config", "user.email", "noreply@localhost")
    git(folder, "tag", "zakuro")
    with tempfile.TemporaryDirectory() as copies:
        names = []
        for patch in sorted(PATCHES.glob("*.patch")):
            names.append(str(Path(copies).resolve() / patch.name))
            Path(names[-1]).write_bytes(patch.read_bytes().replace(b"\r\n", b"\n"))
        git(folder, "am", "-q", "-3", *names)
    print(f"{len(names)} patches opened as commits after the tag zakuro: {folder}")


def save_patches(folder):
    if not (folder / ".git").is_dir() or not git(folder, "tag", "-l", "zakuro"):
        sys.exit(f"edit_zakuro_patches: {folder} wasn't made by open")
    if any((folder / ".git" / name).exists() for name in ("rebase-apply", "rebase-merge")):
        sys.exit("edit_zakuro_patches: a rebase or git am isn't finished there")
    if git(folder, "status", "--porcelain"):
        sys.exit("edit_zakuro_patches: there are changes that aren't committed")
    with tempfile.TemporaryDirectory() as made:
        git(folder, "format-patch", "-q", "--zero-commit", "--no-signature", "-N", "-o", made, "zakuro..HEAD")
        patches = {path.name: path.read_bytes() for path in Path(made).glob("*.patch")}
    if not patches:
        sys.exit("edit_zakuro_patches: no commits after the tag zakuro, nothing saved")
    for old in PATCHES.glob("*.patch"):
        if old.name not in patches:
            old.unlink()
    for name, data in patches.items():
        (PATCHES / name).write_bytes(data)
    print(f"{len(patches)} patches saved: {PATCHES}")


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "open":
        open_patches(Path(sys.argv[2]), Path(sys.argv[3]))
    elif len(sys.argv) == 3 and sys.argv[1] == "save":
        save_patches(Path(sys.argv[2]))
    else:
        sys.exit(__doc__)


main()

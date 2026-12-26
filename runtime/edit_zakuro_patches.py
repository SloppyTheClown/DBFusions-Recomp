"""For changing zakuro_patches/: opens them as a git clone of Zakuro with one commit per patch, and saves them back.

    python edit_zakuro_patches.py open <zakuro clone> <new dir>
    python edit_zakuro_patches.py save <that dir> [--over]

Save refuses when somebody else (another clone) has saved since this dir was opened or last saved: that work would be
lost. Take their commits over first (git fetch their dir, cherry-pick or rebase), then save with --over.

Between the two, work in the dir as in any repository. A commit more is a patch more; to change an existing patch:
    git commit -a --fixup <its commit>
    git rebase -i --autosquash zakuro
The tag `zakuro` is the unchanged Zakuro. Our whole files (OWN_FILES in fix_zakuro.py) aren't in there, so it doesn't
compile by itself: save, then build with scripts/port.sh.
For a newer Zakuro, open with a clone of that version: a patch that doesn't fit stops at a conflict to solve in the dir
(then `git am --continue`), and save takes the result.
"""
import hashlib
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


def fingerprint():
    """of the patches as they are saved now"""
    total = hashlib.sha256()
    for patch in sorted(PATCHES.glob("*.patch")):
        total.update(patch.name.encode() + b"\0" + patch.read_bytes().replace(b"\r\n", b"\n"))
    return total.hexdigest()


def known(folder):
    """where a clone keeps the fingerprint of the patches it was made from or saved last"""
    return folder / ".git" / "patches_known"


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
    known(folder).write_text(fingerprint())
    print(f"{len(names)} patches opened as commits after the tag zakuro: {folder}")


def save_patches(folder, over):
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
    unchanged = patches == {path.name: path.read_bytes().replace(b"\r\n", b"\n") for path in PATCHES.glob("*.patch")}
    if not (over or unchanged or known(folder).is_file() and known(folder).read_text() == fingerprint()):
        sys.exit("edit_zakuro_patches: the saved patches aren't the ones this clone knows, another clone has saved since. "
                 "Nothing saved. Take its commits over, then save with --over")
    for old in PATCHES.glob("*.patch"):
        if old.name not in patches:
            old.unlink()
    for name, data in patches.items():
        (PATCHES / name).write_bytes(data)
    known(folder).write_text(fingerprint())
    print(f"{len(patches)} patches saved: {PATCHES}")


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "open":
        open_patches(Path(sys.argv[2]), Path(sys.argv[3]))
    elif len(sys.argv) in (3, 4) and sys.argv[1] == "save" and sys.argv[3:] in ([], ["--over"]):
        save_patches(Path(sys.argv[2]), len(sys.argv) == 4)
    else:
        sys.exit(__doc__)


main()

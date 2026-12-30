"""The achievements for RecompLauncher (runtime/achievements.rs, cheats/lua/achievements.lua) with a stand-in for the launcher. Windows.

    python achievements_test.py                                  only the list: its form, and that the script and it name the same events
    python achievements_test.py <folder> <runs.json> <run>       also the game: a run of screen_runs.py whose save is loaded at once and has
                                                                 story_end (main mission 52) done. boot.exe has to be built with the port's files

The game run: a script of the test takes story_end away and gives it back later, and the launcher goes away in between.
Expected: hello first on each connection, the save's events once and as earlier, story_end later and live, casual, list answered."""
import json
import re
import sys
import threading
import time
from pathlib import Path

PORT = Path(__file__).resolve().parents[1]
LIST = PORT / "docs/recomplauncher-achievements.json"
SCRIPT = PORT / "cheats/lua/achievements.lua"
GIVEN_BACK = "story_end"
POINTS, TYPES = {5, 10, 25, 50}, {None, "progression", "win", "missable"}  # RecompAchievements docs/SPEC.md

# story_end's mission is looked for as achievements.lua does; the first runs are before the characters are counted
TEST_SCRIPT = """
local runs = 0
cheat {
  name = "achievements test", notes = "", every = 1,
  run = function()
    runs = runs + 1
    if runs ~= 1 and runs ~= 900 then return end
    local events = save.data("game", 0x768A76B7)
    for number = 0, 255 do
      local at = events + number * 12
      if mem.read32(at + 0x18) == 0xB944DD53 then
        local flags = mem.read8(at + 0x10)
        mem.write8(at + 0x10, runs == 1 and flags & ~2 or flags | 2)
      end
    end
  end,
}
"""

problems = []


def check(good, what):
    if not good:
        problems.append(what)


def check_list():
    listed = json.loads(LIST.read_text("utf-8"))
    achievements = listed["achievements"]
    check((listed.get("source"), listed.get("console")) == ("events", "3ds"), "source or console is missing: the website needs both")
    events = [achievement["event"] for achievement in achievements]
    check(len(set(events)) == len(events), "an event is in the list twice")
    check(len({achievement["id"] for achievement in achievements}) == len(achievements), "an id is in the list twice")
    check(all(achievement["points"] in POINTS for achievement in achievements), "points the launcher doesn't have")
    check(all(achievement.get("type") in TYPES for achievement in achievements), "a type the launcher doesn't have")
    check({"progression", "win"} <= {achievement.get("type") for achievement in achievements}, "nothing says when the game is beaten")
    text = "\n".join(line.split("--")[0] for line in SCRIPT.read_text("utf-8").splitlines())
    named = set(re.findall(r'\[0x[0-9A-F]{8}\] = "(\w+)"', text)) | set(re.findall(r'report\("(\w+)"\)', text)) | set(re.findall(r'\{ \d+, "(\w+)" \}', text))
    # the script names each training by its line in the Training List, how many it knows is in there
    lines = int(re.search(r'EACH_TRAINING, TRAINING_LINES = "training_%03d", (\d+)', text)[1])
    trainings = {event for event in events if event.startswith("training_")}
    check(trainings <= {f"training_{line:03d}" for line in range(lines)}, "a training the game doesn't have")
    named |= trainings  # one that isn't in the list is no achievement
    check(named == set(events), f"only in the script {sorted(named - set(events))}, only in the list {sorted(set(events) - named)}")
    return set(events)


class Launcher(threading.Thread):
    """the launcher's end of the pipe: takes one connection after the other, breaks the first one off after a while"""
    def __init__(self, session, first_ends_after):
        super().__init__(daemon=True)
        import _winapi
        self.api, self.path, self.first = _winapi, rf"\\.\pipe\{session}", first_ends_after
        self.connections = []
        self.ready = threading.Event()

    def run(self):
        api = self.api
        while True:
            pipe = api.CreateNamedPipe(self.path, api.PIPE_ACCESS_DUPLEX, api.PIPE_WAIT, 2, 1 << 16, 1 << 16, 0, 0)
            self.ready.set()
            try:
                api.ConnectNamedPipe(pipe)
            except OSError as error:
                if error.winerror != 535:  # somebody was quicker: connected already
                    raise
            lines = []
            self.connections.append(lines)
            api.WriteFile(pipe, b'{"t":"list","achievements":[]}\n')
            rest, began = b"", time.time()
            try:
                while len(self.connections) > 1 or time.time() - began < self.first or not lines:
                    if not api.PeekNamedPipe(pipe)[0]:
                        time.sleep(0.02)
                        continue
                    rest += api.ReadFile(pipe, 1 << 16)[0]
                    *whole, rest = rest.split(b"\n")
                    lines += [json.loads(line) for line in whole]
            except OSError:
                pass  # the game ended
            api.CloseHandle(pipe)


def check_game(root, runs, name, listed):
    import screen_runs
    session = f"RecompLauncher-dbf-test-{int(time.time())}"
    launcher = Launcher(session, 0.6)
    launcher.start()
    launcher.ready.wait(5)
    scripts = root / "achievements_scripts"
    scripts.mkdir(exist_ok=True)
    (scripts / "achievements.lua").write_bytes(SCRIPT.read_bytes())  # boot.exe has it built in, maybe an older one
    (scripts / "achievements_test.lua").write_text(TEST_SCRIPT, "utf-8")
    (scripts / "on.txt").write_text("achievements test\n", "utf-8")
    both = json.loads((root / runs).read_text("utf-8"))
    settings = {**both["all"], **both[name], "scripts": str(scripts), "input": "", "at": []}
    settings["env"] = {**settings.get("env", {}), "RL_SESSION": session}
    print(screen_runs.run(root, "achievements_test", settings))
    time.sleep(0.5)
    connections = [lines for lines in launcher.connections if lines]
    for number, lines in enumerate(connections):
        print(f"connection {number + 1}: {len(lines)} lines")
        for line in lines:
            print("   ", json.dumps(line))
    check(len(connections) == 2, f"{len(connections)} connections, not 2")
    check(all(lines[0]["t"] == "hello" for lines in connections), "a connection doesn't begin with hello")
    check(all(any(line["t"] == "list_ok" for line in lines) for lines in connections), "the list wasn't answered")
    lines = [line for connection in connections for line in connection]
    events = [line for line in lines if line["t"] == "event"]
    names = [line["name"] for line in events]
    check(len(set(names)) == len(names), "an event came twice")
    check({name for name in names if not name.startswith("training_")} <= listed, f"events that aren't in the list: {sorted(set(names) - listed)}")
    check(all(line.get("earlier") for line in events if line["name"] != GIVEN_BACK), "something the save had counts as just done")
    check([line for line in events if line["name"] == GIVEN_BACK and not line.get("earlier")], f"{GIVEN_BACK} wasn't reported as just done")
    check(sum(line["t"] == "save_loaded" for line in lines) == 1, "save_loaded didn't come once")
    check(sum(line["t"] == "casual" for line in lines) == 1, "casual didn't come once")
    check(any(line["t"] == "presence" for line in lines), "nothing says what the player does")
    log = (root / "achievements_test/log.txt").read_text("utf-8", "replace")
    check("achievements.step stopped" not in log, "the script stopped, see the log")
    print("in the list but not in this save:", ", ".join(sorted(listed - set(names))) or "nothing")


if __name__ == "__main__":
    listed = check_list()
    if len(sys.argv) == 4:
        check_game(Path(sys.argv[1]).resolve(), sys.argv[2], sys.argv[3], listed)
    for problem in problems:
        print("WRONG:", problem)
    print("achievements:", "FAILED" if problems else f"OK, {len(listed)} in the list")
    sys.exit(bool(problems))

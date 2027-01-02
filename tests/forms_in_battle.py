"""Plays a battle by script and uses the transformations of a mod: pictures of it, and what mods/battle_forms says it did.

    python tests/forms_in_battle.py <mod.zip> <dll> [name] [--forms <text of FUSIONS_FORMS>] [--input ...]     about 90 seconds, no window

The mod's first transformation has to be one of the created hero's (character 0x0).
<dll>: the recompiled game with mods/battle_forms, made by rbuild and quick_dll.sh (see there).
DBFusions-Studio makes a mod for it that uses every field: DBFusions-Studio.exe --check battle <game.3ds> <empty data folder> <mod.zip>
The game starts anew each time, because a save state holds the game's files as they were when it was made. Save: FUSIONS_ASSETS/saves/past_tutorial.
Pictures: <RECOMP_WORK>/drive/d_<name>.png, single ones in d_<name>/t.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths  # noqa: E402

SECONDS = 110
MASH_UNTIL = 2450       # through the title and the loading of the save
LATER = 800             # the presses below were first timed for a start without the opening
# frame or from-to, button: out of the menu, along the field into the first battle
TO_BATTLE = '1900:B 1950:B 2010:B 2080-2160:CDOWN/5 2180:A 2320:A 3010-3060:CDOWN/4 3060-3400:R/4 3400-5000:R+Y+B/4 '
# A does something for everybody until the hero's turn; then the third Special Move is the first form, and on the next turn the fourth the second
FORMS_USED = ('5400:A 5460:A 5520:A 5600:A 6200-10400:A/60 '
              '10520:DOWN 10550:DOWN 10590:A 10660:DOWN 10690:DOWN 10730:A 10790:A 10850:A '
              '11520:DOWN 11550:DOWN 11590:A 11660:DOWN 11690:DOWN 11720:DOWN 11760:A 11820:A 11880:A ')
PICTURES = [2700, 3100, 4400, 6400, 6900, 11290, 11480, 11680, 11800, 11900, 12050, 12200, 12300, 12420, 12540, 12640, 12700, 12760, 12800, 12850, 12900,
            12950, 13000, 13100, 13200, 13300]

# only for this test: the hero with Piccolo (0x241) and Gohan (0x100) in every team, level about 30, Ki always full
TEAM = '''
local rest = 0
cheat {
  name = "battle test",
  run = function()
    rest = rest + 1
    if rest % 20 ~= 0 then return end
    pcall(function()
      for _, id in ipairs { 0x241, 0x100 } do
        local index = characters.index(id)
        characters.recruit(index)
        characters.set_experience(characters.entry(index), LEVEL.THIRTY)
      end
      for team = 1, 8 do
        save.set_team(team, 1, 0); save.set_team(team, 2, 0x241); save.set_team(team, 3, 0x100)
        mem.write8(save.data("character", 0xAA0BF71B) + 0xA4 + team - 1, 3)
      end
    end)
    pcall(function() for f in battle.fighters(true) do battle.fill_ki(f) end end)
  end,
}
'''


def held(script):
    """'9-20:R/4' is R at the frames 9, 13 and 17: what ZAKURO_INPUT wants."""
    presses = []
    for word in script.split():
        frames, button = word.split(':')
        button, _, step = button.partition('/')
        first, _, last = frames.partition('-')
        presses += [f'{frame + LATER}:{button}' for frame in range(int(first), int(last or first) + 1, int(step or 1))]
    return ','.join(presses)


def main():
    parser = argparse.ArgumentParser(usage=__doc__)
    parser.add_argument('mod', type=Path)
    parser.add_argument('dll', type=Path)
    parser.add_argument('name', nargs='?', default='forms')
    parser.add_argument('--forms', help='the forms as the loader hands them out, when the test program does not pass them on')
    parser.add_argument('--also', type=Path, default=port_paths.ASSETS / 'modpacks/packages/Piccolo_and_Gohan_Fusion-1.0.0.zip',
                        help='another mod; the presses need the battle fusion of this one')
    parser.add_argument('--input', default='', help='more presses, like 10650:A')
    parser.add_argument('--until', type=int, default=13400)
    parser.add_argument('--seconds', type=int, default=SECONDS, help='it is stopped after this long')
    parser.add_argument('--save', type=int, help='frame of a save state, d_<name>.st')
    parser.add_argument('--at', help='frames of the pictures')
    asked = parser.parse_args()
    for file in (asked.mod, asked.dll, asked.also):
        if not file.is_file():
            raise SystemExit(f'error: {file} is not there')
    with tempfile.TemporaryDirectory(prefix='dbf_forms_') as folder:
        (Path(folder) / 'battle_test.lua').write_text(TEAM, encoding='utf-8')
        settings = {**os.environ, 'FUSIONS_FORMS_LOG': '1'}
        if asked.forms:
            settings['FUSIONS_FORMS'] = asked.forms
        words = [sys.executable, '-X', 'utf8', Path(__file__).with_name('port_drive.py'), asked.until, asked.seconds,
                 f'savedata={port_paths.ASSETS / "saves/past_tutorial"}', f'dll={asked.dll}', f'lua={folder}', 'on=battle test', f'pack={asked.mod}|{asked.also}',
                 f'mash={MASH_UNTIL}', f'in={held(TO_BATTLE + FORMS_USED + asked.input)}',
                 *([f'save={asked.save}'] if asked.save else []),
                 f'at={asked.at or ",".join(map(str, PICTURES))}', f'{asked.name}=-@-']
        done = subprocess.run([str(word) for word in words], env=settings, capture_output=True, text=True, encoding='utf-8', errors='replace',
                              creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
    print((done.stdout + done.stderr)[-1500:])
    log = (port_paths.WORK / f'drive/d_{asked.name}/log.txt').read_text(encoding='utf-8', errors='replace')
    said = [line for line in log.splitlines() if re.search(r'battle forms|needs: |mods: |panicked', line)]
    print('\n'.join(line[:260] for line in said[:80]))
    raise SystemExit(0 if any('battle forms' in line for line in said) else 'error: the mod said nothing, was there a battle?')


if __name__ == '__main__':
    main()

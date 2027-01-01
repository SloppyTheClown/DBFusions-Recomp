"""Put mods into the game's code.bin for a real 3DS (README.md).

    python -X utf8 build_code.py <code.bin of 2.2.0 USA> <out folder> <version text> [--forms <text>] [--moves <text>] [--join <id,id>] --content <list> <mod> [<mod> ...]

Compiles mods/<mod>/<mod>.c and the console's own parts, links them behind the game's memory and leads each hooked function there.
The new code.bin is longer: the zeroed memory of the game is in it now, with our pages behind. Tools/analysis/code_cia.py makes the
exheader for it. --forms: the text the loader makes for FUSIONS_FORMS (loader/battle.rs), --moves: for FUSIONS_MOVES (loader/moves.rs); --join: ids that join on the title screen.
--content: the output of loader/dump_romfs_file.rs for the game files of this build: its "shared" lines say what the mods add (shared.c). "-": no mods.
ARM_GCC_BIN = the bin folder of an arm-none-eabi gcc. The result contains the game: never share it.
"""
import argparse
import hashlib
import os
import re
import struct
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
MODS = HERE.parent / 'mods'
OWN_SOURCES = ['runtime.c', 'frame.c', 'screen.c', 'popup.c', 'files.c', 'settings.c', 'test_save.c', 'menus.c', 'join.c', 'stubs.c', 'lua_host.c', 'lua_memory.c', 'lua_system.c',
               'online.c', 'wireless.c', 'shared.c']
SCRIPTS, LEVELS = HERE.parent / 'cheats/lua', HERE.parent / 'runtime/save_editor_levels.txt'
RELAY = 'sloppy.foosty.net:80'      # online.c; the plain way in, the PC port uses wss:// of the same server
RETAIL_SHA1 = '1c271436361d36ba89822229459c36c796bb0204'
BASE = 0x100000
# exheader of 2.2.0: code 0x4DF3C0 bytes in 0x4E0 pages. Luma puts its own patch at the start of the gap when it redirects
# files (sysmodules/loader patcher.c), so ours stay away from there.
TEXT_END, TEXT_PAGES_END = 0x5DF3C0, 0x5E0000
FOR_LUMA = 0x200
BOOT = TEXT_END + FOR_LUMA
# .data 0x6F4000 + 0x4D7B8, then 0x16D640 bytes of zeroed memory end at 0x8AEDF8, its page at 0x8AF000: ours from there on.
# The game's heap is at 0x8000000, nothing is mapped between.
DATA_END, PAYLOAD = 0x7417B8, 0x8AF000
# Ours and the sockets' memory together. A multiplayer battle (5 against 5) is the tightest place: with 0x14D000 taken 0xF198 bytes are left there,
# with 0x17D000 a piece of 0x40080 bytes is missing and the game stays at "Defeat all enemies!" for ever (Azahar, 2026-12-27).
MOST_TAKEN = 0x155000
PAGE = 0x1000
# The start makes one pool of nearly all memory (0x1045D8 and the table at 0x5E28D8). Ours is taken off it, so that what the game has
# besides stays as it was: with 0x2C000 bytes less there the pictures got no memory (Azahar, 2026-12-25).
SOCKET_MEMORY = 0x40000     # for online.c, which asks the system for it
# The game's start claims all memory the system has left at once, but for a heap of 0xA5000: "sub r4, r1, #0xA5000". The sockets' is left too.
CLAIM_AT, CLAIM, CLAIM_LESS = 0x104154, 0xE2414AA5, 0xE2414AE5
POOL_SIZE_AT, POOL_SIZE = (0x104738, 0x5E28DC), 0x35CE000
START, START_CALLS = 0x100000, 0x100024     # the game's first instruction is "bl 0x100024"


def fail(text):
    sys.exit('build_code: ' + text)


def moved(word, at):
    """the instruction as assembler text for another address, None if it can't be moved"""
    if word >> 24 == 0xEA:      # b
        offset = (word & 0xFFFFFF) - (0x1000000 if word & 0x800000 else 0)
        return f'b 0x{at + 8 + offset * 4:X}'
    if word == 0xE12FFF1E:      # bx lr
        return f'.word 0x{word:08X}'
    kind = word >> 25 & 7
    if word >> 28 == 0xF:
        return None
    if kind == 6 and word >> 9 & 7 == 5:    # vldr, vpush and the like
        return None if word >> 16 & 15 == 15 else f'.word 0x{word:08X}'
    if kind > 4:
        return None
    if kind == 4:  # ldm/stm
        uses_pc = word >> 16 & 15 == 15 or (word >> 20 & 1 and word >> 15 & 1)
    else:
        uses_pc = 15 in [word >> 16 & 15, word >> 12 & 15] + ([word & 15] if kind in (0, 3) else [])
        if kind == 1 and word >> 23 & 3 == 2 and word >> 20 & 1:    # cmp and the like have no target register
            uses_pc = word >> 16 & 15 == 15
    return None if uses_pc else f'.word 0x{word:08X}'


def branch(at, to, link=False):
    return (0xEB000000 if link else 0xEA000000) | (to - at - 8 >> 2 & 0xFFFFFF)


def run(*command):
    done = subprocess.run(command, capture_output=True, text=True, creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
    if done.returncode:
        fail(f'{Path(command[0]).name} failed\n{done.stdout}{done.stderr}')
    return done.stdout


def c_text(data):
    """a file as a C string, a line for each of its lines"""
    escaped = data.replace('\\', '\\\\').replace('"', '\\"').replace('?', '\\?')
    if not escaped.isascii():
        escaped = ''.join(c if ord(c) < 128 else ''.join(f'\\{b:03o}' for b in c.encode('utf-8')) for c in escaped)
    return '\n'.join(f'  "{line}\\n"' for line in escaped.split('\n'))


def without_comments(text):
    """a Lua script without its comments and indents, 32 KB less in all. Each line stays the line it is, for the messages of errors"""
    if '[[' in text or '[=' in text:
        fail('a script has text over more than one line, which without_comments does not know')
    lines = [line.strip() for line in text.split('\n')]
    # behind code only when no quote follows, or it could be inside a text
    return '\n'.join('' if line.startswith('--') else re.sub(r'\s+--\s[^"\']*$', '', line) for line in lines)


def scripts_source():
    """the Lua scripts for lua_host.c, in the order it runs them: library.lua is first"""
    levels = [int(line) for line in LEVELS.read_text('utf-8').split()]
    texts = [('library.lua', (SCRIPTS / 'library.lua').read_text('utf-8')), ('levels', f'_G.LEVEL_ROWS = {{ {", ".join(map(str, levels))} }}')]
    texts += [(path.name, path.read_text('utf-8')) for path in sorted(SCRIPTS.glob('*.lua')) if path.name not in ('library.lua', 'achievements.lua')]     # the second is for RecompLauncher
    texts.append(('pages.lua', (HERE / 'pages.lua').read_text('utf-8')))
    texts = [(name, without_comments(text)) for name, text in texts]
    rows = '\n'.join(f'{{"{name}",\n{c_text(text)}, {len(text.encode("utf-8")) + 1}}},' for name, text in texts)
    return ('/* made by build_code.py */\n#include <stdint.h>\n'
            f'const struct script {{ const char *name, *text; uint32_t size; }} console_scripts[] = {{\n{rows}\n{{0, 0, 0}}}};\n')


def shared_content(path):
    """what others in a room need too, as C, out of the "shared" lines of dump_romfs_file"""
    rows = []
    if path != '-':
        lines = Path(path).read_text('utf-8').splitlines()
        rows = [[int(word) for word in line.split()[1:]] for line in lines if line.startswith('shared ')]
        if f'shared_count {len(rows)}' not in lines:
            fail(f'{path} has no whole list of what the mods add: made by an older dump_romfs_file?')
    most = int(re.search(r'SHARED_OWN_MOST = (\d+)', (HERE / 'online.h').read_text('utf-8'))[1])
    room = int(re.search(r'MOST_MESSAGE = (0x\w+)', (HERE / 'online.c').read_text('utf-8'))[1], 16)
    size = 16 + sum(max(1, (number.bit_length() + 6) // 7) for row in rows for number in row)   # as postcard writes numbers
    if len(rows) > most or size > room or any(len(row) != 6 for row in rows):
        fail(f'the mods add {len(rows)} things in {size} bytes, there is room for {most} (SHARED_OWN_MOST) in {room} (MOST_MESSAGE)')
    print(f'{len(rows)} things others in a room need too, {size} bytes')
    texts = ['{' + ', '.join(f'0x{number:X}' for number in row) + '}' for row in rows or [[0] * 6]]
    return f'const uint32_t shared_own[][6] = {{{", ".join(texts)}}};\nconst uint32_t shared_own_count = {len(rows)};\n'


def find_hooks(sources):
    hooks = {}
    for source in sources:
        for name in re.findall(r'^RECOMP_OVERRIDE\((0x[0-9A-Fa-f]+)\)', source.read_text('utf-8'), re.M):
            if int(name, 16) in hooks:
                fail(f'{name} is hooked twice')
            hooks[int(name, 16)] = name
    return hooks


def write_hooks(out, code, hooks):
    header, stubs = [], ['    .syntax unified', '    .arm', '    .section .text.hooks, "ax"']
    for number, (at, name) in enumerate(sorted(hooks.items())):
        first, = struct.unpack_from('<I', code, at - BASE)
        text = moved(first, at)
        if not text:
            fail(f'{name}: its first instruction {first:08X} cannot be moved')
        header += [f'extern const uint32_t original_{name}_code[];',
                   f'__attribute__((unused)) static uint32_t original_{name}(Context *ctx) '
                   f'{{ return console_call(ctx, (uint32_t)original_{name}_code); }}']
        # the stub's 0x100 is GAP in runtime.S; the second part is the moved instruction and the way back behind it
        stubs += [f'    .global stub_{name}, original_{name}_code',
                  f'stub_{name}:', '    str r12, [sp, #-0x100]!', f'    ldr r12, =override_{name}', '    b console_enter',
                  f'original_{name}_code:', f'    {text}', f'    b 0x{at + 4:X}']
        if number % 50 == 49:
            stubs.append('    .ltorg')
    (out / 'hooks.h').write_text('\n'.join(header) + '\n')
    (out / 'hooks.S').write_text('\n'.join(stubs) + '\n    .ltorg\n')


def main():
    parser = argparse.ArgumentParser(usage=__doc__)
    parser.add_argument('code', type=Path)
    parser.add_argument('out', type=Path)
    parser.add_argument('version')
    parser.add_argument('--forms', default='')
    parser.add_argument('--moves', default='')
    parser.add_argument('--join', default='')
    parser.add_argument('--relay', default=RELAY)
    parser.add_argument('--content', required=True)
    parser.add_argument('--trace', action='store_true', help='for tests: online play tells an emulator\'s log what it answers')
    parser.add_argument('mods', nargs='+')
    asked = parser.parse_args()
    code, out = bytearray(asked.code.read_bytes()), asked.out
    tools = os.environ.get('ARM_GCC_BIN')
    if not tools:
        fail('set ARM_GCC_BIN to the bin folder of an arm-none-eabi gcc')
    if hashlib.sha1(code).hexdigest() != RETAIL_SHA1:
        fail('this is not the code.bin of the US update 2.2.0')
    if any(code[TEXT_END - BASE:TEXT_PAGES_END - BASE]) or any(code[DATA_END - BASE:]):
        fail('the end of the code or data pages is not empty')
    if struct.unpack_from('<I', code, 0)[0] != branch(START, START_CALLS, link=True):
        fail('the game does not start as expected')
    out.mkdir(parents=True, exist_ok=True)

    sources = [HERE / name for name in OWN_SOURCES]
    for mod in asked.mods:
        source = MODS / mod / f'{mod}.c'
        if not source.is_file():
            fail(f'no such mod: {source}')
        sources.append(source)
    # who plays online meets only those with the same name of the game, so ours has to be the PC's (online.rs, game_key)
    version = re.search(r'pub const MAIN: &str = "(.+?)"', (HERE.parent / 'loader/version.rs').read_text('utf-8'))
    if not version or f'"00040000001AA900-{version[1]}"' not in (HERE / 'online.c').read_text('utf-8'):
        fail('online.c does not name the game as the PC version does')
    hooks = find_hooks(sources)
    write_hooks(out, code, hooks)
    joining = [int(word, 16) for word in asked.join.split(',') if word]
    (out / 'built_in.c').write_text(
        '/* made by build_code.py */\n#include <stdint.h>\n'
        f'const char console_version[] = "{asked.version}";\nconst char console_forms[] = "{asked.forms}";\nconst char console_moves[] = "{asked.moves}";\n'
        f'const char online_relay[] = "{asked.relay}";\n'
        f'const uint32_t console_joining[] = {{{"".join(f"0x{i:X}, " for i in joining)}0}};\n' + shared_content(asked.content))
    (out / 'scripts.c').write_text(scripts_source(), 'utf-8')
    (out / 'console.ld').write_text(f'''ENTRY(console_boot)
SECTIONS {{
  .boot 0x{BOOT:X} : {{ KEEP(*(.text.boot)) }}
  .payload 0x{PAYLOAD:X} : {{
    payload_start = .;
    KEEP(*(.text.hooks)) *(.text .text.* .rodata .rodata.*) . = ALIGN(32);
    *(.data .data.*) . = ALIGN(4);
    code_end = .;
    *(.bss .bss.* COMMON) . = ALIGN(0x{PAGE:X});
    payload_end = .;
  }}
  payload_size = payload_end - payload_start;
  /DISCARD/ : {{ *(.ARM.* .comment .note.*) }}
}}
''')

    gcc, objcopy, nm = (str(Path(tools) / f'arm-none-eabi-{tool}') for tool in ('gcc', 'objcopy', 'nm'))
    elf = str(out / 'mods.elf')
    machine = ['-std=gnu11', '-O2', '-march=armv6k', '-mtune=mpcore', '-mfpu=vfpv2', '-mfloat-abi=hard', '-marm', '-fno-strict-aliasing',
               '-ffunction-sections', '-fdata-sections']
    lua = []
    for source in sorted((HERE / 'lua').glob('*.c')):       # with the C library's headers, not ours
        lua.append(str(out / f'{source.stem}.o'))
        run(gcc, *machine, '-c', '-include', str(HERE / 'lua_system.h'), str(source), '-o', lua[-1])
    run(gcc, *machine, '-ffreestanding', '-fno-tree-loop-distribute-patterns', '-Wall', '-Werror',
        '-Wno-parentheses', '-Wno-format', '-Wno-unused-function', '-nostdlib', '-DFUSIONS_CONSOLE=1', *(['-DONLINE_TRACE'] if asked.trace else []), '-I', str(HERE / 'include'), '-I', str(HERE), '-I', str(out),
        '-T', str(out / 'console.ld'), '-Wl,--gc-sections', '-Wl,--no-warn-rwx-segments', f'-Wl,-Map={out / "mods.map"}',
        str(HERE / 'boot.S'), str(HERE / 'runtime.S'), str(out / 'hooks.S'), str(out / 'built_in.c'), str(out / 'scripts.c'), *map(str, sources), *lua,
        '-lm', '-lc', '-lgcc', '-o', elf)
    symbols = {line.split()[2]: int(line.split()[0], 16) for line in run(nm, elf).splitlines() if len(line.split()) == 3}
    parts = {}
    for section in ('boot', 'payload'):
        part = out / f'mods.{section}.bin'
        run(objcopy, '-O', 'binary', '-j', f'.{section}', elf, str(part))
        parts[section] = part.read_bytes()
    boot, payload, size = parts['boot'], parts['payload'], symbols['payload_end'] - PAYLOAD
    print(f'start {len(boot)} of {TEXT_PAGES_END - BOOT} bytes; {len(hooks)} hooks, code {symbols["code_end"] - PAYLOAD}, in all {size} bytes')
    if len(boot) > TEXT_PAGES_END - BOOT or not 0 < size <= MOST_TAKEN - SOCKET_MEMORY or len(payload) > size:
        fail('the mods do not fit')
    code[BOOT - BASE:BOOT - BASE + len(boot)] = boot
    struct.pack_into('<I', code, START - BASE, branch(START, symbols['console_boot'], link=True))
    for at, name in sorted(hooks.items()):
        struct.pack_into('<I', code, at - BASE, branch(at, symbols[f'stub_{name}']))
    if struct.unpack_from('<I', code, CLAIM_AT - BASE)[0] != CLAIM:
        fail('the game does not claim its memory as expected')
    struct.pack_into('<I', code, CLAIM_AT - BASE, CLAIM_LESS)
    for at in POOL_SIZE_AT:
        if struct.unpack_from('<I', code, at - BASE)[0] != POOL_SIZE:
            fail('the size of the game\'s memory pool is not where it should be')
        struct.pack_into('<I', code, at - BASE, POOL_SIZE - size - SOCKET_MEMORY)
    code += bytes(PAYLOAD - BASE - len(code)) + payload + bytes(size - len(payload))
    (out / 'code.bin').write_bytes(code)
    print('sha1', hashlib.sha1(code).hexdigest())


main()

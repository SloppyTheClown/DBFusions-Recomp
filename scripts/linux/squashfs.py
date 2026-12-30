"""Writes a SquashFS 4.0 image (what an AppImage has its files in) on any system: python scripts/linux/squashfs.py tests it with 7-Zip.

    write(target, start, {'usr/bin/game': File(data, 0o755), 'AppRun': Link('usr/bin/game')})

Format: https://dr-emann.github.io/squashfs/ and Linux' fs/squashfs/squashfs_fs.h. Only what is needed: zlib, files, folders and
relative links, everything owned by root; no fragments, extended attributes or export table.
"""
import struct
import sys
import time
import zlib
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass

BLOCK = 128 * 1024          # of file data, the usual size
METADATA = 8 * 1024         # inodes, folders and the tables come in blocks of this
NOT_COMPRESSED_DATA, NOT_COMPRESSED_METADATA = 1 << 24, 1 << 15
NOTHING = 0xFFFF_FFFF_FFFF_FFFF
FOLDER, FILE, LINK = 1, 2, 3            # basic inodes
FLAGS = 0x10 | 0x200                    # no fragments, no extended attributes
ENTRIES_A_HEADER = 256


@dataclass
class File:
    data: bytes
    mode: int = 0o644


@dataclass
class Link:
    to: str


class Metadata:
    """A table of blocks: add() says where the bytes went as (start of the block in the table, place in it)."""
    def __init__(self):
        self.written, self.waiting = bytearray(), bytearray()

    def place(self):
        return len(self.written), len(self.waiting)

    def add(self, data):
        place = self.place()
        self.waiting += data
        while len(self.waiting) >= METADATA:
            self.flush()
        return place

    def flush(self):
        block, self.waiting = bytes(self.waiting[:METADATA]), self.waiting[METADATA:]
        if block:
            packed = zlib.compress(block, 9)
            head, body = (len(packed), packed) if len(packed) < len(block) else (len(block) | NOT_COMPRESSED_METADATA, block)
            self.written += struct.pack('<H', head) + body

    def finish(self):
        while self.waiting:
            self.flush()
        return bytes(self.written)


def packed(block):
    small = zlib.compress(block, 9)
    return (len(small), small) if len(small) < len(block) else (len(block) | NOT_COMPRESSED_DATA, block)


def write(target, start, files, workers=8):
    """start: bytes before the image (an AppImage's program). The places in the image count from its own beginning."""
    tree = {}
    for name, content in files.items():
        *folders, last = name.split('/')
        folder = tree
        for part in folders:
            folder = folder.setdefault(part, {})
        folder[last] = content
    now, numbers = int(time.time()), {}

    def number(folder):
        numbers[id(folder)] = len(numbers) + 1
        for child in folder.values():
            number(child) if isinstance(child, dict) else numbers.setdefault(id(child), len(numbers) + 1)
    number(tree)
    if len(numbers) != sum(1 for _ in every(tree)):
        raise ValueError('the same object under two names')
    inodes, listings = Metadata(), Metadata()

    with open(target, 'wb') as out, ThreadPoolExecutor(workers) as pool:
        out.write(start)
        out.write(bytes(96))        # the superblock, when all places are known

        def common(kind, mode, child):
            return struct.pack('<HHHHII', kind, mode, 0, 0, now, numbers[id(child)])

        def add_file(file):
            begin, sizes = out.tell() - len(start), []
            blocks = [file.data[at:at + BLOCK] for at in range(0, len(file.data), BLOCK)]
            for size, block in pool.map(packed, blocks):
                sizes.append(size)
                out.write(block)
            head = struct.pack('<IIII', begin if blocks else 0, 0xFFFF_FFFF, 0, len(file.data))
            return inodes.add(common(FILE, file.mode, file) + head + struct.pack(f'<{len(sizes)}I', *sizes))

        def add_folder(folder, parent):
            entries, folders = [], 0
            for name in sorted(folder, key=str.encode):
                child = folder[name]
                if isinstance(child, dict):
                    kind, place, folders = FOLDER, add_folder(child, numbers[id(folder)]), folders + 1
                elif isinstance(child, Link):
                    to = child.to.encode()
                    kind, place = LINK, inodes.add(common(LINK, 0o777, child) + struct.pack('<II', 1, len(to)) + to)
                else:
                    kind, place = FILE, add_file(child)
                entries.append((name.encode(), kind, place, numbers[id(child)]))
            # one header for the entries whose inodes are in the same block
            listing, at = b'', 0
            while at < len(entries):
                block, base = entries[at][2][0], entries[at][3]
                end = at
                while end < len(entries) and end - at < ENTRIES_A_HEADER and entries[end][2][0] == block and abs(entries[end][3] - base) < 0x7FFF:
                    end += 1
                listing += struct.pack('<III', end - at - 1, block, base)
                for name, kind, place, own in entries[at:end]:
                    listing += struct.pack('<HhHH', place[1], own - base, kind, len(name) - 1) + name
                at = end
            if len(listing) + 3 > 0xFFFF:
                raise ValueError('a folder with too many files')
            block, offset = listings.add(listing)
            return inodes.add(common(FOLDER, 0o755, folder) + struct.pack('<IIHHI', block, 2 + folders, len(listing) + 3, offset, parent))

        root = add_folder(tree, len(numbers) + 1)
        inode_table = out.tell() - len(start)
        out.write(inodes.finish())
        folder_table = out.tell() - len(start)
        out.write(listings.finish())
        # empty, but 7-Zip takes its place as the end of the folders (mksquashfs writes it that way too)
        fragment_table = out.tell() - len(start)
        owners = Metadata()
        owners.add(struct.pack('<I', 0))
        owners_block = out.tell() - len(start)
        out.write(owners.finish())
        owners_table = out.tell() - len(start)
        out.write(struct.pack('<Q', owners_block))
        used = out.tell() - len(start)
        out.write(bytes(-used % 4096))
        out.seek(len(start))
        out.write(struct.pack('<4sIIIIHHHHHHQQQQQQQQ', b'hsqs', len(numbers), now, BLOCK, 0, 1, BLOCK.bit_length() - 1, FLAGS, 1, 4, 0,
                              root[0] << 16 | root[1], used, owners_table, NOTHING, inode_table, folder_table, fragment_table, NOTHING))


def every(folder):
    yield folder
    for child in folder.values():
        if isinstance(child, dict):
            yield from every(child)
        else:
            yield child


def test():
    """7-Zip has a reader of its own: it has to find every file as it was."""
    import os
    import shutil
    import subprocess
    import tempfile
    from pathlib import Path
    seven = shutil.which('7z') or next((path for drive in 'CF' if Path(path := f'{drive}:/Program Files/7-Zip/7z.exe').is_file()), None)
    if not seven:
        sys.exit('squashfs.py: 7-Zip is not there')
    files = {'AppRun': Link('usr/bin/game'), 'empty.txt': File(b''), 'usr/bin/game': File(os.urandom(BLOCK * 3 + 17), 0o755), 'usr/one block': File(b'a' * BLOCK),
             **{f'many/file {i:04}.txt': File(f'{i} '.encode() * i) for i in range(1500)}}     # more inodes than one metadata block holds
    with tempfile.TemporaryDirectory() as folder:
        image = Path(folder) / 'image.squashfs'
        write(image, b'', files)
        done = subprocess.run([seven, 'x', '-y', '-snld', f'-o{folder}/out', str(image)], capture_output=True, text=True, creationflags=0x08000000 if os.name == 'nt' else 0)
        wrong = [name for name, file in files.items() if isinstance(file, File) and (not (new := Path(folder) / 'out' / name).is_file() or new.read_bytes() != file.data)]
        found = sum(1 for path in (Path(folder) / 'out').rglob('*') if path.is_file() and path.name != 'AppRun')
        if wrong or found != len(files) - 1:
            sys.exit(f'squashfs.py: {len(wrong)} files wrong, {found} found: {wrong[:3]}\n{done.stdout[-300:]}{done.stderr[-300:]}')
    print(f'{found} files came back as they were')


if __name__ == '__main__':
    test()

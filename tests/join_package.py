"""join_package.py <package.zip> <out.zip> - a copy of a mod package whose new characters join automatically ("join": "automatic"),
for port_drive.py runs of the title-screen reward (cheats/lua/library.lua joins.step). The copy keeps the package's files: as private
as the package itself."""
import json
import sys
import zipfile


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    source, out = sys.argv[1:]
    with zipfile.ZipFile(source) as zipped, zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED) as copy:
        changed = 0
        for info in zipped.infolist():
            data = zipped.read(info)
            if info.filename == 'mod.json':
                package = json.loads(data.decode('utf-8-sig'))
                for item in package['items']:
                    if item.get('type') == 'character' and 'replace' not in item:
                        item['join'] = 'automatic'
                        changed += 1
                data = json.dumps(package, indent=2).encode('utf-8')
            copy.writestr(info, data)
    if not changed:
        sys.exit(f'{source} has no new character')
    print(f'{out}: {changed} characters join automatically')


if __name__ == '__main__':
    main()

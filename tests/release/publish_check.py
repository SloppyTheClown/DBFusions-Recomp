"""May these files be published? The last step before a release (docs/releasing.md).

    python -X utf8 tests/release/publish_check.py <zip> <AppImage>

Exit 0 only when a whole `run.py release` was made with exactly these files and every @blocker scenario passed, was answered by a person,
or was let through by the maintainer (run.py answer). Prints every reason against it.
"""
import json
import sys
from pathlib import Path

import run
import results


def main(files, reports=run.REPORTS, features=None):
    missing = [file for file in files if not Path(file).is_file()]
    if missing or not files:
        print(f'NO: {missing or "no files given"}')
        return 1
    given = sorted(results.sha256(file) for file in files)
    for path in sorted(Path(reports).glob('*/report.json')):
        report = json.loads(path.read_text(encoding='utf-8'))
        if sorted(report['files'].values()) == given:
            break
    else:
        print('NO: there is no report of a release run with these files (SHA-256)')
        return 1
    more = run.own_setting('FUSIONS_MORE_FEATURES')
    expected = [one for folder in features or [run.HERE / 'features', *([more] if more else [])] for one in results.scenarios(folder, 'release')]
    # in the order of the run, which has all features in one folder
    expected.sort(key=lambda one: (one['file'], one['line']))
    report = results.answered(report, path.parent)
    reasons = results.reasons_against(report, files, expected)
    for one in report['scenarios']:
        if one.get('let_through'):
            print(f'let through: {one["name"]}: {one["let_through"]}')
    print('YES, these files may be published' if not reasons else f'NO, {len(reasons)} reasons:\n  ' + '\n  '.join(reasons))
    return int(bool(reasons))


if __name__ == '__main__':
    run.use_environment()
    raise SystemExit(main(sys.argv[1:]))

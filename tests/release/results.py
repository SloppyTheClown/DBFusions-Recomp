"""What the release tests know about scenarios: which ones a run has, what became of each, the report, and whether a release may go out."""
import hashlib
import html
import json
import re
from pathlib import Path

# each run has the scenarios of the ones before it; `after` is only for what is published already
RUNS = ('push', 'build', 'release')
PASSED, FAILED, NO_SCRIPT, PERSON, NOT_RUN = 'passed', 'failed', 'no script yet', 'a person has to look', 'did not finish'


def sha256(path):
    with open(path, 'rb') as file:
        return hashlib.file_digest(file, 'sha256').hexdigest()


def scenarios(folder, run):
    """The scenarios of a run, one for each row of a table. The nearest @run-... tag counts: the scenario's own, else its feature's."""
    from behave.parser import parse_file
    found = []
    for path in sorted(Path(folder).glob('*.feature')):
        feature = parse_file(str(path))
        for one in feature.walk_scenarios():
            own = [tag[4:] for tag in one.tags if tag.startswith('run-')] or [tag[4:] for tag in feature.tags if tag.startswith('run-')]
            if len(own) != 1 or own[0] not in (*RUNS, 'after'):
                raise SystemExit(f'error: {path.name}:{one.line} needs one of @run-push, @run-build, @run-release, @run-after')
            if own[0] == run or (run in RUNS and own[0] in RUNS[:RUNS.index(run)]):
                tags = {str(tag) for tag in one.effective_tags}
                found.append({'key': f'{path.name}:{one.line}', 'file': path.name, 'line': one.line, 'feature': feature.name,
                              'name': re.sub(r' -- @(\d+)\.(\d+) ?', r', case \2', one.name).strip(), 'blocker': 'blocker' in tags,
                              'person': 'person' in tags, 'heavy': 'heavy' in tags, 'steps': [f'{step.keyword} {step.name}' for step in one.all_steps]})
    return found


def fingerprint(expected):
    """Changes with every scenario that is added, taken out, reworded or no longer a blocker."""
    text = json.dumps([[one[part] for part in ('file', 'name', 'blocker', 'person', 'steps')] for one in expected])
    return hashlib.sha256(text.encode()).hexdigest()


def read_behave(path):
    """key -> (result, message, seconds) of behave's JSON file. A file that is missing or cut off gives nothing, so its scenarios stay open."""
    try:
        features = json.loads(Path(path).read_text(encoding='utf-8'))
    except (OSError, ValueError):
        return {}
    found = {}
    for feature in features:
        for one in feature.get('elements', []):
            if one.get('type') == 'background':
                continue
            name, line = one['location'].rsplit(':', 1)
            steps = [step.get('result') or {} for step in one['steps']]
            states = [step.get('status', 'untested') for step in steps]
            message = '\n'.join(text for step in steps for text in ([step['error_message']] if isinstance(step.get('error_message'), str) else step.get('error_message') or []))
            if one.get('status') == 'passed' and states and set(states) == {'passed'}:
                result = PASSED
            elif one.get('status') == 'skipped' or 'undefined' in states:
                result = NO_SCRIPT
            else:
                result = FAILED
            found[f'{Path(name).name}:{line}'] = (result, message[-3000:], sum(step.get('duration', 0) for step in steps))
    return found


def answered(report, folder):
    """The report with what people answered and what the user let through, as far as it is about the same files."""
    path = Path(folder) / 'answers.json'
    answers = json.loads(path.read_text(encoding='utf-8')) if path.is_file() else []
    for answer in answers:
        if answer['files'] != report['files']:
            continue
        for one in report['scenarios']:
            if one['name'] == answer['scenario']:
                if answer['answer'] == 'let through':
                    one['let_through'] = answer['note']
                elif one['person']:
                    one['result'], one['message'] = answer['answer'], answer['note']
    return report


def is_open(one):
    return one['result'] != PASSED and not one.get('let_through')


def reasons_against(report, files, expected):
    """Why this may not be published; an empty list: it may. files: the ones about to be published, expected: the scenarios as they are now."""
    reasons = []
    if report['run'] != 'release' or report.get('only'):
        reasons.append(f'the report is of the run "{report["run"]}"' + (' with only some scenarios' if report.get('only') else '') + ', a release needs a whole "release" run')
    tested = sorted(report['files'].values())
    given = sorted(sha256(file) for file in files)
    if not given or given != tested:
        reasons.append('these are not the files that were tested (SHA-256)')
    if {Path(file).suffix for file in files} != {'.zip', '.AppImage'}:
        reasons.append('a release has the Windows zip and the Linux AppImage')
    if report['fingerprint'] != fingerprint(expected):
        reasons.append('the scenarios were changed after the run')
    results = {one['key']: one for one in report['scenarios']}
    for one in expected:
        found = results.get(one['key'])
        if one['blocker'] and (found is None or is_open(found)):
            reasons.append(f'{one["feature"]}: {one["name"]}: {found["result"] if found else NOT_RUN}')
    return reasons


def write_report(report, folder):
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    (folder / 'report.json').write_text(json.dumps(report, indent=1), encoding='utf-8')
    show(answered(json.loads(json.dumps(report)), folder), folder / 'report.html')


def show(report, path):
    text, rows, features = html.escape, [], {}
    for one in report['scenarios']:
        features.setdefault(one['feature'], []).append(one)
    for name, ones in features.items():
        rows.append(f'<h2>{text(name)} <small>{sum(one["result"] == PASSED for one in ones)} of {len(ones)}</small></h2>')
        for one in ones:
            kind = 'good' if one['result'] == PASSED else 'bad' if one['result'] in (FAILED, NOT_RUN) else 'open'
            mark = ' <b>stops a release</b>' if one['blocker'] and is_open(one) else ''
            through = f'<p>Let through: {text(one["let_through"])}</p>' if one.get('let_through') else ''
            message = f'<pre>{text(one["message"])}</pre>' if one['message'] else ''
            steps = ''.join(f'<li>{text(step)}</li>' for step in one['steps'])
            rows.append(f'<details class="{kind}"><summary>{text(one["name"])} <i>{text(one["result"])}</i>{mark}</summary><ul>{steps}</ul>{through}{message}</details>')
    count = {result: sum(one['result'] == result for one in report['scenarios']) for result in (PASSED, FAILED, NOT_RUN, NO_SCRIPT, PERSON)}
    stopping = sum(one['blocker'] and is_open(one) for one in report['scenarios'])
    files = ''.join(f'<li>{text(name)}<br><code>{sha}</code></li>' for name, sha in report['files'].items()) or '<li>no files given</li>'
    path.write_text(f'''<!DOCTYPE html><meta charset="utf-8"><title>Release tests {text(report["version"])}</title><style>
:root{{color-scheme:light dark}}body{{font:16px/1.5 system-ui,sans-serif;max-width:60rem;margin:2rem auto;padding:0 1rem}}
h2{{font-size:1.15rem;margin:1.6rem 0 .4rem}}small,i{{font-weight:normal;opacity:.75}}details{{border-left:.4rem solid;padding:.2rem .8rem;margin:.25rem 0}}
.good{{border-color:#2e9e5b}}.bad{{border-color:#d33a3a}}.open{{border-color:#d9930d}}pre{{overflow:auto;white-space:pre-wrap}}code{{overflow-wrap:anywhere}}</style>
<h1>Release tests, {text(report["version"])}</h1>
<p><b>{"Nothing stops a release." if not stopping and report["run"] == "release" else f"{stopping} scenarios stop a release."}</b>
{", ".join(f"{number} {result}" for result, number in count.items() if number)}.</p>
<p>Run "{text(report["run"])}"{" (only some scenarios)" if report.get("only") else ""}, {text(report["time"])}, commit {text(report["commit"])}</p><ul>{files}</ul>{"".join(rows)}''', encoding='utf-8')

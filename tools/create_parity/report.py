"""Writes the generated part of REPORT.md (between the markers) from the results; the rest of the file,
the analysis written by hand, is kept."""
import json
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPORT = HERE / 'REPORT.md'
START, END = '<!-- generated: run.py report -->', '<!-- /generated -->'


def cell(text):
    return str(text).replace('|', '\\|').replace('\n', ' ')


def write(files, show):
    results = [json.loads(Path(f).read_text()) for f in files]
    by_feature = defaultdict(list)
    for r in results:
        by_feature[r['feature']].append(r)
    lines = [START, '', '## Results by scenario', '',
             '| feature | scenarios | match | mismatch | info only | error | probes matching |',
             '|---|---:|---:|---:|---:|---:|---:|']
    for feature, rs in by_feature.items():
        count = lambda s: sum(r['verdict']['summary'] == s for r in rs)  # noqa: E731
        lines.append(f"| {feature} | {len(rs)} | {count('MATCH')} | {count('MISMATCH')} | {count('INFO')} | {count('ERROR')} | "
                     f"{sum(r['verdict']['matched'] for r in rs)}/{sum(r['verdict']['probes'] for r in rs)} |")
    for feature, rs in by_feature.items():
        lines += ['', f'### {feature}', '']
        for r in rs:
            v = r['verdict']
            lines += [f"#### `{r['name']}`: {v['summary']} ({v['matched']}/{v['probes']})", '']
            if r.get('what'):
                lines += [r['what'], '']
            if r.get('informational'):
                lines += [f"Not a parity check: {r['informational']}.", '']
            for side, err in r.get('errors', {}).items():
                lines.append(f'- **{side} failed:** `{cell(err)}`')
            for e in v['command_errors']:
                lines.append(f"- command refused on **{e['side']}**: `{cell(e['cmd'])}` → `{cell(e['out'][:160])}`")
            if v['rows']:
                lines += ['', '| tick | probe | Create (oracle) | Horizon port | |', '|---:|---|---|---|---|']
                for row in v['rows']:
                    mark = '✓' if row['match'] else '**✗**'
                    lines.append(f"| {row['tick']} | {cell(row['probe'])} | {cell(show(row['oracle']))} | "
                                 f"{cell(show(row['horizon']))} | {mark} |")
            lines.append('')
    lines.append(END)
    generated = '\n'.join(lines)
    text = REPORT.read_text() if REPORT.exists() else f'# Create parity report\n\n{START}\n{END}\n'
    if START in text and END in text:
        text = text[:text.index(START)] + generated + text[text.index(END) + len(END):]
    else:
        text += '\n' + generated + '\n'
    REPORT.write_text(text)
    print(f'wrote {REPORT}')

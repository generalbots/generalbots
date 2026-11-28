#!/usr/bin/env python3
"""Validate botbook/ia-map.yml against the published article tree."""
import argparse
from collections import Counter
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'botbook/src'
MAP = ROOT / 'botbook/ia-map.yml'
SKIP = {'SUMMARY.md', 'NAV.md'}
GUIDES = {'lite', 'desktop', 'admin', 'dev'}
ACTIONS = {'keep', 'rewrite', 'merge', 'generate', 'retire'}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    rows = yaml.safe_load(MAP.read_text(encoding='utf-8'))
    problems = []
    mapped = [r['old'] for r in rows]
    dupes = [k for k, v in Counter(mapped).items() if v > 1]
    if dupes:
        problems.append(f'duplicate old paths: {dupes[:10]}')
    actual = {p.relative_to(SRC).as_posix() for p in SRC.rglob('*.md')
              if p.name not in SKIP}
    missing = sorted(actual - set(mapped))
    extra = sorted(set(mapped) - actual)
    if missing:
        problems.append(f'unmapped pages ({len(missing)}): {missing[:10]}')
    if extra:
        problems.append(f'map entries without a page ({len(extra)}): {extra[:10]}')
    targets = [r['new'] for r in rows if r['action'] not in {'merge', 'retire'}]
    dup_targets = [k for k, v in Counter(targets).items() if v > 1]
    if dup_targets:
        problems.append(f'duplicate target paths: {dup_targets[:10]}')
    for r in rows:
        if r['guide'] not in GUIDES:
            problems.append(f"bad guide {r['old']}: {r['guide']}")
        if r['action'] not in ACTIONS:
            problems.append(f"bad action {r['old']}: {r['action']}")
        if r['action'] == 'merge' and not r.get('canonical'):
            problems.append(f"merge without canonical: {r['old']}")
    print('botbook_ia:', len(rows), 'rows;', dict(Counter(r['guide'] for r in rows)),
          dict(Counter(r['action'] for r in rows)))
    if problems:
        for p in problems:
            print('  FAIL', p)
        return 1 if args.check else 0
    print('botbook_ia: OK — every page mapped exactly once, targets unique')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())

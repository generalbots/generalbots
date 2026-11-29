#!/usr/bin/env python3
"""Validate botbook/ia-map.yml against the published four-book article tree.

``old`` is the historical address (kept so redirects can be generated); it no
longer has to exist. ``new`` is the address the page is published at today and
must exist inside one of the four guide roots. ``retire`` rows are historical
aliases whose canonical target must also exist.
"""
import argparse
import re
from collections import Counter
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'botbook/src'
MAP = ROOT / 'botbook/ia-map.yml'
SKIP = {'SUMMARY.md', 'NAV.md'}
GUIDES = {'lite', 'desktop', 'admin', 'dev'}
ACTIONS = {'keep', 'rewrite', 'generate', 'merge', 'retire'}
ACTIVE = {'keep', 'rewrite', 'generate'}
LEGACY_ROOT = re.compile(r'^\d{2}-|^[1-4]-user-|^user/|^contact/')
CHAPTER_TITLE = re.compile(r'^Chapter\s+\d+', re.I)


def guide_of(rel: str) -> str | None:
    first = rel.split('/', 1)[0]
    return first if first in GUIDES else ('lite' if rel == 'index.md' else None)


def exists(rel: str) -> bool:
    return (SRC / rel).is_file()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    rows = yaml.safe_load(MAP.read_text(encoding='utf-8'))
    problems = []

    mapped = [r['old'] for r in rows]
    dupes = [k for k, v in Counter(mapped).items() if v > 1]
    if dupes:
        problems.append(f'duplicate old paths: {dupes[:10]}')

    actual = {p.relative_to(SRC).as_posix() for p in SRC.rglob('*.md')
              if p.name not in SKIP and '/contents/' not in p.relative_to(SRC).as_posix()}
    targets = [r['new'] for r in rows if r['action'] in ACTIVE]
    dup_targets = [k for k, v in Counter(targets).items() if v > 1]
    if dup_targets:
        problems.append(f'duplicate published targets: {dup_targets[:10]}')
    uncovered = sorted(actual - set(targets))
    if uncovered:
        problems.append(f'unmapped pages ({len(uncovered)}): {uncovered[:10]}')

    for r in rows:
        old, new, action = r['old'], r['new'], r['action']
        if action not in ACTIONS:
            problems.append(f"bad action {old}: {action}")
            continue
        if not exists(new):
            problems.append(f"target does not exist: {old} -> {new}")
            continue
        if LEGACY_ROOT.match(new):
            problems.append(f"legacy path in target: {old} -> {new}")
        guide = guide_of(new)
        if guide is None:
            problems.append(f"target outside the four books: {old} -> {new}")
        elif r['guide'] != guide:
            problems.append(f"wrong guide {old}: {r['guide']} (page is in {guide})")
        if CHAPTER_TITLE.match(r.get('title', '')):
            problems.append(f"legacy chapter title: {old}: {r['title']}")
        if action in ACTIVE:
            if r.get('canonical') or r.get('merge_into'):
                problems.append(f"active row has a canonical/merge target: {old}")
        else:
            canonical = r.get('canonical')
            if not canonical or not exists(canonical):
                problems.append(f"retired/merge row without a live canonical: {old}")
            elif canonical != new:
                problems.append(f"retired/merge row target differs from canonical: {old}")

    print('botbook_ia:', len(rows), 'rows;', dict(Counter(r['guide'] for r in rows)),
          dict(Counter(r['action'] for r in rows)))
    if problems:
        for p in problems[:40]:
            print('  FAIL', p)
        if len(problems) > 40:
            print(f'  ... and {len(problems) - 40} more')
        return 1 if args.check else 0
    print('botbook_ia: OK — every page published once inside the four guide roots')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())

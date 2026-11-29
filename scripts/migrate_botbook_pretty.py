#!/usr/bin/env python3
"""One-time migration to the clean four-book BotBook tree (issue #2997).

Renames the legacy numbered root pages and chapter ``README.md`` indexes,
rewrites every relative Markdown link and the IA map, and drops status badges
from headings. Old URLs stay valid because the IA map keeps the original
``old`` path and points it at the new canonical path, which regenerates the
redirects.

Usage:
    python3 scripts/migrate_botbook_pretty.py
"""

from __future__ import annotations

import posixpath
import re
import sys
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "botbook" / "src"
MAP = ROOT / "botbook" / "ia-map.yml"
GUIDES = ("lite", "desktop", "admin", "dev")

NUMBERED = {
    "lite": [
        "01-start", "02-assistant", "03-drive", "04-settings",
        "05-file-to-chat", "06-if-it-goes-wrong",
    ],
    "desktop": [
        "01-find-an-app", "02-chat", "03-files-and-office", "04-organize-work",
        "05-communicate", "06-business-apps", "07-settings-and-integrations",
        "08-help",
    ],
    "admin": [
        "01-install", "02-configure", "03-channels", "04-security",
        "05-operate", "06-deploy", "07-scale",
    ],
    "dev": [
        "01-architecture", "02-basic", "03-api", "04-agents", "05-ai-os",
        "06-extend", "07-quality", "08-reference", "09-contribute",
    ],
}

BADGE_EMOJI = r"[🟡🔴🟢⚪📊]"
BADGE_WORD = r"(?:BETA|PREVIEW|IN TEST|IN PROGRESS|GA|STABLE)"
BADGE_SEPARATED = re.compile(
    rf"\s*{BADGE_EMOJI}\s*{BADGE_WORD}(?:\s*\([^)]*\))?\s*[—–-]\s*",
    re.I,
)
BADGE_TRAILING = re.compile(
    rf"\s*{BADGE_EMOJI}?\s*{BADGE_WORD}"
    r"(?:\s*\([^)]*\))?(?:\s*[—–-]\s*IN TEST)?\s*$",
    re.I,
)
LINK = re.compile(r"\]\(([^)\s]+)\)")


def strip_status(text: str) -> str:
    return BADGE_TRAILING.sub("", BADGE_SEPARATED.sub(" — ", text)).strip()


def build_renames() -> dict[str, str]:
    renames: dict[str, str] = {}
    for guide, names in NUMBERED.items():
        for name in names:
            old = f"{guide}/{name}.md"
            new = f"{guide}/{re.sub(r'^\d+-', '', name)}.md"
            renames[old] = new
    for guide in GUIDES:
        for path in (SRC / guide).rglob("README.md"):
            rel = path.relative_to(SRC).as_posix()
            renames[rel] = rel[: -len("README.md")] + "index.md"
    # Generated TOCs move from the hidden _toc folder to a readable contents/
    # folder. Their old addresses were live, so they get redirect rows too.
    for guide in GUIDES:
        folder = SRC / guide / "_toc"
        if folder.is_dir():
            for path in folder.glob("*.md"):
                rel = path.relative_to(SRC).as_posix()
                renames[rel] = rel.replace("/_toc/", "/contents/")
    return dict(sorted(renames.items()))


def rewrite_links(path: Path, rel: str, renames: dict[str, str]) -> bool:
    text = path.read_text(encoding="utf-8")
    here = posixpath.dirname(rel)

    def repl(match: re.Match[str]) -> str:
        target = match.group(1)
        if target.startswith(("#", "/", "http://", "https://", "mailto:")):
            return match.group(0)
        target_path, sep, anchor = target.partition("#")
        resolved = posixpath.normpath(posixpath.join(here, target_path))
        if resolved not in renames:
            return match.group(0)
        new_rel = posixpath.relpath(renames[resolved], here or ".")
        return f"]({new_rel}{sep}{anchor})"

    updated = LINK.sub(repl, text)
    if updated == text:
        return False
    path.write_text(updated, encoding="utf-8")
    return True


def clean_headings(path: Path) -> bool:
    text = path.read_text(encoding="utf-8")
    lines = text.splitlines(keepends=True)
    changed = False
    for index, line in enumerate(lines):
        match = re.match(r"^(#)\s+(.*?)(\r?\n)?$", line)
        if not match:
            continue
        clean = strip_status(match.group(2))
        if clean != match.group(2):
            lines[index] = f"{match.group(1)} {clean}{match.group(3) or ''}"
            changed = True
    if changed:
        path.write_text("".join(lines), encoding="utf-8")
    return changed


def main() -> int:
    renames = build_renames()
    missing = [old for old in renames if not (SRC / old).is_file()]
    if missing:
        print(f"migrate: missing source files: {missing[:10]}", file=sys.stderr)
        return 1
    conflicts = [new for new in renames.values() if (SRC / new).exists()]
    if conflicts:
        print(f"migrate: target files already exist: {conflicts[:10]}", file=sys.stderr)
        return 1

    for old, new in renames.items():
        source, dest = SRC / old, SRC / new
        dest.parent.mkdir(parents=True, exist_ok=True)
        source.rename(dest)
    print(f"migrate: renamed {len(renames)} files")

    old_tocs = [old for old in renames if "/_toc/" in old]
    link_edits = 0
    for path in SRC.rglob("*.md"):
        rel = path.relative_to(SRC).as_posix()
        if rel in {"SUMMARY.md", "NAV.md"}:
            continue
        if rewrite_links(path, rel, renames):
            link_edits += 1
    print(f"migrate: rewrote links in {link_edits} Markdown files")

    heading_edits = 0
    for guide in GUIDES:
        for path in (SRC / guide).rglob("*.md"):
            if clean_headings(path):
                heading_edits += 1
    print(f"migrate: cleaned {heading_edits} headings")

    rows = yaml.safe_load(MAP.read_text(encoding="utf-8")) or []
    for row in rows:
        for field in ("new", "canonical", "merge_into"):
            value = row.get(field)
            if value and value in renames:
                row[field] = renames[value]
        if row.get("title"):
            row["title"] = strip_status(row["title"])
    for old in old_tocs:
        new = renames[old]
        guide = new.split("/", 1)[0]
        rows.append({
            "old": old,
            "title": "Contents",
            "audience": "end user",
            "guide": guide,
            "chapter": new.rsplit("/", 1)[0],
            "new": new,
            "action": "retire",
            "canonical": new,
            "merge_into": None,
            "owner": None,
            "notes": "Generated TOC folder renamed to contents/.",
            "style_scope": "legacy",
        })
    MAP.write_text(yaml.safe_dump(rows, sort_keys=False, allow_unicode=True), encoding="utf-8")
    print(f"migrate: updated IA map ({len(old_tocs)} old TOC redirect rows)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

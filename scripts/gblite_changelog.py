#!/usr/bin/env python3
"""Release notes of General Bots Lite: check them, publish them to the website.

Each published version has one file, release-notes/gblite/<X.Y.Z>.json, in the
shape of one entry of the website's changelog/gblite.json (generalbots/website):

  {"version": "X.Y.Z", "date": "YYYY-MM-DD" (optional here: filled in when
   the release is published), "title": T, "summary": T, "headline": T,
   "intro": T, "sections": [{"title": T, "counted": false (optional),
   "groups": [{"title": T (optional), "items": [{"b": T (optional), "t": T}]}]}]}

T is an object with a non-empty string for each of the ten website languages.
The rules match the website's .github/scripts/validate_changelog.py.

Usage:
  gblite_changelog.py check FILE [--version X.Y.Z]
  gblite_changelog.py insert FILE CHANGELOG [--date YYYY-MM-DD]
      put the entry into the website changelog, newest first (replaces the
      same version); prints "unchanged" when the file already had it
  gblite_changelog.py site-version VERSION_MD X.Y.Z [--date YYYY-MM-DD]
      bump the website's VERSION.md (patch) with an entry for this version
  gblite_changelog.py markdown FILE [--langs pt,en]
      release body for GitHub, one block per language
  gblite_changelog.py pr-body FILE [--release-url URL]
      the website pull request description

Standard library only.
"""

from __future__ import annotations

import argparse
import datetime
import json
import re
import sys

LANGS = ["pt", "en", "es", "fr", "de", "ja", "zh-cn", "it", "ko", "ru"]
SEMVER = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
TEXT_KEYS = ("title", "summary", "headline", "intro")
LANG_NAMES = {"pt": "Português", "en": "English"}


def _text(value, where, errors):
    if not isinstance(value, dict):
        errors.append(f"{where}: expected an object with the ten languages")
        return
    for lang in LANGS:
        text = value.get(lang)
        if not isinstance(text, str) or not text.strip():
            errors.append(f"{where}.{lang}: missing or empty")
    extra = sorted(set(value) - set(LANGS))
    if extra:
        errors.append(f"{where}: unknown languages {', '.join(extra)}")


def _keys(obj, required, optional, where, errors):
    if not isinstance(obj, dict):
        errors.append(f"{where}: expected an object")
        return False
    for key in sorted(required - set(obj)):
        errors.append(f"{where}: missing '{key}'")
    for key in sorted(set(obj) - required - optional):
        errors.append(f"{where}: unknown key '{key}'")
    return True


def _list(value, where, errors):
    if not isinstance(value, list) or not value:
        errors.append(f"{where}: expected a non-empty list")
        return []
    return value


def check_entry(entry, need_date=False):
    errors: list[str] = []
    required = {"version", "sections", *TEXT_KEYS} | ({"date"} if need_date else set())
    if not _keys(entry, required, {"date"}, "entry", errors):
        return errors
    version = entry.get("version")
    if not isinstance(version, str) or not SEMVER.match(version):
        errors.append(f"version: '{version}' is not X.Y.Z")
    if "date" in entry:
        date = entry["date"]
        if not isinstance(date, str) or not re.match(r"^\d{4}-\d{2}-\d{2}$", date):
            errors.append(f"date: '{date}' is not YYYY-MM-DD")
        else:
            try:
                datetime.date.fromisoformat(date)
            except ValueError:
                errors.append(f"date: '{date}' is not a real date")
    for key in TEXT_KEYS:
        if key in entry:
            _text(entry[key], key, errors)
    for si, sec in enumerate(_list(entry.get("sections"), "sections", errors)):
        sw = f"sections[{si}]"
        if not _keys(sec, {"title", "groups"}, {"counted"}, sw, errors):
            continue
        _text(sec.get("title"), f"{sw}.title", errors)
        if "counted" in sec and not isinstance(sec["counted"], bool):
            errors.append(f"{sw}.counted: must be true or false")
        for gi, group in enumerate(_list(sec.get("groups"), f"{sw}.groups", errors)):
            gw = f"{sw}.groups[{gi}]"
            if not _keys(group, {"items"}, {"title"}, gw, errors):
                continue
            if "title" in group:
                _text(group["title"], f"{gw}.title", errors)
            for ii, item in enumerate(_list(group.get("items"), f"{gw}.items", errors)):
                iw = f"{gw}.items[{ii}]"
                if not _keys(item, {"t"}, {"b"}, iw, errors):
                    continue
                _text(item.get("t"), f"{iw}.t", errors)
                if "b" in item:
                    _text(item["b"], f"{iw}.b", errors)
    return errors


def _load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def _dump(data, path):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(data, ensure_ascii=False, indent=2) + "\n")


def _key(version):
    return tuple(int(p) for p in version.split("."))


def _today():
    return datetime.datetime.now(datetime.timezone.utc).date().isoformat()


def cmd_check(args):
    entry = _load(args.file)
    errors = check_entry(entry)
    if args.version and isinstance(entry, dict) and entry.get("version") != args.version:
        errors.append(f"version: file says '{entry.get('version')}', expected '{args.version}'")
    if errors:
        print(f"{args.file}: {len(errors)} problem(s)")
        for err in errors:
            print("  - " + err)
        return 1
    items = sum(len(g["items"]) for s in entry["sections"] for g in s["groups"])
    print(f"{args.file}: OK, version {entry['version']}, {len(entry['sections'])} section(s), {items} item(s)")
    return 0


def cmd_insert(args):
    entry = _load(args.file)
    errors = check_entry(entry)
    if errors:
        print(f"{args.file}: not valid, run 'check' for details", file=sys.stderr)
        return 1
    changelog = _load(args.changelog)
    if not isinstance(changelog, list):
        print(f"{args.changelog}: expected a JSON array", file=sys.stderr)
        return 1
    version = entry["version"]
    old = next((e for e in changelog if isinstance(e, dict) and e.get("version") == version), None)
    if "date" not in entry:
        # Keep the date already published for this version; otherwise today.
        date = (old or {}).get("date") or args.date or _today()
        entry = {"version": version, "date": date, **{k: v for k, v in entry.items() if k != "version"}}
    if old == entry:
        print("unchanged")
        return 0
    rest = [e for e in changelog if not (isinstance(e, dict) and e.get("version") == version)]
    rest.append(entry)
    rest.sort(key=lambda e: _key(e["version"]), reverse=True)
    _dump(rest, args.changelog)
    print(("replaced " if old else "added ") + version)
    return 0


def cmd_site_version(args):
    with open(args.version_md, encoding="utf-8", newline="") as f:
        text = f.read()
    match = re.search(r"\*\*Current version: (\d+)\.(\d+)\.(\d+)\*\* \(([^)]*)\)", text)
    if not match:
        print(f"{args.version_md}: no '**Current version: X.Y.Z** (date)' line", file=sys.stderr)
        return 1
    major, minor, patch = (int(match.group(i)) for i in (1, 2, 3))
    site = f"{major}.{minor}.{patch + 1}"
    date = args.date or _today()
    text = text[: match.start()] + f"**Current version: {site}** ({date})" + text[match.end():]
    block = (
        f"## {site} — {date}\n\n### Changed\n"
        f"- The homepage \"Novidades\" card and changelog dialog now show General Bots Lite "
        f"{args.version} (`changelog/gblite.json`, added from `release-notes/gblite/{args.version}.json` "
        f"in generalbots/generalbots when that version was published).\n\n---\n\n"
    )
    first = text.find("\n## ")
    if first < 0:
        print(f"{args.version_md}: no version entry to insert before", file=sys.stderr)
        return 1
    text = text[: first + 1] + block + text[first + 1:]
    with open(args.version_md, "w", encoding="utf-8", newline="") as f:
        f.write(text)
    print(site)
    return 0


def _markdown(entry, lang):
    out = [f"### {entry['headline'][lang]}", "", entry["intro"][lang], ""]
    for sec in entry["sections"]:
        out += [f"#### {sec['title'][lang]}", ""]
        for group in sec["groups"]:
            if "title" in group:
                out += [f"**{group['title'][lang]}**", ""]
            for item in group["items"]:
                lead = f"**{item['b'][lang]}** " if "b" in item else ""
                out.append(f"- {lead}{item['t'][lang]}")
            out.append("")
    return "\n".join(out)


def cmd_markdown(args):
    entry = _load(args.file)
    if check_entry(entry):
        print(f"{args.file}: not valid, run 'check' for details", file=sys.stderr)
        return 1
    langs = [l for l in args.langs.split(",") if l]
    blocks = [_markdown(entry, lang) for lang in langs]
    sys.stdout.write("\n---\n\n".join(blocks))
    return 0


def cmd_pr_body(args):
    entry = _load(args.file)
    if check_entry(entry):
        print(f"{args.file}: not valid, run 'check' for details", file=sys.stderr)
        return 1
    v = entry["version"]
    lines = [
        f"Adds General Bots Lite {v} to `changelog/gblite.json`, so the homepage \"Novidades\" card "
        f"and the changelog dialog show it in all ten languages. Merging deploys the site.",
        "",
        f"- Card: **{entry['title']['pt']}** / **{entry['title']['en']}**",
        f"- Dialog: {entry['headline']['pt']} / {entry['headline']['en']}",
        "- Sections:",
    ]
    for sec in entry["sections"]:
        n = sum(len(g["items"]) for g in sec["groups"])
        lines.append(f"  - {sec['title']['pt']} / {sec['title']['en']}: {n} item(s)")
    lines += [
        "- `VERSION.md`: patch bump with an entry for this change.",
        "",
        f"Source: `release-notes/gblite/{v}.json` in generalbots/generalbots.",
    ]
    if args.release_url:
        lines.append(f"Release: {args.release_url}")
    lines += [
        "",
        "Not changed here: the other version labels on the page (hero badge, footer, download card). "
        "Check them before merging if they should move to this version.",
    ]
    sys.stdout.write("\n".join(lines) + "\n")
    return 0


def main(argv=None):
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = parser.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("check")
    p.add_argument("file")
    p.add_argument("--version")
    p.set_defaults(func=cmd_check)
    p = sub.add_parser("insert")
    p.add_argument("file")
    p.add_argument("changelog")
    p.add_argument("--date")
    p.set_defaults(func=cmd_insert)
    p = sub.add_parser("site-version")
    p.add_argument("version_md")
    p.add_argument("version")
    p.add_argument("--date")
    p.set_defaults(func=cmd_site_version)
    p = sub.add_parser("markdown")
    p.add_argument("file")
    p.add_argument("--langs", default="pt,en")
    p.set_defaults(func=cmd_markdown)
    p = sub.add_parser("pr-body")
    p.add_argument("file")
    p.add_argument("--release-url")
    p.set_defaults(func=cmd_pr_body)
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())

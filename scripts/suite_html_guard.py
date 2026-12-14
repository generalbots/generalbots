#!/usr/bin/env python3
"""#3619 — structural guard for the suite HTML.

The suite ships many standalone fragments and partials that are fetched at
runtime, so a broken tag or a dangling htmx selector only shows up when a user
opens that app. This guard makes those corruptions a CI failure:

* a ``<script>`` opened and closed immediately while JavaScript text follows
  (the ``<script></script>function ...`` artifact);
* duplicate ``id`` values inside one file;
* ``hx-target`` / ``hx-include`` / ``hx-indicator`` with a simple ``#id``
  selector that is defined neither in the file nor in a sibling partial (or the
  parent page a partial belongs to) of the same app directory;
* block elements (``div``, ``table``, ...) directly inside ``<head>``;
* an empty structural element immediately followed by text and then a stray
  closing tag (``<h1></h1>Title</h1>``);
* a stray closing tag for a structural element (``</th></th>``);
* a closing tag that silently drops an open non-optional element
  (``<g>...</svg>``).

It is intentionally dependency-free: only the standard library, no network,
no database. Exit code 1 prints ``path:line: message``.
"""

from __future__ import annotations

import sys
import re
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "botui" / "ui"
SCAN_ROOTS = (
    UI,
    ROOT / "botapp" / "ui",
    ROOT / "bottemplates" / "sites",
)
VOID = {
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link",
    "meta", "param", "source", "track", "wbr",
}
OPTIONAL_END = {"li", "p", "tr", "td", "th", "option", "thead", "tbody", "tfoot"}
HEAD_BLOCK = {"div", "table", "section", "article", "main", "ul", "ol", "form", "aside", "header", "footer"}
SELECTOR_ATTRS = ("hx-target", "hx-include", "hx-indicator")
SIMPLE_ID = re.compile(r"^#([A-Za-z0-9_:.\-]+)$")
PREMATURE_SCRIPT = re.compile(r"<script(?:\s[^>]*)?>\s*</script>\s*(?=[^\s<])", re.I)
# Structural tags that are never legitimately closed by an including partial.
STRUCTURAL_CLOSE = {"h1", "h2", "h3", "h4", "h5", "h6", "label", "th", "td", "caption", "legend"}
EMPTY_THEN_TEXT = re.compile(
    r"<(h[1-6]|label|th|td|caption|legend)\b[^>]*>\s*</\1>\s*[^<\s]", re.I
)

# Current violations that predate the guard. The file is a ratchet: it may
# only shrink. Regenerate deliberately with --update-baseline after fixing a
# finding; never add a new entry for new code.
BASELINE_FILE = ROOT / "scripts" / "suite_html_baseline.txt"


def load_baseline() -> set[str]:
    if not BASELINE_FILE.exists():
        return set()
    return {
        line.strip()
        for line in BASELINE_FILE.read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.startswith("#")
    }


class Scan(HTMLParser):
    def __init__(self, path: Path):
        super().__init__(convert_charrefs=True)
        self.path = path
        self.stack: list[tuple[str, int]] = []
        self.in_head = False
        self.ids: dict[str, int] = {}
        self.refs: list[tuple[str, str, int]] = []
        self.dupes: list[tuple[str, int]] = []
        self.head_blocks: list[tuple[str, int]] = []
        self.unclosed: list[tuple[str, int]] = []
        self.strays: list[tuple[str, int]] = []
        self.discarded: list[tuple[str, int, list[tuple[str, int]]]] = []

    def handle_starttag(self, tag: str, attrs):
        line = self.getpos()[0]
        tag = tag.lower()
        values = {k.lower(): (v or "") for k, v in attrs}
        if "id" in values and values["id"]:
            if values["id"] in self.ids:
                self.dupes.append((values["id"], line))
            else:
                self.ids[values["id"]] = line
        for attr in SELECTOR_ATTRS:
            match = SIMPLE_ID.match(values.get(attr, "").strip())
            if match:
                self.refs.append((attr, match.group(1), line))
        if tag == "head":
            self.in_head = True
        elif self.in_head and tag in HEAD_BLOCK:
            self.head_blocks.append((tag, line))
        if tag in VOID:
            return
        # A new optional-end element implicitly closes a previous one.
        if self.stack and tag in OPTIONAL_END and self.stack[-1][0] == tag:
            self.stack.pop()
        self.stack.append((tag, line))

    def handle_startendtag(self, tag: str, attrs):
        self.handle_starttag(tag, attrs)
        if tag.lower() not in VOID:
            self.handle_endtag(tag)

    def handle_endtag(self, tag: str):
        tag = tag.lower()
        if tag == "head":
            self.in_head = False
        if tag in VOID:
            return
        for index in range(len(self.stack) - 1, -1, -1):
            if self.stack[index][0] == tag:
                dropped = [
                    item for item in self.stack[index + 1:]
                    if item[0] not in OPTIONAL_END
                ]
                if dropped:
                    self.discarded.append((tag, self.getpos()[0], dropped))
                del self.stack[index:]
                return
        # A stray close of a structural tag is corruption; container tags may
        # legitimately be opened by the page that includes this fragment.
        if tag in STRUCTURAL_CLOSE:
            self.strays.append((tag, self.getpos()[0]))

    def finish(self):
        for tag, line in self.stack:
            if tag not in OPTIONAL_END:
                self.unclosed.append((tag, line))


def sibling_ids(path: Path) -> set[str]:
    """Ids visible to ``path``: its partial directory, plus the parent page
    directory when the file is a partial of an app."""
    directories = [path.parent]
    if path.parent.name in {"partials", "modules"}:
        directories.append(path.parent.parent)
    ids: set[str] = set()
    for directory in directories:
        for candidate in directory.rglob("*.html"):
            try:
                text = candidate.read_text(encoding="utf-8")
            except OSError:
                continue
            ids.update(re.findall(r'\bid\s*=\s*["\']([^"\']+)["\']', text))
    return ids


def check_file(path: Path) -> list[str]:
    text = path.read_text(encoding="utf-8", errors="replace")
    errors: list[str] = []
    for match in PREMATURE_SCRIPT.finditer(text):
        line = text.count("\n", 0, match.start()) + 1
        errors.append(f"{path.relative_to(ROOT)}:{line}: script closes before its JavaScript")
    for match in EMPTY_THEN_TEXT.finditer(text):
        line = text.count("\n", 0, match.start()) + 1
        errors.append(
            f"{path.relative_to(ROOT)}:{line}: empty <{match.group(1).lower()}> "
            "immediately followed by text"
        )
    scan = Scan(path)
    try:
        scan.feed(text)
        scan.close()
    except Exception as exc:  # malformed markup
        errors.append(f"{path.relative_to(ROOT)}: parser error: {exc}")
        return errors
    scan.finish()
    for tag, line in scan.dupes:
        errors.append(f"{path.relative_to(ROOT)}:{line}: duplicate id '{tag}'")
    for tag, line in scan.head_blocks:
        errors.append(f"{path.relative_to(ROOT)}:{line}: block element <{tag}> inside <head>")
    for tag, line in scan.unclosed:
        errors.append(f"{path.relative_to(ROOT)}:{line}: unclosed <{tag}>")
    for tag, line in scan.strays:
        errors.append(f"{path.relative_to(ROOT)}:{line}: stray closing </{tag}>")
    for tag, line, dropped in scan.discarded:
        names = ", ".join(f"<{name}> at line {at}" for name, at in dropped)
        errors.append(
            f"{path.relative_to(ROOT)}:{line}: </{tag}> closes {names} without "
            f"its own closing tag"
        )
    local = set(scan.ids)
    if scan.refs:
        siblings = sibling_ids(path)
        for attr, ident, line in scan.refs:
            if ident not in local and ident not in siblings:
                errors.append(
                    f"{path.relative_to(ROOT)}:{line}: {attr}='#{ident}' is not defined "
                    "in this file or a sibling partial"
                )
    return errors


def main() -> int:
    files: list[Path] = []
    for root in SCAN_ROOTS:
        if root.is_dir():
            files.extend(sorted(root.rglob("*.html")))
    files = sorted(set(files))
    current: list[str] = []
    for path in files:
        current.extend(check_file(path))
    if "--update-baseline" in sys.argv:
        header = "# #3619 ratchet: existing suite HTML findings. This file may only shrink."
        entries = "\n".join(sorted(current))
        BASELINE_FILE.write_text(
            header + ("\n" + entries if entries else "") + "\n",
            encoding="utf-8",
        )
        print(f"suite HTML baseline updated: {len(current)} finding(s)")
        return 0
    baseline = load_baseline()
    errors = [error for error in current if error not in baseline]
    if errors:
        print(f"suite HTML guard failed ({len(errors)} error(s)):")
        for error in errors[:200]:
            print(f"  - {error}")
        if len(errors) > 200:
            print(f"  ... {len(errors) - 200} more")
        return 1
    print(
        f"suite HTML guard: {len(files)} files clean "
        f"({len(current)} baseline finding(s) tracked)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())

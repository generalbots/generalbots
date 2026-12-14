#!/usr/bin/env python3
"""#3696 — fail when one suite HTML loads the same first-party script twice.

Duplicate loads are wasted requests and a second initializer path; the
entity-chat helper self-guards, but the page should still name it once.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path("botui/ui/suite")
SRC = re.compile(r"<script[^>]+src=[\"']([^\"']+)[\"']", re.IGNORECASE)


def main() -> int:
    duplicates = 0
    for page in sorted(ROOT.rglob("*.html")):
        try:
            text = page.read_text(errors="ignore")
        except OSError:
            continue
        seen = {}
        for raw in SRC.findall(text):
            if raw.startswith(("http://", "https://", "//")):
                continue
            path = raw.split("?")[0]
            seen.setdefault(path, []).append(raw)
        for path, tags in seen.items():
            if len(tags) > 1:
                duplicates += 1
                print(f"{page}: {path} loaded {len(tags)} times")
    print(f"duplicate first-party scripts: {duplicates}")
    return 1 if duplicates else 0


if __name__ == "__main__":
    sys.exit(main())

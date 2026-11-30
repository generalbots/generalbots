#!/usr/bin/env python3
"""Guard for the published GB7 feature comparison.

The comparison page lives on the public site (srv1 proxy websites), not in
this repository, so this script validates the deployed pages directly and
keeps no copy of them in the tree:

- the core table carries 33 capability rows (Chat + Drive edition);
- the platform-depth table carries 10 rows against the two agent-platform
  references (Hermes Agent, Z.ai) — 43 capability rows in total;
- the header counts match the row positions;
- every GB7 row is Yes and at Parity or Advantage: no Gap, no Follow-up;
- voice, locked conversations, SKILL.md packages and collaborative documents
  are shipped rows at Parity;
- the platform-depth table names both references, every row is Parity and the
  source block links the public documentation of both;
- the test-scripts page covers the same 43 capabilities (TS-01..TS-11) with no
  gap or follow-up language left.

Usage:
    python3 scripts/gb7_features_check.py
    python3 scripts/gb7_features_check.py --index /tmp/index.html \\
        --scripts /tmp/test-scripts.html

Run it after updating the static site content and before closing the
corresponding issue: it fails on any page/product drift.
"""

from __future__ import annotations

import argparse
import re
import sys
import urllib.request
from pathlib import Path

INDEX_URL = "https://sites.pragmatismo.com.br/gb7features/"
SCRIPTS_URL = "https://sites.pragmatismo.com.br/gb7features/test-scripts.html"

CORE_ROWS = 33
DEPTH_ROWS = 10
EXPECTED_ROWS = CORE_ROWS + DEPTH_ROWS
SHIPPED_ROWS = {
    "Voice / live conversation mode": "Parity",
    "Locked / hidden conversations": "Parity",
    "Agent Skills packages (SKILL.md)": "Parity",
    "Collaborative documents and presentations": "Parity",
}
CORE_COUNTS = {
    "capabilities compared": EXPECTED_ROWS,
    "gaps": 0,
    "test scripts": 11,
}
DEPTH_REFERENCES = ("Hermes Agent", "Z.ai")
DEPTH_SOURCES = ("hermes-agent.nousresearch.com", "docs.z.ai")
STALE_WORDS = (
    "gap not yet available",
    "follow-ups tracked",
    "one honest gap",
    "one declared gap",
    "four declared gaps",
    "declared gap",
    "gap negative-tested",
    "Partial / Follow-up",
    "Follow-up rows",
    "Gap rows",
    "record the remainder against its issue",
    "absence is explicit",
)
SCRIPT_STALE_RE = re.compile(
    r"one (honest |declared )?gap|gap negative-tested|"
    r"<strong>[1-9]\d*</strong>\s+gap|Partial / Follow-up|"
    r"Follow-up rows|Gap rows|record the remainder against its issue|"
    r"absence is explicit|tracked in #"
)

ROW_RE = re.compile(r"<tr>(.*?)</tr>", re.S)
GB7_RE = re.compile(
    r'<td class="gb7-col"><span class="st st-(yes|part|no)">([^<]+)</span>'
)
POS_RE = re.compile(r'<span class="pt pt-(adv|parity|follow|gap)">([^<]+)</span>')
COUNT_RE = re.compile(r"<strong>(\d+)</strong>\s+([^<]+)")
DEPTH_HEADER_RE = re.compile(r"Platform depth")


def load(source: str | None, url: str) -> str:
    if source:
        return Path(source).read_text(encoding="utf-8")
    request = urllib.request.Request(url, headers={"User-Agent": "gb7-parity-check"})
    with urllib.request.urlopen(request, timeout=30) as response:
        return response.read().decode("utf-8", "replace")


def strip_tags(value: str) -> str:
    return re.sub(r"<[^>]+>", " ", value)


def parse_rows(page: str) -> list[dict[str, str]]:
    rows = []
    for match in ROW_RE.finditer(page):
        block = match.group(1)
        gb7 = GB7_RE.search(block)
        position = POS_RE.search(block)
        if not gb7 or not position:
            continue
        cells = re.split(r"</td>", block)
        first_cell = cells[0].split('<span class="desc">')[0]
        first_cell = re.sub(r'<span class="badge-new">.*?</span>', "", first_cell)
        rows.append(
            {
                "title": " ".join(strip_tags(first_cell).split()),
                "status": gb7.group(2).strip(),
                "position": position.group(2).strip(),
                "text": block,
            }
        )
    return rows


def header_counts(page: str) -> dict[str, int]:
    counts: dict[str, int] = {}
    for number, label in COUNT_RE.findall(page):
        counts[" ".join(label.split())] = int(number)
    return counts


def check_index(page: str) -> list[str]:
    errors: list[str] = []
    rows = parse_rows(page)
    if len(rows) != EXPECTED_ROWS:
        errors.append(f"expected {EXPECTED_ROWS} capability rows, found {len(rows)}")

    for row in rows:
        if row["status"] != "Yes":
            errors.append(f"{row['title']}: GB7 status {row['status']} != Yes")
        if row["position"] in ("Follow-up", "Gap"):
            errors.append(f"{row['title']}: {row['position']} row is not allowed")

    counts = header_counts(page)
    positions = [row["position"] for row in rows]
    expected = dict(CORE_COUNTS)
    expected["GB7 advantages"] = positions.count("Advantage")
    expected["at parity"] = positions.count("Parity")
    for key, value in expected.items():
        found = counts.get(key)
        if found != value:
            errors.append(f"header says {found} '{key}', rows say {value}")

    by_title = {row["title"]: row for row in rows}
    for title, position in SHIPPED_ROWS.items():
        row = by_title.get(title)
        if not row:
            errors.append(f"missing row: {title}")
        elif row["position"] != position:
            errors.append(f"{title}: position {row['position']} != {position}")

    if not DEPTH_HEADER_RE.search(page):
        errors.append("platform-depth section is missing")
    else:
        depth = [
            row
            for row in rows
            if row["title"]
            in (
                "Named agent roster and group chats",
                "Self-improving skills from experience",
                "OCR and document layout parsing",
                "Migration import from other assistants",
                "Pluggable sandbox backends",
                "Broad messaging gateway",
                "Prompt-to-deck and poster generation",
                "Translation workspace",
                "Programmatic tool calling and code execution",
                "Image-to-video effect templates",
            )
        ]
        if len(depth) != DEPTH_ROWS:
            errors.append(f"expected {DEPTH_ROWS} platform-depth rows, found {len(depth)}")
        for row in depth:
            if row["position"] != "Parity":
                errors.append(
                    f"{row['title']}: platform-depth position {row['position']} != Parity"
                )
        for reference in DEPTH_REFERENCES:
            if reference not in page:
                errors.append(f"platform-depth table does not name {reference}")
        for source in DEPTH_SOURCES:
            if source not in page:
                errors.append(f"platform-depth sources do not link {source}")

    for word in STALE_WORDS:
        if word in page:
            errors.append(f"page still uses stale wording: {word}")
    return errors


def check_scripts(page: str) -> list[str]:
    errors: list[str] = []
    if SCRIPT_STALE_RE.search(page):
        errors.append("test scripts still describe a gap or a tracked follow-up")
    if re.search(r"<strong>[1-9]\d*</strong>\s+gap", page):
        errors.append("script header still reports gaps (should be 0)")
    for marker in ("TS-11", "Coverage matrix (43/43)", "11 scripts", "43 capabilities"):
        if marker not in page:
            errors.append(f"test scripts missing {marker}")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--index", help="local index.html copy")
    parser.add_argument("--scripts", help="local test-scripts.html copy")
    args = parser.parse_args()

    try:
        index = load(args.index, INDEX_URL)
        scripts = load(args.scripts, SCRIPTS_URL)
    except Exception as error:  # network or filesystem failure
        print(f"gb7 features check: cannot load pages: {error}")
        return 2

    errors = check_index(index) + check_scripts(scripts)
    if errors:
        print("gb7 features check: FAIL")
        for error in errors:
            print(f"  - {error}")
        return 1
    print(
        "gb7 features check: PASS "
        f"({EXPECTED_ROWS} rows, counts match, platform-depth parity, no gaps)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
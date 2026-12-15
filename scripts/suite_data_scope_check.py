#!/usr/bin/env python3
"""Check the source inventory against the built-in suite registry (#3664)."""

import os
import sys

from product_profile_check import ROOT, registry_ids


INVENTORY = "security/assurance/suite-data-scope.md"
SECTION = "## Registry inventory"
HEADER = "| App ID | Resource and operations | Owner scope | Source files | Observed behavior or gap |"
SEPARATOR = "| --- | --- | --- | --- | --- |"
SCOPES = {"user", "bot", "branch", "organization", "shared catalog", "local", "unclassified"}


def main() -> int:
    try:
        lines = (ROOT / INVENTORY).read_text(encoding="utf-8").splitlines()
        section = lines.index(SECTION)
        end = next(
            (number for number in range(section + 1, len(lines)) if lines[number].startswith("## ")),
            len(lines),
        )
        header = lines.index(HEADER, section + 1, end)
        if header + 1 >= end or lines[header + 1] != SEPARATOR:
            raise ValueError("missing inventory table separator")
    except (OSError, ValueError) as error:
        print(f"{INVENTORY}: cannot read inventory table ({error})", file=sys.stderr)
        return 1

    apps = registry_ids()
    seen = set()
    inventoried = set()
    gaps = []
    errors = []
    table_interrupted = False
    for number, line in enumerate(lines[header + 2:end], start=header + 3):
        if not line.strip():
            table_interrupted = True
            continue
        location = f"{INVENTORY}:{number}"
        if table_interrupted:
            errors.append(f"{location}: inventory rows must form one contiguous table")
            table_interrupted = False
        fields = [field.strip() for field in line.strip().split("|")]
        if len(fields) != 7 or fields[0] or fields[-1] or not all(fields[1:-1]):
            errors.append(f"{location}: expected five nonempty table cells")
            continue
        app, resource, scope, evidence, _ = fields[1:-1]
        if app not in apps:
            errors.append(f"{location}: unknown registry app {app}")
        if (app, resource) in seen:
            errors.append(f"{location}: duplicate resource {app} / {resource}")
        seen.add((app, resource))
        if scope not in SCOPES:
            errors.append(f"{location}: invalid owner scope {scope!r}")
        elif scope == "unclassified":
            gaps.append((number, f"Unclassified data scope: {app} / {resource}"))
        for source in evidence.split(", "):
            path = (ROOT / source.strip("`")).resolve()
            if not path.is_relative_to(ROOT.resolve()) or not path.is_file():
                errors.append(f"{location}: invalid source file {source}")
        inventoried.add(app)

    for app in sorted(apps - inventoried):
        errors.append(f"{INVENTORY}: registry app {app} has no data scope entry")
    if not apps:
        errors.append("suite registry is empty")
    for number, gap in gaps:
        if os.environ.get("GITHUB_ACTIONS") == "true":
            escaped_gap = gap.replace("%", "%25")
            print(f"::warning file={INVENTORY},line={number}::{escaped_gap}")
        else:
            print(f"{INVENTORY}:{number}: {gap}")
    for error in errors:
        print(error, file=sys.stderr)
    if errors:
        return 1
    print(f"Suite data scope: {len(apps)} apps inventoried, {len(gaps)} unclassified resource groups")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

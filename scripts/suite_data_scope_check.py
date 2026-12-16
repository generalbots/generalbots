#!/usr/bin/env python3
"""Check the source inventory against the built-in suite registry (#3664).

The inventory classifies every registered suite resource as user, bot, branch,
organization, shared catalog or local. A classification is only useful when
the cited source really carries the matching scope, so this guard also checks
that each non-local row cites a file whose text names the declared boundary
token. Unclassified rows are reported at their inventory line (a warning
annotation under GitHub Actions) and do not fail the build: they are the work
queue the issue tracks.

Usage:
    python3 scripts/suite_data_scope_check.py
    python3 scripts/suite_data_scope_check.py --self-test
"""

import os
import sys

from product_profile_check import ROOT, registry_ids


INVENTORY = "security/assurance/suite-data-scope.md"
SECTION = "## Registry inventory"
HEADER = "| App ID | Resource and operations | Owner scope | Source files | Observed behavior or gap |"
SEPARATOR = "| --- | --- | --- | --- | --- |"
SCOPES = {"user", "bot", "branch", "organization", "shared catalog", "local", "unclassified"}

# A row is expected to cite a source that names the boundary it claims. Local
# rows are browser storage and need no server token; unclassified rows have not
# made a claim yet.
SCOPE_EVIDENCE = {
    "user": ("owner", "user_id", "user"),
    "bot": ("bot",),
    "branch": ("branch",),
    "organization": ("org",),
    "shared catalog": ("catalog", "public", "nil", "shared", "template"),
}


def split_row(line):
    fields = [field.strip() for field in line.strip().split("|")]
    if len(fields) != 7 or fields[0] or fields[-1] or not all(fields[1:-1]):
        return None
    return fields[1:-1]


def source_text(root, source):
    path = (root / source.strip("`")).resolve()
    try:
        inside = path.is_relative_to(root.resolve())
    except ValueError:
        return None
    if not inside or not path.is_file():
        return None
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None


def audit(rows, apps, read_source):
    """Audit numbered rows against the registry and source evidence.

    ``rows`` is a sequence of ``(line_number, text)``; ``read_source`` returns
    the source text or ``None``. Returns ``(errors, gaps)`` where each gap is
    ``(line_number, message)``.
    """
    apps = set(apps)
    seen = set()
    inventoried = set()
    gaps = []
    errors = []
    for number, line in rows:
        location = f"{INVENTORY}:{number}"
        fields = split_row(line)
        if fields is None:
            errors.append(f"{location}: expected five nonempty table cells")
            continue
        app, resource, scope, evidence, _ = fields
        if app not in apps:
            errors.append(f"{location}: unknown registry app {app}")
        if (app, resource) in seen:
            errors.append(f"{location}: duplicate resource {app} / {resource}")
        seen.add((app, resource))
        inventoried.add(app)
        if scope not in SCOPES:
            errors.append(f"{location}: invalid owner scope {scope!r}")
            continue
        if scope == "unclassified":
            gaps.append((number, f"Unclassified data scope: {app} / {resource}"))
            continue
        sources = [cell.strip().strip("`") for cell in evidence.split(",")]
        texts = []
        for source in sources:
            text = read_source(source)
            if text is None:
                errors.append(f"{location}: invalid source file {source}")
            else:
                texts.append(text.lower())
        tokens = SCOPE_EVIDENCE.get(scope, ())
        if tokens and not any(token in text for text in texts for token in tokens):
            errors.append(
                f"{location}: {scope} classification has no source naming "
                f"{'/'.join(tokens)}"
            )

    for app in sorted(apps - inventoried):
        errors.append(f"{INVENTORY}: registry app {app} has no data scope entry")
    if not apps:
        errors.append("suite registry is empty")
    return errors, gaps


def run_self_test():
    """Prove the gate fails closed on each classification mistake."""
    apps = {"about", "banking", "docs"}
    sources = {
        "suite/docs.html": "<html>docs</html>",
        "suite/banking.html": "<html>banking</html>",
        "rust/docs_user.rs": "// verified owner, user_id from the session",
        "rust/banking_branch.rs": "WHERE banking_accounts.branch_id = $1",
        "rust/banking_plain.rs": "SELECT * FROM banking_accounts",
    }
    good = [
        "| about | Product metadata | unclassified | `suite/docs.html` | Needs an owner decision. |",
        "| banking | Accounts | branch | `rust/banking_branch.rs` | Queries filter by branch. |",
        "| docs | Documents | user | `rust/docs_user.rs` | Verified owner prefix. |",
    ]
    cases = [
        ("valid inventory", good, []),
        ("invalid scope",
         ["| banking | Accounts | planet | `rust/banking_branch.rs` | x |"],
         ["invalid owner scope"]),
        ("unknown app",
         ["| nowhere | Accounts | branch | `rust/banking_branch.rs` | x |"],
         ["unknown registry app"]),
        ("duplicate resource", [good[1], good[1]], ["duplicate resource"]),
        ("missing app entry", [good[1]], ["docs has no data scope entry"]),
        ("missing source",
         ["| banking | Accounts | branch | `rust/absent.rs` | x |"],
         ["invalid source file"]),
        ("evidence mismatch",
         ["| banking | Accounts | branch | `rust/banking_plain.rs` | x |"],
         ["no source naming branch"]),
        ("malformed row", ["| banking | Accounts | branch |"],
         ["expected five nonempty table cells"]),
    ]
    failures = []
    for name, rows, expected in cases:
        numbered = [(index + 2, line) for index, line in enumerate(rows)]
        errors, gaps = audit(numbered, apps, lambda source: sources.get(source))
        joined = "\n".join(errors)
        if name == "valid inventory":
            if errors:
                failures.append(f"valid inventory was rejected: {joined}")
            if len(gaps) != 1 or "about" not in gaps[0][1]:
                failures.append("unclassified row was not reported as a gap")
            continue
        for marker in expected:
            if marker not in joined:
                failures.append(f"{name}: expected {marker!r} in {joined!r}")
    for failure in failures:
        print(f"self-test: {failure}", file=sys.stderr)
    return 1 if failures else 0


def main() -> int:
    if "--self-test" in sys.argv:
        return run_self_test()
    if run_self_test():
        return 1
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

    rows = []
    errors = []
    table_interrupted = False
    for number, line in enumerate(lines[header + 2:end], start=header + 3):
        if not line.strip():
            table_interrupted = True
            continue
        if table_interrupted:
            errors.append(f"{INVENTORY}:{number}: inventory rows must form one contiguous table")
            table_interrupted = False
        rows.append((number, line))

    apps = registry_ids()
    audited, gaps = audit(rows, apps, lambda source: source_text(ROOT, source))
    errors.extend(audited)
    for number, gap in gaps:
        if os.environ.get("GITHUB_ACTIONS") == "true":
            print(f"::warning file={INVENTORY},line={number}::{gap.replace('%', '%25')}")
        else:
            print(f"{INVENTORY}:{number}: {gap}")
    for error in errors:
        print(error, file=sys.stderr)
    if errors:
        return 1
    counts = {scope: 0 for scope in SCOPES}
    for _, line in rows:
        fields = split_row(line)
        if fields is not None:
            counts[fields[2]] = counts.get(fields[2], 0) + 1
    summary = ", ".join(
        f"{scope} {counts[scope]}" for scope in sorted(counts) if counts[scope]
    )
    print(
        f"Suite data scope: {len(apps)} apps inventoried, "
        f"{len(gaps)} unclassified resource groups ({summary})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

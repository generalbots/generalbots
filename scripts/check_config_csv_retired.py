#!/usr/bin/env python3
"""Fail when `config.csv` becomes a configuration source again (#3240).

The file is retired (epic #3233): the Drive monitor imports it once per bot and
then ignores it. Four rules keep it retired, and each one fails CI instead of
relying on a reviewer noticing:

1. READ — a tracked Rust file may name `config.csv` in code only inside the
   importer (`botdrive/src/drive_monitor/types/config_import/`) or in a file on
   ``NO_READ`` with the reason it does not read it. A reader that still has to
   go lives in ``PENDING_READERS``; that list may only shrink.
2. ENTRY POINT — `sync_bot_config`, the live re-reading entry point the shim
   replaced, may not come back.
3. DOCS TO TABLE — every key the BotBook advertises has an owner row, so no
   page tells an operator to set a key nothing imports.
4. TABLE TO DOCS — every owner row is advertised, so no setting hides from the
   operator.

Usage, from the repository root::

    python3 scripts/check_config_csv_retired.py
    python3 scripts/check_config_csv_retired.py --self-test

The owner table is the authority; this script reads it as data
(``mapping_rows.rs``) so the check needs no build.
"""

from __future__ import annotations

import re
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

TABLE = "botserver/crates/botdrive/src/drive_monitor/types/config_import/mapping_rows.rs"
IMPORTER_DIR = "botserver/crates/botdrive/src/drive_monitor/types/config_import/"
DOC_BEGIN = "<!-- config-keys:begin -->"
DOC_END = "<!-- config-keys:end -->"

#: One row of the owner table: the helper name's first argument is the key.
ROW = re.compile(r'\b(?:set|cred|conn|file|record|stack)\(\s*"([^"]+)"')
#: A row of the BotBook table: `| `key` | owner | ... |`.
DOC_ROW = re.compile(r"^\|\s*`([^`]+)`\s*\|")
#: A string literal that carries the retired file name, in any spelling.
LITERAL = re.compile(r'"[^"]*config\.csv[^"]*"', re.IGNORECASE)
#: Tokens that turn a literal into a path, a read or a write.
READ_HINTS = (
    "join(",
    "PathBuf",
    "read_to_string",
    "fs::",
    ".exists(",
    "ends_with(",
    "contains(",
    "eq_ignore_ascii_case(",
    "put_object",
    "format!",
    "open(",
)

#: The entry point the shim replaced.
ENTRY_POINT = "sync_bot_config("
#: The file that asserts the entry point is absent, so it must spell it.
ENTRY_POINT_EXEMPT = IMPORTER_DIR + "guard_tests.rs"

#: Files that may name the retired file without reading it, with the reason.
NO_READ: dict[str, str] = {
    "botserver/crates/botdrive/src/drive_monitor/types/classify_file.rs":
        "classifies the object as `config` so the importer can find it",
    "botserver/crates/botdrive/src/drive_handlers/move_file.rs":
        "bot creation still seeds a header; dropping the seed is a follow-up",
    "botserver/src/main_module/routes/bot_tree/slugify_bot_name.rs":
        "bot creation still seeds an empty header; dropping the seed is a follow-up",
    "botserver/src/main_module/git_bot_monitor/bot_config.rs":
        "refuses to commit the file into the bot repository (#3240)",
    "botserver/crates/botattendance/src/prompt_tests.rs":
        "test fixture: a legacy file on disk proves the prompt ignores it",
    "botserver/crates/botcompliance/src/code_scanner/tests.rs":
        "test fixture: a legacy file on disk proves the scanner reads it",
}

#: Readers that still have to be migrated. Shrink only.
PENDING_READERS: dict[str, str] = {
    "botserver/crates/botbasic_comms/src/keywords/transfer_to_human/is_crm_enabled.rs":
        "reads crm-enabled/transfer from the CSV; move it to Settings > Agent",
    "botserver/crates/botattendance/src/queue_csv.rs":
        "reads the same toggle for attendants; same migration",
    "botserver/crates/botcompliance/src/code_scanner/build_patterns.rs":
        "the scanner audits a legacy file for a Vault address; audit the settings store instead",
}


def read(root: Path, relative: str) -> str:
    """File contents, or an empty string when the path is gone.

    `git ls-files` lists the index: a file deleted in the working tree but not
    yet staged still appears, and it has no source to scan.
    """
    try:
        return (root / relative).read_text(encoding="utf-8", errors="replace")
    except FileNotFoundError:
        return ""


def tracked(pattern: str) -> list[str]:
    """Tracked paths matching `pattern`, relative to the repository root."""
    result = subprocess.run(
        ["git", "ls-files", pattern],
        cwd=REPO_ROOT,
        check=True,
        capture_output=True,
        text=True,
    )
    return [line for line in result.stdout.splitlines() if line]


def table_keys(text: str) -> list[str]:
    return ROW.findall(text)


def doc_block(text: str) -> list[str] | None:
    """Keys of the marker-delimited table, or None when the page has none."""
    begin = text.find(DOC_BEGIN)
    end = text.find(DOC_END)
    if begin < 0 or end < begin:
        return None
    keys = []
    for line in text[begin + len(DOC_BEGIN):end].splitlines():
        match = DOC_ROW.match(line.strip())
        if match:
            keys.append(match.group(1).strip())
    return keys


def read_sites(root: Path, rust_files: list[str]) -> list[tuple[str, int]]:
    """Code lines that build a path, read or write the retired file."""
    sites = []
    for relative in rust_files:
        for number, line in enumerate(read(root, relative).splitlines(), 1):
            code = line.split("//", 1)[0]
            if not LITERAL.search(code):
                continue
            if any(hint in code for hint in READ_HINTS):
                sites.append((relative, number))
    return sites


def check_reads(root: Path, rust_files: list[str]) -> tuple[list[str], list[str]]:
    """Rule 1. Returns (findings, stale allowlist rows)."""
    findings = []
    seen = set()
    for relative, number in read_sites(root, rust_files):
        if relative.startswith(IMPORTER_DIR):
            continue
        if relative in NO_READ or relative in PENDING_READERS:
            seen.add(relative)
            continue
        findings.append(
            f"{relative}:{number}: reads config.csv — the file is retired, import "
            f"once in {IMPORTER_DIR} or add the path to NO_READ with the reason "
            "it does not read the file (#3240)"
        )
    stale = [row for row in list(NO_READ) + list(PENDING_READERS) if row not in seen]
    return findings, stale


def check_entry_point(root: Path, rust_files: list[str]) -> list[str]:
    """Rule 2: the live re-reading entry point stays deleted."""
    findings = []
    for relative in rust_files:
        if relative == ENTRY_POINT_EXEMPT:
            continue
        text = read(root, relative)
        if ENTRY_POINT not in text:
            continue
        findings.append(
            f"{relative}: defines or calls {ENTRY_POINT.strip('(')} — the one-shot "
            "importer replaced it (#3240)"
        )
    return findings


def check_ownership(root: Path, docs: list[str], table_text: str | None = None) -> list[str]:
    """Rules 3 and 4: the owner table and the BotBook advertise the same keys."""
    findings = []
    owners = table_keys(table_text if table_text is not None else read(root, TABLE))
    if not owners:
        return [f"{TABLE}: no key rows found; the table moved and this guard can no longer read it"]

    blocks = []
    for relative in docs:
        keys = doc_block(read(root, relative))
        if keys is not None:
            blocks.append((relative, keys))

    if len(blocks) != 1:
        return [
            f"exactly one BotBook page must carry the {DOC_BEGIN} table, found "
            f"{len(blocks)}: {[path for path, _ in blocks]}"
        ]
    page, advertised = blocks[0]
    known = set(owners)
    for key in owners:
        if key not in advertised:
            findings.append(
                f"{page}: the owner table has '{key}' but the page never advertises "
                "it — an operator cannot find where to set it (#3240)"
            )
    for key in advertised:
        if key not in known:
            findings.append(
                f"{page}: advertises '{key}' with no owner row in {TABLE} — add the "
                "owner or delete the key (#3240)"
            )
    return findings


def run(root: Path) -> int:
    findings: list[str] = []
    rust_files = tracked("*.rs")
    read_findings, stale = check_reads(root, rust_files)
    findings += read_findings
    findings += check_entry_point(root, rust_files)
    findings += check_ownership(root, tracked("botbook/src/*.md"))

    if findings:
        for finding in findings:
            print(finding)
        print(f"check_config_csv_retired: FAIL — {len(findings)} violation(s)")
        return 1

    for row in stale:
        print(
            f"check_config_csv_retired: note — {row} is listed but no longer names "
            "the file; delete the row so the lists keep their meaning",
            file=sys.stderr,
        )
    owners = table_keys(read(root, TABLE))
    print(
        f"check_config_csv_retired: OK — {len(rust_files)} Rust file(s) scanned, "
        f"{len(owners)} key(s) owned, {len(PENDING_READERS)} reader(s) pending"
    )
    return 0


def write(root: Path, relative: str, body: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(body, encoding="utf-8")


TABLE_FIXTURE = (
    'const fn set(key: &\'static str, surface: Surface, note: &\'static str) -> KeyMapping {}\n'
    'pub const KEY_ROWS: [KeyMapping; 2] = [\n'
    '    set("llm-model", Surface::Model, "the model picker owns it"),\n'
    '    set("history-limit", Surface::Knowledge, "the knowledge screen owns it"),\n'
    "];\n"
)


def self_test() -> int:
    """Prove each rule reports its defect instead of passing silently."""
    failures = []

    def expect(label: str, findings: list[str], needle: str) -> None:
        if not any(needle in finding for finding in findings):
            failures.append(f"{label}: expected a finding mentioning {needle!r}, got {findings}")

    with tempfile.TemporaryDirectory(prefix="config-csv-retired-") as tmp:
        root = Path(tmp)

        # Rule 1 — a new reader fails, an allowlisted path does not.
        write(root, "crates/foo/src/reader.rs", 'p.join("config.csv");\n')
        write(
            root,
            "botserver/crates/botdrive/src/drive_monitor/types/classify_file.rs",
            'lower.ends_with("config.csv");\n',
        )
        write(root, "crates/foo/src/prose.rs", 'let note = "config.csv is retired";\n')
        findings, _ = check_reads(
            root,
            [
                "crates/foo/src/reader.rs",
                "botserver/crates/botdrive/src/drive_monitor/types/classify_file.rs",
                "crates/foo/src/prose.rs",
            ],
        )
        expect("rule 1 (new reader)", findings, "crates/foo/src/reader.rs:1")

        # Rule 2 — the retired entry point fails.
        write(root, "crates/foo/src/sync.rs", "pub fn sync_bot_config() {}\n")
        expect(
            "rule 2 (entry point)",
            check_entry_point(root, ["crates/foo/src/sync.rs"]),
            "sync_bot_config",
        )

        # Rule 4 — an owner row the page never advertises fails.
        page = "botbook/src/10-configuration-deployment/config-csv.md"
        write(
            root,
            page,
            f"{DOC_BEGIN}\n| `llm-model` | Settings > Model | yes | x |\n{DOC_END}\n",
        )
        expect(
            "rule 4 (hidden owner)",
            check_ownership(root, [page], TABLE_FIXTURE),
            "history-limit",
        )

        # Rule 3 — a key the page advertises with no owner fails.
        write(
            root,
            page,
            f"{DOC_BEGIN}\n| `llm-model` | Settings > Model | yes | x |\n"
            f"| `history-limit` | Settings > Knowledge | yes | x |\n"
            f"| `gone-key` | Settings > Model | yes | x |\n{DOC_END}\n",
        )
        expect(
            "rule 3 (unowned key)",
            check_ownership(root, [page], TABLE_FIXTURE),
            "gone-key",
        )

        # A consistent table and page pass.
        write(
            root,
            page,
            f"{DOC_BEGIN}\n| `llm-model` | Settings > Model | yes | x |\n"
            f"| `history-limit` | Settings > Knowledge | yes | x |\n{DOC_END}\n",
        )
        if check_ownership(root, [page], TABLE_FIXTURE):
            failures.append("a consistent table and page must pass")

    if failures:
        for failure in failures:
            print(f"check_config_csv_retired --self-test: FAIL — {failure}", file=sys.stderr)
        return 1
    print(
        "check_config_csv_retired --self-test: OK — new reader, entry point, "
        "hidden owner and unowned key each reported"
    )
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--self-test"]:
        return self_test()
    if any(argument.startswith("--") for argument in argv):
        print(__doc__, file=sys.stderr)
        return 2
    return run(REPO_ROOT)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))

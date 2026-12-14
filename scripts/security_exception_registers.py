"""Parsers for the automated security-exception registers (#3579).

Supported formats:

* allowlist text — `ID scope=... owner=... ... # justification`
  (`scripts/osv_allowlist.txt`, `scripts/osv_allowlist_npm.txt`);
* TOML waiver registers — `[[waiver]]` with `id`, `approver`, `reason`
  (`scripts/advisory_waivers.toml`);
* JSON waiver registers — `waivers[]` with `advisory`, `approver`, `reason`
  (`security/policy/waivers.json`);
* cargo-deny advisories — `[advisories].ignore[].reason` carries the fields
  (`deny.toml`);
* directive exemptions — `[[exemption]]` (`scripts/security_directives_exemptions.toml`);
* header allowlist — `<path> # justification key=value ...`
  (`scripts/security_headers_allowlist.txt`).

`collect` validates all of them against one controllable clock and reconciles
the workflow's `pip-audit --ignore-vuln` IDs with the waiver records.
"""

from __future__ import annotations

import json
import re
import tomllib
from datetime import date
from pathlib import Path

import security_exceptions as model

ALLOWLISTS = (
    (Path("scripts/osv_allowlist.txt"), "osv-rust"),
    (Path("scripts/osv_allowlist_npm.txt"), "osv-npm"),
)
TOML_WAIVERS = (Path("scripts/advisory_waivers.toml"), "advisory-drafter")
JSON_WAIVERS = (Path("security/policy/waivers.json"), "advisory-drafter")
DENY_TOML = (Path("deny.toml"), "cargo-deny")
DIRECTIVES = (Path("scripts/security_directives_exemptions.toml"), "security-directives")
HEADERS = (Path("scripts/security_headers_allowlist.txt"), "security-headers")
WORKFLOWS = (
    Path(".github/workflows/security.yml"),
    Path(".forgejo/workflows/security.yml"),
)
PRIVATE_REGISTER = Path("security/policy/security_exceptions_private.toml")
IGNORE_VULN = re.compile(r"--ignore-vuln\s+([A-Za-z0-9_.-]+)")
COMMENT = re.compile(r"\s+#")


def _split_comment(raw: str) -> tuple[str, str]:
    """Split `entry # justification`, keeping `name#fragment` tokens intact."""
    match = COMMENT.search(raw)
    if match is None:
        return raw.strip(), ""
    return raw[: match.start()].strip(), raw[match.end() :].strip()


def parse_allowlist(
    path: Path, check: str
) -> tuple[list[model.ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    records: list[model.ExceptionRecord] = []
    errors: list[str] = []
    seen: set[str] = set()
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if raw.lstrip().startswith("#"):
            continue
        line, comment = _split_comment(raw)
        if not line:
            continue
        parts = line.split()
        identifier = parts[0]
        if identifier in seen:
            errors.append(f"{source}:{lineno}: duplicate advisory id {identifier}")
            continue
        seen.add(identifier)
        fields = model.parse_fields(source, identifier, parts[1:], errors)
        record = model.build_record(
            source, check, identifier, fields, comment, errors
        )
        if record is not None:
            records.append(record)
    return records, errors


def parse_toml_waivers(
    path: Path, check: str
) -> tuple[list[model.ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return [], [f"{source}: cannot parse: {error}"]
    records: list[model.ExceptionRecord] = []
    errors: list[str] = []
    seen: set[str] = set()
    for index, raw in enumerate(data.get("waiver") or [], 1):
        identifier = str(raw.get("id") or "").strip()
        if identifier in seen:
            errors.append(f"{source}: duplicate waiver id {identifier}")
            continue
        seen.add(identifier)
        record = _toml_record(source, check, identifier, index, raw, errors)
        if record is not None:
            records.append(record)
    return records, errors


def parse_json_waivers(
    path: Path, check: str
) -> tuple[list[model.ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return [], [f"{source}: cannot parse: {error}"]
    records: list[model.ExceptionRecord] = []
    errors: list[str] = []
    seen: set[str] = set()
    for index, raw in enumerate(data.get("waivers") or [], 1):
        identifier = str(raw.get("advisory") or "").strip()
        if identifier in seen:
            errors.append(f"{source}: duplicate waiver id {identifier}")
            continue
        seen.add(identifier)
        fields = {
            key: str(raw.get(key) or "").strip()
            for key in model.REQUIRED_FIELDS + model.OPTIONAL_FIELDS
            if key != "owner"
        }
        fields["owner"] = str(raw.get("approver") or "").strip()
        record = model.build_record(
            source,
            check,
            identifier or f"waiver #{index}",
            fields,
            str(raw.get("reason") or "").strip(),
            errors,
        )
        if record is not None:
            records.append(record)
    return records, errors


def _toml_record(source, check, identifier, index, raw, errors):
    fields = {
        key: str(raw.get(key) or "").strip()
        for key in model.REQUIRED_FIELDS + model.OPTIONAL_FIELDS
        if key != "owner"
    }
    fields["owner"] = str(raw.get("approver") or "").strip()
    return model.build_record(
        source,
        check,
        identifier or f"waiver #{index}",
        fields,
        str(raw.get("reason") or "").strip(),
        errors,
    )


def parse_deny(
    path: Path, check: str
) -> tuple[list[model.ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return [], [f"{source}: cannot parse: {error}"]
    records: list[model.ExceptionRecord] = []
    errors: list[str] = []
    for index, raw in enumerate(
        (data.get("advisories") or {}).get("ignore") or [], 1
    ):
        if not isinstance(raw, dict):
            errors.append(f"{source}: ignore #{index} is not a table")
            continue
        identifier = str(raw.get("id") or "").strip()
        fields, justification = model.split_metadata(str(raw.get("reason") or ""))
        record = model.build_record(
            source,
            check,
            identifier or f"ignore #{index}",
            fields,
            justification,
            errors,
        )
        if record is not None:
            records.append(record)
    return records, errors


def parse_directives(
    path: Path, check: str
) -> tuple[list[model.ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return [], [f"{source}: cannot parse: {error}"]
    records: list[model.ExceptionRecord] = []
    errors: list[str] = []
    for index, raw in enumerate(data.get("exemption") or [], 1):
        identifier = f"{raw.get('directive', '')}:{raw.get('file', '')}".strip(":")
        fields = {
            key: str(raw.get(key) or "").strip()
            for key in model.REQUIRED_FIELDS + model.OPTIONAL_FIELDS
        }
        record = model.build_record(
            source,
            check,
            identifier or f"exemption #{index}",
            fields,
            str(raw.get("reason") or "").strip(),
            errors,
        )
        if record is not None:
            records.append(record)
    return records, errors


def parse_headers(
    path: Path, check: str
) -> tuple[list[model.ExceptionRecord], list[str]]:
    source = path.as_posix()
    if not path.is_file():
        return [], [f"{source}: file is missing"]
    records: list[model.ExceptionRecord] = []
    errors: list[str] = []
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        entry, comment = _split_comment(raw)
        if not comment:
            errors.append(f"{source}:{lineno}: allowlist entry has no justification")
            continue
        identifier = entry
        fields, justification = model.split_metadata(comment)
        record = model.build_record(
            source, check, identifier, fields, justification, errors
        )
        if record is not None:
            records.append(record)
    return records, errors


def parse_private(
    path: Path,
) -> tuple[dict[tuple[str, str], str], list[str]]:
    """Load the private justification register, if the deployment has one."""
    if not path.is_file():
        return {}, []
    source = path.as_posix()
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        return {}, [f"{source}: cannot parse: {error}"]
    justifications: dict[tuple[str, str], str] = {}
    errors: list[str] = []
    for index, raw in enumerate(data.get("exception") or [], 1):
        check = str(raw.get("check") or "").strip()
        identifier = str(raw.get("id") or "").strip()
        justification = str(raw.get("justification") or "").strip()
        if not check or not identifier or not justification:
            errors.append(
                f"{source}: private exception #{index} needs check, id and justification"
            )
            continue
        if (check, identifier) in justifications:
            errors.append(f"{source}: duplicate private exception {check}:{identifier}")
            continue
        justifications[(check, identifier)] = justification
    return justifications, errors


def workflow_suppressions(root: Path) -> tuple[set[str], list[str]]:
    """`pip-audit --ignore-vuln <id>` entries are suppressions too."""
    found: set[str] = set()
    errors: list[str] = []
    for relative in WORKFLOWS:
        path = root / relative
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except OSError as error:
            errors.append(f"{relative}: cannot read: {error}")
            continue
        found.update(IGNORE_VULN.findall(text))
    return found, errors


def collect(
    root: Path,
    today: date,
    private_path: Path | None = None,
    max_review_age_days: int = 365,
    upcoming_days: int = 90,
) -> tuple[
    list[model.ExceptionRecord],
    list[str],
    list[model.Upcoming],
    list[model.ReviewAction],
]:
    """Parse and validate every register; expired entries fail closed."""
    records: list[model.ExceptionRecord] = []
    errors: list[str] = []
    parsers = (
        *((path, check, parse_allowlist) for path, check in ALLOWLISTS),
        (*TOML_WAIVERS, parse_toml_waivers),
        (*JSON_WAIVERS, parse_json_waivers),
        (*DENY_TOML, parse_deny),
        (*DIRECTIVES, parse_directives),
        (*HEADERS, parse_headers),
    )
    for path, check, parser in parsers:
        parsed, problems = parser(root / path, check)
        records.extend(parsed)
        errors.extend(problems)

    private, private_errors = parse_private(root / (private_path or PRIVATE_REGISTER))
    records = model.apply_private(records, private)
    errors.extend(private_errors)

    actions: list[model.ReviewAction] = []
    expiring: list[model.Upcoming] = []
    for record in records:
        errors.extend(model.validate(record, today, max_review_age_days))
        if record.expires <= today:
            action = model.ReviewAction(
                record.source,
                record.check,
                record.identifier,
                record.owner,
                record.expires,
            )
            actions.append(action)
            errors.append(action.render())
            continue
        candidate = model.upcoming(record, today, upcoming_days)
        if candidate is not None:
            expiring.append(candidate)

    suppressions, workflow_errors = workflow_suppressions(root)
    errors.extend(workflow_errors)
    known = {record.identifier for record in records}
    for identifier in sorted(suppressions - known):
        errors.append(f"CI --ignore-vuln {identifier} has no owned, dated waiver record")

    expiring.sort(key=lambda entry: (entry.expires, entry.check, entry.identifier))
    return records, errors, expiring, actions

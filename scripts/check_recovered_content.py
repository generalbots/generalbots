#!/usr/bin/env python3
"""Fail-closed recovery metadata checks for Office, Project and Mail (#3737).

A backup row count or a successful restore job cannot prove that an
acknowledged workbook, deck, schedule or attachment reopened. This checker
compares the metadata recorded in a synthetic checkpoint with the metadata
observed through the restore and export surfaces. It deliberately refuses to
infer a default: a missing classification, revision, hash, source identity or
semantic field is a finding, never a blank/public fallback.

The record is a single JSON file so a restore and its export are evaluated
together::

    {
      "schema": "generalbots.recovery-content/1.0",
      "checkpoint": {"id": "...", "taken_at": "...", "isolated": true,
                     "synthetic": true, "delivery_disabled": true},
      "restore": {"source_checkpoint_id": "...", "restored_at": "...",
                  "isolated": true, "synthetic": true,
                  "delivery_disabled": true},
      "items": [
        {"kind": "docs|sheet|slides|project|mail", "id": "...",
         "checkpoint": {"classification": "...", "revision": 1,
                        "integrity": {"sha256": "sha256:..."},
                        "source": {"model_id": "...",
                                   "package_sha256": "sha256:..."},
                        "metadata": {}},
         "restored": { ...same shape... },
         "export": { ...same shape..., "fidelity": "preserved" }}
      ]
    }

Usage::

    python3 scripts/check_recovered_content.py --self-test
    python3 scripts/check_recovered_content.py --manifest record.json \\
        --report /tmp/recovered-content.md --json /tmp/recovered-content.json

Exit codes: 0 pass, 1 a missing or changed field, 2 unreadable/invalid input.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import re
import sys
from datetime import datetime
from pathlib import Path
from typing import Any

SCHEMA = "generalbots.recovery-content/1.0"
KINDS = ("docs", "sheet", "slides", "project", "mail")
CLASSIFICATIONS = ("public", "internal", "confidential", "restricted")
RANK = {name: index for index, name in enumerate(CLASSIFICATIONS)}
SURFACES = ("restored", "export")
FLAGS = ("isolated", "synthetic", "delivery_disabled")
SHA = re.compile(r"^sha256:[0-9a-f]{64}$")
ATTACHMENT_FIELDS = (
    "id",
    "filename",
    "mime",
    "size",
    "sha256",
    "download_sha256",
    "classification",
)
KIND_KEYS = {
    "docs": ("paragraphs", "tables", "comments", "embedded_media", "original_status", "rendered_status"),
    "sheet": ("tabs", "cross_sheet_formula", "calculated_value", "import_identity"),
    "slides": ("title", "notes", "media", "package_association"),
    "project": ("project_id", "tasks", "resources"),
    "mail": ("draft_id", "draft_sha256", "sent", "attachments"),
}


def _text(value: Any) -> bool:
    return isinstance(value, str) and bool(value.strip())


def _integer(value: Any, minimum: int = 0) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= minimum


def _number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _sha(value: Any) -> bool:
    return isinstance(value, str) and bool(SHA.match(value))


def _moment(value: Any) -> bool:
    if not isinstance(value, str):
        return False
    try:
        datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return False
    return True


def _missing(side: str, item: str, path: str) -> str:
    return (
        f"{side} `{item}`: {path} is missing from the recovered metadata; "
        "no default is inferred"
    )


def _invalid(side: str, item: str, path: str, shape: str) -> str:
    return f"{side} `{item}`: {path} must be {shape}"


def _check_attachment(
    entry: Any, side: str, item: str, index: int, findings: list[str]
) -> None:
    if not isinstance(entry, dict):
        findings.append(_invalid(side, item, f"metadata.attachments[{index}]", "an object"))
        return
    for field in ATTACHMENT_FIELDS:
        if field not in entry:
            findings.append(_missing(side, item, f"metadata.attachments[{index}].{field}"))
    if "id" in entry and not _text(entry["id"]):
        findings.append(_invalid(side, item, f"metadata.attachments[{index}].id", "text"))
    if "filename" in entry and not _text(entry["filename"]):
        findings.append(_invalid(side, item, f"metadata.attachments[{index}].filename", "text"))
    if "mime" in entry and not _text(entry["mime"]):
        findings.append(_invalid(side, item, f"metadata.attachments[{index}].mime", "text"))
    if "size" in entry and not _integer(entry["size"]):
        findings.append(_invalid(side, item, f"metadata.attachments[{index}].size", "a non-negative integer"))
    for field in ("sha256", "download_sha256"):
        if field in entry and not _sha(entry[field]):
            findings.append(_invalid(side, item, f"metadata.attachments[{index}].{field}", "a sha256 digest"))
    if "classification" in entry:
        level = entry["classification"]
        if level not in RANK:
            findings.append(
                _invalid(side, item, f"metadata.attachments[{index}].classification",
                         "one of " + ", ".join(CLASSIFICATIONS))
            )


def _check_metadata(
    metadata: Any, kind: str, side: str, item: str, findings: list[str]
) -> None:
    if not isinstance(metadata, dict):
        findings.append(_invalid(side, item, "metadata", "an object"))
        return
    for key in KIND_KEYS.get(kind, ()):
        if key not in metadata:
            findings.append(_missing(side, item, f"metadata.{key}"))

    if kind == "docs":
        for key in ("paragraphs", "tables", "comments", "embedded_media"):
            value = metadata.get(key)
            if key in metadata and not isinstance(value, list):
                findings.append(_invalid(side, item, f"metadata.{key}", "a list of sha256 digests"))
            elif isinstance(value, list):
                for index, digest in enumerate(value):
                    if not _sha(digest):
                        findings.append(_invalid(side, item, f"metadata.{key}[{index}]", "a sha256 digest"))
        if metadata.get("paragraphs") == []:
            findings.append(_invalid(side, item, "metadata.paragraphs", "a non-empty list"))
        status = metadata.get("original_status")
        if "original_status" in metadata and status != "preserved":
            findings.append(
                f"{side} `{item}`: metadata.original_status is {status!r}, not "
                "'preserved'; a rebuilt or degraded copy cannot prove recovery"
            )
        rendered = metadata.get("rendered_status")
        if "rendered_status" in metadata:
            if rendered not in ("preserved", "degraded", "regenerated"):
                findings.append(
                    _invalid(side, item, "metadata.rendered_status",
                             "preserved, degraded or regenerated")
                )
            elif rendered != status:
                findings.append(
                    f"{side} `{item}`: rendered working copy status {rendered!r} "
                    f"disagrees with original-file status {status!r}"
                )

    elif kind == "sheet":
        tabs = metadata.get("tabs")
        if "tabs" in metadata and not isinstance(tabs, list):
            findings.append(_invalid(side, item, "metadata.tabs", "a list of tab names"))
        elif isinstance(tabs, list):
            if len(tabs) != 2:
                findings.append(
                    f"{side} `{item}`: metadata.tabs has {len(tabs)} tab(s); "
                    "the checkpoint requires the two acknowledged tabs"
                )
            for index, name in enumerate(tabs):
                if not _text(name):
                    findings.append(_invalid(side, item, f"metadata.tabs[{index}]", "text"))
        if "cross_sheet_formula" in metadata and not _text(metadata["cross_sheet_formula"]):
            findings.append(_invalid(side, item, "metadata.cross_sheet_formula", "non-empty text"))
        if "calculated_value" in metadata and not _number(metadata["calculated_value"]):
            findings.append(_invalid(side, item, "metadata.calculated_value", "a number"))
        identity = metadata.get("import_identity")
        if "import_identity" in metadata and not isinstance(identity, dict):
            findings.append(_invalid(side, item, "metadata.import_identity", "an object"))
        elif isinstance(identity, dict):
            for key in ("source_id", "source_sha256"):
                if key not in identity:
                    findings.append(_missing(side, item, f"metadata.import_identity.{key}"))
            if "source_id" in identity and not _text(identity["source_id"]):
                findings.append(_invalid(side, item, "metadata.import_identity.source_id", "text"))
            if "source_sha256" in identity and not _sha(identity["source_sha256"]):
                findings.append(
                    _invalid(side, item, "metadata.import_identity.source_sha256", "a sha256 digest")
                )

    elif kind == "slides":
        if "title" in metadata and not _text(metadata["title"]):
            findings.append(_invalid(side, item, "metadata.title", "non-empty text"))
        for key in ("notes", "media"):
            value = metadata.get(key)
            if key in metadata and not isinstance(value, list):
                findings.append(_invalid(side, item, f"metadata.{key}", "a list of sha256 digests"))
            elif isinstance(value, list):
                for index, digest in enumerate(value):
                    if not _sha(digest):
                        findings.append(_invalid(side, item, f"metadata.{key}[{index}]", "a sha256 digest"))
        association = metadata.get("package_association")
        if "package_association" in metadata and not isinstance(association, dict):
            findings.append(_invalid(side, item, "metadata.package_association", "an object"))
        elif isinstance(association, dict):
            for key in ("package_id", "package_sha256"):
                if key not in association:
                    findings.append(_missing(side, item, f"metadata.package_association.{key}"))
            if "package_id" in association and not _text(association["package_id"]):
                findings.append(_invalid(side, item, "metadata.package_association.package_id", "text"))
            if "package_sha256" in association and not _sha(association["package_sha256"]):
                findings.append(
                    _invalid(side, item, "metadata.package_association.package_sha256", "a sha256 digest")
                )

    elif kind == "project":
        if "project_id" in metadata and not _text(metadata["project_id"]):
            findings.append(_invalid(side, item, "metadata.project_id", "text"))
        tasks = metadata.get("tasks")
        if "tasks" in metadata and (not isinstance(tasks, list) or not tasks):
            findings.append(_invalid(side, item, "metadata.tasks", "a non-empty list"))
        elif isinstance(tasks, list):
            for index, task in enumerate(tasks):
                label = f"metadata.tasks[{index}]"
                if not isinstance(task, dict):
                    findings.append(_invalid(side, item, label, "an object"))
                    continue
                for key in ("task_id", "parent_id", "wbs", "percent_complete",
                            "dependencies", "assignments"):
                    if key not in task:
                        findings.append(_missing(side, item, f"{label}.{key}"))
                if "task_id" in task and not _text(task["task_id"]):
                    findings.append(_invalid(side, item, f"{label}.task_id", "text"))
                if task.get("parent_id") is not None and "parent_id" in task and not _text(task["parent_id"]):
                    findings.append(_invalid(side, item, f"{label}.parent_id", "text or null"))
                if "wbs" in task and not _text(task["wbs"]):
                    findings.append(_invalid(side, item, f"{label}.wbs", "text"))
                progress = task.get("percent_complete")
                if "percent_complete" in task and (not _integer(progress) or progress > 100):
                    findings.append(_invalid(side, item, f"{label}.percent_complete", "an integer from 0 to 100"))
                dependencies = task.get("dependencies")
                if "dependencies" in task and not isinstance(dependencies, list):
                    findings.append(_invalid(side, item, f"{label}.dependencies", "a list"))
                elif isinstance(dependencies, list):
                    for dep_index, dep in enumerate(dependencies):
                        dep_label = f"{label}.dependencies[{dep_index}]"
                        if not isinstance(dep, dict):
                            findings.append(_invalid(side, item, dep_label, "an object"))
                            continue
                        for key in ("predecessor_id", "type", "lag_days"):
                            if key not in dep:
                                findings.append(_missing(side, item, f"{dep_label}.{key}"))
                        if "predecessor_id" in dep and not _text(dep["predecessor_id"]):
                            findings.append(_invalid(side, item, f"{dep_label}.predecessor_id", "text"))
                        if "type" in dep and dep["type"] not in ("FS", "SS", "FF", "SF"):
                            findings.append(_invalid(side, item, f"{dep_label}.type", "FS, SS, FF or SF"))
                        if "lag_days" in dep and not _integer(dep["lag_days"], -36500):
                            findings.append(_invalid(side, item, f"{dep_label}.lag_days", "an integer"))
                assignments = task.get("assignments")
                if "assignments" in task and not isinstance(assignments, list):
                    findings.append(_invalid(side, item, f"{label}.assignments", "a list"))
                elif isinstance(assignments, list):
                    for ass_index, assignment in enumerate(assignments):
                        ass_label = f"{label}.assignments[{ass_index}]"
                        if not isinstance(assignment, dict):
                            findings.append(_invalid(side, item, ass_label, "an object"))
                            continue
                        for key in ("resource_id", "units", "work_hours"):
                            if key not in assignment:
                                findings.append(_missing(side, item, f"{ass_label}.{key}"))
                        if "resource_id" in assignment and not _text(assignment["resource_id"]):
                            findings.append(_invalid(side, item, f"{ass_label}.resource_id", "text"))
                        for key in ("units", "work_hours"):
                            if key in assignment and not _number(assignment[key]):
                                findings.append(_invalid(side, item, f"{ass_label}.{key}", "a number"))
        resources = metadata.get("resources")
        if "resources" in metadata and not isinstance(resources, list):
            findings.append(_invalid(side, item, "metadata.resources", "a list"))
        elif isinstance(resources, list):
            for index, resource in enumerate(resources):
                label = f"metadata.resources[{index}]"
                if not isinstance(resource, dict):
                    findings.append(_invalid(side, item, label, "an object"))
                    continue
                for key in ("resource_id", "name_hash"):
                    if key not in resource:
                        findings.append(_missing(side, item, f"{label}.{key}"))
                if "resource_id" in resource and not _text(resource["resource_id"]):
                    findings.append(_invalid(side, item, f"{label}.resource_id", "text"))
                if "name_hash" in resource and not _sha(resource["name_hash"]):
                    findings.append(_invalid(side, item, f"{label}.name_hash", "a sha256 digest"))

    elif kind == "mail":
        if "draft_id" in metadata and not _text(metadata["draft_id"]):
            findings.append(_invalid(side, item, "metadata.draft_id", "text"))
        if "draft_sha256" in metadata and not _sha(metadata["draft_sha256"]):
            findings.append(_invalid(side, item, "metadata.draft_sha256", "a sha256 digest"))
        if "sent" in metadata:
            if not isinstance(metadata["sent"], bool):
                findings.append(_invalid(side, item, "metadata.sent", "a boolean"))
            elif metadata["sent"]:
                findings.append(f"{side} `{item}`: the Mail draft was sent during restore; delivery must stay disabled")
        attachments = metadata.get("attachments")
        if "attachments" in metadata and (not isinstance(attachments, list) or not attachments):
            findings.append(_invalid(side, item, "metadata.attachments", "a non-empty list"))
        elif isinstance(attachments, list):
            seen: set[str] = set()
            for index, attachment in enumerate(attachments):
                _check_attachment(attachment, side, item, index, findings)
                if isinstance(attachment, dict) and _text(attachment.get("id")):
                    identifier = attachment["id"]
                    if identifier in seen:
                        findings.append(
                            f"{side} `{item}`: attachment id `{identifier}` is duplicated"
                        )
                    seen.add(identifier)


def _check_surface(
    entry: Any, kind: str, side: str, item: str, findings: list[str]
) -> None:
    if not isinstance(entry, dict):
        findings.append(_invalid(side, item, "surface", "an object"))
        return
    for field in ("classification", "revision", "integrity", "source", "location", "metadata"):
        if field not in entry:
            findings.append(_missing(side, item, field))
    if "classification" in entry and entry["classification"] not in RANK:
        findings.append(
            _invalid(side, item, "classification", "one of " + ", ".join(CLASSIFICATIONS))
        )
    if "revision" in entry and not _integer(entry["revision"]):
        findings.append(_invalid(side, item, "revision", "a non-negative integer"))
    location = entry.get("location")
    if "location" in entry and not isinstance(location, dict):
        findings.append(_invalid(side, item, "location", "an object"))
    elif isinstance(location, dict):
        for key in ("folder_id", "file_id", "version_id"):
            if key not in location:
                findings.append(_missing(side, item, f"location.{key}"))
            elif not _text(location[key]):
                findings.append(_invalid(side, item, f"location.{key}", "text"))
    integrity = entry.get("integrity")
    if "integrity" in entry and not isinstance(integrity, dict):
        findings.append(_invalid(side, item, "integrity", "an object"))
    elif isinstance(integrity, dict):
        if "sha256" not in integrity:
            findings.append(_missing(side, item, "integrity.sha256"))
        elif not _sha(integrity["sha256"]):
            findings.append(_invalid(side, item, "integrity.sha256", "a sha256 digest"))
    source = entry.get("source")
    if "source" in entry and not isinstance(source, dict):
        findings.append(_invalid(side, item, "source", "an object"))
    elif isinstance(source, dict):
        for key in ("model_id", "package_sha256"):
            if key not in source:
                findings.append(_missing(side, item, f"source.{key}"))
        if "model_id" in source and not _text(source["model_id"]):
            findings.append(_invalid(side, item, "source.model_id", "text"))
        if "package_sha256" in source and not _sha(source["package_sha256"]):
            findings.append(_invalid(side, item, "source.package_sha256", "a sha256 digest"))
    if "metadata" in entry:
        _check_metadata(entry["metadata"], kind, side, item, findings)


def _diff(expected: Any, actual: Any, path: str, side: str, item: str, findings: list[str]) -> None:
    """Compare only values present on both sides; shape checks report absence."""
    if isinstance(expected, dict):
        if not isinstance(actual, dict):
            findings.append(_invalid(side, item, path, "an object"))
            return
        for key, value in expected.items():
            child = f"{path}.{key}" if path else key
            if key not in actual:
                findings.append(_missing(side, item, child))
            else:
                _diff(value, actual[key], child, side, item, findings)
    elif isinstance(expected, list):
        if not isinstance(actual, list):
            findings.append(_invalid(side, item, path, "a list"))
        elif len(expected) != len(actual):
            findings.append(
                f"{side} `{item}`: {path} has {len(actual)} entry/entries; "
                f"the checkpoint has {len(expected)}"
            )
        else:
            for index, value in enumerate(expected):
                _diff(value, actual[index], f"{path}[{index}]", side, item, findings)
    elif expected != actual:
        findings.append(f"{side} `{item}`: {path} differs from the checkpoint")


def _compare_surface(
    checkpoint: Any, actual: Any, side: str, item: str, findings: list[str]
) -> None:
    if not isinstance(checkpoint, dict) or not isinstance(actual, dict):
        return
    expected_level = checkpoint.get("classification")
    actual_level = actual.get("classification")
    if expected_level in RANK and actual_level in RANK and expected_level != actual_level:
        if RANK[actual_level] < RANK[expected_level]:
            findings.append(
                f"{side} `{item}`: classification downgraded from `{expected_level}` "
                f"to `{actual_level}` (possible leak)"
            )
        else:
            findings.append(
                f"{side} `{item}`: classification changed from `{expected_level}` "
                f"to `{actual_level}`; exact preservation is required"
            )
    expected_revision = checkpoint.get("revision")
    actual_revision = actual.get("revision")
    if _integer(expected_revision) and _integer(actual_revision) and expected_revision != actual_revision:
        if actual_revision < expected_revision:
            findings.append(
                f"{side} `{item}`: revision {actual_revision} is older than the "
                f"checkpoint revision {expected_revision} (stale content)"
            )
        else:
            findings.append(
                f"{side} `{item}`: revision {actual_revision} does not match the "
                f"checkpoint revision {expected_revision}"
            )
    for field in ("integrity", "source", "location", "metadata"):
        if field in checkpoint and field in actual:
            _diff(checkpoint[field], actual[field], field, side, item, findings)

    if side == "export":
        if "fidelity" not in actual:
            findings.append(
                _missing("export", item, "fidelity")
                + "; a blank fallback cannot be reported as preserved"
            )
        elif actual["fidelity"] != "preserved":
            findings.append(
                f"export `{item}`: fidelity is `{actual['fidelity']}`, not `preserved`; "
                "a degraded or regenerated copy cannot prove preservation"
            )
        elif actual.get("reason"):
            findings.append(
                f"export `{item}`: fidelity is `preserved` but a degradation reason "
                "is attached"
            )

    checkpoint_metadata = checkpoint.get("metadata")
    actual_metadata = actual.get("metadata")
    if isinstance(checkpoint_metadata, dict) and checkpoint_metadata.get("attachments") is not None:
        expected_attachments = checkpoint_metadata.get("attachments") or []
        actual_attachments = (
            actual_metadata.get("attachments")
            if isinstance(actual_metadata, dict)
            else None
        )
        if isinstance(expected_attachments, list) and isinstance(actual_attachments, list):
            expected_ids = {
                entry.get("id") for entry in expected_attachments
                if isinstance(entry, dict) and _text(entry.get("id"))
            }
            actual_by_id = {
                entry.get("id"): entry for entry in actual_attachments
                if isinstance(entry, dict) and _text(entry.get("id"))
            }
            for identifier in sorted(set(actual_by_id) - expected_ids):
                findings.append(
                    f"{side} `{item}`: unexpected attachment `{identifier}` was not "
                    "in the checkpoint (possible scope leak)"
                )
            for identifier in sorted(expected_ids & set(actual_by_id)):
                expected_level = next(
                    entry.get("classification") for entry in expected_attachments
                    if isinstance(entry, dict) and entry.get("id") == identifier
                )
                actual_level = actual_by_id[identifier].get("classification")
                if expected_level in RANK and actual_level in RANK and actual_level != expected_level:
                    if RANK[actual_level] < RANK[expected_level]:
                        findings.append(
                            f"{side} `{item}`: attachment `{identifier}` classification "
                            f"downgraded from `{expected_level}` to `{actual_level}` "
                            "(possible leak)"
                        )
                    else:
                        findings.append(
                            f"{side} `{item}`: attachment `{identifier}` classification "
                            "changed; exact preservation is required"
                        )


def _check_record(record: Any, findings: list[str]) -> None:
    if not isinstance(record, dict):
        findings.append("record must be a JSON object")
        return
    if record.get("schema") != SCHEMA:
        findings.append(f"schema is {record.get('schema')!r}; expected {SCHEMA!r}")
    checkpoint = record.get("checkpoint")
    if not isinstance(checkpoint, dict):
        findings.append("checkpoint must be an object")
        checkpoint = {}
    else:
        if not _text(checkpoint.get("id")):
            findings.append("checkpoint.id is missing; a checkpoint without identity cannot be matched")
        if not _moment(checkpoint.get("taken_at")):
            findings.append("checkpoint.taken_at must be an ISO-8601 timestamp")
        for flag in FLAGS:
            if checkpoint.get(flag) is not True:
                findings.append(f"checkpoint.{flag} must be true")
    restore = record.get("restore")
    if not isinstance(restore, dict):
        findings.append("restore must be an object")
    else:
        if restore.get("source_checkpoint_id") != checkpoint.get("id"):
            findings.append(
                "restore.source_checkpoint_id does not match checkpoint.id: "
                "stale or mixed checkpoint"
            )
        if not _moment(restore.get("restored_at")):
            findings.append("restore.restored_at must be an ISO-8601 timestamp")
        for flag in FLAGS:
            if restore.get(flag) is not True:
                findings.append(f"restore.{flag} must be true; restore must stay isolated and synthetic")


def evaluate(record: Any, required_kinds: tuple[str, ...] = KINDS) -> dict[str, Any]:
    """Return every reason the restored/exported content is not trustworthy."""
    findings: list[str] = []
    _check_record(record, findings)
    items = record.get("items") if isinstance(record, dict) else None
    results: list[dict[str, Any]] = []
    seen_ids: set[str] = set()
    kinds: set[str] = set()
    attachments = 0
    if not isinstance(items, list) or not items:
        findings.append("items must be a non-empty list of restored application items")
        items = []
    for index, item in enumerate(items):
        if not isinstance(item, dict):
            findings.append(f"items[{index}] must be an object")
            continue
        kind = item.get("kind")
        identifier = item.get("id")
        if kind not in KINDS:
            findings.append(f"items[{index}].kind must be one of {', '.join(KINDS)}")
        else:
            kinds.add(kind)
        if not _text(identifier):
            findings.append(f"items[{index}].id is missing")
            identifier = f"items[{index}]"
        elif identifier in seen_ids:
            findings.append(f"item id `{identifier}` is duplicated")
        seen_ids.add(identifier)
        item_findings: list[str] = []
        if "checkpoint" not in item:
            item_findings.append(_missing("checkpoint", str(identifier), "surface"))
        else:
            _check_surface(item["checkpoint"], str(kind), "checkpoint", str(identifier), item_findings)
        for side in SURFACES:
            if side not in item:
                item_findings.append(_missing(side, str(identifier), "surface"))
                continue
            entry = item[side]
            _check_surface(entry, str(kind), side, str(identifier), item_findings)
            _compare_surface(item.get("checkpoint"), entry, side, str(identifier), item_findings)
        if kind == "mail":
            metadata = item.get("checkpoint", {}).get("metadata", {}) if isinstance(item.get("checkpoint"), dict) else {}
            if isinstance(metadata, dict) and isinstance(metadata.get("attachments"), list):
                attachments += len(metadata["attachments"])
        results.append(
            {
                "id": identifier,
                "kind": kind,
                "passed": not item_findings,
                "findings": item_findings,
            }
        )
        findings.extend(item_findings)
    if isinstance(items, list):
        for kind in required_kinds:
            if kind not in kinds:
                findings.append(f"required kind `{kind}` is missing from the checkpoint")
    findings = list(dict.fromkeys(findings))
    return {
        "schema": SCHEMA,
        "passed": not findings,
        "findings": findings,
        "counts": {
            "items": len(results),
            "surfaces": len(results) * (1 + len(SURFACES)),
            "attachments": attachments,
            "kinds": sorted(kinds),
        },
        "items": results,
    }


def render_report(result: dict[str, Any]) -> str:
    verdict = "PASS" if result.get("passed") else "FAIL"
    counts = result.get("counts") or {}
    lines = [
        "# Recovered content verification",
        "",
        f"- verdict: **{verdict}**",
        f"- items: {counts.get('items', 0)}",
        f"- surfaces checked: {counts.get('surfaces', 0)}",
        f"- Mail attachments: {counts.get('attachments', 0)}",
        f"- findings: {len(result.get('findings') or [])}",
    ]
    findings = result.get("findings") or []
    if findings:
        lines += ["", "## Findings", ""]
        lines += [f"- {finding}" for finding in findings]
    else:
        lines += ["", "Every required classification, revision, hash, source identity and semantic field survived restore and export."]
    return "\n".join(lines) + "\n"


def _digest(label: str) -> str:
    return "sha256:" + hashlib.sha256(label.encode("utf-8")).hexdigest()


def _surface(kind: str, identifier: str, metadata: dict[str, Any]) -> dict[str, Any]:
    revision = 7
    return {
        "classification": {
            "docs": "restricted",
            "sheet": "internal",
            "slides": "confidential",
            "project": "internal",
            "mail": "restricted",
        }[kind],
        "revision": revision,
        "integrity": {"sha256": _digest(f"{identifier}:working:{revision}")},
        "source": {
            "model_id": f"synthetic-model-{identifier}",
            "package_sha256": _digest(f"{identifier}:package:{revision}"),
        },
        "location": {
            "folder_id": f"synthetic-folder-{kind}",
            "file_id": identifier,
            "version_id": f"version-{revision}",
        },
        "metadata": metadata,
    }


def sample_manifest() -> dict[str, Any]:
    """A clean synthetic checkpoint with every required application kind."""
    docs = _surface("docs", "synthetic-doc-1", {
        "paragraphs": [_digest("doc-p1"), _digest("doc-p2")],
        "tables": [_digest("doc-table1")],
        "comments": [_digest("doc-comment1")],
        "embedded_media": [_digest("doc-media1")],
        "original_status": "preserved",
        "rendered_status": "preserved",
    })
    sheet = _surface("sheet", "synthetic-sheet-1", {
        "tabs": ["Summary", "Detail"],
        "cross_sheet_formula": "=SUM(Detail!B2:B9)",
        "calculated_value": 42.5,
        "import_identity": {
            "source_id": "synthetic-import-1",
            "source_sha256": _digest("sheet-import-source"),
        },
    })
    slides = _surface("slides", "synthetic-deck-1", {
        "title": "Synthetic quarterly review",
        "notes": [_digest("slide-note1")],
        "media": [_digest("slide-media1")],
        "package_association": {
            "package_id": "synthetic-package-1",
            "package_sha256": _digest("deck-package"),
        },
    })
    project = _surface("project", "synthetic-project-1", {
        "project_id": "synthetic-project-1",
        "tasks": [
            {
                "task_id": "task-a",
                "parent_id": None,
                "wbs": "1",
                "percent_complete": 100,
                "dependencies": [],
                "assignments": [{"resource_id": "resource-1", "units": 1.0, "work_hours": 8.0}],
            },
            {
                "task_id": "task-b",
                "parent_id": "task-a",
                "wbs": "1.1",
                "percent_complete": 40,
                "dependencies": [{"predecessor_id": "task-a", "type": "FS", "lag_days": 0}],
                "assignments": [{"resource_id": "resource-2", "units": 0.5, "work_hours": 4.0}],
            },
        ],
        "resources": [
            {"resource_id": "resource-1", "name_hash": _digest("resource-1")},
            {"resource_id": "resource-2", "name_hash": _digest("resource-2")},
        ],
    })
    mail = _surface("mail", "synthetic-mail-1", {
        "draft_id": "synthetic-draft-1",
        "draft_sha256": _digest("synthetic-draft-body"),
        "sent": False,
        "attachments": [
            {
                "id": "attachment-1",
                "filename": "synthetic-a.pdf",
                "mime": "application/pdf",
                "size": 1234,
                "sha256": _digest("attachment-1-original"),
                "download_sha256": _digest("attachment-1-original"),
                "classification": "restricted",
            },
            {
                "id": "attachment-2",
                "filename": "synthetic-b.csv",
                "mime": "text/csv",
                "size": 5678,
                "sha256": _digest("attachment-2-original"),
                "download_sha256": _digest("attachment-2-original"),
                "classification": "restricted",
            },
        ],
    })
    items = []
    for kind, surface in (
        ("docs", docs), ("sheet", sheet), ("slides", slides),
        ("project", project), ("mail", mail),
    ):
        export = copy.deepcopy(surface)
        export["fidelity"] = "preserved"
        items.append({
            "kind": kind,
            "id": surface["source"]["model_id"],
            "checkpoint": surface,
            "restored": copy.deepcopy(surface),
            "export": export,
        })
    return {
        "schema": SCHEMA,
        "checkpoint": {
            "id": "synthetic-checkpoint-3737",
            "taken_at": "2026-12-14T00:00:00Z",
            "isolated": True,
            "synthetic": True,
            "delivery_disabled": True,
        },
        "restore": {
            "source_checkpoint_id": "synthetic-checkpoint-3737",
            "restored_at": "2026-12-14T00:05:00Z",
            "isolated": True,
            "synthetic": True,
            "delivery_disabled": True,
        },
        "items": items,
    }


def self_test() -> int:
    """Prove the clean shape and every missing/downgraded field fails."""
    checks = 0
    defects = 0
    failures: list[str] = []

    def check(condition: bool, label: str) -> None:
        nonlocal checks
        checks += 1
        if not condition:
            failures.append(label)

    def defect(mutator, needle: str, label: str) -> None:
        nonlocal defects
        defects += 1
        record = copy.deepcopy(sample_manifest())
        mutator(record)
        result = evaluate(record)
        check(not result["passed"], f"{label}: must fail")
        check(
            any(needle in finding for finding in result["findings"]),
            f"{label}: expected `{needle}` in {result['findings']}",
        )

    clean = evaluate(sample_manifest())
    check(clean["passed"], f"clean checkpoint failed: {clean['findings']}")
    check(clean["counts"]["items"] == 5, "all five application kinds must be measured")
    check(clean["counts"]["attachments"] == 2, "both Mail attachments must be measured")
    report = render_report(clean)
    check("**PASS**" in report and "None" not in report, "clean report must say PASS and leak no None")
    check("No default" not in report, "clean report must not claim a missing/default finding")

    defect(lambda r: r["items"][0]["restored"].pop("classification"),
           "classification is missing", "restored classification absent")
    defect(lambda r: r["items"][0]["restored"].__setitem__("classification", "public"),
           "classification downgraded", "restored classification downgraded")
    defect(lambda r: r["items"][2]["export"].__setitem__("classification", "internal"),
           "classification downgraded", "export classification downgraded")
    defect(lambda r: r["items"][0]["restored"]["integrity"].__setitem__("sha256", _digest("tampered")),
           "integrity.sha256 differs", "restored hash changed")
    defect(lambda r: r["items"][0]["restored"].__setitem__("revision", 6),
           "stale content", "restored revision is older")
    defect(lambda r: r["items"][0]["restored"]["location"].__setitem__("file_id", "other"),
           "location.file_id differs", "Explorer file identity changed")
    defect(lambda r: r["items"][0]["restored"]["metadata"].__setitem__("rendered_status", "degraded"),
           "disagrees with original-file status", "Docs rendered status disagrees")
    defect(lambda r: r["items"][0]["restored"]["metadata"].pop("tables"),
           "metadata.tables is missing", "docs table manifest absent")
    defect(lambda r: r["items"][1]["restored"]["metadata"].__setitem__("tabs", ["Summary"]),
           "metadata.tabs has 1", "sheet tab lost")
    defect(lambda r: r["items"][1]["restored"]["metadata"].__setitem__("calculated_value", 0),
           "metadata.calculated_value differs", "sheet cached value changed")
    defect(lambda r: r["items"][1]["restored"]["metadata"]["import_identity"].__setitem__(
        "source_sha256", _digest("other")),
           "metadata.import_identity.source_sha256 differs", "sheet import identity changed")
    defect(lambda r: r["items"][2]["restored"]["metadata"]["package_association"].__setitem__(
        "package_sha256", _digest("other")),
           "metadata.package_association.package_sha256 differs", "slides package association changed")
    defect(lambda r: r["items"][3]["restored"]["metadata"]["tasks"][1].__setitem__("parent_id", None),
           "metadata.tasks[1].parent_id differs", "project hierarchy changed")
    defect(lambda r: r["items"][3]["restored"]["metadata"]["tasks"][1]["assignments"].pop(),
           "metadata.tasks[1].assignments has 0", "project assignment lost")
    defect(lambda r: r["items"][4]["restored"]["metadata"]["attachments"][0].__setitem__(
        "sha256", _digest("other")),
           "metadata.attachments[0].sha256 differs", "Mail attachment hash changed")
    defect(lambda r: r["items"][4]["restored"]["metadata"]["attachments"][0].__setitem__(
        "classification", "public"),
           "attachment `attachment-1` classification downgraded", "attachment classification downgraded")
    defect(lambda r: r["items"][4]["restored"]["metadata"].__setitem__("sent", True),
           "was sent during restore", "Mail sent during restore")
    defect(lambda r: r["items"][4]["restored"]["metadata"]["attachments"].append({
        "id": "attachment-3", "filename": "extra", "mime": "text/plain", "size": 1,
        "sha256": _digest("extra"), "download_sha256": _digest("extra"),
        "classification": "restricted",
    }), "unexpected attachment", "unexpected attachment present")
    defect(lambda r: r["items"][0]["checkpoint"].pop("classification"),
           "checkpoint `", "checkpoint classification absent")
    defect(lambda r: r["items"][4]["checkpoint"]["metadata"]["attachments"][0].pop("download_sha256"),
           "download_sha256 is missing", "checkpoint attachment field absent")
    defect(lambda r: r["items"][0]["export"].__setitem__("fidelity", "degraded"),
           "not `preserved`", "degraded export presented as a restore")
    defect(lambda r: r["items"][0]["export"].pop("fidelity"),
           "fidelity is missing", "export fidelity absent")
    defect(lambda r: r["restore"].__setitem__("source_checkpoint_id", "other-checkpoint"),
           "stale or mixed checkpoint", "restore came from another checkpoint")
    defect(lambda r: r["restore"].__setitem__("delivery_disabled", False),
           "delivery_disabled must be true", "delivery enabled during restore")
    defect(lambda r: r.__setitem__("items", [i for i in r["items"] if i["kind"] != "project"]),
           "required kind `project` is missing", "project checkpoint absent")
    defect(lambda r: r["items"][1].__setitem__("id", r["items"][0]["id"]),
           "is duplicated", "duplicated item id")
    defect(lambda r: r.__setitem__("items", []),
           "items must be a non-empty list", "empty checkpoint")
    defect(lambda r: r.__setitem__("schema", "other"),
           "schema is", "unknown schema")

    if failures:
        for failure in failures:
            print(f"self-test FAIL: {failure}", file=sys.stderr)
        return 1
    print(f"self-test: PASS ({checks} checks; clean checkpoint passes, {defects} defects fail)")
    return 0


def load(path: str) -> dict[str, Any]:
    file = Path(path)
    if not file.is_file():
        raise ValueError(f"manifest not found: {path}")
    try:
        record = json.loads(file.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        raise ValueError(f"manifest is not valid JSON: {error}") from error
    if not isinstance(record, dict):
        raise ValueError("manifest must be a JSON object")
    return record


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="check_recovered_content.py",
        description="Verify recovered Office, Project and Mail metadata (#3737).",
    )
    parser.add_argument("--self-test", action="store_true", help="prove the checks offline")
    parser.add_argument("--manifest", help="checkpoint + restored + export JSON record")
    parser.add_argument("--report", help="write a Markdown report")
    parser.add_argument("--json", help="write the result as JSON")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()
    if not args.manifest:
        parser.error("--manifest is required (or use --self-test)")
    try:
        result = evaluate(load(args.manifest))
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    if args.json:
        Path(args.json).write_text(json.dumps(result, indent=2), encoding="utf-8")
    if args.report:
        path = Path(args.report)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(render_report(result), encoding="utf-8")
        print(f"report: {path}")
    verdict = "PASS" if result["passed"] else "FAIL"
    print(
        f"recovered content: {verdict} ({result['counts']['items']} item(s), "
        f"{result['counts']['surfaces']} surface(s), "
        f"{result['counts']['attachments']} attachment(s), "
        f"{len(result['findings'])} finding(s))"
    )
    for finding in result["findings"]:
        print(f"FAIL: {finding}", file=sys.stderr)
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())

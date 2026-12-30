#!/usr/bin/env python3
"""Deterministic offline R08 baseline manifest validator (#4715).

Checks the inert reference manifest without network, cargo, browser or native
Office. It verifies the six pinned PNG digests, keeps the project/native/browser
approval state honest, and rejects false ``native_browser=verified`` claims
unless a complete approved capture manifest with the required metadata exists.

Usage:
  python3 botserver/crates/botooxml/scripts/validate_r08_baseline_manifest.py
  python3 botserver/crates/botooxml/scripts/validate_r08_baseline_manifest.py \
      --manifest PATH --root PATH [--capture-manifest PATH]
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from r08_baseline_capture import validate_capture_manifest
from r08_baseline_common import (
    APPROVED_PROJECT_STATUS,
    CAPTURE_APPS,
    CAPTURE_FILENAME,
    CAPTURE_KINDS,
    DEFAULT_MANIFEST,
    EXPECTED_REFERENCE_KEYS,
    EXPECTED_REFERENCES,
    ROOT,
    UNVERIFIED_NATIVE_BROWSER,
    UNVERIFIED_PROJECT_STATUS,
    VERIFIED_NATIVE_BROWSER,
    ValidationError,
    require_hex64,
    resolve_under_root,
    sha256_file,
)


def parse_manifest(manifest_path: Path) -> dict:
    try:
        text = manifest_path.read_text(encoding="utf-8")
    except OSError as error:
        raise ValidationError(f"cannot read manifest {manifest_path}: {error}") from error
    references: list[dict] = []
    project_statuses: list[str] = []
    native_values: list[str] = []
    for line_no, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        fields: dict[str, str] = {}
        for token in line.split():
            if "=" not in token:
                raise ValidationError(
                    f"manifest line {line_no} has malformed token {token!r}"
                )
            key, value = token.split("=", 1)
            if key in fields:
                raise ValidationError(
                    f"manifest line {line_no} repeats field {key!r}"
                )
            fields[key] = value
        if line.startswith("app=project"):
            if set(fields) != {"app", "status"}:
                raise ValidationError(
                    f"manifest line {line_no} project status must contain only "
                    "app and status"
                )
            project_statuses.append(fields["status"])
        elif "native_browser" in fields:
            if set(fields) != {"native_browser"}:
                raise ValidationError(
                    f"manifest line {line_no} native_browser must be standalone"
                )
            native_values.append(fields["native_browser"])
        elif "path" in fields or "sha256" in fields:
            if set(fields) != {"app", "case", "path", "sha256"}:
                raise ValidationError(
                    f"manifest line {line_no} reference must contain exactly "
                    "app, case, path and sha256"
                )
            references.append(fields)
        else:
            raise ValidationError(
                f"manifest line {line_no} is not a recognized R08 metadata line"
            )
    if len(project_statuses) != 1:
        raise ValidationError("manifest must contain exactly one project status line")
    if len(native_values) != 1:
        raise ValidationError("manifest must contain exactly one native_browser line")
    if len(references) != len(EXPECTED_REFERENCES):
        raise ValidationError(
            f"manifest must record {len(EXPECTED_REFERENCES)} PNG references, "
            f"found {len(references)}"
        )
    seen = set()
    for entry in references:
        key = (
            entry["app"],
            entry["case"],
            entry["path"],
            entry["sha256"],
        )
        if key in seen:
            raise ValidationError(f"duplicate reference entry for {entry['path']}")
        seen.add(key)
        if key not in EXPECTED_REFERENCE_KEYS:
            raise ValidationError(
                "reference entry does not match the pinned R08 manifest: "
                f"app={entry['app']} case={entry['case']} path={entry['path']}"
            )
    if seen != EXPECTED_REFERENCE_KEYS:
        missing = EXPECTED_REFERENCE_KEYS - seen
        raise ValidationError(
            f"manifest is missing {len(missing)} pinned reference entries"
        )
    return {
        "text": text,
        "references": references,
        "project_status": project_statuses[0],
        "native_browser": native_values[0],
    }


def validate_reference_files(references: list[dict], root: Path) -> list[dict]:
    verified: list[dict] = []
    for entry in references:
        rel = entry["path"]
        if not rel.startswith("botsampledocs/cases/renders/") or not rel.endswith(".png"):
            raise ValidationError(
                f"reference path must be an approved botsampledocs render PNG: {rel}"
            )
        expected = require_hex64(entry["sha256"], f"sha256 for {rel}")
        path = resolve_under_root(root, rel, f"reference {rel}")
        actual = sha256_file(path)
        if actual != expected:
            raise ValidationError(
                f"reference digest mismatch for {rel}: manifest {expected}, actual {actual}"
            )
        verified.append(
            {"app": entry["app"], "case": entry["case"], "path": rel, "sha256": actual}
        )
    return verified


def validate(
    manifest_path: Path,
    root: Path,
    capture_manifest_path: Path | None = None,
) -> dict:
    manifest = parse_manifest(manifest_path)
    references = validate_reference_files(manifest["references"], root)
    project_status = manifest["project_status"]
    native_browser = manifest["native_browser"]
    if project_status not in (UNVERIFIED_PROJECT_STATUS, APPROVED_PROJECT_STATUS):
        raise ValidationError(f"unknown project status: {project_status}")
    if native_browser not in (UNVERIFIED_NATIVE_BROWSER, VERIFIED_NATIVE_BROWSER):
        raise ValidationError(f"unknown native_browser state: {native_browser}")
    capture_path = (
        capture_manifest_path
        if capture_manifest_path is not None
        else manifest_path.parent / CAPTURE_FILENAME
    )
    capture_summary: dict | None = None
    if native_browser == UNVERIFIED_NATIVE_BROWSER:
        if project_status != UNVERIFIED_PROJECT_STATUS:
            raise ValidationError(
                f"{UNVERIFIED_NATIVE_BROWSER} requires "
                f"app=project status={UNVERIFIED_PROJECT_STATUS}"
            )
        if "NOT Microsoft Office native renders" not in manifest["text"]:
            raise ValidationError(
                "unverified manifest must state it is NOT Microsoft Office native renders"
            )
        if "NOT browser captures" not in manifest["text"]:
            raise ValidationError(
                "unverified manifest must state it is NOT browser captures"
            )
        if capture_path.is_file():
            try:
                existing = json.loads(capture_path.read_text(encoding="utf-8"))
            except (OSError, json.JSONDecodeError) as error:
                raise ValidationError(
                    f"cannot parse capture manifest {capture_path}: {error}"
                ) from error
            if (
                isinstance(existing, dict)
                and existing.get("status") == "approved"
                and existing.get("captures")
            ):
                raise ValidationError(
                    "manifest claims unverified state but an approved capture "
                    f"manifest exists at {capture_path}"
                )
    else:
        if project_status != APPROVED_PROJECT_STATUS:
            raise ValidationError(
                f"native_browser=verified requires "
                f"app=project status={APPROVED_PROJECT_STATUS}"
            )
        capture_summary = validate_capture_manifest(root, capture_path)
    return {
        "manifest": str(manifest_path),
        "root": str(root),
        "references_verified": len(references),
        "reference_paths": sorted(item["path"] for item in references),
        "project_status": project_status,
        "native_browser": native_browser,
        "capture_manifest": capture_summary,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Validate the offline R08 inert baseline manifest (#4715)."
    )
    parser.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--capture-manifest", type=Path, default=None)
    args = parser.parse_args(argv)
    try:
        result = validate(args.manifest, args.root, args.capture_manifest)
    except ValidationError as error:
        sys.stderr.write(f"r08-baseline: FAIL: {error}\n")
        return 1
    print("r08-baseline: OK")
    print(
        f"- references: {result['references_verified']}/{len(EXPECTED_REFERENCES)} "
        "digests match the approved inert manifest"
    )
    print(f"- project status: {result['project_status']}")
    print(f"- native_browser: {result['native_browser']}")
    if result["capture_manifest"] is None:
        print("- capture manifest: not approved (no native/browser capture claimed)")
    else:
        summary = result["capture_manifest"]
        print(
            f"- capture manifest: approved ({summary['captures']} captures, "
            f"{summary['app_kind_pairs']} app/kind pairs verified)"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())

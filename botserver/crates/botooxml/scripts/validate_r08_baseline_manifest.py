#!/usr/bin/env python3
"""Deterministic offline R08 baseline manifest validator (#4715).

Checks the inert reference manifest without network, cargo, browser or native
Office. It verifies the seven pinned PNG digests (six LibreOffice oracles plus
the inert project Gantt fixture oracle and its metadata), keeps the
project/native/browser approval state honest, and rejects false
``native_browser=verified`` claims unless a complete approved capture manifest
with the required metadata exists.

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

from r08_baseline_capture import (
    PNG_SIGNATURE,
    validate_capture_manifest,
    validate_changed_regions,
    validate_fonts,
    validate_png_reference,
    validate_tolerance,
    validate_viewport,
)
from r08_baseline_common import (
    APPROVED_PROJECT_STATUS,
    CAPTURE_APPS,
    CAPTURE_FILENAME,
    CAPTURE_KINDS,
    DEFAULT_MANIFEST,
    EXPECTED_REFERENCE_KEYS,
    EXPECTED_REFERENCES,
    INERT_PROJECT_STATUS,
    PROJECT_ORACLE_METADATA,
    REFERENCE_PATH_PREFIXES,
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
        if set(fields) == {"app", "status"} and fields["app"] == "project":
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
        if not any(rel.startswith(prefix) for prefix in REFERENCE_PATH_PREFIXES) or not rel.endswith(".png"):
            raise ValidationError(
                f"reference path must be an approved R08 render PNG: {rel}"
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


PROJECT_ORACLE_RELATIVE = (
    "botserver/crates/botooxml/tests/fixtures/4715/project_gantt_render_oracle.json"
)
PROJECT_REFERENCE_RELATIVE = (
    "botsampledocs/project/renders/PROJECT-XML-01/gantt-no-edit.png"
)


def validate_project_oracle_metadata(root: Path) -> dict:
    path = root / PROJECT_ORACLE_RELATIVE
    if not path.is_file():
        raise ValidationError(
            f"project inert render oracle metadata is missing: {PROJECT_ORACLE_RELATIVE}"
        )
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise ValidationError(f"cannot parse project oracle metadata: {error}") from error
    if not isinstance(document, dict):
        raise ValidationError("project oracle metadata must be a JSON object")
    if document.get("schema_version") != 1:
        raise ValidationError("project oracle metadata schema_version must be 1")
    if document.get("issue") != 4715:
        raise ValidationError("project oracle metadata issue must be 4715")
    if document.get("status") != "inert-project-gantt-fixture-oracle":
        raise ValidationError(
            "project oracle metadata must declare status=inert-project-gantt-fixture-oracle"
        )
    for flag in (
        "native_office_evidence",
        "native_microsoft_project_evidence",
        "product_preview_evidence",
    ):
        if document.get(flag) is not False:
            raise ValidationError(
                f"project oracle metadata must keep {flag}=false"
            )
    source = document.get("source_fixture")
    if not isinstance(source, dict):
        raise ValidationError("project oracle metadata source_fixture must be an object")
    if source.get("path") != "botsampledocs/project/PROJECT-XML-01.xml":
        raise ValidationError("project oracle metadata source_fixture.path is not pinned")
    source_path = resolve_under_root(root, source.get("path"), "project source_fixture")
    source_sha = require_hex64(
        source.get("sha256"), "project oracle metadata source_fixture.sha256"
    )
    if sha256_file(source_path) != source_sha:
        raise ValidationError("project oracle source fixture digest mismatch")
    for field in ("renderer", "build", "locale", "timezone"):
        if not isinstance(document.get(field), str) or not document[field].strip():
            raise ValidationError(f"project oracle metadata missing {field}")
    if not isinstance(document.get("scale"), (int, float)) or isinstance(
        document.get("scale"), bool
    ) or document["scale"] <= 0:
        raise ValidationError("project oracle metadata scale must be positive")
    validate_fonts(document.get("fonts"), "project oracle")
    validate_viewport(document.get("viewport"), "project oracle")
    validate_tolerance(document.get("tolerance"), "project oracle")
    reference = validate_png_reference(
        root, document.get("reference_png"), "project oracle reference_png"
    )
    if reference["path"] != PROJECT_REFERENCE_RELATIVE:
        raise ValidationError(
            "project oracle reference_png.path must be the approved project render PNG"
        )
    damaged = document.get("damaged_comparison")
    if not isinstance(damaged, dict):
        raise ValidationError("project oracle damaged_comparison must be an object")
    if not isinstance(damaged.get("mutation"), dict):
        raise ValidationError("project oracle damaged_comparison.mutation must be an object")
    candidate = validate_png_reference(
        root,
        damaged.get("damaged_candidate_png"),
        "project oracle damaged_candidate_png",
    )
    validate_changed_regions(
        damaged.get("changed_regions"), "project oracle damaged_comparison"
    )
    regions = damaged.get("changed_regions")
    if not regions:
        raise ValidationError(
            "project oracle damaged comparison must record a changed region"
        )
    if damaged.get("changed_pixels", 0) <= 0:
        raise ValidationError(
            "project oracle damaged comparison must record changed pixels"
        )
    return {
        "reference_sha256": reference["sha256"],
        "damaged_sha256": candidate["sha256"],
    }


def validate(
    manifest_path: Path,
    root: Path,
    capture_manifest_path: Path | None = None,
) -> dict:
    manifest = parse_manifest(manifest_path)
    references = validate_reference_files(manifest["references"], root)
    project_status = manifest["project_status"]
    native_browser = manifest["native_browser"]
    if project_status not in (
        UNVERIFIED_PROJECT_STATUS,
        INERT_PROJECT_STATUS,
        APPROVED_PROJECT_STATUS,
    ):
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
        if project_status != INERT_PROJECT_STATUS:
            raise ValidationError(
                f"{UNVERIFIED_NATIVE_BROWSER} requires "
                f"app=project status={INERT_PROJECT_STATUS} with an inert project "
                "render reference (none-approved-render-baseline is stale because "
                "the manifest records a project reference)"
            )
        if "NOT Microsoft Office native renders" not in manifest["text"]:
            raise ValidationError(
                "unverified manifest must state it is NOT Microsoft Office native renders"
            )
        if "NOT browser product-preview captures" not in manifest["text"]:
            raise ValidationError(
                "unverified manifest must state it is NOT browser product-preview captures"
            )
        oracle = validate_project_oracle_metadata(root)
        if oracle["reference_sha256"] != next(
            entry["sha256"]
            for entry in references
            if entry["app"] == "project" and entry["case"] == "PROJECT-XML-01"
        ):
            raise ValidationError(
                "project oracle metadata reference digest does not match manifest"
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

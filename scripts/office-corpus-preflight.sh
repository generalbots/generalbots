#!/usr/bin/env bash
# Deterministic offline preflight/certification audit for the #4245 Office
# fidelity corpus. Validates manifest pins, workday catalog structure and
# hashes, per-case result reports, matrix schema/status enums, reconciliation
# evidence, and that native/product stages are not falsely marked passed.
#
# Usage:
#   scripts/office-corpus-preflight.sh [--root DIR] [--report FILE]
#
# With no --report, the JSON report is written to stdout. Exit 0 when ok=true,
# 1 when the corpus/matrix fails validation, 2 on usage or unreadable input.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$script_dir/.." && pwd)"
report=""

usage() {
  cat <<'USAGE'
usage: scripts/office-corpus-preflight.sh [--root DIR] [--report FILE]

  --root DIR     repository root (default: parent of this script)
  --report FILE  write the JSON report to FILE in addition to stdout
  -h, --help     show this help
USAGE
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --root)
      if [ "$#" -lt 2 ]; then
        echo "office-corpus-preflight: --root requires a value" >&2
        exit 2
      fi
      root="$2"
      shift 2
      ;;
    --root=*)
      root="${1#--root=}"
      shift
      ;;
    --report|--json)
      if [ "$#" -lt 2 ]; then
        echo "office-corpus-preflight: $1 requires a value" >&2
        exit 2
      fi
      report="$2"
      shift 2
      ;;
    --report=*|--json=*)
      report="${1#*=}"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "office-corpus-preflight: unrecognized argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [ ! -d "$root" ]; then
  echo "office-corpus-preflight: root directory not found: $root" >&2
  exit 2
fi

exec python3 - "$root" "$report" <<'PY'
import hashlib
import json
import pathlib
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
import zipfile

ROOT = pathlib.Path(sys.argv[1]).resolve()
REPORT_PATH = sys.argv[2] if len(sys.argv) > 2 else ""

LIFECYCLE_STAGES = [
    "open_verified",
    "round_trip_verified",
    "protected_read_only",
    "native_desktop_reopen",
    "product_open_edit_save",
]
EXPECTED_OUTCOMES = [
    "open verified",
    "round-trip verified",
    "protected read-only",
    "failed",
    "not run",
]
EXPECTED_FAILURE_STATUSES = [
    "failed",
    "not run",
    "fixed-offline-pending-product-reverify",
]
SHA_RE = re.compile(r"^[0-9a-f]{64}$")
COMMIT_RE = re.compile(r"^[0-9a-f]{40}$")

errors = []
warnings = []
checked = {
    "pinned_files": 0,
    "manifest_cases": 0,
    "negative_controls": 0,
    "catalog_templates": 0,
    "catalog_office_entries": 0,
    "results_reports": 0,
    "matrix_cases": 0,
    "offline_fixes": 0,
    "commit_evidence_paths": 0,
}


def err(message):
    errors.append(str(message))


def warn(message):
    warnings.append(str(message))


def read_text(path):
    try:
        return path.read_text(encoding="utf-8")
    except OSError as error:
        err(f"cannot read {path}: {error}")
        return None


def read_json(path, label):
    text = read_text(path)
    if text is None:
        return None
    try:
        return json.loads(text)
    except json.JSONDecodeError as error:
        err(f"invalid JSON in {label}: {error}")
        return None


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    return sha256_bytes(path.read_bytes())


def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def require(condition, message):
    if not condition:
        err(message)
    return condition


def require_str(obj, key, label):
    value = obj.get(key) if isinstance(obj, dict) else None
    if not isinstance(value, str) or not value:
        err(f"{label}: missing non-empty string {key}")
        return ""
    return value


def require_u64(obj, key, label):
    value = obj.get(key) if isinstance(obj, dict) else None
    if not is_int(value) or value < 0:
        err(f"{label}: missing non-negative integer {key}")
        return None
    return value


def require_bool(obj, key, label):
    value = obj.get(key) if isinstance(obj, dict) else None
    if not isinstance(value, bool):
        err(f"{label}: missing boolean {key}")
        return None
    return value


def require_array(obj, key, label):
    value = obj.get(key) if isinstance(obj, dict) else None
    if not isinstance(value, list):
        err(f"{label}: {key} is not an array")
        return []
    return value


def require_obj(obj, key, label):
    value = obj.get(key) if isinstance(obj, dict) else None
    if not isinstance(value, dict):
        err(f"{label}: {key} is not an object")
        return {}
    return value


def verify_pins(value, label, root=ROOT):
    if isinstance(value, dict):
        path_value = value.get("path")
        sha_value = value.get("sha256")
        if isinstance(path_value, str) and isinstance(sha_value, str):
            if path_value.startswith(("botsampledocs/", "bottemplates/", "bottest/")):
                checked["pinned_files"] += 1
                if path_value.startswith("/") or ".." in pathlib.PurePosixPath(path_value).parts:
                    err(f"{label}: unsafe pinned path {path_value}")
                elif not SHA_RE.match(sha_value):
                    err(f"{label}: invalid SHA-256 pin for {path_value}")
                else:
                    path = root / path_value
                    if not path.is_file():
                        err(f"{label}: missing pinned file {path_value}")
                    else:
                        actual = sha256_file(path)
                        if actual != sha_value:
                            err(
                                f"{label}: hash mismatch for {path_value}: "
                                f"expected {sha_value}, actual {actual}"
                            )
            if is_int(value.get("bytes")) and path_value in value:
                path = root / path_value
                if path.is_file() and path.stat().st_size != value["bytes"]:
                    err(
                        f"{label}: byte length mismatch for {path_value}: "
                        f"expected {value['bytes']}, actual {path.stat().st_size}"
                    )
        for key, child in value.items():
            verify_pins(child, f"{label}.{key}", root)
    elif isinstance(value, list):
        for index, child in enumerate(value):
            verify_pins(child, f"{label}[{index}]", root)


def rel_owner(rel_part):
    if rel_part == "_rels/.rels":
        return ""
    if "/_rels/" in rel_part and rel_part.endswith(".rels"):
        parent, tail = rel_part.rsplit("/_rels/", 1)
        return f"{parent}/{tail[:-5]}"
    return rel_part


def external_relationships(zip_path):
    found = []
    with zipfile.ZipFile(zip_path) as archive:
        for name in archive.namelist():
            if not name.endswith(".rels"):
                continue
            data = archive.read(name)
            try:
                tree = ET.fromstring(data)
            except ET.ParseError as error:
                err(f"{zip_path}: invalid relationship XML {name}: {error}")
                continue
            for node in tree:
                tag = node.tag.rsplit("}", 1)[-1]
                if tag != "Relationship":
                    continue
                mode = node.attrib.get("TargetMode", "")
                if mode != "External":
                    continue
                rel_type = node.attrib.get("Type", "")
                found.append(
                    {
                        "owner": rel_owner(name),
                        "id": node.attrib.get("Id", ""),
                        "type_suffix": "/" + rel_type.rsplit("/", 1)[-1] if rel_type else "",
                        "target": node.attrib.get("Target", ""),
                        "target_mode": mode,
                    }
                )
    return found


def verify_manifest_case_structures(manifest):
    cases = require_array(manifest, "cases", "manifest")
    combined = 0
    starters = 0
    seen = set()
    for transaction in cases:
        cid = require_str(transaction, "id", "manifest.case")
        if cid:
            require(cid not in seen, f"manifest: duplicate case id {cid}")
            seen.add(cid)
        label = cid or "manifest.case"
        role = require_str(transaction, "role", label)
        if role == "combined-complex-case":
            combined += 1
        elif role == "pinned-starter-no-edit-control":
            starters += 1
        else:
            err(f"{label}: unexpected role {role}")
        issues = require_array(transaction, "issues", label)
        require(4245 in issues, f"{label}: issues must include 4245")
        checks = require_array(transaction, "required_checks", label)
        require(bool(checks), f"{label}: required_checks is empty")
        for check in checks:
            check_issue = require_u64(check, "issue", f"{label}.required_check")
            require(
                check_issue in issues,
                f"{label}: required check issue {check_issue} missing from issues",
            )
            require_str(check, "check", f"{label}.required_check")
        source = require_obj(transaction, "source", label)
        source_rel = require_str(source, "local_path", f"{label}.source")
        source_sha = require_str(source, "sha256", f"{label}.source")
        require(
            SHA_RE.match(source_sha),
            f"{label}: source sha256 is not a 64-hex digest",
        )
        source_path = ROOT / source_rel
        if not source_path.is_file():
            err(f"{label}: missing source fixture {source_rel}")
        else:
            actual = sha256_file(source_path)
            require(
                actual == source_sha,
                f"{label}: source hash mismatch expected {source_sha}, actual {actual}",
            )
            require_u64(source, "bytes", f"{label}.source")
            if is_int(source.get("bytes")):
                require(
                    source_path.stat().st_size == source["bytes"],
                    f"{label}: source byte length mismatch",
                )
            try:
                with zipfile.ZipFile(source_path) as archive:
                    names = set(archive.namelist())
                    for name in names:
                        info = archive.getinfo(name)
                        if info.file_size > 0:
                            archive.read(name)
                    structure = require_obj(transaction, "expected_structure", label)
                    required_parts = require_array(structure, "required_parts", f"{label}.structure")
                    require(bool(required_parts), f"{label}: required_parts is empty")
                    for part in required_parts:
                        require(
                            isinstance(part, str) and part in names,
                            f"{label}: required part {part!r} missing from package",
                        )
                    for rel in require_array(
                        structure, "required_relationships", f"{label}.structure"
                    ):
                        target = require_str(rel, "target", f"{label}.relationship")
                        owner = require_str(rel, "owner", f"{label}.relationship")
                        require(
                            owner in names and target in names,
                            f"{label}: relationship owner {owner} or target {target} missing",
                        )
                    actual_external = external_relationships(source_path)
                    expected_external = require_array(
                        structure, "external_relationships", f"{label}.structure"
                    )
                    normalized_expected = []
                    for item in expected_external:
                        normalized_expected.append(
                            {
                                "owner": require_str(item, "owner", f"{label}.external"),
                                "id": require_str(item, "id", f"{label}.external"),
                                "type_suffix": require_str(
                                    item, "type_suffix", f"{label}.external"
                                ),
                                "target": require_str(item, "target", f"{label}.external"),
                                "target_mode": require_str(
                                    item, "target_mode", f"{label}.external"
                                ),
                            }
                        )
                    require(
                        sorted(actual_external, key=lambda item: (item["owner"], item["id"]))
                        == sorted(
                            normalized_expected,
                            key=lambda item: (item["owner"], item["id"]),
                        ),
                        f"{label}: external relationships differ from manifest declaration",
                    )
            except zipfile.BadZipFile as error:
                err(f"{label}: invalid OOXML zip package: {error}")

        expected = require_obj(transaction, "expected_structure", label)
        require(
            isinstance(expected.get("counts"), dict),
            f"{label}: expected_structure.counts missing",
        )
        native_expected = require_obj(transaction, "native_expected", label)
        require(
            "pending" in require_str(native_expected, "status", f"{label}.native_expected"),
            f"{label}: native_expected status must stay pending",
        )
        visual = require_obj(transaction, "visual", label)
        require(
            "pending"
            in require_str(visual, "approval_scope", f"{label}.visual").lower(),
            f"{label}: visual approval_scope must disclose pending native review",
        )
        results = require_obj(transaction, "results", label)
        for key in [
            "open_verified",
            "round_trip_verified",
            "protected_read_only",
            "native_reopen",
            "product_open_edit_save",
        ]:
            require(
                require_str(results, key, f"{label}.results") == "not run",
                f"{label}: manifest results.{key} must stay not run",
            )
        require(
            require_bool(results, "failed", f"{label}.results") is not True,
            f"{label}: manifest results.failed must stay false",
        )
        for key in [
            "offline_structure_verified",
            "offline_unmodified_semantic",
            "offline_render_evidence",
        ]:
            require(
                require_str(results, key, f"{label}.results") == "pass",
                f"{label}: manifest results.{key} must be pass",
            )
        require(
            require_str(results, "offline_report", f"{label}.results")
            == f"botsampledocs/results/{manifest.get('revision')}/{cid}.json",
            f"{label}: manifest offline_report path mismatch",
        )
    require(combined == 3, f"manifest: expected 3 combined cases, got {combined}")
    require(starters == 3, f"manifest: expected 3 starter controls, got {starters}")
    require(len(cases) == 6, f"manifest: expected 6 cases, got {len(cases)}")
    checked["manifest_cases"] = len(cases)


def verify_manifest(manifest):
    label = "manifest"
    require_u64(manifest, "schema_version", label)
    require(manifest.get("schema_version") == 1, "manifest: schema_version must be 1")
    require_str(manifest, "corpus", label) == "botsampledocs" or err(
        "manifest: corpus must be botsampledocs"
    )
    revision = require_str(manifest, "revision", label)
    require(
        re.match(r"^\d{4}-\d{2}-\d{2}\.\d+$", revision) is not None,
        f"manifest: unexpected revision format {revision!r}",
    )
    require_u64(manifest, "issue", label) == 4246 or err("manifest: issue must be 4246")
    require_u64(manifest, "epic", label) == 4245 or err("manifest: epic must be 4245")
    require(
        require_str(manifest, "status", label) == "offline-verified-native-pending",
        "manifest: status must stay offline-verified-native-pending",
    )
    cache = require_obj(manifest, "cache_resolution", label)
    require(
        require_str(cache, "environment_variable", "manifest.cache") == "BOTSAMPLEDOCS_CACHE",
        "manifest.cache: environment_variable mismatch",
    )
    require(
        require_str(cache, "missing_behavior", "manifest.cache") == "fail-explicitly",
        "manifest.cache: missing_behavior must stay fail-explicitly",
    )
    implemented = require_str(cache, "implemented_in", "manifest.cache")
    require(
        bool(implemented) and (ROOT / implemented).is_file(),
        f"manifest.cache: implemented_in file missing: {implemented}",
    )
    provenance = require_obj(manifest, "provenance", label)
    require_bool(provenance, "personal_metadata_stripped", "manifest.provenance") is True or err(
        "manifest.provenance: personal_metadata_stripped must be true"
    )
    origin = require_obj(provenance, "combined_fixture_origin", "manifest.provenance")
    require(
        require_str(origin, "kind", "manifest.origin") == "deterministic-synthetic-ooxml",
        "manifest.origin: kind must stay deterministic-synthetic-ooxml",
    )
    require_bool(origin, "native_desktop_authored", "manifest.origin") is False or err(
        "manifest.origin: native_desktop_authored must be false"
    )
    require(
        require_str(origin, "native_desktop_reopen", "manifest.origin") == "not-run",
        "manifest.origin: native_desktop_reopen must stay not-run",
    )
    require(
        require_str(provenance, "native_desktop_roundtrip", "manifest.provenance").startswith(
            "not-run-native-microsoft-office"
        ),
        "manifest.provenance: native_desktop_roundtrip must stay not-run",
    )
    verify_pins(manifest, "manifest")
    verify_manifest_case_structures(manifest)

    controls = require_array(manifest, "negative_controls", label)
    require(bool(controls), "manifest: negative_controls is empty")
    control_ids = set()
    for control in controls:
        cid = require_str(control, "id", "manifest.negative_control")
        require(cid not in control_ids, f"manifest: duplicate negative control {cid}")
        control_ids.add(cid)
        require_str(control, "format", cid)
        mutation = require_obj(control, "mutation", cid)
        require_str(mutation, "kind", f"{cid}.mutation")
        source = require_obj(control, "source", cid)
        if source.get("local_path") is None:
            require(
                "local_path" in source,
                f"{cid}: generated control must declare null local_path",
            )
        else:
            rel = require_str(source, "local_path", f"{cid}.source")
            sha = require_str(source, "sha256", f"{cid}.source")
            require(SHA_RE.match(sha), f"{cid}: invalid negative-control sha256")
            if rel and not (ROOT / rel).is_file():
                err(f"{cid}: missing negative-control source {rel}")
    checked["negative_controls"] = len(controls)
    return revision


def verify_fallback_catalog(manifest):
    fallback = require_obj(manifest, "fallback_language_corpus", "manifest")
    archive_rel = require_str(fallback, "local_archive_path", "fallback")
    catalog_rel = require_str(fallback, "local_catalog_path", "fallback")
    archive_path = ROOT / archive_rel
    catalog_path = ROOT / catalog_rel
    for path, rel, key in [
        (archive_path, archive_rel, "archive_sha256"),
        (catalog_path, catalog_rel, "catalog_sha256"),
    ]:
        expected = require_str(fallback, key, "fallback")
        if not path.is_file():
            err(f"fallback: missing {rel}")
        elif SHA_RE.match(expected) and sha256_file(path) != expected:
            err(f"fallback: SHA-256 mismatch for {rel}")
    catalog = read_json(catalog_path, "workday catalog")
    if catalog is None:
        return
    templates = require_obj(catalog, "templates", "catalog")
    checked["catalog_templates"] = len(templates)
    require(len(templates) == 10, f"catalog: expected 10 templates, got {len(templates)}")
    try:
        archive = zipfile.ZipFile(archive_path)
    except (OSError, zipfile.BadZipFile) as error:
        err(f"fallback: cannot open archive {archive_rel}: {error}")
        return
    with archive:
        names = set(archive.namelist())
        office_paths = set()
        counts = {"docx": 0, "xlsx": 0, "pptx": 0}
        for group, template in templates.items():
            locales = require_obj(template, "locales", f"catalog.{group}")
            for locale, files in locales.items():
                if not isinstance(files, dict):
                    err(f"catalog.{group}.{locale}: locale entries must be an object")
                    continue
                for role, info in files.items():
                    rel = require_str(info, "path", f"catalog.{group}.{locale}.{role}")
                    expected = require_str(info, "sha256", f"catalog.{group}.{locale}.{role}")
                    lower = rel.lower()
                    kind = (
                        "docx"
                        if lower.endswith(".docx")
                        else "xlsx"
                        if lower.endswith(".xlsx")
                        else "pptx"
                        if lower.endswith(".pptx")
                        else None
                    )
                    if kind is None:
                        continue
                    require(rel not in office_paths, f"catalog: duplicate office path {rel}")
                    office_paths.add(rel)
                    zip_name = f"bottemplates/sample-workday/{rel}"
                    if zip_name not in names:
                        err(f"catalog: archive missing member {zip_name}")
                        continue
                    data = archive.read(zip_name)
                    require(
                        SHA_RE.match(expected) is not None,
                        f"catalog: invalid sha256 for {rel}",
                    )
                    actual = sha256_bytes(data)
                    require(
                        actual == expected,
                        f"catalog: hash mismatch for {zip_name}: expected {expected}, actual {actual}",
                    )
                    counts[kind] += 1
        for entry in sorted(names):
            lower = entry.lower()
            if not lower.endswith((".docx", ".xlsx", ".pptx")):
                continue
            rel = entry.removeprefix("bottemplates/sample-workday/")
            require(
                rel in office_paths,
                f"catalog: archive office member absent from catalog: {rel}",
            )
    checked["catalog_office_entries"] = len(office_paths)
    expected_office = require_u64(fallback, "office_entries", "fallback")
    require(
        expected_office == len(office_paths),
        f"fallback: office_entries says {expected_office}, catalog has {len(office_paths)}",
    )
    for key, kind in [
        ("docx_entries", "docx"),
        ("xlsx_entries", "xlsx"),
        ("pptx_entries", "pptx"),
    ]:
        expected = require_u64(fallback, key, "fallback")
        require(
            expected == counts[kind],
            f"fallback: {key} says {expected}, catalog has {counts[kind]}",
        )
    require(
        counts == {"docx": 100, "xlsx": 100, "pptx": 0},
        f"catalog: unexpected workday office mix {counts}",
    )


def verify_project_manifest():
    path = ROOT / "botsampledocs/project/manifest.json"
    if not path.is_file():
        err("project manifest missing: botsampledocs/project/manifest.json")
        return
    data = read_json(path, "project manifest")
    if data is None:
        return
    require(data.get("corpus") == "botsampledocs-project", "project manifest: corpus mismatch")
    require_str(data, "revision", "project manifest")
    verify_pins(data, "project manifest")
    for case in require_array(data, "cases", "project manifest"):
        cid = require_str(case, "id", "project.case")
        source = require_obj(case, "source", cid)
        rel = require_str(source, "local_path", f"{cid}.source")
        xml_path = ROOT / rel
        if xml_path.is_file():
            try:
                root_name = ET.fromstring(xml_path.read_bytes()).tag.rsplit("}", 1)[-1]
                expected_root = require_str(
                    require_obj(case, "expected_structure", cid),
                    "required_root",
                    f"{cid}.expected_structure",
                )
                require(
                    root_name == expected_root,
                    f"{cid}: Project XML root {root_name} != {expected_root}",
                )
            except ET.ParseError as error:
                err(f"{cid}: invalid Project XML: {error}")


def verify_results(manifest, matrix_cases):
    revision = manifest.get("revision")
    by_id = {}
    for row in matrix_cases:
        if isinstance(row, dict) and isinstance(row.get("id"), str):
            by_id[row["id"]] = row
    for case in manifest.get("cases", []):
        cid = case.get("id", "case")
        artifacts = case.get("results_artifacts", {})
        report_rel = require_str(artifacts, "report", f"{cid}.results_artifacts")
        report_path = ROOT / report_rel
        if not report_path.is_file():
            err(f"{cid}: missing result report {report_rel}")
            continue
        report = read_json(report_path, f"result report {cid}")
        if report is None:
            continue
        checked["results_reports"] += 1
        require(report.get("revision") == revision, f"{cid}: report revision mismatch")
        require(report.get("case_id") == cid, f"{cid}: report case_id mismatch")
        require(report.get("format") == case.get("format"), f"{cid}: report format mismatch")
        require(report.get("role") == case.get("role"), f"{cid}: report role mismatch")
        require(report.get("issues") == case.get("issues"), f"{cid}: report issues mismatch")
        require(
            report.get("required_checks") == case.get("required_checks"),
            f"{cid}: report required_checks mismatch",
        )
        source = case.get("source", {})
        report_source = report.get("source", {})
        require(
            report_source.get("path") == source.get("local_path"),
            f"{cid}: report source path mismatch",
        )
        require(
            report_source.get("sha256") == source.get("sha256"),
            f"{cid}: report source sha mismatch",
        )
        require(report.get("known_failures") == [], f"{cid}: report known_failures must stay empty")
        unmodified = report.get("unmodified", {})
        require(unmodified.get("input_sha256") == source.get("sha256"), f"{cid}: unmodified input")
        unmodified_rel = require_str(
            artifacts, "unmodified_output", f"{cid}.results_artifacts"
        )
        require(
            unmodified.get("output_path") == unmodified_rel,
            f"{cid}: unmodified output path mismatch",
        )
        if (ROOT / unmodified_rel).is_file():
            actual = sha256_file(ROOT / unmodified_rel)
            require(
                actual == unmodified.get("output_sha256"),
                f"{cid}: unmodified output hash mismatch",
            )
        else:
            err(f"{cid}: missing unmodified output {unmodified_rel}")
        semantic = unmodified.get("semantic_compare", {})
        require(semantic.get("status") == "pass", f"{cid}: unmodified semantic must pass")
        require(semantic.get("deltas_count") == 0, f"{cid}: unmodified deltas_count must be 0")
        require(semantic.get("deltas") == [], f"{cid}: unmodified deltas must be empty")
        render = unmodified.get("render_evidence", {})
        require(render.get("status") == "pass", f"{cid}: render evidence must pass")
        require(bool(render.get("tool")), f"{cid}: render tool missing")
        pages = render.get("unmodified", {}).get("pdf_pages")
        require(is_int(pages) and pages > 0, f"{cid}: render pdf_pages must be positive")
        checks = render.get("checks", {})
        require(checks.get("pdf_export_succeeded") is True, f"{cid}: pdf export check must pass")
        require(
            checks.get("page_count_positive_and_stable") is True,
            f"{cid}: page stability check must pass",
        )
        native = unmodified.get("native_reopen", {})
        require(native.get("status") == "not run", f"{cid}: native reopen must stay not run")
        require(bool(native.get("reason")), f"{cid}: native not-run reason missing")
        require(
            unmodified.get("product_path", {}).get("status") == "not run",
            f"{cid}: report product path must stay not run",
        )
        stage_status = unmodified.get("stage_status", {})
        for stage in ["open_verified", "round_trip_verified", "protected_read_only"]:
            require(
                stage_status.get(stage) == "not run",
                f"{cid}: report stage_status.{stage} must stay not run",
            )
        require(stage_status.get("failed") is False, f"{cid}: report stage failed must be false")
        row = by_id.get(cid)
        if row is not None:
            require(
                row.get("unmodified_output_sha256") == unmodified.get("output_sha256"),
                f"{cid}: matrix/report unmodified hash mismatch",
            )
        if case.get("role") == "combined-complex-case":
            edited_rel = require_str(artifacts, "edited_output", f"{cid}.results_artifacts")
            edited = report.get("edited", {})
            require(edited.get("input_sha256") == source.get("sha256"), f"{cid}: edited input")
            require(edited.get("output_path") == edited_rel, f"{cid}: edited output path mismatch")
            if (ROOT / edited_rel).is_file():
                actual = sha256_file(ROOT / edited_rel)
                require(
                    actual == edited.get("output_sha256"),
                    f"{cid}: edited output hash mismatch",
                )
            else:
                err(f"{cid}: missing edited output {edited_rel}")
            edit_semantic = edited.get("semantic_compare", {})
            require(
                edit_semantic.get("status") == "pass",
                f"{cid}: edited semantic must pass",
            )
            require(
                edit_semantic.get("allowed_deltas") == case.get("edit", {}).get("allowed_deltas"),
                f"{cid}: edited allowed_deltas mismatch",
            )
            require(
                edit_semantic.get("deltas_count") == 0 and edit_semantic.get("deltas") == [],
                f"{cid}: edited semantic deltas must be empty",
            )
            require(
                edited.get("render_evidence", {}).get("status") == "pass",
                f"{cid}: edited render evidence must pass",
            )
            if row is not None:
                require(
                    row.get("edited_output_sha256") == edited.get("output_sha256"),
                    f"{cid}: matrix/report edited hash mismatch",
                )
        else:
            require(
                report.get("edited", {}).get("status") == "not applicable",
                f"{cid}: starter edited stage must be not applicable",
            )
            if row is not None:
                require(
                    row.get("edited_output_sha256") is None,
                    f"{cid}: starter edited_output_sha256 must be null",
                )


def verify_offline_fixes(matrix):
    fixes = require_array(matrix, "offline_fixes", "matrix")
    require(bool(fixes), "matrix: offline_fixes is empty")
    ids = set()
    has_git = (ROOT / ".git").exists()
    if not has_git:
        warn("git metadata unavailable; commit evidence existence is checked only against working-tree paths")
    for fix in fixes:
        fid = require_str(fix, "id", "offline_fix")
        require(fid not in ids, f"offline_fix: duplicate id {fid}")
        ids.add(fid)
        require(
            require_str(fix, "status", fid) == "verified-offline",
            f"{fid}: status must stay verified-offline",
        )
        require_str(fix, "scope", fid)
        require_str(fix, "summary", fid)
        require_str(fix, "note", fid)
        commits = require_array(fix, "commits", fid)
        require(bool(commits), f"{fid}: no commits listed")
        for commit in commits:
            require(
                isinstance(commit, str) and COMMIT_RE.match(commit) is not None,
                f"{fid}: commit must be a full 40-hex SHA: {commit!r}",
            )
        evidence = require_array(fix, "commit_evidence", fid)
        require(bool(evidence), f"{fid}: no commit_evidence")
        for item in evidence:
            commit = require_str(item, "commit", f"{fid}.commit_evidence")
            require(commit in commits, f"{fid}: evidence commit {commit} not in commits")
            paths = require_array(item, "paths", f"{fid}.commit_evidence")
            require(bool(paths), f"{fid}: commit_evidence has no paths")
            if has_git:
                result = subprocess.run(
                    ["git", "-C", str(ROOT), "cat-file", "-e", f"{commit}^{{commit}}"],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                if result.returncode != 0:
                    err(f"{fid}: cited commit is not present in this checkout: {commit}")
                    continue
            for path in paths:
                require(
                    isinstance(path, str) and bool(path),
                    f"{fid}: evidence path must be a non-empty string",
                )
                if not isinstance(path, str) or not path:
                    continue
                checked["commit_evidence_paths"] += 1
                if not (ROOT / path).is_file():
                    err(f"{fid}: evidence path missing from working tree: {path}")
                if has_git:
                    result = subprocess.run(
                        ["git", "-C", str(ROOT), "cat-file", "-e", f"{commit}:{path}"],
                        capture_output=True,
                        text=True,
                        check=False,
                    )
                    if result.returncode != 0:
                        err(f"{fid}: path {path} is not present in cited commit {commit}")
        require_bool(fix, "product_verified", fid) is False or err(
            f"{fid}: offline fix must not claim product verification"
        )
        require_bool(fix, "native_verified", fid) is False or err(
            f"{fid}: offline fix must not claim native verification"
        )
    checked["offline_fixes"] = len(fixes)
    return ids


def verify_matrix(manifest, matrix):
    label = "matrix"
    require_u64(matrix, "schema_version", label) == 1 or err("matrix: schema_version must be 1")
    require(matrix.get("corpus") == "botsampledocs", "matrix: corpus must be botsampledocs")
    require(
        matrix.get("revision") == manifest.get("revision"),
        "matrix: revision must match manifest",
    )
    require_u64(matrix, "issue", label) == 4245 or err("matrix: issue must be 4245")
    require(
        matrix.get("status") == "offline-verified-native-pending",
        "matrix: status must stay offline-verified-native-pending",
    )
    require(
        matrix.get("matrix_kind") == "per-file-per-stage",
        "matrix: matrix_kind must stay per-file-per-stage",
    )
    require(
        matrix.get("allowed_outcomes") == EXPECTED_OUTCOMES,
        "matrix: allowed_outcomes must match the five required outcomes",
    )
    require(
        matrix.get("allowed_known_failure_statuses") == EXPECTED_FAILURE_STATUSES,
        "matrix: allowed_known_failure_statuses mismatch",
    )
    claim = require_obj(matrix, "compatibility_claim", label)
    require(
        require_str(claim, "kind", "matrix.compatibility_claim") == "per-case-only",
        "matrix.compatibility_claim: kind must be per-case-only",
    )
    require_bool(claim, "blanket_format_or_percentage_claim", "matrix.compatibility_claim") is False or err(
        "matrix.compatibility_claim: blanket format/percentage claim must stay false"
    )
    require_bool(claim, "desktop_office_certified", "matrix.compatibility_claim") is False or err(
        "matrix.compatibility_claim: desktop_office_certified must stay false"
    )
    statement = require_str(claim, "statement", "matrix.compatibility_claim").lower()
    require(
        "not run" in statement and "block" in statement,
        "matrix.compatibility_claim: statement must disclose not-run and blocked stages",
    )

    manifest_cases = manifest.get("cases", [])
    matrix_cases = require_array(matrix, "cases", label)
    checked["matrix_cases"] = len(matrix_cases)
    require(
        len(matrix_cases) == len(manifest_cases) == 6,
        "matrix: must cover all six manifest cases",
    )
    manifest_by_id = {case.get("id"): case for case in manifest_cases if isinstance(case, dict)}
    seen = set()
    for row in matrix_cases:
        cid = require_str(row, "id", "matrix.case")
        require(cid not in seen, f"matrix: duplicate case id {cid}")
        seen.add(cid)
        case = manifest_by_id.get(cid)
        if case is None:
            err(f"matrix: unknown case {cid}")
            continue
        require(row.get("format") == case.get("format"), f"{cid}: matrix format mismatch")
        require(row.get("issues") == case.get("issues"), f"{cid}: matrix issues mismatch")
        require(
            row.get("required_checks") == case.get("required_checks"),
            f"{cid}: matrix required_checks mismatch",
        )
        report_rel = f"botsampledocs/results/{manifest.get('revision')}/{cid}.json"
        require(row.get("result_report") == report_rel, f"{cid}: result_report mismatch")
        source_sha = case.get("source", {}).get("sha256")
        require(row.get("input_sha256") == source_sha, f"{cid}: input_sha256 mismatch")
        require(
            row.get("unmodified_output_sha256") == source_sha,
            f"{cid}: unmodified_output_sha256 mismatch",
        )
        require(isinstance(row.get("known_failures"), list), f"{cid}: known_failures must be a list")
        require(row.get("known_failures") == [], f"{cid}: matrix known_failures must stay empty")
        stages = require_obj(row, "stages", cid)
        structure = require_obj(stages, "structure_verification", cid)
        require(
            structure.get("status") == "PASS" and bool(structure.get("evidence")),
            f"{cid}: structure_verification must be PASS with evidence",
        )
        unmodified = require_obj(stages, "unmodified_offline_semantic", cid)
        require(
            unmodified.get("status") == "PASS" and unmodified.get("minimal_diff") == [],
            f"{cid}: unmodified_offline_semantic must be PASS with empty minimal_diff",
        )
        edited = require_obj(stages, "edited_offline_semantic", cid)
        role = case.get("role")
        if role == "combined-complex-case":
            require(edited.get("status") == "PASS", f"{cid}: edited semantic must be PASS")
            require(
                edited.get("allowed_deltas") == case.get("edit", {}).get("allowed_deltas"),
                f"{cid}: edited allowed_deltas mismatch",
            )
            require(row.get("edited_output_sha256") is not None, f"{cid}: edited hash missing")
        else:
            require(
                edited.get("status") == "not applicable" and bool(edited.get("reason")),
                f"{cid}: starter edited stage must be not applicable with reason",
            )
            require(row.get("edited_output_sha256") is None, f"{cid}: starter edited hash must be null")
        render = require_obj(stages, "libreoffice_render", cid)
        require(render.get("status") == "PASS", f"{cid}: libreoffice_render must be PASS")
        require(
            is_int(render.get("unmodified_pages")) and render.get("unmodified_pages", 0) > 0,
            f"{cid}: libreoffice_render unmodified_pages must be positive",
        )
        require_bool(stages, "failed", cid) is False or err(
            f"{cid}: offline stages.failed must stay false"
        )
        for stage in LIFECYCLE_STAGES:
            value = stages.get(stage)
            if value != "not run":
                err(
                    f"{cid}: lifecycle stage {stage} must stay 'not run' in this offline "
                    f"matrix (got {value!r}); native/product stages must not be marked pass"
                )

    manifest_controls = manifest.get("negative_controls", [])
    matrix_controls = require_array(matrix, "negative_controls", label)
    require(
        len(matrix_controls) == len(manifest_controls) and len(matrix_controls) > 0,
        "matrix: negative_controls count mismatch",
    )
    manifest_controls_by_id = {
        control.get("id"): control for control in manifest_controls if isinstance(control, dict)
    }
    seen_controls = set()
    for row in matrix_controls:
        cid = require_str(row, "id", "matrix.negative_control")
        require(cid not in seen_controls, f"matrix: duplicate negative control {cid}")
        seen_controls.add(cid)
        control = manifest_controls_by_id.get(cid)
        if control is None:
            err(f"matrix: unknown negative control {cid}")
            continue
        require(row.get("format") == control.get("format"), f"{cid}: negative control format")
        require(row.get("expected") == "rejected", f"{cid}: expected must be rejected")
        require(
            row.get("mutation_kind") == control.get("mutation", {}).get("kind"),
            f"{cid}: negative control mutation_kind mismatch",
        )
        require(bool(row.get("evidence")), f"{cid}: negative control evidence missing")
    require(
        seen_controls == set(manifest_controls_by_id),
        "matrix: negative_controls ids differ from manifest",
    )

    combined = 0
    starters = 0
    structure_pass = 0
    unmodified_pass = 0
    edited_pass = 0
    render_pass = 0
    native_verified = 0
    product_verified = 0
    data_loss_failures = 0
    for row in matrix_cases:
        cid = row.get("id", "matrix.case")
        stages = row.get("stages", {})
        if stages.get("structure_verification", {}).get("status") == "PASS":
            structure_pass += 1
        if stages.get("unmodified_offline_semantic", {}).get("status") == "PASS":
            unmodified_pass += 1
        edited_status = stages.get("edited_offline_semantic", {}).get("status")
        if edited_status == "PASS":
            edited_pass += 1
            combined += 1
        elif edited_status == "not applicable":
            starters += 1
        if stages.get("libreoffice_render", {}).get("status") == "PASS":
            render_pass += 1
        if stages.get("native_desktop_reopen") == "verified":
            native_verified += 1
        if stages.get("product_open_edit_save") == "verified":
            product_verified += 1
        if stages.get("failed") is True or bool(row.get("known_failures")):
            data_loss_failures += 1
    summary = require_obj(matrix, "summary", label)
    expected_summary = {
        "cases_total": len(matrix_cases),
        "combined_cases_total": combined,
        "starter_controls_total": starters,
        "offline_structure_passed": structure_pass,
        "offline_unmodified_semantic_passed": unmodified_pass,
        "offline_edited_semantic_passed": edited_pass,
        "offline_libreoffice_render_passed": render_pass,
        "native_desktop_verified": native_verified,
        "product_route_verified": product_verified,
        "individual_data_loss_failures": data_loss_failures,
    }
    for key, expected in expected_summary.items():
        actual = require_u64(summary, key, "matrix.summary")
        require(actual == expected, f"summary.{key}: says {actual}, rows compute {expected}")
    require(
        summary.get("native_desktop_verified") == 0,
        "summary.native_desktop_verified must stay 0 in the offline matrix",
    )
    require(
        summary.get("product_route_verified") == 0,
        "summary.product_route_verified must stay 0 in the offline matrix",
    )
    require_bool(summary, "blanket_percentage_override", "matrix.summary") is False or err(
        "matrix.summary: blanket_percentage_override must stay false"
    )

    covered = set()
    for entry in require_array(matrix, "unverified_stages", label):
        stages = require_array(entry, "stages", "matrix.unverified_stages")
        require(bool(stages), "matrix.unverified_stages: entry has no stages")
        require(bool(require_str(entry, "reason", "matrix.unverified_stages")), "empty reason")
        cases = require_array(entry, "cases", "matrix.unverified_stages")
        require(bool(cases), "matrix.unverified_stages: entry has no cases")
        for case_id in cases:
            require(
                case_id in manifest_by_id,
                f"matrix.unverified_stages: unknown case {case_id!r}",
            )
            for stage in stages:
                require(
                    stage in LIFECYCLE_STAGES,
                    f"matrix.unverified_stages: unknown stage {stage!r}",
                )
                covered.add((case_id, stage))
    for row in matrix_cases:
        cid = row.get("id", "matrix.case")
        stages = row.get("stages", {})
        for stage in LIFECYCLE_STAGES:
            if stages.get(stage) == "not run":
                require(
                    (cid, stage) in covered,
                    f"{cid}: not-run stage {stage} is not declared in unverified_stages",
                )

    offline_fix_ids = verify_offline_fixes(matrix)

    known = require_array(matrix, "known_failures", label)
    require(bool(known), "matrix: known_failures must not be empty")
    reconciled_offline = 0
    still_failed = 0
    native_not_run = 0
    for failure in known:
        fid = require_str(failure, "id", "known_failure")
        status = require_str(failure, "status", fid)
        require(status in EXPECTED_FAILURE_STATUSES, f"{fid}: unexpected status {status}")
        if status == "failed":
            still_failed += 1
        elif status == "not run":
            native_not_run += 1
        elif status == "fixed-offline-pending-product-reverify":
            reconciled_offline += 1
        require_bool(failure, "blocks_certification", fid) is True or err(
            f"{fid}: recorded blocker must set blocks_certification true"
        )
        require(bool(require_str(failure, "detail", fid)), f"{fid}: empty detail")
        require(bool(require_str(failure, "evidence", fid)), f"{fid}: empty evidence")
        if "case" in failure:
            require(
                failure.get("case") in manifest_by_id,
                f"{fid}: unknown case {failure.get('case')!r}",
            )
        if "related_issues" in failure:
            require(
                isinstance(failure.get("related_issues"), list),
                f"{fid}: related_issues must be an array",
            )
        reconciliation = failure.get("reconciliation")
        if status == "fixed-offline-pending-product-reverify":
            require(
                isinstance(reconciliation, dict),
                f"{fid}: reconciled failure needs framework reconciliation object",
            )
        if isinstance(reconciliation, dict):
            if status == "fixed-offline-pending-product-reverify":
                require(
                    reconciliation.get("status") == status,
                    f"{fid}: reconciliation status mismatch",
                )
            fixes = require_array(reconciliation, "offline_fixes", f"{fid}.reconciliation")
            require(bool(fixes), f"{fid}: reconciliation has no offline_fixes")
            for fix_id in fixes:
                require(
                    fix_id in offline_fix_ids,
                    f"{fid}: reconciliation references unknown offline fix {fix_id!r}",
                )
            require_bool(
                reconciliation, "product_reverified", f"{fid}.reconciliation"
            ) is False or err(
                f"{fid}.reconciliation: must not claim product re-verification"
            )
            require_bool(
                reconciliation, "native_reverified", f"{fid}.reconciliation"
            ) is False or err(
                f"{fid}.reconciliation: must not claim native re-verification"
            )
            require(
                bool(require_str(reconciliation, "evidence", f"{fid}.reconciliation")),
                f"{fid}: reconciliation evidence missing",
            )
            require(
                bool(require_str(reconciliation, "note", f"{fid}.reconciliation")),
                f"{fid}: reconciliation note missing",
            )
    for cid in ["DOCX-AGREEMENT-01", "XLSX-CLOSE-01", "PPTX-BOARD-01"]:
        visible = any(
            failure.get("case") == cid
            and failure.get("status")
            in ("failed", "fixed-offline-pending-product-reverify")
            and failure.get("blocks_certification") is True
            for failure in known
        )
        require(
            visible,
            f"{cid}: recorded product lifecycle failure/blocker is not visible",
        )
    require(
        any(
            failure.get("stage") == "native_desktop_reopen"
            and failure.get("status") == "not run"
            and failure.get("blocks_certification") is True
            for failure in known
        ),
        "matrix: native desktop blocker must stay visible as not run",
    )
    for key, expected in [
        ("known_failures_total", len(known)),
        ("known_failures_reconciled_offline_pending_product", reconciled_offline),
        ("known_failures_still_failed", still_failed),
        ("known_failures_native_not_run", native_not_run),
        ("offline_fixes_verified", len(matrix.get("offline_fixes", []))),
    ]:
        actual = require_u64(summary, key, "matrix.summary")
        require(actual == expected, f"summary.{key}: says {actual}, rows compute {expected}")

    verify_results(manifest, matrix_cases)
    return {
        "status": matrix.get("status"),
        "revision": matrix.get("revision"),
        "known_failures": [
            {
                "id": failure.get("id"),
                "status": failure.get("status"),
                "blocks_certification": failure.get("blocks_certification"),
            }
            for failure in known
        ],
        "offline_fixes": sorted(offline_fix_ids),
    }


def main():
    report = {
        "schema_version": 1,
        "tool": "office-corpus-preflight",
        "corpus": "botsampledocs",
        "deterministic": True,
        "ok": False,
        "revision": None,
        "checked": checked,
        "matrix": {},
        "errors": errors,
        "warnings": warnings,
    }
    manifest_path = ROOT / "botsampledocs/manifest.json"
    matrix_path = ROOT / "botsampledocs/matrix.json"
    manifest = read_json(manifest_path, "botsampledocs/manifest.json")
    matrix = read_json(matrix_path, "botsampledocs/matrix.json")
    if manifest is not None:
        revision = verify_manifest(manifest)
        report["revision"] = revision
        verify_fallback_catalog(manifest)
        verify_project_manifest()
        if matrix is not None:
            report["matrix"] = verify_matrix(manifest, matrix)
    report["ok"] = not errors
    encoded = json.dumps(report, indent=2, ensure_ascii=False) + "\n"
    if REPORT_PATH:
        try:
            pathlib.Path(REPORT_PATH).write_text(encoded, encoding="utf-8")
        except OSError as error:
            print(f"office-corpus-preflight: cannot write report {REPORT_PATH}: {error}", file=sys.stderr)
            print(encoded, end="")
            return 2
    print(encoded, end="")
    return 0 if report["ok"] else 1


raise SystemExit(main())
PY

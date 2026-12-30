"""Capture approval metadata validation for the offline R08 validator (#4715)."""

from __future__ import annotations

import json
from pathlib import Path

from r08_baseline_common import (
    CAPTURE_APPS,
    CAPTURE_ENTRY_FIELDS,
    CAPTURE_KINDS,
    ValidationError,
    is_number,
    require_hex64,
    require_str,
    resolve_under_root,
    sha256_file,
)

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
TOLERANCE_FIELDS = (
    "geometry_delta_css_px",
    "allowed_antialias_delta",
    "max_changed_region_fraction",
)
REGION_FIELDS = ("bbox", "changed_pixels", "above_tolerance", "fraction", "max_delta")


def validate_png_reference(root: Path, value: object, label: str) -> dict:
    if not isinstance(value, dict):
        raise ValidationError(f"{label} must be an object with path and sha256")
    if set(value) != {"path", "sha256"}:
        raise ValidationError(f"{label} must contain exactly path and sha256")
    expected = require_hex64(value["sha256"], f"{label}.sha256")
    path = resolve_under_root(root, value["path"], f"{label}.path")
    if path.suffix.lower() != ".png":
        raise ValidationError(f"{label}.path must end with .png")
    with path.open("rb") as handle:
        if handle.read(len(PNG_SIGNATURE)) != PNG_SIGNATURE:
            raise ValidationError(f"{label}.path is not a PNG: {value['path']}")
    actual = sha256_file(path)
    if actual != expected:
        raise ValidationError(
            f"{label} digest mismatch for {value['path']}: "
            f"manifest {expected}, actual {actual}"
        )
    return {"path": value["path"], "sha256": actual}


def validate_fonts(fonts: object, label: str) -> None:
    if not isinstance(fonts, list) or not fonts:
        raise ValidationError(f"{label} fonts must be a non-empty list")
    for index, font in enumerate(fonts):
        font_label = f"{label} fonts[{index}]"
        if not isinstance(font, dict):
            raise ValidationError(f"{font_label} must be an object")
        for field in ("family", "file", "sha256"):
            if field not in font:
                raise ValidationError(f"{font_label} missing {field}")
        require_str(font["family"], f"{font_label}.family")
        require_str(font["file"], f"{font_label}.file")
        require_hex64(font["sha256"], f"{font_label}.sha256")


def validate_viewport(viewport: object, label: str) -> None:
    if not isinstance(viewport, dict) or set(viewport) != {
        "width_css_px",
        "height_css_px",
    }:
        raise ValidationError(
            f"{label} viewport must contain width_css_px and height_css_px"
        )
    for field in ("width_css_px", "height_css_px"):
        if not is_number(viewport[field]) or viewport[field] <= 0:
            raise ValidationError(f"{label} viewport.{field} must be positive")


def validate_tolerance(tolerance: object, label: str) -> None:
    if not isinstance(tolerance, dict) or set(tolerance) != set(TOLERANCE_FIELDS):
        raise ValidationError(
            f"{label} tolerance must contain {', '.join(TOLERANCE_FIELDS)}"
        )
    for field in TOLERANCE_FIELDS:
        if not is_number(tolerance[field]) or tolerance[field] < 0:
            raise ValidationError(f"{label} tolerance.{field} must be non-negative")
    if tolerance["max_changed_region_fraction"] > 1:
        raise ValidationError(
            f"{label} tolerance.max_changed_region_fraction must be <= 1"
        )


def validate_changed_regions(regions: object, label: str) -> None:
    if not isinstance(regions, list):
        raise ValidationError(f"{label} changed_regions must be a list")
    for index, region in enumerate(regions):
        region_label = f"{label} changed_regions[{index}]"
        if not isinstance(region, dict):
            raise ValidationError(f"{region_label} must be an object")
        missing = [field for field in REGION_FIELDS if field not in region]
        if missing:
            raise ValidationError(f"{region_label} missing {', '.join(missing)}")
        bbox = region["bbox"]
        if (
            not isinstance(bbox, list)
            or len(bbox) != 4
            or any(not isinstance(v, int) or isinstance(v, bool) or v < 0 for v in bbox)
            or bbox[2] == 0
            or bbox[3] == 0
        ):
            raise ValidationError(
                f"{region_label}.bbox must be [x, y, width, height] with positive size"
            )
        for field in ("changed_pixels", "above_tolerance", "max_delta"):
            value = region[field]
            if not isinstance(value, int) or isinstance(value, bool) or value < 0:
                raise ValidationError(f"{region_label}.{field} must be a non-negative int")
        if region["above_tolerance"] > region["changed_pixels"]:
            raise ValidationError(
                f"{region_label}.above_tolerance cannot exceed changed_pixels"
            )
        if region["max_delta"] > 255:
            raise ValidationError(f"{region_label}.max_delta must be <= 255")
        fraction = region["fraction"]
        if not is_number(fraction) or not 0 <= fraction <= 1:
            raise ValidationError(
                f"{region_label}.fraction must be a number between 0 and 1"
            )


def validate_capture_entry(root: Path, entry: object) -> tuple[str, str]:
    if not isinstance(entry, dict):
        raise ValidationError("capture entry must be an object")
    missing = [field for field in CAPTURE_ENTRY_FIELDS if field not in entry]
    if missing:
        raise ValidationError(
            "capture entry is missing required metadata fields: " + ", ".join(missing)
        )
    app = entry["app"]
    if app not in CAPTURE_APPS:
        raise ValidationError(f"capture app must be one of {CAPTURE_APPS}: {app!r}")
    kind = entry["kind"]
    if kind not in CAPTURE_KINDS:
        raise ValidationError(f"capture kind must be one of {CAPTURE_KINDS}: {kind!r}")
    case = require_str(entry["case"], f"capture {app}/{kind} case")
    label = f"capture {app}/{kind}/{case}"
    require_str(entry["renderer"], f"{label} renderer")
    require_str(entry["build"], f"{label} build")
    validate_fonts(entry["fonts"], label)
    require_str(entry["locale"], f"{label} locale")
    require_str(entry["timezone"], f"{label} timezone")
    scale = entry["scale"]
    if not is_number(scale) or scale <= 0:
        raise ValidationError(f"{label} scale must be a positive number")
    validate_viewport(entry["viewport"], label)
    validate_tolerance(entry["tolerance"], label)
    validate_changed_regions(entry["changed_regions"], label)
    validate_png_reference(root, entry["reference_png"], f"{label} reference_png")
    validate_png_reference(root, entry["candidate_png"], f"{label} candidate_png")
    return app, kind


def validate_capture_manifest(root: Path, capture_path: Path) -> dict:
    if not capture_path.is_file():
        raise ValidationError(
            "native_browser=verified requires an approved capture manifest at "
            f"{capture_path}"
        )
    try:
        document = json.loads(capture_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise ValidationError(
            f"cannot parse capture manifest {capture_path}: {error}"
        ) from error
    if not isinstance(document, dict):
        raise ValidationError("capture manifest must be a JSON object")
    if document.get("schema_version") != 1:
        raise ValidationError("capture manifest schema_version must be 1")
    if document.get("status") != "approved":
        raise ValidationError(
            "capture manifest status must be 'approved' for native_browser=verified"
        )
    approval = document.get("approval")
    if not isinstance(approval, dict):
        raise ValidationError("capture manifest approval must be an object")
    for field in ("issue", "approved_by", "approved_at"):
        if field not in approval or approval[field] in (None, ""):
            raise ValidationError(f"capture manifest approval missing {field}")
    captures = document.get("captures")
    if not isinstance(captures, list) or not captures:
        raise ValidationError("capture manifest captures must be a non-empty list")
    seen_entries: set[tuple[str, str, str]] = set()
    covered: set[tuple[str, str]] = set()
    for entry in captures:
        app, kind = validate_capture_entry(root, entry)
        case = entry["case"]
        key = (app, kind, case)
        if key in seen_entries:
            raise ValidationError(f"duplicate capture entry {app}/{kind}/{case}")
        seen_entries.add(key)
        covered.add((app, kind))
    required_pairs = {(app, kind) for app in CAPTURE_APPS for kind in CAPTURE_KINDS}
    missing_pairs = sorted(required_pairs - covered)
    if missing_pairs:
        rendered = ", ".join(f"{app}/{kind}" for app, kind in missing_pairs)
        raise ValidationError(
            f"capture manifest is missing required app/kind coverage: {rendered}"
        )
    return {"captures": len(captures), "app_kind_pairs": len(covered)}

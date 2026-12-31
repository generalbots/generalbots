"""Shared constants and helpers for the offline R08 baseline validator (#4715)."""

from __future__ import annotations

import hashlib
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
DEFAULT_MANIFEST = (
    ROOT
    / "botserver/crates/botooxml/tests/fixtures/4715/approved_inert_references.txt"
)
CAPTURE_FILENAME = "native_browser_captures.json"
HEX64 = re.compile(r"^[0-9a-f]{64}$")

EXPECTED_REFERENCES = (
    (
        "docs",
        "DOCX-RESUME-01",
        "botsampledocs/cases/renders/DOCX-RESUME-01/no-edit-page-1.png",
        "0712ad21efbf40223dd76dac7fc24e697056c5046c8ce33dddb19983fd8732dc",
    ),
    (
        "docs",
        "DOCX-AGREEMENT-01",
        "botsampledocs/cases/renders/DOCX-AGREEMENT-01/no-edit-page-1.png",
        "5f06a14d54d36d433c6f335ff1a5afcdbc600730e5829bf3b631293dd3410872",
    ),
    (
        "sheet",
        "XLSX-PAINEL-01",
        "botsampledocs/cases/renders/XLSX-PAINEL-01/no-edit-page-01.png",
        "350bd2efaf1a0d23914252153b0635a22b742904605d1425aa3e963ca354e2ba",
    ),
    (
        "sheet",
        "XLSX-CLOSE-01",
        "botsampledocs/cases/renders/XLSX-CLOSE-01/no-edit-page-1.png",
        "84e81f3355a25f33a4ccd450b08ac971dae508e5f5f790d1993111c499aa2c77",
    ),
    (
        "slides",
        "PPTX-NUTRITION-01",
        "botsampledocs/cases/renders/PPTX-NUTRITION-01/no-edit-page-01.png",
        "a08d61fd4cfca2b8cb309439b2207858ceeab92d445869c25c89e063b267a968",
    ),
    (
        "slides",
        "PPTX-BOARD-01",
        "botsampledocs/cases/renders/PPTX-BOARD-01/no-edit-page-1.png",
        "ab09110e2a471bfe7b60755cc158084b30107dd5833902fd2e469149bb9241ad",
    ),
    (
        "project",
        "PROJECT-XML-01",
        "botsampledocs/project/renders/PROJECT-XML-01/gantt-no-edit.png",
        "6354ab6cb7f31e93a8d36a87a2c91ac1b1c148eb1ae8d1bcc00022c4bb4a07bb",
    ),
)
EXPECTED_REFERENCE_KEYS = {
    (app, case, path, digest) for app, case, path, digest in EXPECTED_REFERENCES
}
UNVERIFIED_PROJECT_STATUS = "none-approved-render-baseline"
INERT_PROJECT_STATUS = "approved-inert-render-baseline"
APPROVED_PROJECT_STATUS = "approved-render-baseline"
UNVERIFIED_NATIVE_BROWSER = "unverified-no-approved-capture"
VERIFIED_NATIVE_BROWSER = "verified"
PROJECT_ORACLE_METADATA = (
    ROOT
    / "botserver/crates/botooxml/tests/fixtures/4715/project_gantt_render_oracle.json"
)
REFERENCE_PATH_PREFIXES = (
    "botsampledocs/cases/renders/",
    "botsampledocs/project/renders/",
)

CAPTURE_APPS = ("docs", "sheet", "slides", "project")
CAPTURE_KINDS = ("native", "browser")
CAPTURE_ENTRY_FIELDS = (
    "app",
    "case",
    "kind",
    "renderer",
    "build",
    "fonts",
    "locale",
    "timezone",
    "scale",
    "viewport",
    "tolerance",
    "changed_regions",
    "reference_png",
    "candidate_png",
)


class ValidationError(Exception):
    """Offline manifest contract violation."""


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def is_number(value: object) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def require_str(value: object, label: str) -> str:
    if not isinstance(value, str) or not value.strip():
        raise ValidationError(f"{label} must be a non-empty string")
    return value


def require_hex64(value: object, label: str) -> str:
    if not isinstance(value, str) or not HEX64.fullmatch(value):
        raise ValidationError(f"{label} must be a 64-character lowercase sha256")
    return value


def resolve_under_root(root: Path, relative: object, label: str) -> Path:
    rel = require_str(relative, label)
    rel_path = Path(rel)
    if rel_path.is_absolute():
        raise ValidationError(f"{label} must be relative to the repository root: {rel}")
    if not rel or any(part == ".." for part in rel_path.parts):
        raise ValidationError(f"{label} contains an unsafe path: {rel}")
    root_resolved = root.resolve()
    candidate = (root_resolved / rel_path).resolve()
    if not candidate.is_relative_to(root_resolved):
        raise ValidationError(f"{label} escapes the repository root: {rel}")
    if not candidate.is_file():
        raise ValidationError(f"{label} is missing: {rel}")
    return candidate

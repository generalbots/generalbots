#!/usr/bin/env python3
"""#3578 — verify the exact artifact before a release is promoted.

The publish job uploads `dist/*` with `fail_on_unmatched_files`; that only
proves the files exist. It does not prove that the bytes in `dist/` are the
bytes the manifest covers, that the manifest belongs to *this* tag and commit,
or that the combined checksum file has not drifted. A stale artifact copied
from an older run would still publish cleanly.

This script is the promotion gate:

1. `MANIFEST.json` must name the expected release and commit.
2. Every asset it lists must exist in `dist/` with the recorded size and
   SHA-256 (computed streaming, constant memory).
3. Every file in `dist/` must be listed, except the metadata files generated
   after the manifest (`sbom.cyclonedx.json`, `provenance.json`) and the
   checksum/metadata files themselves.
4. `SHA256SUMS` must list every asset with the same digest as the manifest, so
   the two independent records agree.

Any mismatch is a hard failure. Nothing is uploaded or mutated.

Usage
-----
    python3 scripts/verify_release_artifact.py \
        --dist dist \
        --manifest dist/MANIFEST.json \
        --tag v7.0.40 \
        --commit "$(git rev-parse HEAD)" \
        --allow-unlisted sbom.cyclonedx.json --allow-unlisted provenance.json

    python3 scripts/verify_release_artifact.py --self-test

Exit codes: 0 verified, 1 mismatch, 2 unreadable/invalid input.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import tempfile
from pathlib import Path

# Files that are records *about* the assets, not assets themselves.
METADATA_FILES = {"MANIFEST.json", "SHA256SUMS", "SHA256SUMS-linux", "SHA256SUMS-os",
                  "SHA256SUMS-payload", "SHA256SUMS-drive-bin", "SHA256SUMS-pythonbox",
                  "SHA256SUMS-update", "SHA256SUMS-mobile"}


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def parse_sums(path: Path) -> dict[str, str]:
    """Read `sha256  name` lines; blank lines and comments are skipped."""
    sums: dict[str, str] = {}
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            raise ValueError(f"{path}: malformed checksum line: {raw!r}")
        digest, name = parts
        name = name.lstrip("*").strip()
        if len(digest) != 64:
            raise ValueError(f"{path}: not a SHA-256 digest: {digest!r}")
        sums[name] = digest.lower()
    return sums


def verify(dist: Path, manifest_path: Path, tag: str | None, commit: str | None,
           allow_unlisted: set[str]) -> list[str]:
    errors: list[str] = []
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise ValueError(f"cannot read manifest {manifest_path}: {error}") from error

    assets = manifest.get("assets")
    if not isinstance(assets, dict) or not assets:
        raise ValueError("manifest has no `assets` object")

    if tag is not None and manifest.get("release") != tag:
        errors.append(
            f"manifest release {manifest.get('release')!r} does not match tag {tag!r}"
        )
    if commit is not None and manifest.get("commit") != commit:
        errors.append(
            f"manifest commit {manifest.get('commit')!r} does not match checked-out commit {commit!r}"
        )

    listed = set(assets)
    for name, meta in assets.items():
        path = dist / name
        if not path.is_file():
            errors.append(f"manifest lists {name}, but the file is missing")
            continue
        expected_size = meta.get("size")
        actual_size = path.stat().st_size
        if expected_size is not None and actual_size != expected_size:
            errors.append(
                f"{name}: size {actual_size} does not match manifest {expected_size}"
            )
        expected = str(meta.get("sha256", "")).lower()
        if len(expected) != 64:
            errors.append(f"{name}: manifest digest is not a SHA-256")
            continue
        actual = sha256_file(path)
        if actual != expected:
            errors.append(f"{name}: SHA-256 {actual} does not match manifest {expected}")

    on_disk = {
        path.name
        for path in dist.iterdir()
        if path.is_file() and path.name not in METADATA_FILES
    }
    unlisted = sorted(on_disk - listed - allow_unlisted)
    if unlisted:
        errors.append(f"files not covered by the manifest: {unlisted}")
    missing_allowed = sorted(allow_unlisted - on_disk)
    if missing_allowed:
        errors.append(f"allowed metadata files are missing: {missing_allowed}")

    sums_path = dist / "SHA256SUMS"
    if sums_path.is_file():
        sums = parse_sums(sums_path)
        for name in sorted(listed | allow_unlisted):
            if name in sums and name in assets:
                if sums[name] != str(assets[name].get("sha256", "")).lower():
                    errors.append(f"SHA256SUMS disagrees with MANIFEST.json for {name}")
        absent = sorted((listed | allow_unlisted) - set(sums))
        if absent:
            errors.append(f"SHA256SUMS does not cover: {absent}")
    else:
        errors.append("SHA256SUMS is missing; the combined checksum record is required")

    return errors


def self_test() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        dist = Path(tmp) / "dist"
        dist.mkdir()
        asset = dist / "generalbots-linux-x86_64.tar.gz"
        asset.write_bytes(b"release payload")
        extra = dist / "sbom.cyclonedx.json"
        extra.write_bytes(b"{}")
        manifest = {
            "schema": 1,
            "release": "v7.0.40",
            "commit": "abc123",
            "assets": {
                asset.name: {
                    "sha256": sha256_file(asset),
                    "size": asset.stat().st_size,
                }
            },
        }
        manifest_path = dist / "MANIFEST.json"
        manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
        (dist / "SHA256SUMS").write_text(
            f"{sha256_file(asset)}  {asset.name}\n{sha256_file(extra)}  {extra.name}\n",
            encoding="utf-8",
        )

        def expect_ok(label: str, errors: list[str]) -> None:
            if errors:
                raise AssertionError(f"{label} should verify: {errors}")

        def expect_fail(label: str, errors: list[str], needle: str) -> None:
            if not any(needle in error for error in errors):
                raise AssertionError(f"{label} should fail with {needle!r}: {errors}")

        expect_ok(
            "clean artifact",
            verify(dist, manifest_path, "v7.0.40", "abc123", {"sbom.cyclonedx.json"}),
        )
        expect_fail(
            "wrong tag",
            verify(dist, manifest_path, "v7.0.41", "abc123", {"sbom.cyclonedx.json"}),
            "does not match tag",
        )
        expect_fail(
            "wrong commit",
            verify(dist, manifest_path, "v7.0.40", "def456", {"sbom.cyclonedx.json"}),
            "does not match checked-out commit",
        )

        asset.write_bytes(b"tampered")
        expect_fail(
            "tampered bytes",
            verify(dist, manifest_path, "v7.0.40", "abc123", {"sbom.cyclonedx.json"}),
            "SHA-256",
        )
        asset.write_bytes(b"release payload")

        (dist / "unlisted.bin").write_bytes(b"not in manifest")
        expect_fail(
            "unlisted file",
            verify(dist, manifest_path, "v7.0.40", "abc123", {"sbom.cyclonedx.json"}),
            "not covered by the manifest",
        )
        (dist / "unlisted.bin").unlink()

        (dist / "SHA256SUMS").write_text(
            f"{'0' * 64}  {asset.name}\n{sha256_file(extra)}  {extra.name}\n",
            encoding="utf-8",
        )
        expect_fail(
            "checksum drift",
            verify(dist, manifest_path, "v7.0.40", "abc123", {"sbom.cyclonedx.json"}),
            "disagrees with MANIFEST.json",
        )

    print("verify_release_artifact: self-test ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", type=Path, help="directory holding the release assets")
    parser.add_argument("--manifest", type=Path, default=None, help="MANIFEST.json path")
    parser.add_argument("--tag", default=None, help="expected release tag (e.g. v7.0.40)")
    parser.add_argument("--commit", default=None, help="expected source commit")
    parser.add_argument(
        "--allow-unlisted",
        action="append",
        default=[],
        metavar="NAME",
        help="metadata generated after the manifest (repeatable)",
    )
    parser.add_argument("--self-test", action="store_true", help="prove the gate fails closed")
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    if args.dist is None:
        print("error: --dist is required", file=sys.stderr)
        return 2
    manifest = args.manifest or args.dist / "MANIFEST.json"
    try:
        errors = verify(
            args.dist,
            manifest,
            args.tag,
            args.commit,
            set(args.allow_unlisted),
        )
    except (OSError, ValueError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 2

    if errors:
        for error in errors:
            print(f"::error::{error}", file=sys.stderr)
        print(
            f"refusing to promote: {len(errors)} artifact mismatch(es)",
            file=sys.stderr,
        )
        return 1

    print(f"verified {manifest} against {args.dist}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

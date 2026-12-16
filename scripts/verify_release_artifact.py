#!/usr/bin/env python3
"""#3578 — verify the exact artifact before a release is promoted.

The publish job uploads `dist/*` with `fail_on_unmatched_files`; that only
proves the files exist. It does not prove that the bytes in `dist/` are the
bytes the manifest covers, that the manifest belongs to *this* tag and commit,
or that the combined checksum file has not drifted. A stale artifact copied
from an older run would still publish cleanly.

This script is the promotion gate. It fails closed unless the staged bytes, the
manifest and `TESTED.json` (the record written by the job that actually ran the
artifact) agree on the asset SHA-256, and the manifest belongs to this tag,
commit, ref, repository and CI run. Every listed asset must exist with the
recorded size and digest, every file must be covered, and `SHA256SUMS` must
agree with the manifest. Any mismatch is a hard failure: nothing is uploaded or
mutated. The provenance workflow signs `TESTED.json` with every other asset, so
the test record becomes part of the signed chain once promotion succeeds.

Usage
-----
    python3 scripts/verify_release_artifact.py --dist dist --tag v7.0.40 \
        --commit "$(git rev-parse HEAD)" --tested dist/TESTED.json \
        [--ref ...] [--repository ...] [--run-id ...] [--run-attempt ...]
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


def load_json(path: Path, label: str) -> dict:
    """Read a JSON object, raising ValueError with a promotion-safe message."""
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise ValueError(f"cannot read {label} {path}: {error}") from error
    if not isinstance(value, dict):
        raise ValueError(f"{label} {path} must contain a JSON object")
    return value


def verify(dist: Path, manifest_path: Path, tag: str | None, commit: str | None,
           allow_unlisted: set[str], ref: str | None = None,
           repository: str | None = None, run_id: str | None = None,
           run_attempt: str | None = None, tested_path: Path | None = None,
           allow_unlisted_suffix: tuple[str, ...] = (),
           allow_extra: set[str] | None = None) -> list[str]:
    errors: list[str] = []
    manifest = load_json(manifest_path, "manifest")

    assets = manifest.get("assets")
    if not isinstance(assets, dict) or not assets:
        raise ValueError("manifest has no `assets` object")

    expected_fields = (
        ("release", tag),
        ("commit", commit),
        ("ref", ref),
        ("repository", repository),
        ("run_id", run_id),
        ("run_attempt", run_attempt),
    )
    for field, expected in expected_fields:
        if expected is None:
            continue
        stated = manifest.get(field)
        if str(stated) != str(expected):
            errors.append(
                f"manifest {field} {stated!r} does not match promotion {field} {expected!r}"
            )

    # The tested-build record is what makes this a promotion gate rather than a
    # self-check: the bytes being published must be the bytes that were run.
    tested_assets: dict = {}
    if tested_path is not None:
        tested = load_json(tested_path, "tested record")
        for field in ("release", "commit", "ref", "run_id", "run_attempt"):
            if not tested.get(field):
                errors.append(f"TESTED.json does not name the {field}")
        tested_expected = {
            "release": tag if tag is not None else manifest.get("release"),
            "commit": commit if commit is not None else manifest.get("commit"),
            "ref": ref if ref is not None else manifest.get("ref"),
            "run_id": run_id if run_id is not None else manifest.get("run_id"),
            "run_attempt": (
                run_attempt if run_attempt is not None else manifest.get("run_attempt")
            ),
        }
        for field, expected in tested_expected.items():
            if expected is not None and str(tested.get(field)) != str(expected):
                errors.append(
                    f"TESTED.json {field} {tested.get(field)!r} does not match "
                    f"promotion {field} {expected!r}"
                )
        stated_assets = tested.get("assets")
        if not isinstance(stated_assets, dict) or not stated_assets:
            errors.append("TESTED.json has no `assets` object")
        else:
            tested_assets = stated_assets
            for name, digest in tested_assets.items():
                path = dist / name
                if not path.is_file():
                    errors.append(f"tested asset {name} is missing from {dist}")
                    continue
                expected = str(digest).lower()
                if len(expected) != 64 or any(char not in "0123456789abcdef" for char in expected):
                    errors.append(f"tested asset {name} has no SHA-256 in TESTED.json")
                    continue
                actual = sha256_file(path)
                if actual != expected:
                    errors.append(
                        f"{name}: tested build SHA-256 {actual} does not match record {expected}"
                    )
                meta = assets.get(name)
                if not isinstance(meta, dict):
                    errors.append(f"tested asset {name} is not covered by MANIFEST.json")
                elif str(meta.get("sha256", "")).lower() != expected:
                    errors.append(
                        f"tested asset {name} digest disagrees with MANIFEST.json"
                    )
            aliases = tested.get("aliases") or {}
            if not isinstance(aliases, dict):
                errors.append("TESTED.json `aliases` must be an object")
                aliases = {}
            for alias, source in aliases.items():
                expected = tested_assets.get(source)
                path = dist / alias
                if not isinstance(expected, str) or not path.is_file():
                    errors.append(f"tested alias {alias} is missing or has no tested source")
                elif sha256_file(path) != expected.lower():
                    errors.append(f"alias {alias} does not match tested build {source}")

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
    suffixes = tuple(allow_unlisted_suffix)
    extras = allow_extra or set()
    unlisted = sorted(
        name
        for name in on_disk - listed - allow_unlisted - extras
        if not (suffixes and name.endswith(suffixes))
    )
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
            "ref": "refs/tags/v7.0.40",
            "repository": "generalbots/generalbots",
            "run_id": "42",
            "run_attempt": "1",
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
        tested = Path(tmp) / "TESTED.json"

        def write_tested(**overrides) -> None:
            record = {
                "schema": 1,
                "release": "v7.0.40",
                "commit": "abc123",
                "ref": "refs/tags/v7.0.40",
                "run_id": "42",
                "run_attempt": "1",
                "job": "linux",
                "test": "first-run-provision",
                "assets": {asset.name: sha256_file(asset)},
            }
            record.update(overrides)
            tested.write_text(json.dumps(record), encoding="utf-8")

        write_tested()

        def run(tag: str = "v7.0.40", commit: str = "abc123", **overrides) -> list[str]:
            options = {
                "ref": "refs/tags/v7.0.40",
                "repository": "generalbots/generalbots",
                "run_id": "42",
                "run_attempt": "1",
                "tested_path": tested,
            }
            options.update(overrides)
            return verify(
                dist, manifest_path, tag, commit, {"sbom.cyclonedx.json"}, **options
            )

        def expect_ok(label: str, errors: list[str]) -> None:
            if errors:
                raise AssertionError(f"{label} should verify: {errors}")

        def expect_fail(label: str, errors: list[str], needle: str) -> None:
            if not any(needle in error for error in errors):
                raise AssertionError(f"{label} should fail with {needle!r}: {errors}")

        expect_ok("clean tested artifact", run())
        write_tested(aliases={asset.name: asset.name})
        expect_ok("tested alias copy", run())
        write_tested(aliases={"missing.tar.gz": asset.name})
        expect_fail("missing tested alias", run(), "tested alias")
        write_tested()
        expect_fail("wrong tag", run(tag="v7.0.41"), "does not match promotion release")
        expect_fail("wrong commit", run(commit="def456"), "does not match promotion commit")
        expect_fail("wrong ref", run(ref="refs/heads/main"), "does not match promotion ref")
        expect_fail("wrong run", run(run_id="99"), "does not match promotion run_id")

        write_tested(release="v7.0.41")
        expect_fail("tested tag drift", run(), "TESTED.json release")
        write_tested(run_id="99")
        expect_fail("tested run drift", run(), "TESTED.json run_id")
        write_tested(assets={asset.name: "0" * 64})
        expect_fail("tested digest drift", run(), "tested build SHA-256")
        write_tested()

        asset.write_bytes(b"tampered")
        expect_fail("tampered bytes", run(), "SHA-256")
        asset.write_bytes(b"release payload")
        write_tested()

        ghost = dist / "ghost.bin"
        ghost.write_bytes(b"not tested")
        write_tested(assets={asset.name: sha256_file(asset), "ghost.bin": sha256_file(ghost)})
        expect_fail("tested file outside manifest", run(), "not covered by MANIFEST.json")
        ghost.unlink()
        write_tested()

        (dist / "unlisted.bin").write_bytes(b"not in manifest")
        expect_fail("unlisted file", run(), "not covered by the manifest")
        (dist / "unlisted.bin").unlink()

        sidecar = dist / f"{asset.name}.sig"
        sidecar.write_bytes(b"signature")
        expect_fail("sidecar without permission", run(), "not covered by the manifest")
        expect_ok("sidecar allowed", run(allow_unlisted_suffix=(".sig",)))
        sidecar.unlink()

        trust = dist / "provenance.slsa.json"
        trust.write_bytes(b"{}")
        expect_fail("trust file without permission", run(), "not covered by the manifest")
        expect_ok("trust file allowed", run(allow_extra={"provenance.slsa.json"}))
        trust.unlink()

        # Rollback is a promotion of bytes that were already verified once: the
        # same gate must accept the old record and reject a rebuilt artifact
        # that tries to reuse it. This is the offline equivalent of re-publishing
        # a known-good release after a bad one was withdrawn.
        def stage(directory: Path, tag: str, commit: str, run_id: str,
                  payload: bytes) -> tuple[Path, Path]:
            directory.mkdir()
            staged_asset = directory / asset.name
            staged_asset.write_bytes(payload)
            staged_manifest = {
                "schema": 1,
                "release": tag,
                "commit": commit,
                "ref": f"refs/tags/{tag}",
                "repository": "generalbots/generalbots",
                "run_id": run_id,
                "run_attempt": "1",
                "assets": {
                    staged_asset.name: {
                        "sha256": sha256_file(staged_asset),
                        "size": staged_asset.stat().st_size,
                    }
                },
            }
            staged_manifest_path = directory / "MANIFEST.json"
            staged_manifest_path.write_text(json.dumps(staged_manifest), encoding="utf-8")
            (directory / "SHA256SUMS").write_text(
                f"{sha256_file(staged_asset)}  {staged_asset.name}\n",
                encoding="utf-8",
            )
            staged_tested_path = directory.parent / (directory.name + "-TESTED.json")
            staged_tested_path.write_text(json.dumps({
                "schema": 1,
                "release": tag,
                "commit": commit,
                "ref": f"refs/tags/{tag}",
                "run_id": run_id,
                "run_attempt": "1",
                "job": "linux",
                "test": "first-run-provision",
                "assets": {staged_asset.name: sha256_file(staged_asset)},
            }), encoding="utf-8")
            return staged_manifest_path, staged_tested_path

        previous = Path(tmp) / "previous"
        previous_manifest, previous_tested = stage(
            previous, "v7.0.39", "old123", "41", b"previously verified payload"
        )

        def rollback(tag: str = "v7.0.39", commit: str = "old123",
                     tested_path: Path = previous_tested) -> list[str]:
            return verify(
                previous,
                previous_manifest,
                tag,
                commit,
                set(),
                ref="refs/tags/v7.0.39",
                repository="generalbots/generalbots",
                run_id="41",
                run_attempt="1",
                tested_path=tested_path,
            )

        expect_ok("rollback to an already verified release", rollback())

        (previous / asset.name).write_bytes(b"rebuilt payload")
        expect_fail(
            "rebuilt artifact cannot reuse a prior approval",
            rollback(),
            "SHA-256",
        )

        (dist / "SHA256SUMS").write_text(
            f"{'0' * 64}  {asset.name}\n{sha256_file(extra)}  {extra.name}\n",
            encoding="utf-8",
        )
        expect_fail("checksum drift", run(), "disagrees with MANIFEST.json")

    print("verify_release_artifact: self-test ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", type=Path, help="directory holding the release assets")
    parser.add_argument("--manifest", type=Path, default=None, help="MANIFEST.json path")
    parser.add_argument("--tag", default=None, help="expected release tag (e.g. v7.0.40)")
    parser.add_argument("--commit", default=None, help="expected source commit")
    parser.add_argument("--ref", default=None, help="expected build ref ($GITHUB_REF)")
    parser.add_argument("--repository", default=None, help="expected repository")
    parser.add_argument("--run-id", default=None, help="expected CI run id")
    parser.add_argument("--run-attempt", default=None, help="expected CI run attempt")
    parser.add_argument(
        "--tested",
        type=Path,
        default=None,
        help="TESTED.json recorded by the job that exercised the artifact",
    )
    parser.add_argument(
        "--allow-unlisted",
        action="append",
        default=[],
        metavar="NAME",
        help="metadata generated after the manifest (repeatable)",
    )
    parser.add_argument(
        "--allow-unlisted-suffix",
        action="append",
        default=[],
        metavar="SUFFIX",
        help="signature sidecar suffix allowed when re-checking a signed release (repeatable)",
    )
    parser.add_argument(
        "--allow-extra",
        action="append",
        default=[],
        metavar="NAME",
        help="trust material from an earlier signing run, allowed but not required (repeatable)",
    )
    parser.add_argument("--self-test", action="store_true", help="prove the gate fails closed")
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    required = {
        "--dist": args.dist,
        "--tag": args.tag,
        "--commit": args.commit,
        "--tested": args.tested,
    }
    missing = [flag for flag, value in required.items() if not value]
    if missing:
        print(
            f"error: {', '.join(missing)} required; refusing to promote without a tested build",
            file=sys.stderr,
        )
        return 2
    manifest = args.manifest or args.dist / "MANIFEST.json"
    try:
        errors = verify(
            args.dist,
            manifest,
            args.tag,
            args.commit,
            set(args.allow_unlisted),
            ref=args.ref,
            repository=args.repository,
            run_id=args.run_id,
            run_attempt=args.run_attempt,
            tested_path=args.tested,
            allow_unlisted_suffix=tuple(args.allow_unlisted_suffix),
            allow_extra=set(args.allow_extra),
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

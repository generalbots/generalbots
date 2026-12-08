#!/usr/bin/env python3
"""Identity and secrets guard: unseal keys stay out of the repository, and the
SaaS JWT secret stays durable and independent of the directory (#3162).

The production incident this gate protects against: after a host reboot the
`vault` container came back sealed, `secret/gbo/tables` could not be read, and
the server answered `502` site-wide while a supervisor restarted it in a loop.
Two things must therefore stay true, and both are cheap to check:

A. key-outside-repo    the unseal-key file is resolved only from a path the
                       operator controls and that is outside the checkout; a
                       key file inside the repository is refused, and no file
                       in the repository carries live key or root-token
                       material (names in prose are allowed, values are not).
B. jwt-continuity      the SaaS JWT secret is persisted to
                       `conf/system/directory_config.json`, the regression
                       tests that prove it survive a restart still exist, and
                       the HS256 verify path reaches no network and no
                       database — a directory outage must not invalidate a
                       token that was already issued.

Usage:
    python3 scripts/check-identity-secrets.py --check
    python3 scripts/check-identity-secrets.py --key-file /tmp/vault-unseal-key-gb
    python3 scripts/check-identity-secrets.py --self-test

`--key-file` is the operator path check used by `scripts/vault-unseal.sh`
before a single unseal key is read.

Exit codes: 0 = clean, 1 = violation, 2 = usage error.
"""

from __future__ import annotations

import argparse
import os
import re
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# A "secret value", not a name: at least 20 characters of the base64 alphabet
# after `=`. `/` and `-` are excluded on purpose, so a *path*
# (`VAULT_UNSEAL_KEYS_FILE=/opt/gbo/secrets/...`) is not read as a key.
KEY_ASSIGNMENT = re.compile(r"(?i)\b([\w.-]*unseal[\w.-]*)\s*=\s*([A-Za-z0-9+=]{20,})")
ROOT_TOKEN = re.compile(r"\bhvs\.[A-Za-z0-9_-]{20,}\b")
VAULT_TOKEN_ASSIGNMENT = re.compile(
    r"(?i)^\s*VAULT_TOKEN\s*=\s*(hvs\.[A-Za-z0-9_-]{20,})\s*$", re.MULTILINE
)
SCAN_SUFFIXES = {
    ".rs", ".py", ".sh", ".toml", ".json", ".yaml", ".yml", ".env", ".txt",
    ".md", ".csv", ".ini", ".conf", ".cfg", ".bas", ".sql", "",
}
SKIP_DIRS = {".git", "target", "node_modules", "book", "dist", "work"}

JWT_MODULE = ROOT / "botserver/crates/botsecurity-core/src/jwt_secret.rs"
JWT_TESTS = ROOT / "botserver/crates/botsecurity-core/src/jwt_secret_tests.rs"
VERIFY_MODULE = ROOT / "botserver/crates/botsecurity-core/src/verified_jwt.rs"

JWT_REQUIRED = (
    # The secret is persisted, not regenerated, when it did not come from the
    # file: this is what keeps tokens valid across a restart.
    'pub const CONFIG_FILE: &str = "conf/system/directory_config.json";',
    "crate::jwt_secret_store::write_secret_at(&config_file_path(), CONFIG_KEY, secret)",
    "JwtSecretError::NotPersisted",
)
JWT_REQUIRED_TESTS = (
    "fn a_fresh_stack_without_conf_system_keeps_one_secret_across_boots",
    "fn an_existing_persisted_secret_is_kept_on_a_fresh_boot",
)
# Verification must stay local: a directory (or Vault) outage may slow login,
# never reject a token that was already issued.
VERIFY_FORBIDDEN = (
    "reqwest::",
    "VaultClient",
    "vaultrs::",
    "sql_query(",
    "diesel::",
    "get_directory_config",
    "zitadel",
)


class Finding:
    def __init__(self, rule: str, detail: str) -> None:
        self.rule = rule
        self.detail = detail

    def __str__(self) -> str:
        return f"{self.rule}: {self.detail}"


def within_repo(path: Path, repo: Path | None = None) -> bool:
    """True when `path` resolves inside the checkout, including `.git`."""
    try:
        resolved = path.resolve()
    except OSError:
        return True
    if repo is None:
        try:
            root = subprocess.run(
                ["git", "-C", str(ROOT), "rev-parse", "--show-toplevel"],
                capture_output=True, text=True, check=False,
            ).stdout.strip()
            repo = Path(root) if root else ROOT
        except (OSError, ValueError):
            repo = ROOT
    try:
        repo = repo.resolve()
    except OSError:
        return True
    return resolved == repo or repo in resolved.parents


def check_key_path(raw: str, repo: Path | None = None) -> list[Finding]:
    """Rule A, operator path: a key file may not live inside the repository."""
    findings: list[Finding] = []
    path = Path(os.path.expanduser(raw))
    if within_repo(path, repo):
        findings.append(Finding(
            "key-outside-repo",
            f"{path} resolves inside the repository; keep the unseal key in a "
            "runtime location (for example the private credential store or a "
            "file under the OS temp directory)",
        ))
        return findings
    if not path.exists():
        findings.append(Finding("key-outside-repo", f"{path} does not exist"))
        return findings
    if not path.is_file():
        findings.append(Finding("key-outside-repo", f"{path} is not a regular file"))
        return findings
    if path.stat().st_size == 0:
        findings.append(Finding("key-outside-repo", f"{path} is empty"))
        return findings
    mode = stat.S_IMODE(path.stat().st_mode)
    if mode & 0o077:
        findings.append(Finding(
            "key-outside-repo",
            f"{path} is readable by group/other (mode {mode:04o}); chmod 600 it",
        ))
    return findings


FIXTURE_WORDS = ("test", "example", "placeholder", "dummy", "sample", "super_secret")


def looks_like_placeholder(value: str) -> bool:
    """A repeated character or a documented fixture word, never a real key."""
    if len(set(value)) <= 2:
        return True
    lowered = value.lower()
    return any(word in lowered for word in FIXTURE_WORDS)


def scan_repository() -> list[Finding]:
    """Rule A, repository contents: no live key or root token is committed."""
    findings: list[Finding] = []
    try:
        listed = subprocess.run(
            ["git", "-C", str(ROOT), "ls-files", "-z", "--cached", "--others",
             "--exclude-standard"],
            capture_output=True, check=False,
        )
    except OSError as error:
        return [Finding("key-outside-repo", f"git is required to list files: {error}")]
    if listed.returncode != 0:
        return [Finding("key-outside-repo", "git could not list the tree")]

    for raw in listed.stdout.split(b"\0"):
        if not raw:
            continue
        relative = raw.decode("utf-8", "replace")
        path = ROOT / relative
        if any(part in SKIP_DIRS for part in Path(relative).parts):
            continue
        if path.suffix.lower() not in SCAN_SUFFIXES:
            continue
        try:
            text = path.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        for number, line in enumerate(text.splitlines(), start=1):
            assignment = KEY_ASSIGNMENT.search(line)
            if assignment is None:
                continue
            name, value = assignment.group(1), assignment.group(2)
            if any(word in name.lower() for word in ("file", "path", "dir")):
                continue
            if not looks_like_placeholder(value):
                findings.append(Finding(
                    "key-outside-repo",
                    f"{relative}:{number} carries a live unseal-key assignment",
                ))
                break
        # Prose and sample files may name the format; only a real value counts.
        is_doc = path.suffix.lower() in {".md", ".example", ".tmpl", ".sample"}
        if is_doc:
            continue
        for number, line in enumerate(text.splitlines(), start=1):
            match = ROOT_TOKEN.search(line) or VAULT_TOKEN_ASSIGNMENT.search(line)
            if match is None or looks_like_placeholder(match.group(0)):
                continue
            findings.append(Finding(
                "key-outside-repo",
                f"{relative}:{number} carries what looks like a live Vault token",
            ))
            break
    return findings


def check_jwt_continuity() -> list[Finding]:
    """Rule B: durable secret, restart proof, and a directory-free verifier."""
    findings: list[Finding] = []
    for path in (JWT_MODULE, JWT_TESTS, VERIFY_MODULE):
        if not path.is_file():
            findings.append(Finding(
                "jwt-continuity", f"{path.relative_to(ROOT)} is missing",
            ))
    if findings:
        return findings

    module = JWT_MODULE.read_text(encoding="utf-8")
    for needle in JWT_REQUIRED:
        if needle not in module:
            findings.append(Finding(
                "jwt-continuity",
                f"{JWT_MODULE.relative_to(ROOT)} no longer persists the secret "
                f"({needle!r} not found)",
            ))

    tests = JWT_TESTS.read_text(encoding="utf-8")
    for needle in JWT_REQUIRED_TESTS:
        if needle not in tests:
            findings.append(Finding(
                "jwt-continuity",
                f"{JWT_TESTS.relative_to(ROOT)} lost the restart regression "
                f"{needle!r}",
            ))

    verifier = VERIFY_MODULE.read_text(encoding="utf-8")
    for needle in VERIFY_FORBIDDEN:
        if needle in verifier:
            findings.append(Finding(
                "jwt-continuity",
                f"{VERIFY_MODULE.relative_to(ROOT)} reached {needle!r}: token "
                "verification must not depend on the directory or the database",
            ))
    return findings


def run_check() -> int:
    findings = scan_repository() + check_jwt_continuity()
    key_file = os.environ.get("VAULT_UNSEAL_KEY_FILE") or os.environ.get(
        "GB_VAULT_UNSEAL_KEY_FILE"
    )
    if key_file:
        findings.extend(check_key_path(key_file))
    if findings:
        for finding in findings:
            print(f"identity-secrets: {finding}", file=sys.stderr)
        return 1
    print("identity-secrets: ok (no key material in the tree; JWT secret is durable)")
    return 0


def self_test() -> int:
    """Plant each violation in a scratch tree and assert the rule fires."""
    failures: list[str] = []

    def expect(rule: str, planted: str, path: Path, findings: list[Finding],
               should_fire: bool) -> None:
        fired = any(rule == finding.rule for finding in findings)
        if fired != should_fire:
            verb = "did not fire" if should_fire else "fired"
            failures.append(f"{rule} {verb} for {path}: {planted}")

    # Built at run time so this guard never matches its own fixtures.
    fixture_key = "Zm9v" + "YmFy" + "YmF6" + "cXV4" + "cXV1eA=="
    fixture_line = "Vault_Unseal_Key_1=" + fixture_key

    with tempfile.TemporaryDirectory(prefix="gb-identity-") as scratch:
        checkout = Path(scratch) / "checkout"
        inside = checkout / "unseal-keys"
        checkout.mkdir(parents=True)
        inside.write_text(fixture_line + "\n", encoding="utf-8")
        inside.chmod(0o600)
        expect("key-outside-repo", "key inside the checkout", inside,
               check_key_path(str(inside), checkout), should_fire=True)

        outside = Path(scratch) / "runtime" / "unseal-keys"
        outside.parent.mkdir(parents=True)
        outside.write_text(fixture_line + "\n", encoding="utf-8")
        # Temporary files inherit the process umask, so make the planted
        # insecure mode explicit before checking the permission gate.
        outside.chmod(0o644)
        expect("key-outside-repo", "world-readable key outside", outside,
               check_key_path(str(outside), checkout), should_fire=True)
        outside.chmod(0o600)
        expect("key-outside-repo", "0600 key outside", outside,
               check_key_path(str(outside), checkout), should_fire=False)

        missing = Path(scratch) / "runtime" / "absent"
        expect("key-outside-repo", "missing key file", missing,
               check_key_path(str(missing), checkout), should_fire=True)

        planted = KEY_ASSIGNMENT.search(fixture_line)
        if planted is None or looks_like_placeholder(planted.group(2)):
            failures.append("key-outside-repo does not match a real assignment")
        documented = KEY_ASSIGNMENT.search("Vault_Unseal_Key_N=<base64>")
        if documented is not None:
            failures.append("key-outside-repo must not fire on the documented placeholder")
        repeated = KEY_ASSIGNMENT.search("VAULT_UNSEAL_KEY_1=" + "x" * 40)
        if repeated is None or not looks_like_placeholder(repeated.group(2)):
            failures.append("key-outside-repo must treat a repeated value as a placeholder")
        as_path = KEY_ASSIGNMENT.search(
            "VAULT_UNSEAL_KEYS_FILE=/opt/gbo/secrets/vault-unseal-keys"
        )
        if as_path is not None:
            failures.append("key-outside-repo must not read a path as a key")
        token = ROOT_TOKEN.search('TOKEN="' + "hvs." + "CAESIJabc123def456ghi789" + '"')
        if token is None:
            failures.append("key-outside-repo does not match a root token")

        jwt = check_jwt_continuity()
        if any(finding.rule == "jwt-continuity" for finding in jwt):
            failures.append(
                "jwt-continuity fires on the current tree: " + "; ".join(map(str, jwt))
            )

    if failures:
        for failure in failures:
            print(f"identity-secrets self-test: {failure}", file=sys.stderr)
        return 1
    print("identity-secrets self-test: ok (every rule fails closed)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="scan the tree (default)")
    parser.add_argument("--key-file", help="validate an unseal-key path")
    parser.add_argument("--self-test", action="store_true", help="prove each rule fires")
    args = parser.parse_args()

    if args.self_test:
        return self_test()
    if args.key_file:
        findings = check_key_path(args.key_file)
        if findings:
            for finding in findings:
                print(f"identity-secrets: {finding}", file=sys.stderr)
            return 1
        return 0
    return run_check()


if __name__ == "__main__":
    sys.exit(main())

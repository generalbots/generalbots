#!/usr/bin/env python3
"""Publish the built BotBook to docs.generalbots.org.

Credentials come ONLY from the environment (DOCS_DEPLOY_HOST, DOCS_DEPLOY_USER,
DOCS_DEPLOY_PASSWORD) and are never printed. The runner must have `sshpass` or
`paramiko`; this script uses paramiko so the password stays out of argv.

The 301 map is rendered here, from ``botbook/redirects.json``, by the same
generator CI checks: a stale committed snippet can never be what ships. When the
map is empty the upload is skipped and the stage script removes any stale import
instead of failing the publish.

Usage (from the repository root):
    DOCS_DEPLOY_HOST=... DOCS_DEPLOY_USER=... DOCS_DEPLOY_PASSWORD=... \
        python3 scripts/deploy_botbook.py
"""

from __future__ import annotations

import hashlib
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

import paramiko

ROOT = Path(__file__).resolve().parent.parent
BOOK = ROOT / "botbook" / "book"
TARBALL = Path("/tmp/docs-book.tar.gz")
STAGE = ROOT / "scripts" / "deploy_botbook_stage.sh"
REDIRECT_HELPER = ROOT / "scripts" / "botbook_redirect_import.sh"
REDIRECT_GENERATOR = ROOT / "scripts" / "gen_botbook_redirects.py"
REDIRECT_SNIPPET = Path("/tmp/docs-redirects.caddy")
SITE = "https://docs.generalbots.org/"


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class NoRedirect(urllib.request.HTTPRedirectHandler):
    """Return the 301 itself instead of following it."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def sample_redirect() -> tuple[str, str]:
    """One (retired, owner) pair from the map; the deploy probes the first."""
    mapping = json.loads((ROOT / "botbook" / "redirects.json").read_text(encoding="utf-8"))
    preferred = "/06-channels/storage.html"
    old = preferred if preferred in mapping else sorted(mapping)[0]
    return old, mapping[old]


def fetch_without_following(path: str) -> tuple[int, str]:
    """Status and Location of a site path, without following the hop."""
    opener = urllib.request.build_opener(NoRedirect)
    try:
        response = opener.open(SITE.rstrip("/") + path, timeout=30)
        return response.status, response.headers.get("Location", "")
    except urllib.error.HTTPError as err:
        return err.code, err.headers.get("Location", "") if err.headers else ""


def render_redirects() -> tuple[bool, bytes | None]:
    """Validate botbook/redirects.json and return the Caddy snippet.

    ``(True, None)`` means there is no map (publishing continues without
    redirects). ``(False, None)`` means the map is present but invalid: shipping
    it would publish 301s to pages nobody renders, so the caller must abort.
    """
    if not (ROOT / "botbook" / "redirects.json").is_file():
        print("deploy_botbook: no botbook/redirects.json; publishing without redirects", file=sys.stderr)
        return True, None
    result = subprocess.run(
        [sys.executable, str(REDIRECT_GENERATOR), "--print"],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        print(result.stderr.strip() or "deploy_botbook: redirect map is invalid", file=sys.stderr)
        return False, None
    payload = result.stdout.encode("utf-8")
    if not payload.strip() or not any(line.startswith("redir ") for line in result.stdout.splitlines()):
        return True, None
    REDIRECT_SNIPPET.write_bytes(payload)
    return True, payload


def fetch(url: str, attempts: int = 8) -> bytes:
    """Fetch through a short post-reload cache window."""
    last_error: Exception | None = None
    for attempt in range(attempts):
        try:
            return urllib.request.urlopen(f"{url}?verify={int(time.time())}-{attempt}", timeout=30).read()
        except Exception as error:  # pragma: no cover - network timing
            last_error = error
            time.sleep(3 * (attempt + 1))
    raise RuntimeError(f"could not fetch {url}: {last_error}")


def main() -> int:
    host = os.environ["DOCS_DEPLOY_HOST"]
    user = os.environ.get("DOCS_DEPLOY_USER", "root")
    password = os.environ["DOCS_DEPLOY_PASSWORD"]

    index = (BOOK / "index.html").read_bytes()
    local_sha = digest(index)
    pages = len(list(BOOK.rglob("*.html")))
    if pages < 780:
        print(f"deploy_botbook: only {pages} mdBook pages built", file=sys.stderr)
        return 1
    if not list(BOOK.glob("searchindex-*.js")):
        print("deploy_botbook: missing mdBook search index", file=sys.stderr)
        return 1

    ok, redirects = render_redirects()
    if not ok:
        print("deploy_botbook: redirect map is invalid; refusing to publish", file=sys.stderr)
        return 1

    subprocess.run(["tar", "-czf", str(TARBALL), "-C", str(BOOK), "."], check=True)
    client = paramiko.SSHClient()
    client.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    client.connect(host, username=user, password=password, timeout=30,
                   look_for_keys=False, allow_agent=False)
    try:
        sftp = client.open_sftp()
        sftp.put(str(TARBALL), "/tmp/docs-book.tar.gz")
        sftp.put(str(STAGE), "/tmp/deploy-botbook-stage.sh")
        sftp.put(str(REDIRECT_HELPER), "/tmp/botbook-redirect-import.sh")
        if redirects is not None:
            sftp.put(str(REDIRECT_SNIPPET), "/tmp/docs-redirects.caddy")
        sftp.close()
        remote = [
            "chmod +x /tmp/deploy-botbook-stage.sh",
            "sudo incus file push /tmp/docs-book.tar.gz proxy/tmp/docs-book.tar.gz",
            "sudo incus file push /tmp/deploy-botbook-stage.sh proxy/tmp/deploy-botbook-stage.sh",
            "sudo incus file push /tmp/botbook-redirect-import.sh proxy/tmp/botbook-redirect-import.sh",
        ]
        if redirects is not None:
            remote.append("sudo incus file push /tmp/docs-redirects.caddy proxy/tmp/docs-redirects.caddy")
        remote.append("sudo incus exec proxy -- bash /tmp/deploy-botbook-stage.sh")
        _stdin, stdout, stderr = client.exec_command(" && ".join(remote), timeout=300)
        output = stdout.read().decode("utf-8", "replace")
        errors = stderr.read().decode("utf-8", "replace")
        code = stdout.channel.recv_exit_status()
        print(output, end="")
        if errors.strip():
            print("[remote stderr]", errors.strip()[:400], file=sys.stderr)
        if code:
            return code
    finally:
        client.close()

    deployed = fetch(SITE)
    if digest(deployed) != local_sha:
        print("deploy_botbook: deployed index does not match local build", file=sys.stderr)
        return 1

    # Verify the new edition portal and one page from each book, not only the
    # legacy root. A partially swapped tree must not pass as a successful publish.
    for path in ("books/", "lite/en/", "standard/en/", "ops/en/", "dev/en/"):
        data = fetch(SITE + path)
        if b"<html" not in data.lower():
            print(f"deploy_botbook: {path} did not return HTML", file=sys.stderr)
            return 1

    print(f"deploy_botbook: verified {local_sha}")

    if redirects is None:
        print("deploy_botbook: no redirect map shipped; skipped the 301 check")
        return 0
    old, expected = sample_redirect()
    status, location = fetch_without_following(old)
    if status != 301 or not location.endswith(expected):
        print(
            f"deploy_botbook: {old} returned {status} -> {location or '(none)'}, "
            f"expected 301 -> {expected}",
            file=sys.stderr,
        )
        return 1
    print(f"deploy_botbook: {old} -> {location} (301)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

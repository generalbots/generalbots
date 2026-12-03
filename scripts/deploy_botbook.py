#!/usr/bin/env python3
"""Publish the built BotBook to docs.generalbots.org.

Credentials come ONLY from the environment (DOCS_DEPLOY_HOST, DOCS_DEPLOY_USER,
DOCS_DEPLOY_PASSWORD) and are never printed. The runner must have `sshpass` or
`paramiko`; this script uses paramiko so the password stays out of argv.

Usage (from the repository root):
    DOCS_DEPLOY_HOST=... DOCS_DEPLOY_USER=... DOCS_DEPLOY_PASSWORD=... \
        python3 scripts/deploy_botbook.py
"""

from __future__ import annotations

import hashlib
import os
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import paramiko

ROOT = Path(__file__).resolve().parent.parent
BOOK = ROOT / "botbook" / "book"
TARBALL = Path("/tmp/docs-book.tar.gz")
STAGE = ROOT / "scripts" / "deploy_botbook_stage.sh"
SITE = "https://docs.generalbots.org/"


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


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

    subprocess.run(["tar", "-czf", str(TARBALL), "-C", str(BOOK), "."], check=True)
    client = paramiko.SSHClient()
    client.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    client.connect(host, username=user, password=password, timeout=30,
                   look_for_keys=False, allow_agent=False)
    try:
        sftp = client.open_sftp()
        sftp.put(str(TARBALL), "/tmp/docs-book.tar.gz")
        sftp.put(str(STAGE), "/tmp/deploy-botbook-stage.sh")
        sftp.close()
        command = (
            "chmod +x /tmp/deploy-botbook-stage.sh && "
            "sudo incus file push /tmp/docs-book.tar.gz proxy/tmp/docs-book.tar.gz && "
            "sudo incus file push /tmp/deploy-botbook-stage.sh proxy/tmp/deploy-botbook-stage.sh && "
            "sudo incus exec proxy -- bash /tmp/deploy-botbook-stage.sh"
        )
        _stdin, stdout, stderr = client.exec_command(command, timeout=300)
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
    return 0


if __name__ == "__main__":
    sys.exit(main())

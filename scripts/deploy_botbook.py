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
import urllib.request
from pathlib import Path

import paramiko

ROOT = Path(__file__).resolve().parent.parent
BOOK = ROOT / "botbook" / "book"
TARBALL = Path("/tmp/docs-book.tar.gz")
STAGE = ROOT / "scripts" / "deploy_botbook_stage.sh"
REDIRECTS = ROOT / "botbook" / "redirects.caddy"
SITE = "https://docs.generalbots.org/"


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def main() -> int:
    host = os.environ["DOCS_DEPLOY_HOST"]
    user = os.environ.get("DOCS_DEPLOY_USER", "root")
    password = os.environ["DOCS_DEPLOY_PASSWORD"]

    index = (BOOK / "index.html").read_bytes()
    local_sha = digest(index)
    pages = len(list(BOOK.rglob("*.html")))
    if pages < 790:
        print(f"deploy_botbook: only {pages} pages built", file=sys.stderr)
        return 1
    if not REDIRECTS.is_file():
        print("deploy_botbook: missing redirects.caddy; run gen_botbook_redirects.py", file=sys.stderr)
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
        sftp.put(str(REDIRECTS), "/tmp/docs-redirects.caddy")
        sftp.close()
        command = (
            "chmod +x /tmp/deploy-botbook-stage.sh && "
            "sudo incus file push /tmp/docs-book.tar.gz proxy/tmp/docs-book.tar.gz && "
            "sudo incus file push /tmp/deploy-botbook-stage.sh proxy/tmp/deploy-botbook-stage.sh && "
            "sudo incus file push /tmp/docs-redirects.caddy proxy/tmp/docs-redirects.caddy && "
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

    deployed = urllib.request.urlopen(SITE, timeout=30).read()
    if digest(deployed) != local_sha:
        print("deploy_botbook: deployed index does not match local build", file=sys.stderr)
        return 1
    print(f"deploy_botbook: verified {local_sha}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

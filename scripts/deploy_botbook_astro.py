#!/usr/bin/env python3
"""Publish the built Astro BotBook (botbook/site/dist) to docs.generalbots.org.

Credentials come ONLY from the environment (DOCS_DEPLOY_HOST, DOCS_DEPLOY_USER,
DOCS_DEPLOY_PASSWORD) and are never printed; the password stays out of argv.

Usage (from the repository root):
    DOCS_DEPLOY_HOST=... DOCS_DEPLOY_USER=... DOCS_DEPLOY_PASSWORD=... \
        python3 scripts/deploy_botbook_astro.py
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
DIST = ROOT / "botbook" / "site" / "dist"
TARBALL = Path("/tmp/docs-book-astro.tar.gz")
STAGE = ROOT / "scripts" / "deploy_botbook_astro_stage.sh"
SITE = "https://docs.generalbots.org/"

# Pages the publish must be able to serve before and after the swap.
REQUIRED = [
    "",
    "lite/en/",
    "lite/en/00-start-here/what-gb-lite-is.html",
    "standard/en/",
    "ops/en/",
    "dev/en/",
    "reference/index.html",
    "01-getting-started/overview.html",
    "assets/screen-atlas/en/lite-drive.svg",
]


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

    if not (DIST / "index.html").is_file():
        print("deploy_botbook_astro: no dist/index.html; run npm run build", file=sys.stderr)
        return 1
    index = (DIST / "index.html").read_bytes()
    local_sha = digest(index)
    pages = len(list(DIST.rglob("*.html")))
    if pages < 1000:
        print(f"deploy_botbook_astro: only {pages} pages built", file=sys.stderr)
        return 1
    if not (DIST / "pagefind" / "pagefind.js").is_file():
        print("deploy_botbook_astro: missing Pagefind index", file=sys.stderr)
        return 1
    for path in ("lite/en/index.html", "standard/en/index.html", "ops/en/index.html",
                 "dev/en/index.html", "reference/index.html", "01-getting-started/overview.html"):
        if not (DIST / path).is_file():
            print(f"deploy_botbook_astro: missing {path}", file=sys.stderr)
            return 1

    subprocess.run(["tar", "-czf", str(TARBALL), "-C", str(DIST), "."], check=True)
    client = paramiko.SSHClient()
    client.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    client.connect(host, username=user, password=password, timeout=30,
                   look_for_keys=False, allow_agent=False)
    try:
        sftp = client.open_sftp()
        sftp.put(str(TARBALL), "/tmp/docs-book.tar.gz")
        sftp.put(str(STAGE), "/tmp/deploy-botbook-astro-stage.sh")
        sftp.close()
        remote = " && ".join([
            "chmod +x /tmp/deploy-botbook-astro-stage.sh",
            "sudo incus file push /tmp/docs-book.tar.gz proxy/tmp/docs-book.tar.gz",
            "sudo incus file push /tmp/deploy-botbook-astro-stage.sh proxy/tmp/deploy-botbook-astro-stage.sh",
            "sudo incus exec proxy -- bash /tmp/deploy-botbook-astro-stage.sh",
        ])
        _stdin, stdout, stderr = client.exec_command(remote, timeout=300)
        print(stdout.read().decode("utf-8", "replace"), end="")
        errors = stderr.read().decode("utf-8", "replace")
        code = stdout.channel.recv_exit_status()
        if errors.strip():
            print("[remote stderr]", errors.strip()[:400], file=sys.stderr)
        if code:
            return code
    finally:
        client.close()

    deployed = fetch(SITE)
    if digest(deployed) != local_sha:
        print("deploy_botbook_astro: deployed index does not match local build", file=sys.stderr)
        return 1
    for path in REQUIRED:
        data = fetch(SITE + path)
        if path.endswith(".svg"):
            if b"<svg" not in data.lower():
                print(f"deploy_botbook_astro: {path} did not return SVG", file=sys.stderr)
                return 1
            continue
        if b"<html" not in data.lower():
            print(f"deploy_botbook_astro: {path} did not return HTML", file=sys.stderr)
            return 1
    print(f"deploy_botbook_astro: verified {local_sha} across {len(REQUIRED)} routes")
    return 0


if __name__ == "__main__":
    sys.exit(main())

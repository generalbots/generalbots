#!/usr/bin/env python3
"""Check that every HTTP(S) link in every README.md returns HTTP 200.

Exit 1 when a link fails. Localhost/example/template URLs are skipped; URLs that
cannot be fetched by CI (for example Cloudflare challenge pages) belong in
.github/readme-links-allowlist.txt with a comment explaining why.
"""
from __future__ import annotations

import collections
import concurrent.futures
import html
import pathlib
import re
import subprocess
import sys
import time
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parent.parent
ALLOWLIST_PATH = ROOT / ".github" / "readme-links-allowlist.txt"
SKIP_DIRS = {".git", "target", "node_modules"}
SKIP_HOSTS = {
    "localhost",
    "127.0.0.1",
    "0.0.0.0",
    "::1",
    "example.com",
    "example.org",
    "example.net",
}
FENCED_CODE_RE = re.compile(r"```.*?```", re.S)
INLINE_CODE_RE = re.compile(r"`[^`\n]*`")
MARKDOWN_LINK_RE = re.compile(
    r"!?\[[^\]]*\]\(([^)\s]+)(?:\s+[\"'][^\"']*[\"'])?\)"
)
HTML_ATTR_RE = re.compile(r'(?:href|src)\s*=\s*["\']([^"\']+)["\']', re.I)
BARE_URL_RE = re.compile(r'(?<![("])https?://[^\s<>"\')\]]+')
USER_AGENT = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/120.0 Safari/537.36"
)


def load_allowlist() -> set[str]:
    if not ALLOWLIST_PATH.exists():
        return set()
    allowed: set[str] = set()
    for raw in ALLOWLIST_PATH.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line and not line.startswith("#"):
            allowed.add(line)
    return allowed


def readme_files() -> list[pathlib.Path]:
    files: list[pathlib.Path] = []
    for path in ROOT.rglob("README.md"):
        if any(part in SKIP_DIRS for part in path.relative_to(ROOT).parts):
            continue
        files.append(path)
    return sorted(files)


def extract_urls(path: pathlib.Path) -> set[str]:
    text = path.read_text(encoding="utf-8", errors="replace")
    text = FENCED_CODE_RE.sub("", text)
    text = INLINE_CODE_RE.sub("", text)
    found: set[str] = set()

    for match in MARKDOWN_LINK_RE.finditer(text):
        found.add(match.group(1).strip("<>"))
    for match in HTML_ATTR_RE.finditer(text):
        found.add(match.group(1).strip())
    for match in BARE_URL_RE.finditer(text):
        found.add(match.group(0).rstrip(".,;:"))

    urls: set[str] = set()
    for url in found:
        url = html.unescape(url).strip()
        if url.startswith(("http://", "https://")):
            urls.add(url)
    return urls


def skip_reason(url: str, allowlist: set[str]) -> str | None:
    if url in allowlist:
        return "allowlisted"
    parsed = urllib.parse.urlparse(url)
    if parsed.scheme not in ("http", "https"):
        return "non-http"
    host = (parsed.hostname or "").lower()
    if host in SKIP_HOSTS:
        return "local/example host"
    if host.endswith((".localhost", ".invalid", ".example")):
        return "local/example host"
    if (
        host == "example.com"
        or host.endswith(".example.com")
        or host == "example.org"
        or host.endswith(".example.org")
        or host == "example.net"
        or host.endswith(".example.net")
    ):
        return "local/example host"
    if any(token in url for token in ("${", "{", "}", "…", "<", ">")):
        return "template URL"
    return None


def check_url(url: str) -> tuple[str, str]:
    last = "000"
    for attempt in range(1, 4):
        command = [
            "curl",
            "-4",
            "-sS",
            "-L",
            "-o",
            "/dev/null",
            "--connect-timeout",
            "6",
            "--max-time",
            "12",
            "-A",
            USER_AGENT,
            "-w",
            "%{http_code}",
            url,
        ]
        try:
            result = subprocess.run(
                command,
                capture_output=True,
                text=True,
                timeout=16,
                check=False,
            )
            status = result.stdout.strip() or "000"
            if not result.returncode and status == "200":
                return url, status
            last = status
            if status.isdigit() and 400 <= int(status) < 500 and status != "429":
                return url, status
            # GitHub's web endpoints rate-limit bursts with 429; back off and
            # retry before failing the run.
            if status == "429" and attempt < 3:
                time.sleep(attempt * 10)
                continue
        except subprocess.TimeoutExpired:
            last = "timeout"
        if attempt < 2:
            time.sleep(2)
    return url, last


def main() -> int:
    allowlist = load_allowlist()
    files = readme_files()
    url_sources: dict[str, list[str]] = {}
    skipped: dict[str, str] = {}

    for path in files:
        rel = path.relative_to(ROOT).as_posix()
        for url in extract_urls(path):
            reason = skip_reason(url, allowlist)
            if reason:
                skipped.setdefault(url, reason)
                continue
            url_sources.setdefault(url, []).append(rel)

    urls = sorted(url_sources)
    print(
        f"Checking {len(urls)} unique HTTP(S) URLs across {len(files)} "
        f"README.md files ({len(skipped)} skipped)"
    )

    by_host: dict[str, list[str]] = collections.defaultdict(list)
    for url in urls:
        by_host[(urllib.parse.urlparse(url).hostname or "").lower()].append(url)

    def check_host(host_urls: list[str]) -> list[tuple[str, str]]:
        # One request at a time per host: badge/CDN hosts rate-limit parallel
        # requests from CI, while different hosts still run in parallel.
        results: list[tuple[str, str]] = []
        for index, url in enumerate(host_urls):
            if index and urllib.parse.urlparse(url).hostname == "github.com":
                time.sleep(0.25)
            results.append((url, check_url(url)[1]))
        return results

    results: list[tuple[str, str]] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        for host_results in pool.map(check_host, by_host.values()):
            results.extend(host_results)

    failures: list[tuple[str, str, list[str]]] = []
    for url, status in sorted(results, key=lambda item: item[0]):
        if status == "200":
            print(f"OK 200 {url}")
        else:
            failures.append((status, url, url_sources[url]))

    if failures:
        print(f"\n{len(failures)} README link(s) did not return HTTP 200:")
        for status, url, sources in failures:
            refs = ", ".join(sources)
            print(f"::error::HTTP {status} {url} (from {refs})")
        return 1

    print(f"All {len(urls)} README links returned HTTP 200.")
    return 0


if __name__ == "__main__":
    sys.exit(main())

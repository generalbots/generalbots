#!/usr/bin/env bash
# Rebuild the BotBook and verify it produces a usable search index.
#
# botbook/book/ is generated (and git-ignored) on purpose: the published site
# is built from botbook/src, not from a checked-in HTML tree. A source edit
# that breaks a page or a SUMMARY link is therefore invisible until a build
# runs, and the search index (searchindex-<hash>.js) is the part most likely to
# go stale or missing.
#
# Usage: scripts/botbook_reindex.sh
# Exit codes: 0 the book and search index were produced; 1 the build failed,
# the index is missing/empty, or SUMMARY.md points at a page that does not
# exist.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! command -v mdbook >/dev/null 2>&1; then
    echo "botbook_reindex: mdbook is not installed (need 0.5.x)" >&2
    exit 1
fi

mdbook build botbook

# Build every edition in every public locale. The localized HTML lives under
# botbook/book/<edition>/<locale>/ and is deployed with the root book.
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin botbook-tools -- build_botbook_editions_i18n

index="$(find botbook/book -maxdepth 1 -name 'searchindex-*.js' -print -quit)"
if [ -z "$index" ]; then
    echo "botbook_reindex: mdbook produced no search index" >&2
    exit 1
fi

size="$(wc -c < "$index" | tr -d ' ')"
if [ "$size" -lt 1000 ]; then
    echo "botbook_reindex: search index is suspiciously small ($size bytes)" >&2
    exit 1
fi

echo "botbook_reindex: $index ($size bytes)"

# Every edition is multi-locale: every locale must have an index and its own
# search index. A missing locale would otherwise publish a dead language link.
python3 - <<'PY'
import json
import sys
from pathlib import Path

root = Path("botbook")
editions = sorted((root / "editions").glob("*/toc.json"))
checked = 0
for toc in editions:
    data = json.loads(toc.read_text(encoding="utf-8"))
    book = data["book"]
    for entry in data["locales"]:
        locale = entry["code"]
        out = root / "book" / book / locale
        if not (out / "index.html").exists():
            print(f"botbook_reindex: missing {book}/{locale} index", file=sys.stderr)
            sys.exit(1)
        if not list(out.glob("searchindex-*.js")):
            print(f"botbook_reindex: missing {book}/{locale} search index", file=sys.stderr)
            sys.exit(1)
        checked += 1
print(f"botbook_reindex: {checked} localized edition builds verified")
PY

# SUMMARY.md is the only TOC mdBook renders; a link to a missing file drops the
# page from the sidebar and 404s for readers.
python3 - <<'PY'
import re
import sys
from pathlib import Path

src = Path("botbook/src")
summary = (src / "SUMMARY.md").read_text(encoding="utf-8")
links = re.findall(r"\]\((\./[^)#]+\.md)\)", summary)
missing = [link for link in links if not (src / link[2:]).exists()]
if missing:
    print("botbook_reindex: SUMMARY.md points at missing pages:", file=sys.stderr)
    for link in missing[:20]:
        print(f"  {link}", file=sys.stderr)
    sys.exit(1)
print(f"botbook_reindex: {len(links)} SUMMARY links resolve")
PY

# A retired page keeps its URL through botbook/redirects.caddy (#3007). The
# snippet is generated from botbook/redirects.json and imported by the deploy
# script; a stale snippet publishes 404s (or the home page) for old links.
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin botbook-tools -- gen_botbook_redirects --check

echo "botbook_reindex: book and search index rebuilt"

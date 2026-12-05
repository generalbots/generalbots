#!/usr/bin/env bash
# Runs INSIDE the prod proxy container. Stages the Astro BotBook, asserts its
# shape, validates Caddy, then swaps it into place. No credentials live here.
set -euo pipefail
cd /opt/gbo/data/websites
rm -rf docs.generalbots.org.new
mkdir -p docs.generalbots.org.new
tar -xzf /tmp/docs-book.tar.gz -C docs.generalbots.org.new

NEW=docs.generalbots.org.new
pages="$(find "$NEW" -name '*.html' | wc -l)"
test "$pages" -ge 1000
test -f "$NEW/index.html"
grep -q 'BotBook' "$NEW/index.html"
test -f "$NEW/pagefind/pagefind.js"
test -f "$NEW/lite/en/index.html"
test -f "$NEW/standard/en/index.html"
test -f "$NEW/ops/en/index.html"
test -f "$NEW/dev/en/index.html"
test -f "$NEW/reference/index.html"
test -f "$NEW/01-getting-started/overview.html"
test -f "$NEW/assets/screen-atlas/en/lite-drive.svg"

CONFIG=/opt/gbo/conf/config
if grep -q 'import /opt/gbo/conf/docs-redirects.caddy' "$CONFIG"; then
    cp "$CONFIG" "/tmp/caddy-config.prev-$(date +%Y%m%d%H%M%S)"
    sed -i '\#^[[:space:]]*import /opt/gbo/conf/docs-redirects\.caddy$#d' "$CONFIG"
    if ! /opt/gbo/bin/caddy validate --adapter caddyfile --config "$CONFIG"; then
        latest="$(ls -1t /tmp/caddy-config.prev-* 2>/dev/null | head -1 || true)"
        if [ -n "$latest" ]; then cp "$latest" "$CONFIG"; fi
        echo "botbook publish aborted: Caddy validation failed after redirect removal" >&2
        exit 1
    fi
else
    /opt/gbo/bin/caddy validate --adapter caddyfile --config "$CONFIG"
fi

rm -rf docs.generalbots.org.prev
mv docs.generalbots.org docs.generalbots.org.prev
mv docs.generalbots.org.new docs.generalbots.org
/opt/gbo/bin/caddy reload --adapter caddyfile --config /opt/gbo/conf/config
echo "botbook astro published: $pages HTML pages (previous site kept as docs.generalbots.org.prev)"

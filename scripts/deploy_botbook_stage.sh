#!/usr/bin/env bash
# Runs INSIDE the prod proxy container. Stages the new docs site, asserts its
# shape, validates Caddy, then swaps it into place. No credentials live here.
set -euo pipefail
cd /opt/gbo/data/websites
rm -rf docs.generalbots.org.new
mkdir -p docs.generalbots.org.new
tar -xzf /tmp/docs-book.tar.gz -C docs.generalbots.org.new
pages="$(find docs.generalbots.org.new -name '*.html' | wc -l)"
test "$pages" -ge 780
grep -q 'General Bots Documentation' docs.generalbots.org.new/index.html
test -f docs.generalbots.org.new/01-getting-started/overview.html
test -n "$(find docs.generalbots.org.new -maxdepth 1 -name 'searchindex-*.js' -print -quit)"

# The mdBook site owns its original paths again. Remove the import left by the
# superseded MkDocs 301 layer; keep a /tmp backup and roll back if validation
# fails — never reload a broken Caddy config.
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
echo "botbook published: $pages HTML pages (previous site kept as docs.generalbots.org.prev)"

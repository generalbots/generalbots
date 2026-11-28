#!/usr/bin/env bash
# Runs INSIDE the prod proxy container. Stages the new docs site, asserts its
# shape, validates Caddy, then swaps it into place. No credentials live here.
set -euo pipefail
cd /opt/gbo/data/websites
rm -rf docs.generalbots.org.new
mkdir -p docs.generalbots.org.new
tar -xzf /tmp/docs-book.tar.gz -C docs.generalbots.org.new
pages="$(find docs.generalbots.org.new -name '*.html' | wc -l)"
test "$pages" -ge 790
grep -q 'General Bots Documentation' docs.generalbots.org.new/index.html
grep -q 'Generated app cards' docs.generalbots.org.new/07-user-interface/apps/generated/cards.html

# Install the generated 301 snippet (#3000). Keep a /tmp backup of the Caddy
# file and roll it back if validation fails — never reload a broken config.
if [ -f /tmp/docs-redirects.caddy ]; then
    cp /opt/gbo/conf/config "/tmp/caddy-config.prev-$(date +%Y%m%d%H%M%S)"
    cp /tmp/docs-redirects.caddy /opt/gbo/conf/docs-redirects.caddy
    if ! grep -q 'import /opt/gbo/conf/docs-redirects.caddy' /opt/gbo/conf/config; then
        sed -i '/^docs\.generalbots\.org {$/a\	import /opt/gbo/conf/docs-redirects.caddy' /opt/gbo/conf/config
    fi
    if ! /opt/gbo/bin/caddy validate --adapter caddyfile --config /opt/gbo/conf/config; then
        latest="$(ls -1t /tmp/caddy-config.prev-* 2>/dev/null | head -1 || true)"
        if [ -n "$latest" ]; then cp "$latest" /opt/gbo/conf/config; fi
        echo "botbook publish aborted: Caddy validation failed after redirect import" >&2
        exit 1
    fi
else
    /opt/gbo/bin/caddy validate --adapter caddyfile --config /opt/gbo/conf/config
fi
rm -rf docs.generalbots.org.prev
mv docs.generalbots.org docs.generalbots.org.prev
mv docs.generalbots.org.new docs.generalbots.org
/opt/gbo/bin/caddy reload --adapter caddyfile --config /opt/gbo/conf/config
echo "botbook published: $pages HTML pages (previous site kept as docs.generalbots.org.prev)"

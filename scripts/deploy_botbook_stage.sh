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

# BotBook 301 map (#3007). scripts/deploy_botbook.py pushes the generated
# snippet and this run's helper beforehand; a publish without a map removes a
# stale import and continues, while a map that exists must be imported — a
# silently dropped import is what sent retired pages to the home page.
CONFIG=/opt/gbo/conf/config
BACKUP="/tmp/caddy-config.prev-$(date +%Y%m%d%H%M%S)"
cp "$CONFIG" "$BACKUP"
if ! bash /tmp/botbook-redirect-import.sh "$CONFIG" /tmp/docs-redirects.caddy; then
    cp "$BACKUP" "$CONFIG"
    echo "botbook publish aborted: redirect import failed; Caddy config restored" >&2
    exit 1
fi
if ! /opt/gbo/bin/caddy validate --adapter caddyfile --config "$CONFIG"; then
    cp "$BACKUP" "$CONFIG"
    echo "botbook publish aborted: Caddy validation failed; config restored" >&2
    exit 1
fi
rm -rf docs.generalbots.org.prev
mv docs.generalbots.org docs.generalbots.org.prev
mv docs.generalbots.org.new docs.generalbots.org
/opt/gbo/bin/caddy reload --adapter caddyfile --config /opt/gbo/conf/config
echo "botbook published: $pages HTML pages (previous site kept as docs.generalbots.org.prev)"

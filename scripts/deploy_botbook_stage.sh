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
/opt/gbo/bin/caddy validate --adapter caddyfile --config /opt/gbo/conf/config
rm -rf docs.generalbots.org.prev
mv docs.generalbots.org docs.generalbots.org.prev
mv docs.generalbots.org.new docs.generalbots.org
/opt/gbo/bin/caddy reload --adapter caddyfile --config /opt/gbo/conf/config
echo "botbook published: $pages HTML pages (previous site kept as docs.generalbots.org.prev)"

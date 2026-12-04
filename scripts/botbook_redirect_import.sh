#!/usr/bin/env bash
# Install (or remove) the BotBook 301 map in the Caddy config that serves
# docs.generalbots.org (issue #3007).
#
# Called by scripts/deploy_botbook_stage.sh inside the proxy container, right
# before Caddy is validated and the site is swapped. Kept as its own script so
# the edit can be exercised against a synthetic Caddyfile outside production.
#
# Usage: botbook_redirect_import.sh <caddy-config> <snippet-source>
#
#   <snippet-source> missing, empty or rule-less
#       -> remove a stale import and continue (publishing must never depend on
#          the map being present);
#   <snippet-source> present
#       -> validate its shape, install it at $GB_DOCS_REDIRECTS_DEST and make
#          sure the docs site block imports it. A map that cannot be imported is
#          an error: publishing a map nobody reads is the regression this
#          guards against.
#
# Exit codes: 0 config is ready (with or without redirects); 1 the map could
# not be installed, so the caller must restore its backup and abort.
set -euo pipefail

config="${1:-}"
snippet_src="${2:-}"
dest="${GB_DOCS_REDIRECTS_DEST:-/opt/gbo/conf/docs-redirects.caddy}"
import_line="	import ${dest}"

if [ -z "$config" ] || [ ! -f "$config" ]; then
    echo "botbook redirects: Caddy config not found: '${config}'" >&2
    exit 1
fi

tmp="$(mktemp)"
trap 'rm -f "$tmp" "${tmp}.new"' EXIT

# Drop every existing import of this snippet first, so the edit below is
# idempotent and a snippet supplied this run cannot be listed twice.
awk -v dest="$dest" '
    {
        line = $0
        sub(/^[[:space:]]+/, "", line)
        sub(/[[:space:]]+$/, "", line)
        if (line == "import " dest) next
        print
    }
' "$config" > "$tmp"

install_map() {
    malformed="$(awk '
        /^[[:space:]]*(#|$)/ { next }
        $1 == "redir" && NF == 4 && $4 == "301" { next }
        { print }
    ' "$snippet_src")"
    if [ -n "$malformed" ]; then
        echo "botbook redirects: ${snippet_src} is not a pure 'redir <old> <new> 301' map:" >&2
        printf '%s\n' "$malformed" >&2
        return 1
    fi

    rules="$(grep -cE '^redir ' "$snippet_src" || true)"
    if [ "${rules:-0}" -eq 0 ]; then
        echo "botbook redirects: ${snippet_src} has no rules; treated as no map"
        rm -f "$dest"
        return 0
    fi

    install -m 0644 "$snippet_src" "$dest"

    # The site block is `docs.generalbots.org {` in production; accept the
    # scheme/alias variants too, and insert the import as its first directive so
    # `redir` wins over the `try_files` fallback.
    awk -v line="$import_line" '
        { print }
        !inserted && /^[[:space:]]*(https?:\/\/)?docs\.generalbots\.org([^#]*)\{[[:space:]]*(#.*)?$/ {
            print line
            inserted = 1
        }
    ' "$tmp" > "${tmp}.new"

    if ! grep -qF "import ${dest}" "${tmp}.new"; then
        rm -f "$dest"
        echo "botbook redirects: no docs.generalbots.org site block in ${config}; map not imported" >&2
        return 1
    fi

    mv "${tmp}.new" "$config"
    echo "botbook redirects: ${rules} rule(s) imported from ${dest}"
    return 0
}

if [ -z "$snippet_src" ] || [ ! -s "$snippet_src" ]; then
    if grep -qF "import ${dest}" "$config"; then
        mv "$tmp" "$config"
        echo "botbook redirects: no map supplied; stale import removed"
    fi
    rm -f "$dest"
    exit 0
fi

install_map

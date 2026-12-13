#!/usr/bin/env bash
# Generate a local/dev plugin manifest signing key (#3383).
#
# The key is server-side configuration: `GB_PLUGIN_SIGNING_KEY` must hold the
# same hex value when botserver starts, and the same value is used by the
# Plugin Manager to sign every manifest it uploads. There is no default and no
# fallback — an unset key rejects all plugin manifests (fail closed, #2833).
#
# The key is written to a file under /tmp with mode 600. Never commit it, never
# copy it into the repository, and never paste it into a document.
#
# Usage:
#   ./scripts/gen-plugin-signing-key.sh                # writes /tmp/gb-plugin-signing-key
#   ./scripts/gen-plugin-signing-key.sh /tmp/my-key    # custom path
#   ./scripts/gen-plugin-signing-key.sh --stdout       # print only, write nothing
set -euo pipefail

if ! command -v openssl >/dev/null 2>&1; then
  echo "openssl is required to generate the plugin signing key" >&2
  exit 1
fi

mode="${1:-/tmp/gb-plugin-signing-key}"

if [[ "$mode" == "--stdout" ]]; then
  key="$(openssl rand -hex 32)"
  printf 'export GB_PLUGIN_SIGNING_KEY=%s\n' "$key"
  exit 0
fi

if [[ -e "$mode" ]]; then
  echo "Refusing to overwrite $mode" >&2
  echo "Pick another path or remove the old key first." >&2
  exit 1
fi

umask 077
key="$(openssl rand -hex 32)"
printf '%s\n' "$key" > "$mode"
chmod 600 "$mode"

printf 'export GB_PLUGIN_SIGNING_KEY=%s\n' "$key"
printf 'Wrote %s (mode 600).\n' "$mode"
printf 'Never commit this file or the key. Restart botserver with the exported value.\n'

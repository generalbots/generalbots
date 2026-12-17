#!/usr/bin/env bash
# General Bots desktop — package removal hook (deb/rpm maintainer script, #4179).
# Warns and stops the shared host before package files disappear; the matching
# postrm hook removes per-user registrations for the package scope.
set -euo pipefail
if [ "${1:-}" = "remove" ] || [ "${1:-}" = "upgrade" ]; then
  for binary in /usr/bin/general-bots /usr/bin/generalbots /usr/lib/general-bots/generalbots; do
    if [ -x "$binary" ]; then
      "$binary" --desktop-request-quit >/dev/null 2>&1 || true
    fi
  done
fi
exit 0

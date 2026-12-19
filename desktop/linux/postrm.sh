#!/usr/bin/env bash
# General Bots desktop — package post-removal hook (#4179).
# Removes only registrations owned by this installation; user data and later
# default-app choices are preserved. Safe to repeat.
set -euo pipefail
if [ "${1:-}" = "purge" ] || [ "${1:-}" = "remove" ]; then
  for script in /usr/share/general-bots/uninstall.sh /usr/lib/general-bots/uninstall.sh; do
    if [ -x "$script" ]; then
      "$script" --yes --quiet >/dev/null 2>&1 || true
      break
    fi
  done
  # Per-user entries are removed by the installed uninstall.sh when the
  # package ships /usr/lib/general-bots or /usr/share/general-bots.
  for entry in /usr/share/applications/org.generalbots.desktop.Launcher.desktop \
    /usr/share/applications/org.generalbots.desktop.app.*.desktop; do
    [ -e "$entry" ] || continue
    rm -f -- "$entry"
  done
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
  command -v xdg-desktop-menu >/dev/null 2>&1 && xdg-desktop-menu forceupdate >/dev/null 2>&1 || true
fi
exit 0

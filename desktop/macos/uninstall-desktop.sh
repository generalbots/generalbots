#!/usr/bin/env bash
# General Bots Desktop Edition — macOS uninstall cleanup (#4179).
#
# Removes only artifacts listed in desktop-artifacts.tsv (helper bundles,
# Finder alias, group folder when empty), unregisters Launch Services entries,
# and restores a still-valid prior file handler only when General Bots is
# still the default. User documents and later default choices are kept.
#
# Usage:
#   desktop/macos/uninstall-desktop.sh [--artifacts-only] [--yes] [--quiet] \
#     ["/Applications/General Bots.app"]
set -euo pipefail

ARTIFACTS_ONLY=0
QUIET=0
ASSUME_YES=0
HOST_APP="/Applications/General Bots.app"
while [ "$#" -gt 0 ]; do
  case "$1" in
    --artifacts-only) ARTIFACTS_ONLY=1; shift ;;
    --quiet) QUIET=1; shift ;;
    --yes|-y) ASSUME_YES=1; shift ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    -*) echo "unknown option: $1" >&2; exit 2 ;;
    *) HOST_APP="$1"; shift ;;
  esac
done
say() { [ "$QUIET" -eq 1 ] || printf '%s\n' "$*"; }

MANIFEST_DIR="$HOME/Library/Application Support/GeneralBots"
MANIFEST="$MANIFEST_DIR/desktop-artifacts.tsv"
LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"

if [ "$ARTIFACTS_ONLY" -eq 0 ] && [ "$ASSUME_YES" -eq 0 ] && [ -t 0 ]; then
  if pgrep -f "General Bots.app/Contents/MacOS" >/dev/null 2>&1 || pgrep -x generalbots >/dev/null 2>&1; then
    printf 'General Bots is still running. Save your work and use Quit before uninstalling.\n'
    printf 'Continue removing its shortcuts and registrations? [y/N] '
    read -r answer
    case "$answer" in
      y|Y|yes|YES) ;;
      *) echo "Cancelled. Open General Bots and use Quit before uninstalling." >&2; exit 1 ;;
    esac
  fi
fi

HOST_EXE=""
for candidate in "$HOST_APP/Contents/MacOS/generalbots" "$HOST_APP/Contents/MacOS/General Bots" "$HOST_APP/Contents/MacOS/botapp"; do
  if [ -x "$candidate" ]; then HOST_EXE="$candidate"; break; fi
done
if [ "$ARTIFACTS_ONLY" -eq 0 ] && [ -n "$HOST_EXE" ]; then
  "$HOST_EXE" --desktop-uninstall-clean >/dev/null 2>&1 || true
fi

removed=0
remove_owned_path() {
  local path="$1"
  [ -n "$path" ] || return 0
  case "$path" in
    /*) ;;
    *) echo "skipping non-absolute manifest path: $path" >&2; return 0 ;;
  esac
  case "$path" in
    /|"$HOME"|"$HOME/Desktop"|"$HOME/Applications"|"/Applications")
      echo "skipping protected path: $path" >&2; return 0 ;;
  esac
  if [ -e "$path" ] || [ -L "$path" ]; then
    if [ "$path" = "$HOME/Desktop/General Bots" ]; then
      rm -f -- "$path"
      removed=$((removed + 1))
      return 0
    fi
    if [ -d "$path" ] && [[ "$path" == *.app ]]; then
      if [ -x "$LSREGISTER" ]; then "$LSREGISTER" -u "$path" >/dev/null 2>&1 || true; fi
      rm -rf -- "$path"
      removed=$((removed + 1))
    else
      rm -f -- "$path"
      removed=$((removed + 1))
    fi
  fi
}

GROUP_DIR=""
if [ -s "$MANIFEST" ]; then
  while IFS=$'\t' read -r scope stable_id version path; do
    [ "$scope" = "scope" ] && continue
    [ -n "$path" ] || continue
    if [ "$stable_id" = "group-folder" ]; then GROUP_DIR="$path"; continue; fi
    remove_owned_path "$path"
  done < "$MANIFEST"
  rm -f -- "$MANIFEST"
else
  # Deterministic fallback for interrupted installs; only owned bundle IDs.
  for base in "/Applications/General Bots" "$HOME/Applications/General Bots"; do
    if [ -d "$base" ]; then
      GROUP_DIR="$base"
      for bundle in "$base"/*.app; do
        [ -d "$bundle" ] || continue
        plist="$bundle/Contents/Info.plist"
        if grep -q 'org.generalbots.desktop' "$plist" 2>/dev/null; then
          if [ -x "$LSREGISTER" ]; then "$LSREGISTER" -u "$bundle" >/dev/null 2>&1 || true; fi
          rm -rf -- "$bundle"
          removed=$((removed + 1))
        fi
      done
    fi
  done
  if [ -L "$HOME/Desktop/General Bots" ] || [ -e "$HOME/Desktop/General Bots" ]; then
    if [ -L "$HOME/Desktop/General Bots" ]; then
      rm -f -- "$HOME/Desktop/General Bots"
      removed=$((removed + 1))
    fi
  fi
fi

if [ -n "$GROUP_DIR" ] && [ -d "$GROUP_DIR" ]; then
  if [ "$ARTIFACTS_ONLY" -eq 1 ]; then
    rmdir "$GROUP_DIR" 2>/dev/null || true
  else
    if rmdir "$GROUP_DIR" 2>/dev/null; then
      removed=$((removed + 1))
    else
      say "Kept $GROUP_DIR because unrelated items remain."
    fi
  fi
fi

if [ -x "$LSREGISTER" ]; then
  "$LSREGISTER" -f >/dev/null 2>&1 || true
fi

# Remove the owned state folder only when empty; user data stays in
# ~/Library/Application Support/general-bots.
rm -f "$MANIFEST_DIR/file-associations.json" 2>/dev/null || true
rmdir "$MANIFEST_DIR" 2>/dev/null || true

if [ "$ARTIFACTS_ONLY" -eq 1 ]; then
  say "Removed $removed owned macOS desktop artifact(s) before reinstall."
else
  say "Removed General Bots macOS launcher bundles, alias and Launch Services registrations ($removed owned item(s))."
  say "User documents in ~/Library/Application Support/general-bots were preserved."
  say "If macOS still offers General Bots under Open With, select the file in Finder, choose Get Info -> Open With and pick another app."
  say "Dragging a bundle to Trash cannot run cleanup; use uninstall-desktop.sh before deleting the app bundle."
fi

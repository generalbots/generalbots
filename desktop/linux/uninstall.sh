#!/usr/bin/env bash
# General Bots desktop — remove the artifacts created by install.sh (#4179).
#
#   ./uninstall.sh                 remove launcher, app entries, icons,
#                                  desktop shortcut, menu group and the install
#                                  directory, preserving user data and later
#                                  default-app choices
#   ./uninstall.sh --artifacts-only  only remove installer-owned shortcuts and
#                                    registrations (used by upgrade/repair)
set -euo pipefail

PREFIX="$HOME/.local/opt"
ARTIFACTS_ONLY=0
QUIET=0
ASSUME_YES=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --prefix)
      PREFIX="${2:?--prefix needs a value}"
      shift 2
      ;;
    --artifacts-only) ARTIFACTS_ONLY=1; shift ;;
    --quiet) QUIET=1; shift ;;
    --yes|-y) ASSUME_YES=1; shift ;;
    -h|--help)
      sed -n '2,12p' "$0"
      exit 0
      ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done

TARGET="$PREFIX/general-bots"
BIN_DIR="$HOME/.local/bin"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
STATE_HOME="${XDG_STATE_HOME:-$HOME/.local/state}"
APP_DIR="$DATA_HOME/applications"
ICON_DIR="$DATA_HOME/icons/hicolor/256x256/apps"
DIR_DIR="$DATA_HOME/desktop-directories"
MENU_DIR="$CONFIG_HOME/menus/applications-merged"
MANIFEST="$STATE_HOME/general-bots/desktop-artifacts.tsv"

say() { [ "$QUIET" -eq 1 ] || printf '%s\n' "$*"; }

if [ "$ARTIFACTS_ONLY" -eq 0 ] && [ "$ASSUME_YES" -eq 0 ] && [ -t 0 ]; then
  running=""
  if command -v pgrep >/dev/null 2>&1; then
    running="$(pgrep -u "$(id -u)" -f "$TARGET/generalbots" 2>/dev/null || true)"
  fi
  if [ -n "$running" ]; then
    printf 'General Bots is still running. Save your work and quit it first.\n'
    printf 'Continue removing its shortcuts and program files? [y/N] '
    read -r answer
    case "$answer" in
      y|Y|yes|YES) ;;
      *) echo "Cancelled. Open General Bots and use Quit before uninstalling." >&2; exit 1 ;;
    esac
  fi
fi

# Restore a still-valid prior file handler only if General Bots still owns the
# default. A later user choice is left untouched by the Rust cleanup helper.
if [ "$ARTIFACTS_ONLY" -eq 0 ] && [ -x "$TARGET/generalbots" ]; then
  "$TARGET/generalbots" --desktop-uninstall-clean >/dev/null 2>&1 || true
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
    /|"$HOME"|"$DATA_HOME"|"$CONFIG_HOME"|"$STATE_HOME"|"$HOME/.local"|"$HOME/.local/opt")
      echo "skipping protected path: $path" >&2
      return 0
      ;;
  esac
  if [ -e "$path" ] || [ -L "$path" ]; then
    if [ -d "$path" ] && [ ! -L "$path" ]; then
      if [ "$path" = "$TARGET" ] && [ "$ARTIFACTS_ONLY" -eq 0 ]; then
        rm -rf -- "$path"
        removed=$((removed + 1))
      fi
    else
      rm -f -- "$path"
      removed=$((removed + 1))
    fi
  fi
}

had_manifest=0
DEFERRED_MENU_PATHS=()
if [ -s "$MANIFEST" ]; then
  had_manifest=1
  # Read only paths owned by this installer; skip header and any unknown scope.
  while IFS=$'\t' read -r scope stable_id version path; do
    [ "$scope" = "scope" ] && [ "$stable_id" = "stable_id" ] && continue
    [ "$scope" = "user" ] || continue
    [ "$stable_id" = "install-root" ] && [ "$ARTIFACTS_ONLY" -eq 1 ] && continue
    if [ "$stable_id" = "install-root" ] && [ "$path" != "$TARGET" ]; then
      continue
    fi
    # Group metadata is removed below only when no other General Bots entry
    # remains; deleting it unconditionally would drop a shared group.
    if [ "$stable_id" = "menu-directory" ] || [ "$stable_id" = "menu-group" ]; then
      DEFERRED_MENU_PATHS+=("$path")
      continue
    fi
    remove_owned_path "$path"
  done < "$MANIFEST"
  rm -f "$MANIFEST"
fi

# Deterministic owned entries when a manifest is missing (partial/interrupted
# install or older version). Never touch unrelated shortcuts.
if [ "$had_manifest" -eq 0 ]; then
  rm -f "$BIN_DIR/general-bots"
  rm -f "$APP_DIR/org.generalbots.desktop.Launcher.desktop"
  for entry in "$APP_DIR"/org.generalbots.desktop.app.*.desktop; do
    [ -e "$entry" ] || continue
    grep -q '^X-GB-Stable-Id=' "$entry" 2>/dev/null && rm -f -- "$entry" || true
  done
  rm -f "$ICON_DIR/general-bots.png" "$ICON_DIR/general-bots.ico" "$ICON_DIR"/general-bots-*.png "$ICON_DIR"/general-bots-*.ico
  for size in 16 24 32 48 64 128 256; do
    rm -f "$DATA_HOME/icons/hicolor/${size}x${size}/apps/general-bots.png" 2>/dev/null || true
  done
  rm -f "$DATA_HOME/icons/hicolor/scalable/apps"/general-bots-*.svg 2>/dev/null || true
  for shortcut in "$HOME/Desktop/General Bots.desktop" \
    "${XDG_DESKTOP_DIR:-$HOME/Desktop}/General Bots.desktop"; do
    [ -f "$shortcut" ] && grep -q '^X-GB-Stable-Id=desktop-shortcut' "$shortcut" 2>/dev/null && rm -f -- "$shortcut" || true
  done
  if [ "$ARTIFACTS_ONLY" -eq 0 ]; then
    case "$TARGET" in
      "$HOME"/*) [ -e "$TARGET" ] && rm -rf -- "$TARGET" ;;
    esac
  fi
fi

# Delete the menu group only when it is empty: an unrelated entry that also
# uses the GeneralBots category keeps the group metadata in place.
remaining_group_entries=0
for entry in "$APP_DIR"/*.desktop; do
  [ -e "$entry" ] || continue
  if grep -q '^Categories=.*GeneralBots;' "$entry" 2>/dev/null; then
    remaining_group_entries=$((remaining_group_entries + 1))
  fi
done
if [ "$remaining_group_entries" -eq 0 ]; then
  for path in "${DEFERRED_MENU_PATHS[@]:-}"; do
    [ -n "$path" ] && remove_owned_path "$path"
  done
  rm -f "$DIR_DIR/general-bots.directory" "$MENU_DIR/general-bots.menu"
  rmdir "$DIR_DIR" "$MENU_DIR" 2>/dev/null || true
else
  say "Kept the General Bots menu group because $remaining_group_entries other entry(ies) still use it."
fi
remaining_cleanup=0
for path in "${DEFERRED_MENU_PATHS[@]:-}"; do
  [ -n "$path" ] && [ -e "$path" ] && remaining_cleanup=$((remaining_cleanup + 1))
done

# Recorded file-association ownership is removed with the app; the host
# cleanup switch above already restored a still-valid prior handler.
rm -f "$CONFIG_HOME/general-bots/file-associations.json" 2>/dev/null || true
rmdir "$CONFIG_HOME/general-bots" 2>/dev/null || true

# Clean up only empty owned directories; never remove a non-empty shared dir.
rmdir "$STATE_HOME/general-bots" 2>/dev/null || true

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
if [ -d "$DATA_HOME/icons/hicolor" ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t "$DATA_HOME/icons/hicolor" >/dev/null 2>&1 || true
fi
command -v xdg-desktop-menu >/dev/null 2>&1 && xdg-desktop-menu forceupdate >/dev/null 2>&1 || true

if [ "$ARTIFACTS_ONLY" -eq 0 ]; then
  say "Removed General Bots desktop entries and program files ($removed owned item(s))."
  say "User data in ${XDG_DATA_HOME:-$HOME/.local/share}/generalbots was preserved."
  say "If your desktop chooser still lists General Bots, open it and pick a new default app."
  [ "$remaining_cleanup" -eq 0 ] || say "Remaining cleanup: $remaining_cleanup shared-menu item(s) were kept; remove them by hand if this group is no longer used."
else
  say "Removed $removed owned desktop artifact(s) before reinstall."
fi

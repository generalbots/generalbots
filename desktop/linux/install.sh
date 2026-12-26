#!/usr/bin/env bash
# General Bots desktop — per-user installer (no root required).
#
#   ./install.sh                 installs into ~/.local/opt/general-bots
#   ./install.sh /some/prefix    installs into /some/prefix/general-bots
#
# #4179 — installs the shared General Bots launcher and one entry per eligible
# desktop app from desktop-apps.tsv, registers file types from
# desktop-file-formats.tsv as Open With choices (never as defaults), and
# records every owned artifact by scope + stable id + path + version so
# uninstall/upgrade removes only what this installation created.
set -euo pipefail

SELF="$(readlink -f "${BASH_SOURCE[0]}")"
HERE="$(cd "$(dirname "$SELF")" && pwd)"

missing=""
for required in generalbots botserver ui/suite/desktop.html .product.desktop-local \
  generalbots.png desktop-apps.tsv desktop-file-formats.tsv \
  icons/hicolor/256x256/apps/general-bots.png; do
  [ -e "$HERE/$required" ] || missing="$missing $required"
done
if [ -n "$missing" ]; then
  cat >&2 <<MSG
This copy of General Bots is incomplete: missing$missing

The download was interrupted or truncated. Re-download the tarball from
https://github.com/generalbots/generalbots/releases/latest and check it with
sha256sum against SHA256SUMS-linux before installing.
MSG
  exit 1
fi

PREFIX="${1:-$HOME/.local/opt}"
TARGET="$PREFIX/general-bots"
BIN_DIR="$HOME/.local/bin"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
STATE_HOME="${XDG_STATE_HOME:-$HOME/.local/state}"
APP_DIR="$DATA_HOME/applications"
ICON_BASE_DIR="$DATA_HOME/icons/hicolor"
ICON_DIR="$ICON_BASE_DIR/256x256/apps"
SCALABLE_ICON_DIR="$ICON_BASE_DIR/scalable/apps"
DIR_DIR="$DATA_HOME/desktop-directories"
MENU_DIR="$CONFIG_HOME/menus/applications-merged"
MANIFEST_DIR="$STATE_HOME/general-bots"
MANIFEST="$MANIFEST_DIR/desktop-artifacts.tsv"
VERSION="${GB_VERSION:-dev}"

# Resolve a redirected XDG desktop folder without evaluating user-dirs.dirs.
desktop_dir() {
  if command -v xdg-user-dir >/dev/null 2>&1; then
    xdg-user-dir DESKTOP 2>/dev/null && return 0
  fi
  local line value=""
  if [ -f "$CONFIG_HOME/user-dirs.dirs" ]; then
    line="$(grep -E '^XDG_DESKTOP_DIR=' "$CONFIG_HOME/user-dirs.dirs" | tail -n 1 || true)"
    if [ -n "$line" ]; then
      value="${line#XDG_DESKTOP_DIR=}"
      value="${value%\"}"
      value="${value#\"}"
      value="${value/\$HOME/$HOME}"
      if [ -n "$value" ]; then
        printf '%s\n' "$value"
        return 0
      fi
    fi
  fi
  printf '%s\n' "$HOME/Desktop"
}
DESKTOP_DIR="$(desktop_dir)"

# Desktop Entry Exec quoting: quote the executable and each argument, escape
# characters that are special inside a quoted Exec field.
desktop_quote() {
  local value="$1"
  value="${value//\\/\\\\}"
  value="${value//\"/\\\"}"
  value="${value//\`/\\\`}"
  value="${value//\$/\\\$}"
  printf '"%s"' "$value"
}

# Quote a value for XML text nodes (menu file only carries fixed product text).
xml_escape() {
  printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'
}

# Upgrade/repair: remove previously owned artifacts (including renamed or
# removed apps) without touching the data directory, then rewrite them.
if [ -s "$MANIFEST" ] && [ -x "$HERE/uninstall.sh" ]; then
  "$HERE/uninstall.sh" --prefix "$TARGET" --artifacts-only --quiet || true
fi

mkdir -p "$PREFIX" "$BIN_DIR" "$APP_DIR" "$ICON_DIR" "$SCALABLE_ICON_DIR" "$DIR_DIR" "$MENU_DIR" "$MANIFEST_DIR"

echo "Installing to $TARGET"
rm -rf "$TARGET"
mkdir -p "$TARGET"
cp -a "$HERE/." "$TARGET/"

chmod +x "$TARGET/generalbots" "$TARGET/botserver" "$TARGET/start.sh" "$TARGET/install.sh" 2>/dev/null || true
[ -f "$TARGET/uninstall.sh" ] && chmod +x "$TARGET/uninstall.sh"

ln -sfn "$TARGET/start.sh" "$BIN_DIR/general-bots"

# Owned artifacts are appended only after each file was written successfully.
ARTIFACTS="$MANIFEST_DIR/artifacts.$$"
printf 'scope\tstable_id\tversion\tpath\n' > "$ARTIFACTS"
ROLLBACK_ACTIVE=0
rollback_registration() {
  local status=$?
  [ "$ROLLBACK_ACTIVE" -eq 1 ] || return 0
  echo "Installation failed; rolling back this registration pass." >&2
  local removed=0 skipped=0
  while IFS=$'\t' read -r scope stable_id version path; do
    [ "$scope" = "scope" ] && continue
    [ -n "$path" ] || continue
    [ "$stable_id" = "install-root" ] && continue
    case "$path" in
      /*) rm -f -- "$path" 2>/dev/null && removed=$((removed + 1)) || skipped=$((skipped + 1)) ;;
      *) skipped=$((skipped + 1)) ;;
    esac
  done < "$ARTIFACTS"
  rm -f -- "$ARTIFACTS"
  echo "Rolled back $removed owned artifact(s); $skipped item(s) need manual cleanup." >&2
  exit "$status"
}
trap rollback_registration ERR
ROLLBACK_ACTIVE=1
track() {
  local stable_id="$1" path="$2"
  printf 'user\t%s\t%s\t%s\n' "$stable_id" "$VERSION" "$path" >> "$ARTIFACTS"
}

copy_icon() {
  local stable_id="$1" destination="$2" source="${3:-$TARGET/generalbots.png}"
  mkdir -p "$(dirname "$destination")"
  cp "$source" "$destination"
  chmod 0644 "$destination"
  track "$stable_id" "$destination"
}

copy_icon_sizes() {
  local stable_id="$1" destination="$2"
  local size found=0
  for size in 16 24 32 48 64 128 256; do
    local source="$TARGET/icons/hicolor/${size}x${size}/apps/general-bots.png"
    if [ -s "$source" ]; then
      copy_icon "${stable_id}-${size}" "$ICON_BASE_DIR/${size}x${size}/apps/general-bots.png" "$source"
      found=1
    fi
  done
  if [ "$found" -eq 0 ]; then
    copy_icon "$stable_id" "$ICON_BASE_DIR/256x256/apps/general-bots.png"
  fi
  if [ -s "$TARGET/generalbots.ico" ]; then
    copy_icon "${stable_id}-ico" "$ICON_BASE_DIR/256x256/apps/general-bots.ico" "$TARGET/generalbots.ico"
  fi
}

copy_icon_sizes "icon-launcher" "$ICON_DIR/general-bots.png"
if [ -L "$BIN_DIR/general-bots" ]; then
  track "bin-launcher" "$BIN_DIR/general-bots"
fi

write_desktop_entry() {
  local file="$1" stable_id="$2" name="$3" comment="$4" exec_line="$5" icon="$6" categories="$7" mime_types="$8" wm_class="$9"
  local tmp="$file.tmp.$$"
  {
    printf '[Desktop Entry]\n'
    printf 'Type=Application\n'
    printf 'Version=1.0\n'
    printf 'Name=%s\n' "$name"
    printf 'Comment=%s\n' "$comment"
    printf 'Exec=%s\n' "$exec_line"
    printf 'Path=%s\n' "$TARGET"
    printf 'Icon=%s\n' "$icon"
    printf 'Terminal=false\n'
    printf 'Categories=%s\n' "$categories"
    printf 'StartupWMClass=%s\n' "$wm_class"
    printf 'X-GB-Stable-Id=%s\n' "$stable_id"
    if [ -n "$mime_types" ]; then
      printf 'MimeType=%s\n' "$mime_types"
    fi
  } > "$tmp"
  mv "$tmp" "$file"
  chmod 0644 "$file"
  track "$stable_id" "$file"
}

LAUNCHER_EXEC="$(desktop_quote "$TARGET/start.sh") --launcher"
write_desktop_entry "$APP_DIR/org.generalbots.desktop.Launcher.desktop" \
  "desktop-launcher" "General Bots" "General Bots launcher" "$LAUNCHER_EXEC" \
  "general-bots" "Office;Network;GeneralBots;" "" "general-bots"

# Counts/validation guards: desktop-apps.tsv was checked at packaging, but a
# hand-copied tree may still miss a route; refuse silently broken entries.
while IFS=$'\t' read -r app_id title route category; do
  [ -n "$app_id" ] || continue
  [ "$app_id" != "id" ] || continue
  if ! printf '%s' "$app_id" | grep -Eq '^[a-z0-9][a-z0-9-]*$'; then
    echo "refusing unsafe app id: $app_id" >&2
    exit 1
  fi
  # Routes are URL paths and may carry cache-busting query strings or fragments;
  # only the file path part is checked against the installed UI tree.
  route_file="${route%%[?#]*}"
  route_path="$TARGET/ui${route_file}"
  if [ ! -f "$route_path" ]; then
    echo "missing route for $app_id: $route" >&2
    exit 1
  fi
  desktop_id="org.generalbots.desktop.app.${app_id}.desktop"
  icon_name="general-bots-${app_id}"
  app_icon="$TARGET/icons/hicolor/scalable/apps/${icon_name}.svg"
  if [ -s "$app_icon" ]; then
    copy_icon "icon-app-${app_id}" "$SCALABLE_ICON_DIR/${icon_name}.svg" "$app_icon"
  else
    copy_icon "icon-app-${app_id}" "$ICON_DIR/${icon_name}.png"
  fi

  mime_types="$(awk -F'\t' -v id="$app_id" 'NR > 1 && $5 == id && $7 == "true" { if (!seen[$2]++) { printf "%s%s", (count++ ? ";" : ""), $2 } }' "$TARGET/desktop-file-formats.tsv")"
  # %f passes the double-clicked local file to the shared host (--open), so a
  # file-manager launch opens the actual document in its target app.
  exec_line="$(desktop_quote "$TARGET/start.sh") --app ${app_id} %f"
  case "$category" in
    ai|business|office|dev|system) desktop_category="$(printf '%s' "$category" | awk '{print toupper(substr($0,1,1)) substr($0,2)}')" ;;
    *) desktop_category="Office" ;;
  esac
  write_desktop_entry "$APP_DIR/$desktop_id" \
    "app-entry-${app_id}" "General Bots — ${title}" "Open ${title} in General Bots" \
    "$exec_line" "$icon_name" "GeneralBots;${desktop_category};" "$mime_types" "general-bots-${app_id}"
done < "$TARGET/desktop-apps.tsv"

# Menu group metadata (desktop environments that flatten menus still search by
# both product and app name because every entry carries General Bots + title).
DIRECTORY_FILE="$DIR_DIR/general-bots.directory"
{
  printf '[Desktop Entry]\n'
  printf 'Type=Directory\n'
  printf 'Name=General Bots\n'
  printf 'Comment=General Bots applications\n'
  printf 'Icon=general-bots\n'
} > "$DIRECTORY_FILE"
chmod 0644 "$DIRECTORY_FILE"
track "menu-directory" "$DIRECTORY_FILE"

MENU_FILE="$MENU_DIR/general-bots.menu"
{
  printf '<!DOCTYPE Menu PUBLIC "-//freedesktop//DTD Menu 1.0//EN" "http://www.freedesktop.org/standards/menu-spec/menu-1.0.dtd">\n'
  printf '<Menu>\n'
  printf '  <Name>Applications</Name>\n'
  printf '  <Menu>\n'
  printf '    <Name>%s</Name>\n' "$(xml_escape "General Bots")"
  printf '    <Directory>general-bots.directory</Directory>\n'
  printf '    <Include>\n'
  printf '      <Category>GeneralBots</Category>\n'
  printf '    </Include>\n'
  printf '  </Menu>\n'
  printf '</Menu>\n'
} > "$MENU_FILE"
chmod 0644 "$MENU_FILE"
track "menu-group" "$MENU_FILE"

# One General Bots launcher on a real desktop folder, when the desktop shell
# uses one. Repeated installs overwrite the same owned file.
if [ -d "$DESKTOP_DIR" ]; then
  DESKTOP_FILE="$DESKTOP_DIR/General Bots.desktop"
  write_desktop_entry "$DESKTOP_FILE" "desktop-shortcut" \
    "General Bots" "Open the General Bots launcher" "$LAUNCHER_EXEC" \
    "general-bots" "Office;Network;GeneralBots;" "" "general-bots"
  chmod +x "$DESKTOP_FILE"
  if command -v gio >/dev/null 2>&1; then
    gio set "$DESKTOP_FILE" metadata::trusted true >/dev/null 2>&1 || true
  fi
fi

# Track the install root last so an explicit uninstall can remove it.
track "install-root" "$TARGET"

mv "$ARTIFACTS" "$MANIFEST"
ROLLBACK_ACTIVE=0
trap - ERR

# Old single-entry installer wrote general-bots.desktop; migrate it away.
if [ -f "$APP_DIR/general-bots.desktop" ]; then
  if grep -q '^X-GB-Stable-Id=' "$APP_DIR/general-bots.desktop" 2>/dev/null || \
     grep -q "Exec=$TARGET/start.sh" "$APP_DIR/general-bots.desktop" 2>/dev/null; then
    rm -f "$APP_DIR/general-bots.desktop"
  fi
fi

# Refresh menu/icon/desktop caches. Defaults are intentionally never changed
# during installation; users choose defaults in Settings → File associations.
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
if [ -d "$DATA_HOME/icons/hicolor" ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t "$DATA_HOME/icons/hicolor" >/dev/null 2>&1 || true
fi
command -v xdg-desktop-menu >/dev/null 2>&1 && xdg-desktop-menu forceupdate >/dev/null 2>&1 || true

echo
echo "Installed."
echo "  Run:        general-bots            (or $TARGET/start.sh)"
echo "  Launcher:   $APP_DIR/org.generalbots.desktop.Launcher.desktop"
echo "  Apps:       $APP_DIR/org.generalbots.desktop.app.*.desktop"
echo "  Manifest:   $MANIFEST"
echo "  State:      ${XDG_DATA_HOME:-$HOME/.local/share}/generalbots"
echo
echo "The first run opens the setup wizard and installs the services it needs."
echo "Remove the suite with: $TARGET/uninstall.sh"

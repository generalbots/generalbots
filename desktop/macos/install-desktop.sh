#!/usr/bin/env bash
# General Bots Desktop Edition — macOS applications folder, per-app launcher
# bundles, Finder alias and document type registration (#4179).
#
# Usage:
#   desktop/macos/install-desktop.sh ["/Applications/General Bots.app"] [version]
#
# Creates Applications/General Bots/ with the launcher and one lightweight
# per-app .app bundle per catalog app (distinct bundle IDs, icons, document
# types), one General Bots Finder alias on the Desktop, registers Launch
# Services metadata and records every owned artifact for uninstall/upgrade.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
HOST_APP="${1:-/Applications/General Bots.app}"
VERSION="${GB_VERSION:-${2:-dev}}"

if [ ! -d "$HOST_APP" ]; then
  echo "missing installed app bundle: $HOST_APP" >&2
  exit 1
fi
HOST_EXE=""
for candidate in "$HOST_APP/Contents/MacOS/generalbots" "$HOST_APP/Contents/MacOS/General Bots" "$HOST_APP/Contents/MacOS/botapp"; do
  if [ -x "$candidate" ]; then HOST_EXE="$candidate"; break; fi
done
if [ -z "$HOST_EXE" ]; then
  echo "missing executable inside $HOST_APP" >&2
  exit 1
fi

APPS_BASE="/Applications"
if [ ! -w "$APPS_BASE" ]; then
  APPS_BASE="$HOME/Applications"
  mkdir -p "$APPS_BASE"
fi
GROUP_DIR="$APPS_BASE/General Bots"
MANIFEST_DIR="$HOME/Library/Application Support/GeneralBots"
MANIFEST="$MANIFEST_DIR/desktop-artifacts.tsv"
DATA_ROOT="$HOME/Library/Application Support/general-bots"
mkdir -p "$MANIFEST_DIR" "$DATA_ROOT"

CATALOG=""
for candidate in "$HOST_APP/Contents/Resources/desktop-apps.tsv" \
  "$(dirname "$HOST_APP")/desktop-apps.tsv" "$ROOT/desktop/linux/apps.tsv"; do
  if [ -s "$candidate" ]; then CATALOG="$candidate"; break; fi
done
FORMATS=""
for candidate in "$HOST_APP/Contents/Resources/desktop-file-formats.tsv" \
  "$(dirname "$HOST_APP")/desktop-file-formats.tsv" "$ROOT/desktop/linux/file-formats.tsv"; do
  if [ -s "$candidate" ]; then FORMATS="$candidate"; break; fi
done
[ -n "$CATALOG" ] || { echo "missing desktop-apps.tsv catalog" >&2; exit 1; }
[ -n "$FORMATS" ] || { echo "missing desktop-file-formats.tsv catalog" >&2; exit 1; }

ICON_SOURCE=""
for candidate in "$HOST_APP/Contents/Resources/icon.icns" "$ROOT/botapp/icons/icon.icns"; do
  if [ -s "$candidate" ]; then ICON_SOURCE="$candidate"; break; fi
done
[ -n "$ICON_SOURCE" ] || { echo "missing icon.icns artwork" >&2; exit 1; }

# Per-app icons are generated from the same artwork by
# `generate-icons --out <dir>` (scripts/botcheck, also run by package.sh).
# Each helper bundle gets its own tinted .icns instead of sharing the host icon.
APP_ICON_SOURCE=""
for candidate in \
  "${GB_DESKTOP_ICON_DIR:-}" \
  "$HOST_APP/Contents/Resources/icons/macos" \
  "$(dirname "$HOST_APP")/icons/macos" \
  "$ROOT/desktop/icons/macos" \
  "$ROOT/desktop/macos/icons/macos"; do
  if [ -n "$candidate" ] && [ -d "$candidate" ]; then APP_ICON_SOURCE="$candidate"; break; fi
done
find_app_icon() {
  local app_id="$1"
  if [ -z "$APP_ICON_SOURCE" ]; then
    echo "missing per-app icon for $app_id; run: cargo run --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features icons --bin generate-icons -- --root . --out desktop/macos/icons" >&2
    exit 1
  fi
  local icon="$APP_ICON_SOURCE/general-bots-${app_id}.icns"
  if [ ! -s "$icon" ]; then
    if [ -n "${GB_DESKTOP_ICON_DIR:-}" ]; then
      # GB_DESKTOP_ICON_DIR may point at the generator output root (icons/).
      icon="$GB_DESKTOP_ICON_DIR/macos/general-bots-${app_id}.icns"
    fi
  fi
  [ -s "$icon" ] || { echo "missing per-app icon for $app_id in $APP_ICON_SOURCE" >&2; exit 1; }
  printf '%s\n' "$icon"
}

LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
CODESIGN_IDENTITY="${GB_CODESIGN_IDENTITY:--}"

# Upgrade/repair: remove previously owned artifacts first.
if [ -s "$MANIFEST" ] && [ -x "$HERE/uninstall-desktop.sh" ]; then
  "$HERE/uninstall-desktop.sh" --artifacts-only --quiet || true
fi

ROLLBACK_ACTIVE=0
ARTIFACTS="$MANIFEST_DIR/artifacts.$$"
printf 'scope\tstable_id\tversion\tpath\n' > "$ARTIFACTS"
TOP_ARTIFACTS="$MANIFEST_DIR/top.$$"
printf 'scope\tstable_id\tversion\tpath\n' > "$TOP_ARTIFACTS"

owner_for() {
  if [ "$APPS_BASE" = "/Applications" ]; then printf 'machine'; else printf 'user'; fi
}
SCOPE="$(owner_for)"

track() {
  local stable_id="$1" path="$2"
  printf '%s\t%s\t%s\t%s\n' "$SCOPE" "$stable_id" "$VERSION" "$path" >> "$ARTIFACTS"
}
track_top() {
  local stable_id="$1" path="$2"
  printf '%s\t%s\t%s\t%s\n' "$SCOPE" "$stable_id" "$VERSION" "$path" >> "$TOP_ARTIFACTS"
}

rollback_registration() {
  local status=$?
  [ "$ROLLBACK_ACTIVE" -eq 1 ] || return 0
  echo "macOS registration failed; rolling back this pass." >&2
  local removed=0 remaining=0 path
  while IFS=$'\t' read -r scope stable_id version path; do
    [ "$scope" = "scope" ] && continue
    [ -n "$path" ] || continue
    if [ -e "$path" ] || [ -L "$path" ]; then
      if [ -d "$path" ] && [[ "$path" == *.app ]]; then rm -rf -- "$path" || remaining=$((remaining + 1)); removed=$((removed + 1));
      else rm -f -- "$path" && removed=$((removed + 1)) || remaining=$((remaining + 1)); fi
    fi
  done < "$ARTIFACTS"
  rm -f -- "$ARTIFACTS" "$TOP_ARTIFACTS"
  echo "Rolled back $removed owned artifact(s); $remaining item(s) need manual cleanup." >&2
  exit "$status"
}
trap rollback_registration ERR
ROLLBACK_ACTIVE=1

mkdir -p "$GROUP_DIR"
track_top "group-folder" "$GROUP_DIR"

xml_escape() {
  printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's/"/\&quot;/g'
}

mime_to_plist() {
  printf '%s' "$1" | sed -e 's/\./_/g'
}

write_doc_types() {
  local app_id="$1" plist="$2"
  local rows
  rows="$(awk -F'\t' -v id="$app_id" 'NR > 1 && $5 == id && $7 == "true" { print $1"\t"$2"\t"$3 }' "$FORMATS")"
  [ -n "$rows" ] || return 0
  {
    printf '  <key>CFBundleDocumentTypes</key>\n  <array>\n'
    printf '    <dict>\n      <key>CFBundleTypeName</key><string>General Bots %s document</string>\n' "$(xml_escape "$app_id")"
    printf '      <key>CFBundleTypeRole</key><string>Editor</string>\n'
    printf '      <key>LSHandlerRank</key><string>Alternate</string>\n'
    printf '      <key>LSItemContentTypes</key>\n      <array>\n'
    while IFS=$'\t' read -r ext mime uti; do
      [ -n "$ext" ] && printf '        <string>%s</string>\n' "$(xml_escape "$uti")"
    done <<< "$rows"
    printf '      </array>\n'
    printf '      <key>CFBundleTypeExtensions</key>\n      <array>\n'
    while IFS=$'\t' read -r ext mime uti; do
      [ -n "$ext" ] && printf '        <string>%s</string>\n' "$(xml_escape "$ext")"
    done <<< "$rows"
    printf '      </array>\n    </dict>\n  </array>\n'
    printf '  <key>UTExportedTypeDeclarations</key>\n  <array>\n'
    while IFS=$'\t' read -r ext mime uti; do
      [ -n "$uti" ] || continue
      printf '    <dict>\n      <key>UTTypeIdentifier</key><string>%s</string>\n' "$(xml_escape "$uti")"
      printf '      <key>UTTypeDescription</key><string>.%s file</string>\n' "$(xml_escape "$ext")"
      printf '      <key>UTTypeConformsTo</key><array><string>public.data</string></array>\n'
      printf '      <key>UTTypeTagSpecification</key><dict>\n'
      printf '        <key>public.filename-extension</key><array><string>%s</string></array>\n' "$(xml_escape "$ext")"
      printf '        <key>public.mime-type</key><array><string>%s</string></array>\n' "$(xml_escape "$mime")"
      printf '      </dict>\n    </dict>\n'
    done <<< "$rows"
    printf '  </array>\n'
  } >> "$plist"
}

make_helper_bundle() {
  local app_id="$1" title="$2" helper_dir="$3" arg_mode="$4"
  local bundle="$GROUP_DIR/$helper_dir"
  local bundle_id
  if [ "$arg_mode" = "launcher" ]; then
    bundle_id="org.generalbots.desktop.Launcher"
  else
    bundle_id="org.generalbots.desktop.app.${app_id}"
  fi
  mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
  if [ "$arg_mode" = "launcher" ]; then
    cp "$ICON_SOURCE" "$bundle/Contents/Resources/AppIcon.icns"
  else
    local app_icon
    app_icon="$(find_app_icon "$app_id")"
    cp "$app_icon" "$bundle/Contents/Resources/AppIcon.icns"
  fi
  local plist="$bundle/Contents/Info.plist"
  {
    printf '<?xml version="1.0" encoding="UTF-8"?>\n'
    printf '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n'
    printf '<plist version="1.0">\n<dict>\n'
    printf '  <key>CFBundleIdentifier</key><string>%s</string>\n' "$(xml_escape "$bundle_id")"
    printf '  <key>CFBundleName</key><string>%s</string>\n' "$(xml_escape "$title")"
    printf '  <key>CFBundleDisplayName</key><string>%s</string>\n' "$(xml_escape "$title")"
    printf '  <key>CFBundleExecutable</key><string>launcher</string>\n'
    printf '  <key>CFBundleIconFile</key><string>AppIcon</string>\n'
    printf '  <key>CFBundlePackageType</key><string>APPL</string>\n'
    printf '  <key>CFBundleShortVersionString</key><string>%s</string>\n' "$(xml_escape "$VERSION")"
    printf '  <key>CFBundleVersion</key><string>%s</string>\n' "$(xml_escape "$VERSION")"
    printf '  <key>LSMinimumSystemVersion</key><string>11.0</string>\n'
    printf '  <key>NSHighResolutionCapable</key><true/>\n'
    printf '  <key>LSMultipleInstancesProhibited</key><true/>\n'
    if [ "$arg_mode" = "app" ]; then
      write_doc_types "$app_id" "$plist"
    fi
    printf '</dict>\n</plist>\n'
  } > "$plist"

  local launcher="$bundle/Contents/MacOS/launcher"
  if [ "$arg_mode" = "launcher" ]; then
    {
      printf '#!/bin/bash\n'
      printf '# Lightweight launcher: forwards typed requests to the installed shared host.\n'
      printf 'HOST=%s\n' "$(printf '%q' "$HOST_EXE")"
      printf 'if [ "$#" -gt 0 ]; then\n'
      printf '  for arg in "$@"; do\n    case "$arg" in --*) exec "$HOST" "$@" ;; esac\n  done\n'
      printf '  args=()\n  for arg in "$@"; do args+=(--open "$arg"); done\n  exec "$HOST" --launcher "${args[@]}"\n'
      printf 'fi\n'
      printf 'exec "$HOST" --launcher\n'
    } > "$launcher"
  else
    {
      printf '#!/bin/bash\n'
      printf '# Lightweight launcher: forwards --app and Finder open-document events to the shared host.\n'
      printf 'HOST=%s\n' "$(printf '%q' "$HOST_EXE")"
      printf 'APP_ID=%s\n' "$(printf '%q' "$app_id")"
      printf 'args=(--app "$APP_ID")\n'
      printf 'if [ "$#" -gt 0 ]; then\n'
      printf '  for arg in "$@"; do\n    case "$arg" in --*) exec "$HOST" "$@" ;; esac\n  done\n'
      printf '  for arg in "$@"; do args+=(--open "$arg"); done\n'
      printf 'fi\n'
      printf 'exec "$HOST" "${args[@]}"\n'
    } > "$launcher"
  fi
  chmod 0755 "$launcher"

  # Preserve signing/notarization: the host bundle is untouched; helper
  # bundles are signed with the configured Developer ID identity (ad-hoc when
  # none is configured) so Gatekeeper/Launch Services keep their identity
  # stable across updates.
  if command -v codesign >/dev/null 2>&1; then
    if [ "${GB_CODESIGN_IDENTITY:-}" != "" ]; then
      codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY" "$bundle" >/dev/null 2>&1 || \
        codesign --force --sign "$CODESIGN_IDENTITY" "$bundle" >/dev/null 2>&1 || true
    else
      codesign --force --sign - "$bundle" >/dev/null 2>&1 || true
    fi
  fi
  if [ -x "$LSREGISTER" ]; then
    "$LSREGISTER" -f "$bundle" >/dev/null 2>&1 || true
  fi
  track "helper-${app_id}" "$bundle"
}

make_helper_bundle "launcher" "General Bots" "General Bots.app" "launcher"

seen=""
while IFS=$'\t' read -r app_id title route category; do
  [ -n "$app_id" ] || continue
  [ "$app_id" != "id" ] || continue
  if ! printf '%s' "$app_id" | grep -Eq '^[a-z0-9][a-z0-9-]*$'; then
    echo "refusing unsafe app id: $app_id" >&2
    exit 1
  fi
  route_file="${route%%[?#]*}"
  if [ -s "$ROOT/botui/ui$route_file" ] || [ -s "$HOST_APP/Contents/Resources/ui$route_file" ]; then :; fi
  if printf '%s\n' "$seen" | grep -qx "$app_id"; then
    echo "duplicate app id: $app_id" >&2
    exit 1
  fi
  seen="$seen
$app_id"
  safe_title="$(printf '%s' "$title" | tr '/:' '--')"
  make_helper_bundle "$app_id" "$safe_title" "$safe_title.app" "app"
done < "$CATALOG"

# One General Bots Finder alias on the Desktop (alias, not duplicate app).
DESKTOP_DIR="$HOME/Desktop"
if [ -d "$DESKTOP_DIR" ]; then
  ALIAS="$DESKTOP_DIR/General Bots"
  rm -f -- "$ALIAS" 2>/dev/null || true
  if command -v osascript >/dev/null 2>&1; then
    osascript -e "tell application \"Finder\" to make alias file to POSIX file \"$GROUP_DIR/General Bots.app\" at POSIX file \"$DESKTOP_DIR\"" >/dev/null 2>&1 || ln -s "$GROUP_DIR/General Bots.app" "$ALIAS"
  else
    ln -s "$GROUP_DIR/General Bots.app" "$ALIAS"
  fi
  if [ -e "$ALIAS" ] || [ -L "$ALIAS" ]; then
    track_top "desktop-alias" "$ALIAS"
  fi
fi

# Launch Services registration for the host and the group.
if [ -x "$LSREGISTER" ]; then
  "$LSREGISTER" -f "$HOST_APP" >/dev/null 2>&1 || true
  "$LSREGISTER" -f "$GROUP_DIR" >/dev/null 2>&1 || true
fi

{
  printf 'scope\tstable_id\tversion\tpath\n'
  grep -v '^scope' "$TOP_ARTIFACTS" || true
  grep -v '^scope' "$ARTIFACTS" || true
} > "$MANIFEST.tmp.$$"
mv "$MANIFEST.tmp.$$" "$MANIFEST"
rm -f -- "$ARTIFACTS" "$TOP_ARTIFACTS"
ROLLBACK_ACTIVE=0
trap - ERR

echo "Registered General Bots in $GROUP_DIR ($(printf '%s\n' "$seen" | grep -c . || true) apps)."
echo "Desktop alias: $DESKTOP_DIR/General Bots"
echo "Manifest: $MANIFEST"
echo "Document types are Open With choices only; macOS keeps the user's default handler until changed in Finder Get Info -> Open With -> Change All."

#!/usr/bin/env bash
# General Bots desktop — assembles the Linux installer tarball.
#
#   ./package.sh <version> <target-dir> <output-dir> [installers-dir] [arch]
#
# <target-dir> holds the built `botapp`, `botserver` and (when available)
# `botui` binaries (target/debug for a local run, target/release on CI).
# <arch> is `x86_64` (default) or `aarch64` and selects the package/stable
# asset/checksum names. <installers-dir>
# is optional: when it contains archives, they are bundled as `installers/` next
# to start.sh (used for the vendors that must be available offline, e.g.
# OtterIO and OC). The same script produces the artifact that CI publishes, so a local
# download simulation and the release asset are byte-for-byte the same layout.
set -euo pipefail

VERSION="${1:?version is required (for example v7.0.0)}"
# Artifacts are named from the version, not the tag: v6.7.1 -> 6.7.1.
VERSION="${VERSION#v}"
TARGET="${2:?target directory is required (for example target/release)}"
OUT="${3:?output directory is required (for example dist)}"
VENDOR="${4:-}"
# Target architecture of the binaries in <target-dir> (x86_64 | aarch64).
ARCH="${5:-x86_64}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PKG="generalbots-${VERSION}-linux-${ARCH}"
DEST="$OUT/$PKG"

[ -x "$TARGET/botapp" ] || { echo "missing $TARGET/botapp" >&2; exit 1; }
[ -x "$TARGET/botserver" ] || { echo "missing $TARGET/botserver" >&2; exit 1; }

rm -rf "$DEST"
mkdir -p "$DEST/ui" "$OUT"

install -m 0755 "$TARGET/botapp"    "$DEST/generalbots"
install -m 0755 "$TARGET/botserver" "$DEST/botserver"
if [ -x "$TARGET/botui" ]; then
  install -m 0755 "$TARGET/botui" "$DEST/botui"
fi
cp -a "$ROOT/botui/ui/suite"  "$DEST/ui/suite"
cp -a "$ROOT/botui/ui/themes" "$DEST/ui/themes"
cp "$ROOT/botserver/.product.desktop-local" "$DEST/.product.desktop-local"
install -m 0755 "$ROOT/desktop/linux/start.sh"    "$DEST/start.sh"
install -m 0755 "$ROOT/desktop/linux/install.sh"  "$DEST/install.sh"
install -m 0755 "$ROOT/desktop/linux/uninstall.sh" "$DEST/uninstall.sh"
cp "$ROOT/desktop/linux/README.txt" "$DEST/README.txt"

# #4179 — packaging gate for the shared desktop catalog. Fail the package when
# two apps share an id, an app route/icon is missing, or a file format row is
# malformed. The app list is checked against the suite registry by botcheck.
[ -s "$ROOT/desktop/linux/apps.tsv" ] || { echo "missing desktop app catalog" >&2; exit 1; }
[ -s "$ROOT/desktop/linux/file-formats.tsv" ] || { echo "missing desktop file format catalog" >&2; exit 1; }
duplicate_apps="$(tail -n +2 "$ROOT/desktop/linux/apps.tsv" | cut -f1 | sort | uniq -d)"
[ -z "$duplicate_apps" ] || { echo "duplicate desktop app ids: $duplicate_apps" >&2; exit 1; }
duplicate_formats="$(tail -n +2 "$ROOT/desktop/linux/file-formats.tsv" | cut -f1 | sort | uniq -d)"
[ -z "$duplicate_formats" ] || { echo "duplicate file format extensions: $duplicate_formats" >&2; exit 1; }
while IFS=$'\t' read -r app_id app_title app_route app_category; do
  [ "$app_id" = "id" ] && continue
  [ -n "$app_id" ] || continue
  # Routes are URL paths and may carry cache-busting query strings or fragments;
  # only the file path part is checked against the packaged UI tree.
  app_file="${app_route%%[?#]*}"
  [ -f "$DEST/ui$app_file" ] || { echo "desktop app $app_id route missing: $app_route" >&2; exit 1; }
done < "$ROOT/desktop/linux/apps.tsv"
while IFS=$'\t' read -r ext mime uti family target capability available reason; do
  [ "$ext" = "ext" ] && continue
  [ -n "$ext" ] || continue
  [ "$available" = "true" ] || [ -n "$reason" ] || { echo "unavailable format $ext has no reason" >&2; exit 1; }
  grep -q "^${target}"$'\t' "$ROOT/desktop/linux/apps.tsv" || { echo "format $ext targets missing app: $target" >&2; exit 1; }
done < "$ROOT/desktop/linux/file-formats.tsv"

# #4179 — generate native icon sizes from the existing artwork and fail when
# any catalog app has no icon. Outputs stay in the package: hicolor PNG sizes
# for Linux, a multi-resolution ICO/ICNS for the host and per-app SVG/ICO
# artwork for entries and Windows shortcuts.
ICON_STAGE="$DEST/icons"
cargo run --locked --quiet --manifest-path "$ROOT/scripts/botcheck/Cargo.toml" --no-default-features --features icons --bin generate-icons -- --root "$ROOT" --out "$ICON_STAGE" \
  || { echo "desktop icon generation or validation failed" >&2; exit 1; }
mkdir -p "$ICON_STAGE/hicolor/scalable/apps" "$ICON_STAGE/windows" "$ICON_STAGE/macos"
for size in 16 24 32 48 64 128 256; do
  [ -s "$ICON_STAGE/png/$size/general-bots.png" ] || { echo "missing generated icon size: $size" >&2; exit 1; }
  mkdir -p "$ICON_STAGE/hicolor/${size}x${size}/apps"
  cp "$ICON_STAGE/png/$size/general-bots.png" "$ICON_STAGE/hicolor/${size}x${size}/apps/general-bots.png"
done
rm -rf "$ICON_STAGE/png"
[ -s "$ICON_STAGE/general-bots.ico" ] || { echo "missing generated generalbots.ico" >&2; exit 1; }
[ -s "$ICON_STAGE/general-bots.icns" ] || { echo "missing generated generalbots.icns" >&2; exit 1; }
cp "$ICON_STAGE/general-bots.ico" "$DEST/generalbots.ico"
cp "$ICON_STAGE/general-bots.icns" "$DEST/generalbots.icns"
cp "$ICON_STAGE/hicolor/256x256/apps/general-bots.png" "$DEST/generalbots.png"
while IFS=$'\t' read -r app_id app_title app_route app_category; do
  [ "$app_id" = "id" ] && continue
  [ -n "$app_id" ] || continue
  [ -s "$ICON_STAGE/apps/general-bots-${app_id}.svg" ] || { echo "missing generated icon for app: $app_id" >&2; exit 1; }
  [ -s "$ICON_STAGE/apps/general-bots-${app_id}.ico" ] || { echo "missing generated Windows icon for app: $app_id" >&2; exit 1; }
  [ -s "$ICON_STAGE/apps/general-bots-${app_id}.icns" ] || { echo "missing generated macOS icon for app: $app_id" >&2; exit 1; }
  cp "$ICON_STAGE/apps/general-bots-${app_id}.svg" "$ICON_STAGE/hicolor/scalable/apps/general-bots-${app_id}.svg"
  cp "$ICON_STAGE/apps/general-bots-${app_id}.ico" "$ICON_STAGE/windows/general-bots-${app_id}.ico"
  cp "$ICON_STAGE/apps/general-bots-${app_id}.icns" "$ICON_STAGE/macos/general-bots-${app_id}.icns"
done < "$ROOT/desktop/linux/apps.tsv"
rm -f "$ICON_STAGE"/apps/general-bots-*.svg "$ICON_STAGE"/apps/general-bots-*.ico "$ICON_STAGE"/apps/general-bots-*.icns
rmdir "$ICON_STAGE/apps"
cp "$ROOT/desktop/linux/apps.tsv"         "$DEST/desktop-apps.tsv"
cp "$ROOT/desktop/linux/file-formats.tsv" "$DEST/desktop-file-formats.tsv"
install -m 0644 "$ROOT/desktop/windows/install-desktop.ps1" "$DEST/install-desktop.ps1" 2>/dev/null || true
install -m 0644 "$ROOT/desktop/windows/uninstall-desktop.ps1" "$DEST/uninstall-desktop.ps1" 2>/dev/null || true
install -m 0644 "$ROOT/desktop/macos/install-desktop.sh" "$DEST/install-desktop-macos.sh" 2>/dev/null || true
install -m 0644 "$ROOT/desktop/macos/uninstall-desktop.sh" "$DEST/uninstall-desktop-macos.sh" 2>/dev/null || true

# Vendored components travel with the installer: the first run copies them into
# the user's cache and only downloads what is still missing.
if [ -n "$VENDOR" ] && [ -d "$VENDOR" ]; then
  mkdir -p "$DEST/installers"
  cp -a "$VENDOR/." "$DEST/installers/"
fi

tar -czf "$OUT/${PKG}.tar.gz" -C "$OUT" "$PKG"
rm -rf "$DEST"
# Only the versioned name is produced here. The stable
# /releases/latest/download/generalbots-linux-<arch>.tar.gz alias is created by
# the publish job, so the CI artifact does not carry a second ~800 MB copy of
# every format (it was ~4.9 GB of pure duplication per release).
SUMS="SHA256SUMS-linux"
[ "$ARCH" = "x86_64" ] || SUMS="SHA256SUMS-linux-${ARCH}"
( cd "$OUT" && sha256sum "${PKG}.tar.gz" > "$SUMS" )

echo "built $OUT/${PKG}.tar.gz"
ls -lh "$OUT/${PKG}.tar.gz"

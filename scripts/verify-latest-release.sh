#!/usr/bin/env bash
# Verifies that the documented release download links resolve and that the
# newest product release carries the expected desktop assets.
#
# Product releases are tagged vMAJOR.MINOR.PATCH and carry the desktop assets.
# Other release lines (for example gblite-v* or component builds) may take
# GitHub's "latest" alias, so this picks the newest published v* product release.
#
# Usage:
#   scripts/verify-latest-release.sh [repository-root]
#
# Environment:
#   REPO / GITHUB_REPOSITORY   owner/name (default generalbots/generalbots)
#   GH_TOKEN / GITHUB_TOKEN    optional; raises the API rate limit
set -euo pipefail

ROOT="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
REPO="${REPO:-${GITHUB_REPOSITORY:-generalbots/generalbots}}"
API="${GITHUB_API_URL:-https://api.github.com}"
TOKEN="${GH_TOKEN:-${GITHUB_TOKEN:-}}"

fail() {
  echo "::error::$*" >&2
  exit 1
}

notice() {
  echo "::warning::$*" >&2
}

api_get() {
  local path="$1"
  if [ -n "$TOKEN" ]; then
    curl -fsSL -H "Authorization: Bearer ${TOKEN}" \
      -H "Accept: application/vnd.github+json" "${API}/${path}"
  else
    curl -fsSL -H "Accept: application/vnd.github+json" "${API}/${path}"
  fi
}

echo "checking releases of ${REPO}"

releases_json="$(api_get "repos/${REPO}/releases?per_page=100")"
release_json="$(printf '%s' "$releases_json" | jq -c '
  ([.[] | select(.draft == false and .prerelease == false
                 and (.tag_name | test("^v[0-9]+\\.[0-9]+\\.[0-9]+$")))]
   | sort_by(.published_at) | last) // empty')"
[ -n "$release_json" ] && [ "$release_json" != "null" ] \
  || fail "no published product release (vMAJOR.MINOR.PATCH) found for ${REPO}"
tag="$(printf '%s' "$release_json" | jq -r '.tag_name // ""')"
[ -n "$tag" ] || fail "no product release tag found for ${REPO}"

echo "newest product release: ${tag}"

assets="$(printf '%s' "$release_json" | jq -r '.assets[]?.name')"

has_asset() {
  grep -Fxq "$1" <<<"$assets"
}

for required in generalbots-linux-x86_64.tar.gz SHA256SUMS-linux; do
  has_asset "$required" \
    || fail "newest product release ${tag} has no ${required} asset (the documented links will 404)"
  echo "asset present: ${required}"
done

# #2110 — one release must carry every platform. A Linux-only release (the
# v7.0.34 shape) is a regression, not a valid "latest": the assets below are
# what `release.yml` refuses to publish without.
require_pattern() {
  local label="$1" pattern="$2"
  if ! grep -Eq "$pattern" <<<"$assets"; then
    fail "newest product release ${tag} has no ${label} asset (${pattern}); the release is incomplete"
  fi
  echo "asset present: ${label}"
}

require_pattern "Windows executable" '^generalbots-x64\.exe$'
require_pattern "Windows MSI" '^generalbots-x64\.msi$'
require_pattern "Windows NSIS setup" '^generalbots-x64-setup\.exe$'
require_pattern "macOS dmg" '^generalbots-[0-9.]+-macos-(arm64|x86_64)\.dmg$'
require_pattern "macOS app archive" '^generalbots-[0-9.]+-macos-(arm64|x86_64)\.app\.zip$'
# #2455 — GitHub rejects a single asset >= 2 GiB, so release.yml does not
# publish the bootable ISO as one file. It ships a zstd-compressed, split
# image plus the reassembly recipe and the checksums that verify the parts.
# Requiring the old `generalbots-os.iso` shape would flag every current
# release as incomplete (see the v7.0.36 "Release links" nightly failure).
require_pattern "bootable ISO parts" '^generalbots-os\.iso\.zst\.[0-9]+\.part$'
require_pattern "ISO reassembly recipe" '^generalbots-os\.iso\.zst\.sha256$'
require_pattern "ISO checksums" '^SHA256SUMS-os$'
require_pattern "payload ISO" '^generalbots-payload\.iso$'
require_pattern "payload checksums" '^SHA256SUMS-payload$'
require_pattern "release manifest" '^MANIFEST\.json$'
require_pattern "combined checksums" '^SHA256SUMS$'

# Every documented release download URL must resolve, whether it uses the
# /releases/latest/download/ alias or explicit tag /releases/download/vX.Y.Z/.
mapfile -t urls < <(
  {
    grep -rhoE 'https://github\.com/[^[:space:]"'"'"')]+/releases/(latest/download|download/v[0-9]+\.[0-9]+\.[0-9]+)/[A-Za-z0-9._-]+' \
      "$ROOT/README.md" \
      "$ROOT/desktop/linux/README.txt" \
      "$ROOT/desktop/linux/start.sh" \
      "$ROOT/desktop/linux/install.sh" 2>/dev/null || true
  } | sort -u
)

[ "${#urls[@]}" -gt 0 ] || fail "no release download URLs found in the docs"

for url in "${urls[@]}"; do
  asset="${url##*/}"
  # Documentation templates such as .../generalbots-linux-${ARCH}.tar.gz are
  # not concrete links; skip the truncated asset name they produce.
  if [[ "$asset" == *- ]]; then
    notice "skipping template URL ${url}"
    continue
  fi
  status="$(curl -fsSIL --retry 5 --retry-delay 5 -o /dev/null -w '%{http_code}' "$url" || true)"
  [ "$status" = "200" ] || fail "documented link returned HTTP ${status}: ${url}"
  echo "link ok: ${url}"
done

# The source tree should agree with the released product version. This is a
# warning, not a failure: a build that failed for a newer commit must not make
# the (still valid) stable links look broken.
source_version="$(cargo run --locked --quiet --manifest-path "$ROOT/scripts/botcheck/Cargo.toml" --no-default-features --features tools,audit --bin content-tools -- release_version --root "$ROOT" current)"
expected="${tag#v}"
if [ "$source_version" != "$expected" ]; then
  notice "latest release ${tag} does not match the source version ${source_version}"
fi

echo "release download links are healthy (newest product release ${tag})"

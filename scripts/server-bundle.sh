#!/usr/bin/env bash
# Assemble one immutable, version-matched Linux distribution. Build first with
# cargo build --locked [--profile fast|release] from the workspace root.
set -euo pipefail
cd "$(dirname "$0")/.."
profile=${1:?expected debug, fast or release}
case "$profile" in debug|fast|release) ;; *) exit 2 ;; esac
dest=${2:?expected output directory}
mkdir -p "$dest"
dest=$(realpath "$dest")
stage=$(mktemp -d "$dest/.stage.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
out="$stage/server-bundle"
mkdir "$out"
cp scripts/server-binaries.txt "$out/"
while read -r bin; do
  src="${CARGO_TARGET_DIR:-target}/$profile/$bin"
  test -x "$src" || { echo "Missing server executable: $src" >&2; exit 1; }
  if [[ $profile == debug ]]; then
    strip --strip-unneeded -o "$out/$bin" "$src"
    chmod 755 "$out/$bin"
  else
    install -m 755 "$src" "$out/$bin"
  fi
done < scripts/server-binaries.txt
cp -a botui/ui "$out/ui"
printf 'commit=%s\nref=%s\nprofile=%s\nbuilt=%s\n' \
  "$(git rev-parse HEAD)" "${GITHUB_REF_NAME:-$(git branch --show-current)}" "$profile" "$(date -u +%FT%TZ)" > "$out/BUILD-INFO"
(
  cd "$out"
  find . -type f ! -path ./CONTENTS.sha256 -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > CONTENTS.sha256
)
archive="server-$profile.tar.gz"
tar -C "$stage" -cf - server-bundle | gzip -1 > "$stage/$archive"
mv "$stage/$archive" "$dest/$archive"
(cd "$dest" && sha256sum "$archive" > SHA256SUMS)

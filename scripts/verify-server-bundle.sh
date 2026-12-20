#!/usr/bin/env bash
# Verify the extracted files without relying on Cargo, the checkout's target
# directory or an existing database. Run before the first service is stopped.
set -euo pipefail
manifest=$(realpath "$(dirname "$0")/server-binaries.txt")
cd "${1:?expected extracted server-bundle directory}"
cmp "$manifest" server-binaries.txt
sha256sum -c --quiet CONTENTS.sha256
test -s ui/suite/desktop.html
test -d ui/login
test -d ui/cloud
while read -r bin; do
  [[ -x $bin && -f $bin && ! -L $bin ]] || { echo "Missing executable: $bin" >&2; exit 1; }
  case "$bin" in botserver|botserver-tools|botui) continue ;; esac
  timeout 15 "./$bin" --print-role-spec | jq -er --arg bin "$bin" '
    if .binary == $bin and (.capabilities | length > 0)
    then [.binary, .role] | join(" ")
    else error("invalid role specification for " + $bin) end'
done < "$manifest"

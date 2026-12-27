#!/usr/bin/env bash
# Called by the Linux development launcher before BotServer provisions the stack.
set -euo pipefail
umask 077
repo="$(cd "$(dirname "$0")/.." && pwd)"
release=RELEASE.2026-12-15T19-14-38Z
release_sha=09be17bd75425250dc9634905e9d237a16b30cecb4cedbe50fa2b568e108f69c
source_sha=64acdbd653bf08f0c5ef02eadfa20a79bdaef50e22eef17166e4b9d5785489b5
cache="$BOTSERVER_INSTALLERS_PATH/otterio"
work="$(mktemp -d "$TMPDIR/drive-build.XXXXXX")"
# Go deliberately makes downloaded module files read-only. Restore owner write
# permission before cleanup so a successful compatibility build does not turn
# into a launcher failure from the EXIT trap.
cleanup() {
  chmod -R u+w "$work" 2>/dev/null || true
  rm -rf -- "$work"
}
trap cleanup EXIT
printf '%s  %s\n' "$release_sha" "$cache" | sha256sum --check --status || {
  echo "Drive startup requires the matching OtterIO release in the installer cache." >&2
  exit 1
}
runtime="$BOTSERVER_STACK_PATH/conf/dev-runtime"
install -d -m 700 "$runtime"
stage_runtime() {
  local staged
  staged="$(mktemp "$runtime/otterio.XXXXXX")"
  install -m 700 "$1" "$staged"
  mv "$staged" "$runtime/otterio"
}
install -m 700 "$cache" "$work/otterio"
if "$work/otterio" --version >"$work/probe.log" 2>&1; then
  # Prefer the pinned release even when an existing stack still has an older
  # installed binary. Leave its data directory and provisioning state intact.
  stage_runtime "$work/otterio"
  exit 0
fi
grep -q 'cmd.mustGetLocalIP4' "$work/probe.log" || { cat "$work/probe.log" >&2; exit 1; }
if [[ -f "$runtime/otterio.source-sha" && "$(<"$runtime/otterio.source-sha")" == "$source_sha" ]] &&
  OTTERIO_LOOPBACK_ONLY=1 "$runtime/otterio" --version >/dev/null 2>&1; then
  exit 0
fi
fetch() {
  local saved="$BOTSERVER_INSTALLERS_PATH/$3.tar.gz"
  if [ -f "$saved" ] && printf '%s  %s\n' "$3" "$saved" | sha256sum --check --status; then
    cp "$saved" "$2"
  else
    curl -fsSL --proto '=https' --proto-redir '=https' --retry 2 "$1" -o "$2"
    printf '%s  %s\n' "$3" "$2" | sha256sum --check --status
    install -m 600 "$2" "$saved"
  fi
}
fetch "https://codeload.github.com/soulteary/otterio/tar.gz/refs/tags/$release" "$work/source.tgz" "$source_sha"
mkdir "$work/src"
tar -xzf "$work/source.tgz" -C "$work/src" --strip-components=1
cd "$work/src"
patch -p1 < "$repo/scripts/otterio-loopback.patch"
if [[ "$(go version 2>/dev/null || true)" != 'go version go1.27.5 linux/amd64' ]]; then
  fetch https://dl.google.com/go/go1.27.5.linux-amd64.tar.gz "$work/go.tgz" 174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91
  tar -xzf "$work/go.tgz" -C "$work"
  export PATH="$work/go/bin:$PATH"
fi
export GOPATH="${GOPATH:-$work/gopath}" GOCACHE="${GOCACHE:-$work/gocache}"
CGO_ENABLED=0 GOTOOLCHAIN=local go build -mod=readonly -trimpath -ldflags='-s -w' -o "$work/local-drive" .
OTTERIO_LOOPBACK_ONLY=1 "$work/local-drive" --version
stage_runtime "$work/local-drive"
printf '%s\n' "$source_sha" > "$runtime/otterio.source-sha"

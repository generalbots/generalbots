#!/usr/bin/env bash
# Run inside the srv1 bot container. The caller has verified the archive digest.
# Keep the two systemd units and their existing users, environment and ports.
set -euo pipefail
bin=/opt/gbo/bin
units=/etc/systemd/system
archive=${1:?missing archive}
mode=${2:?expected server or ui}
[[ $mode == server || $mode == ui ]] || exit 2
stage=$(mktemp -d "$bin/.deploy.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
if [[ $mode == server ]]; then
  tar -xzf "$archive" -C "$stage" --strip-components=1
  (cd "$stage" && sha256sum -c --quiet CONTENTS.sha256)
  mapfile -t binaries < "$stage/server-binaries.txt"
  for required in botserver botgateway botrealtime botui; do
    grep -Fxq "$required" "$stage/server-binaries.txt" || exit 1
  done
  for name in "${binaries[@]}"; do
    [[ $name =~ ^bot[a-z0-9-]+$ && -x $stage/$name && ! -L $stage/$name ]]
  done
  files=("${binaries[@]}" server-binaries.txt CONTENTS.sha256 BUILD-INFO ui)
else
  mkdir "$stage/ui"
  tar -xzf "$archive" -C "$stage/ui"
  files=(ui)
fi
test -s "$stage/ui/suite/desktop.html"
backup="$stage/previous"
mkdir "$backup"
for name in "${files[@]}"; do
  if [[ -e $bin/$name ]]; then cp -a "$bin/$name" "$backup/"; fi
done

dropin() { echo "$units/$1.service.d/80-generalbots-roles.conf"; }
if [[ $mode == server ]]; then
  for unit in botserver botui; do
    conf=$(dropin "$unit")
    if [[ -f $conf ]]; then cp -a "$conf" "$backup/$unit.conf"; fi
  done
fi

rollback() {
  local rc=$?
  trap - ERR
  set +e
  echo 'Deployment failed. Restoring the previous executables, UI and units.' >&2
  if [[ $mode == server ]]; then
    systemctl stop botserver botui
    for unit in botserver botui; do
      conf=$(dropin "$unit")
      if [[ -f $backup/$unit.conf ]]; then
        cp -a "$backup/$unit.conf" "$conf"
      else
        rm -f "$conf"
      fi
    done
    systemctl daemon-reload
  fi
  for name in "${files[@]}"; do
    if [[ -e $bin/$name || -L $bin/$name ]]; then
      mv -T "$bin/$name" "$stage/failed-$name" || trap - EXIT
    fi
    if [[ -e $backup/$name || -L $backup/$name ]]; then
      mv -T "$backup/$name" "$bin/$name" || trap - EXIT
    fi
  done
  if [[ $added_oc == true ]]; then unlink "$bin/oc"; fi
  if [[ $mode == server ]]; then systemctl start botserver botui; fi
  exit "$rc"
}

healthy() {
  systemctl is-active --quiet botserver &&
    systemctl is-active --quiet botui &&
    [[ -x $bin/oc || -x $bin/mc ]] &&
    curl -fsS --max-time 5 -o /dev/null http://localhost:5858/health &&
    curl -fsS --max-time 5 -o /dev/null http://localhost:5859/health &&
    curl -fsS --max-time 5 -o /dev/null http://localhost:5859/suite/desktop.html || return 1
  if [[ $mode == server ]]; then
    local name
    for name in "${binaries[@]}"; do
      case "$name" in botserver|botui|botserver-tools) continue ;; esac
      # /proc/comm truncates long names such as botintegrationworker.
      local found=false
      for exe in /proc/[0-9]*/exe; do
        if [[ $exe -ef $bin/$name ]]; then found=true; break; fi
      done
      "$found" || return 1
    done
  fi
}

added_oc=false
trap rollback ERR
if [[ $mode == server ]]; then
  systemctl stop botserver botui
  mkdir -p "$units/botserver.service.d" "$units/botui.service.d"
  printf '%s\n' '[Service]' 'Environment=PORT=5858' 'Environment=INCUS_SOCKET=/tmp/incus.sock' 'ExecStart=' "ExecStart=$bin/botgateway --noconsole --local-services" > "$(dropin botserver)"
  printf '%s\n' '[Service]' "WorkingDirectory=$bin" 'Environment=BOTUI_PORT=5859' 'Environment=BOTSERVER_URL=http://127.0.0.1:5858' 'ExecStart=' "ExecStart=$bin/botrealtime" > "$(dropin botui)"
  systemctl daemon-reload
fi
if [[ -x $bin/mc && ! -e $bin/oc ]]; then ln -s "$bin/mc" "$bin/oc"; added_oc=true; fi
for name in "${files[@]}"; do
  if [[ -d $bin/$name ]]; then mv "$bin/$name" "$stage/replaced-$name"; fi
  mv -fT "$stage/$name" "$bin/$name"
done
if [[ $mode == server ]]; then systemctl start botserver botui; fi
for _ in {1..60}; do
  if healthy; then
    sleep 10
    if healthy; then
      trap - ERR
      rm -rf -- "$bin/.previous-$mode"
      mv "$backup" "$bin/.previous-$mode"
      echo "Verified stable $mode installation"
      exit 0
    fi
  fi
  sleep 5
done
echo 'Post-deploy checks failed' >&2
false

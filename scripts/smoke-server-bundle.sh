#!/usr/bin/env bash
# CI only: run the actual distribution with a disposable, migrated-on-boot DB.
set -euo pipefail
: "${DATABASE_URL:?provide a disposable PostgreSQL database}"
: "${BOTSERVER_STACK_PATH:?provide an isolated stack path}"
cd "${1:?expected extracted server-bundle directory}"
# The browser job keeps its server alive for the rest of the suite.
if [[ -n ${2:-} ]]; then
  pid=$2
  : "${GB_REPLICA_ID:?missing replica ID}"
  [[ $GB_REPLICA_ID =~ ^[A-Za-z0-9_-]+$ && $pid =~ ^[0-9]+$ ]] || exit 2
else
  export GB_REPLICA_ID="bundle-test-$$"
  log="${RUNNER_TEMP:-$PWD}/platform-smoke.log"
  args=()
  if [[ ${GB_SMOKE_CONTAINER:-0} == 1 ]]; then args+=(--container); fi
  ./botserver "${args[@]}" >"$log" 2>&1 &
  pid=$!
  stop() {
    local rc=$?
    trap - EXIT
    kill -TERM "$pid" 2>/dev/null || true
    wait "$pid" || rc=1
    if ((rc == 0)); then
      local stopped
      if ! stopped=$(psql "$DATABASE_URL" -XAtq -v ON_ERROR_STOP=1 -c "
        SELECT count(DISTINCT role) FROM scale_workers
        WHERE replica_id = '$GB_REPLICA_ID' AND state = 'stopped'
          AND role IN ('office','agents','inference','vibe','vibe-host','mail','scheduler','integrations')") || [[ $stopped != 8 ]]; then
        echo 'Expected all eight worker roles to stop cleanly.' >&2
        rc=1
      fi
    fi
    if ((rc)); then echo "Startup failed. See $log" >&2; fi
    exit "$rc"
  }
  trap stop EXIT
fi
ready() {
  local port
  for port in 8080 3000 4000 5000; do
    curl --max-time 5 -fs -o /dev/null "http://127.0.0.1:$port/health" || return 1
  done
  curl --max-time 5 -fs http://127.0.0.1:8080/api/product |
    jq -e '.apps | type == "array" and length > 0' > /dev/null || return 1
  curl --max-time 5 -fs -o /dev/null http://127.0.0.1:3000/suite/desktop.html || return 1
  curl --max-time 5 -fs http://127.0.0.1:3000/ | grep -q '<html' || return 1
  curl --max-time 5 -fs http://127.0.0.1:4000/store | grep -q '<html' || return 1
  curl --max-time 5 -fs -o /dev/null http://127.0.0.1:5000/ || return 1
  curl --max-time 5 -fs -o /dev/null http://127.0.0.1:5000/login || return 1
  local count
  count=$(psql "$DATABASE_URL" -XAtq -v ON_ERROR_STOP=1 -c "
    SELECT count(DISTINCT role) FROM scale_workers
    WHERE replica_id = '$GB_REPLICA_ID' AND state IN ('ready','busy')
      AND last_heartbeat_ms > extract(epoch FROM clock_timestamp())*1000-15000
      AND role IN ('office','agents','inference','vibe','vibe-host','mail','scheduler','integrations')") || return 1
  [[ $count == 8 ]]
}
for _ in {1..180}; do
  kill -0 "$pid" 2>/dev/null || exit 1
  if ready; then
    sleep 3
    ready || exit 1
    echo 'All four HTTP listeners and eight worker heartbeats verified.'
    exit 0
  fi
  sleep 2
done
echo 'Timed out waiting for the complete server bundle' >&2
exit 1

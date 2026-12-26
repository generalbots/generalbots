#!/usr/bin/env bash
# Disposable localhost UAT only.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
cache="$HOME/.cache/vibe/tmp/gb-uat"
mkdir -p "$cache"
chmod 700 "$cache"
run=$(mktemp -d "$cache/run.XXXXXXXX")
for tool in chromium jq openssl curl python3; do
    command -v "$tool" >/dev/null || { echo "Missing $tool"; exit 1; }
done
python3 -c 'import websocket' || { echo 'Install websocket-client in your Python environment'; exit 1; }
login=5000
suite=3000
if grep -q 'id="login-email"' <<<"$(curl -fsS http://localhost:3000/)"; then
    login=3000
    suite=5000
fi
curl -fsS "http://localhost:$login/" | grep 'id="login-email"' >/dev/null
curl -fsS "http://localhost:$suite/suite/desktop.html" >/dev/null
curl -fsS http://localhost:8300/debug/ready >/dev/null
sed -n '/^<!-- local-uat-cdp -->$/,/^<!-- end-local-uat-cdp -->$/p' AGENTS.md |
    sed '1,2d;$d' | sed '$d' > "$run/browser.py"
test -s "$run/browser.py"
flags=()
if [[ -z ${DISPLAY:-} && -z ${WAYLAND_DISPLAY:-} ]]; then flags+=(--headless); fi
for name in alice bob; do
    email="$name.generalbots@example.com"
    if [[ ! -s "$cache/$name" ]]; then
        pat="${BOTSERVER_STACK_PATH:?Set the disposable stack path}/conf/directory/admin-pat.txt"
        test -s "$pat" || { echo "Missing installer PAT"; exit 1; }
        printf '%sAa9!' "$(openssl rand -hex 20)" > "$run/$name"
        jq -n --arg email "$email" --arg name "$name" --rawfile pw "$run/$name" \
          '{userName:$email,profile:{firstName:$name,lastName:"GeneralBots"},email:{email:$email,isEmailVerified:true},password:$pw}' |
          curl -fsS -H @<(printf 'Authorization: Bearer %s\n' "$(<"$pat")") \
            -H 'Host: localhost' -H 'Content-Type: application/json' --data-binary @- \
            http://localhost:8300/management/v1/users/human/_import |
          jq -e '.userId != null' >/dev/null || { echo "Import failed for $name. Existing users are never reset."; exit 1; }
        mv "$run/$name" "$cache/$name"
    fi
    profile="$run/$name-profile"
    chromium "${flags[@]}" --user-data-dir="$profile" --no-first-run --remote-debugging-port=0 \
      "http://localhost:$login/" >"$run/$name.log" 2>&1 &
    browser=$!
    for step in ready submit signed suite authenticated docs editor; do
        ok=false
        for attempt in {1..40}; do
            kill -0 "$browser" || { echo "See $run/$name.log"; exit 1; }
            if python3 "$run/browser.py" "$profile" "$name" "$login" "$suite" "$step"; then ok=true; break; fi
            case "$step" in submit|suite|docs) break;; esac
            sleep .5
        done
        "$ok" || { echo "$name failed at $step. Check stack and cached credentials."; exit 1; }
    done
done
echo "Both Docs sessions ready. Private Chromium profiles: $run"

"""One local UAT action per process. Output excludes passwords, tokens and user IDs."""
import argparse
import http.client
import json
import os
from pathlib import Path
import re
import time
from urllib.parse import urlsplit

from websockets.sync.client import connect

ORIGIN = "http://localhost:3000"
DESKTOP = ORIGIN + "/suite/desktop.html"


def target(profile, expected):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        try:
            port = int((profile / "DevToolsActivePort").read_text().splitlines()[0])
            client = http.client.HTTPConnection("localhost", port, timeout=3)
            try:
                client.request("GET", "/json/list")
                pages = [t for t in json.load(client.getresponse()) if t["type"] == "page"]
            finally:
                client.close()
            if len(pages) == 1 and pages[0]["url"].split("?", 1)[0].split("#", 1)[0] == expected:
                url = urlsplit(pages[0]["webSocketDebuggerUrl"])
                if url.port != port or not re.fullmatch(r"/devtools/page/[a-fA-F0-9]+", url.path):
                    raise SystemExit("Unexpected browser debugging endpoint")
                return f"ws://localhost:{port}{url.path}"
        except (OSError, IndexError, ValueError, http.client.HTTPException):
            pass
        time.sleep(0.25)
    raise SystemExit(f"{profile.name}: expected a single local tab at {expected}")


def call(ws, method, **params):
    ws.send(json.dumps({"id": 1, "method": method, "params": params}))
    while True:
        message = json.loads(ws.recv(timeout=45))
        if message.get("id") == 1:
            if "error" in message or "exceptionDetails" in message["result"]:
                raise SystemExit(f"Browser action failed in {method}")
            return message["result"]


def evaluate(ws, expression):
    return call(ws, "Runtime.evaluate", expression=expression, returnByValue=True,
                awaitPromise=True)["result"].get("value")


def fixture(name):
    meta = (Path(os.environ["BOTSERVER_STACK_PATH"]) / "conf/directory").stat()
    cache = Path.home() / ".cache/vibe/tmp" / f"gb-uat-{meta.st_dev}-{meta.st_ino}"
    path = cache / f"{name}.json"
    for item in (cache, path):
        if item.is_symlink() or item.stat().st_uid != os.getuid() or item.stat().st_mode & 0o077:
            raise SystemExit("UAT credentials require owner-only permissions")
    data = json.loads(path.read_text())
    if not re.fullmatch(name + r"-[0-9a-f]{16}@example\.test", data["email"]):
        raise SystemExit("Expected the generated local fixture")
    return data


def login(ws, profile):
    deadline = time.monotonic() + 15
    while not evaluate(ws, """location.href === 'http://localhost:3000/health' &&
            document.readyState === 'complete' && document.contentType === 'application/json'"""):
        if time.monotonic() >= deadline:
            raise SystemExit(f"{profile.name}: local health page not ready for sign-in")
        time.sleep(0.2)
    account = fixture(profile.name)
    payload = json.dumps({k: account[k] for k in ("email", "password")})
    # The normal login endpoint alone sets the browser's HttpOnly cookie.
    result = evaluate(ws, """(async () => {
        if (location.href !== 'http://localhost:3000/health') return {};
        const r = await fetch('/api/auth/login', {
          method: 'POST', credentials: 'same-origin', redirect: 'error',
          headers: {'Content-Type': 'application/json'}, body: JSON.stringify(""" + payload + """)
        });
        const j = await r.json();
        return {status:r.status, ok:j.success === true && !j.requires_2fa, id:j.user_id};
    })()""")
    if result.get("status") != 200 or not result.get("ok") or not result.get("id"):
        raise SystemExit(f"{profile.name}: login failed (HTTP {result.get('status')})")
    (profile / "identity").write_text(str(result["id"]))
    print(f"{profile.name}: login HTTP 200")


def verify(ws, profile):
    expected = fixture(profile.name)["email"]
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        ready = evaluate(ws, """location.origin === 'http://localhost:3000' &&
            location.pathname === '/suite/desktop.html' && document.readyState === 'complete' &&
            !!document.querySelector('#desktop-content') && !!document.querySelector('#taskbar')""")
        if ready:
            break
        time.sleep(0.25)
    else:
        raise SystemExit(f"{profile.name}: desktop did not load")
    expected_org = (profile.parent / "organization").read_text()
    expected_id = (profile / "identity").read_text()
    for attempt in range(9):
        result = evaluate(ws, """(async () => {
            const r = await fetch('/api/auth/me', {cache:'no-store', redirect:'error'});
            if (!r.ok) return {status:r.status};
            const j = await r.json();
            return {status:r.status, id:j.id, email:j.email, org:j.organization_id,
                    authenticated:j.is_anonymous === false};
        })()""")
        if result.get("status") in (429, 502, 503, 504) and attempt < 8:
            time.sleep(min(15, 2 ** attempt))
            continue
        if result.get("status") != 200:
            raise SystemExit(f"{profile.name}: account check HTTP {result.get('status')}")
        if (not result.get("authenticated") or result.get("org") != expected_org
                or result.get("email") != expected or str(result.get("id")) != expected_id):
            raise SystemExit(f"{profile.name}: account or organization mismatch")
        break
    drive = evaluate(ws, """fetch('/api/files/list', {cache:'no-store', redirect:'error'})
        .then(r => r.status)""")
    if drive != 200:
        raise SystemExit(f"{profile.name}: Drive unavailable (HTTP {drive})")
    print(f"{profile.name}: authenticated account and workspace matched, Drive HTTP 200")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("profile", type=Path)
    parser.add_argument("action", choices=["login", "desktop", "verify", "reload"])
    args = parser.parse_args()
    if args.profile.name not in ("alice", "bob"):
        raise SystemExit("Invalid local fixture name")
    url = ORIGIN + "/health" if args.action in ("login", "desktop") else DESKTOP
    with connect(target(args.profile, url), proxy=None, open_timeout=6) as ws:
        if args.action == "login":
            login(ws, args.profile)
        elif args.action == "desktop":
            call(ws, "Page.navigate", url=DESKTOP)
            print(f"{args.profile.name}: opening desktop")
        elif args.action == "reload":
            call(ws, "Page.reload", ignoreCache=True)
            print(f"{args.profile.name}: reloading desktop")
        else:
            verify(ws, args.profile)


if __name__ == "__main__":
    main()

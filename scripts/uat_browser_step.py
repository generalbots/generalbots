"""One local UAT action per process. Output excludes passwords, tokens and user IDs."""
import argparse
import http.client
import json
import os
from pathlib import Path
import re
import time
import urllib.request
from urllib.parse import urlsplit

from websockets.sync.client import connect

ORIGIN = "http://localhost:3000"
DESKTOP = ORIGIN + "/suite/desktop.html"


def target(profile, expected):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        try:
            port = int((profile / "DevToolsActivePort").read_text().splitlines()[0])
            version = json.load(urllib.request.urlopen(f"http://localhost:{port}/json/version"))
            browser_url = urlsplit(version["webSocketDebuggerUrl"])
            if browser_url.port != port:
                raise SystemExit("Unexpected browser debugging port")
            if re.fullmatch(r"/devtools/browser/[0-9a-f-]+", browser_url.path):
                tabs = json.load(urllib.request.urlopen(f"http://localhost:{port}/json/list"))
                pages = [tab for tab in tabs if tab["type"] == "page"]
                if not pages or (len(pages) == 1 and pages[0]["url"] != expected):
                    time.sleep(0.25)
                    continue
                if len(pages) != 1:
                    raise SystemExit(f"{profile.name}: expected one Chromium tab at {expected}")
                page_id = pages[0]["id"]
                if not re.fullmatch(r"[A-Fa-f0-9]+", page_id):
                    raise SystemExit("Unexpected Chromium page ID")
                return f"ws://localhost:{port}/devtools/page/{page_id}", None
            if browser_url.path != "/devtools/browser":
                raise SystemExit("Unexpected browser debugging endpoint")
            return f"ws://localhost:{port}{browser_url.path}", expected
        except (OSError, IndexError, ValueError, http.client.HTTPException):
            pass
        time.sleep(0.25)
    raise SystemExit(f"{profile.name}: expected a single local tab at {expected}")


class CdpSession:
    def __init__(self, browser, session_id):
        self.browser = browser
        self.session_id = session_id

    def send(self, message):
        payload = json.loads(message)
        payload["sessionId"] = self.session_id
        self.browser.send(json.dumps(payload))

    def recv(self, timeout=None):
        while True:
            message = json.loads(self.browser.recv(timeout=timeout))
            if message.get("sessionId") == self.session_id:
                return json.dumps(message)

    def detach(self):
        self.browser.send(json.dumps({
            "id": 99,
            "method": "Target.detachFromTarget",
            "params": {"sessionId": self.session_id},
        }))


def attach(browser, page_url):
    browser.send(json.dumps({
        "id": 1,
        "method": "Target.createTarget",
        "params": {"url": page_url},
    }))
    while True:
        message = json.loads(browser.recv(timeout=30))
        if message.get("id") == 1:
            if "error" in message:
                raise SystemExit("Unable to create the Obscura page")
            target_id = message["result"]["targetId"]
            break
    browser.send(json.dumps({
        "id": 2,
        "method": "Target.attachToTarget",
        "params": {"targetId": target_id, "flatten": True},
    }))
    while True:
        message = json.loads(browser.recv(timeout=30))
        if message.get("id") == 2:
            if "error" in message:
                raise SystemExit("Unable to attach to the Obscura page")
            return CdpSession(browser, message["result"]["sessionId"])


def call(ws, method, **params):
    ws.send(json.dumps({"id": 1, "method": method, "params": params}))
    while True:
        message = json.loads(ws.recv(timeout=45))
        if message.get("id") == 1:
            if "error" in message or message.get("result", {}).get("exceptionDetails"):
                raise SystemExit(f"Browser action failed in {method}")
            return message["result"]


def evaluate(ws, expression):
    return call(ws, "Runtime.evaluate", expression=expression, returnByValue=True,
                awaitPromise=True)["result"].get("value")


COOKIE_KEYS = {
    "name", "value", "url", "domain", "path", "secure", "httpOnly",
    "sameSite", "expires", "priority", "sameParty", "sourceScheme", "sourcePort",
}


def save_cookies(ws, profile):
    result = call(ws, "Network.getAllCookies")
    cookies = [
        {key: value for key, value in cookie.items() if key in COOKIE_KEYS}
        for cookie in result.get("cookies", [])
        if cookie.get("domain") in ("localhost", "127.0.0.1")
    ]
    (profile / "Cookies.json").write_text(json.dumps(cookies))


def restore_cookies(ws, profile):
    path = profile / "Cookies.json"
    if not path.exists():
        return
    cookies = json.loads(path.read_text())
    if cookies:
        call(ws, "Network.setCookies", cookies=cookies)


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


def reload_chromium(ws):
    # A successful Page.reload response only means navigation was requested.
    # Wait for a new document before the next step verifies the session.
    def loader():
        return call(ws, "Page.getFrameTree")["frameTree"]["frame"]["loaderId"]

    previous = loader()
    call(ws, "Page.reload", ignoreCache=True)
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if loader() != previous:
            return
        time.sleep(0.2)
    raise SystemExit("Chromium did not reload the desktop")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("profile", type=Path)
    parser.add_argument("action", choices=["open", "login", "desktop", "verify", "reload"])
    args = parser.parse_args()
    if args.profile.name not in ("alice", "bob"):
        raise SystemExit("Invalid local fixture name")
    url = "about:blank" if args.action == "open" else ORIGIN + "/health" if args.action in ("login", "desktop") else DESKTOP
    browser_url, page_url = target(args.profile, url)
    with connect(browser_url, proxy=None, open_timeout=6) as browser:
        # Chromium keeps one live page and its cookie jar across all steps.
        chromium = page_url is None
        ws = browser if chromium else attach(browser, page_url)
        try:
            if args.action == "open":
                call(ws, "Page.navigate", url=ORIGIN + "/health")
                print(f"{args.profile.name}: opening local health page")
            elif args.action == "login":
                login(ws, args.profile)
                if not chromium:
                    save_cookies(ws, args.profile)
            elif args.action == "desktop":
                if not chromium:
                    restore_cookies(ws, args.profile)
                call(ws, "Page.navigate", url=DESKTOP)
                print(f"{args.profile.name}: opening desktop")
            elif args.action == "reload":
                if chromium:
                    reload_chromium(ws)
                else:
                    restore_cookies(ws, args.profile)
                    call(ws, "Page.reload", ignoreCache=True)
                print(f"{args.profile.name}: reloading desktop")
            else:
                if not chromium:
                    restore_cookies(ws, args.profile)
                    call(ws, "Page.navigate", url=DESKTOP)
                verify(ws, args.profile)
        finally:
            if not chromium:
                ws.detach()


if __name__ == "__main__":
    main()

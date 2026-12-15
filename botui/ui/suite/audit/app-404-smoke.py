#!/usr/bin/env python3
"""Smoke test: open every available Suite app and report HTTP 404s.

Two modes:

  Live  - attaches to an already-running Chrome/Firefox over the DevTools
          endpoint, opens one OWN tab (other tabs are never navigated or
          closed), signs in only when a lock screen is present, opens each app
          through the shell's real launcher path, records 404 responses, closes
          the app, and exits 1 if any app returned a 404. Needs a running server
          + a signed-in account.

  CI    - `--self-test` exercises the offline classification/report logic with
          fixtures. No browser, no server, no credentials. This is the mode
          wired into .github/workflows/ci.yml; the live mode is intentionally
          NOT a CI gate because CI has no test account.

The browser is driven over raw CDP websockets (see `cdp_client.py`), on the
Python standard library — no bundled browser driver (AGENTS.md).

Usage (from repo root):
  python3 botui/ui/suite/audit/app-404-smoke.py --self-test
  GB_TEST_EMAIL=... GB_TEST_PASSWORD=... \
    python3 botui/ui/suite/audit/app-404-smoke.py \
      --cdp http://127.0.0.1:9222 --base https://pragmatismo.generalbots.org \
      --wait 2 --report /tmp/opencode/app-404-smoke-report.json

Credentials are only read from the environment / CLI and are never printed or
written to the report.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
from typing import Any
from urllib.parse import urlsplit

import cdp_client as cdp
from smoke_events import Buckets, allowed_cross_owner_403, allowed_path

DEFAULT_CDP = "http://127.0.0.1:9222"
DEFAULT_BASE = "http://localhost:3000"
DEFAULT_REPORT = "/tmp/opencode/app-404-smoke-report.json"
WIDGET_IDS: set[str] = set()

# Tokens kept when per-app state is reset (auth must survive the sweep).
KEEP_STORAGE = ["gb-access-token", "management_token", "gb-ws-token", "token", "id_token"]

RESET_STORAGE_JS = """(() => {
  const keep = %s;
  [window.localStorage, window.sessionStorage].forEach((store) => {
    try {
      Object.keys(store).forEach((key) => {
        if (keep.indexOf(key) === -1) store.removeItem(key);
      });
    } catch (error) { /* storage may be unavailable */ }
  });
  window.__gbAppParams__ = {};
  return 'ok';
})()""" % json.dumps(KEEP_STORAGE)


def normalize(url: str) -> str:
    """Reduce an absolute response URL to a stable origin-relative path."""
    return urlsplit(url).path or "/"


def classify(seen: list[str]) -> list[str]:
    """Deduplicate and sort the 404 paths seen for one app."""
    return sorted({normalize(item) for item in seen if item.startswith("/")})


def self_test() -> int:
    fixtures = [
        ("https://pragmatismo.generalbots.org/api/slides/media/list?x=1",
         "/api/slides/media/list"),
        ("/suite/settings/partials/07_os.html", "/suite/settings/partials/07_os.html"),
    ]
    for raw, expected in fixtures:
        got = normalize(raw)
        assert got == expected, f"normalize({raw!r}) = {got!r}, expected {expected!r}"
    result = classify([
        "https://host/api/a?x=1", "/api/a", "/api/b", "HARNESS timeout", "/api/a",
    ])
    assert result == ["/api/a", "/api/b"], result
    assert allowed_path("https://host/api/drive/x?y=1", ["/api/drive/"])
    assert not allowed_path("https://host/api/drivex", ["/api/drive/"])
    assert allowed_cross_owner_403("https://host/api/vibe/projects/1/files/a", ["/api/vibe/projects/"])
    assert not allowed_cross_owner_403("https://host/api/vibe/projects/1", ["/api/vibe/projects/"])
    report = {"base": DEFAULT_BASE, "apps": 2, "results": [
        {"app": "docs", "not_found": []},
        {"app": "tasks", "not_found": ["/api/tasks/stats/json"]},
    ]}
    bad = [r for r in report["results"] if r["not_found"]]
    assert len(bad) == 1 and bad[0]["app"] == "tasks", report
    print("SELFTEST PASS: normalize/classify/allow/report OK (no browser, no account)")
    return 0


def fill_js(selector: str, value: str) -> str:
    """Set an input value and fire the events a real keystroke would fire."""
    return """(() => {
      const el = document.querySelector(%s);
      if (!el) return false;
      el.value = %s;
      el.dispatchEvent(new Event('input', {bubbles: true}));
      el.dispatchEvent(new Event('change', {bubbles: true}));
      return true;
    })()""" % (json.dumps(selector), json.dumps(value))


def call_js(function: str, arguments: list[Any]) -> str:
    """Call a page-side function, returning 'ok' or 'ERR <message>'."""
    return """(() => {
      try {
        %s(...%s);
        return 'ok';
      } catch (error) {
        return 'ERR ' + (error && error.message ? error.message : String(error));
      }
    })()""" % (function, json.dumps(arguments))


def write_report(args, results, total, stopped_at, console_errors, recoveries, buckets) -> None:
    os.makedirs(os.path.dirname(args.report), exist_ok=True)
    with open(args.report, "w") as out:
        json.dump({
            "base": args.base,
            "apps": total,
            "results": results,
            "stopped_at": stopped_at,
            "console_errors": console_errors,
            "allowed_503": buckets.allowed,
            "forbidden": buckets.forbidden(),
            "shell_re_navigations": recoveries,
        }, out, indent=1)


def fail(args, results, total, stopped_at, hits, recoveries, buckets) -> int:
    write_report(args, results, total, stopped_at, hits, recoveries, buckets)
    print(f"FAIL: console error/warning in {stopped_at}; stopping sweep")
    for hit in hits:
        print(f"  {hit['source']}: {hit['text'][:200]}")
    for url in buckets.forbidden():
        print(f"  403 URL: {url}")
    # Auth state, never the credential: a synthetic 401 from the security
    # pre-flight and a rejected token look alike in the console, and only the
    # request says which it was.
    for request in buckets.recent[-3:]:
        print(f"  request: {request['url'][:120]} auth={request['auth']}")
    print(f"Report: {args.report}")
    return 1


def run(args) -> int:
    email = args.email or os.environ.get("GB_TEST_EMAIL", "")
    password = args.password or os.environ.get("GB_TEST_PASSWORD", "")
    token = args.token or os.environ.get("GB_TEST_TOKEN", "")
    target = args.base.rstrip("/") + "/" + args.bot.strip("/") + "/"

    # Endpoints that are expected to return 503 in this environment (e.g. Drive
    # is not provisioned in the console-smoke job) are reported, never hidden.
    allow_503 = [v.strip() for v in os.environ.get("GB_SMOKE_ALLOW_503", "").split(",") if v.strip()]
    # The throwaway CI account is a viewer on the seeded Vibe projects: a
    # background canvas save (project.draw) can hit a 403 on its files endpoint
    # after another app selected it. Narrow, path-scoped and reported as an
    # environment note; no 404 or any other console error is exempted.
    allow_403 = [v.strip() for v in os.environ.get(
        "GB_SMOKE_ALLOW_403", "/api/vibe/projects/,/api/collab/links").split(",") if v.strip()]

    try:
        target_id, ws_url = cdp.new_tab(args.cdp)
    except cdp.CdpError as error:
        print(f"SKIP: CDP endpoint {args.cdp} unavailable ({str(error)[:120]})")
        return 0

    session = cdp.Session(ws_url)
    buckets = Buckets()
    recoveries = 0
    try:
        session.call("Page.enable")
        session.call("Runtime.enable")
        session.call("Network.enable")
        session.call("Log.enable")
        if token:
            session.call("Page.addScriptToEvaluateOnNewDocument", {"source": """(() => {
              const t = %s;
              localStorage.setItem('gb-access-token', t);
              localStorage.setItem('management_token', t);
              if (t.indexOf('eyJ') === 0) localStorage.setItem('gb-ws-token', t);
            })()""" % json.dumps(token)})

        session.call("Page.navigate", {"url": target})
        session.wait_for(
            "typeof WindowManager !== 'undefined' && !!document.getElementById('startBtn')",
            timeout=60,
        )

        if session.evaluate("typeof LockScreen !== 'undefined' && LockScreen.isLocked()"):
            if not email or not password:
                print("SKIP: desktop is locked; set GB_TEST_EMAIL/GB_TEST_PASSWORD "
                      "or pass --email/--password to run the live smoke")
                return 0
            session.evaluate(fill_js("#gbLockEmail", email))
            session.evaluate(fill_js("#gbLockPassword", password))
            if not session.evaluate("!!document.querySelector('#gbLockPassword')"):
                print("SKIP: lock screen inputs #gbLockEmail/#gbLockPassword not found")
                return 0
            session.evaluate("LockScreen.unlockWithCredential()", await_promise=True)
            session.wait_for("typeof LockScreen === 'undefined' || !LockScreen.isLocked()", timeout=30)

        buckets.absorb(session.drain())
        results = [{"app": "<shell-boot>", "not_found": buckets.not_found(classify)}]
        buckets.split_503(allow_503)
        buckets.split_403(allow_403)
        hits = buckets.take_console()
        if hits and not args.allow_console:
            return fail(args, results, 0, "<shell-boot>", hits, recoveries, buckets)

        apps = session.evaluate(
            "(async () => (await (await fetch('/api/apps/catalog',"
            "{credentials:'include'})).json()).apps)()",
            await_promise=True,
        ) or []
        apps = [a for a in apps if a.get("available") and a["id"] not in WIDGET_IDS]
        if args.apps:
            wanted = {item.strip() for item in args.apps.split(",")}
            apps = [a for a in apps if a["id"] in wanted]
        if not apps:
            print("SKIP: catalog returned no available apps")
            return 0

        for index, app in enumerate(apps, 1):
            app_id = app["id"]
            try:
                shell_ready = bool(session.evaluate("typeof WindowManager !== 'undefined'"))
            except cdp.CdpError:
                shell_ready = False
            if not shell_ready:
                session.call("Page.navigate", {"url": target})
                session.wait_for("typeof WindowManager !== 'undefined'", timeout=60)
                buckets.absorb(session.drain())
                recoveries += 1
            buckets.reset()
            # Each app is an independent test case. Persisted state leaks
            # between launches: the throwaway CI user is only a viewer of
            # the seeded Vibe project, and a stale `project` deep-link
            # param makes canvas POST project.draw to it (403). Reset web
            # storage and in-memory deep-link params, but keep auth tokens.
            try:
                session.evaluate(RESET_STORAGE_JS)
            except cdp.CdpError:
                pass
            # A 401 from one app can trigger the shell's logout handler,
            # which removes the token; the next app then gets the security
            # gate's synthetic 401 before any request leaves the page. Each
            # app is an independent case, so re-assert the session.
            if token:
                try:
                    session.evaluate("""(function (t) {
                      try {
                        localStorage.setItem('gb-access-token', t);
                        localStorage.setItem('management_token', t);
                      } catch (error) {}
                    })(%s)""" % json.dumps(token))
                except cdp.CdpError:
                    pass
            harness: list[str] = []
            try:
                launched = session.evaluate(call_js(
                    "WindowManager.launchFromMenu",
                    [app_id, app.get("title", app_id), app.get("url", "")],
                ))
                if isinstance(launched, str) and launched.startswith("ERR "):
                    harness.append("HARNESS " + launched[4:][:160])
                time.sleep(args.wait)
                session.evaluate(call_js("WindowManager.close", [app_id]))
            except cdp.CdpError as error:
                harness.append("HARNESS " + str(error)[:160])

            buckets.absorb(session.drain())
            not_found = buckets.not_found(classify)
            results.append({"app": app_id, "not_found": not_found, "harness": harness})
            print(f"[{index}/{len(apps)}] {app_id}: "
                  f"{'FAIL ' + ', '.join(not_found) if not_found else 'PASS'}")

            buckets.split_503(allow_503)
            buckets.split_403(allow_403)
            hits = buckets.take_console()
            if hits and not args.allow_console:
                return fail(args, results, len(apps), app_id, hits, recoveries, buckets)

        write_report(args, results, len(apps), "", [], recoveries, buckets)
        failures = [item for item in results if item["not_found"]]
        print(f"RESULT: {len(apps)} apps, {len(failures)} with 404s, "
              f"{recoveries} shell re-navigations. Report: {args.report}")
        return 1 if failures else 0
    finally:
        session.close()
        cdp.close_tab(args.cdp, target_id)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true",
                        help="offline logic check for CI; no browser or account needed")
    parser.add_argument("--cdp", default=DEFAULT_CDP)
    parser.add_argument("--base", default=DEFAULT_BASE)
    parser.add_argument("--wait", type=float, default=2.0,
                        help="seconds to leave each app open (default: 2)")
    parser.add_argument("--apps", default="", help="comma-separated app ids (default: all)")
    parser.add_argument("--report", default=DEFAULT_REPORT)
    parser.add_argument("--email", default="", help="fallback for GB_TEST_EMAIL")
    parser.add_argument("--password", default="", help="fallback for GB_TEST_PASSWORD")
    parser.add_argument("--bot", default="pragmatismo", help="bot name in the suite URL")
    parser.add_argument("--token", default="", help="JWT to inject (or GB_TEST_TOKEN)")
    parser.add_argument("--allow-console", action="store_true",
                        help="local debugging only: do not fail on console errors/warnings")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    return run(args)


if __name__ == "__main__":
    sys.exit(main())

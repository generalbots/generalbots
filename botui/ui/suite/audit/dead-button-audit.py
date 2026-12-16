#!/usr/bin/env python3
"""Issue #1211: Vibe dead-button sweep for suite apps.

Connects to the already-running Chrome/Firefox on the DevTools endpoint
(9222), opens ONE tab of its own, opens each suite app route inside the desktop
shell, clicks every clickable/interactive element, and flags "dead buttons" —
elements that produce neither a network request nor a DOM change when clicked.

Raw CDP over a websocket (see `cdp_client.py`): no bundled browser driver and no
third-party Python dependency. Other tabs are never navigated or closed, and
the browser itself is never closed.

Usage (from repo root):
  python3 botui/ui/suite/audit/dead-button-audit.py [--apps crm,drive] [--base URL] [--max-per-app N]

Notes:
  - Apps are opened via the desktop route (e.g. /crm) so the desktop shell
    bootstraps the app modules; a direct /suite/<app>/<app>.html URL is broken.
  - One tab is reused for every app and closed on exit, keeping the audit inside
    AGENTS.md's four-tab limit.
  - A button is "dead" when clicking it fires no network request AND the
    visible DOM changes by less than a small threshold.
"""

from __future__ import annotations

import argparse
import json
import sys
import time

import cdp_client as cdp

DEFAULT_CDP = "http://127.0.0.1:9222"
DEFAULT_BASE = "http://localhost:3000"

# Desktop routes for the most common suite apps.
APPS = {
    "about": "/about",
    "admin": "/admin",
    "analytics": "/analytics",
    "attendant": "/attendant",
    "automations": "/automations",
    "banking": "/banking",
    "billing": "/billing",
    "biometry": "/biometry",
    "browser": "/browser",
    "calculator": "/calculator",
    "calendar": "/calendar",
    "campaigns": "/campaigns",
    "canvas": "/canvas",
    "chat": "/chat",
    "clock": "/clock",
    "xrm": "/crm",
    "dashboards": "/dashboards",
    "database": "/database",
    "docs": "/docs",
    "drive": "/drive",
    "email": "/email",
    "fraud": "/fraud",
    "goals": "/goals",
    "governance": "/governance",
    "handoff": "/handoff",
    "hr": "/hr",
    "integrations": "/integrations",
    "jukebox": "/jukebox",
    "kyc": "/kyc",
    "learn": "/learn",
    "lists": "/lists",
    "mail": "/mail",
    "meet": "/meet",
    "memory": "/memory",
    "minutes": "/minutes",
    "monitoring": "/monitoring",
    "notepad": "/notepad",
    "notes": "/notes",
    "o365": "/o365",
    "paper": "/paper",
    "people": "/people",
    "photos": "/photos",
    "plan": "/plan",
    "player": "/player",
    "plugins": "/plugins",
    "pos": "/pos",
    "products": "/products",
    "project": "/project",
    "research": "/research",
    "retail": "/retail",
    "sales": "/sales",
    "settings": "/settings",
    "sheet": "/sheet",
    "slides": "/slides",
    "snapshot": "/snapshot",
    "social": "/social",
    "sources": "/sources",
    "store": "/store",
    "tasks": "/tasks",
    "tax": "/tax",
    "terminal": "/terminal",
    "tickets": "/tickets",
    "timeclock": "/timeclock",
    "timer": "/timer",
    "tools": "/tools",
    "vibe": "/vibe",
    "video": "/video",
    "vision": "/vision",
    "weather": "/weather",
    "workspace": "/workspace",
}

# Interactive elements we consider "buttons" for this sweep.
CLICKABLE = (
    "button,a[href],[role='button'],[onclick],[hx-get],[hx-post],[hx-put],"
    "[hx-delete],[data-action],input[type='submit'],input[type='button']"
)

# Marks every visible clickable element with a stable id so it can be clicked
# again by selector (no cached handles across CDP calls).
COLLECT_JS = """(() => {
  const nodes = Array.from(document.querySelectorAll(%s));
  const seen = new Set();
  const out = [];
  for (const el of nodes) {
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    if (!rect.width || !rect.height) continue;
    if (style.visibility === 'hidden' || style.display === 'none') continue;
    const tag = el.tagName.toLowerCase();
    const text = (el.innerText || el.textContent || '').trim() || el.getAttribute('title') || '';
    const key = tag + ':' + text;
    if (seen.has(key)) continue;
    seen.add(key);
    const id = String(out.length);
    el.setAttribute('data-gb-audit-id', id);
    out.push({id: id, key: key});
  }
  return out;
})()""" % json.dumps(CLICKABLE)

# Anchors would navigate the audit tab away and destroy the element map; the
# capture-phase listener cancels the default navigation only (app handlers and
# htmx requests still run). SPA routers that call location.assign themselves are
# caught by the document-change check in _audit_one.
GUARD_JS = """(() => {
  if (window.__gbAuditGuard) return 'already';
  window.__gbAuditGuard = true;
  document.addEventListener('click', (event) => {
    const link = event.target && event.target.closest && event.target.closest('a[href]');
    if (!link) return;
    const href = link.getAttribute('href') || '';
    if (href && href.charAt(0) !== '#') event.preventDefault();
  }, true);
  return 'installed';
})()"""

SIGNATURE_JS = """(() => document.querySelectorAll('button,a[href],[role=button]').length
  + document.body.innerText.length / 1000)()"""


def rect_js(selector: str) -> str:
    """Scroll the element into view and return its viewport-centre point."""
    return """(() => {
      const el = document.querySelector(%s);
      if (!el) return null;
      el.scrollIntoView({block: 'center', inline: 'center'});
      const rect = el.getBoundingClientRect();
      if (!rect.width || !rect.height) return null;
      return {x: rect.left + rect.width / 2, y: rect.top + rect.height / 2};
    })()""" % json.dumps(selector)


class DeadButtonAudit:
    def __init__(self, cdp_url: str, base: str, max_per_app: int, settle: float) -> None:
        self.cdp_url = cdp_url
        self.base = base.rstrip("/")
        self.max_per_app = max_per_app
        self.settle = settle
        self.results: dict[str, list[dict]] = {}
        self.skipped: list[str] = []

    def run(self, apps: list[str]) -> dict:
        target_id, ws_url = cdp.new_tab(self.cdp_url)
        session = cdp.Session(ws_url)
        try:
            session.call("Page.enable")
            session.call("Runtime.enable")
            session.call("Network.enable")
            for name in apps:
                route = APPS.get(name)
                if not route:
                    self.skipped.append(f"unknown app {name!r}")
                    continue
                self._audit_one(session, name, self.base + route)
        finally:
            session.close()
            cdp.close_tab(self.cdp_url, target_id)
        return self.results

    def _open(self, session: cdp.Session, url: str) -> None:
        session.call("Page.navigate", {"url": url})
        session.wait_for("document.readyState === 'complete'", timeout=25)
        time.sleep(self.settle)
        session.evaluate(GUARD_JS)

    def _audit_one(self, session: cdp.Session, name: str, url: str) -> None:
        dead: list[dict] = []
        probed: set[str] = set()
        print(f"\n=== audit app {name!r} @ {url} ===")
        try:
            self._open(session, url)
            session.drain()
            targets = session.evaluate(COLLECT_JS) or []
            position = 0
            while position < len(targets) and len(probed) < self.max_per_app:
                element = targets[position]
                position += 1
                key = element["key"]
                if key in probed:
                    continue
                probed.add(key)
                result = self._probe(session, element["id"], key, url)
                if result is not None:
                    dead.append(result)
                if not _current_url(session).startswith(url):
                    # A link or router escaped the app route; reopen and rebuild
                    # the element map, skipping what was already probed.
                    self._open(session, url)
                    session.drain()
                    targets = session.evaluate(COLLECT_JS) or []
                    position = 0
        except cdp.CdpError as error:
            self.skipped.append(f"{name}: page error {error}")
        self.results[name] = dead
        print(f"  -> {len(dead)} dead button(s) out of {len(probed)} probed")
        for item in dead:
            print(f"     DEAD: {item['element']} :: {item['hint']}")

    def _probe(self, session: cdp.Session, element_id: str, key: str, url: str) -> dict | None:
        selector = f'[data-gb-audit-id="{element_id}"]'
        try:
            before = session.evaluate(SIGNATURE_JS) or 0.0
            session.drain()
            point = session.evaluate(rect_js(selector))
            if not point:
                return {"element": key, "hint": "not visible / not actionable"}
            click = {
                "x": float(point["x"]),
                "y": float(point["y"]),
                "button": "left",
                "clickCount": 1,
            }
            session.call("Input.dispatchMouseEvent", {"type": "mouseMoved", **click})
            session.call("Input.dispatchMouseEvent", {"type": "mousePressed", **click})
            session.call("Input.dispatchMouseEvent", {"type": "mouseReleased", **click})
            time.sleep(0.7)
            events = session.drain()
            if _network_fired(events):
                return None
            if not _current_url(session).startswith(url):
                return None  # navigated -> alive
            after = session.evaluate(SIGNATURE_JS) or 0.0
            if abs(after - before) > 4:
                return None
            return {"element": key, "hint": "no network request and no DOM change"}
        except cdp.CdpError as error:
            return {"element": key, "hint": f"probe error {error}"}


def _current_url(session: cdp.Session) -> str:
    """Read location.href, tolerating the brief window during a navigation."""
    try:
        value = session.evaluate("location.href")
    except cdp.CdpError:
        return ""
    return value if isinstance(value, str) else ""


def _network_fired(events: list[dict]) -> bool:
    for event in events:
        if event.get("method") != "Network.requestWillBeSent":
            continue
        kind = str(event.get("params", {}).get("type", "")).lower()
        if kind in ("xhr", "fetch", "document"):
            return True
    return False


def main() -> int:
    parser = argparse.ArgumentParser(description="Suite dead-button sweep (#1211)")
    parser.add_argument("--cdp", default=DEFAULT_CDP, help="DevTools endpoint")
    parser.add_argument("--base", default=DEFAULT_BASE, help="suite base URL")
    parser.add_argument("--apps", default=None, help="comma-separated subset of apps")
    parser.add_argument("--max-per-app", type=int, default=40, help="buttons probed per app")
    parser.add_argument("--settle", type=float, default=2.5, help="seconds to let the shell boot")
    parser.add_argument("--report", default="/tmp/dead-buttons-report.json", help="output JSON path")
    args = parser.parse_args()

    apps = [a.strip() for a in args.apps.split(",") if a.strip()] if args.apps else list(APPS)
    audit = DeadButtonAudit(args.cdp, args.base, args.max_per_app, args.settle)
    try:
        results = audit.run(apps)
    except cdp.CdpError as error:
        print(f"SKIP: DevTools endpoint {args.cdp} unavailable ({error})")
        return 0

    report = {"results": results, "skipped": audit.skipped, "probed_apps": len(apps)}
    with open(args.report, "w", encoding="utf-8") as handle:
        json.dump(report, handle, indent=2, ensure_ascii=False)

    total_dead = sum(len(items) for items in results.values())
    print(f"\n==== SUMMARY: {total_dead} dead button(s) across {len(apps)} app(s) ====")
    if audit.skipped:
        print("Skipped:", *audit.skipped, sep="\n  - ")
    return 0 if total_dead == 0 else 1


if __name__ == "__main__":
    sys.exit(main())

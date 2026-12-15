#!/usr/bin/env python3
"""Run one Assistant visual-regression capture or CDP interaction per invocation."""

import argparse
import base64
import json
from pathlib import Path
import re
import shlex
import sys
from urllib.parse import urlsplit

from cdp import CdpError, browser, page
from fixtures import ASSISTANT, ASSISTANT_STATES, CHROME, DESKTOP, DESKTOP_STATES
from fixtures import EPOCH, EPIC_IDS, LOCALES, NEGATIVE, case

HERE = Path(__file__).resolve().parent


def locked_origin(value):
    url = urlsplit(value)
    if (url.scheme != "http" or url.hostname not in ("localhost", "127.0.0.1") or
            not url.port or url.username or url.password or url.path or url.query or url.fragment):
        raise argparse.ArgumentTypeError("Use the explicit origin of a loopback synthetic suite")
    return value


def app_id(value):
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]*", value):
        raise argparse.ArgumentTypeError("Invalid app ID")
    return value


def options(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=9222)
    parser.add_argument("--fixture-origin", required=True, type=locked_origin)
    tools = parser.add_subparsers(dest="command", required=True)
    tools.add_parser("open")
    tools.add_parser("close")
    prep = tools.add_parser("prepare")
    for option in (prep, tools.add_parser("capture")):
        option.add_argument("--width", type=int, required=True)
        option.add_argument("--height", type=int, required=True)
        option.add_argument("--locale", choices=LOCALES, default="en")
        option.add_argument("--os-scheme", choices=("light", "dark"), default="light")
        option.add_argument("--zoom", type=int, choices=(100, 125, 200), default=100)
    snap = tools.choices["capture"]
    snap.add_argument("--scheme", choices=("system", "light", "dark"), default="system")
    snap.add_argument("--app", type=app_id, required=True)
    snap.add_argument("--state", required=True)
    snap.add_argument("--ready", help="Selector unique to the mounted desktop app content")
    snap.add_argument("--host", type=app_id, help="Canonical parent window ID for an embedded tool")
    snap.add_argument("--revision", required=True)
    snap.add_argument("--out", required=True, type=Path)
    snap.add_argument("--negative", choices=NEGATIVE)
    goto = tools.add_parser("navigate")
    goto.add_argument("shell", choices=("assistant", "desktop"))
    for action in ("click", "hover", "down", "up"):
        tools.add_parser(action).add_argument("selector")
    drag = tools.add_parser("drag")
    drag.add_argument("coordinates", type=int, nargs=4, metavar="PIXEL")
    key = tools.add_parser("key")
    key.add_argument("key", choices=("Tab", "Shift+Tab", "Escape", "Enter", "ArrowDown", "ArrowUp"))
    tools.add_parser("inventory").add_argument("--out", required=True, type=Path)
    tools.add_parser("mutate").add_argument("defect", choices=NEGATIVE)
    tools.add_parser("inspect")
    tools.add_parser("disable-send", help="Set the synthetic disabled visual fixture")
    return parser.parse_args(argv)


def metrics(args):
    scale = args.zoom / 100
    if args.width <= 0 or args.height <= 0:
        raise ValueError("Viewport dimensions must be positive")
    return int(args.width / scale), int(args.height / scale), scale


def prepare(cdp, args):
    if cdp.evaluate("location.href") != "about:blank":
        raise ValueError("Prepare a newly opened blank fixture tab")
    width, height, scale = metrics(args)
    cdp.call("Emulation.setDeviceMetricsOverride", width=width, height=height,
             deviceScaleFactor=scale, mobile=False)
    cdp.call("Emulation.setLocaleOverride", locale=args.locale)
    cdp.call("Network.setUserAgentOverride", userAgent=cdp.evaluate("navigator.userAgent"),
             acceptLanguage=args.locale)
    cdp.call("Emulation.setTimezoneOverride", timezoneId="UTC")
    cdp.call("Emulation.setEmulatedMedia", features=[
        {"name": "prefers-color-scheme", "value": args.os_scheme},
        {"name": "prefers-reduced-motion", "value": "reduce"},
    ])
    cdp.call("Page.addScriptToEvaluateOnNewDocument", source=f"""
        if (location.origin === {json.dumps(args.fixture_origin)}) {{
            window.__assistantVisual = true;
            localStorage.setItem("gb-locale", {json.dumps(args.locale)});
            const NativeDate = Date;
            window.Date = class extends NativeDate {{
                constructor(...args) {{ super(...(args.length ? args : [{EPOCH}])); }}
                static now() {{ return {EPOCH}; }}
            }};
            // Keep the callable Date() form used by legacy fragments.
            window.Date = new Proxy(window.Date, {{
                apply: () => new NativeDate({EPOCH}).toString()
            }});
        }}
    """)
    return {"prepared": [width, height, scale], "locale": args.locale, "os": args.os_scheme}


def trusted(cdp, args):
    origin, marked = cdp.evaluate("[location.origin, Boolean(window.__assistantVisual)]")
    if origin != args.fixture_origin or not marked:
        raise ValueError("Use a prepared tab on the isolated synthetic fixture")


def point(cdp, selector, check_hit):
    return cdp.evaluate(f"""(() => {{
        const nodes = [...document.querySelectorAll({json.dumps(selector)})].filter(node => {{
            const r = node.getBoundingClientRect();
            return r.width && r.height && getComputedStyle(node).visibility === "visible";
        }});
        if (nodes.length !== 1) throw new Error("Expected one visible interaction target");
        const node = nodes[0], r = node.getBoundingClientRect();
        const x = r.x + r.width / 2, y = r.y + r.height / 2;
        if ({json.dumps(check_hit)} && !node.contains(document.elementFromPoint(x, y))) {{
            throw new Error("The target center is obstructed");
        }}
        return {{x, y}};
    }})()""")


def interact(cdp, args):
    if args.command == "drag":
        x, y, end_x, end_y = args.coordinates
        cdp.call("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y)
        cdp.call("Input.dispatchMouseEvent", type="mousePressed", x=x, y=y,
                 button="left", buttons=1, clickCount=1)
        cdp.call("Input.dispatchMouseEvent", type="mouseMoved", x=end_x, y=end_y, buttons=1)
        cdp.call("Input.dispatchMouseEvent", type="mouseReleased", x=end_x, y=end_y,
                 button="left", buttons=0, clickCount=1)
        return {"drag": args.coordinates}
    if args.command == "key":
        name = args.key.removeprefix("Shift+")
        codes = {"Tab": 9, "Escape": 27, "Enter": 13, "ArrowDown": 40, "ArrowUp": 38}
        for action in ("rawKeyDown", "keyUp"):
            cdp.call("Input.dispatchKeyEvent", type=action, key=name, code=name,
                     windowsVirtualKeyCode=codes[name], modifiers=8 if args.key == "Shift+Tab" else 0)
        return {"key": args.key}
    coordinates = point(cdp, args.selector, args.command != "up")
    if args.command in ("click", "hover"):
        cdp.call("Input.dispatchMouseEvent", type="mouseMoved", **coordinates)
    if args.command in ("click", "down"):
        cdp.call("Input.dispatchMouseEvent", type="mousePressed", button="left",
                 buttons=1, clickCount=1, **coordinates)
    if args.command in ("click", "up"):
        cdp.call("Input.dispatchMouseEvent", type="mouseReleased", button="left",
                 buttons=0, clickCount=1, **coordinates)
    return {"action": args.command, "target": args.selector, **coordinates}


def capture(cdp, args):
    standalone = args.app == "assistant"
    states = ASSISTANT_STATES if standalone else DESKTOP_STATES
    if args.state not in states or (not standalone and not args.ready):
        raise ValueError("Choose a known state and supply desktop --ready")
    if standalone and args.host:
        raise ValueError("Standalone Assistant has no desktop host")
    if args.negative and not standalone:
        raise ValueError("Negative controls target the standalone Assistant")
    width, height, scale = metrics(args)
    regions = states[args.state].copy()
    if not standalone and args.state in ("window", "floating", "cascade"):
        regions["content"] = None
    spec = dict(app=args.app, host=args.host or args.app, state=args.state,
                regions=regions, ready=args.ready,
                path=ASSISTANT if standalone else DESKTOP, width=width, height=height,
                scale=scale, locale=args.locale, osScheme=args.os_scheme,
                scheme=args.scheme, resolved=args.os_scheme if args.scheme == "system" else args.scheme,
                zoom=args.zoom, epoch=EPOCH, negative=args.negative)
    label = case(args.app, args.state, args.width, args.height,
                 args.locale, args.scheme, args.os_scheme, args.zoom)
    if args.negative:
        label += "." + args.negative
    result = cdp.evaluate(f"({(HERE / 'measure.js').read_text()})({json.dumps(spec)})")
    destination = args.out / label
    destination.mkdir(parents=True, exist_ok=False)
    for name, region in result["regions"].items():
        if region["crop"]:
            image = cdp.call("Page.captureScreenshot", format="png", clip=region["crop"],
                             fromSurface=True, captureBeyondViewport=False)
            (destination / f"{name}.png").write_bytes(base64.b64decode(image["data"]))
    write_json(destination / "capture.json",
               {**result, "revision": args.revision, "chrome": CHROME, "case": label, "spec": spec})
    return {"case": label, "regions": list(result["regions"]), "errors": result["errors"]}


def write_json(path, value):
    with path.open("x", encoding="utf-8") as output:
        output.write(json.dumps(value, indent=2, sort_keys=True) + "\n")


def inventory(cdp, args):
    result = cdp.evaluate("""(async () => {
        if (!window.__gbAppsCatalogLoaded) throw new Error("Wait for the desktop catalog");
        const response = await fetch("/api/apps/catalog");
        if (!response.ok) throw new Error("Cannot read fixture catalog");
        const catalog = (await response.json()).apps;
        const visible = new Set(window.APPS_REGISTRY.map(app => app.id));
        const embedded = window.__GBWindowManager.APPS_REGISTRY.filter(app => app.hxGet);
        return [...new Set([...embedded, ...catalog].map(app => app.id))].sort().map(id => ({
            id, launcherRegistry: visible.has(id), embedded: embedded.some(app => app.id === id),
            catalog: catalog.some(app => app.id === id),
        }));
    })()""")
    for row in result:
        row["epicMatrix"] = row["id"] in EPIC_IDS
    for missing in EPIC_IDS - {row["id"] for row in result}:
        result.append({"id": missing, "epicMatrix": True, "embedded": False,
                       "catalog": False, "launcherRegistry": False})
    result.sort(key=lambda row: row["id"])
    write_json(args.out, result)
    return {"apps": result}


class Session:
    """Keep emulation and new-document hooks attached between commands."""

    context = None
    cdp = None
    prepared = False

    def close(self, args):
        if self.cdp:
            self.cdp.close()
            self.cdp = None
        if self.context:
            with browser(args.port) as client:
                client.call("Target.disposeBrowserContext", browserContextId=self.context)
            self.context = None
            self.prepared = False

    def run(self, args):
        if args.command == "open":
            if self.context:
                raise ValueError("Close the current fixture before opening another")
            with browser(args.port) as client:
                self.context = client.call("Target.createBrowserContext")["browserContextId"]
                target = client.call("Target.createTarget", url="about:blank",
                                     browserContextId=self.context)["targetId"]
            self.cdp = page(args.port, target)
            return {"target": target}
        if args.command == "close":
            self.close(args)
            return {"closed": True}
        cdp = self.cdp
        if not cdp:
            raise ValueError("Open a fixture tab first")
        if args.command == "prepare":
            if self.prepared:
                raise ValueError("Open a fresh context for different emulation settings")
            result = prepare(cdp, args)
            self.prepared = True
            return result
        if args.command == "navigate":
            if not self.prepared:
                raise ValueError("Prepare the tab before navigating")
            if cdp.evaluate("location.href") != "about:blank":
                trusted(cdp, args)
            path = ASSISTANT if args.shell == "assistant" else DESKTOP
            # Same-document navigation would keep a negative-control mutation.
            if cdp.evaluate("location.pathname") == path:
                return cdp.call("Page.reload")
            return cdp.call("Page.navigate", url=args.fixture_origin + path)
        trusted(cdp, args)
        if args.command == "capture":
            return capture(cdp, args)
        if args.command == "inventory":
            return inventory(cdp, args)
        if args.command == "inspect":
            return cdp.evaluate("""({
                path: location.pathname, title: document.title, ready: document.readyState,
                scheme: window.GBThemeState?.state().scheme,
                focus: document.activeElement?.id,
                apps: [...document.querySelectorAll("[data-window-app]")].map(el => el.dataset.windowApp)
            })""")
        if args.command == "disable-send":
            return cdp.evaluate("""(() => {
                if (location.pathname !== "/suite/assistant/assistant.html") {
                    throw new Error("Disabled fixture requires standalone Assistant");
                }
                document.querySelector("#gbSendDock").disabled = true;
                return {disabled: true};
            })()""")
        if args.command == "mutate":
            selector, property_name, value = NEGATIVE[args.defect]
            return cdp.evaluate(f"""(() => {{
                if (location.pathname !== {json.dumps(ASSISTANT)} || window.__visualDefect)
                    throw new Error("Use a freshly loaded Assistant fixture");
                const node = document.querySelector({json.dumps(selector)});
                const property = {json.dumps(property_name)}, value = {json.dumps(value)};
                if (property.startsWith("data-")) node.setAttribute(property, value);
                else node.style.setProperty(property, value, "important");
                if ({json.dumps(args.defect)} === "clipping") {{
                    node.style.whiteSpace = "nowrap";
                    node.style.overflow = "hidden";
                    node.style.textOverflow = "clip";
                }}
                window.__visualDefect = {json.dumps(args.defect)};
                return {{defect: window.__visualDefect}};
            }})()""")
        return interact(cdp, args)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=9222)
    parser.add_argument("--fixture-origin", required=True, type=locked_origin)
    settings = parser.parse_args()
    session = Session()
    prefix = ["--port", str(settings.port), "--fixture-origin", settings.fixture_origin]
    try:
        for line in sys.stdin:
            if not line.strip():
                continue
            try:
                result = session.run(options(prefix + shlex.split(line)))
                print(json.dumps(result), flush=True)
            except SystemExit:
                print(json.dumps({"error": "Invalid command arguments"}), flush=True)
            except (ValueError, OSError, TimeoutError, KeyError, CdpError) as error:
                print(json.dumps({"error": str(error)}), flush=True)
    finally:
        session.close(settings)


if __name__ == "__main__":
    main()

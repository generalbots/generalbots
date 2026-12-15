"""One CDP step per invocation for #3678, using a disposable synthetic profile.

Use an exact Chrome for Testing version in --chrome and an isolated profile at
100% app zoom, with one origin and no production accounts. Record the tested
checkout SHA in --revision. Use CDP only against this disposable browser.

Use a light OS for the first profile and a dark OS (or Chrome launched with
--force-dark-mode) for the second. The --os flag checks the actual polarity.
For each OS polarity, open two blank tabs in the same profile. Navigate one
to /suite/assistant/assistant.html and the other to the desktop Chat route.
Use open-appearance, then scheme system. Sample both tabs with read. Select
dark, wait for it to settle, and sample both tabs again. Open a third blank tab
and navigate to desktop Chat, then reload it and sample each boot with
--check-boot. Close the Appearance dialog, then use focus-composer to record the focus ring.
Select light, then system, reading both original tabs after each choice.

Save a read JSON line before changing to a named accent. Read that same tab
with --baseline to verify its typography, geometry, paper, ink and scheme.
Select high-contrast separately and read with --accent high-contrast. For a
browser negative control, use force-light on desktop while Dark is saved and
confirm read dark fails, then reload the tab. Launch
Calculator and Sheet from the desktop for the other relevant #3655 matrix rows.
Restore the starting choice or discard the disposable profile after recording
the results. Retain the JSON lines for the before/after table.
"""

import argparse
import json
from pathlib import Path

import cdp_client as cdp


PREPAINT = """(() => {
    const observer = new MutationObserver(() => {
        const root = document.documentElement;
        if (!root?.dataset.colorScheme || !window.GBThemeState) return;
        window.__gbAppearanceBeforePaint = {
            at: performance.now(),
            scheme: root.dataset.colorScheme,
            accent: window.GBThemeState.current(),
            native: root.style.colorScheme,
            parsed: document.readyState
        };
        observer.disconnect();
    });
    observer.observe(document, {
        subtree: true, attributes: true, attributeFilter: ['data-color-scheme']
    });
})()"""


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def verify(result, args):
    require(result["os"] == args.os, "Wrong OS scheme")
    scheme = result["os"] if args.value == "system" else args.value
    if args.value:
        require(args.value == (result["preference"] or {}).get("scheme"), "Wrong persisted preference")
        require(all(result[name] == scheme for name in ("resolved", "scheme", "native")),
                "Appearance scheme mismatch")
        expected_paper = {"light": "rgb(255, 248, 242)", "dark": "rgb(34, 31, 27)"}
        require(result["paper"] == expected_paper[scheme], "Visible paper differs from the scheme")
    if args.accent:
        require(result["current"] == args.accent, "Wrong active accent")
        if args.accent == "high-contrast":
            require(result["contrast"] >= 4.5, "High-contrast accent ink falls below 4.5:1")
    expected_links = [] if result["current"] in ("default", "custom") else [result["current"]]
    require([link["accent"] for link in result["links"]] == expected_links and
            all(link["id"] == "theme-css" and link["media"] in ("", "all") and link["loaded"]
                for link in result["links"]), "Unexpected active or staged appearance stylesheets")
    if args.check_boot:
        boot = result.get("prepaint")
        require(boot and boot["parsed"] == "loading" and
                boot["at"] <= result.get("firstPaint", -1), "Missing pre-paint sample")
        require(boot["scheme"] == boot["native"] == result["scheme"] and
                boot["accent"] == result["current"], "Appearance changed after the pre-paint sample")
    if args.baseline:
        before = json.loads(args.baseline.read_text())
        for field in ("app", "path", "os", "paper", "ink", "scheme", "native", "typography", "geometry"):
            require(result[field] == before[field], f"Named accent changed {field}")
        require(result["palette"]["accent"] != before["palette"]["accent"], "Accent did not change")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("new", "navigate", "reload", "open-appearance",
                                          "close-appearance", "scheme", "accent", "focus-composer",
                                          "force-light", "read", "close"))
    parser.add_argument("value", nargs="?", help="URL, scheme, or accent for the chosen action")
    parser.add_argument("--tab", help="Target ID from the new step")
    parser.add_argument("--chrome", required=True, help="Exact Browser value from CDP /json/version")
    parser.add_argument("--revision", required=True, help="SHA served by the synthetic test deployment")
    parser.add_argument("--cdp", default="http://127.0.0.1:9222")
    parser.add_argument("--os", choices=("light", "dark"), default="light")
    parser.add_argument("--accent")
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--check-boot", action="store_true")
    args = parser.parse_args()

    browser = cdp.http_json(args.cdp, "/json/version")["Browser"]
    require(browser == args.chrome, f"Expected pinned browser {args.chrome}, found {browser}")
    if args.action == "new":
        target, _ = cdp.new_tab(args.cdp)
        print(json.dumps({"tab": target, "chrome": browser, "revision": args.revision}))
        return

    targets = cdp.http_json(args.cdp, "/json/list")
    target = next((page for page in targets if page["id"] == args.tab and page["type"] == "page"), None)
    require(target, "Supply the ID of a probe tab")
    if args.action == "close":
        cdp.close_tab(args.cdp, args.tab)
        print(json.dumps({"tab": args.tab, "action": "close"}))
        return
    session = cdp.Session(target["webSocketDebuggerUrl"], timeout=15)
    try:
        result = step(session, args, target["url"])
        print(json.dumps({"tab": args.tab, "chrome": browser, "revision": args.revision, **result}), flush=True)
        if args.action == "read":
            verify(result, args)
    finally:
        session.close()


def step(session, args, url):
    action = args.action
    if action in ("navigate", "reload"):
        session.call("Page.enable")
        session.call("Page.addScriptToEvaluateOnNewDocument", {"source": PREPAINT})
        session.drain()
        if action == "navigate":
            require(args.value and args.value.startswith(("http://", "https://")), "Supply a synthetic app URL")
            response = session.call("Page.navigate", {"url": args.value})
            require(not response.get("errorText"), response.get("errorText"))
        else:
            session.call("Page.reload")
        session.wait_event("Page.loadEventFired")
        return {"action": action, "path": session.evaluate("location.pathname")}
    if action == "read":
        require(args.value in (None, "light", "dark", "system"), "Unknown expected scheme")
        script = Path(__file__).with_suffix(".js").read_text()
        return session.evaluate(script)
    if action == "force-light":
        saved = session.evaluate("""(() => {
            if (!document.querySelector('#desktop-content #chat-app') ||
                window.GBThemeState?.saved().scheme !== 'dark') return false;
            const root = document.documentElement;
            root.dataset.colorScheme = 'light';
            root.style.colorScheme = 'light';
            return true;
        })()""")
        require(saved, "Force-light control requires desktop Chat with Dark saved")
        return {"action": action}
    if action == "focus-composer":
        selector = "#gbInputDock" if "/suite/assistant/assistant.html" in url else "#chat-app #messageInput"
        script = "el.focus(); if (document.activeElement !== el) throw Error('Composer did not receive focus');"
    else:
        require(session.evaluate("location.pathname === '/suite/assistant/assistant.html'"),
                "Appearance actions require the standalone Assistant shell")
        if action == "open-appearance":
            selector, script = "#gbNavAppearance", "el.click();"
        elif action == "close-appearance":
            selector, script = "#gbAppearanceDialog[open] #gbAppearanceClose", "el.click();"
        elif action == "scheme":
            require(args.value in ("light", "dark", "system"), "Supply light, dark or system")
            selector, script = f"#gbAppearanceDialog[open] [data-appearance-theme='{args.value}']", "el.click();"
        else:
            selector = "#gbAppearanceDialog[open] #gbAppearanceNamedAccent"
            value = json.dumps(args.value)
            script = f"""el.value = {value};
                if (el.value !== {value}) throw Error('Unknown accent');
                el.dispatchEvent(new Event('change', {{ bubbles: true }}));"""
    session.evaluate(f"""(() => {{
        const el = document.querySelector({json.dumps(selector)});
        if (!el?.getClientRects().length) throw Error('Expected a visible control');
        {script}
        return true;
    }})()""")
    return {"action": action, "value": args.value}


if __name__ == "__main__":
    main()

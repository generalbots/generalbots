#!/usr/bin/env python3
"""Measure one synthetic Explorer Root startup in a browser tab owned by this test.

Start Chrome with a CDP port, then run this file with --known-bucket for the
profile-bucket case or without it for the probe case. Use --view grid for the
grid renderer. Each invocation opens one fixture tab and reports its first
folder frame, exact-location list count, and observed script load order.
"""
import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import sys
from threading import Event, Thread
from time import monotonic, sleep
from urllib.parse import parse_qs, urlsplit

REPO = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO / "scripts"))
from check_viewports import TabSession, close_tab, open_tab

BUCKET = "fixture.gborg"
ROOT_PATH = "fixture.gbai/fixture.gbdrive"
FOLDER = ROOT_PATH + "/Reports"
PREVIEW_ASSET = "/suite/drive/modules/08_preview_parse.js"
DRIVE = REPO / "botui/ui/suite/drive/drive.html"

INSTRUMENT = """
<meta name="gb-version" content="3728-fixture">
<script>
window.__INITIAL_BOT_NAME__ = "fixture";
window.gbT = (key, fallback) => fallback || key;
sessionStorage.removeItem("drive-tab");
window.explorerFixture = { loads: [], listings: [], optional: "not started" };

const nativeFetch = window.fetch;
window.fetch = async function (input, options) {
    const url = new URL(input, location.href);
    if (url.pathname === "/api/auth/me") viewMode = FIXTURE_VIEW;
    const response = await nativeFetch(input, options);
    if (url.pathname === "/api/files/list" && response.ok) {
        explorerFixture.listings.push(Object.fromEntries(url.searchParams));
    }
    return response;
};

document.addEventListener("load", function (event) {
    if (event.target.tagName !== "SCRIPT" || !event.target.src) return;
    const path = new URL(event.target.src).pathname;
    if (!path.startsWith("/suite/drive/modules/")) return;
    explorerFixture.loads.push(path.split("/").pop());
    if (path.endsWith("/99_init.js")) {
        explorerFixture.optional = "pending";
        window.loadDriveFeature("preview").then(
            () => { explorerFixture.optional = "loaded"; },
            () => { explorerFixture.optional = "failed"; }
        );
    }
}, true);

new MutationObserver(function () {
    if (explorerFixture.firstFrame || explorerFixture.frameScheduled) return;
    if (!document.querySelector('#drive-content [data-type="folder"][data-name="Reports"]')) return;
    explorerFixture.frameScheduled = true;
    requestAnimationFrame(function () {
        const row = document.querySelector('#drive-content [data-type="folder"][data-name="Reports"]');
        const box = row?.getBoundingClientRect();
        const hit = box && document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
        explorerFixture.firstFrame = {
            ms: performance.now(),
            clickable: Boolean(hit && row.contains(hit)),
            busy: document.getElementById("drive-content").getAttribute("aria-busy"),
            activeTab: document.querySelector(".top-tab.active")?.dataset.tab,
            optional: explorerFixture.optional,
            renderer: row?.classList.contains("file-card") ? "grid" : "list"
        };
    });
}).observe(document.documentElement, { childList: true, subtree: true });
</script>
"""


class Fixture(SimpleHTTPRequestHandler):
    def __init__(self, *args, known_bucket, view, release_preview, **kwargs):
        self.known_bucket = known_bucket
        self.view = view
        self.release_preview = release_preview
        super().__init__(*args, directory=REPO / "botui/ui", **kwargs)

    def respond(self, body, content_type):
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        url = urlsplit(self.path)
        if url.path == "/fixture":
            instrument = INSTRUMENT.replace("FIXTURE_VIEW", json.dumps(self.view))
            html = "<!doctype html><meta charset=utf-8>" + instrument + DRIVE.read_text()
            self.respond(html.encode(), "text/html; charset=utf-8")
        elif url.path == "/api/auth/me":
            profile = {"username": "fixture", "roles": []}
            if self.known_bucket:
                profile["bucket"] = BUCKET
            self.respond(json.dumps(profile).encode(), "application/json")
        elif url.path == "/api/files/list":
            query = parse_qs(url.query)
            if (query.get("bucket"), query.get("path"), query.get("scope")) != (
                [BUCKET], [ROOT_PATH], ["bot"]
            ):
                self.send_error(404)
                return
            page = {"items": [{"name": "Reports", "path": FOLDER, "bucket": BUCKET, "is_dir": True}]}
            self.respond(json.dumps(page).encode(), "application/json")
        elif url.path.startswith("/api/"):
            self.respond(b"[]", "application/json")
        else:
            if url.path == PREVIEW_ASSET and not self.release_preview.wait(timeout=25):
                self.send_error(503)
                return
            super().do_GET()

    def log_message(self, *_args):
        pass


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cdp", default="http://127.0.0.1:9222")
    parser.add_argument("--known-bucket", action="store_true")
    parser.add_argument("--view", choices=["list", "grid"], default="list")
    args = parser.parse_args()
    release = Event()
    handler = partial(Fixture, known_bucket=args.known_bucket, view=args.view, release_preview=release)
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        target = None
        session = None
        try:
            socket, target = open_tab(args.cdp, f"http://127.0.0.1:{server.server_port}/fixture")
            session = TabSession(socket)
            deadline = monotonic() + 15
            result = None
            while monotonic() < deadline:
                result = session.call("Runtime.evaluate", {
                    "expression": "window.explorerFixture || null",
                    "returnByValue": True,
                }).get("result", {}).get("value")
                if result and result.get("firstFrame"):
                    break
                sleep(0.03)
            print(json.dumps({"known_bucket": args.known_bucket, "view": args.view, "result": result}))
            assert result and result.get("firstFrame"), "Root never rendered a folder"
            first = result["firstFrame"]
            assert first["clickable"] and first["busy"] is None, first
            assert first["activeTab"] == "branchdrive" and first["renderer"] == args.view, first
            assert first["optional"] == "pending", "The folder must appear while preview is pending"
            root_lists = [
                entry for entry in result["listings"]
                if (entry.get("bucket"), entry.get("path"), entry.get("scope")) == (BUCKET, ROOT_PATH, "bot")
            ]
            assert len(root_lists) == 1, root_lists
            loads = result["loads"]
            assert loads.index("01_state.js") < loads.index("06_render.js") < loads.index("99_init.js"), loads
        finally:
            release.set()
            if session:
                session.close()
            if target:
                close_tab(args.cdp, target)
            server.shutdown()


if __name__ == "__main__":
    main()

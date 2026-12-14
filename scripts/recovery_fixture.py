#!/usr/bin/env python3
"""In-process health surface for the recovery and incident drills (#3586, #3587).

The fixture serves the real paths with the production payloads: ``/health`` and
``/api/health`` answer liveness (``200``/``503``), ``/api/ready`` and ``/ready``
answer the dependency map, and the two ``/api/ops`` routes answer the operator
dashboard. It binds an ephemeral loopback port, so a drill needs no network and
cannot collide with a running botserver.
"""

from __future__ import annotations

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any

from recovery_common import (
    liveness_body,
    ops_services_html,
    ops_status_body,
    readiness_body,
)


class _Handler(BaseHTTPRequestHandler):
    server: "HealthFixture"

    def do_GET(self) -> None:  # noqa: N802 — http.server API
        path = self.path.split("?", 1)[0]
        self.server.requests.append(path)
        status, content_type, body = self.server.responses.get(
            path, (404, "application/json", '{"error":"not found"}')
        )
        payload = body.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(payload)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(payload)

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
        return


class HealthFixture:
    """A local botserver surface with the production payload contract."""

    def __init__(self) -> None:
        self.responses: dict[str, tuple[int, str, str]] = {}
        self.requests: list[str] = []
        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), _Handler)
        self.httpd.daemon_threads = True
        self.httpd.requests = self.requests
        self.httpd.responses = self.responses
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self._serve()
        self.thread.start()

    def _serve(self) -> None:
        for path in ("/health", "/api/health"):
            self.set_json(path, 200, liveness_body())
        for path in ("/api/ready", "/ready"):
            self.set_json(path, 200, readiness_body())
        self.set_json("/api/ops/status", 200, ops_status_body())
        self.set_html("/api/ops/services/health", ops_services_html())

    @property
    def base_url(self) -> str:
        host, port = self.httpd.server_address[:2]
        return f"http://{host}:{port}"

    def set_json(self, path: str, status: int, body: dict[str, Any]) -> None:
        self.responses[path] = (status, "application/json", json.dumps(body))

    def set_html(self, path: str, body: str, status: int = 200) -> None:
        self.responses[path] = (status, "text/html; charset=utf-8", body)

    def healthy(self) -> None:
        self._serve()

    def fail_vault(self, state: str = "sealed") -> None:
        for path in ("/health", "/api/health"):
            self.set_json(path, 503, liveness_body("unavailable", f"vault: {state}"))
        for path in ("/api/ready", "/ready"):
            self.set_json(path, 503, readiness_body(["vault"], vault=state))
        self.set_json("/api/ops/status", 200, ops_status_body(cache=True))
        self.set_html("/api/ops/services/health", ops_services_html(["cache"]))

    def fail_database(self) -> None:
        for path in ("/health", "/api/health"):
            self.set_json(path, 503, liveness_body("unavailable", "postgres: probe failed"))
        for path in ("/api/ready", "/ready"):
            self.set_json(path, 503, readiness_body(["postgres"]))
        self.set_json("/api/ops/status", 200, ops_status_body(database=False))
        self.set_html("/api/ops/services/health", ops_services_html(["database"]))

    def degrade_cache(self) -> None:
        for path in ("/api/ready", "/ready"):
            self.set_json(path, 200, readiness_body(["cache"]))
        self.set_html("/api/ops/services/health", ops_services_html(["cache"]))

    def close(self) -> None:
        if self.thread.is_alive():
            self.httpd.shutdown()
            self.thread.join(timeout=5)
        self.httpd.server_close()

    def __enter__(self) -> "HealthFixture":
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

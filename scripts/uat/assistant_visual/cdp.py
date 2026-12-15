"""Use the shared suite CDP client with a dedicated, versioned browser."""

from pathlib import Path
import sys

from fixtures import CHROME

AUDIT = Path(__file__).resolve().parents[3] / "botui/ui/suite/audit"
sys.path.insert(0, str(AUDIT))
from cdp_client import CdpError, Session, http_json


class CDP(Session):
    def __init__(self, address, port):
        if not address.startswith(f"ws://127.0.0.1:{port}/devtools/"):
            raise ValueError("CDP must be served over IPv4 loopback")
        super().__init__(address, timeout=12)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def call(self, method, params=None, **kwargs):
        try:
            return super().call(method, params if params is not None else kwargs)
        finally:
            self.drain()

    def evaluate(self, expression, await_promise=True):
        return super().evaluate(expression, await_promise)


def endpoint(port, path):
    return http_json(f"http://127.0.0.1:{port}", "/json/" + path)


def browser(port):
    info = endpoint(port, "version")
    if info["Browser"].split("/")[-1] != CHROME:
        raise ValueError(f"Expected Chrome {CHROME}, found {info['Browser']}")
    return CDP(info["webSocketDebuggerUrl"], port)


def page(port, target):
    for item in endpoint(port, "list"):
        if item["id"] == target and item["type"] == "page":
            return CDP(item["webSocketDebuggerUrl"], port)
    raise ValueError("The fixture tab is missing")

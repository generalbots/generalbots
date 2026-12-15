"""Minimal Chrome DevTools Protocol client for the suite audit scripts.

The audit tooling drives a real Chrome/Chromium (or Firefox build that exposes
a CDP page target) over the DevTools endpoint. AGENTS.md forbids bundled browser
drivers, so this module speaks the protocol directly: the CDP HTTP endpoints
(`/json/new`, `/json/close`) and one RFC 6455 websocket per tab, implemented on
the Python standard library (no third-party dependency).

Rules honoured here (AGENTS.md, fragmented CDP control):

* one short script = one step, and state is printed before stopping;
* the script only ever touches the tab it created — other agents' tabs are
  never navigated or closed;
* the browser itself is never closed.

Usage::

    import cdp_client as cdp
    target_id, ws_url = cdp.new_tab("http://127.0.0.1:9222", "about:blank")
    session = cdp.Session(ws_url)
    try:
        session.call("Page.enable")
        session.call("Page.navigate", {"url": "http://localhost:3000/"})
        session.wait_for("document.readyState === 'complete'", timeout=30)
        print(session.evaluate("location.href"))
    finally:
        session.close()
        cdp.close_tab("http://127.0.0.1:9222", target_id)
"""

from __future__ import annotations

import base64
import json
import os
import re
import socket
import struct
import time
import urllib.error
import urllib.parse
import urllib.request
from typing import Any


class CdpError(RuntimeError):
    """Any failure talking to the DevTools endpoint or a page target."""


def http_json(cdp_url: str, path: str, method: str = "GET") -> Any:
    """Call a CDP HTTP endpoint and decode its JSON body."""
    request = urllib.request.Request(cdp_url.rstrip("/") + path, method=method)
    try:
        with urllib.request.urlopen(request, timeout=15) as response:
            body = response.read().decode("utf-8", "replace")
    except (urllib.error.URLError, OSError, ValueError) as error:
        raise CdpError(f"CDP HTTP {path} failed: {error}") from error
    if not body:
        return {}
    try:
        return json.loads(body)
    except json.JSONDecodeError as error:
        raise CdpError(f"CDP HTTP {path} returned non-JSON") from error


def new_tab(cdp_url: str, target_url: str = "about:blank") -> tuple[str, str]:
    """Open one new tab and return `(target_id, webSocketDebuggerUrl)`.

    Chrome >= 111 requires `PUT`; older Chrome and Firefox accept `GET`, so the
    fallback keeps the helper usable against either browser.
    """
    path = "/json/new?" + urllib.parse.quote(target_url, safe=":/?=&%")
    try:
        info = http_json(cdp_url, path, method="PUT")
    except CdpError:
        info = http_json(cdp_url, path, method="GET")
    if not isinstance(info, dict):
        raise CdpError("CDP did not return a target description for the new tab")
    ws_url = info.get("webSocketDebuggerUrl")
    target_id = info.get("id")
    if not isinstance(ws_url, str) or not ws_url or not isinstance(target_id, str):
        raise CdpError("CDP did not return webSocketDebuggerUrl/id for the new tab")
    return target_id, ws_url


def close_tab(cdp_url: str, target_id: str) -> None:
    """Close only the tab created by `new_tab`; never another tab."""
    try:
        http_json(cdp_url, "/json/close/" + urllib.parse.quote(target_id, safe=""))
    except CdpError:
        pass


class _WebSocket:
    """One RFC 6455 text-frame connection over a TCP socket (stdlib only)."""

    def __init__(self, sock: socket.socket) -> None:
        self._sock = sock
        self._buffer = b""

    @classmethod
    def connect(cls, ws_url: str, timeout: float) -> "_WebSocket":
        match = re.match(r"ws://([^:/]+):(\d+)(/.*)?$", ws_url)
        if not match:
            raise CdpError(f"unsupported CDP websocket URL (ws:// only): {ws_url}")
        host, port, path = match.group(1), int(match.group(2)), match.group(3) or "/"
        try:
            sock = socket.create_connection((host, port), timeout=timeout)
        except OSError as error:
            raise CdpError(f"CDP websocket connect failed: {error}") from error
        sock.settimeout(timeout)
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        handshake = (
            f"GET {path} HTTP/1.1\r\n"
            f"Host: {host}:{port}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n\r\n"
        )
        try:
            sock.sendall(handshake.encode("ascii"))
        except OSError as error:
            sock.close()
            raise CdpError(f"CDP websocket handshake failed: {error}") from error
        connection = cls(sock)
        headers = connection._read_headers()
        if headers is None or b" 101 " not in headers.split(b"\r\n", 1)[0]:
            sock.close()
            raise CdpError("CDP websocket handshake was not accepted (no 101)")
        return connection

    def _read_headers(self) -> bytes | None:
        while b"\r\n\r\n" not in self._buffer:
            try:
                chunk = self._sock.recv(65536)
            except OSError:
                return None
            if not chunk:
                return None
            self._buffer += chunk
        head, _, rest = self._buffer.partition(b"\r\n\r\n")
        self._buffer = rest
        return head

    def _recv_exact(self, size: int) -> bytes | None:
        while len(self._buffer) < size:
            try:
                chunk = self._sock.recv(65536)
            except OSError:
                return None
            if not chunk:
                return None
            self._buffer += chunk
        data, self._buffer = self._buffer[:size], self._buffer[size:]
        return data

    def _send_frame(self, opcode: int, payload: bytes) -> None:
        header = bytearray([0x80 | opcode])
        mask = os.urandom(4)
        length = len(payload)
        if length < 126:
            header.append(0x80 | length)
        elif length < 65536:
            header.append(0x80 | 126)
            header += struct.pack(">H", length)
        else:
            header.append(0x80 | 127)
            header += struct.pack(">Q", length)
        header += mask
        masked = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
        try:
            self._sock.sendall(bytes(header) + masked)
        except OSError as error:
            raise CdpError(f"CDP websocket send failed: {error}") from error

    def send_text(self, message: str) -> None:
        self._send_frame(0x1, message.encode("utf-8"))

    def recv_text(self) -> str:
        """Read one complete data message, answering ping frames inline."""
        message = b""
        while True:
            head = self._recv_exact(2)
            if head is None:
                raise CdpError("CDP websocket closed by the browser")
            fin = head[0] & 0x80
            opcode = head[0] & 0x0F
            length = head[1] & 0x7F
            masked = head[1] & 0x80
            if length == 126:
                extended = self._recv_exact(2)
                if extended is None:
                    raise CdpError("CDP websocket closed by the browser")
                length = struct.unpack(">H", extended)[0]
            elif length == 127:
                extended = self._recv_exact(8)
                if extended is None:
                    raise CdpError("CDP websocket closed by the browser")
                length = struct.unpack(">Q", extended)[0]
            mask = self._recv_exact(4) if masked else b""
            if mask is None:
                raise CdpError("CDP websocket closed by the browser")
            payload = self._recv_exact(length) if length else b""
            if payload is None:
                raise CdpError("CDP websocket closed by the browser")
            if masked and payload:
                payload = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
            if opcode == 0x8:
                raise CdpError("CDP websocket closed by the browser")
            if opcode == 0x9:
                self._send_frame(0xA, payload)
                continue
            if opcode == 0xA:
                continue
            message += payload
            if fin:
                try:
                    return message.decode("utf-8")
                except UnicodeDecodeError as error:
                    raise CdpError("CDP websocket returned non-UTF-8 data") from error

    def close(self) -> None:
        try:
            self._sock.close()
        except OSError:
            pass


class Session:
    """One CDP websocket for one tab; Chrome pushes events into `events`."""

    def __init__(self, ws_url: str, timeout: float = 60.0) -> None:
        self._ws = _WebSocket.connect(ws_url, timeout)
        self._next_id = 0
        self.events: list[dict[str, Any]] = []

    def call(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        """Send one CDP command and return its result, buffering pushed events."""
        self._next_id += 1
        ident = self._next_id
        try:
            self._ws.send_text(json.dumps({"id": ident, "method": method, "params": params or {}}))
            while True:
                raw = self._ws.recv_text()
                try:
                    message = json.loads(raw)
                except json.JSONDecodeError:
                    continue
                if not isinstance(message, dict):
                    continue
                if message.get("id") != ident:
                    if "method" in message:
                        self.events.append(message)
                    continue
                if "error" in message:
                    raise CdpError(f"CDP {method} failed: {message['error']}")
                result = message.get("result", {})
                return result if isinstance(result, dict) else {}
        except CdpError:
            raise
        except (OSError, ValueError) as error:
            raise CdpError(f"CDP {method} failed: {error}") from error

    def wait_event(self, method: str) -> dict[str, Any]:
        """Read a CDP event within the session's socket timeout."""
        for index, event in enumerate(self.events):
            if event.get("method") == method:
                return self.events.pop(index)
        try:
            while True:
                event = json.loads(self._ws.recv_text())
                if not isinstance(event, dict) or "method" not in event:
                    continue
                if event["method"] == method:
                    return event
                self.events.append(event)
        except (OSError, ValueError) as error:
            raise CdpError(f"CDP event {method} failed: {error}") from error

    def evaluate(self, expression: str, await_promise: bool = False) -> Any:
        """Evaluate JavaScript in the page and return the value (by value)."""
        result = self.call("Runtime.evaluate", {
            "expression": expression,
            "awaitPromise": await_promise,
            "returnByValue": True,
        })
        details = result.get("exceptionDetails")
        if details:
            exception = details.get("exception") or {}
            text = exception.get("description") or details.get("text") or "evaluation failed"
            raise CdpError(f"CDP Runtime.evaluate failed: {str(text)[:300]}")
        return result.get("result", {}).get("value")

    def wait_for(self, expression: str, timeout: float, interval: float = 0.25) -> Any:
        """Bounded series of one-shot reads until `expression` is truthy."""
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                value = self.evaluate(expression)
            except CdpError:
                value = None
            if value:
                return value
            time.sleep(interval)
        raise CdpError(f"timed out after {timeout:.0f}s waiting for: {expression[:120]}")

    def drain(self) -> list[dict[str, Any]]:
        """Return the events pushed since the last drain and clear the buffer."""
        events, self.events = self.events, []
        return events

    def close(self) -> None:
        self._ws.close()

"""Regression tests for the streamed body ceiling (GHSA-p855-5gfc-4q8v).

Pure ASGI scope/receive/send fakes: no network, no uvicorn and no Starlette
multipart parser, so the test asserts the middleware's own guarantee — a
chunked body is cut at the cap and the app never finishes reading it.
"""

import asyncio
import json
import unittest

from src.api.max_body_size import MaxBodySizeMiddleware

CAP = 1024


class Sender:
    def __init__(self) -> None:
        self.messages = []

    async def __call__(self, message) -> None:
        self.messages.append(message)

    @property
    def status(self):
        starts = [m for m in self.messages if m["type"] == "http.response.start"]
        return starts[0]["status"] if starts else None

    @property
    def body(self) -> bytes:
        return b"".join(
            m.get("body", b"")
            for m in self.messages
            if m["type"] == "http.response.body"
        )


class ChunkedClient:
    """A receive() that hands out the scripted body chunks."""

    def __init__(self, chunks) -> None:
        self.chunks = list(chunks)
        self.calls = 0

    async def __call__(self):
        self.calls += 1
        if self.chunks:
            body = self.chunks.pop(0)
            return {
                "type": "http.request",
                "body": body,
                "more_body": bool(self.chunks),
            }
        return {"type": "http.request", "body": b"", "more_body": False}


class Handler:
    """Fake endpoint: only a fully-read body reaches the handler work."""

    def __init__(self) -> None:
        self.calls = 0
        self.received = b""
        self.handled = False

    async def __call__(self, scope, receive, send) -> None:
        self.calls += 1
        while True:
            message = await receive()
            if message["type"] == "http.disconnect":
                return
            self.received += message.get("body", b"")
            if not message.get("more_body"):
                break
        self.handled = True
        await send({"type": "http.response.start", "status": 200, "headers": []})
        await send({"type": "http.response.body", "body": b"ok"})


def _scope(headers) -> dict:
    return {
        "type": "http",
        "method": "POST",
        "path": "/api/vision/describe",
        "headers": headers,
    }


def _run(headers, chunks):
    handler = Handler()
    send = Sender()
    client = ChunkedClient(chunks)
    asyncio.run(MaxBodySizeMiddleware(handler, CAP)(_scope(headers), client, send))
    return handler, send


class DeclaredLengthTests(unittest.TestCase):
    def test_declared_body_over_cap_rejected_before_the_app(self):
        handler, send = _run(
            [(b"content-length", str(CAP + 1).encode())], [b"x" * (CAP + 1)]
        )
        self.assertEqual(send.status, 413)
        payload = json.loads(send.body)
        self.assertIn("detail", payload)
        self.assertEqual(handler.calls, 0, "the app must not be invoked")

    def test_declared_body_within_cap_passes(self):
        handler, send = _run([(b"content-length", b"8")], [b"12345678"])
        self.assertEqual(send.status, 200)
        self.assertTrue(handler.handled)
        self.assertEqual(handler.received, b"12345678")


class ChunkedBodyTests(unittest.TestCase):
    def test_chunked_body_over_cap_is_rejected_without_reaching_handler(self):
        handler, send = _run(
            [(b"transfer-encoding", b"chunked")], [b"a" * 700, b"b" * 700]
        )
        self.assertEqual(send.status, 413)
        self.assertFalse(handler.handled, "the route handler must not run")
        # The chunk that crosses the cap is never handed to the app.
        self.assertEqual(handler.received, b"a" * 700)

    def test_actual_body_larger_than_declared_is_rejected(self):
        handler, send = _run(
            [(b"content-length", b"8"), (b"transfer-encoding", b"chunked")],
            [b"a" * 700, b"b" * 700],
        )
        self.assertEqual(send.status, 413)
        self.assertFalse(handler.handled)

    def test_chunked_body_within_cap_passes(self):
        handler, send = _run(
            [(b"transfer-encoding", b"chunked")], [b"a" * 400, b"b" * 400]
        )
        self.assertEqual(send.status, 200)
        self.assertTrue(handler.handled)
        self.assertEqual(len(handler.received), 800)

    def test_chunked_body_exactly_at_cap_passes(self):
        handler, send = _run(
            [(b"transfer-encoding", b"chunked")], [b"a" * 500, b"b" * 524]
        )
        self.assertEqual(send.status, 200)
        self.assertTrue(handler.handled)

    def test_non_http_scope_is_not_counted(self):
        handler = Handler()
        send = Sender()

        async def receive():
            return {"type": "websocket.connect"}

        websocket_scope = {"type": "websocket", "path": "/v1/audio/duplex"}
        asyncio.run(
            MaxBodySizeMiddleware(handler, CAP)(websocket_scope, receive, send)
        )
        # The fake app does not handle a websocket; it must still be reached.
        self.assertEqual(handler.calls, 1)


if __name__ == "__main__":
    unittest.main()

"""App-level request body ceiling (#2802, GHSA-p855-5gfc-4q8v).

The per-endpoint readers cap what they keep in memory. This middleware refuses
an oversized body before Starlette hands it to a route — including a chunked
body that declares no ``Content-Length``: the declared length is only a fast
path, both declared and streamed bodies are counted at the ASGI ``receive``
layer, so the multipart parser cannot spool an unbounded body to disk first.
"""

from typing import Awaitable, Callable, Dict, Optional

from starlette.responses import JSONResponse

from ..utils.error_codes import text as error_text

ASGIReceive = Callable[[], Awaitable[Dict]]
ASGISend = Callable[[Dict], Awaitable[None]]


class _BodyTooLarge(Exception):
    """Raised by the counting receive wrapper once the cap is crossed.

    Deliberately not an ``HTTPException``: Starlette's inner ExceptionMiddleware
    would turn it into a response before this middleware could send the 413
    itself, and FastAPI's ServerErrorMiddleware would turn it into a 500.
    """


def _declared_length(scope: Dict) -> Optional[int]:
    headers = dict(scope.get("headers") or [])
    declared = headers.get(b"content-length")
    if declared is None:
        return None
    try:
        return int(declared)
    except ValueError:
        return None


class MaxBodySizeMiddleware:
    """Reject request bodies larger than ``max_bytes`` with 413.

    ``Content-Length`` above the cap short-circuits before the app is invoked.
    A streamed (chunked) body is counted chunk by chunk as the app reads it;
    the moment the running count crosses the cap, the next ``receive`` raises
    and the middleware answers 413 instead of letting the parser continue.
    """

    def __init__(self, app, max_bytes: int) -> None:
        self.app = app
        self.max_bytes = max_bytes

    def _rejection(self) -> JSONResponse:
        return JSONResponse(
            {
                "detail": error_text(
                    "botmodels-upload-too-large",
                    mib=self.max_bytes // (1024 * 1024),
                )
            },
            status_code=413,
        )

    async def __call__(self, scope, receive, send) -> None:
        if scope["type"] != "http":
            return await self.app(scope, receive, send)

        declared = _declared_length(scope)
        if declared is not None and declared > self.max_bytes:
            return await self._rejection()(scope, receive, send)

        received = 0
        response_started = False

        async def counting_receive() -> Dict:
            nonlocal received
            message = await receive()
            if message.get("type") == "http.request":
                received += len(message.get("body") or b"")
                if received > self.max_bytes:
                    raise _BodyTooLarge
            return message

        async def tracking_send(message: Dict) -> None:
            nonlocal response_started
            if message.get("type") == "http.response.start":
                response_started = True
            await send(message)

        try:
            await self.app(scope, counting_receive, tracking_send)
        except _BodyTooLarge:
            # The app aborted while reading the body, so it cannot have sent a
            # response for the request as a whole. If it had already started
            # one, the connection is already committed and nothing is added.
            if not response_started:
                await self._rejection()(scope, receive, send)

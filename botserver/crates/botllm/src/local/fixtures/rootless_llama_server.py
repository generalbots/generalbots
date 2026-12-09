#!/usr/bin/env python3
"""Small, rootless llama.cpp-shaped fixture for local-engine integration checks.

No model files, GPU, package install, or privileged port are needed. It binds
to loopback by default and implements the endpoints used by engine readiness,
chat, and embedding callers. This is a protocol fixture, not an inference
engine; responses are deterministic and suitable for exercising UI/API flows.
"""

import argparse
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse


class FixtureHandler(BaseHTTPRequestHandler):
    server_version = "llama.cpp-fixture/1"

    def _send(self, status, payload):
        body = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        path = urlparse(self.path).path
        if path == "/health":
            return self._send(200, {"status": "ok"})
        if path == "/props":
            config = self.server.fixture_config
            return self._send(200, {
                "default_generation_settings": {
                    "n_ctx": config["context"], "temperature": 0.0
                },
                "total_slots": config["slots"],
                "model_path": config["model"],
                "model_alias": config["alias"],
            })
        return self._send(404, {"error": "fixture endpoint not found"})

    def do_POST(self):
        path = urlparse(self.path).path
        try:
            length = int(self.headers.get("Content-Length", "0"))
            request = json.loads(self.rfile.read(length) or b"{}")
        except (ValueError, json.JSONDecodeError):
            return self._send(400, {"error": "invalid JSON request"})

        if path == "/v1/chat/completions":
            messages = request.get("messages") or []
            prompt = next((str(m.get("content", "")) for m in reversed(messages)
                           if m.get("role") == "user"), "")
            return self._send(200, {
                "id": "chatcmpl-rootless-fixture", "object": "chat.completion",
                "created": 0, "model": self.server.fixture_config["alias"],
                "choices": [{"index": 0, "message": {
                    "role": "assistant", "content": f"Fixture response: {prompt}"
                }, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 1, "completion_tokens": 1,
                          "total_tokens": 2},
            })
        if path == "/v1/embeddings":
            inputs = request.get("input", "")
            count = len(inputs) if isinstance(inputs, list) else 1
            return self._send(200, {
                "object": "list", "model": self.server.fixture_config["alias"],
                "data": [{"object": "embedding", "index": index,
                          "embedding": [0.125, 0.25, 0.5, 1.0]}
                         for index in range(count)],
                "usage": {"prompt_tokens": count, "total_tokens": count},
            })
        return self._send(404, {"error": "fixture endpoint not found"})

    def log_message(self, fmt, *args):
        print("rootless-engine-fixture: " + fmt % args, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=18081)
    parser.add_argument("--model", default="/fixtures/qwen-local.gguf")
    parser.add_argument("--alias", default="qwen-local")
    parser.add_argument("--ctx-size", type=int, default=4096)
    parser.add_argument("--parallel", type=int, default=2)
    args = parser.parse_args()
    if args.ctx_size < 1 or args.parallel < 1:
        parser.error("--ctx-size and --parallel must be positive")
    server = ThreadingHTTPServer((args.host, args.port), FixtureHandler)
    server.fixture_config = {
        "model": args.model, "alias": args.alias,
        "context": args.ctx_size, "slots": args.parallel,
    }
    print(f"rootless engine fixture listening on {args.host}:{args.port}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()

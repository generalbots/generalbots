import ws from "k6/ws";
import { check } from "k6";
import { Rate, Trend } from "k6/metrics";

const WS_URL = __ENV.WS_URL || "ws://localhost:8080/ws";
const SCENARIO = __ENV.SCENARIO || "smoke";
const TOKEN = __ENV.BEARER_TOKEN || "";
const MESSAGE = __ENV.MESSAGE || "hello";
const ANSWER_DEADLINE_MS = Number(__ENV.ANSWER_DEADLINE_MS || 15000);

const firstToken = new Trend("ws_first_token_ms", true);
const unexpectedDisconnect = new Rate("ws_unexpected_disconnect_pct");

export const options = {
  scenarios: {
    [SCENARIO]: {
      executor: "constant-vus",
      vus: Number(__ENV.VUS || (SCENARIO === "smoke" ? 10 : 50)),
      duration: __ENV.DURATION || (SCENARIO === "soak" ? "60m" : "30s"),
    },
  },
  thresholds: {
    ws_first_token_ms: ["p(95)<2000", "p(99)<4000"],
    ws_unexpected_disconnect_pct: ["rate<0.005"],
  },
  summaryTrendStats: ["avg", "min", "med", "p(50)", "p(90)", "p(95)", "p(99)", "max"],
};

export default function () {
  const url = TOKEN ? `${WS_URL}?token=${TOKEN}` : WS_URL;
  let answered = false;
  let sentAt = 0;

  const response = ws.connect(url, {}, function (socket) {
    socket.on("open", function () {
      sentAt = Date.now();
      socket.send(JSON.stringify({ type: 1, message: MESSAGE, message_type: 1 }));
    });

    socket.on("message", function (raw) {
      if (!sentAt) {
        return;
      }
      if (!answered) {
        answered = true;
        firstToken.add(Date.now() - sentAt);
      }
      check(raw, { "chunk is not empty": (payload) => (payload || "").length > 0 });
    });

    socket.setTimeout(function () {
      if (!answered) {
        unexpectedDisconnect.add(true);
      }
      socket.close();
    }, ANSWER_DEADLINE_MS);
  });

  check(response, { "socket upgraded": (r) => r && r.status === 101 });
  if (!answered) {
    unexpectedDisconnect.add(true);
  } else {
    unexpectedDisconnect.add(false);
  }
}

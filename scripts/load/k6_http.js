import http from "k6/http";
import { check, sleep } from "k6";
import { Rate } from "k6/metrics";

const BASE_URL = __ENV.BASE_URL || "http://localhost:8080";
const SCENARIO = __ENV.SCENARIO || "smoke";
const TOKEN = __ENV.BEARER_TOKEN || "";
const PATHS = (__ENV.PATHS || "/health,/api/product").split(",");

const serverErrors = new Rate("server_error_rate");

const scenarios = {
  smoke: {
    executor: "constant-vus",
    vus: 10,
    duration: "30s",
  },
  load: {
    executor: "ramping-vus",
    startVUs: 10,
    stages: [
      { duration: "2m", target: Number(__ENV.LOAD_VUS || 50) },
      { duration: "6m", target: Number(__ENV.LOAD_VUS || 50) },
      { duration: "2m", target: 0 },
    ],
  },
  soak: {
    executor: "constant-vus",
    vus: Number(__ENV.SOAK_VUS || 50),
    duration: __ENV.SOAK_DURATION || "60m",
  },
};

export const options = {
  scenarios: { [SCENARIO]: scenarios[SCENARIO] || scenarios.smoke },
  thresholds: {
    http_req_duration: ["p(95)<300", "p(99)<900"],
    http_req_failed: ["rate<0.01"],
    server_error_rate: ["rate<0.01"],
  },
  summaryTrendStats: ["avg", "min", "med", "p(50)", "p(90)", "p(95)", "p(99)", "max"],
};

function headers() {
  const base = { Accept: "application/json" };
  if (TOKEN) {
    base.Authorization = `Bearer ${TOKEN}`;
  }
  return base;
}

export default function () {
  for (const path of PATHS) {
    const response = http.get(`${BASE_URL}${path}`, {
      headers: headers(),
      tags: { class: "api", endpoint: path },
    });

    serverErrors.add(response.status >= 500);

    check(response, {
      "status is 2xx": (r) => r.status >= 200 && r.status < 300,
      "body is not empty": (r) => (r.body || "").length > 0,
    });
  }

  sleep(Number(__ENV.THINK_TIME || 0.2));
}

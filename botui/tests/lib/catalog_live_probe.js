"use strict";

// Live probe for launcher_catalog_cleanup.test.js.
//
// Fetches the deployed `/api/apps/catalog` and fails when a retired launcher id
// is still advertised (`launcher_default: true` or `launcher_visibility:
// "always"`), printing the exact offending entry. Dependency-free: uses only
// Node's http/https modules.

const http = require("http");
const https = require("https");

function catalogUrl(base) {
  const trimmed = base.replace(/\/+$/, "");
  if (/\/api\/apps\/catalog$/.test(trimmed)) return trimmed;
  if (/\/api$/.test(trimmed)) return trimmed + "/apps/catalog";
  return trimmed + "/api/apps/catalog";
}

function requestJson(urlString, token) {
  return new Promise((resolve, reject) => {
    let parsed;
    try {
      parsed = new URL(urlString);
    } catch (_error) {
      reject(new Error("invalid GB_CATALOG_URL: " + urlString));
      return;
    }
    const transport = parsed.protocol === "https:" ? https : http;
    const request = transport.request(
      parsed,
      {
        method: "GET",
        headers: { authorization: "Bearer " + token, accept: "application/json" },
        rejectUnauthorized: process.env.GB_CATALOG_INSECURE !== "1",
        timeout: 15000,
      },
      (response) => {
        let body = "";
        response.setEncoding("utf8");
        response.on("data", (chunk) => {
          body += chunk;
          if (body.length > 5 * 1024 * 1024) {
            request.destroy(new Error("catalog response is larger than 5 MiB"));
          }
        });
        response.on("end", () => resolve({ status: response.statusCode || 0, body }));
      },
    );
    request.on("timeout", () => request.destroy(new Error("catalog request timed out")));
    request.on("error", reject);
    request.end();
  });
}

async function runLiveProbe({ base, token, removed, adminTitle, check }) {
  if (!base && !token) {
    console.log(
      "live probe skipped (set GB_CATALOG_URL and GB_TEST_TOKEN to probe a deployed catalog)",
    );
    return;
  }
  if (!base || !token) {
    check(false, "live probe needs both GB_CATALOG_URL and GB_TEST_TOKEN");
    return;
  }

  const url = catalogUrl(base);
  let response;
  try {
    response = await requestJson(url, token);
  } catch (error) {
    check(false, `live catalog request to ${url}`, error.message);
    return;
  }
  if (response.status < 200 || response.status >= 300) {
    check(false, `live catalog HTTP status at ${url}`, String(response.status));
    return;
  }

  let payload;
  try {
    payload = JSON.parse(response.body);
  } catch (error) {
    check(false, "live catalog response is JSON", error.message);
    return;
  }
  const apps = payload && Array.isArray(payload.apps) ? payload.apps : null;
  if (!check(apps != null, "live catalog has an apps array")) return;

  const byId = new Map();
  for (const entry of apps) {
    if (entry && typeof entry.id === "string" && !byId.has(entry.id)) {
      byId.set(entry.id, entry);
    }
  }

  for (const id of removed) {
    const entry = byId.get(id);
    if (!entry) {
      check(true, `live catalog does not emit "${id}"`);
      continue;
    }
    const pinned =
      entry.launcher_default === true || entry.launcher_visibility === "always";
    check(
      !pinned,
      `live catalog still advertises removed launcher id "${id}"`,
      JSON.stringify(entry),
    );
    if (pinned) console.error(`Offending entry: ${JSON.stringify(entry)}`);
  }

  const events = byId.get("events");
  check(
    events != null && events.title === adminTitle,
    `live Events title is "${adminTitle}"`,
    events && JSON.stringify(events),
  );
  check(
    events != null &&
      events.launcher_visibility === "admin" &&
      events.launcher_default !== true,
    "live Events is admin-only and not launcher-pinned (#3436)",
    events && JSON.stringify(events),
  );

  for (const id of ["preview", "minutes"]) {
    const entry = byId.get(id);
    check(
      entry != null &&
        entry.launcher_visibility === "internal" &&
        entry.launcher_default !== true,
      `live ${id} is internal and not launcher-pinned (#3377/#3378)`,
      entry && JSON.stringify(entry),
    );
  }

  const clocks = apps.filter((entry) => entry && entry.id === "clock");
  check(
    clocks.length === 1,
    "live catalog emits Clock exactly once (#3424)",
    String(clocks.length),
  );
  check(
    clocks.length === 1 && clocks[0].launcher_visibility === "always",
    "live Clock is the always-visible replacement (#3424)",
    clocks.length === 1 ? JSON.stringify(clocks[0]) : "",
  );
}

module.exports = { catalogUrl, requestJson, runLiveProbe };

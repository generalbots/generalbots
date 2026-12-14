#!/usr/bin/env node
"use strict";

/*
 * #3670 — one readable-credential resolver.
 *
 * Three transport modules used to resolve the bearer token on their own
 * (js/api-client.js, js/gb-app-kit.js, js/htmx-auth.js) while the shared
 * interceptors read the same keys in js/security-bootstrap/. A page could then
 * authenticate with a token the other layer never saw. The fix makes the three
 * modules delegate to GBSecurity.getToken() (01_tokens.js, backed by
 * 01a_token_storage.js) and keeps every legacy key fallback in that one shared
 * bundle.
 *
 * This guard fails when a NEW module reads a token key from localStorage or
 * sessionStorage instead of asking the shared resolver. Existing legacy readers
 * are frozen in LEGACY_READERS: fixing them is welcome, adding one to the list
 * is a deliberate change (move the lookup to GBSecurity.getToken instead).
 *
 * Run: node botui/ui/suite/tests/issue_3670_transport_offline.js
 */

const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const SUITE_JS = path.join(ROOT, "botui", "ui", "suite", "js");

const TOKEN_KEY =
  "(?:gb-access-token|gb-ws-token|management_token|gb-refresh-token|token|id_token|gb_token)";
const STORAGE_READ = new RegExp(
  "(?:local|session)Storage\\s*\\.\\s*getItem\\s*\\(\\s*[\"']" +
    TOKEN_KEY +
    "[\"']",
  "g",
);

// The modules that must delegate, never read storage themselves.
const DELEGATING = [
  "botui/ui/suite/js/api-client.js",
  "botui/ui/suite/js/gb-app-kit.js",
  "botui/ui/suite/js/htmx-auth.js",
];

// The shared bootstrap: the storage module is the only reader, 01_tokens.js
// exposes the resolver and 02/99 must delegate to it.
const STORAGE = "botui/ui/suite/js/security-bootstrap/01a_token_storage.js";
const RESOLVER = "botui/ui/suite/js/security-bootstrap/01_tokens.js";
const SHARED_ONLY = [
  "botui/ui/suite/js/security-bootstrap/01_tokens.js",
  "botui/ui/suite/js/security-bootstrap/02_interceptors.js",
  "botui/ui/suite/js/security-bootstrap/99_init.js",
];

// Known legacy readers outside the credential bootstrap. Frozen on purpose:
// the suite still has pages that predate GBSecurity.getToken(). None of these
// may gain a new sibling without this list changing.
const LEGACY_READERS = [
  "browser.js",
  "collab-activity.js",
  "collab-comments/01_helpers.js",
  "collab-conflict.js",
  "collab-share.js",
  "collab-versions.js",
  "database_a.js",
  "desktop-shortcuts.js",
  "display-controls.js",
  "error-reporter.js",
  "external-save.js",
  "gb-search.js",
  "network-security.js",
  "os-recovery.js",
  "os-update.js",
  "peripherals.js",
  "power-firmware.js",
  "preview-window/01_render.js",
  "proactivity.js",
  "session-status.js",
  "sidebar_a_core.js",
  "sidebar-convos.js",
  "sidebar-enhance.js",
  "sound-controls.js",
  "terminal-session.js",
  "time-controls.js",
  "usage-stats.js",
  "vibe-mcp.js",
  "weba-builder.js",
  "wifi-controls.js",
  "window-manager/01_registry.js",
];

let passed = 0;
const failures = [];

function check(condition, label) {
  if (condition) {
    passed += 1;
    console.log("ok   " + label);
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function tokenReads(text) {
  const hits = [];
  let match;
  STORAGE_READ.lastIndex = 0;
  while ((match = STORAGE_READ.exec(text))) hits.push(match[0]);
  return hits;
}

function relativeJsFiles(dir) {
  const found = [];
  fs.readdirSync(dir, { withFileTypes: true }).forEach(function (entry) {
    if (entry.name === "vendor" || entry.name === "tests") return;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      relativeJsFiles(full).forEach(function (child) {
        found.push(path.join(entry.name, child));
      });
    } else if (entry.name.endsWith(".js")) {
      found.push(entry.name);
    }
  });
  return found;
}

// The detector itself must catch the exact shape of a new lookup.
check(
  tokenReads('var t = localStorage.getItem("gb-access-token");').length === 1,
  "#3670 the storage-read detector recognises a new credential lookup",
);
check(
  tokenReads('window.sessionStorage.getItem("gb-ws-token")').length === 1,
  "#3670 the storage-read detector recognises a sessionStorage lookup",
);

DELEGATING.forEach(function (rel) {
  const text = read(rel);
  const hits = tokenReads(text);
  check(
    hits.length === 0,
    "#3670 " + rel + " delegates instead of reading token storage" +
      (hits.length ? " (found " + hits.join(", ") + ")" : ""),
  );
  check(
    /\.getToken\s*\(/.test(text),
    "#3670 " + rel + " asks the shared resolver for the token",
  );
});

SHARED_ONLY.forEach(function (rel) {
  const hits = tokenReads(read(rel));
  check(
    hits.length === 0,
    "#3670 " + rel + " has no independent credential lookup" +
      (hits.length ? " (found " + hits.join(", ") + ")" : ""),
  );
});
check(
  /tokenStorage/.test(read(RESOLVER)),
  "#3670 the resolver delegates storage access to " + STORAGE,
);
SHARED_ONLY.filter(function (rel) {
  return rel !== RESOLVER;
}).forEach(function (rel) {
  check(
    /GBSecurity\.getToken|\.getToken\s*\(/.test(read(rel)),
    "#3670 " + rel + " routes through GBSecurity.getToken",
  );
});

const storageText = read(STORAGE);
const storageKeys = tokenReads(storageText);
[
  "gb-access-token",
  "gb-ws-token",
  "management_token",
  "token",
  "id_token",
  "gb_token",
].forEach(function (key) {
  check(
    storageKeys.some(function (hit) {
      return hit.indexOf('"' + key + '"') !== -1;
    }),
    "#3670 the shared resolver keeps the legacy fallback " + key,
  );
});

const readers = relativeJsFiles(SUITE_JS)
  .map(function (rel) {
    return { rel: rel, hits: tokenReads(read(path.join("botui", "ui", "suite", "js", rel))) };
  })
  .filter(function (entry) {
    return entry.hits.length > 0;
  });

const unsanctioned = readers
  .filter(function (entry) {
    return entry.rel !== "security-bootstrap/01a_token_storage.js";
  })
  .filter(function (entry) {
    return LEGACY_READERS.indexOf(entry.rel) === -1;
  })
  .map(function (entry) {
    return entry.rel;
  });

check(
  unsanctioned.length === 0,
  "#3670 no new independent credential lookup" +
    (unsanctioned.length ? ": " + unsanctioned.join(", ") : ""),
);

const canonicalReaders = readers.filter(function (entry) {
  return entry.rel === "security-bootstrap/01a_token_storage.js";
});
check(
  canonicalReaders.length === 1,
  "#3670 the shared storage module is the one sanctioned token-key reader",
);

if (failures.length > 0) {
  console.error(failures.length + " issue 3670 guard(s) failed");
  process.exit(1);
}
console.log("all issue 3670 transport guards passed (" + passed + " checks)");

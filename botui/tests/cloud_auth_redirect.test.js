"use strict";
const { validateRedirect, runRedirectSelfTest } = require("../ui/login/js/cloud-auth.js");

let failed = 0;
function check(condition, label) {
  if (condition) console.log("PASS " + label);
  else { failed++; console.error("FAIL " + label); }
}

const origin = "https://login.example";
const cloud = "https://cloud.example";

check(validateRedirect("https://evil.example/dashboard?token=STOLEN", origin, cloud) === null,
  "absolute https://evil.example rejected");
check(validateRedirect("//evil.example/dashboard", origin, cloud) === null,
  "protocol-relative //evil.example rejected");
check(validateRedirect("https://login.example@evil.example/x", origin, cloud) === null,
  "credential-confusion url rejected");
check(validateRedirect("javascript:alert(1)", origin, cloud) === null,
  "javascript: scheme rejected");

const local = validateRedirect("/drive", origin, cloud);
check(!!local && local.origin === origin && local.pathname === "/drive", "relative /drive allowed");
const cloudDest = validateRedirect(cloud + "/dashboard", origin, cloud);
check(!!cloudDest && cloudDest.origin === cloud, "allowlisted cloud origin allowed");
check(validateRedirect(origin + "/login", origin, cloud) === null, "auth target /login rejected");

const domainOrigin = "https://login.generalbots.org";
const suite = validateRedirect("https://pragmatismo.generalbots.org/suite/desktop.html",
  domainOrigin, null, ".generalbots.org");
check(!!suite && suite.hostname === "pragmatismo.generalbots.org", "same cookie-domain sibling allowed");
check(validateRedirect("https://evil.example/dashboard", domainOrigin, null, ".generalbots.org") === null,
  "foreign host rejected even with a cookie domain");
check(validateRedirect("https://evilgeneralbots.org/dashboard", domainOrigin, null, ".generalbots.org") === null,
  "lookalike cookie domain rejected");

const { buildAuthDestination } = require("../ui/login/js/cloud-auth.js");
const direct = new URL(buildAuthDestination(
  new URL("https://pragmatismo.generalbots.org/suite/desktop.html?gb_token=SECRET#gb_token=SECRET"),
  { token: "REAL", email: "e@x", name: "n" },
  { state: "s", ts: 1700000000000 },
  domainOrigin, true, ".generalbots.org"));
check(direct.search === "" && direct.hash === "", "cookie-domain destination has no token in URL");
check(direct.href.indexOf("SECRET") === -1 && direct.href.indexOf("REAL") === -1,
  "no token value survives anywhere in the destination");

const self = runRedirectSelfTest();
check(self.failed === 0, "browser self-test cases (" + self.passed + " passed, " + self.failed + " failed)");
for (const r of self.results) {
  if (!r.pass) console.error("  " + r.input + " -> " + r.actual + " (expected " + r.expected + ")");
}

/* A workspace-relative ?redirect= resolves against the workspace host, never
 * the login host; the fallback is the workspace itself. */
const { resolveRedirect } = require("../ui/login/js/cloud-auth.js");
global.window = {
  location: {
    origin: "https://login.generalbots.org",
    hostname: "login.generalbots.org",
    protocol: "https:",
    search: "?redirect=/suite/desktop.html",
  },
  GB_SSO_COOKIE_DOMAIN: ".generalbots.org",
};
const explicit = resolveRedirect("https://pragmatismo.generalbots.org", "https://pragmatismo.generalbots.org");
check(!!explicit && explicit.href === "https://pragmatismo.generalbots.org/suite/desktop.html",
  "explicit workspace-relative redirect wins and stays on the workspace");
global.window.location.search = "";
const fallback = resolveRedirect("https://pragmatismo.generalbots.org", "https://pragmatismo.generalbots.org");
check(!!fallback && fallback.href === "https://pragmatismo.generalbots.org/",
  "default destination is the workspace, not cloud");

console.log("cloud_auth_redirect: " + (failed === 0 ? "ALL PASS" : failed + " FAILED"));
process.exit(failed === 0 ? 0 : 1);

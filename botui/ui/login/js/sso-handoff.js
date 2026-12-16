"use strict";
var GB_SSO_KEY = "gb_sso_state";
var GB_SSO_TTL_MS = 60000;
var GB_SSO_SKEW_MS = 5000;

function gbSsoNonce() {
  if (typeof crypto !== "undefined" && crypto.getRandomValues) {
    var bytes = new Uint8Array(16);
    crypto.getRandomValues(bytes);
    var hex = "";
    for (var i = 0; i < bytes.length; i++) hex += ("0" + bytes[i].toString(16)).slice(-2);
    return hex;
  }
  return String(Date.now()) + "-" + String(Math.random()).slice(2) + "-" + String(Math.random()).slice(2);
}

function gbSsoDomain(host) {
  if (!host || host === "localhost" || host === "127.0.0.1" || host === "::1") return "";
  if (!/^[a-z0-9.-]+$/i.test(host)) return "";
  var labels = host.split(".");
  if (labels.length > 2 && labels.every(function (l) { return /^[a-z0-9-]+$/i.test(l); })) {
    return "." + labels.slice(1).join(".");
  }
  return "";
}

function gbSsoWrite(doc, host, secure, value, maxAge) {
  var cookie = GB_SSO_KEY + "=" + value + "; Path=/; SameSite=Lax; Max-Age=" + maxAge;
  var domain = gbSsoDomain(host);
  if (domain) cookie += "; Domain=" + domain;
  if (secure) cookie += "; Secure";
  try { doc.cookie = cookie; } catch (e) {   }
}

function gbSsoRead(doc) {
  try {
    var parts = doc.cookie.split(";");
    for (var i = 0; i < parts.length; i++) {
      var p = parts[i].trim();
      if (p.indexOf(GB_SSO_KEY + "=") === 0) return p.slice(GB_SSO_KEY.length + 1);
    }
  } catch (e) {   }
  return null;
}

function gbSsoCreate(opts) {
  var o = opts || {};
  var state = gbSsoNonce();
  var ts = o._now ? o._now() : Date.now();
  var doc = o._doc || (typeof document !== "undefined" ? document : null);
  if (doc) {
    var secure = o._secure === true;
    var host = o._host || (typeof location !== "undefined" ? location.hostname : "");
    gbSsoWrite(doc, host, secure, encodeURIComponent(state) + "." + ts,
      Math.ceil(GB_SSO_TTL_MS / 1000));
  }
  return { state: state, ts: ts };
}

function gbSsoValid(state, ts, cookieValue, now) {
  if (typeof state !== "string" || !state || !/^\d{10,15}$/.test(String(ts))) return false;
  var t = Number(ts);
  if (!isFinite(t) || now - t > GB_SSO_TTL_MS || t - now > GB_SSO_SKEW_MS) return false;
  if (typeof cookieValue !== "string" || !cookieValue) return false;
  var parts;
  try { parts = decodeURIComponent(cookieValue).split("."); } catch (e) { return false; }
  return parts.length === 2 && parts[0] === state && parts[1] === String(ts);
}

function gbSsoConsume(state, ts, opts) {
  var o = opts || {};
  var doc = o._doc;
  var cookieValue = o._cookie !== undefined ? o._cookie : (doc ? gbSsoRead(doc) : null);
  var now = o._now ? o._now() : Date.now();
  var ok = gbSsoValid(state, ts, cookieValue, now);
  if (doc && cookieValue !== null) gbSsoWrite(doc, o._host, o._secure === true, "", -1);
  return ok;
}

var GB_PUBLIC_AUTH_KEYS = ["provider", "offer", "plan", "template", "locale", "embedded", "authRequestID", "authRequest", "redirect", "return_to", "ref", "campaign", "source", "app"];

function gbSsoPublicSearch(search) {
  var source = new URLSearchParams(String(search || ""));
  var out = new URLSearchParams();
  GB_PUBLIC_AUTH_KEYS.forEach(function (key) {
    if (!source.has(key)) return;
    var value = source.get(key) || "";
    if (!value || value.length > 512) return;
    if (/[\u0000-\u001f\u007f\\]/.test(value)) return;
    if (key === "redirect" || key === "return_to") {
      if (value.charAt(0) !== "/" || value.charAt(1) === "/") return;
    }
    out.set(key, value);
  });
  var text = out.toString();
  return text ? "?" + text : "";
}

function gbSsoDestination(dest, identity, handoff, origin) {
  var target = new URL(dest.href || dest, origin);
  var publicSearch = gbSsoPublicSearch(target.search);
  target.search = publicSearch;
  target.hash = "";
  var params = new URLSearchParams();
  params.set("gb_token", identity.token || "");
  params.set("email", identity.email || "");
  params.set("name", identity.name || "");
  params.set("gb_state", handoff.state);
  params.set("gb_ts", String(handoff.ts));
  target.hash = params.toString();
  return target.href;
}

/// True when `host` is `domain` itself or a true subdomain of it.
///
/// The leading dot in the configured value is ignored, matching cookie
/// semantics. `evilgeneralbots.org` and `generalbots.org.evil.example` do not
/// qualify.
function gbSsoUnderDomain(host, domain) {
  if (!host || !domain || typeof host !== "string" || typeof domain !== "string") return false;
  var d = domain.toLowerCase().replace(/^\.+/, "").replace(/\.+$/, "");
  var h = host.toLowerCase().replace(/\.+$/, "");
  if (!d || !h) return false;
  return h === d || h.slice(-(d.length + 1)) === "." + d;
}

var GB_TOKEN_URL_KEYS = ["gb_token", "token", "email", "name", "gb_state", "gb_ts"];

/// Destination for a host that shares the SSO cookie: the same URL with every
/// token-bearing key removed from the query and, when present, the fragment.
///
/// No credential is ever placed in the URL; the HttpOnly cookie already
/// authenticates the destination host. Other query parameters and a deeplink
/// hash that carries no token are preserved.
function gbSsoDirectDestination(dest, origin) {
  var target = new URL(dest.href || dest, origin);
  var query = new URLSearchParams(target.search);
  GB_TOKEN_URL_KEYS.forEach(function (key) { query.delete(key); });
  target.search = query.toString();

  var hash = target.hash.replace(/^#/, "");
  if (hash && GB_TOKEN_URL_KEYS.some(function (key) {
    return new RegExp("(^|&)" + key + "=").test(hash);
  })) {
    var frag = new URLSearchParams(hash);
    GB_TOKEN_URL_KEYS.forEach(function (key) { frag.delete(key); });
    target.hash = frag.toString();
  }
  return target.href;
}

function gbSsoReadFragment(hash) {
  var out = {};
  try {
    new URLSearchParams(String(hash || "").replace(/^#/, "")).forEach(function (v, k) { out[k] = v; });
  } catch (e) {   }
  return out;
}

function gbSsoTrustedOrigin(value, base) {
  if (!value || typeof value !== "string") return null;
  try {
    var u = new URL(value, base);
    if (u.protocol !== "http:" && u.protocol !== "https:") return null;
    if (u.username || u.password) return null;
    return u.origin;
  } catch (e) { return null; }
}

function gbSsoFakeDoc(seed) {
  var value = seed || "";
  return {
    get cookie() { return value; },
    set cookie(v) {
      var m = /^([^=]+)=([^;]*)/.exec(String(v));
      if (m && m[1] === GB_SSO_KEY) value = m[2] ? m[1] + "=" + m[2] : "";
    }
  };
}

function gbSsoSelfTest() {
  var now = 1700000000000;
  var results = [];
  function check(label, pass) { results.push({ input: label, pass: !!pass }); }

  var doc = gbSsoFakeDoc();
  var h = gbSsoCreate({ _now: function () { return now; }, _doc: doc, _host: "localhost" });
  check("first use accepted", gbSsoConsume(h.state, h.ts, { _doc: doc, _now: function () { return now + 10; } }));
  check("replay of consumed state rejected",
    !gbSsoConsume(h.state, h.ts, { _doc: doc, _now: function () { return now + 20; } }));

  check("expired state rejected",
    !gbSsoValid("s", String(now - 60001), "s." + (now - 60001), now));
  check("future state rejected", !gbSsoValid("s", String(now + 6000), "s." + (now + 6000), now));
  check("mismatched state rejected", !gbSsoValid("a", String(now), "b." + now, now));
  check("missing cookie rejected", !gbSsoValid("s", String(now), "", now));
  check("malformed cookie rejected", !gbSsoValid("s", String(now), "s." + now + ".x", now));
  for (var i = 0; i < 6; i++) {
    var bad = ["", "..", "a.b.c", "abc", "-1", "999999999999999999999"];
    check("hostile value " + JSON.stringify(bad[i]) + " rejected",
      !gbSsoValid("s", bad[i], "s." + bad[i], now));
  }

  var url = gbSsoDestination(
    "https://cloud.example/dashboard?token=INJECTED#old",
    { token: "SECRET", email: "e@x", name: "n" },
    { state: "s", ts: now },
    "https://login.example"
  );
  var parsed = new URL(url);
  check("query carries no token", parsed.search === "");
  check("fragment carries token", parsed.hash.indexOf("gb_token=SECRET") !== -1);
  check("fragment carries state", parsed.hash.indexOf("gb_state=s") !== -1);
  check("old fragment replaced", parsed.hash.indexOf("old") === -1);

  check("subdomain under cookie domain", gbSsoUnderDomain("pragmatismo.generalbots.org", ".generalbots.org"));
  check("apex under cookie domain", gbSsoUnderDomain("generalbots.org", "generalbots.org"));
  check("lookalike domain rejected", !gbSsoUnderDomain("evilgeneralbots.org", ".generalbots.org"));
  check("suffix inside foreign host rejected",
    !gbSsoUnderDomain("generalbots.org.evil.example", ".generalbots.org"));
  var direct = gbSsoDirectDestination(
    "https://pragmatismo.generalbots.org/suite/desktop.html?gb_token=SECRET&token=OLD&app=chat#gb_token=SECRET&view=home",
    "https://login.example"
  );
  check("direct destination has no query token", new URL(direct).search.indexOf("gb_token") === -1 &&
    new URL(direct).search.indexOf("token=") === -1);
  check("direct destination keeps other params", new URL(direct).searchParams.get("app") === "chat");
  check("direct destination drops token hash", new URL(direct).hash.indexOf("gb_token") === -1);
  check("direct destination keeps deeplink hash", new URL(direct).hash === "#view=home");

  check("javascript: origin rejected", gbSsoTrustedOrigin("javascript:alert(1)", "https://login.example") === null);
  check("credentialed origin rejected", gbSsoTrustedOrigin("https://u:p@cloud.example", "https://login.example") === null);
  check("trusted cloud origin accepted", gbSsoTrustedOrigin("https://cloud.example", "https://login.example") === "https://cloud.example");

  var failed = results.filter(function (r) { return !r.pass; }).length;
  return { passed: results.length - failed, failed: failed, results: results };
}

var api = {
  KEY: GB_SSO_KEY,
  TTL_MS: GB_SSO_TTL_MS,
  create: gbSsoCreate,
  valid: gbSsoValid,
  consume: gbSsoConsume,
  destination: gbSsoDestination,
  underDomain: gbSsoUnderDomain,
  directDestination: gbSsoDirectDestination,
  readFragment: gbSsoReadFragment,
  trustedOrigin: gbSsoTrustedOrigin,
  cookieDomain: gbSsoDomain,
  selfTest: gbSsoSelfTest
};

if (typeof window !== "undefined") window.GB_SSO_HANDOFF = api;
if (typeof module !== "undefined" && module.exports) module.exports = api;

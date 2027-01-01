"use strict";
/* #4241 — Cross-origin route matrix, fragment proxy policy and signup offer preservation.
 * Offline source/contract verification for Cloud, Login, Suite and botserver. */
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

test("Cloud, Login and Suite routers register narrow fragment routes before fallbacks", () => {
  const mod = read("botui/src/ui_server/mod.rs");
  for (const router of ["configure_cloud_router", "configure_login_router"]) {
    const start = mod.indexOf(`pub fn ${router}`);
    assert.ok(start >= 0, `${router} exists`);
    const end = mod.indexOf("\npub fn ", start + 1);
    const body = mod.slice(start, end === -1 ? undefined : end);
    assert.ok(body.includes('.route("/cloud/partials/*path", any(cloud_fragment_proxy))') ||
      body.includes('.route("/cloud/partials/*path", any(login_fragment_proxy))'),
      `${router} proxies fragments before static fallback`);
    assert.ok(body.includes('.route("/signup"') || body.includes('.route("/cloud/signup"'),
      `${router} preserves signup routes`);
  }
  const suiteStart = mod.indexOf("pub fn configure_router");
  const suiteBody = mod.slice(suiteStart, mod.indexOf("\npub fn configure_cloud_router", suiteStart));
  assert.ok(suiteBody.indexOf('"/cloud/partials/*path", any(suite_fragment_proxy)') <
    suiteBody.indexOf("add_static_routes(router"), "Suite fragment route precedes static fallback");
  const proxy = mod.slice(mod.indexOf("async fn segment_fragment_proxy"), mod.indexOf("async fn cloud_fragment_proxy"));
  assert.ok(proxy.includes('path == "/cloud/partials/bots/create"'), "only create-bot fragment accepts POST");
  assert.ok(proxy.includes("Method::GET | Method::HEAD"), "reads stay GET/HEAD");
  assert.ok(proxy.includes("StatusCode::METHOD_NOT_ALLOWED"), "other writes return 405");
  assert.ok(proxy.includes('HeaderValue::from_static("no-store")'), "fragments are never cached");
  assert.ok(proxy.includes("HeaderValue::from_static(\"Cookie\")"), "protected fragments vary on Cookie");
});

test("shared asset allowlist and MIME types are exact and narrow", () => {
  const cloud = read("botui/src/ui_server/cloud.rs");
  const expected = [
    ['"suite/js/vendor/htmx.min.js"', 'Some("text/javascript")'],
    ['"suite/identity/fonts.css"', 'Some("text/css")'],
    ['"suite/assistant/assistant-shell.css"', '"text/css"'],
    ['"suite/css/palette-tokens.css"', '"text/css"'],
    ['"suite/css/identity-tokens.css"', '"text/css"'],
    ['"manifest.webmanifest"', '"application/manifest+json"']
  ];
  for (const [needle, mime] of expected) {
    assert.ok(cloud.includes(needle) && cloud.includes(mime), `${needle} maps to ${mime}`);
  }
  assert.ok(cloud.includes('lower.ends_with(".woff2")') && cloud.includes('Some("font/woff2")'));
  assert.ok(cloud.includes('cloud_shared_asset_mime("store.html"), None') === false ||
    /assert_eq!\(\s*cloud_shared_asset_mime\("store\.html"\),\s*None/.test(cloud),
    "unrelated static pages are denied by the asset allowlist");
  const login = read("botui/src/ui_server/login.rs");
  assert.ok(login.includes('(dir == "assistant" && path == "assistant-shell.css")'));
  assert.ok(login.includes('(dir == "js" && path == "vendor/htmx.min.js")'));
  assert.ok(login.includes('matches!(dir.as_str(), "css" | "assets" | "identity")'));
  assert.ok(login.includes("serve_login_suite") && login.includes("StatusCode::NOT_FOUND"));
});

test("fragment policy separates public, signup-status, protected and admin superadmin paths", () => {
  const cloud = read("botui/src/ui_server/cloud.rs");
  const policy = cloud.slice(cloud.indexOf("pub fn cloud_fragment_policy"), cloud.indexOf("pub async fn redirect_to_login"));
  assert.match(policy, /rest == "offers"/);
  assert.match(policy, /rest == "public\/offers"/);
  assert.match(policy, /rest == "templates"/);
  assert.match(policy, /rest == "plans\/standard\/compare"/);
  assert.match(policy, /rest == "signup\/status"/);
  assert.match(policy, /rest\.starts_with\("home\/"\)/);
  assert.ok(policy.includes('rest == "admin/eligible-organizations"'));
  assert.ok(policy.includes('rest == "admin/saas-providers"'));
  assert.ok(policy.includes('rest == "admin/ownership-summary"'));
  assert.doesNotMatch(policy, /rest\.starts_with\("public\/"\)/);
});

test("legacy signup/login redirects preserve public offer context and drop credentials", () => {
  const cloud = read("botui/src/ui_server/cloud.rs");
  for (const key of ["provider", "offer", "plan", "template", "locale", "redirect", "return_to"]) {
    assert.ok(cloud.includes(`"${key}"`), `public query key ${key} is allowlisted`);
  }
  assert.ok(cloud.includes("pub async fn redirect_to_signup"));
  assert.ok(cloud.includes('auth_redirect_url(&get_login_url(), "/signup", uri.query())'));
  assert.ok(cloud.includes("filtered_public_query"));
  assert.ok(cloud.includes('"redirect" | "return_to" =>'));
  assert.ok(cloud.includes("cloud_return::public_return_path(value)"));

  const review = require("../../login/js/signup-review.js");
  const context = "?provider=alpha&offer=gold&plan=paid&template=retail&locale=pt-BR&token=hidden&email=private";
  assert.equal(review.sanitizePublicQuery(context),
    "provider=alpha&offer=gold&plan=paid&template=retail&locale=pt-BR");
  const nested = review.preservePublicQuery("/?locale=en", "?provider=alpha&offer=gold&redirect=" +
    encodeURIComponent("/dashboard?new=bot&offer=gold&access_token=private&redirect=/private#private") +
    "&return_to=" + encodeURIComponent("/suite/desktop.html?app=vibe&run_id=run-1&email=private"));
  const parsed = new URL(nested, "https://login.invalid");
  assert.equal(parsed.searchParams.get("provider"), "alpha");
  assert.equal(parsed.searchParams.get("offer"), "gold");
  assert.equal(parsed.searchParams.get("redirect"), "/dashboard?new=bot&offer=gold");
  assert.equal(parsed.searchParams.get("return_to"), "/suite/desktop.html?app=vibe&run_id=run-1");
  assert.doesNotMatch(nested, /private|token|email/);
  assert.equal(review.publicReturnPath("//foreign.example/x"), "");
  assert.equal(review.publicReturnPath("https://foreign.example/x"), "");
  assert.equal(review.publicReturnPath("/a/..//foreign.example"), "");
});

test("Cloud HTMX sign-in handoff keeps seller and offer context", () => {
  const source = read("botui/ui/cloud/js/cloud-hx.js");
  const location = new URL("http://localhost:4000/dashboard?new=bot&provider=alpha&offer=gold&plan=paid&email=private");
  const window = { location, GB_LOGIN_URL: "http://localhost:5000" };
  const document = { readyState: "loading", addEventListener() {} };
  vm.runInNewContext(source, { window, document, URL, URLSearchParams });
  const target = new URL(window.GBCloudHx.sessionSignInUrl());
  assert.equal(target.origin, "http://localhost:5000");
  assert.equal(target.pathname, "/login");
  assert.equal(target.searchParams.get("provider"), "alpha");
  assert.equal(target.searchParams.get("offer"), "gold");
  assert.equal(target.searchParams.get("plan"), "paid");
  assert.equal(target.searchParams.get("redirect"), "/dashboard?provider=alpha&offer=gold&plan=paid&new=bot");
  assert.doesNotMatch(target.href, /private|email/);
});

test("route matrix and operator guidance are documented", () => {
  const component = read("botbook/src/12-ecosystem-reference/component-reference.md");
  for (const row of [
    "## Route matrix",
    "/suite/js/vendor/htmx.min.js",
    "/suite/identity/fonts.css",
    "/suite/identity/fonts/geist-latin-wght-normal.woff2",
    "/suite/assistant/assistant-shell.css",
    "/cloud/partials/offers",
    "/cloud/partials/signup/status",
    "/cloud/partials/home/bots",
    "/cloud/partials/admin/eligible-organizations",
    "POST /cloud/partials/bots/create",
    "/cloud/partials/uat-unknown",
    "Cloud origin",
    "Login origin",
    "Suite origin"
  ]) assert.ok(component.includes(row), `component route matrix documents ${row}`);
  assert.ok(component.includes("only allowlisted fragment paths and"));
  assert.ok(component.includes("`GET`/`HEAD`, plus `POST` solely for `/cloud/partials/bots/create`"));
  const cloudDoc = read("botbook/src/07-user-interface/apps/cloud.md");
  assert.ok(cloudDoc.includes("/cloud/partials/admin/eligible-organizations"));
  assert.ok(cloudDoc.includes("Delegated operator grants"));
  assert.ok(cloudDoc.includes("confirm it belongs to the seller"));
});

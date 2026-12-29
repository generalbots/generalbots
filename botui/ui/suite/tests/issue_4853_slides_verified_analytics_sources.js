/*
 * #4853 — static source, locale, endpoint and documentation contracts for
 * verified Slides analytics.
 */
"use strict";

const path = require("path");
const support = require("./issue_4853_slides_verified_analytics_support.js");
const check = support.check;
const read = support.read;
const moduleSource = support.moduleSource;
const SUITE = support.SUITE;
const REPO = support.REPO;

async function sourceChecks() {
  const sharedLink = read(path.join(REPO, "botserver", "crates", "botslides", "src",
    "handlers", "shared_link.rs"));
  const sharedEvents = read(path.join(REPO, "botserver", "crates", "botslides", "src",
    "handlers", "shared_events.rs"));
  const accessRs = read(path.join(REPO, "botserver", "crates", "botslides", "src", "access.rs"));
  const configRs = read(path.join(REPO, "botserver", "crates", "botslides", "src", "analytics", "config.rs"));
  const storeRs = read(path.join(REPO, "botserver", "crates", "botslides", "src", "analytics", "store.rs"));
  const summaryRs = read(path.join(REPO, "botserver", "crates", "botslides", "src", "analytics", "summary.rs"));
  const countsRs = read(path.join(REPO, "botserver", "crates", "botslides", "src", "analytics", "counts.rs"));
  const codecRs = read(path.join(REPO, "botserver", "crates", "botslides", "src", "analytics", "codec.rs"));
  const wasmLib = read(path.join(REPO, "botserver", "crates", "botslides", "analytics-wasm", "src", "lib.rs"));
  const routesRs = read(path.join(REPO, "botserver", "crates", "botslides", "src", "routes.rs"));
  const publicRoutesRs = read(path.join(REPO, "botserver", "crates", "botsecurity-auth",
    "src", "auth_api", "public_routes.rs"));
  const csrfConfigRs = read(path.join(REPO, "botserver", "src", "main_module", "server",
    "run_axum_server_csrf_config.rs"));
  const activityRs = read(path.join(REPO, "botserver", "src", "main_module", "routes",
    "collab_routes", "engagement", "activity.rs"));
  const migration = read(path.join(REPO, "botserver", "migrations",
    "7.0.5-slides-analytics-events", "up.sql"));
  const loadAt = sharedLink.indexOf("load_presentation_from_drive(drive, &owner_id");
  const recordAt = sharedLink.indexOf("record_event(&mut conn");
  check(loadAt >= 0 && recordAt > loadAt, "shared-link records an open only after the deck load succeeds");
  const sharedProd = sharedLink.split("#[cfg(test)]")[0] + sharedEvents;
  check(sharedProd.indexOf("ConnectInfo") < 0 && sharedProd.indexOf("addr.ip()") < 0 &&
    sharedProd.indexOf("\"ip\"") < 0 && storeRs.indexOf("ip TEXT") < 0 &&
    migration.indexOf(" ip ") < 0 && migration.indexOf(" ip,") < 0,
    "share-link and analytics paths read/store/return no raw client IP");
  check(sharedLink.indexOf("measurement_config_for_state") >= 0 &&
    storeRs.indexOf("MeasurementDisabled") >= 0 &&
    sharedEvents.indexOf("SlideEnter") >= 0 && sharedEvents.indexOf("slide-enter") >= 0 &&
    sharedEvents.indexOf("valid_opaque_id") >= 0 &&
    configRs.indexOf("valid_opaque_id") >= 0 && configRs.indexOf("generate_session_id") >= 0,
    "disabled/expired links and bounded slide-enter events use opaque IDs");
  check(storeRs.indexOf("ON CONFLICT (resource_id, session_id, event_id) DO NOTHING") >= 0 &&
    storeRs.indexOf("RATE_LIMIT_SESSION_PER_MINUTE") >= 0 &&
    storeRs.indexOf("RATE_LIMIT_DECK_PER_MINUTE") >= 0 &&
    storeRs.indexOf("INTERVAL '1 day'") >= 0 && storeRs.indexOf("DELETE FROM slides_analytics_events") >= 0 &&
    migration.indexOf("CONSTRAINT slides_analytics_events_unique_event") >= 0 &&
    migration.indexOf("UNIQUE (resource_id, session_id, event_id)") >= 0 &&
    migration.indexOf("slides_measurement_settings") >= 0 &&
    migration.indexOf("slides_workspace_analytics") >= 0,
    "dedupe constraint, rate limits, retention and measurement policy schema ship");
  check(summaryRs.indexOf("summarize_slide_counts") >= 0 &&
    summaryRs.indexOf("aggregate_for_deck") >= 0 &&
    summaryRs.indexOf("COUNT(DISTINCT session_id)") >= 0 &&
    summaryRs.indexOf("ORDER BY slide_index") >= 0 &&
    summaryRs.indexOf("actor_id") < 0 && summaryRs.indexOf("payload") < 0 &&
    summaryRs.indexOf("\"ip\"") < 0, "server aggregation is ordered, session-based and aggregate-only");
  check(routesRs.indexOf("/api/slides/shared/:token/events") >= 0 &&
    routesRs.indexOf("/api/slides/shared/:token/slide-enter") >= 0 &&
    routesRs.indexOf("/api/slides/:id/measurement") >= 0 &&
    routesRs.indexOf("/api/slides/:id/analytics") >= 0,
    "event, measurement and aggregate endpoints are registered");
  check(publicRoutesRs.indexOf("routes.capability_write(Method::POST, \"/api/slides/shared/:token/events\")") >= 0 &&
    publicRoutesRs.indexOf("routes.capability_write(Method::POST, \"/api/slides/shared/:token/slide-enter\")") >= 0 &&
    csrfConfigRs.indexOf("\"/api/slides/shared/*\"") >= 0,
    "anonymous share-link event routes are capability writes with same-origin CSRF fencing");
  const activitySlides = activityRs.slice(activityRs.indexOf("if params.resource_type == \"slides\""),
    activityRs.indexOf("if !has_collab_access"));
  check(activitySlides.indexOf("slides_owner_only") >= 0 &&
    activitySlides.indexOf("aggregate_for_deck") >= 0 &&
    activitySlides.indexOf("is_admin") < 0 && activitySlides.indexOf("ActivityItem") < 0,
    "slides activity returns aggregate-only counts to the explicit owner without admin bypass");
  const accessProduction = accessRs.split("#[cfg(test)]")[0];
  check(accessProduction.indexOf("\"token\"") < 0 && accessProduction.indexOf("\"content\"") < 0 &&
    accessRs.indexOf("with_ip") < 0 && configRs.indexOf("workspace_enabled") >= 0 &&
    configRs.indexOf("deck_enabled") >= 0 &&
    configRs.indexOf("consent: \"explicit\"") >= 0,
    "measurement policy requires explicit deck/workspace consent and keeps secrets out");
  const forbiddenRust = /\.unwrap\(\)|\.expect\(|panic!|#\[allow/;
  const prodFiles = [
    [sharedLink.split("#[cfg(test)]")[0], "shared_link"],
    [sharedEvents.split("#[cfg(test)]")[0], "shared_events"],
    [accessProduction, "access"], [configRs.split("#[cfg(test)]")[0], "config"],
    [storeRs.split("#[cfg(test)]")[0], "store"], [summaryRs.split("#[cfg(test)]")[0], "summary"],
    [countsRs.split("#[cfg(test)]")[0], "counts"], [codecRs.split("#[cfg(test)]")[0], "codec"],
    [wasmLib.split("#[cfg(test)]")[0], "wasm lib"],
    [activityRs.split("#[cfg(test)]")[0], "activity"]
  ];
  check(prodFiles.every(function (entry) { return !forbiddenRust.test(entry[0]); }),
    "changed Rust production files contain no unwrap/expect/panic/#[allow]");
  const ratchetFiles = prodFiles.map(function (entry) { return entry[0]; }).concat([
    read(path.join(REPO, "botserver", "crates", "botslides", "src", "handlers", "analytics.rs"))
  ]);
  check(ratchetFiles.every(function (src) {
    return src.indexOf(".unwrap_or_default(") < 0 && !/\blet\s+_\s*=/.test(src);
  }), "new analytics Rust production code adds no discarded results or unwrap_or_default");

  const js66 = moduleSource("66_analytics_state.js");
  const js67 = moduleSource("67_analytics_compute.js");
  const js74 = moduleSource("74_analytics_init.js");
  const html = read(path.join(SUITE, "slides", "slides.html"));
  const sharedJs = read(path.join(SUITE, "slides", "slides-shared.js"));
  check(js66.indexOf("/api/activity?") >= 0 && js66.indexOf("resource_type=slides") >= 0 &&
    js66.indexOf("summarize_slide_counts") >= 0 &&
    js66.indexOf("slides-analytics-worker.js") >= 0 &&
    js66.indexOf("slides-analytics.wasm") >= 0,
    "analytics state targets scoped activity and names the shared worker/WASM summarizer");
  check(js67.indexOf("demo: true") >= 0 && js67.indexOf("source: \"local-demo\"") >= 0 &&
    js67.indexOf("verified: A.summarizeVerified(verified)") >= 0 &&
    js67.indexOf("summarize_slide_counts") >= 0 && js67.indexOf("sessions") >= 0 &&
    js67.indexOf("perSlide") >= 0,
    "compute exposes demo and verified tracks separately with sessions/per-slide totals");
  check(js74.indexOf("credentials: \"same-origin\"") >= 0 &&
    js74.indexOf("wrapVerifiedPanel(\"console\")") >= 0 &&
    js74.indexOf("wrapVerifiedPanel(\"report\")") >= 0 &&
    js74.indexOf("Worker") >= 0 && js74.indexOf("slides-analytics-verified-disabled") >= 0 &&
    js74.indexOf("slides-analytics-verified-sessions") >= 0,
    "init fetch uses cookie session, worker path, disabled state and wraps both panels");
  check(html.indexOf("slides-analytics-rules.js") >= 0 &&
    html.indexOf("slides-analytics-client.js") >= 0 &&
    html.indexOf("slides-analytics-rules.js") < html.indexOf("66_analytics_state.js") &&
    html.indexOf("slides-analytics-client.js") < html.indexOf("74_analytics_init.js"),
    "slides shell loads analytics rules/client before analytics modules");
  check(sharedJs.indexOf("X-Slides-Session") >= 0 &&
    sharedJs.indexOf("slide-enter") >= 0 && sharedJs.indexOf("credentials: \"same-origin\"") >= 0 &&
    sharedJs.indexOf("GBSharedLink.watch") >= 0,
    "shared viewer sends bounded slide-enter events with opaque session and keeps revocation");

  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const keys = [
    "slides-analytics-verified-title", "slides-analytics-verified-note",
    "slides-analytics-verified-loading", "slides-analytics-verified-views",
    "slides-analytics-verified-first", "slides-analytics-verified-last",
    "slides-analytics-verified-none", "slides-analytics-verified-empty",
    "slides-analytics-verified-partial", "slides-analytics-verified-restricted",
    "slides-analytics-verified-signin", "slides-analytics-verified-no-deck",
    "slides-analytics-verified-unavailable", "slides-analytics-verified-retry",
    "slides-analytics-verified-disabled", "slides-analytics-verified-sessions",
    "slides-analytics-verified-slide-entries", "slides-analytics-verified-per-slide"
  ];
  let localeOk = true;
  locales.forEach(function (locale) {
    const ftl = read(path.join(REPO, "botlib", "locales", locale, "slides-analytics.ftl"));
    keys.forEach(function (key) {
      const count = ftl.split("\n").filter(function (line) { return line.indexOf(key + " =") === 0; }).length;
      if (count !== 1) { localeOk = false; console.error("locale " + locale + " key " + key + " count " + count); }
    });
  });
  check(localeOk, "all ten slides-analytics locale catalogs contain each verified key once");

  const docs = read(path.join(REPO, "botbook", "src", "07-user-interface", "apps", "slides.md"));
  check(docs.indexOf("Verified share-link views") >= 0 &&
    docs.indexOf("/api/activity?resource_type=slides") >= 0 &&
    docs.indexOf("never mix with browser demo events") >= 0 &&
    docs.indexOf("summarize_slide_counts") >= 0 && docs.indexOf("512 bytes") >= 0 &&
    docs.indexOf("POST /api/slides/:deckId/measurement") >= 0 &&
    docs.indexOf("slide-enter") >= 0,
    "slides documentation describes separate verified counts, enablement, dedupe and worker cutoff");
}

module.exports = { sourceChecks: sourceChecks };

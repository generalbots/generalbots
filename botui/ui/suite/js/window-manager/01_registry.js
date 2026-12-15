(function (window) {
  "use strict";
  if (typeof window.WindowManager !== "undefined" || window.__GBWindowManager) return;
  var WM = (window.__GBWindowManager = {});
const APPS_REGISTRY = [
  { id: "settings", title: "Settings", category: "system", color: "#64748b", hxGet: "/suite/settings/index.html" },
  { id: "about", title: "About", category: "system", color: "#64748b", hxGet: "/suite/about/about.html" },
  { id: "vibe", title: "Vibe", category: "ai", color: "#84d669", hxGet: "/suite/partials/vibe.html" },
  { id: "xrm", title: "XRM", category: "business", color: "#3b82f6", hxGet: "/suite/xrm/xrm.html" },
  { id: "campaigns", title: "Campaigns", category: "business", color: "#f59e0b", hxGet: "/suite/campaigns/campaigns.html" },
  // #3436 — this is the admin event stream (dead letters, replay, publish),
  // not a calendar. Only an administrator launcher lists it.
  { id: "events", title: "Event stream (Admin)", category: "system", color: "#0ea5e9", hxGet: "/suite/events/events.html", admin: true },
  { id: "approvals", title: "Approvals", category: "office", color: "#f59e0b", hxGet: "/suite/approvals/approvals.html" },
  { id: "analytics", title: "Analytics", category: "business", color: "#0ea5e9", hxGet: "/suite/analytics/analytics.html" },
  { id: "attendant", title: "Attendant", category: "business", color: "#22c55e", hxGet: "/suite/attendant/index.html" },
  { id: "lists", title: "Lists", category: "business", color: "#8b5cf6", hxGet: "/suite/lists/lists.html" },
  { id: "tasks", title: "Tasks", category: "office", color: "#22c55e", hxGet: "/suite/tasks/tasks.html", launcher_default: true },
  { id: "automations", title: "Automations", category: "system", color: "#8b5cf6", hxGet: "/suite/automations/automations.html" },
  { id: "chat", title: "Chat", category: "ai", color: "#84d669", hxGet: "/suite/partials/chat.html?v=89" },
  { id: "terminal", title: "Terminal", category: "dev", color: "#64748b", hxGet: "/suite/partials/terminal.html" },
  // #3378 — contextual file viewer only; never a launcher, search or pin.
  { id: "preview", title: "Preview", category: "tools", color: "#0ea5e9", hxGet: "/suite/partials/preview.html", width: 780, height: 640, internal: true },
  { id: "memory", title: "Memory", category: "ai", color: "#8b5cf6", hxGet: "/suite/memory/memory.html" },
  { id: "drive", title: "Explorer", category: "system", color: "#f59e0b", hxGet: "/suite/drive/drive.html" },
  { id: "editor", title: "Editor", category: "dev", color: "#3b82f6", hxGet: "/suite/editor.html" },
  { id: "designer", title: "Designer", category: "office", color: "#ec4899", hxGet: "/suite/designer.html" },
  { id: "browser", title: "Browser", category: "system", color: "#3b82f6", hxGet: "/suite/browser/browser.html?v=2" },
  { id: "canvas", title: "Canvas", category: "office", color: "#0ea5e9", hxGet: "/suite/canvas/canvas.html" },
  { id: "database", title: "Database", category: "dev", color: "#f59e0b", hxGet: "/suite/database/database.html" },
  { id: "desktop", title: "Desktop", category: "system", color: "#06b6d4", hxGet: "/suite/desktop/vdi.html" },
  { id: "player", title: "Player", category: "system", color: "#8b5cf6", hxGet: "/suite/player/player.html" },
  { id: "mail", title: "Mail", category: "office", color: "#3b82f6", hxGet: "/suite/mail/mail.html" },
  { id: "meet", title: "Meet", category: "office", color: "#ef4444", hxGet: "/suite/meet/meet.html" },
  { id: "docs", title: "Docs", category: "office", color: "#3b82f6", hxGet: "/suite/docs/docs.html" },
  { id: "slides", title: "Slides", category: "office", color: "#f97316", hxGet: "/suite/slides/slides.html" },
  { id: "paper", title: "Paper", category: "office", color: "#6366f1", hxGet: "/suite/paper/paper.html" },
  { id: "plan", title: "Plan", category: "office", color: "#f59e0b", hxGet: "/suite/plan/plan.html" },
  { id: "goals", title: "Goals", category: "office", color: "#22c55e", hxGet: "/suite/goals/goals.html" },
  { id: "project", title: "Projects", category: "office", color: "#0ea5e9", hxGet: "/suite/project/project.html" },
  { id: "calendar", title: "Calendar", category: "office", color: "#ec4899", hxGet: "/suite/calendar/calendar.html" },
  { id: "billing", title: "Billing", category: "business", color: "#22c55e", hxGet: "/suite/billing/billing.html" },
  { id: "products", title: "Products", category: "business", color: "#84d669", hxGet: "/suite/products/products.html" },
  { id: "research", title: "Research", category: "ai", color: "#8b5cf6", hxGet: "/suite/research/research.html" },
  { id: "people", title: "People", category: "business", color: "#3b82f6", hxGet: "/suite/people/people.html" },
  { id: "tickets", title: "Tickets", category: "business", color: "#ef4444", hxGet: "/suite/tickets/tickets.html" },
  { id: "social", title: "Social", category: "business", color: "#ec4899", hxGet: "/suite/social/social.html" },

  { id: "tax", title: "Tax", category: "business", color: "#f59e0b", hxGet: "/suite/tax/tax.html" },
  { id: "video", title: "Video AI", category: "ai", color: "#ef4444", hxGet: "/suite/video/video.html" },
  { id: "jukebox", title: "JukeBox", category: "ai", color: "#f59e0b", hxGet: "/suite/jukebox/jukebox.html" },
  { id: "vision", title: "Vision", category: "ai", color: "#06b6d4", hxGet: "/suite/vision/vision.html" },
  { id: "fraud", title: "Anti-Fraud", category: "business", color: "#ef4444", hxGet: "/suite/fraud/fraud.html" },
  { id: "integrations", title: "Integrations", category: "dev", color: "#8b5cf6", hxGet: "/suite/integrations/integrations.html" },
  { id: "vault", title: "Vault", category: "business", color: "#14b8a6", hxGet: "/suite/vault/vault.html" },
  // #3383 — installing a plugin changes what this server executes, so the
  // manager is an administrator console, not an everyday launcher tile.
  { id: "plugins", title: "Plugins", category: "dev", color: "#8b5cf6", hxGet: "/suite/plugins/plugins.html", admin: true },
  { id: "hr", title: "HR", category: "business", color: "#ec4899", hxGet: "/suite/hr/hr.html" },
  { id: "banking", title: "Banking", category: "business", color: "#22c55e", hxGet: "/suite/banking/banking.html" },
  { id: "pos", title: "POS", category: "business", color: "#f59e0b", hxGet: "/suite/pos/pos.html" },
  { id: "retail", title: "Retail", category: "business", color: "#ec4899", hxGet: "/suite/retail/retail.html" },
  { id: "handoff", title: "Handoff", category: "business", color: "#06b6d4", hxGet: "/suite/handoff/handoff.html" },
  { id: "kyc", title: "KYC", category: "business", color: "#64748b", hxGet: "/suite/kyc/kyc.html" },
  // #3424 — one Clock app and widget; `clock-widget` is only an alias.
  { id: "clock", title: "Clock", category: "office", color: "#06b6d4", hxGet: "/suite/clock/clock.html" },
  { id: "timeclock", title: "Time Clock", category: "office", color: "#f59e0b", hxGet: "/suite/timeclock/timeclock.html" },
  { id: "o365", title: "o365", category: "office", color: "#3b82f6", hxGet: "/suite/o365/o365.html" },
  { id: "learn", title: "Learn", category: "ai", color: "#84d669", hxGet: "/suite/learn/learn-app.html" },
  // #3377 — Minutes opens from Meet's meeting details and from its deep link;
  // it is no longer a standalone launcher tile.
  { id: "minutes", title: "Minutes", category: "office", color: "#8b5cf6", hxGet: "/suite/minutes/minutes.html", internal: true },
  { id: "sheet", title: "Sheets", category: "office", color: "#0f9d58", hxGet: "/suite/sheet/sheet.html" },
  { id: "calculator", title: "Calculator", category: "system", color: "#0ea5e9", hxGet: "/suite/calculator/calculator.html" },
  { id: "notepad", title: "Notepad", category: "office", color: "#f59e0b", hxGet: "/suite/notepad/notepad.html" },
  { id: "store", title: "App Store", category: "system", color: "#3b82f6", hxGet: "/suite/store/store.html" },

  { id: "notes", title: "Sticky Notes", category: "office", color: "#f59e0b", hxGet: "/suite/notes/notes.html" },
  { id: "translation", title: "Translation", category: "office", color: "#0ea5e9", hxGet: "/suite/translation/translation.html" },
  { id: "migration", title: "Migration", category: "system", color: "#64748b", hxGet: "/suite/migration/migration.html" },
  { id: "photos", title: "Photos", category: "system", color: "#ec4899", hxGet: "/suite/photos/photos.html" },
  { id: "timer", title: "Timer", category: "office", color: "#06b6d4", hxGet: "/suite/timer/timer.html" },
  { id: "weather", title: "Weather", category: "system", color: "#0ea5e9", hxGet: "/suite/weather/weather.html" },
  { id: "recycle", title: "Recycle Bin", category: "system", color: "#64748b", hxGet: "/suite/recycle/recycle.html" },
  { id: "workspace", title: "Workspaces", category: "system", color: "#64748b", hxGet: "/suite/workspace/workspace.html" },
  { id: "monitoring", title: "Monitoring", category: "system", color: "#ef4444", hxGet: "/suite/monitoring/monitoring.html" },
];
// Registry ids removed from the product keep working as aliases (#3377,
// #3378, #3424, #3430, #3432). `APP_ALIASES` maps an old id to the surface
// that replaced it; `REMOVED_APPS` lists ids with no replacement, so a deep
// link explains the removal instead of opening a broken window.
var APP_ALIASES = {
  clockapp: "clock",
  "clock-widget": "clock",
  // #3327 — the pre-#3329 CRM id (stored launcher ids and `app://crm` links).
  crm: "xrm",
  sales: "xrm",
  admin: "settings",
  // #3376 — Message Templates live in Campaigns now. Both legacy spellings
  // resolve to that tab, including the `/templates-app` route from old links.
  templates: "campaigns",
  "templates-app": "campaigns",
};
var APP_ALIAS_PARAMS = {
  crm: { view: "pipeline" },
  sales: { view: "quotes" },
  admin: { view: "admin" },
  templates: { tab: "templates" },
  "templates-app": { tab: "templates" },
};
// Old launcher/id → the surface that now owns it (pin migration).
var PIN_ALIASES = {
  "clock-widget": "clock",
  crm: "xrm",
  minutes: "meet",
  templates: "campaigns",
};
var REMOVED_APPS = {
  // #3555/#3542 — a removed app offers its authorized destination next to the
  // dismissible explanation. Concierge's destination is the reviewed goal
  // handoff in Chat, never the retired planner endpoint.
  concierge: { key: "app-removed-concierge", fallback: "Concierge was removed. Ask the assistant in Chat to plan a goal.", destination: { app: "chat", params: {}, titleKey: "app-chat-name", handoff: "goal", actionKey: "chat-plan-goal-open" } },
  compliance: { key: "app-removed-compliance", fallback: "Compliance was removed. Audit data is still available to the server features that use it.", destination: { app: "settings", params: { view: "admin" }, titleKey: "app-settings-name" } },
};

var PREVIEW_KEY = "gb-preview-mode";
var PREVIEW_ALL_KEY = "gb-preview-all";
function readPreviewAllFlag() {
  var fromUrl = false;
  try {
    fromUrl = new URLSearchParams(window.location.search).get("preview") === "all";
  } catch (e) {
    fromUrl = /[?&]preview=all(?:[&#]|$)/.test(window.location.search || "");
  }
  var fromSession = false;
  try { fromSession = sessionStorage.getItem(PREVIEW_ALL_KEY) === "1"; } catch (e) {   }
  return fromUrl || fromSession;
}
var GBPreviewMode = {
  isOn: function () {
    try {
      return localStorage.getItem(PREVIEW_KEY) === "1";
    } catch (e) {
      return false;
    }
  },
  set: function (on) {
    try {
      localStorage.setItem(PREVIEW_KEY, on ? "1" : "0");
    } catch (e) {
    }
    if (!on) {
      WM.previewAll = false;
      try { sessionStorage.removeItem(PREVIEW_ALL_KEY); } catch (e) {   }
    }
    refreshAppsCatalog();
    window.dispatchEvent(new CustomEvent("gb-preview-changed", { detail: { preview: !!on } }));
  },
};
WM.previewAll = readPreviewAllFlag();
if (WM.previewAll) {
  try { sessionStorage.setItem(PREVIEW_ALL_KEY, "1"); } catch (e) {   }
  try { localStorage.setItem(PREVIEW_KEY, "1"); } catch (e) {   }
}
var embeddedApps = APPS_REGISTRY.slice();
var AUTH_GATED_IDS = ["drive", "terminal", "editor", "browser", "integrations", "admin", "migration"];
var anonymousGate = true;
var catalogApps = null;
var catalogLoaded = false;
var productPreviewIds = {};
var productTerminalAvailable = null;
var productAppIds = {};
var CORE_APP_IDS = ["about", "auth", "settings"];
function isCoreAppId(id) {
  return CORE_APP_IDS.indexOf(id) !== -1;
}
/* #3669 — one transport answer for the window manager. The lookup lives in
 * js/app-transport.js (loaded before this file); the window manager never
 * guesses from injected markup whether an app owns its own transport. */
function appTransportOf(appId) {
  if (window.GBAppTransport && typeof window.GBAppTransport.of === "function") {
    return window.GBAppTransport.of(appId);
  }
  return "unknown";
}
function appTransportReason(appId) {
  if (window.GBAppTransport && typeof window.GBAppTransport.reason === "function") {
    return window.GBAppTransport.reason(appId);
  }
  return "Transport registry unavailable.";
}
function isPreviewId(id) {
  if (isCoreAppId(id)) return false;
  if (catalogApps) {
    for (var i = 0; i < catalogApps.length; i++) {
      if (catalogApps[i].id !== id) continue;
      if (catalogApps[i].launcher_visibility === "always") return false;
      if (catalogApps[i].launcher_visibility === "preview") return true;
      // #3377/#3378/#3436 — internal and admin entries are never Preview-mode
      // discoveries, whatever the compatibility list says.
      if (catalogApps[i].launcher_visibility === "internal" ||
          catalogApps[i].launcher_visibility === "admin") return false;
      if (catalogApps[i].preview) return true;
    }
  }
  if (productPreviewIds[id] && !isInternalAppId(id)) return true;
  return false;
}
function embeddedEntry(id) {
  for (var i = 0; i < embeddedApps.length; i++) {
    if (embeddedApps[i].id === id) return embeddedApps[i];
  }
  return null;
}
function isInternalAppId(id) {
  var entry = embeddedEntry(id);
  if (entry && entry.internal === true) return true;
  if (catalogApps) {
    for (var i = 0; i < catalogApps.length; i++) {
      if (catalogApps[i].id === id && catalogApps[i].launcher_visibility === "internal") return true;
    }
  }
  return false;
}
function isAdminAppId(id) {
  var entry = embeddedEntry(id);
  if (entry && entry.admin === true) return true;
  if (catalogApps) {
    for (var i = 0; i < catalogApps.length; i++) {
      if (catalogApps[i].id === id && catalogApps[i].launcher_visibility === "admin") return true;
    }
  }
  return false;
}
/** The server resolves the role for the current bot's organization. */
function canSeeAdminApps() {
  var session = window.__GB_SESSION__;
  if (window.GBSession) {
    return !!(session && session.is_authenticated === true && session.role === "admin");
  }
  return !!(window.GBAuth && typeof window.GBAuth.isAdmin === "function" && window.GBAuth.isAdmin());
}

function appAccessReason(id) {
  var canonical = APP_ALIASES[id] || id;
  if (isAdminAppId(canonical) && !canSeeAdminApps()) return "admin";
  var localOwner = window.productConfig && window.productConfig.no_security === true;
  var signedIn = window.GBSession && typeof window.GBSession.isAuthenticated === "function"
    ? window.GBSession.isAuthenticated() : !anonymousGate;
  if (!localOwner && !signedIn && AUTH_GATED_IDS.indexOf(canonical) !== -1) return "login";
  return "";
}

function revalidateAppAccess() {
  refreshAppsCatalog();
  var wm = window.WindowManager;
  if (!wm || !Array.isArray(wm.openWindows) || typeof wm._closeNow !== "function") return;
  var revoked = false;
  wm.openWindows.slice().forEach(function (record) {
    var denied = !!appAccessReason(record.appId || record.id);
    if (denied === (record.accessPlaceholder === true)) return;
    if (denied) revoked = true;
    var host = document.getElementById("window-" + record.id);
    if (host) {
      host.inert = true;
      host.hidden = true;
    }
    wm._closeNow(record.id, { force: true, immediate: true });
  });
  if (revoked && window.GBToasts && typeof window.GBToasts.show === "function") {
    var t = window.gbT || function (_, fallback) { return fallback; };
    window.GBToasts.show(t("error-permission-denied", "Permission denied"), "", "info");
  }
}
function toRegistryApp(a) {
  if (a.hxGet !== undefined) return a;
  return {
    id: a.id,
    title: a.title,
    category: a.category,
    color: a.color,
    hxGet: a.url,
    description: a.description,
    launcher_default: a.launcher_default !== false,
    enabled: a.enabled !== false,
    hidden: a.hidden === true,
    internal: a.launcher_visibility === "internal",
    admin: a.launcher_visibility === "admin",
    deep_link_params: a.deep_link_params || null,
    launcher_visibility: a.launcher_visibility || null,
  };
}
function rebuildAppsRegistry() {
  var previewOn = GBPreviewMode.isOn();
  var previewAll = WM.previewAll === true;
  var base = catalogApps && catalogApps.length ? catalogApps : embeddedApps;
  var merged = [];
  var known = {};
  base.forEach(function (a) {
    if (a.compiled === false) return;
    if (!previewAll && a.hidden === true) return;
    if (!previewAll && typeof window.isAppHidden === "function" && window.isAppHidden(a.id)) return;
    var preview = !!a.preview || isPreviewId(a.id);
    var core = isCoreAppId(a.id);
    if (preview && !previewOn && !core && !previewAll) return;
    if (!preview && a.hxGet === undefined && a.enabled === false && !previewAll) return;
    var app = toRegistryApp(a);
    if (previewAll) app.hidden = false;
    app.preview = preview;
    merged.push(app);
    known[app.id] = true;
  });
  embeddedApps.forEach(function (a) {
    if (known[a.id]) return;
    if (!previewAll && typeof window.isAppHidden === "function" && window.isAppHidden(a.id)) return;
    if (catalogLoaded && catalogApps) {
      for (var c = 0; c < catalogApps.length; c++) {
        if (catalogApps[c].id === a.id && catalogApps[c].compiled === false) return;
      }
    }
    var productKnown = !!(window.productConfig && (window.productConfig.apps || window.productConfig.preview_apps));
    if (!previewAll && catalogLoaded && !isCoreAppId(a.id) && String(a.id).indexOf("vibe") !== 0 &&
        !(productKnown ? (productAppIds[a.id] === true || !!productPreviewIds[a.id]) : true)) return;
    var preview = isPreviewId(a.id);
    if (preview && !previewOn && !previewAll) return;
    a.preview = preview;
    merged.push(a);
    known[a.id] = true;
  });
  if (productTerminalAvailable === false) {
    merged = merged.filter(function (app) { return app.id !== "terminal"; });
  }
  merged = merged.filter(function (app) {
    return app.admin !== true || canSeeAdminApps();
  });
  var noSecurityBuild = !!(window.productConfig && window.productConfig.no_security === true);
  var authenticated = false;
  try {
    authenticated = !!(
      window.GBSession && typeof window.GBSession.isAuthenticated === "function"
        ? window.GBSession.isAuthenticated()
        : window.GBSecurity && GBSecurity.isAuthenticated && GBSecurity.isAuthenticated()
    );
  } catch (e) { window.gbLogError ? gbLogError(e, "rebuildAppsRegistry") : console.error("rebuildAppsRegistry", e); }
  if (!authenticated && !noSecurityBuild && !window.GBSession) {
    try {
      if (window.__BOT_IS_PUBLIC__ !== true) {
        var sess = gbStoreGet("gb_chat_default", null);
        if (!sess) {
          try { sess = JSON.parse(sessionStorage.getItem("gb_chat_default") || "null"); } catch (e2) { sess = null; }
        }
        if (sess && (sess.user_id || sess.userId)) authenticated = true;
      }
    } catch (e) { window.gbLogError ? gbLogError(e, "rebuildAppsRegistry") : console.error("rebuildAppsRegistry", e); }
  }
  anonymousGate = !authenticated && !noSecurityBuild;
  if (anonymousGate) merged = merged.filter(function (app) { return AUTH_GATED_IDS.indexOf(app.id) === -1; });
  if (!previewOn) {
    merged = merged.filter(function (app) {
      if (typeof window.isPreviewId === "function" && window.isPreviewId(app.id)) return false;
      return isCoreAppId(app.id) ||
        app.internal === true ||
        app.admin === true ||
        productAppIds[app.id] === true ||
        app.enabled === true;
    });
  }
  window.APPS_REGISTRY = merged;
  if (catalogLoaded) window.__gbAppsCatalogLoaded = true;
  window.dispatchEvent(
    new CustomEvent("gb-apps-catalog-loaded", {
      detail: { apps: merged, preview: previewOn },
    })
  );
}
function refreshAppsCatalog() {
  rebuildAppsRegistry();
}
(function loadProductPreviewList() {
  fetch("/api/product")
    .then(function (r) { return r.ok ? r.json() : null; })
    .then(function (data) {
      if (!data) return;
      if (Array.isArray(data.preview_apps)) {
        productPreviewIds = {};
        data.preview_apps.forEach(function (id) {
          productPreviewIds[String(id)] = true;
        });
      }
      if (Array.isArray(data.apps)) {
        productAppIds = {};
        data.apps.forEach(function (id) {
          productAppIds[String(id)] = true;
        });
      }
      if (typeof data.terminal_available === "boolean") {
        productTerminalAvailable = data.terminal_available;
      }
      rebuildAppsRegistry();
    })
    .catch(function () {   });
})();
(function loadAppsCatalog() {
  fetch("/api/apps/catalog")
    .then(function (r) { if (!r.ok) throw new Error("catalog unavailable"); return r.json(); })
    .then(function (data) {
      if (!data || !Array.isArray(data.apps) || !data.apps.length) return;
      catalogApps = data.apps;
      catalogLoaded = true;
      rebuildAppsRegistry();
    })
    .catch(function () {   });
})();
const CATEGORY_LABELS = {
  ai: "AI & Assistants",
  business: "Business",
  office: "Office & Productivity",
  dev: "Development",
  system: "System & Tools",
};
  // #3741 — split eligibility is measured against each app's compact minimum,
  // not guessed from the viewport breakpoint alone. The fallback covers every
  // app that has no explicit compact footprint yet.
  WM.LAYOUT_LIMITS = {
    divider: 8,
    minPaneWidth: 300,
    minPaneHeight: 360,
    appMinimums: {
      chat: { width: 320, height: 380 },
      docs: { width: 360, height: 380 },
      mail: { width: 360, height: 380 },
      xrm: { width: 360, height: 380 },
      drive: { width: 360, height: 360 },
      sheet: { width: 420, height: 360 },
      settings: { width: 480, height: 420 },
      admin: { width: 480, height: 420 },
    },
  };
  WM.APPS_REGISTRY = APPS_REGISTRY;
  WM.CATEGORY_LABELS = CATEGORY_LABELS;
  WM.GBPreviewMode = GBPreviewMode;
  WM.refreshAppsCatalog = refreshAppsCatalog;
  WM.isCoreAppId = isCoreAppId;
  WM.isPreviewId = isPreviewId;
  WM.isAuthWithheldApp = function (id) { return appAccessReason(id) === "login"; };
  WM.appAccessReason = appAccessReason;
  // #3377/#3378/#3424/#3430/#3432/#3436 — shared launcher contracts.
  WM.APP_ALIASES = APP_ALIASES;
  WM.APP_ALIAS_PARAMS = APP_ALIAS_PARAMS;
  WM.PIN_ALIASES = PIN_ALIASES;
  WM.REMOVED_APPS = REMOVED_APPS;
  WM.canSeeAdminApps = canSeeAdminApps;
  WM.isInternalAppId = isInternalAppId;
  WM.isAdminAppId = isAdminAppId;
  // #3669 — shared transport contract for window creation and app actions.
  WM.appTransportOf = appTransportOf;
  WM.appTransportReason = appTransportReason;
  window.addEventListener("gb:session:ready", revalidateAppAccess);
  window.addEventListener("gb:session:cleared", revalidateAppAccess);
  document.addEventListener("visibilitychange", function () {
    var session = window.GBSession;
    if (!document.hidden && session && session.isAuthenticated() && typeof session.probe === "function") {
      session.probe(null, true);
    }
  });
})(window);

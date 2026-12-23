/* Settings → Sample (#4244).
 *
 * Ten industry templates, ten independent app groups, preview before Apply
 * and a server-owned selection per workspace. Selecting, searching and
 * previewing writes nothing; the only write is PUT /api/settings/sample with
 * the last confirmed revision. Confirmed changes are broadcast to open apps
 * with only {revision, affectedApps}.
 */
"use strict";
(function (window, document) {
  var API = "/api/settings/sample";
  var BROADCAST_CHANNEL = "gb-sample-selection";
  var REFRESH_STORAGE_KEY = "gb-sample-refresh";
  var SUPPORTED_LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  var TEMPLATE_IDS = [
    "finance", "legal-services", "agribusiness", "media-marketing", "telecom",
    "engineering-manufacturing", "logistics", "healthcare", "education", "retail"
  ];
  var GROUP_IDS = ["collaboration", "work", "xrm", "billing", "store", "support", "utilities", "creative", "development", "operations"];

  var GROUPS = [
    { id: "collaboration", nameKey: "sample-group-collaboration-name", fallback: "Collaboration", apps: ["drive", "docs", "sheet", "slides", "mail", "calendar", "chat", "meet", "minutes", "paper", "workspace", "translation", "o365"] },
    { id: "work", nameKey: "sample-group-work-name", fallback: "Work", apps: ["approvals", "tasks", "plan", "goals", "timeclock", "learn", "lists", "hr", "project"] },
    { id: "billing", nameKey: "sample-group-billing-name", fallback: "Billing", apps: ["billing", "banking", "tax", "kyc", "fraud"] },
    { id: "xrm", nameKey: "sample-group-xrm-name", fallback: "XRM & People", apps: ["people", "xrm", "campaigns", "social"] },
    { id: "store", nameKey: "sample-group-store-name", fallback: "Store", apps: ["store", "products", "pos", "retail"] },
    { id: "support", nameKey: "sample-group-support-name", fallback: "Support", apps: ["tickets", "attendant", "handoff"] },
    { id: "utilities", nameKey: "sample-group-utilities-name", fallback: "Timer & Notepad", apps: ["timer", "notepad", "notes", "clock", "calculator", "weather", "preview", "photos", "recycle", "player", "browser"] },
    { id: "creative", nameKey: "sample-group-creative-name", fallback: "Creative", apps: ["video", "jukebox", "canvas", "vision", "designer"] },
    { id: "development", nameKey: "sample-group-development-name", fallback: "Development", apps: ["vibe", "research", "memory", "editor", "database", "integrations", "plugins", "terminal", "automations"] },
    { id: "operations", nameKey: "sample-group-operations-name", fallback: "Operations", apps: ["events", "analytics", "monitoring", "about", "settings", "desktop", "vault", "migration"] }
  ];

  var TEMPLATES = [
    { id: "finance", nameKey: "sample-template-finance-name", fallback: "Finance", taskKey: "sample-template-finance-task", taskFallback: "Open a monthly statement folder, review a balance summary and locate the draft fee invoice for the same period.", groups: ["collaboration", "work", "billing", "xrm"] },
    { id: "legal-services", nameKey: "sample-template-legal-services-name", fallback: "Legal & Professional Services", taskKey: "sample-template-legal-services-task", taskFallback: "Follow a matter from client intake to a review appointment and inspect a draft agreement and reimbursement request.", groups: ["collaboration", "work", "xrm", "billing", "support"] },
    { id: "agribusiness", nameKey: "sample-template-agribusiness-name", fallback: "Agribusiness", taskKey: "sample-template-agribusiness-task", taskFallback: "Open a field log and weather summary, find a herd care date and review a feed supplier's stock list.", groups: ["collaboration", "work", "store", "utilities"] },
    { id: "media-marketing", nameKey: "sample-template-media-marketing-name", fallback: "Media & Marketing", taskKey: "sample-template-media-marketing-task", taskFallback: "Find an advertiser brief, an editorial deadline, a plan change request and a draft renewal invoice.", groups: ["collaboration", "work", "creative", "xrm"] },
    { id: "telecom", nameKey: "sample-template-telecom-name", fallback: "Telecom & Call Centers", taskKey: "sample-template-telecom-task", taskFallback: "Compare service plans, inspect an example bill and trace a device replacement ticket to its subscriber.", groups: ["collaboration", "work", "xrm", "support", "store", "billing"] },
    { id: "engineering-manufacturing", nameKey: "sample-template-engineering-manufacturing-name", fallback: "Engineering & Manufacturing", taskKey: "sample-template-engineering-manufacturing-task", taskFallback: "Compare a project budget with a progress sheet, open an alert and inspect a scheduled maintenance visit.", groups: ["collaboration", "work", "store", "support", "operations"] },
    { id: "logistics", nameKey: "sample-template-logistics-name", fallback: "Logistics", taskKey: "sample-template-logistics-task", taskFallback: "Follow a parcel from the pickup calendar to a route manifest, tracking update and delivery exception.", groups: ["collaboration", "work", "support", "xrm", "utilities"] },
    { id: "healthcare", nameKey: "sample-template-healthcare-name", fallback: "Healthcare", taskKey: "sample-template-healthcare-task", taskFallback: "Open a fictional clinic schedule, a blank intake guide, a team handoff and a report request.", groups: ["collaboration", "work", "support", "utilities"] },
    { id: "education", nameKey: "sample-template-education-name", fallback: "Education", taskKey: "sample-template-education-task", taskFallback: "Open class folders, inspect a lesson plan and attendance summary, find the review event and open a draft tuition invoice.", groups: ["collaboration", "work", "billing", "utilities"] },
    { id: "retail", nameKey: "sample-template-retail-name", fallback: "Retail", taskKey: "sample-template-retail-task", taskFallback: "Browse a product with an accessory, compare stock and price, open a simulated sale and return, then follow the delivery ticket.", groups: ["collaboration", "work", "store", "xrm", "billing", "support"] }
  ];

  var APP_KEYS = {
    drive: ["sample-app-drive", "Drive"],
    calendar: ["sample-app-calendar", "Calendar"],
    billing: ["sample-app-billing", "Billing"],
    xrm: ["sample-app-xrm", "XRM"],
    people: ["sample-app-people", "People"],
    store: ["sample-app-store", "Store"],
    products: ["sample-app-products", "Products"],
    pos: ["sample-app-pos", "POS"],
    timer: ["sample-app-timer", "Timer"],
    notepad: ["sample-app-notepad", "Notepad"],
    tickets: ["sample-app-tickets", "Tickets"]
  };

  var TEXT = {
    "sample-title": "Sample templates",
    "sample-subtitle": "Explore a believable business scenario across apps, then return to your real workspace in one click.",
    "sample-current-language": "Current language: {language}",
    "sample-personal-workspace": "Personal to this workspace",
    "sample-badge": "Sample",
    "sample-search-label": "Search templates",
    "sample-search-placeholder": "Search industries, folders or tasks",
    "sample-template-section": "Choose an industry",
    "sample-template-hint": "Selecting, searching and previewing writes nothing. Default is off.",
    "sample-filter-none": "No templates match your search.",
    "sample-preview-title": "Preview",
    "sample-apply": "Apply",
    "sample-applying": "Applying…",
    "sample-cancel": "Cancel",
    "sample-retry": "Retry",
    "sample-groups-section": "App groups",
    "sample-groups-hint": "Choose which parts of the scenario are visible. Groups are independent.",
    "sample-all-data": "All sample data",
    "sample-all-data-desc": "Turn every available group on or off. The last template stays selected when everything is off.",
    "sample-select-all": "Select all",
    "sample-clear-all": "Clear all",
    "sample-affected-apps": "Apps that will change",
    "sample-active-title": "Active samples",
    "sample-use-current-language": "Use current language",
    "sample-none": "No sample data is active.",
    "sample-close": "Close",
    "sample-loading": "Loading sample templates…",
    "sample-load-failed": "Could not load your sample selection.",
    "sample-preview-loading": "Building preview…",
    "sample-preview-failed": "Could not build the preview.",
    "sample-save-failed": "The sample selection could not be saved. Your previous state is unchanged.",
    "sample-conflict": "Your sample selection changed in another tab or window. The newer state was loaded; review it and try again.",
    "sample-rate-limited": "Too many requests. Wait a moment and try again.",
    "sample-applied": "Sample selection applied.",
    "sample-cancelled": "Preview closed. Your current selection is unchanged.",
    "sample-unavailable": "Unavailable: {reason}",
    "sample-reason-unavailable": "The app is not available in this workspace.",
    "sample-reason-no-access": "You do not have access to this app.",
    "sample-reason-feature-off": "This app is turned off in this edition.",
    "sample-open-in": "Open in {app}",
    "sample-open-drive": "Open in Drive",
    "sample-open-calendar": "Open in Calendar",
    "sample-task-try": "Try this",
    "sample-detail-title": "Sample detail",
    "sample-workspace-note": "Examples are private to you in this workspace and never appear in real totals, exports or reports.",
    "sample-locale-saved": "Saved language: {language}",
    "sample-language-changed": "The page and preview now use {language}.",
    "sample-rate-wait": "Wait a moment before trying again.",
    "sample-conflict-refetch": "Loading the newer selection…",
    "sample-choose-template-command": "Choose from template",
    "sample-open-detail": "Open details",
    "sample-selected": "Selected",
    "sample-no-groups": "Choose at least one available app group to apply.",
    "sample-unsaved-preview": "Preview only — nothing is saved until you press Apply.",
    "sample-loaded": "Sample selection loaded."
  };

  var FIXTURES_EN = {
    "finance:collaboration": "Monthly statements|Bank reconciliations|Close the books|Fee review|Statement-2026-01.pdf|Reconciliation.csv",
    "finance:billing": "Draft fee invoice|Monthly account fee|Statement service|Draft invoice DRAFT-INV-1042",
    "finance:xrm": "Account holder|Finance reviewer|Northwind Ledger Cooperative|Primary contact|Finance reviewer",
    "finance:store": "Ledger kit|Statement binder|Ledger kit standard|Statement binder refill|Simulated sale|Simulated return",
    "finance:utilities": "Monthly close routine|Reconcile statements checklist|Confirm opening balances|Review draft fees",
    "finance:support": "Statement question|Fee invoice review|Open|Pending review|Internal history: checked statement period.",
    "legal-services:collaboration": "Client matters|Agreements|Client intake review|Closing checklist|Draft agreement.pdf|Matter intake.md",
    "legal-services:billing": "Draft reimbursement invoice|Filing fee|Courier fee|Draft invoice DRAFT-INV-2041",
    "legal-services:xrm": "Client contact|Review counsel|Harbor Legal Collective|Primary contact|Review counsel",
    "legal-services:store": "Matter folder kit|Archive box|Matter folder kit|Archive box refill|Simulated sale|Simulated return",
    "legal-services:utilities": "Matter review routine|Intake checklist|Verify conflicts|Prepare review notes",
    "legal-services:support": "Agreement signature request|Reimbursement request|Open|Waiting on signature|Internal history: draft sent for review.",
    "agribusiness:collaboration": "Field logs|Supplier stock lists|Herd care visit|Seed delivery|Field-log.csv|Stock-list.xlsx",
    "agribusiness:billing": "Draft feed invoice|Feed supply|Delivery fee|Draft invoice DRAFT-INV-3041",
    "agribusiness:xrm": "Farm manager|Feed supplier|Green Valley Farm Cooperative|Primary contact|Supplier contact",
    "agribusiness:store": "Feed supplement|Field notebook|Feed supplement bag|Field notebook refill|Simulated sale|Simulated return",
    "agribusiness:utilities": "Morning field routine|Herd care checklist|Check water supply|Log pasture notes",
    "agribusiness:support": "Weather summary request|Feed stock query|Open|Resolved|Internal history: forecast checked with supplier.",
    "media-marketing:collaboration": "Advertiser briefs|Editorial calendars|Editorial deadline|Campaign review|Advertiser-brief.docx|Editorial-calendar.csv",
    "media-marketing:billing": "Draft renewal invoice|Renewal package|Creative review|Draft invoice DRAFT-INV-4041",
    "media-marketing:xrm": "Advertiser contact|Editorial lead|Bright Wave Media Group|Primary contact|Editorial lead",
    "media-marketing:store": "Campaign starter kit|Presentation cards|Campaign starter kit|Presentation card pack|Simulated sale|Simulated return",
    "media-marketing:utilities": "Publishing routine|Campaign launch checklist|Approve brief|Schedule review",
    "media-marketing:support": "Plan change request|Draft renewal question|Open|Pending approval|Internal history: subscriber plan change recorded.",
    "telecom:collaboration": "Service plans|Device tickets|Plan comparison review|Replacement follow-up|Plan-comparison.csv|Device-ticket.md",
    "telecom:billing": "Example service bill|Line access|Data plan|Draft invoice DRAFT-INV-5041",
    "telecom:xrm": "Subscriber contact|Support agent|Metro Line Telecom|Primary contact|Support agent",
    "telecom:store": "Phone plan kit|Device cover|Phone plan starter|Device cover pack|Simulated sale|Simulated return",
    "telecom:utilities": "Shift handoff routine|Ticket triage checklist|Review open tickets|Confirm replacement date",
    "telecom:support": "Device replacement ticket|Plan inquiry|Open|In progress|Internal history: replacement assigned to support.",
    "engineering-manufacturing:collaboration": "Project budgets|Progress sheets|Maintenance visit|Equipment review|Project-budget.xlsx|Progress-report.csv",
    "engineering-manufacturing:billing": "Draft equipment invoice|Machine service|Inspection fee|Draft invoice DRAFT-INV-6041",
    "engineering-manufacturing:xrm": "Project engineer|Maintenance lead|Ironworks Manufacturing|Primary contact|Maintenance lead",
    "engineering-manufacturing:store": "Safety kit|Spare part set|Safety kit standard|Spare part set|Simulated sale|Simulated return",
    "engineering-manufacturing:utilities": "Maintenance routine|Inspection checklist|Check equipment alert|Review spare parts",
    "engineering-manufacturing:support": "Equipment alert|Maintenance scheduling|Open|Scheduled|Internal history: visit scheduled with maintenance lead.",
    "logistics:collaboration": "Pickup calendars|Route manifests|Parcel pickup|Delivery exception review|Route-manifest.csv|Pickup-calendar.csv",
    "logistics:billing": "Draft freight invoice|Route fee|Handling fee|Draft invoice DRAFT-INV-7041",
    "logistics:xrm": "Dispatcher contact|Carrier contact|Harbor Route Logistics|Primary contact|Carrier contact",
    "logistics:store": "Parcel supply kit|Route scanner cover|Parcel supply kit|Scanner cover pack|Simulated sale|Simulated return",
    "logistics:utilities": "Dispatch routine|Route close checklist|Confirm pickup window|Review delivery exceptions",
    "logistics:support": "Delivery exception|Tracking update request|Open|Assigned to dispatcher|Internal history: parcel exception traced to route.",
    "healthcare:collaboration": "Clinic schedule|Team handoff notes|Team handoff|Report review|Intake-guide.md|Handoff-notes.md",
    "healthcare:billing": "Draft clinic invoice|Clinic service|Administrative fee|Draft invoice DRAFT-INV-8041",
    "healthcare:xrm": "Clinic coordinator|Team lead|Cedar Clinic Cooperative|Primary contact|Team lead",
    "healthcare:store": "Clinic welcome kit|Intake folder|Welcome kit standard|Intake folder refill|Simulated sale|Simulated return",
    "healthcare:utilities": "Clinic opening routine|Team handoff checklist|Review intake guide|Confirm report request",
    "healthcare:support": "Report request|Handoff question|Open|In review|Internal history: nonclinical example reviewed by coordinator.",
    "education:collaboration": "Turmas|Materiais de aula|Revisão da turma|Planejamento semanal|Plano de aula.pdf|Frequência.csv",
    "education:billing": "Draft tuition invoice|Tuition plan|Learning materials|Draft invoice DRAFT-INV-9041",
    "education:xrm": "Course coordinator|Teacher contact|Harbor Education Cooperative|Primary contact|Teacher contact",
    "education:store": "Classroom kit|Lesson cards|Classroom kit standard|Lesson card pack|Simulated sale|Simulated return",
    "education:utilities": "Class preparation routine|Lesson review checklist|Prepare lesson plan|Check attendance summary",
    "education:support": "Lesson plan question|Attendance summary request|Open|Resolved|Internal history: reviewed with course coordinator.",
    "retail:collaboration": "Product briefs|Delivery tickets|Product review|Stock count|Product-brief.pdf|Delivery-ticket.md",
    "retail:billing": "Draft sale invoice|Simulated sale|Accessory item|Draft invoice DRAFT-INV-10041",
    "retail:xrm": "Store contact|Supplier contact|Main Street Retail Cooperative|Primary contact|Supplier contact",
    "retail:store": "Everyday backpack|Rain cover accessory|Stock: 24 units|Price: $29.00|Simulated sale $29.00|Simulated return $9.00",
    "retail:utilities": "Opening routine|Closing checklist|Restock shelves|Check display notes",
    "retail:support": "Delivery ticket|Return instructions|Open|Resolved|Internal history: simulated return instructions provided."
  };

  var state = {
    templates: TEMPLATES,
    groups: GROUPS,
    confirmed: { template: null, groups: [], revision: 0, locale: null },
    draft: null,
    preview: null,
    active: [],
    availability: { groups: {}, apps: {} },
    lastTemplate: null,
    locale: null,
    loading: false,
    previewLoading: false,
    saving: false,
    error: null,
    retry: null,
    retryAfter: 0,
    search: "",
    detail: null,
    knownRevision: -1
  };

  var previewSeq = 0;
  var loadSeq = 0;
  var previewAbort = null;
  var loadAbort = null;
  var bound = false;
  var channel = null;
  var storageHandler = null;
  var subscribers = [];

  function fillParams(text, params) {
    var out = String(text == null ? "" : text);
    Object.keys(params || {}).forEach(function (name) {
      out = out.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return out;
  }

  function gbT(key, fallback, params) {
    var text;
    if (typeof window.gbT === "function") {
      try { text = window.gbT(key, fallback, params); } catch (_) { text = null; }
    }
    if (text == null || text === key) text = fallback == null ? (TEXT[key] || key) : fallback;
    return fillParams(text, params);
  }

  function t(key, params, fallback) {
    return gbT(key, fallback == null ? TEXT[key] : fallback, params);
  }

  function normalizeLocale(value) {
    var raw = String(value || "");
    if (!raw) return "en";
    for (var i = 0; i < SUPPORTED_LOCALES.length; i++) {
      if (SUPPORTED_LOCALES[i].toLowerCase() === raw.toLowerCase()) return SUPPORTED_LOCALES[i];
    }
    var short = raw.split("-")[0].toLowerCase();
    for (var j = 0; j < SUPPORTED_LOCALES.length; j++) {
      if (SUPPORTED_LOCALES[j].split("-")[0].toLowerCase() === short) return SUPPORTED_LOCALES[j];
    }
    return "en";
  }

  function currentLocale() {
    var locale = "";
    try {
      if (window.i18n && typeof window.i18n.getLocale === "function") locale = window.i18n.getLocale();
    } catch (_) {}
    if (!locale) {
      try { locale = window.localStorage && window.localStorage.getItem("gb-locale"); } catch (_) {}
    }
    if (!locale) {
      try { locale = window.navigator && window.navigator.language; } catch (_) {}
    }
    return normalizeLocale(locale || "en");
  }

  function localeLabel(locale) {
    var labels = {
      en: "English", it: "Italiano", ru: "Русский", "pt-BR": "Português (Brasil)",
      es: "Español", fr: "Français", de: "Deutsch", ja: "日本語", ko: "한국어", "zh-CN": "中文"
    };
    return labels[locale] || locale;
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[ch];
    });
  }

  function byId(id) { return document.getElementById(id); }

  function templateById(id) {
    for (var i = 0; i < TEMPLATES.length; i++) if (TEMPLATES[i].id === id) return TEMPLATES[i];
    return null;
  }

  function groupById(id) {
    for (var i = 0; i < GROUPS.length; i++) if (GROUPS[i].id === id) return GROUPS[i];
    return null;
  }

  function groupAvailable(id) {
    var meta = state.availability && state.availability.groups ? state.availability.groups[id] : null;
    if (!meta) return true;
    if (meta === false) return false;
    if (typeof meta === "object" && meta.available === false) return false;
    return true;
  }

  function groupReason(id) {
    var meta = state.availability && state.availability.groups ? state.availability.groups[id] : null;
    if (!meta || typeof meta !== "object") return t("sample-reason-unavailable", null, "The app is not available in this workspace.");
    var reason = meta.reason || meta.reason_code || meta.message || "";
    if (reason && /^(sample-reason-|settings-)/.test(reason)) return t(reason, null, reason);
    if (reason) {
      var key = "sample-reason-" + String(reason).replace(/[^a-z0-9]+/gi, "-").toLowerCase();
      return t(key, null, String(reason));
    }
    return t("sample-reason-unavailable", null, "The app is not available in this workspace.");
  }

  function parseAppAvailability(entry) {
    if (!entry) return;
    if (typeof entry === "string") {
      state.availability.apps[entry] = { available: true, reason: "" };
      return;
    }
    var id = entry.id || entry.app || entry.app_id;
    if (!id) return;
    if (typeof entry === "boolean") {
      state.availability.apps[id] = { available: entry, reason: "" };
      return;
    }
    state.availability.apps[id] = {
      available: entry.available !== false && entry.enabled !== false,
      reason: entry.reason || entry.reason_code || entry.message || ""
    };
  }

  function appAvailable(id) {
    var meta = state.availability && state.availability.apps ? state.availability.apps[id] : null;
    if (meta === false) return false;
    if (meta && typeof meta === "object" && meta.available === false) return false;
    return true;
  }

  function appName(id) {
    var pair = APP_KEYS[id];
    if (!pair) return String(id || "");
    return t(pair[0], null, pair[1]);
  }

  function normalizeGroups(list) {
    var seen = [];
    (Array.isArray(list) ? list : []).forEach(function (id) {
      if (GROUP_IDS.indexOf(id) !== -1 && groupAvailable(id) && seen.indexOf(id) === -1) seen.push(id);
    });
    return GROUP_IDS.filter(function (id) { return seen.indexOf(id) !== -1; });
  }

  function groupKey(templateId, groupId) { return "sample-fixture-" + templateId + "-" + groupId; }

  function fixtureText(templateId, groupId) {
    var fallback = FIXTURES_EN[templateId + ":" + groupId] || "";
    return gbT(groupKey(templateId, groupId), fallback);
  }

  function fixtureItems(templateId, groupId) {
    return String(fixtureText(templateId, groupId) || "").split("|").map(function (s) { return s.trim(); }).filter(Boolean);
  }

  function localPreview(templateId, groups, locale) {
    var template = templateById(templateId);
    if (!template) return null;
    var activeGroups = normalizeGroups(groups);
    var examples = activeGroups.map(function (groupId) {
      var g = groupById(groupId);
      var items = fixtureItems(templateId, groupId);
      return {
        group: groupId,
        key: groupKey(templateId, groupId),
        title: g ? gbT(g.nameKey, g.fallback) : groupId,
        items: items,
        counts: { items: items.length },
        apps: (g ? g.apps : []).map(function (app) {
          return { id: app, name: appName(app), available: appAvailable(app), reason: appAvailable(app) ? "" : groupReason(groupId) };
        }),
        description: g ? gbT(g.nameKey, g.fallback) : groupId
      };
    });
    return {
      template: templateId,
      templateName: gbT(template.nameKey, template.fallback),
      task: gbT(template.taskKey, template.taskFallback),
      groups: activeGroups,
      locale: locale || state.locale || currentLocale(),
      examples: examples
    };
  }

  function selectedTemplateId() {
    if (state.draft && state.draft.template) return state.draft.template;
    if (state.confirmed.template) return state.confirmed.template;
    if (state.lastTemplate) return state.lastTemplate;
    return null;
  }

  function selectedGroups() {
    if (state.draft) return normalizeGroups(state.draft.groups);
    return normalizeGroups(state.confirmed.groups);
  }

  function availableGroupIds() {
    return GROUP_IDS.filter(groupAvailable);
  }

  function affectedAppsFor(oldTemplate, oldGroups, newTemplate, newGroups, forceAll) {
    var set = [];
    function add(apps) {
      (apps || []).forEach(function (app) { if (set.indexOf(app) === -1) set.push(app); });
    }
    if (forceAll || oldTemplate !== newTemplate) {
      oldGroups.concat(newGroups).forEach(function (id) {
        var g = groupById(id); if (g) add(g.apps);
      });
      return set;
    }
    oldGroups.forEach(function (id) {
      if (newGroups.indexOf(id) === -1) { var g = groupById(id); if (g) add(g.apps); }
    });
    newGroups.forEach(function (id) {
      if (oldGroups.indexOf(id) === -1) { var g = groupById(id); if (g) add(g.apps); }
    });
    return set;
  }

  function notifyOpenApps(revision, affectedApps, force) {
    var rev = Number(revision);
    var apps = (Array.isArray(affectedApps) ? affectedApps : []).filter(function (v, i, a) {
      return typeof v === "string" && v && a.indexOf(v) === i;
    });
    var payload = { revision: isFinite(rev) ? rev : 0, affectedApps: apps };
    if (payload.revision <= state.knownRevision) return payload;
    state.knownRevision = Math.max(state.knownRevision, payload.revision);
    try {
      if (!channel && typeof window.BroadcastChannel === "function") {
        channel = new window.BroadcastChannel(BROADCAST_CHANNEL);
      }
      if (channel) channel.postMessage({ revision: payload.revision, affectedApps: payload.affectedApps });
    } catch (_) {}
    try {
      if (window.localStorage) window.localStorage.setItem(REFRESH_STORAGE_KEY, JSON.stringify(payload));
    } catch (_) {}
    try {
      window.dispatchEvent(new CustomEvent("gb:sample-changed", { detail: payload }));
      window.dispatchEvent(new CustomEvent("gb-sample-refresh", { detail: payload }));
    } catch (_) {}
    deliverSubscribers(payload);
    return payload;
  }

  function deliverSubscribers(payload) {
    subscribers.slice().forEach(function (entry) {
      if (!entry || typeof entry.handler !== "function") return;
      if (payload.revision <= entry.lastRevision) return;
      entry.lastRevision = payload.revision;
      try { entry.handler({ revision: payload.revision, affectedApps: payload.affectedApps.slice() }); } catch (_) {}
    });
  }

  function subscribe(handler) {
    if (typeof handler !== "function") return { unsubscribe: function () {} };
    var entry = { handler: handler, lastRevision: -1 };
    subscribers.push(entry);
    return {
      unsubscribe: function () {
        var index = subscribers.indexOf(entry);
        if (index !== -1) subscribers.splice(index, 1);
      },
      stamp: function () { return entry.lastRevision; }
    };
  }

  function clearSampleCaches() {
    try {
      if (window.sessionStorage) {
        Object.keys(window.sessionStorage).forEach(function (key) {
          if (/^gb[-.]sample/i.test(key)) window.sessionStorage.removeItem(key);
        });
      }
    } catch (_) {}
    state.preview = null;
    state.active = [];
    state.detail = null;
    state.draft = null;
    state.knownRevision = -1;
    state.confirmed = { template: null, groups: [], revision: 0, locale: null };
    subscribers.forEach(function (entry) { entry.lastRevision = -1; });
    if (bound) render();
  }

  function reconcile() {
    if (!state.confirmed.revision && !state.confirmed.template && !state.confirmed.groups.length) return Promise.resolve(state.confirmed);
    return request("GET", API).then(function (result) {
      if (result.ok && result.body) {
        var body = result.body;
        var incoming = Number(body.revision == null ? 0 : body.revision);
        if (incoming > Number(state.confirmed.revision || 0)) {
          applyServerState(body);
          notifyOpenApps(incoming, affectedAppsFor(state.confirmed.template, state.confirmed.groups, state.confirmed.template, state.confirmed.groups, true), true);
        }
      }
      return state.confirmed;
    }).catch(function () { return state.confirmed; });
  }

  function authHeaders() {
    var headers = { "Accept": "application/json" };
    try {
      var token = "";
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") token = window.GBSecurity.getToken() || "";
      else if (window.GBSession && typeof window.GBSession.token === "function") token = window.GBSession.token() || "";
      if (token) headers.Authorization = "Bearer " + token;
      if (window.GBSecurity && typeof window.GBSecurity.csrfToken === "function") {
        var csrf = window.GBSecurity.csrfToken();
        if (csrf) headers["X-CSRF-Token"] = csrf;
      }
    } catch (_) {}
    return headers;
  }

  function request(method, url, body, controller) {
    var locale = currentLocale();
    var options = {
      method: method,
      credentials: "same-origin",
      cache: "no-store",
      headers: Object.assign(authHeaders(), { "X-Locale": locale })
    };
    if (body !== undefined) {
      options.headers["Content-Type"] = "application/json";
      options.body = JSON.stringify(body);
    }
    if (!controller && typeof window.AbortController === "function") controller = new window.AbortController();
    if (controller) options.signal = controller.signal;
    var requestPromise = typeof window.fetch === "function" ? window.fetch(url, options) : Promise.reject(new Error("fetch unavailable"));
    return Promise.resolve(requestPromise).then(function (response) {
      return response.text().then(function (text) {
        var data = {};
        if (text) {
          try { data = JSON.parse(text); } catch (_) { data = { detail: text }; }
        }
        return {
          ok: !!response.ok,
          status: Number(response.status || 0),
          body: data || {},
          retryAfter: response.headers && typeof response.headers.get === "function" ? response.headers.get("Retry-After") : null,
          controller: controller
        };
      });
    });
  }

  function retryAfterMs(value) {
    if (!value) return 0;
    var seconds = Number(value);
    if (isFinite(seconds) && seconds > 0) return seconds * 1000;
    var at = Date.parse(value);
    return isFinite(at) ? Math.max(0, at - Date.now()) : 0;
  }

  function setStatus(message) {
    var node = byId("sample-status");
    if (node) node.textContent = message || "";
  }

  function showError(message, retry) {
    state.error = message || null;
    state.retry = retry || null;
    var box = byId("sample-error");
    if (box) {
      box.textContent = message || "";
      box.hidden = !message;
    }
    var retryBtn = byId("sample-retry-btn");
    if (retryBtn) retryBtn.hidden = !state.retry;
    var globalRetry = byId("sample-global-retry");
    if (globalRetry) globalRetry.hidden = !state.retry;
    if (message) setStatus("");
  }

  function clearError() {
    state.error = null;
    state.retry = null;
    var box = byId("sample-error");
    if (box) { box.textContent = ""; box.hidden = true; }
    var retryBtn = byId("sample-retry-btn");
    if (retryBtn) retryBtn.hidden = true;
    var globalRetry = byId("sample-global-retry");
    if (globalRetry) globalRetry.hidden = true;
  }

  function applyServerState(body) {
    var rootState = body.state && typeof body.state === "object" ? body.state : body;
    var selection = body.selection || body.current || rootState || {};
    var rawGroups = body.groups != null ? body.groups
      : (body.enabled_groups != null ? body.enabled_groups
        : (rootState.groups != null ? rootState.groups : selection.groups));
    var bodyGroupsAreMeta = Array.isArray(rawGroups) && rawGroups.some(function (entry) {
      return entry && typeof entry === "object" && entry.id;
    });
    if (bodyGroupsAreMeta) {
      state.availability.groups = {};
      rawGroups.forEach(function (entry) {
        if (!entry || !entry.id) return;
        state.availability.groups[entry.id] = {
          available: entry.available !== false && entry.enabled !== false,
          reason: entry.reason || entry.reason_code || ""
        };
        if (Array.isArray(entry.apps)) entry.apps.forEach(parseAppAvailability);
      });
      rawGroups = body.enabled_groups != null ? body.enabled_groups
        : (rootState.enabled_groups != null ? rootState.enabled_groups
          : (selection.groups != null ? selection.groups : []));
    } else if (Array.isArray(rawGroups)) {
      /* groups are selection ids; optional group availability comes below */
    }
    var template = body.template != null ? body.template
      : (rootState.template != null ? rootState.template
        : (selection.template != null ? selection.template : null));
    var groups = rawGroups;
    var revision = body.revision != null ? body.revision
      : (rootState.revision != null ? rootState.revision
        : (selection.revision != null ? selection.revision : 0));
    var locale = body.locale || rootState.locale || selection.locale || null;
    var lastTemplate = body.last_template || rootState.last_template ||
      selection.last_template || template || state.lastTemplate;
    state.confirmed = {
      template: template || null,
      groups: Array.isArray(groups) ? groups.filter(function (id) { return typeof id === "string"; }).slice() : [],
      revision: Number(revision) || 0,
      locale: locale || null
    };
    state.lastTemplate = lastTemplate || null;
    if (template) state.lastTemplate = template;
    var gmeta = body.group_availability || body.groups_meta || body.availability || null;
    if (!bodyGroupsAreMeta && Array.isArray(gmeta)) {
      gmeta.forEach(function (entry) {
        if (!entry || !entry.id) return;
        state.availability.groups[entry.id] = {
          available: entry.available !== false && entry.enabled !== false,
          reason: entry.reason || entry.reason_code || ""
        };
        if (Array.isArray(entry.apps)) entry.apps.forEach(parseAppAvailability);
      });
    } else if (!bodyGroupsAreMeta && gmeta && typeof gmeta === "object") {
      Object.keys(gmeta).forEach(function (id) {
        var value = gmeta[id];
        if (typeof value === "boolean") state.availability.groups[id] = { available: value, reason: "" };
        else if (value && typeof value === "object") {
          state.availability.groups[id] = value;
          if (Array.isArray(value.apps)) value.apps.forEach(parseAppAvailability);
        }
      });
    }
    if (body.apps && typeof body.apps === "object" && !Array.isArray(body.apps)) {
      Object.keys(body.apps).forEach(function (id) {
        var value = body.apps[id];
        if (typeof value === "boolean") state.availability.apps[id] = { available: value, reason: "" };
        else if (value && typeof value === "object") state.availability.apps[id] = value;
      });
    }
    if (body.app_availability && typeof body.app_availability === "object") {
      Object.keys(body.app_availability).forEach(function (id) {
        var value = body.app_availability[id];
        if (typeof value === "boolean") state.availability.apps[id] = { available: value, reason: "" };
        else if (value && typeof value === "object") state.availability.apps[id] = value;
      });
    }
    if (body.templates && Array.isArray(body.templates)) {
      body.templates.forEach(function (entry) {
        if (!entry || !entry.id) return;
        var local = templateById(entry.id);
        if (local) {
          if (entry.name) local.serverName = entry.name;
          if (entry.task) local.serverTask = entry.task;
        }
      });
    }
    if (Array.isArray(body.items)) state.active = body.items;
    else if (Array.isArray(body.examples)) state.active = body.examples;
    else if (Array.isArray(body.active)) state.active = body.active;
    else state.active = [];
    state.knownRevision = Math.max(state.knownRevision, state.confirmed.revision);
  }

  function load() {
    var seq = ++loadSeq;
    if (loadAbort) { try { loadAbort.abort(); } catch (_) {} }
    loadAbort = typeof window.AbortController === "function" ? new window.AbortController() : null;
    state.loading = true;
    render();
    var retry = { kind: "load", method: "GET", path: API };
    return request("GET", API, undefined, loadAbort).then(function (result) {
      if (seq !== loadSeq) return state.confirmed;
      state.loading = false;
      if (!result.ok) {
        if (result.status === 401) {
          clearError();
          setStatus(t("sample-session-expired", null, "Your session expired. Sign in again to continue."));
          return state.confirmed;
        }
        showError(result.status >= 500
          ? t("sample-load-failed") : t("sample-request-failed", null, "Could not load your sample selection."), retry);
        render();
        return state.confirmed;
      }
      clearError();
      applyServerState(result.body || {});
      if (state.confirmed.template) {
        state.draft = null;
        state.preview = isPreviewResponse(result.body) ? result.body : localPreview(state.confirmed.template, state.confirmed.groups, state.confirmed.locale || currentLocale());
      }
      setStatus(t("sample-loaded"));
      render();
      return state.confirmed;
    }).catch(function () {
      if (seq !== loadSeq) return state.confirmed;
      state.loading = false;
      showError(t("sample-load-failed"), retry);
      render();
      return state.confirmed;
    });
  }

  function isPreviewResponse(body) {
    return !!(body && (Array.isArray(body.examples) || Array.isArray(body.items) || body.preview));
  }

  function normalizePreviewResponse(body, templateId, groups, locale) {
    var base = localPreview(templateId, groups, locale) || {
      template: templateId, templateName: templateId, task: "", groups: groups, locale: locale, examples: []
    };
    if (!body || typeof body !== "object") return base;
    var source = body.preview && typeof body.preview === "object" ? body.preview : body;
    var template = templateById(templateId);
    var examples = Array.isArray(source.examples) ? source.examples : (Array.isArray(source.items) ? source.items : null);
    if (examples) {
      base.examples = examples.map(function (entry, index) {
        var groupId = entry.group || entry.group_id || groups[index] || "";
        var g = groupById(groupId);
        var items = Array.isArray(entry.items) ? entry.items : (Array.isArray(entry.records) ? entry.records : []);
        var facing = items.map(function (item) {
          if (typeof item === "string") return item;
          return item && (item.name || item.title || item.label || item.id) || "";
        }).filter(Boolean);
        return {
          group: groupId,
          key: entry.key || groupKey(templateId, groupId),
          title: entry.title || entry.name || (g ? gbT(g.nameKey, g.fallback) : groupId),
          items: facing.length ? facing : fixtureItems(templateId, groupId),
          counts: entry.counts || { items: facing.length || fixtureItems(templateId, groupId).length },
          apps: Array.isArray(entry.apps) ? entry.apps.map(function (app) {
            var appId = typeof app === "string" ? app : app.id;
            return {
              id: appId,
              name: typeof app === "object" && app.name ? app.name : appName(appId),
              available: typeof app === "object" ? app.available !== false : appAvailable(appId),
              reason: typeof app === "object" && app.reason ? app.reason : ""
            };
          }) : (g ? g.apps.map(function (app) { return { id: app, name: appName(app), available: appAvailable(app), reason: "" }; }) : []),
          description: entry.description || ""
        };
      });
    }
    if (source.template_name || source.name) base.templateName = source.template_name || source.name;
    if (source.task || source.learning_task) base.task = source.task || source.learning_task;
    if (source.locale) base.locale = source.locale;
    if (!base.templateName && template) base.templateName = gbT(template.nameKey, template.fallback);
    return base;
  }

  function refreshPreview() {
    if (!state.draft || !state.draft.template) return Promise.resolve(null);
    var templateId = state.draft.template;
    var groups = normalizeGroups(state.draft.groups);
    var locale = currentLocale();
    var seq = ++previewSeq;
    if (previewAbort) { try { previewAbort.abort(); } catch (_) {} }
    previewAbort = typeof window.AbortController === "function" ? new window.AbortController() : null;
    state.previewLoading = true;
    state.preview = localPreview(templateId, groups, locale);
    render();
    var url = API + "/preview?template=" + encodeURIComponent(templateId) + "&groups=" +
      groups.map(function (id) { return encodeURIComponent(id); }).join(",");
    return request("GET", url, undefined, previewAbort).then(function (result) {
      if (seq !== previewSeq) return null;
      state.previewLoading = false;
      if (!result.ok) {
        showError(t("sample-preview-failed"), { kind: "preview", method: "GET", path: url });
        render();
        return null;
      }
      clearError();
      state.preview = normalizePreviewResponse(result.body, templateId, groups, result.body && result.body.locale ? result.body.locale : locale);
      render();
      return state.preview;
    }).catch(function () {
      if (seq !== previewSeq) return null;
      state.previewLoading = false;
      showError(t("sample-preview-failed"), { kind: "preview", method: "GET", path: url });
      render();
      return null;
    });
  }

  function selectTemplate(templateId) {
    var template = templateById(templateId);
    if (!template) return;
    state.draft = {
      template: templateId,
      groups: normalizeGroups(template.groups),
      locale: currentLocale()
    };
    state.detail = null;
    clearError();
    setStatus(t("sample-unsaved-preview"));
    refreshPreview();
  }

  function cancelPreview() {
    previewSeq++;
    if (previewAbort) { try { previewAbort.abort(); } catch (_) {} previewAbort = null; }
    state.draft = null;
    state.preview = null;
    state.previewLoading = false;
    clearError();
    setStatus(t("sample-cancelled"));
    render();
  }

  function saveSelection(templateId, groups, options) {
    options = options || {};
    if (!templateId) return Promise.resolve(false);
    var desiredGroups = normalizeGroups(groups);
    var desiredTemplate = templateId;
    var locale = currentLocale();
    if (!options.force && !options.languageOnly &&
        state.confirmed.template === desiredTemplate &&
        state.confirmed.revision != null &&
        String(state.confirmed.groups.slice().sort().join(",")) === String(desiredGroups.slice().sort().join(",")) &&
        (!state.confirmed.locale || state.confirmed.locale === locale)) {
      state.draft = null;
      state.preview = null;
      clearError();
      setStatus(t("sample-applied"));
      render();
      return Promise.resolve(true);
    }
    if (state.saving) return state.savingPromise || Promise.resolve(false);
    state.retryAfter = 0;
    var oldConfirmed = {
      template: state.confirmed.template,
      groups: state.confirmed.groups.slice(),
      revision: state.confirmed.revision,
      locale: state.confirmed.locale
    };
    var body = {
      template: desiredTemplate,
      groups: desiredGroups,
      expected_revision: Number(state.confirmed.revision || 0)
    };
    state.saving = true;
    render();
    var promise = request("PUT", API, body).then(function (result) {
      state.saving = false;
      state.savingPromise = null;
      if (!result.ok) {
        if (result.status === 401) {
          state.draft = null;
          showError(t("sample-session-expired", null, "Your session expired. Sign in again to continue."), null);
          render();
          return false;
        }
        if (result.status === 409) {
          var desired = { template: desiredTemplate, groups: desiredGroups, locale: locale };
          return load().then(function () {
            state.draft = null;
            state.preview = null;
            showError(t("sample-conflict"), { kind: "save", template: desired.template, groups: desired.groups });
            render();
            return false;
          });
        }
        if (result.status === 429) {
          var wait = retryAfterMs(result.retryAfter);
          state.retryAfter = Date.now() + wait;
          showError(t("sample-rate-limited"), { kind: "save", template: desiredTemplate, groups: desiredGroups, waitUntil: state.retryAfter, body: body });
          render();
          return false;
        }
        state.confirmed = oldConfirmed;
        var known = result.status >= 400 && result.status < 500;
        showError(t("sample-save-failed"), known
          ? { kind: "save", template: desiredTemplate, groups: desiredGroups }
          : { kind: "refetch", method: "GET", path: API });
        if (options.optimisticToggle || !options.fromDraft) state.draft = null;
        render();
        return false;
      }
      var response = result.body || {};
      var confirmedBody = response.state && typeof response.state === "object" ? response.state : response;
      var confirmedTemplate = confirmedBody.template != null ? confirmedBody.template : desiredTemplate;
      var confirmedGroups = Array.isArray(confirmedBody.groups) ? confirmedBody.groups : desiredGroups;
      var revision = confirmedBody.revision != null ? Number(confirmedBody.revision) : (Number(oldConfirmed.revision || 0) + 1);
      var confirmedLocale = confirmedBody.locale || locale;
      var templateChanged = oldConfirmed.template !== confirmedTemplate;
      var localeChanged = !!oldConfirmed.locale && oldConfirmed.locale !== confirmedLocale;
      var returnedAffected = Array.isArray(response.affected_apps) ? response.affected_apps
        : (Array.isArray(response.affectedApps) ? response.affectedApps : null);
      var affectedApps = returnedAffected
        ? returnedAffected
        : affectedAppsFor(oldConfirmed.template, oldConfirmed.groups, confirmedTemplate, confirmedGroups, templateChanged || localeChanged || !!options.languageOnly);
      state.confirmed = {
        template: confirmedTemplate,
        groups: confirmedGroups.slice(),
        revision: revision,
        locale: confirmedLocale
      };
      if (confirmedTemplate) state.lastTemplate = confirmedTemplate;
      if (Array.isArray(response.items)) state.active = response.items;
      else if (Array.isArray(response.examples)) state.active = response.examples;
      else if (Array.isArray(confirmedBody.items)) state.active = confirmedBody.items;
      else if (Array.isArray(confirmedBody.examples)) state.active = confirmedBody.examples;
      else {
        var nextPreview = normalizePreviewResponse(confirmedBody, confirmedTemplate, confirmedGroups, confirmedLocale);
        state.active = nextPreview.examples || [];
      }
      state.draft = null;
      state.preview = null;
      state.previewLoading = false;
      state.error = null;
      state.retry = null;
      showError("", null);
      setStatus(t("sample-applied"));
      render();
      notifyOpenApps(revision, affectedApps, true);
      return true;
    }).catch(function () {
      state.saving = false;
      state.savingPromise = null;
      state.confirmed = oldConfirmed;
      if (options.optimisticToggle || !options.fromDraft) state.draft = null;
      showError(t("sample-save-failed"), { kind: "refetch", method: "GET", path: API });
      render();
      return false;
    });
    state.savingPromise = promise;
    return promise;
  }

  function applySelection() {
    if (!state.draft || !state.draft.template) return Promise.resolve(false);
    var groups = normalizeGroups(state.draft.groups);
    return saveSelection(state.draft.template, groups, { fromDraft: true });
  }

  function retry() {
    if (!state.retry) return Promise.resolve(null);
    var retryInfo = state.retry;
    if (retryInfo.kind === "load" || retryInfo.kind === "preview" || retryInfo.kind === "refetch") {
      clearError();
      if (retryInfo.kind === "refetch") return load();
      if (retryInfo.kind === "preview") return refreshPreview();
      return load();
    }
    if (retryInfo.kind === "save") {
      var wait = Math.max(0, Number(retryInfo.waitUntil || 0) - Date.now());
      if (wait > 0) {
        setStatus(t("sample-rate-wait"));
        return Promise.resolve(false);
      }
      clearError();
      return saveSelection(retryInfo.template, retryInfo.groups, { fromDraft: !!state.draft, force: true });
    }
    return Promise.resolve(null);
  }

  function toggleGroup(groupId, checked) {
    if (GROUP_IDS.indexOf(groupId) === -1 || !groupAvailable(groupId)) {
      render();
      return Promise.resolve(false);
    }
    if (state.draft) {
      var set = normalizeGroups(state.draft.groups);
      if (checked) {
        if (set.indexOf(groupId) === -1) set.push(groupId);
      } else {
        set = set.filter(function (id) { return id !== groupId; });
      }
      state.draft.groups = normalizeGroups(set);
      clearError();
      return refreshPreview();
    }
    var templateId = state.confirmed.template || state.lastTemplate;
    if (!templateId) {
      render();
      return Promise.resolve(false);
    }
    var next = state.confirmed.groups.slice();
    if (checked) {
      if (next.indexOf(groupId) === -1) next.push(groupId);
    } else {
      next = next.filter(function (id) { return id !== groupId; });
    }
    next = normalizeGroups(next);
    var optimistic = { template: templateId, groups: next, locale: currentLocale() };
    state.draft = optimistic;
    state.preview = localPreview(templateId, next, currentLocale());
    render();
    return saveSelection(templateId, next, { fromDraft: true, optimisticToggle: true });
  }

  function toggleAllSamples(checked) {
    var available = availableGroupIds();
    var desired = checked ? available : [];
    if (state.draft && state.draft.template) {
      state.draft.groups = desired;
      clearError();
      return refreshPreview();
    }
    var templateId = state.confirmed.template || state.lastTemplate;
    if (!templateId) {
      if (!checked) { render(); return Promise.resolve(false); }
      selectTemplate(TEMPLATE_IDS[0]);
      if (state.draft) {
        state.draft.groups = desired;
        return refreshPreview();
      }
      return Promise.resolve(false);
    }
    if (!state.confirmed.template) {
      selectTemplate(templateId);
      if (state.draft) state.draft.groups = desired;
      return refreshPreview();
    }
    var optimistic = { template: templateId, groups: desired, locale: currentLocale() };
    state.draft = optimistic;
    state.preview = localPreview(templateId, desired, currentLocale());
    render();
    return saveSelection(templateId, desired, { fromDraft: true, optimisticToggle: true });
  }

  function useCurrentLanguage() {
    if (!state.confirmed.template) return Promise.resolve(false);
    return saveSelection(state.confirmed.template, state.confirmed.groups, { languageOnly: true, force: true });
  }

  function setSearch(value) {
    state.search = String(value || "").trim().toLowerCase();
    renderTemplates();
  }

  function renderStatusLine() {
    var loc = byId("sample-current-locale");
    if (loc) {
      loc.textContent = t("sample-current-language", { language: localeLabel(currentLocale()) });
      loc.setAttribute("data-locale", currentLocale());
    }
    var ws = document.querySelector("#sample-intro-card .sample-personal");
    if (ws) ws.title = t("sample-workspace-note");
  }

  function renderTemplates() {
    var host = byId("sample-templates");
    if (!host) return;
    var query = state.search;
    var shown = 0;
    var selected = selectedTemplateId();
    var html = TEMPLATES.map(function (template) {
      var name = template.serverName || gbT(template.nameKey, template.fallback);
      var task = template.serverTask || gbT(template.taskKey, template.taskFallback);
      var hay = (name + " " + task + " " + template.id + " " + template.groups.join(" ")).toLowerCase();
      if (query && hay.indexOf(query) === -1) return "";
      shown++;
      var isSelected = selected === template.id;
      var groupChips = template.groups.map(function (gid) {
        var g = groupById(gid);
        return '<span class="sample-chip' + (groupAvailable(gid) ? "" : " sample-chip-off") + '" data-group-chip="' + escapeHtml(gid) + '">' +
          escapeHtml(g ? gbT(g.nameKey, g.fallback) : gid) + "</span>";
      }).join("");
      var previewItems = [];
      template.groups.forEach(function (gid) {
        if (!groupAvailable(gid)) return;
        fixtureItems(template.id, gid).slice(0, 2).forEach(function (item) {
          if (item && previewItems.indexOf(item) === -1) previewItems.push(item);
        });
      });
      return '<button type="button" class="sample-card' + (isSelected ? " selected" : "") + '"' +
        ' role="radio" aria-checked="' + (isSelected ? "true" : "false") + '"' +
        ' tabindex="' + (isSelected ? "0" : "-1") + '"' +
        ' data-template-id="' + escapeHtml(template.id) + '"' +
        ' id="sample-card-' + escapeHtml(template.id) + '">' +
        '<span class="sample-card-name">' + escapeHtml(name) + "</span>" +
        '<span class="sample-card-task">' + escapeHtml(task) + "</span>" +
        '<span class="sample-card-groups">' + groupChips + "</span>" +
        '<span class="sample-card-preview">' + escapeHtml(previewItems.join(" · ")) + "</span>" +
        '<span class="sample-card-count">' + escapeHtml(t("sample-preview-counts", { count: previewItems.length }, previewItems.length + " preview items")) + "</span>" +
        "</button>";
    }).join("");
    host.innerHTML = html;
    host.setAttribute("aria-busy", state.loading ? "true" : "false");
    var empty = byId("sample-filter-empty");
    if (empty) empty.hidden = shown !== 0;
  }

  function renderGroups() {
    var active = state.draft ? normalizeGroups(state.draft.groups) : normalizeGroups(state.confirmed.groups);
    var available = availableGroupIds();
    var selectedAvailable = active.filter(function (id) { return GROUP_IDS.indexOf(id) !== -1 && groupAvailable(id); });
    GROUP_IDS.forEach(function (groupId) {
      var input = document.querySelector('[data-sample-group="' + groupId + '"]');
      if (!input) return;
      var availableNow = groupAvailable(groupId);
      var checked = active.indexOf(groupId) !== -1 && availableNow;
      input.checked = checked;
      input.disabled = !availableNow;
      input.setAttribute("aria-disabled", availableNow ? "false" : "true");
      if (input.setAttribute) input.setAttribute("aria-checked", checked ? "true" : "false");
      var reasonNode = document.querySelector('[data-sample-reason="' + groupId + '"]');
      if (reasonNode) {
        reasonNode.hidden = availableNow;
        reasonNode.textContent = availableNow ? "" : t("sample-unavailable", { reason: groupReason(groupId) });
      }
      var row = document.querySelector('[data-sample-group-row="' + groupId + '"]');
      if (row) row.classList.toggle("sample-group-unavailable", !availableNow);
      input.dataset.sampleEnabled = checked ? "true" : "false";
    });
    var all = byId("sample-all-toggle");
    if (all) {
      var allOn = available.length > 0 && selectedAvailable.length === available.length;
      all.checked = allOn;
      all.indeterminate = selectedAvailable.length > 0 && selectedAvailable.length < available.length;
      all.disabled = available.length === 0;
      all.setAttribute("aria-checked", all.indeterminate ? "mixed" : (allOn ? "true" : "false"));
      all.setAttribute("data-state", all.indeterminate ? "mixed" : (allOn ? "on" : "off"));
    }
    var affected = affectedAppsFor(state.confirmed.template, state.confirmed.groups, selectedTemplateId(), active, false);
    var affectedNode = byId("sample-affected-apps");
    if (affectedNode) affectedNode.textContent = affected.map(appName).join(", ");
  }

  function renderPreview() {
    var card = byId("sample-preview-card");
    if (!card) return;
    var hasDraft = !!(state.draft && state.draft.template);
    card.hidden = !hasDraft;
    if (!hasDraft) return;
    var preview = state.preview || localPreview(state.draft.template, state.draft.groups, currentLocale());
    var template = templateById(state.draft.template);
    var name = preview && preview.templateName ? preview.templateName : (template ? gbT(template.nameKey, template.fallback) : state.draft.template);
    var task = preview && preview.task ? preview.task : (template ? gbT(template.taskKey, template.taskFallback) : "");
    var nameNode = byId("sample-preview-name");
    if (nameNode) nameNode.textContent = name;
    var taskNode = byId("sample-preview-task");
    if (taskNode) taskNode.textContent = task;
    var itemsHost = byId("sample-preview-items");
    if (itemsHost) {
      var examples = preview && Array.isArray(preview.examples) ? preview.examples : [];
      itemsHost.innerHTML = examples.map(function (example) {
        var g = groupById(example.group);
        var list = (example.items || []).map(function (item) {
          return "<li>" + escapeHtml(typeof item === "string" ? item : (item.name || item.title || "")) + "</li>";
        }).join("");
        var counts = example.counts && typeof example.counts === "object"
          ? Object.keys(example.counts).map(function (key) { return escapeHtml(key) + ": " + escapeHtml(example.counts[key]); }).join(" · ")
          : "";
        return '<div class="sample-preview-group" data-preview-group="' + escapeHtml(example.group) + '">' +
          '<span class="sample-badge">' + escapeHtml(t("sample-badge")) + "</span>" +
          "<strong>" + escapeHtml(example.title || (g ? gbT(g.nameKey, g.fallback) : example.group)) + "</strong>" +
          (counts ? ' <span class="sample-preview-group-count">' + counts + "</span>" : "") +
          "<ul>" + list + "</ul></div>";
      }).join("");
    }
    var counts = byId("sample-preview-counts");
    if (counts) {
      var exampleCount = preview && Array.isArray(preview.examples) ? preview.examples.length : normalizeGroups(state.draft.groups).length;
      counts.textContent = state.previewLoading
        ? t("sample-preview-loading")
        : t("sample-preview-counts", { count: exampleCount }, exampleCount + " example groups");
    }
    var applyBtn = byId("sample-apply-btn");
    if (applyBtn) {
      applyBtn.disabled = state.saving;
      applyBtn.textContent = state.saving ? t("sample-applying") : t("sample-apply");
      applyBtn.setAttribute("aria-busy", state.saving ? "true" : "false");
    }
    var cancelBtn = byId("sample-cancel-btn");
    if (cancelBtn) cancelBtn.disabled = state.saving;
    var retryBtn = byId("sample-retry-btn");
    if (retryBtn) retryBtn.hidden = !state.retry;
    var globalRetry = byId("sample-global-retry");
    if (globalRetry) globalRetry.hidden = !state.retry;
  }

  function openLink(appId, templateId, groupId) {
    return "/suite/desktop.html?app=" + encodeURIComponent(appId) +
      "&sample=" + encodeURIComponent(templateId || "") +
      "&sample_group=" + encodeURIComponent(groupId || "");
  }

  function renderExampleList(container, preview, options) {
    if (!container) return;
    options = options || {};
    var examples = preview && Array.isArray(preview.examples) ? preview.examples : [];
    container.innerHTML = examples.map(function (example) {
      var g = groupById(example.group);
      var title = example.title || (g ? gbT(g.nameKey, g.fallback) : example.group);
      var items = (example.items || []).slice();
      var apps = Array.isArray(example.apps) ? example.apps : (g ? g.apps.map(function (id) {
        return { id: id, name: appName(id), available: appAvailable(id), reason: "" };
      }) : []);
      var links = apps.map(function (app) {
        var appId = typeof app === "string" ? app : app.id;
        if (app && typeof app === "object" && app.available === false) {
          return '<span class="sample-app-unavailable" title="' + escapeHtml(app.reason || "") + '">' +
            escapeHtml(appName(appId)) + " — " + escapeHtml(t("sample-unavailable", { reason: app.reason || groupReason(example.group) })) + "</span>";
        }
        var label = appId === "drive" ? t("sample-open-drive") : appId === "calendar" ? t("sample-open-calendar") : t("sample-open-in", { app: appName(appId) });
        return '<a class="sample-open-link" href="' + escapeHtml(openLink(appId, preview.template, example.group)) + '" data-sample-app="' + escapeHtml(appId) + '">' + escapeHtml(label) + "</a>";
      }).join("");
      if (!apps.length && g) {
        links = g.apps.map(function (appId) {
          return '<a class="sample-open-link" href="' + escapeHtml(openLink(appId, preview.template, example.group)) + '" data-sample-app="' + escapeHtml(appId) + '">' + escapeHtml(appId === "drive" ? t("sample-open-drive") : appId === "calendar" ? t("sample-open-calendar") : t("sample-open-in", { app: appName(appId) })) + "</a>";
        }).join("");
      }
      var listHtml = items.map(function (item) {
        var text = typeof item === "string" ? item : (item && (item.name || item.title || item.label) ? (item.name || item.title || item.label) : "");
        return "<li>" + escapeHtml(text) + "</li>";
      }).join("");
      return '<article class="sample-example" data-sample-group="' + escapeHtml(example.group) + '">' +
        '<div class="sample-example-head"><span class="sample-badge">' + escapeHtml(t("sample-badge")) + "</span>" +
        "<strong>" + escapeHtml(title) + "</strong></div>" +
        "<ul>" + listHtml + "</ul>" +
        (preview.task ? '<p class="sample-task"><strong>' + escapeHtml(t("sample-task-try")) + ":</strong> " + escapeHtml(preview.task) + "</p>" : "") +
        '<div class="sample-open-links">' + links + "</div>" +
        '<button type="button" class="btn-secondary btn-sm sample-detail-btn" data-sample-detail="' + escapeHtml(example.group) + '">' + escapeHtml(t("sample-open-detail")) + "</button>" +
        "</article>";
    }).join("");
    if (options.emptyNode && examples.length === 0) options.emptyNode.hidden = false;
    else if (options.emptyNode) options.emptyNode.hidden = true;
  }

  function activePreview() {
    if (!state.confirmed.template || !state.confirmed.groups.length) return null;
    if (state.active && state.active.length) {
      var template = templateById(state.confirmed.template);
      var base = localPreview(state.confirmed.template, state.confirmed.groups, state.confirmed.locale || currentLocale());
      var activeObj = {
        template: state.confirmed.template,
        templateName: template ? gbT(template.nameKey, template.fallback) : state.confirmed.template,
        task: template ? gbT(template.taskKey, template.taskFallback) : "",
        locale: state.confirmed.locale || currentLocale(),
        examples: []
      };
      state.active.forEach(function (entry, index) {
        if (typeof entry === "string") {
          var gid = state.confirmed.groups[index] || entry;
          var g = groupById(gid);
          var local = base && base.examples[index];
          if (local) activeObj.examples.push(local);
          else activeObj.examples.push({ group: gid, title: g ? gbT(g.nameKey, g.fallback) : gid, items: fixtureItems(state.confirmed.template, gid), apps: g ? g.apps.map(function (a) { return { id: a, name: appName(a), available: appAvailable(a) }; }) : [] });
        } else if (entry && typeof entry === "object") {
          var groupId = entry.group || entry.group_id || state.confirmed.groups[index] || "";
          var gg = groupById(groupId);
          var items = Array.isArray(entry.items) ? entry.items : (base && base.examples[index] ? base.examples[index].items : fixtureItems(state.confirmed.template, groupId));
          activeObj.examples.push({
            group: groupId,
            title: entry.title || (gg ? gbT(gg.nameKey, gg.fallback) : groupId),
            items: items,
            apps: Array.isArray(entry.apps) ? entry.apps : (gg ? gg.apps.map(function (a) { return { id: a, name: appName(a), available: appAvailable(a), reason: "" }; }) : []),
            counts: entry.counts || {}
          });
        }
      });
      return activeObj;
    }
    return localPreview(state.confirmed.template, state.confirmed.groups, state.confirmed.locale || currentLocale());
  }

  function renderActive() {
    var card = byId("sample-active-card");
    var host = byId("sample-active-items");
    var empty = byId("sample-active-empty");
    if (!card || !host) return;
    var preview = activePreview();
    var hasActive = !!(preview && preview.examples && preview.examples.length);
    card.hidden = !hasActive && !state.confirmed.template;
    renderExampleList(host, preview || { template: state.confirmed.template || "", examples: [] }, { emptyNode: empty });
    if (empty) empty.hidden = hasActive;
    var localeChip = byId("sample-active-locale");
    if (localeChip) {
      var saved = state.confirmed.locale || currentLocale();
      localeChip.textContent = t("sample-locale-saved", { language: localeLabel(saved) });
      localeChip.setAttribute("data-locale", saved);
    }
    var langBtn = byId("sample-use-current-language");
    if (langBtn) {
      langBtn.hidden = !(hasActive && state.confirmed.locale && state.confirmed.locale !== currentLocale());
      langBtn.disabled = state.saving;
    }
  }

  function renderDetail() {
    var card = byId("sample-detail-card");
    if (!card) return;
    if (!state.detail) { card.hidden = true; return; }
    var preview = state.detail.preview || activePreview();
    var example = null;
    if (preview && Array.isArray(preview.examples)) {
      preview.examples.forEach(function (entry) { if (entry.group === state.detail.group) example = entry; });
    }
    if (!example) { card.hidden = true; return; }
    card.hidden = false;
    var title = byId("sample-detail-title");
    if (title) title.textContent = (preview.templateName || "") + " · " + (example.title || state.detail.group);
    var body = byId("sample-detail-body");
    if (!body) return;
    var items = (example.items || []).map(function (item) {
      var text = typeof item === "string" ? item : (item && (item.name || item.title || item.label) ? (item.name || item.title || item.label) : "");
      return "<li>" + escapeHtml(text) + "</li>";
    }).join("");
    var task = preview.task || "";
    var apps = Array.isArray(example.apps) && example.apps.length ? example.apps : (groupById(example.group) ? groupById(example.group).apps.map(function (id) { return { id: id, name: appName(id), available: appAvailable(id) }; }) : []);
    var links = apps.map(function (app) {
      var id = typeof app === "string" ? app : app.id;
      var label = id === "drive" ? t("sample-open-drive") : id === "calendar" ? t("sample-open-calendar") : t("sample-open-in", { app: appName(id) });
      return '<a class="sample-open-link" href="' + escapeHtml(openLink(id, preview.template, example.group)) + '">' + escapeHtml(label) + "</a>";
    }).join("");
    body.innerHTML = '<span class="sample-badge">' + escapeHtml(t("sample-badge")) + "</span>" +
      "<p>" + escapeHtml(task) + "</p><ul>" + items + "</ul>" +
      '<div class="sample-open-links">' + links + "</div>";
  }

  function render() {
    if (!document || !byId("sample-section")) return;
    renderStatusLine();
    renderTemplates();
    renderGroups();
    renderPreview();
    renderActive();
    renderDetail();
    var section = byId("sample-section");
    if (section) section.setAttribute("aria-busy", (state.loading || state.saving) ? "true" : "false");
  }

  function bind() {
    if (bound) return;
    bound = true;
    var search = byId("sample-search-input");
    if (search) search.addEventListener("input", function () { setSearch(search.value); });
    var templatesHost = byId("sample-templates");
    if (templatesHost) {
      templatesHost.addEventListener("click", function (event) {
        var card = event.target && event.target.closest ? event.target.closest("[data-template-id]") : null;
        if (!card) return;
        selectTemplate(card.getAttribute("data-template-id"));
      });
      templatesHost.addEventListener("keydown", function (event) {
        if (event.key !== "ArrowDown" && event.key !== "ArrowUp" && event.key !== "Enter" && event.key !== " ") return;
        var card = event.target && event.target.closest ? event.target.closest("[data-template-id]") : null;
        if (!card) return;
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          selectTemplate(card.getAttribute("data-template-id"));
          return;
        }
        var cards = Array.prototype.slice.call(templatesHost.querySelectorAll("[data-template-id]"));
        var idx = cards.indexOf(card);
        if (idx === -1) return;
        event.preventDefault();
        var next = event.key === "ArrowDown" ? (idx + 1) % cards.length : (idx - 1 + cards.length) % cards.length;
        cards[next].focus();
      });
    }
    GROUP_IDS.forEach(function (groupId) {
      var input = document.querySelector('[data-sample-group="' + groupId + '"]');
      if (!input) return;
      input.addEventListener("change", function () { toggleGroup(groupId, !!input.checked); });
    });
    var applyBtn = byId("sample-apply-btn");
    if (applyBtn) applyBtn.addEventListener("click", function () { applySelection(); });
    var cancelBtn = byId("sample-cancel-btn");
    if (cancelBtn) cancelBtn.addEventListener("click", function () { cancelPreview(); });
    var retryBtn = byId("sample-retry-btn");
    if (retryBtn) retryBtn.addEventListener("click", function () { retry(); });
    var globalRetry = byId("sample-global-retry");
    if (globalRetry) globalRetry.addEventListener("click", function () { retry(); });
    var allToggle = byId("sample-all-toggle");
    if (allToggle) allToggle.addEventListener("change", function () { toggleAllSamples(!!allToggle.checked); });
    var selectAll = byId("sample-select-all");
    if (selectAll) selectAll.addEventListener("click", function () {
      if (state.draft && state.draft.template) { state.draft.groups = availableGroupIds(); refreshPreview(); }
      else toggleAllSamples(true);
    });
    var clearAll = byId("sample-clear-all");
    if (clearAll) clearAll.addEventListener("click", function () {
      if (state.draft && state.draft.template) { state.draft.groups = []; refreshPreview(); }
      else toggleAllSamples(false);
    });
    var langBtn = byId("sample-use-current-language");
    if (langBtn) langBtn.addEventListener("click", function () { useCurrentLanguage(); });
    var activeHost = byId("sample-active-items");
    if (activeHost) activeHost.addEventListener("click", function (event) {
      var detailBtn = event.target && event.target.closest ? event.target.closest("[data-sample-detail]") : null;
      if (!detailBtn) return;
      state.detail = { group: detailBtn.getAttribute("data-sample-detail"), preview: activePreview() };
      renderDetail();
    });
    var detailClose = byId("sample-detail-close");
    if (detailClose) detailClose.addEventListener("click", function () { state.detail = null; renderDetail(); });
  }

  function onLocaleChanged() {
    state.locale = currentLocale();
    if (state.draft) {
      state.preview = localPreview(state.draft.template, state.draft.groups, state.locale);
    }
    try {
      if (window.i18n && typeof window.i18n.translatePage === "function") {
        window.i18n.translatePage(byId("sample-section") || document);
      }
    } catch (_) {}
    render();
    if (state.confirmed.template && state.confirmed.groups.length) refreshPreviewForLocaleOnly();
  }

  function refreshPreviewForLocaleOnly() {
    if (!state.draft || state.draft.template === undefined) return;
    refreshPreview();
  }

  function activate() {
    bind();
    state.locale = currentLocale();
    render();
    if (!state.loadedOnce) {
      state.loadedOnce = true;
      load();
    } else {
      reconcile();
    }
  }

  function openSample() {
    var onSettings = /\/settings(\/|$)/.test(window.location.pathname);
    if (onSettings) {
      if (typeof window.GBSettingsActivateSection === "function") {
        window.GBSettingsActivateSection("sample", null);
      } else {
        var section = byId("sample-section");
        if (section) section.classList.add("active");
      }
      activate();
      return;
    }
    try {
      var url = new URL("/suite/settings/index.html", window.location.origin);
      url.searchParams.set("section", "sample");
      url.hash = "sample";
      window.location.href = url.href;
    } catch (_) {
      window.location.href = "/suite/settings/index.html?section=sample#sample";
    }
  }

  function registerCommand() {
    if (!window.GBCommands || typeof window.GBCommands !== "object") return;
    try {
      if (!window.GBCommands.commands) window.GBCommands.commands = {};
      window.GBCommands.commands["settings.sample.open"] = {
        id: "settings.sample.open",
        labelKey: "sample-choose-template-command",
        fallback: "Choose from template",
        tooltipKey: "sample-choose-template-command",
        tooltip: "Choose from template",
        shortcut: "",
        run: openSample,
        execute: openSample
      };
    } catch (_) {}
  }

  function installRefreshListeners() {
    try {
      if (typeof window.addEventListener === "function") {
        window.addEventListener("storage", function (event) {
          if (!event || event.key !== REFRESH_STORAGE_KEY || !event.newValue) return;
          var data;
          try { data = JSON.parse(event.newValue); } catch (_) { return; }
          if (!data || typeof data.revision !== "number" || !Array.isArray(data.affectedApps)) return;
          if (data.revision <= state.knownRevision && state.knownRevision >= 0) return;
          if (data.revision <= state.confirmed.revision) return;
          deliverSubscribers({ revision: data.revision, affectedApps: data.affectedApps.slice() });
        });
        window.addEventListener("gb:sample-changed", function (event) {
          if (!event || !event.detail) return;
          deliverSubscribers(event.detail);
        });
      }
      if (typeof document !== "undefined" && typeof document.addEventListener === "function") {
        document.addEventListener("visibilitychange", function () {
          if (!document.hidden && !state.saving && bound) reconcile();
        });
      }
      if (typeof window.addEventListener === "function") {
        window.addEventListener("focus", function () {
          if (!state.saving && bound) reconcile();
        });
        window.addEventListener("online", function () {
          if (!state.saving && bound) reconcile();
        });
        window.addEventListener("gb:session-changed", clearSampleCaches);
        window.addEventListener("gb:workspace-changed", clearSampleCaches);
        window.addEventListener("localeChanged", onLocaleChanged);
        window.addEventListener("i18n:localeChanged", onLocaleChanged);
      }
      if (!storageHandler && typeof window.BroadcastChannel === "function") {
        try {
          if (!channel) channel = new window.BroadcastChannel(BROADCAST_CHANNEL);
          channel.addEventListener("message", function (event) {
            var data = event && event.data;
            if (!data || typeof data.revision !== "number" || !Array.isArray(data.affectedApps)) return;
            if (data.revision <= state.knownRevision && state.knownRevision >= 0) return;
            deliverSubscribers({ revision: data.revision, affectedApps: data.affectedApps.slice() });
          });
        } catch (_) {}
      }
    } catch (_) {}
  }

  installRefreshListeners();
  registerCommand();

  var api = {
    TEMPLATES: TEMPLATES,
    GROUPS: GROUPS,
    TEMPLATE_IDS: TEMPLATE_IDS,
    GROUP_IDS: GROUP_IDS,
    state: state,
    t: t,
    currentLocale: currentLocale,
    localPreview: localPreview,
    affectedApps: affectedAppsFor,
    load: load,
    activate: activate,
    open: openSample,
    close: function () {},
    selectTemplate: selectTemplate,
    chooseTemplate: selectTemplate,
    preview: refreshPreview,
    getState: function () { return state; },
    apply: applySelection,
    cancel: cancelPreview,
    retry: retry,
    toggleGroup: toggleGroup,
    toggleAll: toggleAllSamples,
    setSearch: setSearch,
    useCurrentLanguage: useCurrentLanguage,
    notifyOpenApps: notifyOpenApps,
    subscribe: subscribe,
    reconcile: reconcile,
    clearCaches: clearSampleCaches,
    render: render
  };
  window.GBSettingsSample = api;
  window.GBSampleCatalog = { templates: TEMPLATES, groups: GROUPS };
  window.GBSampleTemplates = TEMPLATES;
  window.GBSampleGroups = GROUPS;
  window.GBSettingsOnSection = function (section) {
    if (section === "sample") activate();
  };

  if (typeof document !== "undefined" && typeof document.addEventListener === "function") {
    document.addEventListener("DOMContentLoaded", function () {
      if (byId("sample-section")) activate();
    });
    document.addEventListener("htmx:afterSwap", function (event) {
      var target = event && event.detail && event.detail.target;
      if (target && target.nodeType && (target.id === "sample-section" || (target.querySelector && target.querySelector("#sample-section")))) {
        activate();
      }
    });
    document.addEventListener("htmx:load", function (event) {
      var target = event && event.detail && event.detail.elt;
      if (target && target.nodeType && (target.id === "sample-section" || (target.querySelector && target.querySelector("#sample-section")))) {
        activate();
      }
    });
    if (document.readyState !== "loading" && byId("sample-section")) activate();
  }
})(window, document);

/* #4232 — Create bot sheet helpers for Cloud.
 * Plain <script> module (also CommonJS-exported for offline tests).
 * It keeps only non-secret draft fields, restores focus on Cancel/Back/Escape,
 * and focuses the "Open <bot>" action when the ready tile swaps in.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBBotCreate = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var STORAGE_PREFIX = "gb.botCreate.draft.v1:";
  var DRAFT_FIELDS = ["creation_id", "bot_name", "template", "workspace_id"];
  var SECRET_FIELD = /(token|password|secret|email|authorization|cookie)/i;
  var ALLOWED_FIELD = { creation_id: true, bot_name: true, template: true, workspace_id: true };
  var MAX_ADDRESS = 63;

  function normalizeName(raw) {
    var lowered = String(raw == null ? "" : raw).trim().toLowerCase();
    var out = "";
    for (var i = 0; i < lowered.length; i += 1) {
      var ch = lowered.charAt(i);
      if (ch === " ") ch = "-";
      if (!/[a-z0-9._-]/.test(ch)) continue;
      if (ch === "-" && (!out || out.charAt(out.length - 1) === "-")) continue;
      out += ch;
    }
    while (out.charAt(out.length - 1) === "-") out = out.slice(0, -1);
    return out;
  }

  function validateName(raw) {
    var value = normalizeName(raw);
    if (!value) return { ok: false, address: "", message: "Enter a bot name with at least one letter or digit." };
    if (value.length > MAX_ADDRESS) {
      return { ok: false, address: value, message: "The bot address must be " + MAX_ADDRESS + " characters or fewer." };
    }
    return { ok: true, address: value, message: "" };
  }

  function newCreationId() {
    var cryptoObj = typeof crypto !== "undefined" ? crypto : null;
    if (cryptoObj && typeof cryptoObj.randomUUID === "function") return cryptoObj.randomUUID();
    if (cryptoObj && typeof cryptoObj.getRandomValues === "function") {
      var bytes = new Uint8Array(16);
      cryptoObj.getRandomValues(bytes);
      bytes[6] = (bytes[6] & 0x0f) | 0x40;
      bytes[8] = (bytes[8] & 0x3f) | 0x80;
      var hex = [];
      for (var i = 0; i < bytes.length; i += 1) hex.push((bytes[i] + 0x100).toString(16).slice(1));
      return hex.slice(0, 4).join("") + "-" + hex.slice(4, 6).join("") + "-" +
        hex.slice(6, 8).join("") + "-" + hex.slice(8, 10).join("") + "-" + hex.slice(10).join("");
    }
    return "00000000-0000-4000-8000-" + String(Date.now()).slice(-12).padStart(12, "0");
  }

  function scrubDraft(input) {
    var draft = {};
    if (!input || typeof input !== "object") return draft;
    DRAFT_FIELDS.forEach(function (key) {
      if (!ALLOWED_FIELD[key] || SECRET_FIELD.test(key)) return;
      var value = input[key];
      if (value == null) return;
      var text = String(value);
      if (key === "bot_name") text = normalizeName(text);
      if (key === "creation_id" || key === "workspace_id" || key === "template") {
        if (text.length > 200) return;
      }
      draft[key] = text;
    });
    return draft;
  }

  function draftKey(workspaceId) {
    var scope = workspaceId == null || workspaceId === "" ? "default" : String(workspaceId);
    return STORAGE_PREFIX + scope;
  }

  function createDraftStore(storage) {
    var store = storage;
    return {
      save: function (workspaceId, draft) {
        if (!store || typeof store.setItem !== "function") return {};
        var clean = scrubDraft(draft);
        if (!clean.creation_id) clean.creation_id = newCreationId();
        try {
          store.setItem(draftKey(workspaceId), JSON.stringify(clean));
        } catch (err) {
          return clean;
        }
        return clean;
      },
      load: function (workspaceId) {
        if (!store || typeof store.getItem !== "function") return {};
        try {
          var raw = store.getItem(draftKey(workspaceId));
          return raw ? scrubDraft(JSON.parse(raw)) : {};
        } catch (err) {
          return {};
        }
      },
      clear: function (workspaceId) {
        if (!store || typeof store.removeItem !== "function") return;
        try {
          store.removeItem(draftKey(workspaceId));
        } catch (err) {
          /* ignore unavailable storage */
        }
      }
    };
  }

  function setField(form, name, value) {
    if (!form || typeof form.querySelector !== "function") return false;
    var el = form.querySelector('[name="' + name + '"]');
    if (!el) return false;
    el.value = value == null ? "" : String(value);
    return true;
  }

  function readField(form, name) {
    if (!form || typeof form.querySelector !== "function") return "";
    var el = form.querySelector('[name="' + name + '"]');
    return el && el.value != null ? String(el.value) : "";
  }

  function draftScope(form, fallback) {
    var workspaceId = readField(form, "workspace_id");
    if (workspaceId) return workspaceId;
    if (form && typeof form.getAttribute === "function") {
      var explicitScope = form.getAttribute("data-bot-draft-scope");
      if (explicitScope) return explicitScope;
    }
    return fallback || "";
  }

  function saveFormDraft(store, form, fallback) {
    var scope = draftScope(form, fallback);
    if (scope) store.save(scope, collectDraft(form));
    return scope;
  }

  function collectDraft(form) {
    var draft = {};
    DRAFT_FIELDS.forEach(function (key) { draft[key] = readField(form, key); });
    return scrubDraft(draft);
  }

  function applyDraft(form, draft) {
    var clean = scrubDraft(draft);
    Object.keys(clean).forEach(function (key) { setField(form, key, clean[key]); });
    updateAddressPreview(form);
    return clean;
  }

  function updateAddressPreview(form) {
    if (!form || typeof form.querySelector !== "function") return "";
    var input = form.querySelector("[data-bot-create-name]") || form.querySelector('[name="bot_name"]');
    var hint = form.querySelector("[data-bot-address-hint]");
    var preview = form.querySelector("[data-bot-address-preview]");
    var value = form.querySelector("[data-bot-address-value]");
    var normalized = normalizeName(input ? input.value : "");
    if (preview && value) {
      value.textContent = normalized;
      preview.hidden = !normalized;
      if (hint) hint.hidden = !!normalized;
    }
    return normalized;
  }

  function applySuggestion(form, suggestion) {
    var input = form && typeof form.querySelector === "function" ?
      form.querySelector("[data-bot-create-name]") || form.querySelector('[name="bot_name"]') : null;
    if (!input) return;
    input.value = normalizeName(suggestion);
    updateAddressPreview(form);
    if (typeof input.focus === "function") input.focus();
  }

  function focusFirstAutofocus(container) {
    if (!container || typeof container.querySelector !== "function") return null;
    var target = container.querySelector("[data-autofocus]");
    if (!target) target = container.querySelector("[data-bot-open-id]");
    if (target && typeof target.focus === "function") {
      target.focus();
      return target;
    }
    return null;
  }

  function init(rootObj, storage) {
    var doc = rootObj && rootObj.document ? rootObj.document : rootObj;
    if (!doc || typeof doc.addEventListener !== "function") {
      return { destroy: function () {} };
    }
    var previousFocus = null;
    var store = createDraftStore(storage || rootObj.storage);
    var events = rootObj.addEventListener ? rootObj : doc;

    function openSheet(event) {
      var el = sheet();
      var hx = rootObj.htmx;
      if (event.defaultPrevented || !el || !hx || !hx.ajax || !el.showModal) return;
      event.preventDefault();
      if (el.open || el.getAttribute("aria-busy") === "true") return;
      previousFocus = doc.activeElement || previousFocus;
      el.setAttribute("aria-busy", "true");
      hx.ajax("GET", "/cloud/partials/bots/new", {
        target: el, swap: "innerHTML"
      }).finally(function () { el.removeAttribute("aria-busy"); });
    }

    function configureRequest(event) {
      var detail = event.detail;
      var el = sheet();
      if (!detail || !el || !detail.target || !el.contains(detail.target) || !detail.headers) return;
      var url = new URL(detail.path, rootObj.location.href);
      if (url.origin !== rootObj.location.origin || !url.pathname.startsWith("/cloud/partials/bots/")) return;
      var token = typeof rootObj.getToken === "function" && rootObj.getToken();
      if (token) detail.headers.Authorization = "Bearer " + token;
      var csrf = String(doc.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (csrf && !detail.headers["X-CSRF-Token"]) detail.headers["X-CSRF-Token"] = csrf[1];
    }

    var submittedWorkspace;
    function onBeforeRequest(event) {
      var detail = event.detail;
      var el = sheet();
      if (!el || !detail || detail.target !== el) return;
      var form = el.querySelector("#bot-create-form");
      if (!form) return;
      submittedWorkspace = saveFormDraft(store, form, submittedWorkspace);
    }

    function beforeSwap(event) {
      var detail = event.detail;
      if (!detail || detail.target !== sheet() || !detail.xhr) return;
      if (detail.xhr.status >= 400 &&
          /bot-create-error|cloud-bot-not-found/.test(detail.xhr.responseText)) {
        detail.shouldSwap = true;
        detail.isError = false;
      }
    }

    function sheet() { return doc.getElementById ? doc.getElementById("bot-sheet") : null; }
    function closeSheet() {
      var el = sheet();
      if (el && el.open && el.close) el.close();
      if (el) el.innerHTML = "";
      if (previousFocus && typeof previousFocus.focus === "function") previousFocus.focus();
    }
    function onKeydown(event) {
      if (!event || event.key !== "Escape") return;
      var el = sheet();
      if (!el || !el.innerHTML) return;
      if (typeof event.preventDefault === "function") event.preventDefault();
      var form = el.querySelector ? el.querySelector("form") : null;
      if (form && store) saveFormDraft(store, form, submittedWorkspace);
      closeSheet();
    }
    function onClick(event) {
      var target = event && event.target;
      if (!target) return;
      if (target.closest && (target.closest("[data-bot-create-cancel]") || target.closest("[data-bot-create-back]"))) {
        var form = target.closest("form");
        if (form && store) saveFormDraft(store, form, submittedWorkspace);
        closeSheet();
        return;
      }
      var suggestion = target.closest ? target.closest("[data-bot-create-suggestion]") : null;
      if (suggestion) {
        applySuggestion(suggestion.closest("form"), suggestion.getAttribute("data-bot-create-suggestion"));
        return;
      }
      var compare = target.closest ? target.closest(".bot-create-compare a") : null;
      if (compare && store) {
        var activeForm = compare.closest("form") || (sheet() && sheet().querySelector ? sheet().querySelector("form") : null);
        if (activeForm) saveFormDraft(store, activeForm, submittedWorkspace);
      }
    }
    function onInput(event) {
      var target = event && event.target;
      if (!target || !target.matches || !target.matches("[data-bot-create-name]")) return;
      updateAddressPreview(target.closest ? target.closest("form") : null);
    }
    function onAfterSwap(event) {
      var target = event && event.detail && event.detail.target ? event.detail.target : null;
      var el = sheet();
      if (!el || !target || !el.contains(target)) return;
      if (submittedWorkspace && el.querySelector(".bot-tile-pending, .bot-tile-ready")) {
        store.clear(submittedWorkspace);
        submittedWorkspace = null;
      }
      var form = el.querySelector("#bot-create-form");
      if (form) {
        var scopeKey = draftScope(form, submittedWorkspace);
        if (scopeKey) submittedWorkspace = scopeKey;
        var draft = scopeKey ? store.load(scopeKey) : {};
        if (draft.creation_id) {
          delete draft.workspace_id;
          applyDraft(form, draft);
        }
      }
      if (!el.open && el.showModal) el.showModal();
      var scope = el;
      var focused = focusFirstAutofocus(scope);
      if (!focused) {
        var input = el.querySelector("[data-bot-create-name]");
        if (input) input.focus();
      }
    }

    events.addEventListener("gb:cloud-new-bot", openSheet);
    doc.addEventListener("htmx:beforeRequest", onBeforeRequest);
    doc.addEventListener("htmx:configRequest", configureRequest);
    doc.addEventListener("htmx:beforeSwap", beforeSwap);
    doc.addEventListener("keydown", onKeydown);
    doc.addEventListener("click", onClick);
    doc.addEventListener("input", onInput);
    doc.addEventListener("htmx:afterSwap", onAfterSwap);

    return {
      previousFocus: function () { return previousFocus; },
      saveDraft: function (workspaceId, draft) { return store.save(workspaceId, draft); },
      loadDraft: function (workspaceId) { return store.load(workspaceId); },
      clearDraft: function (workspaceId) { store.clear(workspaceId); },
      destroy: function () {
        doc.removeEventListener("keydown", onKeydown);
        doc.removeEventListener("click", onClick);
        doc.removeEventListener("input", onInput);
        events.removeEventListener("gb:cloud-new-bot", openSheet);
        doc.removeEventListener("htmx:beforeRequest", onBeforeRequest);
        doc.removeEventListener("htmx:configRequest", configureRequest);
        doc.removeEventListener("htmx:beforeSwap", beforeSwap);
        doc.removeEventListener("htmx:afterSwap", onAfterSwap);
      }
    };
  }

  return {
    normalizeName: normalizeName,
    validateName: validateName,
    newCreationId: newCreationId,
    scrubDraft: scrubDraft,
    draftKey: draftKey,
    createDraftStore: createDraftStore,
    collectDraft: collectDraft,
    applyDraft: applyDraft,
    updateAddressPreview: updateAddressPreview,
    applySuggestion: applySuggestion,
    focusFirstAutofocus: focusFirstAutofocus,
    init: init
  };
});

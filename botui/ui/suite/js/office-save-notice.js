"use strict";
/*
 * #3270 — one shared save/export outcome notice for the office suite
 * (Docs, Sheet, Slides).
 *
 * The backend names the object a save wrote, whether it patched the opened file
 * or wrote a copy, and the fidelity that was achieved. This module renders that
 * response in a dismissible status region (`role="status"`,
 * `aria-live="polite"`) so a degraded save is never silent and a failed write
 * is never shown as a success.
 *
 * Every user-facing string goes through `gbT()` with a key in
 * `botlib/locales/<locale>/office-save.ftl`; colours and spacing come from the
 * identity tokens in `botui/ui/suite/identity/tokens.css`.
 * The response shape is normalised by `office-save-outcome.js`.
 */
(function () {
  var HOST_ID = "officeSaveStatus";
  /* #4137 — Docs, Sheet and Slides are HTMX fragments inside the same desktop
   * document, so every one of them ships the same `#officeSaveStatus` id. A
   * document-wide lookup therefore resolved the first office window that was
   * opened (usually Docs) and a workbook save painted its receipt there. The
   * notice is now resolved inside the window that owns the save. */
  var HOST_ATTR = "data-office-save-status";
  var APP_ATTR = "data-gb-office-app";
  var STYLE_ID = "gb-office-save-style";
  var MAX_LISTED_WARNINGS = 4;
  var styleInjected = false;
  function outcome() {
    return window.GBOfficeOutcome;
  }
  function t(key, fallback, params) {
    var text = fallback || key;
    if (typeof window.gbT === "function") {
      text = window.gbT(key, fallback || key, params);
    } else if (params) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return String(text);
  }
  function ensureStyle() {
    if (styleInjected) return;
    styleInjected = true;
    if (document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent =
      ".gb-office-save{display:flex;flex-direction:column;gap:2px;padding:6px 12px;min-width:0;" +
      "max-width:100%;box-sizing:border-box;overflow-wrap:anywhere;" +
      "border-top:1px solid var(--id-line);background:var(--id-paper);color:var(--id-ink);" +
      "font-size:var(--id-text-xs);line-height:1.45;}" +
      ".gb-office-save[hidden]{display:none;}" +
      ".gb-office-save.is-warn{border-left:3px solid var(--id-warn);background:var(--id-warn-soft);}" +
      ".gb-office-save.is-error{border-left:3px solid var(--id-danger);background:var(--id-danger-soft);}" +
      ".gb-office-save.is-ok{border-left:3px solid var(--id-success);}" +
      ".gb-office-save-head{display:flex;align-items:center;justify-content:space-between;gap:8px;min-width:0;}" +
      ".gb-office-save-head strong{font-weight:600;min-width:0;overflow-wrap:anywhere;}" +
      ".gb-office-save-dismiss{background:none;border:0;color:var(--id-muted);cursor:pointer;" +
      "font-size:var(--id-text-sm);line-height:1;padding:2px 6px;border-radius:var(--id-radius-sm);flex:0 0 auto;}" +
      ".gb-office-save-dismiss:hover{color:var(--id-ink);}" +
      ".gb-office-save-dismiss:focus-visible{outline:2px solid var(--id-accent);outline-offset:1px;}" +
      ".gb-office-save-body{display:flex;flex-direction:column;gap:2px;min-width:0;}" +
      ".gb-office-save-line{color:var(--id-muted);min-width:0;overflow-wrap:anywhere;}" +
      ".gb-office-save-line.is-warn{color:var(--id-warn-text);}" +
      ".gb-office-save-line.is-error{color:var(--id-danger-text);}";
    var parent = document.head || document.body;
    if (parent) parent.appendChild(style);
  }
  function clearChildren(node) {
    while (node.firstChild) node.removeChild(node.firstChild);
  }
  function addLine(container, text, className) {
    if (!text) return;
    var line = document.createElement("div");
    line.className = "gb-office-save-line" + (className ? " " + className : "");
    line.textContent = text;
    container.appendChild(line);
  }
  function titleFor(state) {
    if (!state.ok) return t("office-save-title-failed", "Save failed");
    var degraded = outcome().isDegraded(state);
    if (state.kind === "export") {
      return degraded
        ? t("office-save-title-export-degraded", "Exported with a warning")
        : t("office-save-title-exported", "Exported");
    }
    return degraded
      ? t("office-save-title-degraded", "Saved with a warning")
      : t("office-save-title-saved", "Saved");
  }
  function targetLine(state) {
    if (state.kind === "export") {
      return state.filename
        ? t("office-save-export-file", "File: {path}", { path: state.filename })
        : null;
    }
    // #3301 — a refused write-back names the untouched file itself, so the
    // generic "written as a copy" path is both redundant and misleading here.
    if (state.untouched) return null;
    if (state.target) {
      var path = state.target.path || state.target.bucket || "";
      if (!path) return null;
      return state.target.in_place
        ? t("office-save-target-in-place", "Written in place: {path}", { path: path })
        : t("office-save-target-copy", "Written as a copy: {path} (the opened file is unchanged)", { path: path });
    }
    if (state.ok && state.fidelity === "model_only") {
      return t("office-save-target-model-only", "Saved in General Bots only — this item has no Drive file to update.");
    }
    if (state.ok && state.kind !== "export" && !state.message) {
      return t("office-save-target-unknown", "The server did not report which file was written.");
    }
    return null;
  }
  function fidelityLine(state) {
    if (!state.fidelity) return null;
    var entry = outcome().FIDELITY_KEYS[state.fidelity];
    if (!entry) {
      return t("office-save-fidelity-unknown", "Fidelity: {fidelity}", { fidelity: state.fidelity });
    }
    return t(entry[0], entry[1]);
  }
  /* #3718 — every durable export carries the source classification. A
   * thumbnail-only downgrade is shown honestly: the label is present, the
   * watermark is not, and the notice says which control is missing. */
  function classificationLine(state) {
    var meta = state.classification;
    if (!meta || !(meta.label || meta.classification)) return null;
    var label = meta.label || meta.classification;
    return meta.downgraded
      ? t("office-save-classification-downgrade", "Classification: {label} — the watermark was not applied to this export.", { label: label })
      : t("office-save-classification-export", "Classification: {label}", { label: label });
  }
  /* #3301 — name the object the server deliberately did not write. */
  function untouchedLine(state) {
    if (!state.untouched) return null;
    var path = state.untouched.path || state.untouched.bucket || "";
    if (!path) return null;
    return t("office-save-target-untouched", "The opened file was left untouched: {path}", { path: path });
  }
  function patchWarningText(warning) {
    var entry = outcome().PATCH_WARNING_KEYS[warning.code];
    if (!entry) {
      return t("office-save-warning-unknown", "Warning: {code}", { code: warning.code });
    }
    return t(entry[0], entry[1], warning.params);
  }
  function reasonLine(state) {
    if (!state.reason) return null;
    var entry = outcome().REASON_KEYS[state.reason];
    var params = null;
    if (!entry) {
      // #3301 — `regenerated` names the warning that forced the rebuild.
      var warning = ((state.patch && state.patch.warnings) || []).filter(function (item) {
        return item.code === state.reason;
      })[0];
      entry = outcome().PATCH_WARNING_KEYS[state.reason];
      if (entry && warning) params = warning.params;
    }
    var text = entry
      ? t(entry[0], entry[1], params)
      : t("office-save-warning-unknown", "Warning: {code}", { code: state.reason });
    return t("office-save-reason", "Why: {reason}", { reason: text });
  }
  function nextStepLine(state) {
    if (!state.reason) return null;
    var map = outcome().NEXT_STEP_KEYS || {};
    var step = map[state.reason];
    if (!step) return null;
    return t("office-save-next-step", "Next step: {step}", { step: t(step[0], step[1]) });
  }
  function warningLine(state) {
    if (!state.ok) return null;
    // #3301/#3272 — the editor content was saved and the Drive file was not.
    if (state.untouched || state.fidelity === "not_written") {
      return t("office-save-warning-not-written", "The editor content was saved, but the Drive file was not updated.");
    }
    if (state.fidelity === "html" && state.target && state.target.in_place === false) {
      return t("office-save-warning-html-only", "The opened Office file was not updated; only the General Bots copy changed.");
    }
    if (outcome().isDegraded(state)) {
      return t("office-save-warning-degraded", "Some formatting from the source may be lost.");
    }
    return null;
  }
  /* #4137 — the desktop shell loads Docs, Sheet and Slides into one document.
   * The window is the routing key: `window-body-<app>` when the id is stable,
   * otherwise the last surface marked with the app identity. */
  function safeAppId(app) {
    return app && /^[a-z0-9_-]+$/i.test(String(app)) ? String(app) : null;
  }
  function windowRoot(app, hint) {
    if (hint && hint.nodeType === 1) return hint;
    var id = safeAppId(app);
    if (!id || !document) return null;
    var root = null;
    if (typeof document.getElementById === "function") {
      root = document.getElementById("window-body-" + id) || document.getElementById("window-" + id);
    }
    if (root) return root;
    if (typeof document.querySelectorAll === "function") {
      var marked = document.querySelectorAll("[data-gb-window-app=\"" + id + "\"]");
      if (marked && marked.length) return marked[marked.length - 1];
    }
    return null;
  }
  function desktopShell() {
    if (typeof window.WindowManager === "object" && window.WindowManager) return true;
    return typeof document.getElementById === "function" && !!document.getElementById("desktop-content");
  }
  /* #4137 — find the host without creating one. Returns null when the app's
   * window is gone (a delayed response must not land in another window). */
  function findHost(opts) {
    var options = opts || {};
    if (options.host && options.host.nodeType === 1) return options.host;
    var root = windowRoot(options.app, options.root);
    if (root && typeof root.querySelector === "function") {
      var id = options.hostId || HOST_ID;
      var scoped = root.querySelector("#" + id + ", [" + HOST_ATTR + "]");
      if (scoped) return scoped;
      return null;
    }
    if (options.app && desktopShell()) return null;
    return typeof document.getElementById === "function"
      ? document.getElementById(options.hostId || HOST_ID)
      : null;
  }

  function render(host, state, opts) {
    if (!host) return null;
    var options = opts || {};
    host.setAttribute("role", "status");
    host.setAttribute(HOST_ATTR, "1");
    if (options.app && safeAppId(options.app)) host.setAttribute(APP_ATTR, String(options.app));
    host.setAttribute("aria-live", "polite");
    host.setAttribute("aria-atomic", "true");
    host.className = "gb-office-save " + (!state.ok ? "is-error" : outcome().isDegraded(state) ? "is-warn" : "is-ok");

    // #3301 — the dedupe key must see which paragraph was refused.
    var patchWarnings = (state.patch && state.patch.warnings) || [];
    var patchKey = patchWarnings
      .map(function (warning) { return warning.code + ":" + JSON.stringify(warning.params); })
      .join(",");
    var signature = [
      state.kind,
      state.ok,
      state.fidelity,
      state.reason,
      state.target ? state.target.path : "",
      state.target && state.target.in_place,
      state.preserved,
      state.reemitted,
      state.warningCount,
      state.message,
      state.filename,
      state.untouched ? state.untouched.path : "",
      state.classification ? state.classification.label : "",
      patchKey
    ].join("|");
    if (options.dedupe && host.getAttribute("data-gb-office-signature") === signature) {
      return state;
    }
    host.setAttribute("data-gb-office-signature", signature);

    ensureStyle();
    clearChildren(host);

    var head = document.createElement("div");
    head.className = "gb-office-save-head";
    var title = document.createElement("strong");
    title.textContent = titleFor(state);
    head.appendChild(title);

    var dismiss = document.createElement("button");
    dismiss.setAttribute("type", "button");
    dismiss.className = "gb-office-save-dismiss";
    var dismissLabel = t("office-save-dismiss", "Dismiss save notice");
    dismiss.setAttribute("aria-label", dismissLabel);
    dismiss.setAttribute("title", dismissLabel);
    dismiss.textContent = "×";
    dismiss.addEventListener("click", function () {
      host.hidden = true;
      clearChildren(host);
      host.removeAttribute("data-gb-office-signature");
    });
    head.appendChild(dismiss);
    host.appendChild(head);

    var body = document.createElement("div");
    body.className = "gb-office-save-body";
    host.appendChild(body);

    if (!state.ok) {
      // #4140 — a Slides save without an object identity is not a save; the
      // receipt must say so, never repeat a legacy "saved successfully" text.
      var typedSheet = (state.app === "sheet" || state.writeBackCode)
        && state.reason && outcome().REASON_KEYS[state.reason];
      var failureText = state.reason === "not_persisted"
        ? t(
          "slides-save-not-persisted",
          "Not saved — this presentation has no server copy yet. Your edits are kept; try again."
        )
        : (typedSheet
          ? t("office-save-failure-keeps-edits", "The Drive file was not updated; your edits remain in the working model.")
          : (state.message || t("office-save-no-report", "The server did not report a save outcome.")));
      addLine(body, failureText, "is-error");
      if (state.reason !== "not_persisted") {
        addLine(body, reasonLine(state), "is-error");
      }
      addLine(body, nextStepLine(state), "is-error");
      host.hidden = false;
      return state;
    }

    addLine(body, targetLine(state), null);
    addLine(body, classificationLine(state), state.classification && state.classification.downgraded ? "is-warn" : null);
    addLine(body, untouchedLine(state), "is-warn");
    addLine(body, fidelityLine(state), null);
    addLine(body, reasonLine(state), outcome().isDegraded(state) ? "is-warn" : null);

    // #3301 — these are part of `warningCount`; never count them twice.
    if (patchWarnings.length) {
      addLine(body, t("office-save-patch-not-preserved", "Changes that could not be preserved:"), "is-warn");
      patchWarnings.forEach(function (warning) {
        addLine(body, patchWarningText(warning), "is-warn");
      });
    }

    if (state.preserved !== null) {
      addLine(body, t("office-save-cells-preserved", "Cells kept byte-identical: {count}", { count: state.preserved }), null);
    }
    if (state.reemitted !== null) {
      addLine(body, t("office-save-cells-reemitted", "Cells re-emitted: {count}", { count: state.reemitted }), null);
    }

    // #3301 — the patch warnings already rendered above are part of
    // `warningCount`; they must not be counted again as "more warnings".
    var remaining = state.warningCount - patchWarnings.length - Math.min(state.warnings.length, MAX_LISTED_WARNINGS);
    state.warnings.slice(0, MAX_LISTED_WARNINGS).forEach(function (code) {
      var entry = outcome().WARNING_KEYS[code];
      addLine(
        body,
        entry ? t(entry[0], entry[1]) : t("office-save-warning-unknown", "Warning: {code}", { code: code }),
        "is-warn"
      );
    });
    if (remaining > 0) {
      addLine(body, t("office-save-more-warnings", "and {count} more warning(s)", { count: remaining }), "is-warn");
    }

    addLine(body, warningLine(state), "is-warn");
    if (state.message) addLine(body, state.message, null);

    host.hidden = false;
    return state;
  }

  function resolveHost(opts) {
    var options = opts || {};
    var host = findHost(options);
    if (host) return host;
    /* #4137 — no document-wide fallback inside the desktop shell: if the app's
     * window was closed while the save was in flight, the response is stale. */
    var root = windowRoot(options.app, options.root);
    if (!root && options.app && desktopShell()) return null;
    var id = options.hostId || HOST_ID;
    host = document.createElement("div");
    host.id = root && options.app && safeAppId(options.app) ? id + "-" + options.app : id;
    host.setAttribute(HOST_ATTR, "1");
    if (options.app && safeAppId(options.app)) host.setAttribute(APP_ATTR, String(options.app));
    host.className = "gb-office-save";
    host.setAttribute("role", "status");
    host.setAttribute("aria-live", "polite");
    host.hidden = true;
    var target = root || document.body;
    if (target) target.appendChild(host);
    return host;
  }

  function show(input, opts) {
    var options = opts || {};
    if (!outcome()) return null;
    if (options.root && options.root.nodeType === 1 && options.root.isConnected === false) return null;
    var host = resolveHost(options);
    if (!host) return null;
    var state = outcome().normalize(input, options);
    return render(host, state, options);
  }

  function fromXhr(xhr, opts) {
    var options = opts || {};
    var body = null;
    try {
      body = xhr && xhr.responseText ? JSON.parse(xhr.responseText) : null;
    } catch (error) {
      body = null;
    }
    if (!body) body = {};
    if (xhr && xhr.status >= 400) {
      body.success = false;
      body.message = body.error || body.message || ("HTTP " + xhr.status);
    }
    return show(body, options);
  }

  function fromHeaders(headers, opts) {
    var options = opts || {};
    var get = function (name) {
      if (!headers) return null;
      if (typeof headers.get === "function") return headers.get(name);
      return headers[name] || null;
    };
    var warnings = get("x-gb-passthrough-warning-codes");
    var rawClassification = get("x-gb-artifact-metadata");
    var classification = null;
    try { classification = rawClassification ? JSON.parse(rawClassification) : null; } catch (error) { classification = null; }
    var body = {
      success: true,
      fidelity:
        get("x-gb-pptx-fidelity") || get("x-gb-xlsx-fidelity") || get("x-gb-docx-fidelity") || null,
      reason: get("x-gb-pptx-fidelity-reason") || get("x-gb-xlsx-fidelity-reason") || null,
      cells_preserved: get("x-gb-cells-preserved"),
      cells_reemitted: get("x-gb-cells-reemitted"),
      passthrough_warning_count: get("x-gb-passthrough-warnings"),
      warnings: warnings ? String(warnings).split(",") : [],
      classification: classification,
      message: null
    };
    if (body.reason === "none") body.reason = null;
    return show(body, Object.assign({ kind: "export" }, options));
  }

  window.GBOfficeSaveNotice = {
    HOST_ID: HOST_ID,
    HOST_ATTR: HOST_ATTR,
    APP_ATTR: APP_ATTR,
    show: show,
    fromXhr: fromXhr,
    fromHeaders: fromHeaders,
    render: render,
    /* #4137 — callers that must clear or inspect their own window's host
     * (Docs' conflict receipt) resolve it through the same app routing. */
    findHost: findHost,
    windowRoot: windowRoot
  };
})();

"use strict";

// #3672 — closing the Slides window used to drop a deck write that was still
// in flight. Track every deck mutation, flush the deferred ones (title and
// animation/order edits), then ask through GBModal before discarding anything
// the server did not accept. The desktop shell blocks native dialogs, so this
// path must never fall back to one.
(function (window) {
  var doc = window.document;
  if (!doc || typeof doc.querySelector !== "function") return;

  var state = window.__gbSlidesCloseState;
  if (!state) {
    state = window.__gbSlidesCloseState = {
      pending: 0,
      failures: 0,
      // #4140 — the last save did not name a durable object (local-only deck).
      notPersisted: false,
      lastSaveBody: null,
      quiesce: Promise.resolve(),
      titleDirty: false,
      conflict: null,
      fetchTracked: false,
      htmxTracked: false,
      htmxWaiters: [],
      root: null,
      title: null
    };
  }
  if (state.conflict === undefined) state.conflict = null;
  if (typeof state.notPersisted !== "boolean") state.notPersisted = false;
  if (state.lastSaveBody === undefined) state.lastSaveBody = null;
  if (state.revision === undefined) state.revision = null;
  if (state.conflictContext === undefined) state.conflictContext = null;
  if (state.conflictDraft === undefined) state.conflictDraft = null;
  var persistEpoch = 0;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function defaultTitle() {
    return t("slides-default-title", "Untitled Presentation");
  }

  function validDeckId(id) {
    var value = String(id || "").trim();
    return value && value !== "current" && value !== "new" ? value : "";
  }

  function deckId() {
    if (typeof window.getSlidesPresentationId === "function") {
      var presented = validDeckId(window.getSlidesPresentationId());
      if (presented) return presented;
    }
    return validDeckId(window.__SLIDES_PRESENTATION_ID);
  }

  function root() {
    if (state.root && state.root.isConnected !== false) return state.root;
    state.root = doc.querySelector('[data-gb-app="slides"]');
    return state.root;
  }

  function titleInput() {
    var app = root();
    if (!app) return null;
    if (state.title && app.contains && app.contains(state.title)) return state.title;
    state.title = app.querySelector("#presTitle");
    return state.title;
  }

  function requestUrl(input) {
    return typeof input === "string" ? input : (input && input.url) || "";
  }

  function isSaveRequest(url) {
    return /\/api\/slides\/save(?:[/?]|$)/.test(String(url || ""));
  }

  function statusRegion() {
    var app = root();
    if (!app || typeof app.querySelector !== "function") return null;
    return app.querySelector("#saveStatus") || app.querySelector("#slides-tools-status");
  }

  /* #4140 — a save is durable only when the server names the object it wrote.
   * A `success: true` model-only receipt without a target used to be rendered
   * as "Saved" while the deck stayed local; it is a refusal here. #4700:
   * `not_written` means the deck JSON was stored but the PowerPoint write-back
   * failed; it is not durable for closing or export, so the editor stays open
   * with the retry/conflict path instead of clearing dirtiness. */
  function isDurableSave(body) {
    if (!body || body.success === false || body.ok === false) return false;
    if (body.fidelity === "not_written") return false;
    if (body.reason === "text_patch_failed") return false;
    if (body.durable === true || body.server_id || body.serverId) return true;
    var target = body.target || body.save_target;
    if (target && (target.path || target.bucket)) return true;
    var writeBack = body.write_back;
    return !!(writeBack && writeBack.state === "ok" && (writeBack.path || writeBack.bucket));
  }

  function targetFromBody(body) {
    if (!body) return null;
    var target = body.target || body.save_target;
    if (!target && body.write_back && body.write_back.state === "ok") {
      target = {
        bucket: body.write_back.bucket,
        path: body.write_back.path,
        in_place: body.write_back.in_place === true
      };
    }
    if (!target || !(target.path || target.bucket)) return null;
    return {
      bucket: target.bucket || "",
      path: target.path || "",
      in_place: target.in_place === true
    };
  }

  function bodyFromXhr(xhr) {
    try {
      return xhr && xhr.responseText ? JSON.parse(xhr.responseText) : null;
    } catch {
      return null;
    }
  }

  // #4700 — the deck revision used by exports is the server's numeric
  // `updated_at` epoch millisecond: save responses publish it as
  // `model_revision`, and load responses carry the timestamp directly.
  function normalizeRevision(value) {
    var number = NaN;
    if (typeof value === "number") number = value;
    else if (typeof value === "string" && /^\d+$/.test(value.trim())) {
      number = Number(value.trim());
    }
    if (!isFinite(number) || number < 0) return null;
    return Math.floor(number);
  }

  function timestampRevision(value) {
    var numeric = normalizeRevision(value);
    if (numeric !== null) return numeric;
    if (typeof value !== "string" || !value.trim()) return null;
    var millis = Date.parse(value);
    if (!isFinite(millis) || millis < 0) return null;
    return Math.floor(millis);
  }

  function revisionOf(value) {
    if (value && typeof value === "object") {
      var direct = normalizeRevision(value.model_revision);
      if (direct !== null) return direct;
      if (value.updated_at !== undefined) return timestampRevision(value.updated_at);
      return null;
    }
    if (typeof value === "string") return timestampRevision(value);
    return normalizeRevision(value);
  }

  function currentRevision() {
    var meta = deckMeta();
    var fromMeta = normalizeRevision(meta && meta.revision);
    if (fromMeta !== null) return fromMeta;
    return normalizeRevision(state.revision);
  }

  function rememberRevision(value) {
    var revision = revisionOf(value);
    if (revision === null) return null;
    state.revision = revision;
    var meta = deckMeta();
    if (meta) meta.revision = revision;
    return revision;
  }

  /* #4201 — source-version conflicts must offer a choice instead of looking
   * like a clean "Saved" receipt. The server attaches the typed SourceConflict
   * either under `conflict` (save) or as the typed 409 body (reopen/import). */
  function conflictFromBody(body) {
    if (!body || typeof body !== "object") return null;
    var conflict = body.conflict;
    if (!conflict && (body.code === "source_changed_conflict" ||
        body.code === "source_version_conflict")) {
      conflict = body;
    }
    if (!conflict || typeof conflict !== "object") return null;
    if (!conflict.code && !conflict.message &&
        !(conflict.options && conflict.options.length)) return null;
    return conflict;
  }

  function writeHeaders(extra) {
    var headers = (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
      ? window.GBSidebarConvos.authHeaders()
      : {};
    headers = Object.assign({}, headers || {}, extra || {});
    if (typeof slidesCsrfHeaders === "function") headers = slidesCsrfHeaders(headers);
    else if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      var match = String(doc.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return headers;
  }

  function conflictDigest(value) {
    var text = String(value || "").trim();
    if (!text) return slidesTr("slides-conflict-unknown", "unknown");
    return text.length > 24 ? text.slice(0, 24) + "…" : text;
  }

  function newConflictId() {
    try {
      if (window.crypto && typeof window.crypto.randomUUID === "function") {
        return window.crypto.randomUUID();
      }
    } catch (_) { /* fall through to the random id */ }
    return "deck-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  }

  function refreshShellState() {
    try {
      if (typeof window.gbSlidesRefreshShellState === "function") {
        window.gbSlidesRefreshShellState();
      }
      if (typeof window.dispatchEvent === "function" &&
          typeof window.CustomEvent === "function") {
        window.dispatchEvent(new window.CustomEvent("gb:slides-save-state"));
      }
    } catch (_) { /* shell refresh is optional */ }
  }

  function closeConflictDialog() {
    var existing = doc.querySelector("[data-slides-conflict-dialog]");
    if (existing && existing.parentNode) existing.parentNode.removeChild(existing);
    state.conflict = null;
    state.conflictContext = null;
    state.conflictDraft = null;
  }

  function confirmReload() {
    var message = slidesTr("confirm-discard-changes",
      "You have unsaved changes. Are you sure you want to discard them?");
    var title = t("window-unsaved", "Unsaved changes");
    var confirmLabel = slidesTr("slides-conflict-reload-action", "Reload from Drive");
    var cancelLabel = t("action-cancel", "Cancel");
    var modal = window.GBModal;
    if (modal && typeof modal.confirm === "function") {
      return new Promise(function (resolve) {
        var answered = false;
        function finish(value) {
          if (answered) return;
          answered = true;
          resolve(value === true);
        }
        var result = modal.confirm(message, {
          title: title,
          confirmLabel: confirmLabel,
          cancelLabel: cancelLabel
        }, function () { finish(true); }, function () { finish(false); });
        if (result && typeof result.then === "function") {
          result.then(function (value) { finish(value === true); }, function () { finish(false); });
        }
      });
    }
    if (typeof window.confirm === "function") {
      try { return Promise.resolve(window.confirm(message) === true); } catch (_) { /* fall through */ }
    }
    return Promise.resolve(true);
  }

  function reloadFromDrive(conflict, context) {
    return confirmReload().then(function (confirmed) {
      if (!confirmed) return { cancelled: true };
      var bucket = (conflict && conflict.bucket) || (context && context.bucket) || "";
      var path = (conflict && conflict.path) || (context && context.path) || "";
      if (!path) {
        return Promise.reject(new Error(slidesTr("slides-conflict-no-source",
          "No Drive source is available to reload.")));
      }
      var fileName = String(path).split("/").pop() || "presentation.pptx";
      return window.fetch("/api/files/download-inline", {
        method: "POST",
        credentials: "same-origin",
        headers: writeHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ bucket: bucket, path: path, scope: "bot" })
      }).then(function (response) {
        if (!response.ok) {
          throw new Error(slidesTr("slides-conflict-download-failed",
            "Could not download the latest Drive file ({status}).", { status: response.status }));
        }
        return response.blob();
      }).then(function (blob) {
        var form = new FormData();
        form.append("file", blob, fileName);
        // No bucket/path here: reload as a clean new presentation and keep the
        // edited deck (and its pending work) in the library instead of losing it.
        form.append("source_kind", "device");
        return window.fetch("/api/slides/import", {
          method: "POST",
          credentials: "same-origin",
          headers: writeHeaders({}),
          body: form
        });
      }).then(function (response) {
        return response.json().catch(function () { return null; }).then(function (body) {
          if (!response.ok || !body || !body.id) {
            var error = new Error((body && (body.error || body.message)) ||
              slidesTr("slides-conflict-reload-failed", "Could not reload the Drive file."));
            error.body = body;
            throw error;
          }
          return body;
        });
      }).then(function (presentation) {
        var newId = presentation.id;
        var notice = slidesTr("slides-conflict-reloaded-copy",
          "Reloaded the latest Drive copy as a new presentation. Your earlier edited presentation was kept in your library.");
        var options = {
          fallbackFile: fileName,
          status: notice,
          source: { kind: "drive", file: path, bucket: bucket, path: path },
          persisted: true,
          notice: notice
        };
        if (typeof window.applyOpenedDeck === "function") {
          window.applyOpenedDeck(presentation, newId, options);
        } else if (typeof window.gbSlidesOpenDeck === "function") {
          window.gbSlidesOpenDeck(newId);
        }
        return { id: newId, path: path };
      });
    });
  }

  function applyPendingElementEdit(slides, payload) {
    if (!Array.isArray(slides) || !payload || typeof payload !== "object") return slides;
    var elementId = payload.element_id;
    if (!elementId) return slides;
    var index = Number(payload.slide_index);
    if (!isFinite(index) || index < 0) index = 0;
    var slide = slides[index];
    if (!slide || !Array.isArray(slide.elements)) return slides;
    var element = null;
    for (var i = 0; i < slide.elements.length; i += 1) {
      if (slide.elements[i] && slide.elements[i].id === elementId) {
        element = slide.elements[i];
        break;
      }
    }
    if (!element) return slides;
    ["x", "y", "width", "height", "rotation"].forEach(function (key) {
      if (typeof payload[key] === "number" && isFinite(payload[key])) element[key] = payload[key];
    });
    if (typeof payload.text === "string") {
      element.content = element.content || {};
      element.content.text = payload.text;
    }
    if (payload.style && typeof payload.style === "object") {
      element.style = Object.assign({}, element.style || {}, payload.style);
    }
    return slides;
  }

  function conflictDraftForCopy(newId, name) {
    var draft = state.conflictDraft;
    if (draft && Array.isArray(draft.slides) && draft.slides.length) {
      return { slides: draft.slides };
    }
    if (typeof window.gbSlidesCaptureDeckPayload === "function") {
      try {
        var captured = window.gbSlidesCaptureDeckPayload(newId, name);
        if (captured && Array.isArray(captured.slides)) return { slides: captured.slides };
      } catch (_) { /* fall through to the server deck */ }
    }
    return null;
  }

  function saveMyCopy(conflict, context) {
    var sourceId = (context && context.deckId) ||
      (conflict && conflict.presentation_id) || deckId();
    if (!sourceId) {
      return Promise.reject(new Error(slidesTr("slides-conflict-no-presentation",
        "No presentation is available to copy.")));
    }
    return window.fetch("/api/slides/" + encodeURIComponent(sourceId), {
      method: "GET",
      credentials: "same-origin",
      headers: writeHeaders({})
    }).then(function (response) {
      if (!response.ok) {
        throw new Error(slidesTr("slides-conflict-copy-read-failed",
          "Could not read the presentation to copy it ({status}).", { status: response.status }));
      }
      return response.json();
    }).then(function (deck) {
      var newId = newConflictId();
      var baseName = (deck && deck.name) ||
        (titleInput() && titleInput().value) || defaultTitle();
      if (baseName === "Untitled Presentation") baseName = defaultTitle();
      var name = baseName + slidesTr("slides-conflict-copy-suffix", " (copy)");
      var draft = conflictDraftForCopy(newId, name);
      var slides = draft && draft.slides;
      if (!slides) slides = deck && deck.slides;
      var local = state.conflictContext || context;
      if (slides && local && local.payload) {
        slides = applyPendingElementEdit(slides, local.payload);
      }
      if (!slides && typeof window.gbSlidesCaptureDeckPayload === "function") {
        var captured = window.gbSlidesCaptureDeckPayload(newId, name);
        slides = captured && captured.slides;
      }
      var payload = { id: newId, name: name, slides: slides };
      if (deck && deck.theme) payload.theme = deck.theme;
      return window.fetch("/api/slides/save", {
        method: "POST",
        credentials: "same-origin",
        headers: writeHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(payload)
      }).then(function (response) {
        return response.json().catch(function () { return null; }).then(function (body) {
          if (!response.ok || !body || !isDurableSave(body) || conflictFromBody(body)) {
            var error = new Error((body && (body.error || body.message)) ||
              slidesTr("slides-conflict-copy-save-failed", "Could not save the copy."));
            error.body = body;
            throw error;
          }
          return { id: newId, name: name };
        });
      });
    }).then(function (copy) {
      if (typeof window.gbSlidesOpenDeck === "function") window.gbSlidesOpenDeck(copy.id);
      else if (typeof window.loadDeckById === "function") window.loadDeckById(copy.id);
      return copy;
    });
  }

  function noteMutationConflict(conflict, context) {
    if (!conflict) return null;
    context = context || {};
    state.conflict = conflict;
    state.conflictContext = context;
    state.notPersisted = true;
    state.titleDirty = true;
    state.lastError = { status: 409, body: context.body || conflict };
    if (context.draft && Array.isArray(context.draft.slides)) {
      state.conflictDraft = context.draft;
    } else if (typeof window.gbSlidesCaptureDeckPayload === "function") {
      try {
        var captured = window.gbSlidesCaptureDeckPayload(deckId() || "draft");
        if (captured && Array.isArray(captured.slides) && captured.slides.length) {
          state.conflictDraft = captured;
        }
      } catch (_) { /* context payload still preserves the local edit */ }
    }
    refreshShellState();
    return showConflict(conflict, context);
  }

  function showConflict(conflict, context) {
    if (!conflict || typeof doc.createElement !== "function") return null;
    context = context || {};
    state.conflict = conflict;
    if (context.origin === "element" || context.origin === "mutation") {
      state.notPersisted = true;
      state.titleDirty = true;
      state.lastError = { status: 409, body: context.body || conflict };
      state.conflictContext = context;
      refreshShellState();
    }
    var existing = doc.querySelector("[data-slides-conflict-dialog]");
    if (existing && existing.parentNode) existing.parentNode.removeChild(existing);
    var host = doc.createElement("div");
    host.className = "sl-conflict-dialog";
    host.setAttribute("data-slides-conflict-dialog", "1");
    host.setAttribute("data-conflict-code", String(conflict.code || ""));
    host.setAttribute("role", "alertdialog");
    host.setAttribute("aria-modal", "true");
    host.setAttribute("aria-labelledby", "gbSlidesConflictTitle");
    host.style.cssText = "position:fixed;inset:0;display:flex;align-items:center;justify-content:center;" +
      "background:color-mix(in srgb, var(--id-ink, #111) 50%, transparent);z-index:1300;padding:16px;";
    var box = doc.createElement("div");
    box.style.cssText = "background:var(--id-surface-solid,#fff);color:var(--id-text,#111);padding:18px;" +
      "border-radius:var(--id-radius-md,8px);max-width:540px;width:100%;display:flex;flex-direction:column;" +
      "gap:10px;box-shadow:var(--id-shadow-float,0 8px 24px rgba(0,0,0,.25));";
    var heading = doc.createElement("h3");
    heading.id = "gbSlidesConflictTitle";
    heading.style.cssText = "margin:0;font-size:16px;";
    heading.textContent = slidesTr("slides-conflict-title", "Drive file changed");
    var message = doc.createElement("p");
    message.style.cssText = "margin:0;line-height:1.45;";
    message.textContent = conflict.message || slidesTr("slides-conflict-message",
      "The Drive file changed since this presentation was opened. Choose how to continue — no version is discarded.");
    var where = [conflict.bucket, conflict.path].filter(Boolean).join("/");
    var summary = doc.createElement("div");
    summary.style.cssText = "font-size:12px;color:var(--id-muted,#555);line-height:1.45;";
    if (where) {
      summary.textContent = slidesTr("slides-conflict-source", "Drive source: {path}", { path: where });
    }
    var review = doc.createElement("div");
    review.setAttribute("data-slides-conflict-review", "1");
    review.hidden = true;
    review.style.cssText = "font-size:12px;line-height:1.5;background:var(--id-surface-alt,#f6f6f6);" +
      "border-radius:var(--id-radius-sm,6px);padding:10px;display:flex;flex-direction:column;gap:4px;";
    function detailLine(label, value) {
      if (!value) return;
      var line = doc.createElement("div");
      var strong = doc.createElement("strong");
      strong.textContent = label + ": ";
      var span = doc.createElement("span");
      span.textContent = value;
      line.appendChild(strong);
      line.appendChild(span);
      review.appendChild(line);
    }
    detailLine(slidesTr("slides-conflict-review-edits", "Your edits"),
      conflict.pending_edits
        ? slidesTr("slides-conflict-pending", "kept in this presentation until you choose")
        : slidesTr("slides-conflict-clean", "no pending edits recorded"));
    detailLine(slidesTr("slides-conflict-review-opened", "Opened digest"),
      conflictDigest(conflict.stored_digest || conflict.stored_version || conflict.stored_etag));
    detailLine(slidesTr("slides-conflict-review-drive", "Drive digest"),
      conflictDigest(conflict.incoming_digest || conflict.incoming_version || conflict.incoming_etag));
    if (conflict.stored_version) {
      detailLine(slidesTr("slides-conflict-opened-version", "Opened version"), String(conflict.stored_version));
    }
    if (conflict.incoming_version) {
      detailLine(slidesTr("slides-conflict-drive-version", "Drive version"), String(conflict.incoming_version));
    }
    if (where) detailLine(slidesTr("slides-conflict-path", "Drive path"), where);
    var feedback = doc.createElement("div");
    feedback.setAttribute("data-slides-conflict-feedback", "1");
    feedback.setAttribute("role", "status");
    feedback.setAttribute("aria-live", "polite");
    feedback.style.cssText = "font-size:12px;color:var(--id-danger-text,#b00020);min-height:16px;";
    var actions = doc.createElement("div");
    actions.style.cssText = "display:flex;gap:8px;flex-wrap:wrap;align-items:center;";
    var options = Array.isArray(conflict.options) && conflict.options.length
      ? conflict.options
      : ["review_changes", "reload_from_drive", "save_my_copy"];
    var labels = {
      review_changes: slidesTr("slides-conflict-review-action", "Review changes"),
      reload_from_drive: slidesTr("slides-conflict-reload-action", "Reload from Drive"),
      save_my_copy: slidesTr("slides-conflict-save-copy-action", "Save my copy")
    };
    var buttons = [];
    function setBusy(busy) {
      buttons.forEach(function (button) { button.disabled = !!busy; });
    }
    function addAction(action, label) {
      var button = doc.createElement("button");
      button.type = "button";
      button.setAttribute("data-conflict-action", action);
      button.textContent = label;
      var primary = action === "reload_from_drive" || action === "save_my_copy";
      button.style.cssText = "min-height:44px;min-width:44px;padding:8px 12px;cursor:pointer;" +
        "border-radius:var(--id-radius-sm,6px);" +
        (primary
          ? "border:1px solid var(--id-accent,#2563eb);background:var(--id-accent,#2563eb);color:#fff;"
          : "border:1px solid var(--id-line,#ccc);background:transparent;color:var(--id-text,#111);");
      button.addEventListener("click", function () {
        if (action === "review_changes") {
          review.hidden = !review.hidden;
          button.setAttribute("aria-expanded", review.hidden ? "false" : "true");
          if (!review.hidden) feedback.textContent = "";
          return;
        }
        if (action === "dismiss") {
          closeConflictDialog();
          return;
        }
        setBusy(true);
        feedback.textContent = action === "reload_from_drive"
          ? slidesTr("slides-conflict-reloading", "Reloading the latest Drive copy…")
          : slidesTr("slides-conflict-saving-copy", "Saving your edits as a new copy…");
        var task = action === "reload_from_drive"
          ? reloadFromDrive(conflict, context)
          : saveMyCopy(conflict, context);
        task.then(function (result) {
          if (result && result.cancelled) {
            setBusy(false);
            feedback.textContent = "";
            return;
          }
          closeConflictDialog();
          var msg = action === "reload_from_drive"
            ? slidesTr("slides-conflict-reloaded",
              "Reloaded the latest Drive copy. Your earlier edited presentation was kept in your library.")
            : slidesTr("slides-conflict-copy-saved",
              "Saved your edits as a new presentation copy.");
          var scope = typeof window.slidesScope === "function" ? window.slidesScope() : doc;
          if (typeof window.openedDeckStatus === "function") window.openedDeckStatus(msg, scope);
          if (window.GBToasts && typeof window.GBToasts.show === "function") {
            window.GBToasts.show(slidesTr("slides-title", "Slides"), msg, "success");
          }
        }, function (error) {
          setBusy(false);
          feedback.textContent = (error && error.message) ||
            slidesTr("slides-conflict-action-failed",
              "The action could not be completed — your edits are still kept.");
        });
      });
      buttons.push(button);
      actions.appendChild(button);
    }
    ["review_changes", "reload_from_drive", "save_my_copy"].forEach(function (action) {
      if (options.indexOf(action) !== -1 && labels[action]) addAction(action, labels[action]);
    });
    addAction("dismiss", slidesTr("slides-conflict-dismiss", "Not now"));
    box.appendChild(heading);
    box.appendChild(message);
    box.appendChild(summary);
    box.appendChild(review);
    box.appendChild(feedback);
    box.appendChild(actions);
    host.appendChild(box);
    var mount = root() || doc.body;
    if (mount && typeof mount.appendChild === "function") mount.appendChild(host);
    else if (doc.body) doc.body.appendChild(host);
    var first = actions.querySelector("button");
    if (first && typeof first.focus === "function") {
      try { first.focus(); } catch (_) { /* focus is optional */ }
    }
    return host;
  }

  function deckMeta() {
    return typeof window.gbSlidesDeckMeta === "function" ? window.gbSlidesDeckMeta() : null;
  }

  function noteDurableSave(body) {
    state.lastSaveBody = body;
    if (!isDurableSave(body)) return;
    rememberRevision(body);
    state.notPersisted = false;
    var meta = deckMeta();
    if (meta) {
      var target = targetFromBody(body);
      if (target) meta.saveTarget = target;
      meta.persisted = true;
      if (!meta.id) meta.id = deckId();
      if (typeof window.gbSlidesUpdateDeckHeader === "function") {
        window.gbSlidesUpdateDeckHeader();
      }
    }
  }

  function persistDeck(payload, epoch) {
    var headers = writeHeaders({ "Content-Type": "application/json" });
    return window.fetch("/api/slides/save", {
      method: "POST",
      credentials: "same-origin",
      headers: headers,
      body: JSON.stringify(payload)
    }).then(function (response) {
      return response.json().catch(function () { return null; }).then(function (body) {
        if (!response.ok) {
          var error = new Error((body && (body.error || body.message)) || "save failed");
          error.status = response.status;
          error.body = body || {};
          error.code = body && body.code;
          error.notPersisted = true;
          throw error;
        }
        if (epoch !== undefined && epoch !== persistEpoch) {
          var stale = new Error("presentation changed");
          stale.stale = true;
          throw stale;
        }
        var conflict = conflictFromBody(body);
        if (conflict) {
          state.lastSaveBody = body;
          showConflict(conflict, {
            origin: "save",
            deckId: (body && body.id) || deckId(),
            body: body
          });
          if (isDurableSave(body)) {
            noteDurableSave(body);
            state.titleDirty = false;
            state.notPersisted = false;
            return body;
          }
          // #4700 — a source-version conflict is not a durable save: keep the
          // pending edits dirty and never let close/export treat it as saved.
          state.titleDirty = true;
          state.notPersisted = true;
          var conflictError = new Error(
            (body && (body.message || body.error)) || "presentation changed on Drive");
          conflictError.status = response.status;
          conflictError.body = body || {};
          conflictError.code = body && body.code;
          conflictError.notPersisted = true;
          throw conflictError;
        }
        if (!isDurableSave(body)) {
          var refused = new Error("presentation not persisted");
          refused.notPersisted = true;
          refused.status = response.status || 200;
          refused.body = body || {};
          throw refused;
        }
        noteDurableSave(body);
        state.titleDirty = false;
        state.notPersisted = false;
        return body;
      });
    });
  }

  /// #4197 — commands that require a durable deck call this first: an already
  /// saved deck flushes pending edits; a local deck asks for a destination and
  /// only then writes one object, sharing concurrent requests per deck.
  function resetPersistence() {
    persistEpoch += 1;
    persistInFlight = null;
    state.notPersisted = false;
    state.titleDirty = false;
    state.lastSaveBody = null;
    state.lastError = null;
    state.failures = 0;
    state.revision = null;
    state.conflict = null;
    state.conflictContext = null;
    state.conflictDraft = null;
    var meta = deckMeta();
    if (meta) meta.revision = null;
  }

  function markEdited() {
    persistEpoch += 1;
    state.titleDirty = true;
  }

  async function ensurePersisted(options) {
    options = options || {};
    var id = deckId();
    var meta = deckMeta();
    var local = (meta && meta.persisted === false) ||
      (!meta && state.notPersisted) ||
      (typeof window.gbSlidesDeckIsLocal === "function" && window.gbSlidesDeckIsLocal());
    if (!local && id) {
      await flush();
      if (state.notPersisted || state.titleDirty || state.pending > 0 || state.failures > 0) {
        var failure = saveFailure(state.lastError || { status: 0 }, options.purpose);
        clearSaveStatus();
        return failure;
      }
      return {
        ok: true,
        id: id,
        target: targetFromBody(state.lastSaveBody) || (meta && meta.saveTarget) || null,
        revision: currentRevision()
      };
    }
    if (persistInFlight) return persistInFlight;
    var epoch = persistEpoch;
    var startedDeck = id;
    var task = (async function () {
      try {
        // Let already in-flight deck writes settle, but never start a title
        // save before the user confirms the destination (that would create a
        // Drive file silently).
        while (state.pending > 0) await state.quiesce;
        if (epoch !== persistEpoch) {
          return { ok: false, cancelled: true, reason: "stale" };
        }
        var destinationOk = await confirmSaveDestination(
          id || slidesTr("slides-deck-unsaved-title", "presentation")
        );
        if (epoch !== persistEpoch) {
          return { ok: false, cancelled: true, reason: "stale" };
        }
        if (!destinationOk) {
          return { ok: false, cancelled: true, reason: "cancelled" };
        }
        if (!id) {
          if (typeof window.getSlidesPresentationId === "function") {
            id = validDeckId(window.getSlidesPresentationId());
          }
          if (!id) {
            return {
              ok: false, reason: "missing_id", retryable: false,
              message: slidesTr("slides-save-failed-action",
                "The presentation could not be saved. Your edits are kept — try again.")
            };
          }
        }
        if (startedDeck && deckId() && deckId() !== startedDeck) {
          return { ok: false, cancelled: true, reason: "stale" };
        }
        var payload = buildDeckPayload(id);
        var body = await persistDeck(payload, epoch);
        if (epoch !== persistEpoch) {
          return { ok: false, cancelled: true, reason: "stale" };
        }
        var savedId = (body && body.id) || id;
        var target = targetFromBody(body);
        var revision = rememberRevision(body);
        var current = deckMeta();
        if (current) {
          current.id = savedId;
          current.persisted = true;
          if (target) current.saveTarget = target;
          if (revision !== null) current.revision = revision;
          if (typeof pointDeckAt === "function") pointDeckAt(savedId);
          if (typeof window.gbSlidesUpdateDeckHeader === "function") {
            window.gbSlidesUpdateDeckHeader();
          }
        }
        return {
          ok: true,
          id: savedId,
          target: target,
          revision: revision !== null ? revision : currentRevision()
        };
      } catch (error) {
        if (error && error.stale) {
          return { ok: false, cancelled: true, reason: "stale" };
        }
        var mapped = saveFailure(error, options.purpose);
        state.notPersisted = true;
        state.titleDirty = true;
        return mapped;
      } finally {
        if (persistInFlight === task) persistInFlight = null;
      }
    })();
    persistInFlight = task;
    return task;
  }

  /// #4245 — explicit ordinary Save (button and Ctrl/Cmd+S). It flushes the
  /// title/animation/filmstrip queues, then writes the current deck through
  /// the same durable-save path as close/export. A local deck still asks for
  /// its destination first; any refusal or missing persisted layer returns
  /// false and keeps the dirty editor open instead of claiming Saved.
  async function saveNow(options) {
    options = options || {};
    var purpose = options.purpose || "save";
    var meta = deckMeta();
    var id = deckId();
    var local = (meta && meta.persisted === false) || !id || state.notPersisted ||
      (typeof window.gbSlidesDeckIsLocal === "function" && window.gbSlidesDeckIsLocal());
    if (local) {
      var ensured = await ensurePersisted({ purpose: purpose });
      if (ensured && ensured.ok) {
        clearSaveStatus();
        refreshShellState();
        if (window.GBOfficeSaveNotice && state.lastSaveBody) {
          window.GBOfficeSaveNotice.show(state.lastSaveBody, { app: "slides", dedupe: true });
        }
        return true;
      }
      if (ensured && !ensured.cancelled && ensured.message) {
        showFailureMessage(ensured.message, ensured.retryable, function () {
          saveNow({ purpose: purpose });
        });
      }
      return false;
    }
    await flush();
    if (state.conflict) return false;
    if (state.notPersisted || state.failures > 0 || !id) {
      var pendingFailure = saveFailure(state.lastError || { status: 0 }, purpose);
      showFailureMessage(pendingFailure.message, pendingFailure.retryable, function () {
        saveNow({ purpose: purpose });
      });
      return false;
    }
    var epoch = persistEpoch;
    try {
      var body = await persistDeck(buildDeckPayload(id), epoch);
      if (epoch !== persistEpoch) {
        return false;
      }
      clearSaveStatus();
      refreshShellState();
      if (window.GBOfficeSaveNotice && body) {
        window.GBOfficeSaveNotice.show(body, { app: "slides", dedupe: true });
      }
      return true;
    } catch (error) {
      state.notPersisted = true;
      state.titleDirty = true;
      if (!state.conflict) showSaveFailure(error, purpose);
      refreshShellState();
      return false;
    }
  }

  function slidesTr(key, fallback, params) {
    var text = t(key, fallback);
    if (text == null || text === key) text = fallback || key;
    if (params && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]))
          .split("{ $" + name + " }").join(String(params[name]));
      });
    }
    return text;
  }

  function saveFailure(error, purpose) {
    var body = (error && error.body) || {};
    var status = error && error.status ? error.status : 0;
    var code = (error && error.code) || body.code || "";
    if (!status) {
      return {
        ok: false, reason: "offline", retryable: true,
        message: slidesTr("slides-save-offline",
          "You appear to be offline. Your edits are still on this device — reconnect and try again.")
      };
    }
    if (status === 401 || status === 403) {
      return {
        ok: false, reason: "denied", retryable: false,
        message: slidesTr("slides-save-denied",
          "You do not have permission to save this presentation. Nothing was overwritten.")
      };
    }
    if (code === "slides_save_unavailable" || status >= 500 || status === 408 || status === 429) {
      return {
        ok: false, reason: "temporary", retryable: true,
        message: slidesTr("slides-save-unavailable",
          "Presentation storage is temporarily unavailable. Your edits are safe here — try again.")
      };
    }
    if (status === 404) {
      return {
        ok: false, reason: "deleted", retryable: false,
        message: slidesTr("slides-save-not-found",
          "This presentation is no longer available. Your edits are kept here — choose a destination to save a new copy.")
      };
    }
    return {
      ok: false, reason: "failed", retryable: true,
      message: slidesTr("slides-save-failed-action",
        "The presentation could not be saved. Your edits are kept — try again.")
    };
  }

  function showFailureMessage(message, retry, retryFn) {
    var host = statusRegion();
    if (!host) return;
    host.textContent = message || "";
    host.hidden = false;
    var stale = host.querySelector && host.querySelector(".save-status-retry");
    if (stale && stale.parentNode) stale.parentNode.removeChild(stale);
    if (!retry || typeof doc.createElement !== "function") return;
    var button = doc.createElement("button");
    button.type = "button";
    button.className = "save-status-retry";
    button.textContent = t("slides-present-notes-retry", "Try again");
    button.style.minHeight = "44px";
    button.style.minWidth = "44px";
    button.addEventListener("click", function () { retryFn(); });
    host.appendChild(button);
  }

  function showSaveFailure(error, purpose) {
    var result = saveFailure(error, purpose);
    showFailureMessage(result.message, result.retryable, function () {
      saveNow({ purpose: purpose });
    });
    return result;
  }

  function confirmSaveDestination(id) {
    var title = slidesTr("slides-save-continue-title", "Save presentation to continue");
    var message = slidesTr("slides-save-continue-body",
      "This presentation is only on this device. Destination: your Drive presentations folder. Save it and continue?");
    var confirmLabel = slidesTr("slides-save-and-continue", "Save and continue");
    var cancelLabel = t("action-cancel", "Cancel");
    var modal = window.GBModal;
    if (modal && typeof modal.confirm === "function") {
      return new Promise(function (resolve) {
        var answered = false;
        function finish(value) {
          if (answered) return;
          answered = true;
          resolve(value === true);
        }
        var result = modal.confirm(message, {
          title: title,
          confirmLabel: confirmLabel,
          cancelLabel: cancelLabel,
          destination: id ? ("presentations/" + id + ".json") : ""
        }, function () { finish(true); }, function () { finish(false); });
        if (result && typeof result.then === "function") {
          result.then(function (value) { finish(value === true); }, function () { finish(false); });
        }
      });
    }
    // The desktop shell blocks native dialogs; use a small task dialog in the
    // Slides window when no shared modal stub is available.
    var scope = root() || doc;
    if (!scope || typeof doc.createElement !== "function" || typeof scope.appendChild !== "function") {
      return Promise.resolve(false);
    }
    return new Promise(function (resolve) {
      var answered = false;
      var host = doc.createElement("div");
      host.className = "sl-save-continue-dialog";
      host.setAttribute("role", "dialog");
      host.setAttribute("aria-modal", "true");
      host.setAttribute("aria-label", title);
      host.style.cssText = "position:fixed;inset:0;display:flex;align-items:center;justify-content:center;" +
        "background:color-mix(in srgb, var(--id-ink) 50%, transparent);z-index:1000;";
      var box = doc.createElement("div");
      box.style.cssText = "background:var(--id-surface-solid);color:var(--id-text);padding:16px;" +
        "border-radius:var(--id-radius-md);max-width:420px;display:flex;flex-direction:column;gap:10px;";
      var heading = doc.createElement("h3");
      heading.textContent = title;
      var body = doc.createElement("p");
      body.textContent = message;
      var actions = doc.createElement("div");
      actions.style.cssText = "display:flex;gap:8px;justify-content:flex-end;";
      var cancel = doc.createElement("button");
      cancel.type = "button";
      cancel.textContent = cancelLabel;
      cancel.style.minHeight = "44px";
      var confirm = doc.createElement("button");
      confirm.type = "button";
      confirm.textContent = confirmLabel;
      confirm.style.minHeight = "44px";
      function finish(value) {
        if (answered) return;
        answered = true;
        if (host.parentNode && host.parentNode.removeChild) host.parentNode.removeChild(host);
        resolve(value === true);
      }
      cancel.addEventListener("click", function () { finish(false); });
      confirm.addEventListener("click", function () { finish(true); });
      actions.appendChild(cancel);
      actions.appendChild(confirm);
      box.appendChild(heading);
      box.appendChild(body);
      box.appendChild(actions);
      host.appendChild(box);
      scope.appendChild(host);
      if (confirm.focus) confirm.focus();
    });
  }

  function buildDeckPayload(id) {
    if (typeof window.gbSlidesCaptureDeckPayload === "function") {
      return window.gbSlidesCaptureDeckPayload(id);
    }
    var input = titleInput();
    return {
      id: id,
      name: String((input && input.value) || "").trim() || defaultTitle(),
      slides: undefined
    };
  }

  var persistInFlight = null;

  function clearSaveStatus() {
    var host = statusRegion();
    if (!host) return;
    host.textContent = "";
    host.hidden = true;
  }

  // #3734 — a rename refused because the deck could not be read is not a
  // local-only deck: the server copy still exists, so the status names the
  // retryable read failure instead of "no server copy yet". The edited title
  // stays in the field and the save is posted again on retry.
  function markSaveRefused(body, status) {
    var readFailed = !!(body && body.code === "deck_read_failed");
    var denied = !readFailed && (status === 401 || status === 403 ||
      (body && body.code === "slides_acl_denied"));
    state.notPersisted = !readFailed;
    var host = statusRegion();
    if (!host) return;
    host.textContent = denied
      ? t(
          "slides-save-denied",
          "You do not have permission to save this presentation. Nothing was overwritten."
        )
      : readFailed
      ? t(
          "slides-deck-rename-retry",
          "Could not rename the presentation. Your edits were kept — try again."
        )
      : t(
          "slides-save-not-persisted",
          "Not saved — this presentation has no server copy yet. Your edits are kept; try again."
        );
    host.hidden = false;
    var stale = host.querySelector && host.querySelector(".save-status-retry");
    if (stale && stale.parentNode) stale.parentNode.removeChild(stale);
    var button = doc.createElement("button");
    button.type = "button";
    button.className = "save-status-retry";
    button.textContent = t("slides-present-notes-retry", "Try again");
    // 44 px touch target without changing the shared status style.
    button.style.minHeight = "44px";
    button.style.minWidth = "44px";
    button.addEventListener("click", function () { retrySave(); });
    host.appendChild(button);
  }

  function retrySave() {
    state.notPersisted = false;
    state.titleDirty = true;
    return flush().then(function () {
      if (!state.notPersisted && !state.titleDirty) {
        clearSaveStatus();
        if (window.GBOfficeSaveNotice && state.lastSaveBody) {
          window.GBOfficeSaveNotice.show(state.lastSaveBody, { app: "slides", dedupe: true });
        }
        return true;
      }
      return false;
    }, function () { return false; });
  }

  function isDeckWrite(input, init) {
    if (!input) return false;
    var url = requestUrl(input);
    if (!url || url.indexOf("/api/slides/") === -1) return false;
    var method = String((init && init.method) || (input && input.method) || "GET").toUpperCase();
    if (method === "GET" || method === "HEAD") return false;
    // Mutation routes only; reads, AI generation, exports and presentation
    // control do not change the deck and must not hold the window open.
    return /\/api\/slides\/(?:save|rename|delete|new|import|theme|transition|media|slide\/(?:add|delete|duplicate|reorder|notes)|element\/(?:add|update|delete))(?:[/?]|$)/.test(url);
  }

  function fail() {
    state.failures += 1;
  }

  function track(promise, url) {
    state.pending += 1;
    var saveRequest = isSaveRequest(url);
    var tracked = promise.then(function (response) {
      state.pending -= 1;
      // A refused save is reported by saveTitle/htmx with a retry action, not
      // as a generic failed deck write that a retry cannot clear (#4140).
      if (response && response.ok === false && !saveRequest) {
        fail();
        if (response.clone && typeof response.clone === "function") {
          try {
            response.clone().json().then(function (body) {
              var conflict = conflictFromBody(body);
              if (conflict) {
                noteMutationConflict(conflict, {
                  origin: "mutation",
                  deckId: deckId(),
                  body: body,
                  path: url
                });
              }
            }).catch(function () {});
          } catch (_) { /* response body unavailable */ }
        }
      }
      return response;
    }, function (error) {
      state.pending -= 1;
      if (!saveRequest) fail();
      throw error;
    });
    state.quiesce = state.quiesce.then(function () {
      return tracked.then(function () {}, function () {});
    });
    return tracked;
  }

  function installFetchTracker() {
    if (state.fetchTracked || typeof window.fetch !== "function") return;
    state.fetchTracked = true;
    var nativeFetch = window.fetch;
    window.fetch = function (input, init) {
      var promise;
      try {
        promise = nativeFetch.apply(window, arguments);
      } catch (error) {
        return Promise.reject(error);
      }
      var url = requestUrl(input);
      var deckWrite = isDeckWrite(input, init);
      // A deck mutation starts a newer edit epoch: an older in-flight save
      // response must not clear dirtiness or close the deck (#4700). Save
      // requests themselves are epoch-checked by persistDeck.
      if (deckWrite && !isSaveRequest(url)) persistEpoch += 1;
      return deckWrite ? track(promise, url) : promise;
    };
  }

  function htmxPath(detail) {
    return detail.path || (detail.pathInfo && detail.pathInfo.requestPath) ||
      (detail.elt && detail.elt.id === "presTitle" ? "/api/slides/save" : "");
  }

  function htmxMethod(detail) {
    if (detail.verb) return String(detail.verb).toUpperCase();
    var elt = detail.elt;
    if (elt && typeof elt.getAttribute === "function") {
      if (elt.getAttribute("hx-post")) return "POST";
      if (elt.getAttribute("hx-put")) return "PUT";
      if (elt.getAttribute("hx-patch")) return "PATCH";
      if (elt.getAttribute("hx-delete")) return "DELETE";
    }
    return "POST";
  }

  function installHtmxTracker() {
    if (state.htmxTracked || typeof doc.addEventListener !== "function") return;
    state.htmxTracked = true;
    doc.addEventListener("htmx:beforeRequest", function (event) {
      var detail = (event && event.detail) || {};
      if (!isDeckWrite(htmxPath(detail), { method: htmxMethod(detail) })) return;
      // htmx already owns the title write; do not duplicate it on close.
      if (htmxPath(detail) === "/api/slides/save") state.titleDirty = false;
      else persistEpoch += 1;
      state.pending += 1;
      var resolve;
      var done = new Promise(function (fulfil) { resolve = fulfil; });
      state.htmxWaiters.push(resolve);
      state.quiesce = state.quiesce.then(function () { return done; });
    });
    doc.addEventListener("htmx:afterRequest", function (event) {
      var detail = (event && event.detail) || {};
      if (!isDeckWrite(htmxPath(detail), { method: htmxMethod(detail) })) return;
      var path = htmxPath(detail);
      var saveRequest = path === "/api/slides/save";
      state.pending = Math.max(0, state.pending - 1);
      if (saveRequest) {
        var body = bodyFromXhr(detail.xhr);
        var conflict = conflictFromBody(body);
        if (conflict) {
          state.lastSaveBody = body;
          if (isDurableSave(body)) {
            noteDurableSave(body);
            state.titleDirty = false;
            state.notPersisted = false;
            clearSaveStatus();
          } else {
            state.titleDirty = true;
            state.lastError = {
              status: (detail.xhr && detail.xhr.status) || 0,
              body: body || {}
            };
            markSaveRefused(body, (detail.xhr && detail.xhr.status) || 0);
          }
          showConflict(conflict, { origin: "save", deckId: deckId(), body: body });
        } else if (detail.successful === false || !isDurableSave(body)) {
          // #4140 — a 4xx/5xx or a success receipt without an object identity
          // is "not saved": keep the title dirty and offer a retry.
          state.titleDirty = true;
          state.lastError = {
            status: (detail.xhr && detail.xhr.status) || 0,
            body: body || {}
          };
          markSaveRefused(body, state.lastError.status);
        } else {
          noteDurableSave(body);
          clearSaveStatus();
        }
      } else {
        var mutationBody = bodyFromXhr(detail.xhr);
        var mutationConflict = conflictFromBody(mutationBody);
        if (mutationConflict) {
          noteMutationConflict(mutationConflict, {
            origin: "mutation",
            deckId: deckId(),
            body: mutationBody,
            path: path
          });
        } else if (detail.successful === false) {
          fail();
        }
      }
      var resolve = state.htmxWaiters.shift();
      if (resolve) resolve();
    });
  }

  function saveTitle() {
    var input = titleInput();
    var id = deckId();
    if (!input || !id) {
      state.titleDirty = false;
      return Promise.resolve();
    }
    state.titleDirty = false;
    var headers = writeHeaders({ "Content-Type": "application/json" });
    return window.fetch("/api/slides/save", {
      method: "POST",
      credentials: "same-origin",
      headers: headers,
      body: JSON.stringify({
        id: id,
        action: "rename",
        name: String(input.value || "").trim() || defaultTitle()
      })
    }).then(function (response) {
      if (!response.ok) {
        // #3734 — keep the parsed refusal so the status can tell a retryable
        // deck read failure from a local-only deck.
        return response.json().catch(function () { return null; }).then(function (body) {
          var error = new Error("HTTP " + response.status);
          error.status = response.status;
          error.body = body;
          error.code = body && body.code;
          throw error;
        });
      }
      return response.json().catch(function () { return null; }).then(function (body) {
        var conflict = conflictFromBody(body);
        if (conflict) {
          if (isDurableSave(body)) {
            noteDurableSave(body);
            state.lastError = null;
          } else {
            state.titleDirty = true;
            state.lastError = { status: response.status, body: body || {} };
          }
          showConflict(conflict, { origin: "save", deckId: id, body: body });
          return response;
        }
        if (!isDurableSave(body)) {
          var error = new Error("presentation not persisted");
          error.notPersisted = true;
          error.body = body || {};
          throw error;
        }
        noteDurableSave(body);
        state.lastError = null;
        return response;
      });
    }, function (error) {
      state.titleDirty = true;
      throw error;
    }).catch(function (error) {
      // #3734/#4140 — a refused rename/save keeps the deck open with an
      // explicit status and a retry, never a silent close. A deck read failure
      // keeps the deck that already exists; only a local-only deck is
      // "not persisted".
      state.titleDirty = true;
      state.lastError = error || null;
      markSaveRefused(error && error.body, error && error.status);
      throw error;
    });
  }

  function flushAnimations() {
    var persistence = window.SlidesAnimationPersistence;
    if (!persistence) return;
    if (typeof persistence.flush === "function") {
      try {
        var pendingAnimation = persistence.flush();
        if (pendingAnimation && typeof pendingAnimation.catch === "function") pendingAnimation.catch(function () {});
      } catch {
        fail();
      }
      return;
    }
    if (typeof persistence.status === "function" && persistence.status() === "saving" &&
        typeof persistence.persistNow === "function") {
      persistence.persistNow();
    }
  }

  function flushFilmstrip() {
    var filmstrip = window.GBSlidesFilmstrip;
    if (!filmstrip || typeof filmstrip.flush !== "function") return;
    try {
      var pendingOrder = filmstrip.flush();
      if (pendingOrder && typeof pendingOrder.catch === "function") pendingOrder.catch(function () {});
    } catch {
      fail();
    }
  }

  async function flush() {
    if (!state.conflict && state.titleDirty) {
      try {
        await saveTitle();
      } catch {
        state.titleDirty = true;
      }
    }
    if (!state.conflict) {
      flushAnimations();
      flushFilmstrip();
    }
    // A write can start another write (format, then save), so re-read the
    // barrier after every settle instead of awaiting a single snapshot.
    while (state.pending > 0) await state.quiesce;
  }

  function confirmDiscard() {
    var modal = window.GBModal;
    if (!modal || typeof modal.confirm !== "function") return Promise.resolve(false);
    return new Promise(function (resolve) {
      var answered = false;
      function finish(value) {
        if (answered) return;
        answered = true;
        resolve(value === true);
      }
      var result = modal.confirm(
        t("confirm-discard-changes", "You have unsaved changes. Are you sure you want to discard them?"),
        {
          title: t("window-unsaved", "Unsaved changes"),
          destructive: true,
          confirmLabel: t("window-unsaved-close-accept", "Discard changes"),
          cancelLabel: t("close-all-cancel", "Keep open")
        },
        function () { finish(true); },
        function () { finish(false); }
      );
      // GBModal resolves the promise and also calls the callbacks; stubs may
      // provide only one of the two contracts.
      if (result && typeof result.then === "function") {
        result.then(finish, function () { finish(false); });
      }
    });
  }

  function bind() {
    var app = root();
    if (!app || app.__gbSlidesCloseBound) return;
    app.__gbSlidesCloseBound = true;
    app.gbBeforeClose = async function () {
      try {
        await flush();
      } catch {
        fail();
      }
      if (state.pending === 0 && state.failures === 0 && !state.titleDirty && !state.notPersisted) {
        return true;
      }
      var discard = await confirmDiscard();
      if (!discard) return false;
      state.failures = 0;
      state.titleDirty = false;
      state.notPersisted = false;
      return true;
    };
    var input = titleInput();
    if (input && typeof input.addEventListener === "function" && !input.__gbSlidesCloseBound) {
      input.__gbSlidesCloseBound = true;
      input.addEventListener("input", function () { markEdited(); });
    }
    var saveButton = doc.getElementById && typeof doc.getElementById === "function"
      ? doc.getElementById("slidesSaveBtn") : null;
    if (!saveButton && app.querySelector) saveButton = app.querySelector("#slidesSaveBtn");
    if (saveButton && typeof saveButton.addEventListener === "function" && !saveButton.__gbSlidesSaveBound) {
      saveButton.__gbSlidesSaveBound = true;
      saveButton.addEventListener("click", function (event) {
        if (event && event.preventDefault) event.preventDefault();
        saveNow({ purpose: "save" });
      });
    }
    if (typeof app.addEventListener === "function" && !app.__gbSlidesSaveShortcutBound) {
      app.__gbSlidesSaveShortcutBound = true;
      app.addEventListener("keydown", function (event) {
        if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
        if (String(event.key || "").toLowerCase() !== "s") return;
        if (event.preventDefault) event.preventDefault();
        if (event.target && event.target.isContentEditable && event.target.blur) event.target.blur();
        saveNow({ purpose: "save" });
      });
    }
    installFetchTracker();
    installHtmxTracker();
  }

  window.GBSlidesConflict = {
    show: showConflict,
    hide: closeConflictDialog,
    fromBody: conflictFromBody,
    noteMutation: noteMutationConflict
  };
  window.GBSlidesClose = {
    flush: flush,
    saveNow: saveNow,
    retry: retrySave,
    ensurePersisted: ensurePersisted,
    resetPersistence: resetPersistence,
    saveTarget: function () {
      return targetFromBody(state.lastSaveBody) || (deckMeta() && deckMeta().saveTarget) || null;
    },
    revision: currentRevision,
    revisionOf: revisionOf,
    rememberRevision: rememberRevision,
    pending: function () { return state.pending; },
    notPersisted: function () { return state.notPersisted; },
    conflict: function () { return !!state.conflict; },
    conflictDraft: function () { return state.conflictDraft; },
    hasUnsaved: function () {
      return state.failures > 0 || state.titleDirty || state.pending > 0 || state.notPersisted;
    },
    markDirty: function () { markEdited(); }
  };
  // Existing deck writers can opt into the queue without changing their fetch
  // call sites; the wrapper above already tracks them.
  window.gbSlidesEnsurePersisted = ensurePersisted;
  window.gbSlidesWrite = function (url, options) { return window.fetch(url, options); };

  installFetchTracker();
  installHtmxTracker();
  if (doc.readyState === "loading") doc.addEventListener("DOMContentLoaded", bind);
  else bind();
})(window);

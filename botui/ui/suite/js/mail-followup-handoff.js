/* #4620 — window-local handoff for prepared email follow-ups.
   The Mail card sends context in memory to the destination app window; nothing
   is put in URL query parameters or a new tab. */
(function () {
  "use strict";
  if (window.GBMailFollowup) return;
  var pending = {};
  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params || {}) : fallback;
    if (text == null) text = fallback == null ? key : fallback;
    text = String(text);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function appKey(value) { return String(value || "").toLowerCase(); }
  function attachmentsOf(payload) {
    var list = payload && payload.attachments;
    if (typeof list === "string") {
      try { list = JSON.parse(list); } catch (_) { list = list ? [list] : []; }
    }
    return Array.isArray(list) ? list.map(function (item) { return String(item || "").trim(); }).filter(Boolean) : [];
  }
  function participantsOf(payload) {
    var list = payload && payload.participants;
    if (typeof list === "string") {
      try { list = JSON.parse(list); } catch (_) { list = list ? [list] : []; }
    }
    if (!Array.isArray(list)) return [];
    var seen = {};
    var out = [];
    list.forEach(function (item) {
      var email = String(item || "").trim();
      var key = email.toLowerCase();
      if (!email || seen[key]) return;
      seen[key] = true;
      out.push(email);
    });
    return out;
  }
  function actionOf(payload, app) {
    return String((payload && payload.action) || app || "task").toLowerCase();
  }
  function contextDescription(payload) {
    var action = actionOf(payload, payload && payload.app);
    var attachments = attachmentsOf(payload);
    var participants = participantsOf(payload);
    var lines = [
      t("mail-followup-review", "Review before creating") + ": " + t("mail-followup-destination-" + action, action),
      t("mail-followup-thread", "Email conversation") + ": " + String((payload && payload.fromMail) || ""),
      t("mail-followup-title", "Create from this conversation") + ": " + String((payload && payload.title) || ""),
      t("mail-followup-participants", "Participants") + ": " + (participants.length ? participants.join(", ") : t("mail-followup-participants-empty", "No participants selected.")),
      t("mail-followup-attachments", "Attached content") + ": " + (attachments.length ? attachments.join(", ") : t("mail-followup-no-attachments", "No attachments selected."))
    ];
    return lines.join("\n");
  }
  function reviewBanner(payload, action) {
    action = action || actionOf(payload, payload && payload.app);
    var attachments = attachmentsOf(payload);
    var participants = participantsOf(payload);
    var title = String((payload && payload.title) || t("mail-followup-default-title", "Follow-up from a conversation"));
    var div = document.createElement("div");
    div.className = "gb-mail-followup-review mail-followup-card";
    div.setAttribute("role", "status");
    div.setAttribute("aria-live", "polite");
    div.style.cssText = "margin:0 0 12px;padding:10px 12px;border:1px solid var(--id-line, var(--sheet-border, #cbd5e1));border-radius:var(--id-radius-sm, 8px);background:var(--id-surface-solid, transparent);color:var(--id-ink, inherit);font-size:var(--id-text-sm, 13px);line-height:1.45;";
    div.innerHTML =
      "<strong>" + esc(t("mail-followup-review", "Review before creating")) + "</strong>" +
      "<p>" + esc(t("mail-followup-review-hint", "Prepared from the email conversation “{title}”. Nothing is created until you confirm.", { title: title })) + "</p>" +
      "<p>" + esc(t("mail-followup-destination", "Destination")) + ": " + esc(t("mail-followup-destination-" + action, action)) + " — " +
        esc(t("mail-followup-permission-" + action, "Creates the selected item in this workspace.")) + "</p>" +
      "<p>" + esc(t("mail-followup-prefill", "Prefilled for review")) + ": " + esc(t("mail-followup-prefill-" + action, "Title, conversation reference and attachments.")) + "</p>" +
      "<p>" + esc(t("mail-followup-thread", "Email conversation")) + ": <code>" + esc(String((payload && payload.fromMail) || "")) + "</code></p>" +
      "<p>" + esc(t("mail-followup-participants", "Participants")) + ": " +
        esc(participants.length ? participants.join(", ") : t("mail-followup-participants-empty", "No participants selected.")) + "</p>" +
      "<p>" + esc(t("mail-followup-attachments", "Attached content")) + ": " +
        esc(attachments.length ? attachments.join(", ") : t("mail-followup-no-attachments", "No attachments selected.")) + "</p>";
    return div;
  }
  function attachReview(root, payload, action) {
    if (!root) return null;
    var old = root.querySelector ? root.querySelector(".gb-mail-followup-review") : null;
    if (old) old.remove();
    var banner = reviewBanner(payload, action);
    if (root.firstChild) root.insertBefore(banner, root.firstChild);
    else root.appendChild(banner);
    return banner;
  }
  function consume(app) {
    var key = appKey(app);
    var payload = pending[key];
    if (!payload) return null;
    delete pending[key];
    return payload;
  }
  function emit(app, payload) {
    try {
      document.dispatchEvent(new CustomEvent("gb:mail-followup", { detail: { app: appKey(app), payload: payload } }));
    } catch (_) {}
  }
  function set(app, payload) {
    var key = appKey(app);
    if (!key || !payload) return;
    pending[key] = payload;
    emit(key, payload);
  }
  function mailCurrentFolder(payload) {
    var folder = payload && payload.folder;
    if (folder) return String(folder);
    try {
      if (typeof window.currentFolder === "string" && window.currentFolder) return window.currentFolder;
      var active = document.querySelector("#mail-folders .nav-item.active");
      return active ? String(active.getAttribute("data-folder") || "inbox") : "inbox";
    } catch (_) { return "inbox"; }
  }
  function rememberMailSource(payload) {
    if (!payload || !payload.fromMail) return null;
    var source = {
      kind: "mail",
      id: String(payload.fromMail),
      label: String(payload.title || t("mail-followup-default-title", "Follow-up from a conversation")),
      selection: {
        folder: mailCurrentFolder(payload),
        threadId: String(payload.fromMail),
        messageId: payload.messageId ? String(payload.messageId) : ""
      }
    };
    var api = window.GBEntityChat && window.GBEntityChat.workItem;
    if (api && typeof api.remember === "function") return api.remember(source);
    return source;
  }
  function open(app, payload) {
    app = appKey(app);
    if (!app || !payload) return false;
    rememberMailSource(payload);
    set(app, payload);
    if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
      window.WindowManager.openDeepLink(app, {}, {});
      return true;
    }
    if (typeof window.openDeepLink === "function") {
      window.openDeepLink(app, {});
      return true;
    }
    return false;
  }
  function onReady(app, handler) {
    app = appKey(app);
    if (typeof handler !== "function") return;
    if (!window.__gbMailFollowupListeners) window.__gbMailFollowupListeners = {};
    if (!window.__gbMailFollowupListeners[app]) {
      window.__gbMailFollowupListeners[app] = true;
      document.addEventListener("gb:mail-followup", function (event) {
        var detail = event && event.detail || {};
        if (appKey(detail.app) === app && detail.payload) {
          try { handler(detail.payload); } catch (_) {}
        }
      });
    }
    var tries = 0;
    function poll() {
      var payload = consume(app);
      if (payload) {
        try { handler(payload); } catch (_) {}
        return;
      }
      tries += 1;
      if (tries < 60) setTimeout(poll, 200);
    }
    poll();
  }
  window.GBMailFollowup = {
    open: open,
    set: set,
    consume: consume,
    onReady: onReady,
    reviewBanner: reviewBanner,
    attachReview: attachReview,
    contextDescription: contextDescription,
    attachmentsOf: attachmentsOf,
    participantsOf: participantsOf,
    rememberMailSource: rememberMailSource
  };
})();

"use strict";

// #3515 — focused case pane: pinned context, reply/internal-note audience, handoff
// summary and JSON comments; #4781 adds attachments through GBTicketsControls.
(function (window) {
  if (window.GBTicketsPane) return;

  var pendingFocus = null;
  var submittingForms = new WeakSet();

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function ticketWriteHeaders(headers) {
    var out = Object.assign({}, headers || {});
    if (!out["X-CSRF-Token"] && !out["x-csrf-token"]) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match && match[1]) {
        try { out["X-CSRF-Token"] = decodeURIComponent(match[1]); }
        catch (_error) { out["X-CSRF-Token"] = match[1]; }
      }
    }
    return out;
  }

  function fmtDate(value) {
    if (!value) return t("tickets-context-none", "Not set");
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    if (typeof window.gbFormatDateTime === "function") return window.gbFormatDateTime(date);
    return date.toLocaleString();
  }

  function selectedCard() {
    return document.querySelector(".ticket-card.selected") ||
      document.querySelector('.ticket-card[aria-current="true"]') ||
      document.querySelector(".sla-queue-item.selected");
  }

  function ownerLabel(raw) {
    if (!raw) return t("tickets-context-unassigned", "Unassigned");
    if (raw === "assigned") return t("tickets-queue-assigned", "Assigned");
    if (raw === "unassigned") return t("tickets-context-unassigned", "Unassigned");
    return raw;
  }

  function slaLabel(raw) {
    if (raw === "breached") return t("tickets-queue-breached", "Breached");
    if (raw === "at_risk") return t("tickets-queue-at-risk", "At risk");
    if (raw === "on_track") return t("tickets-queue-on-track", "On track");
    return t("tickets-context-none", "Not set");
  }

  // The one JSON body the note editor sends. `is_internal` stays a boolean
  // because the REST route's `CreateCommentRequest` expects `Option<bool>`;
  // htmx's json-enc would stringify it, which only the UI route tolerates.
  function commentRequest(ticketId, content, internal, author) {
    var requestId = arguments.length > 4 ? arguments[4] : "";
    var attachments = arguments.length > 5 && Array.isArray(arguments[5]) ? arguments[5] : [];
    return {
      url: "/api/tickets/" + ticketId + "/comments",
      options: {
        method: "POST",
        credentials: "same-origin",
        headers: ticketWriteHeaders({
          "Content-Type": "application/json",
          "Accept": "application/json"
        }),
        body: JSON.stringify({
          content: content,
          is_internal: internal === true,
          author_name: author || "User",
          client_request_id: requestId,
          attachments: attachments
        })
      }
    };
  }

  // Resolve/Reopen/Close button URL -> { id, action }. Shared by the pane and
  // the list cards, which render the same hx-put attributes.
  function statusFromUrl(url) {
    var match = /^\/api\/tickets\/([^/?#]+)\/(resolve|close|reopen)$/.exec(String(url || ""));
    if (!match) return null;
    return { id: match[1], action: match[2] };
  }

  function currentTicketId() {
    var form = document.querySelector("#ticket-detail .comment-form");
    return form && form.dataset ? form.dataset.ticketId || "" : "";
  }

  function refreshList() {
    if (typeof window.refreshTicketsList === "function") {
      window.refreshTicketsList();
      return true;
    }
    var active = document.querySelector(".tickets-tab.active");
    var status = active && active.dataset && active.dataset.view ? active.dataset.view : "all";
    if (window.htmx) {
      window.htmx.ajax("GET", "/api/ui/tickets?status=" + encodeURIComponent(status),
        "#tickets-list-body");
    }
    return false;
  }

  // The real containers: the pane is #ticket-detail, the list is
  // #tickets-list-body and the triage queue is #sla-queue-body.
  function refreshCase(ticketId) {
    var detailRefresh = null;
    if (window.htmx && ticketId && currentTicketId() === ticketId) {
      detailRefresh = window.htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
    }
    var listed = refreshList();
    if (!listed && typeof window.refreshSlaQueue === "function") window.refreshSlaQueue();
    return detailRefresh;
  }

  // Only the swap that owns the pending selector may restore focus: the list
  // refresh can land before the pane refresh and must not focus a stale button.
  function swapOwnsFocus(targetId) {
    if (!pendingFocus) return false;
    if (targetId === "ticket-detail") return pendingFocus.indexOf("#ticket-detail") === 0;
    if (targetId === "tickets-list-body") return pendingFocus.indexOf(".ticket-card") === 0;
    return false;
  }

  function restoreFocus() {
    if (!pendingFocus) return;
    var target = document.querySelector(pendingFocus);
    if (!target || typeof target.focus !== "function") return;
    pendingFocus = null;
    target.focus();
  }

  function statusFocusSelector(status, inPane) {
    var button = '#ticket-detail [hx-put="/api/tickets/' + status.id + '/' + status.action + '"]';
    if (!inPane) {
      button = '.ticket-card[data-id="' + status.id + '"] [hx-put="/api/tickets/' +
        status.id + '/' + status.action + '"]';
    }
    return button;
  }

  function submitComment(form) {
    if (!form || submittingForms.has(form)) return Promise.resolve(false);
    var textarea = form.querySelector("textarea");
    var checkbox = form.querySelector('input[name="is_internal"]');
    if (!textarea || !checkbox) return Promise.resolve(false);
    var ticketId = form.dataset ? form.dataset.ticketId || "" : "";
    var content = String(textarea.value || "").trim();
    if (!content || !ticketId) {
      textarea.focus();
      return Promise.resolve(false);
    }
    var internal = checkbox.checked === true;
    var replyState = window.GBTicketsReplyState;
    var sent = { content: content, internal: internal };
    if (replyState) replyState.saveDraft(ticketId, textarea.value, internal);
    var attempt = replyState ? replyState.beginAttempt(ticketId, sent)
      : { requestId: "", uncertain: false };
    var requestId = attempt.requestId;
    var submit = form.querySelector('button[type="submit"]');
    var bannerStatus = form.querySelector(".ticket-audience-text");
    var originalStatus = bannerStatus ? bannerStatus.textContent : "";
    submittingForms.add(form);
    textarea.readOnly = true;
    checkbox.disabled = true;
    if (submit) submit.disabled = true;
    if (bannerStatus) bannerStatus.textContent = t("tickets-saving", "Saving…");
    var request = commentRequest(ticketId, content, internal,
      (window.gbCurrentUser && window.gbCurrentUser.email) || "User", requestId,
      window.GBTicketsControls && typeof window.GBTicketsControls.getAttachments === "function"
        ? window.GBTicketsControls.getAttachments(ticketId) : []);
    function reportRejected(fetchError) {
      var banner = form.querySelector(".ticket-audience");
      if (banner && banner.dataset) banner.dataset.mode = internal ? "internal" : "reply";
      if (bannerStatus) bannerStatus.textContent = t("tickets-reply-failed", "Could not save the reply");
      var statusMatch = /^HTTP (\d+)$/.exec(fetchError && fetchError.message ? fetchError.message : "");
      var status = statusMatch ? Number(statusMatch[1]) : 0;
      if (!status || status >= 500 || status === 408 || status === 429) {
        if (replyState) replyState.markUncertain(ticketId, requestId);
        if (bannerStatus) {
          bannerStatus.textContent = t("tickets-reply-uncertain",
            "Could not confirm the reply. Your text is kept; send again to check.");
        }
      } else if (replyState) {
        replyState.clearAttempt(ticketId, requestId);
      }
      if (window.gbLogError) window.gbLogError(fetchError, "submitTicketReply");
      else console.error("submitTicketReply", fetchError);
      return false;
    }
    function reconcile() {
      if (!attempt.uncertain || !replyState) return Promise.resolve(false);
      var fetchImpl = window.fetch ? window.fetch.bind(window) : fetch;
      return replyState.findRecordedComment(fetchImpl, ticketId, requestId).then(function (found) {
        return !!found;
      });
    }
    function sendRequest() {
      return fetch(request.url, request.options).then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
      });
    }
    function saved() {
      if (replyState) {
        replyState.clearDraftIf(ticketId, sent);
        replyState.clearAttempt(ticketId, requestId);
      }
      if (window.GBTicketsControls && typeof window.GBTicketsControls.clearAttachments === "function") {
        window.GBTicketsControls.clearAttachments(ticketId);
      }
      if (form.isConnected && currentTicketId() === ticketId && textarea.value.trim() === content) {
        textarea.value = "";
      }
      if (bannerStatus) bannerStatus.textContent = originalStatus;
      if (form.isConnected && currentTicketId() === ticketId) {
        pendingFocus = "#ticket-detail .comment-form textarea";
      }
      return Promise.resolve().then(function () {
        return refreshCase(ticketId);
      }).then(function () {
        return true;
      }, function (refreshError) {
        if (bannerStatus) {
          bannerStatus.textContent = t("tickets-reply-refresh-failed", "Reply saved. Refresh the ticket to see it.");
        }
        if (window.gbLogError) window.gbLogError(refreshError, "refreshTicketAfterReply");
        else console.error("refreshTicketAfterReply", refreshError);
        return true;
      });
    }
    return reconcile().then(function (recorded) {
      if (recorded) return true;
      return sendRequest().then(function () { return true; });
    }).then(function () {
      return saved();
    }, reportRejected).finally(function () {
      submittingForms.delete(form);
      textarea.readOnly = false;
      checkbox.disabled = false;
      if (submit) submit.disabled = false;
    });
  }

  // Capture phase on document: htmx binds the form's submit handler during the
  // swap, so the pane must claim the event before it bubbles to that handler.
  function onSubmitCapture(event) {
    var target = event.target;
    var form = target && target.closest ? target.closest("#ticket-detail .comment-form") : null;
    if (!form) return;
    event.preventDefault();
    event.stopPropagation();
    submitComment(form);
  }

  function statusRequestSucceeded(detail) {
    if (detail.successful === true) return true;
    if (detail.successful === false || detail.failed === true) return false;
    var xhr = detail.xhr;
    return !!(xhr && xhr.status >= 200 && xhr.status < 400);
  }

  // hx-put=".../resolve|close|reopen" requests carry hx-swap="none"; refresh
  // the surfaces ourselves once the request succeeded.
  function onAfterRequest(event) {
    var detail = event && event.detail;
    if (!detail || !detail.elt || !statusRequestSucceeded(detail)) return;
    var button = detail.elt;
    if (!button.getAttribute) return;
    var raw = button.getAttribute("hx-put");
    var status = statusFromUrl(raw);
    if (!status) return;
    var inPane = !!(button.closest && button.closest("#ticket-detail"));
    pendingFocus = statusFocusSelector(status, inPane);
    refreshCase(status.id);
  }

  function injectContext() {
    var detail = document.querySelector("#ticket-detail .ticket-detail");
    if (!detail || detail.querySelector(".ticket-pane-context")) return;
    var card = selectedCard();
    var server = detail.dataset || {};
    var number = detail.querySelector("h2");
    var reference = card && card.querySelector(".ticket-number") ? card.querySelector(".ticket-number").textContent : (number ? number.textContent : "");
    if (!card && reference) {
      var token = String(reference).split(":")[0].trim();
      card = Array.prototype.find.call(document.querySelectorAll(".ticket-card, .sla-queue-item"), function (item) {
        var label = item.querySelector(".ticket-number");
        return label && label.textContent.trim() === token;
      }) || null;
    }
    function field(name) {
      if (server[name]) return server[name];
      return card && card.dataset ? card.dataset[name] || "" : "";
    }
    var priority = field("priority");
    var status = field("status");
    var due = field("due");
    var owner = field("assignee");
    var slaState = field("slaState");
    var strip = document.createElement("div");
    strip.className = "ticket-pane-context";
    strip.setAttribute("role", "group");
    strip.innerHTML =
      '<span class="ticket-context-item">' + esc(t("tickets-context-priority", "Priority")) + ": <strong>" +
        esc(priority || t("tickets-context-none", "Not set")) + "</strong></span>" +
      '<span class="ticket-context-item">' + esc(t("tickets-context-owner", "Owner")) + ": <strong>" +
        esc(ownerLabel(owner)) + "</strong></span>" +
      '<span class="ticket-context-item">' + esc(t("tickets-context-due", "Next due")) + ": <strong>" +
        esc(fmtDate(due)) + "</strong></span>" +
      '<span class="ticket-context-item ticket-context-sla" data-sla-state="' + esc(slaState) + '">' +
        esc(t("tickets-context-sla", "SLA state")) + ": <strong>" +
        esc(slaLabel(slaState)) + "</strong></span>" +
      '<span class="ticket-context-item">' + esc(t("tickets-context-state", "State")) + ": <strong>" +
        esc(status || t("tickets-context-none", "Not set")) + "</strong></span>" +
      '<button type="button" class="btn btn-sm ticket-handoff" id="ticketHandoff">' +
        esc(t("tickets-summarize-handoff", "Summarize this case for handoff")) + "</button>";
    detail.insertBefore(strip, detail.firstChild);
    var handoff = strip.querySelector("#ticketHandoff");
    if (handoff) handoff.addEventListener("click", function () {
      if (window.GBEntityChat) {
        window.GBEntityChat.open({
          type: "app",
          id: "tickets",
          name: reference,
          question: t("tickets-handoff-question",
            "Summarize this case for handoff. Exclude internal notes unless I confirm they are shareable.")
        });
      }
    });
    if (window.__ticketsAssistant) window.__ticketsAssistant.update({ context: reference });
  }

  function injectAudience() {
    var form = document.querySelector("#ticket-detail .comment-form");
    if (!form || form.querySelector(".ticket-audience")) return;
    var textarea = form.querySelector("textarea");
    var checkbox = form.querySelector('input[name="is_internal"]');
    if (!textarea || !checkbox) return;
    var ticketId = form.dataset ? form.dataset.ticketId || "" : "";
    var replyState = window.GBTicketsReplyState;
    var draft = replyState && ticketId ? replyState.readDraft(ticketId) : null;
    if (draft && !textarea.value) {
      textarea.value = draft.content;
      checkbox.checked = draft.internal === true;
    }
    var banner = document.createElement("div");
    banner.className = "ticket-audience";
    banner.dataset.mode = checkbox.checked ? "internal" : "reply";
    banner.setAttribute("role", "status");
    banner.setAttribute("aria-live", "polite");
    banner.innerHTML =
      '<span class="ticket-audience-text"></span>' +
      '<span class="ticket-audience-modes">' +
        '<button type="button" data-audience="reply">' + esc(t("tickets-mode-reply", "Reply to requester")) + "</button>" +
        '<button type="button" data-audience="internal">' + esc(t("tickets-mode-note", "Internal note")) + "</button>" +
      "</span>";
    form.insertBefore(banner, textarea);
    var label = checkbox.closest("label");
    if (label) label.classList.add("ticket-internal-checkbox");
    function paint() {
      var internal = checkbox.checked;
      banner.dataset.mode = internal ? "internal" : "reply";
      banner.querySelector(".ticket-audience-text").textContent = internal
        ? t("tickets-audience-internal", "Internal note — not delivered to the requester")
        : t("tickets-audience-reply", "Reply — visible to the requester");
      textarea.placeholder = internal
        ? t("tickets-note-placeholder", "Write an internal note…")
        : t("tickets-reply-placeholder", "Write a reply to the requester…");
      var submit = form.querySelector('button[type="submit"]');
      if (submit) submit.textContent = internal
        ? t("tickets-save-note", "Save note")
        : t("tickets-send-reply", "Send reply");
      banner.querySelectorAll("[data-audience]").forEach(function (button) {
        button.setAttribute("aria-pressed", String((button.dataset.audience === "internal") === internal));
      });
    }
    banner.querySelectorAll("[data-audience]").forEach(function (button) {
      button.addEventListener("click", function () {
        checkbox.checked = button.dataset.audience === "internal";
        paint();
        textarea.focus();
      });
    });
    textarea.addEventListener("input", function () {
      if (replyState && ticketId) replyState.saveDraft(ticketId, textarea.value, checkbox.checked);
    });
    checkbox.addEventListener("change", function () {
      paint();
      if (replyState && ticketId && textarea.value) {
        replyState.saveDraft(ticketId, textarea.value, checkbox.checked);
      }
    });
    paint();
  }

  function safely(name, fn) {
    try {
      fn();
    } catch (error) {
      if (window.gbLogError) {
        window.gbLogError(error, name);
      } else {
        console.error(name, error);
      }
    }
  }

  function mount() {
    var host = document.getElementById("ticketsAssistant");
    if (window.GBEntityChat && host) {
      window.__ticketsAssistant = window.GBEntityChat.attach(host, {
        entity: { type: "app", id: "tickets", name: t("tickets-context-case", "Case") },
        context: "",
        question: t("tickets-handoff-question", "Summarize this case for handoff.")
      });
    }
    document.addEventListener("submit", onSubmitCapture, true);
    document.body.addEventListener("htmx:afterRequest", onAfterRequest);
    document.body.addEventListener("htmx:afterSwap", function (event) {
      var target = event && event.detail && event.detail.target;
      if (!target) return;
      if (target.id === "ticket-detail") {
        safely("injectTicketPaneContext", injectContext);
        safely("injectTicketAudience", injectAudience);
      }
      if (swapOwnsFocus(target.id)) {
        safely("restoreTicketFocus", restoreFocus);
      }
    });
    if (document.querySelector("#ticket-detail .ticket-detail")) {
      safely("injectTicketPaneContext", injectContext);
      safely("injectTicketAudience", injectAudience);
    }
  }

  window.GBTicketsPane = {
    mount: mount,
    commentRequest: commentRequest,
    statusFromUrl: statusFromUrl,
    refreshCase: refreshCase,
    submitComment: submitComment
  };
})(window);

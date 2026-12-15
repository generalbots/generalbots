"use strict";

// #3515 — focused case pane: pinned deadline/priority/owner/state, an audience
// indicator above the editor, distinct reply vs internal note, and a reviewed
// handoff summary that never sends automatically.
//
// UAT #3515 found two defects:
//   1. The case-pane note editor was submitting the rendered form as
//      `application/x-www-form-urlencoded`; `/api/tickets/:id/comments` only
//      accepts JSON and answered 415. The submit is now intercepted in the
//      capture phase (before htmx binds the form) and sent as JSON, keeping
//      `is_internal` a real boolean.
//   2. Resolve/Reopen/Close are `hx-swap="none"` requests, so the pane and the
//      list kept the old state until a reload. A successful status request now
//      refreshes `#ticket-detail` and `#tickets-list-body` (plus the SLA queue)
//      and restores focus to the control that triggered it.
(function (window) {
  if (window.GBTicketsPane) return;

  var pendingFocus = null;
  var composers = new Map();

  function composerState(id) {
    if (!composers.has(id)) composers.set(id, { mode: "reply", reply: "", internal: "" });
    return composers.get(id);
  }

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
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

  // The one JSON body the note editor sends. `is_internal` stays a boolean
  // because the REST route's `CreateCommentRequest` expects `Option<bool>`;
  // htmx's json-enc would stringify it, which only the UI route tolerates.
  function commentRequest(ticketId, content, internal, author) {
    return {
      url: "/api/tickets/" + ticketId + "/comments",
      options: {
        method: "POST",
        credentials: "same-origin",
        headers: {
          "Content-Type": "application/json",
          "Accept": "application/json"
        },
        body: JSON.stringify({
          content: content,
          is_internal: internal === true,
          author_name: author || "User"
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
    if (window.htmx && ticketId && currentTicketId() === ticketId) {
      window.htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
    }
    var listed = refreshList();
    if (!listed && typeof window.refreshSlaQueue === "function") window.refreshSlaQueue();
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
    if (!form) return Promise.resolve(false);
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
    var mode = internal ? "internal" : "reply";
    var draft = composerState(ticketId);
    if (draft.sending) return Promise.resolve(false);
    var submitted = textarea.value;
    draft[mode] = submitted;
    draft.sending = true;
    var submit = form.querySelector('button[type="submit"]');
    var bannerStatus = form.querySelector(".ticket-audience-text");
    if (submit) submit.disabled = true;
    if (bannerStatus) bannerStatus.textContent = t("tickets-saving", "Saving…");
    var request = commentRequest(ticketId, content, internal,
      (window.gbCurrentUser && window.gbCurrentUser.email) || "User");
    return fetch(request.url, request.options).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      draft.sending = false;
      if (draft[mode] === submitted) {
        draft[mode] = "";
        if (draft.mode === mode && textarea.value === submitted) textarea.value = "";
      }
      if (currentTicketId() === ticketId) pendingFocus = "#ticket-detail .comment-form textarea";
      refreshCase(ticketId);
      return true;
    }).catch(function (fetchError) {
      draft.sending = false;
      var active = document.querySelector("#ticket-detail .comment-form");
      if (active && currentTicketId() === ticketId) {
        var activeSubmit = active.querySelector('button[type="submit"]');
        var activeStatus = active.querySelector(".ticket-audience-text");
        if (activeSubmit) activeSubmit.disabled = false;
        if (activeStatus && draft.mode === mode) {
          activeStatus.textContent = t("tickets-reply-failed", "Could not save the reply");
        }
      }
      if (window.gbLogError) {
        window.gbLogError(fetchError, "submitTicketReply");
      } else {
        console.error("submitTicketReply", fetchError);
      }
      return false;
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
    var number = detail.querySelector("h2");
    var reference = card && card.querySelector(".ticket-number") ? card.querySelector(".ticket-number").textContent : (number ? number.textContent : "");
    if (!card && reference) {
      var token = String(reference).split(":")[0].trim();
      card = Array.prototype.find.call(document.querySelectorAll(".ticket-card"), function (item) {
        var label = item.querySelector(".ticket-number");
        return label && label.textContent.trim() === token;
      }) || null;
    }
    var priority = card ? card.dataset.priority : "";
    var status = card ? card.dataset.status : "";
    var due = card ? card.dataset.due : "";
    var owner = card ? card.dataset.assignee : "";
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
    var draft = composerState(currentTicketId());
    checkbox.checked = draft.mode === "internal";
    textarea.value = draft[draft.mode];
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
      if (submit) {
        submit.disabled = !!draft.sending;
        submit.textContent = internal ? t("tickets-save-note", "Save note")
          : t("tickets-send-reply", "Send reply");
      }
      banner.querySelectorAll("[data-audience]").forEach(function (button) {
        button.setAttribute("aria-pressed", String((button.dataset.audience === "internal") === internal));
      });
    }
    function changeAudience() {
      var mode = checkbox.checked ? "internal" : "reply";
      if (mode !== draft.mode) {
        draft[draft.mode] = textarea.value;
        draft.mode = mode;
        textarea.value = draft[mode];
      }
      paint();
    }
    banner.querySelectorAll("[data-audience]").forEach(function (button) {
      button.addEventListener("click", function () {
        checkbox.checked = button.dataset.audience === "internal";
        changeAudience();
        textarea.focus();
      });
    });
    textarea.addEventListener("input", function () { draft[draft.mode] = textarea.value; });
    checkbox.addEventListener("change", changeAudience);
    paint();
  }

  function insertPublicDraft(ticketId, text) {
    if (currentTicketId() !== ticketId) return;
    var form = document.querySelector("#ticket-detail .comment-form");
    var textarea = form.querySelector("textarea");
    var reply = form.querySelector('[data-audience="reply"]');
    if (!textarea || !reply) return;
    reply.click();
    textarea.value += (textarea.value ? "\n\n" : "") + text;
    textarea.dispatchEvent(new Event("input", { bubbles: true }));
    textarea.focus();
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
        if (window.GBTicketResolution) safely("mountTicketResolution", window.GBTicketResolution.mount);
      }
      if (swapOwnsFocus(target.id)) {
        safely("restoreTicketFocus", restoreFocus);
      }
    });
    if (document.querySelector("#ticket-detail .ticket-detail")) {
      safely("injectTicketPaneContext", injectContext);
      safely("injectTicketAudience", injectAudience);
      if (window.GBTicketResolution) safely("mountTicketResolution", window.GBTicketResolution.mount);
    }
  }

  window.GBTicketsPane = {
    mount: mount,
    commentRequest: commentRequest,
    statusFromUrl: statusFromUrl,
    refreshCase: refreshCase,
    submitComment: submitComment,
    insertPublicDraft: insertPublicDraft
  };
})(window);

"use strict";

// #3515 — focused case pane: pinned deadline/priority/owner/state, an audience
// indicator above the editor, distinct reply vs internal note, and a reviewed
// handoff summary that never sends automatically.
(function (window) {
  if (window.GBTicketsPane) return;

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
    return gbFormatDateTime(date);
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
    // Clone the server form so htmx never posts the comment: the pane sends
    // the audience as a real boolean and reloads the rendered case itself.
    var clean = form.cloneNode(true);
    ["hx-post", "hx-target", "hx-swap"].forEach(function (name) {
      clean.removeAttribute(name);
    });
    form.parentNode.replaceChild(clean, form);
    form = clean;
    var textarea = form.querySelector("textarea");
    var checkbox = form.querySelector('input[name="is_internal"]');
    if (!textarea || !checkbox) return;
    var ticketId = form.dataset.ticketId || "";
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
    var label = form.querySelector('input[name="is_internal"]').closest("label");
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
    checkbox.addEventListener("change", paint);
    form.addEventListener("submit", function (event) {
      event.preventDefault();
      event.stopPropagation();
      var content = textarea.value.trim();
      if (!content || !ticketId) {
        textarea.focus();
        return;
      }
      var internal = checkbox.checked;
      var submit = form.querySelector('button[type="submit"]');
      if (submit) submit.disabled = true;
      banner.querySelector(".ticket-audience-text").textContent = t("tickets-saving", "Saving…");
      fetch("/api/tickets/" + ticketId + "/comments", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          content: content,
          is_internal: internal,
          author_name: (window.gbCurrentUser && window.gbCurrentUser.email) || "User"
        })
      }).then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        textarea.value = "";
        htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
        if (window.refreshSlaQueue) window.refreshSlaQueue();
      }).catch(function (fetchError) {
        if (submit) submit.disabled = false;
        banner.dataset.mode = internal ? "internal" : "reply";
        banner.querySelector(".ticket-audience-text").textContent =
          t("tickets-reply-failed", "Could not save the reply");
        window.gbLogError ? gbLogError(fetchError, "submitTicketReply")
                            : console.error("submitTicketReply", fetchError);
      });
    });
    paint();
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
    document.body.addEventListener("htmx:afterSwap", function (event) {
      var target = event && event.detail && event.detail.target;
      if (!target || target.id !== "ticket-detail") return;
      injectContext();
      injectAudience();
    });
    if (document.querySelector("#ticket-detail .ticket-detail")) {
      injectContext();
      injectAudience();
    }
  }

  window.GBTicketsPane = { mount: mount };
})(window);
